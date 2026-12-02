'use client';

import { useMemo, useState } from 'react';
import { Badge, Card, CardContent } from '@stateset/design';
import {
  previewOrCreateJournalEntry,
  type JournalEntryActionResult,
} from '@/app/actions/finance';
import { addDecimal, isPositiveDecimal, isValidDecimal, isZeroDecimal } from '@/lib/finance/decimal';
import { formatMoney } from '@/lib/finance/format';
import type { GlAccount } from '@/lib/embedded';

interface DraftLine {
  key: string;
  accountId: string;
  description: string;
  debitAmount: string;
  creditAmount: string;
}

interface JournalEntryPanelProps {
  accounts: GlAccount[];
  defaultDate: string;
  onCommitted: () => void | Promise<void>;
}

function makeLine(index: number, accountId = ''): DraftLine {
  return {
    key: `line-${index}-${Date.now()}`,
    accountId,
    description: '',
    debitAmount: '',
    creditAmount: '',
  };
}

export default function JournalEntryPanel({
  accounts,
  defaultDate,
  onCommitted,
}: JournalEntryPanelProps) {
  const postingAccounts = useMemo(
    () =>
      accounts.filter(
        (account) =>
          account.status.toLowerCase() === 'active' &&
          !account.isHeader &&
          account.isPosting !== false,
      ),
    [accounts],
  );

  const [entryDate, setEntryDate] = useState(defaultDate);
  const [description, setDescription] = useState('');
  const [autoPost, setAutoPost] = useState(false);
  const [lines, setLines] = useState<DraftLine[]>(() => [
    makeLine(1, postingAccounts[0]?.id ?? ''),
    makeLine(2, postingAccounts[1]?.id ?? postingAccounts[0]?.id ?? ''),
  ]);
  const [preview, setPreview] = useState<JournalEntryActionResult | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [successMessage, setSuccessMessage] = useState<string | null>(null);

  const balanceSummary = useMemo(() => {
    let totalDebits = '0';
    let totalCredits = '0';
    let invalidAmount = false;

    for (const line of lines) {
      const debit = line.debitAmount.trim();
      const credit = line.creditAmount.trim();
      if (debit) {
        if (!isValidDecimal(debit) || !isPositiveDecimal(debit)) {
          invalidAmount = true;
        } else {
          totalDebits = addDecimal(totalDebits, debit);
        }
      }
      if (credit) {
        if (!isValidDecimal(credit) || !isPositiveDecimal(credit)) {
          invalidAmount = true;
        } else {
          totalCredits = addDecimal(totalCredits, credit);
        }
      }
    }

    const difference = addDecimal(totalDebits, totalCredits, true);
    const hasPositiveTotal = isPositiveDecimal(totalDebits);
    const balanced = !invalidAmount && hasPositiveTotal && isZeroDecimal(difference);

    return { totalDebits, totalCredits, difference, balanced, invalidAmount };
  }, [lines]);

  function updateLine(index: number, patch: Partial<DraftLine>) {
    setPreview(null);
    setSuccessMessage(null);
    setLines((prev) => prev.map((line, i) => (i === index ? { ...line, ...patch } : line)));
  }

  function addLine() {
    setPreview(null);
    setLines((prev) => [...prev, makeLine(prev.length + 1, postingAccounts[0]?.id ?? '')]);
  }

  function removeLine(index: number) {
    if (lines.length <= 2) return;
    setPreview(null);
    setLines((prev) => prev.filter((_, i) => i !== index));
  }

  function buildPayload(apply: boolean) {
    return {
      entryDate,
      description: description.trim(),
      autoPost,
      apply,
      lines: lines.map((line) => ({
        accountId: line.accountId,
        description: line.description.trim() || undefined,
        debitAmount: line.debitAmount.trim() || undefined,
        creditAmount: line.creditAmount.trim() || undefined,
      })),
    };
  }

  async function handlePreview(event: React.FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    setSuccessMessage(null);
    try {
      const result = await previewOrCreateJournalEntry(buildPayload(false));
      setPreview(result);
    } catch (err) {
      setPreview(null);
      setError(err instanceof Error ? err.message : 'Unable to preview journal entry');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleCommit() {
    setSubmitting(true);
    setError(null);
    try {
      const result = await previewOrCreateJournalEntry(buildPayload(true));
      setPreview(null);
      setDescription('');
      setLines([
        makeLine(1, postingAccounts[0]?.id ?? ''),
        makeLine(2, postingAccounts[1]?.id ?? postingAccounts[0]?.id ?? ''),
      ]);
      setSuccessMessage(
        `Committed ${result.entry?.entryNumber ?? 'journal entry'} (${result.entry?.status ?? (result.autoPost ? 'posted' : 'draft')}) for ${formatMoney(result.totalDebits)}.`,
      );
      await onCommitted();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Unable to commit journal entry');
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <Card>
      <CardContent>
        <details>
          <summary className="cursor-pointer text-base font-semibold">
            Manual journal entry · Exact-decimal preview &amp; commit
          </summary>
          <p className="mt-2 text-sm text-ds-muted-foreground">
            Compose balanced double-entry adjustments using exact decimal strings. Preview first
            validates balance without writing to the ledger; committing requires a verified finance
            actor.
          </p>

          <form className="mt-4 space-y-4" onSubmit={handlePreview}>
            <div className="grid gap-4 md:grid-cols-3">
              <label className="block text-sm">
                Entry date
                <input
                  type="date"
                  required
                  aria-label="Journal entry date"
                  value={entryDate}
                  onChange={(event) => {
                    setEntryDate(event.target.value);
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                />
              </label>
              <label className="block text-sm md:col-span-2">
                Description
                <input
                  type="text"
                  required
                  aria-label="Journal entry description"
                  placeholder="Month-end accrual or reclassification"
                  value={description}
                  onChange={(event) => {
                    setDescription(event.target.value);
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                />
              </label>
            </div>

            <div className="overflow-x-auto">
              <table className="min-w-full text-sm">
                <thead>
                  <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                    <th className="py-1.5 pr-3 font-medium">Account</th>
                    <th className="py-1.5 pr-3 font-medium">Memo</th>
                    <th className="py-1.5 pr-3 font-medium">Debit</th>
                    <th className="py-1.5 pr-3 font-medium">Credit</th>
                    <th className="py-1.5 font-medium" />
                  </tr>
                </thead>
                <tbody>
                  {lines.map((line, index) => (
                    <tr key={line.key} className="border-b border-ds-border/50">
                      <td className="py-2 pr-3">
                        <select
                          aria-label={`Line ${index + 1} account`}
                          required
                          value={line.accountId}
                          onChange={(event) =>
                            updateLine(index, { accountId: event.target.value })
                          }
                          className="w-full rounded border border-ds-border bg-ds-background px-2 py-1 text-sm"
                        >
                          <option value="">Select account</option>
                          {postingAccounts.map((account) => (
                            <option key={account.id} value={account.id}>
                              {account.accountNumber} · {account.name}
                            </option>
                          ))}
                        </select>
                      </td>
                      <td className="py-2 pr-3">
                        <input
                          type="text"
                          aria-label={`Line ${index + 1} memo`}
                          placeholder="Optional"
                          value={line.description}
                          onChange={(event) =>
                            updateLine(index, { description: event.target.value })
                          }
                          className="w-full rounded border border-ds-border bg-ds-background px-2 py-1 text-sm"
                        />
                      </td>
                      <td className="py-2 pr-3">
                        <input
                          type="text"
                          inputMode="decimal"
                          aria-label={`Line ${index + 1} debit`}
                          placeholder="0.00"
                          value={line.debitAmount}
                          onChange={(event) =>
                            updateLine(index, {
                              debitAmount: event.target.value,
                              creditAmount: event.target.value.trim() ? '' : line.creditAmount,
                            })
                          }
                          className="w-28 rounded border border-ds-border bg-ds-background px-2 py-1 font-mono text-sm"
                        />
                      </td>
                      <td className="py-2 pr-3">
                        <input
                          type="text"
                          inputMode="decimal"
                          aria-label={`Line ${index + 1} credit`}
                          placeholder="0.00"
                          value={line.creditAmount}
                          onChange={(event) =>
                            updateLine(index, {
                              creditAmount: event.target.value,
                              debitAmount: event.target.value.trim() ? '' : line.debitAmount,
                            })
                          }
                          className="w-28 rounded border border-ds-border bg-ds-background px-2 py-1 font-mono text-sm"
                        />
                      </td>
                      <td className="py-2 text-right">
                        {lines.length > 2 && (
                          <button
                            type="button"
                            onClick={() => removeLine(index)}
                            className="text-xs text-ds-muted-foreground hover:text-ds-status-fail"
                          >
                            Remove
                          </button>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-4 rounded-md bg-ds-muted/30 px-3 py-2 text-sm">
              <div className="flex flex-wrap items-center gap-4">
                <span>
                  <span className="text-ds-muted-foreground">Debits </span>
                  <span className="font-mono" data-testid="je-total-debits">
                    {formatMoney(balanceSummary.totalDebits)}
                  </span>
                </span>
                <span>
                  <span className="text-ds-muted-foreground">Credits </span>
                  <span className="font-mono" data-testid="je-total-credits">
                    {formatMoney(balanceSummary.totalCredits)}
                  </span>
                </span>
                {balanceSummary.balanced ? (
                  <Badge variant="success">Entry balanced</Badge>
                ) : (
                  <Badge variant="warning">
                    {balanceSummary.invalidAmount ? 'Invalid decimal' : 'Not yet balanced'}
                  </Badge>
                )}
              </div>
              <button
                type="button"
                onClick={addLine}
                className="rounded border border-ds-border px-2.5 py-1 text-xs font-medium hover:bg-ds-muted/50"
              >
                + Add line
              </button>
            </div>

            <label className="flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                checked={autoPost}
                onChange={(event) => {
                  setAutoPost(event.target.checked);
                  setPreview(null);
                }}
              />
              Auto-post immediately on commit (otherwise saves as draft)
            </label>

            <div className="flex flex-wrap items-center gap-3">
              <button
                type="submit"
                disabled={submitting || !balanceSummary.balanced}
                className="rounded border border-ds-border bg-ds-background px-4 py-2 text-sm font-medium hover:bg-ds-muted/50 disabled:opacity-50"
              >
                {submitting ? 'Validating…' : 'Preview entry'}
              </button>

              {preview && (
                <button
                  type="button"
                  disabled={submitting}
                  onClick={handleCommit}
                  className="rounded bg-ds-primary px-4 py-2 text-sm font-medium text-ds-primary-foreground disabled:opacity-50"
                >
                  {submitting ? 'Committing…' : 'Confirm & commit entry'}
                </button>
              )}
            </div>

            {preview && (
              <div
                role="status"
                className="rounded-md border border-ds-border bg-ds-muted/20 p-3 text-sm"
              >
                <p className="font-medium">Preview ready — no ledger changes written yet</p>
                <p className="mt-1 text-xs text-ds-muted-foreground">
                  {preview.lineCount} lines · {formatMoney(preview.totalDebits)} debits ={' '}
                  {formatMoney(preview.totalCredits)} credits ·{' '}
                  {preview.autoPost ? 'will post immediately' : 'will save as draft'} on{' '}
                  {preview.entryDate}.
                </p>
              </div>
            )}

            {error && (
              <p role="alert" className="text-sm text-ds-status-fail">
                {error}
              </p>
            )}

            {successMessage && (
              <p role="status" className="text-sm text-ds-status-pass">
                {successMessage}
              </p>
            )}
          </form>
        </details>
      </CardContent>
    </Card>
  );
}
