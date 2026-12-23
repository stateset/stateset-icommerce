/**
 * Lot Tools Module
 *
 * MCP tool definitions for batch and lot tracking.
 */

import { z } from 'zod';
import {
  decimalString,
  nonnegativeDecimalString,
  positiveDecimalString,
} from '../utils/decimal-schema.js';
import { applyRequired } from '../utils/apply-guard.js';

const nonZeroDecimalString = decimalString.refine(
  (value) => /[1-9]/.test(value),
  'Must be non-zero',
);

const lotStatusSchema = z.enum([
  'active',
  'quarantine',
  'expired',
  'consumed',
  'on_hold',
  'recalled',
  'scrapped',
]);

const certificateTypeSchema = z.enum([
  'coa',
  'coc',
  'msds',
  'sds',
  'test_report',
  'inspection_report',
  'country_of_origin',
  'other',
]);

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
    name: 'update_lot',
    description: 'Update mutable metadata, status, cost, or expiration dates on an existing lot.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
      status: lotStatusSchema.optional().describe('Updated lot status'),
      expirationDate: z.string().optional().describe('Expiration date in ISO 8601'),
      bestBeforeDate: z.string().optional().describe('Best-before date in ISO 8601'),
      costPerUnit: nonnegativeDecimalString
        .optional()
        .describe('Cost per unit as an exact decimal string'),
      attributes: z
        .string()
        .min(2)
        .max(16384)
        .optional()
        .describe('Optional JSON-encoded attributes object'),
      notes: z.string().max(2000).optional().describe('Lot notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update lot', params);
      }

      const lot = await commerce.lots.update(params.lotId, {
        status: params.status,
        expirationDate: params.expirationDate,
        bestBeforeDate: params.bestBeforeDate,
        costPerUnit: params.costPerUnit,
        attributes: params.attributes,
        notes: params.notes,
      });
      return { success: true, message: 'Lot updated', lot };
    },
  },
  {
    name: 'adjust_lot',
    description: 'Adjust a lot quantity by a signed decimal delta and record an audit transaction.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
      quantityChange: nonZeroDecimalString.describe(
        'Signed exact decimal quantity change (positive or negative, non-zero)',
      ),
      reason: z.string().min(1).max(2000).describe('Adjustment reason'),
      referenceType: z.string().min(1).max(100).optional().describe('Optional reference type'),
      referenceId: z.string().uuid().optional().describe('Optional reference UUID'),
      locationId: z.number().int().positive().optional().describe('Optional warehouse location ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Adjust lot quantity', params);
      }

      const transaction = await commerce.lots.adjust({
        lotId: params.lotId,
        quantityChange: params.quantityChange,
        reason: params.reason,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
        locationId: params.locationId,
      });
      return { success: true, message: 'Lot quantity adjusted', transaction };
    },
  },
  {
    name: 'consume_lot',
    description: 'Consume available quantity from a lot for an order, work order, or reference.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
      quantity: positiveDecimalString.describe('Positive exact decimal quantity to consume'),
      referenceType: z
        .string()
        .min(1)
        .max(100)
        .describe('Consuming reference type (e.g. order, work_order)'),
      referenceId: z.string().uuid().describe('Consuming reference UUID'),
      locationId: z.number().int().positive().optional().describe('Optional warehouse location ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Consume lot quantity', params);
      }

      const transaction = await commerce.lots.consume({
        lotId: params.lotId,
        quantity: params.quantity,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
        locationId: params.locationId,
      });
      return { success: true, message: 'Lot quantity consumed', transaction };
    },
  },
  {
    name: 'reserve_lot',
    description: 'Reserve available quantity from a lot against a reference.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
      quantity: positiveDecimalString.describe('Positive exact decimal quantity to reserve'),
      referenceType: z
        .string()
        .min(1)
        .max(100)
        .describe('Reservation reference type (e.g. order, cart)'),
      referenceId: z.string().uuid().describe('Reservation reference UUID'),
      expiresInSeconds: z
        .number()
        .int()
        .positive()
        .optional()
        .describe('Optional reservation TTL in seconds'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Reserve lot quantity', params);
      }

      const reservationId = await commerce.lots.reserve({
        lotId: params.lotId,
        quantity: params.quantity,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
        expiresInSeconds: params.expiresInSeconds,
      });
      return { success: true, message: 'Lot quantity reserved', reservationId };
    },
  },
  {
    name: 'release_lot_reservation',
    description: 'Release an active lot reservation back to available stock.',
    inputSchema: {
      reservationId: z.string().uuid().describe('Lot reservation ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Release lot reservation', params);
      }

      await commerce.lots.releaseReservation(params.reservationId);
      return {
        success: true,
        message: 'Lot reservation released',
        reservationId: params.reservationId,
      };
    },
  },
  {
    name: 'confirm_lot_reservation',
    description: 'Confirm and consume an active lot reservation.',
    inputSchema: {
      reservationId: z.string().uuid().describe('Lot reservation ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Confirm lot reservation', params);
      }

      const transaction = await commerce.lots.confirmReservation(params.reservationId);
      return { success: true, message: 'Lot reservation confirmed', transaction };
    },
  },
  {
    name: 'transfer_lot',
    description: 'Transfer stock of a lot between warehouse locations.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
      quantity: positiveDecimalString.describe('Positive exact decimal quantity to transfer'),
      fromLocationId: z.number().int().positive().describe('Source warehouse location ID'),
      toLocationId: z.number().int().positive().describe('Destination warehouse location ID'),
      reason: z.string().max(2000).optional().describe('Optional transfer reason'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Transfer lot', params);
      }

      const transaction = await commerce.lots.transfer({
        lotId: params.lotId,
        quantity: params.quantity,
        fromLocationId: params.fromLocationId,
        toLocationId: params.toLocationId,
        reason: params.reason,
      });
      return { success: true, message: 'Lot transferred', transaction };
    },
  },
  {
    name: 'split_lot',
    description: 'Split available stock from a lot into a new child lot with genealogy link.',
    inputSchema: {
      lotId: z.string().uuid().describe('Source lot ID'),
      quantity: positiveDecimalString.describe('Positive exact decimal quantity to split'),
      newLotNumber: z.string().min(1).max(128).optional().describe('Optional child lot number'),
      reason: z.string().max(2000).optional().describe('Optional split reason'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Split lot', params);
      }

      const lot = await commerce.lots.split({
        lotId: params.lotId,
        quantity: params.quantity,
        newLotNumber: params.newLotNumber,
        reason: params.reason,
      });
      return { success: true, message: 'Lot split', lot };
    },
  },
  {
    name: 'merge_lots',
    description: 'Merge two or more active lots of the same SKU into a new consolidated lot.',
    inputSchema: {
      sourceLotIds: z
        .array(z.string().uuid())
        .min(2)
        .max(100)
        .describe('Source lot IDs to merge (at least two lots of the same SKU)'),
      targetLotNumber: z
        .string()
        .min(1)
        .max(128)
        .optional()
        .describe('Optional target merged lot number'),
      reason: z.string().max(2000).optional().describe('Optional merge reason'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Merge lots', params);
      }

      const lot = await commerce.lots.merge({
        sourceLotIds: params.sourceLotIds,
        targetLotNumber: params.targetLotNumber,
        reason: params.reason,
      });
      return { success: true, message: 'Lots merged', lot };
    },
  },
  {
    name: 'add_lot_certificate',
    description: 'Attach a compliance or quality certificate (COA, COC, MSDS, etc.) to a lot.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
      certificateType: certificateTypeSchema.describe('Certificate type'),
      certificateNumber: z.string().min(1).max(128).optional().describe('Certificate number'),
      documentUrl: z.string().min(1).max(2048).optional().describe('Document URL'),
      issuedBy: z.string().min(1).max(255).optional().describe('Issuing authority'),
      issuedAt: z.string().optional().describe('Issued timestamp in ISO 8601'),
      expiresAt: z.string().optional().describe('Expiration timestamp in ISO 8601'),
      notes: z.string().max(2000).optional().describe('Certificate notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Add lot certificate', params);
      }

      const certificate = await commerce.lots.addCertificate({
        lotId: params.lotId,
        certificateType: params.certificateType,
        certificateNumber: params.certificateNumber,
        documentUrl: params.documentUrl,
        issuedBy: params.issuedBy,
        issuedAt: params.issuedAt,
        expiresAt: params.expiresAt,
        notes: params.notes,
      });
      return { success: true, message: 'Lot certificate added', certificate };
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
