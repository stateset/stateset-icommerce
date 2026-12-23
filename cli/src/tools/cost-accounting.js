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
  {
    name: 'get_cost_layer',
    description: 'Get details of a single FIFO/LIFO inventory cost layer by ID.',
    inputSchema: {
      layerId: z.string().uuid().describe('Cost layer ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const layer = await commerce.costAccounting.getCostLayer(params.layerId);
      if (!layer) return { success: false, error: `Cost layer ${params.layerId} not found` };
      return { success: true, layer };
    },
  },
  {
    name: 'get_cost_adjustment',
    description: 'Get details of a single inventory cost adjustment by ID.',
    inputSchema: {
      adjustmentId: z.string().uuid().describe('Cost adjustment ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const adjustment = await commerce.costAccounting.getAdjustment(params.adjustmentId);
      if (!adjustment) {
        return { success: false, error: `Cost adjustment ${params.adjustmentId} not found` };
      }
      return { success: true, adjustment };
    },
  },
  {
    name: 'get_cost_rollup',
    description:
      'Get the latest BOM cost rollup (material, labor, overhead) for a manufactured SKU.',
    inputSchema: {
      sku: z.string().min(1).describe('Manufactured product SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const rollup = await commerce.costAccounting.getRollup(params.sku);
      if (!rollup) return { success: false, error: `No cost rollup found for SKU ${params.sku}` };
      return { success: true, rollup };
    },
  },
  {
    name: 'check_cost_accounting_books_close',
    description:
      'Run pre-close cost accounting reconciliation checks before closing a fiscal period.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const report = await commerce.costAccounting.closeBooksCheck();
      return { success: true, report };
    },
  },
  {
    name: 'create_cost_layer',
    description: 'Create a FIFO/LIFO inventory cost layer for a SKU.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
      quantity: positiveDecimalString.describe('Layer quantity (exact decimal string)'),
      unitCost: nonnegativeDecimalString.describe('Unit cost (exact decimal string)'),
      sourceType: z
        .enum(['purchase', 'production', 'transfer', 'adjustment', 'opening'])
        .optional()
        .describe('Source type (defaults to purchase)'),
      sourceId: z.string().uuid().optional().describe('Optional source record UUID'),
      lotId: z.string().uuid().optional().describe('Optional lot UUID'),
      locationId: z.number().int().optional().describe('Optional warehouse location ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create cost layer', params);
      }

      const layer = await commerce.costAccounting.createCostLayer({
        sku: params.sku,
        quantity: params.quantity,
        unitCost: params.unitCost,
        sourceType: params.sourceType ?? 'purchase',
        sourceId: params.sourceId,
        lotId: params.lotId,
        locationId: params.locationId,
      });
      return { success: true, message: 'Cost layer created', layer };
    },
  },
  {
    name: 'record_cost_variance',
    description: 'Record a standard vs. actual cost variance for a SKU.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
      varianceType: z
        .enum(['purchase', 'material', 'labor', 'overhead', 'efficiency', 'volume'])
        .describe('Variance category'),
      standardCost: nonnegativeDecimalString.describe('Standard unit cost (exact decimal string)'),
      actualCost: nonnegativeDecimalString.describe('Actual unit cost (exact decimal string)'),
      quantity: positiveDecimalString.describe('Quantity affected (exact decimal string)'),
      referenceType: z.string().max(100).optional().describe('Optional reference entity type'),
      referenceId: z.string().uuid().optional().describe('Optional reference entity UUID'),
      notes: z.string().max(2000).optional().describe('Optional notes'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Record cost variance', params);
      }

      const variance = await commerce.costAccounting.recordVariance({
        sku: params.sku,
        varianceType: params.varianceType,
        standardCost: params.standardCost,
        actualCost: params.actualCost,
        quantity: params.quantity,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
        notes: params.notes,
      });
      return { success: true, message: 'Cost variance recorded', variance };
    },
  },
  {
    name: 'create_cost_adjustment',
    description: 'Create a pending inventory cost adjustment for approval.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
      adjustmentType: z
        .enum(['standard_cost_update', 'revaluation', 'write_off', 'correction'])
        .describe('Adjustment type'),
      newCost: nonnegativeDecimalString.describe('Proposed new unit cost (exact decimal string)'),
      reason: z.string().min(1).max(2000).describe('Reason for the adjustment'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply, actorId }) => {
      if (!allowApply) {
        return applyRequired('Create cost adjustment', params);
      }

      const adjustment = await commerce.costAccounting.createAdjustment({
        sku: params.sku,
        adjustmentType: params.adjustmentType,
        newCost: params.newCost,
        reason: params.reason,
        createdBy: actorId || undefined,
      });
      return { success: true, message: 'Cost adjustment created', adjustment };
    },
  },
  {
    name: 'approve_cost_adjustment',
    description:
      'Approve a pending inventory cost adjustment (enforces maker-checker in strict mode).',
    inputSchema: {
      adjustmentId: z.string().uuid().describe('Cost adjustment ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply, actorId }) => {
      if (!allowApply) {
        return applyRequired('Approve cost adjustment', params);
      }
      if (!actorId) {
        return {
          success: false,
          error: 'Configure --actor (STATESET_ERP_ACTOR) for cost adjustment approver identity',
        };
      }

      const adjustment = await commerce.costAccounting.approveAdjustment(
        params.adjustmentId,
        actorId,
      );
      return { success: true, message: 'Cost adjustment approved', adjustment };
    },
  },
  {
    name: 'apply_cost_adjustment',
    description: 'Apply an approved inventory cost adjustment to the item cost master and layers.',
    inputSchema: {
      adjustmentId: z.string().uuid().describe('Cost adjustment ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Apply cost adjustment', params);
      }

      const adjustment = await commerce.costAccounting.applyAdjustment(params.adjustmentId);
      return { success: true, message: 'Cost adjustment applied', adjustment };
    },
  },
  {
    name: 'reject_cost_adjustment',
    description: 'Reject a pending or approved inventory cost adjustment before it is applied.',
    inputSchema: {
      adjustmentId: z.string().uuid().describe('Cost adjustment ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Reject cost adjustment', params);
      }

      const adjustment = await commerce.costAccounting.rejectAdjustment(params.adjustmentId);
      return { success: true, message: 'Cost adjustment rejected', adjustment };
    },
  },
  {
    name: 'calculate_cost_rollup',
    description:
      'Calculate and record a standard cost rollup (optionally from an active BOM) for a SKU.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU to roll up'),
      bomId: z.string().uuid().optional().describe('Optional manufacturing BOM UUID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Calculate cost rollup', params);
      }

      const rollup = await commerce.costAccounting.calculateRollup(params.sku, params.bomId);
      return { success: true, message: 'Cost rollup calculated', rollup };
    },
  },
]);

export default costAccountingTools;
