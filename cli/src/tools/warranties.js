/**
 * Warranty Tools Module
 *
 * MCP tool definitions for warranty creation and claim management.
 * Modularized from mcp-server.js for better maintainability.
 */

import { z } from 'zod';
import { applyRequired } from '../utils/apply-guard.js';

/**
 * Warranty tool definitions
 */
export const warrantyTools = [
  {
    name: 'list_warranties',
    description: 'List all warranties.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const warranties = await commerce.warranties.list();
      const count = await commerce.warranties.count();
      return { success: true, count, warranties };
    },
  },

  {
    name: 'get_warranty',
    description: 'Get a warranty by ID.',
    inputSchema: {
      warrantyId: z.string().min(1).describe('Warranty ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const warranty = await commerce.warranties.get(params.warrantyId);
      if (!warranty) {
        return { success: false, error: 'Warranty not found' };
      }
      return { success: true, warranty };
    },
  },

  {
    name: 'create_warranty',
    description: 'Create a warranty for a product.',
    inputSchema: {
      customerId: z.string().min(1).describe('Customer ID (required)'),
      orderId: z.string().optional().describe('Order ID'),
      productId: z.string().optional().describe('Product ID'),
      warrantyType: z
        .enum(['standard', 'extended', 'limited', 'lifetime'])
        .optional()
        .describe('Warranty type'),
      durationMonths: z.number().int().positive().optional().describe('Duration in months'),
      serialNumber: z.string().min(1).optional().describe('Serial number covered by the warranty'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create warranty', params);
      }

      const warranty = await commerce.warranties.create({
        customerId: params.customerId,
        orderId: params.orderId,
        productId: params.productId,
        warrantyType: params.warrantyType || 'standard',
        durationMonths: params.durationMonths || 12,
        serialNumber: params.serialNumber,
      });
      return { success: true, message: 'Warranty created', warranty };
    },
  },

  {
    name: 'create_warranty_claim',
    description: 'File a warranty claim.',
    inputSchema: {
      warrantyId: z.string().min(1).describe('Warranty ID'),
      issueDescription: z.string().min(1).max(1000).optional().describe('Issue description'),
      description: z
        .string()
        .min(1)
        .max(1000)
        .optional()
        .describe('Deprecated alias for issueDescription'),
      contactEmail: z.string().email().optional().describe('Contact email for claim follow-up'),
      contactPhone: z
        .string()
        .min(1)
        .max(50)
        .optional()
        .describe('Contact phone for claim follow-up'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const issueDescription = params.issueDescription || params.description;
      if (!issueDescription) {
        return { success: false, error: 'issueDescription is required' };
      }

      if (!allowApply) {
        return applyRequired('Create claim', {
          ...params,
          issueDescription,
        });
      }

      const claim = await commerce.warranties.createClaim({
        warrantyId: params.warrantyId,
        issueDescription,
        contactEmail: params.contactEmail,
        contactPhone: params.contactPhone,
      });
      return { success: true, message: 'Claim filed', claim };
    },
  },

  {
    name: 'approve_warranty_claim',
    description: 'Approve a warranty claim.',
    inputSchema: {
      claimId: z.string().min(1).describe('Claim ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { claimId } = params;
      if (!allowApply) {
        return applyRequired('Approve claim', params);
      }

      const claim = await commerce.warranties.approveClaim(claimId);
      return { success: true, message: 'Claim approved', claim };
    },
  },

  {
    name: 'deny_warranty_claim',
    description: 'Deny a warranty claim with a reason.',
    inputSchema: {
      claimId: z.string().min(1).describe('Claim ID'),
      reason: z.string().min(1).max(1000).describe('Reason for denial'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Deny claim', params);
      }

      const claim = await commerce.warranties.denyClaim(params.claimId, params.reason);
      return { success: true, message: 'Claim denied', claim };
    },
  },

  {
    name: 'complete_warranty_claim',
    description: 'Complete a warranty claim with a final resolution.',
    inputSchema: {
      claimId: z.string().min(1).describe('Claim ID'),
      resolution: z
        .enum(['repair', 'replacement', 'refund', 'store_credit', 'denied'])
        .describe('Final claim resolution'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Complete claim', params);
      }

      const claim = await commerce.warranties.completeClaim(params.claimId, params.resolution);
      return { success: true, message: 'Claim completed', claim };
    },
  },
  {
    name: 'list_warranty_claims',
    description: 'List warranty claims with optional warranty, customer, and status filters.',
    inputSchema: {
      warrantyId: z.string().uuid().optional().describe('Filter by warranty ID'),
      customerId: z.string().uuid().optional().describe('Filter by customer ID'),
      status: z.string().optional().describe('Filter by claim status'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const claims = await commerce.warranties.listClaims(params);
      return { success: true, count: claims.length, claims };
    },
  },
  {
    name: 'get_warranty_claim',
    description: 'Get details of a single warranty claim by ID.',
    inputSchema: {
      claimId: z.string().uuid().describe('Warranty claim ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const claim = await commerce.warranties.getClaim(params.claimId);
      if (!claim) {
        return { success: false, error: `Warranty claim ${params.claimId} not found` };
      }
      return { success: true, claim };
    },
  },
  {
    name: 'get_claims_for_warranty',
    description: 'List all claims filed against a specific warranty.',
    inputSchema: {
      warrantyId: z.string().uuid().describe('Warranty ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const claims = await commerce.warranties.getClaims(params.warrantyId);
      return { success: true, warrantyId: params.warrantyId, count: claims.length, claims };
    },
  },
  {
    name: 'update_warranty',
    description: 'Update warranty status, serial number, end date, coverage terms, or notes.',
    inputSchema: {
      warrantyId: z.string().min(1).describe('Warranty ID'),
      status: z
        .enum(['active', 'expired', 'voided', 'transferred'])
        .optional()
        .describe('Updated warranty status'),
      serialNumber: z.string().min(1).max(255).optional().describe('Updated serial number'),
      endDate: z
        .string()
        .datetime({ offset: true })
        .optional()
        .describe('Updated coverage end date (RFC 3339)'),
      coverageDescription: z.string().max(2000).optional().describe('Updated coverage description'),
      terms: z.string().max(4000).optional().describe('Updated terms and conditions'),
      notes: z.string().max(2000).optional().describe('Updated notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update warranty', params);
      }

      const warranty = await commerce.warranties.update(params.warrantyId, {
        status: params.status,
        serialNumber: params.serialNumber,
        endDate: params.endDate,
        coverageDescription: params.coverageDescription,
        terms: params.terms,
        notes: params.notes,
      });
      return { success: true, message: 'Warranty updated', warranty };
    },
  },
  {
    name: 'void_warranty',
    description: 'Void an active or transferred warranty so no further claims can be filed.',
    inputSchema: {
      warrantyId: z.string().min(1).describe('Warranty ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Void warranty', params);
      }

      const warranty = await commerce.warranties.void(params.warrantyId);
      return { success: true, message: 'Warranty voided', warranty };
    },
  },
  {
    name: 'expire_warranty',
    description: 'Mark an active or transferred warranty as expired.',
    inputSchema: {
      warrantyId: z.string().min(1).describe('Warranty ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Expire warranty', params);
      }

      const warranty = await commerce.warranties.expire(params.warrantyId);
      return { success: true, message: 'Warranty expired', warranty };
    },
  },
  {
    name: 'transfer_warranty',
    description: 'Transfer an active warranty to a different customer.',
    inputSchema: {
      warrantyId: z.string().min(1).describe('Warranty ID'),
      newCustomerId: z.string().min(1).describe('Target customer ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Transfer warranty', params);
      }

      const warranty = await commerce.warranties.transfer(params.warrantyId, params.newCustomerId);
      return { success: true, message: 'Warranty transferred', warranty };
    },
  },
  {
    name: 'update_warranty_claim',
    description:
      'Update a warranty claim status, resolution, repair cost, refund amount, replacement product, or notes.',
    inputSchema: {
      claimId: z.string().min(1).describe('Warranty claim ID'),
      status: z
        .enum([
          'submitted',
          'under_review',
          'info_requested',
          'approved',
          'denied',
          'in_progress',
          'completed',
          'cancelled',
        ])
        .optional()
        .describe('Updated claim status'),
      resolution: z
        .enum(['none', 'repair', 'replacement', 'refund', 'store_credit', 'denied'])
        .optional()
        .describe('Updated claim resolution'),
      repairCost: z
        .string()
        .regex(/^(0|[1-9]\d{0,17})(\.\d{1,6})?$/)
        .optional()
        .describe('Exact decimal repair cost'),
      replacementProductId: z.string().uuid().optional().describe('Replacement product ID'),
      refundAmount: z
        .string()
        .regex(/^(0|[1-9]\d{0,17})(\.\d{1,6})?$/)
        .optional()
        .describe('Exact decimal refund amount'),
      denialReason: z.string().max(1000).optional().describe('Denial reason'),
      internalNotes: z.string().max(2000).optional().describe('Internal handling notes'),
      customerNotes: z.string().max(2000).optional().describe('Customer-facing notes'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update warranty claim', params);
      }

      const claim = await commerce.warranties.updateClaim(params.claimId, {
        status: params.status,
        resolution: params.resolution,
        repairCost: params.repairCost,
        replacementProductId: params.replacementProductId,
        refundAmount: params.refundAmount,
        denialReason: params.denialReason,
        internalNotes: params.internalNotes,
        customerNotes: params.customerNotes,
      });
      return { success: true, message: 'Warranty claim updated', claim };
    },
  },
  {
    name: 'cancel_warranty_claim',
    description: 'Cancel an open warranty claim.',
    inputSchema: {
      claimId: z.string().min(1).describe('Warranty claim ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Cancel warranty claim', params);
      }

      const claim = await commerce.warranties.cancelClaim(params.claimId);
      return { success: true, message: 'Warranty claim cancelled', claim };
    },
  },
];

export default warrantyTools;
