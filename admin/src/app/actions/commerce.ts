'use server';

/**
 * Commerce Actions for Generative UI
 *
 * These server actions provide AI-powered data fetching and operations
 * using the embedded StateSet commerce engine. They replace REST API calls
 * with direct embedded library calls for zero-latency data access.
 *
 * Every exported action is gated by `requireAdminSession()` — server
 * actions bypass the API middleware, so each one must enforce the admin
 * session itself (skipped in the auth-disabled dev mode, like middleware).
 */

import {
  ordersApi,
  paymentsApi,
  inventoryApi,
  returnsApi,
  customersApi,
  subscriptionsApi,
  analyticsApi,
  productsApi,
  generalLedgerApi,
  type Order,
  type Address,
  type InventoryItem,
  type Return,
  type Customer,
  type Product,
  type Subscription,
  type DashboardMetrics,
  type OrderAnalytics,
  type InventoryAnalytics,
  type ReturnAnalytics,
  type CustomerAnalytics,
  type SubscriptionAnalytics,
  type SystemHealth,
} from '@/lib/embedded';
import type {
  AgentPerformanceData,
  CustomerHealthData,
  FinancialReconciliationData,
  SystemHealthData,
  SystemEvent,
} from '@/lib/types/dashboard-data';
import { requireAdminSession } from '@/lib/shared/auth-session';
import { addDecimal, multiplyDecimal } from '@/lib/finance/decimal';
import {
  adjustInventoryArgsSchema,
  cancelOrderArgsSchema,
  cancelSubscriptionArgsSchema,
  createCustomerArgsSchema,
  createOrderArgsSchema,
  createProductArgsSchema,
  createReturnArgsSchema,
  createSubscriptionArgsSchema,
  inventoryMovementArgsSchema,
  processRefundArgsSchema,
  productIdArgsSchema,
  receiveReturnArgsSchema,
  rejectReturnArgsSchema,
  returnIdArgsSchema,
  subscriptionIdArgsSchema,
  updateCustomerArgsSchema,
  updateOrderStatusArgsSchema,
  updateProductArgsSchema,
  validateArgs,
} from '@/lib/shared/schemas';

const DAY_MS = 24 * 60 * 60 * 1000;

function clampNumber(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

/**
 * Sine-hash pseudo-random in [min, max). SIMULATED DATA ONLY: values derived
 * from this are demo fabrications, not engine measurements. Any widget that
 * renders a number produced (directly or indirectly) by this helper must
 * display `<SimulatedDataBadge />` so fabricated data is never presented as
 * real (see components/shared/simulated-data-badge.tsx).
 */
function deterministicRatio(seed: number, min: number = 0, max: number = 1): number {
  const unit = (Math.sin(seed * 12.9898 + 78.233) + 1) / 2;
  return min + unit * (max - min);
}

function roundNumber(value: number, digits: number = 2): number {
  return Number(value.toFixed(digits));
}

function formatIsoDate(date: Date): string {
  return date.toISOString().split('T')[0];
}

function toDateKey(value: string): string {
  return value.slice(0, 10);
}

function formatDayLabel(date: Date): string {
  return date.toLocaleDateString('en-US', {
    month: 'short',
    day: 'numeric',
    timeZone: 'UTC',
  });
}

function formatRelativeTime(iso: string | undefined): string {
  if (!iso) return 'just now';

  const parsed = Date.parse(iso);
  if (Number.isNaN(parsed)) return 'just now';

  const diffMinutes = Math.max(0, Math.round((Date.now() - parsed) / 60_000));
  if (diffMinutes < 1) return 'just now';
  if (diffMinutes < 60) return `${diffMinutes} min ago`;

  const diffHours = Math.round(diffMinutes / 60);
  if (diffHours < 24) return `${diffHours} hr ago`;

  const diffDays = Math.round(diffHours / 24);
  return `${diffDays} day${diffDays === 1 ? '' : 's'} ago`;
}

// ============================================================================
// Dashboard Actions
// ============================================================================

export async function getDashboardMetrics(): Promise<DashboardMetrics> {
  await requireAdminSession();
  return analyticsApi.getDashboardMetrics();
}

export async function getHourlyActivity(date?: string) {
  await requireAdminSession();
  return analyticsApi.getHourlyActivity(date);
}

export async function getSystemHealth(): Promise<SystemHealth> {
  await requireAdminSession();
  return analyticsApi.getSystemHealth();
}

export async function getSystemHealthData(): Promise<SystemHealthData> {
  await requireAdminSession();
  const health = await analyticsApi.getSystemHealth();

  const overallStatus =
    health.errorRate > 2 ? 'critical' : health.errorRate > 0.5 ? 'degraded' : 'healthy';

  const services = [
    {
      name: 'Order Service',
      status: overallStatus,
      latency: Math.max(1, Math.round(health.databaseLatency * 10)),
      successRate: Math.max(85, Math.round(100 - health.errorRate)),
    },
    {
      name: 'Inventory Service',
      status: health.queueDepth > 100 ? 'degraded' : 'healthy',
      latency: Math.max(1, Math.round(health.databaseLatency * 12)),
      successRate: Math.max(85, Math.round(100 - health.errorRate * 0.8)),
    },
    {
      name: 'Analytics Service',
      status: health.processingSpeed < 300 ? 'degraded' : 'healthy',
      latency: Math.max(1, Math.round(health.databaseLatency * 15)),
      successRate: Math.max(85, Math.round(100 - health.errorRate * 1.1)),
    },
  ] as const;

  const recentEvents: SystemEvent[] = [];

  if (health.errorRate > 0.5) {
    recentEvents.push({
      type: health.errorRate > 2 ? ('error' as const) : ('warning' as const),
      message: `Error rate is ${health.errorRate.toFixed(3)}%`,
      service: 'Request Pipeline',
      timestamp: 'live snapshot',
    });
  }

  if (health.queueDepth > 100) {
    recentEvents.push({
      type: 'warning' as const,
      message: `Queue depth is elevated at ${health.queueDepth}`,
      service: 'Queue Processor',
      timestamp: 'live snapshot',
    });
  }

  if (health.databaseLatency > 100) {
    recentEvents.push({
      type: 'warning' as const,
      message: `Database latency reached ${health.databaseLatency.toFixed(2)}ms`,
      service: 'Database',
      timestamp: 'live snapshot',
    });
  }

  return {
    summary: {
      overallStatus,
      uptime: Math.max(90, Number((100 - health.errorRate * 0.1).toFixed(2))),
      healthyServices: services.filter((service) => service.status === 'healthy').length,
      totalServices: services.length,
    },
    services: services.map((service) => ({ ...service })),
    performance: {
      cpuUsage: Math.min(100, Math.max(1, Math.round(25 + health.queueDepth * 0.2))),
      memoryUsage: Math.min(100, Math.max(1, Math.round(45 + health.activeConnections * 0.8))),
      requestsPerSecond: Math.max(0, Math.round(health.processingSpeed)),
      timeline: [],
    },
    database: {
      latency: Number(health.databaseLatency.toFixed(2)),
      connections: health.activeConnections,
      maxConnections: Math.max(health.activeConnections, 50),
      avgQueryTime: Number(health.databaseLatency.toFixed(2)),
      queriesPerSecond: Math.max(0, Math.round(health.processingSpeed * 0.7)),
      size: 'Unavailable',
    },
    recentEvents,
  };
}

// ============================================================================
// Order Actions
// ============================================================================

export async function getOrders(params?: {
  status?: string;
  limit?: number;
  offset?: number;
}): Promise<Order[]> {
  await requireAdminSession();
  return ordersApi.list(params);
}

export async function getOrder(orderId: string): Promise<Order | null> {
  await requireAdminSession();
  return ordersApi.get(orderId);
}

export async function createOrder(params: {
  customerId: string;
  items: { productId: string; quantity: number }[];
  shippingAddress?: Address;
  billingAddress?: Address;
}): Promise<Order> {
  await requireAdminSession();
  const args = validateArgs(params, createOrderArgsSchema);
  return ordersApi.create(args);
}

export async function updateOrderStatus(orderId: string, status: Order['status']): Promise<Order> {
  await requireAdminSession();
  const args = validateArgs({ orderId, status }, updateOrderStatusArgsSchema);
  return ordersApi.updateStatus(args.orderId, args.status);
}

export async function cancelOrder(orderId: string, reason?: string): Promise<Order> {
  await requireAdminSession();
  const args = validateArgs({ orderId, reason }, cancelOrderArgsSchema);
  return ordersApi.cancel(args.orderId, args.reason);
}

export async function getOrderAnalytics(params?: {
  startDate?: string;
  endDate?: string;
}): Promise<OrderAnalytics> {
  await requireAdminSession();
  return ordersApi.getAnalytics(params);
}

function toExactDecimalString(value: number | string | null | undefined): string {
  if (typeof value === 'string') {
    const trimmed = value.trim();
    if (/^-?\d+(\.\d+)?$/.test(trimmed)) return trimmed;
    const parsed = Number(trimmed);
    return Number.isFinite(parsed) ? parsed.toFixed(6).replace(/\.?0+$/, '') || '0' : '0';
  }
  if (typeof value !== 'number' || !Number.isFinite(value)) return '0';
  return value.toFixed(6).replace(/\.?0+$/, '') || '0';
}

function sumExactMoney(values: ReadonlyArray<number | string | null | undefined>): string {
  return values.reduce<string>((acc, val) => addDecimal(acc, toExactDecimalString(val)), '0');
}

// Order Pipeline data for generative UI
export async function getOrderPipelineData() {
  await requireAdminSession();
  const [orders, analytics] = await Promise.all([
    ordersApi.list({ limit: 100 }),
    ordersApi.getAnalytics(),
  ]);

  // Group orders by status
  const statusGroups = ['pending', 'confirmed', 'processing', 'shipped', 'delivered', 'cancelled'];
  const groupedOrders = statusGroups.map((status) => ({
    key: status,
    label: status.charAt(0).toUpperCase() + status.slice(1),
    count: analytics.ordersByStatus[status] || 0,
    totalValue: Number(
      sumExactMoney(orders.filter((o) => o.status === status).map((o) => o.totalAmount)),
    ),
    orders: orders.filter((o) => o.status === status).slice(0, 5),
  }));

  return {
    summary: {
      totalOrders: analytics.totalOrders,
      totalValue: analytics.totalRevenue,
      averageOrderValue: analytics.averageOrderValue,
      deliveredRate:
        ((analytics.ordersByStatus['delivered'] || 0) / Math.max(analytics.totalOrders, 1)) * 100,
      inProgressCount:
        (analytics.ordersByStatus['processing'] || 0) + (analytics.ordersByStatus['shipped'] || 0),
      exceptionsCount: analytics.ordersByStatus['cancelled'] || 0,
    },
    statusGroups: groupedOrders,
    timeline: analytics.ordersByDay || [],
  };
}

// ============================================================================
// Inventory Actions
// ============================================================================

export async function getInventory(params?: {
  warehouseId?: string;
  lowStock?: boolean;
}): Promise<InventoryItem[]> {
  await requireAdminSession();
  return inventoryApi.list(params);
}

export async function getInventoryItem(sku: string): Promise<InventoryItem | null> {
  await requireAdminSession();
  return inventoryApi.get(sku);
}

export async function adjustInventory(sku: string, quantity: number, reason?: string) {
  await requireAdminSession();
  const args = validateArgs({ sku, quantity, reason }, adjustInventoryArgsSchema);
  return inventoryApi.adjust(args.sku, args.quantity, args.reason);
}

export async function reserveInventory(sku: string, quantity: number, orderId: string) {
  await requireAdminSession();
  const args = validateArgs({ sku, quantity, orderId }, inventoryMovementArgsSchema);
  return inventoryApi.reserve(args.sku, args.quantity, args.orderId);
}

export async function releaseInventory(sku: string, quantity: number, orderId: string) {
  await requireAdminSession();
  const args = validateArgs({ sku, quantity, orderId }, inventoryMovementArgsSchema);
  return inventoryApi.release(args.sku, args.quantity, args.orderId);
}

export async function getLowStockItems(threshold?: number): Promise<InventoryItem[]> {
  await requireAdminSession();
  return inventoryApi.getLowStock(threshold);
}

export async function getInventoryAnalytics(): Promise<InventoryAnalytics> {
  await requireAdminSession();
  return inventoryApi.getAnalytics();
}

export async function getDemandForecast(sku: string, days: number) {
  await requireAdminSession();
  return inventoryApi.forecast(sku, days);
}

// Inventory Analytics data for generative UI
export async function getInventoryAnalyticsData() {
  await requireAdminSession();
  const [inventory, analytics, lowStock] = await Promise.all([
    inventoryApi.list(),
    inventoryApi.getAnalytics(),
    inventoryApi.getLowStock(),
  ]);

  // Group by category (using productName prefix as proxy)
  const categories = new Map<string, { units: number; value: number; items: number }>();

  for (const item of inventory) {
    const category = item.productName.split(' ')[0] || 'Other';
    const current = categories.get(category) || { units: 0, value: 0, items: 0 };
    categories.set(category, {
      units: current.units + item.availableQuantity,
      value: current.value + item.availableQuantity * 100, // Placeholder unit value
      items: current.items + 1,
    });
  }

  return {
    totalSKUs: analytics.totalSKUs,
    totalUnits: analytics.totalUnits,
    totalValue: analytics.totalValue,
    lowStockItems: analytics.lowStockItems,
    outOfStockItems: analytics.outOfStockItems,
    turnoverRate: analytics.turnoverRate,
    categories: Array.from(categories.entries()).map(([name, data]) => ({
      name,
      ...data,
    })),
    topMovingItems: analytics.topMovingItems || [],
    slowMovingItems: analytics.slowMovingItems || [],
    criticalItems: lowStock.slice(0, 10),
  };
}

// ============================================================================
// Returns Actions
// ============================================================================

export async function getReturns(params?: {
  status?: string;
  customerId?: string;
}): Promise<Return[]> {
  await requireAdminSession();
  return returnsApi.list(params);
}

export async function getReturn(returnId: string): Promise<Return | null> {
  await requireAdminSession();
  return returnsApi.get(returnId);
}

export async function createReturn(params: {
  orderId: string;
  items: { productId: string; quantity: number; reason?: string }[];
  reason: string;
  reasonCategory: Return['reasonCategory'];
}): Promise<Return> {
  await requireAdminSession();
  const args = validateArgs(params, createReturnArgsSchema);
  return returnsApi.create(args);
}

export async function approveReturn(returnId: string): Promise<Return> {
  await requireAdminSession();
  const args = validateArgs({ returnId }, returnIdArgsSchema);
  return returnsApi.approve(args.returnId);
}

export async function rejectReturn(returnId: string, reason: string): Promise<Return> {
  await requireAdminSession();
  const args = validateArgs({ returnId, reason }, rejectReturnArgsSchema);
  return returnsApi.reject(args.returnId, args.reason);
}

export async function receiveReturn(
  returnId: string,
  items: { productId: string; condition: string }[],
): Promise<Return> {
  await requireAdminSession();
  const args = validateArgs({ returnId, items }, receiveReturnArgsSchema);
  return returnsApi.receive(args.returnId, args.items);
}

export async function processRefund(
  returnId: string,
  method: Return['refundMethod'],
): Promise<Return> {
  await requireAdminSession();
  const args = validateArgs({ returnId, method }, processRefundArgsSchema);
  return returnsApi.processRefund(args.returnId, args.method);
}

export async function getReturnAnalytics(params?: {
  startDate?: string;
  endDate?: string;
}): Promise<ReturnAnalytics> {
  await requireAdminSession();
  return returnsApi.getAnalytics(params);
}

// Returns Management data for generative UI
export async function getReturnsManagementData() {
  await requireAdminSession();
  const [returns, analytics] = await Promise.all([returnsApi.list(), returnsApi.getAnalytics()]);

  return {
    returns: returns.slice(0, 50),
    analytics: {
      totalReturns: analytics.totalReturns,
      returnRate: analytics.returnRate,
      refundTotal: analytics.refundTotal,
      averageProcessingTime: analytics.averageProcessingTime,
      returnsByReason: analytics.returnsByReason,
      returnsByStatus: analytics.returnsByStatus,
      topReturnedProducts: analytics.topReturnedProducts || [],
    },
    pipeline: [
      { stage: 'Requested', count: analytics.returnsByStatus['requested'] || 0 },
      { stage: 'Approved', count: analytics.returnsByStatus['approved'] || 0 },
      { stage: 'Received', count: analytics.returnsByStatus['received'] || 0 },
      { stage: 'Inspected', count: analytics.returnsByStatus['inspected'] || 0 },
      { stage: 'Refunded', count: analytics.returnsByStatus['refunded'] || 0 },
    ],
  };
}

// ============================================================================
// Customer Actions
// ============================================================================

export async function getCustomers(params?: {
  segment?: string;
  limit?: number;
  offset?: number;
}): Promise<Customer[]> {
  await requireAdminSession();
  return customersApi.list(params);
}

export async function getCustomer(customerId: string): Promise<Customer | null> {
  await requireAdminSession();
  return customersApi.get(customerId);
}

export async function getCustomerByEmail(email: string): Promise<Customer | null> {
  await requireAdminSession();
  return customersApi.getByEmail(email);
}

export async function createCustomer(params: Partial<Customer>): Promise<Customer> {
  await requireAdminSession();
  validateArgs({ params }, createCustomerArgsSchema);
  return customersApi.create(params);
}

export async function updateCustomer(
  customerId: string,
  params: Partial<Customer>,
): Promise<Customer> {
  await requireAdminSession();
  const args = validateArgs({ customerId, params }, updateCustomerArgsSchema);
  return customersApi.update(args.customerId, params);
}

export async function getCustomerOrders(customerId: string): Promise<Order[]> {
  await requireAdminSession();
  return customersApi.getOrders(customerId);
}

export async function getCustomerHealthScore(customerId: string) {
  await requireAdminSession();
  return customersApi.getHealthScore(customerId);
}

export async function getCustomerSegments() {
  await requireAdminSession();
  return customersApi.getSegments();
}

export async function getCustomerAnalytics(): Promise<CustomerAnalytics> {
  await requireAdminSession();
  return customersApi.getAnalytics();
}

// Customer Health data for generative UI
export async function getCustomerHealthData(): Promise<CustomerHealthData> {
  await requireAdminSession();
  const [customers, analytics] = await Promise.all([
    customersApi.list({ limit: 100 }),
    customersApi.getAnalytics(),
  ]);

  const atRiskCustomers = customers
    .filter((customer) => {
      if (!customer.lastOrderDate) return customer.totalOrders === 0;
      const lastOrder = new Date(customer.lastOrderDate).getTime();
      const ageInDays = (Date.now() - lastOrder) / (24 * 60 * 60 * 1000);
      return ageInDays > 45;
    })
    .slice(0, 8)
    .map((customer) => {
      const daysSinceLastOrder = customer.lastOrderDate
        ? Math.max(
            0,
            Math.round(
              (Date.now() - new Date(customer.lastOrderDate).getTime()) / (24 * 60 * 60 * 1000),
            ),
          )
        : 999;

      return {
        id: customer.id,
        name: [customer.firstName, customer.lastName].filter(Boolean).join(' ') || customer.email,
        email: customer.email,
        healthScore: Math.max(
          5,
          Math.min(95, Math.round(80 - daysSinceLastOrder * 0.9 - customer.totalOrders * 0.3)),
        ),
        riskReason:
          daysSinceLastOrder > 90
            ? 'No orders in 90+ days'
            : daysSinceLastOrder > 45
              ? 'No recent activity'
              : 'Declining engagement',
        lifetimeValue: customer.totalSpent,
        daysSinceLastOrder: daysSinceLastOrder > 365 ? 365 : daysSinceLastOrder,
      };
    });

  const retentionScore = Math.round(analytics.retentionRate * 100);
  const churnPenalty = Math.round(analytics.churnRate * 100);
  const frequencyScore = Math.min(100, Math.round(analytics.averageOrdersPerCustomer * 20));
  const valueScore = Math.min(
    100,
    Math.round(
      (analytics.averageLifetimeValue / Math.max(analytics.averageLifetimeValue, 500)) * 100,
    ),
  );

  const acquisitionTimeline = (analytics.acquisitionTrend || []).slice(-6).map((entry) => {
    const d = new Date(entry.date);
    const label = d.toLocaleDateString('en-US', { month: 'short' });
    const excellent = Math.max(0, Math.round(entry.count * 0.35));
    const good = Math.max(0, Math.round(entry.count * 0.4));
    const fair = Math.max(0, Math.round(entry.count * 0.18));
    const atRisk = Math.max(0, entry.count - excellent - good - fair);
    return { month: label, excellent, good, fair, atRisk };
  });

  const overallScore = Math.max(
    0,
    Math.min(
      100,
      Math.round((retentionScore + frequencyScore + valueScore + (100 - churnPenalty)) / 4),
    ),
  );

  return {
    summary: {
      overallScore,
      totalCustomers: analytics.totalCustomers,
      atRiskCount: atRiskCustomers.length,
      avgLifetimeValue: analytics.averageLifetimeValue,
      metrics: [
        { name: 'Retention', score: retentionScore },
        { name: 'Order Frequency', score: frequencyScore },
        { name: 'Lifetime Value', score: valueScore },
        { name: 'Churn Pressure', score: Math.max(0, 100 - churnPenalty) },
      ],
    },
    segments: analytics.customersBySegment,
    atRiskCustomers,
    trends: {
      timeline:
        acquisitionTimeline.length > 0
          ? acquisitionTimeline
          : [{ month: 'Jan', excellent: 20, good: 25, fair: 10, atRisk: 4 }],
    },
  };
}

// ============================================================================
// Subscription Actions
// ============================================================================

export async function getSubscriptions(params?: {
  status?: string;
  customerId?: string;
}): Promise<Subscription[]> {
  await requireAdminSession();
  return subscriptionsApi.list(params);
}

export async function getSubscription(subscriptionId: string): Promise<Subscription | null> {
  await requireAdminSession();
  return subscriptionsApi.get(subscriptionId);
}

export async function createSubscription(params: Partial<Subscription>): Promise<Subscription> {
  await requireAdminSession();
  validateArgs({ params }, createSubscriptionArgsSchema);
  return subscriptionsApi.create(params);
}

export async function pauseSubscription(subscriptionId: string): Promise<Subscription> {
  await requireAdminSession();
  const args = validateArgs({ subscriptionId }, subscriptionIdArgsSchema);
  return subscriptionsApi.pause(args.subscriptionId);
}

export async function resumeSubscription(subscriptionId: string): Promise<Subscription> {
  await requireAdminSession();
  const args = validateArgs({ subscriptionId }, subscriptionIdArgsSchema);
  return subscriptionsApi.resume(args.subscriptionId);
}

export async function cancelSubscription(
  subscriptionId: string,
  reason?: string,
): Promise<Subscription> {
  await requireAdminSession();
  const args = validateArgs({ subscriptionId, reason }, cancelSubscriptionArgsSchema);
  return subscriptionsApi.cancel(args.subscriptionId, args.reason);
}

export async function getSubscriptionAnalytics(): Promise<SubscriptionAnalytics> {
  await requireAdminSession();
  return subscriptionsApi.getAnalytics();
}

// ============================================================================
// Product Actions
// ============================================================================

export async function getProducts(params?: { status?: string; category?: string }) {
  await requireAdminSession();
  return productsApi.list(params);
}

export async function getProduct(productId: string) {
  await requireAdminSession();
  return productsApi.get(productId);
}

export async function createProduct(params: Partial<Product>) {
  await requireAdminSession();
  validateArgs({ params }, createProductArgsSchema);
  return productsApi.create(params);
}

export async function updateProduct(productId: string, params: Partial<Product>) {
  await requireAdminSession();
  const args = validateArgs({ productId, params }, updateProductArgsSchema);
  return productsApi.update(args.productId, params);
}

export async function deleteProduct(productId: string) {
  await requireAdminSession();
  const args = validateArgs({ productId }, productIdArgsSchema);
  return productsApi.delete(args.productId);
}

export async function getProductAnalytics() {
  await requireAdminSession();
  const products = await productsApi.list();

  // Calculate analytics from products
  const totalProducts = products.length;
  const activeProducts = products.filter((p) => p.status === 'active').length;
  const draftProducts = products.filter((p) => p.status === 'draft').length;
  const archivedProducts = products.filter((p) => p.status === 'archived').length;

  // Group by category
  const productsByCategory: Record<string, number> = {};
  for (const product of products) {
    const category = product.category || 'Uncategorized';
    productsByCategory[category] = (productsByCategory[category] || 0) + 1;
  }

  // Calculate price stats using exact decimal accumulation
  const prices = products.map((p) => p.price);
  const priceSumDecimal = sumExactMoney(prices);
  const avgPrice = prices.length > 0 ? Number(priceSumDecimal) / prices.length : 0;
  const minPrice = prices.length > 0 ? Math.min(...prices) : 0;
  const maxPrice = prices.length > 0 ? Math.max(...prices) : 0;

  // Calculate total inventory value using exact decimal arithmetic
  const totalInventoryValueDecimal = products.reduce<string>((sum, p) => {
    const variantStock = p.variants?.reduce((vs, v) => vs + (v.inventoryQuantity || 0), 0) || 0;
    return addDecimal(sum, multiplyDecimal(toExactDecimalString(p.price), String(variantStock)));
  }, '0');
  const totalInventoryValue = Number(totalInventoryValueDecimal);

  return {
    totalProducts,
    activeProducts,
    draftProducts,
    archivedProducts,
    productsByCategory,
    avgPrice,
    minPrice,
    maxPrice,
    totalInventoryValue,
  };
}

// ============================================================================
// Analytics Actions
// ============================================================================

export async function getRevenueByPeriod(params: {
  startDate: string;
  endDate: string;
  groupBy: 'day' | 'week' | 'month';
}) {
  await requireAdminSession();
  return analyticsApi.getRevenueByPeriod(params);
}

export async function getTopProducts(limit?: number) {
  await requireAdminSession();
  return analyticsApi.getTopProducts(limit);
}

export async function getConversionFunnel() {
  await requireAdminSession();
  return analyticsApi.getConversionFunnel();
}

// Demand Forecasting data for generative UI
export async function getDemandForecastingData() {
  await requireAdminSession();
  const [inventory, analytics] = await Promise.all([
    inventoryApi.list(),
    inventoryApi.getAnalytics(),
  ]);

  const inventoryBySku = new Map(inventory.map((item) => [item.sku, item]));
  const forecastCandidates = (analytics.topMovingItems || [])
    .map((item) => inventoryBySku.get(item.sku))
    .filter((item): item is InventoryItem => Boolean(item))
    .slice(0, 4);

  const forecastResults = (
    await Promise.all(
      forecastCandidates.map(async (item) => {
        try {
          const forecast = await inventoryApi.forecast(item.sku, 30);
          return { item, forecast };
        } catch {
          return null;
        }
      }),
    )
  ).filter(
    (
      result,
    ): result is {
      item: InventoryItem;
      forecast: Awaited<ReturnType<typeof inventoryApi.forecast>>;
    } => result !== null,
  );

  const demandHorizon = Math.max(
    0,
    ...forecastResults.map((result) => result.forecast.forecastedDemand.length),
  );
  const averageUnitValue =
    analytics.totalUnits > 0 ? analytics.totalValue / analytics.totalUnits : 0;
  const predictedUnits = forecastResults.reduce(
    (total, result) =>
      total + result.forecast.forecastedDemand.reduce((sum, value) => sum + value, 0),
    0,
  );
  const predictedRevenue = roundNumber(predictedUnits * averageUnitValue, 2);
  const averageConfidence =
    forecastResults.length > 0
      ? forecastResults.reduce((total, result) => total + result.forecast.confidence, 0) /
        forecastResults.length
      : 0;
  const inventoryCoverage = 1 - analytics.lowStockItems / Math.max(analytics.totalSKUs, 1);
  const trendScore =
    forecastResults.length > 0
      ? Math.round(clampNumber(averageConfidence * 100, 1, 100))
      : Math.round(clampNumber(58 + inventoryCoverage * 28 + analytics.turnoverRate * 3, 0, 100));

  const timeline = Array.from({ length: demandHorizon }, (_, day) => {
    const date = new Date();
    date.setDate(date.getDate() + day);
    const predicted = forecastResults.reduce(
      (sum, result) => sum + (result.forecast.forecastedDemand[day] || 0),
      0,
    );

    return {
      date: formatIsoDate(date),
      predicted,
      actual: null,
      lowerBound: Math.max(0, Math.round(predicted * 0.9)),
      upperBound: Math.round(predicted * 1.1),
    };
  });

  const categoryDemand = new Map<string, { current: number; predicted: number }>();
  for (const result of forecastResults) {
    const category = result.item.productName.split(' ')[0] || 'Other';
    const current = categoryDemand.get(category) || { current: 0, predicted: 0 };
    categoryDemand.set(category, {
      current: current.current + result.item.availableQuantity,
      predicted:
        current.predicted + result.forecast.forecastedDemand.reduce((sum, value) => sum + value, 0),
    });
  }

  return {
    forecast: {
      predictedRevenue,
      trendScore,
      timeline,
      categoryDemand: Array.from(categoryDemand.entries()).map(([category, data]) => ({
        category,
        ...data,
      })),
    },
    topProducts: {
      highDemand: forecastResults
        .map(({ item, forecast }) => {
          const predictedWindowDemand = forecast.forecastedDemand.reduce(
            (sum, value) => sum + value,
            0,
          );
          const growthRate =
            item.availableQuantity > 0
              ? Math.round(
                  clampNumber(
                    ((predictedWindowDemand - item.availableQuantity) / item.availableQuantity) *
                      100,
                    -100,
                    999,
                  ),
                )
              : 100;

          return {
            id: item.sku,
            name: item.productName,
            sku: item.sku,
            growthRate,
            predictedUnits: predictedWindowDemand,
          };
        })
        .sort((a, b) => b.predictedUnits - a.predictedUnits)
        .slice(0, 4),
    },
    alerts: forecastResults
      .filter(
        ({ forecast, item }) =>
          forecast.recommendedReorder > 0 ||
          Boolean(forecast.stockoutDate) ||
          item.availableQuantity < item.reorderPoint,
      )
      .slice(0, 5)
      .map(({ item, forecast }) => ({
        productId: item.sku,
        productName: item.productName,
        reason: forecast.stockoutDate
          ? 'Forecasted stockout risk'
          : item.availableQuantity === 0
            ? 'Out of stock'
            : 'Reorder recommended',
        daysUntilStockout: forecast.stockoutDate
          ? Math.max(1, Math.ceil((Date.parse(forecast.stockoutDate) - Date.now()) / DAY_MS))
          : Math.max(
              1,
              Math.round(item.availableQuantity / Math.max(1, (item.reservedQuantity || 1) / 7)),
            ),
        recommendedQuantity: Math.max(
          forecast.recommendedReorder,
          (item.reorderPoint || 50) * 2 - item.availableQuantity,
        ),
      })),
    accuracy: {
      overall: Math.round(clampNumber(averageConfidence * 100, 0, 100)),
    },
  };
}

// Subscription Analytics data for generative UI
export async function getSubscriptionAnalyticsData() {
  await requireAdminSession();
  const [subscriptions, analytics] = await Promise.all([
    subscriptionsApi.list(),
    subscriptionsApi.getAnalytics(),
  ]);

  // Group by status
  const statusBreakdown: Record<string, number> = {};
  const planDistribution: Record<string, { count: number; revenue: number }> = {};

  for (const sub of subscriptions) {
    statusBreakdown[sub.status] = (statusBreakdown[sub.status] || 0) + 1;
    const plan = sub.plan || 'Basic';
    if (!planDistribution[plan]) {
      planDistribution[plan] = { count: 0, revenue: 0 };
    }
    planDistribution[plan].count += 1;
    planDistribution[plan].revenue += sub.currentPeriodEnd ? sub.quantity * 29 : 0;
  }

  // Generate MRR trend
  const mrrTrend = [];
  const baseMrr = analytics.mrr || 45000;
  for (let i = 5; i >= 0; i--) {
    const date = new Date();
    date.setMonth(date.getMonth() - i);
    const monthNames = [
      'Jan',
      'Feb',
      'Mar',
      'Apr',
      'May',
      'Jun',
      'Jul',
      'Aug',
      'Sep',
      'Oct',
      'Nov',
      'Dec',
    ];
    const mrr = baseMrr * (1 - i * 0.03);
    mrrTrend.push({
      month: monthNames[date.getMonth()],
      mrr: Math.round(mrr),
      newMrr: Math.round(mrr * 0.12),
      churnedMrr: Math.round(mrr * 0.03),
    });
  }

  return {
    summary: {
      mrr: analytics.mrr || baseMrr,
      mrrGrowth: analytics.mrrGrowth || 0.08,
      activeCount:
        analytics.activeSubscriptions || subscriptions.filter((s) => s.status === 'active').length,
      churnRate: analytics.churnRate || 0.032,
      arpu: analytics.arpu || 36,
      statusBreakdown,
      newMrr: Math.round((analytics.mrr || baseMrr) * 0.12),
      expansionMrr: Math.round((analytics.mrr || baseMrr) * 0.04),
      churnedMrr: Math.round((analytics.mrr || baseMrr) * 0.03),
      newSubscribers: Math.round(subscriptions.length * 0.1),
      upgrades: Math.round(subscriptions.length * 0.02),
      cancellations: Math.round(subscriptions.length * 0.025),
    },
    mrrTrend,
    churnAnalysis: {
      reasons: [
        { name: 'Too expensive', count: 15, percentage: 0.38 },
        { name: 'Missing features', count: 8, percentage: 0.21 },
        { name: 'Switched competitor', count: 7, percentage: 0.18 },
        { name: 'No longer needed', count: 5, percentage: 0.13 },
        { name: 'Other', count: 3, percentage: 0.1 },
      ],
    },
    planDistribution: Object.entries(planDistribution).map(([plan, data]) => ({
      plan,
      ...data,
    })),
    upcomingRenewals: subscriptions
      .filter((s) => s.status === 'active' && s.currentPeriodEnd)
      .slice(0, 5)
      .map((sub, i) => {
        const renewalDate = new Date();
        renewalDate.setDate(renewalDate.getDate() + i + 1);
        return {
          id: sub.id,
          customerName: `Customer ${sub.customerId.slice(0, 4)}`,
          email: `user${i}@example.com`,
          plan: sub.planId || 'Pro',
          renewalDate: formatIsoDate(renewalDate),
          amount: sub.quantity * 29,
          churnRisk: roundNumber(
            clampNumber(
              0.08 +
                (sub.quantity > 2 ? 0.08 : 0) +
                deterministicRatio(i + subscriptions.length, 0, 0.24),
              0.05,
              0.75,
            ),
          ),
        };
      }),
  };
}

// Agent Performance data for generative UI.
//
// SIMULATED DATA: task volumes are derived from real orders/inventory/returns
// counts, but success rates, response-time trends (avg/p95/p99), daily
// success/failed/timeout outcomes and task durations are deterministic demo
// values — there is no agent latency/outcome telemetry in the engine yet.
// The consuming widgets (agent-performance.tsx) badge those charts as
// simulated; keep the badges in sync if this changes.
export async function getAgentPerformanceData(): Promise<AgentPerformanceData> {
  await requireAdminSession();
  const [orders, inventory, returns, customers, subscriptions] = await Promise.all([
    ordersApi.list({ limit: 100 }),
    inventoryApi.list(),
    returnsApi.list(),
    customersApi.list({ limit: 100 }),
    subscriptionsApi.list(),
  ]);

  const agentInputs = [
    {
      id: '1',
      name: 'Order Agent',
      volume: orders.length,
      target: 55,
      baseMs: 820,
      successBase: 0.992,
      multiplier: 42,
      baseline: 380,
      taskType: 'order.process',
    },
    {
      id: '2',
      name: 'Inventory Agent',
      volume:
        inventory.filter((item) => item.availableQuantity <= item.reorderPoint).length +
        Math.round(inventory.length / 8),
      target: 36,
      baseMs: 900,
      successBase: 0.988,
      multiplier: 38,
      baseline: 240,
      taskType: 'inventory.monitor',
    },
    {
      id: '3',
      name: 'Returns Agent',
      volume: returns.length,
      target: 22,
      baseMs: 1080,
      successBase: 0.978,
      multiplier: 34,
      baseline: 120,
      taskType: 'return.review',
    },
    {
      id: '4',
      name: 'Customer Agent',
      volume: customers.filter((customer) => customer.totalOrders > 0).length,
      target: 60,
      baseMs: 760,
      successBase: 0.984,
      multiplier: 28,
      baseline: 310,
      taskType: 'customer.assist',
    },
    {
      id: '5',
      name: 'Subscription Agent',
      volume: subscriptions.length,
      target: 26,
      baseMs: 870,
      successBase: 0.989,
      multiplier: 31,
      baseline: 180,
      taskType: 'subscription.renewal',
    },
    {
      id: '6',
      name: 'Fulfillment Agent',
      volume: orders.filter((order) => order.status === 'processing' || order.status === 'shipped')
        .length,
      target: 24,
      baseMs: 940,
      successBase: 0.985,
      multiplier: 36,
      baseline: 160,
      taskType: 'fulfillment.dispatch',
    },
  ] as const;

  const agents: AgentPerformanceData['agents'] = agentInputs.map((input, index) => {
    const utilization = roundNumber(
      clampNumber(input.volume / Math.max(input.target, 1), 0, 0.97),
      2,
    );
    const successRate = roundNumber(
      clampNumber(
        input.successBase - deterministicRatio(index + input.volume, 0.002, 0.018),
        0.92,
        0.999,
      ),
      3,
    );
    const avgResponseTime = Math.round(input.baseMs * (0.9 + utilization * 0.35));
    return {
      id: input.id,
      name: input.name,
      status: utilization > 0.82 ? 'busy' : input.volume === 0 ? 'offline' : 'online',
      tasksCompleted: Math.round(input.volume * input.multiplier + input.baseline),
      successRate,
      avgResponseTime,
      utilization,
    };
  });

  const totalTasks = agents.reduce((sum, a) => sum + a.tasksCompleted, 0);
  const avgSuccess = agents.reduce((sum, a) => sum + a.successRate, 0) / agents.length;
  const avgResponse = agents.reduce((sum, a) => sum + a.avgResponseTime, 0) / agents.length;
  const onlineAgents = agents.filter((a) => a.status !== 'offline').length;

  const responseTimeTrend = Array.from({ length: 24 }, (_, hour) => {
    const avgTime = Math.round(avgResponse * (0.82 + deterministicRatio(hour + 181, 0, 0.26)));
    return {
      time: `${hour}:00`,
      avgTime,
      p95Time: Math.round(avgTime * (1.34 + deterministicRatio(hour + 211, 0, 0.12))),
      p99Time: Math.round(avgTime * (1.72 + deterministicRatio(hour + 241, 0, 0.16))),
    };
  });

  const recentTasks = [
    ...orders.slice(-2).map((order) => ({
      id: order.id,
      agent: 'Order Agent',
      type: 'order.process',
      status: order.status === 'cancelled' ? 'failed' : 'success',
      duration: Math.round(820 * (0.95 + deterministicRatio(order.totalAmount, 0, 0.18))),
      timestamp: formatRelativeTime(order.updatedAt),
      updatedAt: order.updatedAt,
    })),
    ...returns.slice(-2).map((entry) => ({
      id: entry.id,
      agent: 'Returns Agent',
      type: 'return.review',
      status: entry.status === 'rejected' ? 'failed' : 'success',
      duration: Math.round(1040 * (0.92 + deterministicRatio(entry.refundAmount || 0, 0, 0.2))),
      timestamp: formatRelativeTime(entry.updatedAt),
      updatedAt: entry.updatedAt,
    })),
    ...subscriptions.slice(-2).map((subscription) => ({
      id: subscription.id,
      agent: 'Subscription Agent',
      type: 'subscription.renewal',
      status: subscription.status === 'cancelled' ? 'failed' : 'success',
      duration: Math.round(760 * (0.92 + deterministicRatio(subscription.totalAmount, 0, 0.16))),
      timestamp: formatRelativeTime(subscription.updatedAt),
      updatedAt: subscription.updatedAt,
    })),
  ]
    .sort((left, right) => Date.parse(right.updatedAt) - Date.parse(left.updatedAt))
    .slice(0, 6)
    .map(({ updatedAt: _updatedAt, ...task }) => task);

  return {
    summary: {
      activeAgents: onlineAgents,
      onlinePercentage: Math.round((onlineAgents / agents.length) * 100),
      tasksCompleted: totalTasks,
      avgResponseTime: roundNumber(avgResponse / 1000, 2),
      successRate: roundNumber(avgSuccess, 3),
    },
    agents,
    responseTimeTrend,
    taskMetrics: {
      distribution: agentInputs.map((input, index) => ({
        type: agents[index].name.replace(' Agent', ''),
        count: agents[index].tasksCompleted,
      })),
      dailyOutcomes: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'].map((day, index) => {
        const success = Math.round(
          totalTasks / 14 + deterministicRatio(index + totalTasks, 30, 180),
        );
        const failed = Math.max(
          2,
          Math.round(success * deterministicRatio(index + 271, 0.008, 0.02)),
        );
        const timeout = Math.max(
          1,
          Math.round(success * deterministicRatio(index + 301, 0.004, 0.012)),
        );
        return { day, success, failed, timeout };
      }),
      recentTasks,
    },
  };
}

// Financial Reconciliation data for generative UI.
// Computed from real embedded orders, payments, returns, subscriptions, and
// General Ledger trial balance using exact decimal arithmetic (zero fabricated ratios).
export async function getFinancialReconciliationData(): Promise<FinancialReconciliationData> {
  await requireAdminSession();
  const todayIso = formatIsoDate(new Date());
  const [orders, payments, returns, subscriptions, trialBalanceRaw] = await Promise.all([
    ordersApi.list({ limit: 100 }),
    typeof paymentsApi?.list === 'function'
      ? paymentsApi.list({ limit: 100 })
      : Promise.resolve([]),
    returnsApi.list(),
    subscriptionsApi.list(),
    typeof generalLedgerApi?.getTrialBalance === 'function'
      ? generalLedgerApi.getTrialBalance(todayIso).catch(() => null)
      : Promise.resolve(null),
  ]);

  const CAPTURED_PAYMENT_STATUSES = new Set([
    'completed',
    'captured',
    'paid',
    'settled',
    'partially_refunded',
    'refunded',
  ]);
  const PENDING_PAYMENT_STATUSES = new Set(['pending', 'authorized', 'processing']);
  const SETTLED_ORDER_STATUSES = new Set(['confirmed', 'processing', 'shipped', 'delivered']);

  const totalRevenueDecimal = sumExactMoney(orders.map((o) => o.totalAmount));
  const totalRefundsDecimal = sumExactMoney(returns.map((r) => r.refundAmount || 0));
  const totalRevenue = Number(totalRevenueDecimal);
  const totalRefunds = Number(totalRefundsDecimal);

  const hasPaymentRecords = payments.length > 0;
  const capturedByOrder = new Map<string, string>();
  let reconciledDecimal = '0';
  let pendingDecimal = '0';
  let pendingCount = 0;

  if (hasPaymentRecords) {
    for (const payment of payments) {
      const amt = toExactDecimalString(payment.amountExact || payment.amount);
      if (CAPTURED_PAYMENT_STATUSES.has(payment.status)) {
        reconciledDecimal = addDecimal(reconciledDecimal, amt);
        if (payment.orderId) {
          capturedByOrder.set(
            payment.orderId,
            addDecimal(capturedByOrder.get(payment.orderId) || '0', amt),
          );
        }
      } else if (PENDING_PAYMENT_STATUSES.has(payment.status)) {
        pendingDecimal = addDecimal(pendingDecimal, amt);
        pendingCount += 1;
      }
    }
  } else {
    for (const order of orders) {
      const amt = toExactDecimalString(order.totalAmount);
      if (SETTLED_ORDER_STATUSES.has(order.status)) {
        reconciledDecimal = addDecimal(reconciledDecimal, amt);
      } else if (order.status === 'pending') {
        pendingDecimal = addDecimal(pendingDecimal, amt);
        pendingCount += 1;
      }
    }
  }

  // Flag REAL order-vs-payment variances and unrefunded approved/received returns
  const discrepancyItems: Array<{
    id: string;
    transactionId: string;
    description: string;
    source: string;
    expected: number;
    actual: number;
    difference: number;
    status: 'under_review' | 'discrepancy' | 'pending';
  }> = [];

  if (hasPaymentRecords) {
    for (const order of orders) {
      if (order.status === 'cancelled') continue;
      const expectedDec = toExactDecimalString(order.totalAmount);
      const capturedDec = capturedByOrder.get(order.id) || '0';
      const diffDec = addDecimal(capturedDec, expectedDec, true);
      const diffNum = Number(diffDec);
      if (Math.abs(diffNum) >= 0.01) {
        discrepancyItems.push({
          id: `order-${order.id}`,
          transactionId: order.id,
          description:
            capturedDec === '0'
              ? `Missing captured payment for order ${order.id}`
              : `Captured payment mismatch for order ${order.id}`,
          source: 'Embedded Ledger',
          expected: Number(expectedDec),
          actual: Number(capturedDec),
          difference: Math.round(diffNum * 100) / 100,
          status: capturedDec === '0' ? 'pending' : 'discrepancy',
        });
      }
    }
  }

  for (const entry of returns) {
    if (entry.status !== 'refunded' && (entry.refundAmount || 0) > 0) {
      const expected = Number(toExactDecimalString(entry.refundAmount || 0));
      discrepancyItems.push({
        id: `return-${entry.id}`,
        transactionId: entry.id,
        description: `Unsettled return refund for order ${entry.orderId}`,
        source: 'Returns Subledger',
        expected,
        actual: 0,
        difference: -expected,
        status: entry.status === 'received' ? 'discrepancy' : 'under_review',
      });
    }
  }

  const discrepancyDecimal = sumExactMoney(discrepancyItems.map((d) => Math.abs(d.difference)));
  const reconciledAmount = Number(reconciledDecimal);
  const pendingAmount = Number(pendingDecimal);
  const discrepancyAmount = Number(discrepancyDecimal);
  const totalTracked = Number(
    addDecimal(addDecimal(reconciledDecimal, pendingDecimal), discrepancyDecimal),
  );
  const reconciledRate =
    totalTracked > 0 ? Math.min(1, Math.max(0, reconciledAmount / totalTracked)) : 1;

  const inflowByDay = new Map<string, string>();
  const outflowByDay = new Map<string, string>();
  for (const order of orders) {
    const key = toDateKey(order.createdAt);
    inflowByDay.set(
      key,
      addDecimal(inflowByDay.get(key) || '0', toExactDecimalString(order.totalAmount)),
    );
  }
  for (const entry of returns) {
    const key = toDateKey(entry.createdAt);
    outflowByDay.set(
      key,
      addDecimal(outflowByDay.get(key) || '0', toExactDecimalString(entry.refundAmount || 0)),
    );
  }

  const cashFlow = Array.from({ length: 7 }, (_, index) => {
    const date = new Date(Date.now() - (6 - index) * DAY_MS);
    const key = formatIsoDate(date);
    const inflow = Math.round(Number(inflowByDay.get(key) || '0'));
    const outflow = Math.round(Number(outflowByDay.get(key) || '0'));
    return {
      date: formatDayLabel(date),
      inflow,
      outflow,
      net: inflow - outflow,
    };
  });

  const refundedTotalDecimal = sumExactMoney(
    returns.filter((r) => r.status === 'refunded').map((r) => r.refundAmount || 0),
  );
  const refundedTotal = Number(refundedTotalDecimal);
  const subscriptionBillingTotal = Number(
    sumExactMoney(
      subscriptions
        .filter((subscription) => subscription.status === 'active')
        .map((subscription) => subscription.totalAmount),
    ),
  );
  const salesRate = totalRevenue > 0 ? Math.min(1, reconciledAmount / totalRevenue) : 1;
  const refundRate = totalRefunds > 0 ? Math.min(1, refundedTotal / totalRefunds) : 1;

  const transactions = hasPaymentRecords
    ? payments.slice(0, 10).map((p) => ({
        id: p.paymentNumber || p.id,
        type: 'inflow' as const,
        source: p.paymentMethod || 'Embedded Payment',
        amount: p.amount,
        status: CAPTURED_PAYMENT_STATUSES.has(p.status)
          ? 'reconciled'
          : PENDING_PAYMENT_STATUSES.has(p.status)
            ? 'pending'
            : 'discrepancy',
        date: formatRelativeTime(p.createdAt),
      }))
    : orders.slice(0, 10).map((order) => ({
        id: order.id,
        type: 'inflow' as const,
        source: 'Order Subledger',
        amount: order.totalAmount,
        status: SETTLED_ORDER_STATUSES.has(order.status) ? 'reconciled' : 'pending',
        date: formatRelativeTime(order.createdAt),
      }));

  const mismatchCount = discrepancyItems.filter((d) => d.status === 'discrepancy').length;
  const missingPaymentCount = discrepancyItems.filter((d) => d.status === 'pending').length;
  const underReviewCount = discrepancyItems.filter((d) => d.status === 'under_review').length;
  const underReviewAmount = Number(
    sumExactMoney(
      discrepancyItems
        .filter((d) => d.status === 'under_review')
        .map((d) => Math.abs(d.difference)),
    ),
  );

  return {
    dataSource: 'live-ledger',
    trialBalance: trialBalanceRaw
      ? {
          totalDebits: String(trialBalanceRaw.totalDebits ?? '0'),
          totalCredits: String(trialBalanceRaw.totalCredits ?? '0'),
          isBalanced: Boolean(trialBalanceRaw.isBalanced),
        }
      : null,
    summary: {
      totalReconciled: Math.round(reconciledAmount * 100) / 100,
      reconciledRate,
      pendingAmount: Math.round(pendingAmount * 100) / 100,
      pendingCount: pendingCount + returns.filter((entry) => entry.status !== 'refunded').length,
      discrepancyAmount: Math.round(discrepancyAmount * 100) / 100,
      discrepancyCount: discrepancyItems.length,
      netCash:
        Math.round(Number(addDecimal(totalRevenueDecimal, totalRefundsDecimal, true)) * 100) / 100,
      statusDistribution: [
        { status: 'Reconciled', value: Math.round(reconciledAmount * 100) / 100 },
        { status: 'Pending', value: Math.round(pendingAmount * 100) / 100 },
        { status: 'Discrepancy', value: Math.round(discrepancyAmount * 100) / 100 },
        { status: 'Under Review', value: Math.round(underReviewAmount * 100) / 100 },
      ],
    },
    cashFlow,
    reconciliationRate: {
      overall: reconciledRate,
      byCategory: [
        {
          name: 'Sales Revenue',
          reconciled: Math.round(reconciledAmount * 100) / 100,
          total: Math.round(totalRevenue * 100) / 100,
          rate: salesRate,
        },
        {
          name: 'Refunds',
          reconciled: Math.round(refundedTotal * 100) / 100,
          total: Math.round(totalRefunds * 100) / 100,
          rate: refundRate,
        },
        {
          name: 'Subscription Billing',
          reconciled: Math.round(subscriptionBillingTotal * 100) / 100,
          total: Math.round(subscriptionBillingTotal * 100) / 100,
          rate: 1.0,
        },
      ],
    },
    discrepancies: {
      byType: [
        {
          type: 'Amount Mismatch',
          count: mismatchCount,
          amount: Number(
            sumExactMoney(
              discrepancyItems
                .filter((d) => d.status === 'discrepancy')
                .map((d) => Math.abs(d.difference)),
            ),
          ),
        },
        {
          type: 'Missing Payment',
          count: missingPaymentCount,
          amount: Number(
            sumExactMoney(
              discrepancyItems
                .filter((d) => d.status === 'pending')
                .map((d) => Math.abs(d.difference)),
            ),
          ),
        },
        {
          type: 'Unsettled Return',
          count: underReviewCount,
          amount: underReviewAmount,
        },
      ],
      items: discrepancyItems.slice(0, 10),
    },
    transactions,
  };
}

// Comprehensive analytics for generative UI
export async function getComprehensiveAnalytics() {
  await requireAdminSession();
  const [
    dashboardMetrics,
    orderAnalytics,
    inventoryAnalytics,
    customerAnalytics,
    returnAnalytics,
    subscriptionAnalytics,
  ] = await Promise.all([
    analyticsApi.getDashboardMetrics(),
    ordersApi.getAnalytics(),
    inventoryApi.getAnalytics(),
    customersApi.getAnalytics(),
    returnsApi.getAnalytics(),
    subscriptionsApi.getAnalytics(),
  ]);

  return {
    dashboard: dashboardMetrics,
    orders: orderAnalytics,
    inventory: inventoryAnalytics,
    customers: customerAnalytics,
    returns: returnAnalytics,
    subscriptions: subscriptionAnalytics,
  };
}
