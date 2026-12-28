// Mastra quickstart: wrap StateSet generic tool descriptors for Mastra's
// createTool({ id, description, inputSchema, execute }) contract, give the
// agent refund powers, and watch the engine refuse an over-refund with a
// sealed kernel receipt (`commerce.refund.exceeds_captured`).
//
// Run: node examples/agents/mastra-guardrails.mjs
import { isMain } from './x402-demo-helpers.mjs';
import { emitSummary } from './embedded-toolkit-runtime.mjs';
import { outcomeLine, receiptOutcome, setupGuardrailsScenario } from './guardrails-demo-helpers.mjs';

/**
 * Adapt a StateSet generic tool descriptor into a Mastra tool definition.
 * With `@mastra/core/tools`, pass `createTool` in place of the identity factory.
 */
function toMastraTool(descriptor, createTool = (definition) => definition) {
  return createTool({
    id: descriptor.name,
    description: descriptor.description,
    inputSchema: descriptor.inputSchema,
    execute: async ({ context }) => descriptor.execute(context),
  });
}

export async function runMastraGuardrailsDemo({ logger = console } = {}) {
  const { commerce, payment, toolkitOptions } = await setupGuardrailsScenario();
  const { createToolDescriptors } = await import('../../bindings/node/generic.mjs');

  const descriptors = createToolDescriptors(commerce, {
    filter: ['create_refund'],
    allowApply: true,
    toolkitOptions,
  });
  const refundTool = toMastraTool(
    descriptors.find((descriptor) => descriptor.name === 'create_refund'),
  );

  // The Mastra agent attempts to refund $250 of a $100 payment -> BLOCKED.
  const blocked = receiptOutcome(
    await refundTool.execute({
      context: { paymentId: payment.id, amount: 250.0, reason: 'agent mistake' },
    }),
  );
  const lines = [outcomeLine('Mastra over-refund attempt', blocked)];

  // A legitimate $40 partial refund succeeds inside the same transaction boundary.
  const allowed = receiptOutcome(
    await refundTool.execute({
      context: { paymentId: payment.id, amount: 40.0, reason: 'customer request' },
    }),
  );
  lines.push(outcomeLine('Mastra legit $40 refund', allowed));

  const summary = {
    framework: 'mastra',
    toolId: refundTool.id,
    overRefundBlocked: blocked.blocked,
    invariantCode: blocked.code,
    legitRefundExecuted: !allowed.blocked,
  };
  emitSummary(summary, lines, logger);
  return summary;
}

if (isMain(import.meta)) {
  runMastraGuardrailsDemo().catch((error) => {
    console.error(error);
    process.exitCode = 1;
  });
}
