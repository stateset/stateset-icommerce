/**
 * Tests for the finance server actions (GL + AP).
 *
 * Server actions bypass the API middleware, so every exported action in
 * `@/app/actions/finance` must enforce the admin session itself via
 * `requireAdminSession()`. These tests lock down that contract, plus the
 * dry-run/real-close option wiring and input validation.
 *
 * @module tests/unit/app/actions/finance
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
vi.mock('server-only', () => ({}));
import { ADMIN_SESSION_COOKIE } from '@/lib/shared/auth-session';

// Mock next/headers cookies() — must be before imports
const cookieStore = vi.hoisted(() => new Map<string, { value: string }>());
vi.mock('next/headers', () => ({
  cookies: vi.fn(() =>
    Promise.resolve({
      get: (name: string) => cookieStore.get(name),
      set: (name: string, value: string, _opts?: unknown) => {
        cookieStore.set(name, { value });
      },
      delete: (name: string) => {
        cookieStore.delete(name);
      },
    }),
  ),
}));

// Mock the embedded engine wrappers. Enumerate every named export explicitly
// (a Proxy-based mock makes the module look thenable and hangs the import).
vi.mock('@/lib/embedded', () => ({
  generalLedgerApi: {
    getAutoPostingConfig: vi.fn().mockResolvedValue(null),
    setAutoPostingConfig: vi.fn(),
    listAccounts: vi.fn().mockResolvedValue([]),
    getTrialBalance: vi.fn().mockResolvedValue({
      asOfDate: '2026-07-20',
      totalDebits: 100,
      totalCredits: 100,
      isBalanced: true,
    }),
    listJournalEntries: vi.fn().mockResolvedValue([]),
    createJournalEntry: vi.fn().mockResolvedValue({
      id: 'je_created_1',
      entryNumber: 'JE-2099',
      entryDate: '2026-07-20',
      description: 'Accrual entry',
      status: 'draft',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    postJournalEntry: vi.fn().mockResolvedValue({
      id: 'je_1',
      entryNumber: 'JE-2001',
      entryDate: '2026-07-20',
      description: 'Accrual entry',
      status: 'posted',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    reverseJournalEntry: vi.fn().mockResolvedValue({
      id: 'je_rev_1',
      entryNumber: 'JE-REV-2001',
      entryDate: '2026-07-31',
      description: 'Reversal of JE-2001',
      status: 'posted',
      createdAt: '2026-07-31T00:00:00.000Z',
    }),
    listPeriods: vi.fn().mockResolvedValue([]),
    closeMonth: vi.fn().mockResolvedValue({
      periodId: 'per_1',
      periodName: '2026-02',
      dryRun: true,
      depreciation: { status: 'dry_run', entryCount: 0, totalAmount: '0.00', warnings: [] },
      revenueRecognition: { status: 'dry_run', entryCount: 0, totalAmount: '0.00', warnings: [] },
      fxRevaluation: { status: 'dry_run', entryCount: 0, totalAmount: '0.00', warnings: [] },
      periodClose: { status: 'dry_run', entryCount: 0, totalAmount: '0.00', warnings: [] },
      periodStatus: 'open',
    }),
  },
  accountsPayableApi: {
    listBills: vi.fn().mockResolvedValue([]),
    getAgingSummary: vi.fn().mockResolvedValue({
      current: 0,
      days130: 0,
      days3160: 0,
      days6190: 0,
      daysOver90: 0,
      total: 0,
    }),
  },
  accountsReceivableApi: {
    getAgingSummary: vi.fn().mockResolvedValue({
      current: 0,
      days130: 0,
      days3160: 0,
      days6190: 0,
      daysOver90: 0,
      total: 0,
    }),
    getDso: vi.fn().mockResolvedValue(31.5),
    listInvoices: vi.fn().mockResolvedValue([]),
  },
  fixedAssetsApi: {
    list: vi.fn().mockResolvedValue([]),
    get: vi.fn().mockResolvedValue({
      id: 'fa_1',
      assetNumber: 'FA-5000',
      name: 'Forklift A',
      category: 'equipment',
      acquisitionDate: '2025-06-01',
      acquisitionCost: '42000.00',
      salvageValue: '2000.00',
      usefulLifeMonths: 120,
      depreciationMethod: 'straight_line',
      status: 'in_service',
      inServiceDate: '2025-06-01',
      accumulatedDepreciation: '14000.00',
      bookValue: '28000.00',
      currency: 'USD',
      createdAt: '2025-06-01T00:00:00.000Z',
      updatedAt: '2025-06-01T00:00:00.000Z',
    }),
    create: vi.fn().mockResolvedValue({
      id: 'fa_new_1',
      assetNumber: 'FA-5099',
      name: 'Pallet Jack',
      category: 'equipment',
      acquisitionDate: '2026-07-20',
      acquisitionCost: '10000.30',
      salvageValue: '0.20',
      usefulLifeMonths: 60,
      depreciationMethod: 'straight_line',
      status: 'draft',
      accumulatedDepreciation: '0.00',
      bookValue: '10000.30',
      currency: 'USD',
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    placeInService: vi.fn().mockResolvedValue({
      id: 'fa_draft_1',
      assetNumber: 'FA-5001',
      name: 'Packing Line',
      category: 'equipment',
      acquisitionDate: '2026-07-01',
      acquisitionCost: '96000.00',
      salvageValue: '6000.00',
      usefulLifeMonths: 96,
      depreciationMethod: 'straight_line',
      status: 'in_service',
      inServiceDate: '2026-07-20',
      accumulatedDepreciation: '0.00',
      bookValue: '96000.00',
      currency: 'USD',
      createdAt: '2026-07-01T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    generateSchedule: vi.fn().mockResolvedValue({
      assetId: 'fa_1',
      method: 'straight_line',
      entries: [
        {
          period: 1,
          amount: '333.33',
          accumulated: '333.33',
          bookValue: '41666.67',
          status: 'scheduled',
        },
        {
          period: 2,
          amount: '333.34',
          accumulated: '666.67',
          bookValue: '41333.33',
          status: 'scheduled',
        },
      ],
      totalDepreciation: '666.67',
    }),
    getSchedule: vi.fn().mockResolvedValue(null),
    postDepreciation: vi.fn().mockResolvedValue({
      id: 'fa_1',
      assetNumber: 'FA-5000',
      name: 'Forklift A',
      category: 'equipment',
      acquisitionDate: '2025-06-01',
      acquisitionCost: '42000.00',
      salvageValue: '2000.00',
      usefulLifeMonths: 120,
      depreciationMethod: 'straight_line',
      status: 'in_service',
      inServiceDate: '2025-06-01',
      accumulatedDepreciation: '14666.67',
      bookValue: '27333.33',
      currency: 'USD',
      createdAt: '2025-06-01T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    dispose: vi.fn().mockResolvedValue({
      id: 'fa_1',
      assetNumber: 'FA-5000',
      name: 'Forklift A',
      category: 'equipment',
      acquisitionDate: '2025-06-01',
      acquisitionCost: '42000.00',
      salvageValue: '2000.00',
      usefulLifeMonths: 120,
      depreciationMethod: 'straight_line',
      status: 'disposed',
      inServiceDate: '2025-06-01',
      accumulatedDepreciation: '14000.00',
      bookValue: '28000.00',
      currency: 'USD',
      createdAt: '2025-06-01T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    writeOff: vi.fn().mockResolvedValue({
      id: 'fa_1',
      assetNumber: 'FA-5000',
      name: 'Forklift A',
      category: 'equipment',
      acquisitionDate: '2025-06-01',
      acquisitionCost: '42000.00',
      salvageValue: '2000.00',
      usefulLifeMonths: 120,
      depreciationMethod: 'straight_line',
      status: 'written_off',
      inServiceDate: '2025-06-01',
      accumulatedDepreciation: '14000.00',
      bookValue: '28000.00',
      currency: 'USD',
      createdAt: '2025-06-01T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
  },
  revenueRecognitionApi: {
    listContracts: vi.fn().mockResolvedValue([]),
    getSchedule: vi.fn().mockResolvedValue({
      obligationId: 'rc_1_ob_1',
      method: 'ratable_over_time',
      entries: [
        { period: 1, periodStart: '2026-01-01', amount: '100.10', status: 'deferred' },
        { period: 2, periodStart: '2026-02-01', amount: '100.20', status: 'deferred' },
        { period: 3, periodStart: '2026-03-01', amount: '100.30', status: 'deferred' },
      ],
      totalAmount: '300.60',
      recognizedTotal: '0.00',
      deferredTotal: '300.60',
    }),
    generateSchedule: vi.fn().mockResolvedValue({
      obligationId: 'rc_1_ob_1',
      method: 'ratable_over_time',
      entries: [{ period: 1, periodStart: '2026-01-01', amount: '100.00', status: 'deferred' }],
      totalAmount: '100.00',
      recognizedTotal: '0.00',
      deferredTotal: '100.00',
    }),
    recognize: vi.fn().mockResolvedValue({
      obligationId: 'rc_1_ob_1',
      method: 'ratable_over_time',
      entries: [
        { period: 1, periodStart: '2026-01-01', amount: '100.10', status: 'recognized' },
        { period: 2, periodStart: '2026-02-01', amount: '100.20', status: 'recognized' },
        { period: 3, periodStart: '2026-03-01', amount: '100.30', status: 'deferred' },
      ],
      totalAmount: '300.60',
      recognizedTotal: '200.30',
      deferredTotal: '100.30',
    }),
  },
}));

import {
  getGlPostingConfig,
  setGlPostingConfig,
  getGlAccounts,
  getTrialBalance,
  getJournalEntries,
  getLedgerPageData,
  getGlPeriods,
  closeMonthDryRun,
  runCloseMonth,
  getBills,
  getApAgingSummary,
  getBillsPageData,
  getArAgingSummary,
  getReceivablesPageData,
  getFixedAssets,
  getAssetDepreciationSchedule,
  getRevenueContracts,
  previewOrCreateJournalEntry,
  postDraftJournalEntry,
  reversePostedJournalEntry,
  getRevenueSchedule,
  generateRevenueSchedule,
  recognizeRevenuePeriod,
  previewOrCreateFixedAsset,
  transitionFixedAsset,
  generateFixedAssetSchedule,
  postFixedAssetDepreciation,
} from '@/app/actions/finance';
import {
  generalLedgerApi,
  accountsPayableApi,
  accountsReceivableApi,
  fixedAssetsApi,
  revenueRecognitionApi,
} from '@/lib/embedded';

beforeEach(() => {
  cookieStore.clear();
  vi.clearAllMocks();
});

afterEach(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
});

const UNAUTHORIZED = { statusCode: 401, code: 'UNAUTHORIZED' };
const VALIDATION_ERROR = {
  name: 'ValidationError',
  statusCode: 422,
  code: 'VALIDATION_ERROR',
};

describe('finance actions auth guard', () => {
  describe('without a session', () => {
    it('rejects GL reads and never reaches the embedded engine', async () => {
      await expect(getGlPostingConfig()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(setGlPostingConfig({} as never)).rejects.toMatchObject(UNAUTHORIZED);
      expect(generalLedgerApi.setAutoPostingConfig).not.toHaveBeenCalled();
      await expect(getGlAccounts()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getTrialBalance('2026-07-20')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getJournalEntries()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getLedgerPageData('2026-07-20')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getGlPeriods()).rejects.toMatchObject(UNAUTHORIZED);
      expect(generalLedgerApi.listAccounts).not.toHaveBeenCalled();
      expect(generalLedgerApi.getTrialBalance).not.toHaveBeenCalled();
    });

    it('rejects AP reads', async () => {
      await expect(getBills()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getApAgingSummary()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getBillsPageData()).rejects.toMatchObject(UNAUTHORIZED);
      expect(accountsPayableApi.listBills).not.toHaveBeenCalled();
    });

    it('rejects AR, fixed-asset, and revenue reads', async () => {
      await expect(getArAgingSummary()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getReceivablesPageData()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getFixedAssets()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getAssetDepreciationSchedule('fa_1')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getRevenueContracts()).rejects.toMatchObject(UNAUTHORIZED);
      expect(accountsReceivableApi.getAgingSummary).not.toHaveBeenCalled();
      expect(fixedAssetsApi.list).not.toHaveBeenCalled();
      expect(revenueRecognitionApi.listContracts).not.toHaveBeenCalled();
    });

    it('rejects close-month actions', async () => {
      await expect(closeMonthDryRun('per_1')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(runCloseMonth('per_1')).rejects.toMatchObject(UNAUTHORIZED);
      expect(generalLedgerApi.closeMonth).not.toHaveBeenCalled();
    });

    it('rejects journal entry and revenue recognition control actions without a session', async () => {
      await expect(
        previewOrCreateJournalEntry({
          entryDate: '2026-07-20',
          description: 'Accrual',
          lines: [
            { accountId: 'gl_1000', debitAmount: '10.00' },
            { accountId: 'gl_4000', creditAmount: '10.00' },
          ],
        }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(postDraftJournalEntry('je_1')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(reversePostedJournalEntry('je_1', '2026-07-31')).rejects.toMatchObject(
        UNAUTHORIZED,
      );
      await expect(getRevenueSchedule('rc_1_ob_1')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(generateRevenueSchedule('rc_1_ob_1')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(recognizeRevenuePeriod('rc_1_ob_1', '2026-02-28')).rejects.toMatchObject(
        UNAUTHORIZED,
      );
      expect(generalLedgerApi.createJournalEntry).not.toHaveBeenCalled();
      expect(revenueRecognitionApi.recognize).not.toHaveBeenCalled();
    });

    it('rejects fixed asset write control actions without a session', async () => {
      await expect(
        previewOrCreateFixedAsset({
          name: 'Pallet Jack',
          category: 'equipment',
          acquisitionDate: '2026-07-20',
          acquisitionCost: '10000.00',
          salvageValue: '1000.00',
          usefulLifeMonths: 60,
          depreciationMethod: 'straight_line',
        }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        transitionFixedAsset({
          assetId: 'fa_1',
          action: 'write_off',
          date: '2026-07-20',
        }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(generateFixedAssetSchedule('fa_1')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(postFixedAssetDepreciation('fa_1', 1)).rejects.toMatchObject(UNAUTHORIZED);
      expect(fixedAssetsApi.create).not.toHaveBeenCalled();
      expect(fixedAssetsApi.writeOff).not.toHaveBeenCalled();
      expect(fixedAssetsApi.generateSchedule).not.toHaveBeenCalled();
      expect(fixedAssetsApi.postDepreciation).not.toHaveBeenCalled();
    });
  });

  describe('with a valid session cookie', () => {
    beforeEach(() => {
      cookieStore.set(ADMIN_SESSION_COOKIE, { value: 'test-session-token' });
      vi.stubGlobal(
        'fetch',
        vi.fn().mockResolvedValue({
          ok: true,
          json: async () => ({ user: { id: 'verified-admin', role: 'admin' } }),
        }),
      );
    });

    it('allows GL reads through to the embedded engine', async () => {
      await expect(getGlAccounts()).resolves.toEqual([]);
      expect(generalLedgerApi.listAccounts).toHaveBeenCalled();

      const trialBalance = await getTrialBalance('2026-07-20');
      expect(trialBalance.isBalanced).toBe(true);
      expect(generalLedgerApi.getTrialBalance).toHaveBeenCalledWith('2026-07-20');
    });

    it('aggregates the ledger page data in one action', async () => {
      const result = await getLedgerPageData('2026-07-01');
      expect(result).toMatchObject({
        accounts: [],
        journalEntries: [],
        trialBalance: { isBalanced: true },
      });
      expect(generalLedgerApi.getTrialBalance).toHaveBeenCalledWith('2026-07-01');
      expect(generalLedgerApi.listAccounts).toHaveBeenCalled();
      expect(generalLedgerApi.listJournalEntries).toHaveBeenCalled();
    });

    it('rejects a malformed as-of date before touching the engine', async () => {
      await expect(getTrialBalance('20-07-2026')).rejects.toThrow(/ISO date/);
      await expect(getLedgerPageData('not-a-date')).rejects.toThrow(/ISO date/);
      expect(generalLedgerApi.getTrialBalance).not.toHaveBeenCalled();
    });

    it('aggregates bills + aging for the bills page', async () => {
      const result = await getBillsPageData();
      expect(result).toMatchObject({ bills: [], aging: { total: '0' } });
      expect(accountsPayableApi.listBills).toHaveBeenCalled();
    });

    it('closeMonthDryRun always forces dryRun: true', async () => {
      await closeMonthDryRun('per_1');
      expect(generalLedgerApi.closeMonth).toHaveBeenCalledWith('per_1', { dryRun: true });
    });

    it('runCloseMonth passes dryRun: false and the closer identity', async () => {
      await runCloseMonth('per_1', 'dom@stateset.com');
      expect(generalLedgerApi.closeMonth).toHaveBeenCalledWith('per_1', {
        dryRun: false,
        closedBy: 'verified-admin',
      });
    });

    it('aggregates aging + DSO + per-customer rows for the receivables page', async () => {
      vi.mocked(accountsReceivableApi.listInvoices).mockResolvedValueOnce([
        {
          id: 'inv_1',
          invoiceNumber: 'INV-1',
          customerId: 'cus_1',
          status: 'sent',
          subtotal: 100,
          taxAmount: 0,
          total: 100,
          amountPaid: 0,
          // Far in the past — lands in the 90+ bucket
          dueDate: '2020-01-01',
          createdAt: '2020-01-01T00:00:00.000Z',
          updatedAt: '2020-01-01T00:00:00.000Z',
        },
        {
          id: 'inv_2',
          invoiceNumber: 'INV-2',
          customerId: 'cus_1',
          status: 'paid',
          subtotal: 50,
          taxAmount: 0,
          total: 50,
          amountPaid: 50,
          dueDate: '2020-01-01',
          createdAt: '2020-01-01T00:00:00.000Z',
          updatedAt: '2020-01-01T00:00:00.000Z',
        },
      ]);

      const result = await getReceivablesPageData();
      expect(result.dso).toBe(31.5);
      expect(result.dsoWindowDays).toBeGreaterThan(0);
      expect(result.aging.total).toBe('100');
      // Paid invoice excluded; open invoice bucketed at 90+
      expect(result.customers).toEqual([
        {
          customerId: 'cus_1',
          currency: 'USD',
          current: '0',
          days130: '0',
          days3160: '0',
          days6190: '0',
          daysOver90: '100',
          total: '100',
        },
      ]);
    });

    it('uses the collectible balance after partial write-offs and keeps currencies separate', async () => {
      const base = {
        invoiceNumber: 'INV',
        customerId: 'cus_1',
        subtotal: '100.00',
        taxAmount: '0',
        total: '100.00',
        amountPaid: '20.00',
        dueDate: '2020-01-01',
        createdAt: '2020-01-01T00:00:00Z',
        updatedAt: '2020-01-01T00:00:00Z',
      };
      vi.mocked(accountsReceivableApi.listInvoices).mockResolvedValueOnce([
        { ...base, id: 'partial', status: 'partially_paid', currency: 'USD', balanceDue: '7.01' },
        { ...base, id: 'draft', status: 'draft', currency: 'USD', balanceDue: '100.00' },
        { ...base, id: 'foreign', status: 'sent', currency: 'EUR', balanceDue: '80.00' },
      ]);
      const result = await getReceivablesPageData('USD');
      expect(result.aging.total).toBe('7.01');
      expect(result.customers).toHaveLength(1);
      expect(result.customers[0]).toMatchObject({ currency: 'USD', total: '7.01' });
      expect(result.currencies).toEqual(['EUR', 'USD']);
      expect(result.dso).toBeNull();
    });

    it('passes the status filter through to fixed assets and validates it', async () => {
      await getFixedAssets();
      expect(fixedAssetsApi.list).toHaveBeenCalledWith(undefined);
      await getFixedAssets('in_service');
      expect(fixedAssetsApi.list).toHaveBeenCalledWith({ status: 'in_service' });
      await expect(getFixedAssets('   ')).rejects.toThrow(/required/);
    });

    it('rejects an empty asset id before touching the engine', async () => {
      await expect(getAssetDepreciationSchedule('  ')).rejects.toThrow(/required/);
      expect(fixedAssetsApi.getSchedule).not.toHaveBeenCalled();
      await getAssetDepreciationSchedule('fa_1');
      expect(fixedAssetsApi.getSchedule).toHaveBeenCalledWith('fa_1');
    });

    it('passes the status filter through to revenue contracts and validates it', async () => {
      await getRevenueContracts();
      expect(revenueRecognitionApi.listContracts).toHaveBeenCalledWith(undefined);
      await getRevenueContracts('active');
      expect(revenueRecognitionApi.listContracts).toHaveBeenCalledWith({ status: 'active' });
      await expect(getRevenueContracts('')).rejects.toThrow(/required/);
    });

    it('rejects an empty period id before touching the engine', async () => {
      await expect(closeMonthDryRun('   ')).rejects.toThrow(/required/);
      await expect(runCloseMonth('')).rejects.toThrow(/required/);
      expect(generalLedgerApi.closeMonth).not.toHaveBeenCalled();
    });

    // The close-month actions are the only mutating actions in this module,
    // and month-end close is not reversible from the admin UI. They must
    // raise the same typed 422 the rest of the action surface does, not a
    // bare Error that the caller can only string-match on.
    it('closeMonthDryRun raises a typed ValidationError on a blank period id', async () => {
      await expect(closeMonthDryRun('   ')).rejects.toMatchObject(VALIDATION_ERROR);
      expect(generalLedgerApi.closeMonth).not.toHaveBeenCalled();
    });

    it('runCloseMonth raises a typed ValidationError on a blank period id', async () => {
      await expect(runCloseMonth('')).rejects.toMatchObject(VALIDATION_ERROR);
      expect(generalLedgerApi.closeMonth).not.toHaveBeenCalled();
    });

    it('ignores a caller-supplied closer identity', async () => {
      await runCloseMonth('per_1', '   ');
      expect(generalLedgerApi.closeMonth).toHaveBeenCalledWith('per_1', {
        dryRun: false,
        closedBy: 'verified-admin',
      });
    });

    it('close-month rejects a period id with path separators', async () => {
      await expect(closeMonthDryRun('../../per_1')).rejects.toMatchObject(VALIDATION_ERROR);
      await expect(runCloseMonth('per 1')).rejects.toMatchObject(VALIDATION_ERROR);
      expect(generalLedgerApi.closeMonth).not.toHaveBeenCalled();
    });

    it('names the offending field in the error details', async () => {
      await expect(runCloseMonth('')).rejects.toMatchObject({
        details: expect.arrayContaining([expect.objectContaining({ field: 'periodId' })]),
      });
    });

    it('previews a balanced exact-decimal journal entry without writing to the ledger', async () => {
      // Exact base-10: 0.10 + 0.20 === 0.30 (would drift in IEEE 754 float)
      const result = await previewOrCreateJournalEntry({
        entryDate: '2026-07-20',
        description: 'Exact decimal test',
        lines: [
          { accountId: 'gl_1000', debitAmount: '0.10' },
          { accountId: 'gl_1010', debitAmount: '0.20' },
          { accountId: 'gl_4000', creditAmount: '0.30' },
        ],
      });
      expect(result).toMatchObject({
        preview: true,
        balanced: true,
        totalDebits: '0.30',
        totalCredits: '0.30',
        lineCount: 3,
      });
      expect(generalLedgerApi.createJournalEntry).not.toHaveBeenCalled();
    });

    it('rejects an unbalanced journal entry before calling the engine', async () => {
      await expect(
        previewOrCreateJournalEntry({
          entryDate: '2026-07-20',
          description: 'Unbalanced entry',
          lines: [
            { accountId: 'gl_1000', debitAmount: '100.00' },
            { accountId: 'gl_4000', creditAmount: '99.99' },
          ],
          apply: true,
        }),
      ).rejects.toThrow(/out of balance/i);
      expect(generalLedgerApi.createJournalEntry).not.toHaveBeenCalled();
    });

    it('commits a balanced journal entry with the verified finance actor when apply is true', async () => {
      const result = await previewOrCreateJournalEntry({
        entryDate: '2026-07-20',
        description: 'Accrual entry',
        autoPost: true,
        apply: true,
        lines: [
          { accountId: 'gl_5000', debitAmount: '250.50' },
          { accountId: 'gl_2000', creditAmount: '250.50' },
        ],
      });
      expect(result.preview).toBe(false);
      expect(result.actor).toBe('verified-admin');
      expect(generalLedgerApi.createJournalEntry).toHaveBeenCalledWith(
        expect.objectContaining({
          entryDate: '2026-07-20',
          description: 'Accrual entry',
          autoPost: true,
        }),
        'verified-admin',
      );
    });

    it('previews and commits draft journal posting and posted journal reversal', async () => {
      const postPreview = await postDraftJournalEntry('je_1');
      expect(postPreview).toEqual({ preview: true, action: 'post', entryId: 'je_1' });
      expect(generalLedgerApi.postJournalEntry).not.toHaveBeenCalled();

      const postCommit = await postDraftJournalEntry('je_1', { apply: true });
      expect(postCommit.preview).toBe(false);
      expect(generalLedgerApi.postJournalEntry).toHaveBeenCalledWith('je_1', 'verified-admin');

      const revPreview = await reversePostedJournalEntry('je_1', '2026-07-31');
      expect(revPreview).toEqual({
        preview: true,
        action: 'reverse',
        entryId: 'je_1',
        reversalDate: '2026-07-31',
      });
      expect(generalLedgerApi.reverseJournalEntry).not.toHaveBeenCalled();

      const revCommit = await reversePostedJournalEntry('je_1', '2026-07-31', { apply: true });
      expect(revCommit.preview).toBe(false);
      expect(generalLedgerApi.reverseJournalEntry).toHaveBeenCalledWith('je_1', '2026-07-31');
    });

    it('previews exact eligible ASC 606 periods and recognizes when apply is true', async () => {
      const schedule = await getRevenueSchedule('rc_1_ob_1');
      expect(schedule?.entries).toHaveLength(3);

      const preview = await recognizeRevenuePeriod('rc_1_ob_1', '2026-02-28');
      expect(preview).toMatchObject({
        preview: true,
        eligibleCount: 2,
        eligibleAmount: '200.30',
      });
      expect(revenueRecognitionApi.recognize).not.toHaveBeenCalled();

      const committed = await recognizeRevenuePeriod('rc_1_ob_1', '2026-02-28', { apply: true });
      expect(committed.preview).toBe(false);
      expect(committed.actor).toBe('verified-admin');
      expect(revenueRecognitionApi.recognize).toHaveBeenCalledWith('rc_1_ob_1', '2026-02-28');
    });

    it('previews and registers a fixed asset with exact-decimal cost and salvage checks', async () => {
      const preview = await previewOrCreateFixedAsset({
        name: 'Pallet Jack',
        category: 'equipment',
        acquisitionDate: '2026-07-20',
        acquisitionCost: '10000.30',
        salvageValue: '0.20',
        usefulLifeMonths: 60,
        depreciationMethod: 'straight_line',
      });
      expect(preview).toMatchObject({
        preview: true,
        depreciableBase: '10000.10',
        currency: 'USD',
      });
      expect(fixedAssetsApi.create).not.toHaveBeenCalled();

      await expect(
        previewOrCreateFixedAsset({
          name: 'Bad Salvage',
          category: 'equipment',
          acquisitionDate: '2026-07-20',
          acquisitionCost: '100.00',
          salvageValue: '100.01',
          usefulLifeMonths: 12,
          depreciationMethod: 'straight_line',
          apply: true,
        }),
      ).rejects.toThrow(/Salvage value cannot exceed acquisition cost/);

      await expect(
        previewOrCreateFixedAsset({
          name: 'Bad Rate',
          category: 'equipment',
          acquisitionDate: '2026-07-20',
          acquisitionCost: '1000.00',
          salvageValue: '0.00',
          usefulLifeMonths: 12,
          depreciationMethod: 'declining_balance',
          decliningBalanceRate: '1.0',
        }),
      ).rejects.toThrow(/strictly between 0 and 1/);

      const committed = await previewOrCreateFixedAsset({
        name: 'Pallet Jack',
        category: 'equipment',
        acquisitionDate: '2026-07-20',
        acquisitionCost: '10000.30',
        salvageValue: '0.20',
        usefulLifeMonths: 60,
        depreciationMethod: 'straight_line',
        apply: true,
      });
      expect(committed.preview).toBe(false);
      expect(committed.actor).toBe('verified-admin');
      expect(committed.asset?.assetNumber).toBe('FA-5099');
      expect(fixedAssetsApi.create).toHaveBeenCalledWith(
        expect.objectContaining({
          name: 'Pallet Jack',
          acquisitionCost: '10000.30',
          salvageValue: '0.20',
          currency: 'USD',
        }),
      );
    });

    it('previews and commits fixed asset place_in_service, dispose, and write_off with exact gain/loss', async () => {
      vi.mocked(fixedAssetsApi.get).mockResolvedValueOnce({
        id: 'fa_draft_1',
        assetNumber: 'FA-5001',
        name: 'Packing Line',
        category: 'equipment',
        acquisitionDate: '2026-07-01',
        acquisitionCost: '96000.00',
        salvageValue: '6000.00',
        usefulLifeMonths: 96,
        depreciationMethod: 'straight_line',
        status: 'draft',
        accumulatedDepreciation: '0.00',
        bookValue: '96000.00',
        currency: 'USD',
        createdAt: '2026-07-01T00:00:00.000Z',
        updatedAt: '2026-07-01T00:00:00.000Z',
      });
      const pisPreview = await transitionFixedAsset({
        assetId: 'fa_draft_1',
        action: 'place_in_service',
        date: '2026-07-20',
      });
      expect(pisPreview).toMatchObject({
        preview: true,
        action: 'place_in_service',
        assetNumber: 'FA-5001',
      });
      expect(fixedAssetsApi.placeInService).not.toHaveBeenCalled();

      // Reject placing an already in_service asset in service
      await expect(
        transitionFixedAsset({
          assetId: 'fa_1',
          action: 'place_in_service',
          date: '2026-07-20',
        }),
      ).rejects.toThrow(/Only draft assets/);

      // Preview disposal: exact decimal proceeds - bookValue = 30000.10 - 28000.00 = 2000.10
      const disposePreview = await transitionFixedAsset({
        assetId: 'fa_1',
        action: 'dispose',
        date: '2026-07-20',
        proceeds: '30000.10',
        notes: 'Sold to reseller',
      });
      expect(disposePreview).toMatchObject({
        preview: true,
        action: 'dispose',
        bookValue: '28000.00',
        proceeds: '30000.10',
        estimatedGainLoss: '2000.10',
      });
      expect(fixedAssetsApi.dispose).not.toHaveBeenCalled();

      const disposeCommit = await transitionFixedAsset({
        assetId: 'fa_1',
        action: 'dispose',
        date: '2026-07-20',
        proceeds: '30000.10',
        notes: 'Sold to reseller',
        apply: true,
      });
      expect(disposeCommit.preview).toBe(false);
      expect(disposeCommit.actor).toBe('verified-admin');
      expect(fixedAssetsApi.dispose).toHaveBeenCalledWith(
        'fa_1',
        '30000.10',
        '2026-07-20',
        'Sold to reseller',
      );

      // Preview & commit write-off: exact loss = -28000.00
      const writeOffPreview = await transitionFixedAsset({
        assetId: 'fa_1',
        action: 'write_off',
        date: '2026-07-21',
        notes: 'Damaged beyond repair',
      });
      expect(writeOffPreview).toMatchObject({
        preview: true,
        action: 'write_off',
        proceeds: '0.00',
        estimatedGainLoss: '-28000.00',
      });
      expect(fixedAssetsApi.writeOff).not.toHaveBeenCalled();

      const writeOffCommit = await transitionFixedAsset({
        assetId: 'fa_1',
        action: 'write_off',
        date: '2026-07-21',
        notes: 'Damaged beyond repair',
        apply: true,
      });
      expect(writeOffCommit.preview).toBe(false);
      expect(fixedAssetsApi.writeOff).toHaveBeenCalledWith(
        'fa_1',
        '2026-07-21',
        'Damaged beyond repair',
      );
    });

    it('previews and commits schedule generation and exact-decimal depreciation posting', async () => {
      const genPreview = await generateFixedAssetSchedule('fa_1');
      expect(genPreview).toEqual({ preview: true, assetId: 'fa_1' });
      expect(fixedAssetsApi.generateSchedule).not.toHaveBeenCalled();

      const genCommit = await generateFixedAssetSchedule('fa_1', { apply: true });
      expect(genCommit.preview).toBe(false);
      expect(genCommit.actor).toBe('verified-admin');
      expect(fixedAssetsApi.generateSchedule).toHaveBeenCalledWith('fa_1');

      vi.mocked(fixedAssetsApi.getSchedule).mockResolvedValue({
        assetId: 'fa_1',
        method: 'straight_line',
        entries: [
          {
            period: 1,
            amount: '333.33',
            accumulated: '333.33',
            bookValue: '41666.67',
            status: 'posted',
          },
          {
            period: 2,
            amount: '333.33',
            accumulated: '666.66',
            bookValue: '41333.34',
            status: 'scheduled',
          },
          {
            period: 3,
            amount: '333.34',
            accumulated: '1000.00',
            bookValue: '41000.00',
            status: 'scheduled',
          },
        ],
        totalDepreciation: '1000.00',
      });

      const depPreview = await postFixedAssetDepreciation('fa_1', 2);
      expect(depPreview).toMatchObject({
        preview: true,
        requestedPeriods: 2,
        eligibleCount: 2,
        eligibleAmount: '666.67',
      });
      expect(fixedAssetsApi.postDepreciation).not.toHaveBeenCalled();

      const depCommit = await postFixedAssetDepreciation('fa_1', 2, { apply: true });
      expect(depCommit.preview).toBe(false);
      expect(depCommit.actor).toBe('verified-admin');
      expect(fixedAssetsApi.postDepreciation).toHaveBeenCalledWith('fa_1', 2);
    });
  });

  describe('when admin auth is disabled (dev mode)', () => {
    it('skips the session requirement, mirroring the middleware bypass', async () => {
      vi.stubEnv('STATESET_ADMIN_DISABLE_AUTH', 'true');
      await expect(getGlPeriods()).resolves.toEqual([]);
      expect(generalLedgerApi.listPeriods).toHaveBeenCalled();
    });

    it('still requires a session in production even with the flag set', async () => {
      vi.stubEnv('NODE_ENV', 'production');
      vi.stubEnv('STATESET_ADMIN_DISABLE_AUTH', 'true');
      await expect(getGlPeriods()).rejects.toMatchObject(UNAUTHORIZED);
      expect(generalLedgerApi.listPeriods).not.toHaveBeenCalled();
    });
  });
});
