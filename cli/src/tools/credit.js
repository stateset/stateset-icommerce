/**
 * Credit Tools Module
 *
 * MCP tool definitions for customer credit accounts and checks.
 */

import { z } from 'zod';
import { nonnegativeDecimalString } from '../utils/decimal-schema.js';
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
]);

export default creditTools;
