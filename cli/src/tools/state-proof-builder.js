/**
 * Authoritative CNSA 2.0 (SHA-384) store state-proof builder shared by:
 * - `GET /api/ops/state-proof` (`cli/src/server/routes/ops.js`)
 * - MCP `audit_export_state_proof` (`cli/src/tools/audit.js`)
 * - MCP resource `stateset://store/state-proof` (`cli/src/mcp/spec-primitives.js`)
 *
 * Prefers the native Rust `commerce.kernelAudit.exportStateProof()` when
 * available so the proof reflects SQLite's exact orders, inventory balances,
 * posted GL trial balance, and kernel audit chain. Falls back to exact
 * arbitrary-precision BigInt decimal aggregation when running against partial
 * or mocked commerce objects.
 */

import {
  computeStateProofLeafSha384,
  computeStateProofMerkleRootSha384,
} from '../../bin/stateset-verify.js';

const DECIMAL_RE = /^([+-]?)(\d+)(?:\.(\d+))?$/;

function parseExactDecimal(raw) {
  const s = String(raw ?? '0').trim();
  const m = DECIMAL_RE.exec(s);
  if (!m) return { digits: 0n, scale: 0 };
  const neg = m[1] === '-';
  const intPart = m[2];
  const fracPart = m[3] || '';
  const combined = BigInt(intPart + fracPart);
  return {
    digits: neg ? -combined : combined,
    scale: fracPart.length,
  };
}

function formatExactDecimal(digits, scale, { minDecimals = 0, trimTrailingZeros = false } = {}) {
  const neg = digits < 0n;
  const abs = neg ? -digits : digits;
  let frac = '';
  let intStr;
  if (scale === 0) {
    intStr = abs.toString();
  } else {
    const padded = abs.toString().padStart(scale + 1, '0');
    intStr = padded.slice(0, padded.length - scale);
    frac = padded.slice(padded.length - scale);
  }
  if (trimTrailingZeros) {
    frac = frac.replace(/0+$/, '');
  }
  if (minDecimals > frac.length) {
    frac = frac.padEnd(minDecimals, '0');
  }
  const sign = neg && abs > 0n ? '-' : '';
  return frac.length > 0 ? `${sign}${intStr}.${frac}` : `${sign}${intStr}`;
}

export function addExactDecimalStrings(a, b, { minDecimals = 0, trimTrailingZeros = false } = {}) {
  const pa = parseExactDecimal(a);
  const pb = parseExactDecimal(b);
  const scale = Math.max(pa.scale, pb.scale);
  const da = pa.digits * 10n ** BigInt(scale - pa.scale);
  const db = pb.digits * 10n ** BigInt(scale - pb.scale);
  return formatExactDecimal(da + db, scale, { minDecimals, trimTrailingZeros });
}

async function defaultSafeList(fn) {
  try {
    const res = await fn?.();
    return Array.isArray(res) ? res : [];
  } catch {
    return [];
  }
}

/**
 * Build an offline-verifiable CNSA 2.0 (SHA-384) store state proof.
 *
 * @param {{
 *   commerce?: any,
 *   storeId?: string,
 *   vesSync?: any,
 *   safeList?: (fn: () => Promise<any>) => Promise<any[]>,
 * }} [options]
 */
export async function buildLiveStateProof({
  commerce = null,
  storeId = 'store:default',
  vesSync = null,
  safeList = defaultSafeList,
} = {}) {
  const resolvedStoreId = storeId || 'store:default';

  // Prefer the authoritative native Rust SQLite proof when the live engine supports it.
  if (typeof commerce?.kernelAudit?.exportStateProof === 'function') {
    try {
      const raw = await commerce.kernelAudit.exportStateProof(resolvedStoreId);
      const parsed = typeof raw === 'string' ? JSON.parse(raw) : raw;
      if (parsed && typeof parsed === 'object' && Array.isArray(parsed.leaves)) {
        return parsed;
      }
    } catch {
      // Fall through to exact JS aggregation if native proof export is unavailable.
    }
  }

  const [orders, skus] = await Promise.all([
    safeList(() => commerce?.orders?.list?.()),
    safeList(() => commerce?.inventory?.list?.()),
  ]);

  const totalsByCurrency = {};
  for (const order of orders) {
    const ccy = String(order?.currency || 'USD').toUpperCase();
    const rawAmt = order?.totalAmountExact ?? order?.totalAmount ?? order?.total_amount ?? '0';
    const prev = totalsByCurrency[ccy] ?? '0';
    totalsByCurrency[ccy] = addExactDecimalStrings(prev, rawAmt, { minDecimals: 2 });
  }

  const onHandBySku = {};
  const hasGetStock = typeof commerce?.inventory?.getStock === 'function';
  for (const item of skus) {
    const sku = item?.sku;
    if (!sku) continue;
    let qtyRaw = item.onHand ?? item.quantityOnHand ?? item.total_on_hand;
    if (qtyRaw === undefined || qtyRaw === null) {
      if (hasGetStock) {
        try {
          const stock = await commerce.inventory.getStock(sku);
          qtyRaw = stock?.totalOnHand ?? stock?.totalAvailable ?? '0';
        } catch {
          qtyRaw = '0';
        }
      } else {
        qtyRaw = '0';
      }
    }
    const prev = onHandBySku[sku] ?? '0';
    onHandBySku[sku] = addExactDecimalStrings(prev, qtyRaw, { trimTrailingZeros: true });
  }

  let glRecordCount = 0;
  let glDebits = '0';
  let glCredits = '0';
  if (typeof commerce?.generalLedger?.getTrialBalance === 'function') {
    try {
      const asOfDate = new Date().toISOString().slice(0, 10);
      const tb = await commerce.generalLedger.getTrialBalance(asOfDate);
      if (tb && typeof tb === 'object') {
        glDebits = String(tb.totalDebitsExact ?? tb.totalDebits ?? tb.total_debits ?? '0');
        glCredits = String(tb.totalCreditsExact ?? tb.totalCredits ?? tb.total_credits ?? '0');
        const debParsed = parseExactDecimal(glDebits);
        const credParsed = parseExactDecimal(glCredits);
        glRecordCount = Number.isFinite(Number(tb.recordCount ?? tb.accountCount))
          ? Number(tb.recordCount ?? tb.accountCount)
          : debParsed.digits !== 0n || credParsed.digits !== 0n
            ? 1
            : 0;
      }
    } catch {
      // Best-effort GL trial balance.
    }
  }

  let chainCheck = { valid: true, entries: 0, head_hash: null };
  if (typeof commerce?.kernelAudit?.verifyChain === 'function') {
    try {
      const raw = await commerce.kernelAudit.verifyChain();
      const parsed = typeof raw === 'string' ? JSON.parse(raw) : raw;
      if (parsed && typeof parsed === 'object') {
        chainCheck = {
          valid: Boolean(parsed.valid ?? true),
          entries: Number(parsed.entries ?? parsed.count ?? 0),
          head_hash: parsed.head_hash ?? parsed.headHash ?? null,
        };
      }
    } catch {
      // Fall through to vesSync if available.
    }
  } else if (vesSync && typeof vesSync.verifyOutboxChain === 'function') {
    const outboxCheck = vesSync.verifyOutboxChain();
    chainCheck = {
      valid: Boolean(outboxCheck?.valid),
      entries: Number(outboxCheck?.entries || 0),
      head_hash: outboxCheck?.head_hash ?? outboxCheck?.headHash ?? null,
    };
  }

  const leaves = [
    {
      domain: 'gl_trial_balance',
      record_count: glRecordCount,
      summary: { total_debits: glDebits, total_credits: glCredits },
    },
    {
      domain: 'inventory_on_hand',
      record_count: skus.length,
      summary: { on_hand_by_sku: onHandBySku },
    },
    {
      domain: 'kernel_audit_chain',
      record_count: chainCheck.entries,
      summary: {
        valid: chainCheck.valid,
        head_hash: chainCheck.head_hash,
        entries: chainCheck.entries,
      },
    },
    {
      domain: 'orders_ledger',
      record_count: orders.length,
      summary: { totals_by_currency: totalsByCurrency },
    },
  ]
    .sort((a, b) => a.domain.localeCompare(b.domain))
    .map((leaf) => ({
      ...leaf,
      checksum_sha384: computeStateProofLeafSha384(leaf.domain, leaf.record_count, leaf.summary),
    }));

  return {
    schema_version: 'stateset.state_proof.v1',
    hash_algorithm: 'sha384-jcs-v1',
    store_id: resolvedStoreId,
    generated_at: new Date().toISOString(),
    audit_chain_head: chainCheck.head_hash,
    audit_chain_entries: chainCheck.entries,
    audit_chain_valid: chainCheck.valid,
    leaves,
    merkle_root_sha384: computeStateProofMerkleRootSha384(leaves),
  };
}
