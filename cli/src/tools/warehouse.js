/**
 * Warehouse Tools Module
 *
 * MCP tool definitions for warehouses and storage locations.
 */

import { z } from 'zod';
import { decimalString, positiveDecimalString } from '../utils/decimal-schema.js';
import { applyRequired } from '../utils/apply-guard.js';

const nonZeroDecimalString = decimalString.refine(
  (value) => /[1-9]/.test(value),
  'Must be non-zero',
);

const warehouseTypeSchema = z.enum([
  'distribution',
  'manufacturing',
  'retail',
  'third_party',
  'consignment',
  'returns',
]);

const locationTypeSchema = z.enum([
  'bulk',
  'pick',
  'staging',
  'receiving',
  'shipping',
  'quarantine',
  'returns',
  'production',
  'packing',
  'cross_dock',
]);

const binTypeSchema = z.enum(['pick', 'bulk', 'receiving', 'staging', 'quarantine', 'returns']);

const warehouseAddressSchema = z.object({
  street1: z.string().min(1),
  street2: z.string().optional(),
  city: z.string().min(1),
  state: z.string().min(1),
  postalCode: z.string().min(1),
  country: z.string().min(1),
  phone: z.string().optional(),
});

const withPolicyDomain = (policyDomain, tools) => tools.map((tool) => ({ policyDomain, ...tool }));

export const warehouseTools = withPolicyDomain('warehouse', [
  {
    name: 'list_warehouses',
    description: 'List warehouses.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const warehouses = await commerce.warehouse.listWarehouses();
      return { success: true, count: warehouses.length, warehouses };
    },
  },
  {
    name: 'get_warehouse',
    description: 'Get a warehouse by ID or code.',
    inputSchema: {
      warehouseId: z.number().int().optional().describe('Warehouse ID'),
      code: z.string().min(1).optional().describe('Warehouse code'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const warehouse =
        params.warehouseId !== undefined
          ? await commerce.warehouse.getWarehouse(params.warehouseId)
          : params.code
            ? await commerce.warehouse.getWarehouseByCode(params.code)
            : null;

      if (!warehouse) {
        return { success: false, error: 'Warehouse not found' };
      }
      return { success: true, warehouse };
    },
  },
  {
    name: 'create_warehouse',
    description: 'Create a warehouse.',
    inputSchema: {
      code: z.string().min(1).describe('Warehouse code'),
      name: z.string().min(1).describe('Warehouse name'),
      warehouseType: z.string().min(1).optional().describe('Warehouse type'),
      timezone: z.string().min(1).optional().describe('IANA timezone'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create warehouse', params);
      }

      const warehouse = await commerce.warehouse.createWarehouse({
        code: params.code,
        name: params.name,
        warehouseType: params.warehouseType,
        timezone: params.timezone,
      });
      return { success: true, message: 'Warehouse created', warehouse };
    },
  },
  {
    name: 'create_location',
    description: 'Create a warehouse location.',
    inputSchema: {
      warehouseId: z.number().int().describe('Warehouse ID'),
      locationType: z.string().min(1).describe('Location type'),
      zone: z.string().min(1).optional().describe('Optional zone'),
      aisle: z.string().min(1).optional().describe('Optional aisle'),
      rack: z.string().min(1).optional().describe('Optional rack'),
      bin: z.string().min(1).optional().describe('Optional bin'),
      isPickable: z.boolean().optional().describe('Whether location is pickable'),
      isReceivable: z.boolean().optional().describe('Whether location is receivable'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create location', params);
      }

      const location = await commerce.warehouse.createLocation({
        warehouseId: params.warehouseId,
        locationType: params.locationType,
        zone: params.zone,
        aisle: params.aisle,
        rack: params.rack,
        bin: params.bin,
        isPickable: params.isPickable,
        isReceivable: params.isReceivable,
      });
      return { success: true, message: 'Location created', location };
    },
  },
  {
    name: 'update_warehouse',
    description: 'Update warehouse name, type, address, timezone, or active status.',
    inputSchema: {
      warehouseId: z.number().int().positive().describe('Warehouse ID'),
      name: z.string().min(1).max(255).optional().describe('Warehouse name'),
      warehouseType: warehouseTypeSchema.optional().describe('Warehouse type'),
      address: warehouseAddressSchema.optional().describe('Warehouse street address'),
      timezone: z.string().min(1).max(100).optional().describe('IANA timezone'),
      isActive: z.boolean().optional().describe('Whether the warehouse is active'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update warehouse', params);
      }

      const warehouse = await commerce.warehouse.updateWarehouse(params.warehouseId, {
        name: params.name,
        warehouseType: params.warehouseType,
        address: params.address,
        timezone: params.timezone,
        isActive: params.isActive,
      });
      return { success: true, message: 'Warehouse updated', warehouse };
    },
  },
  {
    name: 'update_location',
    description: 'Update warehouse location type, coordinates, capacity limits, or flags.',
    inputSchema: {
      locationId: z.number().int().positive().describe('Location ID'),
      locationType: locationTypeSchema.optional().describe('Location type'),
      zone: z.string().min(1).max(64).optional().describe('Zone code'),
      aisle: z.string().min(1).max(32).optional().describe('Aisle'),
      rack: z.string().min(1).max(32).optional().describe('Rack'),
      level: z.string().min(1).max(32).optional().describe('Level'),
      bin: z.string().min(1).max(32).optional().describe('Bin'),
      maxWeightKg: positiveDecimalString
        .optional()
        .describe('Maximum weight in kg as an exact decimal string'),
      maxVolumeM3: positiveDecimalString
        .optional()
        .describe('Maximum volume in m3 as an exact decimal string'),
      isPickable: z.boolean().optional().describe('Whether location is pickable'),
      isReceivable: z.boolean().optional().describe('Whether location is receivable'),
      isActive: z.boolean().optional().describe('Whether location is active'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update warehouse location', params);
      }

      const location = await commerce.warehouse.updateLocation(params.locationId, {
        locationType: params.locationType,
        zone: params.zone,
        aisle: params.aisle,
        rack: params.rack,
        level: params.level,
        bin: params.bin,
        maxWeightKg: params.maxWeightKg,
        maxVolumeM3: params.maxVolumeM3,
        isPickable: params.isPickable,
        isReceivable: params.isReceivable,
        isActive: params.isActive,
      });
      return { success: true, message: 'Location updated', location };
    },
  },
  {
    name: 'create_warehouse_zone',
    description: 'Create a storage zone inside a warehouse.',
    inputSchema: {
      warehouseId: z.number().int().positive().describe('Warehouse ID'),
      code: z.string().min(1).max(64).describe('Zone code'),
      name: z.string().min(1).max(255).describe('Zone name'),
      description: z.string().max(2000).optional().describe('Optional zone description'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create warehouse zone', params);
      }

      const zone = await commerce.warehouse.createZone({
        warehouseId: params.warehouseId,
        code: params.code,
        name: params.name,
        description: params.description,
      });
      return { success: true, message: 'Warehouse zone created', zone };
    },
  },
  {
    name: 'update_warehouse_zone',
    description: 'Update a warehouse storage zone name, description, or active status.',
    inputSchema: {
      zoneId: z.number().int().positive().describe('Zone ID'),
      name: z.string().min(1).max(255).optional().describe('Zone name'),
      description: z.string().max(2000).optional().describe('Zone description'),
      isActive: z.boolean().optional().describe('Whether the zone is active'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update warehouse zone', params);
      }

      const zone = await commerce.warehouse.updateZone(params.zoneId, {
        name: params.name,
        description: params.description,
        isActive: params.isActive,
      });
      return { success: true, message: 'Warehouse zone updated', zone };
    },
  },
  {
    name: 'create_warehouse_bin',
    description: 'Create a bin-level storage container inside a warehouse.',
    inputSchema: {
      warehouseId: z.number().int().positive().describe('Warehouse ID'),
      code: z.string().min(1).max(64).describe('Bin code within the warehouse'),
      zone: z.string().min(1).max(64).optional().describe('Optional zone'),
      aisle: z.string().min(1).max(32).optional().describe('Optional aisle'),
      rack: z.string().min(1).max(32).optional().describe('Optional rack'),
      shelf: z.string().min(1).max(32).optional().describe('Optional shelf'),
      position: z.string().min(1).max(32).optional().describe('Optional position'),
      binType: binTypeSchema.optional().describe('Bin type'),
      capacity: positiveDecimalString
        .optional()
        .describe('Optional bin capacity as an exact decimal string'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create warehouse bin', params);
      }

      const bin = await commerce.warehouse.createBin({
        warehouseId: params.warehouseId,
        code: params.code,
        zone: params.zone,
        aisle: params.aisle,
        rack: params.rack,
        shelf: params.shelf,
        position: params.position,
        binType: params.binType,
        capacity: params.capacity,
      });
      return { success: true, message: 'Warehouse bin created', bin };
    },
  },
  {
    name: 'update_warehouse_bin',
    description: 'Update warehouse bin metadata, bin type, active state, or capacity limit.',
    inputSchema: {
      binId: z.number().int().positive().describe('Bin ID'),
      zone: z.string().min(1).max(64).optional().describe('Zone'),
      aisle: z.string().min(1).max(32).optional().describe('Aisle'),
      rack: z.string().min(1).max(32).optional().describe('Rack'),
      shelf: z.string().min(1).max(32).optional().describe('Shelf'),
      position: z.string().min(1).max(32).optional().describe('Position'),
      binType: binTypeSchema.optional().describe('Bin type'),
      isActive: z.boolean().optional().describe('Whether the bin is active'),
      capacity: positiveDecimalString
        .optional()
        .describe('Updated bin capacity as an exact decimal string'),
      clearCapacity: z.boolean().optional().describe('Set true to clear the capacity limit'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update warehouse bin', params);
      }

      const bin = await commerce.warehouse.updateBin(params.binId, {
        zone: params.zone,
        aisle: params.aisle,
        rack: params.rack,
        shelf: params.shelf,
        position: params.position,
        binType: params.binType,
        isActive: params.isActive,
        capacity: params.capacity,
        clearCapacity: params.clearCapacity,
      });
      return { success: true, message: 'Warehouse bin updated', bin };
    },
  },
  {
    name: 'adjust_location_inventory',
    description: 'Adjust on-hand inventory at a specific warehouse location by a signed decimal.',
    inputSchema: {
      locationId: z.number().int().positive().describe('Location ID'),
      sku: z.string().min(1).describe('SKU'),
      lotId: z.string().uuid().optional().describe('Optional lot ID'),
      quantity: nonZeroDecimalString.describe(
        'Signed exact decimal adjustment quantity (positive or negative, non-zero)',
      ),
      reason: z.string().min(1).max(2000).describe('Adjustment reason'),
      referenceType: z.string().min(1).max(100).optional().describe('Optional reference type'),
      referenceId: z.string().uuid().optional().describe('Optional reference UUID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Adjust location inventory', params);
      }

      const inventory = await commerce.warehouse.adjustInventory({
        locationId: params.locationId,
        sku: params.sku,
        lotId: params.lotId,
        quantity: params.quantity,
        reason: params.reason,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
      });
      return { success: true, message: 'Location inventory adjusted', inventory };
    },
  },
  {
    name: 'move_location_inventory',
    description: 'Move stock of a SKU between two warehouse locations.',
    inputSchema: {
      fromLocationId: z.number().int().positive().describe('Source location ID'),
      toLocationId: z.number().int().positive().describe('Destination location ID'),
      sku: z.string().min(1).describe('SKU'),
      lotId: z.string().uuid().optional().describe('Optional lot ID'),
      quantity: positiveDecimalString.describe('Positive exact decimal quantity to move'),
      reason: z.string().max(2000).optional().describe('Optional movement reason'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Move location inventory', params);
      }

      const movement = await commerce.warehouse.moveInventory({
        fromLocationId: params.fromLocationId,
        toLocationId: params.toLocationId,
        sku: params.sku,
        lotId: params.lotId,
        quantity: params.quantity,
        reason: params.reason,
      });
      return { success: true, message: 'Location inventory moved', movement };
    },
  },
  {
    name: 'adjust_bin_level',
    description: 'Adjust SKU stock quantity stored in a warehouse bin by a signed decimal.',
    inputSchema: {
      binId: z.number().int().positive().describe('Bin ID'),
      sku: z.string().min(1).describe('SKU'),
      quantity: nonZeroDecimalString.describe(
        'Signed exact decimal adjustment quantity (positive or negative, non-zero)',
      ),
      reason: z.string().min(1).max(2000).describe('Adjustment reason'),
      referenceType: z.string().min(1).max(100).optional().describe('Optional reference type'),
      referenceId: z.string().min(1).max(128).optional().describe('Optional reference ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Adjust bin stock level', params);
      }

      const binLevel = await commerce.warehouse.adjustBinLevel({
        binId: params.binId,
        sku: params.sku,
        quantity: params.quantity,
        reason: params.reason,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
      });
      return { success: true, message: 'Bin stock level adjusted', binLevel };
    },
  },
  {
    name: 'move_between_bins',
    description: 'Move SKU stock between two bins in the same warehouse.',
    inputSchema: {
      fromBinId: z.number().int().positive().describe('Source bin ID'),
      toBinId: z.number().int().positive().describe('Destination bin ID'),
      sku: z.string().min(1).describe('SKU'),
      quantity: positiveDecimalString.describe('Positive exact decimal quantity to move'),
      reason: z.string().max(2000).optional().describe('Optional movement reason'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Move stock between bins', params);
      }

      const movement = await commerce.warehouse.moveBetweenBins({
        fromBinId: params.fromBinId,
        toBinId: params.toBinId,
        sku: params.sku,
        quantity: params.quantity,
        reason: params.reason,
      });
      return { success: true, message: 'Stock moved between bins', movement };
    },
  },
  {
    name: 'reconcile_warehouse_bins',
    description:
      'Compare summed bin on-hand stock against warehouse on-hand stock for a SKU and report any variance.',
    inputSchema: {
      warehouseId: z.number().int().positive().describe('Warehouse ID'),
      sku: z.string().min(1).describe('Product SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const reconciliation = await commerce.warehouse.reconcileBins(params.warehouseId, params.sku);
      return { success: true, reconciliation };
    },
  },
  {
    name: 'get_location',
    description: 'Get a warehouse location by ID.',
    inputSchema: {
      locationId: z.number().int().describe('Location ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const location = await commerce.warehouse.getLocation(params.locationId);
      if (!location) {
        return { success: false, error: 'Location not found' };
      }
      return { success: true, location };
    },
  },
  {
    name: 'list_locations',
    description: 'List warehouse locations.',
    inputSchema: {
      warehouseId: z.number().int().optional().describe('Optional warehouse ID filter'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const locations = await commerce.warehouse.listLocations(params.warehouseId);
      return { success: true, count: locations.length, locations };
    },
  },
  {
    name: 'list_pickable_locations',
    description: 'List pickable locations for a SKU in a warehouse.',
    inputSchema: {
      warehouseId: z.number().int().describe('Warehouse ID'),
      sku: z.string().min(1).describe('SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const locations = await commerce.warehouse.getPickableLocations(
        params.warehouseId,
        params.sku,
      );
      return { success: true, count: locations.length, locations };
    },
  },
  {
    name: 'get_warehouse_sku_available_quantity',
    description: 'Get total available quantity for a SKU in a warehouse.',
    inputSchema: {
      warehouseId: z.number().int().describe('Warehouse ID'),
      sku: z.string().min(1).describe('SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const quantity = await commerce.warehouse.getTotalAvailable(params.warehouseId, params.sku);
      return { success: true, warehouseId: params.warehouseId, sku: params.sku, quantity };
    },
  },
  {
    name: 'count_warehouses',
    description: 'Count warehouses.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const count = await commerce.warehouse.countWarehouses();
      return { success: true, count };
    },
  },
  {
    name: 'list_warehouse_zones',
    description: 'List storage zones configured for a warehouse.',
    inputSchema: {
      warehouseId: z.number().int().describe('Warehouse ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const zones = await commerce.warehouse.getZones(params.warehouseId);
      return { success: true, warehouseId: params.warehouseId, count: zones.length, zones };
    },
  },
  {
    name: 'list_warehouse_bins',
    description:
      'List storage bins with optional warehouse, zone, bin type, and active filters, with pagination.',
    inputSchema: {
      warehouseId: z.number().int().optional().describe('Filter by warehouse ID'),
      zone: z
        .string()
        .min(1)
        .optional()
        .describe('Filter by the zone recorded on the bin (the text given at creation)'),
      binType: z
        .enum(['pick', 'bulk', 'receiving', 'staging', 'quarantine', 'returns'])
        .optional()
        .describe('Filter by bin type'),
      isActive: z.boolean().optional().describe('Filter by whether the bin is active'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const bins = await commerce.warehouse.listBins(params);
      return { success: true, count: bins.length, bins };
    },
  },
  {
    name: 'get_bin_levels',
    description: 'List SKU stock quantities currently stored in a warehouse bin.',
    inputSchema: {
      binId: z.number().int().describe('Bin ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const levels = await commerce.warehouse.getBinLevels(params.binId);
      return { success: true, binId: params.binId, count: levels.length, levels };
    },
  },
  {
    name: 'get_bin_levels_for_sku',
    description: 'List bin-level stock quantities for a SKU across a warehouse.',
    inputSchema: {
      warehouseId: z.number().int().describe('Warehouse ID'),
      sku: z.string().min(1).describe('Product SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const levels = await commerce.warehouse.getBinLevelsForSku(params.warehouseId, params.sku);
      return {
        success: true,
        warehouseId: params.warehouseId,
        sku: params.sku,
        count: levels.length,
        levels,
      };
    },
  },
  {
    name: 'get_warehouse_sku_inventory',
    description: 'List location-by-location inventory breakdown for a SKU in a warehouse.',
    inputSchema: {
      warehouseId: z.number().int().describe('Warehouse ID'),
      sku: z.string().min(1).describe('Product SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const locations = await commerce.warehouse.getInventoryForSku(params.warehouseId, params.sku);
      return {
        success: true,
        warehouseId: params.warehouseId,
        sku: params.sku,
        count: locations.length,
        locations,
      };
    },
  },
  {
    name: 'get_warehouse_sku_on_hand',
    description: 'Get total physical on-hand quantity for a SKU in a warehouse.',
    inputSchema: {
      warehouseId: z.number().int().describe('Warehouse ID'),
      sku: z.string().min(1).describe('Product SKU'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const onHand = await commerce.warehouse.getTotalOnHand(params.warehouseId, params.sku);
      return { success: true, warehouseId: params.warehouseId, sku: params.sku, onHand };
    },
  },
  {
    name: 'list_warehouse_movements',
    description: 'List inventory movement history across warehouse locations.',
    inputSchema: {
      warehouseId: z.number().int().optional().describe('Filter by warehouse ID'),
      sku: z.string().min(1).optional().describe('Filter by SKU'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const movements = await commerce.warehouse.getMovements(params);
      return { success: true, count: movements.length, movements };
    },
  },
  {
    name: 'get_warehouse_zone',
    description: 'Get details of a warehouse storage zone by ID.',
    inputSchema: {
      zoneId: z.number().int().describe('Zone ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const zone = await commerce.warehouse.getZone(params.zoneId);
      if (!zone) return { success: false, error: `Warehouse zone ${params.zoneId} not found` };
      return { success: true, zone };
    },
  },
  {
    name: 'get_warehouse_bin',
    description: 'Get details of a warehouse storage bin by ID or by warehouseId + code.',
    inputSchema: {
      binId: z.number().int().optional().describe('Bin ID'),
      warehouseId: z.number().int().optional().describe('Warehouse ID (required with code)'),
      code: z.string().min(1).optional().describe('Bin code within warehouse'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const bin =
        params.binId !== undefined
          ? await commerce.warehouse.getBin(params.binId)
          : params.warehouseId !== undefined && params.code
            ? await commerce.warehouse.getBinByCode(params.warehouseId, params.code)
            : null;
      if (!bin) return { success: false, error: 'Warehouse bin not found' };
      return { success: true, bin };
    },
  },
  {
    name: 'get_location_inventory',
    description: 'List all SKU inventory rows stored at a specific warehouse location ID.',
    inputSchema: {
      locationId: z.number().int().describe('Location ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const inventory = await commerce.warehouse.getLocationInventory(params.locationId);
      return { success: true, locationId: params.locationId, count: inventory.length, inventory };
    },
  },
  {
    name: 'list_location_inventory',
    description:
      'List warehouse location inventory rows with optional warehouse, location, and SKU filters.',
    inputSchema: {
      warehouseId: z.number().int().optional().describe('Filter by warehouse ID'),
      locationId: z.number().int().optional().describe('Filter by location ID'),
      sku: z.string().min(1).optional().describe('Filter by SKU'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const inventory = await commerce.warehouse.listLocationInventory(params);
      return { success: true, count: inventory.length, inventory };
    },
  },
]);

export default warehouseTools;
