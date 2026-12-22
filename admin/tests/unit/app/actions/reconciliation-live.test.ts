import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const mockRequireAdminSession = vi.fn().mockResolvedValue('session-token');
vi.mock('@/lib/shared/auth-session', () => ({
  requireAdminSession: () => mockRequireAdminSession(),
}));

const mockOrdersList = vi.fn();
const mockPaymentsList = vi.fn();
const mockReturnsList = vi.fn();
const mockSubscriptionsList = vi.fn();
const mockGetTrialBalance = vi.fn();

vi.mock('@/lib/embedded', () => ({
  ordersApi: { list: (...args: unknown[]) => mockOrdersList(...args) },
  paymentsApi: { list: (...args: unknown[]) => mockPaymentsList(...args) },
  returnsApi: { list: (...args: unknown[]) => mockReturnsList(...args) },
  subscriptionsApi: { list: (...args: unknown[]) => mockSubscriptionsList(...args) },
  generalLedgerApi: { getTrialBalance: (...args: unknown[]) => mockGetTrialBalance(...args) },
  inventoryApi: {},
  customersApi: {},
  analyticsApi: {},
  productsApi: {},
}));

beforeEach(() => {
  vi.clearAllMocks();
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe('getFinancialReconciliationData (live exact-decimal ledger reconciliation)', () => {
  it('reconciles real captured payments against orders and flags exact mismatches', async () => {
    const now = new Date().toISOString();
    mockOrdersList.mockResolvedValue([
      {
        id: 'ord-1',
        orderNumber: 'ORD-1',
        status: 'delivered',
        totalAmount: 100.0,
        createdAt: now,
      },
      { id: 'ord-2', orderNumber: 'ORD-2', status: 'confirmed', totalAmount: 50.0, createdAt: now },
    ]);
    mockPaymentsList.mockResolvedValue([
      {
        id: 'pay-1',
        paymentNumber: 'PAY-1',
        orderId: 'ord-1',
        status: 'completed',
        paymentMethod: 'stripe',
        amount: 100.0,
        amountExact: '100.00',
        amountRefunded: 0,
        amountRefundedExact: '0.00',
        currency: 'USD',
        createdAt: now,
      },
      {
        id: 'pay-2',
        paymentNumber: 'PAY-2',
        orderId: 'ord-2',
        status: 'completed',
        paymentMethod: 'stripe',
        amount: 45.0,
        amountExact: '45.00',
        amountRefunded: 0,
        amountRefundedExact: '0.00',
        currency: 'USD',
        createdAt: now,
      },
    ]);
    mockReturnsList.mockResolvedValue([
      { id: 'ret-1', orderId: 'ord-1', status: 'approved', refundAmount: 12.5, createdAt: now },
    ]);
    mockSubscriptionsList.mockResolvedValue([
      { id: 'sub-1', status: 'active', totalAmount: 29.0, createdAt: now },
    ]);
    mockGetTrialBalance.mockResolvedValue({
      totalDebits: '145.00',
      totalCredits: '145.00',
      isBalanced: true,
    });

    const { getFinancialReconciliationData } = await import('@/app/actions/commerce');
    const result = await getFinancialReconciliationData();

    expect(result.dataSource).toBe('live-ledger');
    expect(result.trialBalance).toEqual({
      totalDebits: '145.00',
      totalCredits: '145.00',
      isBalanced: true,
    });
    expect(result.summary.totalReconciled).toBe(145);
    expect(result.summary.netCash).toBe(137.5);
    // Real discrepancies: ord-2 is short by $5.00, ret-1 has $12.50 unrefunded
    expect(result.summary.discrepancyCount).toBe(2);
    expect(result.summary.discrepancyAmount).toBe(17.5);
    expect(result.transactions?.[0]?.id).toBe('PAY-1');
    expect(result.transactions?.[0]?.source).toBe('stripe');
  });
});
