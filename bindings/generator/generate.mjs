#!/usr/bin/env node
/**
 * Declarative Binding Interface Generator (`bindings/generator/spec.yaml`)
 *
 * Reads `bindings/generator/spec.yaml` and generates:
 *   - TypeScript declarations (`commerce.generated.d.ts`)
 *   - Python typing stubs (`commerce_generated.pyi`)
 *   - Go typed client interfaces (`commerce_generated.go`)
 *   - OpenAPI 3.1 JSON (`openapi.generated.json`)
 *   - Machine-readable IR (`ir.json`)
 *
 * Usage:
 *   node bindings/generator/generate.mjs --out <dir>
 *   node bindings/generator/generate.mjs --check
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const DEFAULT_SPEC = path.join(__dirname, 'spec.yaml');

/**
 * Parse `bindings/generator/spec.yaml` into a structured IR.
 * Zero external YAML dependency — supports the exact subset used in spec.yaml.
 *
 * @param {string} yamlText
 */
export function parseBindingSpec(yamlText) {
  let name = 'stateset-icommerce';
  let version = '0.0.0';
  const domains = [];
  let current = null;
  let inDomains = false;
  let inMethods = false;

  for (const rawLine of yamlText.split('\n')) {
    const line = rawLine.replace(/#.*$/, '');
    const nameMatch = line.match(/^name:\s*"?([^"\n]+)"?\s*$/);
    if (nameMatch) {
      name = nameMatch[1].trim();
      continue;
    }
    const verMatch = line.match(/^version:\s*"?([^"\n]+)"?\s*$/);
    if (verMatch) {
      version = verMatch[1].trim();
      continue;
    }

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
      current = { name: domainMatch[1], model: null, methods: [] };
      inMethods = false;
      continue;
    }
    if (!current) continue;

    const modelMatch = line.match(/^\s{4}model:\s+([A-Za-z0-9_]+)/);
    if (modelMatch) {
      current.model = modelMatch[1];
      continue;
    }
    if (/^\s{4}methods:\s*$/.test(line)) {
      inMethods = true;
      continue;
    }
    if (inMethods) {
      const methodMatch = line.match(/^\s{6}-\s+([a-z0-9_]+)\s*:\s*(.+?)\s*->\s*(.+)\s*$/i);
      if (methodMatch) {
        current.methods.push({
          name: methodMatch[1].trim(),
          input: methodMatch[2].trim(),
          output: methodMatch[3].trim(),
        });
      } else if (/^\s{0,4}\S/.test(line)) {
        inMethods = false;
      }
    }
  }
  if (current) domains.push(current);

  return { name, version, domains };
}

function toCamel(snake) {
  return snake.replace(/_([a-z0-9])/g, (_, ch) => ch.toUpperCase());
}

function toPascal(snake) {
  const c = toCamel(snake);
  return c.charAt(0).toUpperCase() + c.slice(1);
}

function isStringParamName(s) {
  return (
    s === 'String' ||
    s === 'str' ||
    s === 'id' ||
    s === 'sku' ||
    s === 'Decimal' ||
    s === 'reason' ||
    s === 'code' ||
    s === 'period' ||
    s === 'granularity' ||
    s === 'base' ||
    s === 'quote' ||
    s === 'category' ||
    s === 'amount' ||
    s === 'unit_price' ||
    /_(id|hex|json|code|number)$/.test(s)
  );
}

function isIntParamName(s) {
  return (
    s === 'i32' ||
    s === 'i64' ||
    s === 'u32' ||
    s === 'u64' ||
    s === 'usize' ||
    s === 'delta' ||
    s === 'limit' ||
    s === 'quantity' ||
    s === 'threshold' ||
    s === 'days_ahead' ||
    s === 'units_produced' ||
    s === 'required_threshold'
  );
}

function isBytesParamName(s) {
  return s === 'private_key' || s === 'Vec<u8>';
}

function mapRustTypeToTs(t) {
  const s = t.trim();
  if (s === '()') return 'void';
  if (isBytesParamName(s)) return 'Uint8Array';
  if (isIntParamName(s) || s === 'f64') {
    return 'number';
  }
  if (s === 'bool') return 'boolean';
  if (isStringParamName(s)) {
    return 'string';
  }
  const opt = s.match(/^Option<(.+)>$/);
  if (opt) return `${mapRustTypeToTs(opt[1])} | null`;
  const vec = s.match(/^Vec<(.+)>$/);
  if (vec) return `Array<${mapRustTypeToTs(vec[1])}>`;
  return 'Record<string, unknown>';
}

function mapRustTypeToPy(t) {
  const s = t.trim();
  if (s === '()') return 'None';
  if (isBytesParamName(s)) return 'bytes';
  if (isIntParamName(s)) return 'int';
  if (s === 'f64') return 'float';
  if (s === 'bool') return 'bool';
  if (isStringParamName(s)) return 'str';
  const opt = s.match(/^Option<(.+)>$/);
  if (opt) return `Optional[${mapRustTypeToPy(opt[1])}]`;
  const vec = s.match(/^Vec<(.+)>$/);
  if (vec) return `list[${mapRustTypeToPy(vec[1])}]`;
  return 'dict[str, Any]';
}

function parseParamsTs(input) {
  const s = input.trim();
  if (s === '()') return '';
  if (s.startsWith('(') && s.endsWith(')')) {
    return s
      .slice(1, -1)
      .split(',')
      .map((part, idx) => {
        const clean = part.trim();
        const optional = clean.endsWith('?');
        const base = optional ? clean.slice(0, -1) : clean;
        const paramName = /^[a-z]/.test(base) ? toCamel(base) : `arg${idx + 1}`;
        return `${paramName}${optional ? '?' : ''}: ${mapRustTypeToTs(base)}`;
      })
      .join(', ');
  }
  const optional = s.endsWith('?');
  const base = optional ? s.slice(0, -1) : s;
  const paramName = /^[a-z]/.test(base) ? toCamel(base) : 'input';
  return `${paramName}${optional ? '?' : ''}: ${mapRustTypeToTs(base)}`;
}

function parseParamsPy(input) {
  const s = input.trim();
  if (s === '()') return 'self';
  if (s.startsWith('(') && s.endsWith(')')) {
    const args = s
      .slice(1, -1)
      .split(',')
      .map((part, idx) => {
        const clean = part.trim();
        const optional = clean.endsWith('?');
        const base = optional ? clean.slice(0, -1) : clean;
        const paramName = /^[a-z]/.test(base) ? base : `arg_${idx + 1}`;
        return optional
          ? `${paramName}: Optional[${mapRustTypeToPy(base)}] = None`
          : `${paramName}: ${mapRustTypeToPy(base)}`;
      });
    return `self, ${args.join(', ')}`;
  }
  const optional = s.endsWith('?');
  const base = optional ? s.slice(0, -1) : s;
  const paramName = /^[a-z]/.test(base) ? base : 'input';
  return optional
    ? `self, ${paramName}: Optional[${mapRustTypeToPy(base)}] = None`
    : `self, ${paramName}: ${mapRustTypeToPy(base)}`;
}

/**
 * Emit TypeScript declaration file from parsed IR.
 */
export function emitTypeScriptDeclarations(ir) {
  const lines = [
    `// AUTO-GENERATED from bindings/generator/spec.yaml (v${ir.version}) — DO NOT EDIT`,
    '',
  ];
  for (const domain of ir.domains) {
    const iface = `${toPascal(domain.name)}Client`;
    lines.push(`export interface ${iface} {`);
    for (const m of domain.methods) {
      lines.push(
        `  ${toCamel(m.name)}(${parseParamsTs(m.input)}): Promise<${mapRustTypeToTs(m.output)}>;`,
      );
    }
    lines.push('}', '');
  }
  lines.push('export interface GeneratedCommerceClient {');
  for (const domain of ir.domains) {
    lines.push(`  readonly ${toCamel(domain.name)}: ${toPascal(domain.name)}Client;`);
  }
  lines.push('}', '');
  return lines.join('\n');
}

/**
 * Emit Python `.pyi` typing stub from parsed IR.
 */
export function emitPythonStubs(ir) {
  const lines = [
    `# AUTO-GENERATED from bindings/generator/spec.yaml (v${ir.version}) — DO NOT EDIT`,
    'from typing import Any, Optional',
    '',
  ];
  for (const domain of ir.domains) {
    const cls = `${toPascal(domain.name)}Client`;
    lines.push(`class ${cls}:`);
    if (domain.methods.length === 0) {
      lines.push('    pass');
    } else {
      for (const m of domain.methods) {
        lines.push(`    def ${m.name}(${parseParamsPy(m.input)}) -> ${mapRustTypeToPy(m.output)}: ...`);
      }
    }
    lines.push('');
  }
  lines.push('class GeneratedCommerceClient:');
  for (const domain of ir.domains) {
    lines.push(`    ${domain.name}: ${toPascal(domain.name)}Client`);
  }
  lines.push('');
  return lines.join('\n');
}

/**
 * Emit Go typed client interfaces from parsed IR.
 */
export function emitGoInterfaces(ir) {
  const mapRustTypeToGo = (t) => {
    const s = t.trim();
    if (s === '()') return 'error';
    if (isBytesParamName(s)) return '[]byte';
    if (s === 'i32' || s === 'u32' || isIntParamName(s)) return 'int32';
    if (s === 'i64' || s === 'u64' || s === 'usize') return 'int64';
    if (s === 'f64') return 'float64';
    if (s === 'bool') return 'bool';
    if (isStringParamName(s)) {
      return 'string';
    }
    const opt = s.match(/^Option<(.+)>$/);
    if (opt) return `*${mapRustTypeToGo(opt[1])}`;
    const vec = s.match(/^Vec<(.+)>$/);
    if (vec) return `[]${mapRustTypeToGo(vec[1])}`;
    return 'map[string]any';
  };
  const parseParamsGo = (input) => {
    const s = input.trim();
    if (s === '()') return 'ctx context.Context';
    if (s.startsWith('(') && s.endsWith(')')) {
      const args = s
        .slice(1, -1)
        .split(',')
        .map((part, idx) => {
          const clean = part.trim().replace(/\?$/, '');
          const name = /^[a-z]/.test(clean) ? toCamel(clean) : `arg${idx + 1}`;
          return `${name} ${mapRustTypeToGo(clean)}`;
        });
      return `ctx context.Context, ${args.join(', ')}`;
    }
    const clean = s.replace(/\?$/, '');
    const name = /^[a-z]/.test(clean) ? toCamel(clean) : 'input';
    return `ctx context.Context, ${name} ${mapRustTypeToGo(clean)}`;
  };

  const lines = [
    `// Code generated from bindings/generator/spec.yaml (v${ir.version}); DO NOT EDIT.`,
    'package stateset',
    '',
    'import "context"',
    '',
  ];
  for (const domain of ir.domains) {
    lines.push(`type ${toPascal(domain.name)}Client interface {`);
    for (const m of domain.methods) {
      const ret = m.output.trim() === '()' ? 'error' : `(${mapRustTypeToGo(m.output)}, error)`;
      lines.push(`\t${toPascal(m.name)}(${parseParamsGo(m.input)}) ${ret}`);
    }
    lines.push('}', '');
  }
  lines.push('type GeneratedCommerceClient interface {');
  for (const domain of ir.domains) {
    lines.push(`\t${toPascal(domain.name)}() ${toPascal(domain.name)}Client`);
  }
  lines.push('}', '');
  return lines.join('\n');
}

/**
 * Emit OpenAPI 3.1 JSON document from parsed IR.
 */
export function emitOpenApiSpec(ir) {
  const paths = {};
  for (const domain of ir.domains) {
    for (const m of domain.methods) {
      const isRead =
        /^(get|list|count|search|find|check|checkpoint|export_bundle|export_state_proof|verify_chain)/i.test(
          m.name,
        );
      const opPath = `/api/v1/${domain.name}/${m.name}`;
      paths[opPath] = {
        [isRead ? 'get' : 'post']: {
          operationId: `${domain.name}_${m.name}`,
          tags: [domain.name],
          summary: `${domain.name}.${m.name}`,
          responses: {
            200: {
              description: `${m.output}`,
            },
          },
        },
      };
    }
  }
  return `${JSON.stringify(
    {
      openapi: '3.1.0',
      info: {
        title: `${ir.name} API`,
        version: ir.version,
      },
      paths,
    },
    null,
    2,
  )}\n`;
}

export function generateBindings({ specPath = DEFAULT_SPEC, outDir = null } = {}) {
  const ir = parseBindingSpec(fs.readFileSync(specPath, 'utf8'));
  const ts = emitTypeScriptDeclarations(ir);
  const pyi = emitPythonStubs(ir);
  const go = emitGoInterfaces(ir);
  const openapi = emitOpenApiSpec(ir);

  if (outDir) {
    fs.mkdirSync(outDir, { recursive: true });
    fs.writeFileSync(path.join(outDir, 'commerce.generated.d.ts'), ts, 'utf8');
    fs.writeFileSync(path.join(outDir, 'commerce_generated.pyi'), pyi, 'utf8');
    fs.writeFileSync(path.join(outDir, 'commerce_generated.go'), go, 'utf8');
    fs.writeFileSync(path.join(outDir, 'openapi.generated.json'), openapi, 'utf8');
    fs.writeFileSync(path.join(outDir, 'ir.json'), `${JSON.stringify(ir, null, 2)}\n`, 'utf8');
  }
  return { ir, ts, pyi, go, openapi };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const outIdx = process.argv.indexOf('--out');
  const outDir = outIdx >= 0 ? path.resolve(process.argv[outIdx + 1]) : null;
  const { ir } = generateBindings({ outDir });
  const totalMethods = ir.domains.reduce((n, d) => n + d.methods.length, 0);
  console.log(
    `Generated bindings IR from spec.yaml (v${ir.version}): ${ir.domains.length} domains, ${totalMethods} methods${
      outDir ? ` -> ${outDir}` : ''
    }`,
  );
}
