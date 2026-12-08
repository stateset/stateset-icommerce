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
  dach: Object.freeze([
    {
      countryCode: 'DE',
      regionCode: null,
      rateBps: 1900,
      label: 'Germany MwSt',
      taxShipping: true,
    },
    {
      countryCode: 'AT',
      regionCode: null,
      rateBps: 2000,
      label: 'Austria USt',
      taxShipping: true,
    },
    {
      countryCode: 'CH',
      regionCode: null,
      rateBps: 810,
      label: 'Switzerland MwSt',
      taxShipping: true,
    },
  ]),
  latam: Object.freeze([
    {
      countryCode: 'BR',
      regionCode: null,
      rateBps: 1700,
      label: 'Brazil ICMS/IVA',
      taxShipping: true,
    },
    { countryCode: 'MX', regionCode: null, rateBps: 1600, label: 'Mexico IVA', taxShipping: true },
    {
      countryCode: 'CO',
      regionCode: null,
      rateBps: 1900,
      label: 'Colombia IVA',
      taxShipping: true,
    },
    { countryCode: 'CL', regionCode: null, rateBps: 1900, label: 'Chile IVA', taxShipping: true },
    {
      countryCode: 'AR',
      regionCode: null,
      rateBps: 2100,
      label: 'Argentina IVA',
      taxShipping: true,
    },
    { countryCode: 'PE', regionCode: null, rateBps: 1800, label: 'Peru IGV', taxShipping: true },
  ]),
  sea: Object.freeze([
    {
      countryCode: 'SG',
      regionCode: null,
      rateBps: 900,
      label: 'Singapore GST',
      taxShipping: true,
    },
    {
      countryCode: 'MY',
      regionCode: null,
      rateBps: 800,
      label: 'Malaysia SST',
      taxShipping: false,
    },
    { countryCode: 'TH', regionCode: null, rateBps: 700, label: 'Thailand VAT', taxShipping: true },
    {
      countryCode: 'ID',
      regionCode: null,
      rateBps: 1100,
      label: 'Indonesia PPN',
      taxShipping: true,
    },
    {
      countryCode: 'PH',
      regionCode: null,
      rateBps: 1200,
      label: 'Philippines VAT',
      taxShipping: true,
    },
    { countryCode: 'VN', regionCode: null, rateBps: 1000, label: 'Vietnam VAT', taxShipping: true },
  ]),
  china: Object.freeze([
    { countryCode: 'CN', regionCode: null, rateBps: 1300, label: 'China VAT', taxShipping: true },
    {
      countryCode: 'HK',
      regionCode: null,
      rateBps: 0,
      label: 'Hong Kong (Tax Free)',
      taxShipping: false,
    },
    {
      countryCode: 'TW',
      regionCode: null,
      rateBps: 500,
      label: 'Taiwan Business Tax',
      taxShipping: true,
    },
  ]),
  japan: Object.freeze([
    {
      countryCode: 'JP',
      regionCode: null,
      rateBps: 1000,
      label: 'Japan Consumption Tax',
      taxShipping: true,
    },
  ]),
  korea: Object.freeze([
    { countryCode: 'KR', regionCode: null, rateBps: 1000, label: 'Korea VAT', taxShipping: true },
  ]),
  india: Object.freeze([
    {
      countryCode: 'IN',
      regionCode: null,
      rateBps: 1800,
      label: 'India GST (18%)',
      taxShipping: true,
    },
  ]),
  mena: Object.freeze([
    {
      countryCode: 'SA',
      regionCode: null,
      rateBps: 1500,
      label: 'Saudi Arabia VAT',
      taxShipping: true,
    },
    { countryCode: 'AE', regionCode: null, rateBps: 500, label: 'UAE VAT', taxShipping: true },
    { countryCode: 'BH', regionCode: null, rateBps: 1000, label: 'Bahrain VAT', taxShipping: true },
    { countryCode: 'OM', regionCode: null, rateBps: 500, label: 'Oman VAT', taxShipping: true },
    {
      countryCode: 'QA',
      regionCode: null,
      rateBps: 0,
      label: 'Qatar (0% VAT)',
      taxShipping: false,
    },
    {
      countryCode: 'KW',
      regionCode: null,
      rateBps: 0,
      label: 'Kuwait (0% VAT)',
      taxShipping: false,
    },
    { countryCode: 'EG', regionCode: null, rateBps: 1400, label: 'Egypt VAT', taxShipping: true },
  ]),
  africa: Object.freeze([
    {
      countryCode: 'ZA',
      regionCode: null,
      rateBps: 1500,
      label: 'South Africa VAT',
      taxShipping: true,
    },
    { countryCode: 'KE', regionCode: null, rateBps: 1600, label: 'Kenya VAT', taxShipping: true },
    { countryCode: 'NG', regionCode: null, rateBps: 750, label: 'Nigeria VAT', taxShipping: true },
    { countryCode: 'GH', regionCode: null, rateBps: 1500, label: 'Ghana VAT', taxShipping: true },
    { countryCode: 'MA', regionCode: null, rateBps: 2000, label: 'Morocco TVA', taxShipping: true },
  ]),
  anz: Object.freeze([
    {
      countryCode: 'AU',
      regionCode: null,
      rateBps: 1000,
      label: 'Australia GST',
      taxShipping: true,
    },
    {
      countryCode: 'NZ',
      regionCode: null,
      rateBps: 1500,
      label: 'New Zealand GST',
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
  'dach-eu': Object.freeze([
    {
      id: 'dach-domestic',
      name: 'DACH (DE / AT / CH)',
      countries: ['DE', 'AT', 'CH'],
      methods: [
        {
          id: 'dhl-paket',
          name: 'DHL Paket Standard',
          flatRate: '4.90',
          perItemRate: '0.00',
          freeShippingThreshold: '75.00',
          estimatedDays: '1-3 business days',
        },
        {
          id: 'dhl-express',
          name: 'DHL Express Next Day',
          flatRate: '12.90',
          perItemRate: '0.00',
          freeShippingThreshold: null,
          estimatedDays: '1 business day',
        },
      ],
    },
    {
      id: 'eu-wide',
      name: 'European Union & UK',
      countries: ['FR', 'NL', 'BE', 'ES', 'IT', 'PL', 'SE', 'DK', 'IE', 'PT', 'GB'],
      methods: [
        {
          id: 'eu-tracked',
          name: 'EU Tracked Parcel',
          flatRate: '9.90',
          perItemRate: '0.00',
          freeShippingThreshold: '120.00',
          estimatedDays: '3-6 business days',
        },
      ],
    },
    {
      id: 'worldwide',
      name: 'International Worldwide',
      countries: ['*'],
      methods: [
        {
          id: 'intl-express',
          name: 'International Express',
          flatRate: '24.90',
          perItemRate: '2.00',
          freeShippingThreshold: null,
          estimatedDays: '5-10 business days',
        },
      ],
    },
  ]),
  latam: Object.freeze([
    {
      id: 'latam-domestic',
      name: 'South America & Mexico',
      countries: ['BR', 'MX', 'CO', 'CL', 'AR', 'PE', 'UY'],
      methods: [
        {
          id: 'pac-standard',
          name: 'Correios / Regional Standard',
          flatRate: '18.00',
          perItemRate: '0.00',
          freeShippingThreshold: '250.00',
          estimatedDays: '3-7 business days',
        },
        {
          id: 'sedex-express',
          name: 'SEDEX / Express',
          flatRate: '35.00',
          perItemRate: '0.00',
          freeShippingThreshold: null,
          estimatedDays: '1-3 business days',
        },
      ],
    },
    {
      id: 'worldwide',
      name: 'International',
      countries: ['*'],
      methods: [
        {
          id: 'dhl-intl',
          name: 'DHL Express International',
          flatRate: '120.00',
          perItemRate: '10.00',
          freeShippingThreshold: null,
          estimatedDays: '5-10 business days',
        },
      ],
    },
  ]),
  sea: Object.freeze([
    {
      id: 'sea-regional',
      name: 'Southeast Asia (SG/MY/TH/ID/PH/VN)',
      countries: ['SG', 'MY', 'TH', 'ID', 'PH', 'VN'],
      methods: [
        {
          id: 'ninja-standard',
          name: 'Ninja Van / J&T Standard',
          flatRate: '5.00',
          perItemRate: '0.00',
          freeShippingThreshold: '80.00',
          estimatedDays: '2-4 business days',
        },
        {
          id: 'same-day-grab',
          name: 'Express Courier',
          flatRate: '12.00',
          perItemRate: '0.00',
          freeShippingThreshold: null,
          estimatedDays: '1 business day',
        },
      ],
    },
    {
      id: 'worldwide',
      name: 'International',
      countries: ['*'],
      methods: [
        {
          id: 'intl-air',
          name: 'International Air Parcel',
          flatRate: '22.00',
          perItemRate: '2.00',
          freeShippingThreshold: null,
          estimatedDays: '5-10 business days',
        },
      ],
    },
  ]),
  china: Object.freeze([
    {
      id: 'china-domestic',
      name: 'Mainland China / HK / TW',
      countries: ['CN', 'HK', 'TW'],
      methods: [
        {
          id: 'sf-standard',
          name: 'SF Express Standard (顺丰标快)',
          flatRate: '12.00',
          perItemRate: '0.00',
          freeShippingThreshold: '199.00',
          estimatedDays: '1-3 days',
        },
        {
          id: 'sf-nextday',
          name: 'SF Express Priority (顺丰特快)',
          flatRate: '23.00',
          perItemRate: '0.00',
          freeShippingThreshold: null,
          estimatedDays: '1 day',
        },
      ],
    },
    {
      id: 'worldwide',
      name: 'International',
      countries: ['*'],
      methods: [
        {
          id: 'ems-global',
          name: 'EMS / DHL International',
          flatRate: '120.00',
          perItemRate: '15.00',
          freeShippingThreshold: null,
          estimatedDays: '5-10 days',
        },
      ],
    },
  ]),
  japan: Object.freeze([
    {
      id: 'japan-domestic',
      name: 'Japan Domestic (国内配送)',
      countries: ['JP'],
      methods: [
        {
          id: 'yamato-takkyubin',
          name: 'Yamato Takkyubin (宅急便)',
          flatRate: '600',
          perItemRate: '0',
          freeShippingThreshold: '8000',
          estimatedDays: '1-2 days',
        },
        {
          id: 'sagawa-express',
          name: 'Express Next Day (速達)',
          flatRate: '1100',
          perItemRate: '0',
          freeShippingThreshold: null,
          estimatedDays: '1 day',
        },
      ],
    },
    {
      id: 'worldwide',
      name: 'International (海外配送)',
      countries: ['*'],
      methods: [
        {
          id: 'ems-jp',
          name: 'Japan Post EMS',
          flatRate: '2800',
          perItemRate: '300',
          freeShippingThreshold: null,
          estimatedDays: '4-8 days',
        },
      ],
    },
  ]),
  korea: Object.freeze([
    {
      id: 'korea-domestic',
      name: 'South Korea Domestic (국내배송)',
      countries: ['KR'],
      methods: [
        {
          id: 'cj-standard',
          name: 'CJ Logistics Standard (택배)',
          flatRate: '3000',
          perItemRate: '0',
          freeShippingThreshold: '50000',
          estimatedDays: '1-2 days',
        },
        {
          id: 'rocket-express',
          name: 'Next-Day Express (익일특급)',
          flatRate: '5000',
          perItemRate: '0',
          freeShippingThreshold: null,
          estimatedDays: '1 day',
        },
      ],
    },
    {
      id: 'worldwide',
      name: 'International (해외배송)',
      countries: ['*'],
      methods: [
        {
          id: 'kpacket-ems',
          name: 'Korea Post EMS',
          flatRate: '25000',
          perItemRate: '3000',
          freeShippingThreshold: null,
          estimatedDays: '5-9 days',
        },
      ],
    },
  ]),
  india: Object.freeze([
    {
      id: 'india-domestic',
      name: 'India Pan-National',
      countries: ['IN'],
      methods: [
        {
          id: 'delhivery-standard',
          name: 'Delhivery / Shiprocket Standard',
          flatRate: '80.00',
          perItemRate: '0.00',
          freeShippingThreshold: '999.00',
          estimatedDays: '3-5 business days',
        },
        {
          id: 'bluedart-air',
          name: 'Blue Dart Air Express',
          flatRate: '180.00',
          perItemRate: '0.00',
          freeShippingThreshold: null,
          estimatedDays: '1-2 business days',
        },
      ],
    },
    {
      id: 'worldwide',
      name: 'International',
      countries: ['*'],
      methods: [
        {
          id: 'dhl-india',
          name: 'DHL Worldwide Express',
          flatRate: '1800.00',
          perItemRate: '200.00',
          freeShippingThreshold: null,
          estimatedDays: '5-9 business days',
        },
      ],
    },
  ]),
  mena: Object.freeze([
    {
      id: 'gcc-regional',
      name: 'GCC & Middle East',
      countries: ['SA', 'AE', 'BH', 'OM', 'QA', 'KW', 'EG', 'JO'],
      methods: [
        {
          id: 'aramex-standard',
          name: 'Aramex / SMSA Standard',
          flatRate: '25.00',
          perItemRate: '0.00',
          freeShippingThreshold: '250.00',
          estimatedDays: '2-4 business days',
        },
        {
          id: 'same-day-gcc',
          name: 'Same-Day / Next-Day Express',
          flatRate: '45.00',
          perItemRate: '0.00',
          freeShippingThreshold: null,
          estimatedDays: '1 business day',
        },
      ],
    },
    {
      id: 'worldwide',
      name: 'International',
      countries: ['*'],
      methods: [
        {
          id: 'dhl-mena',
          name: 'DHL Express International',
          flatRate: '95.00',
          perItemRate: '10.00',
          freeShippingThreshold: null,
          estimatedDays: '4-8 business days',
        },
      ],
    },
  ]),
  africa: Object.freeze([
    {
      id: 'africa-regional',
      name: 'Africa Regional',
      countries: ['ZA', 'KE', 'NG', 'GH', 'MA', 'EG', 'TZ', 'UG', 'RW'],
      methods: [
        {
          id: 'local-courier',
          name: 'Courier Standard (TCG / GIG / Sendy)',
          flatRate: '95.00',
          perItemRate: '0.00',
          freeShippingThreshold: '1000.00',
          estimatedDays: '2-5 business days',
        },
        {
          id: 'express-courier',
          name: 'Overnight Express',
          flatRate: '180.00',
          perItemRate: '0.00',
          freeShippingThreshold: null,
          estimatedDays: '1-2 business days',
        },
      ],
    },
    {
      id: 'worldwide',
      name: 'International',
      countries: ['*'],
      methods: [
        {
          id: 'dhl-africa',
          name: 'DHL Express Worldwide',
          flatRate: '450.00',
          perItemRate: '50.00',
          freeShippingThreshold: null,
          estimatedDays: '5-9 business days',
        },
      ],
    },
  ]),
  anz: Object.freeze([
    {
      id: 'anz-domestic',
      name: 'Australia & New Zealand',
      countries: ['AU', 'NZ'],
      methods: [
        {
          id: 'auspost-standard',
          name: 'AusPost / NZ Post Standard',
          flatRate: '9.95',
          perItemRate: '0.00',
          freeShippingThreshold: '100.00',
          estimatedDays: '2-5 business days',
        },
        {
          id: 'auspost-express',
          name: 'Express Post',
          flatRate: '14.95',
          perItemRate: '0.00',
          freeShippingThreshold: null,
          estimatedDays: '1-2 business days',
        },
      ],
    },
    {
      id: 'worldwide',
      name: 'International',
      countries: ['*'],
      methods: [
        {
          id: 'intl-pack',
          name: 'International Tracked',
          flatRate: '29.95',
          perItemRate: '3.00',
          freeShippingThreshold: null,
          estimatedDays: '6-12 business days',
        },
      ],
    },
  ]),
});
