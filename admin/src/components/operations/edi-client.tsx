'use client';

import { useMemo, useState } from 'react';
import { Card, CardContent, Badge } from '@stateset/design';
import { useEmbeddedData } from '@/hooks/use-embedded-data';
import {
  getEdiPageData,
  previewOrCreateEdiDocument,
  transitionEdiDocumentStatus,
  type CreateEdiDocumentActionResult,
  type TransitionEdiDocumentStatusActionResult,
} from '@/app/actions/edi';
import type { EdiDirection, EdiDocument, EdiStatus } from '@/lib/embedded';

type DsBadgeVariant =
  | 'default'
  | 'primary'
  | 'accent'
  | 'success'
  | 'warning'
  | 'danger'
  | 'outline';

const statusBadgeVariants: Record<string, DsBadgeVariant> = {
  pending: 'warning',
  sent: 'primary',
  acknowledged: 'accent',
  processed: 'success',
  error: 'danger',
};

const directionBadgeVariants: Record<string, DsBadgeVariant> = {
  inbound: 'primary',
  outbound: 'accent',
};

// Human labels for the common X12 transaction sets.
const documentTypeLabels: Record<string, string> = {
  '850': 'Purchase Order',
  '855': 'PO Acknowledgment',
  '856': 'Advance Ship Notice',
  '810': 'Invoice',
  '860': 'PO Change',
  '997': 'Functional Ack',
};

const SUMMARY_STATUSES = ['pending', 'sent', 'acknowledged', 'processed', 'error'] as const;
const TERMINAL_STATUSES = new Set(['processed', 'acknowledged']);

function formatTimestamp(value: string): string {
  const parsed = Date.parse(value);
  if (Number.isNaN(parsed)) {
    return value;
  }
  return new Date(parsed).toLocaleString();
}

export default function EdiClient() {
  const { data, isLoading, error, refetch } = useEmbeddedData(() => getEdiPageData(), {
    refreshInterval: 60000,
  });
  const [statusFilter, setStatusFilter] = useState('all');

  // Create / ingest EDI document form state
  const [documentType, setDocumentType] = useState('850');
  const [direction, setDirection] = useState<EdiDirection>('inbound');
  const [partner, setPartner] = useState('');
  const [reference, setReference] = useState('');
  const [payload, setPayload] = useState('');
  const [createPreview, setCreatePreview] = useState<CreateEdiDocumentActionResult | null>(null);

  // Transition / error-flagging state
  const [transitionPreview, setTransitionPreview] =
    useState<TransitionEdiDocumentStatusActionResult | null>(null);
  const [errorDraftDocId, setErrorDraftDocId] = useState<string | null>(null);
  const [errorReason, setErrorReason] = useState('');

  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionMessage, setActionMessage] = useState<string | null>(null);

  const statuses = useMemo(() => {
    const unique = new Set((data?.documents || []).map((doc) => doc.status));
    return ['all', ...Array.from(unique).sort()];
  }, [data]);

  if (isLoading && !data) {
    return (
      <Card>
        <CardContent>
          <div className="animate-pulse space-y-4" data-testid="edi-loading">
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
          <p className="text-sm text-ds-status-fail">Failed to load EDI documents</p>
        </CardContent>
      </Card>
    );
  }

  const statusCounts = new Map(data.summary.byStatus.map((entry) => [entry.key, entry.count]));
  const documents: EdiDocument[] =
    statusFilter === 'all'
      ? data.documents
      : data.documents.filter((doc) => doc.status === statusFilter);

  async function handlePreviewCreate(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    setTransitionPreview(null);
    setErrorDraftDocId(null);
    try {
      const result = await previewOrCreateEdiDocument({
        documentType,
        direction,
        partner: partner || undefined,
        reference: reference || undefined,
        payload: payload || undefined,
        apply: false,
      });
      setCreatePreview(result);
    } catch (err) {
      setCreatePreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview EDI document');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCreate() {
    if (!createPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateEdiDocument({
        documentType: createPreview.documentType,
        direction: createPreview.direction,
        partner: createPreview.partner,
        reference: createPreview.reference,
        payload: payload || undefined,
        apply: true,
      });
      setCreatePreview(null);
      setPartner('');
      setReference('');
      setPayload('');
      setActionMessage(
        `Ingested ${result.document?.documentType ?? result.documentType} (${result.document?.direction ?? result.direction}) document.`,
      );
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to ingest EDI document');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewStatusTransition(
    documentId: string,
    targetStatus: EdiStatus,
    detail?: string,
  ) {
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    setCreatePreview(null);
    try {
      const result = await transitionEdiDocumentStatus({
        documentId,
        targetStatus,
        errorMessage: targetStatus === 'error' ? detail : undefined,
        apply: false,
      });
      setTransitionPreview(result);
      setErrorDraftDocId(null);
      setErrorReason('');
    } catch (err) {
      setTransitionPreview(null);
      setActionError(
        err instanceof Error ? err.message : `Unable to preview transition to ${targetStatus}`,
      );
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitStatusTransition() {
    if (!transitionPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await transitionEdiDocumentStatus({
        documentId: transitionPreview.documentId,
        targetStatus: transitionPreview.targetStatus,
        errorMessage: transitionPreview.errorMessage,
        apply: true,
      });
      setTransitionPreview(null);
      setActionMessage(
        `Updated EDI ${result.documentType} (${result.reference ?? result.documentId}) from ${result.currentStatus} to ${result.targetStatus}.`,
      );
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to update EDI document status');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold">EDI Documents</h1>
          <p className="text-sm text-ds-muted-foreground">
            Trading-partner documents — purchase orders, acknowledgments, ASNs, and invoices
          </p>
        </div>
        <label className="flex items-center gap-2 text-sm">
          <span className="text-ds-muted-foreground">Status</span>
          <select
            aria-label="Filter EDI documents by status"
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
        <Card className="border-ds-status-fail/40">
          <CardContent>
            <p className="text-sm text-ds-status-fail" role="alert">
              {actionError}
            </p>
          </CardContent>
        </Card>
      )}

      {actionMessage && (
        <Card className="border-ds-status-pass/40">
          <CardContent>
            <p className="text-sm text-ds-status-pass" role="status">
              {actionMessage}
            </p>
          </CardContent>
        </Card>
      )}

      <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-6">
        <Card className="border-ds-primary/40">
          <CardContent>
            <p className="text-xs uppercase tracking-ds-kicker text-ds-muted-foreground">Total</p>
            <p className="mt-1 font-mono text-lg font-semibold">{data.summary.total}</p>
          </CardContent>
        </Card>
        {SUMMARY_STATUSES.map((status) => (
          <Card key={status}>
            <CardContent>
              <p className="text-xs uppercase tracking-ds-kicker text-ds-muted-foreground">
                {status}
              </p>
              <p className="mt-1 font-mono text-lg font-semibold">
                {statusCounts.get(status) || 0}
              </p>
            </CardContent>
          </Card>
        ))}
      </div>

      {data.summary.byType.length > 0 && (
        <Card>
          <CardContent>
            <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
              By Document Type
            </h2>
            <div className="flex flex-wrap gap-4">
              {data.summary.byType.map((entry) => (
                <div
                  key={entry.key}
                  className="rounded-md border border-ds-border px-3 py-2 text-sm"
                  data-testid={`edi-type-${entry.key}`}
                >
                  <span className="font-mono font-semibold">{entry.key}</span>
                  <span className="ml-2 text-ds-muted-foreground">
                    {documentTypeLabels[entry.key] || 'Document'}
                  </span>
                  <span className="ml-2 font-mono">{entry.count}</span>
                </div>
              ))}
            </div>
          </CardContent>
        </Card>
      )}

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Ingest EDI Document (Preview-First)
          </h2>
          <form onSubmit={handlePreviewCreate} className="grid gap-3 md:grid-cols-5">
            <label className="flex flex-col gap-1 text-xs">
              <span className="text-ds-muted-foreground">Document Type</span>
              <select
                aria-label="EDI document type"
                value={documentType}
                onChange={(event) => setDocumentType(event.target.value)}
                className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm font-mono"
              >
                {Object.entries(documentTypeLabels).map(([code, label]) => (
                  <option key={code} value={code}>
                    {code} — {label}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex flex-col gap-1 text-xs">
              <span className="text-ds-muted-foreground">Direction</span>
              <select
                aria-label="EDI direction"
                value={direction}
                onChange={(event) => setDirection(event.target.value as EdiDirection)}
                className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
              >
                <option value="inbound">inbound</option>
                <option value="outbound">outbound</option>
              </select>
            </label>
            <label className="flex flex-col gap-1 text-xs">
              <span className="text-ds-muted-foreground">Trading Partner</span>
              <input
                type="text"
                aria-label="Trading partner"
                placeholder="ACME-RETAIL"
                value={partner}
                onChange={(event) => setPartner(event.target.value)}
                className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm font-mono"
              />
            </label>
            <label className="flex flex-col gap-1 text-xs">
              <span className="text-ds-muted-foreground">Reference</span>
              <input
                type="text"
                aria-label="EDI reference"
                placeholder="PO-7100"
                value={reference}
                onChange={(event) => setReference(event.target.value)}
                className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm font-mono"
              />
            </label>
            <div className="flex items-end">
              <button
                type="submit"
                disabled={busy}
                className="w-full rounded-md bg-ds-primary px-3 py-1.5 text-sm font-medium text-ds-primary-foreground hover:opacity-90 disabled:opacity-50"
              >
                Preview Ingest
              </button>
            </div>
            <label className="flex flex-col gap-1 text-xs md:col-span-5">
              <span className="text-ds-muted-foreground">Raw X12 / EDI Payload (optional)</span>
              <textarea
                aria-label="Raw EDI payload"
                rows={2}
                placeholder="ISA*00*          *00*          *ZZ*SENDER..."
                value={payload}
                onChange={(event) => setPayload(event.target.value)}
                className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-xs"
              />
            </label>
          </form>

          {createPreview && (
            <div
              className="mt-4 rounded-md border border-ds-primary/40 bg-ds-muted/30 p-3 text-sm"
              data-testid="edi-create-preview"
            >
              <p className="font-medium">
                Preview: ingest{' '}
                <span className="font-mono">
                  {createPreview.documentType} ({createPreview.direction})
                </span>{' '}
                as <span className="font-mono">{createPreview.initialStatus}</span>
                {createPreview.partner ? ` for ${createPreview.partner}` : ''}
                {createPreview.reference ? ` (${createPreview.reference})` : ''}
                {createPreview.hasPayload ? ` · ${createPreview.payloadLength} bytes payload` : ''}.
              </p>
              <div className="mt-2 flex gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleCommitCreate}
                  className="rounded-md bg-ds-primary px-3 py-1 text-xs font-medium text-ds-primary-foreground disabled:opacity-50"
                >
                  Apply &amp; Ingest
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setCreatePreview(null)}
                  className="rounded-md border border-ds-border px-3 py-1 text-xs"
                >
                  Cancel
                </button>
              </div>
            </div>
          )}
        </CardContent>
      </Card>

      {transitionPreview && (
        <Card className="border-ds-primary/50" data-testid="edi-transition-preview">
          <CardContent>
            <p className="text-sm font-medium">
              Preview status change for{' '}
              <span className="font-mono">
                {transitionPreview.documentType} ({transitionPreview.reference ?? transitionPreview.documentId})
              </span>
              : <span className="font-mono">{transitionPreview.currentStatus}</span> →{' '}
              <span className="font-mono">{transitionPreview.targetStatus}</span>
              {transitionPreview.errorMessage
                ? ` — "${transitionPreview.errorMessage}"`
                : ''}
            </p>
            <div className="mt-3 flex gap-2">
              <button
                type="button"
                disabled={busy}
                onClick={handleCommitStatusTransition}
                className="rounded-md bg-ds-primary px-3 py-1 text-xs font-medium text-ds-primary-foreground disabled:opacity-50"
              >
                Apply Status Change
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => setTransitionPreview(null)}
                className="rounded-md border border-ds-border px-3 py-1 text-xs"
              >
                Cancel
              </button>
            </div>
          </CardContent>
        </Card>
      )}

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Documents ({documents.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Type</th>
                  <th className="py-2 pr-4 font-medium">Direction</th>
                  <th className="py-2 pr-4 font-medium">Partner</th>
                  <th className="py-2 pr-4 font-medium">Reference</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Received / sent at</th>
                  <th className="py-2 font-medium">Actions</th>
                </tr>
              </thead>
              <tbody>
                {documents.map((doc) => {
                  const isTerminal = TERMINAL_STATUSES.has(doc.status);
                  return (
                    <tr key={doc.id} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4">
                        <span className="font-mono font-semibold">{doc.documentType}</span>
                        <span className="ml-2 text-ds-muted-foreground">
                          {documentTypeLabels[doc.documentType] || ''}
                        </span>
                      </td>
                      <td className="py-2 pr-4">
                        <Badge variant={directionBadgeVariants[doc.direction] || 'default'}>
                          {doc.direction}
                        </Badge>
                      </td>
                      <td className="py-2 pr-4 font-mono">{doc.partner || '—'}</td>
                      <td className="py-2 pr-4 font-mono">{doc.reference || '—'}</td>
                      <td className="py-2 pr-4">
                        <Badge variant={statusBadgeVariants[doc.status] || 'default'}>
                          {doc.status}
                        </Badge>
                        {doc.status === 'error' && doc.errorMessage && (
                          <p className="mt-1 text-xs text-ds-status-fail">{doc.errorMessage}</p>
                        )}
                      </td>
                      <td className="py-2 pr-4">{formatTimestamp(doc.createdAt)}</td>
                      <td className="py-2">
                        {isTerminal ? (
                          <span className="text-xs text-ds-muted-foreground">Terminal</span>
                        ) : (
                          <div className="flex flex-wrap items-center gap-1.5">
                            {doc.status === 'error' && (
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() => handlePreviewStatusTransition(doc.id, 'pending')}
                                className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                              >
                                Requeue
                              </button>
                            )}
                            {doc.status === 'pending' && doc.direction === 'outbound' && (
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() => handlePreviewStatusTransition(doc.id, 'sent')}
                                className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                              >
                                Mark Sent
                              </button>
                            )}
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewStatusTransition(doc.id, 'acknowledged')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Acknowledge
                            </button>
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewStatusTransition(doc.id, 'processed')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Mark Processed
                            </button>
                            {doc.status !== 'error' && (
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() => {
                                  setErrorDraftDocId(doc.id);
                                  setErrorReason('');
                                  setTransitionPreview(null);
                                }}
                                className="rounded border border-ds-status-fail/40 px-2 py-0.5 text-xs text-ds-status-fail hover:bg-ds-muted"
                              >
                                Flag Error
                              </button>
                            )}
                            {errorDraftDocId === doc.id && (
                              <div className="mt-1 flex w-full items-center gap-1.5">
                                <input
                                  type="text"
                                  aria-label={`Error detail for ${doc.id}`}
                                  placeholder="Missing mandatory segment"
                                  value={errorReason}
                                  onChange={(event) => setErrorReason(event.target.value)}
                                  className="min-w-[180px] flex-1 rounded border border-ds-border bg-ds-background px-2 py-0.5 text-xs"
                                />
                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() =>
                                    handlePreviewStatusTransition(doc.id, 'error', errorReason)
                                  }
                                  className="rounded bg-ds-status-fail px-2 py-0.5 text-xs text-white disabled:opacity-50"
                                >
                                  Preview Error
                                </button>
                              </div>
                            )}
                          </div>
                        )}
                      </td>
                    </tr>
                  );
                })}
                {documents.length === 0 && (
                  <tr>
                    <td colSpan={7} className="py-6 text-center text-ds-muted-foreground">
                      {data.documents.length === 0
                        ? 'No EDI documents yet — documents appear here as they are exchanged with trading partners.'
                        : 'No EDI documents match this filter.'}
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
