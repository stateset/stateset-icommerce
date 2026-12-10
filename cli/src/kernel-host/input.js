import { z } from 'zod';
import { compareDecimals } from '../utils/exact-decimal.js';
import { hostEffectDigest } from '../kernel-host-digest.js';

const forbidden = new Set(['__proto__', 'constructor', 'prototype']);
const secret =
  /^(?:privateKey|signingKey|secret|webhookSecret|hmacKey|authorizationHeader|consumerSecret|consumerKey|apiKey|bearerToken|accessToken|refreshToken|password|mnemonic|seedPhrase)$/i;
const money = new Set(
  (
    'amount amount_usd amountDecimal minimumAmount maxAmount total totalAmount subtotal fees tax ' +
    'unitPrice unit_price unit_price_usd max_total_usd basePrice price priceUsd maxPrice startingBalance budgetDaily budgetMonthly budgetPerTransaction ' +
    'maxSpendPerTx dailySpendLimit monthlySpendLimit reward platformFeePercent percent percentage slippagePct ' +
    'penaltyPercent rate refundAmount'
  ).split(/\s+/),
);
const smallUnits = new Set([
  'x402_create_payment_intent',
  'x402_credit_debit',
  'x402_credit_deposit',
  'x402_execute_agent_payment',
]);
const publicField =
  /^(?:[A-Za-z]+(?:Id|Ids|Address|Currency|Network|Hash)|from|to|buyer|seller|recipient|recipients|payer|asset|network|chain|chainId|token|symbol|currency|status|type|eventType|action|actionType|strategy|scope|steps|items|payments|requests|payload|params|conditions|action|context|quantity|sku|agent_name|agentAddress|agentName|keyType|role|force|active|verifyStrict|requireCertified|minSafetyScore|overwrite|dryRun|applyWrites|keepTransactions|source|onConflict|domains|entities|actionType|repeatInterval|maxExecutions|executeAt|enabledEvents|port|filePath|importPath|backupPath|targetPath|wasmPath|agent_id|order_id|order_id_hash|in_favor_of_seller|token_address|direction|simulate|templateName|olderThanDays|exportPath|splitType|joinStrategy|timeoutMs|keyId|keyType|customTool)$/;
const exact = z
  .string()
  .max(100)
  .regex(/^\d+(?:\.\d+)?$/, 'Use a nonnegative exact decimal string');
const smallest = z.string().max(78).regex(/^\d+$/, 'Use an integer in smallest asset units');

function cleanJson(value, depth = 0) {
  if (depth > 24) throw new Error('Host input exceeds its maximum nesting depth');
  if (value === null || typeof value === 'boolean' || typeof value === 'string') return value;
  if (
    typeof value === 'number' &&
    Number.isFinite(value) &&
    (!Number.isInteger(value) || Number.isSafeInteger(value))
  )
    return value;
  if (Array.isArray(value)) return value.map((v) => cleanJson(v, depth + 1));
  if (
    value &&
    (Object.getPrototypeOf(value) === Object.prototype || Object.getPrototypeOf(value) === null)
  ) {
    return Object.fromEntries(
      Object.entries(value).map(([k, v]) => {
        if (forbidden.has(k) || secret.test(k))
          throw new Error('Host credentials and reserved keys cannot be supplied as tool input');
        return [k, cleanJson(v, depth + 1)];
      }),
    );
  }
  throw new Error('Host effect arguments must be finite JSON values');
}

function adaptField(schema, key, tool) {
  const def = schema.def;
  if (def?.type === 'optional') return adaptField(schema.unwrap(), key, tool).optional();
  if (def?.type === 'default' && money.has(key)) {
    const value = def.defaultValue;
    return adaptField(schema.unwrap(), key, tool).default(String(value));
  }
  if (money.has(key) && ['number', 'union', 'string', 'pipe'].includes(def?.type)) {
    let base = smallUnits.has(tool) && key === 'amount' ? smallest : exact;
    const choices = def.type === 'union' ? def.options : [schema];
    const originalText = choices.find((v) => v.def.type === 'string' || v.def.type === 'pipe');
    if (originalText)
      base = base.refine((v) => originalText.safeParse(v).success, 'Invalid decimal amount');
    const numeric = choices.find((v) => v.def.type === 'number');
    for (const constraint of numeric?.def.checks ?? []) {
      const { check, value, inclusive } = constraint._zod.def;
      if (check === 'greater_than')
        base = base.refine(
          (v) => compareDecimals(v, String(value)) >= (inclusive ? 0 : 1),
          'Amount below minimum',
        );
      if (check === 'less_than')
        base = base.refine(
          (v) => compareDecimals(v, String(value)) <= (inclusive ? 0 : -1),
          'Amount above maximum',
        );
      if (check === 'number_format' && constraint._zod.def.format === 'safeint')
        base = base.refine((v) => /^\d+$/.test(v), 'Use an integer quantity');
    }
    return base.describe(schema.description ?? 'Exact decimal string');
  }
  if (def?.type === 'array')
    return schema.clone({ ...def, element: adaptField(schema.element, key, tool) });
  if (def?.type === 'object') {
    const shape = Object.fromEntries(
      Object.entries(schema.shape).map(([k, v]) => [k, adaptField(v, k, tool)]),
    );
    return z.strictObject(shape);
  }
  return schema;
}

// The registered MCP schema also governs clients that prevalidate inputs before invocation.
export function strictHostInputShape(tool) {
  return Object.fromEntries(
    Object.entries(tool.inputSchema ?? {})
      .filter(([k]) => !secret.test(k))
      .map(([k, v]) => [k, adaptField(v, k, tool.name)]),
  );
}
export function checkedArgs(tool, input) {
  const json = cleanJson(input);
  if (Buffer.byteLength(JSON.stringify(json)) > 512 * 1024)
    throw new Error('Host effect input exceeds 512 KiB');
  const args = z.strictObject(strictHostInputShape(tool)).parse(json);
  function check(value) {
    if (Array.isArray(value)) return value.forEach(check);
    if (!value || typeof value !== 'object') return;
    for (const [k, v] of Object.entries(value)) {
      if (money.has(k) && v !== null && (typeof v !== 'string' || !exact.safeParse(v).success))
        throw new Error(`Use an exact decimal string for ${k}`);
      check(v);
    }
  }
  check(args);
  return args;
}

export function publicArguments(args) {
  function project(value, key) {
    if (Array.isArray(value)) {
      if (value.length > 100) return { count: value.length, digest: hostEffectDigest(value) };
      return value.map((v) => project(v, key));
    }
    if (value !== null && typeof value === 'object') {
      return Object.fromEntries(
        Object.entries(value).map(([k, v]) =>
          publicField.test(k) || money.has(k)
            ? [k, project(v, k)]
            : [k + '_digest', hostEffectDigest(v)],
        ),
      );
    }
    if (typeof value === 'string' && (value.length > 256 || /[?\r\n]/.test(value)))
      return { digest: hostEffectDigest(value) };
    return value;
  }
  return project(args, '');
}

export function deepFreeze(value) {
  if (value && typeof value === 'object') {
    for (const v of Object.values(value)) deepFreeze(v);
    Object.freeze(value);
  }
  return value;
}
