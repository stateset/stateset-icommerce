/**
 * Order Tools Module
 *
 * MCP tool definitions for order operations.
 * Modularized from mcp-server.js for better maintainability.
 */

import { z } from 'zod';
import { applyRequired } from '../utils/apply-guard.js';
import { positiveDecimalString } from '../utils/decimal-schema.js';

/**
 * Order tool definitions
 */
export const orderTools = [
  {
    name: 'list_orders',
    description:
      'List all orders. Shows order number, status, customer, total amount, and item count.',
    inputSchema: {
      limit: z
        .number()
        .int()
        .min(1)
        .max(500)
        .optional()
        .default(50)
        .describe('Maximum number of orders to return'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const { limit } = params;
      const orders = await commerce.orders.list();
      const count = await commerce.orders.count();
      const limitedOrders = orders.slice(0, limit);

      return {
        success: true,
        totalCount: count,
        returned: limitedOrders.length,
        orders: limitedOrders.map((o) => ({
          id: o.id,
          orderNumber: o.orderNumber,
          customerId: o.customerId,
          status: o.status,
          totalAmount: o.totalAmount,
          totalAmountExact: o.totalAmountExact,
          currency: o.currency,
          paymentStatus: o.paymentStatus,
          fulfillmentStatus: o.fulfillmentStatus,
          itemCount: o.items?.length || 0,
          createdAt: o.createdAt,
        })),
      };
    },
  },

  {
    name: 'get_order',
    description:
      'Get a specific order by ID or order number. Returns full order details including line items.',
    inputSchema: {
      identifier: z.string().min(1).describe('Order ID (UUID) or order number'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const { identifier } = params;
      // The binding's `get` takes a UUID; anything else is an order number.
      const isUuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(
        identifier,
      );
      const order =
        !isUuid && typeof commerce.orders.getByNumber === 'function'
          ? await commerce.orders.getByNumber(identifier)
          : await commerce.orders.get(identifier);

      if (!order) {
        return { success: false, error: 'Order not found' };
      }

      return {
        success: true,
        order: {
          id: order.id,
          orderNumber: order.orderNumber,
          customerId: order.customerId,
          status: order.status,
          totalAmount: order.totalAmount,
          totalAmountExact: order.totalAmountExact,
          currency: order.currency,
          paymentStatus: order.paymentStatus,
          fulfillmentStatus: order.fulfillmentStatus,
          trackingNumber: order.trackingNumber,
          items: order.items?.map((i) => ({
            id: i.id,
            sku: i.sku,
            name: i.name,
            quantity: i.quantity,
            unitPrice: i.unitPrice,
            unitPriceExact: i.unitPriceExact,
            total: i.total,
            totalExact: i.totalExact,
          })),
          createdAt: order.createdAt,
          updatedAt: order.updatedAt,
        },
      };
    },
  },

  {
    name: 'create_order',
    description: 'Create a new order for a customer with line items.',
    inputSchema: {
      customerId: z.string().min(1).describe('Customer ID (UUID)'),
      cartId: z
        .string()
        .uuid()
        .optional()
        .describe('Optional Cart ID (UUID) to convert into an order'),
      couponCode: z
        .string()
        .min(1)
        .max(100)
        .optional()
        .describe('Optional coupon code to redeem atomically with cartId and discountAmount'),
      discountAmount: z
        .string()
        .regex(/^\d+(?:\.\d+)?$/, 'Discount amount must be a nonnegative base-10 decimal string')
        .optional()
        .describe('Exact decimal coupon discount amount (required with couponCode and cartId)'),
      items: z
        .array(
          z.object({
            sku: z.string().min(1).max(100).describe('Product SKU'),
            name: z.string().min(1).max(255).describe('Product name'),
            quantity: z.number().int().min(1).describe('Quantity'),
            unitPrice: z
              .union([
                z
                  .string()
                  .regex(/^\d+(?:\.\d+)?$/, 'Unit price must be a base-10 decimal string')
                  .refine((value) => /[1-9]/.test(value), 'Unit price must be positive'),
                z.number().positive(),
              ])
              .describe('Unit price as an exact decimal string (preferred) or positive number'),
          }),
        )
        .min(1)
        .max(100)
        .describe('Order line items'),
      currency: z.string().max(10).optional().default('USD').describe('Currency code'),
      notes: z.string().max(1000).optional().describe('Order notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply, autoIndexEntity }) => {
      if (!allowApply) {
        return {
          success: false,
          error: 'Create operation not allowed. The --apply flag must be set to create orders.',
          hint: 'Run with --apply to enable write operations.',
          wouldCreate: {
            customerId: params.customerId,
            cartId: params.cartId,
            couponCode: params.couponCode,
            discountAmount: params.discountAmount,
            itemCount: params.items.length,
            estimatedTotal: params.items.reduce(
              (sum, i) => sum + i.quantity * Number(i.unitPrice),
              0,
            ),
          },
        };
      }

      const exactItems = params.items.map((item) => ({
        sku: item.sku,
        name: item.name,
        quantity: item.quantity,
        unitPrice: String(item.unitPrice),
      }));

      let order;
      if (params.couponCode) {
        if (!params.cartId || params.discountAmount === undefined) {
          return {
            success: false,
            error: 'Creating a coupon order requires both cartId and discountAmount.',
          };
        }
        order = await commerce.orders.createWithCouponExact(
          {
            customerId: params.customerId,
            cartId: params.cartId,
            items: exactItems,
            currency: params.currency,
            notes: params.notes,
          },
          params.couponCode,
          params.discountAmount,
        );
      } else if (
        typeof commerce.orders.createExact === 'function' &&
        (params.cartId || params.items.some((item) => typeof item.unitPrice === 'string'))
      ) {
        order = await commerce.orders.createExact({
          customerId: params.customerId,
          cartId: params.cartId,
          items: exactItems,
          currency: params.currency,
          notes: params.notes,
        });
      } else {
        order = await commerce.orders.create(params);
      }
      if (autoIndexEntity) autoIndexEntity('order', order);

      return {
        success: true,
        message: 'Order created successfully',
        order: {
          id: order.id,
          orderNumber: order.orderNumber,
          status: order.status,
          totalAmount: order.totalAmount,
          totalAmountExact: order.totalAmountExact,
        },
      };
    },
  },

  {
    name: 'update_order_status',
    description:
      'Update the status of an order. Valid statuses: pending, confirmed, processing, shipped, delivered, cancelled, refunded.',
    inputSchema: {
      orderId: z.string().min(1).describe('Order ID (UUID)'),
      status: z
        .enum([
          'pending',
          'confirmed',
          'processing',
          'shipped',
          'delivered',
          'cancelled',
          'refunded',
        ])
        .describe('New order status'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { orderId, status } = params;

      if (!allowApply) {
        return {
          success: false,
          error: 'Update operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldUpdate: { orderId, newStatus: status },
        };
      }

      const order = await commerce.orders.updateStatus(orderId, status);

      return {
        success: true,
        message: `Order status updated to ${status}`,
        order: {
          id: order.id,
          orderNumber: order.orderNumber,
          status: order.status,
        },
      };
    },
  },

  {
    name: 'ship_order',
    description:
      'Mark an order as shipped (fully or partially by specifying per-line quantities) with an optional tracking number.',
    inputSchema: {
      orderId: z.string().min(1).describe('Order ID (UUID)'),
      trackingNumber: z.string().optional().describe('Shipping tracking number'),
      lines: z
        .array(
          z
            .object({
              orderItemId: z.string().min(1).optional().describe('Order line item ID (UUID)'),
              order_item_id: z
                .string()
                .min(1)
                .optional()
                .describe('Order line item ID (UUID, snake_case alias)'),
              quantity: z
                .number()
                .int()
                .positive()
                .max(100000)
                .describe('Units to ship on this line'),
            })
            .refine((line) => Boolean(line.orderItemId || line.order_item_id), {
              message: 'Each shipment line must specify orderItemId (or order_item_id)',
            }),
        )
        .min(1)
        .optional()
        .describe(
          'Optional per-line quantities for partial shipment; omit to ship all remaining units on the order',
        ),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { orderId, trackingNumber, lines } = params;
      const normalizedLines = Array.isArray(lines)
        ? lines.map((line) => ({
            orderItemId: line.orderItemId || line.order_item_id,
            quantity: line.quantity,
          }))
        : undefined;

      if (!allowApply) {
        return {
          success: false,
          error: 'Ship operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldShip: {
            orderId,
            trackingNumber,
            ...(normalizedLines ? { lines: normalizedLines } : {}),
          },
        };
      }

      let order;
      if (normalizedLines) {
        if (typeof commerce.orders.shipLines !== 'function') {
          throw new Error(
            'Partial line shipment requested but commerce.orders.shipLines is not available',
          );
        }
        order = await commerce.orders.shipLines(orderId, trackingNumber, normalizedLines);
      } else {
        order = await commerce.orders.ship(orderId, trackingNumber);
      }

      return {
        success: true,
        message:
          order.status === 'partially_shipped'
            ? 'Order partially shipped successfully'
            : 'Order shipped successfully',
        order: {
          id: order.id,
          orderNumber: order.orderNumber,
          status: order.status,
          fulfillmentStatus: order.fulfillmentStatus,
          trackingNumber: order.trackingNumber,
          ...(Array.isArray(order.items)
            ? {
                items: order.items.map((item) => ({
                  id: item.id,
                  sku: item.sku,
                  quantity: item.quantity,
                  shippedQuantity: item.shippedQuantity ?? 0,
                })),
              }
            : {}),
        },
      };
    },
  },

  {
    name: 'cancel_order',
    description: 'Cancel an order. Only pending or confirmed orders can be cancelled.',
    inputSchema: {
      orderId: z.string().min(1).describe('Order ID (UUID)'),
    },
    permission: 'delete',
    handler: async ({ commerce, params, allowApply }) => {
      const { orderId } = params;

      if (!allowApply) {
        return {
          success: false,
          error: 'Cancel operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldCancel: { orderId },
        };
      }

      const order = await commerce.orders.cancel(orderId);

      return {
        success: true,
        message: 'Order cancelled successfully',
        order: {
          id: order.id,
          orderNumber: order.orderNumber,
          status: order.status,
        },
      };
    },
  },

  {
    name: 'add_order_item',
    description: 'Add a line item to an existing order using exact-decimal unit pricing.',
    inputSchema: {
      orderId: z.string().min(1).describe('Order ID (UUID)'),
      sku: z.string().min(1).max(100).describe('Product SKU'),
      name: z.string().min(1).max(255).describe('Line item name'),
      quantity: z.number().int().positive().max(100000).describe('Item quantity'),
      unitPrice: z
        .union([positiveDecimalString, z.number().positive()])
        .describe('Unit price as exact decimal string (preferred) or positive number'),
      productId: z.string().uuid().optional().describe('Optional product UUID'),
      variantId: z.string().uuid().optional().describe('Optional product variant UUID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Add order item', params);
      }

      const item = await commerce.orders.addItem(params.orderId, {
        sku: params.sku,
        name: params.name,
        quantity: params.quantity,
        unitPriceExact: String(params.unitPrice),
        productId: params.productId,
        variantId: params.variantId,
      });

      return {
        success: true,
        message: 'Order item added successfully',
        item,
      };
    },
  },

  {
    name: 'remove_order_item',
    description:
      'Remove a line item from an existing order (optionally allowing overpayment via allowOverpayment).',
    inputSchema: {
      orderId: z.string().min(1).describe('Order ID (UUID)'),
      itemId: z.string().min(1).describe('Order item ID (UUID)'),
      allowOverpayment: z
        .boolean()
        .optional()
        .describe('Allow removing an item even when captured payments exceed the new order total'),
    },
    permission: 'delete',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Remove order item', params);
      }

      if (params.allowOverpayment !== undefined) {
        await commerce.orders.removeItemWith(params.orderId, params.itemId, {
          allowOverpayment: params.allowOverpayment,
        });
      } else {
        await commerce.orders.removeItem(params.orderId, params.itemId);
      }

      return {
        success: true,
        message: 'Order item removed successfully',
        orderId: params.orderId,
        itemId: params.itemId,
      };
    },
  },
];

export default orderTools;
