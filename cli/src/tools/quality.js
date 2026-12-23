/**
 * Quality Tools Module
 *
 * MCP tool definitions for inspections, NCRs, and quality holds.
 */

import { z } from 'zod';
import { positiveDecimalString } from '../utils/decimal-schema.js';
import { applyRequired } from '../utils/apply-guard.js';

const withPolicyDomain = (policyDomain, tools) => tools.map((tool) => ({ policyDomain, ...tool }));

/** The engine's NCR dispositions (`stateset_core::Disposition`, snake_case). */
export const NCR_DISPOSITIONS = [
  'use_as_is',
  'rework',
  'repair',
  'scrap',
  'return_to_vendor',
  'downgrade',
  'sort_and_screen',
];

/** Exact decimal quantity, as a string (never a float). */
const decimalString = z
  .string()
  .regex(/^\d+(\.\d+)?$/, 'Must be a non-negative decimal string, e.g. "5" or "2.5"');

export const qualityTools = withPolicyDomain('quality', [
  {
    name: 'list_inspections',
    description:
      'List quality inspections, optionally filtered by type, status, reference, inspector or date range.',
    inputSchema: {
      inspectionType: z.string().min(1).optional().describe('Filter by inspection type'),
      status: z.string().min(1).optional().describe('Filter by status'),
      referenceType: z.string().min(1).optional().describe('Filter by reference entity type'),
      referenceId: z.string().min(1).optional().describe('Filter by reference entity ID'),
      inspectorId: z.string().min(1).optional().describe('Filter by inspector ID'),
      fromDate: z
        .string()
        .min(1)
        .optional()
        .describe('Inclusive lower bound on created_at (RFC 3339)'),
      toDate: z
        .string()
        .min(1)
        .optional()
        .describe('Inclusive upper bound on created_at (RFC 3339)'),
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
      const inspections = await commerce.quality.listInspections({
        inspectionType: params.inspectionType,
        status: params.status,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
        inspectorId: params.inspectorId,
        fromDate: params.fromDate,
        toDate: params.toDate,
        limit: params.limit,
        offset: params.offset,
      });
      return { success: true, count: inspections.length, inspections };
    },
  },
  {
    name: 'get_inspection',
    description: 'Get a quality inspection by ID.',
    inputSchema: {
      inspectionId: z.string().min(1).describe('Inspection ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const inspection = await commerce.quality.getInspection(params.inspectionId);
      if (!inspection) {
        return { success: false, error: 'Inspection not found' };
      }
      return { success: true, inspection };
    },
  },
  {
    name: 'create_inspection',
    description: 'Create a quality inspection.',
    inputSchema: {
      inspectionType: z.string().min(1).describe('Inspection type'),
      referenceType: z.string().min(1).describe('Reference entity type'),
      referenceId: z.string().min(1).describe('Reference entity ID'),
      warehouseId: z.number().int().optional().describe('Optional warehouse ID'),
      items: z
        .array(
          z.object({
            sku: z.string().min(1),
            lotNumber: z.string().optional(),
            serialNumber: z.string().optional(),
            quantityToInspect: positiveDecimalString,
          }),
        )
        .optional()
        .describe('Inspection lines and exact quantities to inspect'),
      assignedTo: z.string().min(1).optional().describe('Optional assignee'),
      notes: z.string().max(2000).optional().describe('Optional notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create inspection', params);
      }

      const inspection = await commerce.quality.createInspection({
        inspectionType: params.inspectionType,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
        warehouseId: params.warehouseId,
        assignedTo: params.assignedTo,
        items: params.items?.map(({ quantityToInspect, ...line }) => ({
          ...line,
          quantityToInspectExact: quantityToInspect,
        })),
        notes: params.notes,
      });
      return { success: true, message: 'Inspection created', inspection };
    },
  },
  {
    name: 'start_inspection',
    description: 'Start a quality inspection.',
    inputSchema: {
      inspectionId: z.string().min(1).describe('Inspection ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Start inspection', params);
      }

      const inspection = await commerce.quality.startInspection(params.inspectionId);
      return { success: true, message: 'Inspection started', inspection };
    },
  },
  {
    name: 'complete_inspection',
    description: 'Complete a quality inspection.',
    inputSchema: {
      inspectionId: z.string().min(1).describe('Inspection ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Complete inspection', params);
      }

      const inspection = await commerce.quality.completeInspection(params.inspectionId);
      return { success: true, message: 'Inspection completed', inspection };
    },
  },
  {
    name: 'list_ncrs',
    description:
      'List non-conformance reports, optionally filtered by source, severity, status, SKU, lot, assignee or date range.',
    inputSchema: {
      source: z.string().min(1).optional().describe('Filter by NCR source'),
      severity: z.string().min(1).optional().describe('Filter by severity'),
      status: z.string().min(1).optional().describe('Filter by status'),
      sku: z.string().min(1).optional().describe('Filter by SKU'),
      lotNumber: z.string().min(1).optional().describe('Filter by lot number'),
      assignedTo: z.string().min(1).optional().describe('Filter by assignee'),
      fromDate: z
        .string()
        .min(1)
        .optional()
        .describe('Inclusive lower bound on created_at (RFC 3339)'),
      toDate: z
        .string()
        .min(1)
        .optional()
        .describe('Inclusive upper bound on created_at (RFC 3339)'),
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
      const ncrs = await commerce.quality.listNcrs({
        source: params.source,
        severity: params.severity,
        status: params.status,
        sku: params.sku,
        lotNumber: params.lotNumber,
        assignedTo: params.assignedTo,
        fromDate: params.fromDate,
        toDate: params.toDate,
        limit: params.limit,
        offset: params.offset,
      });
      return { success: true, count: ncrs.length, ncrs };
    },
  },
  {
    name: 'get_ncr',
    description: 'Get a non-conformance report by ID.',
    inputSchema: {
      ncrId: z.string().min(1).describe('NCR ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const ncr = await commerce.quality.getNcr(params.ncrId);
      if (!ncr) {
        return { success: false, error: 'NCR not found' };
      }
      return { success: true, ncr };
    },
  },
  {
    name: 'create_ncr',
    description: 'Create a non-conformance report.',
    inputSchema: {
      source: z.string().min(1).describe('NCR source'),
      severity: z.string().min(1).describe('Severity level'),
      sku: z.string().min(1).describe('SKU'),
      quantityAffected: z
        .union([positiveDecimalString, z.number().positive()])
        .describe('Affected quantity'),
      description: z.string().min(1).max(4000).describe('Issue description'),
      lotNumber: z.string().min(1).optional().describe('Optional lot number'),
      locationId: z.number().int().optional().describe('Optional location ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create NCR', params);
      }

      const ncr = await commerce.quality.createNcr({
        source: params.source,
        severity: params.severity,
        sku: params.sku,
        ...(typeof params.quantityAffected === 'string'
          ? { quantityAffectedExact: params.quantityAffected }
          : { quantityAffected: params.quantityAffected }),
        description: params.description,
        lotNumber: params.lotNumber,
        locationId: params.locationId,
      });
      return { success: true, message: 'NCR created', ncr };
    },
  },
  {
    name: 'close_ncr',
    description:
      'Close a non-conformance report. Closing requires a disposition (what was done with the ' +
      'non-conforming material): pass `disposition` (and optionally `dispositionQuantity`) to ' +
      'record it and close in one step. An NCR with no disposition recorded is refused.',
    inputSchema: {
      ncrId: z.string().min(1).describe('NCR ID'),
      disposition: z
        .enum(NCR_DISPOSITIONS)
        .optional()
        .describe('Disposition to record before closing. Required unless the NCR already has one.'),
      dispositionQuantity: decimalString
        .optional()
        .describe('Exact quantity the disposition covers, as a decimal string'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (params.dispositionQuantity !== undefined && params.disposition === undefined) {
        return {
          success: false,
          error: 'dispositionQuantity requires disposition',
        };
      }
      if (!allowApply) {
        return applyRequired('Close NCR', params);
      }

      if (params.disposition !== undefined) {
        await commerce.quality.updateNcr(params.ncrId, {
          disposition: params.disposition,
          dispositionQuantityExact: params.dispositionQuantity,
        });
      }
      const ncr = await commerce.quality.closeNcr(params.ncrId);
      return { success: true, message: 'NCR closed', ncr };
    },
  },
  {
    name: 'list_quality_holds',
    description: 'List quality holds.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const holds = await commerce.quality.listHolds();
      return { success: true, count: holds.length, holds };
    },
  },
  {
    name: 'get_quality_hold',
    description: 'Get a quality hold by ID.',
    inputSchema: {
      holdId: z.string().min(1).describe('Quality hold ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const hold = await commerce.quality.getHold(params.holdId);
      if (!hold) {
        return { success: false, error: 'Quality hold not found' };
      }
      return { success: true, hold };
    },
  },
  {
    name: 'create_quality_hold',
    description: 'Create a quality hold.',
    inputSchema: {
      sku: z.string().min(1).describe('SKU'),
      lotNumber: z.string().min(1).optional().describe('Optional lot number'),
      quantityHeld: z
        .union([positiveDecimalString, z.number().positive()])
        .describe('Quantity to hold'),
      reason: z.string().min(1).max(2000).describe('Hold reason'),
      holdType: z.string().min(1).describe('Hold type'),
      placedBy: z.string().min(1).optional().describe('User placing the hold'),
      locationId: z.number().int().optional().describe('Optional location ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create quality hold', params);
      }

      const hold = await commerce.quality.createHold({
        sku: params.sku,
        lotNumber: params.lotNumber,
        ...(typeof params.quantityHeld === 'string'
          ? { quantityHeldExact: params.quantityHeld }
          : { quantityHeld: params.quantityHeld }),
        reason: params.reason,
        holdType: params.holdType,
        placedBy: params.placedBy,
        locationId: params.locationId,
      });
      return { success: true, message: 'Quality hold created', hold };
    },
  },
  {
    name: 'release_quality_hold',
    description: 'Release a quality hold.',
    inputSchema: {
      holdId: z.string().min(1).describe('Quality hold ID'),
      releasedBy: z.string().min(1).describe('User releasing the hold'),
      notes: z.string().max(2000).optional().describe('Optional release notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Release quality hold', params);
      }

      const hold = await commerce.quality.releaseHold(
        params.holdId,
        params.releasedBy,
        params.notes,
      );
      return { success: true, message: 'Quality hold released', hold };
    },
  },
  {
    name: 'list_active_quality_holds',
    description: 'List active quality holds.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const holds = await commerce.quality.getActiveHolds();
      return { success: true, count: holds.length, holds };
    },
  },
  {
    name: 'count_active_quality_holds',
    description: 'Count active quality holds.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const count = await commerce.quality.countActiveHolds();
      return { success: true, count };
    },
  },
  {
    name: 'list_defect_codes',
    description: 'List quality defect codes with an optional category filter.',
    inputSchema: {
      category: z.string().min(1).optional().describe('Optional defect category filter'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const defectCodes = await commerce.quality.listDefectCodes(params.category);
      return { success: true, count: defectCodes.length, defectCodes };
    },
  },
  {
    name: 'get_defect_code',
    description: 'Get details for a specific quality defect code.',
    inputSchema: {
      code: z.string().min(1).describe('Defect code'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const defectCode = await commerce.quality.getDefectCode(params.code);
      if (!defectCode) {
        return { success: false, error: `Defect code ${params.code} not found` };
      }
      return { success: true, defectCode };
    },
  },
  {
    name: 'update_inspection',
    description: 'Update status, inspector, schedule, or notes on a quality inspection.',
    inputSchema: {
      inspectionId: z.string().uuid().describe('Inspection ID'),
      status: z
        .enum([
          'pending',
          'scheduled',
          'in_progress',
          'passed',
          'failed',
          'partial_pass',
          'on_hold',
          'cancelled',
        ])
        .optional()
        .describe('Updated inspection status'),
      inspectorId: z.string().min(1).max(200).optional().describe('Assigned inspector ID'),
      scheduledAt: z
        .string()
        .datetime({ offset: true })
        .optional()
        .describe('Scheduled inspection timestamp (RFC 3339)'),
      notes: z.string().max(4000).optional().describe('Updated inspection notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update inspection', params);
      }

      const inspection = await commerce.quality.updateInspection(params.inspectionId, {
        status: params.status,
        inspectorId: params.inspectorId,
        scheduledAt: params.scheduledAt,
        notes: params.notes,
      });
      return { success: true, message: 'Inspection updated', inspection };
    },
  },
  {
    name: 'record_inspection_result',
    description:
      'Record pass/fail quantities, defect codes, and measurements for an inspection item.',
    inputSchema: {
      itemId: z.string().uuid().describe('Inspection item ID'),
      quantityPassed: decimalString.describe('Exact decimal quantity passed'),
      quantityFailed: decimalString.describe('Exact decimal quantity failed'),
      result: z
        .enum(['pending', 'pass', 'fail', 'conditional_pass'])
        .describe('Item inspection outcome'),
      defectCodes: z.array(z.string().min(1)).optional().describe('Defect codes found'),
      measurements: z
        .string()
        .max(8000)
        .optional()
        .describe('Optional JSON-encoded measurements object'),
      notes: z.string().max(4000).optional().describe('Optional item inspection notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Record inspection result', params);
      }

      const item = await commerce.quality.recordInspectionResult({
        itemId: params.itemId,
        quantityPassed: params.quantityPassed,
        quantityFailed: params.quantityFailed,
        result: params.result,
        defectCodes: params.defectCodes,
        measurements: params.measurements,
        notes: params.notes,
      });
      return { success: true, message: 'Inspection result recorded', item };
    },
  },
  {
    name: 'cancel_ncr',
    description: 'Cancel an open non-conformance report opened in error.',
    inputSchema: {
      ncrId: z.string().uuid().describe('NCR ID'),
    },
    permission: 'delete',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Cancel NCR', params);
      }

      const ncr = await commerce.quality.cancelNcr(params.ncrId);
      return { success: true, message: 'NCR cancelled', ncr };
    },
  },
  {
    name: 'create_defect_code',
    description: 'Create a reusable quality defect code definition.',
    inputSchema: {
      code: z.string().min(1).max(64).describe('Unique defect code (e.g. "COSM-001")'),
      name: z.string().min(1).max(200).describe('Human-readable defect name'),
      description: z.string().max(2000).optional().describe('Detailed defect description'),
      category: z.string().min(1).max(100).describe('Defect category (e.g. cosmetic, dimensional)'),
      severity: z.enum(['critical', 'major', 'minor', 'observation']).describe('Default severity'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create defect code', params);
      }

      const defectCode = await commerce.quality.createDefectCode({
        code: params.code,
        name: params.name,
        description: params.description,
        category: params.category,
        severity: params.severity,
      });
      return { success: true, message: 'Defect code created', defectCode };
    },
  },
  {
    name: 'deactivate_defect_code',
    description: 'Deactivate an existing quality defect code.',
    inputSchema: {
      defectCodeId: z.string().uuid().describe('Defect code ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Deactivate defect code', params);
      }

      await commerce.quality.deactivateDefectCode(params.defectCodeId);
      return {
        success: true,
        message: 'Defect code deactivated',
        deactivated: true,
        defectCodeId: params.defectCodeId,
      };
    },
  },
]);

export default qualityTools;
