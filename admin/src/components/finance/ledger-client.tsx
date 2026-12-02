'use client';

import { useCallback, useEffect, useState } from 'react';
import { Card, CardContent, Badge } from '@stateset/design';
import { ScaleIcon } from '@heroicons/react/24/outline';
import {
  getLedgerPageData,
  postDraftJournalEntry,
  reversePostedJournalEntry,
} from '@/app/actions/finance';
import JournalEntryPanel from './journal-entry-panel';
import PostingSettings from './posting-settings';
import { formatMoney } from '@/lib/finance/format';
import type { GlAccount, JournalEntry, TrialBalance } from '@/lib/embedded';

interface LedgerData {
  accounts: GlAccount[];
  trialBalance: TrialBalance;
  journalEntries: JournalEntry[];
}

function todayIso(): string {
  return new Date().toISOString().slice(0, 10);
}

export default function LedgerClient() {
  const [asOfDate, setAsOfDate] = useState(todayIso);
  const [data, setData] = useState<LedgerData | null>(null);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [activeTransition, setActiveTransition] = useState<{
    entryId: string;
    entryNumber: string;
    action: 'post' | 'reverse';
    reversalDate: string;
    previewed: boolean;
  } | null>(null);
  const [transitionBusy, setTransitionBusy] = useState(false);
  const [transitionError, setTransitionError] = useState<string | null>(null);
  const [transitionNotice, setTransitionNotice] = useState<string | null>(null);

  const load = useCallback(async (date: string) => {
    setIsLoading(true);
    setError(null);
    try {
      setData(await getLedgerPageData(date));
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load ledger');
    } finally {
      setIsLoading(false);
    }
  }, []);

  useEffect(() => {
    void load(asOfDate);
  }, [asOfDate, load]);

  if (isLoading && !data) {
    return (
      <Card>
        <CardContent>
          <div className="animate-pulse space-y-4" data-testid="ledger-loading">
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
          <p className="text-sm text-ds-status-fail">Failed to load general ledger</p>
        </CardContent>
      </Card>
    );
  }

  const { accounts, trialBalance, journalEntries } = data;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold">General Ledger</h1>
          <p className="text-sm text-ds-muted-foreground">
            Chart of accounts and trial balance from the embedded engine
          </p>
        </div>
        <label className="flex items-center gap-2 text-sm">
          <span className="text-ds-muted-foreground">Trial balance as of</span>
          <input
            type="date"
            aria-label="Trial balance as-of date"
            value={asOfDate}
            max={todayIso()}
            onChange={(event) => setAsOfDate(event.target.value)}
            className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
          />
        </label>
      </div>

      <PostingSettings accounts={accounts} />

      <JournalEntryPanel
        accounts={accounts}
        defaultDate={asOfDate}
        onCommitted={() => load(asOfDate)}
      />

      <Card>
        <CardContent>
          <div className="flex flex-wrap items-center gap-6">
            <div className="flex items-center gap-2">
              <ScaleIcon className="h-5 w-5 text-ds-muted-foreground" aria-hidden="true" />
              <span className="text-sm font-medium">Trial Balance · {trialBalance.asOfDate}</span>
            </div>
            <div className="text-sm">
              <span className="text-ds-muted-foreground">Debits </span>
              <span className="font-mono">{formatMoney(trialBalance.totalDebits)}</span>
            </div>
            <div className="text-sm">
              <span className="text-ds-muted-foreground">Credits </span>
              <span className="font-mono">{formatMoney(trialBalance.totalCredits)}</span>
            </div>
            {trialBalance.isBalanced ? (
              <Badge variant="success">Balanced</Badge>
            ) : (
              <Badge variant="danger">Out of balance</Badge>
            )}
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Chart of Accounts ({accounts.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Account</th>
                  <th className="py-2 pr-4 font-medium">Name</th>
                  <th className="py-2 pr-4 font-medium">Type</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 text-right font-medium">Balance</th>
                </tr>
              </thead>
              <tbody>
                {accounts.map((account) => (
                  <tr key={account.id} className="border-b border-ds-border/50">
                    <td className="py-2 pr-4 font-mono">{account.accountNumber}</td>
                    <td className="py-2 pr-4">{account.name}</td>
                    <td className="py-2 pr-4 capitalize">{account.accountType}</td>
                    <td className="py-2 pr-4 capitalize">{account.status}</td>
                    <td className="py-2 text-right font-mono">{formatMoney(account.balance)}</td>
                  </tr>
                ))}
                {accounts.length === 0 && (
                  <tr>
                    <td colSpan={5} className="py-6 text-center text-ds-muted-foreground">
                      No GL accounts yet — initialize the chart of accounts from the engine.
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
            Recent Journal Entries
          </h2>
          {transitionError && (
            <p role="alert" className="mb-3 text-sm text-ds-status-fail">
              {transitionError}
            </p>
          )}
          {transitionNotice && (
            <p role="status" className="mb-3 text-sm text-ds-status-pass">
              {transitionNotice}
            </p>
          )}
          {activeTransition && (
            <div className="mb-4 rounded-md border border-ds-border bg-ds-muted/20 p-3 text-sm">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <p className="font-medium">
                    {activeTransition.action === 'post'
                      ? `Post draft entry ${activeTransition.entryNumber}`
                      : `Reverse posted entry ${activeTransition.entryNumber}`}
                  </p>
                  <p className="text-xs text-ds-muted-foreground">
                    {activeTransition.previewed
                      ? 'Preview verified — confirm to commit with your finance actor identity.'
                      : 'Preview first before committing any ledger state transition.'}
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  {activeTransition.action === 'reverse' && (
                    <input
                      type="date"
                      aria-label="Reversal date"
                      value={activeTransition.reversalDate}
                      onChange={(event) =>
                        setActiveTransition({
                          ...activeTransition,
                          reversalDate: event.target.value,
                          previewed: false,
                        })
                      }
                      className="rounded border border-ds-border bg-ds-background px-2 py-1 text-xs"
                    />
                  )}
                  {!activeTransition.previewed ? (
                    <button
                      type="button"
                      disabled={transitionBusy}
                      onClick={async () => {
                        setTransitionBusy(true);
                        setTransitionError(null);
                        try {
                          if (activeTransition.action === 'post') {
                            await postDraftJournalEntry(activeTransition.entryId, {
                              apply: false,
                            });
                          } else {
                            await reversePostedJournalEntry(
                              activeTransition.entryId,
                              activeTransition.reversalDate,
                              { apply: false },
                            );
                          }
                          setActiveTransition({ ...activeTransition, previewed: true });
                        } catch (err) {
                          setTransitionError(
                            err instanceof Error ? err.message : 'Preview failed',
                          );
                        } finally {
                          setTransitionBusy(false);
                        }
                      }}
                      className="rounded border border-ds-border bg-ds-background px-3 py-1 text-xs font-medium hover:bg-ds-muted/50"
                    >
                      {transitionBusy ? 'Previewing…' : 'Preview action'}
                    </button>
                  ) : (
                    <button
                      type="button"
                      disabled={transitionBusy}
                      onClick={async () => {
                        setTransitionBusy(true);
                        setTransitionError(null);
                        try {
                          if (activeTransition.action === 'post') {
                            const res = await postDraftJournalEntry(activeTransition.entryId, {
                              apply: true,
                            });
                            setTransitionNotice(
                              `Posted ${res.entry?.entryNumber ?? activeTransition.entryNumber}.`,
                            );
                          } else {
                            const res = await reversePostedJournalEntry(
                              activeTransition.entryId,
                              activeTransition.reversalDate,
                              { apply: true },
                            );
                            setTransitionNotice(
                              `Created reversal ${res.entry?.entryNumber ?? 'entry'} for ${activeTransition.entryNumber}.`,
                            );
                          }
                          setActiveTransition(null);
                          await load(asOfDate);
                        } catch (err) {
                          setTransitionError(
                            err instanceof Error ? err.message : 'Commit failed',
                          );
                        } finally {
                          setTransitionBusy(false);
                        }
                      }}
                      className="rounded bg-ds-primary px-3 py-1 text-xs font-medium text-ds-primary-foreground"
                    >
                      {transitionBusy ? 'Committing…' : 'Confirm & commit'}
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => {
                      setActiveTransition(null);
                      setTransitionError(null);
                    }}
                    className="rounded border border-ds-border px-2.5 py-1 text-xs text-ds-muted-foreground"
                  >
                    Cancel
                  </button>
                </div>
              </div>
            </div>
          )}
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Entry</th>
                  <th className="py-2 pr-4 font-medium">Date</th>
                  <th className="py-2 pr-4 font-medium">Description</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 text-right font-medium">Controls</th>
                </tr>
              </thead>
              <tbody>
                {journalEntries.slice(0, 15).map((entry) => (
                  <tr key={entry.id} className="border-b border-ds-border/50">
                    <td className="py-2 pr-4 font-mono">{entry.entryNumber}</td>
                    <td className="py-2 pr-4">{entry.entryDate}</td>
                    <td className="py-2 pr-4">{entry.description}</td>
                    <td className="py-2 pr-4">
                      <Badge variant={entry.status === 'posted' ? 'success' : 'outline'}>
                        {entry.status}
                      </Badge>
                    </td>
                    <td className="py-2 text-right">
                      {entry.status === 'draft' && (
                        <button
                          type="button"
                          onClick={() => {
                            setTransitionError(null);
                            setTransitionNotice(null);
                            setActiveTransition({
                              entryId: entry.id,
                              entryNumber: entry.entryNumber,
                              action: 'post',
                              reversalDate: asOfDate,
                              previewed: false,
                            });
                          }}
                          className="rounded border border-ds-border px-2.5 py-1 text-xs font-medium hover:bg-ds-muted/50"
                        >
                          Post
                        </button>
                      )}
                      {entry.status === 'posted' && (
                        <button
                          type="button"
                          onClick={() => {
                            setTransitionError(null);
                            setTransitionNotice(null);
                            setActiveTransition({
                              entryId: entry.id,
                              entryNumber: entry.entryNumber,
                              action: 'reverse',
                              reversalDate: asOfDate,
                              previewed: false,
                            });
                          }}
                          className="rounded border border-ds-border px-2.5 py-1 text-xs font-medium hover:bg-ds-muted/50"
                        >
                          Reverse
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
                {journalEntries.length === 0 && (
                  <tr>
                    <td colSpan={5} className="py-6 text-center text-ds-muted-foreground">
                      No journal entries recorded yet.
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
