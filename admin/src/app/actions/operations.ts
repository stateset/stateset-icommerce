'use server';

/**
 * Operations server actions (purchasing, warehouse, manufacturing,
 * fulfillment, traceability).
 *
 * Every exported action is gated by `requireAdminSession()` — server actions
 * bypass the API middleware, so each one must enforce the admin session
 * itself (skipped in the auth-disabled dev mode, like middleware).
 *
 * Mutations in Purchasing and Fulfillment are preview-first (`apply !== true`
 * validates inputs and computes exact-decimal previews without writing).
 * Committing (`apply: true`) additionally enforces `requireFinanceActor()` so
 * actor identity (e.g. PO approval attribution) always comes from the verified
 * admin session rather than caller-supplied form fields.
 */

import { z } from 'zod';
import { addDecimal, isPositiveDecimal, multiplyDecimal } from '@/lib/finance/decimal';
import { requireFinanceActor } from '@/lib/shared/finance-actor';
import {
  purchaseOrdersApi,
  warehouseApi,
  cycleCountsApi,
  workOrdersApi,
  qualityApi,
  type PurchaseOrder,
  type Supplier,
  type WarehouseRecord,
  type WarehouseLocation,
  type CycleCount,
  type CycleCountFilter,
  type WorkOrder,
  type QualityInspection,
  type NonConformanceReport,
  fulfillmentApi,
  lotsApi,
  serialsApi,
  receivingApi,
  type Wave,
  type PickTask,
  type Lot,
  type SerialNumber,
  type Receipt,
} from '@/lib/embedded';
import { requireAdminSession } from '@/lib/shared/auth-session';

const DECIMAL_STRING = /^\d+(\.\d+)?$/;

function assertNonEmpty(value: string, label: string): void {
  if (typeof value !== 'string' || value.trim().length === 0) {
    throw new Error(`${label} is required`);
  }
}

function assertWarehouseId(value: number, label: string): void {
  if (!Number.isInteger(value) || value <= 0) {
    throw new Error(`${label} must be a positive integer`);
  }
}

function normalizeStatus(status: string): string {
  return status.trim().toLowerCase().replace(/\s+/g, '_');
}

// ============================================================================
// Purchasing — Reads
// ============================================================================

export async function getPurchaseOrders(): Promise<PurchaseOrder[]> {
  await requireAdminSession();
  return purchaseOrdersApi.list();
}

export async function getPurchaseOrder(id: string): Promise<PurchaseOrder | null> {
  await requireAdminSession();
  assertNonEmpty(id, 'id');
  return purchaseOrdersApi.get(id);
}

export async function getSuppliers(): Promise<Supplier[]> {
  await requireAdminSession();
  return purchaseOrdersApi.listSuppliers();
}

/** Purchase orders + suppliers in one round trip for the purchasing page. */
export async function getPurchasingPageData(): Promise<{
  purchaseOrders: PurchaseOrder[];
  suppliers: Supplier[];
}> {
  await requireAdminSession();
  const [purchaseOrders, suppliers] = await Promise.all([
    purchaseOrdersApi.list(),
    purchaseOrdersApi.listSuppliers(),
  ]);
  return { purchaseOrders, suppliers };
}

// ============================================================================
// Purchasing — Preview-First Write Actions
// ============================================================================

const createSupplierSchema = z.object({
  name: z.string().trim().min(1, 'Supplier name is required').max(200),
  supplierCode: z.string().trim().max(64).optional(),
  email: z.string().trim().email('Invalid supplier email').optional().or(z.literal('')),
  phone: z.string().trim().max(64).optional(),
  apply: z.boolean().optional(),
});

export type CreateSupplierSubmission = z.infer<typeof createSupplierSchema>;

export interface CreateSupplierActionResult {
  preview: boolean;
  name: string;
  supplierCode?: string;
  email?: string;
  phone?: string;
  actor?: string;
  supplier?: Supplier;
}

/** Preview or create a supplier. */
export async function previewOrCreateSupplier(
  input: CreateSupplierSubmission,
): Promise<CreateSupplierActionResult> {
  await requireAdminSession();
  const parsed = createSupplierSchema.parse(input);
  const baseResult: CreateSupplierActionResult = {
    preview: true,
    name: parsed.name,
    supplierCode: parsed.supplierCode || undefined,
    email: parsed.email || undefined,
    phone: parsed.phone || undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const supplier = await purchaseOrdersApi.createSupplier({
    name: parsed.name,
    supplierCode: parsed.supplierCode || undefined,
    email: parsed.email || undefined,
    phone: parsed.phone || undefined,
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    supplier,
  };
}

const poItemSchema = z.object({
  sku: z.string().trim().min(1, 'SKU is required').max(120),
  name: z.string().trim().min(1, 'Item name is required').max(200),
  quantity: z.number().int('Quantity must be a positive integer').positive('Quantity must be > 0'),
  unitCostExact: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Unit cost must be an exact non-negative decimal'),
});

const createPurchaseOrderSchema = z.object({
  supplierId: z.string().trim().min(1, 'Supplier is required'),
  currency: z
    .string()
    .trim()
    .regex(/^[A-Za-z]{3}$/, 'Currency must be a 3-letter ISO code')
    .optional(),
  notes: z.string().trim().max(500).optional(),
  items: z.array(poItemSchema).min(1, 'At least one purchase order line item is required'),
  apply: z.boolean().optional(),
});

export type CreatePurchaseOrderSubmission = z.infer<typeof createPurchaseOrderSchema>;

export interface PurchaseOrderPreviewLine {
  sku: string;
  name: string;
  quantity: number;
  unitCostExact: string;
  lineTotalExact: string;
}

export interface CreatePurchaseOrderActionResult {
  preview: boolean;
  supplierId: string;
  supplierName: string;
  currency: string;
  notes?: string;
  lines: PurchaseOrderPreviewLine[];
  /** Exact decimal string summed across all line items via BigInt arithmetic. */
  estimatedTotalExact: string;
  actor?: string;
  purchaseOrder?: PurchaseOrder;
}

/**
 * Preview or create a purchase order with exact-decimal line totals.
 *
 * Preview-first by default (`apply !== true`): verifies the supplier exists,
 * validates every SKU, integer quantity, and exact-decimal unit cost, and
 * computes exact line/order totals without mutating the database.
 */
export async function previewOrCreatePurchaseOrder(
  input: CreatePurchaseOrderSubmission,
): Promise<CreatePurchaseOrderActionResult> {
  await requireAdminSession();
  const parsed = createPurchaseOrderSchema.parse(input);

  const suppliers = await purchaseOrdersApi.listSuppliers();
  const supplier = suppliers.find((item) => item.id === parsed.supplierId);
  if (!supplier) {
    throw new Error(`Supplier not found: ${parsed.supplierId}`);
  }
  if (!supplier.isActive) {
    throw new Error(`Supplier ${supplier.name} is inactive`);
  }

  let estimatedTotalExact = '0.00';
  const lines: PurchaseOrderPreviewLine[] = parsed.items.map((item) => {
    if (!isPositiveDecimal(item.unitCostExact) && item.unitCostExact !== '0' && item.unitCostExact !== '0.00') {
      throw new Error(`Invalid unit cost for ${item.sku}`);
    }
    const lineTotalExact = multiplyDecimal(item.unitCostExact, item.quantity);
    estimatedTotalExact = addDecimal(estimatedTotalExact, lineTotalExact);
    return {
      sku: item.sku,
      name: item.name,
      quantity: item.quantity,
      unitCostExact: item.unitCostExact,
      lineTotalExact,
    };
  });

  const currency = (parsed.currency ?? 'USD').toUpperCase();
  const baseResult: CreatePurchaseOrderActionResult = {
    preview: true,
    supplierId: supplier.id,
    supplierName: supplier.name,
    currency,
    notes: parsed.notes || undefined,
    lines,
    estimatedTotalExact,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const purchaseOrder = await purchaseOrdersApi.create({
    supplierId: supplier.id,
    currency,
    notes: parsed.notes || undefined,
    items: parsed.items.map((item) => ({
      sku: item.sku,
      name: item.name,
      quantity: item.quantity,
      unitCostExact: item.unitCostExact,
    })),
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    purchaseOrder,
  };
}

const transitionPurchaseOrderSchema = z.object({
  purchaseOrderId: z.string().trim().min(1, 'purchaseOrderId is required'),
  action: z.enum(['submit', 'approve', 'send', 'cancel']),
  apply: z.boolean().optional(),
});

export type TransitionPurchaseOrderSubmission = z.infer<typeof transitionPurchaseOrderSchema>;

export interface TransitionPurchaseOrderActionResult {
  preview: boolean;
  action: 'submit' | 'approve' | 'send' | 'cancel';
  purchaseOrderId: string;
  poNumber: string;
  currentStatus: string;
  targetStatus: string;
  totalExact: string;
  actor?: string;
  purchaseOrder?: PurchaseOrder;
}

const PO_TARGET_STATUS: Record<TransitionPurchaseOrderSubmission['action'], string> = {
  submit: 'pending_approval',
  approve: 'approved',
  send: 'sent',
  cancel: 'cancelled',
};

/**
 * Preview or commit a purchase-order lifecycle transition:
 * `submit`, `approve` (attributing the verified operator actor), `send`, or `cancel`.
 */
export async function transitionPurchaseOrder(
  input: TransitionPurchaseOrderSubmission,
): Promise<TransitionPurchaseOrderActionResult> {
  await requireAdminSession();
  const parsed = transitionPurchaseOrderSchema.parse(input);
  const existing = await purchaseOrdersApi.get(parsed.purchaseOrderId);
  if (!existing) {
    throw new Error(`Purchase order not found: ${parsed.purchaseOrderId}`);
  }

  const currentStatus = normalizeStatus(existing.status);
  if (parsed.action === 'submit' && currentStatus !== 'draft') {
    throw new Error(`Only draft purchase orders can be submitted (current status: ${existing.status})`);
  }
  if (
    parsed.action === 'approve' &&
    !['draft', 'pending_approval', 'submitted'].includes(currentStatus)
  ) {
    throw new Error(`Purchase order ${existing.poNumber} cannot be approved from status ${existing.status}`);
  }
  if (parsed.action === 'send' && currentStatus !== 'approved') {
    throw new Error(`Only approved purchase orders can be sent (current status: ${existing.status})`);
  }
  if (
    parsed.action === 'cancel' &&
    ['received', 'completed', 'cancelled'].includes(currentStatus)
  ) {
    throw new Error(`Purchase order ${existing.poNumber} cannot be cancelled from status ${existing.status}`);
  }

  const baseResult: TransitionPurchaseOrderActionResult = {
    preview: true,
    action: parsed.action,
    purchaseOrderId: existing.id,
    poNumber: existing.poNumber,
    currentStatus: existing.status,
    targetStatus: PO_TARGET_STATUS[parsed.action],
    totalExact: existing.totalExact ?? String(existing.total),
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  let updated: PurchaseOrder;
  if (parsed.action === 'submit') {
    updated = await purchaseOrdersApi.submit(existing.id);
  } else if (parsed.action === 'approve') {
    updated = await purchaseOrdersApi.approve(existing.id, actor);
  } else if (parsed.action === 'send') {
    updated = await purchaseOrdersApi.send(existing.id);
  } else {
    updated = await purchaseOrdersApi.cancel(existing.id);
  }

  return {
    ...baseResult,
    preview: false,
    targetStatus: updated.status,
    actor,
    purchaseOrder: updated,
  };
}

// ============================================================================
// Warehouse
// ============================================================================

export async function getWarehouses(): Promise<WarehouseRecord[]> {
  await requireAdminSession();
  return warehouseApi.listWarehouses();
}

export async function getWarehouseLocations(warehouseId?: number): Promise<WarehouseLocation[]> {
  await requireAdminSession();
  if (warehouseId !== undefined) {
    assertWarehouseId(warehouseId, 'warehouseId');
  }
  return warehouseApi.listLocations(warehouseId);
}

export async function getCycleCounts(filter?: CycleCountFilter): Promise<CycleCount[]> {
  await requireAdminSession();
  if (filter?.warehouseId !== undefined) {
    assertWarehouseId(filter.warehouseId, 'warehouseId');
  }
  return cycleCountsApi.list(filter);
}

/** Warehouses + locations + cycle counts in one round trip. */
export async function getWarehousePageData(): Promise<{
  warehouses: WarehouseRecord[];
  locations: WarehouseLocation[];
  cycleCounts: CycleCount[];
}> {
  await requireAdminSession();
  const [warehouses, locations, cycleCounts] = await Promise.all([
    warehouseApi.listWarehouses(),
    warehouseApi.listLocations(),
    cycleCountsApi.list(),
  ]);
  return { warehouses, locations, cycleCounts };
}

const createWarehouseSchema = z.object({
  code: z.string().trim().min(1, 'Warehouse code is required').max(64),
  name: z.string().trim().min(1, 'Warehouse name is required').max(200),
  warehouseType: z
    .enum(['distribution', 'manufacturing', 'retail', 'third_party'])
    .optional(),
  timezone: z.string().trim().max(80).optional(),
  apply: z.boolean().optional(),
});

export type CreateWarehouseSubmission = z.infer<typeof createWarehouseSchema>;

export interface CreateWarehouseActionResult {
  preview: boolean;
  code: string;
  name: string;
  warehouseType: string;
  timezone?: string;
  actor?: string;
  warehouse?: WarehouseRecord;
}

/** Preview or create a warehouse. */
export async function previewOrCreateWarehouse(
  input: CreateWarehouseSubmission,
): Promise<CreateWarehouseActionResult> {
  await requireAdminSession();
  const parsed = createWarehouseSchema.parse(input);
  const warehouseType = parsed.warehouseType ?? 'distribution';
  const baseResult: CreateWarehouseActionResult = {
    preview: true,
    code: parsed.code,
    name: parsed.name,
    warehouseType,
    timezone: parsed.timezone || undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const warehouse = await warehouseApi.createWarehouse({
    code: parsed.code,
    name: parsed.name,
    warehouseType,
    timezone: parsed.timezone || undefined,
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    warehouse,
  };
}

const createLocationSchema = z.object({
  warehouseId: z
    .number()
    .int('warehouseId must be a positive integer')
    .positive('warehouseId must be a positive integer'),
  locationType: z.enum([
    'pick',
    'bulk',
    'receiving',
    'shipping',
    'staging',
    'quarantine',
    'returns',
  ]),
  zone: z.string().trim().max(32).optional(),
  aisle: z.string().trim().max(32).optional(),
  rack: z.string().trim().max(32).optional(),
  bin: z.string().trim().max(32).optional(),
  isPickable: z.boolean().optional(),
  isReceivable: z.boolean().optional(),
  apply: z.boolean().optional(),
});

export type CreateLocationSubmission = z.infer<typeof createLocationSchema>;

export interface CreateLocationActionResult {
  preview: boolean;
  warehouseId: number;
  locationType: string;
  zone?: string;
  aisle?: string;
  rack?: string;
  bin?: string;
  isPickable?: boolean;
  isReceivable?: boolean;
  actor?: string;
  location?: WarehouseLocation;
}

/** Preview or create a storage location inside a warehouse. */
export async function previewOrCreateWarehouseLocation(
  input: CreateLocationSubmission,
): Promise<CreateLocationActionResult> {
  await requireAdminSession();
  const parsed = createLocationSchema.parse(input);
  const baseResult: CreateLocationActionResult = {
    preview: true,
    warehouseId: parsed.warehouseId,
    locationType: parsed.locationType,
    zone: parsed.zone || undefined,
    aisle: parsed.aisle || undefined,
    rack: parsed.rack || undefined,
    bin: parsed.bin || undefined,
    isPickable: parsed.isPickable,
    isReceivable: parsed.isReceivable,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const location = await warehouseApi.createLocation({
    warehouseId: parsed.warehouseId,
    locationType: parsed.locationType,
    zone: parsed.zone || undefined,
    aisle: parsed.aisle || undefined,
    rack: parsed.rack || undefined,
    bin: parsed.bin || undefined,
    isPickable: parsed.isPickable,
    isReceivable: parsed.isReceivable,
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    location,
  };
}

const createCycleCountSchema = z.object({
  warehouseId: z
    .number()
    .int('warehouseId must be a positive integer')
    .positive('warehouseId must be a positive integer'),
  locationId: z.number().int().positive().optional(),
  skus: z
    .array(z.string().trim().min(1, 'SKU cannot be blank').max(120))
    .min(1, 'At least one SKU is required'),
  scheduledDate: z.string().trim().max(64).optional(),
  apply: z.boolean().optional(),
});

export type CreateCycleCountSubmission = z.infer<typeof createCycleCountSchema>;

export interface CreateCycleCountActionResult {
  preview: boolean;
  warehouseId: number;
  locationId?: number;
  skus: string[];
  lineCount: number;
  scheduledDate?: string;
  actor?: string;
  cycleCount?: CycleCount;
}

/** Preview or create a draft cycle count with deduplicated SKU lines. */
export async function previewOrCreateCycleCount(
  input: CreateCycleCountSubmission,
): Promise<CreateCycleCountActionResult> {
  await requireAdminSession();
  const parsed = createCycleCountSchema.parse(input);
  const uniqueSkus = Array.from(new Set(parsed.skus));
  const baseResult: CreateCycleCountActionResult = {
    preview: true,
    warehouseId: parsed.warehouseId,
    locationId: parsed.locationId,
    skus: uniqueSkus,
    lineCount: uniqueSkus.length,
    scheduledDate: parsed.scheduledDate || undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const cycleCount = await cycleCountsApi.create({
    warehouseId: parsed.warehouseId,
    locationId: parsed.locationId,
    scheduledDate: parsed.scheduledDate || undefined,
    countedBy: actor,
    lines: uniqueSkus.map((sku) => ({ sku })),
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    cycleCount,
  };
}

const transitionCycleCountSchema = z.object({
  cycleCountId: z.string().trim().min(1, 'cycleCountId is required'),
  action: z.enum(['start', 'complete', 'cancel']),
  apply: z.boolean().optional(),
});

export type TransitionCycleCountSubmission = z.infer<typeof transitionCycleCountSchema>;

export interface TransitionCycleCountActionResult {
  preview: boolean;
  action: 'start' | 'complete' | 'cancel';
  cycleCountId: string;
  currentStatus: string;
  targetStatus: string;
  lineCount: number;
  actor?: string;
  cycleCount?: CycleCount;
}

const CYCLE_COUNT_TARGET_STATUS: Record<TransitionCycleCountSubmission['action'], string> = {
  start: 'in_progress',
  complete: 'completed',
  cancel: 'cancelled',
};

/** Preview or commit a cycle count lifecycle transition (`start`, `complete`, `cancel`). */
export async function transitionCycleCount(
  input: TransitionCycleCountSubmission,
): Promise<TransitionCycleCountActionResult> {
  await requireAdminSession();
  const parsed = transitionCycleCountSchema.parse(input);
  const existing = await cycleCountsApi.get(parsed.cycleCountId);
  if (!existing) {
    throw new Error(`Cycle count not found: ${parsed.cycleCountId}`);
  }

  const currentStatus = normalizeStatus(existing.status);
  if (parsed.action === 'start' && currentStatus !== 'draft') {
    throw new Error(`Only draft cycle counts can be started (current status: ${existing.status})`);
  }
  if (parsed.action === 'complete' && currentStatus !== 'in_progress') {
    throw new Error(
      `Only in-progress cycle counts can be completed (current status: ${existing.status})`,
    );
  }
  if (parsed.action === 'cancel' && ['completed', 'cancelled'].includes(currentStatus)) {
    throw new Error(`Cycle count ${existing.id} is already ${existing.status}`);
  }

  const baseResult: TransitionCycleCountActionResult = {
    preview: true,
    action: parsed.action,
    cycleCountId: existing.id,
    currentStatus: existing.status,
    targetStatus: CYCLE_COUNT_TARGET_STATUS[parsed.action],
    lineCount: existing.lines.length,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  let updated: CycleCount;
  if (parsed.action === 'start') {
    updated = await cycleCountsApi.start(existing.id);
  } else if (parsed.action === 'complete') {
    updated = await cycleCountsApi.complete(existing.id);
  } else {
    updated = await cycleCountsApi.cancel(existing.id);
  }

  return {
    ...baseResult,
    preview: false,
    targetStatus: updated.status,
    actor,
    cycleCount: updated,
  };
}

// ============================================================================
// Manufacturing + quality
// ============================================================================

export async function getWorkOrders(): Promise<WorkOrder[]> {
  await requireAdminSession();
  return workOrdersApi.list();
}

export async function getWorkOrder(id: string): Promise<WorkOrder | null> {
  await requireAdminSession();
  assertNonEmpty(id, 'id');
  return workOrdersApi.get(id);
}

export async function getQualityInspections(): Promise<QualityInspection[]> {
  await requireAdminSession();
  return qualityApi.listInspections();
}

export async function getNonConformanceReports(): Promise<NonConformanceReport[]> {
  await requireAdminSession();
  return qualityApi.listNcrs();
}

/** Work orders + quality inspections + NCRs in one round trip. */
export async function getManufacturingPageData(): Promise<{
  workOrders: WorkOrder[];
  inspections: QualityInspection[];
  ncrs: NonConformanceReport[];
}> {
  await requireAdminSession();
  const [workOrders, inspections, ncrs] = await Promise.all([
    workOrdersApi.list(),
    qualityApi.listInspections(),
    qualityApi.listNcrs(),
  ]);
  return { workOrders, inspections, ncrs };
}

const workOrderStockSchema = z.object({
  sourceLocationId: z.number().int().positive('sourceLocationId must be a positive integer'),
  outputLocationId: z.number().int().positive('outputLocationId must be a positive integer'),
  outputSku: z.string().trim().min(1, 'outputSku is required').max(120),
});

const createWorkOrderSchema = z.object({
  productId: z.string().trim().min(1, 'Product ID is required').max(120),
  bomId: z.string().trim().max(120).optional(),
  quantityToBuildExact: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Build quantity must be an exact positive decimal'),
  priority: z.enum(['low', 'normal', 'high', 'urgent']).optional(),
  notes: z.string().trim().max(500).optional(),
  stock: workOrderStockSchema.optional(),
  apply: z.boolean().optional(),
});

export type CreateWorkOrderSubmission = z.infer<typeof createWorkOrderSchema>;

export interface CreateWorkOrderActionResult {
  preview: boolean;
  productId: string;
  bomId?: string;
  quantityToBuildExact: string;
  priority: string;
  notes?: string;
  actor?: string;
  workOrder?: WorkOrder;
}

/** Preview or create a manufacturing work order with exact decimal build quantity. */
export async function previewOrCreateWorkOrder(
  input: CreateWorkOrderSubmission,
): Promise<CreateWorkOrderActionResult> {
  await requireAdminSession();
  const parsed = createWorkOrderSchema.parse(input);
  if (!isPositiveDecimal(parsed.quantityToBuildExact)) {
    throw new Error('Build quantity must be greater than zero');
  }
  const priority = parsed.priority ?? 'normal';
  const baseResult: CreateWorkOrderActionResult = {
    preview: true,
    productId: parsed.productId,
    bomId: parsed.bomId || undefined,
    quantityToBuildExact: parsed.quantityToBuildExact,
    priority,
    notes: parsed.notes || undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const workOrder = await workOrdersApi.create({
    productId: parsed.productId,
    bomId: parsed.bomId || undefined,
    quantityToBuildExact: parsed.quantityToBuildExact,
    priority,
    notes: parsed.notes || undefined,
    ...(parsed.stock ? { stock: parsed.stock } : {}),
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    workOrder,
  };
}

const transitionWorkOrderSchema = z.object({
  workOrderId: z.string().trim().min(1, 'workOrderId is required'),
  action: z.enum(['start', 'complete', 'cancel']),
  quantityCompletedExact: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Completed quantity must be an exact positive decimal')
    .optional(),
  apply: z.boolean().optional(),
});

export type TransitionWorkOrderSubmission = z.infer<typeof transitionWorkOrderSchema>;

export interface TransitionWorkOrderActionResult {
  preview: boolean;
  action: 'start' | 'complete' | 'cancel';
  workOrderId: string;
  workOrderNumber: string;
  currentStatus: string;
  targetStatus: string;
  quantityCompletedExact?: string;
  actor?: string;
  workOrder?: WorkOrder;
}

const WORK_ORDER_TARGET_STATUS: Record<TransitionWorkOrderSubmission['action'], string> = {
  start: 'in_progress',
  complete: 'completed',
  cancel: 'cancelled',
};

/** Preview or commit a manufacturing work order transition (`start`, `complete`, `cancel`). */
export async function transitionWorkOrder(
  input: TransitionWorkOrderSubmission,
): Promise<TransitionWorkOrderActionResult> {
  await requireAdminSession();
  const parsed = transitionWorkOrderSchema.parse(input);
  const existing = await workOrdersApi.get(parsed.workOrderId);
  if (!existing) {
    throw new Error(`Work order not found: ${parsed.workOrderId}`);
  }

  const currentStatus = normalizeStatus(existing.status);
  if (parsed.action === 'start' && !['draft', 'planned', 'released'].includes(currentStatus)) {
    throw new Error(
      `Work order ${existing.workOrderNumber} cannot be started from status ${existing.status}`,
    );
  }
  if (
    parsed.action === 'complete' &&
    !['in_progress', 'partially_completed'].includes(currentStatus)
  ) {
    throw new Error(
      `Work order ${existing.workOrderNumber} must be in progress before completion (current status: ${existing.status})`,
    );
  }
  if (parsed.action === 'cancel' && ['completed', 'cancelled'].includes(currentStatus)) {
    throw new Error(`Work order ${existing.workOrderNumber} is already ${existing.status}`);
  }

  const quantityCompletedExact =
    parsed.action === 'complete'
      ? (parsed.quantityCompletedExact ??
        existing.quantityToBuildExact ??
        String(existing.quantityToBuild))
      : undefined;
  if (parsed.action === 'complete' && (!quantityCompletedExact || !isPositiveDecimal(quantityCompletedExact))) {
    throw new Error('Completed quantity must be greater than zero');
  }

  const baseResult: TransitionWorkOrderActionResult = {
    preview: true,
    action: parsed.action,
    workOrderId: existing.id,
    workOrderNumber: existing.workOrderNumber,
    currentStatus: existing.status,
    targetStatus: WORK_ORDER_TARGET_STATUS[parsed.action],
    quantityCompletedExact,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  let updated: WorkOrder;
  if (parsed.action === 'start') {
    updated = await workOrdersApi.start(existing.id);
  } else if (parsed.action === 'complete') {
    updated = await workOrdersApi.completeExact(existing.id, quantityCompletedExact!);
  } else {
    updated = await workOrdersApi.cancel(existing.id);
  }

  return {
    ...baseResult,
    preview: false,
    targetStatus: updated.status,
    actor,
    workOrder: updated,
  };
}

const createNcrSchema = z.object({
  source: z.enum([
    'inspection',
    'production_defect',
    'customer_complaint',
    'supplier_issue',
    'internal_audit',
    'shipping_damage',
  ]),
  severity: z.enum(['observation', 'minor', 'major', 'critical']),
  sku: z.string().trim().min(1, 'SKU is required').max(120),
  quantityAffectedExact: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Affected quantity must be an exact positive decimal'),
  description: z.string().trim().min(1, 'Description is required').max(500),
  lotNumber: z.string().trim().max(120).optional(),
  apply: z.boolean().optional(),
});

export type CreateNcrSubmission = z.infer<typeof createNcrSchema>;

export interface CreateNcrActionResult {
  preview: boolean;
  source: string;
  severity: string;
  sku: string;
  quantityAffectedExact: string;
  description: string;
  lotNumber?: string;
  actor?: string;
  ncr?: NonConformanceReport;
}

/** Preview or file a non-conformance report (NCR). */
export async function previewOrCreateNcr(
  input: CreateNcrSubmission,
): Promise<CreateNcrActionResult> {
  await requireAdminSession();
  const parsed = createNcrSchema.parse(input);
  if (!isPositiveDecimal(parsed.quantityAffectedExact)) {
    throw new Error('Affected quantity must be greater than zero');
  }
  const baseResult: CreateNcrActionResult = {
    preview: true,
    source: parsed.source,
    severity: parsed.severity,
    sku: parsed.sku,
    quantityAffectedExact: parsed.quantityAffectedExact,
    description: parsed.description,
    lotNumber: parsed.lotNumber || undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const ncr = await qualityApi.createNcr({
    source: parsed.source,
    severity: parsed.severity,
    sku: parsed.sku,
    quantityAffected: Number(parsed.quantityAffectedExact),
    description: parsed.description,
    lotNumber: parsed.lotNumber || undefined,
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    ncr,
  };
}

const transitionNcrSchema = z.object({
  ncrId: z.string().trim().min(1, 'ncrId is required'),
  action: z.enum(['close', 'cancel']),
  disposition: z
    .enum([
      'use_as_is',
      'rework',
      'repair',
      'scrap',
      'return_to_vendor',
      'downgrade',
      'sort_and_screen',
    ])
    .optional(),
  rootCause: z.string().trim().max(500).optional(),
  apply: z.boolean().optional(),
});

export type TransitionNcrSubmission = z.infer<typeof transitionNcrSchema>;

export interface TransitionNcrActionResult {
  preview: boolean;
  action: 'close' | 'cancel';
  ncrId: string;
  ncrNumber: string;
  currentStatus: string;
  targetStatus: string;
  disposition?: string;
  actor?: string;
  ncr?: NonConformanceReport;
}

/** Preview or commit an NCR close (with required disposition) or cancel transition. */
export async function transitionNcr(
  input: TransitionNcrSubmission,
): Promise<TransitionNcrActionResult> {
  await requireAdminSession();
  const parsed = transitionNcrSchema.parse(input);
  const existing = await qualityApi.getNcr(parsed.ncrId);
  if (!existing) {
    throw new Error(`NCR not found: ${parsed.ncrId}`);
  }

  const currentStatus = normalizeStatus(existing.status);
  if (['closed', 'cancelled'].includes(currentStatus)) {
    throw new Error(`NCR ${existing.ncrNumber} is already ${existing.status}`);
  }
  const effectiveDisposition = parsed.disposition ?? existing.disposition;
  if (parsed.action === 'close' && !effectiveDisposition) {
    throw new Error('A disposition is required to close an NCR');
  }

  const baseResult: TransitionNcrActionResult = {
    preview: true,
    action: parsed.action,
    ncrId: existing.id,
    ncrNumber: existing.ncrNumber,
    currentStatus: existing.status,
    targetStatus: parsed.action === 'close' ? 'closed' : 'cancelled',
    disposition: effectiveDisposition,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  let updated: NonConformanceReport;
  if (parsed.action === 'close') {
    if (parsed.disposition || parsed.rootCause) {
      await qualityApi.updateNcr(existing.id, {
        disposition: parsed.disposition,
        rootCause: parsed.rootCause || undefined,
      });
    }
    updated = await qualityApi.closeNcr(existing.id);
  } else {
    updated = await qualityApi.updateNcr(existing.id, { status: 'cancelled' });
  }

  return {
    ...baseResult,
    preview: false,
    targetStatus: updated.status,
    actor,
    ncr: updated,
  };
}

// ============================================================================
// Fulfillment — Reads & Preview-First Write Actions
// ============================================================================

/** Waves, optionally narrowed to a single status (filtered server-side). */
export async function getFulfillmentWaves(status?: string): Promise<Wave[]> {
  await requireAdminSession();
  if (status !== undefined) {
    assertNonEmpty(status, 'status');
  }
  const waves = await fulfillmentApi.listWaves();
  return status === undefined ? waves : waves.filter((wave) => wave.status === status);
}

export async function getPickTasks(): Promise<PickTask[]> {
  await requireAdminSession();
  return fulfillmentApi.listPicks();
}

/** Waves + pick tasks in one round trip for the fulfillment page. */
export async function getFulfillmentPageData(): Promise<{
  waves: Wave[];
  picks: PickTask[];
}> {
  await requireAdminSession();
  const [waves, picks] = await Promise.all([
    fulfillmentApi.listWaves(),
    fulfillmentApi.listPicks(),
  ]);
  return { waves, picks };
}

const createWaveSchema = z.object({
  warehouseId: z
    .number()
    .int('warehouseId must be a positive integer')
    .positive('warehouseId must be a positive integer'),
  orderIds: z
    .array(z.string().trim().min(1, 'Order ID cannot be blank'))
    .min(1, 'At least one order ID is required'),
  priority: z.number().int().min(0).max(100).optional(),
  notes: z.string().trim().max(500).optional(),
  apply: z.boolean().optional(),
});

export type CreateWaveSubmission = z.infer<typeof createWaveSchema>;

export interface CreateWaveActionResult {
  preview: boolean;
  warehouseId: number;
  orderIds: string[];
  orderCount: number;
  priority: number;
  notes?: string;
  actor?: string;
  wave?: Wave;
}

/** Preview or create a fulfillment wave. */
export async function previewOrCreateWave(
  input: CreateWaveSubmission,
): Promise<CreateWaveActionResult> {
  await requireAdminSession();
  const parsed = createWaveSchema.parse(input);
  const uniqueOrderIds = Array.from(new Set(parsed.orderIds));

  const baseResult: CreateWaveActionResult = {
    preview: true,
    warehouseId: parsed.warehouseId,
    orderIds: uniqueOrderIds,
    orderCount: uniqueOrderIds.length,
    priority: parsed.priority ?? 0,
    notes: parsed.notes || undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const wave = await fulfillmentApi.createWave({
    warehouseId: parsed.warehouseId,
    orderIds: uniqueOrderIds,
    priority: parsed.priority,
    notes: parsed.notes || undefined,
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    wave,
  };
}

const transitionWaveSchema = z.object({
  waveId: z.string().trim().min(1, 'waveId is required'),
  action: z.enum(['release', 'complete', 'cancel']),
  apply: z.boolean().optional(),
});

export type TransitionWaveSubmission = z.infer<typeof transitionWaveSchema>;

export interface TransitionWaveActionResult {
  preview: boolean;
  action: 'release' | 'complete' | 'cancel';
  waveId: string;
  waveNumber: string;
  currentStatus: string;
  targetStatus: string;
  actor?: string;
  wave?: Wave;
}

const WAVE_TARGET_STATUS: Record<TransitionWaveSubmission['action'], string> = {
  release: 'released',
  complete: 'completed',
  cancel: 'cancelled',
};

/** Preview or commit a fulfillment wave transition (`release`, `complete`, `cancel`). */
export async function transitionFulfillmentWave(
  input: TransitionWaveSubmission,
): Promise<TransitionWaveActionResult> {
  await requireAdminSession();
  const parsed = transitionWaveSchema.parse(input);
  const existing = await fulfillmentApi.getWave(parsed.waveId);
  if (!existing) {
    throw new Error(`Wave not found: ${parsed.waveId}`);
  }

  const currentStatus = normalizeStatus(existing.status);
  if (parsed.action === 'release' && !['draft', 'created'].includes(currentStatus)) {
    throw new Error(`Only draft waves can be released (current status: ${existing.status})`);
  }
  if (
    parsed.action === 'complete' &&
    !['released', 'in_progress', 'picking'].includes(currentStatus)
  ) {
    throw new Error(`Wave ${existing.waveNumber} must be released or in progress before completion`);
  }
  if (parsed.action === 'cancel' && ['completed', 'cancelled'].includes(currentStatus)) {
    throw new Error(`Wave ${existing.waveNumber} is already ${existing.status}`);
  }

  const baseResult: TransitionWaveActionResult = {
    preview: true,
    action: parsed.action,
    waveId: existing.id,
    waveNumber: existing.waveNumber,
    currentStatus: existing.status,
    targetStatus: WAVE_TARGET_STATUS[parsed.action],
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  let updated: Wave;
  if (parsed.action === 'release') {
    updated = await fulfillmentApi.releaseWave(existing.id);
  } else if (parsed.action === 'complete') {
    updated = await fulfillmentApi.completeWave(existing.id);
  } else {
    updated = await fulfillmentApi.cancelWave(existing.id);
  }

  return {
    ...baseResult,
    preview: false,
    targetStatus: updated.status,
    actor,
    wave: updated,
  };
}

const transitionPickSchema = z.object({
  pickId: z.string().trim().min(1, 'pickId is required'),
  action: z.enum(['assign', 'start', 'cancel']),
  assignedTo: z.string().trim().max(120).optional(),
  apply: z.boolean().optional(),
});

export type TransitionPickSubmission = z.infer<typeof transitionPickSchema>;

export interface TransitionPickActionResult {
  preview: boolean;
  action: 'assign' | 'start' | 'cancel';
  pickId: string;
  sku: string;
  currentStatus: string;
  targetStatus: string;
  assignedTo?: string;
  actor?: string;
  pick?: PickTask;
}

const PICK_TARGET_STATUS: Record<TransitionPickSubmission['action'], string> = {
  assign: 'assigned',
  start: 'in_progress',
  cancel: 'cancelled',
};

/** Preview or commit a pick-task lifecycle action (`assign`, `start`, `cancel`). */
export async function transitionPickTask(
  input: TransitionPickSubmission,
): Promise<TransitionPickActionResult> {
  await requireAdminSession();
  const parsed = transitionPickSchema.parse(input);
  const existing = await fulfillmentApi.getPick(parsed.pickId);
  if (!existing) {
    throw new Error(`Pick task not found: ${parsed.pickId}`);
  }

  const currentStatus = normalizeStatus(existing.status);
  if (parsed.action === 'assign') {
    if (!parsed.assignedTo) {
      throw new Error('Assignee is required when assigning a pick task');
    }
    if (!['pending', 'assigned'].includes(currentStatus)) {
      throw new Error(`Pick task ${existing.id} cannot be assigned from status ${existing.status}`);
    }
  }
  if (parsed.action === 'start' && !['pending', 'assigned'].includes(currentStatus)) {
    throw new Error(`Pick task ${existing.id} cannot be started from status ${existing.status}`);
  }
  if (parsed.action === 'cancel' && ['completed', 'picked', 'short', 'cancelled'].includes(currentStatus)) {
    throw new Error(`Pick task ${existing.id} cannot be cancelled from status ${existing.status}`);
  }

  const baseResult: TransitionPickActionResult = {
    preview: true,
    action: parsed.action,
    pickId: existing.id,
    sku: existing.sku,
    currentStatus: existing.status,
    targetStatus: PICK_TARGET_STATUS[parsed.action],
    assignedTo: parsed.action === 'assign' ? parsed.assignedTo : existing.assignedTo,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  let updated: PickTask;
  if (parsed.action === 'assign') {
    updated = await fulfillmentApi.assignPick(existing.id, parsed.assignedTo!);
  } else if (parsed.action === 'start') {
    updated = await fulfillmentApi.startPick(existing.id);
  } else {
    updated = await fulfillmentApi.cancelPick(existing.id);
  }

  return {
    ...baseResult,
    preview: false,
    targetStatus: updated.status,
    actor,
    pick: updated,
  };
}

// ============================================================================
// Traceability (lots, serials, receipts)
// ============================================================================

/** Lots, optionally narrowed to a single status (filtered server-side). */
export async function getLots(status?: string): Promise<Lot[]> {
  await requireAdminSession();
  if (status !== undefined) {
    assertNonEmpty(status, 'status');
  }
  const lots = await lotsApi.list();
  return status === undefined ? lots : lots.filter((lot) => lot.status === status);
}

export async function getSerials(): Promise<SerialNumber[]> {
  await requireAdminSession();
  return serialsApi.list();
}

export async function getReceipts(): Promise<Receipt[]> {
  await requireAdminSession();
  return receivingApi.listReceipts();
}

/** Lots + serials + receipts in one round trip for the traceability page. */
export async function getTraceabilityPageData(): Promise<{
  lots: Lot[];
  serials: SerialNumber[];
  receipts: Receipt[];
}> {
  await requireAdminSession();
  const [lots, serials, receipts] = await Promise.all([
    lotsApi.list(),
    serialsApi.list(),
    receivingApi.listReceipts(),
  ]);
  return { lots, serials, receipts };
}

const createLotSchema = z.object({
  sku: z.string().trim().min(1, 'SKU is required').max(120),
  lotNumber: z.string().trim().max(120).optional(),
  quantityProducedExact: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Quantity produced must be an exact positive decimal'),
  expirationDate: z.string().trim().max(64).optional(),
  supplierLotNumber: z.string().trim().max(120).optional(),
  apply: z.boolean().optional(),
});

export type CreateLotSubmission = z.infer<typeof createLotSchema>;

export interface CreateLotActionResult {
  preview: boolean;
  sku: string;
  lotNumber?: string;
  quantityProducedExact: string;
  expirationDate?: string;
  supplierLotNumber?: string;
  actor?: string;
  lot?: Lot;
}

/** Preview or register a production/inventory lot. */
export async function previewOrCreateLot(
  input: CreateLotSubmission,
): Promise<CreateLotActionResult> {
  await requireAdminSession();
  const parsed = createLotSchema.parse(input);
  if (!isPositiveDecimal(parsed.quantityProducedExact)) {
    throw new Error('Quantity produced must be greater than zero');
  }
  const baseResult: CreateLotActionResult = {
    preview: true,
    sku: parsed.sku,
    lotNumber: parsed.lotNumber || undefined,
    quantityProducedExact: parsed.quantityProducedExact,
    expirationDate: parsed.expirationDate || undefined,
    supplierLotNumber: parsed.supplierLotNumber || undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const lot = await lotsApi.create({
    sku: parsed.sku,
    lotNumber: parsed.lotNumber || undefined,
    quantityProduced: Number(parsed.quantityProducedExact),
    expirationDate: parsed.expirationDate || undefined,
    supplierLotNumber: parsed.supplierLotNumber || undefined,
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    lot,
  };
}

const transitionLotSchema = z.object({
  lotId: z.string().trim().min(1, 'lotId is required'),
  action: z.enum(['quarantine', 'release_quarantine']),
  reason: z.string().trim().max(300).optional(),
  apply: z.boolean().optional(),
});

export type TransitionLotSubmission = z.infer<typeof transitionLotSchema>;

export interface TransitionLotActionResult {
  preview: boolean;
  action: 'quarantine' | 'release_quarantine';
  lotId: string;
  lotNumber: string;
  currentStatus: string;
  targetStatus: string;
  reason?: string;
  actor?: string;
  lot?: Lot;
}

/** Preview or commit a lot quarantine or release-quarantine transition. */
export async function transitionLot(
  input: TransitionLotSubmission,
): Promise<TransitionLotActionResult> {
  await requireAdminSession();
  const parsed = transitionLotSchema.parse(input);
  const existing = await lotsApi.get(parsed.lotId);
  if (!existing) {
    throw new Error(`Lot not found: ${parsed.lotId}`);
  }

  const currentStatus = normalizeStatus(existing.status);
  if (parsed.action === 'quarantine') {
    if (!parsed.reason) {
      throw new Error('Quarantine reason is required');
    }
    if (currentStatus !== 'active') {
      throw new Error(`Only active lots can be quarantined (current status: ${existing.status})`);
    }
  }
  if (
    parsed.action === 'release_quarantine' &&
    !['quarantine', 'quarantined'].includes(currentStatus)
  ) {
    throw new Error(
      `Only quarantined lots can be released (current status: ${existing.status})`,
    );
  }

  const baseResult: TransitionLotActionResult = {
    preview: true,
    action: parsed.action,
    lotId: existing.id,
    lotNumber: existing.lotNumber,
    currentStatus: existing.status,
    targetStatus: parsed.action === 'quarantine' ? 'quarantined' : 'active',
    reason: parsed.reason || undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const updated =
    parsed.action === 'quarantine'
      ? await lotsApi.quarantine(existing.id, parsed.reason!)
      : await lotsApi.releaseQuarantine(existing.id);

  return {
    ...baseResult,
    preview: false,
    targetStatus: updated.status,
    actor,
    lot: updated,
  };
}

const createSerialSchema = z.object({
  sku: z.string().trim().min(1, 'SKU is required').max(120),
  serial: z.string().trim().max(120).optional(),
  lotNumber: z.string().trim().max(120).optional(),
  apply: z.boolean().optional(),
});

export type CreateSerialSubmission = z.infer<typeof createSerialSchema>;

export interface CreateSerialActionResult {
  preview: boolean;
  sku: string;
  serial?: string;
  lotNumber?: string;
  actor?: string;
  serialNumber?: SerialNumber;
}

/** Preview or register a serial number. */
export async function previewOrCreateSerial(
  input: CreateSerialSubmission,
): Promise<CreateSerialActionResult> {
  await requireAdminSession();
  const parsed = createSerialSchema.parse(input);
  const baseResult: CreateSerialActionResult = {
    preview: true,
    sku: parsed.sku,
    serial: parsed.serial || undefined,
    lotNumber: parsed.lotNumber || undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const serialNumber = await serialsApi.create({
    sku: parsed.sku,
    serial: parsed.serial || undefined,
    lotNumber: parsed.lotNumber || undefined,
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    serialNumber,
  };
}

const quarantineSerialSchema = z.object({
  serialId: z.string().trim().min(1, 'serialId is required'),
  reason: z.string().trim().min(1, 'Quarantine reason is required').max(300),
  apply: z.boolean().optional(),
});

export type QuarantineSerialSubmission = z.infer<typeof quarantineSerialSchema>;

export interface QuarantineSerialActionResult {
  preview: boolean;
  serialId: string;
  serial: string;
  currentStatus: string;
  targetStatus: string;
  reason: string;
  actor?: string;
  serialNumber?: SerialNumber;
}

/** Preview or quarantine a serial number. */
export async function quarantineSerialNumber(
  input: QuarantineSerialSubmission,
): Promise<QuarantineSerialActionResult> {
  await requireAdminSession();
  const parsed = quarantineSerialSchema.parse(input);
  const existing = await serialsApi.get(parsed.serialId);
  if (!existing) {
    throw new Error(`Serial number not found: ${parsed.serialId}`);
  }
  const currentStatus = normalizeStatus(existing.status);
  if (['quarantined', 'quarantine', 'scrapped'].includes(currentStatus)) {
    throw new Error(`Serial ${existing.serial} is already ${existing.status}`);
  }

  const baseResult: QuarantineSerialActionResult = {
    preview: true,
    serialId: existing.id,
    serial: existing.serial,
    currentStatus: existing.status,
    targetStatus: 'quarantined',
    reason: parsed.reason,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const updated = await serialsApi.quarantine(existing.id, parsed.reason);
  return {
    ...baseResult,
    preview: false,
    targetStatus: updated.status,
    actor,
    serialNumber: updated,
  };
}

const createReceiptSchema = z.object({
  receiptType: z.enum(['purchase_order', 'return', 'transfer', 'adjustment']),
  warehouseId: z
    .number()
    .int('warehouseId must be a positive integer')
    .positive('warehouseId must be a positive integer'),
  carrier: z.string().trim().max(120).optional(),
  trackingNumber: z.string().trim().max(120).optional(),
  sku: z.string().trim().max(120).optional(),
  expectedQuantityExact: z
    .string()
    .trim()
    .regex(DECIMAL_STRING, 'Expected quantity must be an exact positive decimal')
    .optional(),
  apply: z.boolean().optional(),
});

export type CreateReceiptSubmission = z.infer<typeof createReceiptSchema>;

export interface CreateReceiptActionResult {
  preview: boolean;
  receiptType: string;
  warehouseId: number;
  carrier?: string;
  trackingNumber?: string;
  sku?: string;
  expectedQuantityExact?: string;
  actor?: string;
  receipt?: Receipt;
}

/** Preview or create an inbound goods receipt. */
export async function previewOrCreateReceipt(
  input: CreateReceiptSubmission,
): Promise<CreateReceiptActionResult> {
  await requireAdminSession();
  const parsed = createReceiptSchema.parse(input);
  if (parsed.expectedQuantityExact && !isPositiveDecimal(parsed.expectedQuantityExact)) {
    throw new Error('Expected quantity must be greater than zero');
  }
  const hasLine = Boolean(parsed.sku && parsed.expectedQuantityExact);
  const baseResult: CreateReceiptActionResult = {
    preview: true,
    receiptType: parsed.receiptType,
    warehouseId: parsed.warehouseId,
    carrier: parsed.carrier || undefined,
    trackingNumber: parsed.trackingNumber || undefined,
    sku: hasLine ? parsed.sku : undefined,
    expectedQuantityExact: hasLine ? parsed.expectedQuantityExact : undefined,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const receipt = await receivingApi.createReceipt({
    receiptType: parsed.receiptType,
    warehouseId: parsed.warehouseId,
    carrier: parsed.carrier || undefined,
    trackingNumber: parsed.trackingNumber || undefined,
    items: hasLine
      ? [{ sku: parsed.sku!, expectedQuantityExact: parsed.expectedQuantityExact! }]
      : undefined,
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    receipt,
  };
}

const transitionReceiptSchema = z.object({
  receiptId: z.string().trim().min(1, 'receiptId is required'),
  action: z.enum(['start', 'complete', 'cancel']),
  apply: z.boolean().optional(),
});

export type TransitionReceiptSubmission = z.infer<typeof transitionReceiptSchema>;

export interface TransitionReceiptActionResult {
  preview: boolean;
  action: 'start' | 'complete' | 'cancel';
  receiptId: string;
  receiptNumber: string;
  currentStatus: string;
  targetStatus: string;
  actor?: string;
  receipt?: Receipt;
}

const RECEIPT_TARGET_STATUS: Record<TransitionReceiptSubmission['action'], string> = {
  start: 'in_progress',
  complete: 'completed',
  cancel: 'cancelled',
};

/** Preview or commit an inbound receipt lifecycle transition (`start`, `complete`, `cancel`). */
export async function transitionReceipt(
  input: TransitionReceiptSubmission,
): Promise<TransitionReceiptActionResult> {
  await requireAdminSession();
  const parsed = transitionReceiptSchema.parse(input);
  const existing = await receivingApi.getReceipt(parsed.receiptId);
  if (!existing) {
    throw new Error(`Receipt not found: ${parsed.receiptId}`);
  }

  const currentStatus = normalizeStatus(existing.status);
  if (parsed.action === 'start' && !['expected', 'pending'].includes(currentStatus)) {
    throw new Error(
      `Receipt ${existing.receiptNumber} cannot be started from status ${existing.status}`,
    );
  }
  if (
    parsed.action === 'complete' &&
    !['in_progress', 'inprogress', 'receiving', 'received'].includes(currentStatus)
  ) {
    throw new Error(
      `Receipt ${existing.receiptNumber} must be in progress before completion (current status: ${existing.status})`,
    );
  }
  if (
    parsed.action === 'cancel' &&
    !['expected', 'pending', 'in_progress', 'inprogress', 'receiving'].includes(currentStatus)
  ) {
    throw new Error(
      `Receipt ${existing.receiptNumber} cannot be cancelled from status ${existing.status}`,
    );
  }

  const baseResult: TransitionReceiptActionResult = {
    preview: true,
    action: parsed.action,
    receiptId: existing.id,
    receiptNumber: existing.receiptNumber,
    currentStatus: existing.status,
    targetStatus: RECEIPT_TARGET_STATUS[parsed.action],
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  let updated: Receipt;
  if (parsed.action === 'start') {
    updated = await receivingApi.startReceiving(existing.id);
  } else if (parsed.action === 'complete') {
    updated = await receivingApi.completeReceiving(existing.id);
  } else {
    updated = await receivingApi.cancelReceipt(existing.id);
  }

  return {
    ...baseResult,
    preview: false,
    targetStatus: updated.status,
    actor,
    receipt: updated,
  };
}
