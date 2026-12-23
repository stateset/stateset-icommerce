/**
 * Fulfillment Tools Module
 *
 * MCP tool definitions for warehouse waves and pick tasks.
 */

import { z } from 'zod';
import { nonnegativeDecimalString, positiveDecimalString } from '../utils/decimal-schema.js';
import { applyRequired } from '../utils/apply-guard.js';

const withPolicyDomain = (policyDomain, tools) => tools.map((tool) => ({ policyDomain, ...tool }));

const packageTypeSchema = z.enum(['box', 'envelope', 'tube', 'pallet', 'custom']);

export const fulfillmentTools = withPolicyDomain('fulfillment', [
  {
    name: 'list_fulfillment_waves',
    description: 'List fulfillment waves.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const waves = await commerce.fulfillment.listWaves();
      return { success: true, count: waves.length, waves };
    },
  },
  {
    name: 'get_fulfillment_wave',
    description: 'Get a fulfillment wave by ID.',
    inputSchema: {
      waveId: z.string().min(1).describe('Wave ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const wave = await commerce.fulfillment.getWave(params.waveId);
      if (!wave) {
        return { success: false, error: 'Fulfillment wave not found' };
      }
      return { success: true, wave };
    },
  },
  {
    name: 'create_fulfillment_wave',
    description: 'Create a fulfillment wave.',
    inputSchema: {
      warehouseId: z.number().int().describe('Warehouse ID'),
      orderIds: z.array(z.string().min(1)).min(1).describe('Order IDs'),
      priority: z.number().int().optional().describe('Optional priority'),
      notes: z.string().max(2000).optional().describe('Optional notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create fulfillment wave', params);
      }

      const wave = await commerce.fulfillment.createWave({
        warehouseId: params.warehouseId,
        orderIds: params.orderIds,
        priority: params.priority,
        notes: params.notes,
      });
      return { success: true, message: 'Fulfillment wave created', wave };
    },
  },
  {
    name: 'release_fulfillment_wave',
    description: 'Release a fulfillment wave for picking.',
    inputSchema: {
      waveId: z.string().min(1).describe('Wave ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Release fulfillment wave', params);
      }

      const wave = await commerce.fulfillment.releaseWave(params.waveId);
      return { success: true, message: 'Fulfillment wave released', wave };
    },
  },
  {
    name: 'complete_fulfillment_wave',
    description: 'Complete a fulfillment wave.',
    inputSchema: {
      waveId: z.string().min(1).describe('Wave ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Complete fulfillment wave', params);
      }

      const wave = await commerce.fulfillment.completeWave(params.waveId);
      return { success: true, message: 'Fulfillment wave completed', wave };
    },
  },
  {
    name: 'cancel_fulfillment_wave',
    description: 'Cancel a fulfillment wave.',
    inputSchema: {
      waveId: z.string().min(1).describe('Wave ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Cancel fulfillment wave', params);
      }

      const wave = await commerce.fulfillment.cancelWave(params.waveId);
      return { success: true, message: 'Fulfillment wave canceled', wave };
    },
  },
  {
    name: 'list_pick_tasks',
    description: 'List pick tasks.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const picks = await commerce.fulfillment.listPicks();
      return { success: true, count: picks.length, picks };
    },
  },
  {
    name: 'get_pick_task',
    description: 'Get a pick task by ID.',
    inputSchema: {
      pickId: z.string().min(1).describe('Pick task ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const pick = await commerce.fulfillment.getPick(params.pickId);
      if (!pick) {
        return { success: false, error: 'Pick task not found' };
      }
      return { success: true, pick };
    },
  },
  {
    name: 'assign_pick_task',
    description: 'Assign a pick task.',
    inputSchema: {
      pickId: z.string().min(1).describe('Pick task ID'),
      assignedTo: z.string().min(1).describe('Assignee'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Assign pick task', params);
      }

      const pick = await commerce.fulfillment.assignPick(params.pickId, params.assignedTo);
      return { success: true, message: 'Pick task assigned', pick };
    },
  },
  {
    name: 'start_pick_task',
    description: 'Start a pick task.',
    inputSchema: {
      pickId: z.string().min(1).describe('Pick task ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Start pick task', params);
      }

      const pick = await commerce.fulfillment.startPick(params.pickId);
      return { success: true, message: 'Pick task started', pick };
    },
  },
  {
    name: 'cancel_pick_task',
    description: 'Cancel a pick task.',
    inputSchema: {
      pickId: z.string().min(1).describe('Pick task ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Cancel pick task', params);
      }

      const pick = await commerce.fulfillment.cancelPick(params.pickId);
      return { success: true, message: 'Pick task canceled', pick };
    },
  },
  {
    name: 'check_order_ready_to_pack',
    description: 'Check whether an order is ready to pack.',
    inputSchema: {
      orderId: z.string().min(1).describe('Order ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const ready = await commerce.fulfillment.isOrderReadyToPack(params.orderId);
      return { success: true, orderId: params.orderId, readyToPack: ready };
    },
  },
  {
    name: 'check_order_ready_to_ship',
    description: 'Check whether an order is ready to ship.',
    inputSchema: {
      orderId: z.string().min(1).describe('Order ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const ready = await commerce.fulfillment.isOrderReadyToShip(params.orderId);
      return { success: true, orderId: params.orderId, readyToShip: ready };
    },
  },
  {
    name: 'count_fulfillment_waves',
    description: 'Count fulfillment waves.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const count = await commerce.fulfillment.countWaves();
      return { success: true, count };
    },
  },
  {
    name: 'list_pack_tasks',
    description: 'List fulfillment pack tasks with optional order, status, and assignee filters.',
    inputSchema: {
      orderId: z.string().uuid().optional().describe('Filter by order ID'),
      status: z.string().optional().describe('Filter by pack task status'),
      assignedTo: z.string().min(1).optional().describe('Filter by the packer assigned'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const packs = await commerce.fulfillment.listPacks(params);
      return { success: true, count: packs.length, packs };
    },
  },
  {
    name: 'get_pack_task',
    description: 'Get details of a single fulfillment pack task by ID.',
    inputSchema: {
      packTaskId: z.string().uuid().describe('Pack task ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const pack = await commerce.fulfillment.getPack(params.packTaskId);
      if (!pack) return { success: false, error: `Pack task ${params.packTaskId} not found` };
      return { success: true, pack };
    },
  },
  {
    name: 'list_pack_cartons',
    description: 'List packed cartons belonging to a fulfillment pack task.',
    inputSchema: {
      packTaskId: z.string().uuid().describe('Pack task ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const cartons = await commerce.fulfillment.getCartons(params.packTaskId);
      return { success: true, packTaskId: params.packTaskId, count: cartons.length, cartons };
    },
  },
  {
    name: 'list_carton_items',
    description: 'List items packed inside a specific carton.',
    inputSchema: {
      cartonId: z.string().uuid().describe('Carton ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const items = await commerce.fulfillment.getCartonItems(params.cartonId);
      return { success: true, cartonId: params.cartonId, count: items.length, items };
    },
  },
  {
    name: 'list_ship_tasks',
    description: 'List fulfillment ship tasks with optional order, status, and carrier filters.',
    inputSchema: {
      orderId: z.string().uuid().optional().describe('Filter by order ID'),
      status: z.string().optional().describe('Filter by ship task status'),
      carrier: z.string().min(1).optional().describe('Filter by carrier'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const ships = await commerce.fulfillment.listShips(params);
      return { success: true, count: ships.length, ships };
    },
  },
  {
    name: 'get_ship_task',
    description: 'Get details of a single fulfillment ship task by ID.',
    inputSchema: {
      shipTaskId: z.string().uuid().describe('Ship task ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const ship = await commerce.fulfillment.getShip(params.shipTaskId);
      if (!ship) return { success: false, error: `Ship task ${params.shipTaskId} not found` };
      return { success: true, ship };
    },
  },
  {
    name: 'create_pick_task',
    description: 'Create a single warehouse pick task for an order line item.',
    inputSchema: {
      waveId: z.string().uuid().optional().describe('Optional wave ID'),
      orderId: z.string().uuid().describe('Order ID'),
      orderItemId: z.string().uuid().describe('Order item ID'),
      warehouseId: z.number().int().positive().describe('Warehouse ID'),
      sku: z.string().min(1).describe('SKU'),
      productName: z.string().min(1).optional().describe('Optional product name'),
      sourceLocationId: z.number().int().positive().describe('Source pickable location ID'),
      quantityRequested: positiveDecimalString.describe(
        'Positive exact decimal quantity requested',
      ),
      lotId: z.string().uuid().optional().describe('Optional lot ID'),
      serialNumber: z.string().min(1).optional().describe('Optional serial number'),
      priority: z.number().int().optional().describe('Optional pick priority'),
      notes: z.string().max(2000).optional().describe('Optional pick notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create pick task', params);
      }

      const pick = await commerce.fulfillment.createPick({
        waveId: params.waveId,
        orderId: params.orderId,
        orderItemId: params.orderItemId,
        warehouseId: params.warehouseId,
        sku: params.sku,
        productName: params.productName,
        sourceLocationId: params.sourceLocationId,
        quantityRequested: params.quantityRequested,
        lotId: params.lotId,
        serialNumber: params.serialNumber,
        priority: params.priority,
        notes: params.notes,
      });
      return { success: true, message: 'Pick task created', pick };
    },
  },
  {
    name: 'create_picks_for_order',
    description: 'Generate pick tasks atomically for every line item on an order.',
    inputSchema: {
      orderId: z.string().uuid().describe('Order ID'),
      warehouseId: z.number().int().positive().describe('Warehouse ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create pick tasks for order', params);
      }

      const picks = await commerce.fulfillment.createPicksForOrder(
        params.orderId,
        params.warehouseId,
      );
      return { success: true, message: 'Pick tasks created', count: picks.length, picks };
    },
  },
  {
    name: 'complete_pick_task',
    description: 'Complete a pick task with picked (and optional short) exact decimal quantities.',
    inputSchema: {
      pickId: z.string().uuid().describe('Pick task ID'),
      quantityPicked: nonnegativeDecimalString.describe('Exact decimal quantity picked'),
      quantityShort: nonnegativeDecimalString
        .optional()
        .describe('Optional exact decimal short quantity'),
      shortReason: z.string().max(2000).optional().describe('Optional shortage reason'),
      lotId: z.string().uuid().optional().describe('Optional lot ID picked'),
      serialNumber: z.string().min(1).optional().describe('Optional serial number picked'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Complete pick task', params);
      }

      const pick = await commerce.fulfillment.completePick({
        pickId: params.pickId,
        quantityPicked: params.quantityPicked,
        quantityShort: params.quantityShort,
        shortReason: params.shortReason,
        lotId: params.lotId,
        serialNumber: params.serialNumber,
      });
      return { success: true, message: 'Pick task completed', pick };
    },
  },
  {
    name: 'report_pick_short',
    description: 'Report a shortage against an open pick task and mark it short.',
    inputSchema: {
      pickId: z.string().uuid().describe('Pick task ID'),
      shortQuantity: nonnegativeDecimalString.describe('Exact decimal short quantity'),
      reason: z.string().min(1).max(2000).describe('Shortage reason'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Report pick shortage', params);
      }

      const pick = await commerce.fulfillment.reportShort(
        params.pickId,
        params.shortQuantity,
        params.reason,
      );
      return { success: true, message: 'Pick shortage reported', pick };
    },
  },
  {
    name: 'create_pack_task',
    description: 'Create a fulfillment pack task for an order.',
    inputSchema: {
      orderId: z.string().uuid().describe('Order ID'),
      notes: z.string().max(2000).optional().describe('Optional packing notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create pack task', params);
      }

      const pack = await commerce.fulfillment.createPack({
        orderId: params.orderId,
        notes: params.notes,
      });
      return { success: true, message: 'Pack task created', pack };
    },
  },
  {
    name: 'assign_pack_task',
    description: 'Assign a fulfillment pack task to a packer or station.',
    inputSchema: {
      packTaskId: z.string().uuid().describe('Pack task ID'),
      assignedTo: z.string().min(1).describe('Packer or station assignee'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Assign pack task', params);
      }

      const pack = await commerce.fulfillment.assignPack(params.packTaskId, params.assignedTo);
      return { success: true, message: 'Pack task assigned', pack };
    },
  },
  {
    name: 'start_pack_task',
    description: 'Start a fulfillment pack task.',
    inputSchema: {
      packTaskId: z.string().uuid().describe('Pack task ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Start pack task', params);
      }

      const pack = await commerce.fulfillment.startPack(params.packTaskId);
      return { success: true, message: 'Pack task started', pack };
    },
  },
  {
    name: 'complete_pack_task',
    description: 'Complete and seal a fulfillment pack task.',
    inputSchema: {
      packTaskId: z.string().uuid().describe('Pack task ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Complete pack task', params);
      }

      const pack = await commerce.fulfillment.completePack(params.packTaskId);
      return { success: true, message: 'Pack task completed', pack };
    },
  },
  {
    name: 'cancel_pack_task',
    description: 'Cancel an open fulfillment pack task.',
    inputSchema: {
      packTaskId: z.string().uuid().describe('Pack task ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Cancel pack task', params);
      }

      const pack = await commerce.fulfillment.cancelPack(params.packTaskId);
      return { success: true, message: 'Pack task cancelled', pack };
    },
  },
  {
    name: 'add_pack_carton',
    description: 'Add a shipping carton/package to an open fulfillment pack task.',
    inputSchema: {
      packTaskId: z.string().uuid().describe('Pack task ID'),
      packageType: packageTypeSchema.optional().describe('Package type (default: box)'),
      weightKg: positiveDecimalString.optional().describe('Carton weight in kg'),
      lengthCm: positiveDecimalString.optional().describe('Carton length in cm'),
      widthCm: positiveDecimalString.optional().describe('Carton width in cm'),
      heightCm: positiveDecimalString.optional().describe('Carton height in cm'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Add pack carton', params);
      }

      const carton = await commerce.fulfillment.addCarton({
        packTaskId: params.packTaskId,
        packageType: params.packageType,
        weightKg: params.weightKg,
        lengthCm: params.lengthCm,
        widthCm: params.widthCm,
        heightCm: params.heightCm,
      });
      return { success: true, message: 'Pack carton added', carton };
    },
  },
  {
    name: 'add_carton_item',
    description: 'Add a SKU line item to a carton on an open pack task.',
    inputSchema: {
      cartonId: z.string().uuid().describe('Carton ID'),
      sku: z.string().min(1).describe('SKU'),
      quantity: positiveDecimalString.describe('Positive exact decimal quantity packed'),
      lotId: z.string().uuid().optional().describe('Optional lot ID'),
      serialNumber: z.string().min(1).optional().describe('Optional serial number'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Add carton item', params);
      }

      const item = await commerce.fulfillment.addCartonItem({
        cartonId: params.cartonId,
        sku: params.sku,
        quantity: params.quantity,
        lotId: params.lotId,
        serialNumber: params.serialNumber,
      });
      return { success: true, message: 'Carton item added', item };
    },
  },
  {
    name: 'mark_carton_label_printed',
    description: 'Mark a shipping carton label as printed.',
    inputSchema: {
      cartonId: z.string().uuid().describe('Carton ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Mark carton label printed', params);
      }

      const carton = await commerce.fulfillment.markLabelPrinted(params.cartonId);
      return { success: true, message: 'Carton label marked printed', carton };
    },
  },
  {
    name: 'create_ship_task',
    description: 'Create a carrier handoff ship task linked to a shipment and pack task.',
    inputSchema: {
      orderId: z.string().uuid().describe('Order ID'),
      shipmentId: z.string().uuid().describe('Shipment ID'),
      packTaskId: z.string().uuid().describe('Pack task ID'),
      carrier: z.string().min(1).optional().describe('Carrier name'),
      serviceLevel: z.string().min(1).optional().describe('Service level'),
      notes: z.string().max(2000).optional().describe('Shipping notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create ship task', params);
      }

      const ship = await commerce.fulfillment.createShip({
        orderId: params.orderId,
        shipmentId: params.shipmentId,
        packTaskId: params.packTaskId,
        carrier: params.carrier,
        serviceLevel: params.serviceLevel,
        notes: params.notes,
      });
      return { success: true, message: 'Ship task created', ship };
    },
  },
  {
    name: 'assign_ship_task',
    description: 'Assign a fulfillment ship task to a shipping operator or dock.',
    inputSchema: {
      shipTaskId: z.string().uuid().describe('Ship task ID'),
      assignedTo: z.string().min(1).describe('Operator or dock assignee'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Assign ship task', params);
      }

      const ship = await commerce.fulfillment.assignShip(params.shipTaskId, params.assignedTo);
      return { success: true, message: 'Ship task assigned', ship };
    },
  },
  {
    name: 'print_ship_task_label',
    description: 'Attach a printed shipping label URL to a fulfillment ship task.',
    inputSchema: {
      shipTaskId: z.string().uuid().describe('Ship task ID'),
      labelUrl: z.string().min(1).max(2048).describe('Printed shipping label URL'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Print ship task label', params);
      }

      const ship = await commerce.fulfillment.printLabel(params.shipTaskId, params.labelUrl);
      return { success: true, message: 'Ship task label recorded', ship };
    },
  },
  {
    name: 'complete_ship_task',
    description: 'Complete carrier handoff on a ship task and release picked stock allocation.',
    inputSchema: {
      shipTaskId: z.string().uuid().describe('Ship task ID'),
      trackingNumber: z.string().min(1).max(255).describe('Carrier tracking number'),
      shippingCost: nonnegativeDecimalString
        .optional()
        .describe('Optional exact decimal shipping cost'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Complete ship task', params);
      }

      const ship = await commerce.fulfillment.completeShip({
        shipTaskId: params.shipTaskId,
        trackingNumber: params.trackingNumber,
        shippingCost: params.shippingCost,
      });
      return { success: true, message: 'Ship task completed', ship };
    },
  },
  {
    name: 'cancel_ship_task',
    description: 'Cancel an open fulfillment ship task.',
    inputSchema: {
      shipTaskId: z.string().uuid().describe('Ship task ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Cancel ship task', params);
      }

      const ship = await commerce.fulfillment.cancelShip(params.shipTaskId);
      return { success: true, message: 'Ship task cancelled', ship };
    },
  },
]);

export default fulfillmentTools;
