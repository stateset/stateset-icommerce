/**
 * Pure-BigInt Regional Jurisdiction Tax Tables & Zone-Based Shipping Calculator
 * for StateSet iCommerce Server.
 *
 * Replaces single-flat storefront tax/shipping with real multi-country/state tax
 * rules (US state sales tax, EU VAT, UK VAT, JP consumption tax, etc.) and
 * country-targeted shipping zones with multiple selectable delivery methods —
 * while falling back cleanly to store defaults when no specific rule matches.
 */

import { currencyMinorDecimals, formatScaledDecimal, parseDecimalToScaled } from './storefront.js';

const COUNTRY_RE = /^(\*|[A-Z]{2})$/;
const REGION_RE = /^[A-Z0-9-]{1,12}$/;
const SLUG_RE = /^[a-z0-9][a-z0-9_-]{0,47}$/;

export function normalizeCountryCode(raw, { allowWildcard = false } = {}) {
  const clean = String(raw || '')
    .trim()
    .toUpperCase();
  if (!clean) return null;
  if (clean === '*') {
    if (!allowWildcard) throw new Error('Wildcard country "*" is not allowed here.');
    return '*';
  }
  if (!COUNTRY_RE.test(clean)) {
    throw new Error(`Invalid ISO-2 country code: "${raw}" (expected e.g. US, DE, GB, JP).`);
  }
  return clean;
}

export function normalizeRegionCode(raw) {
  if (raw === null || raw === undefined || String(raw).trim() === '') return null;
  const clean = String(raw).trim().toUpperCase();
  if (!REGION_RE.test(clean)) {
    throw new Error(`Invalid region/state code: "${raw}" (expected e.g. CA, NY, ON, BY).`);
  }
  return clean;
}

export function normalizeTaxRule(input) {
  const countryCode = normalizeCountryCode(input?.countryCode, { allowWildcard: true });
  if (!countryCode) throw new Error('countryCode is required (ISO-2 or "*").');
  const regionCode = countryCode === '*' ? null : normalizeRegionCode(input?.regionCode);
  const rateBps = Number.parseInt(String(input?.rateBps ?? ''), 10);
  if (!Number.isInteger(rateBps) || rateBps < 0 || rateBps > 5000) {
    throw new Error('rateBps must be an integer between 0 and 5000 (0% to 50%).');
  }
  const label =
    String(input?.label || '')
      .trim()
      .slice(0, 80) ||
    (regionCode
      ? `${countryCode}-${regionCode} Tax`
      : countryCode === '*'
        ? 'Default Tax'
        : `${countryCode} Tax`);
  const id = `${countryCode}:${regionCode || '*'}`;
  return {
    id,
    countryCode,
    regionCode,
    rateBps,
    label,
    taxShipping: Boolean(input?.taxShipping),
  };
}

export function normalizeShippingMethod(input, currency = 'USD') {
  const decimals = currencyMinorDecimals(currency);
  const rawId = String(input?.id || input?.name || 'standard')
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 48);
  const id = SLUG_RE.test(rawId) ? rawId : 'standard';
  const name = String(input?.name || id)
    .trim()
    .slice(0, 80);
  if (!name) throw new Error('Shipping method name is required.');

  const flatScaled = parseDecimalToScaled(String(input?.flatRate ?? '0'), 'flatRate');
  const perItemScaled = parseDecimalToScaled(String(input?.perItemRate ?? '0'), 'perItemRate');
  if (flatScaled < 0n) throw new Error('flatRate cannot be negative.');
  if (perItemScaled < 0n) throw new Error('perItemRate cannot be negative.');

  let freeShippingThreshold = null;
  if (
    input?.freeShippingThreshold !== null &&
    input?.freeShippingThreshold !== undefined &&
    String(input.freeShippingThreshold).trim() !== ''
  ) {
    const threshScaled = parseDecimalToScaled(
      String(input.freeShippingThreshold),
      'freeShippingThreshold',
    );
    if (threshScaled < 0n) throw new Error('freeShippingThreshold cannot be negative.');
    freeShippingThreshold = formatScaledDecimal(threshScaled, decimals);
  }

  const estimatedDays = input?.estimatedDays
    ? String(input.estimatedDays).trim().slice(0, 40)
    : null;

  return {
    id,
    name,
    flatRate: formatScaledDecimal(flatScaled, decimals),
    perItemRate: formatScaledDecimal(perItemScaled, decimals),
    freeShippingThreshold,
    estimatedDays,
  };
}

export function normalizeShippingZone(input, currency = 'USD') {
  const name = String(input?.name || '')
    .trim()
    .slice(0, 80);
  if (!name) throw new Error('Shipping zone name is required.');
  const rawId = String(input?.id || name)
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 48);
  const id = SLUG_RE.test(rawId) ? rawId : 'zone';

  const rawCountries = Array.isArray(input?.countries)
    ? input.countries
    : String(input?.countries || '')
        .split(',')
        .map((c) => c.trim())
        .filter(Boolean);
  if (rawCountries.length === 0) {
    throw new Error('Shipping zone requires at least one country code (or "*").');
  }
  const countries = Array.from(
    new Set(rawCountries.map((c) => normalizeCountryCode(c, { allowWildcard: true }))),
  );

  const rawMethods = Array.isArray(input?.methods) ? input.methods : [];
  if (rawMethods.length === 0) {
    throw new Error('Shipping zone requires at least one shipping method.');
  }
  const seenMethodIds = new Set();
  const methods = [];
  for (const m of rawMethods) {
    const norm = normalizeShippingMethod(m, currency);
    if (seenMethodIds.has(norm.id)) {
      throw new Error(`Duplicate shipping method id "${norm.id}" in zone "${id}".`);
    }
    seenMethodIds.add(norm.id);
    methods.push(norm);
  }

  return { id, name, countries, methods };
}

/**
 * Resolve the most specific tax rule for a destination country + optional state/region.
 * Precedence: (COUNTRY, REGION) > (COUNTRY, null) > ('*', null) > store fallback `taxRateBps`.
 */
export function resolveRegionalTaxRule({
  taxRules = [],
  countryCode = null,
  regionCode = null,
  defaultTaxRateBps = 0,
}) {
  const cleanCountry = countryCode
    ? normalizeCountryCode(countryCode, { allowWildcard: false })
    : null;
  const cleanRegion = cleanCountry ? normalizeRegionCode(regionCode) : null;
  const rules = Array.isArray(taxRules) ? taxRules : [];

  if (cleanCountry && cleanRegion) {
    const exact = rules.find((r) => r.countryCode === cleanCountry && r.regionCode === cleanRegion);
    if (exact) return { ...exact, matched: 'country_region' };
  }
  if (cleanCountry) {
    const countryRule = rules.find((r) => r.countryCode === cleanCountry && !r.regionCode);
    if (countryRule) return { ...countryRule, matched: 'country' };
  }
  const wildcard = rules.find((r) => r.countryCode === '*');
  if (wildcard) return { ...wildcard, matched: 'wildcard' };

  return {
    id: 'default',
    countryCode: cleanCountry || '*',
    regionCode: cleanRegion || null,
    rateBps: Number(defaultTaxRateBps || 0),
    label: 'Tax',
    taxShipping: false,
    matched: 'store_default',
  };
}

/**
 * Resolve matching shipping zone and calculate exact BigInt rates for all available methods.
 */
export function resolveZoneShippingOptions({
  shippingZones = [],
  countryCode = null,
  shippingMethodId = null,
  storefrontConfig = {},
  discountedSubtotalScaled = 0n,
  totalItemQty = 1,
  currency = 'USD',
  inPerson = false,
}) {
  const decimals = currencyMinorDecimals(currency);
  if (inPerson) {
    return {
      zoneId: 'in_person',
      zoneName: 'In-Store Pickup / POS',
      selectedMethod: {
        id: 'in_person',
        name: 'In-Store Pickup',
        amount: formatScaledDecimal(0n, decimals),
        amountScaled: 0n,
        freeApplied: true,
        estimatedDays: 'Immediate',
      },
      availableMethods: [],
    };
  }

  const cleanCountry = countryCode
    ? normalizeCountryCode(countryCode, { allowWildcard: false })
    : null;
  const zones = Array.isArray(shippingZones) ? shippingZones : [];

  let matchedZone = null;
  if (cleanCountry) {
    matchedZone =
      zones.find((z) => Array.isArray(z.countries) && z.countries.includes(cleanCountry)) || null;
  }
  if (!matchedZone) {
    matchedZone =
      zones.find((z) => Array.isArray(z.countries) && z.countries.includes('*')) || null;
  }

  const fallbackMethods = [
    {
      id: 'standard',
      name: 'Standard Shipping',
      flatRate: storefrontConfig.shippingFlatRate || '0.00',
      perItemRate: '0.00',
      freeShippingThreshold: storefrontConfig.freeShippingThreshold ?? null,
      estimatedDays: null,
    },
  ];

  const zoneId = matchedZone ? matchedZone.id : 'default';
  const zoneName = matchedZone ? matchedZone.name : 'Default Shipping';
  const rawMethods =
    matchedZone && matchedZone.methods?.length ? matchedZone.methods : fallbackMethods;

  const qtyBig = BigInt(Math.max(0, Number(totalItemQty) || 0));

  const evaluated = rawMethods.map((m) => {
    const flatScaled = parseDecimalToScaled(String(m.flatRate || '0'), 'flatRate');
    const perItemScaled = parseDecimalToScaled(String(m.perItemRate || '0'), 'perItemRate');
    let amountScaled = flatScaled + perItemScaled * qtyBig;
    let freeApplied = false;
    if (m.freeShippingThreshold !== null && m.freeShippingThreshold !== undefined) {
      const thresholdScaled = parseDecimalToScaled(
        String(m.freeShippingThreshold),
        'freeShippingThreshold',
      );
      if (discountedSubtotalScaled >= thresholdScaled) {
        amountScaled = 0n;
        freeApplied = true;
      }
    }
    return {
      id: m.id,
      name: m.name,
      amount: formatScaledDecimal(amountScaled, decimals),
      amountScaled,
      freeApplied,
      freeShippingThreshold: m.freeShippingThreshold ?? null,
      estimatedDays: m.estimatedDays || null,
    };
  });

  const cleanRequestedMethod = shippingMethodId
    ? String(shippingMethodId).trim().toLowerCase()
    : null;
  const selectedMethod =
    (cleanRequestedMethod && evaluated.find((m) => m.id === cleanRequestedMethod)) || evaluated[0];

  return {
    zoneId,
    zoneName,
    selectedMethod,
    availableMethods: evaluated.map(({ amountScaled: _ignored, ...pub }) => pub),
  };
}

export const REGIONAL_TAX_PRESETS = Object.freeze({
  'us-top-states': Object.freeze([
    {
      countryCode: 'US',
      regionCode: 'CA',
      rateBps: 825,
      label: 'California Sales Tax',
      taxShipping: false,
    },
    {
      countryCode: 'US',
      regionCode: 'NY',
      rateBps: 888,
      label: 'New York Sales Tax',
      taxShipping: true,
    },
    {
      countryCode: 'US',
      regionCode: 'TX',
      rateBps: 825,
      label: 'Texas Sales Tax',
      taxShipping: true,
    },
    {
      countryCode: 'US',
      regionCode: 'FL',
      rateBps: 600,
      label: 'Florida Sales Tax',
      taxShipping: false,
    },
    {
      countryCode: 'US',
      regionCode: 'WA',
      rateBps: 650,
      label: 'Washington Sales Tax',
      taxShipping: true,
    },
    {
      countryCode: 'US',
      regionCode: 'OR',
      rateBps: 0,
      label: 'Oregon (No Sales Tax)',
      taxShipping: false,
    },
  ]),
  'eu-vat': Object.freeze([
    {
      countryCode: 'DE',
      regionCode: null,
      rateBps: 1900,
      label: 'Germany MwSt (VAT)',
      taxShipping: true,
    },
    {
      countryCode: 'FR',
      regionCode: null,
      rateBps: 2000,
      label: 'France TVA (VAT)',
      taxShipping: true,
    },
    {
      countryCode: 'NL',
      regionCode: null,
      rateBps: 2100,
      label: 'Netherlands BTW (VAT)',
      taxShipping: true,
    },
    {
      countryCode: 'ES',
      regionCode: null,
      rateBps: 2100,
      label: 'Spain IVA (VAT)',
      taxShipping: true,
    },
    {
      countryCode: 'IT',
      regionCode: null,
      rateBps: 2200,
      label: 'Italy IVA (VAT)',
      taxShipping: true,
    },
    {
      countryCode: 'SE',
      regionCode: null,
      rateBps: 2500,
      label: 'Sweden Moms (VAT)',
      taxShipping: true,
    },
  ]),
  'uk-jp-ca': Object.freeze([
    { countryCode: 'GB', regionCode: null, rateBps: 2000, label: 'UK VAT', taxShipping: true },
    {
      countryCode: 'JP',
      regionCode: null,
      rateBps: 1000,
      label: 'Japan Consumption Tax',
      taxShipping: true,
    },
    { countryCode: 'CA', regionCode: 'ON', rateBps: 1300, label: 'Ontario HST', taxShipping: true },
    {
      countryCode: 'AU',
      regionCode: null,
      rateBps: 1000,
      label: 'Australia GST',
      taxShipping: true,
    },
  ]),
});

export const SHIPPING_ZONE_PRESETS = Object.freeze({
  'global-standard': Object.freeze([
    {
      id: 'north-america',
      name: 'North America',
      countries: ['US', 'CA'],
      methods: [
        {
          id: 'standard',
          name: 'Standard Ground',
          flatRate: '5.99',
          perItemRate: '0.00',
          freeShippingThreshold: '75.00',
          estimatedDays: '3-5 business days',
        },
        {
          id: 'express',
          name: 'Express 2-Day',
          flatRate: '15.99',
          perItemRate: '0.00',
          freeShippingThreshold: null,
          estimatedDays: '2 business days',
        },
      ],
    },
    {
      id: 'europe',
      name: 'Europe & UK',
      countries: ['GB', 'DE', 'FR', 'NL', 'ES', 'IT', 'SE'],
      methods: [
        {
          id: 'eu-standard',
          name: 'Tracked European Delivery',
          flatRate: '9.99',
          perItemRate: '0.00',
          freeShippingThreshold: '100.00',
          estimatedDays: '4-7 business days',
        },
      ],
    },
    {
      id: 'rest-of-world',
      name: 'International Worldwide',
      countries: ['*'],
      methods: [
        {
          id: 'dhl-global',
          name: 'DHL Express Worldwide',
          flatRate: '19.99',
          perItemRate: '2.00',
          freeShippingThreshold: null,
          estimatedDays: '5-10 business days',
        },
      ],
    },
  ]),
});
