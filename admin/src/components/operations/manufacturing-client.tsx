'use client';

import Link from 'next/link';
import { useMemo, useState } from 'react';
import { Card, CardContent, Badge } from '@stateset/design';
import { useEmbeddedData } from '@/hooks/use-embedded-data';
import {
  getManufacturingPageData,
  previewOrCreateNcr,
  previewOrCreateWorkOrder,
  transitionNcr,
  transitionWorkOrder,
  type CreateNcrActionResult,
  type CreateWorkOrderActionResult,
  type TransitionNcrActionResult,
  type TransitionWorkOrderActionResult,
} from '@/app/actions/operations';
import type { WorkOrder } from '@/lib/embedded';

type DsBadgeVariant =
  | 'default'
  | 'primary'
  | 'accent'
  | 'success'
  | 'warning'
  | 'danger'
  | 'outline';

const workOrderStatusVariants: Record<string, DsBadgeVariant> = {
  draft: 'outline',
  planned: 'outline',
  released: 'primary',
  in_progress: 'accent',
  partially_completed: 'accent',
  completed: 'success',
  cancelled: 'outline',
};

const severityVariants: Record<string, DsBadgeVariant> = {
  observation: 'outline',
  minor: 'default',
  major: 'warning',
  critical: 'danger',
};

function normalizeStatus(status: string): string {
  return status.trim().toLowerCase().replace(/\s+/g, '_');
}

function countBy<T>(items: T[], key: (item: T) => string): { key: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const item of items) {
    const k = key(item);
    counts.set(k, (counts.get(k) || 0) + 1);
  }
  return Array.from(counts.entries())
    .map(([k, count]) => ({ key: k, count }))
    .sort((left, right) => left.key.localeCompare(right.key));
}

export default function ManufacturingClient() {
  const { data, isLoading, error, refetch } = useEmbeddedData(() => getManufacturingPageData(), {
    refreshInterval: 60000,
  });
  const [statusFilter, setStatusFilter] = useState('all');

  // Create work order state
  const [woProductId, setWoProductId] = useState('');
  const [woQuantity, setWoQuantity] = useState('10');
  const [woPriority, setWoPriority] = useState<'low' | 'normal' | 'high' | 'urgent'>('normal');
  const [woNotes, setWoNotes] = useState('');
  const [woCreatePreview, setWoCreatePreview] = useState<CreateWorkOrderActionResult | null>(null);

  // Create NCR state
  const [ncrSku, setNcrSku] = useState('');
  const [ncrSource, setNcrSource] = useState<
    | 'inspection'
    | 'production_defect'
    | 'customer_complaint'
    | 'supplier_issue'
    | 'internal_audit'
    | 'shipping_damage'
  >('inspection');
  const [ncrSeverity, setNcrSeverity] = useState<'observation' | 'minor' | 'major' | 'critical'>(
    'major',
  );
  const [ncrQty, setNcrQty] = useState('1');
  const [ncrDescription, setNcrDescription] = useState('');
  const [ncrCreatePreview, setNcrCreatePreview] = useState<CreateNcrActionResult | null>(null);

  // Transition previews
  const [woTransitionPreview, setWoTransitionPreview] =
    useState<TransitionWorkOrderActionResult | null>(null);
  const [ncrTransitionPreview, setNcrTransitionPreview] =
    useState<TransitionNcrActionResult | null>(null);
  const [dispositionByNcr, setDispositionByNcr] = useState<Record<string, string>>({});

  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionMessage, setActionMessage] = useState<string | null>(null);

  const statuses = useMemo(() => {
    const unique = new Set((data?.workOrders || []).map((order) => order.status));
    return ['all', ...Array.from(unique).sort()];
  }, [data]);

  const inspectionCounts = useMemo(
    () => countBy(data?.inspections || [], (inspection) => inspection.status),
    [data],
  );

  if (isLoading && !data) {
    return (
      <Card>
        <CardContent>
          <div className="animate-pulse space-y-4" data-testid="manufacturing-loading">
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
          <p className="text-sm text-ds-status-fail">Failed to load manufacturing data</p>
        </CardContent>
      </Card>
    );
  }

  const workOrders: WorkOrder[] =
    statusFilter === 'all'
      ? data.workOrders
      : data.workOrders.filter((order) => order.status === statusFilter);

  const openNcrs = data.ncrs.filter((ncr) => !['closed', 'cancelled'].includes(normalizeStatus(ncr.status)));

  async function handlePreviewCreateWorkOrder(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await previewOrCreateWorkOrder({
        productId: woProductId,
        quantityToBuildExact: woQuantity,
        priority: woPriority,
        notes: woNotes || undefined,
        apply: false,
      });
      setWoCreatePreview(result);
    } catch (err) {
      setWoCreatePreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview work order');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCreateWorkOrder() {
    if (!woCreatePreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateWorkOrder({
        productId: woCreatePreview.productId,
        quantityToBuildExact: woCreatePreview.quantityToBuildExact,
        priority: woCreatePreview.priority as 'low' | 'normal' | 'high' | 'urgent',
        notes: woCreatePreview.notes,
        apply: true,
      });
      setWoCreatePreview(null);
      setWoProductId('');
      setWoNotes('');
      setActionMessage(`Created work order ${result.workOrder?.workOrderNumber ?? ''}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create work order');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewWorkOrderTransition(
    workOrderId: string,
    action: 'start' | 'complete' | 'cancel',
  ) {
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await transitionWorkOrder({ workOrderId, action, apply: false });
      setWoTransitionPreview(result);
      setNcrTransitionPreview(null);
    } catch (err) {
      setWoTransitionPreview(null);
      setActionError(
        err instanceof Error ? err.message : `Unable to preview work order ${action}`,
      );
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitWorkOrderTransition() {
    if (!woTransitionPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await transitionWorkOrder({
        workOrderId: woTransitionPreview.workOrderId,
        action: woTransitionPreview.action,
        quantityCompletedExact: woTransitionPreview.quantityCompletedExact,
        apply: true,
      });
      setWoTransitionPreview(null);
      setActionMessage(`Updated ${result.workOrderNumber} to ${result.targetStatus}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to update work order');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewCreateNcr(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await previewOrCreateNcr({
        source: ncrSource,
        severity: ncrSeverity,
        sku: ncrSku,
        quantityAffectedExact: ncrQty,
        description: ncrDescription,
        apply: false,
      });
      setNcrCreatePreview(result);
    } catch (err) {
      setNcrCreatePreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview NCR');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCreateNcr() {
    if (!ncrCreatePreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateNcr({
        source: ncrCreatePreview.source as
          | 'inspection'
          | 'production_defect'
          | 'customer_complaint'
          | 'supplier_issue'
          | 'internal_audit'
          | 'shipping_damage',
        severity: ncrCreatePreview.severity as 'observation' | 'minor' | 'major' | 'critical',
        sku: ncrCreatePreview.sku,
        quantityAffectedExact: ncrCreatePreview.quantityAffectedExact,
        description: ncrCreatePreview.description,
        apply: true,
      });
      setNcrCreatePreview(null);
      setNcrSku('');
      setNcrDescription('');
      setActionMessage(`Filed ${result.ncr?.ncrNumber ?? 'NCR'}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create NCR');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewNcrTransition(ncrId: string, action: 'close' | 'cancel') {
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const disposition =
        action === 'close' ? ((dispositionByNcr[ncrId] || 'rework') as 'rework') : undefined;
      const result = await transitionNcr({ ncrId, action, disposition, apply: false });
      setNcrTransitionPreview(result);
      setWoTransitionPreview(null);
    } catch (err) {
      setNcrTransitionPreview(null);
      setActionError(err instanceof Error ? err.message : `Unable to preview NCR ${action}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitNcrTransition() {
    if (!ncrTransitionPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await transitionNcr({
        ncrId: ncrTransitionPreview.ncrId,
        action: ncrTransitionPreview.action,
        disposition: ncrTransitionPreview.disposition as
          | 'use_as_is'
          | 'rework'
          | 'repair'
          | 'scrap'
          | 'return_to_vendor'
          | 'downgrade'
          | 'sort_and_screen'
          | undefined,
        apply: true,
      });
      setNcrTransitionPreview(null);
      setActionMessage(`Updated ${result.ncrNumber} to ${result.targetStatus}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to update NCR');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold">Manufacturing</h1>
          <Link href="/operations/manufacturing/setup" className="text-sm underline">
            Manage BOMs, batches and costs
          </Link>
          <p className="text-sm text-ds-muted-foreground">
            Work orders and quality inspections · preview-first operator controls
          </p>
        </div>
        <label className="flex items-center gap-2 text-sm">
          <span className="text-ds-muted-foreground">Status</span>
          <select
            aria-label="Filter work orders by status"
            value={statusFilter}
            onChange={(event) => setStatusFilter(event.target.value)}
            className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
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

      {woTransitionPreview && (
        <Card className="border-ds-accent/40">
          <CardContent>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1 text-sm">
                <p className="font-semibold">
                  Preview: {woTransitionPreview.action} {woTransitionPreview.workOrderNumber}
                </p>
                <p className="text-ds-muted-foreground">
                  Status: <span className="font-mono">{woTransitionPreview.currentStatus}</span> →{' '}
                  <span className="font-mono">{woTransitionPreview.targetStatus}</span>
                  {woTransitionPreview.quantityCompletedExact
                    ? ` · Qty: ${woTransitionPreview.quantityCompletedExact}`
                    : ''}
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleCommitWorkOrderTransition}
                  className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                >
                  Confirm {woTransitionPreview.action}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setWoTransitionPreview(null)}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                >
                  Dismiss
                </button>
              </div>
            </div>
          </CardContent>
        </Card>
      )}

      {ncrTransitionPreview && (
        <Card className="border-ds-accent/40">
          <CardContent>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1 text-sm">
                <p className="font-semibold">
                  Preview: {ncrTransitionPreview.action} {ncrTransitionPreview.ncrNumber}
                </p>
                <p className="text-ds-muted-foreground">
                  Status: <span className="font-mono">{ncrTransitionPreview.currentStatus}</span> →{' '}
                  <span className="font-mono">{ncrTransitionPreview.targetStatus}</span>
                  {ncrTransitionPreview.disposition
                    ? ` · Disposition: ${ncrTransitionPreview.disposition}`
                    : ''}
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleCommitNcrTransition}
                  className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                >
                  Confirm {ncrTransitionPreview.action}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setNcrTransitionPreview(null)}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                >
                  Dismiss
                </button>
              </div>
            </div>
          </CardContent>
        </Card>
      )}

      <div className="grid grid-cols-2 gap-4 sm:grid-cols-3">
        <Card>
          <CardContent>
            <p className="text-xs uppercase tracking-ds-kicker text-ds-muted-foreground">
              Work orders
            </p>
            <p className="mt-1 font-mono text-lg font-semibold">{data.workOrders.length}</p>
          </CardContent>
        </Card>
        <Card>
          <CardContent>
            <p className="text-xs uppercase tracking-ds-kicker text-ds-muted-foreground">
              Inspections
            </p>
            <p className="mt-1 font-mono text-lg font-semibold">{data.inspections.length}</p>
          </CardContent>
        </Card>
        <Card className={openNcrs.length > 0 ? 'border-ds-status-fail/30' : undefined}>
          <CardContent>
            <p className="text-xs uppercase tracking-ds-kicker text-ds-muted-foreground">
              Open NCRs
            </p>
            <p className="mt-1 font-mono text-lg font-semibold">{openNcrs.length}</p>
          </CardContent>
        </Card>
      </div>

      <div className="grid gap-4 lg:grid-cols-2">
        <Card>
          <CardContent>
            <details>
              <summary className="cursor-pointer text-sm font-semibold">
                Create work order · Preview &amp; commit
              </summary>
              <form onSubmit={handlePreviewCreateWorkOrder} className="mt-3 space-y-2.5 text-sm">
                <div className="grid gap-2 sm:grid-cols-3">
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Product ID</span>
                    <input
                      aria-label="Work order product ID"
                      value={woProductId}
                      onChange={(event) => setWoProductId(event.target.value)}
                      placeholder="prod_200"
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Quantity to build</span>
                    <input
                      aria-label="Work order build quantity"
                      value={woQuantity}
                      onChange={(event) => setWoQuantity(event.target.value)}
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Priority</span>
                    <select
                      aria-label="Work order priority"
                      value={woPriority}
                      onChange={(event) =>
                        setWoPriority(event.target.value as 'low' | 'normal' | 'high' | 'urgent')
                      }
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    >
                      <option value="low">low</option>
                      <option value="normal">normal</option>
                      <option value="high">high</option>
                      <option value="urgent">urgent</option>
                    </select>
                  </label>
                </div>
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Notes (optional)</span>
                  <input
                    aria-label="Work order notes"
                    value={woNotes}
                    onChange={(event) => setWoNotes(event.target.value)}
                    placeholder="Batch run"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                  />
                </label>
                <button
                  type="submit"
                  disabled={busy}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  Preview work order
                </button>
              </form>
              {woCreatePreview && (
                <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                  <p className="font-semibold">
                    Work Order Preview · {woCreatePreview.productId} · Qty{' '}
                    {woCreatePreview.quantityToBuildExact} ({woCreatePreview.priority})
                  </p>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCommitCreateWorkOrder}
                      className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      Confirm work order
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setWoCreatePreview(null)}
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
                File non-conformance report · Preview &amp; commit
              </summary>
              <form onSubmit={handlePreviewCreateNcr} className="mt-3 space-y-2.5 text-sm">
                <div className="grid gap-2 sm:grid-cols-2">
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">SKU</span>
                    <input
                      aria-label="NCR SKU"
                      value={ncrSku}
                      onChange={(event) => setNcrSku(event.target.value)}
                      placeholder="SKU-1000"
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Quantity affected</span>
                    <input
                      aria-label="NCR affected quantity"
                      value={ncrQty}
                      onChange={(event) => setNcrQty(event.target.value)}
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                </div>
                <div className="grid gap-2 sm:grid-cols-2">
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Source</span>
                    <select
                      aria-label="NCR source"
                      value={ncrSource}
                      onChange={(event) =>
                        setNcrSource(
                          event.target.value as
                            | 'inspection'
                            | 'production_defect'
                            | 'customer_complaint'
                            | 'supplier_issue'
                            | 'internal_audit'
                            | 'shipping_damage',
                        )
                      }
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    >
                      <option value="inspection">inspection</option>
                      <option value="production_defect">production_defect</option>
                      <option value="customer_complaint">customer_complaint</option>
                      <option value="supplier_issue">supplier_issue</option>
                      <option value="internal_audit">internal_audit</option>
                      <option value="shipping_damage">shipping_damage</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Severity</span>
                    <select
                      aria-label="NCR severity"
                      value={ncrSeverity}
                      onChange={(event) =>
                        setNcrSeverity(
                          event.target.value as 'observation' | 'minor' | 'major' | 'critical',
                        )
                      }
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    >
                      <option value="observation">observation</option>
                      <option value="minor">minor</option>
                      <option value="major">major</option>
                      <option value="critical">critical</option>
                    </select>
                  </label>
                </div>
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Description</span>
                  <input
                    aria-label="NCR description"
                    value={ncrDescription}
                    onChange={(event) => setNcrDescription(event.target.value)}
                    placeholder="Tolerance deviation"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                  />
                </label>
                <button
                  type="submit"
                  disabled={busy}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  Preview NCR
                </button>
              </form>
              {ncrCreatePreview && (
                <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                  <p className="font-semibold">
                    NCR Preview · {ncrCreatePreview.sku} · Qty{' '}
                    {ncrCreatePreview.quantityAffectedExact} ({ncrCreatePreview.severity})
                  </p>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCommitCreateNcr}
                      className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      Confirm file NCR
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setNcrCreatePreview(null)}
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
            Work orders ({workOrders.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Work order</th>
                  <th className="py-2 pr-4 font-medium">Product</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Priority</th>
                  <th className="py-2 pr-4 font-medium">Created</th>
                  <th className="py-2 pr-4 text-right font-medium">To build</th>
                  <th className="py-2 pr-4 text-right font-medium">Completed</th>
                  <th className="py-2 text-right font-medium">Actions</th>
                </tr>
              </thead>
              <tbody>
                {workOrders.map((order) => {
                  const status = normalizeStatus(order.status);
                  const canStart = ['draft', 'planned', 'released'].includes(status);
                  const canComplete = ['in_progress', 'partially_completed'].includes(status);
                  const canCancel = !['completed', 'cancelled'].includes(status);
                  return (
                    <tr key={order.id} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4 font-mono">{order.workOrderNumber}</td>
                      <td className="py-2 pr-4 font-mono">{order.productId}</td>
                      <td className="py-2 pr-4">
                        <Badge variant={workOrderStatusVariants[status] || 'default'}>
                          {order.status}
                        </Badge>
                      </td>
                      <td className="py-2 pr-4">{order.priority}</td>
                      <td className="py-2 pr-4">{order.createdAt.slice(0, 10)}</td>
                      <td className="py-2 pr-4 text-right font-mono">{order.quantityToBuild}</td>
                      <td className="py-2 pr-4 text-right font-mono">{order.quantityCompleted}</td>
                      <td className="py-2 text-right">
                        <div className="inline-flex flex-wrap justify-end gap-1.5">
                          {canStart && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewWorkOrderTransition(order.id, 'start')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Start
                            </button>
                          )}
                          {canComplete && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewWorkOrderTransition(order.id, 'complete')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Complete
                            </button>
                          )}
                          {canCancel && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewWorkOrderTransition(order.id, 'cancel')}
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
                {workOrders.length === 0 && (
                  <tr>
                    <td colSpan={8} className="py-6 text-center text-ds-muted-foreground">
                      No work orders match this filter.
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
            Inspections by status
          </h2>
          <div className="flex flex-wrap gap-2">
            {inspectionCounts.map((entry) => (
              <span
                key={entry.key}
                className="rounded-md border border-ds-border px-3 py-1.5 text-sm"
              >
                {entry.key}: <span className="font-mono font-semibold">{entry.count}</span>
              </span>
            ))}
            {inspectionCounts.length === 0 && (
              <p className="text-sm text-ds-muted-foreground">No inspections recorded.</p>
            )}
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Non-conformance reports ({data.ncrs.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">NCR</th>
                  <th className="py-2 pr-4 font-medium">SKU</th>
                  <th className="py-2 pr-4 font-medium">Source</th>
                  <th className="py-2 pr-4 font-medium">Severity</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 text-right font-medium">Qty affected</th>
                  <th className="py-2 text-right font-medium">Actions</th>
                </tr>
              </thead>
              <tbody>
                {data.ncrs.map((ncr) => {
                  const status = normalizeStatus(ncr.status);
                  const isOpen = !['closed', 'cancelled'].includes(status);
                  return (
                    <tr key={ncr.id} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4 font-mono">{ncr.ncrNumber}</td>
                      <td className="py-2 pr-4 font-mono">{ncr.sku}</td>
                      <td className="py-2 pr-4">{ncr.source}</td>
                      <td className="py-2 pr-4">
                        <Badge variant={severityVariants[ncr.severity] || 'default'}>
                          {ncr.severity}
                        </Badge>
                      </td>
                      <td className="py-2 pr-4">{ncr.status}</td>
                      <td className="py-2 pr-4 text-right font-mono">{ncr.quantityAffected}</td>
                      <td className="py-2 text-right">
                        {isOpen && (
                          <div className="inline-flex flex-wrap items-center justify-end gap-1.5">
                            <select
                              aria-label={`Disposition for ${ncr.ncrNumber}`}
                              value={dispositionByNcr[ncr.id] || 'rework'}
                              onChange={(event) =>
                                setDispositionByNcr((prev) => ({
                                  ...prev,
                                  [ncr.id]: event.target.value,
                                }))
                              }
                              className="rounded border border-ds-border bg-ds-background px-1.5 py-0.5 text-xs"
                            >
                              <option value="rework">rework</option>
                              <option value="scrap">scrap</option>
                              <option value="repair">repair</option>
                              <option value="use_as_is">use_as_is</option>
                              <option value="return_to_vendor">return_to_vendor</option>
                            </select>
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewNcrTransition(ncr.id, 'close')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Close
                            </button>
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewNcrTransition(ncr.id, 'cancel')}
                              className="rounded border border-ds-status-fail/40 px-2 py-0.5 text-xs text-ds-status-fail hover:bg-ds-muted"
                            >
                              Cancel
                            </button>
                          </div>
                        )}
                      </td>
                    </tr>
                  );
                })}
                {data.ncrs.length === 0 && (
                  <tr>
                    <td colSpan={7} className="py-6 text-center text-ds-muted-foreground">
                      No non-conformance reports.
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
