'use client';

import { useState } from 'react';
import { Card, CardContent, Badge, Button } from '@stateset/design';
import {
  ShieldCheckIcon,
  ExclamationTriangleIcon,
  ArrowPathIcon,
  DocumentArrowDownIcon,
} from '@heroicons/react/24/outline';
import { useEmbeddedData } from '@/hooks/use-embedded-data';
import { ApprovalOutboxPanel } from '@/components/governance/approval-outbox-panel';
import { PqcStateProofPanel } from '@/components/governance/pqc-state-proof-panel';
import {
  exportGovernanceAuditBundle,
  getGovernanceBudgetCommitments,
  getGovernanceOverview,
  provisionGovernanceBudget,
  verifyGovernanceAuditBundle,
} from '@/app/actions/governance';
import type {
  GovernanceBudgetCommitment,
  OfflineBundleVerificationResult,
  ProvisionBudgetResult,
} from '@/lib/governance-types';

function shortHash(hash: string | null): string {
  if (!hash) return '—';
  return hash.length > 20 ? `${hash.slice(0, 12)}…${hash.slice(-8)}` : hash;
}

function defaultWindow(): { validFrom: string; expiresAt: string } {
  const now = new Date();
  const nextYear = new Date(now.getTime() + 365 * 24 * 60 * 60 * 1000);
  return {
    validFrom: now.toISOString(),
    expiresAt: nextYear.toISOString(),
  };
}

export default function GovernanceClient() {
  const {
    data: overview,
    isLoading,
    error,
    refetch,
  } = useEmbeddedData(() => getGovernanceOverview());

  // Offline audit bundle export & verification state
  const [bundleInput, setBundleInput] = useState('');
  const [exporting, setExporting] = useState(false);
  const [verifying, setVerifying] = useState(false);
  const [verifyResult, setVerifyResult] = useState<OfflineBundleVerificationResult | null>(null);
  const [auditError, setAuditError] = useState<string | null>(null);

  // Selected budget commitments inspection
  const [selectedBudgetId, setSelectedBudgetId] = useState<string | null>(null);
  const [commitments, setCommitments] = useState<GovernanceBudgetCommitment[]>([]);
  const [loadingCommitments, setLoadingCommitments] = useState(false);

  // Preview-first budget provisioning form
  const initialWindow = defaultWindow();
  const [budgetId, setBudgetId] = useState('');
  const [principalId, setPrincipalId] = useState('');
  const [tenantId, setTenantId] = useState('');
  const [storeId, setStoreId] = useState('');
  const [amount, setAmount] = useState('500.00');
  const [currency, setCurrency] = useState('USD');
  const [validFrom, setValidFrom] = useState(initialWindow.validFrom);
  const [expiresAt, setExpiresAt] = useState(initialWindow.expiresAt);
  const [preview, setPreview] = useState<ProvisionBudgetResult | null>(null);
  const [confirmBudgetId, setConfirmBudgetId] = useState('');
  const [busyProvision, setBusyProvision] = useState(false);
  const [provisionError, setProvisionError] = useState<string | null>(null);
  const [appliedBanner, setAppliedBanner] = useState<string | null>(null);

  const handleExportBundle = async () => {
    setExporting(true);
    setAuditError(null);
    try {
      const json = await exportGovernanceAuditBundle();
      setBundleInput(json);
      setVerifyResult(null);
    } catch (err) {
      setAuditError(err instanceof Error ? err.message : 'Failed to export audit bundle');
    } finally {
      setExporting(false);
    }
  };

  const handleVerifyOffline = async () => {
    if (!bundleInput.trim()) return;
    setVerifying(true);
    setAuditError(null);
    try {
      const result = await verifyGovernanceAuditBundle(bundleInput);
      setVerifyResult(result);
    } catch (err) {
      setAuditError(err instanceof Error ? err.message : 'Failed to verify audit bundle');
    } finally {
      setVerifying(false);
    }
  };

  const handleInspectCommitments = async (id: string) => {
    setSelectedBudgetId(id);
    setLoadingCommitments(true);
    try {
      const rows = await getGovernanceBudgetCommitments(id, 50);
      setCommitments(rows);
    } catch {
      setCommitments([]);
    } finally {
      setLoadingCommitments(false);
    }
  };

  const handlePreviewBudget = async () => {
    setBusyProvision(true);
    setProvisionError(null);
    setAppliedBanner(null);
    setConfirmBudgetId('');
    try {
      const result = await provisionGovernanceBudget({
        budgetId,
        principalId,
        tenantId: tenantId || undefined,
        storeId: storeId || undefined,
        amount,
        currency,
        validFrom,
        expiresAt,
        apply: false,
      });
      setPreview(result);
    } catch (err) {
      setPreview(null);
      setProvisionError(err instanceof Error ? err.message : 'Budget preview failed');
    } finally {
      setBusyProvision(false);
    }
  };

  const handleApplyBudget = async () => {
    if (!preview || confirmBudgetId.trim() !== preview.budget.budgetId) return;
    setBusyProvision(true);
    setProvisionError(null);
    try {
      const result = await provisionGovernanceBudget({
        budgetId: preview.budget.budgetId,
        principalId: preview.budget.principalId,
        tenantId: preview.budget.tenantId ?? undefined,
        storeId: preview.budget.storeId ?? undefined,
        amount: preview.budget.limitAmount,
        currency: preview.budget.currency,
        validFrom: preview.budget.validFrom,
        expiresAt: preview.budget.expiresAt,
        apply: true,
      });
      setAppliedBanner(
        `Provisioned immutable budget ${result.budget.budgetId} (${result.budget.limitAmount} ${result.budget.currency}) by ${result.actor}.`,
      );
      setPreview(null);
      setConfirmBudgetId('');
      setBudgetId('');
      setPrincipalId('');
      await refetch();
    } catch (err) {
      setProvisionError(err instanceof Error ? err.message : 'Budget provisioning failed');
    } finally {
      setBusyProvision(false);
    }
  };

  if (isLoading && !overview) {
    return (
      <div className="p-6">
        <div className="h-32 animate-pulse rounded-lg bg-ds-muted" />
      </div>
    );
  }

  if (error || !overview) {
    return (
      <div className="p-6">
        <Card>
          <CardContent className="p-6">
            <p className="text-sm text-ds-status-error">
              {error ? String(error) : 'Unable to load governance control plane.'}
            </p>
          </CardContent>
        </Card>
      </div>
    );
  }

  const auditValid = overview.audit?.valid ?? false;

  return (
    <div className="space-y-6 p-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-semibold tracking-tight">
            <ShieldCheckIcon className="h-6 w-6 text-ds-primary" aria-hidden="true" />
            Governance &amp; Economic Budgets
          </h1>
          <p className="mt-1 text-sm text-ds-muted-foreground">
            Cryptographic receipt audit chain, offline tamper-detecting verifier, engine RED
            telemetry, and immutable monetary budgets for autonomous agents.
          </p>
        </div>
        <Button variant="secondary" size="sm" onClick={() => void refetch()}>
          <ArrowPathIcon className="mr-1.5 h-4 w-4" aria-hidden="true" />
          Refresh
        </Button>
      </div>

      {overview.warning && (
        <div className="flex items-start gap-2 rounded-lg border border-ds-status-warn/40 bg-ds-status-warn/10 p-3 text-sm">
          <ExclamationTriangleIcon className="mt-0.5 h-4 w-4 shrink-0 text-ds-status-warn" />
          <span>{overview.warning}</span>
        </div>
      )}

      {/* Engine Telemetry Strip */}
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <Card>
          <CardContent className="p-4">
            <p className="text-xs font-medium uppercase text-ds-muted-foreground">Engine Backend</p>
            <div className="mt-2 flex items-center justify-between">
              <span className="font-mono text-lg font-semibold uppercase">
                {overview.engine.backend}
              </span>
              <Badge variant={overview.engine.healthy ? 'success' : 'danger'}>
                {overview.engine.healthy ? 'Healthy' : 'Degraded'}
              </Badge>
            </div>
            <p className="mt-1 text-xs text-ds-muted-foreground">
              DB reachable: {overview.engine.databaseReachable ? 'yes' : 'no'}
            </p>
          </CardContent>
        </Card>

        <Card>
          <CardContent className="p-4">
            <p className="text-xs font-medium uppercase text-ds-muted-foreground">
              Receipt Audit Chain
            </p>
            <div className="mt-2 flex items-center justify-between">
              <span className="font-mono text-lg font-semibold">
                {overview.audit?.entries ?? 0} sealed
              </span>
              <Badge variant={auditValid ? 'success' : 'danger'}>
                {auditValid ? 'Verified' : 'Broken'}
              </Badge>
            </div>
            <p className="mt-1 font-mono text-xs text-ds-muted-foreground">
              Head: {shortHash(overview.audit?.headHash ?? null)}
            </p>
          </CardContent>
        </Card>

        <Card>
          <CardContent className="p-4">
            <p className="text-xs font-medium uppercase text-ds-muted-foreground">
              Policy Enforcement
            </p>
            <div className="mt-2 flex items-baseline gap-2">
              <span className="font-mono text-lg font-semibold">
                {overview.engine.policyEvaluations}
              </span>
              <span className="text-xs text-ds-muted-foreground">evaluations</span>
            </div>
            <p className="mt-1 text-xs text-ds-muted-foreground">
              Denials: <span className="font-mono">{overview.engine.policyDenials}</span>
            </p>
          </CardContent>
        </Card>

        <Card>
          <CardContent className="p-4">
            <p className="text-xs font-medium uppercase text-ds-muted-foreground">
              RED Latency &amp; Errors
            </p>
            <div className="mt-2 flex items-baseline gap-2">
              <span className="font-mono text-lg font-semibold">
                {overview.engine.p95Ms.toFixed(1)} ms
              </span>
              <span className="text-xs text-ds-muted-foreground">p95</span>
            </div>
            <p className="mt-1 text-xs text-ds-muted-foreground">
              {overview.engine.requests} reqs · {overview.engine.errors} errors
            </p>
          </CardContent>
        </Card>
      </div>

      {/* Cryptographic Audit Chain & Offline Verifier */}
      <Card>
        <CardContent className="space-y-4 p-5">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h2 className="text-base font-semibold">
                Cryptographic Receipt Audit Chain &amp; Offline Verifier
              </h2>
              <p className="text-xs text-ds-muted-foreground">
                Export a self-contained JCS/SHA-256 audit bundle and verify chain integrity offline
                without a database handle.
              </p>
            </div>
            <Button
              variant="secondary"
              size="sm"
              disabled={!overview.supported || exporting}
              onClick={() => void handleExportBundle()}
            >
              <DocumentArrowDownIcon className="mr-1.5 h-4 w-4" aria-hidden="true" />
              {exporting ? 'Exporting…' : 'Export portable bundle'}
            </Button>
          </div>

          {overview.checkpoint && (
            <div className="grid gap-3 rounded-lg border border-ds-border bg-ds-muted/30 p-3 text-xs sm:grid-cols-3">
              <div>
                <span className="text-ds-muted-foreground">Algorithm</span>
                <p className="font-mono font-medium">{overview.checkpoint.algorithm}</p>
              </div>
              <div>
                <span className="text-ds-muted-foreground">Checkpoint Hash</span>
                <p className="font-mono font-medium">
                  {shortHash(overview.checkpoint.checkpointHash)}
                </p>
              </div>
              <div>
                <span className="text-ds-muted-foreground">Generated At</span>
                <p className="font-mono font-medium">{overview.checkpoint.generatedAt}</p>
              </div>
            </div>
          )}

          <div className="space-y-2">
            <label
              htmlFor="offline-audit-bundle-json"
              className="block text-xs font-medium text-ds-muted-foreground"
            >
              Portable Audit Bundle JSON (exported or pasted for offline verification)
            </label>
            <textarea
              id="offline-audit-bundle-json"
              rows={5}
              value={bundleInput}
              onChange={(event) => setBundleInput(event.target.value)}
              placeholder='Paste a KernelAuditBundle JSON document or click "Export portable bundle"...'
              className="w-full rounded-lg border border-ds-border bg-ds-background p-2.5 font-mono text-xs"
            />
            <div className="flex items-center gap-3">
              <Button
                size="sm"
                disabled={!bundleInput.trim() || verifying}
                onClick={() => void handleVerifyOffline()}
              >
                {verifying ? 'Verifying…' : 'Verify bundle offline'}
              </Button>
              {auditError && <span className="text-xs text-ds-status-error">{auditError}</span>}
            </div>
          </div>

          {verifyResult && (
            <div
              role="status"
              className="rounded-lg border border-ds-border bg-ds-muted/20 p-3 text-xs"
            >
              <div className="flex items-center gap-2">
                <Badge variant={verifyResult.valid ? 'success' : 'danger'}>
                  {verifyResult.valid ? 'Bundle Valid' : 'Tamper / Integrity Failure'}
                </Badge>
                <span className="font-mono">
                  {verifyResult.entries} entries · head {shortHash(verifyResult.headHash)}
                </span>
              </div>
              {verifyResult.firstInvalidSequence !== null && (
                <p className="mt-1 text-ds-status-error">
                  First invalid sequence: #{verifyResult.firstInvalidSequence}
                </p>
              )}
              {verifyResult.error && (
                <p className="mt-1 text-ds-status-error">{verifyResult.error}</p>
              )}
            </div>
          )}
        </CardContent>
      </Card>

      {/* CNSA 2.0 Post-Quantum State Proofs & Quorum Verifier */}
      <PqcStateProofPanel />

      {/* Durable Economic Budgets Table */}
      <Card>
        <CardContent className="space-y-4 p-5">
          <div>
            <h2 className="text-base font-semibold">Durable Economic Budgets</h2>
            <p className="text-xs text-ds-muted-foreground">
              Operator-provisioned exact-decimal spend ceilings enforced atomically inside governed
              kernel transactions.
            </p>
          </div>

          {overview.budgets.length === 0 ? (
            <p className="text-sm text-ds-muted-foreground">
              No durable economic budgets provisioned yet.
            </p>
          ) : (
            <div className="overflow-x-auto">
              <table className="min-w-full text-sm">
                <thead>
                  <tr className="border-b border-ds-border text-left text-xs text-ds-muted-foreground">
                    <th className="py-2 pr-4 font-medium">Budget ID</th>
                    <th className="py-2 pr-4 font-medium">Principal</th>
                    <th className="py-2 pr-4 text-right font-medium">Limit</th>
                    <th className="py-2 pr-4 text-right font-medium">Committed</th>
                    <th className="py-2 pr-4 text-right font-medium">Available</th>
                    <th className="py-2 pr-4 font-medium">Expires</th>
                    <th className="py-2 font-medium">Commitments</th>
                  </tr>
                </thead>
                <tbody>
                  {overview.budgets.map((budget) => (
                    <tr key={budget.budgetId} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4 font-mono text-xs">{budget.budgetId}</td>
                      <td className="py-2 pr-4 font-mono text-xs">{budget.principalId}</td>
                      <td className="py-2 pr-4 text-right font-mono">
                        {budget.limitAmount} {budget.currency}
                      </td>
                      <td className="py-2 pr-4 text-right font-mono">
                        {budget.committedAmount} {budget.currency}
                      </td>
                      <td className="py-2 pr-4 text-right font-mono font-semibold">
                        {budget.availableAmount} {budget.currency}
                      </td>
                      <td className="py-2 pr-4 font-mono text-xs">
                        {budget.expiresAt.slice(0, 10)}
                      </td>
                      <td className="py-2">
                        <Button
                          variant="secondary"
                          size="sm"
                          onClick={() => void handleInspectCommitments(budget.budgetId)}
                        >
                          Inspect debits
                        </Button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          {selectedBudgetId && (
            <div className="rounded-lg border border-ds-border bg-ds-muted/20 p-4">
              <h3 className="text-xs font-semibold uppercase text-ds-muted-foreground">
                Immutable Commitments · {selectedBudgetId}
              </h3>
              {loadingCommitments ? (
                <p className="mt-2 text-xs text-ds-muted-foreground">Loading commitments…</p>
              ) : commitments.length === 0 ? (
                <p className="mt-2 text-xs text-ds-muted-foreground">
                  No commitments recorded against this budget yet.
                </p>
              ) : (
                <table className="mt-2 min-w-full text-xs">
                  <thead>
                    <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                      <th className="py-1.5 pr-4">Command ID</th>
                      <th className="py-1.5 pr-4">Idempotency Key</th>
                      <th className="py-1.5 pr-4 text-right">Amount</th>
                      <th className="py-1.5">Recorded At</th>
                    </tr>
                  </thead>
                  <tbody>
                    {commitments.map((item) => (
                      <tr key={item.commandId} className="border-b border-ds-border/40">
                        <td className="py-1.5 pr-4 font-mono">{item.commandId}</td>
                        <td className="py-1.5 pr-4 font-mono">{item.idempotencyKey}</td>
                        <td className="py-1.5 pr-4 text-right font-mono">
                          {item.amount} {item.currency}
                        </td>
                        <td className="py-1.5 font-mono">{item.createdAt}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </div>
          )}
        </CardContent>
      </Card>

      {/* Preview-First Budget Provisioning */}
      <Card>
        <CardContent className="space-y-4 p-5">
          <div>
            <h2 className="text-base font-semibold">
              Provision Immutable Economic Budget (Preview-First)
            </h2>
            <p className="text-xs text-ds-muted-foreground">
              Budgets are immutable once provisioned and require an administrator role. Preview the
              exact decimal ceiling first, then confirm by typing the budget ID.
            </p>
          </div>

          {appliedBanner && (
            <div
              role="status"
              className="rounded-lg border border-ds-status-ok/40 bg-ds-status-ok/10 p-3 text-xs text-ds-status-ok"
            >
              {appliedBanner}
            </div>
          )}

          {provisionError && (
            <div
              role="alert"
              className="rounded-lg border border-ds-status-error/40 bg-ds-status-error/10 p-3 text-xs text-ds-status-error"
            >
              {provisionError}
            </div>
          )}

          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <label className="block text-xs">
              <span className="text-ds-muted-foreground">Budget ID</span>
              <input
                type="text"
                value={budgetId}
                onChange={(e) => setBudgetId(e.target.value)}
                placeholder="budget:agent:q4-2026"
                className="mt-1 w-full rounded-md border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
            </label>
            <label className="block text-xs">
              <span className="text-ds-muted-foreground">Principal ID</span>
              <input
                type="text"
                value={principalId}
                onChange={(e) => setPrincipalId(e.target.value)}
                placeholder="agent:buyer-prod"
                className="mt-1 w-full rounded-md border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
            </label>
            <label className="block text-xs">
              <span className="text-ds-muted-foreground">Exact Decimal Limit</span>
              <input
                type="text"
                value={amount}
                onChange={(e) => setAmount(e.target.value)}
                placeholder="500.00"
                className="mt-1 w-full rounded-md border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
            </label>
            <label className="block text-xs">
              <span className="text-ds-muted-foreground">ISO Currency</span>
              <input
                type="text"
                value={currency}
                onChange={(e) => setCurrency(e.target.value)}
                placeholder="USD"
                className="mt-1 w-full rounded-md border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs uppercase"
              />
            </label>
            <label className="block text-xs">
              <span className="text-ds-muted-foreground">Tenant Scope (optional)</span>
              <input
                type="text"
                value={tenantId}
                onChange={(e) => setTenantId(e.target.value)}
                placeholder="tenant:prod"
                className="mt-1 w-full rounded-md border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
            </label>
            <label className="block text-xs">
              <span className="text-ds-muted-foreground">Store Scope (optional)</span>
              <input
                type="text"
                value={storeId}
                onChange={(e) => setStoreId(e.target.value)}
                placeholder="store:flagship"
                className="mt-1 w-full rounded-md border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
            </label>
            <label className="block text-xs">
              <span className="text-ds-muted-foreground">Valid From (ISO-8601)</span>
              <input
                type="text"
                value={validFrom}
                onChange={(e) => setValidFrom(e.target.value)}
                className="mt-1 w-full rounded-md border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
            </label>
            <label className="block text-xs">
              <span className="text-ds-muted-foreground">Expires At (ISO-8601)</span>
              <input
                type="text"
                value={expiresAt}
                onChange={(e) => setExpiresAt(e.target.value)}
                className="mt-1 w-full rounded-md border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
            </label>
          </div>

          <div className="flex items-center gap-3">
            <Button
              variant="secondary"
              size="sm"
              disabled={busyProvision}
              onClick={() => void handlePreviewBudget()}
            >
              Preview budget
            </Button>
          </div>

          {preview && (
            <div className="space-y-3 rounded-lg border border-ds-primary/40 bg-ds-primary/5 p-4 text-xs">
              <div className="flex items-center gap-2">
                <Badge variant="accent">Preview Only — Not Persisted</Badge>
                <span className="font-mono">
                  {preview.budget.budgetId} · {preview.budget.limitAmount} {preview.budget.currency}{' '}
                  for {preview.budget.principalId}
                </span>
              </div>
              {preview.warnings.length > 0 && (
                <ul className="list-disc pl-4 text-ds-status-warn">
                  {preview.warnings.map((warning) => (
                    <li key={warning}>{warning}</li>
                  ))}
                </ul>
              )}
              <div className="flex flex-wrap items-end gap-3">
                <label className="block text-xs">
                  <span className="text-ds-muted-foreground">
                    Type <code className="font-mono">{preview.budget.budgetId}</code> to confirm
                  </span>
                  <input
                    type="text"
                    aria-label="Confirm budget ID"
                    value={confirmBudgetId}
                    onChange={(e) => setConfirmBudgetId(e.target.value)}
                    className="mt-1 w-64 rounded-md border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
                  />
                </label>
                <Button
                  size="sm"
                  disabled={busyProvision || confirmBudgetId.trim() !== preview.budget.budgetId}
                  onClick={() => void handleApplyBudget()}
                >
                  Confirm &amp; provision budget
                </Button>
              </div>
            </div>
          )}
        </CardContent>
      </Card>
      {/* Multi-Agent Approval Queue & Durable Outbox Control Plane */}
      <ApprovalOutboxPanel />
    </div>
  );
}
