'use client';

import { Fragment, useMemo, useState } from 'react';
import { Card, CardContent, Badge } from '@stateset/design';
import { useEmbeddedData } from '@/hooks/use-embedded-data';
import {
  generateFixedAssetSchedule,
  getAssetDepreciationSchedule,
  getFixedAssets,
  postFixedAssetDepreciation,
  transitionFixedAsset,
  type FixedAssetDepreciationActionResult,
  type FixedAssetTransitionActionResult,
} from '@/app/actions/finance';
import { formatMoney } from '@/lib/finance/format';
import type { DepreciationSchedule, FixedAsset } from '@/lib/embedded';
import AssetCreatePanel from './asset-create-panel';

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
  in_service: 'success',
  fully_depreciated: 'accent',
  disposed: 'warning',
  written_off: 'danger',
};

type ScheduleState =
  | { status: 'loading' }
  | { status: 'error' }
  | { status: 'loaded'; schedule: DepreciationSchedule | null };

function todayIso(): string {
  return new Date().toISOString().slice(0, 10);
}

export default function AssetsClient() {
  const { data, isLoading, error, refetch } = useEmbeddedData(() => getFixedAssets(), {
    refreshInterval: 60000,
  });
  const [statusFilter, setStatusFilter] = useState('all');
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [schedules, setSchedules] = useState<Record<string, ScheduleState>>({});
  const [actionDate, setActionDate] = useState(todayIso);
  const [disposalProceeds, setDisposalProceeds] = useState('0.00');
  const [actionNotes, setActionNotes] = useState('');
  const [periodsToPost, setPeriodsToPost] = useState('1');
  const [generatePreviewAssetId, setGeneratePreviewAssetId] = useState<string | null>(null);
  const [depreciationPreview, setDepreciationPreview] =
    useState<FixedAssetDepreciationActionResult | null>(null);
  const [transitionPreview, setTransitionPreview] =
    useState<FixedAssetTransitionActionResult | null>(null);
  const [actionBusy, setActionBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionNotice, setActionNotice] = useState<string | null>(null);

  const statuses = useMemo(() => {
    const unique = new Set((data || []).map((asset) => asset.status));
    return ['all', ...Array.from(unique).sort()];
  }, [data]);

  const clearRowPreviews = () => {
    setGeneratePreviewAssetId(null);
    setDepreciationPreview(null);
    setTransitionPreview(null);
    setActionError(null);
  };

  const refreshAssets = async () => {
    if (typeof refetch === 'function') {
      await refetch();
    }
  };

  const toggleExpanded = (assetId: string) => {
    const next = expandedId === assetId ? null : assetId;
    setExpandedId(next);
    clearRowPreviews();
    setActionNotice(null);
    if (next && !schedules[next]) {
      setSchedules((current) => ({ ...current, [next]: { status: 'loading' } }));
      getAssetDepreciationSchedule(next)
        .then((schedule) => {
          setSchedules((current) => ({ ...current, [next]: { status: 'loaded', schedule } }));
        })
        .catch(() => {
          setSchedules((current) => ({ ...current, [next]: { status: 'error' } }));
        });
    }
  };

  async function handlePreviewTransition(
    asset: FixedAsset,
    action: 'place_in_service' | 'dispose' | 'write_off',
  ) {
    setActionBusy(true);
    setActionError(null);
    setActionNotice(null);
    setDepreciationPreview(null);
    setGeneratePreviewAssetId(null);
    try {
      const preview = await transitionFixedAsset({
        assetId: asset.id,
        action,
        date: actionDate,
        proceeds: action === 'dispose' ? disposalProceeds.trim() : undefined,
        notes: actionNotes.trim() || undefined,
        apply: false,
      });
      setTransitionPreview(preview);
    } catch (err) {
      setTransitionPreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview asset transition');
    } finally {
      setActionBusy(false);
    }
  }

  async function handleCommitTransition() {
    if (!transitionPreview) return;
    setActionBusy(true);
    setActionError(null);
    try {
      const committed = await transitionFixedAsset({
        assetId: transitionPreview.assetId,
        action: transitionPreview.action,
        date: transitionPreview.date,
        proceeds: transitionPreview.action === 'dispose' ? transitionPreview.proceeds : undefined,
        notes: transitionPreview.notes,
        apply: true,
      });
      setTransitionPreview(null);
      setActionNotes('');
      const label =
        committed.action === 'place_in_service'
          ? `Placed ${committed.assetNumber} in service on ${committed.date}.`
          : committed.action === 'dispose'
            ? `Disposed ${committed.assetNumber} for ${formatMoney(committed.proceeds ?? '0', committed.currency)} (gain/loss ${formatMoney(committed.estimatedGainLoss ?? '0', committed.currency)}).`
            : `Wrote off ${committed.assetNumber} (loss ${formatMoney(committed.estimatedGainLoss ?? '0', committed.currency)}).`;
      setActionNotice(label);
      await refreshAssets();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to commit asset transition');
    } finally {
      setActionBusy(false);
    }
  }

  async function handlePreviewGenerateSchedule(assetId: string) {
    setActionBusy(true);
    setActionError(null);
    setActionNotice(null);
    setTransitionPreview(null);
    setDepreciationPreview(null);
    try {
      await generateFixedAssetSchedule(assetId, { apply: false });
      setGeneratePreviewAssetId(assetId);
    } catch (err) {
      setActionError(
        err instanceof Error ? err.message : 'Unable to preview depreciation schedule generation',
      );
    } finally {
      setActionBusy(false);
    }
  }

  async function handleCommitGenerateSchedule(assetId: string) {
    setActionBusy(true);
    setActionError(null);
    try {
      const result = await generateFixedAssetSchedule(assetId, { apply: true });
      setGeneratePreviewAssetId(null);
      setSchedules((current) => ({
        ...current,
        [assetId]: { status: 'loaded', schedule: result.schedule ?? null },
      }));
      setActionNotice('Generated depreciation schedule.');
      await refreshAssets();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to generate schedule');
    } finally {
      setActionBusy(false);
    }
  }

  async function handlePreviewPostDepreciation(assetId: string) {
    const periods = Number.parseInt(periodsToPost, 10);
    if (!Number.isInteger(periods) || periods < 1) {
      setActionError('Periods to post must be a whole number >= 1');
      return;
    }
    setActionBusy(true);
    setActionError(null);
    setActionNotice(null);
    setTransitionPreview(null);
    setGeneratePreviewAssetId(null);
    try {
      const preview = await postFixedAssetDepreciation(assetId, periods, { apply: false });
      setDepreciationPreview(preview);
    } catch (err) {
      setDepreciationPreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview depreciation posting');
    } finally {
      setActionBusy(false);
    }
  }

  async function handleCommitPostDepreciation(asset: FixedAsset) {
    if (!depreciationPreview) return;
    setActionBusy(true);
    setActionError(null);
    try {
      const result = await postFixedAssetDepreciation(
        asset.id,
        depreciationPreview.requestedPeriods,
        { apply: true },
      );
      setDepreciationPreview(null);
      setSchedules((current) => ({
        ...current,
        [asset.id]: { status: 'loaded', schedule: result.schedule },
      }));
      setActionNotice(
        `Posted ${result.eligibleCount} depreciation period(s) totaling ${formatMoney(result.eligibleAmount, asset.currency)} for ${asset.assetNumber}.`,
      );
      await refreshAssets();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to post depreciation');
    } finally {
      setActionBusy(false);
    }
  }

  if (isLoading && !data) {
    return (
      <Card>
        <CardContent>
          <div className="animate-pulse space-y-4" data-testid="assets-loading">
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
          <p className="text-sm text-ds-status-fail">Failed to load fixed assets</p>
        </CardContent>
      </Card>
    );
  }

  const assets =
    statusFilter === 'all' ? data : data.filter((asset) => asset.status === statusFilter);

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold">Fixed assets</h1>
          <p className="text-sm text-ds-muted-foreground">
            Asset register with book values, depreciation schedules, and governed lifecycle controls
          </p>
        </div>
        <label className="flex items-center gap-2 text-sm">
          <span className="text-ds-muted-foreground">Status</span>
          <select
            aria-label="Filter assets by status"
            value={statusFilter}
            onChange={(event) => setStatusFilter(event.target.value)}
            className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm capitalize"
          >
            {statuses.map((status) => (
              <option key={status} value={status}>
                {status === 'all' ? 'All statuses' : status.replaceAll('_', ' ')}
              </option>
            ))}
          </select>
        </label>
      </div>

      <AssetCreatePanel defaultDate={todayIso()} onCommitted={refreshAssets} />

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Assets ({assets.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Asset</th>
                  <th className="py-2 pr-4 font-medium">Name</th>
                  <th className="py-2 pr-4 font-medium">Category</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Acquired</th>
                  <th className="py-2 pr-4 text-right font-medium">Cost</th>
                  <th className="py-2 pr-4 text-right font-medium">Accum. depr.</th>
                  <th className="py-2 text-right font-medium">Book value</th>
                </tr>
              </thead>
              <tbody>
                {assets.map((asset) => {
                  const expanded = expandedId === asset.id;
                  const scheduleState = schedules[asset.id];
                  const isClosed = asset.status === 'disposed' || asset.status === 'written_off';
                  const activeTransitionPreview =
                    transitionPreview && transitionPreview.assetId === asset.id
                      ? transitionPreview
                      : null;
                  const activeDepreciationPreview =
                    depreciationPreview && depreciationPreview.assetId === asset.id
                      ? depreciationPreview
                      : null;
                  const scheduledCount =
                    scheduleState?.status === 'loaded' && scheduleState.schedule
                      ? scheduleState.schedule.entries.filter(
                          (entry) => entry.status === 'scheduled',
                        ).length
                      : 0;

                  return (
                    <Fragment key={asset.id}>
                      <tr
                        className="cursor-pointer border-b border-ds-border/50 hover:bg-ds-muted/40"
                        aria-expanded={expanded}
                        onClick={() => toggleExpanded(asset.id)}
                      >
                        <td className="py-2 pr-4 font-mono">{asset.assetNumber}</td>
                        <td className="py-2 pr-4">{asset.name}</td>
                        <td className="py-2 pr-4 capitalize">
                          {asset.category.replaceAll('_', ' ')}
                        </td>
                        <td className="py-2 pr-4">
                          <Badge variant={statusBadgeVariants[asset.status] || 'default'}>
                            {asset.status.replaceAll('_', ' ')}
                          </Badge>
                        </td>
                        <td className="py-2 pr-4">{asset.acquisitionDate}</td>
                        <td className="py-2 pr-4 text-right font-mono">
                          {formatMoney(asset.acquisitionCost, asset.currency)}
                        </td>
                        <td className="py-2 pr-4 text-right font-mono">
                          {formatMoney(asset.accumulatedDepreciation, asset.currency)}
                        </td>
                        <td className="py-2 text-right font-mono font-semibold">
                          {formatMoney(asset.bookValue, asset.currency)}
                        </td>
                      </tr>
                      {expanded && (
                        <tr className="border-b border-ds-border/50 bg-ds-muted/20">
                          <td colSpan={8} className="space-y-4 px-4 py-3">
                            {actionError && (
                              <p role="alert" className="text-sm text-ds-status-fail">
                                {actionError}
                              </p>
                            )}
                            {actionNotice && (
                              <p role="status" className="text-sm text-ds-status-pass">
                                {actionNotice}
                              </p>
                            )}

                            {!isClosed && (
                              <div className="space-y-3 rounded-md border border-ds-border bg-ds-background p-3 text-xs">
                                <p className="font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
                                  Lifecycle controls · Preview-first
                                </p>
                                <div className="flex flex-wrap items-end gap-3">
                                  <label className="block">
                                    Effective date
                                    <input
                                      type="date"
                                      aria-label="Asset lifecycle date"
                                      value={actionDate}
                                      onChange={(event) => {
                                        setActionDate(event.target.value);
                                        setTransitionPreview(null);
                                      }}
                                      className="mt-1 block rounded border border-ds-border bg-ds-background px-2 py-1 text-xs"
                                    />
                                  </label>

                                  {asset.status === 'draft' && (
                                    <button
                                      type="button"
                                      disabled={actionBusy}
                                      onClick={() =>
                                        void handlePreviewTransition(asset, 'place_in_service')
                                      }
                                      className="rounded border border-ds-border bg-ds-background px-3 py-1.5 text-xs font-medium hover:bg-ds-muted/50 disabled:opacity-50"
                                    >
                                      Preview place in service
                                    </button>
                                  )}

                                  <label className="block">
                                    Disposal proceeds
                                    <input
                                      type="text"
                                      inputMode="decimal"
                                      aria-label="Disposal proceeds"
                                      value={disposalProceeds}
                                      onChange={(event) => {
                                        setDisposalProceeds(event.target.value);
                                        setTransitionPreview(null);
                                      }}
                                      className="mt-1 block w-28 rounded border border-ds-border bg-ds-background px-2 py-1 font-mono text-xs"
                                    />
                                  </label>

                                  <label className="block">
                                    Notes
                                    <input
                                      type="text"
                                      aria-label="Lifecycle notes"
                                      placeholder="Optional memo"
                                      value={actionNotes}
                                      onChange={(event) => {
                                        setActionNotes(event.target.value);
                                        setTransitionPreview(null);
                                      }}
                                      className="mt-1 block w-44 rounded border border-ds-border bg-ds-background px-2 py-1 text-xs"
                                    />
                                  </label>

                                  <button
                                    type="button"
                                    disabled={actionBusy}
                                    onClick={() => void handlePreviewTransition(asset, 'dispose')}
                                    className="rounded border border-ds-border bg-ds-background px-3 py-1.5 text-xs font-medium hover:bg-ds-muted/50 disabled:opacity-50"
                                  >
                                    Preview disposal
                                  </button>

                                  <button
                                    type="button"
                                    disabled={actionBusy}
                                    onClick={() => void handlePreviewTransition(asset, 'write_off')}
                                    className="rounded border border-ds-border bg-ds-background px-3 py-1.5 text-xs font-medium text-ds-status-fail hover:bg-ds-muted/50 disabled:opacity-50"
                                  >
                                    Preview write-off
                                  </button>
                                </div>

                                {activeTransitionPreview && (
                                  <div
                                    role="status"
                                    className="flex flex-wrap items-center justify-between gap-3 rounded border border-ds-border bg-ds-muted/30 p-2.5"
                                  >
                                    <span>
                                      Preview ({activeTransitionPreview.action.replaceAll('_', ' ')}
                                      ): {activeTransitionPreview.assetNumber} on{' '}
                                      {activeTransitionPreview.date} · book value{' '}
                                      <span className="font-mono">
                                        {formatMoney(
                                          activeTransitionPreview.bookValue,
                                          activeTransitionPreview.currency,
                                        )}
                                      </span>
                                      {activeTransitionPreview.estimatedGainLoss !== undefined && (
                                        <>
                                          {' '}
                                          · est. gain/loss{' '}
                                          <span className="font-mono font-semibold">
                                            {formatMoney(
                                              activeTransitionPreview.estimatedGainLoss,
                                              activeTransitionPreview.currency,
                                            )}
                                          </span>
                                        </>
                                      )}{' '}
                                      (no changes written yet).
                                    </span>
                                    <button
                                      type="button"
                                      disabled={actionBusy}
                                      onClick={() => void handleCommitTransition()}
                                      className="rounded bg-ds-primary px-3 py-1 text-xs font-medium text-ds-primary-foreground disabled:opacity-50"
                                    >
                                      {activeTransitionPreview.action === 'place_in_service'
                                        ? 'Confirm place in service'
                                        : activeTransitionPreview.action === 'dispose'
                                          ? 'Confirm disposal'
                                          : 'Confirm write-off'}
                                    </button>
                                  </div>
                                )}
                              </div>
                            )}

                            {(!scheduleState || scheduleState.status === 'loading') && (
                              <p className="text-sm text-ds-muted-foreground">
                                Loading depreciation schedule…
                              </p>
                            )}
                            {scheduleState?.status === 'error' && (
                              <p className="text-sm text-ds-status-fail">
                                Failed to load depreciation schedule
                              </p>
                            )}
                            {scheduleState?.status === 'loaded' && !scheduleState.schedule && (
                              <div className="space-y-2">
                                <p className="text-sm text-ds-muted-foreground">
                                  No depreciation schedule generated for this asset.
                                </p>
                                {!isClosed && (
                                  <div className="flex flex-wrap items-center gap-2">
                                    {generatePreviewAssetId !== asset.id ? (
                                      <button
                                        type="button"
                                        disabled={actionBusy}
                                        onClick={() => void handlePreviewGenerateSchedule(asset.id)}
                                        className="rounded border border-ds-border bg-ds-background px-3 py-1.5 text-xs font-medium hover:bg-ds-muted/50 disabled:opacity-50"
                                      >
                                        Preview generate schedule
                                      </button>
                                    ) : (
                                      <button
                                        type="button"
                                        disabled={actionBusy}
                                        onClick={() => void handleCommitGenerateSchedule(asset.id)}
                                        className="rounded bg-ds-primary px-3 py-1.5 text-xs font-medium text-ds-primary-foreground disabled:opacity-50"
                                      >
                                        Confirm generate schedule
                                      </button>
                                    )}
                                  </div>
                                )}
                              </div>
                            )}
                            {scheduleState?.status === 'loaded' && scheduleState.schedule && (
                              <div className="space-y-3">
                                <div className="flex flex-wrap items-end justify-between gap-3">
                                  <p className="text-xs uppercase tracking-ds-kicker text-ds-muted-foreground">
                                    Depreciation schedule (
                                    {scheduleState.schedule.method.replaceAll('_', ' ')}) — total{' '}
                                    {formatMoney(
                                      scheduleState.schedule.totalDepreciation,
                                      asset.currency,
                                    )}
                                  </p>
                                  {asset.status === 'in_service' && scheduledCount > 0 && (
                                    <div className="flex flex-wrap items-end gap-2 text-xs">
                                      <label className="block">
                                        Periods
                                        <input
                                          type="number"
                                          min={1}
                                          max={120}
                                          aria-label="Depreciation periods to post"
                                          value={periodsToPost}
                                          onChange={(event) => {
                                            setPeriodsToPost(event.target.value);
                                            setDepreciationPreview(null);
                                          }}
                                          className="mt-1 block w-20 rounded border border-ds-border bg-ds-background px-2 py-1 font-mono text-xs"
                                        />
                                      </label>
                                      <button
                                        type="button"
                                        disabled={actionBusy}
                                        onClick={() => void handlePreviewPostDepreciation(asset.id)}
                                        className="rounded border border-ds-border bg-ds-background px-3 py-1.5 text-xs font-medium hover:bg-ds-muted/50 disabled:opacity-50"
                                      >
                                        Preview post depreciation
                                      </button>
                                      {activeDepreciationPreview && (
                                        <button
                                          type="button"
                                          disabled={
                                            actionBusy ||
                                            activeDepreciationPreview.eligibleCount === 0
                                          }
                                          onClick={() => void handleCommitPostDepreciation(asset)}
                                          className="rounded bg-ds-primary px-3 py-1.5 text-xs font-medium text-ds-primary-foreground disabled:opacity-50"
                                        >
                                          Confirm &amp; post depreciation
                                        </button>
                                      )}
                                    </div>
                                  )}
                                </div>

                                {activeDepreciationPreview && (
                                  <p role="status" className="text-xs text-ds-muted-foreground">
                                    Preview: {activeDepreciationPreview.eligibleCount} scheduled
                                    period(s) totaling{' '}
                                    <span className="font-mono font-medium">
                                      {formatMoney(
                                        activeDepreciationPreview.eligibleAmount,
                                        asset.currency,
                                      )}
                                    </span>{' '}
                                    ready to post (no changes written yet).
                                  </p>
                                )}

                                <table className="min-w-[32rem] text-xs">
                                  <thead>
                                    <tr className="text-left text-ds-muted-foreground">
                                      <th className="py-1 pr-4 font-medium">Period</th>
                                      <th className="py-1 pr-4 text-right font-medium">Amount</th>
                                      <th className="py-1 pr-4 text-right font-medium">
                                        Accumulated
                                      </th>
                                      <th className="py-1 pr-4 text-right font-medium">
                                        Book value
                                      </th>
                                      <th className="py-1 font-medium">Status</th>
                                    </tr>
                                  </thead>
                                  <tbody>
                                    {scheduleState.schedule.entries.map((entry) => (
                                      <tr key={entry.period}>
                                        <td className="py-1 pr-4 font-mono">{entry.period}</td>
                                        <td className="py-1 pr-4 text-right font-mono">
                                          {formatMoney(entry.amount, asset.currency)}
                                        </td>
                                        <td className="py-1 pr-4 text-right font-mono">
                                          {formatMoney(entry.accumulated, asset.currency)}
                                        </td>
                                        <td className="py-1 pr-4 text-right font-mono">
                                          {formatMoney(entry.bookValue, asset.currency)}
                                        </td>
                                        <td className="py-1 capitalize">{entry.status}</td>
                                      </tr>
                                    ))}
                                  </tbody>
                                </table>
                              </div>
                            )}
                          </td>
                        </tr>
                      )}
                    </Fragment>
                  );
                })}
                {assets.length === 0 && (
                  <tr>
                    <td colSpan={8} className="py-6 text-center text-ds-muted-foreground">
                      No assets match this filter.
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
