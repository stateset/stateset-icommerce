#!/usr/bin/env node
/**
 * Validates `bindings/generator/spec.yaml` against the real Node (`bindings/node`)
 * and Python (`bindings/python`) binding source trees so spec-vs-binding drift is
 * surfaced mechanically instead of silently rotting.
 *
 * Usage:
 *   node scripts/ci/check_binding_spec.mjs [--json]
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, '../..');
const SPEC_PATH = path.join(ROOT, 'bindings/generator/spec.yaml');
const NODE_DOMAINS_DIR = path.join(ROOT, 'bindings/node/src/domains');
const PYTHON_SRC_DIR = path.join(ROOT, 'bindings/python/src');

function parseSpecDomains(yamlText) {
  const domains = [];
  let current = null;
  let inDomains = false;
  let inMethods = false;

  for (const rawLine of yamlText.split('\n')) {
    const line = rawLine.replace(/#.*$/, '');
    if (/^domains:\s*$/.test(line)) {
      inDomains = true;
      inMethods = false;
      continue;
    }
    if (/^[a-zA-Z0-9_]+:\s*/.test(line)) {
      inDomains = false;
      inMethods = false;
      continue;
    }
    if (!inDomains) continue;

    const domainMatch = line.match(/^\s{2}-\s+name:\s+([a-z0-9_]+)/i);
    if (domainMatch) {
      if (current) domains.push(current);
      current = { name: domainMatch[1], methods: [] };
      inMethods = false;
      continue;
    }
    if (!current) continue;
    if (/^\s{4}methods:\s*$/.test(line)) {
      inMethods = true;
      continue;
    }
    if (inMethods) {
      const methodMatch = line.match(/^\s{6}-\s+([a-z0-9_]+)\s*:/i);
      if (methodMatch) {
        current.methods.push(methodMatch[1]);
      } else if (/^\s{0,4}\S/.test(line)) {
        inMethods = false;
      }
    }
  }
  if (current) domains.push(current);
  return domains;
}

function collectSourceText(dir) {
  if (!fs.existsSync(dir)) return '';
  let out = '';
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out += collectSourceText(full);
    } else if (entry.name.endsWith('.rs') || entry.name.endsWith('.d.ts')) {
      out += `\n${fs.readFileSync(full, 'utf8')}`;
    }
  }
  return out;
}

function toCamel(snake) {
  return snake.replace(/_([a-z])/g, (_, ch) => ch.toUpperCase());
}

export function checkBindingSpec() {
  const specText = fs.readFileSync(SPEC_PATH, 'utf8');
  const domains = parseSpecDomains(specText);
  const nodeSrc = collectSourceText(NODE_DOMAINS_DIR);
  const pythonSrc = collectSourceText(PYTHON_SRC_DIR);

  const report = domains.map((domain) => {
    const missingInNode = [];
    const missingInPython = [];
    for (const method of domain.methods) {
      const camel = toCamel(method);
      const hasNode =
        nodeSrc.includes(`fn ${method}(`) ||
        nodeSrc.includes(`fn ${camel}(`) ||
        nodeSrc.includes(`js_name = "${camel}"`);
      const hasPython = pythonSrc.includes(`fn ${method}(`);
      if (!hasNode) missingInNode.push(method);
      if (!hasPython) missingInPython.push(method);
    }
    return {
      domain: domain.name,
      methodCount: domain.methods.length,
      missingInNode,
      missingInPython,
    };
  });

  const totalMethods = report.reduce((acc, r) => acc + r.methodCount, 0);
  const nodeMissing = report.reduce((acc, r) => acc + r.missingInNode.length, 0);
  const pythonMissing = report.reduce((acc, r) => acc + r.missingInPython.length, 0);

  return {
    specPath: path.relative(ROOT, SPEC_PATH),
    domainCount: domains.length,
    totalMethods,
    nodeCoveragePct: totalMethods ? Number((((totalMethods - nodeMissing) / totalMethods) * 100).toFixed(1)) : 100,
    pythonCoveragePct: totalMethods ? Number((((totalMethods - pythonMissing) / totalMethods) * 100).toFixed(1)) : 100,
    domains: report,
  };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const result = checkBindingSpec();
  if (process.argv.includes('--json')) {
    console.log(JSON.stringify(result, null, 2));
  } else {
    console.log(`Binding Spec Sync Report (${result.specPath})`);
    console.log(
      `  Domains: ${result.domainCount} | Methods: ${result.totalMethods} | Node: ${result.nodeCoveragePct}% | Python: ${result.pythonCoveragePct}%`,
    );
    for (const d of result.domains) {
      if (d.missingInNode.length || d.missingInPython.length) {
        console.log(
          `  - ${d.domain}: missing Node=[${d.missingInNode.join(', ')}] Python=[${d.missingInPython.join(', ')}]`,
        );
      }
    }
  }
}
