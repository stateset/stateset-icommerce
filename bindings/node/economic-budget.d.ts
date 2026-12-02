/** Operator-owned durable budgets shared by purchases and transfers. */
export interface BudgetIdentity {
  principalId: string;
  tenantId: string;
  storeId: string;
}
export interface BudgetDefinition {
  id: string;
  asset: string;
  limit: string;
  expiresAt: string;
}
export interface BudgetStatus extends BudgetDefinition {
  reserved: string;
  spent: string;
  available: string;
}
export interface BudgetReservationRequest {
  scope: string;
  operationId: string;
  budgetId: string;
  agentId: string;
  fingerprint: string;
  amount: string;
  asset: string;
}
export interface BudgetReservation extends BudgetReservationRequest {
  state: 'reserved' | 'spent' | 'released';
  createdAt: string;
  updatedAt: string;
}
export interface BudgetAuditEntry {
  sequence: number;
  receipt_id: string;
  scope: string;
  budget_id: string;
  operation_id: string | null;
  action: string;
  data: unknown;
  data_hash: string | null;
  prev_hash: string | null;
  entry_hash: string | null;
  created_at: string;
}
export interface BudgetAuditBundle {
  schemaVersion: '1.0';
  ledger: 'stateset-economic-budget';
  scope: string;
  exportedAt: string;
  entries: BudgetAuditEntry[];
  chainHead: string | null;
}
export interface BudgetAuditVerification {
  valid: boolean;
  entries: number;
  chainHead: string | null;
  firstTamperedSequence: number | null;
  error: string | null;
}
export interface UnifiedBudgetLedgerEntry {
  ledger: 'native_rust_kernel' | 'js_token_budget';
  budgetId: string;
  asset: string;
  limit: string;
  reserved: string;
  committed: string;
  available: string;
  expiresAt: string | null;
}
export interface UnifiedBudgetLedger {
  scope: string;
  entries: UnifiedBudgetLedgerEntry[];
  totalsByAsset: Record<
    string,
    {
      limit: string;
      reserved: string;
      committed: string;
      available: string;
      budgetCount: number;
      ledgers: string[];
    }
  >;
  auditChain: BudgetAuditVerification;
}
export function budgetUnits(value: string): bigint;
export function budgetDecimal(value: bigint): string;
export function requireBudgetText(value: string, name: string): string;
export function budgetDigest(value: unknown): string;
export function budgetScope(identity: BudgetIdentity): string;
export class SqliteBudgetStore {
  constructor(db: unknown);
  provisionBudget(scope: string, definition: BudgetDefinition, now?: number): BudgetStatus;
  budget(scope: string, id: string): BudgetStatus;
  reservation(scope: string, operationId: string, budgetId: string): BudgetReservation | null;
  reserve(request: BudgetReservationRequest, now?: number): BudgetReservation;
  finalize(
    scope: string,
    operationId: string,
    budgetId: string,
    action: 'capture' | 'release',
    evidence: Record<string, unknown>,
    now?: number,
  ): BudgetReservation;
  recordEvent(
    scope: string,
    operationId: string,
    budgetId: string,
    action: 'dispatch' | 'outcome',
    evidence: Record<string, unknown>,
    now?: number,
  ): string;
  receipts(
    scope: string,
    query?: { operationId?: string; after?: number; limit?: number },
  ): Array<{
    sequence: number;
    id: string;
    scope: string;
    budget_id: string;
    operation_id: string | null;
    action: string;
    data: unknown;
    created_at: string;
  }>;
  listReservations(
    scope: string,
    query?: {
      state?: 'reserved' | 'spent' | 'released' | null;
      budgetId?: string | null;
      olderThanMs?: number | null;
      now?: number;
      limit?: number;
    },
  ): Array<BudgetReservation & { ageMs: number }>;
  agingHolds(
    scope: string,
    query?: { maxAgeMs?: number; now?: number; limit?: number },
  ): Array<BudgetReservation & { ageMs: number }>;
  inspectOperation(
    scope: string,
    operationId: string,
    options?: { now?: number },
  ): {
    scope: string;
    operationId: string;
    status: 'active_hold' | 'settled' | 'released' | 'mixed' | 'unknown';
    holds: Array<BudgetReservation & { ageMs: number }>;
    receipts: Array<{
      sequence: number;
      id: string;
      scope: string;
      budget_id: string;
      operation_id: string | null;
      action: string;
      data: unknown;
      created_at: string;
    }>;
    totalsByAsset: Record<string, { reserved: string; spent: string; released: string }>;
  } | null;
  listBudgets(scope: string): BudgetStatus[];
  exportAuditBundle(scope: string, query?: { after?: number; limit?: number }): BudgetAuditBundle;
  static verifyAuditBundle(bundle: BudgetAuditBundle): BudgetAuditVerification;
  unifiedLedger(scope: string, nativeBudgets?: unknown[]): UnifiedBudgetLedger;
}
