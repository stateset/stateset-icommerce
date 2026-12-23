/**
 * Invoice Tools Module
 *
 * MCP tool definitions for invoice creation, sending, and payment recording.
 * Modularized from mcp-server.js for better maintainability.
 */

import { z } from 'zod';
import { positiveDecimalString, nonnegativeDecimalString } from '../utils/decimal-schema.js';
import { applyRequired } from '../utils/apply-guard.js';

const invoiceItemSchema = z
  .object({
    description: z.string().min(1),
    quantity: positiveDecimalString,
    unitPrice: nonnegativeDecimalString.optional(),
    unitPriceExact: nonnegativeDecimalString.optional(),
    sku: z.string().optional(),
  })
  .refine(
    (item) => item.unitPrice !== undefined || item.unitPriceExact !== undefined,
    'A decimal unit price is required',
  );

export function parseInvoiceItems(encoded) {
  let items;
  try {
    items = JSON.parse(encoded);
  } catch (error) {
    throw new Error(
      `Invalid items JSON: ${error.message}. Expected format: [{"description":"X","quantity":"1","unitPrice":"10.00"}]`,
    );
  }
  const parsed = z.array(invoiceItemSchema).safeParse(items);
  if (!parsed.success) throw new Error(`Invalid invoice items: ${parsed.error.message}`);
  return parsed.data;
}

/**
 * Invoice tool definitions
 */
export const invoiceTools = [
  {
    name: 'list_invoices',
    description: 'List all invoices.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const invoices = await commerce.invoices.list();
      const count = await commerce.invoices.count();
      return { success: true, count, invoices };
    },
  },

  {
    name: 'get_invoice',
    description: 'Get an invoice by ID.',
    inputSchema: {
      invoiceId: z.string().min(1).describe('Invoice ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const invoice = await commerce.invoices.get(params.invoiceId);
      if (!invoice) {
        return { success: false, error: 'Invoice not found' };
      }
      return { success: true, invoice };
    },
  },

  {
    name: 'create_invoice',
    description: 'Create an invoice for a customer.',
    inputSchema: {
      customerId: z.string().min(1).describe('Customer ID'),
      orderId: z.string().optional().describe('Order ID'),
      items: z
        .string()
        .min(1)
        .describe('JSON array: [{"description":"X","quantity":"1","unitPrice":"10.00"}]'),
      currency: z.string().length(3).optional().describe('Invoice currency'),
      dueDate: z.string().max(30).optional().describe('Due date ISO'),
      notes: z.string().max(1000).optional().describe('Notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create invoice', params);
      }

      let items;
      try {
        items = parseInvoiceItems(params.items);
      } catch (error) {
        return { success: false, error: error.message };
      }
      const invoice = await commerce.invoices.create({
        customerId: params.customerId,
        orderId: params.orderId,
        items,
        currency: params.currency,
        dueDate: params.dueDate,
        notes: params.notes,
      });
      return { success: true, message: 'Invoice created', invoice };
    },
  },

  {
    name: 'send_invoice',
    description: 'Send an invoice to the customer.',
    inputSchema: {
      invoiceId: z.string().min(1).describe('Invoice ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { invoiceId } = params;
      if (!allowApply) {
        return applyRequired('Send invoice', params);
      }

      const invoice = await commerce.invoices.send(invoiceId);
      return { success: true, message: 'Invoice sent', invoice };
    },
  },

  {
    name: 'void_invoice',
    description: 'Void an invoice so it can no longer be paid or collected.',
    inputSchema: {
      invoiceId: z.string().min(1).describe('Invoice ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Void invoice', params);
      }

      const invoice = await commerce.invoices.void(params.invoiceId);
      return { success: true, message: 'Invoice voided', invoice };
    },
  },

  {
    name: 'record_invoice_payment',
    description: 'Record payment on an invoice.',
    inputSchema: {
      invoiceId: z.string().min(1).describe('Invoice ID'),
      paymentId: z.string().uuid().optional().describe('Stable UUID for safe payment retries'),
      amount: positiveDecimalString.describe('Amount paid'),
      paymentMethod: z.string().max(50).optional().describe('Payment method'),
      reference: z.string().max(100).optional().describe('Check/reference number'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Record payment', params);
      }

      const invoice = await commerce.invoices.recordPayment(params.invoiceId, {
        amount: params.amount,
        paymentId: params.paymentId,
        paymentMethod: params.paymentMethod,
        reference: params.reference,
      });
      return { success: true, message: 'Payment recorded', invoice };
    },
  },

  {
    name: 'get_overdue_invoices',
    description: 'Get all overdue invoices.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const invoices = await commerce.invoices.getOverdue();
      return { success: true, count: invoices.length, overdueInvoices: invoices };
    },
  },

  {
    name: 'update_invoice',
    description: 'Update mutable fields on a draft invoice.',
    inputSchema: {
      invoiceId: z.string().uuid().describe('Invoice ID'),
      dueDate: z.string().datetime().optional().describe('Due date (ISO 8601)'),
      paymentTerms: z.string().max(100).optional().describe('Payment terms'),
      billingName: z.string().max(200).optional().describe('Billing name'),
      billingEmail: z.string().email().optional().describe('Billing email'),
      billingAddress: z.string().max(500).optional().describe('Billing street address'),
      billingCity: z.string().max(100).optional().describe('Billing city'),
      billingState: z.string().max(100).optional().describe('Billing state/province'),
      billingPostalCode: z.string().max(40).optional().describe('Billing postal code'),
      billingCountry: z.string().max(100).optional().describe('Billing country'),
      discountAmount: nonnegativeDecimalString
        .optional()
        .describe('Discount amount (exact decimal string)'),
      discountPercent: nonnegativeDecimalString
        .optional()
        .describe('Discount percentage (exact decimal string)'),
      taxAmount: nonnegativeDecimalString.optional().describe('Tax amount (exact decimal string)'),
      taxRate: nonnegativeDecimalString.optional().describe('Tax rate (exact decimal string)'),
      shippingAmount: nonnegativeDecimalString
        .optional()
        .describe('Shipping amount (exact decimal string)'),
      poNumber: z.string().max(100).optional().describe('Customer PO number'),
      notes: z.string().max(2000).optional().describe('Invoice notes'),
      terms: z.string().max(2000).optional().describe('Invoice terms'),
      footer: z.string().max(1000).optional().describe('Invoice footer'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update invoice', params);
      }
      const { invoiceId, ...update } = params;
      const invoice = await commerce.invoices.update(invoiceId, update);
      return { success: true, message: 'Invoice updated', invoice };
    },
  },

  {
    name: 'mark_invoice_viewed',
    description: 'Mark a sent invoice as viewed by the customer.',
    inputSchema: {
      invoiceId: z.string().uuid().describe('Invoice ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Mark invoice viewed', params);
      }
      const invoice = await commerce.invoices.markViewed(params.invoiceId);
      return { success: true, message: 'Invoice marked viewed', invoice };
    },
  },

  {
    name: 'dispute_invoice',
    description: 'Mark an invoice as disputed.',
    inputSchema: {
      invoiceId: z.string().uuid().describe('Invoice ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Dispute invoice', params);
      }
      const invoice = await commerce.invoices.dispute(params.invoiceId);
      return { success: true, message: 'Invoice disputed', invoice };
    },
  },

  {
    name: 'write_off_invoice',
    description:
      'Write off the remaining open receivable balance of an invoice as uncollectible bad debt.',
    inputSchema: {
      invoiceId: z.string().uuid().describe('Invoice ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Write off invoice', params);
      }
      const invoice = await commerce.invoices.writeOff(params.invoiceId);
      return { success: true, message: 'Invoice written off', invoice };
    },
  },

  {
    name: 'add_invoice_item',
    description: 'Add a line item to a draft invoice.',
    inputSchema: {
      invoiceId: z.string().uuid().describe('Invoice ID'),
      description: z.string().min(1).describe('Line item description'),
      quantity: positiveDecimalString.describe('Item quantity'),
      unitPrice: nonnegativeDecimalString.describe('Unit price (exact decimal string)'),
      sku: z.string().max(100).optional().describe('SKU'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Add invoice item', params);
      }
      const item = await commerce.invoices.addItem(params.invoiceId, {
        description: params.description,
        quantity: params.quantity,
        unitPrice: params.unitPrice,
        sku: params.sku,
      });
      return { success: true, message: 'Invoice item added', item };
    },
  },

  {
    name: 'update_invoice_item',
    description: 'Update a line item on a draft invoice.',
    inputSchema: {
      itemId: z.string().uuid().describe('Invoice line item ID'),
      description: z.string().min(1).describe('Updated line item description'),
      quantity: positiveDecimalString.describe('Updated item quantity'),
      unitPrice: nonnegativeDecimalString.describe('Updated unit price (exact decimal string)'),
      sku: z.string().max(100).optional().describe('Updated SKU'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update invoice item', params);
      }
      const item = await commerce.invoices.updateItem(params.itemId, {
        description: params.description,
        quantity: params.quantity,
        unitPrice: params.unitPrice,
        sku: params.sku,
      });
      return { success: true, message: 'Invoice item updated', item };
    },
  },

  {
    name: 'remove_invoice_item',
    description: 'Remove a line item from a draft invoice.',
    inputSchema: {
      itemId: z.string().uuid().describe('Invoice line item ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Remove invoice item', params);
      }
      await commerce.invoices.removeItem(params.itemId);
      return { success: true, message: 'Invoice item removed', itemId: params.itemId };
    },
  },

  {
    name: 'recalculate_invoice',
    description: 'Recalculate totals and balance due on an invoice from its line items.',
    inputSchema: {
      invoiceId: z.string().uuid().describe('Invoice ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Recalculate invoice', params);
      }
      const invoice = await commerce.invoices.recalculate(params.invoiceId);
      return { success: true, message: 'Invoice recalculated', invoice };
    },
  },
];

export default invoiceTools;
