'use server';

/**
 * Governance Control Plane server actions:
 * - Engine health & RED telemetry
 * - Cryptographic receipt audit chain inspection, portable export & offline verification
 * - Durable exact-decimal economic budgets & immutable commitments
 *
 * Security invariants:
 * - Every exported action enforces `requireAdminSession()`.
 * - Provisioning a durable monetary budget additionally enforces
 *   `requireFinanceActor()` (administrator/owner identity resolved from the
 *   identity service, never form fields) and is preview-by-default (`apply !== true`).
 * - Money amounts are validated as exact positive base-10 decimal strings.
 */

import { governanceApi } from '@/lib/embedded';
import { isPositiveDecimal } from '@/lib/finance/decimal';
import {
  getGovernancePqcPosture,
  parseSecurityPolicy,
  verifyCnsa2PayloadOfflineAdmin,
  verifyPqFinalityOfflineAdmin,
  verifySignedCheckpointOfflineAdmin,
  verifyStateProofOfflineAdmin,
} from '@/lib/governance-pqc';
import type {
  AnchorPqFinalityInput,
  AnchorPqFinalityOutput,
  Cnsa2PayloadVerificationOutput,
  DecideGovernanceApprovalInput,
  DecideGovernanceApprovalResult,
  GovernanceApprovalEvidence,
  GovernanceApprovalRequest,
  GovernanceApprovalStatus,
  GovernanceBudgetCommitment,
  GovernanceBudgetSummary,
  GovernanceOutboxEvent,
  GovernanceOutboxHealth,
  GovernanceOverview,
  GovernancePqcPosture,
  OfflineBundleVerificationResult,
  PqFinalityTimelineSummary,
  PqFinalityVerificationOutput,
  ProvisionBudgetInput,
  ProvisionBudgetResult,
  RedriveOutboxDeadLetterInput,
  RedriveOutboxDeadLetterResult,
  SignedCheckpointVerificationOutput,
  StateProofVerificationOutput,
  VerifyCnsa2PayloadInput,
  VerifyPqFinalityInput,
  VerifySignedCheckpointInput,
  VerifyStateProofInput,
} from '@/lib/governance-types';
import { getServiceSessionToken, requireAdminSession } from '@/lib/shared/auth-session';
import { AppError } from '@/lib/shared/errors';
import { requireFinanceActor } from '@/lib/shared/finance-actor';
import { getServerStateSetApiUrl } from '@/lib/stateset-api-url';

const ISO_CURRENCY = /^[A-Z]{3}$/;

function requireNonEmpty(value: string, label: string): string {
  if (typeof value !== 'string' || value.trim().length === 0) {
    throw AppError.validationError(`${label} is required`);
  }
  return value.trim();
}

function parseIsoTimestamp(value: string, label: string): string {
  const trimmed = requireNonEmpty(value, label);
  const parsed = Date.parse(trimmed);
  if (Number.isNaN(parsed)) {
    throw AppError.validationError(`${label} must be a valid RFC3339 / ISO-8601 timestamp`);
  }
  return new Date(parsed).toISOString();
}

export async function getGovernanceOverview(): Promise<GovernanceOverview> {
  await requireAdminSession();
  return governanceApi.getOverview();
}

export async function exportGovernanceAuditBundle(): Promise<string> {
  await requireAdminSession();
  return governanceApi.exportAuditBundle();
}

export async function verifyGovernanceAuditBundle(
  bundleJson: string,
): Promise<OfflineBundleVerificationResult> {
  await requireAdminSession();
  const payload = requireNonEmpty(bundleJson, 'bundleJson');
  return governanceApi.verifyAuditBundleOffline(payload);
}

export async function getGovernancePqcPostureAction(): Promise<GovernancePqcPosture> {
  await requireAdminSession();
  return getGovernancePqcPosture();
}

export async function exportGovernanceStateProof(storeId?: string): Promise<string> {
  await requireAdminSession();
  const normalizedStoreId = storeId?.trim() || undefined;
  return governanceApi.exportStateProof(normalizedStoreId);
}

export async function verifyGovernanceStateProof(
  input: VerifyStateProofInput,
): Promise<StateProofVerificationOutput> {
  await requireAdminSession();
  const documentJson = requireNonEmpty(input.documentJson, 'documentJson');
  const posture = getGovernancePqcPosture();
  const resolvedPolicy = input.securityPolicy
    ? parseSecurityPolicy(input.securityPolicy)
    : posture.defaultPolicy;
  if (!resolvedPolicy) {
    throw AppError.validationError(
      'securityPolicy must be legacy_compatible, post_quantum_required, or cnsa2_strict',
    );
  }
  if (
    input.requiredThreshold !== undefined &&
    (!Number.isInteger(input.requiredThreshold) || input.requiredThreshold < 1)
  ) {
    throw AppError.validationError('requiredThreshold must be a positive integer');
  }
  return verifyStateProofOfflineAdmin({
    documentJson,
    trustedKeysJson: input.trustedKeysJson?.trim() || undefined,
    requiredThreshold: input.requiredThreshold,
    securityPolicy: resolvedPolicy,
  });
}

export async function verifyGovernanceSignedCheckpoint(
  input: VerifySignedCheckpointInput,
): Promise<SignedCheckpointVerificationOutput> {
  await requireAdminSession();
  const signedCheckpointJson = requireNonEmpty(input.signedCheckpointJson, 'signedCheckpointJson');
  const registryJson = requireNonEmpty(input.registryJson, 'registryJson');
  const requiredSigner = requireNonEmpty(input.requiredSigner, 'requiredSigner');
  const posture = getGovernancePqcPosture();
  const resolvedPolicy = input.securityPolicy
    ? parseSecurityPolicy(input.securityPolicy)
    : posture.defaultPolicy;
  if (!resolvedPolicy) {
    throw AppError.validationError(
      'securityPolicy must be legacy_compatible, post_quantum_required, or cnsa2_strict',
    );
  }
  const verifyAt = input.verifyAt?.trim()
    ? parseIsoTimestamp(input.verifyAt, 'verifyAt')
    : undefined;
  return verifySignedCheckpointOfflineAdmin({
    signedCheckpointJson,
    registryJson,
    requiredSigner,
    verifyAt,
    securityPolicy: resolvedPolicy,
  });
}

export async function verifyGovernancePqFinality(
  input: VerifyPqFinalityInput,
): Promise<PqFinalityVerificationOutput> {
  await requireAdminSession();
  const checkpointJson = requireNonEmpty(input.checkpointJson, 'checkpointJson');
  return verifyPqFinalityOfflineAdmin({
    checkpointJson,
    policyJson: input.policyJson?.trim() || undefined,
    enforceStrictDualFamily: input.enforceStrictDualFamily,
  });
}

export async function verifyGovernanceCnsa2Payload(
  input: VerifyCnsa2PayloadInput,
): Promise<Cnsa2PayloadVerificationOutput> {
  await requireAdminSession();
  const documentJson = requireNonEmpty(input.documentJson, 'documentJson');
  if (
    input.recipientKid !== undefined &&
    (!Number.isInteger(input.recipientKid) || input.recipientKid < 0)
  ) {
    throw AppError.validationError('recipientKid must be a non-negative integer');
  }
  return verifyCnsa2PayloadOfflineAdmin({
    documentJson,
    seedHex: input.seedHex?.trim() || undefined,
    recipientKid: input.recipientKid,
  });
}

export async function listGovernancePqFinalityCheckpoints(
  limit = 100,
): Promise<PqFinalityTimelineSummary> {
  await requireAdminSession();
  const bounded = Number.isInteger(limit) && limit > 0 ? Math.min(limit, 500) : 100;
  return governanceApi.listPqFinalityCheckpoints(bounded);
}

/**
 * Verify and optionally durably anchor a dual-family PQ hard-finality checkpoint
 * (`VES_PQ_FINALITY_SHA384_V1`).
 *
 * Preview-by-default unless `input.apply === true`. Applying requires an
 * administrator/finance actor identity resolved server-side.
 */
export async function anchorGovernancePqFinalityCheckpoint(
  input: AnchorPqFinalityInput,
): Promise<AnchorPqFinalityOutput> {
  await requireAdminSession();
  const checkpointJson = requireNonEmpty(input.checkpointJson, 'checkpointJson');
  const policyJson = input.policyJson?.trim() || undefined;
  const posture = getGovernancePqcPosture();
  const enforceStrictDualFamily = input.enforceStrictDualFamily ?? posture.strictMode;

  if (input.apply !== true) {
    const verification = await verifyPqFinalityOfflineAdmin({
      checkpointJson,
      policyJson,
      enforceStrictDualFamily,
    });
    return {
      mode: 'preview',
      anchored: false,
      idempotentReplay: false,
      verification,
      record: null,
    };
  }

  await requireFinanceActor();
  const result = await governanceApi.anchorPqFinalityCheckpoint({
    checkpointJson,
    policyJson,
    enforceStrictDualFamily,
  });
  return {
    mode: 'applied',
    anchored: result.anchored,
    idempotentReplay: result.idempotentReplay,
    verification: result.verification,
    record: result.record,
  };
}

export async function getGovernanceBudgetCommitments(
  budgetId: string,
  limit = 50,
): Promise<GovernanceBudgetCommitment[]> {
  await requireAdminSession();
  const normalizedId = requireNonEmpty(budgetId, 'budgetId');
  const boundedLimit = Number.isInteger(limit) && limit > 0 ? Math.min(limit, 250) : 50;
  return governanceApi.listBudgetCommitments(normalizedId, boundedLimit);
}

/**
 * Preview or apply an immutable durable economic budget.
 *
 * Preview-by-default: unless `input.apply === true`, validates every field and
 * returns the exact budget that would be persisted without mutating the store.
 */
export async function provisionGovernanceBudget(
  input: ProvisionBudgetInput,
): Promise<ProvisionBudgetResult> {
  await requireAdminSession();
  const actor = await requireFinanceActor();

  const budgetId = requireNonEmpty(input.budgetId, 'budgetId');
  const principalId = requireNonEmpty(input.principalId, 'principalId');
  const amount = requireNonEmpty(input.amount, 'amount');
  const currency = requireNonEmpty(input.currency, 'currency').toUpperCase();
  const validFrom = parseIsoTimestamp(input.validFrom, 'validFrom');
  const expiresAt = parseIsoTimestamp(input.expiresAt, 'expiresAt');

  if (!ISO_CURRENCY.test(currency)) {
    throw AppError.validationError('currency must be a 3-letter ISO 4217 code (e.g. USD)');
  }

  let positive = false;
  try {
    positive = isPositiveDecimal(amount);
  } catch {
    positive = false;
  }
  if (!positive) {
    throw AppError.validationError('amount must be a positive exact base-10 decimal string');
  }

  if (Date.parse(expiresAt) <= Date.parse(validFrom)) {
    throw AppError.validationError('expiresAt must be strictly after validFrom');
  }

  const tenantId = input.tenantId?.trim() || undefined;
  const storeId = input.storeId?.trim() || undefined;

  const warnings: string[] = [];
  if (!tenantId && !storeId) {
    warnings.push(
      'No tenantId or storeId scope set; budget applies across all stores for this principal.',
    );
  }

  const previewSummary: GovernanceBudgetSummary = {
    budgetId,
    principalId,
    tenantId: tenantId ?? null,
    storeId: storeId ?? null,
    currency,
    limitAmount: amount,
    committedAmount: '0',
    availableAmount: amount,
    validFrom,
    expiresAt,
  };

  if (input.apply !== true) {
    return {
      mode: 'preview',
      actor,
      budget: previewSummary,
      warnings,
    };
  }

  const persisted = await governanceApi.provisionBudget({
    budgetId,
    principalId,
    tenantId,
    storeId,
    amount,
    currency,
    validFrom,
    expiresAt,
  });

  return {
    mode: 'applied',
    actor,
    budget: persisted,
    warnings,
  };
}

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const VALID_APPROVAL_STATUSES = new Set<GovernanceApprovalStatus>([
  'pending',
  'approved',
  'denied',
  'expired',
  'cancelled',
]);

async function callKernelHttpApi<T>(
  path: string,
  options: { method?: 'GET' | 'POST'; body?: unknown } = {},
): Promise<T> {
  const baseUrl = getServerStateSetApiUrl().replace(/\/+$/, '');
  const token = getServiceSessionToken();
  const headers: Record<string, string> = {
    Accept: 'application/json',
  };
  if (token) {
    headers.Authorization = `Bearer ${token}`;
  }
  if (options.body !== undefined) {
    headers['Content-Type'] = 'application/json';
  }
  const response = await fetch(`${baseUrl}${path}`, {
    method: options.method ?? 'GET',
    headers,
    body: options.body !== undefined ? JSON.stringify(options.body) : undefined,
    cache: 'no-store',
    redirect: 'error',
  });
  const payload = (await response.json().catch(() => ({}))) as Record<string, unknown>;
  if (!response.ok) {
    const message =
      typeof payload.message === 'string'
        ? payload.message
        : typeof payload.error === 'string'
          ? payload.error
          : `Kernel control-plane request failed (${response.status})`;
    throw new AppError(message, response.status, 'KERNEL_HTTP_ERROR');
  }
  return payload as T;
}

function mapApprovalRow(raw: Record<string, unknown>): GovernanceApprovalRequest {
  const amountRaw = raw.amount as { amount?: string; currency?: string } | null | undefined;
  return {
    id: String(raw.id ?? ''),
    commandType: String(raw.command_type ?? ''),
    idempotencyKey: String(raw.idempotency_key ?? ''),
    requestedBy: String(raw.requested_by ?? ''),
    tenantId: typeof raw.tenant_id === 'string' ? raw.tenant_id : null,
    storeId: typeof raw.store_id === 'string' ? raw.store_id : null,
    scope: String(raw.scope ?? ''),
    reason: typeof raw.reason === 'string' ? raw.reason : null,
    amount:
      amountRaw && typeof amountRaw.amount === 'string' && typeof amountRaw.currency === 'string'
        ? { amount: amountRaw.amount, currency: amountRaw.currency }
        : null,
    payloadSummary:
      raw.payload_summary && typeof raw.payload_summary === 'object'
        ? (raw.payload_summary as Record<string, unknown>)
        : {},
    status: (typeof raw.status === 'string' ? raw.status : 'pending') as GovernanceApprovalStatus,
    decidedBy: typeof raw.decided_by === 'string' ? raw.decided_by : null,
    decisionNote: typeof raw.decision_note === 'string' ? raw.decision_note : null,
    decidedAt: typeof raw.decided_at === 'string' ? raw.decided_at : null,
    expiresAt: typeof raw.expires_at === 'string' ? raw.expires_at : null,
    createdAt: String(raw.created_at ?? ''),
    updatedAt: String(raw.updated_at ?? ''),
  };
}

function mapApprovalEvidence(raw: unknown): GovernanceApprovalEvidence | null {
  if (!raw || typeof raw !== 'object') return null;
  const obj = raw as Record<string, unknown>;
  return {
    approvalId: String(obj.approval_id ?? ''),
    approvedBy: String(obj.approved_by ?? ''),
    scope: String(obj.scope ?? ''),
    tenantId: typeof obj.tenant_id === 'string' ? obj.tenant_id : null,
    storeId: typeof obj.store_id === 'string' ? obj.store_id : null,
    idempotencyKey: typeof obj.idempotency_key === 'string' ? obj.idempotency_key : null,
    approvedAt: String(obj.approved_at ?? ''),
    expiresAt: typeof obj.expires_at === 'string' ? obj.expires_at : null,
  };
}

export async function listGovernanceApprovals(
  options: { status?: GovernanceApprovalStatus; limit?: number } = {},
): Promise<GovernanceApprovalRequest[]> {
  await requireAdminSession();
  const params = new URLSearchParams();
  if (options.status) {
    if (!VALID_APPROVAL_STATUSES.has(options.status)) {
      throw AppError.validationError(`Invalid approval status '${options.status}'`);
    }
    params.set('status', options.status);
  }
  const bounded =
    Number.isInteger(options.limit) && (options.limit ?? 0) > 0
      ? Math.min(options.limit as number, 500)
      : 100;
  params.set('limit', String(bounded));

  const data = await callKernelHttpApi<{ approvals?: Array<Record<string, unknown>> }>(
    `/api/v1/kernel/approvals?${params.toString()}`,
  );
  return Array.isArray(data.approvals) ? data.approvals.map(mapApprovalRow) : [];
}

/**
 * Preview or apply an operator approval/denial against the persistent approval queue.
 *
 * Security invariants:
 * - Requires `requireAdminSession()` + `requireFinanceActor()`; `decided_by` is
 *   ALWAYS derived server-side from the authenticated operator identity.
 * - Preview-by-default unless `input.apply === true`.
 */
export async function decideGovernanceApproval(
  input: DecideGovernanceApprovalInput,
): Promise<DecideGovernanceApprovalResult> {
  await requireAdminSession();
  const actor = await requireFinanceActor();
  const id = requireNonEmpty(input.id, 'id');
  if (!UUID_RE.test(id)) {
    throw AppError.validationError('id must be a valid approval request UUID');
  }
  if (input.decision !== 'approve' && input.decision !== 'deny') {
    throw AppError.validationError("decision must be 'approve' or 'deny'");
  }
  const note = input.note?.trim() || undefined;

  if (input.apply !== true) {
    return {
      mode: 'preview',
      actor,
      decision: input.decision,
      approval: null,
      approvalEvidence: null,
    };
  }

  const endpoint =
    input.decision === 'approve'
      ? `/api/v1/kernel/approvals/${encodeURIComponent(id)}/approve`
      : `/api/v1/kernel/approvals/${encodeURIComponent(id)}/deny`;
  const data = await callKernelHttpApi<{
    approval?: Record<string, unknown>;
    approval_evidence?: unknown;
  }>(endpoint, {
    method: 'POST',
    body: {
      decided_by: actor,
      note,
    },
  });

  return {
    mode: 'applied',
    actor,
    decision: input.decision,
    approval: data.approval ? mapApprovalRow(data.approval) : null,
    approvalEvidence: mapApprovalEvidence(data.approval_evidence),
  };
}

export async function getGovernanceOutboxHealth(): Promise<GovernanceOutboxHealth> {
  await requireAdminSession();
  const data = await callKernelHttpApi<Record<string, unknown>>('/api/v1/kernel/outbox/health');
  return {
    ready: Number(data.ready ?? 0),
    leased: Number(data.leased ?? 0),
    delayed: Number(data.delayed ?? 0),
    deadLettered: Number(data.dead_lettered ?? 0),
    published: Number(data.published ?? 0),
    pendingTotal: Number(data.pending_total ?? 0),
  };
}

export async function listGovernanceOutboxDeadLetters(
  limit = 100,
): Promise<GovernanceOutboxEvent[]> {
  await requireAdminSession();
  const bounded = Number.isInteger(limit) && limit > 0 ? Math.min(limit, 500) : 100;
  const data = await callKernelHttpApi<{ dead_letters?: Array<Record<string, unknown>> }>(
    `/api/v1/kernel/outbox/dead-letters?limit=${bounded}`,
  );
  return Array.isArray(data.dead_letters)
    ? data.dead_letters.map((row) => ({
        id: String(row.id ?? ''),
        eventType: String(row.event_type ?? ''),
        aggregateType: String(row.aggregate_type ?? ''),
        aggregateId: String(row.aggregate_id ?? ''),
        attempts: Number(row.attempts ?? 0),
        lastError: typeof row.last_error === 'string' ? row.last_error : null,
        createdAt: String(row.created_at ?? ''),
        deadLetteredAt: typeof row.dead_lettered_at === 'string' ? row.dead_lettered_at : null,
        tier: String(row.tier ?? 'recorded'),
      }))
    : [];
}

export async function redriveGovernanceOutboxDeadLetter(
  input: RedriveOutboxDeadLetterInput,
): Promise<RedriveOutboxDeadLetterResult> {
  await requireAdminSession();
  const actor = await requireFinanceActor();
  const id = requireNonEmpty(input.id, 'id');
  if (!UUID_RE.test(id)) {
    throw AppError.validationError('id must be a valid outbox event UUID');
  }
  const resetAttempts = input.resetAttempts !== false;

  if (input.apply !== true) {
    return {
      mode: 'preview',
      actor,
      id,
      redriven: false,
      resetAttempts,
    };
  }

  const data = await callKernelHttpApi<{
    id?: string;
    redriven?: boolean;
    reset_attempts?: boolean;
  }>(`/api/v1/kernel/outbox/dead-letters/${encodeURIComponent(id)}/redrive`, {
    method: 'POST',
    body: { reset_attempts: resetAttempts },
  });
  return {
    mode: 'applied',
    actor,
    id: String(data.id ?? id),
    redriven: Boolean(data.redriven),
    resetAttempts: Boolean(data.reset_attempts ?? resetAttempts),
  };
}
