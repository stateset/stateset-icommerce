'use client';

import { useState } from 'react';
import { Card, CardContent, Badge, Button } from '@stateset/design';
import { ArrowPathIcon, CheckCircleIcon, XCircleIcon } from '@heroicons/react/24/outline';
import {
  decideGovernanceApproval,
  getGovernanceOutboxHealth,
  listGovernanceApprovals,
  listGovernanceOutboxDeadLetters,
  redriveGovernanceOutboxDeadLetter,
} from '@/app/actions/governance';
import type {
  DecideGovernanceApprovalResult,
  GovernanceApprovalRequest,
  GovernanceApprovalStatus,
  GovernanceOutboxEvent,
  GovernanceOutboxHealth,
  RedriveOutboxDeadLetterResult,
} from '@/lib/governance-types';

const STATUS_BADGE: Record<GovernanceApprovalStatus, 'warning' | 'success' | 'danger' | 'default'> =
  {
    pending: 'warning',
    approved: 'success',
    denied: 'danger',
    expired: 'default',
    cancelled: 'default',
  };

/**
 * Interactive Multi-Agent Approval Queue & Durable Outbox Control Panel.
 *
 * Follows StateSet's preview-by-default security posture: every approval,
 * denial, or dead-letter redrive previews first and requires explicit confirmation
 * before mutating the store. Operator identity is always resolved server-side.
 */
export function ApprovalOutboxPanel() {
  const [statusFilter, setStatusFilter] = useState<GovernanceApprovalStatus>('pending');
  const [approvals, setApprovals] = useState<GovernanceApprovalRequest[]>([]);
  const [outboxHealth, setOutboxHealth] = useState<GovernanceOutboxHealth | null>(null);
  const [deadLetters, setDeadLetters] = useState<GovernanceOutboxEvent[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [decisionNote, setDecisionNote] = useState('');
  const [pendingDecision, setPendingDecision] = useState<{
    id: string;
    preview: DecideGovernanceApprovalResult;
  } | null>(null);
  const [appliedDecision, setAppliedDecision] = useState<DecideGovernanceApprovalResult | null>(
    null,
  );
  const [pendingRedrive, setPendingRedrive] = useState<RedriveOutboxDeadLetterResult | null>(null);
  const [appliedBanner, setAppliedBanner] = useState<string | null>(null);

  const loadControlPlane = async (status: GovernanceApprovalStatus = statusFilter) => {
    setLoading(true);
    setError(null);
    try {
      const [rows, health, dead] = await Promise.all([
        listGovernanceApprovals({ status, limit: 50 }),
        getGovernanceOutboxHealth(),
        listGovernanceOutboxDeadLetters(50),
      ]);
      setApprovals(Array.isArray(rows) ? rows : []);
      setOutboxHealth(health ?? null);
      setDeadLetters(Array.isArray(dead) ? dead : []);
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : 'Unable to load approval queue and durable outbox status',
      );
    } finally {
      setLoading(false);
    }
  };

  const handlePreviewDecision = async (id: string, decision: 'approve' | 'deny') => {
    setError(null);
    setAppliedDecision(null);
    try {
      const preview = await decideGovernanceApproval({
        id,
        decision,
        note: decisionNote || undefined,
        apply: false,
      });
      setPendingDecision({ id, preview });
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Approval preview failed');
    }
  };

  const handleApplyDecision = async () => {
    if (!pendingDecision) return;
    setError(null);
    try {
      const result = await decideGovernanceApproval({
        id: pendingDecision.id,
        decision: pendingDecision.preview.decision,
        note: decisionNote || undefined,
        apply: true,
      });
      setAppliedDecision(result);
      setPendingDecision(null);
      setDecisionNote('');
      await loadControlPlane();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Approval decision failed');
    }
  };

  const handlePreviewRedrive = async (id: string) => {
    setError(null);
    setAppliedBanner(null);
    try {
      const preview = await redriveGovernanceOutboxDeadLetter({
        id,
        resetAttempts: true,
        apply: false,
      });
      setPendingRedrive(preview);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Redrive preview failed');
    }
  };

  const handleApplyRedrive = async () => {
    if (!pendingRedrive) return;
    setError(null);
    try {
      const applied = await redriveGovernanceOutboxDeadLetter({
        id: pendingRedrive.id,
        resetAttempts: pendingRedrive.resetAttempts,
        apply: true,
      });
      setPendingRedrive(null);
      setAppliedBanner(`Redriven outbox event ${applied.id} to ready queue by ${applied.actor}.`);
      await loadControlPlane();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Dead-letter redrive failed');
    }
  };

  return (
    <Card>
      <CardContent className="space-y-5 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-base font-semibold text-ds-foreground">
              Approval Queue &amp; Durable Outbox Control Plane
            </h2>
            <p className="text-xs text-ds-muted-foreground">
              Review policy-gated agent approval requests (non-self-approval enforced) and inspect
              or redrive dead-lettered transactional outbox events.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <select
              aria-label="Approval status filter"
              value={statusFilter}
              onChange={(e) => {
                const next = e.target.value as GovernanceApprovalStatus;
                setStatusFilter(next);
                void loadControlPlane(next);
              }}
              className="rounded-md border border-ds-border bg-ds-background px-2.5 py-1.5 text-xs"
            >
              <option value="pending">Pending</option>
              <option value="approved">Approved</option>
              <option value="denied">Denied</option>
              <option value="expired">Expired</option>
            </select>
            <Button
              variant="secondary"
              size="sm"
              disabled={loading}
              onClick={() => void loadControlPlane()}
            >
              <ArrowPathIcon className="mr-1.5 h-3.5 w-3.5" />
              {loading ? 'Loading…' : 'Load Queue & Outbox'}
            </Button>
          </div>
        </div>

        {error && (
          <div className="rounded-md border border-ds-status-error/40 bg-ds-status-error/10 p-3 text-xs text-ds-status-error">
            {error}
          </div>
        )}

        {appliedBanner && (
          <div className="rounded-md border border-ds-status-ok/40 bg-ds-status-ok/10 p-3 text-xs text-ds-status-ok">
            {appliedBanner}
          </div>
        )}

        {outboxHealth && (
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-6">
            <div className="rounded-md border border-ds-border p-3 text-xs">
              <div className="text-ds-muted-foreground">Ready</div>
              <div className="mt-1 font-mono text-base font-semibold">{outboxHealth.ready}</div>
            </div>
            <div className="rounded-md border border-ds-border p-3 text-xs">
              <div className="text-ds-muted-foreground">Leased</div>
              <div className="mt-1 font-mono text-base font-semibold">{outboxHealth.leased}</div>
            </div>
            <div className="rounded-md border border-ds-border p-3 text-xs">
              <div className="text-ds-muted-foreground">Delayed</div>
              <div className="mt-1 font-mono text-base font-semibold">{outboxHealth.delayed}</div>
            </div>
            <div className="rounded-md border border-ds-border p-3 text-xs">
              <div className="text-ds-muted-foreground">Dead-Lettered</div>
              <div className="mt-1 font-mono text-base font-semibold">
                {outboxHealth.deadLettered}
              </div>
            </div>
            <div className="rounded-md border border-ds-border p-3 text-xs">
              <div className="text-ds-muted-foreground">Published</div>
              <div className="mt-1 font-mono text-base font-semibold">{outboxHealth.published}</div>
            </div>
            <div className="rounded-md border border-ds-border p-3 text-xs">
              <div className="text-ds-muted-foreground">Pending Total</div>
              <div className="mt-1 font-mono text-base font-semibold">
                {outboxHealth.pendingTotal}
              </div>
            </div>
          </div>
        )}

        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-sm font-medium text-ds-foreground">
              Approval Requests ({approvals.length})
            </h3>
            <input
              type="text"
              aria-label="Decision note"
              placeholder="Optional operator decision note…"
              value={decisionNote}
              onChange={(e) => setDecisionNote(e.target.value)}
              className="w-64 rounded-md border border-ds-border bg-ds-background px-2.5 py-1 text-xs"
            />
          </div>

          {approvals.length === 0 ? (
            <p className="text-xs text-ds-muted-foreground">
              No {statusFilter} approval requests loaded. Click &ldquo;Load Queue &amp;
              Outbox&rdquo; to fetch live records from the kernel control plane.
            </p>
          ) : (
            <div className="space-y-2">
              {approvals.map((req) => (
                <div
                  key={req.id}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-ds-border p-3 text-xs"
                >
                  <div className="space-y-1">
                    <div className="flex items-center gap-2">
                      <Badge variant={STATUS_BADGE[req.status]}>{req.status}</Badge>
                      <span className="font-mono font-semibold">{req.commandType}</span>
                      {req.amount && (
                        <span className="font-mono text-ds-foreground">
                          {req.amount.amount} {req.amount.currency}
                        </span>
                      )}
                    </div>
                    <div className="text-ds-muted-foreground">
                      Requested by <code className="font-mono">{req.requestedBy}</code> · Key{' '}
                      <code className="font-mono">{req.idempotencyKey}</code>
                      {req.reason ? ` · ${req.reason}` : ''}
                    </div>
                  </div>
                  {req.status === 'pending' && (
                    <div className="flex items-center gap-2">
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => void handlePreviewDecision(req.id, 'approve')}
                      >
                        <CheckCircleIcon className="mr-1 h-3.5 w-3.5" />
                        Preview Approve
                      </Button>
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => void handlePreviewDecision(req.id, 'deny')}
                      >
                        <XCircleIcon className="mr-1 h-3.5 w-3.5" />
                        Preview Deny
                      </Button>
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}

          {pendingDecision && (
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-ds-primary/40 bg-ds-primary/5 p-3 text-xs">
              <div>
                <Badge variant="accent">Preview Only</Badge>{' '}
                <span>
                  Will <strong>{pendingDecision.preview.decision}</strong> request{' '}
                  <code className="font-mono">{pendingDecision.id}</code> as{' '}
                  <code className="font-mono">{pendingDecision.preview.actor}</code>.
                </span>
              </div>
              <div className="flex items-center gap-2">
                <Button size="sm" onClick={() => void handleApplyDecision()}>
                  Confirm &amp; {pendingDecision.preview.decision}
                </Button>
                <Button variant="secondary" size="sm" onClick={() => setPendingDecision(null)}>
                  Cancel
                </Button>
              </div>
            </div>
          )}

          {appliedDecision?.approvalEvidence && (
            <div className="space-y-1 rounded-lg border border-ds-status-ok/40 bg-ds-status-ok/10 p-3 text-xs">
              <div className="font-semibold text-ds-status-ok">
                Approved by {appliedDecision.actor} — Minted ApprovalEvidence
              </div>
              <pre className="overflow-x-auto font-mono text-[11px]">
                {JSON.stringify(appliedDecision.approvalEvidence, null, 2)}
              </pre>
            </div>
          )}
        </div>

        {deadLetters.length > 0 && (
          <div className="space-y-2 border-t border-ds-border pt-4">
            <h3 className="text-sm font-medium text-ds-foreground">
              Outbox Dead Letters ({deadLetters.length})
            </h3>
            {deadLetters.map((ev) => (
              <div
                key={ev.id}
                className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-ds-border p-3 text-xs"
              >
                <div>
                  <div className="font-mono font-semibold">
                    {ev.eventType} · {ev.aggregateType}/{ev.aggregateId}
                  </div>
                  <div className="text-ds-muted-foreground">
                    Attempts: {ev.attempts}
                    {ev.lastError ? ` · Last error: ${ev.lastError}` : ''}
                  </div>
                </div>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => void handlePreviewRedrive(ev.id)}
                >
                  Preview Redrive
                </Button>
              </div>
            ))}

            {pendingRedrive && (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-ds-primary/40 bg-ds-primary/5 p-3 text-xs">
                <span>
                  <Badge variant="accent">Preview Only</Badge> Redrive dead-letter{' '}
                  <code className="font-mono">{pendingRedrive.id}</code> (reset attempts:{' '}
                  {String(pendingRedrive.resetAttempts)}) as{' '}
                  <code className="font-mono">{pendingRedrive.actor}</code>?
                </span>
                <div className="flex items-center gap-2">
                  <Button size="sm" onClick={() => void handleApplyRedrive()}>
                    Confirm Redrive
                  </Button>
                  <Button variant="secondary" size="sm" onClick={() => setPendingRedrive(null)}>
                    Cancel
                  </Button>
                </div>
              </div>
            )}
          </div>
        )}
      </CardContent>
    </Card>
  );
}
