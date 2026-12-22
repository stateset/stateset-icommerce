/**
 * StateSet Embedded Commerce API Service
 *
 * This module provides direct access to the embedded Rust commerce engine
 * instead of making REST API calls. All operations run locally with SQLite
 * or connect to PostgreSQL for production deployments.
 *
 * NOTE: This module should ONLY be imported in server components or server actions.
 * For client components, use the server actions in app/actions/commerce.ts
 */

import 'server-only';
import { addDecimal, multiplyDecimal } from '@/lib/finance/decimal';
import {
  computeStateProofLeafSha384,
  computeStateProofMerkleRootSha384,
} from '@/lib/governance-pqc';
import type {
  AuditCheckpointResult,
  AuditVerificationResult,
  AnchoredPqFinalityCheckpoint,
  EngineTelemetrySnapshot,
  GovernanceBudgetCommitment,
  GovernanceBudgetSummary,
  GovernanceOverview,
  OfflineBundleVerificationResult,
  PqFinalityTimelineSummary,
} from '@/lib/governance-types';
import { verifyPqFinalityOfflineAdmin } from '@/lib/governance-pqc';

// Commerce engine interface matching the API surface
export interface CommerceEngine {
  orders: {
    list: (params?: { status?: string; limit?: number; offset?: number }) => Promise<Order[]>;
    get: (id: string) => Promise<Order | null>;
    create: (params: CreateOrderParams) => Promise<Order>;
    updateStatus: (id: string, status: string) => Promise<Order>;
    cancel: (id: string, reason?: string) => Promise<Order>;
    getAnalytics: (params?: { startDate?: string; endDate?: string }) => Promise<OrderAnalytics>;
  };
  inventory: {
    list: (params?: { warehouseId?: string; lowStock?: boolean }) => Promise<InventoryItem[]>;
    get: (sku: string) => Promise<InventoryItem | null>;
    adjust: (sku: string, quantity: number, reason?: string) => Promise<InventoryAdjustment>;
    reserve: (sku: string, quantity: number, orderId: string) => Promise<InventoryItem>;
    release: (sku: string, quantity: number, orderId: string) => Promise<InventoryItem>;
    getLowStock: (threshold?: number) => Promise<InventoryItem[]>;
    getAnalytics: () => Promise<InventoryAnalytics>;
    forecast: (sku: string, days: number) => Promise<DemandForecast>;
  };
  returns: {
    list: (params?: { status?: string; customerId?: string }) => Promise<Return[]>;
    get: (id: string) => Promise<Return | null>;
    create: (params: CreateReturnParams) => Promise<Return>;
    approve: (id: string) => Promise<Return>;
    reject: (id: string, reason?: string) => Promise<Return>;
    receive: (id: string, items?: { productId: string; condition: string }[]) => Promise<Return>;
    processRefund: (id: string, method?: Return['refundMethod']) => Promise<Return>;
    getAnalytics: (params?: { startDate?: string; endDate?: string }) => Promise<ReturnAnalytics>;
  };
  customers: {
    list: (params?: { segment?: string; limit?: number; offset?: number }) => Promise<Customer[]>;
    get: (id: string) => Promise<Customer | null>;
    getByEmail: (email: string) => Promise<Customer | null>;
    create: (params: Partial<Customer>) => Promise<Customer>;
    update: (id: string, params: Partial<Customer>) => Promise<Customer>;
    getOrders: (customerId: string) => Promise<Order[]>;
    getHealthScore: (customerId: string) => Promise<CustomerHealthScore>;
    getSegments: () => Promise<CustomerSegment[]>;
    getAnalytics: () => Promise<CustomerAnalytics>;
  };
  products: {
    list: (params?: { status?: string; category?: string }) => Promise<Product[]>;
    get: (id: string) => Promise<Product | null>;
    create: (params: Partial<Product>) => Promise<Product>;
    update: (id: string, params: Partial<Product>) => Promise<Product>;
    delete: (id: string) => Promise<void>;
  };
  subscriptions: {
    list: (params?: { status?: string; customerId?: string }) => Promise<Subscription[]>;
    get: (id: string) => Promise<Subscription | null>;
    create: (params: Partial<Subscription>) => Promise<Subscription>;
    pause: (id: string) => Promise<Subscription>;
    resume: (id: string) => Promise<Subscription>;
    cancel: (id: string, reason?: string) => Promise<Subscription>;
    getAnalytics: () => Promise<SubscriptionAnalytics>;
  };
  generalLedger: {
    getAutoPostingConfig: () => Promise<AutoPostingConfig | null>;
    setAutoPostingConfig: (input: AutoPostingConfigInput) => Promise<AutoPostingConfig>;
    listAccounts: () => Promise<GlAccount[]>;
    getTrialBalance: (asOfDate: string) => Promise<TrialBalance>;
    listJournalEntries: () => Promise<JournalEntry[]>;
    createJournalEntry?: (input: CreateJournalEntryInput, actor?: string) => Promise<JournalEntry>;
    postJournalEntry?: (id: string, postedBy: string) => Promise<JournalEntry>;
    reverseJournalEntry?: (id: string, reversalDate: string) => Promise<JournalEntry>;
    voidJournalEntry?: (id: string) => Promise<JournalEntry>;
    /** Optional: not every engine build exposes period listing yet. */
    listPeriods?: () => Promise<GlPeriod[]>;
    closeMonth: (periodId: string, options?: CloseMonthOptions) => Promise<CloseMonthReport>;
  };
  accountsPayable: {
    listBills: () => Promise<Bill[]>;
    getAgingSummary: () => Promise<ApAgingSummary>;
  };
  accountsReceivable: {
    getAgingSummary: () => Promise<ArAgingSummary>;
    /** Optional: not every engine build exposes DSO. */
    getDso?: (days: number) => Promise<string | number>;
  };
  invoices: {
    list: () => Promise<Invoice[]>;
  };
  fixedAssets: {
    list: (filter?: FixedAssetFilter) => Promise<FixedAsset[]>;
    get?: (id: string) => Promise<FixedAsset | null>;
    create?: (input: CreateFixedAssetInput) => Promise<FixedAsset>;
    placeInService?: (id: string, date: string) => Promise<FixedAsset>;
    dispose?: (
      id: string,
      proceeds: string,
      date?: string | null,
      notes?: string | null,
    ) => Promise<FixedAsset>;
    writeOff?: (id: string, date?: string | null, notes?: string | null) => Promise<FixedAsset>;
    generateSchedule?: (id: string) => Promise<DepreciationSchedule>;
    getSchedule: (id: string) => Promise<DepreciationSchedule | null>;
    postDepreciation?: (id: string, periods: number) => Promise<FixedAsset>;
  };
  revenueRecognition: {
    listContracts: (filter?: RevenueContractFilter) => Promise<RevenueContract[]>;
    getSchedule?: (obligationId: string) => Promise<RevenueSchedule | null>;
    generateSchedule?: (obligationId: string) => Promise<RevenueSchedule>;
    recognize?: (obligationId: string, through: string) => Promise<RevenueSchedule>;
  };
  /** Optional: not every engine build exposes EDI documents yet. */
  ediDocuments?: {
    list: (filter?: EdiDocumentFilter) => Promise<EdiDocument[]>;
    get: (id: string) => Promise<EdiDocument | null>;
    create?: (input: CreateEdiDocumentInput) => Promise<EdiDocument>;
    setStatus?: (
      id: string,
      status: EdiStatus,
      errorMessage?: string | null,
    ) => Promise<EdiDocument>;
    /** Optional even on EDI-capable builds; the API layer computes a fallback. */
    summary?: () => Promise<EdiSummary>;
  };
  /** Optional: purchasing (purchase orders + suppliers). */
  purchaseOrders?: {
    list: () => Promise<PurchaseOrder[]>;
    get: (id: string) => Promise<PurchaseOrder | null>;
    listSuppliers: () => Promise<Supplier[]>;
    createSupplier?: (input: CreateSupplierInput) => Promise<Supplier>;
    create?: (input: CreatePurchaseOrderInput) => Promise<PurchaseOrder>;
    submit?: (id: string) => Promise<PurchaseOrder>;
    approve?: (id: string, approvedBy: string) => Promise<PurchaseOrder>;
    send?: (id: string) => Promise<PurchaseOrder>;
    cancel?: (id: string) => Promise<PurchaseOrder>;
  };
  /** Optional: warehouses + storage locations. */
  warehouse?: {
    listWarehouses: () => Promise<WarehouseRecord[]>;
    listLocations: (warehouseId?: number) => Promise<WarehouseLocation[]>;
    createWarehouse?: (input: CreateWarehouseInput) => Promise<WarehouseRecord>;
    createLocation?: (input: CreateLocationInput) => Promise<WarehouseLocation>;
  };
  /** Optional: cycle counts. */
  cycleCounts?: {
    list: (filter?: CycleCountFilter) => Promise<CycleCount[]>;
    get?: (id: string) => Promise<CycleCount | null>;
    create?: (input: CreateCycleCountInput) => Promise<CycleCount>;
    start?: (id: string) => Promise<CycleCount>;
    recordCounts?: (id: string, counts: RecordCycleCountLineInput[]) => Promise<CycleCount>;
    complete?: (id: string) => Promise<CycleCount>;
    cancel?: (id: string) => Promise<CycleCount>;
  };
  /** Optional: manufacturing work orders. */
  workOrders?: {
    list: () => Promise<WorkOrder[]>;
    get: (id: string) => Promise<WorkOrder | null>;
    create?: (input: CreateWorkOrderInput) => Promise<WorkOrder>;
    start?: (id: string) => Promise<WorkOrder>;
    completeExact?: (id: string, quantityCompleted: string) => Promise<WorkOrder>;
    cancel?: (id: string) => Promise<WorkOrder>;
  };
  /** Optional: quality inspections + non-conformance reports. */
  quality?: {
    listInspections: () => Promise<QualityInspection[]>;
    getInspection?: (id: string) => Promise<QualityInspection | null>;
    createInspection?: (input: CreateInspectionInput) => Promise<QualityInspection>;
    startInspection?: (id: string) => Promise<QualityInspection>;
    completeInspection?: (id: string) => Promise<QualityInspection>;
    listNcrs: () => Promise<NonConformanceReport[]>;
    getNcr?: (id: string) => Promise<NonConformanceReport | null>;
    createNcr?: (input: CreateNcrInput) => Promise<NonConformanceReport>;
    updateNcr?: (id: string, input: UpdateNcrInput) => Promise<NonConformanceReport>;
    closeNcr?: (id: string) => Promise<NonConformanceReport>;
  };
  /** Optional: fulfillment waves + pick tasks. */
  fulfillment?: {
    listWaves: () => Promise<Wave[]>;
    listPicks: () => Promise<PickTask[]>;
    createWave?: (input: CreateWaveInput) => Promise<Wave>;
    getWave?: (id: string) => Promise<Wave | null>;
    releaseWave?: (id: string) => Promise<Wave>;
    completeWave?: (id: string) => Promise<Wave>;
    cancelWave?: (id: string) => Promise<Wave>;
    getPick?: (id: string) => Promise<PickTask | null>;
    assignPick?: (id: string, assignedTo: string) => Promise<PickTask>;
    startPick?: (id: string) => Promise<PickTask>;
    cancelPick?: (id: string) => Promise<PickTask>;
  };
  /** Optional: lot genealogy. */
  lots?: {
    list: () => Promise<Lot[]>;
    get?: (id: string) => Promise<Lot | null>;
    create?: (input: CreateLotInput) => Promise<Lot>;
    quarantine?: (id: string, reason: string) => Promise<Lot>;
    releaseQuarantine?: (id: string) => Promise<Lot>;
  };
  /** Optional: serial numbers. */
  serials?: {
    list: () => Promise<SerialNumber[]>;
    get?: (id: string) => Promise<SerialNumber | null>;
    create?: (input: CreateSerialInput) => Promise<SerialNumber>;
    quarantine?: (id: string, reason: string) => Promise<SerialNumber>;
  };
  /** Optional: inbound receipts. */
  receiving?: {
    listReceipts: () => Promise<Receipt[]>;
    getReceipt?: (id: string) => Promise<Receipt | null>;
    createReceipt?: (input: CreateReceiptInput) => Promise<Receipt>;
    startReceiving?: (id: string) => Promise<Receipt>;
    completeReceiving?: (id: string) => Promise<Receipt>;
    cancelReceipt?: (id: string) => Promise<Receipt>;
  };
  analytics: {
    getDashboardMetrics: () => Promise<DashboardMetrics>;
    getHourlyActivity: (date?: string) => Promise<HourlyActivity[]>;
    getSystemHealth: () => Promise<SystemHealth>;
    getRevenueByPeriod: (params: {
      startDate: string;
      endDate: string;
      groupBy: 'day' | 'week' | 'month';
    }) => Promise<{ period: string; revenue: number; orders: number }[]>;
    getTopProducts: (
      limit?: number,
    ) => Promise<{ productId: string; name: string; revenue: number; units: number }[]>;
    getConversionFunnel: () => Promise<{ stage: string; count: number; rate: number }[]>;
  };
  initialize?: () => Promise<void>;
}

// Dynamic import to prevent bundling issues
let StateSetCommerce: (new (databasePath: string) => CommerceEngine) | null = null;

const DAY_MS = 24 * 60 * 60 * 1000;
const HOUR_MS = 60 * 60 * 1000;
const DEFAULT_DATABASE_PATH = process.env.DATABASE_PATH || './data/admin.db';
const MOCK_FLAG = 'STATESET_ADMIN_ALLOW_MOCK_DATA';
const MOCK_NOW = Date.parse('2026-03-01T12:00:00.000Z');

type MockCommerceData = {
  orders: Order[];
  orderAnalytics: OrderAnalytics;
  inventory: InventoryItem[];
  inventoryAnalytics: InventoryAnalytics;
  returns: Return[];
  returnAnalytics: ReturnAnalytics;
  customers: Customer[];
  customerAnalytics: CustomerAnalytics;
  products: Product[];
  subscriptions: Subscription[];
  subscriptionAnalytics: SubscriptionAnalytics;
  dashboardMetrics: DashboardMetrics;
  hourlyActivity: HourlyActivity[];
};

let commerceInstance: CommerceEngine | null = null;
let mockDataCache: MockCommerceData | null = null;
let mockSequence = 0;

function roundCurrency(value: number): number {
  return Number(value.toFixed(2));
}

function deterministicUnit(seed: number): number {
  const x = Math.sin(seed * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}

function deterministicInt(seed: number, min: number, max: number): number {
  return Math.floor(min + deterministicUnit(seed) * (max - min + 1));
}

function deterministicNumber(seed: number, min: number, max: number): number {
  return min + deterministicUnit(seed) * (max - min);
}

function deterministicChoice<T>(seed: number, values: T[]): T {
  return values[deterministicInt(seed, 0, values.length - 1)];
}

function formatMockDate(daysOffset: number = 0, hoursOffset: number = 0): string {
  return new Date(MOCK_NOW + daysOffset * DAY_MS + hoursOffset * HOUR_MS).toISOString();
}

function toDateKey(iso: string): string {
  return iso.slice(0, 10);
}

function isTruthyFlag(value: string | undefined): boolean {
  return typeof value === 'string' && /^(1|true|yes|on)$/i.test(value.trim());
}

function isProductionRuntime(): boolean {
  return process.env.NODE_ENV === 'production';
}

function shouldAllowMockEngine(): boolean {
  const explicit = process.env[MOCK_FLAG];
  if (explicit === undefined) {
    return process.env.NODE_ENV === 'test';
  }
  return isTruthyFlag(explicit) && !isProductionRuntime();
}

function mockEngineError(reason: unknown): Error {
  const detail = reason instanceof Error ? reason.message : 'unknown error';
  const requestedMockMode = isTruthyFlag(process.env[MOCK_FLAG]);
  const guidance =
    requestedMockMode && isProductionRuntime()
      ? `${MOCK_FLAG}=true is rejected in production.`
      : `Set ${MOCK_FLAG}=true only for explicit demo mode.`;
  return new Error(`Unable to load @stateset/embedded (${detail}). ${guidance}`);
}

async function loadCommerceModule() {
  if (StateSetCommerce) {
    return StateSetCommerce;
  }

  try {
    const mod = await import('@stateset/embedded');
    const moduleExports = mod as Record<string, unknown>;
    const candidate = (moduleExports.Commerce || moduleExports.default || moduleExports) as unknown;
    if (typeof candidate !== 'function') {
      throw new Error('Embedded module did not export a constructor');
    }
    StateSetCommerce = candidate as new (databasePath: string) => CommerceEngine;
    return StateSetCommerce;
  } catch (error) {
    if (!shouldAllowMockEngine()) {
      throw mockEngineError(error);
    }

    console.warn(`[embedded] Falling back to deterministic mock data because ${MOCK_FLAG}=true.`);
    return null;
  }
}

/**
 * Initialize or get the embedded commerce engine instance.
 * Mock data is only allowed when explicitly enabled for demo or test mode.
 */
export async function getCommerceEngine(): Promise<CommerceEngine> {
  if (!commerceInstance) {
    const CommerceModule = await loadCommerceModule();
    if (CommerceModule) {
      commerceInstance = new CommerceModule(DEFAULT_DATABASE_PATH);
      await commerceInstance.initialize?.();
    } else {
      commerceInstance = createMockCommerceEngine();
    }
  }
  return commerceInstance;
}

function nextMockId(prefix: string): string {
  mockSequence += 1;
  return `${prefix}_${10_000 + mockSequence}`;
}

function buildMockCommerceData(): MockCommerceData {
  const categories = ['Electronics', 'Home', 'Office', 'Outdoor', 'Apparel'];
  const plans = [
    { plan: 'Basic', planId: 'basic', amount: 29, frequency: 'monthly' as const },
    { plan: 'Pro', planId: 'pro', amount: 79, frequency: 'monthly' as const },
    { plan: 'Enterprise', planId: 'enterprise', amount: 249, frequency: 'quarterly' as const },
  ];
  const statusPool: Order['status'][] = [
    'delivered',
    'delivered',
    'shipped',
    'processing',
    'confirmed',
    'pending',
    'cancelled',
  ];
  const returnStatuses: Return['status'][] = [
    'requested',
    'approved',
    'received',
    'inspected',
    'refunded',
    'rejected',
  ];
  const returnReasons: Return['reasonCategory'][] = [
    'defective',
    'wrong_item',
    'not_as_described',
    'changed_mind',
    'other',
  ];
  const subscriptionStatuses: Subscription['status'][] = [
    'active',
    'active',
    'active',
    'paused',
    'cancelled',
  ];

  const products = Array.from({ length: 50 }, (_, index) => {
    const price = roundCurrency(24.99 + deterministicNumber(index + 1, 0, 185));
    const createdAt = formatMockDate(-90 + index, index % 12);
    return {
      id: `prod_${index}`,
      sku: `SKU-${1000 + index}`,
      name: `${categories[index % categories.length]} Product ${index + 1}`,
      description: `Deterministic demo record for product ${index + 1}`,
      price,
      currency: 'USD',
      category: categories[index % categories.length],
      tags: [categories[index % categories.length].toLowerCase()],
      status: index % 13 === 0 ? 'draft' : index % 17 === 0 ? 'archived' : ('active' as const),
      images: [],
      variants: [],
      createdAt,
      updatedAt: createdAt,
    } satisfies Product;
  });

  const customers = Array.from({ length: 100 }, (_, index) => {
    const totalOrders = deterministicInt(index + 101, 1, 18);
    const averageOrderValue = roundCurrency(deterministicNumber(index + 201, 55, 165));
    const totalSpent = roundCurrency(totalOrders * averageOrderValue);
    const createdAt = formatMockDate(-360 + index * 3, index % 18);
    return {
      id: `cus_${100 + index}`,
      email: `customer${index}@example.com`,
      firstName: `First${index}`,
      lastName: `Last${index}`,
      addresses: [],
      tags: index % 6 === 0 ? ['vip'] : [],
      totalOrders,
      totalSpent,
      averageOrderValue,
      lastOrderDate: formatMockDate(-(index % 45), index % 12),
      createdAt,
      updatedAt: formatMockDate(-(index % 21), index % 9),
    } satisfies Customer;
  });

  const orders = Array.from({ length: 50 }, (_, index) => {
    const customer = customers[index % customers.length];
    const product = products[index % products.length];
    const quantity = deterministicInt(index + 301, 1, 3);
    const subtotal = roundCurrency(quantity * product.price);
    const fulfillment = roundCurrency(deterministicNumber(index + 401, 8, 42));
    const createdAt = formatMockDate(-(29 - (index % 30)), (index * 3) % 24);
    return {
      id: `ord_${1000 + index}`,
      customerId: customer.id,
      status: deterministicChoice(index + 501, statusPool),
      items: [
        {
          productId: product.id,
          sku: product.sku,
          name: product.name,
          quantity,
          unitPrice: product.price,
          totalPrice: subtotal,
        },
      ],
      totalAmount: roundCurrency(subtotal + fulfillment),
      currency: 'USD',
      createdAt,
      updatedAt: createdAt,
    } satisfies Order;
  });

  const productById = new Map(products.map((product) => [product.id, product]));

  const inventory = Array.from({ length: 100 }, (_, index) => {
    const product = products[index % products.length];
    const quantity = deterministicInt(index + 601, 40, 480);
    const reservedQuantity = deterministicInt(
      index + 701,
      0,
      Math.min(40, Math.floor(quantity / 3)),
    );
    const availableQuantity = Math.max(quantity - reservedQuantity, 0);
    return {
      id: `inv_${index}`,
      sku: product.sku,
      productId: product.id,
      productName: product.name,
      quantity,
      reservedQuantity,
      availableQuantity,
      reorderPoint: 20 + (index % 5) * 5,
      reorderQuantity: 80 + (index % 4) * 20,
      warehouseId: `wh_${1 + (index % 3)}`,
      location: `A-${1 + (index % 8)}`,
      lastRestocked: formatMockDate(-(index % 21) - 2, index % 10),
      updatedAt: formatMockDate(-(index % 14), index % 8),
    } satisfies InventoryItem;
  });

  const returns = Array.from({ length: 25 }, (_, index) => {
    const order = orders[(index * 2) % orders.length];
    const amount = roundCurrency(
      order.totalAmount * (0.35 + deterministicNumber(index + 801, 0, 0.45)),
    );
    const createdAt = formatMockDate(-(13 - (index % 14)), index % 12);
    return {
      id: `ret_${1000 + index}`,
      orderId: order.id,
      customerId: order.customerId,
      status: deterministicChoice(index + 901, returnStatuses),
      items: order.items.map((item) => ({
        productId: item.productId,
        sku: item.sku,
        name: item.name,
        quantity: 1,
      })),
      reason: 'Customer requested return',
      reasonCategory: deterministicChoice(index + 1001, returnReasons),
      refundAmount: amount,
      createdAt,
      updatedAt: createdAt,
    } satisfies Return;
  });

  const subscriptions: Subscription[] = Array.from({ length: 30 }, (_, index) => {
    const customer = customers[index % customers.length];
    const plan = plans[index % plans.length];
    const quantity = deterministicInt(index + 1101, 1, 4);
    const createdAt = formatMockDate(-120 + index * 2, index % 10);
    return {
      id: `sub_${1000 + index}`,
      customerId: customer.id,
      status: deterministicChoice(index + 1201, subscriptionStatuses),
      plan: plan.plan,
      planId: plan.planId,
      frequency: plan.frequency,
      nextBillingDate: formatMockDate(1 + (index % 28), index % 10),
      currentPeriodEnd: formatMockDate(7 + (index % 28), index % 10),
      items: [{ productId: products[index % products.length].id, quantity }],
      quantity,
      totalAmount: roundCurrency(plan.amount * quantity),
      createdAt,
      updatedAt: formatMockDate(-(index % 10), index % 6),
    } satisfies Subscription;
  });

  const ordersByStatus = orders.reduce<Record<string, number>>((acc, order) => {
    acc[order.status] = (acc[order.status] || 0) + 1;
    return acc;
  }, {});

  const ordersByDay = Array.from({ length: 30 }, (_, index) => {
    const day = toDateKey(formatMockDate(-(29 - index)));
    const dailyOrders = orders.filter((order) => toDateKey(order.createdAt) === day);
    return {
      date: day,
      count: dailyOrders.length,
      revenue: roundCurrency(dailyOrders.reduce((sum, order) => sum + order.totalAmount, 0)),
    };
  });

  const totalRevenue = roundCurrency(orders.reduce((sum, order) => sum + order.totalAmount, 0));
  const totalUnits = inventory.reduce((sum, item) => sum + item.quantity, 0);
  const inventoryValue = roundCurrency(
    inventory.reduce((sum, item) => {
      const product = productById.get(item.productId);
      return sum + item.quantity * (product?.price || 0);
    }, 0),
  );
  const lowStockItems = inventory.filter((item) => item.availableQuantity <= item.reorderPoint);
  const outOfStockItems = inventory.filter((item) => item.availableQuantity === 0);
  const customersBySegment = customers.reduce<Record<string, number>>((acc, customer) => {
    const segment =
      customer.totalSpent > 1200
        ? 'champion'
        : customer.totalOrders > 10
          ? 'loyal'
          : customer.totalOrders > 6
            ? 'potential'
            : customer.totalOrders > 3
              ? 'at_risk'
              : customer.totalOrders > 1
                ? 'hibernating'
                : 'lost';
    acc[segment] = (acc[segment] || 0) + 1;
    return acc;
  }, {});
  const subscriptionMrr = roundCurrency(
    subscriptions
      .filter((subscription) => subscription.status === 'active')
      .reduce((sum, subscription) => {
        const monthlyFactor =
          subscription.frequency === 'quarterly'
            ? 1 / 3
            : subscription.frequency === 'annually'
              ? 1 / 12
              : subscription.frequency === 'biweekly'
                ? 2
                : subscription.frequency === 'weekly'
                  ? 4
                  : 1;
        return sum + subscription.totalAmount * monthlyFactor;
      }, 0),
  );

  const dashboardMetrics = (() => {
    const today = toDateKey(formatMockDate(0));
    const yesterday = toDateKey(formatMockDate(-1));
    const todayOrders = orders.filter((order) => toDateKey(order.createdAt) === today);
    const yesterdayOrders = orders.filter((order) => toDateKey(order.createdAt) === yesterday);
    const gmvToday = roundCurrency(todayOrders.reduce((sum, order) => sum + order.totalAmount, 0));
    const gmvYesterday = roundCurrency(
      yesterdayOrders.reduce((sum, order) => sum + order.totalAmount, 0),
    );
    const averageOrderValue = orders.length ? roundCurrency(totalRevenue / orders.length) : 0;
    const gmvChange =
      gmvYesterday > 0 ? Number(((gmvToday - gmvYesterday) / gmvYesterday).toFixed(3)) : 0;
    const ordersChange =
      yesterdayOrders.length > 0
        ? Number(
            ((todayOrders.length - yesterdayOrders.length) / yesterdayOrders.length).toFixed(3),
          )
        : 0;

    return {
      gmvToday,
      gmvChange,
      ordersToday: todayOrders.length,
      ordersChange,
      averageOrderValue,
      aovChange: Number((averageOrderValue / 140).toFixed(3)),
      conversionRate: Number(Math.min(0.12, orders.length / 1200).toFixed(3)),
      conversionChange: 0.018,
      activeCustomers: customers.filter((customer) => customer.totalOrders > 2).length,
      newCustomers: customers.filter((customer) => customer.createdAt >= formatMockDate(-30))
        .length,
      returnRate: Number((returns.length / Math.max(orders.length, 1)).toFixed(3)),
      inventoryHealth: Number(
        (1 - lowStockItems.length / Math.max(inventory.length, 1)).toFixed(3),
      ),
    } satisfies DashboardMetrics;
  })();

  const hourlyActivity = Array.from({ length: 24 }, (_, hour) => {
    const ordersCount = deterministicInt(hour + 1301, 4, 18);
    const averageRevenue = deterministicNumber(hour + 1401, 550, 1950);
    return {
      hour: `${hour}:00`,
      orders: ordersCount,
      revenue: roundCurrency(ordersCount * averageRevenue * 0.18),
    } satisfies HourlyActivity;
  });

  return {
    orders,
    orderAnalytics: {
      totalOrders: orders.length,
      totalRevenue,
      averageOrderValue: orders.length ? roundCurrency(totalRevenue / orders.length) : 0,
      ordersByStatus,
      ordersByDay,
    },
    inventory,
    inventoryAnalytics: {
      totalSKUs: inventory.length,
      totalUnits,
      totalValue: inventoryValue,
      lowStockItems: lowStockItems.length,
      outOfStockItems: outOfStockItems.length,
      turnoverRate: Number((orders.length / Math.max(inventory.length, 1) + 3.2).toFixed(1)),
      topMovingItems: products.slice(0, 5).map((product, index) => ({
        sku: product.sku,
        name: product.name,
        velocity: deterministicInt(index + 1501, 24, 48),
      })),
      slowMovingItems: products.slice(-3).map((product, index) => ({
        sku: product.sku,
        name: product.name,
        daysSinceLastSale: 24 + index * 7,
      })),
    },
    returns,
    returnAnalytics: {
      totalReturns: returns.length,
      returnRate: Number((returns.length / Math.max(orders.length, 1)).toFixed(3)),
      refundTotal: roundCurrency(returns.reduce((sum, item) => sum + (item.refundAmount || 0), 0)),
      returnsByReason: returns.reduce<Record<string, number>>((acc, item) => {
        acc[item.reasonCategory] = (acc[item.reasonCategory] || 0) + 1;
        return acc;
      }, {}),
      returnsByStatus: returns.reduce<Record<string, number>>((acc, item) => {
        acc[item.status] = (acc[item.status] || 0) + 1;
        return acc;
      }, {}),
      averageProcessingTime: 48,
      topReturnedProducts: returns.slice(0, 3).map((item, index) => ({
        productId: item.items[0]?.productId || `prod_${index}`,
        name: item.items[0]?.name || `Product ${index + 1}`,
        count: 2 + index,
        rate: Number((0.02 + index * 0.01).toFixed(2)),
      })),
    },
    customers,
    customerAnalytics: {
      totalCustomers: customers.length,
      newCustomersThisMonth: customers.filter(
        (customer) => customer.createdAt >= formatMockDate(-30),
      ).length,
      activeCustomers: customers.filter((customer) => customer.totalOrders > 2).length,
      averageLifetimeValue: roundCurrency(
        customers.reduce((sum, customer) => sum + customer.totalSpent, 0) /
          Math.max(customers.length, 1),
      ),
      averageOrdersPerCustomer: Number(
        (
          customers.reduce((sum, customer) => sum + customer.totalOrders, 0) /
          Math.max(customers.length, 1)
        ).toFixed(1),
      ),
      customersBySegment,
      acquisitionTrend: Array.from({ length: 6 }, (_, index) => ({
        date: toDateKey(formatMockDate(-(150 - index * 30))),
        count: 8 + index * 3,
      })),
      retentionRate: 0.72,
      churnRate: 0.028,
    },
    products,
    subscriptions,
    subscriptionAnalytics: {
      totalSubscriptions: subscriptions.length,
      activeSubscriptions: subscriptions.filter((subscription) => subscription.status === 'active')
        .length,
      mrr: subscriptionMrr,
      mrrGrowth: 0.08,
      arr: roundCurrency(subscriptionMrr * 12),
      churnRate: Number(
        (
          subscriptions.filter((subscription) => subscription.status === 'cancelled').length /
          Math.max(subscriptions.length, 1)
        ).toFixed(3),
      ),
      arpu: roundCurrency(
        subscriptionMrr /
          Math.max(
            subscriptions.filter((subscription) => subscription.status === 'active').length,
            1,
          ),
      ),
      averageLifetime: 18,
      subscriptionsByPlan: subscriptions.reduce<Record<string, number>>((acc, subscription) => {
        acc[subscription.plan] = (acc[subscription.plan] || 0) + 1;
        return acc;
      }, {}),
      subscriptionsByFrequency: subscriptions.reduce<Record<string, number>>(
        (acc, subscription) => {
          acc[subscription.frequency] = (acc[subscription.frequency] || 0) + 1;
          return acc;
        },
        {},
      ),
    },
    dashboardMetrics,
    hourlyActivity,
  };
}

function getMockData(): MockCommerceData {
  if (!mockDataCache) {
    mockDataCache = buildMockCommerceData();
  }
  return mockDataCache;
}

function groupRevenueByPeriod(
  orders: Order[],
  params: { startDate: string; endDate: string; groupBy: 'day' | 'week' | 'month' },
): { period: string; revenue: number; orders: number }[] {
  const start = Date.parse(params.startDate);
  const end = Date.parse(params.endDate);
  const buckets = new Map<string, { revenue: number; orders: number }>();

  for (const order of orders) {
    const created = Date.parse(order.createdAt);
    if (Number.isNaN(created) || created < start || created > end) {
      continue;
    }

    const date = new Date(created);
    const period =
      params.groupBy === 'month'
        ? `${date.getUTCFullYear()}-${String(date.getUTCMonth() + 1).padStart(2, '0')}`
        : params.groupBy === 'week'
          ? (() => {
              const startOfWeek = new Date(
                Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate()),
              );
              startOfWeek.setUTCDate(
                startOfWeek.getUTCDate() - ((startOfWeek.getUTCDay() + 6) % 7),
              );
              return toDateKey(startOfWeek.toISOString());
            })()
          : toDateKey(order.createdAt);

    const current = buckets.get(period) || { revenue: 0, orders: 0 };
    current.revenue += order.totalAmount;
    current.orders += 1;
    buckets.set(period, current);
  }

  return Array.from(buckets.entries())
    .sort(([left], [right]) => left.localeCompare(right))
    .map(([period, current]) => ({
      period,
      revenue: roundCurrency(current.revenue),
      orders: current.orders,
    }));
}

function getMockOrder(id: string): Order | null {
  return getMockData().orders.find((order) => order.id === id) || null;
}

function getMockInventoryItem(sku: string): InventoryItem | null {
  return getMockData().inventory.find((item) => item.sku === sku) || null;
}

function getMockReturn(id: string): Return | null {
  return getMockData().returns.find((entry) => entry.id === id) || null;
}

function getMockSubscription(id: string): Subscription | null {
  return getMockData().subscriptions.find((subscription) => subscription.id === id) || null;
}

function getMockCustomer(id: string): Customer | null {
  return getMockData().customers.find((customer) => customer.id === id) || null;
}

function buildMockOrderFromParams(params: CreateOrderParams): Order {
  const productsById = new Map(getMockData().products.map((product) => [product.id, product]));
  const items = params.items.map((item, index) => {
    const product = productsById.get(item.productId);
    const unitPrice = product?.price || roundCurrency(29 + index * 7);
    return {
      productId: item.productId,
      sku: product?.sku || `SKU-${item.productId}`,
      name: product?.name || `Product ${item.productId}`,
      quantity: item.quantity,
      unitPrice,
      totalPrice: roundCurrency(unitPrice * item.quantity),
    };
  });
  const totalAmount = roundCurrency(items.reduce((sum, item) => sum + item.totalPrice, 0));
  const createdAt = new Date().toISOString();

  return {
    id: nextMockId('ord'),
    customerId: params.customerId,
    status: 'pending',
    items,
    totalAmount,
    currency: 'USD',
    shippingAddress: params.shippingAddress,
    billingAddress: params.billingAddress,
    createdAt,
    updatedAt: createdAt,
  };
}

function buildMockReturnFromParams(params: CreateReturnParams): Return {
  const productsById = new Map(getMockData().products.map((product) => [product.id, product]));
  const createdAt = new Date().toISOString();
  return {
    id: nextMockId('ret'),
    orderId: params.orderId,
    customerId: getMockOrder(params.orderId)?.customerId || 'cus_100',
    status: 'requested',
    items: params.items.map((item) => {
      const product = productsById.get(item.productId);
      return {
        productId: item.productId,
        sku: product?.sku || `SKU-${item.productId}`,
        name: product?.name || `Product ${item.productId}`,
        quantity: item.quantity,
        returnReason: item.reason,
      };
    }),
    reason: params.reason,
    reasonCategory: params.reasonCategory,
    refundAmount: roundCurrency(
      params.items.reduce((sum, item) => {
        const product = productsById.get(item.productId);
        return sum + (product?.price || 25) * item.quantity;
      }, 0),
    ),
    createdAt,
    updatedAt: createdAt,
  };
}

function buildMockCustomer(params: Partial<Customer>, id: string): Customer {
  const createdAt = new Date().toISOString();
  return {
    id,
    email: params.email || '',
    firstName: params.firstName,
    lastName: params.lastName,
    phone: params.phone,
    defaultAddress: params.defaultAddress,
    addresses: params.addresses || [],
    tags: params.tags || [],
    totalOrders: params.totalOrders || 0,
    totalSpent: params.totalSpent || 0,
    averageOrderValue: params.averageOrderValue || 0,
    lastOrderDate: params.lastOrderDate,
    createdAt,
    updatedAt: createdAt,
  };
}

function buildMockProduct(
  params: Partial<Product>,
  id: string,
  status: Product['status'],
): Product {
  const createdAt = new Date().toISOString();
  return {
    id,
    sku: params.sku || `SKU-${id}`,
    name: params.name || `Product ${id}`,
    description: params.description,
    price: params.price || 0,
    compareAtPrice: params.compareAtPrice,
    costPrice: params.costPrice,
    currency: params.currency || 'USD',
    category: params.category,
    tags: params.tags || [],
    status,
    images: params.images || [],
    variants: params.variants || [],
    createdAt,
    updatedAt: createdAt,
  };
}

function buildMockSubscription(params: Partial<Subscription>, id: string): Subscription {
  const createdAt = new Date().toISOString();
  return {
    id,
    customerId: params.customerId || 'cus_100',
    status: params.status || 'active',
    plan: params.plan || 'Basic',
    planId: params.planId || 'basic',
    frequency: params.frequency || 'monthly',
    nextBillingDate: params.nextBillingDate || createdAt,
    currentPeriodEnd: params.currentPeriodEnd || createdAt,
    items: params.items || [],
    quantity: params.quantity || 1,
    totalAmount: params.totalAmount || 29,
    createdAt,
    updatedAt: createdAt,
  };
}

/**
 * Mock commerce engine for explicit demo and test mode.
 */
function createMockCommerceEngine(): CommerceEngine {
  return {
    orders: {
      list: async (params) => {
        let orders = getMockData().orders;
        if (params?.status) {
          orders = orders.filter((order) => order.status === params.status);
        }
        const offset = params?.offset || 0;
        const end = params?.limit ? offset + params.limit : undefined;
        return orders.slice(offset, end);
      },
      get: async (id: string) => getMockOrder(id),
      create: async (params: CreateOrderParams) => buildMockOrderFromParams(params),
      updateStatus: async (id: string, status: string) => {
        const current =
          getMockOrder(id) || buildMockOrderFromParams({ customerId: 'cus_100', items: [] });
        return {
          ...current,
          id,
          status: status as Order['status'],
          updatedAt: new Date().toISOString(),
        };
      },
      cancel: async (id: string) => {
        const current =
          getMockOrder(id) || buildMockOrderFromParams({ customerId: 'cus_100', items: [] });
        return { ...current, id, status: 'cancelled', updatedAt: new Date().toISOString() };
      },
      getAnalytics: async () => getMockData().orderAnalytics,
    },
    inventory: {
      list: async (params) => {
        let items = getMockData().inventory;
        if (params?.warehouseId) {
          items = items.filter((item) => item.warehouseId === params.warehouseId);
        }
        if (params?.lowStock) {
          items = items.filter((item) => item.availableQuantity <= item.reorderPoint);
        }
        return items;
      },
      get: async (sku: string) => getMockInventoryItem(sku),
      adjust: async (sku: string, quantity: number, reason?: string) => {
        const current =
          getMockInventoryItem(sku) ||
          ({
            id: nextMockId('inv'),
            sku,
            productId: `prod_${sku}`,
            productName: `Product ${sku}`,
            quantity: 0,
            reservedQuantity: 0,
            availableQuantity: 0,
            reorderPoint: 20,
            reorderQuantity: 100,
            updatedAt: new Date().toISOString(),
          } satisfies InventoryItem);
        const newQuantity = Math.max(current.quantity + quantity, 0);
        return {
          id: nextMockId('adj'),
          sku,
          adjustmentType: quantity >= 0 ? 'add' : 'remove',
          quantity,
          previousQuantity: current.quantity,
          newQuantity,
          reason,
          createdAt: new Date().toISOString(),
        };
      },
      reserve: async (sku: string, quantity: number) => {
        const current = getMockInventoryItem(sku);
        if (!current) {
          throw new Error(`Unknown SKU ${sku}`);
        }
        return {
          ...current,
          reservedQuantity: current.reservedQuantity + quantity,
          availableQuantity: Math.max(current.availableQuantity - quantity, 0),
          updatedAt: new Date().toISOString(),
        };
      },
      release: async (sku: string, quantity: number) => {
        const current = getMockInventoryItem(sku);
        if (!current) {
          throw new Error(`Unknown SKU ${sku}`);
        }
        return {
          ...current,
          reservedQuantity: Math.max(current.reservedQuantity - quantity, 0),
          availableQuantity: current.availableQuantity + quantity,
          updatedAt: new Date().toISOString(),
        };
      },
      getLowStock: async (threshold?: number) => {
        const limit = threshold ?? 20;
        return getMockData().inventory.filter((item) => item.availableQuantity <= limit);
      },
      getAnalytics: async () => getMockData().inventoryAnalytics,
      forecast: async (sku: string, days: number) => {
        const current = getMockInventoryItem(sku);
        const currentStock = current?.availableQuantity || 100;
        const forecastedDemand = Array.from({ length: Math.max(days, 1) }, (_, index) =>
          deterministicInt(index + currentStock, 8, 22),
        );
        return {
          sku,
          currentStock,
          forecastedDemand,
          recommendedReorder: Math.max(
            20,
            Math.round(forecastedDemand.reduce((sum, value) => sum + value, 0) * 0.4),
          ),
          confidence: 0.87,
        };
      },
    },
    returns: {
      list: async (params) => {
        let returns = getMockData().returns;
        if (params?.status) {
          returns = returns.filter((entry) => entry.status === params.status);
        }
        if (params?.customerId) {
          returns = returns.filter((entry) => entry.customerId === params.customerId);
        }
        return returns;
      },
      get: async (id: string) => getMockReturn(id),
      create: async (params: CreateReturnParams) => buildMockReturnFromParams(params),
      approve: async (id: string) => {
        const current =
          getMockReturn(id) ||
          buildMockReturnFromParams({
            orderId: 'ord_1000',
            items: [],
            reason: 'Manual review',
            reasonCategory: 'other',
          });
        return { ...current, id, status: 'approved', updatedAt: new Date().toISOString() };
      },
      reject: async (id: string, reason?: string) => {
        const current =
          getMockReturn(id) ||
          buildMockReturnFromParams({
            orderId: 'ord_1000',
            items: [],
            reason: reason || 'Rejected',
            reasonCategory: 'other',
          });
        return {
          ...current,
          id,
          status: 'rejected',
          notes: reason,
          updatedAt: new Date().toISOString(),
        };
      },
      receive: async (id: string) => {
        const current =
          getMockReturn(id) ||
          buildMockReturnFromParams({
            orderId: 'ord_1000',
            items: [],
            reason: 'Received',
            reasonCategory: 'other',
          });
        return { ...current, id, status: 'received', updatedAt: new Date().toISOString() };
      },
      processRefund: async (id: string, method?: Return['refundMethod']) => {
        const current =
          getMockReturn(id) ||
          buildMockReturnFromParams({
            orderId: 'ord_1000',
            items: [],
            reason: 'Refunded',
            reasonCategory: 'other',
          });
        return {
          ...current,
          id,
          status: 'refunded',
          refundMethod: method || 'original',
          updatedAt: new Date().toISOString(),
        };
      },
      getAnalytics: async () => getMockData().returnAnalytics,
    },
    customers: {
      list: async (params) => {
        let customers = getMockData().customers;
        if (params?.segment) {
          customers = customers.filter((customer) => customer.tags.includes(params.segment || ''));
        }
        const offset = params?.offset || 0;
        const end = params?.limit ? offset + params.limit : undefined;
        return customers.slice(offset, end);
      },
      get: async (id: string) => getMockCustomer(id),
      getByEmail: async (email: string) =>
        getMockData().customers.find((customer) => customer.email === email) || null,
      create: async (params: Partial<Customer>) => buildMockCustomer(params, nextMockId('cus')),
      update: async (id: string, params: Partial<Customer>) => ({
        ...(getMockCustomer(id) || buildMockCustomer({}, id)),
        ...params,
        id,
        updatedAt: new Date().toISOString(),
      }),
      getOrders: async (customerId: string) =>
        getMockData().orders.filter((order) => order.customerId === customerId),
      getHealthScore: async (customerId: string) => {
        const customer = getMockCustomer(customerId);
        const monetary = customer ? Math.min(100, Math.round(customer.totalSpent / 25)) : 40;
        const frequency = customer ? Math.min(100, customer.totalOrders * 6) : 30;
        const recency = customer?.lastOrderDate ? 80 : 45;
        const overallScore = Math.round((monetary + frequency + recency + 70 + 78) / 5);
        return {
          customerId,
          overallScore,
          factors: {
            recency,
            frequency,
            monetary,
            engagement: 70,
            satisfaction: 78,
          },
          segment: overallScore > 80 ? 'loyal' : overallScore > 65 ? 'potential' : 'at_risk',
          churnRisk: Number((1 - overallScore / 100).toFixed(2)),
        };
      },
      getSegments: async () =>
        Object.entries(getMockData().customerAnalytics.customersBySegment).map(([name, count]) => ({
          id: name,
          name,
          description: `${name} customers`,
          criteria: {},
          customerCount: count,
        })),
      getAnalytics: async () => getMockData().customerAnalytics,
    },
    products: {
      list: async (params) => {
        let products = getMockData().products;
        if (params?.status) {
          products = products.filter((product) => product.status === params.status);
        }
        if (params?.category) {
          products = products.filter((product) => product.category === params.category);
        }
        return products;
      },
      get: async (id: string) =>
        getMockData().products.find((product) => product.id === id) || null,
      create: async (params: Partial<Product>) =>
        buildMockProduct(params, nextMockId('prod'), params.status || 'draft'),
      update: async (id: string, params: Partial<Product>) => ({
        ...(getMockData().products.find((product) => product.id === id) ||
          buildMockProduct({}, id, 'active')),
        ...params,
        id,
        updatedAt: new Date().toISOString(),
      }),
      delete: async () => {},
    },
    subscriptions: {
      list: async (params) => {
        let subscriptions = getMockData().subscriptions;
        if (params?.status) {
          subscriptions = subscriptions.filter(
            (subscription) => subscription.status === params.status,
          );
        }
        if (params?.customerId) {
          subscriptions = subscriptions.filter(
            (subscription) => subscription.customerId === params.customerId,
          );
        }
        return subscriptions;
      },
      get: async (id: string) => getMockSubscription(id),
      create: async (params: Partial<Subscription>) =>
        buildMockSubscription(params, nextMockId('sub')),
      pause: async (id: string) => ({
        ...(getMockSubscription(id) || buildMockSubscription({}, id)),
        id,
        status: 'paused',
        updatedAt: new Date().toISOString(),
      }),
      resume: async (id: string) => ({
        ...(getMockSubscription(id) || buildMockSubscription({}, id)),
        id,
        status: 'active',
        updatedAt: new Date().toISOString(),
      }),
      cancel: async (id: string) => ({
        ...(getMockSubscription(id) || buildMockSubscription({}, id)),
        id,
        status: 'cancelled',
        updatedAt: new Date().toISOString(),
      }),
      getAnalytics: async () => getMockData().subscriptionAnalytics,
    },
    generalLedger: {
      getAutoPostingConfig: async () => null,
      setAutoPostingConfig: async () => {
        throw new Error('Posting settings require a live commerce engine');
      },
      listAccounts: async () => getMockFinanceData().glAccounts,
      getTrialBalance: async (asOfDate: string) => ({
        ...getMockFinanceData().trialBalance,
        asOfDate,
      }),
      listJournalEntries: async () => getMockFinanceData().journalEntries,
      createJournalEntry: async (input: CreateJournalEntryInput) => {
        const entry: JournalEntry = {
          id: `je_manual_${Date.now()}`,
          entryNumber: `JE-${2100 + getMockFinanceData().journalEntries.length}`,
          entryDate: input.entryDate,
          description: input.description,
          status: input.autoPost ? 'posted' : 'draft',
          createdAt: new Date().toISOString(),
        };
        getMockFinanceData().journalEntries.unshift(entry);
        return entry;
      },
      postJournalEntry: async (id: string) => {
        const entry = getMockFinanceData().journalEntries.find((item) => item.id === id);
        if (!entry) throw new Error(`Journal entry ${id} not found`);
        entry.status = 'posted';
        return entry;
      },
      reverseJournalEntry: async (id: string, reversalDate: string) => {
        const original = getMockFinanceData().journalEntries.find((item) => item.id === id);
        if (!original) throw new Error(`Journal entry ${id} not found`);
        const reversal: JournalEntry = {
          id: `je_rev_${Date.now()}`,
          entryNumber: `JE-REV-${2100 + getMockFinanceData().journalEntries.length}`,
          entryDate: reversalDate,
          description: `Reversal of ${original.entryNumber}: ${original.description}`,
          status: 'posted',
          createdAt: new Date().toISOString(),
        };
        getMockFinanceData().journalEntries.unshift(reversal);
        return reversal;
      },
      voidJournalEntry: async (id: string) => {
        const entry = getMockFinanceData().journalEntries.find((item) => item.id === id);
        if (!entry) throw new Error(`Journal entry ${id} not found`);
        entry.status = 'voided';
        return entry;
      },
      listPeriods: async () => getMockFinanceData().glPeriods,
      closeMonth: async (periodId: string, options?: CloseMonthOptions) =>
        buildMockCloseMonthReport(periodId, options),
    },
    accountsPayable: {
      listBills: async () => getMockFinanceData().bills,
      getAgingSummary: async () => getMockFinanceData().apAging,
    },
    accountsReceivable: {
      getAgingSummary: async () => getMockFinanceData().arAging,
      getDso: async (days: number) => Number((28.4 + (days % 30) * 0.2).toFixed(1)),
    },
    invoices: {
      list: async () => getMockFinanceData().invoices,
    },
    fixedAssets: {
      list: async (filter?: FixedAssetFilter) => {
        let assets = getMockFinanceData().fixedAssets;
        if (filter?.status) {
          assets = assets.filter((asset) => asset.status === filter.status);
        }
        if (filter?.category) {
          assets = assets.filter((asset) => asset.category === filter.category);
        }
        return assets;
      },
      get: async (id: string) =>
        getMockFinanceData().fixedAssets.find((asset) => asset.id === id) || null,
      create: async (input: CreateFixedAssetInput) => {
        const finance = getMockFinanceData();
        const now = new Date().toISOString();
        const nextIndex = 5000 + finance.fixedAssets.length;
        const status = input.inServiceDate ? 'in_service' : 'draft';
        const created: FixedAsset = {
          id: `fa_${nextIndex}`,
          assetNumber: input.assetNumber?.trim() || `FA-${nextIndex}`,
          name: input.name,
          description: input.description,
          category: input.category,
          acquisitionDate: input.acquisitionDate,
          acquisitionCost: input.acquisitionCost,
          salvageValue: input.salvageValue,
          usefulLifeMonths: input.usefulLifeMonths,
          depreciationMethod: input.depreciationMethod,
          decliningBalanceRate: input.decliningBalanceRate,
          status,
          inServiceDate: input.inServiceDate,
          accumulatedDepreciation: '0.00',
          bookValue: input.acquisitionCost,
          currency: input.currency || 'USD',
          createdAt: now,
          updatedAt: now,
        };
        finance.fixedAssets.unshift(created);
        return created;
      },
      placeInService: async (id: string, date: string) => {
        const finance = getMockFinanceData();
        const asset = finance.fixedAssets.find((item) => item.id === id);
        if (!asset) {
          throw new Error(`Fixed asset not found: ${id}`);
        }
        if (asset.status !== 'draft') {
          throw new Error(`Fixed asset ${asset.assetNumber} is already ${asset.status}`);
        }
        asset.status = 'in_service';
        asset.inServiceDate = date;
        asset.updatedAt = new Date().toISOString();
        return asset;
      },
      generateSchedule: async (id: string) => {
        const finance = getMockFinanceData();
        const asset = finance.fixedAssets.find((item) => item.id === id);
        if (!asset) {
          throw new Error(`Fixed asset not found: ${id}`);
        }
        const costCents = Math.round(Number(asset.acquisitionCost) * 100);
        const salvageCents = Math.round(Number(asset.salvageValue) * 100);
        const depreciableCents = Math.max(0, costCents - salvageCents);
        const periods = Math.min(asset.usefulLifeMonths, 12);
        const perPeriodCents = Math.floor(depreciableCents / asset.usefulLifeMonths);
        let accumulatedCents = Math.round(Number(asset.accumulatedDepreciation) * 100);
        const entries: DepreciationEntry[] = Array.from({ length: periods }, (_, index) => {
          const remaining = Math.max(0, depreciableCents - accumulatedCents);
          const periodCents =
            index === asset.usefulLifeMonths - 1 ? remaining : Math.min(perPeriodCents, remaining);
          accumulatedCents += periodCents;
          return {
            period: index + 1,
            amount: (periodCents / 100).toFixed(2),
            accumulated: (accumulatedCents / 100).toFixed(2),
            bookValue: ((costCents - accumulatedCents) / 100).toFixed(2),
            status: 'scheduled',
          } satisfies DepreciationEntry;
        });
        const schedule: DepreciationSchedule = {
          assetId: asset.id,
          method: asset.depreciationMethod,
          entries,
          totalDepreciation: (accumulatedCents / 100).toFixed(2),
        };
        finance.depreciationSchedules[asset.id] = schedule;
        return schedule;
      },
      getSchedule: async (id: string) => getMockFinanceData().depreciationSchedules[id] || null,
      postDepreciation: async (id: string, periods: number) => {
        const finance = getMockFinanceData();
        const asset = finance.fixedAssets.find((item) => item.id === id);
        if (!asset) {
          throw new Error(`Fixed asset not found: ${id}`);
        }
        const schedule = finance.depreciationSchedules[id];
        if (!schedule) {
          throw new Error(`No depreciation schedule found for ${asset.assetNumber}`);
        }
        let posted = 0;
        let lastEntry: DepreciationEntry | null = null;
        for (const entry of schedule.entries) {
          if (entry.status === 'scheduled' && posted < periods) {
            entry.status = 'posted';
            posted += 1;
            lastEntry = entry;
          }
        }
        if (lastEntry) {
          asset.accumulatedDepreciation = lastEntry.accumulated;
          asset.bookValue = lastEntry.bookValue;
          if (schedule.entries.every((entry) => entry.status === 'posted')) {
            asset.status = 'fully_depreciated';
          }
          asset.updatedAt = new Date().toISOString();
        }
        return asset;
      },
      dispose: async (
        id: string,
        proceeds: string,
        date?: string | null,
        notes?: string | null,
      ) => {
        const finance = getMockFinanceData();
        const asset = finance.fixedAssets.find((item) => item.id === id);
        if (!asset) {
          throw new Error(`Fixed asset not found: ${id}`);
        }
        const disposalDate = date || new Date().toISOString().slice(0, 10);
        const gainLossCents =
          Math.round(Number(proceeds) * 100) - Math.round(Number(asset.bookValue) * 100);
        asset.disposal = {
          disposalDate,
          proceeds,
          bookValueAtDisposal: asset.bookValue,
          gainLoss: (gainLossCents / 100).toFixed(2),
          notes: notes || undefined,
        };
        asset.status = 'disposed';
        asset.updatedAt = new Date().toISOString();
        return asset;
      },
      writeOff: async (id: string, date?: string | null, notes?: string | null) => {
        const finance = getMockFinanceData();
        const asset = finance.fixedAssets.find((item) => item.id === id);
        if (!asset) {
          throw new Error(`Fixed asset not found: ${id}`);
        }
        const disposalDate = date || new Date().toISOString().slice(0, 10);
        const bookCents = Math.round(Number(asset.bookValue) * 100);
        asset.disposal = {
          disposalDate,
          proceeds: '0.00',
          bookValueAtDisposal: asset.bookValue,
          gainLoss: (-bookCents / 100).toFixed(2),
          notes: notes || undefined,
        };
        asset.status = 'written_off';
        asset.updatedAt = new Date().toISOString();
        return asset;
      },
    },
    revenueRecognition: {
      listContracts: async (filter?: RevenueContractFilter) => {
        let contracts = getMockFinanceData().revenueContracts;
        if (filter?.status) {
          contracts = contracts.filter((contract) => contract.status === filter.status);
        }
        if (filter?.customerId) {
          contracts = contracts.filter((contract) => contract.customerId === filter.customerId);
        }
        return contracts;
      },
      getSchedule: async (obligationId: string) => {
        const contracts = getMockFinanceData().revenueContracts;
        for (const contract of contracts) {
          const ob = contract.obligations.find((o) => o.id === obligationId);
          if (ob) {
            return {
              obligationId: ob.id,
              method: ob.recognitionMethod,
              recognitionStart: ob.recognitionStart,
              recognitionEnd: ob.recognitionEnd,
              entries: [
                {
                  period: 1,
                  periodStart: ob.recognitionStart ?? contract.effectiveDate,
                  amount: ob.recognizedAmount,
                  status: 'recognized',
                },
                {
                  period: 2,
                  periodStart: ob.recognitionEnd ?? contract.effectiveDate,
                  amount: ob.deferredAmount,
                  status: Number(ob.deferredAmount) > 0 ? 'deferred' : 'recognized',
                },
              ],
              totalAmount: ob.allocatedAmount,
              recognizedTotal: ob.recognizedAmount,
              deferredTotal: ob.deferredAmount,
            } satisfies RevenueSchedule;
          }
        }
        return null;
      },
      generateSchedule: async (obligationId: string) => {
        const contracts = getMockFinanceData().revenueContracts;
        for (const contract of contracts) {
          const ob = contract.obligations.find((o) => o.id === obligationId);
          if (ob) {
            return {
              obligationId: ob.id,
              method: ob.recognitionMethod,
              recognitionStart: ob.recognitionStart,
              recognitionEnd: ob.recognitionEnd,
              entries: [
                {
                  period: 1,
                  periodStart: ob.recognitionStart ?? contract.effectiveDate,
                  amount: ob.allocatedAmount,
                  status: 'deferred',
                },
              ],
              totalAmount: ob.allocatedAmount,
              recognizedTotal: '0.00',
              deferredTotal: ob.allocatedAmount,
            } satisfies RevenueSchedule;
          }
        }
        throw new Error(`Obligation ${obligationId} not found`);
      },
      recognize: async (obligationId: string, through: string) => {
        const contracts = getMockFinanceData().revenueContracts;
        for (const contract of contracts) {
          const ob = contract.obligations.find((o) => o.id === obligationId);
          if (ob) {
            ob.recognizedAmount = ob.allocatedAmount;
            ob.deferredAmount = '0.00';
            return {
              obligationId: ob.id,
              method: ob.recognitionMethod,
              recognitionStart: ob.recognitionStart,
              recognitionEnd: ob.recognitionEnd,
              entries: [
                {
                  period: 1,
                  periodStart: through,
                  amount: ob.allocatedAmount,
                  status: 'recognized',
                },
              ],
              totalAmount: ob.allocatedAmount,
              recognizedTotal: ob.allocatedAmount,
              deferredTotal: '0.00',
            } satisfies RevenueSchedule;
          }
        }
        throw new Error(`Obligation ${obligationId} not found`);
      },
    },
    ediDocuments: {
      list: async (filter?: EdiDocumentFilter) => {
        let documents = getMockFinanceData().ediDocuments;
        if (filter?.documentType) {
          documents = documents.filter((doc) => doc.documentType === filter.documentType);
        }
        if (filter?.direction) {
          documents = documents.filter((doc) => doc.direction === filter.direction);
        }
        if (filter?.status) {
          documents = documents.filter((doc) => doc.status === filter.status);
        }
        if (filter?.partner) {
          documents = documents.filter((doc) => doc.partner === filter.partner);
        }
        const offset = filter?.offset || 0;
        const limit = filter?.limit;
        return documents.slice(offset, limit !== undefined ? offset + limit : undefined);
      },
      get: async (id: string) =>
        getMockFinanceData().ediDocuments.find((doc) => doc.id === id) || null,
      create: async (input: CreateEdiDocumentInput) => {
        const data = getMockFinanceData();
        const now = new Date().toISOString();
        const created: EdiDocument = {
          id: `edi_${Date.now()}_${data.ediDocuments.length + 1}`,
          documentType: input.documentType,
          direction: input.direction || 'inbound',
          status: 'pending',
          partner: input.partner,
          reference: input.reference,
          payload: input.payload,
          createdAt: now,
          updatedAt: now,
        };
        data.ediDocuments.unshift(created);
        return created;
      },
      setStatus: async (id: string, status: EdiStatus, errorMessage?: string | null) => {
        const doc = getMockFinanceData().ediDocuments.find((item) => item.id === id);
        if (!doc) {
          throw new Error(`EDI document not found: ${id}`);
        }
        if (doc.status === 'processed' || doc.status === 'acknowledged') {
          throw new Error(`Cannot update an EDI document in terminal status ${doc.status}`);
        }
        doc.status = status;
        doc.errorMessage = status === 'error' ? (errorMessage ?? undefined) : undefined;
        doc.updatedAt = new Date().toISOString();
        return doc;
      },
      summary: async () => summarizeEdiDocuments(getMockFinanceData().ediDocuments),
    },
    ...createMockOperationsSections(),
    analytics: {
      getDashboardMetrics: async () => getMockData().dashboardMetrics,
      getHourlyActivity: async () => getMockData().hourlyActivity,
      getSystemHealth: async () => ({
        databaseLatency: 0.48,
        errorRate: 0.12,
        activeConnections: 18,
        queueDepth: 6,
        processingSpeed: 1240,
      }),
      getRevenueByPeriod: async (params) => groupRevenueByPeriod(getMockData().orders, params),
      getTopProducts: async (limit = 5) => {
        const totals = new Map<string, { name: string; revenue: number; units: number }>();
        for (const order of getMockData().orders) {
          for (const item of order.items) {
            const current = totals.get(item.productId) || {
              name: item.name,
              revenue: 0,
              units: 0,
            };
            current.revenue += item.totalPrice;
            current.units += item.quantity;
            totals.set(item.productId, current);
          }
        }

        return Array.from(totals.entries())
          .map(([productId, current]) => ({
            productId,
            name: current.name,
            revenue: roundCurrency(current.revenue),
            units: current.units,
          }))
          .sort((left, right) => right.revenue - left.revenue)
          .slice(0, limit);
      },
      getConversionFunnel: async () => {
        const orders = getMockData().orders.length;
        const visits = Math.max(orders * 12, 1);
        const carts = Math.round(visits * 0.29);
        const checkouts = Math.round(carts * 0.61);
        const purchases = orders;
        return [
          { stage: 'Visits', count: visits, rate: 1 },
          { stage: 'Cart', count: carts, rate: Number((carts / visits).toFixed(3)) },
          { stage: 'Checkout', count: checkouts, rate: Number((checkouts / visits).toFixed(3)) },
          { stage: 'Purchase', count: purchases, rate: Number((purchases / visits).toFixed(3)) },
        ];
      },
    },
  };
}

// ============================================================================
// Orders API
// ============================================================================

export interface Order {
  id: string;
  customerId: string;
  status: 'pending' | 'confirmed' | 'processing' | 'shipped' | 'delivered' | 'cancelled';
  items: OrderItem[];
  totalAmount: number;
  currency: string;
  shippingAddress?: Address;
  billingAddress?: Address;
  createdAt: string;
  updatedAt: string;
}

export interface OrderItem {
  productId: string;
  sku: string;
  name: string;
  quantity: number;
  unitPrice: number;
  totalPrice: number;
}

export interface Address {
  line1: string;
  line2?: string;
  city: string;
  state: string;
  postalCode: string;
  country: string;
}

export interface CreateOrderParams {
  customerId: string;
  items: { productId: string; quantity: number }[];
  shippingAddress?: Address;
  billingAddress?: Address;
}

export const ordersApi = {
  async list(params?: { status?: string; limit?: number; offset?: number }): Promise<Order[]> {
    const commerce = await getCommerceEngine();
    return commerce.orders.list(params);
  },

  async get(orderId: string): Promise<Order | null> {
    const commerce = await getCommerceEngine();
    return commerce.orders.get(orderId);
  },

  async create(params: CreateOrderParams): Promise<Order> {
    const commerce = await getCommerceEngine();
    return commerce.orders.create(params);
  },

  async updateStatus(orderId: string, status: Order['status']): Promise<Order> {
    const commerce = await getCommerceEngine();
    return commerce.orders.updateStatus(orderId, status);
  },

  async cancel(orderId: string, reason?: string): Promise<Order> {
    const commerce = await getCommerceEngine();
    return commerce.orders.cancel(orderId, reason);
  },

  async getAnalytics(params?: { startDate?: string; endDate?: string }): Promise<OrderAnalytics> {
    const commerce = await getCommerceEngine();
    return commerce.orders.getAnalytics(params);
  },
};

export interface EmbeddedPayment {
  id: string;
  paymentNumber?: string;
  orderId?: string | null;
  customerId?: string | null;
  status: string;
  paymentMethod?: string;
  amount: number;
  amountExact: string;
  amountRefunded: number;
  amountRefundedExact: string;
  currency: string;
  externalId?: string | null;
  createdAt: string;
}

export const paymentsApi = {
  async list(params?: {
    orderId?: string;
    status?: string;
    limit?: number;
    offset?: number;
  }): Promise<EmbeddedPayment[]> {
    const commerce = (await getCommerceEngine()) as unknown as {
      payments?: {
        list?: (filter?: Record<string, unknown>) => Promise<Array<Record<string, unknown>>>;
      };
    };
    if (typeof commerce.payments?.list !== 'function') {
      return [];
    }
    const rows = await commerce.payments.list(params);
    return (Array.isArray(rows) ? rows : []).map((row) => {
      const amountExact = String(row.amountExact ?? row.amount_exact ?? row.amount ?? '0');
      const amountRefundedExact = String(
        row.amountRefundedExact ?? row.amount_refunded_exact ?? row.amountRefunded ?? '0',
      );
      return {
        id: String(row.id ?? ''),
        paymentNumber:
          typeof row.paymentNumber === 'string'
            ? row.paymentNumber
            : typeof row.payment_number === 'string'
              ? row.payment_number
              : undefined,
        orderId:
          typeof row.orderId === 'string'
            ? row.orderId
            : typeof row.order_id === 'string'
              ? row.order_id
              : null,
        customerId:
          typeof row.customerId === 'string'
            ? row.customerId
            : typeof row.customer_id === 'string'
              ? row.customer_id
              : null,
        status: String(row.status ?? 'pending').toLowerCase(),
        paymentMethod: String(row.paymentMethod ?? row.payment_method ?? 'card'),
        amount: Number(amountExact) || 0,
        amountExact,
        amountRefunded: Number(amountRefundedExact) || 0,
        amountRefundedExact,
        currency: String(row.currency ?? 'USD'),
        externalId:
          typeof row.externalId === 'string'
            ? row.externalId
            : typeof row.external_id === 'string'
              ? row.external_id
              : null,
        createdAt: String(row.createdAt ?? row.created_at ?? new Date().toISOString()),
      };
    });
  },
};

export interface OrderAnalytics {
  totalOrders: number;
  totalRevenue: number;
  averageOrderValue: number;
  ordersByStatus: Record<string, number>;
  ordersByDay: { date: string; count: number; revenue: number }[];
}

// ============================================================================
// Inventory API
// ============================================================================

export interface InventoryItem {
  id: string;
  sku: string;
  productId: string;
  productName: string;
  quantity: number;
  reservedQuantity: number;
  availableQuantity: number;
  reorderPoint: number;
  reorderQuantity: number;
  warehouseId?: string;
  location?: string;
  lastRestocked?: string;
  updatedAt: string;
}

export interface InventoryAdjustment {
  id: string;
  sku: string;
  adjustmentType: 'add' | 'remove' | 'set' | 'reserve' | 'release';
  quantity: number;
  previousQuantity: number;
  newQuantity: number;
  reason?: string;
  createdAt: string;
}

export const inventoryApi = {
  async list(params?: { warehouseId?: string; lowStock?: boolean }): Promise<InventoryItem[]> {
    const commerce = await getCommerceEngine();
    return commerce.inventory.list(params);
  },

  async get(sku: string): Promise<InventoryItem | null> {
    const commerce = await getCommerceEngine();
    return commerce.inventory.get(sku);
  },

  async adjust(sku: string, quantity: number, reason?: string): Promise<InventoryAdjustment> {
    const commerce = await getCommerceEngine();
    return commerce.inventory.adjust(sku, quantity, reason);
  },

  async reserve(sku: string, quantity: number, orderId: string): Promise<InventoryItem> {
    const commerce = await getCommerceEngine();
    return commerce.inventory.reserve(sku, quantity, orderId);
  },

  async release(sku: string, quantity: number, orderId: string): Promise<InventoryItem> {
    const commerce = await getCommerceEngine();
    return commerce.inventory.release(sku, quantity, orderId);
  },

  async getLowStock(threshold?: number): Promise<InventoryItem[]> {
    const commerce = await getCommerceEngine();
    return commerce.inventory.getLowStock(threshold);
  },

  async getAnalytics(): Promise<InventoryAnalytics> {
    const commerce = await getCommerceEngine();
    return commerce.inventory.getAnalytics();
  },

  async forecast(sku: string, days: number): Promise<DemandForecast> {
    const commerce = await getCommerceEngine();
    return commerce.inventory.forecast(sku, days);
  },
};

export interface InventoryAnalytics {
  totalSKUs: number;
  totalUnits: number;
  totalValue: number;
  lowStockItems: number;
  outOfStockItems: number;
  turnoverRate: number;
  topMovingItems: { sku: string; name: string; velocity: number }[];
  slowMovingItems: { sku: string; name: string; daysSinceLastSale: number }[];
}

export interface DemandForecast {
  sku: string;
  currentStock: number;
  forecastedDemand: number[];
  recommendedReorder: number;
  stockoutDate?: string;
  confidence: number;
}

// ============================================================================
// Returns API
// ============================================================================

export interface Return {
  id: string;
  orderId: string;
  customerId: string;
  status: 'requested' | 'approved' | 'received' | 'inspected' | 'refunded' | 'rejected' | 'closed';
  items: ReturnItem[];
  reason: string;
  reasonCategory: 'defective' | 'wrong_item' | 'not_as_described' | 'changed_mind' | 'other';
  refundAmount?: number;
  refundMethod?: 'original' | 'store_credit' | 'exchange';
  trackingNumber?: string;
  notes?: string;
  createdAt: string;
  updatedAt: string;
}

export interface ReturnItem {
  productId: string;
  sku: string;
  name: string;
  quantity: number;
  condition?: 'new' | 'opened' | 'damaged' | 'used';
  returnReason?: string;
}

export interface CreateReturnParams {
  orderId: string;
  items: { productId: string; quantity: number; reason?: string }[];
  reason: string;
  reasonCategory: Return['reasonCategory'];
}

export const returnsApi = {
  async list(params?: { status?: string; customerId?: string }): Promise<Return[]> {
    const commerce = await getCommerceEngine();
    return commerce.returns.list(params);
  },

  async get(returnId: string): Promise<Return | null> {
    const commerce = await getCommerceEngine();
    return commerce.returns.get(returnId);
  },

  async create(params: CreateReturnParams): Promise<Return> {
    const commerce = await getCommerceEngine();
    return commerce.returns.create(params);
  },

  async approve(returnId: string): Promise<Return> {
    const commerce = await getCommerceEngine();
    return commerce.returns.approve(returnId);
  },

  async reject(returnId: string, reason: string): Promise<Return> {
    const commerce = await getCommerceEngine();
    return commerce.returns.reject(returnId, reason);
  },

  async receive(
    returnId: string,
    items: { productId: string; condition: string }[],
  ): Promise<Return> {
    const commerce = await getCommerceEngine();
    return commerce.returns.receive(returnId, items);
  },

  async processRefund(returnId: string, method: Return['refundMethod']): Promise<Return> {
    const commerce = await getCommerceEngine();
    return commerce.returns.processRefund(returnId, method);
  },

  async getAnalytics(params?: { startDate?: string; endDate?: string }): Promise<ReturnAnalytics> {
    const commerce = await getCommerceEngine();
    return commerce.returns.getAnalytics(params);
  },
};

export interface ReturnAnalytics {
  totalReturns: number;
  returnRate: number;
  refundTotal: number;
  returnsByReason: Record<string, number>;
  returnsByStatus: Record<string, number>;
  averageProcessingTime: number;
  topReturnedProducts: { productId: string; name: string; count: number; rate: number }[];
}

// ============================================================================
// Customers API
// ============================================================================

export interface Customer {
  id: string;
  email: string;
  firstName?: string;
  lastName?: string;
  phone?: string;
  defaultAddress?: Address;
  addresses: Address[];
  tags: string[];
  totalOrders: number;
  totalSpent: number;
  averageOrderValue: number;
  lastOrderDate?: string;
  createdAt: string;
  updatedAt: string;
}

export interface CustomerSegment {
  id: string;
  name: string;
  description?: string;
  criteria: Record<string, unknown>;
  customerCount: number;
}

export const customersApi = {
  async list(params?: { segment?: string; limit?: number; offset?: number }): Promise<Customer[]> {
    const commerce = await getCommerceEngine();
    return commerce.customers.list(params);
  },

  async get(customerId: string): Promise<Customer | null> {
    const commerce = await getCommerceEngine();
    return commerce.customers.get(customerId);
  },

  async getByEmail(email: string): Promise<Customer | null> {
    const commerce = await getCommerceEngine();
    return commerce.customers.getByEmail(email);
  },

  async create(params: Partial<Customer>): Promise<Customer> {
    const commerce = await getCommerceEngine();
    return commerce.customers.create(params);
  },

  async update(customerId: string, params: Partial<Customer>): Promise<Customer> {
    const commerce = await getCommerceEngine();
    return commerce.customers.update(customerId, params);
  },

  async getOrders(customerId: string): Promise<Order[]> {
    const commerce = await getCommerceEngine();
    return commerce.customers.getOrders(customerId);
  },

  async getHealthScore(customerId: string): Promise<CustomerHealthScore> {
    const commerce = await getCommerceEngine();
    return commerce.customers.getHealthScore(customerId);
  },

  async getSegments(): Promise<CustomerSegment[]> {
    const commerce = await getCommerceEngine();
    return commerce.customers.getSegments();
  },

  async getAnalytics(): Promise<CustomerAnalytics> {
    const commerce = await getCommerceEngine();
    return commerce.customers.getAnalytics();
  },
};

export interface CustomerHealthScore {
  customerId: string;
  overallScore: number; // 0-100
  factors: {
    recency: number;
    frequency: number;
    monetary: number;
    engagement: number;
    satisfaction: number;
  };
  segment: 'champion' | 'loyal' | 'potential' | 'at_risk' | 'hibernating' | 'lost';
  nextBestAction?: string;
  churnRisk: number;
}

export interface CustomerAnalytics {
  totalCustomers: number;
  newCustomersThisMonth: number;
  activeCustomers: number;
  averageLifetimeValue: number;
  averageOrdersPerCustomer: number;
  customersBySegment: Record<string, number>;
  acquisitionTrend: { date: string; count: number }[];
  retentionRate: number;
  churnRate: number;
}

// ============================================================================
// Products API
// ============================================================================

export interface Product {
  id: string;
  sku: string;
  name: string;
  description?: string;
  price: number;
  compareAtPrice?: number;
  costPrice?: number;
  currency: string;
  category?: string;
  tags: string[];
  status: 'active' | 'draft' | 'archived';
  images: string[];
  variants: ProductVariant[];
  createdAt: string;
  updatedAt: string;
}

export interface ProductVariant {
  id: string;
  sku: string;
  name: string;
  price: number;
  options: Record<string, string>;
  inventoryQuantity: number;
}

export const productsApi = {
  async list(params?: { status?: string; category?: string }): Promise<Product[]> {
    const commerce = await getCommerceEngine();
    return commerce.products.list(params);
  },

  async get(productId: string): Promise<Product | null> {
    const commerce = await getCommerceEngine();
    return commerce.products.get(productId);
  },

  async create(params: Partial<Product>): Promise<Product> {
    const commerce = await getCommerceEngine();
    return commerce.products.create(params);
  },

  async update(productId: string, params: Partial<Product>): Promise<Product> {
    const commerce = await getCommerceEngine();
    return commerce.products.update(productId, params);
  },

  async delete(productId: string): Promise<void> {
    const commerce = await getCommerceEngine();
    return commerce.products.delete(productId);
  },
};

// ============================================================================
// Analytics API
// ============================================================================

export interface DashboardMetrics {
  gmvToday: number;
  gmvChange: number;
  ordersToday: number;
  ordersChange: number;
  averageOrderValue: number;
  aovChange: number;
  conversionRate: number;
  conversionChange: number;
  activeCustomers: number;
  newCustomers: number;
  returnRate: number;
  inventoryHealth: number;
}

export interface HourlyActivity {
  hour: string;
  orders: number;
  revenue: number;
}

export interface SystemHealth {
  databaseLatency: number;
  errorRate: number;
  activeConnections: number;
  queueDepth: number;
  processingSpeed: number;
}

export const analyticsApi = {
  async getDashboardMetrics(): Promise<DashboardMetrics> {
    const commerce = await getCommerceEngine();
    return commerce.analytics.getDashboardMetrics();
  },

  async getHourlyActivity(date?: string): Promise<HourlyActivity[]> {
    const commerce = await getCommerceEngine();
    return commerce.analytics.getHourlyActivity(date);
  },

  async getSystemHealth(): Promise<SystemHealth> {
    const commerce = await getCommerceEngine();
    return commerce.analytics.getSystemHealth();
  },

  async getRevenueByPeriod(params: {
    startDate: string;
    endDate: string;
    groupBy: 'day' | 'week' | 'month';
  }): Promise<{ period: string; revenue: number; orders: number }[]> {
    const commerce = await getCommerceEngine();
    return commerce.analytics.getRevenueByPeriod(params);
  },

  async getTopProducts(
    limit?: number,
  ): Promise<{ productId: string; name: string; revenue: number; units: number }[]> {
    const commerce = await getCommerceEngine();
    return commerce.analytics.getTopProducts(limit);
  },

  async getConversionFunnel(): Promise<{ stage: string; count: number; rate: number }[]> {
    const commerce = await getCommerceEngine();
    return commerce.analytics.getConversionFunnel();
  },
};

// ============================================================================
// Subscriptions API
// ============================================================================

export interface Subscription {
  id: string;
  customerId: string;
  status: 'active' | 'paused' | 'cancelled' | 'expired';
  plan: string;
  planId?: string;
  frequency: 'weekly' | 'biweekly' | 'monthly' | 'quarterly' | 'annually';
  nextBillingDate: string;
  currentPeriodEnd?: string;
  items: { productId: string; quantity: number }[];
  quantity: number;
  totalAmount: number;
  createdAt: string;
  updatedAt: string;
}

export const subscriptionsApi = {
  async list(params?: { status?: string; customerId?: string }): Promise<Subscription[]> {
    const commerce = await getCommerceEngine();
    return commerce.subscriptions.list(params);
  },

  async get(subscriptionId: string): Promise<Subscription | null> {
    const commerce = await getCommerceEngine();
    return commerce.subscriptions.get(subscriptionId);
  },

  async create(params: Partial<Subscription>): Promise<Subscription> {
    const commerce = await getCommerceEngine();
    return commerce.subscriptions.create(params);
  },

  async pause(subscriptionId: string): Promise<Subscription> {
    const commerce = await getCommerceEngine();
    return commerce.subscriptions.pause(subscriptionId);
  },

  async resume(subscriptionId: string): Promise<Subscription> {
    const commerce = await getCommerceEngine();
    return commerce.subscriptions.resume(subscriptionId);
  },

  async cancel(subscriptionId: string, reason?: string): Promise<Subscription> {
    const commerce = await getCommerceEngine();
    return commerce.subscriptions.cancel(subscriptionId, reason);
  },

  async getAnalytics(): Promise<SubscriptionAnalytics> {
    const commerce = await getCommerceEngine();
    return commerce.subscriptions.getAnalytics();
  },
};

export interface SubscriptionAnalytics {
  totalSubscriptions: number;
  activeSubscriptions: number;
  mrr: number;
  mrrGrowth?: number;
  arr: number;
  churnRate: number;
  arpu?: number;
  averageLifetime: number;
  subscriptionsByPlan: Record<string, number>;
  subscriptionsByFrequency: Record<string, number>;
}

// ============================================================================
// Finance API (General Ledger + Accounts Payable)
// ============================================================================

export interface AutoPostingConfigInput {
  configName: string;
  cashAccountId: string;
  accountsReceivableAccountId: string;
  inventoryAccountId: string;
  accountsPayableAccountId: string;
  unearnedRevenueAccountId?: string;
  salesRevenueAccountId: string;
  shippingRevenueAccountId?: string;
  salesTaxPayableAccountId?: string;
  goodsReceivedNotInvoicedAccountId?: string;
  inventoryAdjustmentAccountId?: string;
  workInProgressAccountId?: string;
  cogsAccountId: string;
  badDebtExpenseAccountId?: string;
  fxGainLossAccountId?: string;
  autoPostDepreciation: boolean;
  autoPostRevenueRecognition: boolean;
}
export interface AutoPostingConfig extends AutoPostingConfigInput {
  id: string;
  isActive: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface GlAccount {
  isHeader?: boolean;
  isPosting?: boolean;
  currency?: string;
  id: string;
  accountNumber: string;
  name: string;
  accountType: string;
  balance: number;
  status: string;
  description?: string;
}

export interface JournalEntry {
  id: string;
  entryNumber: string;
  entryDate: string;
  description: string;
  status: string;
  createdAt: string;
}

export interface CreateJournalEntryLineInput {
  accountId: string;
  description?: string;
  /** Exact decimal string (never float) */
  debitAmount?: string;
  /** Exact decimal string (never float) */
  creditAmount?: string;
}

export interface CreateJournalEntryInput {
  externalEventId?: string;
  /** ISO date (YYYY-MM-DD) */
  entryDate: string;
  entryType?: string;
  description: string;
  lines: CreateJournalEntryLineInput[];
  autoPost?: boolean;
  currency?: string;
  exchangeRate?: string;
}

export interface TrialBalance {
  asOfDate: string;
  totalDebits: number;
  totalCredits: number;
  isBalanced: boolean;
}

export interface GlPeriod {
  id: string;
  periodName: string;
  fiscalYear: number;
  periodNumber: number;
  startDate: string;
  endDate: string;
  /** One of `future`, `open`, `closed`, `locked` */
  status: string;
  closedBy?: string;
}

export interface CloseMonthOptions {
  /** Compute per-step counts/amounts without writing anything */
  dryRun?: boolean;
  skipDepreciation?: boolean;
  skipRevenueRecognition?: boolean;
  skipFxRevaluation?: boolean;
  skipPeriodClose?: boolean;
  closedBy?: string;
}

export interface CloseMonthStep {
  /** One of `executed`, `skipped`, `dry_run` */
  status: string;
  entryCount: number;
  /** Exact decimal string — render only, never parse for math */
  totalAmount: string;
  warnings: string[];
}

export interface CloseMonthReport {
  periodId: string;
  periodName: string;
  dryRun: boolean;
  depreciation: CloseMonthStep;
  revenueRecognition: CloseMonthStep;
  fxRevaluation: CloseMonthStep;
  periodClose: CloseMonthStep;
  closingEntry?: JournalEntry;
  periodStatus: string;
}

export interface Bill {
  id: string;
  billNumber: string;
  supplierId: string;
  currency?: string;
  status: string;
  totalAmount: string | number;
  amountPaid: string | number;
  amountDue: string | number;
  dueDate: string;
  createdAt: string;
}

export interface ApAgingSummary {
  current: string | number;
  days130: string | number;
  days3160: string | number;
  days6190: string | number;
  daysOver90: string | number;
  total: string | number;
}

export interface ArAgingSummary {
  current: string | number;
  days130: string | number;
  days3160: string | number;
  days6190: string | number;
  daysOver90: string | number;
  total: string | number;
}

export interface Invoice {
  id: string;
  invoiceNumber: string;
  customerId: string;
  currency?: string;
  balanceDue?: string;
  orderId?: string;
  status: string;
  subtotal: string | number;
  taxAmount: string | number;
  total: string | number;
  amountPaid: string | number;
  dueDate: string;
  createdAt: string;
  updatedAt: string;
}

export interface FixedAssetFilter {
  category?: string;
  /** One of `draft`, `in_service`, `fully_depreciated`, `disposed`, `written_off` */
  status?: string;
  search?: string;
  limit?: number;
  offset?: number;
}

export interface CreateFixedAssetInput {
  assetNumber?: string;
  name: string;
  description?: string;
  category: string;
  /** ISO date (YYYY-MM-DD) */
  acquisitionDate: string;
  /** Exact decimal string */
  acquisitionCost: string;
  /** Exact decimal string */
  salvageValue: string;
  usefulLifeMonths: number;
  /** One of `straight_line`, `declining_balance`, `units_of_production` */
  depreciationMethod: string;
  /** Required for `declining_balance`: exact decimal string strictly between 0 and 1 */
  decliningBalanceRate?: string;
  /** ISO date (YYYY-MM-DD) */
  inServiceDate?: string;
  currency?: string;
}

export interface AssetDisposal {
  /** ISO date (YYYY-MM-DD) */
  disposalDate: string;
  /** Exact decimal string */
  proceeds: string;
  /** Exact decimal string */
  bookValueAtDisposal: string;
  /** Exact decimal string: proceeds - book value */
  gainLoss: string;
  notes?: string;
}

export interface FixedAsset {
  id: string;
  assetNumber: string;
  name: string;
  description?: string;
  category: string;
  /** ISO date (YYYY-MM-DD) */
  acquisitionDate: string;
  /** Exact decimal string — render only, never parse for math */
  acquisitionCost: string;
  /** Exact decimal string */
  salvageValue: string;
  usefulLifeMonths: number;
  /** One of `straight_line`, `declining_balance`, `units_of_production` */
  depreciationMethod: string;
  /** Set when `depreciationMethod` is `declining_balance` */
  decliningBalanceRate?: string;
  /** One of `draft`, `in_service`, `fully_depreciated`, `disposed`, `written_off` */
  status: string;
  inServiceDate?: string;
  /** Exact decimal string */
  accumulatedDepreciation: string;
  /** Exact decimal string: acquisition_cost - accumulated_depreciation */
  bookValue: string;
  currency: string;
  disposal?: AssetDisposal;
  createdAt: string;
  updatedAt: string;
}

export interface DepreciationEntry {
  period: number;
  /** Exact decimal string */
  amount: string;
  /** Exact decimal string */
  accumulated: string;
  /** Exact decimal string */
  bookValue: string;
  /** One of `scheduled`, `posted` */
  status: string;
}

export interface DepreciationSchedule {
  assetId: string;
  method: string;
  entries: DepreciationEntry[];
  /** Exact decimal string */
  totalDepreciation: string;
}

export interface RevenueContractFilter {
  customerId?: string;
  /** One of `draft`, `active`, `completed`, `cancelled` */
  status?: string;
  search?: string;
  limit?: number;
  offset?: number;
}

export interface PerformanceObligation {
  id: string;
  contractId: string;
  description: string;
  /** Exact decimal string */
  allocatedAmount: string;
  /** One of `point_in_time`, `ratable_over_time`, `milestone` */
  recognitionMethod: string;
  recognitionStart?: string;
  recognitionEnd?: string;
  /** Exact decimal string */
  recognizedAmount: string;
  /** Exact decimal string: allocated_amount - recognized_amount */
  deferredAmount: string;
  createdAt: string;
  updatedAt: string;
}

export interface RevenueContract {
  id: string;
  contractNumber: string;
  customerId: string;
  orderId?: string;
  invoiceId?: string;
  /** Exact decimal string */
  transactionPrice: string;
  currency: string;
  /** One of `draft`, `active`, `completed`, `cancelled` */
  status: string;
  /** ISO date (YYYY-MM-DD) */
  effectiveDate: string;
  obligations: PerformanceObligation[];
  /** Exact decimal string: total recognized across obligations */
  totalRecognized: string;
  /** Exact decimal string: transaction_price - total_recognized */
  deferredBalance: string;
  createdAt: string;
  updatedAt: string;
}

export interface RevenueScheduleEntry {
  period: number;
  /** ISO date (YYYY-MM-DD) */
  periodStart: string;
  /** Exact decimal string */
  amount: string;
  /** `deferred` or `recognized` */
  status: string;
}

export interface RevenueSchedule {
  obligationId: string;
  method: string;
  recognitionStart?: string;
  recognitionEnd?: string;
  entries: RevenueScheduleEntry[];
  /** Exact decimal string */
  totalAmount: string;
  /** Exact decimal string */
  recognizedTotal: string;
  /** Exact decimal string */
  deferredTotal: string;
}

// ============================================================================
// EDI documents (trading-partner document tracking)
// ============================================================================

export type EdiDirection = 'inbound' | 'outbound';
export type EdiStatus = 'pending' | 'sent' | 'acknowledged' | 'processed' | 'error';

/** Input for ingesting / creating an EDI document (`commerce.ediDocuments.create`). */
export interface CreateEdiDocumentInput {
  documentType: string;
  direction?: EdiDirection;
  partner?: string;
  reference?: string;
  payload?: string;
}

/** An EDI document exchanged with a trading partner (850/855/856/810, …). */
export interface EdiDocument {
  id: string;
  /** EDI document type, e.g. `850`, `855`, `856`, `810` */
  documentType: string;
  /** One of `inbound`, `outbound` */
  direction: string;
  /** One of `pending`, `sent`, `acknowledged`, `processed`, `error` */
  status: string;
  /** Trading partner name / id */
  partner?: string;
  /** Related business reference (PO number, order number, etc.) */
  reference?: string;
  /** Raw EDI payload */
  payload?: string;
  /** Error detail when `status = error` */
  errorMessage?: string;
  createdAt: string;
  updatedAt: string;
}

export interface EdiDocumentFilter {
  documentType?: string;
  direction?: string;
  status?: string;
  partner?: string;
  limit?: number;
  offset?: number;
}

/** A keyed count used in the EDI aggregate summary. */
export interface EdiCount {
  key: string;
  count: number;
}

/** Aggregate EDI counts by status and document type. */
export interface EdiSummary {
  total: number;
  byStatus: EdiCount[];
  byType: EdiCount[];
}

/** Compute an aggregate summary from a document list (fallback for engine builds without `summary`). */
export function summarizeEdiDocuments(documents: EdiDocument[]): EdiSummary {
  const tally = (key: (doc: EdiDocument) => string): EdiCount[] => {
    const counts = new Map<string, number>();
    for (const doc of documents) {
      const k = key(doc);
      counts.set(k, (counts.get(k) || 0) + 1);
    }
    return Array.from(counts.entries())
      .map(([k, count]) => ({ key: k, count }))
      .sort((left, right) => left.key.localeCompare(right.key));
  };
  return {
    total: documents.length,
    byStatus: tally((doc) => doc.status),
    byType: tally((doc) => doc.documentType),
  };
}

type MockFinanceData = {
  glAccounts: GlAccount[];
  journalEntries: JournalEntry[];
  trialBalance: TrialBalance;
  glPeriods: GlPeriod[];
  bills: Bill[];
  apAging: ApAgingSummary;
  arAging: ArAgingSummary;
  invoices: Invoice[];
  fixedAssets: FixedAsset[];
  depreciationSchedules: Record<string, DepreciationSchedule>;
  revenueContracts: RevenueContract[];
  ediDocuments: EdiDocument[];
};

let mockFinanceCache: MockFinanceData | null = null;

function buildMockFinanceData(): MockFinanceData {
  const accountSpecs: [string, string, string, number][] = [
    ['1000', 'Cash', 'asset', 182_450.25],
    ['1100', 'Accounts Receivable', 'asset', 42_310.4],
    ['1200', 'Inventory', 'asset', 96_780.1],
    ['2000', 'Accounts Payable', 'liability', 38_920.15],
    ['2100', 'Deferred Revenue', 'liability', 12_400.0],
    ['3000', 'Retained Earnings', 'equity', 148_305.2],
    ['4000', 'Sales Revenue', 'revenue', 240_115.6],
    ['5000', 'Cost of Goods Sold', 'expense', 118_200.2],
  ];

  const glAccounts = accountSpecs.map(([accountNumber, name, accountType, balance]) => ({
    id: `gl_${accountNumber}`,
    accountNumber,
    name,
    accountType,
    balance,
    status: 'active',
    description: `${name} account`,
  }));

  const journalEntries = Array.from({ length: 12 }, (_, index) => {
    const createdAt = formatMockDate(-(index * 2) - 1, index % 8);
    return {
      id: `je_${2000 + index}`,
      entryNumber: `JE-${2000 + index}`,
      entryDate: toDateKey(createdAt),
      description:
        index % 3 === 0
          ? 'Daily sales posting'
          : index % 3 === 1
            ? 'Inventory receipt accrual'
            : 'Supplier bill accrual',
      status: index % 5 === 0 ? 'draft' : 'posted',
      createdAt,
    };
  });

  const glPeriods: GlPeriod[] = [
    {
      id: 'per_2026_01',
      periodName: '2026-01',
      fiscalYear: 2026,
      periodNumber: 1,
      startDate: '2026-01-01',
      endDate: '2026-01-31',
      status: 'closed',
      closedBy: 'system',
    },
    {
      id: 'per_2026_02',
      periodName: '2026-02',
      fiscalYear: 2026,
      periodNumber: 2,
      startDate: '2026-02-01',
      endDate: '2026-02-28',
      status: 'open',
    },
    {
      id: 'per_2026_03',
      periodName: '2026-03',
      fiscalYear: 2026,
      periodNumber: 3,
      startDate: '2026-03-01',
      endDate: '2026-03-31',
      status: 'future',
    },
  ];

  const billStatuses = ['open', 'approved', 'paid', 'overdue', 'open', 'approved'];
  const bills = Array.from({ length: 18 }, (_, index) => {
    const totalAmount = roundCurrency(320 + deterministicNumber(index + 1601, 0, 4200));
    const status = billStatuses[index % billStatuses.length];
    const amountPaid = status === 'paid' ? totalAmount : 0;
    const createdAt = formatMockDate(-(index * 4) - 2, index % 9);
    return {
      id: `bill_${3000 + index}`,
      billNumber: `BILL-${3000 + index}`,
      supplierId: `sup_${100 + (index % 5)}`,
      status,
      totalAmount,
      amountPaid,
      amountDue: roundCurrency(totalAmount - amountPaid),
      dueDate: toDateKey(formatMockDate(20 - index * 6)),
      createdAt,
    } satisfies Bill;
  });

  const openBills = bills.filter((bill) => bill.amountDue > 0);
  const bucketTotal = (predicate: (index: number) => boolean) =>
    roundCurrency(
      openBills
        .filter((_, index) => predicate(index))
        .reduce((sum, bill) => sum + bill.amountDue, 0),
    );
  const apAging: ApAgingSummary = {
    current: bucketTotal((index) => index % 5 < 2),
    days130: bucketTotal((index) => index % 5 === 2),
    days3160: bucketTotal((index) => index % 5 === 3),
    days6190: bucketTotal((index) => index % 5 === 4),
    daysOver90: 0,
    total: roundCurrency(openBills.reduce((sum, bill) => sum + bill.amountDue, 0)),
  };

  const invoiceStatuses = ['sent', 'paid', 'overdue', 'sent', 'partially_paid', 'sent'];
  const invoices = Array.from({ length: 24 }, (_, index) => {
    const subtotal = roundCurrency(480 + deterministicNumber(index + 1701, 0, 5200));
    const taxAmount = roundCurrency(subtotal * 0.08);
    const total = roundCurrency(subtotal + taxAmount);
    const status = invoiceStatuses[index % invoiceStatuses.length];
    const amountPaid =
      status === 'paid' ? total : status === 'partially_paid' ? roundCurrency(total * 0.4) : 0;
    const createdAt = formatMockDate(-(index * 7) - 3, index % 9);
    return {
      id: `inv_ar_${4000 + index}`,
      invoiceNumber: `INV-${4000 + index}`,
      customerId: `cus_${100 + (index % 6)}`,
      status,
      subtotal,
      taxAmount,
      total,
      amountPaid,
      dueDate: toDateKey(formatMockDate(25 - index * 9)),
      createdAt,
      updatedAt: createdAt,
    } satisfies Invoice;
  });

  const openInvoices = invoices.filter(
    (invoice) => invoice.status !== 'paid' && invoice.total - invoice.amountPaid > 0,
  );
  const arBucketTotal = (predicate: (daysPastDue: number) => boolean) =>
    roundCurrency(
      openInvoices.reduce((sum, invoice) => {
        const daysPastDue = Math.floor((MOCK_NOW - Date.parse(invoice.dueDate)) / DAY_MS);
        return predicate(daysPastDue) ? sum + (invoice.total - invoice.amountPaid) : sum;
      }, 0),
    );
  const arAging: ArAgingSummary = {
    current: arBucketTotal((days) => days <= 0),
    days130: arBucketTotal((days) => days >= 1 && days <= 30),
    days3160: arBucketTotal((days) => days >= 31 && days <= 60),
    days6190: arBucketTotal((days) => days >= 61 && days <= 90),
    daysOver90: arBucketTotal((days) => days > 90),
    total: roundCurrency(
      openInvoices.reduce((sum, invoice) => sum + (invoice.total - invoice.amountPaid), 0),
    ),
  };

  const assetSpecs: [string, string, string, string, number, string, string][] = [
    // name, category, cost, salvage, life months, status, accumulated
    ['Forklift A', 'equipment', '42000.00', '2000.00', 120, 'in_service', '14000.00'],
    ['Warehouse racking', 'fixtures', '18500.00', '500.00', 84, 'in_service', '5285.71'],
    ['Delivery van', 'vehicles', '38000.00', '4000.00', 60, 'in_service', '17000.00'],
    ['Packing line', 'equipment', '96000.00', '6000.00', 96, 'draft', '0.00'],
    ['Office laptops (batch 3)', 'it', '12400.00', '400.00', 36, 'fully_depreciated', '12000.00'],
    ['Old conveyor', 'equipment', '25000.00', '1000.00', 72, 'disposed', '21500.00'],
  ];
  const fixedAssets = assetSpecs.map(
    (
      [
        name,
        category,
        acquisitionCost,
        salvageValue,
        usefulLifeMonths,
        status,
        accumulatedDepreciation,
      ],
      index,
    ) => {
      const createdAt = formatMockDate(-400 + index * 30, index % 8);
      const bookValue = addDecimal(acquisitionCost, accumulatedDepreciation, true);
      return {
        id: `fa_${5000 + index}`,
        assetNumber: `FA-${5000 + index}`,
        name,
        description: `${name} (demo asset)`,
        category,
        acquisitionDate: toDateKey(createdAt),
        acquisitionCost,
        salvageValue,
        usefulLifeMonths,
        depreciationMethod: index % 3 === 2 ? 'declining_balance' : 'straight_line',
        status,
        inServiceDate: status === 'draft' ? undefined : toDateKey(createdAt),
        accumulatedDepreciation,
        bookValue,
        currency: 'USD',
        createdAt,
        updatedAt: formatMockDate(-(index % 12), index % 6),
      } satisfies FixedAsset;
    },
  );

  const depreciationSchedules: Record<string, DepreciationSchedule> = {};
  for (const asset of fixedAssets) {
    if (asset.status === 'draft') {
      continue;
    }
    const depreciable = Number(asset.acquisitionCost) - Number(asset.salvageValue);
    const monthly = depreciable / asset.usefulLifeMonths;
    const periods = Math.min(asset.usefulLifeMonths, 12);
    let accumulated = 0;
    const entries = Array.from({ length: periods }, (_, period) => {
      accumulated += monthly;
      return {
        period: period + 1,
        amount: monthly.toFixed(2),
        accumulated: accumulated.toFixed(2),
        bookValue: (Number(asset.acquisitionCost) - accumulated).toFixed(2),
        status: accumulated <= Number(asset.accumulatedDepreciation) ? 'posted' : 'scheduled',
      } satisfies DepreciationEntry;
    });
    depreciationSchedules[asset.id] = {
      assetId: asset.id,
      method: asset.depreciationMethod,
      entries,
      totalDepreciation: accumulated.toFixed(2),
    };
  }

  const contractStatuses = ['active', 'active', 'draft', 'completed', 'cancelled'];
  const revenueContracts = Array.from({ length: 8 }, (_, index) => {
    const status = contractStatuses[index % contractStatuses.length];
    const first = roundCurrency(2400 + deterministicNumber(index + 1801, 0, 8600));
    const second = roundCurrency(900 + deterministicNumber(index + 1901, 0, 2400));
    const transactionPrice = roundCurrency(first + second);
    const firstRecognized =
      status === 'completed' ? first : status === 'active' ? roundCurrency(first * 0.5) : 0;
    const secondRecognized = status === 'completed' ? second : 0;
    const totalRecognized = roundCurrency(firstRecognized + secondRecognized);
    const createdAt = formatMockDate(-200 + index * 20, index % 7);
    const contractId = `rc_${6000 + index}`;
    const obligation = (
      suffix: string,
      description: string,
      allocatedAmount: number,
      recognizedAmount: number,
      recognitionMethod: string,
    ): PerformanceObligation => ({
      id: `${contractId}_ob_${suffix}`,
      contractId,
      description,
      allocatedAmount: allocatedAmount.toFixed(2),
      recognitionMethod,
      recognitionStart:
        recognitionMethod === 'ratable_over_time' ? toDateKey(createdAt) : undefined,
      recognitionEnd:
        recognitionMethod === 'ratable_over_time'
          ? toDateKey(formatMockDate(-200 + index * 20 + 365))
          : undefined,
      recognizedAmount: recognizedAmount.toFixed(2),
      deferredAmount: roundCurrency(allocatedAmount - recognizedAmount).toFixed(2),
      createdAt,
      updatedAt: createdAt,
    });
    return {
      id: contractId,
      contractNumber: `RC-${6000 + index}`,
      customerId: `cus_${100 + (index % 6)}`,
      transactionPrice: transactionPrice.toFixed(2),
      currency: 'USD',
      status,
      effectiveDate: toDateKey(createdAt),
      obligations: [
        obligation('1', 'Platform subscription', first, firstRecognized, 'ratable_over_time'),
        obligation('2', 'Onboarding services', second, secondRecognized, 'point_in_time'),
      ],
      totalRecognized: totalRecognized.toFixed(2),
      deferredBalance: roundCurrency(transactionPrice - totalRecognized).toFixed(2),
      createdAt,
      updatedAt: createdAt,
    } satisfies RevenueContract;
  });

  const ediTypes = ['850', '855', '856', '810'];
  const ediStatusPool = ['processed', 'processed', 'acknowledged', 'sent', 'pending', 'error'];
  const ediPartners = ['ACME-RETAIL', 'NORTHWIND', 'GLOBEX', 'INITECH'];
  const ediDocuments: EdiDocument[] = Array.from({ length: 16 }, (_, index) => {
    const documentType = ediTypes[index % ediTypes.length];
    const status = ediStatusPool[index % ediStatusPool.length];
    // Inbound purchase orders (850); outbound acks/ASNs/invoices.
    const direction = documentType === '850' ? 'inbound' : 'outbound';
    const createdAt = formatMockDate(-(index * 2) - 1, index % 10);
    return {
      id: `edi_${4000 + index}`,
      documentType,
      direction,
      status,
      partner: ediPartners[index % ediPartners.length],
      reference: `PO-${7000 + Math.floor(index / ediTypes.length)}`,
      errorMessage: status === 'error' ? 'Missing mandatory segment: BEG' : undefined,
      createdAt,
      updatedAt: createdAt,
    } satisfies EdiDocument;
  });

  return {
    glAccounts,
    journalEntries,
    trialBalance: {
      asOfDate: toDateKey(formatMockDate(0)),
      totalDebits: 439_745.95,
      totalCredits: 439_745.95,
      isBalanced: true,
    },
    glPeriods,
    bills,
    apAging,
    arAging,
    invoices,
    fixedAssets,
    depreciationSchedules,
    revenueContracts,
    ediDocuments,
  };
}

function getMockFinanceData(): MockFinanceData {
  if (!mockFinanceCache) {
    mockFinanceCache = buildMockFinanceData();
  }
  return mockFinanceCache;
}

function buildMockCloseMonthReport(
  periodId: string,
  options?: CloseMonthOptions,
): CloseMonthReport {
  const dryRun = options?.dryRun === true;
  const period = getMockFinanceData().glPeriods.find((entry) => entry.id === periodId);
  const stepStatus = dryRun ? 'dry_run' : 'executed';
  const step = (
    entryCount: number,
    totalAmount: string,
    warnings: string[] = [],
  ): CloseMonthStep => ({
    status: stepStatus,
    entryCount,
    totalAmount,
    warnings,
  });

  return {
    periodId,
    periodName: period?.periodName || periodId,
    dryRun,
    depreciation: step(3, '1250.00'),
    revenueRecognition: step(2, '840.50'),
    fxRevaluation: step(0, '0.00', ['No foreign-currency balances to revalue']),
    periodClose: step(1, '12480.75'),
    closingEntry: dryRun
      ? undefined
      : {
          id: 'je_close_1',
          entryNumber: 'JE-CLOSE-1',
          entryDate: period?.endDate || toDateKey(formatMockDate(0)),
          description: `Closing entries for ${period?.periodName || periodId}`,
          status: 'posted',
          createdAt: new Date().toISOString(),
        },
    periodStatus: dryRun ? period?.status || 'open' : 'closed',
  };
}

export const generalLedgerApi = {
  async getAutoPostingConfig(): Promise<AutoPostingConfig | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.generalLedger.getAutoPostingConfig !== 'function') {
      throw new Error('This engine build does not expose posting settings');
    }
    return commerce.generalLedger.getAutoPostingConfig();
  },
  async setAutoPostingConfig(input: AutoPostingConfigInput): Promise<AutoPostingConfig> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.generalLedger.setAutoPostingConfig !== 'function') {
      throw new Error('This engine build does not expose posting settings');
    }
    return commerce.generalLedger.setAutoPostingConfig(input);
  },
  async listAccounts(): Promise<GlAccount[]> {
    const commerce = await getCommerceEngine();
    return commerce.generalLedger.listAccounts();
  },

  async getTrialBalance(asOfDate: string): Promise<TrialBalance> {
    const commerce = await getCommerceEngine();
    return commerce.generalLedger.getTrialBalance(asOfDate);
  },

  async listJournalEntries(): Promise<JournalEntry[]> {
    const commerce = await getCommerceEngine();
    return commerce.generalLedger.listJournalEntries();
  },

  async createJournalEntry(input: CreateJournalEntryInput, actor?: string): Promise<JournalEntry> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.generalLedger.createJournalEntry !== 'function') {
      throw new Error('This engine build does not expose manual journal entry creation');
    }
    return commerce.generalLedger.createJournalEntry(input, actor);
  },

  async postJournalEntry(id: string, postedBy: string): Promise<JournalEntry> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.generalLedger.postJournalEntry !== 'function') {
      throw new Error('This engine build does not expose journal entry posting');
    }
    return commerce.generalLedger.postJournalEntry(id, postedBy);
  },

  async reverseJournalEntry(id: string, reversalDate: string): Promise<JournalEntry> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.generalLedger.reverseJournalEntry !== 'function') {
      throw new Error('This engine build does not expose journal entry reversal');
    }
    return commerce.generalLedger.reverseJournalEntry(id, reversalDate);
  },

  async voidJournalEntry(id: string): Promise<JournalEntry> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.generalLedger.voidJournalEntry !== 'function') {
      throw new Error('This engine build does not expose journal entry voiding');
    }
    return commerce.generalLedger.voidJournalEntry(id);
  },

  async listPeriods(): Promise<GlPeriod[]> {
    const commerce = await getCommerceEngine();
    // Not every engine build exposes period listing yet; degrade to an
    // empty list so the close page can explain rather than crash.
    if (typeof commerce.generalLedger.listPeriods !== 'function') {
      return [];
    }
    return commerce.generalLedger.listPeriods();
  },

  async closeMonth(periodId: string, options?: CloseMonthOptions): Promise<CloseMonthReport> {
    const commerce = await getCommerceEngine();
    return commerce.generalLedger.closeMonth(periodId, options);
  },
};

export const accountsPayableApi = {
  async listBills(): Promise<Bill[]> {
    const commerce = await getCommerceEngine();
    return commerce.accountsPayable.listBills();
  },

  async getAgingSummary(): Promise<ApAgingSummary> {
    const commerce = await getCommerceEngine();
    return commerce.accountsPayable.getAgingSummary();
  },
};

export const accountsReceivableApi = {
  async getAgingSummary(): Promise<ArAgingSummary> {
    const commerce = await getCommerceEngine();
    return commerce.accountsReceivable.getAgingSummary();
  },

  /**
   * Days Sales Outstanding over the trailing `days` window. Not every engine
   * build exposes DSO yet; degrade to `null` so the page can hide the stat
   * rather than crash.
   */
  async getDso(days: number): Promise<string | number | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.accountsReceivable.getDso !== 'function') {
      return null;
    }
    return commerce.accountsReceivable.getDso(days);
  },

  async listInvoices(): Promise<Invoice[]> {
    const commerce = await getCommerceEngine();
    return commerce.invoices.list();
  },
};

export const fixedAssetsApi = {
  async list(filter?: FixedAssetFilter): Promise<FixedAsset[]> {
    const commerce = await getCommerceEngine();
    return commerce.fixedAssets.list(filter);
  },

  async get(assetId: string): Promise<FixedAsset | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fixedAssets.get === 'function') {
      return commerce.fixedAssets.get(assetId);
    }
    const assets = await commerce.fixedAssets.list();
    return assets.find((asset) => asset.id === assetId) ?? null;
  },

  async create(input: CreateFixedAssetInput): Promise<FixedAsset> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fixedAssets.create !== 'function') {
      throw new Error('This engine build does not expose fixed asset creation');
    }
    return commerce.fixedAssets.create(input);
  },

  async placeInService(assetId: string, date: string): Promise<FixedAsset> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fixedAssets.placeInService !== 'function') {
      throw new Error('This engine build does not expose placing fixed assets in service');
    }
    return commerce.fixedAssets.placeInService(assetId, date);
  },

  async generateSchedule(assetId: string): Promise<DepreciationSchedule> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fixedAssets.generateSchedule !== 'function') {
      throw new Error('This engine build does not expose depreciation schedule generation');
    }
    return commerce.fixedAssets.generateSchedule(assetId);
  },

  async getSchedule(assetId: string): Promise<DepreciationSchedule | null> {
    const commerce = await getCommerceEngine();
    return commerce.fixedAssets.getSchedule(assetId);
  },

  async postDepreciation(assetId: string, periods: number): Promise<FixedAsset> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fixedAssets.postDepreciation !== 'function') {
      throw new Error('This engine build does not expose posting fixed asset depreciation');
    }
    return commerce.fixedAssets.postDepreciation(assetId, periods);
  },

  async dispose(
    assetId: string,
    proceeds: string,
    date?: string | null,
    notes?: string | null,
  ): Promise<FixedAsset> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fixedAssets.dispose !== 'function') {
      throw new Error('This engine build does not expose fixed asset disposal');
    }
    return commerce.fixedAssets.dispose(assetId, proceeds, date, notes);
  },

  async writeOff(
    assetId: string,
    date?: string | null,
    notes?: string | null,
  ): Promise<FixedAsset> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fixedAssets.writeOff !== 'function') {
      throw new Error('This engine build does not expose fixed asset write-off');
    }
    return commerce.fixedAssets.writeOff(assetId, date, notes);
  },
};

export const revenueRecognitionApi = {
  async listContracts(filter?: RevenueContractFilter): Promise<RevenueContract[]> {
    const commerce = await getCommerceEngine();
    return commerce.revenueRecognition.listContracts(filter);
  },

  async getSchedule(obligationId: string): Promise<RevenueSchedule | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.revenueRecognition.getSchedule !== 'function') {
      return null;
    }
    return commerce.revenueRecognition.getSchedule(obligationId);
  },

  async generateSchedule(obligationId: string): Promise<RevenueSchedule> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.revenueRecognition.generateSchedule !== 'function') {
      throw new Error('This engine build does not expose revenue schedule generation');
    }
    return commerce.revenueRecognition.generateSchedule(obligationId);
  },

  async recognize(obligationId: string, through: string): Promise<RevenueSchedule> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.revenueRecognition.recognize !== 'function') {
      throw new Error('This engine build does not expose revenue recognition');
    }
    return commerce.revenueRecognition.recognize(obligationId, through);
  },
};

export const ediDocumentsApi = {
  /**
   * List EDI documents. Older engine builds do not expose the EDI surface;
   * degrade to an empty list so the operations page can explain rather
   * than crash.
   */
  async list(filter?: EdiDocumentFilter): Promise<EdiDocument[]> {
    const commerce = await getCommerceEngine();
    if (!commerce.ediDocuments || typeof commerce.ediDocuments.list !== 'function') {
      return [];
    }
    return commerce.ediDocuments.list(filter);
  },

  async get(id: string): Promise<EdiDocument | null> {
    const commerce = await getCommerceEngine();
    if (!commerce.ediDocuments || typeof commerce.ediDocuments.get !== 'function') {
      return null;
    }
    return commerce.ediDocuments.get(id);
  },

  async create(input: CreateEdiDocumentInput): Promise<EdiDocument> {
    const commerce = await getCommerceEngine();
    if (!commerce.ediDocuments || typeof commerce.ediDocuments.create !== 'function') {
      throw new Error('This engine build does not expose ediDocuments.create');
    }
    return commerce.ediDocuments.create(input);
  },

  async setStatus(
    id: string,
    status: EdiStatus,
    errorMessage?: string | null,
  ): Promise<EdiDocument> {
    const commerce = await getCommerceEngine();
    if (!commerce.ediDocuments || typeof commerce.ediDocuments.setStatus !== 'function') {
      throw new Error('This engine build does not expose ediDocuments.setStatus');
    }
    return commerce.ediDocuments.setStatus(id, status, errorMessage);
  },

  /**
   * Aggregate counts by status and document type. Uses the engine's summary
   * accessor when present, otherwise computes from the document list.
   */
  async summary(): Promise<EdiSummary> {
    const commerce = await getCommerceEngine();
    if (!commerce.ediDocuments) {
      return summarizeEdiDocuments([]);
    }
    if (typeof commerce.ediDocuments.summary === 'function') {
      return commerce.ediDocuments.summary();
    }
    return summarizeEdiDocuments(await commerce.ediDocuments.list());
  },
};

// ============================================================================
// Operations domains (purchasing, warehouse, manufacturing) — read-only
//
// Types mirror the napi binding outputs in bindings/node/index.d.ts. Amounts
// are passed through untouched; formatting is display-only in components.
// ============================================================================

/** A purchase order header (`commerce.purchaseOrders.list`). */
export interface PurchaseOrder {
  id: string;
  poNumber: string;
  supplierId: string;
  currency?: string;
  status: string;
  subtotal: number;
  subtotalExact?: string;
  total: number;
  totalExact?: string;
  createdAt: string;
  updatedAt: string;
}

/** Input for creating a supplier (`commerce.purchaseOrders.createSupplier`). */
export interface CreateSupplierInput {
  name: string;
  supplierCode?: string;
  email?: string;
  phone?: string;
}

/** Exact-decimal line item input for creating a purchase order. */
export interface CreatePurchaseOrderItemInput {
  sku: string;
  name: string;
  quantity: number;
  unitCostExact: string;
}

/** Input for creating a purchase order (`commerce.purchaseOrders.create`). */
export interface CreatePurchaseOrderInput {
  supplierId: string;
  items: CreatePurchaseOrderItemInput[];
  notes?: string;
  currency?: string;
}

/** A supplier record (`commerce.purchaseOrders.listSuppliers`). */
export interface Supplier {
  id: string;
  name: string;
  supplierCode?: string;
  email?: string;
  phone?: string;
  isActive: boolean;
  createdAt: string;
}

/** A warehouse (`commerce.warehouse.listWarehouses`). */
export interface WarehouseRecord {
  id: number;
  code: string;
  name: string;
  warehouseType: string;
  isActive: boolean;
  timezone?: string;
  createdAt: string;
}

/** Input for creating a warehouse (`commerce.warehouse.createWarehouse`). */
export interface CreateWarehouseInput {
  code: string;
  name: string;
  warehouseType?: string;
  timezone?: string;
}

/** A storage location inside a warehouse (`commerce.warehouse.listLocations`). */
export interface WarehouseLocation {
  id: number;
  warehouseId: number;
  code: string;
  locationType: string;
  zone?: string;
  aisle?: string;
  rack?: string;
  bin?: string;
  isActive: boolean;
  isPickable: boolean;
  isReceivable: boolean;
}

/** Input for creating a storage location (`commerce.warehouse.createLocation`). */
export interface CreateLocationInput {
  warehouseId: number;
  locationType: string;
  zone?: string;
  aisle?: string;
  rack?: string;
  bin?: string;
  isPickable?: boolean;
  isReceivable?: boolean;
}

/** One counted line on a cycle count. Quantities are exact decimal strings. */
export interface CycleCountLine {
  id: string;
  cycleCountId: string;
  sku: string;
  lotId?: string;
  expectedQuantity: string;
  countedQuantity?: string;
  variance?: string;
}

/** Input line for creating a cycle count. */
export interface CreateCycleCountLineInput {
  sku: string;
  lotId?: string;
}

/** Input for creating a cycle count (`commerce.cycleCounts.create`). */
export interface CreateCycleCountInput {
  warehouseId: number;
  locationId?: number;
  scheduledDate?: string;
  countedBy?: string;
  lines: CreateCycleCountLineInput[];
}

/** Input line for recording physical cycle count quantities. */
export interface RecordCycleCountLineInput {
  sku: string;
  lotId?: string;
  countedQuantity: string;
}

/** A cycle count (`commerce.cycleCounts.list`). */
export interface CycleCount {
  id: string;
  warehouseId: number;
  locationId?: number;
  /** draft, in_progress, completed, cancelled */
  status: string;
  scheduledDate?: string;
  countedBy?: string;
  lines: CycleCountLine[];
  createdAt: string;
  updatedAt: string;
  completedAt?: string;
}

/** Filter accepted by `commerce.cycleCounts.list`. */
export interface CycleCountFilter {
  warehouseId?: number;
  status?: string;
  limit?: number;
  offset?: number;
}

/** Input for creating a manufacturing work order (`commerce.workOrders.create`). */
export interface WorkOrderStockInput {
  sourceLocationId: number;
  outputLocationId: number;
  outputSku: string;
}

export interface CreateWorkOrderInput {
  productId: string;
  bomId?: string;
  quantityToBuildExact: string;
  priority?: string;
  notes?: string;
  stock?: WorkOrderStockInput;
}

/** A manufacturing work order (`commerce.workOrders.list`). */
export interface WorkOrder {
  id: string;
  workOrderNumber: string;
  productId: string;
  bomId?: string;
  status: string;
  priority: string;
  quantityToBuild: number;
  quantityToBuildExact?: string;
  quantityCompleted: number;
  quantityCompletedExact?: string;
  version: number;
  createdAt: string;
  updatedAt: string;
}

/** Input for creating a quality inspection (`commerce.quality.createInspection`). */
export interface CreateInspectionInput {
  inspectionType: string;
  referenceType: string;
  referenceId: string;
  assignedTo?: string;
  notes?: string;
}

/** A quality inspection (`commerce.quality.listInspections`). */
export interface QualityInspection {
  id: string;
  inspectionNumber: string;
  inspectionType: string;
  referenceType: string;
  referenceId: string;
  status: string;
  createdAt: string;
  updatedAt: string;
}

/** Input for creating a non-conformance report (`commerce.quality.createNcr`). */
export interface CreateNcrInput {
  source: string;
  severity: string;
  sku: string;
  quantityAffected: number;
  description: string;
  lotNumber?: string;
  locationId?: number;
}

/** Input for updating a non-conformance report (`commerce.quality.updateNcr`). */
export interface UpdateNcrInput {
  status?: string;
  severity?: string;
  rootCause?: string;
  correctiveAction?: string;
  preventiveAction?: string;
  disposition?: string;
  dispositionQuantityExact?: string;
  assignedTo?: string;
}

/** A non-conformance report (`commerce.quality.listNcrs`). */
export interface NonConformanceReport {
  id: string;
  ncrNumber: string;
  source: string;
  severity: string;
  sku: string;
  quantityAffected: number;
  status: string;
  description: string;
  disposition?: string;
  dispositionQuantityExact?: string;
  rootCause?: string;
  correctiveAction?: string;
  createdAt: string;
  closedAt?: string;
}

/** Input for creating a fulfillment wave (`commerce.fulfillment.createWave`). */
export interface CreateWaveInput {
  warehouseId: number;
  orderIds: string[];
  priority?: number;
  notes?: string;
}

/** A fulfillment wave (`commerce.fulfillment.listWaves`). */
export interface Wave {
  id: string;
  waveNumber: string;
  warehouseId: number;
  orderCount: number;
  /** created, released, picking, completed, cancelled */
  status: string;
  createdAt: string;
}

/** A pick task (`commerce.fulfillment.listPicks`). */
export interface PickTask {
  id: string;
  waveId?: string;
  orderId: string;
  sku: string;
  quantityRequested: number;
  quantityPicked: number;
  /** pending, assigned, in_progress, picked, cancelled */
  status: string;
  sourceLocationId: number;
  assignedTo?: string;
}

/** Input for creating a lot (`commerce.lots.create`). */
export interface CreateLotInput {
  lotNumber?: string;
  sku: string;
  quantityProduced: number;
  productionDate?: string;
  expirationDate?: string;
  supplierLotNumber?: string;
  initialLocationId?: number;
}

/** A production/inventory lot (`commerce.lots.list`). */
export interface Lot {
  id: string;
  lotNumber: string;
  sku: string;
  quantityProduced: number;
  quantityAvailable: number;
  quantityReserved: number;
  /** active, quarantined, expired, consumed */
  status: string;
  productionDate?: string;
  expirationDate?: string;
  createdAt: string;
}

/** Input for creating a serial number (`commerce.serials.create`). */
export interface CreateSerialInput {
  serial?: string;
  sku: string;
  lotNumber?: string;
  manufacturedAt?: string;
}

/** A serial number (`commerce.serials.list`). */
export interface SerialNumber {
  id: string;
  serial: string;
  sku: string;
  lotId?: string;
  /** available, allocated, sold, quarantined */
  status: string;
  ownerId?: string;
  locationId?: number;
  createdAt: string;
}

/** Expected line item input for creating a receipt. */
export interface CreateReceiptItemInput {
  sku: string;
  description?: string;
  expectedQuantityExact: string;
  unitCostExact?: string;
  lotNumber?: string;
}

/** Input for creating an inbound receipt (`commerce.receiving.createReceipt`). */
export interface CreateReceiptInput {
  receiptType: string;
  warehouseId: number;
  purchaseOrderId?: string;
  supplierId?: string;
  carrier?: string;
  trackingNumber?: string;
  items?: CreateReceiptItemInput[];
}

/** An inbound receipt (`commerce.receiving.listReceipts`). */
export interface Receipt {
  id: string;
  receiptNumber: string;
  receiptType: string;
  warehouseId: number;
  /** pending, receiving, completed, cancelled */
  status: string;
  carrier?: string;
  trackingNumber?: string;
  createdAt: string;
}

type MockOperationsData = {
  waves: Wave[];
  picks: PickTask[];
  lots: Lot[];
  serials: SerialNumber[];
  receipts: Receipt[];
  purchaseOrders: PurchaseOrder[];
  suppliers: Supplier[];
  warehouses: WarehouseRecord[];
  locations: WarehouseLocation[];
  cycleCounts: CycleCount[];
  workOrders: WorkOrder[];
  inspections: QualityInspection[];
  ncrs: NonConformanceReport[];
};

let mockOperationsCache: MockOperationsData | null = null;

function buildMockOperationsData(): MockOperationsData {
  const supplierSpecs: [string, string, string, boolean][] = [
    ['Northwind Components', 'SUP-NWC', 'orders@northwind.example', true],
    ['Globex Packaging', 'SUP-GLX', 'ap@globex.example', true],
    ['Initech Electronics', 'SUP-INI', 'sales@initech.example', true],
    ['Acme Raw Materials', 'SUP-ACM', 'hello@acme.example', true],
    ['Umbrella Logistics', 'SUP-UMB', 'ops@umbrella.example', false],
  ];
  const suppliers = supplierSpecs.map(
    ([name, supplierCode, email, isActive], index) =>
      ({
        id: `sup_${100 + index}`,
        name,
        supplierCode,
        email,
        phone: `+1-555-01${(10 + index).toString().padStart(2, '0')}`,
        isActive,
        createdAt: formatMockDate(-300 + index * 12, index % 9),
      }) satisfies Supplier,
  );

  const poStatuses = ['draft', 'submitted', 'approved', 'sent', 'received', 'cancelled'];
  const purchaseOrders = Array.from({ length: 20 }, (_, index) => {
    const subtotal = roundCurrency(750 + deterministicNumber(index + 2101, 0, 9400));
    const createdAt = formatMockDate(-(index * 3) - 1, index % 11);
    return {
      id: `po_${7000 + index}`,
      poNumber: `PO-${7000 + index}`,
      supplierId: suppliers[index % suppliers.length].id,
      status: poStatuses[index % poStatuses.length],
      subtotal,
      total: roundCurrency(subtotal * 1.07),
      createdAt,
      updatedAt: createdAt,
    } satisfies PurchaseOrder;
  });

  const warehouseSpecs: [string, string, string][] = [
    ['WH-MAIN', 'Reno Distribution Center', 'distribution'],
    ['WH-EAST', 'Columbus Fulfillment', 'fulfillment'],
    ['WH-MFG', 'Fremont Manufacturing', 'manufacturing'],
  ];
  const warehouses = warehouseSpecs.map(
    ([code, name, warehouseType], index) =>
      ({
        id: index + 1,
        code,
        name,
        warehouseType,
        isActive: true,
        timezone: index === 1 ? 'America/New_York' : 'America/Los_Angeles',
        createdAt: formatMockDate(-500 + index * 40, index % 7),
      }) satisfies WarehouseRecord,
  );

  const locationTypes = ['bin', 'bulk', 'staging', 'receiving'];
  const locations: WarehouseLocation[] = [];
  let locationId = 0;
  for (const warehouse of warehouses) {
    for (let index = 0; index < 8; index += 1) {
      locationId += 1;
      const zone = String.fromCharCode(65 + (index % 3));
      const aisle = `${1 + (index % 4)}`;
      const rack = `${1 + (index % 2)}`;
      const bin = (index + 1).toString().padStart(2, '0');
      const locationType = locationTypes[index % locationTypes.length];
      locations.push({
        id: locationId,
        warehouseId: warehouse.id,
        code: `${warehouse.code}-${zone}${aisle}-${rack}${bin}`,
        locationType,
        zone,
        aisle,
        rack,
        bin,
        isActive: true,
        isPickable: locationType !== 'receiving',
        isReceivable: locationType === 'receiving' || locationType === 'staging',
      });
    }
  }

  const cycleCountStatuses = ['draft', 'in_progress', 'completed', 'completed', 'cancelled'];
  const cycleCounts = Array.from({ length: 12 }, (_, index) => {
    const status = cycleCountStatuses[index % cycleCountStatuses.length];
    const warehouse = warehouses[index % warehouses.length];
    const createdAt = formatMockDate(-(index * 5) - 2, index % 10);
    const id = `cc_${8000 + index}`;
    const lines: CycleCountLine[] = Array.from({ length: 3 }, (_, line) => {
      const expected = 40 + deterministicNumber(index * 10 + line + 2201, 0, 160);
      const counted = status === 'completed' ? expected - (line === 1 ? 2 : 0) : undefined;
      return {
        id: `${id}_line_${line + 1}`,
        cycleCountId: id,
        sku: `SKU-${1000 + ((index * 3 + line) % 40)}`,
        expectedQuantity: expected.toFixed(2),
        countedQuantity: counted === undefined ? undefined : counted.toFixed(2),
        variance: counted === undefined ? undefined : (counted - expected).toFixed(2),
      };
    });
    return {
      id,
      warehouseId: warehouse.id,
      locationId: locations[index % locations.length].id,
      status,
      scheduledDate: toDateKey(createdAt),
      countedBy: status === 'draft' ? undefined : `operator_${1 + (index % 3)}`,
      lines,
      createdAt,
      updatedAt: createdAt,
      completedAt:
        status === 'completed' ? formatMockDate(-(index * 5) - 1, index % 10) : undefined,
    } satisfies CycleCount;
  });

  const workOrderStatuses = ['draft', 'released', 'in_progress', 'completed', 'cancelled'];
  const priorities = ['low', 'normal', 'high', 'urgent'];
  const workOrders = Array.from({ length: 16 }, (_, index) => {
    const status = workOrderStatuses[index % workOrderStatuses.length];
    const quantityToBuild = 25 + deterministicNumber(index + 2301, 0, 475);
    const quantityCompleted =
      status === 'completed'
        ? quantityToBuild
        : status === 'in_progress'
          ? Math.floor(quantityToBuild / 2)
          : 0;
    const createdAt = formatMockDate(-(index * 4) - 1, index % 12);
    return {
      id: `wo_${9000 + index}`,
      workOrderNumber: `WO-${9000 + index}`,
      productId: `prod_${200 + (index % 8)}`,
      bomId: `bom_${300 + (index % 5)}`,
      status,
      priority: priorities[index % priorities.length],
      quantityToBuild,
      quantityCompleted,
      version: 1,
      createdAt,
      updatedAt: createdAt,
    } satisfies WorkOrder;
  });

  const inspectionTypes = ['incoming', 'in_process', 'final', 'return'];
  const inspectionStatuses = ['pending', 'in_progress', 'passed', 'failed'];
  const inspections = Array.from({ length: 14 }, (_, index) => {
    const createdAt = formatMockDate(-(index * 3) - 1, index % 9);
    return {
      id: `insp_${9500 + index}`,
      inspectionNumber: `QI-${9500 + index}`,
      inspectionType: inspectionTypes[index % inspectionTypes.length],
      referenceType: index % 2 === 0 ? 'work_order' : 'purchase_order',
      referenceId: index % 2 === 0 ? `wo_${9000 + (index % 16)}` : `po_${7000 + (index % 20)}`,
      status: inspectionStatuses[index % inspectionStatuses.length],
      createdAt,
      updatedAt: createdAt,
    } satisfies QualityInspection;
  });

  const severities = ['minor', 'major', 'critical'];
  const ncrStatuses = ['open', 'under_review', 'closed'];
  const ncrs = Array.from(
    { length: 9 },
    (_, index) =>
      ({
        id: `ncr_${9700 + index}`,
        ncrNumber: `NCR-${9700 + index}`,
        source: index % 2 === 0 ? 'inspection' : 'customer_return',
        severity: severities[index % severities.length],
        sku: `SKU-${1000 + (index % 40)}`,
        quantityAffected: 1 + deterministicNumber(index + 2401, 0, 60),
        status: ncrStatuses[index % ncrStatuses.length],
        description: 'Dimensional tolerance out of spec on inbound lot',
        createdAt: formatMockDate(-(index * 6) - 2, index % 8),
      }) satisfies NonConformanceReport,
  );

  const waveStatuses = ['created', 'released', 'picking', 'completed', 'cancelled'];
  const waves = Array.from(
    { length: 10 },
    (_, index) =>
      ({
        id: `wave_${4000 + index}`,
        waveNumber: `WAVE-${4000 + index}`,
        warehouseId: warehouses[index % warehouses.length].id,
        orderCount: 3 + deterministicNumber(index + 2501, 0, 22),
        status: waveStatuses[index % waveStatuses.length],
        createdAt: formatMockDate(-(index * 2) - 1, index % 10),
      }) satisfies Wave,
  );

  const pickStatuses = ['pending', 'assigned', 'in_progress', 'picked', 'cancelled'];
  const picks = Array.from({ length: 24 }, (_, index) => {
    const status = pickStatuses[index % pickStatuses.length];
    const quantityRequested = 1 + deterministicNumber(index + 2601, 0, 24);
    const quantityPicked =
      status === 'picked'
        ? quantityRequested
        : status === 'in_progress'
          ? Math.floor(quantityRequested / 2)
          : 0;
    return {
      id: `pick_${5000 + index}`,
      waveId: waves[index % waves.length].id,
      orderId: `ord_${6000 + (index % 18)}`,
      sku: `SKU-${1000 + (index % 40)}`,
      quantityRequested,
      quantityPicked,
      status,
      sourceLocationId: locations[index % locations.length].id,
      assignedTo: status === 'pending' ? undefined : `picker_${1 + (index % 4)}`,
    } satisfies PickTask;
  });

  const lotStatuses = ['active', 'active', 'quarantined', 'expired', 'consumed'];
  const lots = Array.from({ length: 18 }, (_, index) => {
    const status = lotStatuses[index % lotStatuses.length];
    const quantityProduced = 100 + deterministicNumber(index + 2701, 0, 900);
    const quantityReserved = deterministicNumber(index + 2801, 0, 40);
    // Spread expirations across expired / near-expiry / far-out buckets.
    const expiryOffset = status === 'expired' ? -(5 + (index % 20)) : (index % 6) * 9 + 2;
    const createdAt = formatMockDate(-(index * 7) - 3, index % 11);
    return {
      id: `lot_${3000 + index}`,
      lotNumber: `LOT-${3000 + index}`,
      sku: `SKU-${1000 + (index % 40)}`,
      quantityProduced,
      quantityAvailable:
        status === 'consumed' ? 0 : Math.max(0, quantityProduced - quantityReserved),
      quantityReserved: status === 'consumed' ? 0 : quantityReserved,
      status,
      productionDate: toDateKey(createdAt),
      expirationDate: toDateKey(formatMockDate(expiryOffset)),
      createdAt,
    } satisfies Lot;
  });

  const serialStatuses = ['available', 'allocated', 'sold', 'quarantined'];
  const serials = Array.from({ length: 20 }, (_, index) => {
    const status = serialStatuses[index % serialStatuses.length];
    return {
      id: `ser_${2000 + index}`,
      serial: `SN-${(2000 + index).toString().padStart(8, '0')}`,
      sku: `SKU-${1000 + (index % 40)}`,
      lotId: lots[index % lots.length].id,
      status,
      ownerId: status === 'sold' ? `cus_${400 + (index % 12)}` : undefined,
      locationId: status === 'sold' ? undefined : locations[index % locations.length].id,
      createdAt: formatMockDate(-(index * 4) - 2, index % 9),
    } satisfies SerialNumber;
  });

  const receiptStatuses = ['pending', 'receiving', 'completed', 'completed', 'cancelled'];
  const receiptTypes = ['purchase_order', 'return', 'transfer'];
  const carriers = ['UPS', 'FedEx', 'DHL'];
  const receipts = Array.from(
    { length: 12 },
    (_, index) =>
      ({
        id: `rcpt_${1500 + index}`,
        receiptNumber: `RCV-${1500 + index}`,
        receiptType: receiptTypes[index % receiptTypes.length],
        warehouseId: warehouses[index % warehouses.length].id,
        status: receiptStatuses[index % receiptStatuses.length],
        carrier: carriers[index % carriers.length],
        trackingNumber: `1Z${(90000 + index * 137).toString()}`,
        createdAt: formatMockDate(-(index * 3) - 1, index % 8),
      }) satisfies Receipt,
  );

  return {
    waves,
    picks,
    lots,
    serials,
    receipts,
    purchaseOrders,
    suppliers,
    warehouses,
    locations,
    cycleCounts,
    workOrders,
    inspections,
    ncrs,
  };
}

function getMockOperationsData(): MockOperationsData {
  if (!mockOperationsCache) {
    mockOperationsCache = buildMockOperationsData();
  }
  return mockOperationsCache;
}

/**
 * Mock implementations of the operations engine sections. Split out so the
 * mock engine factory stays readable.
 */
function createMockOperationsSections(): Pick<
  CommerceEngine,
  | 'purchaseOrders'
  | 'warehouse'
  | 'cycleCounts'
  | 'workOrders'
  | 'quality'
  | 'fulfillment'
  | 'lots'
  | 'serials'
  | 'receiving'
> {
  return {
    purchaseOrders: {
      list: async () => getMockOperationsData().purchaseOrders,
      get: async (id: string) =>
        getMockOperationsData().purchaseOrders.find((po) => po.id === id) || null,
      listSuppliers: async () => getMockOperationsData().suppliers,
      createSupplier: async (input: CreateSupplierInput) => {
        const data = getMockOperationsData();
        const now = new Date().toISOString();
        const supplier: Supplier = {
          id: `sup_${Date.now()}_${data.suppliers.length + 1}`,
          name: input.name,
          supplierCode: input.supplierCode || `SUP-${data.suppliers.length + 100}`,
          email: input.email,
          phone: input.phone,
          isActive: true,
          createdAt: now,
        };
        data.suppliers.unshift(supplier);
        return supplier;
      },
      create: async (input: CreatePurchaseOrderInput) => {
        const data = getMockOperationsData();
        const now = new Date().toISOString();
        const totalExact = input.items.reduce(
          (sum, item) => addDecimal(sum, multiplyDecimal(item.quantity, item.unitCostExact)),
          '0.00',
        );
        const total = Number(totalExact);
        const po: PurchaseOrder = {
          id: `po_${Date.now()}_${data.purchaseOrders.length + 1}`,
          poNumber: `PO-${7100 + data.purchaseOrders.length}`,
          supplierId: input.supplierId,
          currency: input.currency || 'USD',
          status: 'draft',
          subtotal: total,
          subtotalExact: totalExact,
          total,
          totalExact,
          createdAt: now,
          updatedAt: now,
        };
        data.purchaseOrders.unshift(po);
        return po;
      },
      submit: async (id: string) => {
        const po = getMockOperationsData().purchaseOrders.find((item) => item.id === id);
        if (!po) throw new Error(`Purchase order not found: ${id}`);
        po.status = 'pending_approval';
        po.updatedAt = new Date().toISOString();
        return po;
      },
      approve: async (id: string, _approvedBy: string) => {
        const po = getMockOperationsData().purchaseOrders.find((item) => item.id === id);
        if (!po) throw new Error(`Purchase order not found: ${id}`);
        po.status = 'approved';
        po.updatedAt = new Date().toISOString();
        return po;
      },
      send: async (id: string) => {
        const po = getMockOperationsData().purchaseOrders.find((item) => item.id === id);
        if (!po) throw new Error(`Purchase order not found: ${id}`);
        po.status = 'sent';
        po.updatedAt = new Date().toISOString();
        return po;
      },
      cancel: async (id: string) => {
        const po = getMockOperationsData().purchaseOrders.find((item) => item.id === id);
        if (!po) throw new Error(`Purchase order not found: ${id}`);
        po.status = 'cancelled';
        po.updatedAt = new Date().toISOString();
        return po;
      },
    },
    warehouse: {
      listWarehouses: async () => getMockOperationsData().warehouses,
      listLocations: async (warehouseId?: number) => {
        const { locations } = getMockOperationsData();
        return warehouseId === undefined
          ? locations
          : locations.filter((location) => location.warehouseId === warehouseId);
      },
      createWarehouse: async (input: CreateWarehouseInput) => {
        const data = getMockOperationsData();
        const nextId = data.warehouses.reduce((max, item) => Math.max(max, item.id), 0) + 1;
        const warehouse: WarehouseRecord = {
          id: nextId,
          code: input.code,
          name: input.name,
          warehouseType: input.warehouseType || 'distribution',
          isActive: true,
          timezone: input.timezone,
          createdAt: new Date().toISOString(),
        };
        data.warehouses.unshift(warehouse);
        return warehouse;
      },
      createLocation: async (input: CreateLocationInput) => {
        const data = getMockOperationsData();
        const nextId = data.locations.reduce((max, item) => Math.max(max, item.id), 0) + 1;
        const wh = data.warehouses.find((item) => item.id === input.warehouseId);
        const prefix = wh?.code || `WH-${input.warehouseId}`;
        const codeParts = [input.zone, input.aisle, input.rack, input.bin].filter(Boolean);
        const location: WarehouseLocation = {
          id: nextId,
          warehouseId: input.warehouseId,
          code:
            codeParts.length > 0 ? `${prefix}-${codeParts.join('-')}` : `${prefix}-LOC-${nextId}`,
          locationType: input.locationType,
          zone: input.zone,
          aisle: input.aisle,
          rack: input.rack,
          bin: input.bin,
          isActive: true,
          isPickable: input.isPickable ?? input.locationType !== 'receiving',
          isReceivable:
            input.isReceivable ??
            (input.locationType === 'receiving' || input.locationType === 'staging'),
        };
        data.locations.unshift(location);
        return location;
      },
    },
    cycleCounts: {
      list: async (filter?: CycleCountFilter) => {
        let counts = getMockOperationsData().cycleCounts;
        if (filter?.warehouseId !== undefined) {
          counts = counts.filter((count) => count.warehouseId === filter.warehouseId);
        }
        if (filter?.status) {
          counts = counts.filter((count) => count.status === filter.status);
        }
        const offset = filter?.offset || 0;
        const limit = filter?.limit;
        return counts.slice(offset, limit === undefined ? undefined : offset + limit);
      },
      get: async (id: string) =>
        getMockOperationsData().cycleCounts.find((count) => count.id === id) || null,
      create: async (input: CreateCycleCountInput) => {
        const data = getMockOperationsData();
        const now = new Date().toISOString();
        const id = `cc_${Date.now()}_${data.cycleCounts.length + 1}`;
        const count: CycleCount = {
          id,
          warehouseId: input.warehouseId,
          locationId: input.locationId,
          status: 'draft',
          scheduledDate: input.scheduledDate,
          countedBy: input.countedBy,
          lines: input.lines.map((line, index) => ({
            id: `${id}_line_${index + 1}`,
            cycleCountId: id,
            sku: line.sku,
            lotId: line.lotId,
            expectedQuantity: '0.00',
          })),
          createdAt: now,
          updatedAt: now,
        };
        data.cycleCounts.unshift(count);
        return count;
      },
      start: async (id: string) => {
        const count = getMockOperationsData().cycleCounts.find((item) => item.id === id);
        if (!count) throw new Error(`Cycle count not found: ${id}`);
        count.status = 'in_progress';
        count.updatedAt = new Date().toISOString();
        return count;
      },
      recordCounts: async (id: string, records: RecordCycleCountLineInput[]) => {
        const count = getMockOperationsData().cycleCounts.find((item) => item.id === id);
        if (!count) throw new Error(`Cycle count not found: ${id}`);
        for (const rec of records) {
          const line = count.lines.find((item) => item.sku === rec.sku);
          if (line) {
            line.countedQuantity = rec.countedQuantity;
          }
        }
        count.updatedAt = new Date().toISOString();
        return count;
      },
      complete: async (id: string) => {
        const count = getMockOperationsData().cycleCounts.find((item) => item.id === id);
        if (!count) throw new Error(`Cycle count not found: ${id}`);
        const now = new Date().toISOString();
        count.status = 'completed';
        count.updatedAt = now;
        count.completedAt = now;
        return count;
      },
      cancel: async (id: string) => {
        const count = getMockOperationsData().cycleCounts.find((item) => item.id === id);
        if (!count) throw new Error(`Cycle count not found: ${id}`);
        count.status = 'cancelled';
        count.updatedAt = new Date().toISOString();
        return count;
      },
    },
    workOrders: {
      list: async () => getMockOperationsData().workOrders,
      get: async (id: string) =>
        getMockOperationsData().workOrders.find((order) => order.id === id) || null,
      create: async (input: CreateWorkOrderInput) => {
        const data = getMockOperationsData();
        const now = new Date().toISOString();
        const qtyNum = Number(input.quantityToBuildExact);
        const order: WorkOrder = {
          id: `wo_${Date.now()}_${data.workOrders.length + 1}`,
          workOrderNumber: `WO-${9100 + data.workOrders.length}`,
          productId: input.productId,
          bomId: input.bomId,
          status: 'planned',
          priority: input.priority || 'normal',
          quantityToBuild: Number.isFinite(qtyNum) ? qtyNum : 0,
          quantityToBuildExact: input.quantityToBuildExact,
          quantityCompleted: 0,
          quantityCompletedExact: '0',
          version: 1,
          createdAt: now,
          updatedAt: now,
        };
        data.workOrders.unshift(order);
        return order;
      },
      start: async (id: string) => {
        const order = getMockOperationsData().workOrders.find((item) => item.id === id);
        if (!order) throw new Error(`Work order not found: ${id}`);
        order.status = 'in_progress';
        order.updatedAt = new Date().toISOString();
        return order;
      },
      completeExact: async (id: string, quantityCompleted: string) => {
        const order = getMockOperationsData().workOrders.find((item) => item.id === id);
        if (!order) throw new Error(`Work order not found: ${id}`);
        const completedNum = Number(quantityCompleted);
        order.quantityCompleted = Number.isFinite(completedNum)
          ? completedNum
          : order.quantityToBuild;
        order.quantityCompletedExact = quantityCompleted;
        order.status = 'completed';
        order.updatedAt = new Date().toISOString();
        return order;
      },
      cancel: async (id: string) => {
        const order = getMockOperationsData().workOrders.find((item) => item.id === id);
        if (!order) throw new Error(`Work order not found: ${id}`);
        order.status = 'cancelled';
        order.updatedAt = new Date().toISOString();
        return order;
      },
    },
    quality: {
      listInspections: async () => getMockOperationsData().inspections,
      getInspection: async (id: string) =>
        getMockOperationsData().inspections.find((insp) => insp.id === id) || null,
      createInspection: async (input: CreateInspectionInput) => {
        const data = getMockOperationsData();
        const now = new Date().toISOString();
        const insp: QualityInspection = {
          id: `insp_${Date.now()}_${data.inspections.length + 1}`,
          inspectionNumber: `QI-${9600 + data.inspections.length}`,
          inspectionType: input.inspectionType,
          referenceType: input.referenceType,
          referenceId: input.referenceId,
          status: 'pending',
          createdAt: now,
          updatedAt: now,
        };
        data.inspections.unshift(insp);
        return insp;
      },
      startInspection: async (id: string) => {
        const insp = getMockOperationsData().inspections.find((item) => item.id === id);
        if (!insp) throw new Error(`Inspection not found: ${id}`);
        insp.status = 'in_progress';
        insp.updatedAt = new Date().toISOString();
        return insp;
      },
      completeInspection: async (id: string) => {
        const insp = getMockOperationsData().inspections.find((item) => item.id === id);
        if (!insp) throw new Error(`Inspection not found: ${id}`);
        insp.status = 'passed';
        insp.updatedAt = new Date().toISOString();
        return insp;
      },
      listNcrs: async () => getMockOperationsData().ncrs,
      getNcr: async (id: string) =>
        getMockOperationsData().ncrs.find((ncr) => ncr.id === id) || null,
      createNcr: async (input: CreateNcrInput) => {
        const data = getMockOperationsData();
        const ncr: NonConformanceReport = {
          id: `ncr_${Date.now()}_${data.ncrs.length + 1}`,
          ncrNumber: `NCR-${9800 + data.ncrs.length}`,
          source: input.source,
          severity: input.severity,
          sku: input.sku,
          quantityAffected: input.quantityAffected,
          status: 'open',
          description: input.description,
          createdAt: new Date().toISOString(),
        };
        data.ncrs.unshift(ncr);
        return ncr;
      },
      updateNcr: async (id: string, input: UpdateNcrInput) => {
        const ncr = getMockOperationsData().ncrs.find((item) => item.id === id);
        if (!ncr) throw new Error(`NCR not found: ${id}`);
        if (input.status) ncr.status = input.status;
        if (input.severity) ncr.severity = input.severity;
        if (input.disposition) ncr.disposition = input.disposition;
        if (input.dispositionQuantityExact)
          ncr.dispositionQuantityExact = input.dispositionQuantityExact;
        if (input.rootCause) ncr.rootCause = input.rootCause;
        if (input.correctiveAction) ncr.correctiveAction = input.correctiveAction;
        return ncr;
      },
      closeNcr: async (id: string) => {
        const ncr = getMockOperationsData().ncrs.find((item) => item.id === id);
        if (!ncr) throw new Error(`NCR not found: ${id}`);
        ncr.status = 'closed';
        ncr.closedAt = new Date().toISOString();
        return ncr;
      },
    },
    fulfillment: {
      listWaves: async () => getMockOperationsData().waves,
      listPicks: async () => getMockOperationsData().picks,
      createWave: async (input: CreateWaveInput) => {
        const data = getMockOperationsData();
        const wave: Wave = {
          id: `wave_${Date.now()}_${data.waves.length + 1}`,
          waveNumber: `WAVE-${4100 + data.waves.length}`,
          warehouseId: input.warehouseId,
          orderCount: input.orderIds.length,
          status: 'draft',
          createdAt: new Date().toISOString(),
        };
        data.waves.unshift(wave);
        return wave;
      },
      getWave: async (id: string) =>
        getMockOperationsData().waves.find((wave) => wave.id === id) || null,
      releaseWave: async (id: string) => {
        const wave = getMockOperationsData().waves.find((item) => item.id === id);
        if (!wave) throw new Error(`Wave not found: ${id}`);
        wave.status = 'released';
        return wave;
      },
      completeWave: async (id: string) => {
        const wave = getMockOperationsData().waves.find((item) => item.id === id);
        if (!wave) throw new Error(`Wave not found: ${id}`);
        wave.status = 'completed';
        return wave;
      },
      cancelWave: async (id: string) => {
        const wave = getMockOperationsData().waves.find((item) => item.id === id);
        if (!wave) throw new Error(`Wave not found: ${id}`);
        wave.status = 'cancelled';
        return wave;
      },
      getPick: async (id: string) =>
        getMockOperationsData().picks.find((pick) => pick.id === id) || null,
      assignPick: async (id: string, assignedTo: string) => {
        const pick = getMockOperationsData().picks.find((item) => item.id === id);
        if (!pick) throw new Error(`Pick task not found: ${id}`);
        pick.assignedTo = assignedTo;
        pick.status = 'assigned';
        return pick;
      },
      startPick: async (id: string) => {
        const pick = getMockOperationsData().picks.find((item) => item.id === id);
        if (!pick) throw new Error(`Pick task not found: ${id}`);
        pick.status = 'in_progress';
        return pick;
      },
      cancelPick: async (id: string) => {
        const pick = getMockOperationsData().picks.find((item) => item.id === id);
        if (!pick) throw new Error(`Pick task not found: ${id}`);
        pick.status = 'cancelled';
        return pick;
      },
    },
    lots: {
      list: async () => getMockOperationsData().lots,
      get: async (id: string) => getMockOperationsData().lots.find((lot) => lot.id === id) || null,
      create: async (input: CreateLotInput) => {
        const data = getMockOperationsData();
        const now = new Date().toISOString();
        const lot: Lot = {
          id: `lot_${Date.now()}_${data.lots.length + 1}`,
          lotNumber: input.lotNumber || `LOT-${3100 + data.lots.length}`,
          sku: input.sku,
          quantityProduced: input.quantityProduced,
          quantityAvailable: input.quantityProduced,
          quantityReserved: 0,
          status: 'active',
          productionDate: input.productionDate || now.slice(0, 10),
          expirationDate: input.expirationDate,
          createdAt: now,
        };
        data.lots.unshift(lot);
        return lot;
      },
      quarantine: async (id: string, _reason: string) => {
        const lot = getMockOperationsData().lots.find((item) => item.id === id);
        if (!lot) throw new Error(`Lot not found: ${id}`);
        lot.status = 'quarantined';
        return lot;
      },
      releaseQuarantine: async (id: string) => {
        const lot = getMockOperationsData().lots.find((item) => item.id === id);
        if (!lot) throw new Error(`Lot not found: ${id}`);
        lot.status = 'active';
        return lot;
      },
    },
    serials: {
      list: async () => getMockOperationsData().serials,
      get: async (id: string) =>
        getMockOperationsData().serials.find((serial) => serial.id === id) || null,
      create: async (input: CreateSerialInput) => {
        const data = getMockOperationsData();
        const matchedLot = input.lotNumber
          ? data.lots.find((item) => item.lotNumber === input.lotNumber)
          : undefined;
        const serial: SerialNumber = {
          id: `ser_${Date.now()}_${data.serials.length + 1}`,
          serial: input.serial || `SN-${(2100 + data.serials.length).toString().padStart(8, '0')}`,
          sku: input.sku,
          lotId: matchedLot?.id,
          status: 'available',
          createdAt: new Date().toISOString(),
        };
        data.serials.unshift(serial);
        return serial;
      },
      quarantine: async (id: string, _reason: string) => {
        const serial = getMockOperationsData().serials.find((item) => item.id === id);
        if (!serial) throw new Error(`Serial not found: ${id}`);
        serial.status = 'quarantined';
        return serial;
      },
    },
    receiving: {
      listReceipts: async () => getMockOperationsData().receipts,
      getReceipt: async (id: string) =>
        getMockOperationsData().receipts.find((receipt) => receipt.id === id) || null,
      createReceipt: async (input: CreateReceiptInput) => {
        const data = getMockOperationsData();
        const receipt: Receipt = {
          id: `rcpt_${Date.now()}_${data.receipts.length + 1}`,
          receiptNumber: `RCV-${1600 + data.receipts.length}`,
          receiptType: input.receiptType,
          warehouseId: input.warehouseId,
          status: 'expected',
          carrier: input.carrier,
          trackingNumber: input.trackingNumber,
          createdAt: new Date().toISOString(),
        };
        data.receipts.unshift(receipt);
        return receipt;
      },
      startReceiving: async (id: string) => {
        const receipt = getMockOperationsData().receipts.find((item) => item.id === id);
        if (!receipt) throw new Error(`Receipt not found: ${id}`);
        receipt.status = 'in_progress';
        return receipt;
      },
      completeReceiving: async (id: string) => {
        const receipt = getMockOperationsData().receipts.find((item) => item.id === id);
        if (!receipt) throw new Error(`Receipt not found: ${id}`);
        receipt.status = 'completed';
        return receipt;
      },
      cancelReceipt: async (id: string) => {
        const receipt = getMockOperationsData().receipts.find((item) => item.id === id);
        if (!receipt) throw new Error(`Receipt not found: ${id}`);
        receipt.status = 'cancelled';
        return receipt;
      },
    },
  };
}

/**
 * Purchasing accessors. Older engine builds do not expose the purchasing
 * surface; those degrade to empty results so the page can explain rather
 * than crash (same contract as `ediDocumentsApi`).
 */
export const purchaseOrdersApi = {
  async list(): Promise<PurchaseOrder[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.purchaseOrders?.list !== 'function') {
      return [];
    }
    return commerce.purchaseOrders.list();
  },

  async get(id: string): Promise<PurchaseOrder | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.purchaseOrders?.get !== 'function') {
      return null;
    }
    return commerce.purchaseOrders.get(id);
  },

  async listSuppliers(): Promise<Supplier[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.purchaseOrders?.listSuppliers !== 'function') {
      return [];
    }
    return commerce.purchaseOrders.listSuppliers();
  },

  async createSupplier(input: CreateSupplierInput): Promise<Supplier> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.purchaseOrders?.createSupplier !== 'function') {
      throw new Error('This engine build does not expose purchaseOrders.createSupplier');
    }
    return commerce.purchaseOrders.createSupplier(input);
  },

  async create(input: CreatePurchaseOrderInput): Promise<PurchaseOrder> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.purchaseOrders?.create !== 'function') {
      throw new Error('This engine build does not expose purchaseOrders.create');
    }
    return commerce.purchaseOrders.create(input);
  },

  async submit(id: string): Promise<PurchaseOrder> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.purchaseOrders?.submit !== 'function') {
      throw new Error('This engine build does not expose purchaseOrders.submit');
    }
    return commerce.purchaseOrders.submit(id);
  },

  async approve(id: string, approvedBy: string): Promise<PurchaseOrder> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.purchaseOrders?.approve !== 'function') {
      throw new Error('This engine build does not expose purchaseOrders.approve');
    }
    return commerce.purchaseOrders.approve(id, approvedBy);
  },

  async send(id: string): Promise<PurchaseOrder> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.purchaseOrders?.send !== 'function') {
      throw new Error('This engine build does not expose purchaseOrders.send');
    }
    return commerce.purchaseOrders.send(id);
  },

  async cancel(id: string): Promise<PurchaseOrder> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.purchaseOrders?.cancel !== 'function') {
      throw new Error('This engine build does not expose purchaseOrders.cancel');
    }
    return commerce.purchaseOrders.cancel(id);
  },
};

/** Warehouse + location accessors. Degrade to empty lists on older builds. */
export const warehouseApi = {
  async listWarehouses(): Promise<WarehouseRecord[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.warehouse?.listWarehouses !== 'function') {
      return [];
    }
    return commerce.warehouse.listWarehouses();
  },

  async listLocations(warehouseId?: number): Promise<WarehouseLocation[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.warehouse?.listLocations !== 'function') {
      return [];
    }
    return commerce.warehouse.listLocations(warehouseId);
  },

  async createWarehouse(input: CreateWarehouseInput): Promise<WarehouseRecord> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.warehouse?.createWarehouse !== 'function') {
      throw new Error('This engine build does not expose warehouse.createWarehouse');
    }
    return commerce.warehouse.createWarehouse(input);
  },

  async createLocation(input: CreateLocationInput): Promise<WarehouseLocation> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.warehouse?.createLocation !== 'function') {
      throw new Error('This engine build does not expose warehouse.createLocation');
    }
    return commerce.warehouse.createLocation(input);
  },
};

/** Cycle-count accessors. Degrade to an empty list on older builds. */
export const cycleCountsApi = {
  async list(filter?: CycleCountFilter): Promise<CycleCount[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.cycleCounts?.list !== 'function') {
      return [];
    }
    return commerce.cycleCounts.list(filter);
  },

  async get(id: string): Promise<CycleCount | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.cycleCounts?.get !== 'function') {
      const counts = await this.list();
      return counts.find((count) => count.id === id) || null;
    }
    return commerce.cycleCounts.get(id);
  },

  async create(input: CreateCycleCountInput): Promise<CycleCount> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.cycleCounts?.create !== 'function') {
      throw new Error('This engine build does not expose cycleCounts.create');
    }
    return commerce.cycleCounts.create(input);
  },

  async start(id: string): Promise<CycleCount> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.cycleCounts?.start !== 'function') {
      throw new Error('This engine build does not expose cycleCounts.start');
    }
    return commerce.cycleCounts.start(id);
  },

  async recordCounts(id: string, counts: RecordCycleCountLineInput[]): Promise<CycleCount> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.cycleCounts?.recordCounts !== 'function') {
      throw new Error('This engine build does not expose cycleCounts.recordCounts');
    }
    return commerce.cycleCounts.recordCounts(id, counts);
  },

  async complete(id: string): Promise<CycleCount> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.cycleCounts?.complete !== 'function') {
      throw new Error('This engine build does not expose cycleCounts.complete');
    }
    return commerce.cycleCounts.complete(id);
  },

  async cancel(id: string): Promise<CycleCount> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.cycleCounts?.cancel !== 'function') {
      throw new Error('This engine build does not expose cycleCounts.cancel');
    }
    return commerce.cycleCounts.cancel(id);
  },
};

/** Work-order accessors. Degrade to empty results on older builds. */
export const workOrdersApi = {
  async list(): Promise<WorkOrder[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.workOrders?.list !== 'function') {
      return [];
    }
    return commerce.workOrders.list();
  },

  async get(id: string): Promise<WorkOrder | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.workOrders?.get !== 'function') {
      return null;
    }
    return commerce.workOrders.get(id);
  },

  async create(input: CreateWorkOrderInput): Promise<WorkOrder> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.workOrders?.create !== 'function') {
      throw new Error('This engine build does not expose workOrders.create');
    }
    return commerce.workOrders.create(input);
  },

  async start(id: string): Promise<WorkOrder> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.workOrders?.start !== 'function') {
      throw new Error('This engine build does not expose workOrders.start');
    }
    return commerce.workOrders.start(id);
  },

  async completeExact(id: string, quantityCompleted: string): Promise<WorkOrder> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.workOrders?.completeExact !== 'function') {
      throw new Error('This engine build does not expose workOrders.completeExact');
    }
    return commerce.workOrders.completeExact(id, quantityCompleted);
  },

  async cancel(id: string): Promise<WorkOrder> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.workOrders?.cancel !== 'function') {
      throw new Error('This engine build does not expose workOrders.cancel');
    }
    return commerce.workOrders.cancel(id);
  },
};

/** Quality accessors (inspections + NCRs). Degrade to empty lists. */
export const qualityApi = {
  async listInspections(): Promise<QualityInspection[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.quality?.listInspections !== 'function') {
      return [];
    }
    return commerce.quality.listInspections();
  },

  async getInspection(id: string): Promise<QualityInspection | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.quality?.getInspection !== 'function') {
      const list = await this.listInspections();
      return list.find((item) => item.id === id) || null;
    }
    return commerce.quality.getInspection(id);
  },

  async createInspection(input: CreateInspectionInput): Promise<QualityInspection> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.quality?.createInspection !== 'function') {
      throw new Error('This engine build does not expose quality.createInspection');
    }
    return commerce.quality.createInspection(input);
  },

  async startInspection(id: string): Promise<QualityInspection> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.quality?.startInspection !== 'function') {
      throw new Error('This engine build does not expose quality.startInspection');
    }
    return commerce.quality.startInspection(id);
  },

  async completeInspection(id: string): Promise<QualityInspection> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.quality?.completeInspection !== 'function') {
      throw new Error('This engine build does not expose quality.completeInspection');
    }
    return commerce.quality.completeInspection(id);
  },

  async listNcrs(): Promise<NonConformanceReport[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.quality?.listNcrs !== 'function') {
      return [];
    }
    return commerce.quality.listNcrs();
  },

  async getNcr(id: string): Promise<NonConformanceReport | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.quality?.getNcr !== 'function') {
      const list = await this.listNcrs();
      return list.find((item) => item.id === id) || null;
    }
    return commerce.quality.getNcr(id);
  },

  async createNcr(input: CreateNcrInput): Promise<NonConformanceReport> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.quality?.createNcr !== 'function') {
      throw new Error('This engine build does not expose quality.createNcr');
    }
    return commerce.quality.createNcr(input);
  },

  async updateNcr(id: string, input: UpdateNcrInput): Promise<NonConformanceReport> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.quality?.updateNcr !== 'function') {
      throw new Error('This engine build does not expose quality.updateNcr');
    }
    return commerce.quality.updateNcr(id, input);
  },

  async closeNcr(id: string): Promise<NonConformanceReport> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.quality?.closeNcr !== 'function') {
      throw new Error('This engine build does not expose quality.closeNcr');
    }
    return commerce.quality.closeNcr(id);
  },
};

/**
 * Fulfillment accessors (waves + pick tasks). Pack/ship task listing is not
 * exposed by the napi binding yet, so the page reports on waves and picks
 * only. Degrades to empty lists on older builds.
 */
export const fulfillmentApi = {
  async listWaves(): Promise<Wave[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.listWaves !== 'function') {
      return [];
    }
    return commerce.fulfillment.listWaves();
  },

  async listPicks(): Promise<PickTask[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.listPicks !== 'function') {
      return [];
    }
    return commerce.fulfillment.listPicks();
  },

  async createWave(input: CreateWaveInput): Promise<Wave> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.createWave !== 'function') {
      throw new Error('This engine build does not expose fulfillment.createWave');
    }
    return commerce.fulfillment.createWave(input);
  },

  async getWave(id: string): Promise<Wave | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.getWave !== 'function') {
      const waves = await this.listWaves();
      return waves.find((wave) => wave.id === id) || null;
    }
    return commerce.fulfillment.getWave(id);
  },

  async releaseWave(id: string): Promise<Wave> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.releaseWave !== 'function') {
      throw new Error('This engine build does not expose fulfillment.releaseWave');
    }
    return commerce.fulfillment.releaseWave(id);
  },

  async completeWave(id: string): Promise<Wave> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.completeWave !== 'function') {
      throw new Error('This engine build does not expose fulfillment.completeWave');
    }
    return commerce.fulfillment.completeWave(id);
  },

  async cancelWave(id: string): Promise<Wave> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.cancelWave !== 'function') {
      throw new Error('This engine build does not expose fulfillment.cancelWave');
    }
    return commerce.fulfillment.cancelWave(id);
  },

  async getPick(id: string): Promise<PickTask | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.getPick !== 'function') {
      const picks = await this.listPicks();
      return picks.find((pick) => pick.id === id) || null;
    }
    return commerce.fulfillment.getPick(id);
  },

  async assignPick(id: string, assignedTo: string): Promise<PickTask> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.assignPick !== 'function') {
      throw new Error('This engine build does not expose fulfillment.assignPick');
    }
    return commerce.fulfillment.assignPick(id, assignedTo);
  },

  async startPick(id: string): Promise<PickTask> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.startPick !== 'function') {
      throw new Error('This engine build does not expose fulfillment.startPick');
    }
    return commerce.fulfillment.startPick(id);
  },

  async cancelPick(id: string): Promise<PickTask> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.fulfillment?.cancelPick !== 'function') {
      throw new Error('This engine build does not expose fulfillment.cancelPick');
    }
    return commerce.fulfillment.cancelPick(id);
  },
};

/** Lot accessors. Degrade to an empty list on older builds. */
export const lotsApi = {
  async list(): Promise<Lot[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.lots?.list !== 'function') {
      return [];
    }
    return commerce.lots.list();
  },

  async get(id: string): Promise<Lot | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.lots?.get !== 'function') {
      const list = await this.list();
      return list.find((item) => item.id === id) || null;
    }
    return commerce.lots.get(id);
  },

  async create(input: CreateLotInput): Promise<Lot> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.lots?.create !== 'function') {
      throw new Error('This engine build does not expose lots.create');
    }
    return commerce.lots.create(input);
  },

  async quarantine(id: string, reason: string): Promise<Lot> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.lots?.quarantine !== 'function') {
      throw new Error('This engine build does not expose lots.quarantine');
    }
    return commerce.lots.quarantine(id, reason);
  },

  async releaseQuarantine(id: string): Promise<Lot> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.lots?.releaseQuarantine !== 'function') {
      throw new Error('This engine build does not expose lots.releaseQuarantine');
    }
    return commerce.lots.releaseQuarantine(id);
  },
};

/** Serial-number accessors. Degrade to an empty list on older builds. */
export const serialsApi = {
  async list(): Promise<SerialNumber[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.serials?.list !== 'function') {
      return [];
    }
    return commerce.serials.list();
  },

  async get(id: string): Promise<SerialNumber | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.serials?.get !== 'function') {
      const list = await this.list();
      return list.find((item) => item.id === id) || null;
    }
    return commerce.serials.get(id);
  },

  async create(input: CreateSerialInput): Promise<SerialNumber> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.serials?.create !== 'function') {
      throw new Error('This engine build does not expose serials.create');
    }
    return commerce.serials.create(input);
  },

  async quarantine(id: string, reason: string): Promise<SerialNumber> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.serials?.quarantine !== 'function') {
      throw new Error('This engine build does not expose serials.quarantine');
    }
    return commerce.serials.quarantine(id, reason);
  },
};

/** Receiving accessors. Degrade to an empty list on older builds. */
export const receivingApi = {
  async listReceipts(): Promise<Receipt[]> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.receiving?.listReceipts !== 'function') {
      return [];
    }
    return commerce.receiving.listReceipts();
  },

  async getReceipt(id: string): Promise<Receipt | null> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.receiving?.getReceipt !== 'function') {
      const list = await this.listReceipts();
      return list.find((item) => item.id === id) || null;
    }
    return commerce.receiving.getReceipt(id);
  },

  async createReceipt(input: CreateReceiptInput): Promise<Receipt> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.receiving?.createReceipt !== 'function') {
      throw new Error('This engine build does not expose receiving.createReceipt');
    }
    return commerce.receiving.createReceipt(input);
  },

  async startReceiving(id: string): Promise<Receipt> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.receiving?.startReceiving !== 'function') {
      throw new Error('This engine build does not expose receiving.startReceiving');
    }
    return commerce.receiving.startReceiving(id);
  },

  async completeReceiving(id: string): Promise<Receipt> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.receiving?.completeReceiving !== 'function') {
      throw new Error('This engine build does not expose receiving.completeReceiving');
    }
    return commerce.receiving.completeReceiving(id);
  },

  async cancelReceipt(id: string): Promise<Receipt> {
    const commerce = await getCommerceEngine();
    if (typeof commerce.receiving?.cancelReceipt !== 'function') {
      throw new Error('This engine build does not expose receiving.cancelReceipt');
    }
    return commerce.receiving.cancelReceipt(id);
  },
};

// ============================================================================
// Governance API (Engine Telemetry, Cryptographic Kernel Audit & Budgets)
// ============================================================================

type UnknownRecord = Record<string, unknown>;

interface NativeKernelAuditHandle {
  verifyChain: () => Promise<string>;
  checkpoint: () => Promise<string>;
  exportBundle: () => Promise<string>;
  exportStateProof?: (storeId?: string | null) => Promise<string>;
  anchorPqFinalityCheckpoint?: (
    checkpointJson: string,
    policyJson: string,
    expectedCheckpointSha384?: string | null,
    strictCnsa2?: boolean | null,
  ) => Promise<string>;
  listPqFinalityCheckpoints?: (limit?: number | null) => Promise<string>;
}

interface NativeGovernanceSurface {
  backend?: () => string;
  healthCheck?: () => Promise<UnknownRecord>;
  metricsSnapshot?: () => UnknownRecord;
  kernelAudit?: NativeKernelAuditHandle | (() => NativeKernelAuditHandle);
  listEconomicBudgets?: (filter?: UnknownRecord | null) => Promise<unknown>;
  provisionEconomicBudget?: (budget: UnknownRecord) => Promise<unknown>;
  listEconomicBudgetCommitments?: (budgetId: string, limit?: number) => Promise<unknown>;
}

function resolveKernelAuditHandle(
  commerce: NativeGovernanceSurface,
): NativeKernelAuditHandle | null {
  const candidate = commerce.kernelAudit;
  if (typeof candidate === 'function') {
    const resolved = candidate();
    return resolved && typeof resolved.verifyChain === 'function' ? resolved : null;
  }
  if (candidate && typeof candidate === 'object' && typeof candidate.verifyChain === 'function') {
    return candidate;
  }
  return null;
}

function asRecord(value: unknown): UnknownRecord {
  return value && typeof value === 'object' ? (value as UnknownRecord) : {};
}

function asString(value: unknown, fallback = ''): string {
  return typeof value === 'string' ? value : fallback;
}

function asNullableString(value: unknown): string | null {
  return typeof value === 'string' && value.length > 0 ? value : null;
}

function asNumber(value: unknown, fallback = 0): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback;
}

function parseWireJson<T>(raw: unknown): T {
  if (typeof raw === 'string') {
    return JSON.parse(raw) as T;
  }
  return raw as T;
}

function mapBudgetStatus(raw: unknown): GovernanceBudgetSummary {
  const row = asRecord(raw);
  const budget = asRecord(row.budget);
  const limit = asRecord(budget.limit);
  const committed = asRecord(row.committed);
  const available = asRecord(row.available);

  return {
    budgetId: asString(budget.budget_id ?? row.budget_id),
    principalId: asString(budget.principal_id ?? row.principal_id),
    tenantId: asNullableString(budget.tenant_id),
    storeId: asNullableString(budget.store_id),
    currency: asString(limit.currency ?? available.currency, 'USD'),
    limitAmount: asString(limit.amount, '0.00'),
    committedAmount: asString(committed.amount, '0'),
    availableAmount: asString(available.amount, '0.00'),
    validFrom: asString(budget.valid_from),
    expiresAt: asString(budget.expires_at),
  };
}

function mapCommitment(raw: unknown): GovernanceBudgetCommitment {
  const row = asRecord(raw);
  const amount = asRecord(row.amount);
  return {
    commandId: asString(row.command_id),
    idempotencyKey: asString(row.idempotency_key),
    budgetId: asString(row.budget_id),
    amount: asString(amount.amount, '0'),
    currency: asString(amount.currency, 'USD'),
    createdAt: asString(row.created_at),
  };
}

function mapAuditVerification(raw: unknown): AuditVerificationResult {
  const row = asRecord(raw);
  const seq = row.first_invalid_sequence;
  return {
    valid: row.valid === true,
    entries: asNumber(row.entries, 0),
    headHash: asNullableString(row.head_hash),
    firstInvalidSequence: typeof seq === 'number' ? seq : null,
  };
}

function mapAuditCheckpoint(raw: unknown): AuditCheckpointResult {
  const row = asRecord(raw);
  return {
    contractVersion: asString(row.contract_version, '1.0'),
    algorithm: asString(row.algorithm, 'sha256-jcs-v1'),
    entries: asNumber(row.entries, 0),
    headHash: asNullableString(row.head_hash),
    generatedAt: asString(row.generated_at),
    checkpointHash: asString(row.checkpoint_hash),
  };
}

const mockGovernanceBudgets = new Map<string, GovernanceBudgetSummary>();
const mockGovernanceCommitments = new Map<string, GovernanceBudgetCommitment[]>();
const mockAnchoredPqFinality: AnchoredPqFinalityCheckpoint[] = [];

function normalizePqFamilies(raw: unknown): Array<'module-lattice' | 'hash-based'> {
  if (!Array.isArray(raw)) return [];
  const out: Array<'module-lattice' | 'hash-based'> = [];
  for (const item of raw) {
    if (item === 'module-lattice' || item === 'hash-based') {
      out.push(item);
    }
  }
  return out;
}

function mapAnchoredPqFinality(raw: unknown): AnchoredPqFinalityCheckpoint {
  const row = asRecord(raw);
  return {
    epoch: asNumber(row.epoch, 0),
    tenantId: asString(row.tenant_id ?? row.tenantId),
    storeId: asString(row.store_id ?? row.storeId),
    startSequence: asNumber(row.start_sequence ?? row.startSequence, 0),
    endSequence: asNumber(row.end_sequence ?? row.endSequence, 0),
    merkleRootSha384: asString(row.merkle_root_sha384 ?? row.merkleRootSha384),
    previousCheckpointSha384: asNullableString(
      row.previous_checkpoint_sha384 ?? row.previousCheckpointSha384,
    ),
    checkpointSha384: asString(row.checkpoint_sha384 ?? row.checkpointSha384),
    quorumThreshold: asNumber(row.quorum_threshold ?? row.quorumThreshold, 0),
    requireDualFamily: row.require_dual_family === true || row.requireDualFamily === true,
    verifiedWitnesses: Array.isArray(row.verified_witnesses ?? row.verifiedWitnesses)
      ? ((row.verified_witnesses ?? row.verifiedWitnesses) as unknown[]).filter(
          (v): v is string => typeof v === 'string',
        )
      : [],
    verifiedFamilies: normalizePqFamilies(row.verified_families ?? row.verifiedFamilies),
    anchoredAt: asString(row.anchored_at ?? row.anchoredAt),
  };
}

function defaultMockTelemetry(): EngineTelemetrySnapshot {
  return {
    backend: 'mock',
    healthy: true,
    databaseReachable: true,
    databaseError: null,
    checkedAt: new Date(MOCK_NOW).toISOString(),
    ordersCreated: getMockData().orders.length,
    paymentsCompleted: getMockData().orders.length,
    cartsCreated: getMockData().orders.length,
    policyEvaluations: 0,
    policyDenials: 0,
    requests: 0,
    errors: 0,
    p95Ms: 0,
    p99Ms: 0,
  };
}

export const governanceApi = {
  async getOverview(): Promise<GovernanceOverview> {
    const commerce = (await getCommerceEngine()) as unknown as NativeGovernanceSurface;

    const hasNativeTelemetry =
      typeof commerce.backend === 'function' && typeof commerce.healthCheck === 'function';
    const kernelAuditHandle = resolveKernelAuditHandle(commerce);
    const hasNativeKernelAudit = kernelAuditHandle !== null;
    const hasNativeBudgets = typeof commerce.listEconomicBudgets === 'function';

    let engine: EngineTelemetrySnapshot = defaultMockTelemetry();
    if (hasNativeTelemetry && commerce.backend && commerce.healthCheck) {
      const backend = commerce.backend();
      const health = asRecord(await commerce.healthCheck());
      const metrics = asRecord(
        health.metrics ??
          (typeof commerce.metricsSnapshot === 'function' ? commerce.metricsSnapshot() : {}),
      );
      const red = asRecord(metrics.redGlobal ?? metrics.red_global);
      engine = {
        backend,
        healthy: health.healthy === true,
        databaseReachable: health.databaseReachable === true || health.database_reachable === true,
        databaseError: asNullableString(health.databaseError ?? health.database_error),
        checkedAt: asNullableString(health.checkedAt ?? health.checked_at),
        ordersCreated: asNumber(metrics.ordersCreated ?? metrics.orders_created, 0),
        paymentsCompleted: asNumber(metrics.paymentsCompleted ?? metrics.payments_completed, 0),
        cartsCreated: asNumber(metrics.cartsCreated ?? metrics.carts_created, 0),
        policyEvaluations: asNumber(metrics.policyEvaluations ?? metrics.policy_evaluations, 0),
        policyDenials: asNumber(metrics.policyDenials ?? metrics.policy_denials, 0),
        requests: asNumber(red.requests, 0),
        errors: asNumber(red.errors, 0),
        p95Ms: asNumber(red.p95Ms ?? red.p95_ms, 0),
        p99Ms: asNumber(red.p99Ms ?? red.p99_ms, 0),
      };
    }

    if (!hasNativeKernelAudit && !hasNativeBudgets) {
      return {
        supported: false,
        engine,
        audit: { valid: true, entries: 0, headHash: null, firstInvalidSequence: null },
        checkpoint: null,
        budgets: Array.from(mockGovernanceBudgets.values()),
        warning:
          'Governed kernel audit and durable budgets require the native @stateset/embedded engine.',
      };
    }

    let audit: AuditVerificationResult | null = null;
    let checkpoint: AuditCheckpointResult | null = null;
    if (kernelAuditHandle) {
      audit = mapAuditVerification(parseWireJson(await kernelAuditHandle.verifyChain()));
      if (audit.valid) {
        checkpoint = mapAuditCheckpoint(parseWireJson(await kernelAuditHandle.checkpoint()));
      }
    }

    let budgets: GovernanceBudgetSummary[] = [];
    if (hasNativeBudgets && commerce.listEconomicBudgets) {
      const parsed = parseWireJson<unknown[]>(await commerce.listEconomicBudgets());
      budgets = Array.isArray(parsed) ? parsed.map(mapBudgetStatus) : [];
    }

    return {
      supported: true,
      engine,
      audit,
      checkpoint,
      budgets,
    };
  },

  async exportAuditBundle(): Promise<string> {
    const commerce = (await getCommerceEngine()) as unknown as NativeGovernanceSurface;
    const handle = resolveKernelAuditHandle(commerce);
    if (!handle) {
      throw new Error('Kernel audit bundle export is unavailable on this engine build');
    }
    return handle.exportBundle();
  },

  async exportStateProof(storeId?: string): Promise<string> {
    const commerce = (await getCommerceEngine()) as unknown as NativeGovernanceSurface;
    const handle = resolveKernelAuditHandle(commerce);
    if (handle && typeof handle.exportStateProof === 'function') {
      return handle.exportStateProof(storeId ?? null);
    }

    const overview = await governanceApi.getOverview();
    const mock = getMockData();
    const totalsByCurrency: Record<string, string> = {};
    for (const order of mock.orders) {
      const ccy = String(order.currency || 'USD').toUpperCase();
      const current = totalsByCurrency[ccy] ?? '0.00';
      const rawAmt = String(order.totalAmount ?? '0.00').trim();
      totalsByCurrency[ccy] = /^-?\d+(?:\.\d+)?$/.test(rawAmt)
        ? addDecimal(current, rawAmt)
        : current;
    }

    const leaves = [
      {
        domain: 'gl_trial_balance',
        record_count: 0,
        summary: { total_debits: '0.00', total_credits: '0.00' },
      },
      {
        domain: 'inventory_on_hand',
        record_count: mock.inventory.length,
        summary: {
          on_hand_by_sku: Object.fromEntries(
            mock.inventory.map((item) => [item.sku, String(item.quantity ?? 0)]),
          ),
        },
      },
      {
        domain: 'kernel_audit_chain',
        record_count: overview.audit?.entries ?? 0,
        summary: {
          valid: overview.audit?.valid ?? true,
          head_hash: overview.audit?.headHash ?? null,
          entries: overview.audit?.entries ?? 0,
        },
      },
      {
        domain: 'orders_ledger',
        record_count: mock.orders.length,
        summary: { totals_by_currency: totalsByCurrency },
      },
    ]
      .sort((a, b) => a.domain.localeCompare(b.domain))
      .map((leaf) => ({
        ...leaf,
        checksum_sha384: computeStateProofLeafSha384(leaf.domain, leaf.record_count, leaf.summary),
      }));

    const proof = {
      schema_version: 'stateset.state_proof.v1',
      hash_algorithm: 'sha384-jcs-v1',
      store_id: storeId?.trim() || 'store:admin',
      generated_at: new Date().toISOString(),
      audit_chain_head: overview.audit?.headHash ?? null,
      audit_chain_entries: overview.audit?.entries ?? 0,
      audit_chain_valid: overview.audit?.valid ?? true,
      leaves,
      merkle_root_sha384: computeStateProofMerkleRootSha384(leaves),
    };
    return JSON.stringify(proof, null, 2);
  },

  async verifyAuditBundleOffline(bundleJson: string): Promise<OfflineBundleVerificationResult> {
    let parsedBundle: UnknownRecord;
    try {
      const candidate = JSON.parse(bundleJson);
      if (!candidate || typeof candidate !== 'object' || Array.isArray(candidate)) {
        return {
          valid: false,
          entries: 0,
          headHash: null,
          firstInvalidSequence: null,
          algorithm: null,
          error: 'Bundle JSON must be an object',
        };
      }
      parsedBundle = candidate as UnknownRecord;
    } catch (error) {
      return {
        valid: false,
        entries: 0,
        headHash: null,
        firstInvalidSequence: null,
        algorithm: null,
        error: error instanceof Error ? `Invalid JSON: ${error.message}` : 'Invalid JSON',
      };
    }

    const algorithm = asNullableString(parsedBundle.algorithm);

    try {
      const mod = (await import('@stateset/embedded')) as unknown as {
        KernelAudit?: { verifyBundle?: (json: string) => Promise<string> | string };
      };
      if (typeof mod.KernelAudit?.verifyBundle === 'function') {
        const raw = await mod.KernelAudit.verifyBundle(bundleJson);
        const verified = mapAuditVerification(parseWireJson(raw));
        return {
          ...verified,
          algorithm,
        };
      }
    } catch (error) {
      return {
        valid: false,
        entries: 0,
        headHash: null,
        firstInvalidSequence: null,
        algorithm,
        error: error instanceof Error ? error.message : 'Offline bundle verification failed',
      };
    }

    return {
      valid: false,
      entries: 0,
      headHash: null,
      firstInvalidSequence: null,
      algorithm,
      error: 'Native KernelAudit.verifyBundle verifier is not available in this runtime',
    };
  },

  async listBudgetCommitments(budgetId: string, limit = 50): Promise<GovernanceBudgetCommitment[]> {
    const commerce = (await getCommerceEngine()) as unknown as NativeGovernanceSurface;
    if (typeof commerce.listEconomicBudgetCommitments !== 'function') {
      return mockGovernanceCommitments.get(budgetId) ?? [];
    }
    const raw = await commerce.listEconomicBudgetCommitments(budgetId, limit);
    const parsed = parseWireJson<unknown[]>(raw);
    return Array.isArray(parsed) ? parsed.map(mapCommitment) : [];
  },

  async provisionBudget(input: {
    budgetId: string;
    principalId: string;
    tenantId?: string;
    storeId?: string;
    amount: string;
    currency: string;
    validFrom: string;
    expiresAt: string;
  }): Promise<GovernanceBudgetSummary> {
    const commerce = (await getCommerceEngine()) as unknown as NativeGovernanceSurface;
    const wirePayload = {
      budget_id: input.budgetId,
      principal_id: input.principalId,
      tenant_id: input.tenantId || null,
      store_id: input.storeId || null,
      limit: {
        amount: input.amount,
        currency: input.currency,
      },
      valid_from: input.validFrom,
      expires_at: input.expiresAt,
    };

    if (typeof commerce.provisionEconomicBudget !== 'function') {
      const created: GovernanceBudgetSummary = {
        budgetId: input.budgetId,
        principalId: input.principalId,
        tenantId: input.tenantId || null,
        storeId: input.storeId || null,
        currency: input.currency,
        limitAmount: input.amount,
        committedAmount: '0',
        availableAmount: input.amount,
        validFrom: input.validFrom,
        expiresAt: input.expiresAt,
      };
      mockGovernanceBudgets.set(created.budgetId, created);
      return created;
    }

    const raw = await commerce.provisionEconomicBudget(wirePayload);
    return mapBudgetStatus(parseWireJson(raw));
  },

  async listPqFinalityCheckpoints(limit = 100): Promise<PqFinalityTimelineSummary> {
    const commerce = (await getCommerceEngine()) as unknown as NativeGovernanceSurface;
    const handle = resolveKernelAuditHandle(commerce);
    if (handle && typeof handle.listPqFinalityCheckpoints === 'function') {
      const raw = await handle.listPqFinalityCheckpoints(limit);
      const parsed = asRecord(parseWireJson(raw));
      const list = Array.isArray(parsed.checkpoints)
        ? parsed.checkpoints.map(mapAnchoredPqFinality)
        : [];
      const latest = list.length > 0 ? list[list.length - 1] : null;
      return {
        finalizedEpoch:
          typeof parsed.finalized_epoch === 'number'
            ? parsed.finalized_epoch
            : (latest?.epoch ?? null),
        finalizedSequence: asNumber(parsed.finalized_sequence, latest?.endSequence ?? 0),
        latestCheckpointSha384:
          asNullableString(parsed.latest_checkpoint_sha384) ?? latest?.checkpointSha384 ?? null,
        total: list.length,
        checkpoints: list,
      };
    }

    const sliced = mockAnchoredPqFinality.slice(0, limit);
    const latest = sliced.length > 0 ? sliced[sliced.length - 1] : null;
    return {
      finalizedEpoch: latest?.epoch ?? null,
      finalizedSequence: latest?.endSequence ?? 0,
      latestCheckpointSha384: latest?.checkpointSha384 ?? null,
      total: sliced.length,
      checkpoints: [...sliced],
    };
  },

  async anchorPqFinalityCheckpoint(input: {
    checkpointJson: string;
    policyJson?: string;
    enforceStrictDualFamily?: boolean;
  }): Promise<{
    anchored: boolean;
    idempotentReplay: boolean;
    record: AnchoredPqFinalityCheckpoint | null;
    verification: Awaited<ReturnType<typeof verifyPqFinalityOfflineAdmin>>;
  }> {
    const verification = await verifyPqFinalityOfflineAdmin({
      checkpointJson: input.checkpointJson,
      policyJson: input.policyJson,
      enforceStrictDualFamily: input.enforceStrictDualFamily,
    });
    if (!verification.finalized) {
      return { anchored: false, idempotentReplay: false, record: null, verification };
    }

    const parsedDoc = asRecord(JSON.parse(input.checkpointJson));
    const checkpointObj =
      parsedDoc.checkpoint && typeof parsedDoc.checkpoint === 'object'
        ? asRecord(parsedDoc.checkpoint)
        : parsedDoc;
    const policyObj = input.policyJson?.trim()
      ? asRecord(JSON.parse(input.policyJson))
      : parsedDoc.policy && typeof parsedDoc.policy === 'object'
        ? asRecord(parsedDoc.policy)
        : null;
    const expectedDigest = asNullableString(parsedDoc.expected_checkpoint_sha384);

    if (!policyObj) {
      throw new Error('PQ finality witness policy JSON is required to anchor a checkpoint');
    }

    const commerce = (await getCommerceEngine()) as unknown as NativeGovernanceSurface;
    const handle = resolveKernelAuditHandle(commerce);
    if (handle && typeof handle.anchorPqFinalityCheckpoint === 'function') {
      const raw = await handle.anchorPqFinalityCheckpoint(
        JSON.stringify(checkpointObj),
        JSON.stringify(policyObj),
        expectedDigest,
        input.enforceStrictDualFamily ?? false,
      );
      const parsed = asRecord(parseWireJson(raw));
      return {
        anchored: parsed.anchored === true,
        idempotentReplay: parsed.idempotent_replay === true,
        record:
          parsed.record && typeof parsed.record === 'object'
            ? mapAnchoredPqFinality(parsed.record)
            : null,
        verification,
      };
    }

    // Mock fallback when native engine is absent: enforce identical continuity & equivocation rules.
    const epoch = asNumber(checkpointObj.epoch, verification.epoch ?? 0);
    const tenantId = asString(checkpointObj.tenant_id ?? checkpointObj.tenantId);
    const storeId = asString(checkpointObj.store_id ?? checkpointObj.storeId);
    const startSequence = asNumber(
      checkpointObj.start_sequence ?? checkpointObj.startSequence,
      verification.startSequence ?? 0,
    );
    const endSequence = asNumber(
      checkpointObj.end_sequence ?? checkpointObj.endSequence,
      verification.endSequence ?? 0,
    );
    const prevRaw = checkpointObj.previous_checkpoint_sha384;
    const previousCheckpointSha384 = Array.isArray(prevRaw)
      ? Buffer.from(prevRaw as number[]).toString('hex')
      : asNullableString(prevRaw);
    const rootRaw = checkpointObj.merkle_root_sha384;
    const merkleRootSha384 = Array.isArray(rootRaw)
      ? Buffer.from(rootRaw as number[]).toString('hex')
      : asString(rootRaw);

    const existingSame = mockAnchoredPqFinality.find((c) => c.epoch === epoch);
    if (existingSame) {
      if (
        existingSame.checkpointSha384.toLowerCase() ===
          verification.checkpointSha384.toLowerCase() &&
        existingSame.tenantId === tenantId &&
        existingSame.storeId === storeId
      ) {
        return { anchored: true, idempotentReplay: true, record: existingSame, verification };
      }
      throw new Error(
        `PQ finality equivocation detected at epoch ${epoch}: anchored digest ${existingSame.checkpointSha384} conflicts with ${verification.checkpointSha384}`,
      );
    }

    const latest =
      mockAnchoredPqFinality.length > 0
        ? mockAnchoredPqFinality[mockAnchoredPqFinality.length - 1]
        : null;
    if (latest) {
      if (tenantId !== latest.tenantId || storeId !== latest.storeId) {
        throw new Error(
          `PQ finality scope mismatch: anchored (${latest.tenantId}, ${latest.storeId}), got (${tenantId}, ${storeId})`,
        );
      }
      if (epoch <= latest.epoch) {
        throw new Error(
          `PQ finality epoch regression: latest anchored epoch is ${latest.epoch}, got ${epoch}`,
        );
      }
      if (startSequence <= latest.endSequence) {
        throw new Error(
          `PQ finality sequence regression: latest anchored end_sequence is ${latest.endSequence}, got ${startSequence}`,
        );
      }
      if (
        !previousCheckpointSha384 ||
        previousCheckpointSha384.toLowerCase() !== latest.checkpointSha384.toLowerCase()
      ) {
        throw new Error(
          `PQ finality chain mismatch at epoch ${epoch}: expected previous_checkpoint_sha384 ${latest.checkpointSha384}`,
        );
      }
    }

    const record: AnchoredPqFinalityCheckpoint = {
      epoch,
      tenantId,
      storeId,
      startSequence,
      endSequence,
      merkleRootSha384,
      previousCheckpointSha384,
      checkpointSha384: verification.checkpointSha384,
      quorumThreshold: verification.quorumThreshold,
      requireDualFamily: verification.requireDualFamily,
      verifiedWitnesses: verification.verifiedWitnesses,
      verifiedFamilies: verification.verifiedFamilies,
      anchoredAt: new Date().toISOString(),
    };
    mockAnchoredPqFinality.push(record);
    return { anchored: true, idempotentReplay: false, record, verification };
  },
};
