/**
 * Zero-Dependency Self-Hosted Operator Web Dashboard (`GET /`)
 *
 * Served directly by `stateset-server` so opening your Tailscale HTTPS URL
 * (`https://<machine>.<tailnet>.ts.net/`) in any browser gives a live,
 * real-time control plane alongside the iPhone app and CLI.
 *
 * Security notes:
 * - Zero external scripts, fonts, or CDN dependencies.
 * - Uses DOM textContent (never innerHTML with server data) to prevent XSS.
 * - Strict Content-Security-Policy with per-response cryptographic nonce.
 */

import crypto from 'node:crypto';
import { SUPPORTED_DASHBOARD_LANGS, resolveDashboardLanguage } from './dashboard-i18n.js';

function escapeHtml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

export function renderOperatorDashboard({
  serverName,
  serverId,
  version,
  allowApply,
  kernelEnabled,
  lang = null,
  locale = 'en-US',
}) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const i18n = resolveDashboardLanguage({ lang, locale });
  const L = i18n.labels;
  const title = escapeHtml(serverName || 'StateSet iCommerce Server');
  const safeId = escapeHtml(serverId || '');
  const safeVersion = escapeHtml(version || '2.0.0');
  const langOptionsHtml = SUPPORTED_DASHBOARD_LANGS.map((code) => {
    const label = resolveDashboardLanguage({ lang: code }).labels.langName;
    const selected = code === i18n.lang ? ' selected' : '';
    return `<option value="${code}"${selected}>${escapeHtml(label)}</option>`;
  }).join('');

  const html = `<!doctype html>
<html lang="${escapeHtml(i18n.lang)}" dir="${escapeHtml(i18n.dir)}">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>${title} — ${escapeHtml(L.controlPlane)}</title>
  <style nonce="${nonce}">
    :root {
      color-scheme: dark;
      --bg: #0b1020;
      --surface: #121a2f;
      --surface-2: #18233d;
      --border: #253456;
      --text: #e6edf8;
      --muted: #93a4c4;
      --accent: #3b82f6;
      --ok: #22c55e;
      --warn: #f59e0b;
      --danger: #ef4444;
    }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      background: var(--bg);
      color: var(--text);
      line-height: 1.45;
    }
    .wrap { max-width: 1120px; margin: 0 auto; padding: 24px 16px 64px; }
    header { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 20px; }
    h1 { margin: 0; font-size: 1.45rem; }
    .sub { color: var(--muted); font-size: 0.85rem; }
    .badges { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
    .badge {
      display: inline-flex; align-items: center; gap: 6px;
      padding: 4px 10px; border-radius: 999px; font-size: 0.78rem; font-weight: 600;
      background: var(--surface-2); border: 1px solid var(--border);
    }
    .badge.ok { color: #86efac; border-color: rgba(34,197,94,.4); }
    .badge.warn { color: #fcd34d; border-color: rgba(245,158,11,.4); }
    .badge.danger { color: #fca5a5; border-color: rgba(239,68,68,.4); }
    .card {
      background: var(--surface); border: 1px solid var(--border);
      border-radius: 12px; padding: 16px; margin-bottom: 16px;
    }
    .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 12px; margin-bottom: 16px; }
    .kpi { background: var(--surface-2); border: 1px solid var(--border); border-radius: 10px; padding: 12px; }
    .kpi .val { font-size: 1.5rem; font-weight: 700; }
    .kpi .lbl { font-size: 0.8rem; color: var(--muted); }
    .row { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
    input, button {
      font: inherit; border-radius: 8px; border: 1px solid var(--border);
      padding: 8px 12px; background: var(--surface-2); color: var(--text);
    }
    input { flex: 1; min-width: 220px; }
    button { cursor: pointer; font-weight: 600; }
    button.primary { background: var(--accent); border-color: var(--accent); color: #fff; }
    button:disabled { opacity: 0.5; cursor: not-allowed; }
    .cols { display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 16px; }
    .list { display: flex; flex-direction: column; gap: 8px; max-height: 360px; overflow-y: auto; }
    .item {
      padding: 10px; border-radius: 8px; background: var(--surface-2);
      border: 1px solid var(--border); font-size: 0.86rem;
    }
    .item-top { display: flex; justify-content: space-between; gap: 8px; font-weight: 600; }
    .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 0.8rem; }
    pre {
      margin: 8px 0 0; padding: 10px; border-radius: 8px; background: #070b16;
      border: 1px solid var(--border); overflow-x: auto; font-size: 0.78rem;
    }
    .hidden { display: none; }
  </style>
</head>
<body>
  <div class="wrap">
    <header>
      <div>
        <h1>${title}</h1>
        <div class="sub mono">server_id=${safeId} · v${safeVersion} · /mcp ready</div>
      </div>
      <div class="badges">
        <select id="dash-lang-select" class="badge" aria-label="Dashboard language" style="color:var(--text);cursor:pointer">${langOptionsHtml}</select>
        <span id="sse-badge" class="badge">${escapeHtml(L.connecting)}</span>
        <span id="maintenance-badge" class="badge danger hidden">${escapeHtml(L.maintenanceMode)}</span>
        <span class="badge ${allowApply ? 'warn' : ''}">${escapeHtml(allowApply ? L.readWrite : L.previewOnly)}</span>
        ${kernelEnabled ? `<span class="badge ok">${escapeHtml(L.kernelStrict)}</span>` : ''}
      </div>
    </header>

    <section id="auth-card" class="card">
      <div class="row">
        <input id="token-input" type="password" placeholder="${escapeHtml(L.tokenPlaceholder)}" autocomplete="off" />
        <button id="login-btn" class="primary" type="button">${escapeHtml(L.connect)}</button>
      </div>
      <div id="auth-msg" class="sub" style="margin-top:8px"></div>
    </section>

    <main id="app" class="hidden">
      <section class="grid" id="kpis"></section>

      <section class="card">
        <div class="row" style="justify-content:space-between">
          <strong>${escapeHtml(L.operatorActions)}</strong>
          <div class="row">
            <button id="refresh-btn" type="button">${escapeHtml(L.refresh)}</button>
            <button id="pair-btn" type="button">${escapeHtml(L.pairIphone)}</button>
            <button id="mcp-btn" type="button">${escapeHtml(L.mintMcp)}</button>
            <button id="backup-btn" type="button">${escapeHtml(L.hotBackup)}</button>
            <button id="maintenance-btn" type="button">${escapeHtml(L.maintenanceOff)}</button>
            <button id="storefront-btn" type="button">${escapeHtml(L.openStorefront)}</button>
            <button id="pos-btn" type="button">${escapeHtml(L.openPos)}</button>
            <button id="wholesale-btn" type="button">Wholesale B2B</button>
            <button id="labels-btn" type="button">Barcode Labels</button>
            <button id="apidocs-btn" type="button">API Docs</button>
            <button id="logout-btn" type="button">${escapeHtml(L.signOut)}</button>
          </div>
        </div>
        <pre id="action-output" class="hidden"></pre>
      </section>

      <div class="cols">
        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.pendingApprovals)}</span><span id="approvals-count" class="sub">0</span></div>
          <div id="approvals-list" class="list"></div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px">
            <span>${escapeHtml(L.recentOrders)}</span>
            <div class="row">
              <select id="order-einvoice-fmt" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:3px 8px;font-size:12px">
                <option value="ubl">UBL 2.1 XML</option>
                <option value="xrechnung">XRechnung (DE)</option>
                <option value="fatturapa">FatturaPA (IT)</option>
                <option value="cfdi">CFDI 4.0 (MX)</option>
                <option value="nfe">NF-e 4.00 (BR)</option>
                <option value="india-irn">India IRN JSON</option>
                <option value="zatca-phase2">ZATCA Phase 2 (SA)</option>
              </select>
              <span id="orders-count" class="sub">0</span>
            </div>
          </div>
          <div id="orders-list" class="list"></div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.returnsPromotions)}</span><span id="retpromo-count" class="sub">0</span></div>
          <div id="retpromo-list" class="list"></div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.serverDoctor)}</span><span id="doctor-status" class="sub"></span></div>
          <div id="doctor-list" class="list"></div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.liveEvents)}</span><span class="sub">SSE</span></div>
          <div id="events-list" class="list"></div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.opsPlaybooks)}</span><span id="playbooks-count" class="sub">0</span></div>
          <div id="playbooks-list" class="list"></div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.auditTrail)}</span><span id="audit-count" class="sub">0</span></div>
          <div id="audit-list" class="list"></div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.csvMigration)}</span><span class="sub">Preview-first</span></div>
          <div class="row" style="margin-bottom:8px">
            <select id="import-entity" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:6px 10px">
              <option value="products">Products &amp; Inventory (Shopify or Generic CSV)</option>
              <option value="customers">Customers (Shopify or Generic CSV)</option>
            </select>
            <input id="import-file" type="file" accept=".csv,text/csv" style="max-width:220px" />
          </div>
          <textarea id="import-csv" rows="4" placeholder="Paste Shopify products_export.csv or generic sku,name,price,stock CSV..." style="width:100%;background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:8px;font-family:ui-monospace,monospace;font-size:12px;margin-bottom:8px"></textarea>
          <div class="row">
            <button id="import-preview-btn" type="button">${escapeHtml(L.previewCsv)}</button>
            <button id="import-apply-btn" type="button" class="primary">${escapeHtml(L.importNow)}</button>
          </div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.storefrontStudio)}</span><span id="sf-status" class="sub"></span></div>
          <div class="row" style="margin-bottom:8px;flex-wrap:wrap">
            <input id="sf-name" type="text" placeholder="Store name" style="flex:1;min-width:140px" />
            <select id="sf-currency" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:6px 10px">
              <option value="USD">USD</option><option value="EUR">EUR</option><option value="CHF">CHF</option>
              <option value="GBP">GBP</option><option value="JPY">JPY</option><option value="KRW">KRW</option>
              <option value="CNY">CNY</option><option value="SGD">SGD</option><option value="INR">INR</option>
              <option value="BRL">BRL</option><option value="MXN">MXN</option><option value="SAR">SAR</option>
              <option value="AED">AED</option><option value="ZAR">ZAR</option><option value="NGN">NGN</option>
              <option value="KES">KES</option><option value="AUD">AUD</option><option value="NZD">NZD</option>
              <option value="CAD">CAD</option><option value="KWD">KWD</option>
            </select>
            <select id="sf-locale" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:6px 10px">
              <option value="en-US">English US (en-US)</option><option value="en-AU">English AU (en-AU)</option>
              <option value="en-ZA">English ZA (en-ZA)</option><option value="en-SG">English SG (en-SG)</option>
              <option value="de-DE">Deutsch DE (de-DE)</option><option value="de-CH">Deutsch CH (de-CH)</option>
              <option value="fr-FR">Français (fr-FR)</option><option value="es-ES">Español (es-ES)</option>
              <option value="it-IT">Italiano (it-IT)</option><option value="nl-NL">Nederlands (nl-NL)</option>
              <option value="pt-BR">Português BR (pt-BR)</option><option value="ja-JP">日本語 (ja-JP)</option>
              <option value="ko-KR">한국어 (ko-KR)</option><option value="zh-CN">简体中文 (zh-CN)</option>
              <option value="zh-TW">繁體中文 (zh-TW)</option><option value="hi-IN">हिन्दी (hi-IN)</option>
              <option value="id-ID">Bahasa Indonesia (id-ID)</option><option value="th-TH">ไทย (th-TH)</option>
              <option value="vi-VN">Tiếng Việt (vi-VN)</option><option value="ms-MY">Bahasa Melayu (ms-MY)</option>
              <option value="sw-KE">Kiswahili (sw-KE)</option><option value="ar-SA">العربية RTL (ar-SA)</option>
            </select>
          </div>
          <div class="row" style="margin-bottom:8px;flex-wrap:wrap">
            <select id="sf-tax-incl" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:6px 10px">
              <option value="false">Tax-Exclusive (US)</option>
              <option value="true">Tax-Inclusive (VAT/GST)</option>
            </select>
            <input id="sf-tax" type="number" min="0" max="5000" placeholder="Tax bps (e.g. 825)" style="width:130px" />
            <input id="sf-ship" type="text" placeholder="Shipping (5.00)" style="width:120px" />
            <input id="sf-free" type="text" placeholder="Free over (75.00)" style="width:130px" />
            <select id="sf-pay" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:6px 10px">
              <option value="invoice">Invoice / Local</option>
              <option value="stripe_checkout">Stripe Checkout</option>
              <option value="cod">Cash on Delivery (COD)</option>
              <option value="net_invoice">Open Invoice (Kauf auf Rechnung)</option>
              <option value="pix_qr">Pix QR (Brazil)</option>
              <option value="upi_qr">UPI QR (India)</option>
              <option value="sepa_qr">SEPA GiroCode QR (EU/DACH)</option>
              <option value="promptpay_qr">PromptPay QR (Thailand)</option>
              <option value="paynow_qr">PayNow QR (Singapore)</option>
            </select>
            <select id="sf-theme" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:6px 10px">
              <option value="modern">Theme: Modern</option>
              <option value="editorial">Theme: Editorial</option>
              <option value="minimal">Theme: Minimal</option>
              <option value="bold">Theme: Bold</option>
            </select>
          </div>
          <div class="row" style="margin-bottom:8px;flex-wrap:wrap">
            <input id="sf-banner" type="text" placeholder="Custom announcement banner (optional)" style="flex:1;min-width:200px" />
          </div>
          <div class="row" style="margin-bottom:8px;flex-wrap:wrap">
            <button id="sf-save-btn" type="button" class="primary">${escapeHtml(L.saveStorefront)}</button>
            <button id="sf-ai-btn" type="button">AI Discovery JSON</button>
            <button id="sf-openapi-btn" type="button">OpenAPI 3.1 JSON</button>
            <button id="sf-docs-btn" type="button">API Docs</button>
            <button id="sf-sitemap-btn" type="button">Sitemap XML</button>
          </div>
          <div class="item-top" style="margin:6px 0"><span>${escapeHtml(L.regionLaunchpad)}</span><span id="reg-status" class="sub"></span></div>
          <div class="row" style="margin-bottom:8px;flex-wrap:wrap">
            <select id="reg-region-select" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:6px 10px;flex:1;min-width:190px">
              <option value="us">United States (USD · Tax-Excl)</option>
              <option value="dach">DACH — DE/AT/CH (EUR · 19% MwSt Incl)</option>
              <option value="eu">Europe EU &amp; UK (EUR · VAT Incl)</option>
              <option value="latam">South America / LATAM (BRL · IVA Incl)</option>
              <option value="sea">Southeast Asia (SGD · GST/VAT Incl)</option>
              <option value="china">China (CNY · 13% VAT Incl)</option>
              <option value="japan">Japan (JPY · 10% Tax Incl)</option>
              <option value="korea">South Korea (KRW · 10% VAT Incl)</option>
              <option value="india">India (INR · 18% GST Incl)</option>
              <option value="mena">Middle East / GCC (SAR · RTL · 15% VAT Incl)</option>
              <option value="africa">Africa (ZAR · VAT Incl)</option>
              <option value="australia">Australia &amp; NZ (AUD · 10% GST Incl)</option>
            </select>
            <button id="reg-apply-btn" type="button" class="primary">${escapeHtml(L.applyRegion)}</button>
          </div>
          <div class="row" style="flex-wrap:wrap">
            <button type="button" data-tax-preset="us-top-states">US States</button>
            <button type="button" data-tax-preset="dach">DACH</button>
            <button type="button" data-tax-preset="eu-vat">EU VAT</button>
            <button type="button" data-tax-preset="uk-jp-ca">UK / JP / CA</button>
            <button id="ship-preset-global-btn" type="button">Global Shipping</button>
          </div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.quickStudio)}</span><span class="sub">Instant /shop publish</span></div>
          <div class="row" style="margin-bottom:8px;flex-wrap:wrap">
            <input id="qp-name" type="text" placeholder="Product name" style="flex:1;min-width:130px" />
            <input id="qp-sku" type="text" placeholder="SKU" style="width:110px" />
            <input id="qp-price" type="text" placeholder="Price (24.99)" style="width:110px" />
            <input id="qp-qty" type="number" min="0" placeholder="Stock" style="width:85px" />
            <input id="qp-cat" type="text" placeholder="Category (optional)" style="width:130px" />
            <input id="qp-img" type="url" placeholder="Image HTTPS URL (optional)" style="flex:1;min-width:160px" />
            <button id="qp-create-btn" type="button" class="primary">${escapeHtml(L.addProduct)}</button>
          </div>
          <div class="row" style="margin-bottom:8px;flex-wrap:wrap">
            <input id="qp-upload-sku" type="text" placeholder="SKU for photo upload" style="width:160px" />
            <input id="qp-upload-file" type="file" accept="image/jpeg,image/png,image/webp,image/gif" style="flex:1;min-width:170px" />
            <button id="qp-upload-btn" type="button">Upload Photo</button>
          </div>
          <div class="row" style="margin-bottom:8px;flex-wrap:wrap">
            <input id="qc-code" type="text" placeholder="Coupon code (WELCOME20)" style="flex:1;min-width:140px" />
            <select id="qc-type" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:6px 10px">
              <option value="percentage_off">% Off</option>
              <option value="fixed_amount_off">Fixed Amount Off</option>
              <option value="free_shipping">Free Shipping</option>
            </select>
            <input id="qc-val" type="text" placeholder="Value (20)" style="width:95px" />
            <button id="qc-create-btn" type="button">${escapeHtml(L.createCoupon)}</button>
          </div>
          <div class="row" style="flex-wrap:wrap">
            <input id="pl-title" type="text" placeholder="Payment Link title (e.g. Starter Kit)" style="flex:1;min-width:150px" />
            <input id="pl-sku" type="text" placeholder="SKU" style="width:110px" />
            <input id="pl-qty" type="number" min="1" value="1" placeholder="Qty" style="width:72px" />
            <input id="pl-coupon" type="text" placeholder="Coupon (optional)" style="width:130px" />
            <button id="pl-create-btn" type="button">${escapeHtml(L.createPayLink)}</button>
          </div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.emailRecovery)}</span><span id="em-status" class="sub"></span></div>
          <div class="row" style="margin-bottom:8px;flex-wrap:wrap">
            <select id="em-provider" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:6px 10px">
              <option value="disabled">Disabled</option>
              <option value="capture">SQLite Capture (Sandbox)</option>
              <option value="resend">Resend</option>
              <option value="postmark">Postmark</option>
              <option value="webhook">Custom Webhook</option>
            </select>
            <input id="em-from" type="email" placeholder="orders@yourstore.com" style="flex:1;min-width:160px" />
            <input id="em-key" type="password" placeholder="API key / secret (optional)" style="flex:1;min-width:150px" />
            <button id="em-save-btn" type="button" class="primary">Save Email</button>
          </div>
          <div class="row" style="flex-wrap:wrap">
            <button id="em-recover-preview-btn" type="button">Preview Cart Recovery</button>
            <button id="em-recover-send-btn" type="button">Send Cart Recovery Emails</button>
          </div>
        </section>

        <section class="card">
          <div class="item-top" style="margin-bottom:10px"><span>${escapeHtml(L.accountingExports)}</span><span class="sub">${escapeHtml(L.accountingSubtitle)}</span></div>
          <div id="accounting-export-bar" class="row" style="flex-wrap:wrap">
            <button type="button" data-acct-fmt="datev&chart=skr03">DATEV (SKR03)</button>
            <button type="button" data-acct-fmt="datev&chart=skr04">DATEV (SKR04)</button>
            <button type="button" data-acct-fmt="gstr1-json">India GSTR-1 JSON</button>
            <button type="button" data-acct-fmt="gstr1-csv">India GSTR-1 CSV</button>
            <button type="button" data-acct-fmt="tally-xml">Tally Prime XML</button>
            <button type="button" data-acct-fmt="quickbooks-iif">QuickBooks IIF</button>
            <button type="button" data-acct-fmt="xero-csv">Xero CSV</button>
            <button type="button" data-acct-fmt="saft-xml">EU SAF-T XML</button>
          </div>
        </section>

        <section id="pos-control-card" class="card">
          <div class="item-top" style="margin-bottom:10px"><span>POS Shifts, 80mm Z-Reports &amp; BOPIS Pickups</span><span id="pos-shifts-count" class="sub">0</span></div>
          <div id="pos-shifts-list" class="list"></div>
          <div id="pos-pickups-dash-list" class="list" style="margin-top:8px"></div>
        </section>

        <section id="locations-card" class="card">
          <div class="item-top" style="margin-bottom:10px"><span>Multi-Location Stores &amp; Stock Transfers</span><span id="locations-count" class="sub">0</span></div>
          <div class="row" style="margin-bottom:8px;flex-wrap:wrap">
            <input id="loc-code" type="text" placeholder="Code (berlin-mitte)" style="width:140px" />
            <input id="loc-name" type="text" placeholder="Location Name" style="flex:1;min-width:140px" />
            <select id="loc-type" style="background:#0f172a;color:#e5e7eb;border:1px solid var(--border);border-radius:8px;padding:6px 10px">
              <option value="retail">Retail (BOPIS)</option>
              <option value="warehouse">Warehouse</option>
              <option value="popup">Pop-Up</option>
            </select>
            <button id="loc-add-btn" type="button" class="primary">Add Location</button>
          </div>
          <div id="locations-list" class="list"></div>
          <div id="transfers-list" class="list" style="margin-top:8px"></div>
        </section>

        <section id="wholesale-card" class="card">
          <div class="item-top" style="margin-bottom:10px"><span>B2B Wholesale Quotes &amp; Net-Terms POs</span><span id="wholesale-count" class="sub">0</span></div>
          <div id="wholesale-quotes-list" class="list"></div>
        </section>
      </div>
    </main>
  </div>

  <script nonce="${nonce}">
    (function () {
      var authCard = document.getElementById('auth-card');
      var authMsg = document.getElementById('auth-msg');
      var tokenInput = document.getElementById('token-input');
      var appEl = document.getElementById('app');
      var sseBadge = document.getElementById('sse-badge');
      var maintBadge = document.getElementById('maintenance-badge');
      var maintBtn = document.getElementById('maintenance-btn');
      var actionOut = document.getElementById('action-output');
      var allowApply = ${allowApply ? 'true' : 'false'};
      var currentMaintenanceMode = false;
      var es = null;

      function clearEl(el) { while (el.firstChild) el.removeChild(el.firstChild); }

      function makeItem(title, meta, extra) {
        var div = document.createElement('div');
        div.className = 'item';
        var top = document.createElement('div');
        top.className = 'item-top';
        var t = document.createElement('span');
        t.textContent = title;
        var m = document.createElement('span');
        m.className = 'sub';
        m.textContent = meta;
        top.appendChild(t);
        top.appendChild(m);
        div.appendChild(top);
        if (extra) {
          var p = document.createElement('div');
          p.className = 'sub mono';
          p.style.marginTop = '4px';
          p.textContent = extra;
          div.appendChild(p);
        }
        return div;
      }

      function showOutput(obj) {
        actionOut.textContent = typeof obj === 'string' ? obj : JSON.stringify(obj, null, 2);
        actionOut.classList.remove('hidden');
      }

      async function api(path, opts) {
        var res = await fetch(path, Object.assign({ credentials: 'same-origin' }, opts || {}));
        var data = await res.json().catch(function () { return {}; });
        if (!res.ok) throw new Error(data.error || ('HTTP ' + res.status));
        return data;
      }

      async function refreshAll() {
        var results = await Promise.allSettled([
          api('/api/commerce/summary'),
          api('/api/ai/escalation-queue?limit=20'),
          api('/api/commerce/orders?limit=15'),
          api('/api/server/doctor'),
          api('/api/server/events?limit=20'),
          api('/api/server/audit?limit=20'),
          api('/api/commerce/returns?limit=10'),
          api('/api/commerce/promotions?limit=10'),
          api('/api/server/policy'),
          api('/api/commerce/analytics?period=all_time'),
          api('/api/server/playbooks'),
          api('/api/server/storefront'),
          api('/api/server/tax-rules'),
          api('/api/server/shipping-zones'),
          api('/api/server/email'),
          api('/api/pos/shifts?limit=8'),
          api('/api/pos/pickups?status=ready&limit=8'),
          api('/api/commerce/locations'),
          api('/api/commerce/transfers?limit=8'),
          api('/api/wholesale/quotes?limit=10')
        ]);

        if (results[12] && results[12].status === 'fulfilled' && results[13] && results[13].status === 'fulfilled') {
          var taxCount = Number((results[12].value && results[12].value.total) || 0);
          var shipCount = Number((results[13].value && results[13].value.total) || 0);
          var regSt = document.getElementById('reg-status');
          if (regSt) regSt.textContent = taxCount + ' tax · ' + shipCount + ' zones';
        }
        if (results[14] && results[14].status === 'fulfilled') {
          var emCfg = (results[14].value && results[14].value.email) || {};
          var emSt = document.getElementById('em-status');
          if (emSt) emSt.textContent = (emCfg.provider || 'disabled') + (emCfg.configured ? ' (active)' : '');
        }

        if (results[11] && results[11].status === 'fulfilled') {
          var sf = (results[11].value && results[11].value.storefront) || {};
          var sfStatus = document.getElementById('sf-status');
          if (sfStatus) sfStatus.textContent = (sf.enabled ? 'Live' : 'Off') + ' · ' + (sf.currency || 'USD');
          var sfName = document.getElementById('sf-name');
          var sfCur = document.getElementById('sf-currency');
          var sfLoc = document.getElementById('sf-locale');
          var sfTaxIncl = document.getElementById('sf-tax-incl');
          var sfTax = document.getElementById('sf-tax');
          var sfShip = document.getElementById('sf-ship');
          var sfFree = document.getElementById('sf-free');
          var sfPay = document.getElementById('sf-pay');
          var sfTheme = document.getElementById('sf-theme');
          var sfBanner = document.getElementById('sf-banner');
          if (sfName && document.activeElement !== sfName) sfName.value = sf.storeName || '';
          if (sfCur && document.activeElement !== sfCur) sfCur.value = sf.currency || 'USD';
          if (sfLoc && document.activeElement !== sfLoc) sfLoc.value = sf.locale || 'en-US';
          if (sfTaxIncl && document.activeElement !== sfTaxIncl) sfTaxIncl.value = sf.pricesIncludeTax ? 'true' : 'false';
          if (sfTax && document.activeElement !== sfTax) sfTax.value = String(sf.taxRateBps || 0);
          if (sfShip && document.activeElement !== sfShip) sfShip.value = sf.shippingFlatRate || '0.00';
          if (sfFree && document.activeElement !== sfFree) sfFree.value = sf.freeShippingThreshold || '';
          if (sfPay && document.activeElement !== sfPay) sfPay.value = sf.paymentMode || 'invoice';
          if (sfTheme && document.activeElement !== sfTheme) sfTheme.value = sf.theme || 'modern';
          if (sfBanner && document.activeElement !== sfBanner) sfBanner.value = sf.announcementText || '';
        }

        if (results[8] && results[8].status === 'fulfilled') {
          var pol = (results[8].value && results[8].value.policy) || {};
          currentMaintenanceMode = Boolean(pol.maintenanceMode);
          if (maintBadge) {
            if (currentMaintenanceMode) {
              maintBadge.classList.remove('hidden');
            } else {
              maintBadge.classList.add('hidden');
            }
          }
          if (maintBtn) {
            maintBtn.textContent = currentMaintenanceMode ? 'Exit Maintenance' : 'Maintenance: Off';
          }
        }

        if (results[0].status === 'fulfilled') {
          var c = results[0].value.counts || {};
          var an = results[9] && results[9].status === 'fulfilled' ? results[9].value : null;
          var sales = (an && an.salesSummary) || {};
          var kpis = document.getElementById('kpis');
          clearEl(kpis);
          [
            ['Revenue', sales.totalRevenue != null ? '$' + String(sales.totalRevenue) : '$0'],
            ['Avg Order', sales.averageOrderValue != null ? '$' + String(sales.averageOrderValue) : '$0'],
            ['Orders', c.orders],
            ['Abandoned Carts', c.abandonedCarts],
            ['Pending Returns', c.pendingReturns],
            ['Payments', c.payments],
            ['Active Promos', c.activePromotions],
            ['Customers', c.customers],
            ['Products', c.products],
            ['SKUs', c.inventoryItems],
            ['Reorder Needed', c.reorderNeeded]
          ].forEach(function (pair) {
            var box = document.createElement('div');
            box.className = 'kpi';
            var v = document.createElement('div');
            v.className = 'val';
            v.textContent = String(pair[1] == null ? 0 : pair[1]);
            var l = document.createElement('div');
            l.className = 'lbl';
            l.textContent = pair[0];
            box.appendChild(v);
            box.appendChild(l);
            kpis.appendChild(box);
          });
        }

        if (results[1].status === 'fulfilled') {
          var q = results[1].value;
          document.getElementById('approvals-count').textContent = String(q.total || 0);
          var list = document.getElementById('approvals-list');
          clearEl(list);
          if (!q.items || q.items.length === 0) {
            list.appendChild(makeItem('All clear', 'No pending approvals'));
          } else {
            q.items.forEach(function (esc) {
              var row = makeItem(esc.title || esc.id, esc.status || 'pending', esc.description || '');
              var btns = document.createElement('div');
              btns.className = 'row';
              btns.style.marginTop = '8px';
              ['approve', 'deny'].forEach(function (act) {
                var b = document.createElement('button');
                b.type = 'button';
                b.textContent = act === 'approve' ? 'Approve' : 'Deny';
                if (act === 'approve') b.className = 'primary';
                b.addEventListener('click', function () {
                  api('/api/ai/loop-escalation', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ escalation_id: esc.id, action: act })
                  }).then(refreshAll).catch(function (e) { showOutput(e.message); });
                });
                btns.appendChild(b);
              });
              row.appendChild(btns);
              list.appendChild(row);
            });
          }
        }

        if (results[2].status === 'fulfilled') {
          var ordData = results[2].value;
          document.getElementById('orders-count').textContent = String(ordData.total || 0);
          var oList = document.getElementById('orders-list');
          clearEl(oList);
          if (!ordData.orders || ordData.orders.length === 0) {
            oList.appendChild(makeItem('No orders yet', ''));
          } else {
            ordData.orders.forEach(function (o) {
              var row = makeItem(
                o.orderNumber || o.id,
                o.status || 'pending',
                (o.currency || 'USD') + ' ' + String(o.totalAmountExact || o.totalAmount || '0')
              );
              var st = String(o.status || '').toLowerCase();
              var btns = document.createElement('div');
              btns.className = 'row';
              btns.style.marginTop = '8px';
              var slipBtn = document.createElement('button');
              slipBtn.type = 'button';
              slipBtn.textContent = 'Packing Slip';
              slipBtn.addEventListener('click', function () {
                window.open(
                  '/api/commerce/orders/' + encodeURIComponent(o.id) + '/packing-slip',
                  '_blank',
                  'noopener'
                );
              });
              btns.appendChild(slipBtn);
              var einvBtn = document.createElement('button');
              einvBtn.type = 'button';
              einvBtn.textContent = 'E-Invoice XML/JSON';
              einvBtn.addEventListener('click', function () {
                var fmtSel = document.getElementById('order-einvoice-fmt');
                var fmt = fmtSel ? fmtSel.value : 'ubl';
                window.open(
                  '/api/commerce/orders/' + encodeURIComponent(o.id) + '/e-invoice?format=' + encodeURIComponent(fmt),
                  '_blank',
                  'noopener'
                );
              });
              btns.appendChild(einvBtn);
              var thermBtn = document.createElement('button');
              thermBtn.type = 'button';
              thermBtn.textContent = '80mm Receipt';
              thermBtn.addEventListener('click', function () {
                window.open(
                  '/api/pos/orders/' + encodeURIComponent(o.orderNumber || o.id) + '/receipt?layout=thermal',
                  '_blank',
                  'noopener'
                );
              });
              btns.appendChild(thermBtn);
              if (allowApply && (st === 'pending' || st === 'confirmed' || st === 'processing')) {
                var shipBtn = document.createElement('button');
                shipBtn.type = 'button';
                shipBtn.className = 'primary';
                shipBtn.textContent = 'Ship';
                shipBtn.addEventListener('click', function () {
                  api('/api/commerce/orders/' + encodeURIComponent(o.id) + '/ship', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: '{}'
                  }).then(refreshAll).catch(function (e) { showOutput(e.message); });
                });
                var cancelBtn = document.createElement('button');
                cancelBtn.type = 'button';
                cancelBtn.textContent = 'Cancel';
                cancelBtn.addEventListener('click', function () {
                  api('/api/commerce/orders/' + encodeURIComponent(o.id) + '/cancel', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: '{}'
                  }).then(refreshAll).catch(function (e) { showOutput(e.message); });
                });
                btns.appendChild(shipBtn);
                btns.appendChild(cancelBtn);
              }
              row.appendChild(btns);
              oList.appendChild(row);
            });
          }
        }

        var rpList = document.getElementById('retpromo-list');
        if (rpList) {
          clearEl(rpList);
          var rets = results[6].status === 'fulfilled' ? (results[6].value.returns || []) : [];
          var promos = results[7].status === 'fulfilled' ? (results[7].value.promotions || []) : [];
          document.getElementById('retpromo-count').textContent = String(rets.length + promos.length);
          if (rets.length === 0 && promos.length === 0) {
            rpList.appendChild(makeItem('No returns or promotions yet', ''));
          }
          rets.forEach(function (ret) {
            var rRow = makeItem('Return: ' + (ret.reason || ret.id), ret.status || 'requested', 'Order ' + (ret.orderId || ''));
            var rst = String(ret.status || '').toLowerCase();
            if (allowApply && (rst === 'requested' || rst === 'pending' || rst === 'approved')) {
              var rBtns = document.createElement('div');
              rBtns.className = 'row';
              rBtns.style.marginTop = '8px';
              var rBtn = document.createElement('button');
              rBtn.type = 'button';
              rBtn.className = 'primary';
              var isApprove = rst === 'requested' || rst === 'pending';
              rBtn.textContent = isApprove ? 'Approve' : 'Complete & Restock';
              rBtn.addEventListener('click', function () {
                var ep = '/api/commerce/returns/' + encodeURIComponent(ret.id) + (isApprove ? '/approve' : '/complete');
                api(ep, {
                  method: 'POST',
                  headers: { 'Content-Type': 'application/json' },
                  body: JSON.stringify(isApprove ? {} : { disposition: 'restock' })
                }).then(refreshAll).catch(function (e) { showOutput(e.message); });
              });
              rBtns.appendChild(rBtn);
              rRow.appendChild(rBtns);
            }
            rpList.appendChild(rRow);
          });
          promos.forEach(function (pr) {
            var pRow = makeItem('Promo: ' + (pr.name || pr.id), pr.status || 'draft', pr.code || pr.promotionType || '');
            if (allowApply) {
              var pBtns = document.createElement('div');
              pBtns.className = 'row';
              pBtns.style.marginTop = '8px';
              var pBtn = document.createElement('button');
              pBtn.type = 'button';
              var isAct = String(pr.status || '').toLowerCase() === 'active';
              pBtn.textContent = isAct ? 'Pause' : 'Activate';
              pBtn.addEventListener('click', function () {
                var ep = '/api/commerce/promotions/' + encodeURIComponent(pr.id) + (isAct ? '/deactivate' : '/activate');
                api(ep, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' })
                  .then(refreshAll)
                  .catch(function (e) { showOutput(e.message); });
              });
              pBtns.appendChild(pBtn);
              pRow.appendChild(pBtns);
            }
            rpList.appendChild(pRow);
          });
        }

        if (results[3].status === 'fulfilled') {
          var doc = results[3].value;
          document.getElementById('doctor-status').textContent = doc.ok ? 'Healthy' : 'Attention needed';
          var dList = document.getElementById('doctor-list');
          clearEl(dList);
          (doc.checks || []).forEach(function (ch) {
            dList.appendChild(makeItem(ch.label, ch.status.toUpperCase(), ch.detail));
          });
        }

        if (results[4].status === 'fulfilled') {
          var evList = document.getElementById('events-list');
          clearEl(evList);
          (results[4].value.events || []).forEach(function (ev) {
            evList.appendChild(makeItem(ev.type, '#' + ev.seq, JSON.stringify(ev.payload || {})));
          });
        }

        if (results[5].status === 'fulfilled') {
          var entries = results[5].value.entries || [];
          document.getElementById('audit-count').textContent = String(entries.length);
          var aList = document.getElementById('audit-list');
          clearEl(aList);
          if (entries.length === 0) {
            aList.appendChild(makeItem('No audit entries yet', ''));
          } else {
            entries.forEach(function (entry) {
              aList.appendChild(makeItem(entry.type, '#' + entry.seq, JSON.stringify(entry.payload || {})));
            });
          }
        }
        if (results[10] && results[10].status === 'fulfilled') {
          var pbs = results[10].value.playbooks || [];
          var activeCount = pbs.filter(function (p) { return p.enabled; }).length;
          document.getElementById('playbooks-count').textContent = activeCount + '/' + pbs.length + ' active';
          var pbList = document.getElementById('playbooks-list');
          clearEl(pbList);
          pbs.forEach(function (pb) {
            var item = makeItem(
              pb.name,
              (pb.enabled ? 'ACTIVE · every ' + pb.intervalMinutes + 'm' : 'OFF'),
              pb.description
            );
            var row = document.createElement('div');
            row.className = 'row';
            row.style.marginTop = '8px';
            var toggleBtn = document.createElement('button');
            toggleBtn.className = pb.enabled ? 'btn' : 'btn primary';
            toggleBtn.textContent = pb.enabled ? 'Disable' : 'Enable';
            toggleBtn.addEventListener('click', function () {
              api('/api/server/playbooks/' + encodeURIComponent(pb.id) + '/' + (pb.enabled ? 'disable' : 'enable'), {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: '{}'
              }).then(function (r) { showOutput(r); void refreshAll(); })
                .catch(function (e) { showOutput(e.message); });
            });
            var runBtn = document.createElement('button');
            runBtn.className = 'btn';
            runBtn.textContent = 'Run Now';
            runBtn.addEventListener('click', function () {
              api('/api/server/playbooks/' + encodeURIComponent(pb.id) + '/run', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: '{}'
              }).then(function (r) { showOutput(r); void refreshAll(); })
                .catch(function (e) { showOutput(e.message); });
            });
            row.appendChild(toggleBtn);
            row.appendChild(runBtn);
            item.appendChild(row);
            pbList.appendChild(item);
          });
        }

        var shiftsList = document.getElementById('pos-shifts-list');
        var pickupsDashList = document.getElementById('pos-pickups-dash-list');
        if (shiftsList && results[15] && results[15].status === 'fulfilled') {
          var shifts = (results[15].value && results[15].value.shifts) || [];
          var readyPickups = (results[16] && results[16].status === 'fulfilled' && results[16].value && results[16].value.pickups) || [];
          document.getElementById('pos-shifts-count').textContent = shifts.length + ' shifts · ' + readyPickups.length + ' pickups';
          clearEl(shiftsList);
          if (!shifts.length) {
            shiftsList.appendChild(makeItem('No POS cash drawer shifts yet', 'Open /pos to start a shift', ''));
          } else {
            shifts.forEach(function (s) {
              var sRow = makeItem(
                s.registerId + ' · ' + s.id,
                String(s.status || 'open').toUpperCase(),
                'Float ' + s.openingFloat + ' ' + s.currency + ' · Expected ' + (s.expectedCash || s.openingFloat) + (s.cashVariance ? (' · Var ' + s.cashVariance) : '')
              );
              var sBtns = document.createElement('div');
              sBtns.className = 'row';
              sBtns.style.marginTop = '6px';
              var z80 = document.createElement('button');
              z80.type = 'button';
              z80.textContent = '80mm Z-Report';
              z80.addEventListener('click', function () {
                window.open('/api/pos/shifts/' + encodeURIComponent(s.id) + '/z-report?layout=thermal', '_blank', 'noopener');
              });
              var zA4 = document.createElement('button');
              zA4.type = 'button';
              zA4.textContent = 'A4 Z-Report';
              zA4.addEventListener('click', function () {
                window.open('/api/pos/shifts/' + encodeURIComponent(s.id) + '/z-report?layout=a4', '_blank', 'noopener');
              });
              sBtns.appendChild(z80);
              sBtns.appendChild(zA4);
              sRow.appendChild(sBtns);
              shiftsList.appendChild(sRow);
            });
          }
          if (pickupsDashList) {
            clearEl(pickupsDashList);
            readyPickups.forEach(function (pk) {
              pickupsDashList.appendChild(
                makeItem('BOPIS Pickup: ' + pk.orderNumber, 'READY · ' + pk.pickupCode, pk.customerName || pk.customerEmail)
              );
            });
          }
        }

        var locsList = document.getElementById('locations-list');
        var xfrList = document.getElementById('transfers-list');
        if (locsList && results[17] && results[17].status === 'fulfilled') {
          var locs = (results[17].value && results[17].value.locations) || [];
          var xfrs = (results[18] && results[18].status === 'fulfilled' && results[18].value && results[18].value.transfers) || [];
          document.getElementById('locations-count').textContent = locs.length + ' stores · ' + xfrs.length + ' transfers';
          clearEl(locsList);
          if (!locs.length) {
            locsList.appendChild(makeItem('No store locations registered', 'Add retail branches or warehouses above', ''));
          } else {
            locs.forEach(function (loc) {
              locsList.appendChild(
                makeItem(loc.name + ' (' + loc.code + ')', loc.type.toUpperCase() + (loc.pickupEnabled ? ' · BOPIS' : ''), (loc.address || '') + (loc.countryCode ? (' · ' + loc.countryCode) : ''))
              );
            });
          }
          if (xfrList) {
            clearEl(xfrList);
            xfrs.forEach(function (t) {
              var tRow = makeItem('Transfer ' + t.id, String(t.status || '').toUpperCase(), t.fromLocationId + ' -> ' + t.toLocationId + ' (' + (t.items ? t.items.length : 0) + ' SKU)');
              if (allowApply && t.status === 'in_transit') {
                var tBtns = document.createElement('div');
                tBtns.className = 'row';
                tBtns.style.marginTop = '6px';
                var recBtn = document.createElement('button');
                recBtn.type = 'button';
                recBtn.className = 'primary';
                recBtn.textContent = 'Receive Stock';
                recBtn.addEventListener('click', function () {
                  api('/api/commerce/transfers/' + encodeURIComponent(t.id) + '/receive', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' })
                    .then(function (r) { showOutput(r); void refreshAll(); })
                    .catch(function (e) { showOutput(e.message); });
                });
                var canBtn = document.createElement('button');
                canBtn.type = 'button';
                canBtn.textContent = 'Cancel';
                canBtn.addEventListener('click', function () {
                  api('/api/commerce/transfers/' + encodeURIComponent(t.id) + '/cancel', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' })
                    .then(function (r) { showOutput(r); void refreshAll(); })
                    .catch(function (e) { showOutput(e.message); });
                });
                tBtns.appendChild(recBtn);
                tBtns.appendChild(canBtn);
                tRow.appendChild(tBtns);
              }
              xfrList.appendChild(tRow);
            });
          }
        }

        var wsList = document.getElementById('wholesale-quotes-list');
        if (wsList && results[19] && results[19].status === 'fulfilled') {
          var quotes = (results[19].value && results[19].value.quotes) || [];
          document.getElementById('wholesale-count').textContent = String(quotes.length);
          clearEl(wsList);
          if (!quotes.length) {
            wsList.appendChild(makeItem('No B2B wholesale quotes yet', 'Share /wholesale for Net-Terms POs', ''));
          } else {
            quotes.forEach(function (q) {
              var qRow = makeItem(
                q.quoteNumber + ' · ' + q.companyName,
                String(q.status || '').toUpperCase(),
                q.currency + ' ' + q.total + ' · ' + String(q.paymentTerms || '').toUpperCase() + (q.reverseChargeApplied ? ' · EU Reverse Charge 0%' : '')
              );
              var qBtns = document.createElement('div');
              qBtns.className = 'row';
              qBtns.style.marginTop = '6px';
              var docBtn = document.createElement('button');
              docBtn.type = 'button';
              docBtn.textContent = 'Pro-Forma PDF';
              docBtn.addEventListener('click', function () {
                window.open('/api/wholesale/quotes/' + encodeURIComponent(q.quoteNumber) + '/document', '_blank', 'noopener');
              });
              qBtns.appendChild(docBtn);
              if (allowApply && q.status === 'pending') {
                var appBtn = document.createElement('button');
                appBtn.type = 'button';
                appBtn.textContent = 'Approve';
                appBtn.addEventListener('click', function () {
                  api('/api/wholesale/quotes/' + encodeURIComponent(q.quoteNumber) + '/approve', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' })
                    .then(function (r) { showOutput(r); void refreshAll(); })
                    .catch(function (e) { showOutput(e.message); });
                });
                qBtns.appendChild(appBtn);
              }
              if (allowApply && (q.status === 'pending' || q.status === 'approved')) {
                var convBtn = document.createElement('button');
                convBtn.type = 'button';
                convBtn.className = 'primary';
                convBtn.textContent = 'Convert -> Order';
                convBtn.addEventListener('click', function () {
                  api('/api/wholesale/quotes/' + encodeURIComponent(q.quoteNumber) + '/convert', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' })
                    .then(function (r) { showOutput(r); void refreshAll(); })
                    .catch(function (e) { showOutput(e.message); });
                });
                qBtns.appendChild(convBtn);
              }
              qRow.appendChild(qBtns);
              wsList.appendChild(qRow);
            });
          }
        }
      }

      function startEvents() {
        if (es) es.close();
        es = new EventSource('/api/events', { withCredentials: true });
        es.onopen = function () {
          sseBadge.textContent = 'Live SSE connected';
          sseBadge.className = 'badge ok';
        };
        es.onerror = function () {
          sseBadge.textContent = 'Reconnecting…';
          sseBadge.className = 'badge warn';
        };
        es.onmessage = function () {
          void refreshAll();
        };
      }

      async function checkSession() {
        try {
          var me = await api('/api/auth/me');
          if (me.authenticated) {
            authCard.classList.add('hidden');
            appEl.classList.remove('hidden');
            await refreshAll();
            startEvents();
            return;
          }
        } catch (_e) {}
        sseBadge.textContent = 'Sign in required';
        sseBadge.className = 'badge';
        authCard.classList.remove('hidden');
        appEl.classList.add('hidden');
      }

      document.getElementById('login-btn').addEventListener('click', async function () {
        authMsg.textContent = 'Signing in…';
        try {
          await api('/api/auth/login', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ token: tokenInput.value.trim() })
          });
          tokenInput.value = '';
          authMsg.textContent = '';
          await checkSession();
        } catch (err) {
          authMsg.textContent = err.message;
        }
      });

      document.getElementById('refresh-btn').addEventListener('click', function () { void refreshAll(); });
      document.getElementById('pair-btn').addEventListener('click', function () {
        api('/api/server/pairings', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ label: 'iPhone Console', role: 'admin' })
        }).then(showOutput).catch(function (e) { showOutput(e.message); });
      });
      document.getElementById('mcp-btn').addEventListener('click', function () {
        api('/api/server/agent-tokens', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ name: 'MCP Agent', role: 'agent' })
        }).then(function (r) { showOutput(r.mcpConfig); }).catch(function (e) { showOutput(e.message); });
      });
      document.getElementById('backup-btn').addEventListener('click', function () {
        api('/api/server/backup', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' })
          .then(function (r) { showOutput(r); void refreshAll(); })
          .catch(function (e) { showOutput(e.message); });
      });
      if (maintBtn) {
        maintBtn.addEventListener('click', function () {
          api('/api/server/policy', {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ maintenanceMode: !currentMaintenanceMode })
          })
            .then(function (r) { showOutput(r); void refreshAll(); })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      document.getElementById('storefront-btn').addEventListener('click', function () {
        window.open('/shop', '_blank', 'noopener');
      });
      document.getElementById('pos-btn').addEventListener('click', function () {
        window.open('/pos', '_blank', 'noopener');
      });
      var wsBtn = document.getElementById('wholesale-btn');
      if (wsBtn) wsBtn.addEventListener('click', function () { window.open('/wholesale', '_blank', 'noopener'); });
      var lblBtn = document.getElementById('labels-btn');
      if (lblBtn) lblBtn.addEventListener('click', function () { window.open('/api/pos/labels?layout=thermal', '_blank', 'noopener'); });
      var apiDocsBtn = document.getElementById('apidocs-btn');
      if (apiDocsBtn) apiDocsBtn.addEventListener('click', function () { window.open('/api/storefront/docs', '_blank', 'noopener'); });
      var locAddBtn = document.getElementById('loc-add-btn');
      if (locAddBtn) {
        if (!allowApply) locAddBtn.disabled = true;
        locAddBtn.addEventListener('click', function () {
          var code = document.getElementById('loc-code').value.trim();
          var name = document.getElementById('loc-name').value.trim();
          var locType = document.getElementById('loc-type').value;
          if (!code || !name) { showOutput('Enter location code and name.'); return; }
          api('/api/commerce/locations', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ code: code, name: name, type: locType, pickupEnabled: locType !== 'warehouse' })
          }).then(function (r) {
            showOutput(r);
            document.getElementById('loc-code').value = '';
            document.getElementById('loc-name').value = '';
            void refreshAll();
          }).catch(function (e) { showOutput(e.message); });
        });
      }
      var importFileInput = document.getElementById('import-file');
      var importCsvBox = document.getElementById('import-csv');
      var importEntitySel = document.getElementById('import-entity');
      if (importFileInput && importCsvBox) {
        importFileInput.addEventListener('change', function () {
          var f = importFileInput.files && importFileInput.files[0];
          if (!f) return;
          var reader = new FileReader();
          reader.onload = function () {
            importCsvBox.value = String(reader.result || '');
          };
          reader.readAsText(f);
        });
      }
      function runCsvImport(applyFlag) {
        var csv = importCsvBox ? importCsvBox.value : '';
        if (!csv.trim()) {
          showOutput('Select or paste a CSV file first.');
          return;
        }
        api('/api/commerce/import/csv', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            entity: importEntitySel ? importEntitySel.value : 'products',
            csv: csv,
            apply: applyFlag
          })
        })
          .then(function (r) { showOutput(r); if (applyFlag) void refreshAll(); })
          .catch(function (e) { showOutput(e.message); });
      }
      var importPrevBtn = document.getElementById('import-preview-btn');
      var importApplyBtn = document.getElementById('import-apply-btn');
      if (importPrevBtn) importPrevBtn.addEventListener('click', function () { runCsvImport(false); });
      if (importApplyBtn) {
        if (!allowApply) importApplyBtn.disabled = true;
        importApplyBtn.addEventListener('click', function () { runCsvImport(true); });
      }
      var sfSaveBtn = document.getElementById('sf-save-btn');
      if (sfSaveBtn) {
        sfSaveBtn.addEventListener('click', function () {
          var payload = {
            storeName: document.getElementById('sf-name').value.trim() || null,
            currency: document.getElementById('sf-currency').value,
            locale: document.getElementById('sf-locale').value,
            pricesIncludeTax: document.getElementById('sf-tax-incl').value === 'true',
            taxRateBps: Number.parseInt(document.getElementById('sf-tax').value || '0', 10) || 0,
            shippingFlatRate: document.getElementById('sf-ship').value.trim() || '0.00',
            freeShippingThreshold: document.getElementById('sf-free').value.trim() || null,
            paymentMode: document.getElementById('sf-pay').value,
            theme: document.getElementById('sf-theme').value,
            announcementText: document.getElementById('sf-banner').value.trim() || null
          };
          api('/api/server/storefront', {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(payload)
          })
            .then(function (r) { showOutput(r); void refreshAll(); })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      var sfAiBtn = document.getElementById('sf-ai-btn');
      if (sfAiBtn) {
        sfAiBtn.addEventListener('click', function () {
          window.open('/.well-known/agent-commerce.json', '_blank', 'noopener');
        });
      }
      var sfOpenApiBtn = document.getElementById('sf-openapi-btn');
      if (sfOpenApiBtn) {
        sfOpenApiBtn.addEventListener('click', function () {
          window.open('/api/storefront/openapi.json', '_blank', 'noopener');
        });
      }
      var sfDocsBtn = document.getElementById('sf-docs-btn');
      if (sfDocsBtn) {
        sfDocsBtn.addEventListener('click', function () {
          window.open('/api/storefront/docs', '_blank', 'noopener');
        });
      }
      var sfSitemapBtn = document.getElementById('sf-sitemap-btn');
      if (sfSitemapBtn) {
        sfSitemapBtn.addEventListener('click', function () {
          window.open('/sitemap.xml', '_blank', 'noopener');
        });
      }
      var regApplyBtn = document.getElementById('reg-apply-btn');
      if (regApplyBtn) {
        regApplyBtn.addEventListener('click', function () {
          var sel = document.getElementById('reg-region-select');
          var region = sel ? sel.value : 'us';
          api('/api/server/regions/apply', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ region: region })
          })
            .then(function (r) { showOutput(r); void refreshAll(); })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      document.querySelectorAll('[data-tax-preset]').forEach(function (btn) {
        btn.addEventListener('click', function () {
          var preset = btn.getAttribute('data-tax-preset');
          api('/api/server/tax-rules/preset', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ preset: preset })
          })
            .then(function (r) { showOutput(r); void refreshAll(); })
            .catch(function (e) { showOutput(e.message); });
        });
      });
      var shipPresetBtn = document.getElementById('ship-preset-global-btn');
      if (shipPresetBtn) {
        shipPresetBtn.addEventListener('click', function () {
          api('/api/server/shipping-zones/preset', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ preset: 'global-standard' })
          })
            .then(function (r) { showOutput(r); void refreshAll(); })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      var qpBtn = document.getElementById('qp-create-btn');
      if (qpBtn) {
        if (!allowApply) qpBtn.disabled = true;
        qpBtn.addEventListener('click', function () {
          api('/api/commerce/products', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              name: document.getElementById('qp-name').value.trim(),
              sku: document.getElementById('qp-sku').value.trim(),
              price: document.getElementById('qp-price').value.trim(),
              initialQuantity: Number.parseInt(document.getElementById('qp-qty').value || '0', 10) || 0,
              category: (document.getElementById('qp-cat').value || '').trim() || undefined,
              imageUrl: (document.getElementById('qp-img').value || '').trim() || undefined,
              activate: true
            })
          })
            .then(function (r) {
              showOutput(r);
              document.getElementById('qp-name').value = '';
              document.getElementById('qp-sku').value = '';
              document.getElementById('qp-price').value = '';
              document.getElementById('qp-qty').value = '';
              document.getElementById('qp-cat').value = '';
              document.getElementById('qp-img').value = '';
              void refreshAll();
            })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      var qpUploadBtn = document.getElementById('qp-upload-btn');
      if (qpUploadBtn) {
        if (!allowApply) qpUploadBtn.disabled = true;
        qpUploadBtn.addEventListener('click', function () {
          var sku = (document.getElementById('qp-upload-sku').value || '').trim();
          var fileInput = document.getElementById('qp-upload-file');
          var file = fileInput && fileInput.files && fileInput.files[0];
          if (!sku || !file) {
            showOutput('Provide both a SKU and a JPEG/PNG/WebP/GIF image file.');
            return;
          }
          fetch('/api/commerce/products/' + encodeURIComponent(sku) + '/image', {
            method: 'POST',
            credentials: 'same-origin',
            headers: { 'Content-Type': file.type || 'application/octet-stream', 'X-Image-Alt': sku },
            body: file
          })
            .then(function (r) { return r.json(); })
            .then(function (data) { showOutput(data); fileInput.value = ''; void refreshAll(); })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      var emSaveBtn = document.getElementById('em-save-btn');
      if (emSaveBtn) {
        emSaveBtn.addEventListener('click', function () {
          var payload = {
            provider: document.getElementById('em-provider').value,
            fromEmail: (document.getElementById('em-from').value || '').trim() || undefined,
            apiKey: (document.getElementById('em-key').value || '').trim() || undefined
          };
          api('/api/server/email', {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(payload)
          })
            .then(function (r) {
              document.getElementById('em-key').value = '';
              var st = document.getElementById('em-status');
              if (st && r.email) st.textContent = r.email.provider + (r.email.configured ? ' (active)' : '');
              showOutput(r);
            })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      var emPrevBtn = document.getElementById('em-recover-preview-btn');
      if (emPrevBtn) {
        emPrevBtn.addEventListener('click', function () {
          api('/api/server/email/recover-carts', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ apply: false, minAgeMinutes: 0 })
          })
            .then(function (r) { showOutput(r); })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      var emSendBtn = document.getElementById('em-recover-send-btn');
      if (emSendBtn) {
        emSendBtn.addEventListener('click', function () {
          api('/api/server/email/recover-carts', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ apply: true, minAgeMinutes: 0 })
          })
            .then(function (r) { showOutput(r); })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      var qcBtn = document.getElementById('qc-create-btn');
      if (qcBtn) {
        if (!allowApply) qcBtn.disabled = true;
        qcBtn.addEventListener('click', function () {
          var code = document.getElementById('qc-code').value.trim().toUpperCase();
          api('/api/commerce/promotions', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              name: code || 'Store Promo',
              code: code || undefined,
              type: document.getElementById('qc-type').value,
              value: document.getElementById('qc-val').value.trim() || '0'
            })
          })
            .then(function (r) {
              showOutput(r);
              document.getElementById('qc-code').value = '';
              document.getElementById('qc-val').value = '';
              void refreshAll();
            })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      var plBtn = document.getElementById('pl-create-btn');
      if (plBtn) {
        plBtn.addEventListener('click', function () {
          var sku = (document.getElementById('pl-sku').value || '').trim();
          var title = (document.getElementById('pl-title').value || '').trim();
          var qty = Math.max(1, Number.parseInt(document.getElementById('pl-qty').value || '1', 10) || 1);
          var coupon = (document.getElementById('pl-coupon').value || '').trim().toUpperCase();
          if (!sku || !title) {
            showOutput('Provide both a payment link title and a SKU.');
            return;
          }
          api('/api/server/payment-links', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              title: title,
              items: [{ sku: sku, quantity: qty }],
              couponCode: coupon || undefined
            })
          })
            .then(function (r) {
              showOutput(r);
              document.getElementById('pl-title').value = '';
              document.getElementById('pl-sku').value = '';
              document.getElementById('pl-coupon').value = '';
            })
            .catch(function (e) { showOutput(e.message); });
        });
      }
      var dashLangSel = document.getElementById('dash-lang-select');
      if (dashLangSel) {
        dashLangSel.addEventListener('change', function () {
          var nextLang = dashLangSel.value;
          try { window.localStorage.setItem('stateset_dashboard_lang', nextLang); } catch (_e) {}
          var u = new URL(window.location.href);
          u.searchParams.set('lang', nextLang);
          window.location.href = u.toString();
        });
      }
      var acctBar = document.getElementById('accounting-export-bar');
      if (acctBar) {
        acctBar.addEventListener('click', function (ev) {
          var btn = ev.target && ev.target.closest ? ev.target.closest('button[data-acct-fmt]') : null;
          if (!btn) return;
          var fmtQuery = btn.getAttribute('data-acct-fmt');
          if (!fmtQuery) return;
          window.open('/api/commerce/accounting/export?format=' + fmtQuery, '_blank', 'noopener');
        });
      }
      document.getElementById('logout-btn').addEventListener('click', function () {
        if (es) es.close();
        api('/api/auth/logout', { method: 'POST' }).finally(checkSession);
      });

      void checkSession();
    })();
  </script>
</body>
</html>`;

  const csp = [
    "default-src 'self'",
    `script-src 'nonce-${nonce}'`,
    `style-src 'nonce-${nonce}'`,
    "connect-src 'self'",
    "img-src 'self' data:",
    "frame-ancestors 'none'",
    "base-uri 'self'",
    "form-action 'self'",
  ].join('; ');

  return { html, csp };
}
