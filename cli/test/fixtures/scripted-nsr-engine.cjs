'use strict';

// A stand-in for @stateset/nsr-embedded with the same exports, for tests that
// exercise configuration and wiring rather than the engine. It approves a
// refund the store's facts can cover, routes by the request's thresholds, and
// marks its "proofs" so its verifier can tell them from anything else.

let sequence = 0;

const argsOf = (facts, name) => facts.find((fact) => fact.predicate?.name === name)?.predicate.args;

function decide(request) {
  sequence += 1;
  const subject = request.authorization_goal.args[0];
  const facts = request.facts ?? [];
  const requested = argsOf(facts, 'refund_requested')?.[1];
  const balance = argsOf(facts, 'refundable_balance')?.[1];
  const captured = Boolean(argsOf(facts, 'payment_captured'));
  const evaluatedAt = new Date().toISOString();
  const common = {
    decision_id: `dec_scripted_${sequence}`,
    engine_version: 'scripted',
    evaluated_at: evaluatedAt,
    shadow: false,
    proof: { cited_rules: ['scripted_refund_rule'] },
  };
  if (!captured || requested === undefined || balance === undefined || requested > balance) {
    return {
      ...common,
      decision: 'refused',
      confidence: 0.5,
      plain_explanation: `Refused: ${subject} cannot cover a refund of ${requested}.`,
      refusal: {
        reason: 'a constraint failed',
        requires_human_review: false,
        failed_constraints: [
          { constraint: 'leq(requested, balance)', explanation: `${requested} > ${balance}` },
        ],
      },
      routing: { band: 'escalate', reason: 'refused' },
    };
  }
  const confidence = 0.85;
  const act = request.routing_thresholds?.act ?? 0.9;
  return {
    ...common,
    decision: 'approved',
    confidence,
    plain_explanation: `Approved: ${subject} covers a refund of ${requested}.`,
    routing:
      confidence >= act
        ? { band: 'act', reason: 'meets the act threshold' }
        : { band: 'confirm', reason: 'below the act threshold' },
    verifiable_bundle: {
      as_of: evaluatedAt,
      sequence,
      scripted: true,
      proof: {
        goal: { predicate: request.authorization_goal.name, negated: false, terms: [{ EntityRef: subject }] },
        steps: [],
      },
    },
  };
}

class DecisionEngine {
  async decide(request) {
    return decide(request);
  }

  decideSync(request) {
    return decide(request);
  }
}

module.exports = {
  DecisionEngine,
  policyRequest: (policy, subject, facts) => ({
    authorization_goal: { name: policy.goal, args: [subject] },
    facts,
    rules: policy.rules,
  }),
  verifyProof: (bundle) =>
    bundle?.scripted === true ? { verified: true } : { verified: false, reason: 'not a scripted proof' },
  engineVersion: () => 'scripted',
};
