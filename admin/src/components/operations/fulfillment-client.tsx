'use client';

import { useMemo, useState } from 'react';
import { Card, CardContent, Badge } from '@stateset/design';
import { useEmbeddedData } from '@/hooks/use-embedded-data';
import {
  getFulfillmentPageData,
  previewOrCreateWave,
  transitionFulfillmentWave,
  transitionPickTask,
  type CreateWaveActionResult,
  type TransitionPickActionResult,
  type TransitionWaveActionResult,
} from '@/app/actions/operations';
import type { PickTask, Wave } from '@/lib/embedded';

type DsBadgeVariant =
  | 'default'
  | 'primary'
  | 'accent'
  | 'success'
  | 'warning'
  | 'danger'
  | 'outline';

const waveStatusVariants: Record<string, DsBadgeVariant> = {
  draft: 'outline',
  created: 'outline',
  released: 'primary',
  in_progress: 'accent',
  picking: 'accent',
  completed: 'success',
  cancelled: 'outline',
};

const pickStatusVariants: Record<string, DsBadgeVariant> = {
  pending: 'outline',
  assigned: 'primary',
  in_progress: 'accent',
  picked: 'success',
  completed: 'success',
  short: 'warning',
  cancelled: 'outline',
};

function normalizeStatus(status: string): string {
  return status.trim().toLowerCase().replace(/\s+/g, '_');
}

export default function FulfillmentClient() {
  const { data, isLoading, error, refetch } = useEmbeddedData(() => getFulfillmentPageData(), {
    refreshInterval: 60000,
  });
  const [waveStatusFilter, setWaveStatusFilter] = useState('all');
  const [pickStatusFilter, setPickStatusFilter] = useState('all');

  // Create wave state (preview-first)
  const [warehouseId, setWarehouseId] = useState('1');
  const [orderIdsText, setOrderIdsText] = useState('');
  const [priority, setPriority] = useState('1');
  const [waveNotes, setWaveNotes] = useState('');
  const [waveCreatePreview, setWaveCreatePreview] = useState<CreateWaveActionResult | null>(null);

  // Wave & pick transition previews
  const [waveTransitionPreview, setWaveTransitionPreview] =
    useState<TransitionWaveActionResult | null>(null);
  const [pickTransitionPreview, setPickTransitionPreview] =
    useState<TransitionPickActionResult | null>(null);
  const [assigneeByPick, setAssigneeByPick] = useState<Record<string, string>>({});

  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionMessage, setActionMessage] = useState<string | null>(null);

  const waveStatuses = useMemo(() => {
    const unique = new Set((data?.waves || []).map((wave) => wave.status));
    return ['all', ...Array.from(unique).sort()];
  }, [data]);

  const pickStatuses = useMemo(() => {
    const unique = new Set((data?.picks || []).map((pick) => pick.status));
    return ['all', ...Array.from(unique).sort()];
  }, [data]);

  const waveNumbers = useMemo(() => {
    const numbers = new Map<string, string>();
    for (const wave of data?.waves || []) {
      numbers.set(wave.id, wave.waveNumber);
    }
    return numbers;
  }, [data]);

  if (isLoading && !data) {
    return (
      <Card>
        <CardContent>
          <div className="animate-pulse space-y-4" data-testid="fulfillment-loading">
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
          <p className="text-sm text-ds-status-fail">Failed to load fulfillment data</p>
        </CardContent>
      </Card>
    );
  }

  const waves: Wave[] =
    waveStatusFilter === 'all'
      ? data.waves
      : data.waves.filter((wave) => wave.status === waveStatusFilter);

  const picks: PickTask[] =
    pickStatusFilter === 'all'
      ? data.picks
      : data.picks.filter((pick) => pick.status === pickStatusFilter);

  async function handlePreviewCreateWave(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const orderIds = orderIdsText
        .split(/[\s,]+/)
        .map((value) => value.trim())
        .filter(Boolean);
      const result = await previewOrCreateWave({
        warehouseId: Number.parseInt(warehouseId, 10),
        orderIds,
        priority: Number.parseInt(priority, 10),
        notes: waveNotes || undefined,
        apply: false,
      });
      setWaveCreatePreview(result);
    } catch (err) {
      setWaveCreatePreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview wave');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCreateWave() {
    if (!waveCreatePreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateWave({
        warehouseId: waveCreatePreview.warehouseId,
        orderIds: waveCreatePreview.orderIds,
        priority: waveCreatePreview.priority,
        notes: waveCreatePreview.notes,
        apply: true,
      });
      setWaveCreatePreview(null);
      setOrderIdsText('');
      setWaveNotes('');
      setActionMessage(`Created ${result.wave?.waveNumber ?? 'wave'} (${result.orderCount} orders).`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create wave');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewWaveTransition(
    waveId: string,
    action: 'release' | 'complete' | 'cancel',
  ) {
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await transitionFulfillmentWave({ waveId, action, apply: false });
      setWaveTransitionPreview(result);
      setPickTransitionPreview(null);
    } catch (err) {
      setWaveTransitionPreview(null);
      setActionError(err instanceof Error ? err.message : `Unable to preview wave ${action}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitWaveTransition() {
    if (!waveTransitionPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await transitionFulfillmentWave({
        waveId: waveTransitionPreview.waveId,
        action: waveTransitionPreview.action,
        apply: true,
      });
      setWaveTransitionPreview(null);
      setActionMessage(`Updated ${result.waveNumber} to ${result.targetStatus}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to update wave');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewPickTransition(
    pickId: string,
    action: 'assign' | 'start' | 'cancel',
  ) {
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const assignedTo =
        action === 'assign'
          ? (assigneeByPick[pickId] ?? data?.picks.find((p) => p.id === pickId)?.assignedTo ?? '')
          : undefined;
      const result = await transitionPickTask({ pickId, action, assignedTo, apply: false });
      setPickTransitionPreview(result);
      setWaveTransitionPreview(null);
    } catch (err) {
      setPickTransitionPreview(null);
      setActionError(err instanceof Error ? err.message : `Unable to preview pick ${action}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitPickTransition() {
    if (!pickTransitionPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await transitionPickTask({
        pickId: pickTransitionPreview.pickId,
        action: pickTransitionPreview.action,
        assignedTo: pickTransitionPreview.assignedTo,
        apply: true,
      });
      setPickTransitionPreview(null);
      setActionMessage(`Updated pick ${result.pickId} to ${result.targetStatus}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to update pick task');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold">Fulfillment</h1>
          <p className="text-sm text-ds-muted-foreground">
            Release waves and pick tasks · preview-first operator controls
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-4">
          <label className="flex items-center gap-2 text-sm">
            <span className="text-ds-muted-foreground">Wave status</span>
            <select
              aria-label="Filter waves by status"
              value={waveStatusFilter}
              onChange={(event) => setWaveStatusFilter(event.target.value)}
              className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
            >
              {waveStatuses.map((status) => (
                <option key={status} value={status}>
                  {status === 'all' ? 'All statuses' : status}
                </option>
              ))}
            </select>
          </label>
          <label className="flex items-center gap-2 text-sm">
            <span className="text-ds-muted-foreground">Pick status</span>
            <select
              aria-label="Filter pick tasks by status"
              value={pickStatusFilter}
              onChange={(event) => setPickStatusFilter(event.target.value)}
              className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
            >
              {pickStatuses.map((status) => (
                <option key={status} value={status}>
                  {status === 'all' ? 'All statuses' : status}
                </option>
              ))}
            </select>
          </label>
        </div>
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

      {waveTransitionPreview && (
        <Card className="border-ds-accent/40">
          <CardContent>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1 text-sm">
                <p className="font-semibold">
                  Preview: {waveTransitionPreview.action} {waveTransitionPreview.waveNumber}
                </p>
                <p className="text-ds-muted-foreground">
                  Status: <span className="font-mono">{waveTransitionPreview.currentStatus}</span> →{' '}
                  <span className="font-mono">{waveTransitionPreview.targetStatus}</span>
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleCommitWaveTransition}
                  className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                >
                  Confirm {waveTransitionPreview.action}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setWaveTransitionPreview(null)}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                >
                  Dismiss
                </button>
              </div>
            </div>
          </CardContent>
        </Card>
      )}

      {pickTransitionPreview && (
        <Card className="border-ds-accent/40">
          <CardContent>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1 text-sm">
                <p className="font-semibold">
                  Preview: {pickTransitionPreview.action} {pickTransitionPreview.pickId}
                </p>
                <p className="text-ds-muted-foreground">
                  SKU <span className="font-mono">{pickTransitionPreview.sku}</span> ·{' '}
                  <span className="font-mono">{pickTransitionPreview.currentStatus}</span> →{' '}
                  <span className="font-mono">{pickTransitionPreview.targetStatus}</span>
                  {pickTransitionPreview.assignedTo
                    ? ` · Assignee: ${pickTransitionPreview.assignedTo}`
                    : ''}
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleCommitPickTransition}
                  className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                >
                  Confirm {pickTransitionPreview.action}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setPickTransitionPreview(null)}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                >
                  Dismiss
                </button>
              </div>
            </div>
          </CardContent>
        </Card>
      )}

      <Card>
        <CardContent>
          <details>
            <summary className="cursor-pointer text-sm font-semibold">
              Create fulfillment wave · Preview &amp; commit
            </summary>
            <form onSubmit={handlePreviewCreateWave} className="mt-4 space-y-3 text-sm">
              <div className="grid gap-3 sm:grid-cols-3">
                <label className="space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Warehouse ID</span>
                  <input
                    aria-label="Wave warehouse ID"
                    type="number"
                    min={1}
                    step={1}
                    value={warehouseId}
                    onChange={(event) => setWarehouseId(event.target.value)}
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                  />
                </label>
                <label className="space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Priority</span>
                  <input
                    aria-label="Wave priority"
                    type="number"
                    min={0}
                    max={100}
                    step={1}
                    value={priority}
                    onChange={(event) => setPriority(event.target.value)}
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                  />
                </label>
                <label className="space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Notes (optional)</span>
                  <input
                    aria-label="Wave notes"
                    value={waveNotes}
                    onChange={(event) => setWaveNotes(event.target.value)}
                    placeholder="Morning batch"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                  />
                </label>
              </div>
              <label className="block space-y-1">
                <span className="text-xs text-ds-muted-foreground">Order IDs (comma or newline separated)</span>
                <input
                  aria-label="Wave order IDs"
                  value={orderIdsText}
                  onChange={(event) => setOrderIdsText(event.target.value)}
                  placeholder="ord_1001, ord_1002"
                  className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                />
              </label>
              <button
                type="submit"
                disabled={busy}
                className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
              >
                Preview wave
              </button>
            </form>
            {waveCreatePreview && (
              <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                <p className="font-semibold">
                  Wave Preview · Warehouse {waveCreatePreview.warehouseId} ·{' '}
                  {waveCreatePreview.orderCount} order(s)
                </p>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={handleCommitCreateWave}
                    className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                  >
                    Confirm create wave
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => setWaveCreatePreview(null)}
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
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Waves ({waves.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Wave</th>
                  <th className="py-2 pr-4 font-medium">Warehouse</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 text-right font-medium">Orders</th>
                  <th className="py-2 pr-4 font-medium">Created</th>
                  <th className="py-2 text-right font-medium">Actions</th>
                </tr>
              </thead>
              <tbody>
                {waves.map((wave) => {
                  const status = normalizeStatus(wave.status);
                  const canRelease = ['draft', 'created'].includes(status);
                  const canComplete = ['released', 'in_progress', 'picking'].includes(status);
                  const canCancel = !['completed', 'cancelled'].includes(status);
                  return (
                    <tr key={wave.id} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4 font-mono">{wave.waveNumber}</td>
                      <td className="py-2 pr-4">{wave.warehouseId}</td>
                      <td className="py-2 pr-4">
                        <Badge variant={waveStatusVariants[status] || 'default'}>
                          {wave.status}
                        </Badge>
                      </td>
                      <td className="py-2 pr-4 text-right font-mono">{wave.orderCount}</td>
                      <td className="py-2 pr-4">{wave.createdAt.slice(0, 10)}</td>
                      <td className="py-2 text-right">
                        <div className="inline-flex flex-wrap justify-end gap-1.5">
                          {canRelease && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewWaveTransition(wave.id, 'release')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Release
                            </button>
                          )}
                          {canComplete && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewWaveTransition(wave.id, 'complete')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Complete
                            </button>
                          )}
                          {canCancel && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewWaveTransition(wave.id, 'cancel')}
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
                {waves.length === 0 && (
                  <tr>
                    <td colSpan={6} className="py-6 text-center text-ds-muted-foreground">
                      No waves match this filter.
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
            Pick tasks ({picks.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Task</th>
                  <th className="py-2 pr-4 font-medium">Wave</th>
                  <th className="py-2 pr-4 font-medium">Order</th>
                  <th className="py-2 pr-4 font-medium">SKU</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Assignee</th>
                  <th className="py-2 pr-4 text-right font-medium">Requested</th>
                  <th className="py-2 pr-4 text-right font-medium">Picked</th>
                  <th className="py-2 text-right font-medium">Actions</th>
                </tr>
              </thead>
              <tbody>
                {picks.map((pick) => {
                  const status = normalizeStatus(pick.status);
                  const canAssign = ['pending', 'assigned'].includes(status);
                  const canStart = ['pending', 'assigned'].includes(status);
                  const canCancel = !['completed', 'picked', 'short', 'cancelled'].includes(status);
                  return (
                    <tr key={pick.id} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4 font-mono">{pick.id}</td>
                      <td className="py-2 pr-4">
                        {pick.waveId ? waveNumbers.get(pick.waveId) || pick.waveId : '—'}
                      </td>
                      <td className="py-2 pr-4 font-mono">{pick.orderId}</td>
                      <td className="py-2 pr-4 font-mono">{pick.sku}</td>
                      <td className="py-2 pr-4">
                        <Badge variant={pickStatusVariants[status] || 'default'}>
                          {pick.status}
                        </Badge>
                      </td>
                      <td className="py-2 pr-4">{pick.assignedTo || '—'}</td>
                      <td className="py-2 pr-4 text-right font-mono">{pick.quantityRequested}</td>
                      <td className="py-2 pr-4 text-right font-mono">{pick.quantityPicked}</td>
                      <td className="py-2 text-right">
                        <div className="inline-flex flex-wrap items-center justify-end gap-1.5">
                          {canAssign && (
                            <>
                              <input
                                aria-label={`Assignee for ${pick.id}`}
                                value={assigneeByPick[pick.id] ?? pick.assignedTo ?? ''}
                                onChange={(event) =>
                                  setAssigneeByPick((prev) => ({
                                    ...prev,
                                    [pick.id]: event.target.value,
                                  }))
                                }
                                placeholder="picker_id"
                                className="w-24 rounded border border-ds-border bg-ds-background px-1.5 py-0.5 text-xs"
                              />
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() => handlePreviewPickTransition(pick.id, 'assign')}
                                className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                              >
                                Assign
                              </button>
                            </>
                          )}
                          {canStart && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewPickTransition(pick.id, 'start')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Start
                            </button>
                          )}
                          {canCancel && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewPickTransition(pick.id, 'cancel')}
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
                {picks.length === 0 && (
                  <tr>
                    <td colSpan={9} className="py-6 text-center text-ds-muted-foreground">
                      No pick tasks match this filter.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </CardContent>
      </Card>

      <p className="text-xs text-ds-muted-foreground">
        Pack tasks, cartons, and ship tasks are not yet exposed by the engine binding
        (`commerce.fulfillment` provides waves and pick tasks only).
      </p>
    </div>
  );
}
