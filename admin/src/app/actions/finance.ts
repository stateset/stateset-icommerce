'use server';

/**
 * Finance server actions (General Ledger + Accounts Payable).
 *
 * Every exported action is gated by `requireAdminSession()` — server actions
 * bypass the API middleware, so each one must enforce the admin session
 * itself (skipped in the auth-disabled dev mode, like middleware).
 *
 * Money handling: amounts returned by the engine (including exact decimal
 * strings on close-month steps) are passed through untouched — formatting is
 * display-only and happens in the client components.
 */

import { z } from 'zod';
import { addDecimal, isPositiveDecimal, isZeroDecimal } from '@/lib/finance/decimal';
import { requireFinanceActor } from '@/lib/shared/finance-actor';

import {
  type AutoPostingConfigInput,
  type AutoPostingConfig,
  type CreateFixedAssetInput,
  type CreateJournalEntryInput,
  generalLedgerApi,
  accountsPayableApi,
  accountsReceivableApi,
  fixedAssetsApi,
  revenueRecognitionApi,
  type GlAccount,
  type JournalEntry,
  type TrialBalance,
  type GlPeriod,
  type CloseMonthReport,
  type Bill,
  type ApAgingSummary,
  type ArAgingSummary,
  type Invoice,
  type FixedAsset,
  type DepreciationSchedule,
  type RevenueContract,
  type RevenueSchedule,
} from '@/lib/embedded';
import { requireAdminSession } from '@/lib/shared/auth-session';
import { closeMonthArgsSchema, runCloseMonthArgsSchema, validateArgs } from '@/lib/shared/schemas';

const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/;

function assertIsoDate(value: string, label: string): void {
  if (!ISO_DATE.test(value)) {
    throw new Error(`${label} must be an ISO date (YYYY-MM-DD)`);
  }
}

function assertNonEmpty(value: string, label: string): void {
  if (typeof value !== 'string' || value.trim().length === 0) {
    throw new Error(`${label} is required`);
  }
}

// ============================================================================
// General Ledger
// ============================================================================

export async function getGlAccounts(): Promise<GlAccount[]> {
  await requireAdminSession();
  return generalLedgerApi.listAccounts();
}

export async function getTrialBalance(asOfDate: string): Promise<TrialBalance> {
  await requireAdminSession();
  assertIsoDate(asOfDate, 'asOfDate');
  return generalLedgerApi.getTrialBalance(asOfDate);
}

export async function getJournalEntries(): Promise<JournalEntry[]> {
  await requireAdminSession();
  return generalLedgerApi.listJournalEntries();
}

/** Chart of accounts + trial balance in one round trip for the ledger page. */
export async function getLedgerPageData(asOfDate: string): Promise<{
  accounts: GlAccount[];
  trialBalance: TrialBalance;
  journalEntries: JournalEntry[];
}> {
  await requireAdminSession();
  assertIsoDate(asOfDate, 'asOfDate');
  const [accounts, trialBalance, journalEntries] = await Promise.all([
    generalLedgerApi.listAccounts(),
    generalLedgerApi.getTrialBalance(asOfDate),
    generalLedgerApi.listJournalEntries(),
  ]);
  return { accounts, trialBalance, journalEntries };
}

// ============================================================================
// Accounting periods + month-end close
// ============================================================================

export async function getGlPeriods(): Promise<GlPeriod[]> {
  await requireAdminSession();
  return generalLedgerApi.listPeriods();
}

/**
 * Dry-run the month-end close: computes the per-step report (depreciation,
 * revenue recognition, FX revaluation, period close) without writing anything.
 */
export async function closeMonthDryRun(periodId: string): Promise<CloseMonthReport> {
  await requireAdminSession();
  const args = validateArgs({ periodId }, closeMonthArgsSchema);
  return generalLedgerApi.closeMonth(args.periodId, { dryRun: true });
}

/**
 * Run the REAL month-end close. Posts closing entries and closes the period —
 * this is not reversible from the admin UI. The close page requires an
 * explicit typed confirmation before calling this.
 */
export async function runCloseMonth(
  periodId: string,
  _closedBy?: string,
): Promise<CloseMonthReport> {
  await requireAdminSession();
  const args = validateArgs({ periodId }, runCloseMonthArgsSchema);
  const actor = await requireFinanceActor();
  return generalLedgerApi.closeMonth(args.periodId, {
    dryRun: false,
    closedBy: actor,
  });
}

// ============================================================================
// Accounts Payable
// ============================================================================

export async function getBills(): Promise<Bill[]> {
  await requireAdminSession();
  return accountsPayableApi.listBills();
}

export async function getApAgingSummary(): Promise<ApAgingSummary> {
  await requireAdminSession();
  return accountsPayableApi.getAgingSummary();
}

// ============================================================================
// Accounts Receivable
// ============================================================================

/** Per-customer AR aging computed from open invoices (display-only numbers). */
export interface ArCustomerAging {
  customerId: string;
  currency: string;
  current: string;
  days130: string;
  days3160: string;
  days6190: string;
  daysOver90: string;
  total: string;
}

/** Trailing window used for the DSO stat on the receivables page. */
const DSO_WINDOW_DAYS = 30;

function bucketByCustomer(invoices: Invoice[]): ArCustomerAging[] {
  const now = Date.now();
  const dayMs = 24 * 60 * 60 * 1000;
  const byCustomer = new Map<string, ArCustomerAging>();

  for (const invoice of invoices) {
    const amountDue = invoice.balanceDue ?? addDecimal(invoice.total, invoice.amountPaid, true);
    if (
      !['sent', 'viewed', 'partially_paid', 'overdue'].includes(invoice.status) ||
      !isPositiveDecimal(amountDue)
    ) {
      continue;
    }
    const row =
      byCustomer.get(`${invoice.customerId}:${invoice.currency ?? 'USD'}`) ||
      ({
        customerId: invoice.customerId,
        currency: invoice.currency ?? 'USD',
        current: '0',
        days130: '0',
        days3160: '0',
        days6190: '0',
        daysOver90: '0',
        total: '0',
      } satisfies ArCustomerAging);
    const daysPastDue = Math.floor((now - Date.parse(invoice.dueDate)) / dayMs);
    const bucket =
      daysPastDue <= 0
        ? 'current'
        : daysPastDue <= 30
          ? 'days130'
          : daysPastDue <= 60
            ? 'days3160'
            : daysPastDue <= 90
              ? 'days6190'
              : 'daysOver90';
    row[bucket] = addDecimal(row[bucket], amountDue);
    row.total = addDecimal(row.total, amountDue);
    byCustomer.set(`${invoice.customerId}:${row.currency}`, row);
  }

  return Array.from(byCustomer.values()).sort((left, right) =>
    left.customerId.localeCompare(right.customerId),
  );
}

export async function getArAgingSummary(): Promise<ArAgingSummary> {
  await requireAdminSession();
  return accountsReceivableApi.getAgingSummary();
}

/** Aging summary + DSO + per-customer aging in one round trip. */
export async function getReceivablesPageData(currency = 'USD'): Promise<{
  aging: ArAgingSummary;
  /** Null when DSO is unavailable or would mix invoice currencies. */
  dso: string | number | null;
  dsoWindowDays: number;
  customers: ArCustomerAging[];
  currencies: string[];
}> {
  await requireAdminSession();
  const [dso, invoices] = await Promise.all([
    accountsReceivableApi.getDso(DSO_WINDOW_DAYS),
    accountsReceivableApi.listInvoices(),
  ]);
  const invoiceCurrencies = new Set(invoices.map((invoice) => invoice.currency ?? 'USD'));
  const customers = bucketByCustomer(
    invoices.filter((invoice) => (invoice.currency ?? 'USD') === currency),
  );
  const exactAging: ArAgingSummary = {
    current: '0',
    days130: '0',
    days3160: '0',
    days6190: '0',
    daysOver90: '0',
    total: '0',
  };
  for (const row of customers)
    for (const key of [
      'current',
      'days130',
      'days3160',
      'days6190',
      'daysOver90',
      'total',
    ] as const)
      exactAging[key] = addDecimal(exactAging[key], row[key]);
  return {
    aging: exactAging,
    dso:
      invoiceCurrencies.size <= 1 &&
      (invoiceCurrencies.size === 0 || invoiceCurrencies.has(currency))
        ? dso
        : null,
    dsoWindowDays: DSO_WINDOW_DAYS,
    customers,
    currencies: [...new Set(['USD', ...invoices.map((i) => i.currency ?? 'USD')])].sort(),
  };
}

// ============================================================================
// Fixed Assets
// ============================================================================

export async function getFixedAssets(status?: string): Promise<FixedAsset[]> {
  await requireAdminSession();
  if (status !== undefined) {
    assertNonEmpty(status, 'status');
  }
  return fixedAssetsApi.list(status ? { status } : undefined);
}

export async function getAssetDepreciationSchedule(
  assetId: string,
): Promise<DepreciationSchedule | null> {
  await requireAdminSession();
  assertNonEmpty(assetId, 'assetId');
  return fixedAssetsApi.getSchedule(assetId);
}

// ============================================================================
// Revenue Recognition
// ============================================================================

export async function getRevenueContracts(status?: string): Promise<RevenueContract[]> {
  await requireAdminSession();
  if (status !== undefined) {
    assertNonEmpty(status, 'status');
  }
  return revenueRecognitionApi.listContracts(status ? { status } : undefined);
}

/** Bills + AP aging in one round trip for the bills page. */
export async function getBillsPageData(currency = 'USD'): Promise<{
  bills: Bill[];
  aging: ApAgingSummary;
  currencies: string[];
}> {
  await requireAdminSession();
  const bills = await accountsPayableApi.listBills();
  const aging: ApAgingSummary = {
    current: '0',
    days130: '0',
    days3160: '0',
    days6190: '0',
    daysOver90: '0',
    total: '0',
  };
  for (const bill of bills) {
    if (
      (bill.currency ?? 'USD') !== currency ||
      !isPositiveDecimal(bill.amountDue) ||
      ['draft', 'pending', 'cancelled', 'paid'].includes(bill.status.toLowerCase())
    )
      continue;
    const days = Math.floor((Date.now() - Date.parse(bill.dueDate)) / 86400000);
    const key =
      days <= 0
        ? 'current'
        : days <= 30
          ? 'days130'
          : days <= 60
            ? 'days3160'
            : days <= 90
              ? 'days6190'
              : 'daysOver90';
    aging[key] = addDecimal(aging[key], bill.amountDue);
    aging.total = addDecimal(aging.total, bill.amountDue);
  }
  return {
    bills,
    aging,
    currencies: [...new Set(['USD', ...bills.map((b) => b.currency ?? 'USD')])].sort(),
  };
}

const postingConfigSchema = z.object({
  configName: z.string().trim().min(1),
  cashAccountId: z.string().uuid(),
  accountsReceivableAccountId: z.string().uuid(),
  inventoryAccountId: z.string().uuid(),
  accountsPayableAccountId: z.string().uuid(),
  unearnedRevenueAccountId: z.string().uuid().optional(),
  salesRevenueAccountId: z.string().uuid(),
  shippingRevenueAccountId: z.string().uuid().optional(),
  salesTaxPayableAccountId: z.string().uuid().optional(),
  goodsReceivedNotInvoicedAccountId: z.string().uuid().optional(),
  inventoryAdjustmentAccountId: z.string().uuid().optional(),
  workInProgressAccountId: z.string().uuid().optional(),
  cogsAccountId: z.string().uuid(),
  badDebtExpenseAccountId: z.string().uuid().optional(),
  fxGainLossAccountId: z.string().uuid().optional(),
  autoPostDepreciation: z.boolean(),
  autoPostRevenueRecognition: z.boolean(),
});

export async function getGlPostingConfig(): Promise<AutoPostingConfig | null> {
  await requireAdminSession();
  return generalLedgerApi.getAutoPostingConfig();
}

export async function setGlPostingConfig(
  input: AutoPostingConfigInput,
): Promise<AutoPostingConfig> {
  await requireFinanceActor();
  return generalLedgerApi.setAutoPostingConfig(postingConfigSchema.parse(input));
}

// ============================================================================
// Manual Journal Entry Controls (Preview-by-Default + Exact Decimal Balance)
// ============================================================================

const DECIMAL_STRING = /^\d+(\.\d+)?$/;

const journalEntryLineSchema = z.object({
  accountId: z.string().trim().min(1, 'Account is required'),
  description: z.string().trim().max(240).optional(),
  debitAmount: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Debit amount must be an exact non-negative decimal')
    .optional(),
  creditAmount: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Credit amount must be an exact non-negative decimal')
    .optional(),
});

const journalEntrySubmissionSchema = z.object({
  entryDate: z.string().regex(ISO_DATE, 'entryDate must be an ISO date (YYYY-MM-DD)'),
  entryType: z.string().trim().min(1).max(40).optional(),
  description: z.string().trim().min(1, 'Description is required').max(240),
  lines: z.array(journalEntryLineSchema).min(2, 'At least two journal lines are required'),
  autoPost: z.boolean().optional(),
  currency: z.string().trim().length(3).optional(),
  apply: z.boolean().optional(),
});

export type JournalEntrySubmission = z.infer<typeof journalEntrySubmissionSchema>;

export interface JournalEntryActionResult {
  preview: boolean;
  balanced: boolean;
  entryDate: string;
  description: string;
  lineCount: number;
  totalDebits: string;
  totalCredits: string;
  autoPost: boolean;
  actor?: string;
  entry?: JournalEntry;
}

/**
 * Preview or commit a manual exact-decimal double-entry journal entry.
 *
 * Preview-first by default (`apply !== true`): validates every line, computes
 * exact-decimal debit/credit totals with BigInt scaling, rejects unbalanced
 * entries, and returns the preview without mutating the ledger. Passing
 * `apply: true` requires a verified finance actor and commits to the engine.
 */
export async function previewOrCreateJournalEntry(
  input: JournalEntrySubmission,
): Promise<JournalEntryActionResult> {
  await requireAdminSession();
  const parsed = journalEntrySubmissionSchema.parse(input);

  let totalDebits = '0';
  let totalCredits = '0';

  const normalizedLines: CreateJournalEntryInput['lines'] = parsed.lines.map((line, idx) => {
    const hasDebit = Boolean(line.debitAmount && isPositiveDecimal(line.debitAmount));
    const hasCredit = Boolean(line.creditAmount && isPositiveDecimal(line.creditAmount));
    if (hasDebit === hasCredit) {
      throw new Error(
        `Line ${idx + 1} must specify either a positive debit or a positive credit (not both)`,
      );
    }
    if (hasDebit && line.debitAmount) {
      totalDebits = addDecimal(totalDebits, line.debitAmount);
      return {
        accountId: line.accountId,
        description: line.description || undefined,
        debitAmount: line.debitAmount,
      };
    }
    totalCredits = addDecimal(totalCredits, line.creditAmount!);
    return {
      accountId: line.accountId,
      description: line.description || undefined,
      creditAmount: line.creditAmount!,
    };
  });

  const difference = addDecimal(totalDebits, totalCredits, true);
  if (!isZeroDecimal(difference)) {
    throw new Error(
      `Journal entry is out of balance: debits (${totalDebits}) must equal credits (${totalCredits})`,
    );
  }

  const autoPost = parsed.autoPost === true;
  if (parsed.apply !== true) {
    return {
      preview: true,
      balanced: true,
      entryDate: parsed.entryDate,
      description: parsed.description,
      lineCount: normalizedLines.length,
      totalDebits,
      totalCredits,
      autoPost,
    };
  }

  const actor = await requireFinanceActor();
  const entry = await generalLedgerApi.createJournalEntry(
    {
      entryDate: parsed.entryDate,
      entryType: parsed.entryType,
      description: parsed.description,
      lines: normalizedLines,
      autoPost,
      currency: parsed.currency,
    },
    actor,
  );

  return {
    preview: false,
    balanced: true,
    entryDate: parsed.entryDate,
    description: parsed.description,
    lineCount: normalizedLines.length,
    totalDebits,
    totalCredits,
    autoPost,
    actor,
    entry,
  };
}

export interface JournalEntryTransitionResult {
  preview: boolean;
  action: 'post' | 'reverse';
  entryId: string;
  reversalDate?: string;
  actor?: string;
  entry?: JournalEntry;
}

/** Preview or post a draft journal entry. */
export async function postDraftJournalEntry(
  entryId: string,
  options?: { apply?: boolean },
): Promise<JournalEntryTransitionResult> {
  await requireAdminSession();
  assertNonEmpty(entryId, 'entryId');
  const trimmedId = entryId.trim();

  if (options?.apply !== true) {
    return { preview: true, action: 'post', entryId: trimmedId };
  }

  const actor = await requireFinanceActor();
  const entry = await generalLedgerApi.postJournalEntry(trimmedId, actor);
  return { preview: false, action: 'post', entryId: trimmedId, actor, entry };
}

/** Preview or reverse a posted journal entry as of `reversalDate` (YYYY-MM-DD). */
export async function reversePostedJournalEntry(
  entryId: string,
  reversalDate: string,
  options?: { apply?: boolean },
): Promise<JournalEntryTransitionResult> {
  await requireAdminSession();
  assertNonEmpty(entryId, 'entryId');
  assertIsoDate(reversalDate, 'reversalDate');
  const trimmedId = entryId.trim();

  if (options?.apply !== true) {
    return { preview: true, action: 'reverse', entryId: trimmedId, reversalDate };
  }

  const actor = await requireFinanceActor();
  const entry = await generalLedgerApi.reverseJournalEntry(trimmedId, reversalDate);
  return { preview: false, action: 'reverse', entryId: trimmedId, reversalDate, actor, entry };
}

// ============================================================================
// Revenue Recognition Controls (ASC 606 Schedule + Preview-First Recognition)
// ============================================================================

export async function getRevenueSchedule(obligationId: string): Promise<RevenueSchedule | null> {
  await requireAdminSession();
  assertNonEmpty(obligationId, 'obligationId');
  return revenueRecognitionApi.getSchedule(obligationId.trim());
}

export interface RevenueScheduleActionResult {
  preview: boolean;
  obligationId: string;
  actor?: string;
  schedule?: RevenueSchedule;
}

/** Preview or generate the ASC 606 recognition schedule for an obligation. */
export async function generateRevenueSchedule(
  obligationId: string,
  options?: { apply?: boolean },
): Promise<RevenueScheduleActionResult> {
  await requireAdminSession();
  assertNonEmpty(obligationId, 'obligationId');
  const trimmedId = obligationId.trim();

  if (options?.apply !== true) {
    return { preview: true, obligationId: trimmedId };
  }

  const actor = await requireFinanceActor();
  const schedule = await revenueRecognitionApi.generateSchedule(trimmedId);
  return { preview: false, obligationId: trimmedId, actor, schedule };
}

export interface RevenueRecognitionActionResult {
  preview: boolean;
  obligationId: string;
  throughDate: string;
  eligibleCount: number;
  /** Exact decimal string of deferred periods eligible on or before `throughDate`. */
  eligibleAmount: string;
  actor?: string;
  schedule: RevenueSchedule | null;
}

/**
 * Preview or execute ASC 606 revenue recognition through `throughDate` (YYYY-MM-DD).
 *
 * Preview mode computes the exact count and exact decimal sum of deferred
 * entries with `periodStart <= throughDate` without mutating the store.
 */
export async function recognizeRevenuePeriod(
  obligationId: string,
  throughDate: string,
  options?: { apply?: boolean },
): Promise<RevenueRecognitionActionResult> {
  await requireAdminSession();
  assertNonEmpty(obligationId, 'obligationId');
  assertIsoDate(throughDate, 'throughDate');
  const trimmedId = obligationId.trim();

  const existing = await revenueRecognitionApi.getSchedule(trimmedId);
  const eligibleEntries = (existing?.entries ?? []).filter(
    (entry) => entry.status === 'deferred' && entry.periodStart <= throughDate,
  );
  let eligibleAmount = '0';
  for (const entry of eligibleEntries) {
    eligibleAmount = addDecimal(eligibleAmount, entry.amount);
  }

  if (options?.apply !== true) {
    return {
      preview: true,
      obligationId: trimmedId,
      throughDate,
      eligibleCount: eligibleEntries.length,
      eligibleAmount,
      schedule: existing,
    };
  }

  const actor = await requireFinanceActor();
  const updated = await revenueRecognitionApi.recognize(trimmedId, throughDate);
  return {
    preview: false,
    obligationId: trimmedId,
    throughDate,
    eligibleCount: eligibleEntries.length,
    eligibleAmount,
    actor,
    schedule: updated,
  };
}

// ============================================================================
// Fixed Asset Write Controls (Preview-by-Default + Exact Decimal Lifecycle)
// ============================================================================

const FIXED_ASSET_CATEGORIES = [
  'land',
  'building',
  'machinery',
  'equipment',
  'vehicle',
  'furniture_and_fixtures',
  'computer_hardware',
  'software',
  'leasehold_improvement',
  'other',
] as const;

const DEPRECIATION_METHODS = [
  'straight_line',
  'declining_balance',
  'units_of_production',
] as const;

const fixedAssetSubmissionSchema = z.object({
  assetNumber: z.string().trim().max(64).optional(),
  name: z.string().trim().min(1, 'Asset name is required').max(160),
  description: z.string().trim().max(500).optional(),
  category: z.enum(FIXED_ASSET_CATEGORIES),
  acquisitionDate: z.string().regex(ISO_DATE, 'acquisitionDate must be an ISO date (YYYY-MM-DD)'),
  acquisitionCost: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Acquisition cost must be an exact non-negative decimal'),
  salvageValue: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Salvage value must be an exact non-negative decimal'),
  usefulLifeMonths: z
    .number()
    .int('Useful life must be a whole number of months')
    .min(1, 'Useful life must be at least 1 month')
    .max(1200, 'Useful life must not exceed 1200 months'),
  depreciationMethod: z.enum(DEPRECIATION_METHODS),
  decliningBalanceRate: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Declining balance rate must be an exact decimal between 0 and 1')
    .optional(),
  inServiceDate: z
    .string()
    .regex(ISO_DATE, 'inServiceDate must be an ISO date (YYYY-MM-DD)')
    .optional(),
  currency: z
    .string()
    .trim()
    .regex(/^[A-Za-z]{3}$/, 'Currency must be a 3-letter ISO code')
    .optional(),
  apply: z.boolean().optional(),
});

export type FixedAssetSubmission = z.infer<typeof fixedAssetSubmissionSchema>;

export interface FixedAssetCreateActionResult {
  preview: boolean;
  name: string;
  category: string;
  acquisitionDate: string;
  acquisitionCost: string;
  salvageValue: string;
  /** Exact decimal string: acquisitionCost - salvageValue. */
  depreciableBase: string;
  usefulLifeMonths: number;
  depreciationMethod: string;
  decliningBalanceRate?: string;
  inServiceDate?: string;
  currency: string;
  actor?: string;
  asset?: FixedAsset;
}

/**
 * Preview or register a new fixed asset with exact-decimal cost and salvage validation.
 *
 * Preview-first by default (`apply !== true`): validates cost > 0,
 * `0 <= salvageValue <= acquisitionCost`, declining-balance rate in `(0, 1)`,
 * and computes the exact depreciable base without writing to the store.
 */
export async function previewOrCreateFixedAsset(
  input: FixedAssetSubmission,
): Promise<FixedAssetCreateActionResult> {
  await requireAdminSession();
  const parsed = fixedAssetSubmissionSchema.parse(input);

  if (!isPositiveDecimal(parsed.acquisitionCost)) {
    throw new Error('Acquisition cost must be greater than zero');
  }
  const depreciableBase = addDecimal(parsed.acquisitionCost, parsed.salvageValue, true);
  if (depreciableBase.startsWith('-')) {
    throw new Error('Salvage value cannot exceed acquisition cost');
  }

  let decliningBalanceRate: string | undefined;
  if (parsed.depreciationMethod === 'declining_balance') {
    if (!parsed.decliningBalanceRate) {
      throw new Error('Declining balance rate is required for declining_balance depreciation');
    }
    const belowOne = addDecimal('1', parsed.decliningBalanceRate, true);
    if (!isPositiveDecimal(parsed.decliningBalanceRate) || !isPositiveDecimal(belowOne)) {
      throw new Error('Declining balance rate must be strictly between 0 and 1');
    }
    decliningBalanceRate = parsed.decliningBalanceRate;
  }

  const currency = (parsed.currency ?? 'USD').toUpperCase();
  const baseResult: FixedAssetCreateActionResult = {
    preview: true,
    name: parsed.name,
    category: parsed.category,
    acquisitionDate: parsed.acquisitionDate,
    acquisitionCost: parsed.acquisitionCost,
    salvageValue: parsed.salvageValue,
    depreciableBase,
    usefulLifeMonths: parsed.usefulLifeMonths,
    depreciationMethod: parsed.depreciationMethod,
    decliningBalanceRate,
    inServiceDate: parsed.inServiceDate,
    currency,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const createInput: CreateFixedAssetInput = {
    assetNumber: parsed.assetNumber || undefined,
    name: parsed.name,
    description: parsed.description || undefined,
    category: parsed.category,
    acquisitionDate: parsed.acquisitionDate,
    acquisitionCost: parsed.acquisitionCost,
    salvageValue: parsed.salvageValue,
    usefulLifeMonths: parsed.usefulLifeMonths,
    depreciationMethod: parsed.depreciationMethod,
    decliningBalanceRate,
    inServiceDate: parsed.inServiceDate,
    currency,
  };
  const asset = await fixedAssetsApi.create(createInput);
  return {
    ...baseResult,
    preview: false,
    actor,
    asset,
  };
}

const fixedAssetTransitionSchema = z.object({
  assetId: z.string().trim().min(1, 'assetId is required'),
  action: z.enum(['place_in_service', 'dispose', 'write_off']),
  date: z.string().regex(ISO_DATE, 'date must be an ISO date (YYYY-MM-DD)'),
  proceeds: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Proceeds must be an exact non-negative decimal')
    .optional(),
  notes: z.string().trim().max(500).optional(),
  apply: z.boolean().optional(),
});

export type FixedAssetTransitionSubmission = z.infer<typeof fixedAssetTransitionSchema>;

export interface FixedAssetTransitionActionResult {
  preview: boolean;
  action: 'place_in_service' | 'dispose' | 'write_off';
  assetId: string;
  assetNumber: string;
  date: string;
  currency: string;
  /** Exact decimal string of current book value prior to transition. */
  bookValue: string;
  /** Exact decimal string for dispose/write_off. */
  proceeds?: string;
  /** Exact decimal string (`proceeds - bookValue`) for dispose/write_off. */
  estimatedGainLoss?: string;
  notes?: string;
  actor?: string;
  asset?: FixedAsset;
}

/**
 * Preview or commit a fixed-asset lifecycle transition:
 * `place_in_service`, `dispose`, or `write_off`.
 *
 * Computes exact book value and exact gain/loss without writing in preview mode;
 * requires `requireFinanceActor()` when `apply: true`.
 */
export async function transitionFixedAsset(
  input: FixedAssetTransitionSubmission,
): Promise<FixedAssetTransitionActionResult> {
  await requireAdminSession();
  const parsed = fixedAssetTransitionSchema.parse(input);
  const existing = await fixedAssetsApi.get(parsed.assetId);
  if (!existing) {
    throw new Error(`Fixed asset not found: ${parsed.assetId}`);
  }

  if (parsed.action === 'place_in_service' && existing.status !== 'draft') {
    throw new Error(`Only draft assets can be placed in service (current status: ${existing.status})`);
  }
  if (
    (parsed.action === 'dispose' || parsed.action === 'write_off') &&
    (existing.status === 'disposed' || existing.status === 'written_off')
  ) {
    throw new Error(`Asset ${existing.assetNumber} is already ${existing.status.replaceAll('_', ' ')}`);
  }

  let proceeds: string | undefined;
  let estimatedGainLoss: string | undefined;
  if (parsed.action === 'dispose') {
    if (parsed.proceeds === undefined) {
      throw new Error('Disposal proceeds are required');
    }
    proceeds = parsed.proceeds;
    estimatedGainLoss = addDecimal(proceeds, existing.bookValue, true);
  } else if (parsed.action === 'write_off') {
    proceeds = '0.00';
    estimatedGainLoss = addDecimal('0.00', existing.bookValue, true);
  }

  const baseResult: FixedAssetTransitionActionResult = {
    preview: true,
    action: parsed.action,
    assetId: existing.id,
    assetNumber: existing.assetNumber,
    date: parsed.date,
    currency: existing.currency,
    bookValue: existing.bookValue,
    proceeds,
    estimatedGainLoss,
    notes: parsed.notes || undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  let updated: FixedAsset;
  if (parsed.action === 'place_in_service') {
    updated = await fixedAssetsApi.placeInService(existing.id, parsed.date);
  } else if (parsed.action === 'dispose') {
    updated = await fixedAssetsApi.dispose(
      existing.id,
      proceeds!,
      parsed.date,
      parsed.notes || undefined,
    );
  } else {
    updated = await fixedAssetsApi.writeOff(existing.id, parsed.date, parsed.notes || undefined);
  }

  return {
    ...baseResult,
    preview: false,
    actor,
    asset: updated,
  };
}

export interface FixedAssetScheduleActionResult {
  preview: boolean;
  assetId: string;
  actor?: string;
  schedule?: DepreciationSchedule;
}

/** Preview or generate the depreciation schedule for a fixed asset. */
export async function generateFixedAssetSchedule(
  assetId: string,
  options?: { apply?: boolean },
): Promise<FixedAssetScheduleActionResult> {
  await requireAdminSession();
  assertNonEmpty(assetId, 'assetId');
  const trimmedId = assetId.trim();

  if (options?.apply !== true) {
    return { preview: true, assetId: trimmedId };
  }

  const actor = await requireFinanceActor();
  const schedule = await fixedAssetsApi.generateSchedule(trimmedId);
  return { preview: false, assetId: trimmedId, actor, schedule };
}

export interface FixedAssetDepreciationActionResult {
  preview: boolean;
  assetId: string;
  requestedPeriods: number;
  eligibleCount: number;
  /** Exact decimal string of the scheduled depreciation entries to be posted. */
  eligibleAmount: string;
  actor?: string;
  asset?: FixedAsset;
  schedule: DepreciationSchedule | null;
}

/**
 * Preview or post the next `periods` scheduled depreciation entries for an asset.
 *
 * Preview mode inspects the persisted schedule and computes the exact count and
 * exact decimal sum of eligible scheduled periods without mutating the store.
 */
export async function postFixedAssetDepreciation(
  assetId: string,
  periods: number,
  options?: { apply?: boolean },
): Promise<FixedAssetDepreciationActionResult> {
  await requireAdminSession();
  assertNonEmpty(assetId, 'assetId');
  const parsedPeriods = z
    .number()
    .int('periods must be a whole number')
    .min(1, 'periods must be at least 1')
    .max(120, 'periods must not exceed 120')
    .parse(periods);
  const trimmedId = assetId.trim();

  const existingSchedule = await fixedAssetsApi.getSchedule(trimmedId);
  const eligibleEntries = (existingSchedule?.entries ?? [])
    .filter((entry) => entry.status === 'scheduled')
    .slice(0, parsedPeriods);
  let eligibleAmount = '0';
  for (const entry of eligibleEntries) {
    eligibleAmount = addDecimal(eligibleAmount, entry.amount);
  }

  if (options?.apply !== true) {
    return {
      preview: true,
      assetId: trimmedId,
      requestedPeriods: parsedPeriods,
      eligibleCount: eligibleEntries.length,
      eligibleAmount,
      schedule: existingSchedule,
    };
  }

  const actor = await requireFinanceActor();
  const asset = await fixedAssetsApi.postDepreciation(trimmedId, parsedPeriods);
  const updatedSchedule = await fixedAssetsApi.getSchedule(trimmedId);
  return {
    preview: false,
    assetId: trimmedId,
    requestedPeriods: parsedPeriods,
    eligibleCount: eligibleEntries.length,
    eligibleAmount,
    actor,
    asset,
    schedule: updatedSchedule,
  };
}
