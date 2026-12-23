#!/usr/bin/env node
/**
 * Does every parameter a tool accepts reach the engine?
 *
 * The native binding takes plain objects and reads the keys it declares. A key
 * it does not declare is dropped without an error, so a tool can advertise a
 * filter or a field, accept it, and return a result that never used it: a list
 * "filtered by warehouse" that returns every warehouse, a record "created with
 * a schedule" that has none.
 *
 * This calls every tool through the real server with every parameter its
 * schema declares, records what the handler hands to the binding, and compares
 * each object against the binding's own declared input
 * (bindings/node/tool-descriptors.json, generated from the Rust types).
 *
 * It sees the calls a handler makes with synthetic input on a fresh store. A
 * tool that refuses before it reaches the binding, or reaches it only on a
 * later step, is not judged; `reachedBinding` says how many were.
 *
 *   node scripts/tool-params-audit.mjs [--only name,name]
 */

import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';

import { createStatesetMcpServer } from '../src/mcp-server.js';
import { ALL_DOMAIN_TOOLS } from '../src/tools/domain-registry.js';
import { sample } from './mcp-tool-smoke.mjs';

const DESCRIPTORS_URL = new URL('../../bindings/node/tool-descriptors.json', import.meta.url);

// ---------------------------------------------------------------------------
// Input: every parameter, not only the required ones
// ---------------------------------------------------------------------------

function full(schema, key = '') {
  const def = schema?._zod?.def;
  switch (def?.type) {
    case 'optional':
    case 'nullable':
    case 'nonoptional':
    case 'readonly':
    case 'catch':
    case 'default':
    case 'prefault':
      return full(def.innerType, key);
    case 'object': {
      const out = {};
      for (const [k, s] of Object.entries(def.shape ?? {})) out[k] = full(s, k);
      return out;
    }
    case 'array':
      return [full(def.element, key)];
    case 'union':
      return full(def.options[0], key);
    default:
      return sample(schema, key);
  }
}

/** Every field of a tool's input shape, optional ones included. */
export function fullShape(shape) {
  return Object.fromEntries(Object.entries(shape ?? {}).map(([k, s]) => [k, full(s, k)]));
}

// ---------------------------------------------------------------------------
// Judgement: keys the binding does not declare
// ---------------------------------------------------------------------------

const camelCase = (key) => key.replace(/_+([a-zA-Z0-9])/g, (_, c) => c.toUpperCase());

/** Resolve a JSON schema node to the object definitions it may be. */
function objectSchemas(node, defs, seen = new Set()) {
  if (!node || typeof node !== 'object') return [];
  if (node.$ref) {
    const name = node.$ref.split('/').pop();
    if (seen.has(name)) return [];
    seen.add(name);
    return objectSchemas(defs[name], defs, seen);
  }
  const out = [];
  for (const alt of [...(node.anyOf ?? []), ...(node.oneOf ?? []), ...(node.allOf ?? [])]) {
    out.push(...objectSchemas(alt, defs, seen));
  }
  if (node.type === 'object' || node.properties) out.push(node);
  return out;
}

function itemSchema(node, defs) {
  const resolved = node?.$ref ? defs[node.$ref.split('/').pop()] : node;
  return resolved?.items ?? (resolved?.anyOf ?? []).find((alt) => alt.items)?.items ?? null;
}

/**
 * Paths in `value` that `node` (a JSON schema from the binding's descriptors)
 * does not declare.
 *
 * A snake_case key is tolerated when its camelCase twin is declared and sent
 * alongside it: several tools send both spellings, and the binding reads the
 * one it knows. Free-form JSON and undeclared shapes are not judged.
 *
 * @param {unknown} value
 * @param {object|undefined} node
 * @param {Record<string, object>} defs
 * @param {string} at
 * @param {string[]} [found]
 * @returns {string[]}
 */
export function ignoredKeys(value, node, defs, at, found = []) {
  if (Array.isArray(value)) {
    const items = itemSchema(node, defs);
    if (items) value.forEach((v, i) => ignoredKeys(v, items, defs, `${at}[${i}]`, found));
    return found;
  }
  if (!value || typeof value !== 'object' || value instanceof Date || Buffer.isBuffer(value)) {
    return found;
  }
  const declared = objectSchemas(node, defs).filter((s) => s.properties);
  if (declared.length === 0) return found;
  const props = Object.assign({}, ...declared.map((s) => s.properties));
  const open = declared.some((s) => s.additionalProperties && s.additionalProperties !== false);
  for (const [key, v] of Object.entries(value)) {
    if (v === undefined) continue;
    if (key in props) {
      ignoredKeys(v, props[key], defs, `${at}.${key}`, found);
      continue;
    }
    if (open) continue;
    const twin = camelCase(key);
    if (twin !== key && twin in props && value[twin] !== undefined) continue;
    found.push(`${at}.${key}`);
  }
  return found;
}

// ---------------------------------------------------------------------------
// Run
// ---------------------------------------------------------------------------

/**
 * @param {object} [options]
 * @param {Set<string>|null} [options.only] - restrict the sweep to these tool names
 * @param {number} [options.timeoutMs]
 * @returns {Promise<{ tools: number, reachedBinding: number, calls: number,
 *   ignored: Array<{ tool: string, binding: string, key: string }> }>}
 */
export async function runParamsAudit({ only = null, timeoutMs = 8_000 } = {}) {
  const descriptors = JSON.parse(readFileSync(DESCRIPTORS_URL, 'utf8'));
  const defs = descriptors.definitions;
  const byName = new Map(descriptors.tools.map((t) => [t.name, t]));
  const modules = new Set(descriptors.tools.map((t) => t.name.split('.')[0]));

  const dir = mkdtempSync(path.join(os.tmpdir(), 'tool-params-'));
  const dbPath = path.join(dir, 'store.db');
  // A fresh home and working directory, for the reasons mcp-tool-smoke gives.
  const home = path.join(dir, 'home');
  mkdirSync(home);
  const savedHome = { HOME: process.env.HOME, USERPROFILE: process.env.USERPROFILE };
  process.env.HOME = home;
  process.env.USERPROFILE = home;
  const savedCwd = process.cwd();
  process.chdir(dir);
  // Synthetic input names hosts that do not exist; nothing here should dial out.
  const savedFetch = globalThis.fetch;
  globalThis.fetch = async () => {
    throw new Error('network disabled in the tool parameter audit');
  };

  const { Commerce } = createRequire(import.meta.url)('@stateset/embedded');
  const real = new Commerce(dbPath);
  let current = null;
  const calls = [];
  const wrapped = new Map();
  const commerce = new Proxy(real, {
    get(target, prop) {
      const value = Reflect.get(target, prop, target);
      if (typeof prop !== 'string') return value;
      if (typeof value === 'function') return value.bind(target);
      if (!value || typeof value !== 'object' || !modules.has(prop)) return value;
      if (!wrapped.has(prop)) {
        wrapped.set(
          prop,
          new Proxy(value, {
            get(mod, method) {
              const fn = Reflect.get(mod, method, mod);
              if (typeof fn !== 'function' || typeof method !== 'string') return fn;
              return (...args) => {
                calls.push({ tool: current, binding: `${prop}.${method}`, args });
                return fn.apply(mod, args);
              };
            },
          }),
        );
      }
      return wrapped.get(prop);
    },
  });

  let ran = 0;
  try {
    const server = createStatesetMcpServer({
      commerce,
      dbPath,
      allowApply: true,
      toolProfile: 'all',
      actorId: 'audit-operator',
    });
    for (const tool of ALL_DOMAIN_TOOLS) {
      if (only && !only.has(tool.name)) continue;
      current = tool.name;
      let params;
      try {
        params = fullShape(tool.inputSchema);
      } catch {
        continue;
      }
      ran += 1;
      let timer;
      await Promise.race([
        server.executeTool(tool.name, params).catch(() => {}),
        new Promise((resolve) => {
          timer = setTimeout(resolve, timeoutMs);
          timer.unref?.();
        }),
      ]);
      clearTimeout(timer);
    }
  } finally {
    globalThis.fetch = savedFetch;
    process.chdir(savedCwd);
    for (const [key, value] of Object.entries(savedHome)) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
    rmSync(dir, { recursive: true, force: true });
  }

  const seen = new Set();
  const reached = new Set();
  const ignored = [];
  for (const { tool, binding, args } of calls) {
    const descriptor = byName.get(binding);
    if (!descriptor) continue;
    reached.add(tool);
    args.forEach((arg, i) => {
      const name = descriptor.positional[i];
      if (!name) return;
      for (const key of ignoredKeys(arg, descriptor.parameters.properties[name], defs, name)) {
        const id = `${tool}\t${binding}\t${key}`;
        if (seen.has(id)) continue;
        seen.add(id);
        ignored.push({ tool, binding, key });
      }
    });
  }
  ignored.sort((a, b) => `${a.tool}\t${a.key}`.localeCompare(`${b.tool}\t${b.key}`));
  return { tools: ran, reachedBinding: reached.size, calls: calls.length, ignored };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const args = process.argv.slice(2);
  const onlyAt = args.indexOf('--only');
  const only = onlyAt >= 0 ? new Set(args[onlyAt + 1].split(',')) : null;
  const { ignored, ...counts } = await runParamsAudit({ only });
  console.log(JSON.stringify({ ...counts, ignoredKeys: ignored.length }));
  for (const row of ignored)
    console.log(`${row.tool.padEnd(36)} ${row.binding.padEnd(34)} ${row.key}`);
  process.exit(ignored.length === 0 ? 0 : 1);
}
