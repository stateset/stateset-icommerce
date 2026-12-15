/**
 * Proof-carrying approvals for the Trust Kernel.
 *
 * A kernel rule with `requires_approval` waits for someone to vouch for the
 * command. This module lets a decision policy do the vouching: it puts the
 * command to a StateSet NSR decision engine, and issues approval evidence only
 * when the engine approves and the proof it returns checks out. The approval's
 * id is the proof's digest, so the sealed receipt in the audit chain names the
 * exact derivation that authorized it, and that derivation can be re-checked
 * later without the engine.
 *
 * Everything else declines. A refusal, a denial, a decision routed to a
 * person, a proof that fails or proves something else, an engine error, a
 * proof that could not be stored: each returns no evidence, and the kernel
 * rejects the command with `policy.approval_required` and records that.
 *
 * The engine is supplied by the host, so this module depends on no particular
 * build of it:
 *
 *   import nsr from '@stateset/nsr-embedded';
 *
 *   const approval = createProofApprover({
 *     engine: new nsr.DecisionEngine(),
 *     policyRequest: nsr.policyRequest,
 *     verifyProof: nsr.verifyProof,
 *     proofStore: createFileProofStore('./proofs'),
 *     policies: {
 *       'payments.create_refund': {
 *         policy: refundPolicy,
 *         routingThresholds: { act: 0.8, confirm: 0.5 },
 *         subject: (command) => command.payload.payment_id,
 *         facts: async (command) => factsAbout(command.payload),
 *       },
 *     },
 *   });
 *   createEmbeddedAgentToolkit({ commerce, kernel: { ...kernel, approval } });
 *
 * `facts` is trusted host code. Read them from the store, not from the tool
 * arguments a model wrote: the policy is only as sound as what it is told.
 *
 * An approval is issued only when the engine routes its decision to `act`.
 * The engine's default bar for that is high enough that a proven decision
 * still goes to a person, so `routingThresholds` is where a store says how
 * much it will let a policy do unattended.
 *
 * An operator can do the same from configuration alone, for the commands in
 * `BUILT_IN_COMMANDS`, with an approver file (see `loadKernelConfig`).
 */
import { createHash, randomUUID } from 'node:crypto';
import { linkSync, mkdirSync, readFileSync, unlinkSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join } from 'node:path';

import { canonicalJson } from '@stateset/embedded/canonical-json';

/** Approval ids issued here: this prefix, then the proof bundle's digest. */
export const PROOF_APPROVAL_PREFIX = 'nsr-proof:';

const APPROVAL_ID = /^nsr-proof:sha256:([0-9a-f]{64})$/;

/** `sha256:<hex>` over the canonical JSON of a proof bundle. */
export function proofDigest(bundle) {
  return `sha256:${createHash('sha256').update(canonicalJson(bundle)).digest('hex')}`;
}

function isPlainObject(value) {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function termValue(term) {
  if (!isPlainObject(term) || Object.keys(term).length !== 1) return undefined;
  if (typeof term.EntityRef === 'string') return term.EntityRef;
  if (typeof term.Constant === 'string') return term.Constant;
  return undefined;
}

/**
 * Whether a bundle proves `goal(subject)` and nothing else. A valid proof that
 * some other payment may be refunded must not approve this one.
 */
export function proofIsFor(bundle, goal, subject) {
  const proven = bundle?.proof?.goal;
  if (!isPlainObject(proven) || proven.predicate !== goal) return false;
  if (proven.negated !== undefined && proven.negated !== false) return false;
  if (!Array.isArray(proven.terms) || proven.terms.length !== 1) return false;
  const binding = bundle.goal_binding;
  if (binding !== undefined && binding !== null) {
    return (
      isPlainObject(binding) &&
      Array.isArray(binding.args) &&
      binding.args.length === 1 &&
      binding.args[0] === subject &&
      termValue(proven.terms[0]) !== undefined
    );
  }
  return termValue(proven.terms[0]) === subject;
}

function checkProof(bundle, verifyProof) {
  if (!isPlainObject(bundle)) return 'the approval carried no proof';
  const verdict = verifyProof(bundle);
  if (verdict?.verified !== true) {
    return `the proof did not verify${verdict?.reason ? `: ${verdict.reason}` : ''}`;
  }
  if (
    bundle.goal_binding !== undefined &&
    bundle.goal_binding !== null &&
    verdict.goal_binding_verified !== true
  ) {
    return 'the verifier did not confirm the proof is bound to its goal';
  }
  return null;
}

function validateRegistrations(policies) {
  if (!isPlainObject(policies)) throw new TypeError('policies must map command types to policies');
  for (const [commandType, registration] of Object.entries(policies)) {
    if (!isPlainObject(registration?.policy) || typeof registration.policy.goal !== 'string') {
      throw new TypeError(`${commandType}: policy must be an NSR policy with a goal`);
    }
    for (const required of ['subject', 'facts']) {
      if (typeof registration[required] !== 'function') {
        throw new TypeError(`${commandType}: ${required} must be a function of the command`);
      }
    }
  }
}

/**
 * Build the kernel `approval` callback.
 *
 * @param {Object} options
 * @param {{ decide: Function }} options.engine NSR decision engine.
 * @param {Function} options.policyRequest `(policy, subject, facts, judgmentState?) => request`.
 * @param {Function} options.verifyProof `(bundle) => { verified, reason? }`, independent of the engine.
 * @param {Object} options.policies Command type to `{ policy, subject, facts, routingThresholds?, judgments? }`.
 * @param {{ put: Function }} options.proofStore Where approved proofs are kept.
 * @param {string} [options.approvedBy] Recorded as the approving principal.
 * @param {number} [options.ttlSeconds] How long an approval stays usable.
 * @param {Function} [options.onDecision] Told the outcome of every command put to a policy.
 * @param {Function} [options.now] Clock, for tests.
 * @returns {(command: Object) => Promise<Object|null>}
 */
export function createProofApprover({
  engine,
  policyRequest,
  verifyProof,
  policies,
  proofStore,
  approvedBy = 'nsr-decision-engine',
  ttlSeconds = 300,
  onDecision = null,
  now = () => new Date(),
}) {
  if (typeof engine?.decide !== 'function') throw new TypeError('engine.decide is required');
  if (typeof policyRequest !== 'function') throw new TypeError('policyRequest is required');
  if (typeof verifyProof !== 'function') throw new TypeError('verifyProof is required');
  if (typeof proofStore?.put !== 'function') throw new TypeError('proofStore.put is required');
  if (!Number.isFinite(ttlSeconds) || ttlSeconds <= 0) {
    throw new TypeError('ttlSeconds must be a positive number');
  }
  validateRegistrations(policies);

  function report(command, outcome, reason, extra = {}) {
    if (typeof onDecision !== 'function') return;
    try {
      onDecision({
        command_id: command.command_id,
        command_type: command.command_type,
        idempotency_key: command.idempotency_key,
        outcome,
        reason,
        ...extra,
      });
    } catch {
      // An observer cannot change the outcome.
    }
  }

  async function approve(command, registration) {
    const { policy } = registration;
    const subject = await registration.subject(command);
    if (typeof subject !== 'string' || !subject) {
      return { outcome: 'error', reason: 'the command names nothing the policy can decide about' };
    }
    const facts = await registration.facts(command);
    if (!Array.isArray(facts)) return { outcome: 'error', reason: 'facts must be an array' };
    const judged = registration.judgments ? await registration.judgments(command) : null;

    const request = policyRequest(policy, subject, facts, judged?.state);
    if (registration.routingThresholds) {
      request.routing_thresholds = { ...registration.routingThresholds };
    }
    const decision = await engine.decide(
      request,
      judged?.answers ? { answers: judged.answers } : {},
    );

    if (decision?.decision !== 'approved') {
      return {
        outcome: 'declined',
        reason: decision?.plain_explanation || decision?.rationale || 'the policy did not approve',
        decision,
      };
    }
    // A proof settles what the policy says. Whether to act on it unattended is
    // the engine's routing call, and anything short of `act` is for a person.
    if (decision.shadow !== false) {
      return { outcome: 'needs_review', reason: 'the decision was made in shadow mode', decision };
    }
    if (decision.routing?.band !== 'act') {
      return {
        outcome: 'needs_review',
        reason: decision.routing?.reason || 'the engine did not route this decision to act',
        decision,
      };
    }
    const bundle = decision.verifiable_bundle;
    const flaw =
      checkProof(bundle, verifyProof) ??
      (proofIsFor(bundle, policy.goal, subject)
        ? null
        : `the proof is not for ${policy.goal}(${subject})`);
    if (flaw) return { outcome: 'unverified', reason: flaw, decision };

    const digest = proofDigest(bundle);
    const approvalId = `${PROOF_APPROVAL_PREFIX}${digest}`;
    const approvedAt = now();
    const approval = {
      approval_id: approvalId,
      approved_by: approvedBy,
      scope: command.command_type,
      tenant_id: command.principal?.tenant_id ?? null,
      store_id: command.store_id ?? null,
      idempotency_key: command.idempotency_key,
      approved_at: approvedAt.toISOString(),
      expires_at: new Date(approvedAt.getTime() + ttlSeconds * 1000).toISOString(),
    };
    // Kept before it is used: an approval whose proof was lost cannot be audited.
    await proofStore.put({
      approval_id: approvalId,
      proof_sha256: digest,
      goal: policy.goal,
      subject,
      command: {
        command_id: command.command_id,
        command_type: command.command_type,
        idempotency_key: command.idempotency_key,
        tenant_id: approval.tenant_id,
        store_id: approval.store_id,
      },
      decision: {
        decision_id: decision.decision_id,
        engine_version: decision.engine_version,
        evaluated_at: decision.evaluated_at,
        plain_explanation: decision.plain_explanation,
        cited_rules: decision.proof?.cited_rules ?? [],
        request_policy_hash: decision.proof?.request_policy_hash ?? null,
        routing: decision.routing,
      },
      bundle,
    });
    return { outcome: 'approved', reason: decision.plain_explanation, decision, approval };
  }

  // What happened to recent commands, for the caller to show the agent. The
  // kernel only says an approval was missing; this says why.
  const recent = new Map();
  function remember(command, { outcome, reason, decision, approval }) {
    recent.delete(command.command_id);
    recent.set(command.command_id, {
      outcome,
      reason,
      decision: decision?.decision ?? null,
      decision_id: decision?.decision_id ?? null,
      refusal: decision?.refusal ?? null,
      routing: decision?.routing
        ? { band: decision.routing.band, reason: decision.routing.reason ?? null }
        : null,
      approval_id: approval?.approval_id ?? null,
    });
    while (recent.size > RECENT_OUTCOMES) recent.delete(recent.keys().next().value);
  }

  async function proofApproval(command) {
    // No policy speaks for this command. Whether it needs approval at all is
    // the kernel policy's call.
    if (!isPlainObject(command) || !Object.hasOwn(policies, command.command_type)) return null;
    const registration = policies[command.command_type];
    let result;
    try {
      result = await approve(command, registration);
    } catch (error) {
      result = {
        outcome: 'error',
        reason: error?.message || String(error),
        error,
      };
    }
    const { outcome, reason, approval = null, ...extra } = result;
    remember(command, result);
    report(command, outcome, reason, approval ? { ...extra, approval } : extra);
    return approval;
  }

  /** The outcome for a command this approver was asked about, or null. */
  proofApproval.outcomeFor = (commandId) => {
    const outcome = recent.get(commandId);
    return outcome ? structuredClone(outcome) : null;
  };
  return proofApproval;
}

const RECENT_OUTCOMES = 256;

/**
 * An exact decimal amount as a whole number of the currency's minor unit.
 * Anything that cannot be read exactly is refused, not rounded: a sign, an
 * exponent, more places than the currency has, or a count too large for JSON
 * to carry exactly.
 */
export function minorUnits(amount, decimalPlaces) {
  if (!Number.isInteger(decimalPlaces) || decimalPlaces < 0 || decimalPlaces > 18) {
    throw new TypeError(`not a currency's decimal places: ${decimalPlaces}`);
  }
  const text = typeof amount === 'number' || typeof amount === 'string' ? String(amount) : '';
  const match = /^(\d+)(?:\.(\d+))?$/.exec(text);
  if (!match || (match[2] ?? '').length > decimalPlaces) {
    throw new Error(`not a currency amount: ${amount}`);
  }
  const scale = 10n ** BigInt(decimalPlaces);
  const fraction = (match[2] ?? '').padEnd(decimalPlaces, '0');
  const units = BigInt(match[1]) * scale + (fraction ? BigInt(fraction) : 0n);
  if (units > BigInt(Number.MAX_SAFE_INTEGER)) {
    throw new Error(`amount too large to decide exactly: ${amount}`);
  }
  return Number(units);
}

const fact = (name, ...args) => ({ predicate: { name, args } });

/** Refund states that no longer hold a claim on the payment. */
const RELEASED_REFUND_STATES = new Set(['failed', 'cancelled', 'canceled']);
const CAPTURED_PAYMENT_STATES = new Set(['completed', 'partially_refunded']);

/**
 * Facts about a refund request, read from the store rather than from the
 * command a model wrote. Amounts are whole numbers of the payment currency's
 * minor unit (cents for USD, yen for JPY), so a cap in a policy is too.
 *
 *   payment_captured(P)            the payment completed and is not fully refunded
 *   payment_currency(P, CODE)      e.g. USD
 *   refund_requested(P, AMOUNT)    the amount this command would refund
 *   refundable_balance(P, AMOUNT)  captured, less every refund not failed or cancelled
 *   prior_refunds(P, COUNT)        refunds on the payment not failed or cancelled
 *
 * A payment the store does not know yields no facts, so a policy refuses for
 * want of them. A refund that names no amount, or one the store's currency
 * cannot express exactly, is an error and gets no approval.
 */
export function paymentRefundFacts(commerce) {
  return async (command) => {
    const paymentId = command?.payload?.payment_id;
    if (typeof paymentId !== 'string' || !paymentId) return [];
    const payment = await commerce.payments.get(paymentId);
    if (!payment) return [];
    if (command.payload.amount === null || command.payload.amount === undefined) {
      throw new Error('the refund names no amount');
    }
    const currency = String(payment.currency).toUpperCase();
    const places = commerce.currency.decimalPlaces(currency);
    const claims = (await commerce.payments.getRefunds(payment.id)).filter(
      (refund) => !RELEASED_REFUND_STATES.has(String(refund.status).toLowerCase()),
    );
    const claimed = claims.reduce(
      (total, refund) => total + minorUnits(refund.amountExact, places),
      0,
    );
    const facts = [
      fact('payment_currency', payment.id, currency),
      fact('refund_requested', payment.id, minorUnits(command.payload.amount, places)),
      fact('refundable_balance', payment.id, minorUnits(payment.amountExact, places) - claimed),
      fact('prior_refunds', payment.id, claims.length),
    ];
    if (CAPTURED_PAYMENT_STATES.has(payment.status)) {
      facts.push(fact('payment_captured', payment.id));
    }
    return facts;
  };
}

const DAY_MS = 24 * 60 * 60 * 1000;
const RETURN_TRANSITIONS = new Set(['approved', 'rejected', 'received', 'completed', 'cancelled']);

/**
 * Facts about a requested return transition, read from the store. One command
 * type covers approving, rejecting, receiving, completing and cancelling a
 * return, so the transition asked for is itself a fact and a policy permits
 * only the ones it names. Amounts are in the order currency's minor unit.
 *
 *   return_transition(R, TO)      approved | rejected | received | completed | cancelled
 *   return_status(R, STATUS)      where the return is now, e.g. requested
 *   return_reason(R, REASON)      as recorded when the return was requested (the customer's claim)
 *   return_amount(R, AMOUNT)      the refund the return carries
 *   return_currency(R, CODE)
 *   order_delivered(R)            the order the return is against was delivered
 *   days_since_order(R, DAYS)     whole days since that order was placed
 *   prior_returns(R, COUNT)       the customer's other returns on record
 *
 * A return the store does not know yields no facts, so a policy refuses.
 */
export function returnTransitionFacts(commerce, { now = () => new Date() } = {}) {
  return async (command) => {
    const returnId = command?.payload?.return_id;
    if (typeof returnId !== 'string' || !returnId) return [];
    const transition = command.payload.status;
    if (!RETURN_TRANSITIONS.has(transition)) {
      throw new Error(`not a return transition: ${transition}`);
    }
    const requested = await commerce.returns.get(returnId);
    if (!requested) return [];
    const order = await commerce.orders.get(requested.orderId);
    if (!order) return [];
    const currency = String(order.currency).toUpperCase();
    const places = commerce.currency.decimalPlaces(currency);
    const placed = Date.parse(order.createdAt);
    if (!Number.isFinite(placed)) throw new Error('the order has no placement time');
    const others = order.customerId
      ? (await commerce.returns.listForCustomer(order.customerId)).filter(
          (other) => other.id !== requested.id,
        )
      : [];
    const facts = [
      fact('return_transition', requested.id, transition),
      fact('return_status', requested.id, String(requested.status)),
      fact('return_amount', requested.id, minorUnits(requested.refundAmount, places)),
      fact('return_currency', requested.id, currency),
      fact('days_since_order', requested.id, Math.max(0, Math.floor((now() - placed) / DAY_MS))),
      fact('prior_returns', requested.id, others.length),
    ];
    if (typeof requested.reason === 'string' && requested.reason) {
      facts.push(fact('return_reason', requested.id, requested.reason));
    }
    if (order.status === 'delivered' || order.fulfillmentStatus === 'delivered') {
      facts.push(fact('order_delivered', requested.id));
    }
    return facts;
  };
}

/**
 * Facts about an AP bill approval request, read from the store rather than
 * from model arguments. Amounts are whole numbers of the bill currency's minor
 * unit (cents for USD).
 *
 *   bill_status(B, STATUS)         current lifecycle status, e.g. pending
 *   bill_currency(B, CODE)         ISO 4217 code, e.g. USD
 *   bill_total(B, AMOUNT)          authoritative total in minor units
 *   bill_amount_due(B, AMOUNT)     remaining amount due in minor units
 *   bill_supplier(B, SUPPLIER_ID)  supplier who issued the bill
 *   bill_has_purchase_order(B)     present when linked to a purchase order
 *   bill_maker_differs(B)          present when the approving principal != created_by
 *
 * A bill the store does not know yields no facts, so a policy refuses.
 */
export function apBillApprovalFacts(commerce) {
  return async (command) => {
    const billId = command?.payload?.bill_id;
    if (typeof billId !== 'string' || !billId) return [];
    const bill = await commerce.accountsPayable.getBill(billId);
    if (!bill) return [];
    const currency = String(bill.currency || 'USD').toUpperCase();
    const places = commerce.currency.decimalPlaces(currency);
    const totalRaw = bill.totalAmountExact ?? bill.totalAmount;
    const dueRaw = bill.amountDueExact ?? bill.amountDue ?? totalRaw;
    const facts = [
      fact('bill_status', bill.id, String(bill.status)),
      fact('bill_currency', bill.id, currency),
      fact('bill_total', bill.id, minorUnits(totalRaw, places)),
      fact('bill_amount_due', bill.id, minorUnits(dueRaw, places)),
      fact('bill_supplier', bill.id, String(bill.supplierId)),
    ];
    if (bill.purchaseOrderId) {
      facts.push(fact('bill_has_purchase_order', bill.id));
    }
    const actor = command?.principal?.id;
    if (typeof actor === 'string' && actor && bill.createdBy !== actor) {
      facts.push(fact('bill_maker_differs', bill.id));
    }
    return facts;
  };
}

/**
 * Facts about an AR write-off request, read from the store's invoice record
 * rather than trusting model-supplied balances or statuses.
 *
 *   write_off_invoice_status(I, STATUS)   authoritative invoice status
 *   write_off_currency(I, CODE)           ISO 4217 code from invoice
 *   write_off_amount(I, AMOUNT)           requested write-off in minor units
 *   write_off_invoice_balance(I, BALANCE) authoritative balance due in minor units
 *   write_off_customer(I, CUSTOMER_ID)    authoritative customer id
 *   write_off_reason(I, REASON)           write-off reason code, if set
 *   write_off_days_overdue(I, DAYS)       whole days past due date (0 if not overdue)
 *
 * An invoice the store does not know yields no facts, so a policy refuses.
 */
export function writeOffCreationFacts(commerce, { now = () => Date.now() } = {}) {
  return async (command) => {
    const invoiceId = command?.payload?.invoice_id;
    if (typeof invoiceId !== 'string' || !invoiceId) return [];
    const invoice = await commerce.invoices.get(invoiceId);
    if (!invoice) return [];
    const currency = String(invoice.currency || 'USD').toUpperCase();
    const places = commerce.currency.decimalPlaces(currency);
    const balanceRaw =
      invoice.balanceDueExact ?? invoice.balanceDue ?? invoice.totalExact ?? invoice.total;
    const requestedRaw = command?.payload?.amount;
    if (requestedRaw === undefined || requestedRaw === null) return [];
    const facts = [
      fact('write_off_invoice_status', invoice.id, String(invoice.status)),
      fact('write_off_currency', invoice.id, currency),
      fact('write_off_amount', invoice.id, minorUnits(requestedRaw, places)),
      fact('write_off_invoice_balance', invoice.id, minorUnits(balanceRaw, places)),
      fact('write_off_customer', invoice.id, String(invoice.customerId)),
    ];
    if (typeof command?.payload?.reason === 'string' && command.payload.reason) {
      facts.push(fact('write_off_reason', invoice.id, command.payload.reason));
    }
    if (invoice.dueDate) {
      const dueMs = Date.parse(invoice.dueDate);
      if (Number.isFinite(dueMs)) {
        facts.push(
          fact(
            'write_off_days_overdue',
            invoice.id,
            Math.max(0, Math.floor((now() - dueMs) / DAY_MS)),
          ),
        );
      }
    }
    return facts;
  };
}

/**
 * Facts about a purchase order creation request, verifying the supplier
 * against the store and computing exact minor-unit totals from line items.
 *
 *   po_supplier_active(S)          present when supplier exists and is active
 *   po_currency(S, CODE)           ISO 4217 code, e.g. USD
 *   po_total(S, AMOUNT)            sum of line item totals in minor units
 *   po_item_count(S, COUNT)        number of line items
 *   po_has_expected_date(S)        present when expected_date is specified
 *
 * A supplier the store does not know yields no facts, so a policy refuses.
 */
export function purchaseOrderCreationFacts(commerce) {
  return async (command) => {
    const supplierId = command?.payload?.supplier_id;
    if (typeof supplierId !== 'string' || !supplierId) return [];
    const supplier = await commerce.purchaseOrders.getSupplier(supplierId);
    if (!supplier) return [];
    const currency = String(command?.payload?.currency || supplier.currency || 'USD').toUpperCase();
    const places = commerce.currency.decimalPlaces(currency);
    const items = Array.isArray(command?.payload?.items) ? command.payload.items : [];
    let totalMinor = 0;
    for (const item of items) {
      const qty = Number(item?.quantity ?? 0);
      if (!Number.isFinite(qty) || qty < 0) return [];
      const unitMinor = minorUnits(item?.unit_cost ?? item?.unitCost ?? 0, places);
      totalMinor += Math.round(qty * unitMinor);
    }
    const facts = [
      fact('po_currency', supplier.id, currency),
      fact('po_total', supplier.id, totalMinor),
      fact('po_item_count', supplier.id, items.length),
    ];
    if (supplier.active !== false && supplier.status !== 'inactive') {
      facts.push(fact('po_supplier_active', supplier.id));
    }
    if (command?.payload?.expected_date) {
      facts.push(fact('po_has_expected_date', supplier.id));
    }
    return facts;
  };
}

/**
 * Commands an operator can put to a policy from configuration alone: how to
 * name the case and where its facts come from.
 */
export const BUILT_IN_COMMANDS = Object.freeze({
  'payments.create_refund': Object.freeze({
    subject: (command) => command?.payload?.payment_id,
    facts: paymentRefundFacts,
  }),
  'returns.transition': Object.freeze({
    subject: (command) => command?.payload?.return_id,
    facts: returnTransitionFacts,
  }),
  'ap.bill.approve': Object.freeze({
    subject: (command) => command?.payload?.bill_id,
    facts: apBillApprovalFacts,
  }),
  'ar.write_off.create': Object.freeze({
    subject: (command) => command?.payload?.invoice_id,
    facts: writeOffCreationFacts,
  }),
  'procurement.create': Object.freeze({
    subject: (command) => command?.payload?.supplier_id,
    facts: purchaseOrderCreationFacts,
  }),
});

// One engine per module per process: each holds its own state directory.
const engines = new Map();

/**
 * The approval callback an operator's approver file describes, bound to a
 * store. `config` is what `loadKernelConfig` returns as `kernel.approver`.
 */
export function createConfiguredProofApprover({ config, commerce, onDecision = null }) {
  if (!isPlainObject(config)) throw new TypeError('config must be a loaded kernel approver');
  const nsr = createRequire(import.meta.url)(config.engine);
  for (const name of ['DecisionEngine', 'policyRequest', 'verifyProof']) {
    if (typeof nsr?.[name] !== 'function') {
      throw new TypeError(`${config.engine} is not an NSR decision engine: it has no ${name}`);
    }
  }
  let engine = engines.get(config.engine);
  if (!engine) {
    engine = new nsr.DecisionEngine();
    engines.set(config.engine, engine);
  }
  const policies = {};
  for (const [commandType, entry] of Object.entries(config.commands ?? {})) {
    if (!Object.hasOwn(BUILT_IN_COMMANDS, commandType)) {
      throw new TypeError(`${commandType}: no built-in facts; build this approver in code`);
    }
    const builtIn = BUILT_IN_COMMANDS[commandType];
    policies[commandType] = {
      policy: entry.policy,
      routingThresholds: entry.routingThresholds,
      subject: builtIn.subject,
      facts: builtIn.facts(commerce),
    };
  }
  const version = typeof nsr.engineVersion === 'function' ? nsr.engineVersion() : null;
  return createProofApprover({
    engine,
    policyRequest: nsr.policyRequest,
    verifyProof: nsr.verifyProof,
    proofStore: createFileProofStore(config.proofs),
    policies,
    ttlSeconds: config.ttlSeconds,
    approvedBy: version ? `nsr-decision-engine/${version}` : undefined,
    onDecision,
  });
}

/**
 * Keep approved proofs as one JSON file each, named by digest. A record is
 * written once and never rewritten: one proof backs one command, so filing the
 * same proof for a second command is refused.
 */
export function createFileProofStore(directory) {
  if (typeof directory !== 'string' || !directory) throw new TypeError('directory is required');
  mkdirSync(directory, { recursive: true, mode: 0o700 });

  function pathFor(approvalId) {
    const match = APPROVAL_ID.exec(String(approvalId));
    return match ? join(directory, `${match[1]}.json`) : null;
  }

  return {
    put(record) {
      const path = pathFor(record?.approval_id);
      if (!path) throw new Error('not a proof approval id');
      const pending = `${path}.${randomUUID()}.tmp`;
      writeFileSync(pending, `${JSON.stringify(record, null, 2)}\n`, { mode: 0o600, flag: 'wx' });
      try {
        // A link, not a rename: it fails instead of replacing what is there.
        linkSync(pending, path);
      } catch (error) {
        if (error.code !== 'EEXIST') throw error;
        const existing = JSON.parse(readFileSync(path, 'utf8'));
        if (canonicalJson(existing) !== canonicalJson(JSON.parse(JSON.stringify(record)))) {
          throw new Error('this proof is already on record for another command');
        }
      } finally {
        unlinkSync(pending);
      }
    },
    get(approvalId) {
      const path = pathFor(approvalId);
      if (!path) return null;
      try {
        return JSON.parse(readFileSync(path, 'utf8'));
      } catch (error) {
        if (error.code === 'ENOENT') return null;
        throw error;
      }
    },
  };
}

/**
 * Re-check, from the audit chain alone, every command that a proof approved.
 *
 * For each succeeded receipt whose approval id names a proof: the proof must
 * still be on record, hash to that id, have been issued for that command,
 * prove the goal it was recorded under, and verify.
 *
 * @param {Object} options
 * @param {{ entries: Array<{ receipt: Object }> }} options.auditBundle Parsed `kernelAudit.exportBundle()`.
 * @param {{ get: Function }} options.proofStore
 * @param {Function} options.verifyProof
 * @returns {Promise<{ checked: number, verified: number, failures: Array<Object> }>}
 */
export async function auditProofApprovals({ auditBundle, proofStore, verifyProof }) {
  const failures = [];
  let checked = 0;
  for (const { receipt } of auditBundle?.entries ?? []) {
    const approvalId = receipt?.economic_context?.approval_id;
    if (receipt?.status !== 'succeeded' || typeof approvalId !== 'string') continue;
    if (!approvalId.startsWith(PROOF_APPROVAL_PREFIX)) continue;
    checked += 1;
    const fail = (reason) =>
      failures.push({ command_id: receipt.command_id, approval_id: approvalId, reason });

    const record = await proofStore.get(approvalId);
    if (!record) {
      fail('no proof is on record for this approval');
    } else if (`${PROOF_APPROVAL_PREFIX}${proofDigest(record.bundle)}` !== approvalId) {
      fail('the proof on record is not the one that was approved');
    } else if (
      record.command?.command_id !== receipt.command_id ||
      record.command?.idempotency_key !== receipt.idempotency_key
    ) {
      fail('the proof was issued for a different command');
    } else if (!proofIsFor(record.bundle, record.goal, record.subject)) {
      fail(`the proof is not for ${record.goal}(${record.subject})`);
    } else {
      const flaw = checkProof(record.bundle, verifyProof);
      if (flaw) fail(flaw);
    }
  }
  return { checked, verified: checked - failures.length, failures };
}
