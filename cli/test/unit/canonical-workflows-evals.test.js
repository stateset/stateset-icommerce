import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { Commerce } from '@stateset/embedded';
import {
  createCanonicalWorkflowRunner,
  buildCanonicalToolDescriptors,
  CANONICAL_VERBS,
} from '../../src/mcp/canonical-workflows.js';
import { runAgentEvalSuite } from '../../src/evals/agent-eval-suite.js';

describe('Canonical 8-verb workflows & deterministic agent eval suite', () => {
  it('enforces preview-by-default on mutating verbs when allowApply is false and builds 8 tool descriptors', async () => {
    assert.equal(CANONICAL_VERBS.length, 8);
    const commerce = new Commerce(':memory:');
    const runner = createCanonicalWorkflowRunner({ commerce, allowApply: false });

    const preview = await runner.sell({
      sku: 'PREVIEW-1',
      name: 'Preview Item',
      price: '12.50',
      initialQuantity: 5,
    });
    assert.equal(preview.status, 'preview');
    assert.equal((await commerce.products.list()).length, 0);

    const descriptors = buildCanonicalToolDescriptors({ commerce, allowApply: false });
    assert.equal(descriptors.length, 8);
    const quoteTool = descriptors.find((t) => t.name === 'commerce_quote');
    assert.ok(quoteTool);
    const quoted = await quoteTool.execute({
      items: [{ sku: 'PREVIEW-1', quantity: 2, unitPrice: '12.50' }],
    });
    assert.equal(quoted.status, 'succeeded');
    assert.equal(quoted.result.subtotal, '25.00');
  });

  it('passes 100% of the 16-scenario deterministic agent commerce eval suite', async () => {
    const scorecard = await runAgentEvalSuite({ Commerce });
    assert.equal(scorecard.total, 16);
    assert.equal(
      scorecard.passed,
      16,
      `Eval failures: ${JSON.stringify(scorecard.scenarios.filter((s) => !s.passed), null, 2)}`,
    );
    assert.equal(scorecard.passRate, 100);
  });
});
