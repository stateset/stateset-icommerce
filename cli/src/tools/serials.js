/**
 * Serial Tools Module
 *
 * MCP tool definitions for serial-number tracking.
 */

import { z } from 'zod';
import { applyRequired } from '../utils/apply-guard.js';

const withPolicyDomain = (policyDomain, tools) => tools.map((tool) => ({ policyDomain, ...tool }));

const serialStatusSchema = z.enum([
  'in_production',
  'available',
  'reserved',
  'shipped',
  'sold',
  'returned',
  'in_service',
  'in_warranty',
  'quarantined',
  'scrapped',
  'recalled',
  'lost',
  'transferred',
]);

async function resolveSerial(serialsApi, identifier) {
  return serialsApi.get(identifier) || serialsApi.getBySerial(identifier);
}

export const serialTools = withPolicyDomain('serials', [
  {
    name: 'list_serials',
    description: 'List serial numbers.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const serials = await commerce.serials.list();
      return { success: true, count: serials.length, serials };
    },
  },
  {
    name: 'get_serial',
    description: 'Get a serial by ID or serial string.',
    inputSchema: {
      identifier: z.string().min(1).describe('Serial ID or serial string'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const serial = await resolveSerial(commerce.serials, params.identifier);
      if (!serial) {
        return { success: false, error: 'Serial not found' };
      }
      return { success: true, serial };
    },
  },
  {
    name: 'create_serial',
    description: 'Create a serial number.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
      serial: z.string().min(1).optional().describe('Optional explicit serial string'),
      lotNumber: z.string().min(1).optional().describe('Optional lot number'),
      manufacturedAt: z.string().optional().describe('Manufacture timestamp in ISO 8601'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create serial', params);
      }

      const serial = await commerce.serials.create({
        sku: params.sku,
        serial: params.serial,
        lotNumber: params.lotNumber,
        manufacturedAt: params.manufacturedAt,
      });
      return { success: true, message: 'Serial created', serial };
    },
  },
  {
    name: 'list_available_serials',
    description: 'List available serials for a SKU.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
      limit: z.number().int().min(1).max(1000).optional().default(50).describe('Max serials'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const serials = await commerce.serials.getAvailable(params.sku, params.limit || 50);
      return { success: true, count: serials.length, serials };
    },
  },
  {
    name: 'mark_serial_sold',
    description: 'Mark a serial number as sold.',
    inputSchema: {
      serialId: z.string().min(1).describe('Serial ID'),
      customerId: z.string().min(1).describe('Customer ID'),
      orderId: z.string().min(1).optional().describe('Optional order ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Mark serial sold', params);
      }

      const serial = await commerce.serials.markSold(
        params.serialId,
        params.customerId,
        params.orderId,
      );
      return { success: true, message: 'Serial marked as sold', serial };
    },
  },
  {
    name: 'quarantine_serial',
    description: 'Quarantine a serial number.',
    inputSchema: {
      serialId: z.string().min(1).describe('Serial ID'),
      reason: z.string().min(1).max(2000).describe('Quarantine reason'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Quarantine serial', params);
      }

      const serial = await commerce.serials.quarantine(params.serialId, params.reason);
      return { success: true, message: 'Serial quarantined', serial };
    },
  },
  {
    name: 'check_serial_availability',
    description: 'Check whether a serial string is available.',
    inputSchema: {
      serial: z.string().min(1).describe('Serial string'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const available = await commerce.serials.isAvailable(params.serial);
      return { success: true, serial: params.serial, available };
    },
  },
  {
    name: 'count_serials',
    description: 'Count serial numbers.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const count = await commerce.serials.count();
      return { success: true, count };
    },
  },
  {
    name: 'get_serial_history',
    description: 'List lifecycle, custody, and location history events for a serial number.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const { serialId, ...filter } = params;
      const history = await commerce.serials.getHistory(serialId, filter);
      return { success: true, serialId, count: history.length, history };
    },
  },
  {
    name: 'get_serial_reservation',
    description: 'Get details of a serial number reservation by reservation ID.',
    inputSchema: {
      reservationId: z.string().uuid().describe('Serial reservation ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const reservation = await commerce.serials.getReservation(params.reservationId);
      if (!reservation) {
        return { success: false, error: `Serial reservation ${params.reservationId} not found` };
      }
      return { success: true, reservation };
    },
  },
  {
    name: 'validate_serial',
    description: 'Validate a serial number string and return its current status and SKU.',
    inputSchema: {
      serial: z.string().min(1).describe('Serial number string'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const validation = await commerce.serials.validate(params.serial);
      return { success: true, validation };
    },
  },
  {
    name: 'update_serial',
    description: 'Update status, location, lot, warranty, notes, or attributes on a serial number.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
      status: serialStatusSchema.optional().describe('Updated serial status'),
      locationId: z.number().int().positive().optional().describe('Warehouse location ID'),
      lotId: z.string().uuid().optional().describe('Lot ID'),
      warrantyId: z.string().uuid().optional().describe('Warranty ID'),
      notes: z.string().max(2000).optional().describe('Serial notes'),
      attributes: z
        .string()
        .min(2)
        .max(16384)
        .optional()
        .describe('Optional JSON-encoded attributes object'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update serial', params);
      }

      const serial = await commerce.serials.update(params.serialId, {
        status: params.status,
        locationId: params.locationId,
        lotId: params.lotId,
        warrantyId: params.warrantyId,
        notes: params.notes,
        attributes: params.attributes,
      });
      return { success: true, message: 'Serial updated', serial };
    },
  },
  {
    name: 'change_serial_status',
    description: 'Transition a serial number status with optional reference, location, and owner.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
      newStatus: serialStatusSchema.describe('Target serial status'),
      referenceType: z.string().min(1).max(100).optional().describe('Optional reference type'),
      referenceId: z.string().uuid().optional().describe('Optional reference UUID'),
      locationId: z.number().int().positive().optional().describe('Optional warehouse location ID'),
      ownerId: z.string().uuid().optional().describe('Optional owner UUID'),
      ownerType: z.string().min(1).max(64).optional().describe('Optional owner type'),
      notes: z.string().max(2000).optional().describe('Transition notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Change serial status', params);
      }

      const serial = await commerce.serials.changeStatus({
        serialId: params.serialId,
        newStatus: params.newStatus,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
        locationId: params.locationId,
        ownerId: params.ownerId,
        ownerType: params.ownerType,
        notes: params.notes,
      });
      return { success: true, message: 'Serial status updated', serial };
    },
  },
  {
    name: 'reserve_serial',
    description: 'Reserve a serial number for an order, cart, or other reference.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
      referenceType: z.string().min(1).max(100).describe('Reference type (e.g. order, cart)'),
      referenceId: z.string().uuid().describe('Reference UUID'),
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
        return applyRequired('Reserve serial', params);
      }

      const reservation = await commerce.serials.reserve({
        serialId: params.serialId,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
        expiresInSeconds: params.expiresInSeconds,
      });
      return { success: true, message: 'Serial reserved', reservation };
    },
  },
  {
    name: 'release_serial_reservation',
    description: 'Release an open serial number reservation back to available inventory.',
    inputSchema: {
      reservationId: z.string().uuid().describe('Serial reservation ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Release serial reservation', params);
      }

      await commerce.serials.releaseReservation(params.reservationId);
      return {
        success: true,
        message: 'Serial reservation released',
        reservationId: params.reservationId,
      };
    },
  },
  {
    name: 'confirm_serial_reservation',
    description: 'Confirm an active serial number reservation.',
    inputSchema: {
      reservationId: z.string().uuid().describe('Serial reservation ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Confirm serial reservation', params);
      }

      await commerce.serials.confirmReservation(params.reservationId);
      return {
        success: true,
        message: 'Serial reservation confirmed',
        reservationId: params.reservationId,
      };
    },
  },
  {
    name: 'move_serial',
    description: 'Move a serial number to another warehouse location.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
      toLocationId: z.number().int().positive().describe('Destination warehouse location ID'),
      notes: z.string().max(2000).optional().describe('Movement notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Move serial', params);
      }

      const serial = await commerce.serials.moveSerial({
        serialId: params.serialId,
        toLocationId: params.toLocationId,
        notes: params.notes,
      });
      return { success: true, message: 'Serial moved', serial };
    },
  },
  {
    name: 'transfer_serial_ownership',
    description: 'Transfer ownership of a serial number to a new owner entity.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
      newOwnerId: z.string().uuid().describe('New owner UUID'),
      newOwnerType: z.string().min(1).max(64).describe('New owner type (e.g. customer, company)'),
      referenceType: z.string().min(1).max(100).optional().describe('Optional reference type'),
      referenceId: z.string().uuid().optional().describe('Optional reference UUID'),
      notes: z.string().max(2000).optional().describe('Transfer notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Transfer serial ownership', params);
      }

      const serial = await commerce.serials.transferOwnership({
        serialId: params.serialId,
        newOwnerId: params.newOwnerId,
        newOwnerType: params.newOwnerType,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
        notes: params.notes,
      });
      return { success: true, message: 'Serial ownership transferred', serial };
    },
  },
  {
    name: 'mark_serial_shipped',
    description: 'Mark a serial number as shipped against a shipment.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
      shipmentId: z.string().uuid().describe('Shipment ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Mark serial shipped', params);
      }

      const serial = await commerce.serials.markShipped(params.serialId, params.shipmentId);
      return { success: true, message: 'Serial marked as shipped', serial };
    },
  },
  {
    name: 'mark_serial_returned',
    description: 'Mark a serial number as returned against an RMA return.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
      returnId: z.string().uuid().describe('Return ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Mark serial returned', params);
      }

      const serial = await commerce.serials.markReturned(params.serialId, params.returnId);
      return { success: true, message: 'Serial marked as returned', serial };
    },
  },
  {
    name: 'activate_serial',
    description: 'Activate a serial number to start warranty/service tracking.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Activate serial', params);
      }

      const serial = await commerce.serials.activate(params.serialId);
      return { success: true, message: 'Serial activated', serial };
    },
  },
  {
    name: 'release_serial_quarantine',
    description: 'Release a quarantined serial number back to available stock.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Release serial quarantine', params);
      }

      const serial = await commerce.serials.releaseQuarantine(params.serialId);
      return { success: true, message: 'Serial released from quarantine', serial };
    },
  },
  {
    name: 'quarantine_serials_for_lot',
    description: 'Quarantine all available and reserved serial numbers belonging to a lot.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
      reason: z.string().min(1).max(2000).describe('Quarantine reason'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Quarantine serials for lot', params);
      }

      const count = await commerce.serials.quarantineForLot(params.lotId, params.reason);
      return { success: true, message: 'Lot serials quarantined', lotId: params.lotId, count };
    },
  },
  {
    name: 'release_serials_quarantine_for_lot',
    description: 'Release quarantine on all quarantined serial numbers belonging to a lot.',
    inputSchema: {
      lotId: z.string().uuid().describe('Lot ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Release serials quarantine for lot', params);
      }

      const count = await commerce.serials.releaseQuarantineForLot(params.lotId);
      return {
        success: true,
        message: 'Lot serials released from quarantine',
        lotId: params.lotId,
        count,
      };
    },
  },
  {
    name: 'scrap_serial',
    description: 'Permanently scrap/destroy a serial number with an audit reason.',
    inputSchema: {
      serialId: z.string().uuid().describe('Serial ID'),
      reason: z.string().min(1).max(2000).describe('Scrap reason'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Scrap serial', params);
      }

      const serial = await commerce.serials.scrap(params.serialId, params.reason);
      return { success: true, message: 'Serial scrapped', serial };
    },
  },
]);

export default serialTools;
