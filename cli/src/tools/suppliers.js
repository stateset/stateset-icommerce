/**
 * Supplier & Purchase Order Tools Module
 *
 * MCP tool definitions for supplier management and purchase order operations.
 * Modularized from mcp-server.js for better maintainability.
 */

import { z } from 'zod';
import { applyRequired } from '../utils/apply-guard.js';
const exactCost = z
  .string()
  .max(25)
  .regex(/^(0|[1-9]\d{0,17})(\.\d{1,6})?$/);
const exactPositiveDecimal = exactCost.refine(
  (value) => /[1-9]/.test(value),
  'Value must be positive',
);
const paymentTermsSchema = z.enum([
  'due_on_receipt',
  'net15',
  'net30',
  'net45',
  'net60',
  'net90',
  '2_10_net_30',
  'prepaid',
  'cash_on_delivery',
  'letter_of_credit',
]);
const purchaseLines = z
  .array(
    z
      .object({
        sku: z.string().min(1).max(64),
        name: z.string().min(1).max(255),
        quantity: z.number().int().positive().max(1000000),
        unitCostExact: exactCost,
      })
      .strict(),
  )
  .min(1)
  .max(100);

export function parsePurchaseLines(items) {
  return purchaseLines.parse(JSON.parse(items));
}

/**
 * Supplier tool definitions
 */
export const supplierTools = [
  {
    name: 'list_suppliers',
    description: 'List all suppliers.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const suppliers = await commerce.purchaseOrders.listSuppliers();
      return { success: true, count: suppliers.length, suppliers };
    },
  },

  {
    name: 'get_supplier',
    description: 'Get a supplier by ID.',
    inputSchema: {
      supplierId: z.string().min(1).describe('Supplier ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const supplier = await commerce.purchaseOrders.getSupplier(params.supplierId);
      if (!supplier) {
        return { success: false, error: 'Supplier not found' };
      }
      return { success: true, supplier };
    },
  },

  {
    name: 'create_supplier',
    description: 'Create a new supplier.',
    inputSchema: {
      name: z.string().min(1).max(255).describe('Supplier name'),
      email: z.string().email().optional().describe('Contact email'),
      phone: z.string().max(30).optional().describe('Phone number'),
      address: z.string().max(500).optional().describe('Address'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create supplier', params);
      }

      const supplier = await commerce.purchaseOrders.createSupplier({
        name: params.name,
        email: params.email,
        phone: params.phone,
        address: params.address,
      });
      return { success: true, message: 'Supplier created', supplier };
    },
  },

  {
    name: 'list_purchase_orders',
    description:
      'List purchase orders, optionally filtered by supplier, status, date range or total.',
    inputSchema: {
      supplierId: z.string().min(1).optional().describe('Filter by supplier ID'),
      status: z.string().min(1).optional().describe('Filter by status'),
      fromDate: z
        .string()
        .min(1)
        .optional()
        .describe('Inclusive lower bound on order date (RFC 3339)'),
      toDate: z
        .string()
        .min(1)
        .optional()
        .describe('Inclusive upper bound on order date (RFC 3339)'),
      minTotal: z.string().min(1).optional().describe('Minimum order total (exact decimal string)'),
      maxTotal: z.string().min(1).optional().describe('Maximum order total (exact decimal string)'),
      limit: z
        .number()
        .int()
        .positive()
        .optional()
        .describe('Maximum results (server default 500, cap 1000)'),
      offset: z.number().int().min(0).optional().describe('Results to skip'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const filter = {
        supplierId: params.supplierId,
        status: params.status,
        fromDate: params.fromDate,
        toDate: params.toDate,
        minTotal: params.minTotal,
        maxTotal: params.maxTotal,
        limit: params.limit,
        offset: params.offset,
      };
      const purchaseOrders = await commerce.purchaseOrders.list(filter);
      const count = await commerce.purchaseOrders.count();
      return { success: true, count, purchaseOrders };
    },
  },

  {
    name: 'get_purchase_order',
    description: 'Get a purchase order by ID.',
    inputSchema: {
      purchaseOrderId: z.string().min(1).describe('Purchase order ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const purchaseOrder = await commerce.purchaseOrders.get(params.purchaseOrderId);
      if (!purchaseOrder) {
        return { success: false, error: 'Purchase order not found' };
      }
      return { success: true, purchaseOrder };
    },
  },

  {
    name: 'create_purchase_order',
    description: 'Create a purchase order to a supplier.',
    inputSchema: {
      supplierId: z.string().min(1).describe('Supplier ID'),
      items: z
        .string()
        .min(1)
        .max(65536)
        .describe(
          'JSON array with exact money: [{"sku":"X","name":"Y","quantity":10,"unitCostExact":"5.00"}]',
        ),
      notes: z.string().optional().describe('Notes'),
      currency: z
        .enum(['USD', 'EUR', 'GBP'])
        .optional()
        .describe('Ledger currency; defaults to supplier currency'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create PO', params);
      }

      let items;
      try {
        items = parsePurchaseLines(params.items);
      } catch (err) {
        return {
          success: false,
          error: `Invalid items JSON: ${err.message}. Expected format: [{"sku":"X","name":"Y","quantity":10,"unitCostExact":"5.00"}]`,
        };
      }
      const po = await commerce.purchaseOrders.create({
        supplierId: params.supplierId,
        items,
        notes: params.notes,
        currency: params.currency,
      });
      return { success: true, message: 'PO created', purchaseOrder: po };
    },
  },

  {
    name: 'submit_purchase_order',
    description: 'Submit a purchase order for approval.',
    inputSchema: {
      purchaseOrderId: z.string().min(1).describe('PO ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Submit PO', params);
      }

      const po = await commerce.purchaseOrders.submit(params.purchaseOrderId);
      return { success: true, message: 'PO submitted', purchaseOrder: po };
    },
  },

  {
    name: 'approve_purchase_order',
    description: 'Approve a purchase order.',
    inputSchema: {
      purchaseOrderId: z.string().min(1).describe('PO ID'),
      approvedBy: z.string().min(1).describe('Approver name'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { purchaseOrderId, approvedBy } = params;
      if (!allowApply) {
        return applyRequired('Approve PO', params);
      }

      const po = await commerce.purchaseOrders.approve(purchaseOrderId, approvedBy);
      return { success: true, message: 'PO approved', purchaseOrder: po };
    },
  },

  {
    name: 'send_purchase_order',
    description: 'Send a PO to the supplier.',
    inputSchema: {
      purchaseOrderId: z.string().min(1).describe('PO ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { purchaseOrderId } = params;
      if (!allowApply) {
        return applyRequired('Send PO', params);
      }

      const po = await commerce.purchaseOrders.send(purchaseOrderId);
      return { success: true, message: 'PO sent to supplier', purchaseOrder: po };
    },
  },

  {
    name: 'cancel_purchase_order',
    description: 'Cancel a purchase order.',
    inputSchema: {
      purchaseOrderId: z.string().min(1).describe('PO ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Cancel PO', params);
      }

      const po = await commerce.purchaseOrders.cancel(params.purchaseOrderId);
      return { success: true, message: 'PO cancelled', purchaseOrder: po };
    },
  },
  {
    name: 'get_purchase_order_items',
    description:
      'Read persisted purchase-order lines with exact costs and ordered/received quantities.',
    inputSchema: { purchaseOrderId: z.string().uuid().describe('PO ID') },
    permission: 'read',
    handler: async ({ commerce, params }) => ({
      success: true,
      items: await commerce.purchaseOrders.getItems(params.purchaseOrderId),
    }),
  },
  {
    name: 'receive_purchase_order',
    description:
      'Receive exact quantities against sent PO lines into an explicit warehouse location. PO quantities, receipt documents, and inventory stock are posted atomically.',
    inputSchema: {
      purchaseOrderId: z.string().uuid().describe('PO ID'),
      warehouseId: z.number().int().positive().describe('Receiving warehouse ID'),
      receivingLocationId: z
        .number()
        .int()
        .positive()
        .describe('Active receiving location in that warehouse'),
      items: z
        .array(
          z
            .object({
              itemId: z.string().uuid(),
              quantityReceivedExact: exactCost.refine(
                (value) => /[1-9]/.test(value),
                'Received quantity must be positive',
              ),
            })
            .strict(),
        )
        .min(1)
        .max(100),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) return applyRequired('Receive PO quantities and post stock', params);
      return {
        success: true,
        purchaseOrder: await commerce.purchaseOrders.receive(
          params.purchaseOrderId,
          params.items,
          params.warehouseId,
          params.receivingLocationId,
        ),
      };
    },
  },
  {
    name: 'update_supplier',
    description: 'Update supplier contact details, payment terms, currency, lead time, or status.',
    inputSchema: {
      supplierId: z.string().uuid().describe('Supplier ID'),
      name: z.string().min(1).max(255).optional().describe('Updated supplier name'),
      contactName: z.string().max(255).optional().describe('Primary contact name'),
      email: z.string().email().optional().describe('Contact email'),
      phone: z.string().max(30).optional().describe('Phone number'),
      website: z.string().max(500).optional().describe('Website URL'),
      address: z.string().max(500).optional().describe('Street address'),
      city: z.string().max(100).optional().describe('City'),
      state: z.string().max(100).optional().describe('State or province'),
      postalCode: z.string().max(30).optional().describe('Postal code'),
      country: z.string().max(100).optional().describe('Country'),
      taxId: z.string().max(100).optional().describe('Tax identifier'),
      paymentTerms: paymentTermsSchema.optional().describe('Default payment terms'),
      currency: z.string().length(3).optional().describe('ISO 4217 currency code'),
      leadTimeDays: z.number().int().min(0).max(3650).optional().describe('Lead time in days'),
      minimumOrder: exactCost.optional().describe('Exact decimal minimum order amount'),
      isActive: z.boolean().optional().describe('Whether supplier is active'),
      notes: z.string().max(2000).optional().describe('Supplier notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update supplier', params);
      }

      const supplier = await commerce.purchaseOrders.updateSupplier(params.supplierId, {
        name: params.name,
        contactName: params.contactName,
        email: params.email,
        phone: params.phone,
        website: params.website,
        address: params.address,
        city: params.city,
        state: params.state,
        postalCode: params.postalCode,
        country: params.country,
        taxId: params.taxId,
        paymentTerms: params.paymentTerms,
        currency: params.currency,
        leadTimeDays: params.leadTimeDays,
        minimumOrder: params.minimumOrder,
        isActive: params.isActive,
        notes: params.notes,
      });
      return { success: true, message: 'Supplier updated', supplier };
    },
  },
  {
    name: 'update_purchase_order',
    description:
      'Update purchase order shipping address, expected delivery date, charges, payment terms, or notes.',
    inputSchema: {
      purchaseOrderId: z.string().uuid().describe('Purchase order ID'),
      expectedDate: z
        .string()
        .datetime({ offset: true })
        .optional()
        .describe('Expected delivery date (RFC 3339)'),
      shipToAddress: z.string().max(500).optional().describe('Ship-to street address'),
      shipToCity: z.string().max(100).optional().describe('Ship-to city'),
      shipToState: z.string().max(100).optional().describe('Ship-to state'),
      shipToPostalCode: z.string().max(30).optional().describe('Ship-to postal code'),
      shipToCountry: z.string().max(100).optional().describe('Ship-to country'),
      paymentTerms: paymentTermsSchema.optional().describe('Payment terms'),
      taxAmount: exactCost.optional().describe('Exact decimal tax amount'),
      shippingCost: exactCost.optional().describe('Exact decimal shipping cost'),
      discountAmount: exactCost.optional().describe('Exact decimal discount amount'),
      notes: z.string().max(2000).optional().describe('Internal notes'),
      supplierNotes: z.string().max(2000).optional().describe('Supplier-facing notes'),
      supplierReference: z.string().max(255).optional().describe('Supplier reference number'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update purchase order', params);
      }

      const po = await commerce.purchaseOrders.update(params.purchaseOrderId, {
        expectedDate: params.expectedDate,
        shipToAddress: params.shipToAddress,
        shipToCity: params.shipToCity,
        shipToState: params.shipToState,
        shipToPostalCode: params.shipToPostalCode,
        shipToCountry: params.shipToCountry,
        paymentTerms: params.paymentTerms,
        taxAmount: params.taxAmount,
        shippingCost: params.shippingCost,
        discountAmount: params.discountAmount,
        notes: params.notes,
        supplierNotes: params.supplierNotes,
        supplierReference: params.supplierReference,
      });
      return { success: true, message: 'Purchase order updated', purchaseOrder: po };
    },
  },
  {
    name: 'acknowledge_purchase_order',
    description:
      'Record supplier acknowledgement of a sent purchase order with an optional supplier reference.',
    inputSchema: {
      purchaseOrderId: z.string().uuid().describe('Purchase order ID'),
      supplierReference: z
        .string()
        .min(1)
        .max(255)
        .optional()
        .describe('Supplier confirmation or order reference'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Acknowledge purchase order', params);
      }

      const po = await commerce.purchaseOrders.acknowledge(
        params.purchaseOrderId,
        params.supplierReference,
      );
      return { success: true, message: 'Purchase order acknowledged', purchaseOrder: po };
    },
  },
  {
    name: 'hold_purchase_order',
    description: 'Place an open purchase order on hold.',
    inputSchema: {
      purchaseOrderId: z.string().uuid().describe('Purchase order ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Hold purchase order', params);
      }

      const po = await commerce.purchaseOrders.hold(params.purchaseOrderId);
      return { success: true, message: 'Purchase order placed on hold', purchaseOrder: po };
    },
  },
  {
    name: 'complete_purchase_order',
    description: 'Mark a received purchase order as completed.',
    inputSchema: {
      purchaseOrderId: z.string().uuid().describe('Purchase order ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Complete purchase order', params);
      }

      const po = await commerce.purchaseOrders.complete(params.purchaseOrderId);
      return { success: true, message: 'Purchase order completed', purchaseOrder: po };
    },
  },
  {
    name: 'add_purchase_order_item',
    description: 'Add a line item to an editable draft or pending-approval purchase order.',
    inputSchema: {
      purchaseOrderId: z.string().uuid().describe('Purchase order ID'),
      sku: z.string().min(1).max(64).describe('Item SKU'),
      name: z.string().min(1).max(255).describe('Item name'),
      quantity: exactPositiveDecimal.describe('Exact decimal quantity to order'),
      unitCost: exactCost.describe('Exact decimal unit cost'),
      supplierSku: z.string().max(64).optional().describe('Supplier SKU'),
      unitOfMeasure: z.string().max(32).optional().describe('Unit of measure'),
      taxAmount: exactCost.optional().describe('Exact decimal line tax amount'),
      discountAmount: exactCost.optional().describe('Exact decimal line discount amount'),
      expectedDate: z
        .string()
        .datetime({ offset: true })
        .optional()
        .describe('Line expected date (RFC 3339)'),
      notes: z.string().max(1000).optional().describe('Line item notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Add purchase order item', params);
      }

      const item = await commerce.purchaseOrders.addItem(params.purchaseOrderId, {
        sku: params.sku,
        name: params.name,
        quantityExact: params.quantity,
        unitCostExact: params.unitCost,
      });
      return { success: true, message: 'Purchase order item added', item };
    },
  },
  {
    name: 'update_purchase_order_item',
    description: 'Update an existing line item on an editable purchase order.',
    inputSchema: {
      itemId: z.string().uuid().describe('Purchase order item ID'),
      sku: z.string().min(1).max(64).describe('Updated SKU'),
      name: z.string().min(1).max(255).describe('Updated item name'),
      quantity: exactPositiveDecimal.describe('Updated exact decimal quantity'),
      unitCost: exactCost.describe('Updated exact decimal unit cost'),
      supplierSku: z.string().max(64).optional().describe('Supplier SKU'),
      unitOfMeasure: z.string().max(32).optional().describe('Unit of measure'),
      taxAmount: exactCost.optional().describe('Exact decimal line tax amount'),
      discountAmount: exactCost.optional().describe('Exact decimal line discount amount'),
      expectedDate: z
        .string()
        .datetime({ offset: true })
        .optional()
        .describe('Line expected date (RFC 3339)'),
      notes: z.string().max(1000).optional().describe('Line item notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update purchase order item', params);
      }

      const item = await commerce.purchaseOrders.updateItem(params.itemId, {
        sku: params.sku,
        name: params.name,
        quantityExact: params.quantity,
        unitCostExact: params.unitCost,
      });
      return { success: true, message: 'Purchase order item updated', item };
    },
  },
  {
    name: 'remove_purchase_order_item',
    description: 'Remove a line item from an editable draft or pending-approval purchase order.',
    inputSchema: {
      itemId: z.string().uuid().describe('Purchase order item ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Remove purchase order item', params);
      }

      await commerce.purchaseOrders.removeItem(params.itemId);
      return { success: true, message: 'Purchase order item removed', itemId: params.itemId };
    },
  },
];

export default supplierTools;
