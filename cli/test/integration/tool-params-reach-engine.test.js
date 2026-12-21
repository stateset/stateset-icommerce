/**
 * Every parameter a tool accepts reaches the engine.
 *
 * The native binding reads the keys it declares and drops the rest without an
 * error. A tool that sends a key under the wrong name, or a key the engine has
 * no field for, therefore answers as if the parameter had been applied: the
 * pack-task list "filtered by warehouse" returned every warehouse, the bin list
 * "filtered by zone" returned every zone, a review "for an order" never looked
 * at the order, a work order "scheduled" for a date had no schedule.
 *
 * Mocks cannot see this: a mock accepts any shape. This drives each tool
 * through the real server with every parameter its schema declares and holds
 * what the handler passes to the binding against the binding's own declared
 * input (see scripts/tool-params-audit.mjs).
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { fullShape, ignoredKeys, runParamsAudit } from '../../scripts/tool-params-audit.mjs';
import { ALL_DOMAIN_TOOLS } from '../../src/tools/domain-registry.js';

let audit = null;
try {
  audit = await runParamsAudit();
} catch (error) {
  console.warn(`[tool-params-audit] could not run: ${error.message}`);
}

describe('every tool parameter reaches the engine', { skip: !audit }, () => {
  it('passes the binding no key it does not declare', () => {
    assert.deepEqual(
      audit.ignored.map((row) => `${row.tool}: ${row.binding} drops ${row.key}`),
      [],
      'the binding silently drops these; rename the key, add the field, or remove the parameter',
    );
  });

  // A sweep that stops reaching the binding would pass the check above while
  // judging nothing.
  it('judges most of the catalog', () => {
    assert.equal(audit.tools, ALL_DOMAIN_TOOLS.length, 'a tool was skipped');
    assert.ok(
      audit.reachedBinding >= 650,
      `only ${audit.reachedBinding} of ${audit.tools} tools reached the binding`,
    );
  });
});

describe('the tool parameter audit', () => {
  const defs = {
    Filter: {
      type: 'object',
      properties: {
        orderId: { type: 'string' },
        lines: { type: 'array', items: { $ref: '#/definitions/Line' } },
        metadata: { type: 'object', additionalProperties: true },
      },
      additionalProperties: false,
    },
    Line: { type: 'object', properties: { sku: { type: 'string' } }, additionalProperties: false },
  };
  const filter = { $ref: '#/definitions/Filter' };

  it('reports a key the binding does not declare', () => {
    assert.deepEqual(ignoredKeys({ orderId: 'o', warehouseId: 1 }, filter, defs, 'filter'), [
      'filter.warehouseId',
    ]);
  });

  it('reports an undeclared key inside a declared list', () => {
    assert.deepEqual(
      ignoredKeys({ lines: [{ sku: 'A' }, { sku: 'B', bin: 'x' }] }, filter, defs, 'filter'),
      ['filter.lines[1].bin'],
    );
  });

  it('tolerates a snake_case spelling sent beside the declared one', () => {
    assert.deepEqual(ignoredKeys({ orderId: 'o', order_id: 'o' }, filter, defs, 'filter'), []);
  });

  it('reports a snake_case spelling sent on its own', () => {
    assert.deepEqual(ignoredKeys({ order_id: 'o' }, filter, defs, 'filter'), ['filter.order_id']);
  });

  it('leaves free-form JSON and unset keys alone', () => {
    assert.deepEqual(
      ignoredKeys({ metadata: { anything: 1 }, warehouseId: undefined }, filter, defs, 'filter'),
      [],
    );
  });

  it('samples optional parameters as well as required ones', () => {
    const tool = ALL_DOMAIN_TOOLS.find((t) => t.name === 'list_pack_tasks');
    const params = fullShape(tool.inputSchema);
    assert.deepEqual(Object.keys(params).sort(), Object.keys(tool.inputSchema).sort());
  });
});
