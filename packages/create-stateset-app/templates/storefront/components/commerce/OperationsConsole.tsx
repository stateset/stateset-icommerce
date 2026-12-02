'use client';

import { useState } from 'react';

export interface OperationsSnapshot {
  engine: {
    backend: string;
    health: { healthy: boolean; databaseReachable: boolean; checkedAt: string };
    metrics: {
      ordersCreated: number;
      customersCreated: number;
      paymentsCompleted: number;
      redGlobal?: { requests?: number; errors?: number; p95Ms?: number } | null;
    } | null;
    orderCount: number;
    statusCounts: Record<string, number>;
    recentOrders: {
      id: string;
      orderNumber: string;
      status: string;
      paymentStatus: string;
      fulfillmentStatus: string;
      currency: string;
      totalAmount: string;
      trackingNumber: string;
      createdAt: string;
    }[];
    inventoryLevels: {
      sku: string;
      name: string;
      onHand: string;
      allocated: string;
      available: string;
    }[];
    ledger: {
      accountCount: number;
      isBalanced: boolean;
      totalDebits: string;
      totalCredits: string;
      asOfDate: string;
    };
  };
  audit: {
    supported: boolean;
    verification: {
      valid: boolean;
      entries: number;
      head_hash?: string | null;
      first_invalid_sequence?: number | null;
    } | null;
    checkpoint: {
      contract_version: string;
      algorithm: string;
      entries: number;
      head_hash?: string | null;
      checkpoint_hash: string;
      generated_at: string;
    } | null;
  };
  budgets: {
    supported: boolean;
    budgets: {
      budgetId: string;
      principalId: string;
      currency: string;
      limit: string;
      committed: string;
      available: string;
      validFrom: string;
      expiresAt: string;
    }[];
  };
}

export function OperationsConsole({
  operations,
  onRefresh,
}: {
  operations: OperationsSnapshot;
  onRefresh: () => Promise<void>;
}) {
  const [notice, setNotice] = useState('');
  const [busy, setBusy] = useState(false);

  // Order & inventory operation states
  const [trackingByOrder, setTrackingByOrder] = useState<Record<string, string>>({});
  const [stockSku, setStockSku] = useState(operations.engine.inventoryLevels[0]?.sku || '');
  const [stockDelta, setStockDelta] = useState('1');
  const [stockReason, setStockReason] = useState('Cycle count adjustment');

  // Kernel audit bundle & offline verifier states
  const [bundleText, setBundleText] = useState('');
  const [bundleVerification, setBundleVerification] = useState<string>('');

  // Durable budget provisioning states
  const [budgetId, setBudgetId] = useState('budget:agent:ops-2026');
  const [principalId, setPrincipalId] = useState('agent:storefront-ops');
  const [budgetAmount, setBudgetAmount] = useState('500.00');
  const [budgetCurrency, setBudgetCurrency] = useState('USD');
  const [commitmentsView, setCommitmentsView] = useState<{
    budgetId: string;
    commitments: {
      commandId: string;
      idempotencyKey: string;
      amount: string;
      currency: string;
      createdAt: string;
    }[];
  } | null>(null);

  async function postAction(payload: Record<string, unknown>) {
    setBusy(true);
    setNotice('');
    try {
      const response = await fetch('/api/portal', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      });
      const data = await response.json();
      if (!response.ok) throw new Error(data.error || 'Operation failed');
      return data;
    } finally {
      setBusy(false);
    }
  }

  async function runOrderAction(orderId: string, orderAction: 'ship' | 'cancel', apply: boolean) {
    try {
      const data = await postAction({
        action: 'order-action',
        orderId,
        orderAction,
        trackingNumber: trackingByOrder[orderId] || '',
        apply,
      });
      setNotice(
        data.mode === 'preview'
          ? `Preview: ${data.orderNumber} (${data.currentStatus} -> ${data.targetStatus})`
          : `Applied: ${data.order.orderNumber} is now ${data.order.status}`,
      );
      if (apply) await onRefresh();
    } catch (err) {
      setNotice(err instanceof Error ? err.message : 'Order operation failed');
    }
  }

  async function runInventoryAdjust(apply: boolean) {
    try {
      const data = await postAction({
        action: 'inventory-adjust',
        sku: stockSku,
        delta: Number(stockDelta),
        reason: stockReason,
        apply,
      });
      setNotice(
        data.mode === 'preview'
          ? `Preview: ${data.sku} on-hand ${data.currentOnHand} -> delta ${data.delta}`
          : `Applied: ${data.sku} on-hand is now ${data.stock?.onHand}`,
      );
      if (apply) await onRefresh();
    } catch (err) {
      setNotice(err instanceof Error ? err.message : 'Inventory adjustment failed');
    }
  }

  async function exportBundle() {
    setBusy(true);
    setNotice('');
    try {
      const response = await fetch('/api/portal?view=audit-bundle', { cache: 'no-store' });
      const data = await response.json();
      if (!response.ok) throw new Error(data.error || 'Failed to export audit bundle');
      setBundleText(JSON.stringify(data, null, 2));
      setNotice(
        `Exported portable audit bundle (${data.checkpoint?.entries ?? 0} sealed receipts).`,
      );
    } catch (err) {
      setNotice(err instanceof Error ? err.message : 'Audit export failed');
    } finally {
      setBusy(false);
    }
  }

  async function verifyBundle() {
    try {
      const data = await postAction({
        action: 'verify-audit-bundle',
        bundle: bundleText,
      });
      setBundleVerification(
        data.valid
          ? `VERIFIED OFFLINE: ${data.entries} entries, head ${data.head_hash || 'empty'}`
          : `TAMPER DETECTED at sequence ${data.first_invalid_sequence}`,
      );
    } catch (err) {
      setBundleVerification(err instanceof Error ? err.message : 'Offline verification failed');
    }
  }

  async function runProvisionBudget(apply: boolean) {
    try {
      const data = await postAction({
        action: 'provision-budget',
        budget: {
          budgetId,
          principalId,
          amount: budgetAmount,
          currency: budgetCurrency,
        },
        apply,
      });
      setNotice(
        data.mode === 'preview'
          ? `Preview: durable budget ${data.budget.budget_id} (${data.budget.limit.currency} ${data.budget.limit.amount})`
          : `Provisioned immutable budget ${data.budgetId} (${data.currency} ${data.available} available)`,
      );
      if (apply) await onRefresh();
    } catch (err) {
      setNotice(err instanceof Error ? err.message : 'Budget provisioning failed');
    }
  }

  async function loadCommitments(id: string) {
    setBusy(true);
    setNotice('');
    try {
      const response = await fetch(
        '/api/portal?view=budget-commitments&budgetId=' + encodeURIComponent(id),
        { cache: 'no-store' },
      );
      const data = await response.json();
      if (!response.ok) throw new Error(data.error || 'Failed to load budget commitments');
      setCommitmentsView({ budgetId: data.budgetId, commitments: data.commitments || [] });
    } catch (err) {
      setNotice(err instanceof Error ? err.message : 'Unable to load commitments');
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="space-y-6 border-t pt-6" aria-label="Engine Operations Control Plane">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-xl font-semibold">Engine Operations &amp; Verifiable Control Plane</h2>
        <span className="rounded bg-neutral-100 px-2 py-1 text-xs font-medium">
          Backend: {operations.engine.backend} ·{' '}
          {operations.engine.health.healthy ? 'Healthy' : 'Degraded'}
        </span>
      </div>

      {notice && (
        <p role="status" className="rounded border p-2 text-sm">
          {notice}
        </p>
      )}

      {/* Telemetry & General Ledger Summary */}
      <div className="grid gap-4 md:grid-cols-3">
        <div className="rounded border p-4 space-y-1 text-sm">
          <h3 className="font-semibold">Engine Telemetry</h3>
          <p>Orders: {operations.engine.orderCount}</p>
          <p>
            DB Reachable: {operations.engine.health.databaseReachable ? 'Yes' : 'No'} · Checked{' '}
            {operations.engine.health.checkedAt.slice(0, 19)}
          </p>
          {operations.engine.metrics && (
            <p>
              Counters: {operations.engine.metrics.ordersCreated} orders ·{' '}
              {operations.engine.metrics.paymentsCompleted} payments
            </p>
          )}
        </div>

        <div className="rounded border p-4 space-y-1 text-sm">
          <h3 className="font-semibold">General Ledger ({operations.engine.ledger.asOfDate})</h3>
          <p>Accounts: {operations.engine.ledger.accountCount}</p>
          <p>
            Trial Balance: {operations.engine.ledger.isBalanced ? 'Balanced' : 'Unbalanced'}
          </p>
          <p>
            Debits {operations.engine.ledger.totalDebits} · Credits{' '}
            {operations.engine.ledger.totalCredits}
          </p>
        </div>

        <div className="rounded border p-4 space-y-1 text-sm">
          <h3 className="font-semibold">Governed Receipt Audit Chain</h3>
          {operations.audit.supported && operations.audit.verification ? (
            <>
              <p>
                Chain Status:{' '}
                {operations.audit.verification.valid ? 'Verified' : 'Integrity Error'} (
                {operations.audit.verification.entries} receipts)
              </p>
              <p className="truncate text-xs">
                Checkpoint: {operations.audit.checkpoint?.checkpoint_hash || 'none'}
              </p>
            </>
          ) : (
            <p>Receipt audit chain unavailable on this backend.</p>
          )}
        </div>
      </div>

      {/* Live Orders Operations (Preview-by-default) */}
      <div className="space-y-2">
        <h3 className="text-lg font-semibold">Live Orders</h3>
        {operations.engine.recentOrders.length ? (
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead>
                <tr>
                  <th className="p-2 text-left">Order</th>
                  <th className="p-2 text-left">Status</th>
                  <th className="p-2 text-left">Payment</th>
                  <th className="p-2 text-left">Total</th>
                  <th className="p-2 text-left">Actions (Preview / Apply)</th>
                </tr>
              </thead>
              <tbody>
                {operations.engine.recentOrders.map((order) => (
                  <tr key={order.id} className="border-t">
                    <td className="p-2 font-mono text-xs">{order.orderNumber}</td>
                    <td className="p-2">{order.status}</td>
                    <td className="p-2">{order.paymentStatus}</td>
                    <td className="p-2">
                      {order.currency} {order.totalAmount}
                    </td>
                    <td className="p-2 flex flex-wrap items-center gap-2">
                      <input
                        className="rounded border px-2 py-1 text-xs"
                        placeholder="Tracking #"
                        value={trackingByOrder[order.id] ?? order.trackingNumber}
                        onChange={(e) =>
                          setTrackingByOrder((prev) => ({ ...prev, [order.id]: e.target.value }))
                        }
                      />
                      <button
                        type="button"
                        disabled={busy}
                        className="underline text-xs"
                        onClick={() => runOrderAction(order.id, 'ship', false)}
                      >
                        Preview ship
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        className="rounded border px-2 py-0.5 text-xs"
                        onClick={() => runOrderAction(order.id, 'ship', true)}
                      >
                        Ship
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        className="underline text-xs"
                        onClick={() => runOrderAction(order.id, 'cancel', false)}
                      >
                        Preview cancel
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        className="rounded border px-2 py-0.5 text-xs"
                        onClick={() => runOrderAction(order.id, 'cancel', true)}
                      >
                        Cancel
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <p className="text-sm">No orders recorded yet.</p>
        )}
      </div>

      {/* Live Inventory Operations */}
      <div className="space-y-3">
        <h3 className="text-lg font-semibold">Inventory Levels &amp; Atomic Adjustment</h3>
        {operations.engine.inventoryLevels.length ? (
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead>
                <tr>
                  <th className="p-2 text-left">SKU</th>
                  <th className="p-2 text-left">Item</th>
                  <th className="p-2 text-left">On Hand</th>
                  <th className="p-2 text-left">Allocated</th>
                  <th className="p-2 text-left">Available</th>
                </tr>
              </thead>
              <tbody>
                {operations.engine.inventoryLevels.map((row) => (
                  <tr key={row.sku} className="border-t">
                    <td className="p-2 font-mono text-xs">{row.sku}</td>
                    <td className="p-2">{row.name}</td>
                    <td className="p-2">{row.onHand}</td>
                    <td className="p-2">{row.allocated}</td>
                    <td className="p-2">{row.available}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <p className="text-sm">No tracked inventory SKUs yet.</p>
        )}
        <div className="flex flex-wrap gap-2 items-center text-sm">
          <input
            className="rounded border p-1.5"
            placeholder="SKU"
            value={stockSku}
            onChange={(e) => setStockSku(e.target.value)}
          />
          <input
            className="rounded border p-1.5 w-24"
            placeholder="Delta (+/-)"
            value={stockDelta}
            onChange={(e) => setStockDelta(e.target.value)}
          />
          <input
            className="rounded border p-1.5"
            placeholder="Audit reason"
            value={stockReason}
            onChange={(e) => setStockReason(e.target.value)}
          />
          <button
            type="button"
            disabled={busy}
            className="underline"
            onClick={() => runInventoryAdjust(false)}
          >
            Preview adjustment
          </button>
          <button
            type="button"
            disabled={busy}
            className="rounded border px-3 py-1"
            onClick={() => runInventoryAdjust(true)}
          >
            Apply adjustment
          </button>
        </div>
      </div>

      {/* Durable Economic Budgets Console */}
      {operations.budgets.supported && (
        <div className="space-y-3">
          <h3 className="text-lg font-semibold">Agent Economic Budgets (Immutable Caps)</h3>
          {operations.budgets.budgets.length ? (
            <div className="overflow-x-auto">
              <table className="w-full text-sm">
                <thead>
                  <tr>
                    <th className="p-2 text-left">Budget ID</th>
                    <th className="p-2 text-left">Principal</th>
                    <th className="p-2 text-left">Limit</th>
                    <th className="p-2 text-left">Committed</th>
                    <th className="p-2 text-left">Available</th>
                    <th className="p-2 text-left">Commitments</th>
                  </tr>
                </thead>
                <tbody>
                  {operations.budgets.budgets.map((b) => (
                    <tr key={b.budgetId} className="border-t">
                      <td className="p-2 font-mono text-xs">{b.budgetId}</td>
                      <td className="p-2 font-mono text-xs">{b.principalId}</td>
                      <td className="p-2">
                        {b.currency} {b.limit}
                      </td>
                      <td className="p-2">
                        {b.currency} {b.committed}
                      </td>
                      <td className="p-2">
                        {b.currency} {b.available}
                      </td>
                      <td className="p-2">
                        <button
                          type="button"
                          disabled={busy}
                          className="underline text-xs"
                          onClick={() => loadCommitments(b.budgetId)}
                        >
                          Inspect debits
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <p className="text-sm">No durable agent budgets provisioned yet.</p>
          )}

          <div className="flex flex-wrap gap-2 items-center text-sm">
            <input
              className="rounded border p-1.5"
              placeholder="Budget ID"
              value={budgetId}
              onChange={(e) => setBudgetId(e.target.value)}
            />
            <input
              className="rounded border p-1.5"
              placeholder="Principal ID"
              value={principalId}
              onChange={(e) => setPrincipalId(e.target.value)}
            />
            <input
              className="rounded border p-1.5 w-28"
              placeholder="Limit (exact)"
              value={budgetAmount}
              onChange={(e) => setBudgetAmount(e.target.value)}
            />
            <input
              className="rounded border p-1.5 w-20"
              placeholder="USD"
              value={budgetCurrency}
              onChange={(e) => setBudgetCurrency(e.target.value)}
            />
            <button
              type="button"
              disabled={busy}
              className="underline"
              onClick={() => runProvisionBudget(false)}
            >
              Preview budget
            </button>
            <button
              type="button"
              disabled={busy}
              className="rounded border px-3 py-1"
              onClick={() => runProvisionBudget(true)}
            >
              Provision budget
            </button>
          </div>

          {commitmentsView && (
            <div className="rounded border p-3 text-sm space-y-1">
              <p className="font-semibold">
                Immutable Debits for {commitmentsView.budgetId} (
                {commitmentsView.commitments.length})
              </p>
              {commitmentsView.commitments.length ? (
                commitmentsView.commitments.map((c) => (
                  <p key={c.commandId} className="font-mono text-xs">
                    {c.createdAt} · {c.currency} {c.amount} · key={c.idempotencyKey}
                  </p>
                ))
              ) : (
                <p className="text-xs">No debits recorded yet.</p>
              )}
            </div>
          )}
        </div>
      )}

      {/* Offline Audit Bundle Exporter & Verifier */}
      {operations.audit.supported && (
        <div className="space-y-2">
          <h3 className="text-lg font-semibold">Portable Audit Bundle &amp; Offline Verifier</h3>
          <div className="flex flex-wrap gap-3 text-sm">
            <button
              type="button"
              disabled={busy}
              className="rounded border px-3 py-1"
              onClick={exportBundle}
            >
              Export live audit bundle
            </button>
            <button
              type="button"
              disabled={busy || !bundleText.trim()}
              className="rounded border px-3 py-1"
              onClick={verifyBundle}
            >
              Verify bundle offline
            </button>
          </div>
          <textarea
            className="w-full rounded border p-2 font-mono text-xs"
            rows={5}
            placeholder="Export the live audit bundle or paste any JSON audit bundle to verify offline..."
            value={bundleText}
            onChange={(e) => setBundleText(e.target.value)}
          />
          {bundleVerification && (
            <p role="status" className="text-sm font-medium">
              {bundleVerification}
            </p>
          )}
        </div>
      )}
    </section>
  );
}
