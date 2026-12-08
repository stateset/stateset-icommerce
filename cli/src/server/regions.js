/**
 * Global Regional Launchpad Profiles for StateSet iCommerce Server.
 *
 * One-command regional configuration covering 12 major commerce regions:
 *   us, latam, sea, china, japan, korea, india, mena, eu, dach, africa, australia
 *
 * Each profile sets the default ISO-4217 currency, BCP-47 locale, tax-inclusive vs
 * tax-exclusive pricing posture, default regional tax rules preset, shipping zone
 * preset, and recommended local payment rails / statutory compliance guidance.
 */

import { REGIONAL_TAX_PRESETS, SHIPPING_ZONE_PRESETS } from './shipping-tax.js';

export const GLOBAL_REGIONAL_PROFILES = Object.freeze({
  us: Object.freeze({
    id: 'us',
    name: 'United States',
    currency: 'USD',
    locale: 'en-US',
    pricesIncludeTax: false,
    defaultTaxRateBps: 0,
    shippingFlatRate: '5.99',
    freeShippingThreshold: '75.00',
    taxPreset: 'us-top-states',
    shippingPreset: 'global-standard',
    tagline: 'Direct-to-customer commerce powered by StateSet iCommerce',
    recommendedPaymentRails: ['stripe_checkout', 'apple_pay', 'google_pay', 'ach'],
    complianceNotes: 'Tax-exclusive state sales tax calculated at checkout by shipping state.',
  }),
  latam: Object.freeze({
    id: 'latam',
    name: 'South America & LATAM',
    currency: 'BRL',
    locale: 'pt-BR',
    pricesIncludeTax: true,
    defaultTaxRateBps: 1700,
    shippingFlatRate: '18.00',
    freeShippingThreshold: '250.00',
    taxPreset: 'latam',
    shippingPreset: 'latam',
    tagline: 'Comércio direto ao cliente com StateSet iCommerce',
    recommendedPaymentRails: ['pix_qr', 'mercadopago', 'boleto', 'cod', 'whatsapp_pay'],
    complianceNotes: 'Tax-inclusive IVA/ICMS pricing; collect CPF/CNPJ/RFC/RUT on B2B invoices.',
  }),
  sea: Object.freeze({
    id: 'sea',
    name: 'Southeast Asia',
    currency: 'SGD',
    locale: 'en-SG',
    pricesIncludeTax: true,
    defaultTaxRateBps: 900,
    shippingFlatRate: '5.00',
    freeShippingThreshold: '80.00',
    taxPreset: 'sea',
    shippingPreset: 'sea',
    tagline: 'Fast local & cross-border Southeast Asia commerce',
    recommendedPaymentRails: ['cod', 'paynow_qr', 'promptpay_qr', 'qris', 'stripe_checkout'],
    complianceNotes: 'Tax-inclusive GST/VAT/PPN pricing; supports COD & local QR bank rails.',
  }),
  china: Object.freeze({
    id: 'china',
    name: 'China (Mainland / HK / TW)',
    currency: 'CNY',
    locale: 'zh-CN',
    pricesIncludeTax: true,
    defaultTaxRateBps: 1300,
    shippingFlatRate: '12.00',
    freeShippingThreshold: '199.00',
    taxPreset: 'china',
    shippingPreset: 'china',
    tagline: '基于 StateSet iCommerce 的零外部依赖本地自托管电商引擎',
    recommendedPaymentRails: ['wechat_pay', 'alipay', 'unionpay', 'bank_transfer'],
    complianceNotes:
      'Zero external US CDN/fonts; 100% local SQLite PIPL data residency; 13% VAT included.',
  }),
  japan: Object.freeze({
    id: 'japan',
    name: 'Japan',
    currency: 'JPY',
    locale: 'ja-JP',
    pricesIncludeTax: true,
    defaultTaxRateBps: 1000,
    shippingFlatRate: '600',
    freeShippingThreshold: '8000',
    taxPreset: 'japan',
    shippingPreset: 'japan',
    tagline: 'StateSet iCommerce による高速・自社運用ECストア',
    recommendedPaymentRails: ['stripe_checkout', 'paypay', 'konbini', 'cod', 'bank_transfer'],
    complianceNotes:
      'Zero-decimal JPY with tax-inclusive 10% consumption tax; add Qualified Invoice T-Number.',
  }),
  korea: Object.freeze({
    id: 'korea',
    name: 'South Korea',
    currency: 'KRW',
    locale: 'ko-KR',
    pricesIncludeTax: true,
    defaultTaxRateBps: 1000,
    shippingFlatRate: '3000',
    freeShippingThreshold: '50000',
    taxPreset: 'korea',
    shippingPreset: 'korea',
    tagline: 'StateSet iCommerce 기반 자체 호스팅 D2C 커머스',
    recommendedPaymentRails: ['toss_payments', 'kakaopay', 'naverpay', 'bank_transfer'],
    complianceNotes: 'Zero-decimal KRW with tax-inclusive 10% VAT.',
  }),
  india: Object.freeze({
    id: 'india',
    name: 'India',
    currency: 'INR',
    locale: 'hi-IN',
    pricesIncludeTax: true,
    defaultTaxRateBps: 1800,
    shippingFlatRate: '80.00',
    freeShippingThreshold: '999.00',
    taxPreset: 'india',
    shippingPreset: 'india',
    tagline: 'StateSet iCommerce द्वारा संचालित डायरेक्ट कॉमर्स स्टोर',
    recommendedPaymentRails: ['upi_qr', 'razorpay', 'cod', 'whatsapp_pay'],
    complianceNotes:
      'Tax-inclusive GST (CGST+SGST / IGST breakdown) with GSTIN on tax invoices; UPI + COD ready.',
  }),
  mena: Object.freeze({
    id: 'mena',
    name: 'Middle East & GCC',
    currency: 'SAR',
    locale: 'ar-SA',
    pricesIncludeTax: true,
    defaultTaxRateBps: 1500,
    shippingFlatRate: '25.00',
    freeShippingThreshold: '250.00',
    taxPreset: 'mena',
    shippingPreset: 'mena',
    tagline: 'متجر إلكتروني مباشر مدعوم بمحرك StateSet iCommerce',
    recommendedPaymentRails: ['tap_payments', 'mada', 'cod', 'stc_pay', 'whatsapp_pay'],
    complianceNotes:
      'Full Arabic RTL storefront, tax-inclusive GCC VAT (15% SA / 5% AE), ZATCA TLV QR receipts.',
  }),
  eu: Object.freeze({
    id: 'eu',
    name: 'Europe (EU & UK)',
    currency: 'EUR',
    locale: 'fr-FR',
    pricesIncludeTax: true,
    defaultTaxRateBps: 2000,
    shippingFlatRate: '6.90',
    freeShippingThreshold: '80.00',
    taxPreset: 'eu-vat',
    shippingPreset: 'dach-eu',
    tagline: 'Commerce direct souverain propulsé par StateSet iCommerce',
    recommendedPaymentRails: ['stripe_checkout', 'sepa_qr', 'ideal', 'klarna', 'net_invoice'],
    complianceNotes:
      'GDPR local SQLite sovereignty, tax-inclusive EU VAT, B2B Reverse Charge & UBL e-invoicing.',
  }),
  dach: Object.freeze({
    id: 'dach',
    name: 'DACH (Germany / Austria / Switzerland)',
    currency: 'EUR',
    locale: 'de-DE',
    pricesIncludeTax: true,
    defaultTaxRateBps: 1900,
    shippingFlatRate: '4.90',
    freeShippingThreshold: '75.00',
    taxPreset: 'dach',
    shippingPreset: 'dach-eu',
    tagline: 'DSGVO-konformer Direktvertrieb mit StateSet iCommerce',
    recommendedPaymentRails: ['net_invoice', 'sepa_qr', 'stripe_checkout', 'klarna', 'twint'],
    complianceNotes:
      'Tax-inclusive MwSt (DE 19% / AT 20% / CH 8.1%), Kauf auf Rechnung, Impressum/Widerruf & XRechnung.',
  }),
  africa: Object.freeze({
    id: 'africa',
    name: 'Africa',
    currency: 'ZAR',
    locale: 'en-ZA',
    pricesIncludeTax: true,
    defaultTaxRateBps: 1500,
    shippingFlatRate: '95.00',
    freeShippingThreshold: '1000.00',
    taxPreset: 'africa',
    shippingPreset: 'africa',
    tagline: 'Lightweight offline-ready commerce built for Africa',
    recommendedPaymentRails: ['paystack', 'mpesa', 'cod', 'x402_usdc', 'whatsapp_pay'],
    complianceNotes:
      'Zero-CDN 2G/3G-fast HTML, offline retail POS, tax-inclusive VAT (ZA/KE/NG/GH/MA).',
  }),
  australia: Object.freeze({
    id: 'australia',
    name: 'Australia & New Zealand',
    currency: 'AUD',
    locale: 'en-AU',
    pricesIncludeTax: true,
    defaultTaxRateBps: 1000,
    shippingFlatRate: '9.95',
    freeShippingThreshold: '100.00',
    taxPreset: 'anz',
    shippingPreset: 'anz',
    tagline: 'Direct-to-customer ANZ commerce powered by StateSet iCommerce',
    recommendedPaymentRails: ['stripe_checkout', 'apple_pay', 'afterpay', 'bank_transfer'],
    complianceNotes: 'Tax-inclusive 10% AU GST / 15% NZ GST; include ABN on tax invoices.',
  }),
});

export const REGION_ALIASES = Object.freeze({
  us: 'us',
  usa: 'us',
  'united-states': 'us',
  'north-america': 'us',
  latam: 'latam',
  'south-america': 'latam',
  brazil: 'latam',
  br: 'latam',
  mexico: 'latam',
  mx: 'latam',
  colombia: 'latam',
  chile: 'latam',
  argentina: 'latam',
  sea: 'sea',
  'southeast-asia': 'sea',
  singapore: 'sea',
  sg: 'sea',
  indonesia: 'sea',
  id: 'sea',
  thailand: 'sea',
  th: 'sea',
  vietnam: 'sea',
  vn: 'sea',
  malaysia: 'sea',
  my: 'sea',
  philippines: 'sea',
  ph: 'sea',
  china: 'china',
  cn: 'china',
  hk: 'china',
  tw: 'china',
  japan: 'japan',
  jp: 'japan',
  korea: 'korea',
  kr: 'korea',
  'south-korea': 'korea',
  india: 'india',
  in: 'india',
  mena: 'mena',
  'middle-east': 'mena',
  gcc: 'mena',
  saudi: 'mena',
  sa: 'mena',
  uae: 'mena',
  ae: 'mena',
  egypt: 'mena',
  eu: 'eu',
  europe: 'eu',
  uk: 'eu',
  gb: 'eu',
  france: 'eu',
  fr: 'eu',
  spain: 'eu',
  es: 'eu',
  italy: 'eu',
  it: 'eu',
  netherlands: 'eu',
  nl: 'eu',
  dach: 'dach',
  germany: 'dach',
  de: 'dach',
  austria: 'dach',
  at: 'dach',
  switzerland: 'dach',
  ch: 'dach',
  africa: 'africa',
  za: 'africa',
  'south-africa': 'africa',
  kenya: 'africa',
  ke: 'africa',
  nigeria: 'africa',
  ng: 'africa',
  ghana: 'africa',
  gh: 'africa',
  australia: 'australia',
  au: 'australia',
  anz: 'australia',
  nz: 'australia',
  'new-zealand': 'australia',
});

export function resolveRegionalProfile(rawRegion) {
  const key = String(rawRegion || '')
    .trim()
    .toLowerCase()
    .replace(/[\s_]+/g, '-');
  const canonical = REGION_ALIASES[key];
  if (!canonical) return null;
  return GLOBAL_REGIONAL_PROFILES[canonical] || null;
}

export function listRegionalProfiles() {
  return Object.values(GLOBAL_REGIONAL_PROFILES);
}

/**
 * Apply a regional launchpad profile to a `ServerStateStore`:
 * updates storefront branding/currency/locale/tax-inclusive posture, seeds regional
 * tax rules, and seeds regional shipping zones. Explicit `storefrontOverrides` take
 * precedence over the regional defaults.
 */
export function applyRegionalProfileToStore(
  store,
  rawRegion,
  { actor = 'admin', storefrontOverrides = {} } = {},
) {
  const profile = resolveRegionalProfile(rawRegion);
  if (!profile) {
    const valid = Object.keys(GLOBAL_REGIONAL_PROFILES).join(', ');
    throw new Error(`Unknown region "${rawRegion}". Available regions: ${valid}.`);
  }

  const patch = {
    currency: profile.currency,
    locale: profile.locale,
    pricesIncludeTax: profile.pricesIncludeTax,
    taxRateBps: profile.defaultTaxRateBps,
    shippingFlatRate: profile.shippingFlatRate,
    freeShippingThreshold: profile.freeShippingThreshold,
    tagline: profile.tagline,
    ...storefrontOverrides,
  };
  const storefront = store.updateStorefrontConfig(patch, actor);

  const taxDefs = REGIONAL_TAX_PRESETS[profile.taxPreset] || [];
  const taxRules = taxDefs.map((r) => store.upsertTaxRule(r));

  const zoneDefs = SHIPPING_ZONE_PRESETS[profile.shippingPreset] || [];
  const shippingZones = zoneDefs.map((z) => store.upsertShippingZone(z, storefront.currency));

  return {
    region: profile,
    storefront,
    taxPreset: profile.taxPreset,
    taxRulesCount: taxRules.length,
    taxRules,
    shippingPreset: profile.shippingPreset,
    shippingZonesCount: shippingZones.length,
    shippingZones,
  };
}

/**
 * Sandbox-only storefront compliance & zero-SaaS QR rail overrides used when
 * `stateset-server --demo-global` is explicitly enabled so visitors can test
 * Pix, UPI, SEPA GiroCode, PromptPay, PayNow, ZATCA RTL, and GST live in 1 click.
 * Never applied in production mode.
 *
 * @param {string} rawRegion
 */
export function getGlobalDemoStorefrontOverrides(rawRegion) {
  const profile = resolveRegionalProfile(rawRegion) || GLOBAL_REGIONAL_PROFILES.us;
  const baseBank = {
    pixKey: 'demo@stateset.com.br',
    pixCity: 'SAO PAULO',
    upiVpa: 'stateset@upi',
    sepaIban: 'DE89370400440532013000',
    sepaBic: 'COBADEFFXXX',
    promptPayTarget: '0812345678',
    payNowUen: '202600001K',
    codMaxAmount: '500.00',
    netInvoiceTermsDays: 14,
  };
  const byRegion = {
    latam: {
      paymentMode: 'pix_qr',
      compliance: {
        sellerCountry: 'BR',
        taxIdLabel: 'CNPJ',
        taxIdNumber: '12.345.678/0001-95',
      },
    },
    india: {
      paymentMode: 'upi_qr',
      compliance: {
        sellerCountry: 'IN',
        sellerState: 'MH',
        taxIdLabel: 'GSTIN',
        taxIdNumber: '27AABCS1429B1Z5',
      },
    },
    dach: {
      paymentMode: 'sepa_qr',
      compliance: {
        sellerCountry: 'DE',
        taxIdLabel: 'USt-IdNr.',
        taxIdNumber: 'DE123456789',
        euReverseChargeEnabled: true,
      },
    },
    eu: {
      paymentMode: 'sepa_qr',
      compliance: {
        sellerCountry: 'FR',
        taxIdLabel: 'VAT ID',
        taxIdNumber: 'FR12345678901',
        euReverseChargeEnabled: true,
      },
    },
    mena: {
      paymentMode: 'cod',
      compliance: {
        sellerCountry: 'SA',
        taxIdLabel: 'VAT Number',
        taxIdNumber: '300000000000003',
        enableZatcaQr: true,
      },
    },
    sea: {
      paymentMode: 'paynow_qr',
      compliance: {
        sellerCountry: 'SG',
        taxIdLabel: 'GST Reg No.',
        taxIdNumber: '202600001K',
      },
    },
    japan: {
      paymentMode: 'invoice',
      compliance: {
        sellerCountry: 'JP',
        taxIdLabel: 'T-Number',
        taxIdNumber: 'T1234567890123',
      },
    },
    korea: {
      paymentMode: 'invoice',
      compliance: {
        sellerCountry: 'KR',
        taxIdLabel: 'BRN',
        taxIdNumber: '123-81-00001',
      },
    },
    china: {
      paymentMode: 'invoice',
      compliance: {
        sellerCountry: 'CN',
        taxIdLabel: 'USCC',
        taxIdNumber: '91310000MA1K3DEMO0',
      },
    },
    africa: {
      paymentMode: 'cod',
      compliance: {
        sellerCountry: 'ZA',
        taxIdLabel: 'VAT No.',
        taxIdNumber: '4000123456',
      },
    },
    australia: {
      paymentMode: 'invoice',
      compliance: {
        sellerCountry: 'AU',
        taxIdLabel: 'ABN',
        taxIdNumber: '51 824 753 556',
      },
    },
    us: {
      paymentMode: 'invoice',
      compliance: {
        sellerCountry: 'US',
        sellerState: 'CA',
        taxIdLabel: 'EIN',
        taxIdNumber: '12-3456789',
      },
    },
  };
  const specific = byRegion[profile.id] || byRegion.us;
  return {
    paymentMode: specific.paymentMode,
    bankPaymentConfig: baseBank,
    compliance: specific.compliance,
    announcementText: `Global Demo Sandbox · ${profile.name} (${profile.currency} · ${profile.pricesIncludeTax ? 'Tax-Inclusive' : 'Tax-Exclusive'})`,
  };
}
