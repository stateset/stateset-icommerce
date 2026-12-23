/**
 * Exhaustive validation of all 100 Superlogical Rex × StateSet iCommerce
 * playbooks against live MCP tools, datasets, presets, specialized agents, and
 * Rex `rex.ui.pick` icon contracts.
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { ALL_DOMAIN_TOOLS } from '../../src/tools/domain-registry.js';
import { AGENTIC_RUNTIME_TOOLS } from '../../src/mcp/agentic-runtime-tools.js';
import { AGENT_TOOL_CATEGORIES } from '../../src/tools/index.js';
import {
  REX_DATA_DATASETS,
  REX_DATA_GROUPS,
  REX_PLAYBOOKS,
  REX_PLAYBOOK_CATEGORIES,
  REX_VALID_PICK_ICONS,
  WORKSPACE_PRESETS,
  buildRexPlaybookPrompt,
  getRexPlaybook,
  listRexPlaybooks,
} from '../../src/rex/index.js';

const ALL_TOOL_NAMES = new Set([
  ...ALL_DOMAIN_TOOLS.map((t) => t.name),
  ...AGENTIC_RUNTIME_TOOLS.map((t) => t.name),
]);
const VALID_DATASETS = new Set([...REX_DATA_DATASETS, ...Object.keys(REX_DATA_GROUPS)]);
const VALID_PRESETS = new Set(WORKSPACE_PRESETS);
const VALID_AGENTS = new Set(Object.keys(AGENT_TOOL_CATEGORIES));
const VALID_ICONS = new Set(REX_VALID_PICK_ICONS);
const VALID_CATEGORIES = new Set(REX_PLAYBOOK_CATEGORIES.map((c) => c.id));

describe('100 Superlogical Rex × StateSet iCommerce Playbooks', () => {
  it('defines exactly 100 playbooks (10 categories × 10 workflows) with unique IDs and contiguous numbering', () => {
    assert.equal(REX_PLAYBOOK_CATEGORIES.length, 10);
    assert.equal(REX_PLAYBOOKS.length, 100);

    const seenIds = new Set();
    const countsByCategory = new Map();

    for (let i = 0; i < REX_PLAYBOOKS.length; i++) {
      const pb = REX_PLAYBOOKS[i];
      assert.equal(pb.number, i + 1, `expected contiguous number ${i + 1} for ${pb.id}`);
      assert.equal(seenIds.has(pb.id), false, `duplicate playbook id: ${pb.id}`);
      seenIds.add(pb.id);
      assert.ok(VALID_CATEGORIES.has(pb.category), `invalid category on ${pb.id}: ${pb.category}`);
      countsByCategory.set(pb.category, (countsByCategory.get(pb.category) || 0) + 1);
    }

    for (const cat of REX_PLAYBOOK_CATEGORIES) {
      assert.equal(
        countsByCategory.get(cat.id),
        10,
        `expected exactly 10 playbooks in category "${cat.id}"`,
      );
      assert.ok(VALID_ICONS.has(cat.icon), `invalid icon on category ${cat.id}: ${cat.icon}`);
    }
  });

  it('references only real MCP tools, live datasets, workspace presets, specialized agents, and valid Rex icons', () => {
    for (const pb of REX_PLAYBOOKS) {
      assert.ok(pb.title.length >= 5, `short title on ${pb.id}`);
      assert.ok(pb.summary.length >= 15, `short summary on ${pb.id}`);
      assert.ok(VALID_PRESETS.has(pb.preset), `invalid preset on ${pb.id}: ${pb.preset}`);
      assert.ok(VALID_AGENTS.has(pb.agent), `invalid agent on ${pb.id}: ${pb.agent}`);
      assert.ok(VALID_ICONS.has(pb.icon), `invalid Rex icon on ${pb.id}: ${pb.icon}`);
      assert.ok(pb.views.length >= 1, `${pb.id} must declare at least 1 live Rex view`);
      for (const view of pb.views) {
        assert.ok(VALID_DATASETS.has(view), `unknown view "${view}" on playbook ${pb.id}`);
      }
      assert.ok(pb.tools.length >= 2, `${pb.id} must reference at least 2 MCP tools`);
      for (const toolName of pb.tools) {
        assert.ok(
          ALL_TOOL_NAMES.has(toolName),
          `playbook ${pb.id} references unknown MCP tool "${toolName}"`,
        );
      }
    }
  });

  it('supports lookup by number (#1..#100) and ID plus filtering by category, dataset, write posture, and keyword', () => {
    const first = getRexPlaybook(1);
    assert.equal(first?.id, 'orders.click_to_ship');
    assert.equal(getRexPlaybook('#1')?.id, 'orders.click_to_ship');
    assert.equal(getRexPlaybook('ap.three_way_match')?.number, 21);
    assert.equal(getRexPlaybook('#100')?.id, 'governance.compliance_readiness');
    assert.equal(getRexPlaybook('does.not.exist'), null);

    assert.equal(listRexPlaybooks({ category: 'edi' }).length, 10);
    assert.equal(listRexPlaybooks({ category: 'all' }).length, 100);
    assert.ok(listRexPlaybooks({ search: 'dunning' }).some((p) => p.id === 'ar.dunning_cascade'));
    assert.ok(listRexPlaybooks({ dataset: 'bills' }).some((p) => p.id === 'ap.three_way_match'));
    assert.ok(listRexPlaybooks({ requiresApply: false }).length >= 20);
    assert.ok(listRexPlaybooks({ requiresApply: true }).length >= 50);

    const prompt = buildRexPlaybookPrompt(
      first,
      '[Rex Workspace Context]\n- Order ORD-1\n[/Rex Workspace Context]',
    );
    assert.ok(prompt.includes('Order ORD-1'));
    assert.ok(prompt.includes('Click-to-Ship Order'));
  });
});
