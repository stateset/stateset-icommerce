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

| Region            | PSP Adapter                           | Inbound Signature Scheme                                     |
| ----------------- | ------------------------------------- | ------------------------------------------------------------ |
| South America     | **Mercado Pago**                      | `x-signature` (`ts=...,v1=...` HMAC-SHA256)                  |
| India             | **Razorpay**                          | `x-razorpay-signature` (HMAC-SHA256 hex)                     |
| Africa            | **Paystack** & **M-Pesa Daraja**      | `x-paystack-signature` (HMAC-SHA512 hex)                     |
| China / APAC      | **Alipay Global** & **WeChat Pay v3** | `x-alipay-signature`, `wechatpay-signature` (ts/nonce/body)  |
| South Korea       | **Toss Payments**                     | `tosspayments-webhook-signature` (HMAC-SHA256)               |
| Middle East / GCC | **Tap Payments**                      | `x-tap-signature` (HMAC-SHA256 hex)                          |
| Europe / Global   | **Adyen** & **Klarna**                | `x-adyen-hmac-signature`, `klarna-signature`                 |
| Global            | **Stripe** & **Checkout.com**         | `stripe-signature` (timestamp-skew guarded), `cko-signature` |

## 5. Statutory Tax & E-Invoicing Compliance

- **Pure-`BigInt` Tax-Inclusive Pricing (`pricesIncludeTax: true`)**: Extracts
  embedded VAT/GST/MwSt without floating-point drift across `0/2/3`-decimal currencies.
- **EU Cross-Border B2B Reverse Charge**: Automatically applies `0% VAT` when
  `compliance.enableEuReverseCharge` is enabled and a valid cross-border EU VAT ID is supplied.
- **7 Global Fiscal E-Invoicing Standards** (`GET /api/commerce/orders/:id/e-invoice?format=...` & `stateset-server store e-invoice <order-id> --format ...`):
  - `ubl` / `xrechnung`: EN 16931 / UBL 2.1 / XRechnung 3.0 XML (EU / DACH)
  - `fatturapa`: Italy SDI FatturaPA v1.2.1 XML (`FPR12`)
  - `cfdi`: Mexico SAT CFDI 4.0 XML
  - `nfe`: Brazil SEFAZ NF-e 4.00 XML
  - `india-irn`: India NIC GST e-Invoice IRN v1.1 JSON (with exact `BigInt` CGST+SGST vs IGST split)
  - `zatca-phase2`: Saudi Arabia ZATCA Phase 2 Signed UBL 2.1 XML (`UBLExtensions`, SHA-256 hash, `ICV`, `PIH`, embedded TLV QR)
- **Saudi Arabia ZATCA Phase 1 TLV Base64 + Scannable SVG QR**: Embedded on JSON, A4, and 80mm thermal receipts when `compliance.enableZatcaQr` or `sellerCountry: "SA"` is set.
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

## 7. Offline-First Global POS, Live Customer QR Terminal & 80mm Thermal Receipts

Open `/pos` on any tablet, laptop, or register terminal connected to `stateset-server`:

- **Barcode / SKU Scan & Offline Queue**: Shares live SQLite inventory with `/shop` and `/mcp`; queues offline sales with deterministic `Idempotency-Key` replay safety.
- **Live Customer-Facing QR Terminal (`POST /api/pos/qr-preview`)**: Displays a zero-dependency scannable inline SVG QR code for **Pix**, **UPI**, **SEPA GiroCode**, **PromptPay**, or **PayNow** right at the counter before completing the sale.
- **Split Tender & Regional Quick-Cash**: Pure-`BigInt` split payments (e.g., Cash + Pix/Card) with exact change calculation and currency-appropriate quick-cash denominations (`JPY`, `KRW`, `INR`, `IDR`, `THB`, `VND`, `SAR`, `NGN`, `USD`/`EUR`/`BRL`).
- **80mm Thermal & A4 Receipts**: `GET /api/pos/orders/:ref/receipt?layout=thermal` and `?layout=thermal` on storefront receipts include `@page { size: 80mm auto }`, Seller Tax ID, India CGST/SGST/IGST breakdown, scannable ZATCA Phase 1 SVG QR, and SHA-256 receipt digest.
- **Installable Offline-First PWA (`/pos` & `/shop`)**: Ships standards-compliant Web App Manifests (`/pos/manifest.webmanifest`, `/shop/manifest.webmanifest`), vector SVG icons (`/pos/icon.svg`, `/shop/icon.svg`), and a same-origin POS Service Worker (`/pos/sw.js`) so iPads, Android tablets, and Chromebooks install `/pos` to the home screen and keep ringing sales through Wi-Fi outages without caching auth or POST payloads.
- **Cash Drawer Shifts & Daily 80mm Z-Reports**: Open/close per-register shifts in SQLite (`POST /api/pos/shifts/open`, `POST /api/pos/shifts/:id/cash-event` for `cash_in` / `cash_out` safe drops, `POST /api/pos/shifts/:id/close`, `GET /api/pos/shifts/:id/z-report?layout=thermal|a4|format=json`) or via CLI (`stateset-server pos open|cash-in|cash-out|close|z-report`). Sales automatically accumulate into the active shift's pure-`BigInt` tender breakdown, expected drawer cash, counted cash variance (`balanced`/`over`/`short`), and tamper-evident SHA-256 `zReportDigest`.
- **Governed In-Store POS Refunds & Inventory Restock**: Issue full or partial refunds right at `/pos` (`POST /api/pos/orders/:ref/refund`, `stateset-server pos refund <order-ref>`) with `--apply` + `maxSingleRefundAmount` spend-cap enforcement, exact-`BigInt` over-refund protection, automatic SKU restock back into shared SQLite inventory, automatic cash drawer shift deduction (`cashRefundsTotal`), and printable 80mm Refund Credit Memo receipts (`GET /api/pos/refunds/:id/receipt?layout=thermal`).
- **Zero-Dep Code 128B / EAN-13 Barcode & Price-Tag Labels**: Print 50×30mm thermal sticker rolls or A4 3-column shelf label sheets (`GET /api/pos/labels?skus=...&qty=2&layout=thermal|a4`, `stateset-server pos labels`) with crisp vector SVG barcodes scannable directly by `/pos`.
- **Click-and-Collect (BOPIS) with Pickup Verification QR**: Online shoppers select **In-Store Pickup ($0.00 shipping)** on `/shop` (`fulfillmentMethod: "pickup"`), receive a `PK-XXXXXX` verification code and scannable Pickup QR SVG on their receipt, and counter staff verify & hand off orders in constant time via `/pos` (`POST /api/pos/pickups/:ref/complete`, `stateset-server pos pickup-complete`).

## 8. One-Click Global Accounting Exports (GL -> Local Tax Formats)

Export exact-decimal, formula-injection-safe, balanced accounting files via Dashboard,
CLI (`stateset-server store accounting-export --format <fmt>`), or HTTP
(`GET /api/commerce/accounting/export?format=<fmt>`):

| Format           | Target Regions      | Output                                                                 |
| ---------------- | ------------------- | ---------------------------------------------------------------------- |
| `datev`          | DACH (DE / AT / CH) | DATEV EXTF v700 Buchungsstapel CSV (`--chart skr03` or `skr04`)        |
| `gstr1-json`     | India               | GSTN GSTR-1 B2B/B2CS JSON with exact `BigInt` CGST/SGST/IGST split     |
| `gstr1-csv`      | India               | GSTR-1 invoice register CSV                                            |
| `tally-xml`      | India               | Tally Prime balanced Sales Voucher XML                                 |
| `quickbooks-iif` | US, UK, CA, AU      | QuickBooks IIF balanced `!TRNS` / `!SPL` journal (`SUM === 0.00`)      |
| `xero-csv`       | US, UK, AU, NZ      | Xero Sales Invoice import CSV                                          |
| `saft-xml`       | Europe / OECD       | SAF-T v2.00 XML with balanced `GeneralLedgerEntries` & `SalesInvoices` |

## 9. 18-Language + RTL Merchant Dashboard & 1-Click Cloud Deploy

- **Localized Merchant Operations Dashboard (`GET /?lang=<code>`)**: Full 18-language translation + Arabic `dir="rtl"` layout mirroring with an instant header language switcher, 7-format regional e-invoice downloads per order, and live Omnichannel Control Tower cards for POS Shifts/Z-Reports, BOPIS Pickups, Multi-Location Stock Transfers, and B2B Wholesale Quotes.
- **12-Region Interactive Global Sandbox**: Launch `stateset-server run --demo-global --apply` to start a pre-seeded multi-region showcase with an instant 12-region switcher bar on `/shop`.
- **1-Click Cloud & MCP Directories**: Ready-to-deploy templates under `deploy/icommerce-server/` for **Docker Compose**, **Fly.io** (`fly.toml`), **Railway** (`railway.json`), and **Render** (`render.yaml`) supporting `STATESET_REGION` and `STATESET_DEMO_GLOBAL`, alongside official **MCP Registry** (`server.json`), **Smithery** (`cli/smithery.yaml`), and **Glama** (`glama.json`) manifests.

## 10. Multi-Location Retail Stores, Stock Transfers & B2B Wholesale Portal (`/wholesale`)

- **Multi-Location Stores & Atomic Stock Transfers**: Register retail branches, warehouses, and pop-ups (`POST /api/commerce/locations`, `stateset-server locations add`), track per-location SKU stock with low-stock reorder points, expose pickup-eligible branches publicly (`GET /api/storefront/locations`), and run atomic SQLite inter-store transfers (`POST /api/commerce/transfers` -> `receive` or `cancel` restoring source stock atomically).
- **B2B Wholesale Portal (`/wholesale`)**: Self-service volume-tiered wholesale quoting (`GET /wholesale`, `POST /api/wholesale/quote-preview`, `POST /api/wholesale/quotes`) with pure-`BigInt` SKU & store-wide quantity discounts, automatic **EU B2B Reverse Charge (0% VAT)**, Net-15/30/60/90 terms, printable Pro-Forma Quote/PO sheets (`GET /api/wholesale/quotes/:ref/document`) with SHA-256 digests, and 1-click conversion into live orders + national e-invoices (`POST /api/wholesale/quotes/:ref/convert`, `stateset-server wholesale convert`).
