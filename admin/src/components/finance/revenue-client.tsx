'use client';

import { Fragment, useMemo, useState } from 'react';
import { Card, CardContent, Badge } from '@stateset/design';
import { useEmbeddedData } from '@/hooks/use-embedded-data';
import {
  generateRevenueSchedule,
  getRevenueContracts,
  getRevenueSchedule,
  recognizeRevenuePeriod,
  type RevenueRecognitionActionResult,
} from '@/app/actions/finance';
import { formatMoney } from '@/lib/finance/format';
import type { RevenueSchedule } from '@/lib/embedded';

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
  active: 'primary',
  completed: 'success',
  cancelled: 'danger',
};

function todayIso(): string {
  return new Date().toISOString().slice(0, 10);
}

export default function RevenueClient() {
  const { data, isLoading, error, refetch } = useEmbeddedData(() => getRevenueContracts(), {
    refreshInterval: 60000,
  });
  const [statusFilter, setStatusFilter] = useState('all');
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [selectedObligation, setSelectedObligation] = useState<{
    id: string;
    description: string;
    currency: string;
  } | null>(null);
  const [schedule, setSchedule] = useState<RevenueSchedule | null>(null);
  const [scheduleLoading, setScheduleLoading] = useState(false);
  const [throughDate, setThroughDate] = useState(todayIso);
  const [generatePreviewed, setGeneratePreviewed] = useState(false);
  const [recognitionPreview, setRecognitionPreview] =
    useState<RevenueRecognitionActionResult | null>(null);
  const [actionBusy, setActionBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionNotice, setActionNotice] = useState<string | null>(null);

  async function inspectObligation(id: string, description: string, currency: string) {
    setSelectedObligation({ id, description, currency });
    setSchedule(null);
    setGeneratePreviewed(false);
    setRecognitionPreview(null);
    setActionError(null);
    setActionNotice(null);
    setScheduleLoading(true);
    try {
      setSchedule(await getRevenueSchedule(id));
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to load revenue schedule');
    } finally {
      setScheduleLoading(false);
    }
  }

  const statuses = useMemo(() => {
    const unique = new Set((data || []).map((contract) => contract.status));
    return ['all', ...Array.from(unique).sort()];
  }, [data]);

  if (isLoading && !data) {
    return (
      <Card>
        <CardContent>
          <div className="animate-pulse space-y-4" data-testid="revenue-loading">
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
          <p className="text-sm text-ds-status-fail">Failed to load revenue contracts</p>
        </CardContent>
      </Card>
    );
  }

  const contracts =
    statusFilter === 'all' ? data : data.filter((contract) => contract.status === statusFilter);

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold">Revenue recognition</h1>
          <p className="text-sm text-ds-muted-foreground">
            ASC 606 contracts with recognized and deferred balances
          </p>
        </div>
        <label className="flex items-center gap-2 text-sm">
          <span className="text-ds-muted-foreground">Status</span>
          <select
            aria-label="Filter contracts by status"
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

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Contracts ({contracts.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Contract</th>
                  <th className="py-2 pr-4 font-medium">Customer</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Effective</th>
                  <th className="py-2 pr-4 text-right font-medium">Price</th>
                  <th className="py-2 pr-4 text-right font-medium">Recognized</th>
                  <th className="py-2 text-right font-medium">Deferred</th>
                </tr>
              </thead>
              <tbody>
                {contracts.map((contract) => {
                  const expanded = expandedId === contract.id;
                  return (
                    <Fragment key={contract.id}>
                      <tr
                        className="cursor-pointer border-b border-ds-border/50 hover:bg-ds-muted/40"
                        aria-expanded={expanded}
                        onClick={() => setExpandedId(expanded ? null : contract.id)}
                      >
                        <td className="py-2 pr-4 font-mono">{contract.contractNumber}</td>
                        <td className="py-2 pr-4 font-mono">{contract.customerId}</td>
                        <td className="py-2 pr-4">
                          <Badge variant={statusBadgeVariants[contract.status] || 'default'}>
                            {contract.status}
                          </Badge>
                        </td>
                        <td className="py-2 pr-4">{contract.effectiveDate}</td>
                        <td className="py-2 pr-4 text-right font-mono">
                          {formatMoney(contract.transactionPrice, contract.currency)}
                        </td>
                        <td className="py-2 pr-4 text-right font-mono">
                          {formatMoney(contract.totalRecognized, contract.currency)}
                        </td>
                        <td className="py-2 text-right font-mono font-semibold">
                          {formatMoney(contract.deferredBalance, contract.currency)}
                        </td>
                      </tr>
                      {expanded && (
                        <tr className="border-b border-ds-border/50 bg-ds-muted/20">
                          <td colSpan={7} className="px-4 py-3">
                            <p className="mb-2 text-xs uppercase tracking-ds-kicker text-ds-muted-foreground">
                              Performance obligations ({contract.obligations.length})
                            </p>
                            <table className="min-w-[32rem] text-xs">
                              <thead>
                                <tr className="text-left text-ds-muted-foreground">
                                  <th className="py-1 pr-4 font-medium">Description</th>
                                  <th className="py-1 pr-4 font-medium">Method</th>
                                  <th className="py-1 pr-4 text-right font-medium">Allocated</th>
                                  <th className="py-1 pr-4 text-right font-medium">Recognized</th>
                                  <th className="py-1 pr-4 text-right font-medium">Deferred</th>
                                  <th className="py-1 text-right font-medium">Schedule</th>
                                </tr>
                              </thead>
                              <tbody>
                                {contract.obligations.map((obligation) => (
                                  <tr key={obligation.id}>
                                    <td className="py-1 pr-4">{obligation.description}</td>
                                    <td className="py-1 pr-4 capitalize">
                                      {obligation.recognitionMethod.replaceAll('_', ' ')}
                                    </td>
                                    <td className="py-1 pr-4 text-right font-mono">
                                      {formatMoney(obligation.allocatedAmount, contract.currency)}
                                    </td>
                                    <td className="py-1 pr-4 text-right font-mono">
                                      {formatMoney(obligation.recognizedAmount, contract.currency)}
                                    </td>
                                    <td className="py-1 pr-4 text-right font-mono">
                                      {formatMoney(obligation.deferredAmount, contract.currency)}
                                    </td>
                                    <td className="py-1 text-right">
                                      <button
                                        type="button"
                                        onClick={(event) => {
                                          event.stopPropagation();
                                          void inspectObligation(
                                            obligation.id,
                                            obligation.description,
                                            contract.currency,
                                          );
                                        }}
                                        className="rounded border border-ds-border bg-ds-background px-2 py-0.5 text-xs font-medium hover:bg-ds-muted/50"
                                      >
                                        Inspect schedule
                                      </button>
                                    </td>
                                  </tr>
                                ))}
                              </tbody>
                            </table>
                          </td>
                        </tr>
                      )}
                    </Fragment>
                  );
                })}
                {contracts.length === 0 && (
                  <tr>
                    <td colSpan={7} className="py-6 text-center text-ds-muted-foreground">
                      No contracts match this filter.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </CardContent>
      </Card>

      {selectedObligation && (
        <Card>
          <CardContent className="space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h2 className="text-base font-semibold">
                  ASC 606 Schedule · {selectedObligation.description}
                </h2>
                <p className="text-xs font-mono text-ds-muted-foreground">
                  Obligation {selectedObligation.id}
                </p>
              </div>
              <button
                type="button"
                onClick={() => {
                  setSelectedObligation(null);
                  setSchedule(null);
                  setRecognitionPreview(null);
                  setGeneratePreviewed(false);
                }}
                className="rounded border border-ds-border px-2.5 py-1 text-xs text-ds-muted-foreground"
              >
                Close
              </button>
            </div>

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

            {scheduleLoading ? (
              <p className="text-sm text-ds-muted-foreground">Loading recognition schedule…</p>
            ) : !schedule ? (
              <div className="space-y-3 rounded-md border border-ds-border bg-ds-muted/20 p-3 text-sm">
                <p>No persisted recognition schedule exists for this obligation yet.</p>
                <div className="flex flex-wrap items-center gap-2">
                  {!generatePreviewed ? (
                    <button
                      type="button"
                      disabled={actionBusy}
                      onClick={async () => {
                        setActionBusy(true);
                        setActionError(null);
                        try {
                          await generateRevenueSchedule(selectedObligation.id, { apply: false });
                          setGeneratePreviewed(true);
                        } catch (err) {
                          setActionError(
                            err instanceof Error ? err.message : 'Unable to preview generation',
                          );
                        } finally {
                          setActionBusy(false);
                        }
                      }}
                      className="rounded border border-ds-border bg-ds-background px-3 py-1.5 text-xs font-medium hover:bg-ds-muted/50"
                    >
                      Preview generate schedule
                    </button>
                  ) : (
                    <button
                      type="button"
                      disabled={actionBusy}
                      onClick={async () => {
                        setActionBusy(true);
                        setActionError(null);
                        try {
                          const res = await generateRevenueSchedule(selectedObligation.id, {
                            apply: true,
                          });
                          setSchedule(res.schedule ?? null);
                          setGeneratePreviewed(false);
                          setActionNotice('Generated ASC 606 recognition schedule.');
                          if (typeof refetch === 'function') {
                            await refetch();
                          }
                        } catch (err) {
                          setActionError(
                            err instanceof Error ? err.message : 'Unable to generate schedule',
                          );
                        } finally {
                          setActionBusy(false);
                        }
                      }}
                      className="rounded bg-ds-primary px-3 py-1.5 text-xs font-medium text-ds-primary-foreground"
                    >
                      Confirm generate schedule
                    </button>
                  )}
                </div>
              </div>
            ) : (
              <div className="space-y-4">
                <div className="flex flex-wrap items-center gap-6 text-sm">
                  <span>
                    <span className="text-ds-muted-foreground">Total </span>
                    <span className="font-mono">
                      {formatMoney(schedule.totalAmount, selectedObligation.currency)}
                    </span>
                  </span>
                  <span>
                    <span className="text-ds-muted-foreground">Recognized </span>
                    <span className="font-mono">
                      {formatMoney(schedule.recognizedTotal, selectedObligation.currency)}
                    </span>
                  </span>
                  <span>
                    <span className="text-ds-muted-foreground">Deferred </span>
                    <span className="font-mono font-semibold">
                      {formatMoney(schedule.deferredTotal, selectedObligation.currency)}
                    </span>
                  </span>
                </div>

                <div className="flex flex-wrap items-end gap-3 rounded-md border border-ds-border bg-ds-muted/20 p-3 text-sm">
                  <label className="block text-xs">
                    Recognize deferred periods through
                    <input
                      type="date"
                      aria-label="Recognize through date"
                      value={throughDate}
                      onChange={(event) => {
                        setThroughDate(event.target.value);
                        setRecognitionPreview(null);
                      }}
                      className="mt-1 block rounded border border-ds-border bg-ds-background px-2 py-1 text-sm"
                    />
                  </label>
                  <button
                    type="button"
                    disabled={actionBusy}
                    onClick={async () => {
                      setActionBusy(true);
                      setActionError(null);
                      setActionNotice(null);
                      try {
                        const previewRes = await recognizeRevenuePeriod(
                          selectedObligation.id,
                          throughDate,
                          { apply: false },
                        );
                        setRecognitionPreview(previewRes);
                      } catch (err) {
                        setActionError(
                          err instanceof Error ? err.message : 'Unable to preview recognition',
                        );
                      } finally {
                        setActionBusy(false);
                      }
                    }}
                    className="rounded border border-ds-border bg-ds-background px-3 py-1.5 text-xs font-medium hover:bg-ds-muted/50"
                  >
                    Preview recognition
                  </button>
                  {recognitionPreview && (
                    <button
                      type="button"
                      disabled={actionBusy || recognitionPreview.eligibleCount === 0}
                      onClick={async () => {
                        setActionBusy(true);
                        setActionError(null);
                        try {
                          const res = await recognizeRevenuePeriod(
                            selectedObligation.id,
                            throughDate,
                            { apply: true },
                          );
                          setSchedule(res.schedule);
                          setRecognitionPreview(null);
                          setActionNotice(
                            `Recognized ${res.eligibleCount} period(s) totaling ${formatMoney(res.eligibleAmount, selectedObligation.currency)} through ${res.throughDate}.`,
                          );
                          if (typeof refetch === 'function') {
                            await refetch();
                          }
                        } catch (err) {
                          setActionError(
                            err instanceof Error ? err.message : 'Unable to recognize revenue',
                          );
                        } finally {
                          setActionBusy(false);
                        }
                      }}
                      className="rounded bg-ds-primary px-3 py-1.5 text-xs font-medium text-ds-primary-foreground disabled:opacity-50"
                    >
                      Confirm &amp; recognize
                    </button>
                  )}
                </div>

                {recognitionPreview && (
                  <p role="status" className="text-xs text-ds-muted-foreground">
                    Preview: {recognitionPreview.eligibleCount} deferred period(s) totaling{' '}
                    <span className="font-mono font-medium">
                      {formatMoney(recognitionPreview.eligibleAmount, selectedObligation.currency)}
                    </span>{' '}
                    eligible through {recognitionPreview.throughDate} (no changes written yet).
                  </p>
                )}

                <div className="overflow-x-auto">
                  <table className="min-w-full text-xs">
                    <thead>
                      <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                        <th className="py-1.5 pr-4 font-medium">Period</th>
                        <th className="py-1.5 pr-4 font-medium">Period Start</th>
                        <th className="py-1.5 pr-4 text-right font-medium">Amount</th>
                        <th className="py-1.5 font-medium">Status</th>
                      </tr>
                    </thead>
                    <tbody>
                      {schedule.entries.map((entry) => (
                        <tr key={entry.period} className="border-b border-ds-border/50">
                          <td className="py-1.5 pr-4 font-mono">#{entry.period}</td>
                          <td className="py-1.5 pr-4">{entry.periodStart}</td>
                          <td className="py-1.5 pr-4 text-right font-mono">
                            {formatMoney(entry.amount, selectedObligation.currency)}
                          </td>
                          <td className="py-1.5">
                            <Badge variant={entry.status === 'recognized' ? 'success' : 'outline'}>
                              {entry.status}
                            </Badge>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            )}
          </CardContent>
        </Card>
      )}
    </div>
  );
}
