/**
 * Inventory Tools Module
 *
 * MCP tool definitions for inventory/stock operations.
 * Modularized from mcp-server.js for better maintainability.
 */

import { z } from 'zod';
import { addDecimals } from '../utils/exact-decimal.js';
import { decimalString } from '../utils/decimal-schema.js';
import { applyRequired } from '../utils/apply-guard.js';

/**
 * Inventory tool definitions
 */
export const inventoryTools = [
  {
    name: 'fulfill_order_stock',
    description:
      'Post physical inventory for a fully shipped or delivered order. Atomically consume its confirmed holds, reducing on-hand and allocated together. Shipping status remains separate. Safe to retry; already fulfilled holds are ignored.',
    inputSchema: { orderId: z.string().uuid().describe('Fully shipped order ID') },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) return applyRequired('Post physical order stock', params);
      await commerce.inventory.fulfillOrderStock(params.orderId);
      return {
        success: true,
        orderId: params.orderId,
        message: 'Physical shipment stock posted; already fulfilled holds were unchanged.',
      };
    },
  },
  {
    name: 'get_stock',
    description:
      'Get current stock level for a SKU. Shows on-hand, allocated, and available quantities.',
    inputSchema: {
      sku: z.string().min(1).describe('Product SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const { sku } = params;
      const stock = await commerce.inventory.getStock(sku);

      if (!stock) {
        return { success: false, error: `No inventory item found for SKU ${sku}` };
      }

      return {
        success: true,
        stock: {
          sku: stock.sku,
          name: stock.name,
          totalOnHand: stock.totalOnHand,
          totalAllocated: stock.totalAllocated,
          totalAvailable: stock.totalAvailable,
        },
      };
    },
  },

  {
    name: 'create_inventory_item',
    description: 'Create a new inventory item for a SKU.',
    inputSchema: {
      sku: z.string().min(1).describe('Product SKU'),
      name: z.string().min(1).describe('Item name'),
      description: z.string().optional().describe('Item description'),
      unitOfMeasure: z.string().min(1).optional().describe('Unit of measure (default EA)'),
      initialQuantity: z
        .union([z.string().regex(/^\d+(?:\.\d+)?$/), z.number().nonnegative()])
        .optional()
        .describe('Exact decimal initial stock quantity'),
      locationId: z.number().int().positive().optional().describe('Inventory location ID'),
      reorderPoint: z
        .union([z.string().regex(/^\d+(?:\.\d+)?$/), z.number().nonnegative()])
        .optional()
        .describe('Exact decimal reorder point threshold'),
      safetyStock: z
        .union([z.string().regex(/^\d+(?:\.\d+)?$/), z.number().nonnegative()])
        .optional()
        .describe('Exact decimal safety stock threshold'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return {
          success: false,
          error: 'Create operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldCreate: params,
        };
      }

      const item = await commerce.inventory.createItem(params);
      return {
        success: true,
        message: 'Inventory item created successfully',
        item: {
          id: item.id,
          sku: item.sku,
          name: item.name,
        },
      };
    },
  },

  {
    name: 'adjust_inventory',
    description:
      'Adjust inventory quantity for a SKU. Use positive numbers to add stock, negative to remove.',
    inputSchema: {
      sku: z.string().min(1).describe('Product SKU'),
      quantity: z
        .union([decimalString, z.number().int().safe()])
        .describe('Quantity adjustment (positive to add, negative to subtract)'),
      reason: z
        .string()
        .min(1)
        .describe('Reason for adjustment (e.g., "Received shipment", "Damaged goods")'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { sku, quantity, reason } = params;

      if (!allowApply) {
        const stock = await commerce.inventory.getStock(sku);
        return {
          success: false,
          error: 'Adjust operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldAdjust: {
            sku,
            currentOnHand: stock?.totalOnHand || 0,
            adjustment: quantity,
            newOnHand:
              typeof quantity === 'string' || typeof stock?.totalOnHand === 'string'
                ? addDecimals(stock?.totalOnHand || 0, quantity)
                : (stock?.totalOnHand || 0) + quantity,
            reason,
          },
        };
      }

      if (typeof quantity === 'string')
        await commerce.inventory.adjustAtLocation(sku, 1, quantity, reason);
      else await commerce.inventory.adjust(sku, quantity, reason);
      const stock = await commerce.inventory.getStock(sku);
      return {
        success: true,
        message: `Inventory adjusted by ${quantity > 0 ? '+' : ''}${quantity}`,
        stock: {
          sku: stock.sku,
          totalOnHand: stock.totalOnHand,
          totalAvailable: stock.totalAvailable,
        },
      };
    },
  },

  {
    name: 'reserve_inventory',
    description:
      'Reserve inventory for an order. Reserved stock is allocated but not yet deducted.',
    inputSchema: {
      sku: z.string().min(1).describe('Product SKU'),
      quantity: z.number().int().min(1).describe('Quantity to reserve'),
      referenceType: z.string().min(1).describe('Reference type (e.g., "order", "transfer")'),
      referenceId: z.string().min(1).describe('Reference ID (e.g., order ID)'),
      expiresInSeconds: z
        .number()
        .int()
        .positive()
        .optional()
        .describe('Reservation expiry in seconds'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return {
          success: false,
          error: 'Reserve operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldReserve: params,
        };
      }

      const reservation = await commerce.inventory.reserve(
        params.sku,
        params.quantity,
        params.referenceType,
        params.referenceId,
        params.expiresInSeconds,
      );
      return {
        success: true,
        message: 'Inventory reserved successfully',
        reservation: {
          id: reservation.id,
          quantity: reservation.quantity,
          status: reservation.status,
        },
      };
    },
  },

  {
    name: 'confirm_reservation',
    description:
      'Confirm an inventory reservation (fully or partially via quantity), deducting the confirmed quantity from stock.',
    inputSchema: {
      reservationId: z.string().min(1).describe('Reservation ID'),
      quantity: z
        .union([z.number().positive(), z.string().min(1)])
        .optional()
        .describe('Optional partial quantity to confirm; omit to confirm full reservation'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { reservationId, quantity } = params;

      if (!allowApply) {
        return {
          success: false,
          error: 'Confirm operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldConfirm: { reservationId, ...(quantity !== undefined ? { quantity } : {}) },
        };
      }

      if (
        quantity !== undefined &&
        quantity !== null &&
        typeof commerce.inventory.confirmReservationQuantity === 'function'
      ) {
        await commerce.inventory.confirmReservationQuantity(reservationId, quantity);
      } else {
        await commerce.inventory.confirmReservation(reservationId);
      }
      return {
        success: true,
        message: 'Reservation confirmed and stock deducted',
      };
    },
  },

  {
    name: 'release_reservation',
    description:
      'Release an inventory reservation, returning the reserved quantity to available stock.',
    inputSchema: {
      reservationId: z.string().min(1).describe('Reservation ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { reservationId } = params;

      if (!allowApply) {
        return {
          success: false,
          error: 'Release operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldRelease: { reservationId },
        };
      }

      await commerce.inventory.releaseReservation(reservationId);
      return {
        success: true,
        message: 'Reservation released and stock returned to available',
      };
    },
  },

  {
    name: 'list_inventory_items',
    description: 'List inventory items with optional SKU, active status, and pagination filters.',
    inputSchema: {
      sku: z.string().min(1).optional().describe('Filter by exact SKU'),
      isActive: z.boolean().optional().describe('Filter by active status'),
      limit: z.number().int().min(1).max(200).optional().describe('Maximum items to return'),
      offset: z.number().int().nonnegative().optional().describe('Pagination offset'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const items = await commerce.inventory.list(params);
      return { success: true, count: items.length, items };
    },
  },

  {
    name: 'get_inventory_reorder_needed',
    description: 'List SKUs whose available stock is at or below their reorder point threshold.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const items = await commerce.inventory.getReorderNeeded();
      return { success: true, count: items.length, items };
    },
  },

  {
    name: 'get_inventory_transactions',
    description: 'List stock adjustment and movement transactions for an inventory item ID.',
    inputSchema: {
      itemId: z.number().int().positive().describe('Numeric inventory item ID'),
      limit: z.number().int().min(1).max(200).optional().describe('Maximum transactions to return'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const transactions = await commerce.inventory.getTransactions(params.itemId, params.limit);
      return { success: true, count: transactions.length, transactions };
    },
  },

  {
    name: 'get_inventory_reservation',
    description: 'Get details of a single inventory reservation by reservation ID.',
    inputSchema: {
      reservationId: z.string().min(1).describe('Reservation ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const reservation = await commerce.inventory.getReservation(params.reservationId);
      if (!reservation) {
        return { success: false, error: `Reservation ${params.reservationId} not found` };
      }
      return { success: true, reservation };
    },
  },

  {
    name: 'list_inventory_reservations_by_reference',
    description:
      'List inventory reservations associated with a reference (e.g., an order or cart).',
    inputSchema: {
      referenceType: z
        .string()
        .min(1)
        .describe('Reference type (e.g., "order", "cart", "transfer")'),
      referenceId: z.string().min(1).describe('Reference ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const reservations = await commerce.inventory.listReservationsByReference(
        params.referenceType,
        params.referenceId,
      );
      return { success: true, count: reservations.length, reservations };
    },
  },
];

export default inventoryTools;
