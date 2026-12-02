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
type FinanceActions = typeof import('@/app/actions/finance');
type OperationsActions = typeof import('@/app/actions/operations');

interface NativeGlAccount {
  id: string;
  accountNumber: string;
  accountType: string;
  accountSubType?: string;
  isHeader?: boolean;
  isPosting?: boolean;
}

interface NativeBootstrapEngine {
  customers: {
    create: (input: { email: string; firstName: string; lastName: string }) => Promise<{ id: string }>;
  };
  products: {
    create: (input: {
      name: string;
      description?: string;
      variants?: Array<{ sku: string; price: string | number; isDefault?: boolean }>;
    }) => Promise<{ id: string }>;
    activate?: (id: string) => Promise<unknown>;
  };
  inventory: {
    createItem: (input: { sku: string; name: string; initialQuantity?: number }) => Promise<{ id: number }>;
  };
  orders: {
    create: (input: {
      customerId: string;
      items: Array<{ productId: string; sku: string; name: string; quantity: number; unitPrice: string | number }>;
      currency?: string;
    }) => Promise<{ id: string }>;
  };
  generalLedger: {
    initializeChartOfAccounts: () => Promise<NativeGlAccount[]>;
    createPeriod: (input: {
      periodName: string;
      fiscalYear: number;
      periodNumber: number;
      startDate: string;
      endDate: string;
    }) => Promise<{ id: string }>;
    openPeriod: (id: string) => Promise<{ id: string; status: string }>;
  };
  revenueRecognition: {
    createContract: (input: {
      customerId: string;
      transactionPrice: string;
      currency?: string;
      effectiveDate: string;
      obligations: Array<{
        description: string;
        allocatedAmount: string;
        recognitionMethod: string;
        recognitionStart?: string;
        recognitionEnd?: string;
      }>;
    }) => Promise<{ id: string; obligations: Array<{ id: string }> }>;
    updateContract: (id: string, input: { status?: string }) => Promise<{ id: string; status: string }>;
  };
}

describe('Admin finance & operations server actions against native @stateset/embedded SQLite', () => {
  let tmpDir: string;
  let prevDatabasePath: string | undefined;
  let prevAllowMock: string | undefined;

  let embedded: EmbeddedModule;
  let finance: FinanceActions;
  let operations: OperationsActions;

  beforeAll(async () => {
    prevDatabasePath = process.env.DATABASE_PATH;
    prevAllowMock = process.env.STATESET_ADMIN_ALLOW_MOCK_DATA;

    tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-admin-native-full-'));
    process.env.DATABASE_PATH = path.join(tmpDir, 'admin-native-full.db');
    process.env.STATESET_ADMIN_ALLOW_MOCK_DATA = 'false';

    vi.resetModules();

    embedded = await import('@/lib/embedded');
    finance = await import('@/app/actions/finance');
    operations = await import('@/app/actions/operations');
    // Warm up SQLite migrations once before timed test cases run.
    await embedded.getCommerceEngine();
  }, 20_000);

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

  it('executes Fixed Assets lifecycle (create, place in service, schedule, depreciate, dispose) on real SQLite', async () => {
    const createPreview = await finance.previewOrCreateFixedAsset({
      name: 'CNC Milling Machine',
      category: 'machinery',
      acquisitionDate: '2026-01-15',
      acquisitionCost: '36000.00',
      salvageValue: '6000.00',
      usefulLifeMonths: 60,
      depreciationMethod: 'straight_line',
      currency: 'USD',
    });
    expect(createPreview.preview).toBe(true);
    expect(createPreview.depreciableBase).toBe('30000.00');
    expect(await finance.getFixedAssets()).toHaveLength(0);

    const created = await finance.previewOrCreateFixedAsset({
      name: 'CNC Milling Machine',
      category: 'machinery',
      acquisitionDate: '2026-01-15',
      acquisitionCost: '36000.00',
      salvageValue: '6000.00',
      usefulLifeMonths: 60,
      depreciationMethod: 'straight_line',
      currency: 'USD',
      apply: true,
    });
    expect(created.preview).toBe(false);
    expect(created.asset?.id).toBeTruthy();
    const assetId = created.asset!.id;

    const placed = await finance.transitionFixedAsset({
      assetId,
      action: 'place_in_service',
      date: '2026-02-01',
      apply: true,
    });
    expect(placed.asset?.status.toLowerCase()).toBe('in_service');

    const schedRes = await finance.generateFixedAssetSchedule(assetId, { apply: true });
    expect(schedRes.schedule?.entries.length).toBe(60);

    const depPreview = await finance.postFixedAssetDepreciation(assetId, 2);
    expect(depPreview.preview).toBe(true);
    expect(depPreview.eligibleCount).toBe(2);
    expect(depPreview.eligibleAmount).toBe('1000.00');

    const depApplied = await finance.postFixedAssetDepreciation(assetId, 2, { apply: true });
    expect(depApplied.preview).toBe(false);
    expect(depApplied.asset?.accumulatedDepreciation).toBe('1000.00');

    const disposePreview = await finance.transitionFixedAsset({
      assetId,
      action: 'dispose',
      date: '2026-06-01',
      proceeds: '35500.00',
      notes: 'Upgraded equipment',
    });
    expect(disposePreview.preview).toBe(true);
    expect(disposePreview.estimatedGainLoss).toBe('500.00');

    const disposed = await finance.transitionFixedAsset({
      assetId,
      action: 'dispose',
      date: '2026-06-01',
      proceeds: '35500.00',
      notes: 'Upgraded equipment',
      apply: true,
    });
    expect(disposed.asset?.status.toLowerCase()).toBe('disposed');

    // Second disposal must be refused cleanly.
    await expect(
      finance.transitionFixedAsset({
        assetId,
        action: 'write_off',
        date: '2026-06-02',
        apply: true,
      }),
    ).rejects.toThrow(/already disposed/i);
  });

  it('executes Manufacturing, Quality NCR, Fulfillment Waves, and Traceability on real SQLite', async () => {
    const engine = (await embedded.getCommerceEngine()) as unknown as NativeBootstrapEngine;
    const customer = await engine.customers.create({
      email: 'ops-buyer@native.test',
      firstName: 'Grace',
      lastName: 'Hopper',
    });
    const product = await engine.products.create({
      name: 'Precision Actuator',
      description: 'CNC assembled actuator',
      variants: [{ sku: 'ACT-100', price: 149.5, isDefault: true }],
    });
    await engine.products.activate?.(product.id);
    await engine.inventory.createItem({
      sku: 'ACT-100',
      name: 'Precision Actuator',
      initialQuantity: 50,
    });

    // Provision warehouse & stock locations first so Work Orders can release & receive finished goods.
    const wh = await operations.previewOrCreateWarehouse({
      code: 'WH-OPS-FULL',
      name: 'Fulfillment Center',
      warehouseType: 'distribution',
      apply: true,
    });
    const warehouseId = wh.warehouse!.id;
    const compLoc = await operations.previewOrCreateWarehouseLocation({
      warehouseId,
      locationType: 'bulk',
      zone: 'M',
      aisle: '01',
      rack: '01',
      bin: '01',
      apply: true,
    });
    const outLoc = await operations.previewOrCreateWarehouseLocation({
      warehouseId,
      locationType: 'pick',
      zone: 'FG',
      aisle: '01',
      rack: '01',
      bin: '02',
      apply: true,
    });

    // 1. Manufacturing Work Order lifecycle (create -> start -> complete)
    const woPreview = await operations.previewOrCreateWorkOrder({
      productId: product.id,
      quantityToBuildExact: '10',
      priority: 'high',
      stock: {
        sourceLocationId: compLoc.location!.id,
        outputLocationId: outLoc.location!.id,
        outputSku: 'ACT-100',
      },
    });
    expect(woPreview.preview).toBe(true);

    const woCreated = await operations.previewOrCreateWorkOrder({
      productId: product.id,
      quantityToBuildExact: '10',
      priority: 'high',
      stock: {
        sourceLocationId: compLoc.location!.id,
        outputLocationId: outLoc.location!.id,
        outputSku: 'ACT-100',
      },
      apply: true,
    });
    expect(woCreated.workOrder?.id).toBeTruthy();
    const woId = woCreated.workOrder!.id;

    const woStarted = await operations.transitionWorkOrder({
      workOrderId: woId,
      action: 'start',
      apply: true,
    });
    expect(woStarted.workOrder?.status.toLowerCase()).toBe('in_progress');

    const woCompleted = await operations.transitionWorkOrder({
      workOrderId: woId,
      action: 'complete',
      quantityCompletedExact: '10',
      apply: true,
    });
    expect(woCompleted.workOrder?.status.toLowerCase()).toBe('completed');

    // 2. Quality NCR lifecycle (create -> close with disposition)
    const ncrCreated = await operations.previewOrCreateNcr({
      source: 'production_defect',
      severity: 'minor',
      sku: 'ACT-100',
      quantityAffectedExact: '1',
      description: 'Surface scratch on housing',
      apply: true,
    });
    const ncrId = ncrCreated.ncr!.id;

    const ncrClosed = await operations.transitionNcr({
      ncrId,
      action: 'close',
      disposition: 'rework',
      rootCause: 'Fixture alignment drift',
      apply: true,
    });
    expect(ncrClosed.ncr?.status.toLowerCase()).toBe('closed');

    // 3. Fulfillment Wave lifecycle (order -> wave create -> release -> complete)
    const order = await engine.orders.create({
      customerId: customer.id,
      currency: 'USD',
      items: [{ productId: product.id, sku: 'ACT-100', name: 'Precision Actuator', quantity: 2, unitPrice: 149.5 }],
    });

    const waveCreated = await operations.previewOrCreateWave({
      warehouseId,
      orderIds: [order.id],
      priority: 1,
      apply: true,
    });
    const waveId = waveCreated.wave!.id;

    const waveReleased = await operations.transitionFulfillmentWave({
      waveId,
      action: 'release',
      apply: true,
    });
    expect(waveReleased.wave?.status.toLowerCase()).toBe('released');

    const waveCompleted = await operations.transitionFulfillmentWave({
      waveId,
      action: 'complete',
      apply: true,
    });
    expect(waveCompleted.wave?.status.toLowerCase()).toBe('completed');

    // 4. Traceability: Lots (quarantine -> release), Serials (quarantine), Inbound Receipts (start -> complete)
    const lotCreated = await operations.previewOrCreateLot({
      sku: 'ACT-100',
      lotNumber: 'LOT-NATIVE-01',
      quantityProducedExact: '25',
      apply: true,
    });
    const lotId = lotCreated.lot!.id;

    const lotQ = await operations.transitionLot({
      lotId,
      action: 'quarantine',
      reason: 'Incoming QA hold',
      apply: true,
    });
    expect(lotQ.lot?.status.toLowerCase()).toContain('quarantine');

    const lotRel = await operations.transitionLot({
      lotId,
      action: 'release_quarantine',
      apply: true,
    });
    expect(lotRel.lot?.status.toLowerCase()).toBe('active');

    const serialCreated = await operations.previewOrCreateSerial({
      sku: 'ACT-100',
      serial: 'SN-NATIVE-0001',
      lotNumber: 'LOT-NATIVE-01',
      apply: true,
    });
    const serialQ = await operations.quarantineSerialNumber({
      serialId: serialCreated.serialNumber!.id,
      reason: 'Calibration check',
      apply: true,
    });
    expect(serialQ.serialNumber?.status.toLowerCase()).toContain('quarantine');

    const rcptCreated = await operations.previewOrCreateReceipt({
      receiptType: 'purchase_order',
      warehouseId,
      carrier: 'UPS',
      trackingNumber: '1Z999AA10123456784',
      sku: 'ACT-100',
      expectedQuantityExact: '10',
      apply: true,
    });
    const rcptId = rcptCreated.receipt!.id;

    const rcptStarted = await operations.transitionReceipt({
      receiptId: rcptId,
      action: 'start',
      apply: true,
    });
    expect(rcptStarted.receipt?.status.toLowerCase()).toMatch(/in_?progress|receiving/);

    const rcptCompleted = await operations.transitionReceipt({
      receiptId: rcptId,
      action: 'complete',
      apply: true,
    });
    expect(rcptCompleted.receipt?.status.toLowerCase()).toMatch(/completed|received/);

    const tracePage = await operations.getTraceabilityPageData();
    expect(tracePage.lots.some((l) => l.id === lotId)).toBe(true);
    expect(tracePage.serials.some((s) => s.serial === 'SN-NATIVE-0001')).toBe(true);
    expect(tracePage.receipts.some((r) => r.id === rcptId)).toBe(true);
  });

  it('executes ASC 606 Revenue Recognition schedules and GL Month-End Close on real SQLite', async () => {
    const engine = (await embedded.getCommerceEngine()) as unknown as NativeBootstrapEngine;
    const customer = await engine.customers.create({
      email: 'asc606@native.test',
      firstName: 'Ada',
      lastName: 'Lovelace',
    });

    const contract = await engine.revenueRecognition.createContract({
      customerId: customer.id,
      transactionPrice: '1200.00',
      currency: 'USD',
      effectiveDate: '2026-01-01',
      obligations: [
        {
          description: 'Annual Enterprise License',
          allocatedAmount: '1200.00',
          recognitionMethod: 'ratable_over_time',
          recognitionStart: '2026-01-01',
          recognitionEnd: '2026-12-31',
        },
      ],
    });
    expect(contract.obligations.length).toBe(1);
    await engine.revenueRecognition.updateContract(contract.id, { status: 'active' });
    const obligationId = contract.obligations[0].id;

    const sched = await finance.generateRevenueSchedule(obligationId, { apply: true });
    expect(sched.schedule?.entries.length).toBeGreaterThanOrEqual(12);

    const recPreview = await finance.recognizeRevenuePeriod(obligationId, '2026-03-31');
    expect(recPreview.preview).toBe(true);
    expect(recPreview.eligibleCount).toBe(3);

    const recApplied = await finance.recognizeRevenuePeriod(obligationId, '2026-03-31', {
      apply: true,
    });
    expect(recApplied.preview).toBe(false);
    expect(
      recApplied.schedule?.entries.filter((e) => e.status === 'recognized').length,
    ).toBeGreaterThanOrEqual(3);

    // GL Posting Config & Month-End Close (dry-run + real close)
    const accounts = await engine.generalLedger.initializeChartOfAccounts();
    const posting = accounts.filter((a) => a.isPosting !== false && a.isHeader !== true);
    const pick = (sub: string, fallbackType: string) =>
      posting.find((a) => a.accountSubType?.toLowerCase() === sub) ??
      posting.find((a) => a.accountType.toLowerCase() === fallbackType) ??
      posting[0];

    const cfg = await finance.setGlPostingConfig({
      configName: 'native-default',
      cashAccountId: pick('cash', 'asset').id,
      accountsReceivableAccountId: pick('accounts_receivable', 'asset').id,
      inventoryAccountId: pick('inventory', 'asset').id,
      accountsPayableAccountId: pick('accounts_payable', 'liability').id,
      salesRevenueAccountId: pick('sales_revenue', 'revenue').id,
      cogsAccountId: pick('cost_of_goods_sold', 'expense').id,
      autoPostDepreciation: true,
      autoPostRevenueRecognition: true,
    });
    expect(cfg.configName).toBe('native-default');
    expect((await finance.getGlPostingConfig())?.configName).toBe('native-default');

    const period = await engine.generalLedger.createPeriod({
      periodName: '2026-09',
      fiscalYear: 2026,
      periodNumber: 9,
      startDate: '2026-09-01',
      endDate: '2026-09-30',
    });
    await engine.generalLedger.openPeriod(period.id);

    // Post real revenue in 2026-09 so month-end close rolls exact net income into Retained Earnings.
    await finance.previewOrCreateJournalEntry({
      entryDate: '2026-09-15',
      description: 'September subscription revenue',
      autoPost: true,
      lines: [
        { accountId: pick('cash', 'asset').id, debitAmount: '500.00' },
        { accountId: pick('sales_revenue', 'revenue').id, creditAmount: '500.00' },
      ],
      apply: true,
    });

    const dryClose = await finance.closeMonthDryRun(period.id);
    expect(dryClose.dryRun).toBe(true);

    const realClose = await finance.runCloseMonth(period.id);
    expect(realClose.dryRun).toBe(false);
    expect(realClose.periodStatus.toLowerCase()).toBe('closed');
  });
});
