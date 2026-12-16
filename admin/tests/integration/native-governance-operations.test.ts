// @vitest-environment node

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';

vi.mock('server-only', () => ({}));

const mockRequireAdminSession = vi.fn().mockResolvedValue(undefined);
const mockRequireFinanceActor = vi.fn().mockResolvedValue('controller@stateset.test');

vi.mock('@/lib/shared/auth-session', () => ({
  requireAdminSession: (...args: unknown[]) => mockRequireAdminSession(...args),
}));

vi.mock('@/lib/shared/finance-actor', () => ({
  requireFinanceActor: (...args: unknown[]) => mockRequireFinanceActor(...args),
}));

type EmbeddedModule = typeof import('@/lib/embedded');
type GovernanceActions = typeof import('@/app/actions/governance');
type FinanceActions = typeof import('@/app/actions/finance');
type OperationsActions = typeof import('@/app/actions/operations');
type EdiActions = typeof import('@/app/actions/edi');

interface NativeGlAccount {
  id: string;
  accountNumber: string;
  accountType: string;
  isHeader?: boolean;
  isPosting?: boolean;
}

interface NativeGlBootstrap {
  generalLedger?: {
    initializeChartOfAccounts?: () => Promise<NativeGlAccount[]>;
    createPeriod?: (input: {
      periodName: string;
      fiscalYear: number;
      periodNumber: number;
      startDate: string;
      endDate: string;
    }) => Promise<{ id: string }>;
    openPeriod?: (id: string) => Promise<{ id: string; status: string }>;
  };
}

describe('Admin server actions against native @stateset/embedded SQLite', () => {
  let tmpDir: string;
  let prevDatabasePath: string | undefined;
  let prevAllowMock: string | undefined;

  let embedded: EmbeddedModule;
  let governance: GovernanceActions;
  let finance: FinanceActions;
  let operations: OperationsActions;
  let edi: EdiActions;

  beforeAll(async () => {
    prevDatabasePath = process.env.DATABASE_PATH;
    prevAllowMock = process.env.STATESET_ADMIN_ALLOW_MOCK_DATA;

    tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-admin-native-'));
    process.env.DATABASE_PATH = path.join(tmpDir, 'admin-native.db');
    // Hard-forbid mock fallback so this suite proves real Rust/SQLite execution.
    process.env.STATESET_ADMIN_ALLOW_MOCK_DATA = 'false';

    vi.resetModules();

    embedded = await import('@/lib/embedded');
    governance = await import('@/app/actions/governance');
    finance = await import('@/app/actions/finance');
    operations = await import('@/app/actions/operations');
    edi = await import('@/app/actions/edi');
  });

  afterAll(() => {
    if (prevDatabasePath === undefined) {
      delete process.env.DATABASE_PATH;
    } else {
      process.env.DATABASE_PATH = prevDatabasePath;
    }
    if (prevAllowMock === undefined) {
      delete process.env.STATESET_ADMIN_ALLOW_MOCK_DATA;
    } else {
      process.env.STATESET_ADMIN_ALLOW_MOCK_DATA = prevAllowMock;
    }
    if (tmpDir && fs.existsSync(tmpDir)) {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('provisions durable economic budgets, exports the audit bundle, and verifies it offline on real SQLite', async () => {
    const initial = await governance.getGovernanceOverview();
    expect(initial.supported).toBe(true);
    expect(initial.engine.backend).toBe('sqlite');
    expect(initial.engine.healthy).toBe(true);
    expect(initial.engine.databaseReachable).toBe(true);
    expect(initial.audit?.valid).toBe(true);
    expect(initial.budgets).toHaveLength(0);

    // Preview-first does not persist to SQLite.
    const preview = await governance.provisionGovernanceBudget({
      budgetId: 'budget:native:q3',
      principalId: 'agent:procurement-1',
      storeId: 'store:native-test',
      amount: '2500.75',
      currency: 'USD',
      validFrom: '2026-01-01T00:00:00Z',
      expiresAt: '2026-12-31T23:59:59Z',
    });
    expect(preview.mode).toBe('preview');
    expect(preview.actor).toBe('controller@stateset.test');
    expect(preview.budget.limitAmount).toBe('2500.75');

    const afterPreview = await governance.getGovernanceOverview();
    expect(afterPreview.budgets).toHaveLength(0);

    // Apply persists durably to SQLite with exact decimal precision.
    const applied = await governance.provisionGovernanceBudget({
      budgetId: 'budget:native:q3',
      principalId: 'agent:procurement-1',
      storeId: 'store:native-test',
      amount: '2500.75',
      currency: 'USD',
      validFrom: '2026-01-01T00:00:00Z',
      expiresAt: '2026-12-31T23:59:59Z',
      apply: true,
    });
    expect(applied.mode).toBe('applied');
    expect(applied.budget.budgetId).toBe('budget:native:q3');
    expect(applied.budget.limitAmount).toBe('2500.75');
    expect(applied.budget.availableAmount).toBe('2500.75');

    const afterApply = await governance.getGovernanceOverview();
    expect(afterApply.budgets.some((b) => b.budgetId === 'budget:native:q3')).toBe(true);

    const commitments = await governance.getGovernanceBudgetCommitments('budget:native:q3', 20);
    expect(commitments).toEqual([]);

    // Portable cryptographic audit bundle export + native offline verification.
    const bundleJson = await governance.exportGovernanceAuditBundle();
    const verified = await governance.verifyGovernanceAuditBundle(bundleJson);
    expect(verified.valid).toBe(true);
    expect(verified.algorithm).toBe('sha256-jcs-v1');

    // Tampering with the exported bundle checkpoint hash fails cryptographic verification.
    const parsedBundle = JSON.parse(bundleJson) as {
      checkpoint: { checkpoint_hash: string };
    };
    parsedBundle.checkpoint.checkpoint_hash = '0'.repeat(64);
    const tampered = await governance.verifyGovernanceAuditBundle(JSON.stringify(parsedBundle));
    expect(tampered.valid).toBe(false);

    // CNSA 2.0 SHA-384 state proof export + offline verification on real SQLite.
    const proofJson = await governance.exportGovernanceStateProof('store:native-test');
    const proofCheck = await governance.verifyGovernanceStateProof({
      documentJson: proofJson,
      securityPolicy: 'cnsa2_strict',
    });
    expect(proofCheck.valid).toBe(true);
    expect(proofCheck.mode).toBe('unsigned');
    expect(proofCheck.hashAlgorithm).toBe('sha384-jcs-v1');
    expect(proofCheck.actualRoot).toHaveLength(96);
  }, 20_000);

  it('creates, posts, and reverses exact-decimal manual journal entries on real SQLite', async () => {
    const engine = (await embedded.getCommerceEngine()) as unknown as NativeGlBootstrap;
    const gl = engine.generalLedger;
    expect(gl?.initializeChartOfAccounts).toBeTypeOf('function');
    expect(gl?.createPeriod).toBeTypeOf('function');
    expect(gl?.openPeriod).toBeTypeOf('function');

    const accounts = await gl!.initializeChartOfAccounts!();
    const postingAccounts = accounts.filter((a) => a.isPosting !== false && a.isHeader !== true);
    expect(postingAccounts.length).toBeGreaterThanOrEqual(2);
    const debitAccount =
      postingAccounts.find((a) => a.accountType.toLowerCase() === 'asset') ?? postingAccounts[0];
    const creditAccount =
      postingAccounts.find((a) => a.accountType.toLowerCase() === 'revenue') ?? postingAccounts[1];

    const period = await gl!.createPeriod!({
      periodName: '2026-08',
      fiscalYear: 2026,
      periodNumber: 8,
      startDate: '2026-08-01',
      endDate: '2026-08-31',
    });
    await gl!.openPeriod!(period.id);

    // Unbalanced entries are rejected before touching SQLite.
    await expect(
      finance.previewOrCreateJournalEntry({
        entryDate: '2026-08-15',
        description: 'Unbalanced attempt',
        lines: [
          { accountId: debitAccount.id, debitAmount: '100.00' },
          { accountId: creditAccount.id, creditAmount: '99.99' },
        ],
        apply: true,
      }),
    ).rejects.toThrow(/out of balance/i);

    // Balanced preview does not write.
    const preview = await finance.previewOrCreateJournalEntry({
      entryDate: '2026-08-15',
      description: 'Native exact-decimal accrual',
      lines: [
        { accountId: debitAccount.id, debitAmount: '123.45' },
        { accountId: creditAccount.id, creditAmount: '123.45' },
      ],
    });
    expect(preview.preview).toBe(true);
    expect(preview.totalDebits).toBe('123.45');
    expect(preview.totalCredits).toBe('123.45');
    expect(await finance.getJournalEntries()).toHaveLength(0);

    // Apply writes draft entry to SQLite.
    const created = await finance.previewOrCreateJournalEntry({
      entryDate: '2026-08-15',
      description: 'Native exact-decimal accrual',
      lines: [
        { accountId: debitAccount.id, debitAmount: '123.45' },
        { accountId: creditAccount.id, creditAmount: '123.45' },
      ],
      apply: true,
    });
    expect(created.preview).toBe(false);
    expect(created.actor).toBe('controller@stateset.test');
    expect(created.entry?.id).toBeTruthy();
    const entryId = created.entry!.id;

    // Post draft entry -> posted in SQLite.
    const postPreview = await finance.postDraftJournalEntry(entryId);
    expect(postPreview.preview).toBe(true);
    const posted = await finance.postDraftJournalEntry(entryId, { apply: true });
    expect(posted.preview).toBe(false);
    expect(posted.entry?.status.toLowerCase()).toBe('posted');

    // Reverse posted entry -> balanced reversal recorded in SQLite.
    const reversed = await finance.reversePostedJournalEntry(entryId, '2026-08-20', { apply: true });
    expect(reversed.preview).toBe(false);
    expect(reversed.entry?.id).toBeTruthy();

    const ledgerEntries = await finance.getJournalEntries();
    expect(ledgerEntries.length).toBeGreaterThanOrEqual(2);

    const tb = await finance.getTrialBalance('2026-08-31');
    expect(tb.isBalanced).toBe(true);
  });

  it('persists warehouse, purchasing, and EDI operations end-to-end on real SQLite', async () => {
    // 1. Warehouse + storage location
    const whPreview = await operations.previewOrCreateWarehouse({
      code: 'WH-NATIVE-1',
      name: 'Native Test Hub',
      warehouseType: 'distribution',
    });
    expect(whPreview.preview).toBe(true);

    const whApplied = await operations.previewOrCreateWarehouse({
      code: 'WH-NATIVE-1',
      name: 'Native Test Hub',
      warehouseType: 'distribution',
      apply: true,
    });
    expect(whApplied.preview).toBe(false);
    expect(whApplied.warehouse?.id).toBeGreaterThan(0);

    const locApplied = await operations.previewOrCreateWarehouseLocation({
      warehouseId: whApplied.warehouse!.id,
      locationType: 'pick',
      zone: 'A',
      aisle: '01',
      rack: '01',
      bin: '01',
      apply: true,
    });
    expect(locApplied.preview).toBe(false);
    expect(locApplied.location?.warehouseId).toBe(whApplied.warehouse!.id);

    const whPage = await operations.getWarehousePageData();
    expect(whPage.warehouses.some((w) => w.code === 'WH-NATIVE-1')).toBe(true);
    expect(whPage.locations.some((l) => l.id === locApplied.location?.id)).toBe(true);

    // 2. Supplier + exact-decimal Purchase Order lifecycle (draft -> pending_approval -> approved -> sent)
    const supplierRes = await operations.previewOrCreateSupplier({
      name: 'Native Fasteners Ltd',
      email: 'ap@nativefasteners.test',
      apply: true,
    });
    expect(supplierRes.preview).toBe(false);
    const supplierId = supplierRes.supplier!.id;

    const poPreview = await operations.previewOrCreatePurchaseOrder({
      supplierId,
      currency: 'USD',
      items: [
        { sku: 'BOLT-M8', name: 'M8 Stainless Bolt', quantity: 3, unitCostExact: '125.10' },
      ],
    });
    expect(poPreview.preview).toBe(true);
    expect(poPreview.estimatedTotalExact).toBe('375.30');

    const poCreated = await operations.previewOrCreatePurchaseOrder({
      supplierId,
      currency: 'USD',
      items: [
        { sku: 'BOLT-M8', name: 'M8 Stainless Bolt', quantity: 3, unitCostExact: '125.10' },
      ],
      apply: true,
    });
    expect(poCreated.preview).toBe(false);
    const poId = poCreated.purchaseOrder!.id;

    const submitted = await operations.transitionPurchaseOrder({
      purchaseOrderId: poId,
      action: 'submit',
      apply: true,
    });
    expect(submitted.purchaseOrder?.status.toLowerCase()).toContain('pending');

    const approved = await operations.transitionPurchaseOrder({
      purchaseOrderId: poId,
      action: 'approve',
      apply: true,
    });
    expect(approved.purchaseOrder?.status.toLowerCase()).toBe('approved');
    expect(approved.actor).toBe('controller@stateset.test');

    const sent = await operations.transitionPurchaseOrder({
      purchaseOrderId: poId,
      action: 'send',
      apply: true,
    });
    expect(sent.purchaseOrder?.status.toLowerCase()).toBe('sent');

    // Invalid state transition rejected cleanly.
    await expect(
      operations.transitionPurchaseOrder({
        purchaseOrderId: poId,
        action: 'submit',
        apply: true,
      }),
    ).rejects.toThrow(/draft/i);

    // 3. EDI document ingestion, error/requeue transition, terminal immutability & summary
    const ediPreview = await edi.previewOrCreateEdiDocument({
      documentType: '850',
      direction: 'inbound',
      partner: 'ACME-TRADING',
      reference: 'ISA-NATIVE-001',
      payload: 'ISA*00*          *00*          *ZZ*ACME',
    });
    expect(ediPreview.preview).toBe(true);
    expect(ediPreview.hasPayload).toBe(true);

    const ediCreated = await edi.previewOrCreateEdiDocument({
      documentType: '850',
      direction: 'inbound',
      partner: 'ACME-TRADING',
      reference: 'ISA-NATIVE-001',
      payload: 'ISA*00*          *00*          *ZZ*ACME',
      apply: true,
    });
    expect(ediCreated.preview).toBe(false);
    const ediId = ediCreated.document!.id;

    const errored = await edi.transitionEdiDocumentStatus({
      documentId: ediId,
      targetStatus: 'error',
      errorMessage: 'Segment N1 missing qualifier',
      apply: true,
    });
    expect(errored.document?.status).toBe('error');

    const requeued = await edi.transitionEdiDocumentStatus({
      documentId: ediId,
      targetStatus: 'pending',
      apply: true,
    });
    expect(requeued.document?.status).toBe('pending');

    const processed = await edi.transitionEdiDocumentStatus({
      documentId: ediId,
      targetStatus: 'processed',
      apply: true,
    });
    expect(processed.document?.status).toBe('processed');

    // Terminal processed status cannot be mutated again.
    await expect(
      edi.transitionEdiDocumentStatus({
        documentId: ediId,
        targetStatus: 'pending',
        apply: true,
      }),
    ).rejects.toThrow(/terminal status/i);

    const ediPage = await edi.getEdiPageData();
    expect(ediPage.summary.total).toBe(1);
    expect(ediPage.documents.some((d) => d.id === ediId && d.status === 'processed')).toBe(true);
  });
});
