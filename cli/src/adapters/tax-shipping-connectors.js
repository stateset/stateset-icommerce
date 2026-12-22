/**
 * Tax-Rate CSV & Carrier Rate-Card Adapters
 *
 * Bridges real-world operator spreadsheets & carrier rate tables into native
 * StateSet iCommerce `Tax` (jurisdictions + rates) and `ShippingZones`
 * (zones + zone shipping methods) with exact-decimal validation and
 * preview-by-default (`apply === true`) safety.
 */

import { decimal } from '../tools/providers/money.js';

/**
 * Minimal RFC 4180 CSV parser supporting quoted cells, escaped quotes (`""`),
 * and LF/CRLF line endings with zero external dependencies.
 *
 * @param {string} csvText
 * @returns {Array<Record<string, string>>}
 */
export function parseCsvRecords(csvText) {
  const rows = [];
  let row = [];
  let cell = '';
  let inQuotes = false;

  const text = String(csvText ?? '').replace(/^\uFEFF/, '');
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"' && text[i + 1] === '"') {
        cell += '"';
        i += 1;
      } else if (ch === '"') {
        inQuotes = false;
      } else {
        cell += ch;
      }
    } else if (ch === '"') {
      inQuotes = true;
    } else if (ch === ',') {
      row.push(cell.trim());
      cell = '';
    } else if (ch === '\n' || ch === '\r') {
      if (ch === '\r' && text[i + 1] === '\n') i += 1;
      row.push(cell.trim());
      if (row.some((v) => v.length > 0)) rows.push(row);
      row = [];
      cell = '';
    } else {
      cell += ch;
    }
  }
  if (cell.length > 0 || row.length > 0) {
    row.push(cell.trim());
    if (row.some((v) => v.length > 0)) rows.push(row);
  }

  if (rows.length < 2) return [];
  const headers = rows[0].map((h) => h.trim().toLowerCase());
  return rows.slice(1).map((values) => {
    const rec = {};
    headers.forEach((h, idx) => {
      rec[h] = values[idx] ?? '';
    });
    return rec;
  });
}

/**
 * Import standard jurisdiction tax rates from CSV into native `commerce.tax`.
 *
 * Expected CSV columns:
 *   country_code,state_code,jurisdiction_code,name,rate,tax_type,product_category
 *
 * `rate` is an exact decimal fraction in `[0, 1]` (e.g. `0.0725` for 7.25%).
 *
 * @param {Object} commerce
 * @param {string} csvText
 * @param {{ apply?: boolean, effectiveFrom?: string }} [options]
 */
export async function importTaxRatesCsv(commerce, csvText, options = {}) {
  const { apply = false, effectiveFrom = '2026-01-01' } = options;
  const records = parseCsvRecords(csvText);
  if (records.length === 0) {
    throw new Error('Tax CSV contains no data rows');
  }

  const parsed = records.map((rec, idx) => {
    const countryCode = (rec.country_code || rec.country || '').toUpperCase();
    const stateCode = (rec.state_code || rec.state || '').toUpperCase() || null;
    if (!countryCode) {
      throw new Error(`Row ${idx + 2}: missing required country_code`);
    }
    const rateDec = decimal(rec.rate ?? '');
    if (rateDec.lt(0) || rateDec.gt(1)) {
      throw new Error(`Row ${idx + 2}: tax rate must be between 0 and 1, got ${rec.rate}`);
    }
    const jurisdictionCode =
      rec.jurisdiction_code || (stateCode ? `${countryCode}-${stateCode}` : countryCode);
    const level = stateCode ? 'state' : 'country';
    const name = rec.name || `${jurisdictionCode} Sales Tax`;
    const taxType = rec.tax_type || 'sales_tax';
    const productCategory = rec.product_category || 'standard';

    return {
      countryCode,
      stateCode,
      jurisdictionCode,
      level,
      name,
      rate: rateDec.toString(),
      taxType,
      productCategory,
      effectiveFrom: rec.effective_from || effectiveFrom,
    };
  });

  if (!apply) {
    return {
      status: 'preview',
      applied: false,
      rowCount: parsed.length,
      rates: parsed,
    };
  }

  await commerce.tax.setEnabled(true);
  const createdJurisdictions = [];
  let jurisdictionsReused = 0;
  const createdRates = [];
  let ratesSkippedExisting = 0;

  for (const item of parsed) {
    let jurisdiction = await commerce.tax.getJurisdictionByCode(item.jurisdictionCode);
    if (!jurisdiction) {
      jurisdiction = await commerce.tax.createJurisdiction({
        name: item.name,
        code: item.jurisdictionCode,
        level: item.level,
        countryCode: item.countryCode,
        stateCode: item.stateCode ?? undefined,
      });
      createdJurisdictions.push(jurisdiction);
    } else {
      jurisdictionsReused += 1;
    }

    const existingRates = await commerce.tax.listRates({
      jurisdictionId: jurisdiction.id,
      activeOnly: true,
    });
    const duplicate = existingRates.find(
      (r) =>
        String(r.taxType ?? '').toLowerCase() === item.taxType.toLowerCase() &&
        String(r.productCategory ?? '').toLowerCase() === item.productCategory.toLowerCase() &&
        decimal(r.rate).eq(decimal(item.rate)),
    );
    if (duplicate) {
      ratesSkippedExisting += 1;
      createdRates.push(duplicate);
      continue;
    }

    const rate = await commerce.tax.createRate({
      jurisdictionId: jurisdiction.id,
      taxType: item.taxType,
      productCategory: item.productCategory,
      rateExact: String(item.rate),
      name: item.name,
      effectiveFrom: item.effectiveFrom,
    });
    createdRates.push(rate);
  }

  return {
    status: 'imported',
    applied: true,
    jurisdictionsCreated: createdJurisdictions.length,
    jurisdictionsReused,
    ratesCreated: createdRates.length - ratesSkippedExisting,
    ratesSkippedExisting,
    rates: createdRates,
  };
}

/**
 * Import a structured carrier shipping zone & rate-card table into native
 * `commerce.shippingZones` with exact-decimal base rates and tier conditions.
 *
 * @param {Object} commerce
 * @param {{
 *   zones: Array<{
 *     name: string,
 *     countries: string[],
 *     regions?: string[],
 *     postalCodes?: string[],
 *     priority?: number,
 *     methods: Array<{
 *       name: string,
 *       carrier?: string,
 *       methodType?: 'flat' | 'weight_based' | 'price_based' | 'calculated' | 'free',
 *       baseRate: string,
 *       currency?: string,
 *       minDeliveryDays?: number,
 *       maxDeliveryDays?: number,
 *       conditions?: Array<{
 *         minWeight?: string,
 *         maxWeight?: string,
 *         minPrice?: string,
 *         maxPrice?: string,
 *         rate: string,
 *       }>,
 *     }>,
 *   }>
 * }} rateCard
 * @param {{ apply?: boolean }} [options]
 */
export async function importCarrierRateCard(commerce, rateCard, options = {}) {
  const { apply = false } = options;
  const zones = Array.isArray(rateCard?.zones) ? rateCard.zones : [];
  if (zones.length === 0) {
    throw new Error('Carrier rate card must define at least one shipping zone');
  }

  // Validate exact-decimal rates before performing any writes.
  const normalizedZones = zones.map((zone, zIdx) => {
    if (!zone.name) throw new Error(`Zone #${zIdx + 1}: missing zone name`);
    const methods = Array.isArray(zone.methods) ? zone.methods : [];
    const normalizedMethods = methods.map((m, mIdx) => {
      const baseRate = decimal(m.baseRate ?? '0');
      if (baseRate.lt(0)) {
        throw new Error(`Zone "${zone.name}" method #${mIdx + 1}: negative baseRate`);
      }
      const conditions = Array.isArray(m.conditions)
        ? m.conditions.map((c) => {
            const condRate = decimal(c.rate ?? '0');
            if (condRate.lt(0)) {
              throw new Error(`Zone "${zone.name}" method "${m.name}": negative condition rate`);
            }
            return {
              minWeight: c.minWeight !== undefined ? decimal(c.minWeight).toString() : undefined,
              maxWeight: c.maxWeight !== undefined ? decimal(c.maxWeight).toString() : undefined,
              minPrice: c.minPrice !== undefined ? decimal(c.minPrice).toString() : undefined,
              maxPrice: c.maxPrice !== undefined ? decimal(c.maxPrice).toString() : undefined,
              rate: condRate.toFixed(2),
            };
          })
        : undefined;

      return {
        name: m.name,
        carrier: m.carrier || 'CUSTOM',
        methodType: m.methodType || 'flat',
        baseRate: baseRate.toFixed(2),
        currency: String(m.currency || 'USD').toUpperCase(),
        minDeliveryDays: m.minDeliveryDays,
        maxDeliveryDays: m.maxDeliveryDays,
        conditions,
      };
    });

    return {
      name: zone.name,
      countries: (zone.countries || []).map((c) => c.toUpperCase()),
      regions: zone.regions,
      postalCodes: zone.postalCodes,
      priority: zone.priority ?? zIdx + 1,
      methods: normalizedMethods,
    };
  });

  if (!apply) {
    return {
      status: 'preview',
      applied: false,
      zoneCount: normalizedZones.length,
      methodCount: normalizedZones.reduce((acc, z) => acc + z.methods.length, 0),
      zones: normalizedZones,
    };
  }

  const createdZones = [];
  const createdMethods = [];

  for (const zoneSpec of normalizedZones) {
    const zone = await commerce.shippingZones.create({
      name: zoneSpec.name,
      countries: zoneSpec.countries,
      regions: zoneSpec.regions,
      postalCodes: zoneSpec.postalCodes,
      priority: zoneSpec.priority,
    });
    createdZones.push(zone);

    for (const methodSpec of zoneSpec.methods) {
      const method = await commerce.shippingZones.createMethod({
        zoneId: zone.id,
        name: methodSpec.name,
        carrier: methodSpec.carrier,
        methodType: methodSpec.methodType,
        baseRate: methodSpec.baseRate,
        currency: methodSpec.currency,
        minDeliveryDays: methodSpec.minDeliveryDays,
        maxDeliveryDays: methodSpec.maxDeliveryDays,
        conditions: methodSpec.conditions,
      });
      createdMethods.push(method);
    }
  }

  return {
    status: 'imported',
    applied: true,
    zonesCreated: createdZones.length,
    methodsCreated: createdMethods.length,
    zones: createdZones,
    methods: createdMethods,
  };
}
