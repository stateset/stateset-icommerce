import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { formatShareSnippet, runViralDemo } from '../../bin/stateset-demo.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const DEMO_BIN = path.resolve(__dirname, '../../bin/stateset-demo.js');

describe('stateset-demo 10-second live proof CLI', () => {
  it('runs all acts end-to-end against real SQLite + Rust Trust Kernel and catches 1-cent tamper', async () => {
    const summary = await runViralDemo({ fast: true, silent: true, useColor: false });
    assert.equal(summary.ok, true);
    assert.ok(summary.benchmarks.stockLookup.opsPerSec > 0);
    assert.ok(summary.benchmarks.createOrder.opsPerSec > 0);
    assert.equal(summary.kernel.attacksBlocked, 3);
    assert.equal(summary.kernel.overBudgetErrorCode, 'kernel.budget_exceeded');
    assert.equal(summary.kernel.exactRefundVerified, '25.50');
    assert.ok(summary.audit.entriesVerified >= 5);
    assert.equal(summary.audit.tamperReason, 'hash_chain_mismatch');

    const snippet = formatShareSnippet(summary);
    assert.match(snippet, /The SQLite of Commerce/);
    assert.match(snippet, /npx -y -p @stateset\/cli stateset-demo/);
  });

  it('supports --self-test --json and --help via CLI invocation', () => {
    const help = execFileSync(process.execPath, [DEMO_BIN, '--help'], { encoding: 'utf8' });
    assert.match(help, /stateset-demo/);
    assert.match(help, /--share/);

    const out = execFileSync(process.execPath, [DEMO_BIN, '--self-test', '--json'], {
      encoding: 'utf8',
    });
    const parsed = JSON.parse(out);
    assert.equal(parsed.ok, true);
    assert.equal(parsed.kernel.attacksBlocked, 3);
    assert.equal(parsed.audit.tamperReason, 'hash_chain_mismatch');
  });
});
