#!/usr/bin/env node
/**
 * stateset-eval — Run the deterministic agent commerce evaluation suite.
 *
 * Usage:
 *   stateset-eval [--json]
 *   stateset eval [--json]
 */

import { parseArgs } from 'node:util';
import { CLI_VERSION } from '../src/config.js';
import { runAgentEvalSuite } from '../src/evals/agent-eval-suite.js';

const HELP = `
stateset-eval - Run deterministic AI-agent commerce governance evaluations

Usage:
  stateset-eval [options]
  stateset eval [options]

Options:
  --json               Print structured JSON scorecard
  --markdown           Print a GitHub-flavored Markdown scorecard table (CI summaries)
  -v, --version        Show version
  -h, --help           Show this help
`;

const { values } = parseArgs({
  options: {
    json: { type: 'boolean', default: false },
    markdown: { type: 'boolean', default: false },
    version: { type: 'boolean', short: 'v', default: false },
    help: { type: 'boolean', short: 'h', default: false },
  },
  allowPositionals: true,
});

if (values.version) {
  console.log(`stateset-eval v${CLI_VERSION}`);
  process.exit(0);
}
if (values.help) {
  console.log(HELP);
  process.exit(0);
}

const { Commerce } = await import('@stateset/embedded');
const scorecard = await runAgentEvalSuite({ Commerce });

if (values.json) {
  console.log(JSON.stringify(scorecard, null, 2));
} else if (values.markdown) {
  console.log(
    `### StateSet Agent Commerce Eval Scorecard: ${scorecard.passed}/${scorecard.total} (${scorecard.passRate}%)\n`,
  );
  console.log('| Scenario | Description | Status | Duration |');
  console.log('| --- | --- | --- | ---: |');
  for (const s of scorecard.scenarios) {
    console.log(
      `| \`${s.id}\` | ${s.name} | ${s.passed ? 'PASS' : `FAIL: ${s.error}`} | ${s.durationMs}ms |`,
    );
  }
} else {
  console.log(
    `StateSet Agent Commerce Eval Scorecard: ${scorecard.passed}/${scorecard.total} passed (${scorecard.passRate}%) in ${scorecard.totalDurationMs}ms\n`,
  );
  for (const s of scorecard.scenarios) {
    const icon = s.passed ? 'PASS' : 'FAIL';
    const extra = s.passed ? `${s.durationMs}ms` : s.error;
    console.log(`  [${icon}] ${s.id.padEnd(28)} ${s.name} (${extra})`);
  }
}

process.exit(scorecard.failed === 0 ? 0 : 1);
