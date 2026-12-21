/**
 * Warehouse Tools Module
 *
 * MCP tool definitions for warehouses and storage locations.
 */

import { z } from 'zod';
import { applyRequired } from '../utils/apply-guard.js';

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
