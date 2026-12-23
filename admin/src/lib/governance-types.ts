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

export type StateProofSecurityPolicy =
  | 'legacy_compatible'
  | 'post_quantum_required'
  | 'cnsa2_strict';

export type PqcVerifierEngine = 'native' | 'wasm' | 'classical-only';

export interface GovernancePqcPosture {
  strictMode: boolean;
  defaultPolicy: StateProofSecurityPolicy;
  verifierEngine: PqcVerifierEngine;
  postQuantumAvailable: boolean;
  hashAlgorithm: 'sha384-jcs-v1';
  signatureSuites: string[];
  kemSuite: string;
}

export interface VerifyStateProofInput {
  /**
   * Unsigned `VerifiableStateProof`, `SignedStateProof` (or `{ signed_state_proof, public_key_hex }`),
   * or `QuorumSignedStateProof` (or `{ quorum_state_proof, trusted_pqc_keys, required_threshold }`).
   */
  documentJson: string;
  /**
   * Optional verifying key hex string, tagged `QuorumTrustedKey` JSON object, or
   * `{ signer_id: QuorumTrustedKey | hexString }` JSON map.
   */
  trustedKeysJson?: string;
  /** Required distinct trusted signers M for M-of-N quorum proofs. */
  requiredThreshold?: number;
  /** Signature enforcement policy (defaults to server CNSA 2.0 posture). */
  securityPolicy?: StateProofSecurityPolicy;
}

export interface StateProofVerificationOutput {
  mode: 'unsigned' | 'signed' | 'quorum';
  valid: boolean;
  securityPolicy: StateProofSecurityPolicy;
  verifierEngine: PqcVerifierEngine;
  storeId: string | null;
  hashAlgorithm: string | null;
  expectedRoot: string;
  actualRoot: string;
  signerId: string | null;
  threshold: number | null;
  validSigners: string[];
  errors: string[];
}

export interface VerifySignedCheckpointInput {
  /** Signed audit checkpoint JSON (or `{ signed_checkpoint }` envelope). */
  signedCheckpointJson: string;
  /** `PqcCheckpointKeyRegistry` JSON (or `{ keys }` / flat key map). */
  registryJson: string;
  /** Expected signer identity bound to the checkpoint and registry key. */
  requiredSigner: string;
  /** Optional RFC 3339 verification timestamp (defaults to current time). */
  verifyAt?: string;
  /** Signature enforcement policy (defaults to server CNSA 2.0 posture). */
  securityPolicy?: StateProofSecurityPolicy;
}

export interface SignedCheckpointVerificationOutput {
  valid: boolean;
  securityPolicy: StateProofSecurityPolicy;
  verifierEngine: PqcVerifierEngine;
  algorithm: string | null;
  signerId: string | null;
  keyId: string | null;
  checkpointHash: string | null;
  entries: number | null;
  error?: string;
}

export interface VerifyPqFinalityInput {
  /** `PqFinalityCheckpoint` JSON or `{ checkpoint, policy, expected_checkpoint_sha384? }` vector envelope. */
  checkpointJson: string;
  /** Optional `PqFinalityPolicy` JSON (auto-read from conformance vector envelope when omitted). */
  policyJson?: string;
  /** Optional override to require dual-family diversity (`module-lattice` + `hash-based`). */
  enforceStrictDualFamily?: boolean;
}

export interface PqFinalityVerificationOutput {
  finalized: boolean;
  verifierEngine: PqcVerifierEngine;
  checkpointSha384: string;
  epoch: number | null;
  startSequence: number | null;
  endSequence: number | null;
  quorumThreshold: number;
  requireDualFamily: boolean;
  verifiedWitnesses: string[];
  verifiedFamilies: Array<'module-lattice' | 'hash-based'>;
  rejectedAttestations: string[];
  errors: string[];
}

export interface AnchoredPqFinalityCheckpoint {
  epoch: number;
  tenantId: string;
  storeId: string;
  startSequence: number;
  endSequence: number;
  merkleRootSha384: string;
  previousCheckpointSha384: string | null;
  checkpointSha384: string;
  quorumThreshold: number;
  requireDualFamily: boolean;
  verifiedWitnesses: string[];
  verifiedFamilies: Array<'module-lattice' | 'hash-based'>;
  anchoredAt: string;
}

export interface PqFinalityTimelineSummary {
  finalizedEpoch: number | null;
  finalizedSequence: number;
  latestCheckpointSha384: string | null;
  total: number;
  checkpoints: AnchoredPqFinalityCheckpoint[];
}

export interface AnchorPqFinalityInput extends VerifyPqFinalityInput {
  /** Must be `true` to durably persist; omitted or `false` previews verification only. */
  apply?: boolean;
}

export interface AnchorPqFinalityOutput {
  mode: 'preview' | 'applied';
  anchored: boolean;
  idempotentReplay: boolean;
  verification: PqFinalityVerificationOutput;
  record: AnchoredPqFinalityCheckpoint | null;
}

export interface VerifyCnsa2PayloadInput {
  /** CNSA 2.0 encrypted payload (`payload_encrypted`) or conformance vector JSON. */
  documentJson: string;
  /** Optional 128-hex (64-byte) ML-KEM-1024 recipient seed for cryptographic decryption. */
  seedHex?: string;
  /** Optional recipient key id override. */
  recipientKid?: number;
}

export interface Cnsa2PayloadVerificationOutput {
  valid: boolean;
  profile: string | null;
  kem: string | null;
  kdf: string | null;
  aead: string | null;
  recipientCount: number;
  decrypted: boolean;
  verifierEngine: 'native' | 'wasm' | 'structural';
  aadHex: string | null;
  errors: string[];
}

export type GovernanceApprovalStatus = 'pending' | 'approved' | 'denied' | 'expired' | 'cancelled';

export interface GovernanceApprovalRequest {
  id: string;
  commandType: string;
  idempotencyKey: string;
  requestedBy: string;
  tenantId: string | null;
  storeId: string | null;
  scope: string;
  reason: string | null;
  amount: { amount: string; currency: string } | null;
  payloadSummary: Record<string, unknown>;
  status: GovernanceApprovalStatus;
  decidedBy: string | null;
  decisionNote: string | null;
  decidedAt: string | null;
  expiresAt: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface GovernanceApprovalEvidence {
  approvalId: string;
  approvedBy: string;
  scope: string;
  tenantId: string | null;
  storeId: string | null;
  idempotencyKey: string | null;
  approvedAt: string;
  expiresAt: string | null;
}

export interface DecideGovernanceApprovalInput {
  id: string;
  decision: 'approve' | 'deny';
  note?: string;
  /** Preview-by-default: must be explicitly `true` to record the decision. */
  apply?: boolean;
}

export interface DecideGovernanceApprovalResult {
  mode: 'preview' | 'applied';
  actor: string;
  decision: 'approve' | 'deny';
  approval: GovernanceApprovalRequest | null;
  approvalEvidence: GovernanceApprovalEvidence | null;
}

export interface GovernanceOutboxHealth {
  ready: number;
  leased: number;
  delayed: number;
  deadLettered: number;
  published: number;
  pendingTotal: number;
}

export interface GovernanceOutboxEvent {
  id: string;
  eventType: string;
  aggregateType: string;
  aggregateId: string;
  attempts: number;
  lastError: string | null;
  createdAt: string;
  deadLetteredAt: string | null;
  tier: string;
}

export interface RedriveOutboxDeadLetterInput {
  id: string;
  resetAttempts?: boolean;
  /** Preview-by-default: must be explicitly `true` to mutate the outbox. */
  apply?: boolean;
}

export interface RedriveOutboxDeadLetterResult {
  mode: 'preview' | 'applied';
  actor: string;
  id: string;
  redriven: boolean;
  resetAttempts: boolean;
}
