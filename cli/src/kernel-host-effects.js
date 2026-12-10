import { hostEffectDigest } from './kernel-host-digest.js';

function response(receipt) {
  const success = receipt.status === 'succeeded' || receipt.status === 'previewed';
  const summary = structuredClone(receipt.result?.evidence?.summary ?? {});
  return {
    ...summary,
    success,
    kernel: true,
    commandType: receipt.command_type,
    preview: receipt.status === 'previewed',
    result: receipt.status === 'succeeded' ? structuredClone(summary) : null,
    receipt,
    ...(!success && {
      error:
        receipt.error_message ||
        'The host effect is outstanding. Reuse its idempotency key to check the outcome.',
      code: receipt.error_code || 'kernel.host_effect_pending',
    }),
  };
}

function assertRequest(command, prepared) {
  if (
    prepared.args.idempotencyKey !== undefined &&
    prepared.args.idempotencyKey !== command.idempotency_key
  ) {
    throw new Error('Host argument idempotency key must match the command envelope');
  }
  if (
    hostEffectDigest(command.payload) !== hostEffectDigest(prepared.publicIntent) ||
    hostEffectDigest(prepared.args) !== command.payload.args_digest
  ) {
    throw new Error('Prepared host effect does not match the authorized request');
  }
}

function dispatchDeadline(command) {
  const expirations = [
    command.deadline,
    command.approval?.expires_at,
    command.authority?.expires_at,
    command.mandate?.expires_at,
  ]
    .filter((value) => value !== null && value !== undefined)
    .map((value) => Date.parse(value));
  return expirations.length ? Math.min(...expirations) : null;
}

/**
 * Dispatch exactly once using the operator-selected adapter. The incoming
 * idempotency key also reaches the provider where its protocol supports it.
 * No token or original handler output enters the tool results or replay log.
 */
export async function executeHostEffect({ commerce, command, policy, prepared, replayOf }) {
  if (
    typeof commerce.beginKernelHostEffect !== 'function' ||
    typeof commerce.finishKernelHostEffect !== 'function'
  ) {
    throw new Error('The embedded binding does not support governed host effects');
  }
  if (typeof prepared.invoke !== 'function' || typeof prepared.proveResult !== 'function') {
    throw new Error('A host effect requires a bound driver and outcome verifier');
  }
  // Keep the exact approved envelope across async callbacks and ending a claim.
  const envelope = structuredClone(command);
  if (prepared.previewOnly && envelope.mode !== 'preview')
    throw new Error('The configured host operation requested a preview');
  if (replayOf && envelope.mode !== 'preview')
    throw new Error('Host replay must use a preview envelope');
  assertRequest(envelope, prepared);
  const { receipt, claim_token: token } = await commerce.beginKernelHostEffect(envelope, policy);
  if (replayOf) {
    if (
      token ||
      receipt.status !== 'succeeded' ||
      receipt.receipt_id !== replayOf.receipt_id ||
      receipt.audit_hash !== replayOf.audit_hash
    ) {
      throw new Error(
        'The recorded host effect does not match a sealed successful receipt in this store',
      );
    }
  }
  if (!token) {
    prepared.observeReceipt?.(receipt);
    const existing = response(receipt);
    if (receipt.status === 'previewed') {
      existing.wouldExecute = structuredClone(envelope.payload.effect);
      if (prepared.previewResult) {
        existing.projection = await prepared.previewResult();
        if (existing.projection.valid === false) {
          existing.success = false;
          existing.code = 'kernel.host_projection_failed';
          existing.error = 'The source could not be projected into the selected entities.';
        }
      }
    }
    return existing;
  }
  if (
    envelope.mode !== 'apply' ||
    replayOf ||
    receipt.status !== 'pending' ||
    !receipt.audit_hash ||
    receipt.command_type !== envelope.command_type ||
    receipt.command_id !== envelope.command_id ||
    receipt.idempotency_key !== envelope.idempotency_key ||
    hostEffectDigest(receipt.result?.intent) !== hostEffectDigest(envelope.payload)
  ) {
    throw new Error('The host dispatch claim does not match the current command');
  }

  let providerResult;
  let outcome = 'unknown';
  let summary = {};
  let resultDigest = hostEffectDigest({ observation: 'no_response' });
  // Record an unknown outcome even when a handler throws after sending or
  // returns a partial/ambiguous result. The same key can never redispatch.
  try {
    assertRequest(envelope, prepared);
    const deadline = dispatchDeadline(envelope);
    if (deadline !== null && !(deadline > Date.now())) {
      // The worker may resume after its dispatch authority expired while
      // waiting for the ledger acknowledgement. No provider call was made.
      outcome = 'failed';
      summary = { reason: 'host_dispatch_authority_expired' };
      resultDigest = hostEffectDigest(summary);
    } else {
      providerResult = await prepared.invoke(structuredClone(prepared.args), {
        idempotencyKey: envelope.idempotency_key,
        commandId: envelope.command_id,
        ...(deadline !== null && { deadline: new Date(deadline).toISOString() }),
      });
      // Commit to the complete provider response while only writing the public
      // proof fields to the ledger. Match the adapter's JSON wire encoding.
      resultDigest = hostEffectDigest(JSON.parse(JSON.stringify(providerResult)));
      const proof = await prepared.proveResult(providerResult);
      const evidence = proof?.summary ?? {};
      if (!evidence || typeof evidence !== 'object' || Array.isArray(evidence)) {
        throw new TypeError('Invalid public host outcome');
      }
      // Validate before accepting a success flag. This data will be replayed.
      hostEffectDigest(evidence);
      if (Buffer.byteLength(JSON.stringify(evidence)) > 32768)
        throw new TypeError('Host evidence exceeds receipt size');
      summary = structuredClone(evidence);
      if (proof?.confirmed === true) outcome = 'confirmed';
      else if (proof?.failed === true) outcome = 'failed';
    }
  } catch {
    // Exception messages and provider responses may contain private data.
  }
  const evidence = { outcome, summary, result_digest: resultDigest };
  const confirmation = { claim_token: token, evidence };
  let settled;
  for (let attempt = 0; attempt < 2; attempt++) {
    try {
      settled = await commerce.finishKernelHostEffect(envelope, policy, confirmation);
      break;
    } catch {
      // Replaying the confirmation is safe even after a lost commit ACK.
      // The worker must never invoke the provider again.
    }
  }
  if (
    !settled?.audit_hash ||
    settled.command_id !== envelope.command_id ||
    settled.command_type !== envelope.command_type ||
    settled.idempotency_key !== envelope.idempotency_key ||
    !['succeeded', 'failed'].includes(settled.status) ||
    !settled.result?.evidence ||
    hostEffectDigest(settled.result.evidence) !== hostEffectDigest(evidence)
  ) {
    // A confirmed external effect may still be waiting for its local receipt.
    // Preserve the original key and audit anchor for recovery by the operator.
    return response(receipt);
  }
  const completed = response(settled);
  prepared.observeReceipt?.(settled);
  if (
    settled.status === 'succeeded' &&
    settled.audit_hash &&
    typeof prepared.publicResult === 'function'
  ) {
    // The catalog supplies an explicit public response. It must be safe to
    // include in normal MCP history. Secret/raw responses stay with the host.
    try {
      const presented = await prepared.publicResult(providerResult);
      if (presented && typeof presented === 'object' && !Array.isArray(presented)) {
        return { ...structuredClone(presented), ...completed };
      }
    } catch {
      // Presentation can fail after settlement. Return the verified receipt.
    }
  }
  return completed;
}
