/**
 * Integration test for shared MCP API coverage.
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { buildMcpApiCoverage } from '../../src/coverage/mcp-api-coverage.js';

const BASELINE_PATH = new URL(
  '../../../artifacts/compatibility/mcp-api-coverage.json',
  import.meta.url,
);

describe('mcp api coverage', () => {
  it('should have full getter coverage and zero regressions beyond the audited method baseline', () => {
    const coverage = buildMcpApiCoverage();
    const baseline = JSON.parse(readFileSync(BASELINE_PATH, 'utf8'));
    const baselineUncovered = new Set(baseline.uncoveredAuditedMethods ?? []);
    const currentUncovered = new Set(coverage.uncoveredAuditedMethods);

    const regressions = [...currentUncovered].filter((method) => !baselineUncovered.has(method));
    const staleBaseline = [...baselineUncovered].filter((method) => !currentUncovered.has(method));

    assert.strictEqual(coverage.uncoveredCommerceGetters.length, 0);
    assert.strictEqual(coverage.staleGetterMappings.length, 0);
    assert.strictEqual(coverage.staleAuditedMethodMappings.length, 0);
    assert.strictEqual(coverage.invalidAuditedToolReferences.length, 0);
    assert.deepStrictEqual(
      regressions,
      [],
      `New uncovered audited SDK methods must be mapped to MCP tools: ${regressions.join(', ')}`,
    );
    assert.deepStrictEqual(
      staleBaseline,
      [],
      `Closed audited SDK method gaps must be removed from artifacts/compatibility/mcp-api-coverage.json (run npm run generate:mcp-api-coverage): ${staleBaseline.join(', ')}`,
    );
    assert.strictEqual(coverage.fullyCovered, coverage.uncoveredAuditedMethods.length === 0);
  });
});
