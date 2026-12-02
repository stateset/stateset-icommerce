/**
 * Self-Healing Structured Error Classification for AI Agents & MCP Tools
 *
 * Converts raw engine, validation, policy, and state-transition errors into
 * deterministic machine-readable envelopes with `{ code, category, retryable,
 * currentState, allowedTransitions, remediation, details }` so LLM agents can
 * self-correct in a single hop instead of guessing or retrying blindly.
 */

export const ERROR_CODES = Object.freeze({
  INSUFFICIENT_STOCK: 'INSUFFICIENT_STOCK',
  INVALID_STATE_TRANSITION: 'INVALID_STATE_TRANSITION',
  POLICY_DENIED: 'POLICY_DENIED',
  APPROVAL_REQUIRED: 'APPROVAL_REQUIRED',
  BUDGET_EXCEEDED: 'BUDGET_EXCEEDED',
  OVER_REFUND: 'OVER_REFUND',
  SEGREGATION_OF_DUTIES: 'SEGREGATION_OF_DUTIES',
  MISSING_COST_BASIS: 'MISSING_COST_BASIS',
  CLOSED_ACCOUNTING_PERIOD: 'CLOSED_ACCOUNTING_PERIOD',
  PREVIEW_ONLY: 'PREVIEW_ONLY',
  NOT_FOUND: 'NOT_FOUND',
  DUPLICATE_CONFLICT: 'DUPLICATE_CONFLICT',
  VALIDATION_ERROR: 'VALIDATION_ERROR',
  INTERNAL_ERROR: 'INTERNAL_ERROR',
});

const ORDER_TRANSITIONS = Object.freeze({
  pending: ['confirmed', 'processing', 'cancelled'],
  confirmed: ['processing', 'shipped', 'cancelled'],
  processing: ['shipped', 'cancelled'],
  shipped: ['delivered'],
  delivered: [],
  cancelled: [],
  refunded: [],
});

const RETURN_TRANSITIONS = Object.freeze({
  requested: ['approved', 'rejected', 'cancelled'],
  approved: ['in_transit', 'received', 'cancelled'],
  in_transit: ['received'],
  received: ['completed'],
  completed: [],
  rejected: [],
  cancelled: [],
});

/**
 * Look up allowed next states for a known commerce domain entity.
 *
 * @param {string | null | undefined} entity
 * @param {string | null | undefined} currentState
 * @returns {string[] | null}
 */
export function allowedTransitionsFor(entity, currentState) {
  if (!entity || !currentState) return null;
  const key = String(currentState).trim().toLowerCase().replace(/\s+/g, '_');
  const domain = String(entity).trim().toLowerCase();
  if (domain === 'order' || domain === 'orders') {
    return ORDER_TRANSITIONS[key] ? [...ORDER_TRANSITIONS[key]] : null;
  }
  if (domain === 'return' || domain === 'returns') {
    return RETURN_TRANSITIONS[key] ? [...RETURN_TRANSITIONS[key]] : null;
  }
  return null;
}

/**
 * Classify any thrown error or refusal into a structured, self-healing error envelope.
 *
 * @param {unknown} error
 * @param {{
 *   verb?: string,
 *   entity?: string,
 *   currentState?: string | null,
 *   details?: Record<string, unknown>,
 * }} [context]
 */
export function toStructuredAgentError(error, context = {}) {
  const message =
    error instanceof Error
      ? error.message
      : typeof error === 'string'
        ? error
        : String(error ?? 'Unknown error');
  const lower = message.toLowerCase();
  const entity = context.entity ?? null;
  const currentState = context.currentState ?? null;
  const baseDetails = { ...(context.details || {}) };
  if (context.verb) baseDetails.verb = context.verb;

  if (/insufficient stock|not enough stock|out of stock|exceeds available/i.test(message)) {
    return {
      code: ERROR_CODES.INSUFFICIENT_STOCK,
      category: 'inventory',
      retryable: true,
      message,
      currentState,
      allowedTransitions: null,
      remediation:
        'Check available inventory via get_stock or quote, lower the requested quantity to available stock, or replenish inventory before retrying.',
      details: baseDetails,
    };
  }

  if (
    /exceeds hard cap|policy denied|not permitted|forbidden|unauthorized capability/i.test(message)
  ) {
    return {
      code: ERROR_CODES.POLICY_DENIED,
      category: 'governance',
      retryable: false,
      message,
      currentState,
      allowedTransitions: null,
      remediation:
        'Action violates operator-owned policy. Do not retry with modified policy fields; reduce scope within policy limits or escalate to an operator.',
      details: baseDetails,
    };
  }

  if (/exceeds autonomous|requires approval|approval required/i.test(message)) {
    return {
      code: ERROR_CODES.APPROVAL_REQUIRED,
      category: 'governance',
      retryable: true,
      message,
      currentState: currentState || 'pending_approval',
      allowedTransitions: ['approve', 'reject'],
      remediation:
        'Wait for a signed operator approval decision token, then resume the suspended action with the verified token.',
      details: baseDetails,
    };
  }

  if (/budget|insufficient authority|exceeds available budget|economic budget/i.test(message)) {
    return {
      code: ERROR_CODES.BUDGET_EXCEEDED,
      category: 'governance',
      retryable: false,
      message,
      currentState,
      allowedTransitions: null,
      remediation:
        'Inspect remaining budget with economic_budget_status and reduce transaction amount or request an operator budget top-up.',
      details: baseDetails,
    };
  }

  if (/refund.*exceed|over-?refund|refundable/i.test(message)) {
    return {
      code: ERROR_CODES.OVER_REFUND,
      category: 'payments',
      retryable: true,
      message,
      currentState,
      allowedTransitions: null,
      remediation:
        'Inspect the payment captured amount minus existing refunds and submit a refund amount less than or equal to the remaining refundable balance.',
      details: baseDetails,
    };
  }

  if (/actor different from its creator|segregation of duties/i.test(message)) {
    return {
      code: ERROR_CODES.SEGREGATION_OF_DUTIES,
      category: 'compliance',
      retryable: false,
      message,
      currentState,
      allowedTransitions: null,
      remediation:
        'Approval requires a distinct verified operator identity from the creator. Route this approval to a second finance operator.',
      details: baseDetails,
    };
  }

  if (/inventory cost or receipt unit cost before posting stock/i.test(message)) {
    return {
      code: ERROR_CODES.MISSING_COST_BASIS,
      category: 'accounting',
      retryable: true,
      message,
      currentState,
      allowedTransitions: null,
      remediation:
        'GL auto-posting is active. Set an item cost via cost_accounting.set_item_cost(sku, standardCost/averageCost) or supply a receipt unit cost before posting stock.',
      details: baseDetails,
    };
  }

  if (/period.*closed|no open.*period|accounting period/i.test(message)) {
    return {
      code: ERROR_CODES.CLOSED_ACCOUNTING_PERIOD,
      category: 'accounting',
      retryable: true,
      message,
      currentState,
      allowedTransitions: ['open_period', 'reopen_period'],
      remediation:
        'Create and open the General Ledger accounting period covering the transaction date, or reopen the closed period with finance authorization.',
      details: baseDetails,
    };
  }

  if (/preview mode|--apply|allowapply/i.test(message)) {
    return {
      code: ERROR_CODES.PREVIEW_ONLY,
      category: 'safety',
      retryable: true,
      message,
      currentState: 'preview',
      allowedTransitions: ['apply'],
      remediation:
        'Re-run the command with --apply (or allowApply: true) after reviewing the preview plan.',
      details: baseDetails,
    };
  }

  if (
    /invalid.*transition|cannot .*(from status|in status|terminal status|already )|not eligible/i.test(
      message,
    )
  ) {
    const inferredState =
      currentState ||
      (message.match(
        /(?:current status|in status|terminal status|already)\s*:?\s*([a-z_]+)/i,
      )?.[1] ??
        null);
    return {
      code: ERROR_CODES.INVALID_STATE_TRANSITION,
      category: 'state',
      retryable: false,
      message,
      currentState: inferredState,
      allowedTransitions: allowedTransitionsFor(entity, inferredState),
      remediation:
        'Inspect the entity current status and execute only a permitted transition for its lifecycle state.',
      details: baseDetails,
    };
  }

  if (/not found|does not exist/i.test(message)) {
    return {
      code: ERROR_CODES.NOT_FOUND,
      category: 'lookup',
      retryable: false,
      message,
      currentState,
      allowedTransitions: null,
      remediation:
        'Verify the identifier or SKU via the corresponding list/get tool before retrying.',
      details: baseDetails,
    };
  }

  if (/unique constraint|already exists|duplicate/i.test(message)) {
    return {
      code: ERROR_CODES.DUPLICATE_CONFLICT,
      category: 'conflict',
      retryable: false,
      message,
      currentState,
      allowedTransitions: null,
      remediation:
        'Fetch the existing record by key/SKU/idempotencyKey instead of creating a duplicate.',
      details: baseDetails,
    };
  }

  if (lower.includes('validation') || lower.includes('required') || lower.includes('invalid')) {
    return {
      code: ERROR_CODES.VALIDATION_ERROR,
      category: 'validation',
      retryable: true,
      message,
      currentState,
      allowedTransitions: null,
      remediation:
        'Correct the invalid or missing input field(s) — ensuring exact base-10 decimal strings for money — and retry.',
      details: baseDetails,
    };
  }

  return {
    code: ERROR_CODES.INTERNAL_ERROR,
    category: 'internal',
    retryable: false,
    message,
    currentState,
    allowedTransitions: null,
    remediation: 'Inspect server diagnostics and verify database connectivity before retrying.',
    details: baseDetails,
  };
}
