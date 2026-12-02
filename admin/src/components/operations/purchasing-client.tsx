'use client';

import { useMemo, useState } from 'react';
import { Card, CardContent, Badge } from '@stateset/design';
import { useEmbeddedData } from '@/hooks/use-embedded-data';
import {
  getPurchasingPageData,
  previewOrCreatePurchaseOrder,
  previewOrCreateSupplier,
  transitionPurchaseOrder,
  type CreatePurchaseOrderActionResult,
  type CreateSupplierActionResult,
  type TransitionPurchaseOrderActionResult,
} from '@/app/actions/operations';
import { formatMoney } from '@/lib/finance/format';
import type { PurchaseOrder } from '@/lib/embedded';

type DsBadgeVariant =
  | 'default'
  | 'primary'
  | 'accent'
  | 'success'
  | 'warning'
  | 'danger'
  | 'outline';

const statusBadgeVariants: Record<string, DsBadgeVariant> = {
  draft: 'outline',
  submitted: 'primary',
  pending_approval: 'primary',
  approved: 'accent',
  sent: 'primary',
  received: 'success',
  completed: 'success',
  cancelled: 'outline',
};

function normalizeStatus(status: string): string {
  return status.trim().toLowerCase().replace(/\s+/g, '_');
}

export default function PurchasingClient() {
  const { data, isLoading, error, refetch } = useEmbeddedData(() => getPurchasingPageData(), {
    refreshInterval: 60000,
  });
  const [statusFilter, setStatusFilter] = useState('all');

  // Create Supplier state (preview-first)
  const [supplierName, setSupplierName] = useState('');
  const [supplierCode, setSupplierCode] = useState('');
  const [supplierEmail, setSupplierEmail] = useState('');
  const [supplierPhone, setSupplierPhone] = useState('');
  const [supplierPreview, setSupplierPreview] = useState<CreateSupplierActionResult | null>(null);

  // Create PO state (preview-first, exact decimal)
  const [poSupplierId, setPoSupplierId] = useState('');
  const [poCurrency, setPoCurrency] = useState('USD');
  const [poSku, setPoSku] = useState('');
  const [poItemName, setPoItemName] = useState('');
  const [poQty, setPoQty] = useState('1');
  const [poUnitCost, setPoUnitCost] = useState('');
  const [poNotes, setPoNotes] = useState('');
  const [poPreview, setPoPreview] = useState<CreatePurchaseOrderActionResult | null>(null);

  // Lifecycle transition preview state
  const [transitionPreview, setTransitionPreview] =
    useState<TransitionPurchaseOrderActionResult | null>(null);

  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionMessage, setActionMessage] = useState<string | null>(null);

  const statuses = useMemo(() => {
    const unique = new Set((data?.purchaseOrders || []).map((po) => po.status));
    return ['all', ...Array.from(unique).sort()];
  }, [data]);

  const supplierNames = useMemo(() => {
    const names = new Map<string, string>();
    for (const supplier of data?.suppliers || []) {
      names.set(supplier.id, supplier.name);
    }
    return names;
  }, [data]);

  const activeSuppliers = useMemo(
    () => (data?.suppliers || []).filter((supplier) => supplier.isActive),
    [data],
  );

  if (isLoading && !data) {
    return (
      <Card>
        <CardContent>
          <div className="animate-pulse space-y-4" data-testid="purchasing-loading">
            <div className="h-6 w-48 rounded bg-ds-muted" />
            <div className="h-32 rounded bg-ds-muted" />
          </div>
        </CardContent>
      </Card>
    );
  }

  if (error || !data) {
    return (
      <Card className="border-ds-status-fail/30">
        <CardContent>
          <p className="text-sm text-ds-status-fail">Failed to load purchasing</p>
        </CardContent>
      </Card>
    );
  }

  const purchaseOrders: PurchaseOrder[] =
    statusFilter === 'all'
      ? data.purchaseOrders
      : data.purchaseOrders.filter((po) => po.status === statusFilter);

  const effectiveSupplierId = poSupplierId || activeSuppliers[0]?.id || '';

  async function handlePreviewSupplier(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await previewOrCreateSupplier({
        name: supplierName,
        supplierCode: supplierCode || undefined,
        email: supplierEmail || undefined,
        phone: supplierPhone || undefined,
        apply: false,
      });
      setSupplierPreview(result);
    } catch (err) {
      setSupplierPreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview supplier');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitSupplier() {
    if (!supplierPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateSupplier({
        name: supplierPreview.name,
        supplierCode: supplierPreview.supplierCode,
        email: supplierPreview.email,
        phone: supplierPreview.phone,
        apply: true,
      });
      setSupplierPreview(null);
      setSupplierName('');
      setSupplierCode('');
      setSupplierEmail('');
      setSupplierPhone('');
      setActionMessage(`Created supplier ${result.supplier?.name ?? result.name}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create supplier');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewPO(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await previewOrCreatePurchaseOrder({
        supplierId: effectiveSupplierId,
        currency: poCurrency.trim().toUpperCase() || 'USD',
        notes: poNotes || undefined,
        items: [
          {
            sku: poSku,
            name: poItemName,
            quantity: Number.parseInt(poQty, 10),
            unitCostExact: poUnitCost.trim(),
          },
        ],
        apply: false,
      });
      setPoPreview(result);
    } catch (err) {
      setPoPreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview purchase order');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitPO() {
    if (!poPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreatePurchaseOrder({
        supplierId: poPreview.supplierId,
        currency: poPreview.currency,
        notes: poPreview.notes,
        items: poPreview.lines.map((line) => ({
          sku: line.sku,
          name: line.name,
          quantity: line.quantity,
          unitCostExact: line.unitCostExact,
        })),
        apply: true,
      });
      setPoPreview(null);
      setPoSku('');
      setPoItemName('');
      setPoQty('1');
      setPoUnitCost('');
      setPoNotes('');
      setActionMessage(
        `Created ${result.purchaseOrder?.poNumber ?? 'purchase order'} (${formatMoney(result.estimatedTotalExact, result.currency)}).`,
      );
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create purchase order');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewTransition(
    purchaseOrderId: string,
    action: 'submit' | 'approve' | 'send' | 'cancel',
  ) {
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await transitionPurchaseOrder({ purchaseOrderId, action, apply: false });
      setTransitionPreview(result);
    } catch (err) {
      setTransitionPreview(null);
      setActionError(err instanceof Error ? err.message : `Unable to preview PO ${action}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitTransition() {
    if (!transitionPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await transitionPurchaseOrder({
        purchaseOrderId: transitionPreview.purchaseOrderId,
        action: transitionPreview.action,
        apply: true,
      });
      setTransitionPreview(null);
      setActionMessage(`Updated ${result.poNumber} to ${result.targetStatus}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to update purchase order');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold">Purchasing</h1>
          <p className="text-sm text-ds-muted-foreground">
            Purchase orders and suppliers · preview-first exact-decimal governance
          </p>
        </div>
        <label className="flex items-center gap-2 text-sm">
          <span className="text-ds-muted-foreground">Status</span>
          <select
            aria-label="Filter purchase orders by status"
            value={statusFilter}
            onChange={(event) => setStatusFilter(event.target.value)}
            className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm capitalize"
          >
            {statuses.map((status) => (
              <option key={status} value={status}>
                {status === 'all' ? 'All statuses' : status}
              </option>
            ))}
          </select>
        </label>
      </div>

      {actionError && (
        <Card className="border-ds-status-fail/30">
          <CardContent>
            <p className="text-sm text-ds-status-fail" role="alert">
              {actionError}
            </p>
          </CardContent>
        </Card>
      )}

      {actionMessage && (
        <Card className="border-ds-status-pass/30">
          <CardContent>
            <p className="text-sm text-ds-status-pass" role="status">
              {actionMessage}
            </p>
          </CardContent>
        </Card>
      )}

      {transitionPreview && (
        <Card className="border-ds-accent/40">
          <CardContent>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1 text-sm">
                <p className="font-semibold">
                  Preview: {transitionPreview.action} {transitionPreview.poNumber}
                </p>
                <p className="text-ds-muted-foreground">
                  Status: <span className="font-mono">{transitionPreview.currentStatus}</span> →{' '}
                  <span className="font-mono">{transitionPreview.targetStatus}</span> · Total{' '}
                  <span className="font-mono">{formatMoney(transitionPreview.totalExact)}</span>
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleCommitTransition}
                  className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                >
                  Confirm {transitionPreview.action}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setTransitionPreview(null)}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                >
                  Dismiss
                </button>
              </div>
            </div>
          </CardContent>
        </Card>
      )}

      <div className="grid gap-4 lg:grid-cols-2">
        <Card>
          <CardContent>
            <details>
              <summary className="cursor-pointer text-sm font-semibold">
                Create purchase order · Exact-decimal preview &amp; commit
              </summary>
              <form onSubmit={handlePreviewPO} className="mt-4 space-y-3 text-sm">
                <div className="grid gap-3 sm:grid-cols-2">
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Supplier</span>
                    <select
                      aria-label="Purchase order supplier"
                      value={effectiveSupplierId}
                      onChange={(event) => setPoSupplierId(event.target.value)}
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    >
                      {activeSuppliers.map((supplier) => (
                        <option key={supplier.id} value={supplier.id}>
                          {supplier.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Currency</span>
                    <input
                      aria-label="Purchase order currency"
                      value={poCurrency}
                      onChange={(event) => setPoCurrency(event.target.value)}
                      maxLength={3}
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm uppercase"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">SKU</span>
                    <input
                      aria-label="Purchase order item SKU"
                      value={poSku}
                      onChange={(event) => setPoSku(event.target.value)}
                      placeholder="SKU-100"
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Item name</span>
                    <input
                      aria-label="Purchase order item name"
                      value={poItemName}
                      onChange={(event) => setPoItemName(event.target.value)}
                      placeholder="Bearing Assembly"
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Quantity</span>
                    <input
                      aria-label="Purchase order item quantity"
                      type="number"
                      min={1}
                      step={1}
                      value={poQty}
                      onChange={(event) => setPoQty(event.target.value)}
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Unit cost (exact decimal)</span>
                    <input
                      aria-label="Purchase order unit cost"
                      value={poUnitCost}
                      onChange={(event) => setPoUnitCost(event.target.value)}
                      placeholder="12.50"
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                </div>
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Notes (optional)</span>
                  <input
                    aria-label="Purchase order notes"
                    value={poNotes}
                    onChange={(event) => setPoNotes(event.target.value)}
                    placeholder="Restock Q4"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                  />
                </label>
                <button
                  type="submit"
                  disabled={busy || activeSuppliers.length === 0}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  Preview purchase order
                </button>
              </form>
              {poPreview && (
                <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                  <p className="font-semibold">
                    PO Preview · {poPreview.supplierName} · Total{' '}
                    <span className="font-mono">
                      {formatMoney(poPreview.estimatedTotalExact, poPreview.currency)}
                    </span>
                  </p>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCommitPO}
                      className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      Confirm create PO
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setPoPreview(null)}
                      className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                    >
                      Cancel
                    </button>
                  </div>
                </div>
              )}
            </details>
          </CardContent>
        </Card>

        <Card>
          <CardContent>
            <details>
              <summary className="cursor-pointer text-sm font-semibold">
                Register supplier · Preview &amp; commit
              </summary>
              <form onSubmit={handlePreviewSupplier} className="mt-4 space-y-3 text-sm">
                <div className="grid gap-3 sm:grid-cols-2">
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Supplier name</span>
                    <input
                      aria-label="Supplier name"
                      value={supplierName}
                      onChange={(event) => setSupplierName(event.target.value)}
                      placeholder="Pacific Precision Co"
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Code (optional)</span>
                    <input
                      aria-label="Supplier code"
                      value={supplierCode}
                      onChange={(event) => setSupplierCode(event.target.value)}
                      placeholder="SUP-PPC"
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Email (optional)</span>
                    <input
                      aria-label="Supplier email"
                      type="email"
                      value={supplierEmail}
                      onChange={(event) => setSupplierEmail(event.target.value)}
                      placeholder="orders@pacific.example"
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Phone (optional)</span>
                    <input
                      aria-label="Supplier phone"
                      value={supplierPhone}
                      onChange={(event) => setSupplierPhone(event.target.value)}
                      placeholder="+1-555-0199"
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    />
                  </label>
                </div>
                <button
                  type="submit"
                  disabled={busy}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  Preview supplier
                </button>
              </form>
              {supplierPreview && (
                <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                  <p className="font-semibold">Supplier Preview · {supplierPreview.name}</p>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCommitSupplier}
                      className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      Confirm create supplier
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setSupplierPreview(null)}
                      className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                    >
                      Cancel
                    </button>
                  </div>
                </div>
              )}
            </details>
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Purchase orders ({purchaseOrders.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">PO</th>
                  <th className="py-2 pr-4 font-medium">Supplier</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Created</th>
                  <th className="py-2 pr-4 font-medium">Updated</th>
                  <th className="py-2 pr-4 text-right font-medium">Subtotal</th>
                  <th className="py-2 pr-4 text-right font-medium">Total</th>
                  <th className="py-2 text-right font-medium">Actions</th>
                </tr>
              </thead>
              <tbody>
                {purchaseOrders.map((po) => {
                  const status = normalizeStatus(po.status);
                  const canSubmit = status === 'draft';
                  const canApprove = ['draft', 'pending_approval', 'submitted'].includes(status);
                  const canSend = status === 'approved';
                  const canCancel = !['received', 'completed', 'cancelled'].includes(status);

                  return (
                    <tr key={po.id} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4 font-mono">{po.poNumber}</td>
                      <td className="py-2 pr-4">
                        {supplierNames.get(po.supplierId) || po.supplierId}
                      </td>
                      <td className="py-2 pr-4">
                        <Badge variant={statusBadgeVariants[status] || 'default'}>
                          {po.status}
                        </Badge>
                      </td>
                      <td className="py-2 pr-4">{po.createdAt.slice(0, 10)}</td>
                      <td className="py-2 pr-4">{po.updatedAt.slice(0, 10)}</td>
                      <td className="py-2 pr-4 text-right font-mono">
                        {formatMoney(po.subtotalExact ?? po.subtotal, po.currency)}
                      </td>
                      <td className="py-2 pr-4 text-right font-mono">
                        {formatMoney(po.totalExact ?? po.total, po.currency)}
                      </td>
                      <td className="py-2 text-right">
                        <div className="inline-flex flex-wrap justify-end gap-1.5">
                          {canSubmit && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewTransition(po.id, 'submit')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Submit
                            </button>
                          )}
                          {canApprove && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewTransition(po.id, 'approve')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Approve
                            </button>
                          )}
                          {canSend && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewTransition(po.id, 'send')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Send
                            </button>
                          )}
                          {canCancel && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewTransition(po.id, 'cancel')}
                              className="rounded border border-ds-status-fail/40 px-2 py-0.5 text-xs text-ds-status-fail hover:bg-ds-muted"
                            >
                              Cancel
                            </button>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                })}
                {purchaseOrders.length === 0 && (
                  <tr>
                    <td colSpan={8} className="py-6 text-center text-ds-muted-foreground">
                      No purchase orders match this filter.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Suppliers ({data.suppliers.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Supplier</th>
                  <th className="py-2 pr-4 font-medium">Code</th>
                  <th className="py-2 pr-4 font-medium">Email</th>
                  <th className="py-2 pr-4 font-medium">Phone</th>
                  <th className="py-2 font-medium">Active</th>
                </tr>
              </thead>
              <tbody>
                {data.suppliers.map((supplier) => (
                  <tr key={supplier.id} className="border-b border-ds-border/50">
                    <td className="py-2 pr-4">{supplier.name}</td>
                    <td className="py-2 pr-4 font-mono">{supplier.supplierCode || '—'}</td>
                    <td className="py-2 pr-4">{supplier.email || '—'}</td>
                    <td className="py-2 pr-4">{supplier.phone || '—'}</td>
                    <td className="py-2">
                      <Badge variant={supplier.isActive ? 'success' : 'outline'}>
                        {supplier.isActive ? 'active' : 'inactive'}
                      </Badge>
                    </td>
                  </tr>
                ))}
                {data.suppliers.length === 0 && (
                  <tr>
                    <td colSpan={5} className="py-6 text-center text-ds-muted-foreground">
                      No suppliers found.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </CardContent>
      </Card>
    </div>
  );
}
