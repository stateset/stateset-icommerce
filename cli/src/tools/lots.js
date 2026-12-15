/**
 * Lot Tools Module
 *
 * MCP tool definitions for batch and lot tracking.
 */

import { z } from 'zod';
import { positiveDecimalString } from '../utils/decimal-schema.js';
import { applyRequired } from '../utils/apply-guard.js';

const withPolicyDomain = (policyDomain, tools) => tools.map((tool) => ({ policyDomain, ...tool }));

async function resolveLot(lotsApi, identifier) {
  return lotsApi.get(identifier) || lotsApi.getByNumber(identifier);
}

export const lotTools = withPolicyDomain('lots', [
  {
    name: 'list_lots',
    description: 'List lots.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const lots = await commerce.lots.list();
      return { success: true, count: lots.length, lots };
    },
  },
  {
    name: 'get_lot',
    description: 'Get a lot by ID or lot number.',
    inputSchema: {
      identifier: z.string().min(1).describe('Lot ID or lot number'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const lot = await resolveLot(commerce.lots, params.identifier);
      if (!lot) {
        return { success: false, error: 'Lot not found' };
      }
      return { success: true, lot };
    },
  },
  {
    name: 'create_lot',
    description: 'Create a lot.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
      quantityProduced: z
        .union([positiveDecimalString, z.number().positive()])
        .describe('Quantity produced'),
      lotNumber: z.string().min(1).optional().describe('Optional lot number'),
      productionDate: z.string().optional().describe('Production date in ISO 8601'),
      expirationDate: z.string().optional().describe('Expiration date in ISO 8601'),
      supplierLotNumber: z.string().min(1).optional().describe('Optional supplier lot number'),
      initialLocationId: z
        .number()
        .int()
        .positive()
        .optional()
        .describe('Warehouse receiving the initial stock; omit for pre-receipt registration'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create lot', params);
      }

      const lot = await commerce.lots.create({
        sku: params.sku,
        ...(typeof params.quantityProduced === 'string'
          ? { quantityProducedExact: params.quantityProduced }
          : { quantityProduced: params.quantityProduced }),
        lotNumber: params.lotNumber,
        productionDate: params.productionDate,
        expirationDate: params.expirationDate,
        supplierLotNumber: params.supplierLotNumber,
        initialLocationId: params.initialLocationId,
      });
      return { success: true, message: 'Lot created', lot };
    },
  },
  {
    name: 'list_active_lots',
    description: 'List active lots for a SKU.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const lots = await commerce.lots.getActiveLots(params.sku);
      return { success: true, count: lots.length, lots };
    },
  },
  {
    name: 'list_available_lots_for_sku',
    description: 'List available lots for a SKU in FIFO order.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const lots = await commerce.lots.getAvailableLotsForSku(params.sku);
      return { success: true, count: lots.length, lots };
    },
  },
  {
    name: 'quarantine_lot',
    description: 'Quarantine a lot.',
    inputSchema: {
      lotId: z.string().min(1).describe('Lot ID'),
      reason: z.string().min(1).max(2000).describe('Quarantine reason'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Quarantine lot', params);
      }

      const lot = await commerce.lots.quarantine(params.lotId, params.reason);
      return { success: true, message: 'Lot quarantined', lot };
    },
  },
  {
    name: 'release_lot_quarantine',
    description: 'Release a lot from quarantine.',
    inputSchema: {
      lotId: z.string().min(1).describe('Lot ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Release lot quarantine', params);
      }

      const lot = await commerce.lots.releaseQuarantine(params.lotId);
      return { success: true, message: 'Lot released from quarantine', lot };
    },
  },
  {
    name: 'list_expiring_lots',
    description: 'List lots expiring within a number of days.',
    inputSchema: {
      days: z.number().int().min(0).describe('Days until expiration'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const lots = await commerce.lots.getExpiringLots(params.days);
      return { success: true, count: lots.length, lots };
    },
  },
  {
    name: 'list_expired_lots',
    description: 'List expired lots.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const lots = await commerce.lots.getExpiredLots();
      return { success: true, count: lots.length, lots };
    },
  },
  {
    name: 'list_quarantined_lots',
    description: 'List quarantined lots.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const lots = await commerce.lots.getQuarantined();
      return { success: true, count: lots.length, lots };
    },
  },
  {
    name: 'count_lots',
    description: 'Count lots.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const count = await commerce.lots.count();
      return { success: true, count };
    },
  },
  {
    name: 'trace_lot',
    description:
      'Run full upstream and downstream traceability graph for a lot (recall and genealogy audit).',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const trace = await commerce.lots.trace(params.lotId);
      return { success: true, lotId: params.lotId, trace };
    },
  },
  {
    name: 'get_lot_certificates',
    description:
      'List quality and compliance certificates (COA, origin, organic) attached to a lot.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const certificates = await commerce.lots.getCertificates(params.lotId);
      return { success: true, lotId: params.lotId, count: certificates.length, certificates };
    },
  },
  {
    name: 'get_lot_locations',
    description: 'List warehouse locations currently holding stock of a lot.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const locations = await commerce.lots.getLocations(params.lotId);
      return { success: true, lotId: params.lotId, count: locations.length, locations };
    },
  },
  {
    name: 'get_lot_parents',
    description: 'List upstream parent lots that fed into a split or manufactured lot.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const parents = await commerce.lots.getParents(params.lotId);
      return { success: true, lotId: params.lotId, count: parents.length, parents };
    },
  },
  {
    name: 'get_lot_children',
    description: 'List downstream child lots derived from a lot.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const children = await commerce.lots.getChildren(params.lotId);
      return { success: true, lotId: params.lotId, count: children.length, children };
    },
  },
  {
    name: 'get_lot_transactions',
    description: 'List stock movement and consumption transactions recorded against a lot.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
      limit: z.number().int().min(1).max(200).optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const transactions = await commerce.lots.getTransactions(params.lotId, params.limit);
      return { success: true, lotId: params.lotId, count: transactions.length, transactions };
    },
  },
]);

export default lotTools;
