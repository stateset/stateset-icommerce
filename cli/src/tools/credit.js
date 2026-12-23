/**
 * Credit Tools Module
 *
 * MCP tool definitions for customer credit accounts and checks.
 */

import { z } from 'zod';
import {
  decimalString,
  nonnegativeDecimalString,
  positiveDecimalString,
} from '../utils/decimal-schema.js';
import { applyRequired } from '../utils/apply-guard.js';

const withPolicyDomain = (policyDomain, tools) => tools.map((tool) => ({ policyDomain, ...tool }));

export const creditTools = withPolicyDomain('credit', [
  {
    name: 'list_credit_accounts',
    description: 'List credit accounts.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const creditAccounts = await commerce.credit.listCreditAccounts();
      return { success: true, count: creditAccounts.length, creditAccounts };
    },
  },
  {
    name: 'get_credit_account',
    description: 'Get a credit account by account ID or customer ID.',
    inputSchema: {
      creditAccountId: z.string().min(1).optional().describe('Credit account ID'),
      customerId: z.string().min(1).optional().describe('Customer ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const creditAccount = params.creditAccountId
        ? await commerce.credit.getCreditAccount(params.creditAccountId)
        : params.customerId
          ? await commerce.credit.getCreditAccountByCustomer(params.customerId)
          : null;
      if (!creditAccount) {
        return { success: false, error: 'Credit account not found' };
      }
      return { success: true, creditAccount };
    },
  },
  {
    name: 'create_credit_account',
    description: 'Create a customer credit account.',
    inputSchema: {
      customerId: z.string().min(1).describe('Customer ID'),
      creditLimit: nonnegativeDecimalString.describe('Credit limit'),
      paymentTerms: z.string().min(1).optional().describe('Payment terms'),
      notes: z.string().max(2000).optional().describe('Optional notes'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Create credit account', params);
      }

      const creditAccount = await commerce.credit.createCreditAccount({
        customerId: params.customerId,
        creditLimit: params.creditLimit,
        paymentTerms: params.paymentTerms,
        notes: params.notes,
      });
      return { success: true, message: 'Credit account created', creditAccount };
    },
  },
  {
    name: 'check_customer_credit',
    description: 'Check customer credit availability for an order amount.',
    inputSchema: {
      customerId: z.string().min(1).describe('Customer ID'),
      orderAmount: nonnegativeDecimalString.describe('Order amount'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const creditCheck = await commerce.credit.checkCredit(params.customerId, params.orderAmount);
      return { success: true, creditCheck };
    },
  },
  {
    name: 'adjust_credit_limit',
    description: 'Adjust a customer credit limit.',
    inputSchema: {
      customerId: z.string().min(1).describe('Customer ID'),
      newLimit: nonnegativeDecimalString.describe('New credit limit'),
      reason: z.string().min(1).max(2000).describe('Adjustment reason'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Adjust credit limit', params);
      }

      const creditAccount = await commerce.credit.adjustCreditLimit(
        params.customerId,
        params.newLimit,
        params.reason,
      );
      return { success: true, message: 'Credit limit adjusted', creditAccount };
    },
  },
  {
    name: 'suspend_credit_account',
    description: 'Suspend a customer credit account.',
    inputSchema: {
      customerId: z.string().min(1).describe('Customer ID'),
      reason: z.string().min(1).max(2000).describe('Suspension reason'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Suspend credit account', params);
      }

      const creditAccount = await commerce.credit.suspendCreditAccount(
        params.customerId,
        params.reason,
      );
      return { success: true, message: 'Credit account suspended', creditAccount };
    },
  },
  {
    name: 'reactivate_credit_account',
    description: 'Reactivate a customer credit account.',
    inputSchema: {
      customerId: z.string().min(1).describe('Customer ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Reactivate credit account', params);
      }

      const creditAccount = await commerce.credit.reactivateCreditAccount(params.customerId);
      return { success: true, message: 'Credit account reactivated', creditAccount };
    },
  },
  {
    name: 'list_over_limit_credit_accounts',
    description: 'List over-limit credit accounts.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const creditAccounts = await commerce.credit.getOverLimitCustomers();
      return { success: true, count: creditAccounts.length, creditAccounts };
    },
  },
  {
    name: 'get_credit_aging_report',
    description: 'Get credit accounts aging breakdown across aging buckets.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const entries = await commerce.credit.getAgingReport();
      return { success: true, count: entries.length, entries };
    },
  },
  {
    name: 'list_credit_holds',
    description: 'List credit holds with optional customer, order, and status filters.',
    inputSchema: {
      customerId: z.string().uuid().optional().describe('Filter by customer ID'),
      orderId: z.string().uuid().optional().describe('Filter by order ID'),
      status: z.string().optional().describe('Filter by hold status'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const holds = await commerce.credit.listHolds(params);
      return { success: true, count: holds.length, holds };
    },
  },
  {
    name: 'get_active_credit_holds',
    description: 'List active credit holds for a specific customer.',
    inputSchema: {
      customerId: z.string().uuid().describe('Customer ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const holds = await commerce.credit.getActiveHolds(params.customerId);
      return { success: true, customerId: params.customerId, count: holds.length, holds };
    },
  },
  {
    name: 'list_credit_applications',
    description:
      'List customer credit limit applications with optional customer and status filters.',
    inputSchema: {
      customerId: z.string().uuid().optional().describe('Filter by customer ID'),
      status: z.string().optional().describe('Filter by application status'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const applications = await commerce.credit.listApplications(params);
      return { success: true, count: applications.length, applications };
    },
  },
  {
    name: 'list_credit_transactions',
    description: 'List credit account transactions (charges, payments, reservations, releases).',
    inputSchema: {
      customerId: z.string().uuid().optional().describe('Filter by customer ID'),
      limit: z.number().int().min(1).max(200).optional(),
      offset: z.number().int().nonnegative().optional(),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const transactions = await commerce.credit.listTransactions(params);
      return { success: true, count: transactions.length, transactions };
    },
  },
  {
    name: 'get_credit_hold',
    description: 'Get details of a single credit hold by ID.',
    inputSchema: {
      holdId: z.string().uuid().describe('Credit hold ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const hold = await commerce.credit.getHold(params.holdId);
      if (!hold) return { success: false, error: `Credit hold ${params.holdId} not found` };
      return { success: true, hold };
    },
  },
  {
    name: 'get_credit_application',
    description: 'Get details of a customer credit limit application by ID.',
    inputSchema: {
      applicationId: z.string().uuid().describe('Credit application ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const application = await commerce.credit.getApplication(params.applicationId);
      if (!application) {
        return { success: false, error: `Credit application ${params.applicationId} not found` };
      }
      return { success: true, application };
    },
  },
  {
    name: 'update_credit_account',
    description:
      'Update credit limit, status, payment terms, risk rating, or notes on a credit account.',
    inputSchema: {
      creditAccountId: z.string().uuid().describe('Credit account ID'),
      creditLimit: nonnegativeDecimalString.optional().describe('New credit limit'),
      status: z
        .enum(['active', 'suspended', 'on_hold', 'closed', 'pending_review'])
        .optional()
        .describe('Credit account status'),
      paymentTerms: z.string().min(1).max(200).optional().describe('Payment terms'),
      riskRating: z.enum(['low', 'medium', 'high', 'critical']).optional().describe('Risk rating'),
      notes: z.string().max(2000).optional().describe('Account notes'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Update credit account', params);
      }

      const creditAccount = await commerce.credit.updateCreditAccount(params.creditAccountId, {
        creditLimit: params.creditLimit,
        status: params.status,
        paymentTerms: params.paymentTerms,
        riskRating: params.riskRating,
        notes: params.notes,
      });
      return { success: true, message: 'Credit account updated', creditAccount };
    },
  },
  {
    name: 'reserve_credit',
    description: 'Reserve customer credit for an order.',
    inputSchema: {
      customerId: z.string().uuid().describe('Customer ID'),
      orderId: z.string().uuid().describe('Order ID'),
      amount: positiveDecimalString.describe('Reservation amount (exact decimal string)'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Reserve credit', params);
      }

      const creditAccount = await commerce.credit.reserveCredit(
        params.customerId,
        params.orderId,
        params.amount,
      );
      return { success: true, message: 'Credit reserved', creditAccount };
    },
  },
  {
    name: 'release_credit_reservation',
    description: 'Release a previously reserved credit hold for an order.',
    inputSchema: {
      customerId: z.string().uuid().describe('Customer ID'),
      orderId: z.string().uuid().describe('Order ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Release credit reservation', params);
      }

      const creditAccount = await commerce.credit.releaseCreditReservation(
        params.customerId,
        params.orderId,
      );
      return { success: true, message: 'Credit reservation released', creditAccount };
    },
  },
  {
    name: 'charge_credit',
    description: 'Charge an order amount against a customer credit account.',
    inputSchema: {
      customerId: z.string().uuid().describe('Customer ID'),
      orderId: z.string().uuid().describe('Order ID'),
      amount: positiveDecimalString.describe('Charge amount (exact decimal string)'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Charge credit', params);
      }

      const creditAccount = await commerce.credit.chargeCredit(
        params.customerId,
        params.orderId,
        params.amount,
      );
      return { success: true, message: 'Credit charged', creditAccount };
    },
  },
  {
    name: 'apply_credit_payment',
    description: 'Apply a payment toward a customer credit account balance.',
    inputSchema: {
      customerId: z.string().uuid().describe('Customer ID'),
      amount: positiveDecimalString.describe('Payment amount (exact decimal string)'),
      referenceId: z.string().uuid().optional().describe('Optional payment reference UUID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Apply credit payment', params);
      }

      const creditAccount = await commerce.credit.applyPayment(
        params.customerId,
        params.amount,
        params.referenceId,
      );
      return { success: true, message: 'Credit payment applied', creditAccount };
    },
  },
  {
    name: 'place_credit_hold',
    description: 'Place an active credit hold on a customer account or order.',
    inputSchema: {
      customerId: z.string().uuid().describe('Customer ID'),
      orderId: z.string().uuid().optional().describe('Optional order ID'),
      holdType: z
        .enum(['over_limit', 'past_due', 'manual', 'new_customer', 'high_risk'])
        .describe('Credit hold type'),
      holdAmount: nonnegativeDecimalString.describe('Hold amount (exact decimal string)'),
      reason: z.string().min(1).max(2000).describe('Reason for placing hold'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply, actorId }) => {
      if (!allowApply) {
        return applyRequired('Place credit hold', params);
      }

      const hold = await commerce.credit.placeHold({
        customerId: params.customerId,
        orderId: params.orderId,
        holdType: params.holdType,
        holdAmount: params.holdAmount,
        reason: params.reason,
        placedBy: actorId || undefined,
      });
      return { success: true, message: 'Credit hold placed', hold };
    },
  },
  {
    name: 'release_credit_hold',
    description: 'Release an active credit hold.',
    inputSchema: {
      holdId: z.string().uuid().describe('Credit hold ID'),
      releaseNotes: z.string().max(2000).optional().describe('Optional release notes'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply, actorId }) => {
      if (!allowApply) {
        return applyRequired('Release credit hold', params);
      }

      const hold = await commerce.credit.releaseHold({
        holdId: params.holdId,
        releasedBy: actorId || undefined,
        releaseNotes: params.releaseNotes,
      });
      return { success: true, message: 'Credit hold released', hold };
    },
  },
  {
    name: 'submit_credit_application',
    description: 'Submit a customer credit limit application.',
    inputSchema: {
      customerId: z.string().uuid().describe('Customer ID'),
      requestedLimit: positiveDecimalString.describe('Requested credit limit'),
      businessName: z.string().max(300).optional().describe('Business legal name'),
      taxId: z.string().max(100).optional().describe('Tax ID / EIN'),
      yearsInBusiness: z.number().int().nonnegative().optional().describe('Years in business'),
      annualRevenue: nonnegativeDecimalString.optional().describe('Annual revenue'),
      bankReference: z.string().max(500).optional().describe('Bank reference'),
      tradeReferences: z.string().max(2000).optional().describe('Trade references'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Submit credit application', params);
      }

      const application = await commerce.credit.submitApplication({
        customerId: params.customerId,
        requestedLimit: params.requestedLimit,
        businessName: params.businessName,
        taxId: params.taxId,
        yearsInBusiness: params.yearsInBusiness,
        annualRevenue: params.annualRevenue,
        bankReference: params.bankReference,
        tradeReferences: params.tradeReferences,
      });
      return { success: true, message: 'Credit application submitted', application };
    },
  },
  {
    name: 'review_credit_application',
    description: 'Review and approve, deny, or request more information on a credit application.',
    inputSchema: {
      applicationId: z.string().uuid().describe('Credit application ID'),
      status: z
        .enum(['under_review', 'approved', 'denied', 'more_info_needed'])
        .describe('Review decision status'),
      approvedLimit: nonnegativeDecimalString
        .optional()
        .describe('Approved credit limit (when approving)'),
      decisionNotes: z.string().max(2000).optional().describe('Decision notes'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply, actorId }) => {
      if (!allowApply) {
        return applyRequired('Review credit application', params);
      }
      if (!actorId) {
        return {
          success: false,
          error: 'Configure --actor (STATESET_ERP_ACTOR) for credit application reviewer identity',
        };
      }

      const application = await commerce.credit.reviewApplication({
        applicationId: params.applicationId,
        approvedLimit: params.approvedLimit,
        status: params.status,
        reviewedBy: actorId,
        decisionNotes: params.decisionNotes,
      });
      return { success: true, message: 'Credit application reviewed', application };
    },
  },
  {
    name: 'withdraw_credit_application',
    description: 'Withdraw a pending or under-review credit application.',
    inputSchema: {
      applicationId: z.string().uuid().describe('Credit application ID'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Withdraw credit application', params);
      }

      const application = await commerce.credit.withdrawApplication(params.applicationId);
      return { success: true, message: 'Credit application withdrawn', application };
    },
  },
  {
    name: 'record_credit_transaction',
    description: 'Record a credit ledger transaction entry against a customer credit account.',
    inputSchema: {
      customerId: z.string().uuid().describe('Customer ID'),
      transactionType: z
        .enum(['charge', 'payment', 'credit_memo', 'adjustment', 'write_off', 'limit_change'])
        .describe('Credit transaction type'),
      amount: decimalString.describe('Transaction amount (exact decimal string)'),
      referenceType: z.string().max(100).optional().describe('Optional reference entity type'),
      referenceId: z.string().uuid().optional().describe('Optional reference entity UUID'),
      notes: z.string().max(2000).optional().describe('Optional notes'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply) {
        return applyRequired('Record credit transaction', params);
      }

      const transaction = await commerce.credit.recordTransaction({
        customerId: params.customerId,
        transactionType: params.transactionType,
        amount: params.amount,
        referenceType: params.referenceType,
        referenceId: params.referenceId,
        notes: params.notes,
      });
      return { success: true, message: 'Credit transaction recorded', transaction };
    },
  },
]);

export default creditTools;
