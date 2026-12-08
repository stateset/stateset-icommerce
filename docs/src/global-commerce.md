# Global Regional Commerce Guide (12 World Regions)

StateSet iCommerce Server (`stateset-server`) is engineered for ubiquitous
deployment across **12 global commerce regions** — **United States, South
America (LATAM), Southeast Asia, China, Japan, South Korea, India, Middle East
(MENA/GCC), Europe (EU/UK), DACH (DE/AT/CH), Africa, and Australia (ANZ)** —
with **zero external CDN dependencies**, single-file SQLite data sovereignty,
and pure-`BigInt` exact-decimal money arithmetic across `0`-, `2`-, and
`3`-decimal ISO-4217 currencies.

## 1. One-Command Regional Launchpad (`setup --region`)

Bootstrap a production-ready, strict-kernel store preconfigured with local
currency, BCP-47 language pack, tax-inclusive or tax-exclusive pricing,
regional tax rules, and regional shipping zones in one command:

```bash
stateset-server setup --region dach      # EUR, de-DE, 19% MwSt tax-inclusive, DHL Paket
stateset-server setup --region india     # INR, hi-IN, 18% GST tax-inclusive, UPI + COD
stateset-server setup --region latam     # BRL, pt-BR, IVA/ICMS tax-inclusive, Pix + Mercado Pago
stateset-server setup --region sea       # SGD, en-SG, GST/VAT/PPN tax-inclusive, PromptPay/PayNow/COD
stateset-server setup --region china     # CNY, zh-CN, 13% VAT tax-inclusive, zero US CDN
stateset-server setup --region japan     # JPY (0-dec), ja-JP, 10% tax-inclusive, Yamato
stateset-server setup --region korea     # KRW (0-dec), ko-KR, 10% VAT tax-inclusive, CJ Logistics
stateset-server setup --region mena      # SAR, ar-SA (RTL), 15% VAT tax-inclusive, ZATCA QR
stateset-server setup --region eu        # EUR, fr-FR, EU VAT tax-inclusive, SEPA + UBL 2.1
stateset-server setup --region africa    # ZAR, en-ZA, VAT tax-inclusive, Paystack/M-Pesa + COD
stateset-server setup --region australia # AUD, en-AU, 10% GST tax-inclusive, AusPost
stateset-server setup --region us        # USD, en-US, US state sales tax (tax-exclusive)
```

Switch or inspect regional packs on a live server via CLI, API, or `/dashboard`:

```bash
stateset-server regions ls
stateset-server regions apply japan
```

## 2. 18 Built-in Storefront Languages (Including Arabic RTL & Traditional Chinese)

`/shop` automatically resolves the shopper's language from `?lang=` or the
store's BCP-47 `locale`:

`en`, `es`, `fr`, `de`, `ja`, `pt`, `zh` (Simplified Chinese), `zh-tw`
(Traditional Chinese — TW/HK), `ko` (Korean), `hi` (Hindi), `id` (Indonesian),
`th` (Thai), `vi` (Vietnamese), `ms` (Malay), `it` (Italian), `nl` (Dutch),
`sw` (Swahili), and `ar` (Arabic with automatic `dir="rtl"`).

## 3. Zero-SaaS Local Payment Rails (0% Platform Fees)

Configure one or multiple simultaneous checkout rails via `paymentMethods` and
`bankPaymentConfig`:

- **Cash on Delivery (`cod`)**: Supports exact-decimal `codMaxAmount` order caps.
- **Open Invoice (`net_invoice` / Kauf auf Rechnung)**: Configurable `invoiceTermsDays`
  (default 14 days) with automatic due-date calculation and optional embedded SEPA QR.
- **Brazil Pix (`pix_qr`)**: Banco Central EMVCo BR Code with CRC-16/CCITT-FALSE.
- **India UPI (`upi_qr`)**: NPCI `upi://pay?...` intent URI for GPay, PhonePe, Paytm, BHIM.
- **Europe & DACH SEPA (`sepa_qr`)**: EPC069-12 GiroCode credit-transfer QR.
- **Thailand PromptPay (`promptpay_qr`)** & **Singapore PayNow (`paynow_qr`)**: EMVCo CRC-16 QRs.

## 4. Regional PSP Adapters & Cryptographic Webhook Reconciliation

In addition to Stripe Checkout & Terminal, `cli/src/server/payment-adapters.js`
and `cli/src/server/inbound-webhooks.js` ship zero-dependency checkout &
constant-time webhook reconciliation support for:

| Region            | PSP Adapter                      | Inbound Signature Scheme                                     |
| ----------------- | -------------------------------- | ------------------------------------------------------------ |
| South America     | **Mercado Pago**                 | `x-signature` (`ts=...,v1=...` HMAC-SHA256)                  |
| India             | **Razorpay**                     | `x-razorpay-signature` (HMAC-SHA256 hex)                     |
| Africa            | **Paystack** & **M-Pesa Daraja** | `x-paystack-signature` (HMAC-SHA512 hex)                     |
| South Korea       | **Toss Payments**                | `tosspayments-webhook-signature` (HMAC-SHA256)               |
| Middle East / GCC | **Tap Payments**                 | `x-tap-signature` (HMAC-SHA256 hex)                          |
| Global            | **Stripe** & **Checkout.com**    | `stripe-signature` (timestamp-skew guarded), `cko-signature` |

## 5. Statutory Tax & E-Invoicing Compliance

- **Pure-`BigInt` Tax-Inclusive Pricing (`pricesIncludeTax: true`)**: Extracts
  embedded VAT/GST/MwSt without floating-point drift across `0/2/3`-decimal currencies.
- **EU Cross-Border B2B Reverse Charge**: Automatically applies `0% VAT` when
  `compliance.enableEuReverseCharge` is enabled and a valid cross-border EU VAT ID is supplied.
- **EN 16931 / UBL 2.1 / XRechnung 3.0 XML E-Invoices**: Authenticated export at
  `GET /api/commerce/orders/:id/e-invoice` (linked on every Dashboard order card).
- **Saudi Arabia ZATCA Phase 1 TLV Base64 QR**: Embedded on JSON and printable
  HTML receipts when `compliance.enableZatcaQr` or `sellerCountry: "SA"` is set.
- **India GST Split**: Exact `BigInt` intra-state `CGST + SGST` vs inter-state `IGST` breakdown.
- **DACH Legal Footer**: Optional `Impressum`, `Terms`, and `Privacy` links in `/shop`.

## 6. Multi-Currency Display FX, Messaging-First Checkout & Global CSV Migration

- **Multi-Currency Display FX**: Set `displayCurrencies` (e.g. `{"EUR":"0.92","JPY":"150","INR":"84.00"}`)
  to enable an instant currency switcher on `/shop` and `GET /api/storefront/products?currency=...`
  using pure-`BigInt` exact-decimal conversion.
- **Messaging-First Commerce**: Configure `messaging.whatsappNumber`, `lineId`,
  `telegramHandle`, and `phoneFirstCheckout: true` for 1-tap WhatsApp order
  checkout and landmark/phone-first delivery in MENA, Africa, India, SEA, and LATAM.
- **Global Platform CSV Importers**: Auto-detects **Shopify**, **WooCommerce**,
  **Shopee/Lazada**, **Cafe24 (Korea)**, **Nuvemshop/Tiendanube (LATAM)**, and
  European comma-decimal spreadsheets cleanly in `stateset-server import` and `setup`.
