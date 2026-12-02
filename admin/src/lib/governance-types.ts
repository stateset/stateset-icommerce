/**
 * Shared TypeScript types for the Governance Control Plane (`/governance`):
 * - Engine health & RED telemetry
 * - Cryptographic receipt audit chain, checkpoints & offline bundle verifier
 * - Durable exact-decimal economic budgets & immutable commitments
 *
 * Money values are ALWAYS exact base-10 decimal strings — never floating point.
 */

export interface EngineTelemetrySnapshot {
  backend: string;
  healthy: boolean;
  databaseReachable: boolean;
  databaseError: string | null;
  checkedAt: string | null;
  ordersCreated: number;
  paymentsCompleted: number;
  cartsCreated: number;
  policyEvaluations: number;
  policyDenials: number;
  requests: number;
  errors: number;
  p95Ms: number;
  p99Ms: number;
}

export interface AuditVerificationResult {
  valid: boolean;
  entries: number;
  headHash: string | null;
  firstInvalidSequence: number | null;
}

export interface AuditCheckpointResult {
  contractVersion: string;
  algorithm: string;
  entries: number;
  headHash: string | null;
  generatedAt: string;
  checkpointHash: string;
}

export interface GovernanceBudgetSummary {
  budgetId: string;
  principalId: string;
  tenantId: string | null;
  storeId: string | null;
  currency: string;
  limitAmount: string;
  committedAmount: string;
  availableAmount: string;
  validFrom: string;
  expiresAt: string;
}

export interface GovernanceBudgetCommitment {
  commandId: string;
  idempotencyKey: string;
  budgetId: string;
  amount: string;
  currency: string;
  createdAt: string;
}

export interface GovernanceOverview {
  supported: boolean;
  engine: EngineTelemetrySnapshot;
  audit: AuditVerificationResult | null;
  checkpoint: AuditCheckpointResult | null;
  budgets: GovernanceBudgetSummary[];
  warning?: string;
}

export interface ProvisionBudgetInput {
  budgetId: string;
  principalId: string;
  tenantId?: string;
  storeId?: string;
  amount: string;
  currency: string;
  validFrom: string;
  expiresAt: string;
  /** Preview-by-default: must be explicitly `true` to persist the budget. */
  apply?: boolean;
}

export interface ProvisionBudgetResult {
  mode: 'preview' | 'applied';
  actor: string;
  budget: GovernanceBudgetSummary;
  warnings: string[];
}

export interface OfflineBundleVerificationResult {
  valid: boolean;
  entries: number;
  headHash: string | null;
  firstInvalidSequence: number | null;
  algorithm: string | null;
  error?: string;
}
