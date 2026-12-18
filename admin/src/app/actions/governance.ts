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
  GovernanceBudgetCommitment,
  GovernanceBudgetSummary,
  GovernanceOverview,
  GovernancePqcPosture,
  OfflineBundleVerificationResult,
  PqFinalityTimelineSummary,
  PqFinalityVerificationOutput,
  ProvisionBudgetInput,
  ProvisionBudgetResult,
  SignedCheckpointVerificationOutput,
  StateProofVerificationOutput,
  VerifyCnsa2PayloadInput,
  VerifyPqFinalityInput,
  VerifySignedCheckpointInput,
  VerifyStateProofInput,
} from '@/lib/governance-types';
import { requireAdminSession } from '@/lib/shared/auth-session';
import { AppError } from '@/lib/shared/errors';
import { requireFinanceActor } from '@/lib/shared/finance-actor';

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
    warnings.push('No tenantId or storeId scope set; budget applies across all stores for this principal.');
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
