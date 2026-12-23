/**
 * Tests for the operations server actions (purchasing, warehouse,
 * manufacturing, fulfillment, traceability).
 *
 * Server actions bypass the API middleware, so every exported action in
 * `@/app/actions/operations` must enforce the admin session itself via
 * `requireAdminSession()`. Preview-first mutations must additionally require
 * `apply: true` and `requireFinanceActor()` before mutating the embedded
 * engine.
 *
 * @module tests/unit/app/actions/operations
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

vi.mock('@/lib/shared/finance-actor', () => ({
  requireFinanceActor: vi.fn().mockResolvedValue('admin_ops_1'),
}));

// Enumerate every named export explicitly (a Proxy-based mock makes the
// module look thenable and hangs the import).
vi.mock('@/lib/embedded', () => ({
  purchaseOrdersApi: {
    list: vi.fn().mockResolvedValue([]),
    get: vi.fn().mockResolvedValue(null),
    listSuppliers: vi.fn().mockResolvedValue([]),
    createSupplier: vi.fn().mockResolvedValue({
      id: 'sup_new_1',
      name: 'Pacific Precision Co',
      supplierCode: 'SUP-PPC',
      email: 'orders@pacific.example',
      phone: '+1-555-0199',
      isActive: true,
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    create: vi.fn().mockResolvedValue({
      id: 'po_new_1',
      poNumber: 'PO-7099',
      supplierId: 'sup_100',
      status: 'draft',
      currency: 'USD',
      subtotal: 37.235,
      total: 37.235,
      subtotalExact: '37.235',
      totalExact: '37.235',
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    submit: vi.fn().mockResolvedValue({
      id: 'po_1',
      poNumber: 'PO-7000',
      supplierId: 'sup_100',
      status: 'pending_approval',
      subtotal: 1000,
      total: 1070,
      totalExact: '1070.00',
      createdAt: '2026-07-01T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    approve: vi.fn().mockResolvedValue({
      id: 'po_1',
      poNumber: 'PO-7000',
      supplierId: 'sup_100',
      status: 'approved',
      subtotal: 1000,
      total: 1070,
      totalExact: '1070.00',
      createdAt: '2026-07-01T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    send: vi.fn().mockResolvedValue({
      id: 'po_1',
      poNumber: 'PO-7000',
      supplierId: 'sup_100',
      status: 'sent',
      subtotal: 1000,
      total: 1070,
      totalExact: '1070.00',
      createdAt: '2026-07-01T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    cancel: vi.fn().mockResolvedValue({
      id: 'po_1',
      poNumber: 'PO-7000',
      supplierId: 'sup_100',
      status: 'cancelled',
      subtotal: 1000,
      total: 1070,
      totalExact: '1070.00',
      createdAt: '2026-07-01T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
  },
  warehouseApi: {
    listWarehouses: vi.fn().mockResolvedValue([]),
    listLocations: vi.fn().mockResolvedValue([]),
    createWarehouse: vi.fn().mockResolvedValue({
      id: 4,
      code: 'WH-WEST',
      name: 'West Coast Hub',
      warehouseType: 'distribution',
      isActive: true,
      timezone: 'America/Los_Angeles',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    createLocation: vi.fn().mockResolvedValue({
      id: 99,
      warehouseId: 1,
      code: 'WH-MAIN-A-1',
      locationType: 'pick',
      zone: 'A',
      aisle: '1',
      isActive: true,
      isPickable: true,
      isReceivable: false,
    }),
  },
  cycleCountsApi: {
    list: vi.fn().mockResolvedValue([]),
    get: vi.fn().mockResolvedValue(null),
    create: vi.fn().mockResolvedValue({
      id: 'cc_new_1',
      warehouseId: 1,
      status: 'draft',
      countedBy: 'admin_ops_1',
      lines: [
        { id: 'l1', cycleCountId: 'cc_new_1', sku: 'SKU-1', expectedQuantity: '0.00' },
        { id: 'l2', cycleCountId: 'cc_new_1', sku: 'SKU-2', expectedQuantity: '0.00' },
      ],
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    start: vi.fn().mockResolvedValue({
      id: 'cc_1',
      warehouseId: 1,
      status: 'in_progress',
      lines: [],
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    complete: vi.fn().mockResolvedValue({
      id: 'cc_1',
      warehouseId: 1,
      status: 'completed',
      lines: [],
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    cancel: vi.fn().mockResolvedValue({
      id: 'cc_1',
      warehouseId: 1,
      status: 'cancelled',
      lines: [],
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
  },
  workOrdersApi: {
    list: vi.fn().mockResolvedValue([]),
    get: vi.fn().mockResolvedValue(null),
    create: vi.fn().mockResolvedValue({
      id: 'wo_new_1',
      workOrderNumber: 'WO-9100',
      productId: 'prod_200',
      status: 'planned',
      priority: 'high',
      quantityToBuild: 25,
      quantityToBuildExact: '25.5',
      quantityCompleted: 0,
      quantityCompletedExact: '0',
      version: 1,
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    start: vi.fn().mockResolvedValue({
      id: 'wo_1',
      workOrderNumber: 'WO-9000',
      productId: 'prod_200',
      status: 'in_progress',
      priority: 'normal',
      quantityToBuild: 20,
      quantityCompleted: 0,
      version: 2,
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    completeExact: vi.fn().mockResolvedValue({
      id: 'wo_1',
      workOrderNumber: 'WO-9000',
      productId: 'prod_200',
      status: 'completed',
      priority: 'normal',
      quantityToBuild: 20,
      quantityCompleted: 20,
      quantityCompletedExact: '20',
      version: 3,
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    cancel: vi.fn().mockResolvedValue({
      id: 'wo_1',
      workOrderNumber: 'WO-9000',
      productId: 'prod_200',
      status: 'cancelled',
      priority: 'normal',
      quantityToBuild: 20,
      quantityCompleted: 0,
      version: 2,
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
  },
  qualityApi: {
    listInspections: vi.fn().mockResolvedValue([]),
    listNcrs: vi.fn().mockResolvedValue([]),
    getNcr: vi.fn().mockResolvedValue(null),
    createNcr: vi.fn().mockResolvedValue({
      id: 'ncr_new_1',
      ncrNumber: 'NCR-9800',
      source: 'inspection',
      severity: 'major',
      sku: 'SKU-1000',
      quantityAffected: 5,
      status: 'open',
      description: 'Dimensional variance',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    updateNcr: vi.fn().mockResolvedValue({
      id: 'ncr_1',
      ncrNumber: 'NCR-9700',
      source: 'inspection',
      severity: 'critical',
      sku: 'SKU-1000',
      quantityAffected: 12,
      status: 'cancelled',
      disposition: 'rework',
      description: 'Out of spec',
      createdAt: '2026-07-01T00:00:00.000Z',
    }),
    closeNcr: vi.fn().mockResolvedValue({
      id: 'ncr_1',
      ncrNumber: 'NCR-9700',
      source: 'inspection',
      severity: 'critical',
      sku: 'SKU-1000',
      quantityAffected: 12,
      status: 'closed',
      disposition: 'rework',
      description: 'Out of spec',
      createdAt: '2026-07-01T00:00:00.000Z',
      closedAt: '2026-07-20T00:00:00.000Z',
    }),
  },
  fulfillmentApi: {
    listWaves: vi.fn().mockResolvedValue([]),
    getWave: vi.fn().mockResolvedValue(null),
    createWave: vi.fn().mockResolvedValue({
      id: 'wave_new_1',
      waveNumber: 'WAVE-4099',
      warehouseId: 1,
      orderCount: 2,
      status: 'draft',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    releaseWave: vi.fn().mockResolvedValue({
      id: 'wave_1',
      waveNumber: 'WAVE-4000',
      warehouseId: 1,
      orderCount: 2,
      status: 'released',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    completeWave: vi.fn().mockResolvedValue({
      id: 'wave_1',
      waveNumber: 'WAVE-4000',
      warehouseId: 1,
      orderCount: 2,
      status: 'completed',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    cancelWave: vi.fn().mockResolvedValue({
      id: 'wave_1',
      waveNumber: 'WAVE-4000',
      warehouseId: 1,
      orderCount: 2,
      status: 'cancelled',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    listPicks: vi.fn().mockResolvedValue([]),
    getPick: vi.fn().mockResolvedValue(null),
    assignPick: vi.fn().mockResolvedValue({
      id: 'pick_1',
      waveId: 'wave_1',
      orderId: 'ord_1',
      sku: 'SKU-1',
      quantityRequested: 3,
      quantityPicked: 0,
      status: 'assigned',
      assignedTo: 'picker_7',
    }),
    startPick: vi.fn().mockResolvedValue({
      id: 'pick_1',
      waveId: 'wave_1',
      orderId: 'ord_1',
      sku: 'SKU-1',
      quantityRequested: 3,
      quantityPicked: 0,
      status: 'in_progress',
      assignedTo: 'picker_7',
    }),
    cancelPick: vi.fn().mockResolvedValue({
      id: 'pick_1',
      waveId: 'wave_1',
      orderId: 'ord_1',
      sku: 'SKU-1',
      quantityRequested: 3,
      quantityPicked: 0,
      status: 'cancelled',
    }),
  },
  lotsApi: {
    list: vi.fn().mockResolvedValue([]),
    get: vi.fn().mockResolvedValue(null),
    create: vi.fn().mockResolvedValue({
      id: 'lot_new_1',
      lotNumber: 'LOT-3100',
      sku: 'SKU-1000',
      quantityProduced: 100,
      quantityAvailable: 100,
      quantityReserved: 0,
      status: 'active',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    quarantine: vi.fn().mockResolvedValue({
      id: 'lot_1',
      lotNumber: 'LOT-3000',
      sku: 'SKU-1000',
      quantityProduced: 500,
      quantityAvailable: 0,
      quantityReserved: 0,
      status: 'quarantined',
      createdAt: '2026-07-01T00:00:00.000Z',
    }),
    releaseQuarantine: vi.fn().mockResolvedValue({
      id: 'lot_1',
      lotNumber: 'LOT-3000',
      sku: 'SKU-1000',
      quantityProduced: 500,
      quantityAvailable: 500,
      quantityReserved: 0,
      status: 'active',
      createdAt: '2026-07-01T00:00:00.000Z',
    }),
  },
  serialsApi: {
    list: vi.fn().mockResolvedValue([]),
    get: vi.fn().mockResolvedValue(null),
    create: vi.fn().mockResolvedValue({
      id: 'ser_new_1',
      serial: 'SN-00009001',
      sku: 'SKU-1000',
      status: 'available',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    quarantine: vi.fn().mockResolvedValue({
      id: 'ser_1',
      serial: 'SN-00002000',
      sku: 'SKU-1000',
      status: 'quarantined',
      createdAt: '2026-06-01T00:00:00.000Z',
    }),
  },
  receivingApi: {
    listReceipts: vi.fn().mockResolvedValue([]),
    getReceipt: vi.fn().mockResolvedValue(null),
    createReceipt: vi.fn().mockResolvedValue({
      id: 'rcpt_new_1',
      receiptNumber: 'RCV-1600',
      receiptType: 'purchase_order',
      warehouseId: 1,
      status: 'expected',
      carrier: 'UPS',
      createdAt: '2026-07-20T00:00:00.000Z',
    }),
    startReceiving: vi.fn().mockResolvedValue({
      id: 'rcpt_1',
      receiptNumber: 'RCV-1500',
      receiptType: 'purchase_order',
      warehouseId: 1,
      status: 'in_progress',
      createdAt: '2026-07-01T00:00:00.000Z',
    }),
    completeReceiving: vi.fn().mockResolvedValue({
      id: 'rcpt_1',
      receiptNumber: 'RCV-1500',
      receiptType: 'purchase_order',
      warehouseId: 1,
      status: 'completed',
      createdAt: '2026-07-01T00:00:00.000Z',
    }),
    cancelReceipt: vi.fn().mockResolvedValue({
      id: 'rcpt_1',
      receiptNumber: 'RCV-1500',
      receiptType: 'purchase_order',
      warehouseId: 1,
      status: 'cancelled',
      createdAt: '2026-07-01T00:00:00.000Z',
    }),
  },
}));

import {
  getPurchaseOrders,
  getPurchaseOrder,
  getSuppliers,
  getPurchasingPageData,
  previewOrCreateSupplier,
  previewOrCreatePurchaseOrder,
  transitionPurchaseOrder,
  getWarehouses,
  getWarehouseLocations,
  getCycleCounts,
  getWarehousePageData,
  previewOrCreateWarehouse,
  previewOrCreateWarehouseLocation,
  previewOrCreateCycleCount,
  transitionCycleCount,
  getWorkOrders,
  getWorkOrder,
  getQualityInspections,
  getNonConformanceReports,
  getManufacturingPageData,
  previewOrCreateWorkOrder,
  transitionWorkOrder,
  previewOrCreateNcr,
  transitionNcr,
  getFulfillmentWaves,
  getPickTasks,
  getFulfillmentPageData,
  previewOrCreateWave,
  transitionFulfillmentWave,
  transitionPickTask,
  getLots,
  getSerials,
  getReceipts,
  getTraceabilityPageData,
  previewOrCreateLot,
  transitionLot,
  previewOrCreateSerial,
  quarantineSerialNumber,
  previewOrCreateReceipt,
  transitionReceipt,
} from '@/app/actions/operations';
import {
  purchaseOrdersApi,
  warehouseApi,
  cycleCountsApi,
  workOrdersApi,
  qualityApi,
  fulfillmentApi,
  lotsApi,
  serialsApi,
  receivingApi,
} from '@/lib/embedded';
import { requireFinanceActor } from '@/lib/shared/finance-actor';

beforeEach(() => {
  cookieStore.clear();
  vi.clearAllMocks();
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

const UNAUTHORIZED = { statusCode: 401, code: 'UNAUTHORIZED' };

describe('operations actions auth guard', () => {
  describe('without a session', () => {
    it('rejects purchasing reads and writes and never reaches the embedded engine', async () => {
      await expect(getPurchaseOrders()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getPurchaseOrder('po_1')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getSuppliers()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getPurchasingPageData()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateSupplier({ name: 'Pacific Precision Co', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreatePurchaseOrder({
          supplierId: 'sup_100',
          items: [{ sku: 'SKU-1', name: 'Bearing', quantity: 2, unitCostExact: '10.00' }],
          apply: true,
        }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        transitionPurchaseOrder({ purchaseOrderId: 'po_1', action: 'approve', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);

      expect(purchaseOrdersApi.list).not.toHaveBeenCalled();
      expect(purchaseOrdersApi.listSuppliers).not.toHaveBeenCalled();
      expect(purchaseOrdersApi.createSupplier).not.toHaveBeenCalled();
      expect(purchaseOrdersApi.create).not.toHaveBeenCalled();
      expect(purchaseOrdersApi.approve).not.toHaveBeenCalled();
      expect(requireFinanceActor).not.toHaveBeenCalled();
    });

    it('rejects warehouse reads and writes', async () => {
      await expect(getWarehouses()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getWarehouseLocations(1)).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getCycleCounts()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getWarehousePageData()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateWarehouse({ code: 'WH-X', name: 'Test WH', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateWarehouseLocation({ warehouseId: 1, locationType: 'pick', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateCycleCount({ warehouseId: 1, skus: ['SKU-1'], apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        transitionCycleCount({ cycleCountId: 'cc_1', action: 'start', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      expect(warehouseApi.listWarehouses).not.toHaveBeenCalled();
      expect(warehouseApi.createWarehouse).not.toHaveBeenCalled();
      expect(cycleCountsApi.list).not.toHaveBeenCalled();
      expect(cycleCountsApi.create).not.toHaveBeenCalled();
      expect(requireFinanceActor).not.toHaveBeenCalled();
    });

    it('rejects fulfillment reads and writes', async () => {
      await expect(getFulfillmentWaves()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getPickTasks()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getFulfillmentPageData()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateWave({ warehouseId: 1, orderIds: ['ord_1'], apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        transitionFulfillmentWave({ waveId: 'wave_1', action: 'release', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        transitionPickTask({
          pickId: 'pick_1',
          action: 'assign',
          assignedTo: 'picker_7',
          apply: true,
        }),
      ).rejects.toMatchObject(UNAUTHORIZED);

      expect(fulfillmentApi.listWaves).not.toHaveBeenCalled();
      expect(fulfillmentApi.listPicks).not.toHaveBeenCalled();
      expect(fulfillmentApi.createWave).not.toHaveBeenCalled();
      expect(fulfillmentApi.releaseWave).not.toHaveBeenCalled();
      expect(fulfillmentApi.assignPick).not.toHaveBeenCalled();
      expect(requireFinanceActor).not.toHaveBeenCalled();
    });

    it('rejects traceability reads and writes', async () => {
      await expect(getLots()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getSerials()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getReceipts()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getTraceabilityPageData()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateLot({ sku: 'SKU-1', quantityProducedExact: '10', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        transitionLot({ lotId: 'lot_1', action: 'quarantine', reason: 'test', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateSerial({ sku: 'SKU-1', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        quarantineSerialNumber({ serialId: 'ser_1', reason: 'test', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateReceipt({ receiptType: 'purchase_order', warehouseId: 1, apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        transitionReceipt({ receiptId: 'rcpt_1', action: 'start', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      expect(lotsApi.list).not.toHaveBeenCalled();
      expect(lotsApi.create).not.toHaveBeenCalled();
      expect(serialsApi.list).not.toHaveBeenCalled();
      expect(serialsApi.create).not.toHaveBeenCalled();
      expect(receivingApi.listReceipts).not.toHaveBeenCalled();
      expect(receivingApi.createReceipt).not.toHaveBeenCalled();
      expect(requireFinanceActor).not.toHaveBeenCalled();
    });

    it('rejects manufacturing and quality reads and writes', async () => {
      await expect(getWorkOrders()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getWorkOrder('wo_1')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getQualityInspections()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getNonConformanceReports()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getManufacturingPageData()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateWorkOrder({ productId: 'prod_1', quantityToBuildExact: '5', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        transitionWorkOrder({ workOrderId: 'wo_1', action: 'start', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateNcr({
          source: 'inspection',
          severity: 'major',
          sku: 'SKU-1',
          quantityAffectedExact: '2',
          description: 'defect',
          apply: true,
        }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        transitionNcr({ ncrId: 'ncr_1', action: 'close', disposition: 'rework', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      expect(workOrdersApi.list).not.toHaveBeenCalled();
      expect(workOrdersApi.create).not.toHaveBeenCalled();
      expect(qualityApi.listNcrs).not.toHaveBeenCalled();
      expect(qualityApi.createNcr).not.toHaveBeenCalled();
      expect(requireFinanceActor).not.toHaveBeenCalled();
    });
  });

  describe('with a valid session cookie', () => {
    beforeEach(() => {
      cookieStore.set(ADMIN_SESSION_COOKIE, { value: 'test-session-token' });
      vi.stubGlobal(
        'fetch',
        vi.fn().mockResolvedValue({
          ok: true,
          json: async () => ({ authenticated: true, user: { id: 'admin-1', role: 'admin' } }),
        }),
      );
    });

    it('aggregates purchase orders + suppliers in one action', async () => {
      await expect(getPurchasingPageData()).resolves.toEqual({
        purchaseOrders: [],
        suppliers: [],
      });
      expect(purchaseOrdersApi.list).toHaveBeenCalled();
      expect(purchaseOrdersApi.listSuppliers).toHaveBeenCalled();
    });

    it('rejects an empty purchase order id before touching the engine', async () => {
      await expect(getPurchaseOrder('  ')).rejects.toThrow(/id is required/);
      expect(purchaseOrdersApi.get).not.toHaveBeenCalled();
    });

    it('previews and commits supplier registration with verified actor attribution', async () => {
      const preview = await previewOrCreateSupplier({
        name: '  Pacific Precision Co  ',
        supplierCode: 'SUP-PPC',
        email: 'orders@pacific.example',
      });
      expect(preview).toMatchObject({
        preview: true,
        name: 'Pacific Precision Co',
        supplierCode: 'SUP-PPC',
        email: 'orders@pacific.example',
      });
      expect(requireFinanceActor).not.toHaveBeenCalled();
      expect(purchaseOrdersApi.createSupplier).not.toHaveBeenCalled();

      const committed = await previewOrCreateSupplier({
        name: 'Pacific Precision Co',
        supplierCode: 'SUP-PPC',
        email: 'orders@pacific.example',
        apply: true,
      });
      expect(committed.preview).toBe(false);
      expect(committed.actor).toBe('admin_ops_1');
      expect(committed.supplier?.id).toBe('sup_new_1');
      expect(requireFinanceActor).toHaveBeenCalledTimes(1);
      expect(purchaseOrdersApi.createSupplier).toHaveBeenCalledWith({
        name: 'Pacific Precision Co',
        supplierCode: 'SUP-PPC',
        email: 'orders@pacific.example',
        phone: undefined,
      });

      await expect(
        previewOrCreateSupplier({ name: 'Bad Email Supplier', email: 'not-an-email' }),
      ).rejects.toThrow(/Invalid supplier email/);
    });

    it('previews and commits purchase orders with exact BigInt decimal line totals', async () => {
      vi.mocked(purchaseOrdersApi.listSuppliers).mockResolvedValue([
        {
          id: 'sup_100',
          name: 'Northwind Components',
          supplierCode: 'SUP-NWC',
          isActive: true,
          createdAt: '2026-01-01T00:00:00.000Z',
        },
        {
          id: 'sup_inactive',
          name: 'Retired Supply',
          isActive: false,
          createdAt: '2026-01-01T00:00:00.000Z',
        },
      ]);

      const preview = await previewOrCreatePurchaseOrder({
        supplierId: 'sup_100',
        currency: 'eur',
        notes: 'Q4 replenishment',
        items: [
          { sku: 'SKU-1', name: 'Bearing', quantity: 3, unitCostExact: '12.345' },
          { sku: 'SKU-2', name: 'Washer', quantity: 2, unitCostExact: '0.10' },
        ],
      });
      expect(preview).toMatchObject({
        preview: true,
        supplierId: 'sup_100',
        supplierName: 'Northwind Components',
        currency: 'EUR',
        estimatedTotalExact: '37.235',
      });
      expect(preview.lines[0]?.lineTotalExact).toBe('37.035');
      expect(preview.lines[1]?.lineTotalExact).toBe('0.20');
      expect(requireFinanceActor).not.toHaveBeenCalled();
      expect(purchaseOrdersApi.create).not.toHaveBeenCalled();

      const committed = await previewOrCreatePurchaseOrder({
        supplierId: 'sup_100',
        currency: 'usd',
        items: [{ sku: 'SKU-1', name: 'Bearing', quantity: 3, unitCostExact: '12.345' }],
        apply: true,
      });
      expect(committed.preview).toBe(false);
      expect(committed.actor).toBe('admin_ops_1');
      expect(committed.purchaseOrder?.poNumber).toBe('PO-7099');
      expect(purchaseOrdersApi.create).toHaveBeenCalledWith({
        supplierId: 'sup_100',
        currency: 'USD',
        notes: undefined,
        items: [{ sku: 'SKU-1', name: 'Bearing', quantity: 3, unitCostExact: '12.345' }],
      });

      await expect(
        previewOrCreatePurchaseOrder({
          supplierId: 'sup_inactive',
          items: [{ sku: 'SKU-1', name: 'Bearing', quantity: 1, unitCostExact: '5.00' }],
        }),
      ).rejects.toThrow(/inactive/);

      await expect(
        previewOrCreatePurchaseOrder({
          supplierId: 'sup_missing',
          items: [{ sku: 'SKU-1', name: 'Bearing', quantity: 1, unitCostExact: '5.00' }],
        }),
      ).rejects.toThrow(/Supplier not found/);

      await expect(
        previewOrCreatePurchaseOrder({
          supplierId: 'sup_100',
          items: [{ sku: 'SKU-1', name: 'Bearing', quantity: 1, unitCostExact: '-1.00' }],
        }),
      ).rejects.toThrow(/exact non-negative decimal/);
    });

    it('enforces purchase order lifecycle transitions and verified approver identity', async () => {
      vi.mocked(purchaseOrdersApi.get).mockResolvedValueOnce({
        id: 'po_1',
        poNumber: 'PO-7000',
        supplierId: 'sup_100',
        status: 'pending_approval',
        subtotal: 1000,
        total: 1070,
        totalExact: '1070.00',
        createdAt: '2026-07-01T00:00:00.000Z',
        updatedAt: '2026-07-02T00:00:00.000Z',
      });
      const preview = await transitionPurchaseOrder({
        purchaseOrderId: 'po_1',
        action: 'approve',
      });
      expect(preview).toMatchObject({
        preview: true,
        action: 'approve',
        currentStatus: 'pending_approval',
        targetStatus: 'approved',
        totalExact: '1070.00',
      });
      expect(purchaseOrdersApi.approve).not.toHaveBeenCalled();
      expect(requireFinanceActor).not.toHaveBeenCalled();

      vi.mocked(purchaseOrdersApi.get).mockResolvedValueOnce({
        id: 'po_1',
        poNumber: 'PO-7000',
        supplierId: 'sup_100',
        status: 'pending_approval',
        subtotal: 1000,
        total: 1070,
        totalExact: '1070.00',
        createdAt: '2026-07-01T00:00:00.000Z',
        updatedAt: '2026-07-02T00:00:00.000Z',
      });
      const approved = await transitionPurchaseOrder({
        purchaseOrderId: 'po_1',
        action: 'approve',
        apply: true,
      });
      expect(approved.preview).toBe(false);
      expect(approved.actor).toBe('admin_ops_1');
      expect(purchaseOrdersApi.approve).toHaveBeenCalledWith('po_1', 'admin_ops_1');

      vi.mocked(purchaseOrdersApi.get).mockResolvedValueOnce({
        id: 'po_1',
        poNumber: 'PO-7000',
        supplierId: 'sup_100',
        status: 'draft',
        subtotal: 1000,
        total: 1070,
        createdAt: '2026-07-01T00:00:00.000Z',
        updatedAt: '2026-07-02T00:00:00.000Z',
      });
      await transitionPurchaseOrder({ purchaseOrderId: 'po_1', action: 'submit', apply: true });
      expect(purchaseOrdersApi.submit).toHaveBeenCalledWith('po_1');

      vi.mocked(purchaseOrdersApi.get).mockResolvedValueOnce({
        id: 'po_1',
        poNumber: 'PO-7000',
        supplierId: 'sup_100',
        status: 'approved',
        subtotal: 1000,
        total: 1070,
        createdAt: '2026-07-01T00:00:00.000Z',
        updatedAt: '2026-07-02T00:00:00.000Z',
      });
      await transitionPurchaseOrder({ purchaseOrderId: 'po_1', action: 'send', apply: true });
      expect(purchaseOrdersApi.send).toHaveBeenCalledWith('po_1');

      vi.mocked(purchaseOrdersApi.get).mockResolvedValueOnce({
        id: 'po_2',
        poNumber: 'PO-7001',
        supplierId: 'sup_100',
        status: 'received',
        subtotal: 500,
        total: 535,
        createdAt: '2026-07-01T00:00:00.000Z',
        updatedAt: '2026-07-02T00:00:00.000Z',
      });
      await expect(
        transitionPurchaseOrder({ purchaseOrderId: 'po_2', action: 'cancel', apply: true }),
      ).rejects.toThrow(/cannot be cancelled/);
    });

    it('passes the warehouse id through to the location accessor', async () => {
      await getWarehouseLocations(3);
      expect(warehouseApi.listLocations).toHaveBeenCalledWith(3);

      await getWarehouseLocations();
      expect(warehouseApi.listLocations).toHaveBeenLastCalledWith(undefined);
    });

    it('rejects a non-positive warehouse id', async () => {
      await expect(getWarehouseLocations(0)).rejects.toThrow(/positive integer/);
      await expect(getCycleCounts({ warehouseId: -2 })).rejects.toThrow(/positive integer/);
      expect(cycleCountsApi.list).not.toHaveBeenCalled();
    });

    it('passes the cycle count filter through untouched', async () => {
      const filter = { warehouseId: 2, status: 'completed', limit: 10, offset: 5 };
      await getCycleCounts(filter);
      expect(cycleCountsApi.list).toHaveBeenCalledWith(filter);
    });

    it('aggregates warehouses + locations + cycle counts', async () => {
      await expect(getWarehousePageData()).resolves.toEqual({
        warehouses: [],
        locations: [],
        cycleCounts: [],
      });
      expect(warehouseApi.listWarehouses).toHaveBeenCalled();
      expect(warehouseApi.listLocations).toHaveBeenCalled();
      expect(cycleCountsApi.list).toHaveBeenCalled();
    });

    it('aggregates work orders + inspections + NCRs', async () => {
      await expect(getManufacturingPageData()).resolves.toEqual({
        workOrders: [],
        inspections: [],
        ncrs: [],
      });
      expect(workOrdersApi.list).toHaveBeenCalled();
      expect(qualityApi.listInspections).toHaveBeenCalled();
      expect(qualityApi.listNcrs).toHaveBeenCalled();
    });

    it('rejects an empty work order id before touching the engine', async () => {
      await expect(getWorkOrder('')).rejects.toThrow(/id is required/);
      expect(workOrdersApi.get).not.toHaveBeenCalled();
    });

    it('aggregates waves + pick tasks', async () => {
      await expect(getFulfillmentPageData()).resolves.toEqual({ waves: [], picks: [] });
      expect(fulfillmentApi.listWaves).toHaveBeenCalled();
      expect(fulfillmentApi.listPicks).toHaveBeenCalled();
    });

    it('filters waves by status and rejects a blank status', async () => {
      vi.mocked(fulfillmentApi.listWaves).mockResolvedValueOnce([
        { id: 'w1', waveNumber: 'WAVE-1', warehouseId: 1, orderCount: 2, status: 'released', createdAt: 'x' },
        { id: 'w2', waveNumber: 'WAVE-2', warehouseId: 1, orderCount: 3, status: 'completed', createdAt: 'x' },
      ]);
      await expect(getFulfillmentWaves('released')).resolves.toMatchObject([{ id: 'w1' }]);

      await expect(getFulfillmentWaves('   ')).rejects.toThrow(/status is required/);
    });

    it('previews and commits fulfillment wave creation with deduplicated order IDs', async () => {
      const preview = await previewOrCreateWave({
        warehouseId: 1,
        orderIds: ['ord_1', 'ord_2', 'ord_1'],
        priority: 5,
        notes: 'Morning run',
      });
      expect(preview).toMatchObject({
        preview: true,
        warehouseId: 1,
        orderIds: ['ord_1', 'ord_2'],
        orderCount: 2,
        priority: 5,
      });
      expect(requireFinanceActor).not.toHaveBeenCalled();
      expect(fulfillmentApi.createWave).not.toHaveBeenCalled();

      const committed = await previewOrCreateWave({
        warehouseId: 1,
        orderIds: ['ord_1', 'ord_2', 'ord_1'],
        priority: 5,
        notes: 'Morning run',
        apply: true,
      });
      expect(committed.preview).toBe(false);
      expect(committed.actor).toBe('admin_ops_1');
      expect(committed.wave?.waveNumber).toBe('WAVE-4099');
      expect(fulfillmentApi.createWave).toHaveBeenCalledWith({
        warehouseId: 1,
        orderIds: ['ord_1', 'ord_2'],
        priority: 5,
        notes: 'Morning run',
      });
    });

    it('enforces fulfillment wave transitions (release, complete, cancel)', async () => {
      vi.mocked(fulfillmentApi.getWave).mockResolvedValueOnce({
        id: 'wave_1',
        waveNumber: 'WAVE-4000',
        warehouseId: 1,
        orderCount: 2,
        status: 'draft',
        createdAt: '2026-07-01T00:00:00.000Z',
      });
      const preview = await transitionFulfillmentWave({ waveId: 'wave_1', action: 'release' });
      expect(preview).toMatchObject({
        preview: true,
        currentStatus: 'draft',
        targetStatus: 'released',
      });
      expect(fulfillmentApi.releaseWave).not.toHaveBeenCalled();

      vi.mocked(fulfillmentApi.getWave).mockResolvedValueOnce({
        id: 'wave_1',
        waveNumber: 'WAVE-4000',
        warehouseId: 1,
        orderCount: 2,
        status: 'draft',
        createdAt: '2026-07-01T00:00:00.000Z',
      });
      const released = await transitionFulfillmentWave({
        waveId: 'wave_1',
        action: 'release',
        apply: true,
      });
      expect(released.preview).toBe(false);
      expect(released.actor).toBe('admin_ops_1');
      expect(fulfillmentApi.releaseWave).toHaveBeenCalledWith('wave_1');

      vi.mocked(fulfillmentApi.getWave).mockResolvedValueOnce({
        id: 'wave_1',
        waveNumber: 'WAVE-4000',
        warehouseId: 1,
        orderCount: 2,
        status: 'released',
        createdAt: '2026-07-01T00:00:00.000Z',
      });
      await transitionFulfillmentWave({ waveId: 'wave_1', action: 'complete', apply: true });
      expect(fulfillmentApi.completeWave).toHaveBeenCalledWith('wave_1');

      vi.mocked(fulfillmentApi.getWave).mockResolvedValueOnce({
        id: 'wave_1',
        waveNumber: 'WAVE-4000',
        warehouseId: 1,
        orderCount: 2,
        status: 'completed',
        createdAt: '2026-07-01T00:00:00.000Z',
      });
      await expect(
        transitionFulfillmentWave({ waveId: 'wave_1', action: 'cancel', apply: true }),
      ).rejects.toThrow(/already completed/);
    });

    it('enforces pick task transitions (assign, start, cancel)', async () => {
      vi.mocked(fulfillmentApi.getPick).mockResolvedValueOnce({
        id: 'pick_1',
        waveId: 'wave_1',
        orderId: 'ord_1',
        sku: 'SKU-1',
        quantityRequested: 3,
        quantityPicked: 0,
        sourceLocationId: 10,
        status: 'pending',
      });
      await expect(
        transitionPickTask({ pickId: 'pick_1', action: 'assign', assignedTo: '' }),
      ).rejects.toThrow(/Assignee is required/);

      vi.mocked(fulfillmentApi.getPick).mockResolvedValueOnce({
        id: 'pick_1',
        waveId: 'wave_1',
        orderId: 'ord_1',
        sku: 'SKU-1',
        quantityRequested: 3,
        quantityPicked: 0,
        sourceLocationId: 10,
        status: 'pending',
      });
      const preview = await transitionPickTask({
        pickId: 'pick_1',
        action: 'assign',
        assignedTo: 'picker_7',
      });
      expect(preview).toMatchObject({
        preview: true,
        targetStatus: 'assigned',
        assignedTo: 'picker_7',
      });
      expect(fulfillmentApi.assignPick).not.toHaveBeenCalled();

      vi.mocked(fulfillmentApi.getPick).mockResolvedValueOnce({
        id: 'pick_1',
        waveId: 'wave_1',
        orderId: 'ord_1',
        sku: 'SKU-1',
        quantityRequested: 3,
        quantityPicked: 0,
        sourceLocationId: 10,
        status: 'pending',
      });
      const assigned = await transitionPickTask({
        pickId: 'pick_1',
        action: 'assign',
        assignedTo: 'picker_7',
        apply: true,
      });
      expect(assigned.preview).toBe(false);
      expect(assigned.actor).toBe('admin_ops_1');
      expect(fulfillmentApi.assignPick).toHaveBeenCalledWith('pick_1', 'picker_7');

      vi.mocked(fulfillmentApi.getPick).mockResolvedValueOnce({
        id: 'pick_1',
        waveId: 'wave_1',
        orderId: 'ord_1',
        sku: 'SKU-1',
        quantityRequested: 3,
        quantityPicked: 0,
        sourceLocationId: 10,
        status: 'assigned',
      });
      await transitionPickTask({ pickId: 'pick_1', action: 'start', apply: true });
      expect(fulfillmentApi.startPick).toHaveBeenCalledWith('pick_1');

      vi.mocked(fulfillmentApi.getPick).mockResolvedValueOnce({
        id: 'pick_1',
        waveId: 'wave_1',
        orderId: 'ord_1',
        sku: 'SKU-1',
        quantityRequested: 3,
        quantityPicked: 3,
        sourceLocationId: 10,
        status: 'picked',
      });
      await expect(
        transitionPickTask({ pickId: 'pick_1', action: 'cancel', apply: true }),
      ).rejects.toThrow(/cannot be cancelled/);
    });

    it('filters lots by status and rejects a blank status', async () => {
      vi.mocked(lotsApi.list).mockResolvedValueOnce([
        {
          id: 'l1',
          lotNumber: 'LOT-1',
          sku: 'SKU-1',
          quantityProduced: 10,
          quantityAvailable: 10,
          quantityReserved: 0,
          status: 'active',
          createdAt: 'x',
        },
        {
          id: 'l2',
          lotNumber: 'LOT-2',
          sku: 'SKU-2',
          quantityProduced: 5,
          quantityAvailable: 0,
          quantityReserved: 0,
          status: 'expired',
          createdAt: 'x',
        },
      ]);
      await expect(getLots('expired')).resolves.toMatchObject([{ id: 'l2' }]);

      await expect(getLots('')).rejects.toThrow(/status is required/);
    });

    it('aggregates lots + serials + receipts', async () => {
      await expect(getTraceabilityPageData()).resolves.toEqual({
        lots: [],
        serials: [],
        receipts: [],
      });
      expect(lotsApi.list).toHaveBeenCalled();
      expect(serialsApi.list).toHaveBeenCalled();
      expect(receivingApi.listReceipts).toHaveBeenCalled();
    });

    it('previews and commits warehouse, location, and cycle count lifecycle actions', async () => {
      const whPreview = await previewOrCreateWarehouse({
        code: 'WH-WEST',
        name: 'West Coast Hub',
        warehouseType: 'distribution',
      });
      expect(whPreview).toMatchObject({ preview: true, code: 'WH-WEST' });
      expect(warehouseApi.createWarehouse).not.toHaveBeenCalled();

      const whCommit = await previewOrCreateWarehouse({
        code: 'WH-WEST',
        name: 'West Coast Hub',
        warehouseType: 'distribution',
        apply: true,
      });
      expect(whCommit.preview).toBe(false);
      expect(whCommit.actor).toBe('admin_ops_1');
      expect(warehouseApi.createWarehouse).toHaveBeenCalledTimes(1);

      const locCommit = await previewOrCreateWarehouseLocation({
        warehouseId: 1,
        locationType: 'pick',
        zone: 'A',
        aisle: '1',
        apply: true,
      });
      expect(locCommit.location?.code).toBe('WH-MAIN-A-1');

      const ccPreview = await previewOrCreateCycleCount({
        warehouseId: 1,
        skus: ['SKU-1', 'SKU-2', 'SKU-1'],
      });
      expect(ccPreview.lineCount).toBe(2);
      expect(cycleCountsApi.create).not.toHaveBeenCalled();

      const ccCommit = await previewOrCreateCycleCount({
        warehouseId: 1,
        skus: ['SKU-1', 'SKU-2', 'SKU-1'],
        apply: true,
      });
      expect(ccCommit.cycleCount?.id).toBe('cc_new_1');
      expect(cycleCountsApi.create).toHaveBeenCalledWith({
        warehouseId: 1,
        locationId: undefined,
        scheduledDate: undefined,
        countedBy: 'admin_ops_1',
        lines: [{ sku: 'SKU-1' }, { sku: 'SKU-2' }],
      });

      vi.mocked(cycleCountsApi.get).mockResolvedValueOnce({
        id: 'cc_1',
        warehouseId: 1,
        status: 'draft',
        lines: [],
        createdAt: 'x',
        updatedAt: 'x',
      });
      await transitionCycleCount({ cycleCountId: 'cc_1', action: 'start', apply: true });
      expect(cycleCountsApi.start).toHaveBeenCalledWith('cc_1');

      vi.mocked(cycleCountsApi.get).mockResolvedValueOnce({
        id: 'cc_1',
        warehouseId: 1,
        status: 'in_progress',
        lines: [],
        createdAt: 'x',
        updatedAt: 'x',
      });
      await transitionCycleCount({ cycleCountId: 'cc_1', action: 'complete', apply: true });
      expect(cycleCountsApi.complete).toHaveBeenCalledWith('cc_1');

      vi.mocked(cycleCountsApi.get).mockResolvedValueOnce({
        id: 'cc_1',
        warehouseId: 1,
        status: 'completed',
        lines: [],
        createdAt: 'x',
        updatedAt: 'x',
      });
      await expect(
        transitionCycleCount({ cycleCountId: 'cc_1', action: 'cancel', apply: true }),
      ).rejects.toThrow(/already completed/);
    });

    it('previews and commits manufacturing work order and NCR actions with exact decimals', async () => {
      await expect(
        previewOrCreateWorkOrder({ productId: 'prod_200', quantityToBuildExact: '0' }),
      ).rejects.toThrow(/greater than zero/);

      const woPreview = await previewOrCreateWorkOrder({
        productId: 'prod_200',
        quantityToBuildExact: '25.5',
        priority: 'high',
      });
      expect(woPreview).toMatchObject({ preview: true, quantityToBuildExact: '25.5' });
      expect(workOrdersApi.create).not.toHaveBeenCalled();

      const woCommit = await previewOrCreateWorkOrder({
        productId: 'prod_200',
        quantityToBuildExact: '25.5',
        priority: 'high',
        apply: true,
      });
      expect(woCommit.workOrder?.workOrderNumber).toBe('WO-9100');

      vi.mocked(workOrdersApi.get).mockResolvedValueOnce({
        id: 'wo_1',
        workOrderNumber: 'WO-9000',
        productId: 'prod_200',
        status: 'in_progress',
        priority: 'normal',
        quantityToBuild: 20,
        quantityToBuildExact: '20',
        quantityCompleted: 0,
        version: 1,
        createdAt: 'x',
        updatedAt: 'x',
      });
      await transitionWorkOrder({ workOrderId: 'wo_1', action: 'complete', apply: true });
      expect(workOrdersApi.completeExact).toHaveBeenCalledWith('wo_1', '20');

      const ncrCommit = await previewOrCreateNcr({
        source: 'inspection',
        severity: 'major',
        sku: 'SKU-1000',
        quantityAffectedExact: '5',
        description: 'Dimensional variance',
        apply: true,
      });
      expect(ncrCommit.ncr?.ncrNumber).toBe('NCR-9800');

      vi.mocked(qualityApi.getNcr).mockResolvedValueOnce({
        id: 'ncr_1',
        ncrNumber: 'NCR-9700',
        source: 'inspection',
        severity: 'critical',
        sku: 'SKU-1000',
        quantityAffected: 12,
        status: 'open',
        description: 'Out of spec',
        createdAt: 'x',
      });
      await expect(
        transitionNcr({ ncrId: 'ncr_1', action: 'close', apply: true }),
      ).rejects.toThrow(/disposition is required/);

      vi.mocked(qualityApi.getNcr).mockResolvedValueOnce({
        id: 'ncr_1',
        ncrNumber: 'NCR-9700',
        source: 'inspection',
        severity: 'critical',
        sku: 'SKU-1000',
        quantityAffected: 12,
        status: 'open',
        description: 'Out of spec',
        createdAt: 'x',
      });
      await transitionNcr({
        ncrId: 'ncr_1',
        action: 'close',
        disposition: 'rework',
        apply: true,
      });
      expect(qualityApi.updateNcr).toHaveBeenCalledWith('ncr_1', {
        disposition: 'rework',
        rootCause: undefined,
      });
      expect(qualityApi.closeNcr).toHaveBeenCalledWith('ncr_1');
    });

    it('previews and commits traceability lot, serial, and receipt lifecycle actions', async () => {
      const lotCommit = await previewOrCreateLot({
        sku: 'SKU-1000',
        lotNumber: 'LOT-3100',
        quantityProducedExact: '100',
        apply: true,
      });
      expect(lotCommit.lot?.lotNumber).toBe('LOT-3100');

      vi.mocked(lotsApi.get).mockResolvedValueOnce({
        id: 'lot_1',
        lotNumber: 'LOT-3000',
        sku: 'SKU-1000',
        quantityProduced: 500,
        quantityAvailable: 500,
        quantityReserved: 0,
        status: 'active',
        createdAt: 'x',
      });
      await transitionLot({
        lotId: 'lot_1',
        action: 'quarantine',
        reason: 'Lab check',
        apply: true,
      });
      expect(lotsApi.quarantine).toHaveBeenCalledWith('lot_1', 'Lab check');

      vi.mocked(lotsApi.get).mockResolvedValueOnce({
        id: 'lot_1',
        lotNumber: 'LOT-3000',
        sku: 'SKU-1000',
        quantityProduced: 500,
        quantityAvailable: 0,
        quantityReserved: 0,
        status: 'quarantined',
        createdAt: 'x',
      });
      await transitionLot({ lotId: 'lot_1', action: 'release_quarantine', apply: true });
      expect(lotsApi.releaseQuarantine).toHaveBeenCalledWith('lot_1');

      const serialCommit = await previewOrCreateSerial({
        sku: 'SKU-1000',
        serial: 'SN-00009001',
        apply: true,
      });
      expect(serialCommit.serialNumber?.serial).toBe('SN-00009001');

      vi.mocked(serialsApi.get).mockResolvedValueOnce({
        id: 'ser_1',
        serial: 'SN-00002000',
        sku: 'SKU-1000',
        status: 'available',
        createdAt: 'x',
      });
      await quarantineSerialNumber({ serialId: 'ser_1', reason: 'Damaged seal', apply: true });
      expect(serialsApi.quarantine).toHaveBeenCalledWith('ser_1', 'Damaged seal');

      const rcptCommit = await previewOrCreateReceipt({
        receiptType: 'purchase_order',
        warehouseId: 1,
        carrier: 'UPS',
        apply: true,
      });
      expect(rcptCommit.receipt?.receiptNumber).toBe('RCV-1600');

      vi.mocked(receivingApi.getReceipt).mockResolvedValueOnce({
        id: 'rcpt_1',
        receiptNumber: 'RCV-1500',
        receiptType: 'purchase_order',
        warehouseId: 1,
        status: 'expected',
        createdAt: 'x',
      });
      await transitionReceipt({ receiptId: 'rcpt_1', action: 'start', apply: true });
      expect(receivingApi.startReceiving).toHaveBeenCalledWith('rcpt_1');
    });
  });
});
