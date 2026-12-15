/**
 * Cost Accounting Tools Module
 *
 * MCP tool definitions for item costing and inventory valuation.
 */

import { z } from 'zod';
import { positiveDecimalString, nonnegativeDecimalString } from '../utils/decimal-schema.js';
import { applyRequired } from '../utils/apply-guard.js';

const withPolicyDomain = (policyDomain, tools) => tools.map((tool) => ({ policyDomain, ...tool }));

export const costAccountingTools = withPolicyDomain('cost_accounting', [
  {
    name: 'list_item_costs',
    description: 'List item costs.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const itemCosts = await commerce.costAccounting.listItemCosts();
      return { success: true, count: itemCosts.length, itemCosts };
    },
  },
  {
    name: 'get_item_cost',
    description: 'Get item cost for a SKU.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const itemCost = await commerce.costAccounting.getItemCost(params.sku);
      if (!itemCost) {
        return { success: false, error: 'Item cost not found' };
      }
      return { success: true, itemCost };
    },
  },
  {
    name: 'set_item_cost',
    description: 'Set item cost inputs for a SKU.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
      costMethod: z.string().min(1).optional().describe('Costing method'),
      standardCost: positiveDecimalString.optional().describe('Standard cost'),
      materialCost: nonnegativeDecimalString.optional().describe('Material cost'),
      laborCost: nonnegativeDecimalString.optional().describe('Labor cost'),
      overheadCost: nonnegativeDecimalString.optional().describe('Overhead cost'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Set item cost', params);
      }

      const itemCost = await commerce.costAccounting.setItemCost({
        sku: params.sku,
        costMethod: params.costMethod,
        standardCost: params.standardCost,
        materialCost: params.materialCost,
        laborCost: params.laborCost,
        overheadCost: params.overheadCost,
      });
      return { success: true, message: 'Item cost updated', itemCost };
    },
  },
  {
    name: 'update_average_item_cost',
    description: 'Update average cost for a SKU from a quantity and unit cost.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
      quantity: positiveDecimalString.describe('Quantity'),
      unitCost: positiveDecimalString.describe('Unit cost'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update average item cost', params);
      }

      const itemCost = await commerce.costAccounting.updateAverageCost(
        params.sku,
        params.quantity,
        params.unitCost,
      );
      return { success: true, message: 'Average item cost updated', itemCost };
    },
  },
  {
    name: 'get_total_inventory_value',
    description: 'Get total inventory value.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const totalInventoryValue = await commerce.costAccounting.getTotalInventoryValue();
      return { success: true, totalInventoryValue };
    },
  },
  {
    name: 'list_cost_layers',
    description: 'List FIFO/LIFO inventory cost layers with optional SKU and pagination filters.',
    inputSchema: {
      sku: z.string().min(1).optional().describe('Filter by SKU'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const layers = await commerce.costAccounting.listCostLayers(params);
      return { success: true, count: layers.length, layers };
    },
  },
  {
    name: 'list_cost_transactions',
    description: 'List cost accounting transactions (receipts, issues, COGS, revaluations).',
    inputSchema: {
      sku: z.string().min(1).optional().describe('Filter by SKU'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const transactions = await commerce.costAccounting.listCostTransactions(params);
      return { success: true, count: transactions.length, transactions };
    },
  },
  {
    name: 'list_cost_variances',
    description:
      'List standard vs. actual cost variances with optional SKU and pagination filters.',
    inputSchema: {
      sku: z.string().min(1).optional().describe('Filter by SKU'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const variances = await commerce.costAccounting.listVariances(params);
      return { success: true, count: variances.length, variances };
    },
  },
  {
    name: 'get_cost_variance_summary',
    description: 'Get total cost variance summary over an ISO 8601 date range.',
    inputSchema: {
      from: z.string().datetime().describe('Start timestamp (ISO 8601)'),
      to: z.string().datetime().describe('End timestamp (ISO 8601)'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const totalVariance = await commerce.costAccounting.getVarianceSummary(
        params.from,
        params.to,
      );
      return { success: true, from: params.from, to: params.to, totalVariance };
    },
  },
  {
    name: 'list_cost_adjustments',
    description:
      'List inventory cost adjustments with optional SKU, status, and pagination filters.',
    inputSchema: {
      sku: z.string().min(1).optional().describe('Filter by SKU'),
      status: z.string().optional().describe('Filter by adjustment status'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const adjustments = await commerce.costAccounting.listAdjustments(params);
      return { success: true, count: adjustments.length, adjustments };
    },
  },
]);

export default costAccountingTools;
