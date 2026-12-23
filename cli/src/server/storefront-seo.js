/**
 * Storefront SEO, Schema.org JSON-LD, Shareable Product Pages (`/shop/p/:sku`),
 * `/sitemap.xml`, and `/robots.txt` for StateSet iCommerce Server.
 */

import crypto from 'node:crypto';
import { resolveStorefrontLanguage } from './storefront-i18n.js';

function escapeHtml(val) {
  return String(val ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function escapeXml(val) {
  return String(val ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

/**
 * Serialize JSON-LD safely for embedding inside `<script type="application/ld+json">`
 * without allowing `</script>` or HTML injection.
 *
 * @param {unknown} obj
 * @returns {string}
 */
export function serializeSafeJsonLd(obj) {
  return JSON.stringify(obj)
    .replace(/</g, '\\u003c')
    .replace(/>/g, '\\u003e')
    .replace(/&/g, '\\u0026')
    .replace(/\u2028/g, '\\u2028')
    .replace(/\u2029/g, '\\u2029');
}

/**
 * Build Schema.org JSON-LD (`Store` + `ItemList` of `Product`/`Offer`) for `/shop`.
 *
 * @param {{
 *   storeName: string,
 *   tagline?: string,
 *   origin: string,
 *   currency: string,
 *   products?: Array<{ sku: string, name: string, description?: string, price: string, inStock?: boolean }>,
 * }} params
 */
export function buildStorefrontCatalogJsonLd(params) {
  const origin = String(params.origin || '').replace(/\/+$/, '');
  const products = Array.isArray(params.products) ? params.products.slice(0, 100) : [];
  return {
    '@context': 'https://schema.org',
    '@graph': [
      {
        '@type': 'Store',
        name: params.storeName,
        description: params.tagline || '',
        url: `${origin}/shop`,
        currenciesAccepted: params.currency,
      },
      {
        '@type': 'ItemList',
        name: `${params.storeName} Catalog`,
        numberOfItems: products.length,
        itemListElement: products.map((p, idx) => ({
          '@type': 'ListItem',
          position: idx + 1,
          url: `${origin}/shop/p/${encodeURIComponent(p.sku)}`,
          item: {
            '@type': 'Product',
            name: p.name,
            sku: p.sku,
            ...(p.imageUrl ? { image: p.imageUrl } : {}),
            ...(p.description ? { description: p.description } : {}),
            ...(p.reviewCount > 0 && p.averageRating > 0
              ? {
                  aggregateRating: {
                    '@type': 'AggregateRating',
                    ratingValue: Number(p.averageRating).toFixed(1),
                    reviewCount: p.reviewCount,
                    bestRating: 5,
                    worstRating: 1,
                  },
                }
              : {}),
            offers: {
              '@type': 'Offer',
              priceCurrency: params.currency,
              price: p.price,
              availability:
                p.inStock === false
                  ? 'https://schema.org/OutOfStock'
                  : 'https://schema.org/InStock',
              url: `${origin}/shop/p/${encodeURIComponent(p.sku)}`,
            },
          },
        })),
      },
    ],
  };
}

/**
 * Build Schema.org `Product` JSON-LD for an individual product landing page `/shop/p/:sku`.
 *
 * @param {{
 *   storeName: string,
 *   origin: string,
 *   currency: string,
 *   product: { sku: string, name: string, description?: string, price: string, inStock?: boolean },
 * }} params
 */
export function buildProductPageJsonLd(params) {
  const origin = String(params.origin || '').replace(/\/+$/, '');
  const p = params.product;
  return {
    '@context': 'https://schema.org',
    '@type': 'Product',
    name: p.name,
    sku: p.sku,
    ...(p.imageUrl ? { image: p.imageUrl } : {}),
    ...(p.description ? { description: p.description } : {}),
    brand: {
      '@type': 'Brand',
      name: params.storeName,
    },
    ...(p.reviewCount > 0 && p.averageRating > 0
      ? {
          aggregateRating: {
            '@type': 'AggregateRating',
            ratingValue: Number(p.averageRating).toFixed(1),
            reviewCount: p.reviewCount,
            bestRating: 5,
            worstRating: 1,
          },
        }
      : {}),
    offers: {
      '@type': 'Offer',
      priceCurrency: params.currency,
      price: p.price,
      availability:
        p.inStock === false ? 'https://schema.org/OutOfStock' : 'https://schema.org/InStock',
      url: `${origin}/shop/p/${encodeURIComponent(p.sku)}`,
    },
  };
}

/**
 * Render a CSP-nonce-hardened, SEO/OpenGraph-ready shareable product detail page (`GET /shop/p/:sku`).
 *
 * @param {{
 *   storeName: string,
 *   accentColor?: string,
 *   supportEmail?: string | null,
 *   locale?: string,
 *   lang?: string | null,
 *   origin: string,
 *   currency: string,
 *   product: {
 *     sku: string,
 *     name: string,
 *     description?: string,
 *     price: string,
 *     inStock?: boolean,
 *     availableQty?: number | null,
 *   },
 * }} params
 */
export function renderProductDetailPage(params) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const accent = /^#[0-9a-fA-F]{6}$/.test(params.accentColor || '')
    ? params.accentColor
    : '#2563eb';
  const i18n = resolveStorefrontLanguage({ lang: params.lang, locale: params.locale });
  const L = i18n.labels;
  const origin = String(params.origin || '').replace(/\/+$/, '');
  const p = params.product;
  const canonicalUrl = `${origin}/shop/p/${encodeURIComponent(p.sku)}`;
  const buyUrl = `/shop?add=${encodeURIComponent(p.sku)}${params.lang ? `&lang=${encodeURIComponent(i18n.lang)}` : ''}`;
  const backUrl = `/shop${params.lang ? `?lang=${encodeURIComponent(i18n.lang)}` : ''}`;
  const jsonLd = serializeSafeJsonLd(
    buildProductPageJsonLd({
      storeName: params.storeName,
      origin,
      currency: params.currency,
      product: p,
    }),
  );

  let stockText = L.inStock;
  let stockClass = 'stock-ok';
  if (p.inStock === false) {
    stockText = L.outOfStock;
    stockClass = 'stock-out';
  } else if (typeof p.availableQty === 'number' && p.availableQty <= 5) {
    stockText = `${p.availableQty} ${L.onlyLeft}`;
    stockClass = 'stock-low';
  }
  const approvedReviews = Array.isArray(params.reviews) ? params.reviews : [];
  const siblingVariants = Array.isArray(params.variants) ? params.variants : [];
  const variantsHtml =
    siblingVariants.length > 1
      ? `<div class="variants" aria-label="Variants">${siblingVariants
          .map((v) => {
            const activeCls = v.sku === p.sku ? ' active' : '';
            const label = v.variantName || v.sku;
            const vUrl = `/shop/p/${encodeURIComponent(v.sku)}${params.lang ? `?lang=${encodeURIComponent(i18n.lang)}` : ''}`;
            return `<a class="var-pill${activeCls}" href="${escapeHtml(vUrl)}">${escapeHtml(label)} · ${escapeHtml(params.currency)} ${escapeHtml(v.price)}</a>`;
          })
          .join('')}</div>`
      : '';
  const ratingHtml =
    p.reviewCount > 0 && p.averageRating > 0
      ? `<div class="rating">&#9733; ${escapeHtml(Number(p.averageRating).toFixed(1))} / 5 (${escapeHtml(p.reviewCount)})</div>`
      : '';
  const reviewsListHtml =
    approvedReviews.length > 0
      ? approvedReviews
          .slice(0, 20)
          .map(
            (rv) =>
              `<div class="rev"><div class="rev-top"><strong>${escapeHtml(rv.title || 'Customer Review')}</strong><span>${'&#9733;'.repeat(Math.max(1, Math.min(5, Number(rv.rating) || 5)))}${rv.verifiedPurchase ? ' · Verified Buyer' : ''}</span></div>${rv.body ? `<p class="rev-body">${escapeHtml(rv.body)}</p>` : ''}</div>`,
          )
          .join('')
      : '<p class="sku">No published reviews yet. Be the first to review this item.</p>';

  const html = `<!doctype html>
<html lang="${escapeHtml(i18n.lang)}" dir="${escapeHtml(i18n.dir)}">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>${escapeHtml(p.name)} — ${escapeHtml(params.storeName)}</title>
  <meta name="description" content="${escapeHtml(p.description || `${p.name} (${p.sku}) — ${params.currency} ${p.price}`)}" />
  <link rel="canonical" href="${escapeHtml(canonicalUrl)}" />
  <meta property="og:type" content="product" />
  <meta property="og:title" content="${escapeHtml(p.name)} — ${escapeHtml(params.storeName)}" />
  <meta property="og:description" content="${escapeHtml(p.description || `${params.currency} ${p.price}`)}" />
  <meta property="og:url" content="${escapeHtml(canonicalUrl)}" />
  ${p.imageUrl ? `<meta property="og:image" content="${escapeHtml(p.imageUrl)}" />\n  <meta name="twitter:card" content="summary_large_image" />` : '<meta name="twitter:card" content="summary" />'}
  <meta property="product:price:amount" content="${escapeHtml(p.price)}" />
  <meta property="product:price:currency" content="${escapeHtml(params.currency)}" />
  <script type="application/ld+json" nonce="${nonce}">${jsonLd}</script>
  <style nonce="${nonce}">
    :root{--accent:${accent};--bg:#f8fafc;--card:#ffffff;--ink:#0f172a;--muted:#64748b;--border:#e2e8f0}
    @media (prefers-color-scheme:dark){:root{--bg:#0b1120;--card:#111827;--ink:#f8fafc;--muted:#94a3b8;--border:#1f2937}}
    body{margin:0;padding:28px 18px;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;background:var(--bg);color:var(--ink)}
    .wrap{max-width:760px;margin:0 auto}
    .back{color:var(--muted);text-decoration:none;font-size:14px;display:inline-block;margin-bottom:18px}
    .card{background:var(--card);border:1px solid var(--border);border-radius:18px;padding:28px;box-shadow:0 6px 24px rgba(15,23,42,.08)}
    .brand{font-size:13px;font-weight:600;color:var(--accent);text-transform:uppercase;letter-spacing:.04em}
    h1{margin:6px 0 8px;font-size:28px;line-height:1.2}
    .sku{font-family:ui-monospace,monospace;font-size:12px;color:var(--muted)}
    .price{font-size:26px;font-weight:800;margin:18px 0 6px;font-variant-numeric:tabular-nums}
    .desc{font-size:15px;line-height:1.6;color:var(--muted);margin:14px 0 22px}
    .stock-ok{color:#16a34a;font-weight:600;font-size:13px}
    .stock-low{color:#d97706;font-weight:600;font-size:13px}
    .stock-out{color:#dc2626;font-weight:600;font-size:13px}
    .cta{display:inline-block;background:var(--accent);color:#fff;text-decoration:none;font-weight:700;padding:12px 22px;border-radius:10px;margin-top:8px}
    .cta.disabled{opacity:.5;pointer-events:none}
    .rating{color:#f59e0b;font-weight:700;font-size:14px;margin:8px 0}
    .reviews-card{margin-top:20px}
    .rev{padding:12px 0;border-bottom:1px solid var(--border)}
    .rev-top{display:flex;justify-content:space-between;gap:8px;font-size:14px}
    .rev-body{margin:6px 0 0;color:var(--muted);font-size:14px}
    .rev-form{display:flex;flex-direction:column;gap:10px;margin-top:14px}
    .rev-form input,.rev-form select,.rev-form textarea{font:inherit;padding:9px 11px;border-radius:9px;border:1px solid var(--border);background:var(--bg);color:var(--ink)}
    .rev-form button{align-self:flex-start;background:var(--accent);color:#fff;border:0;border-radius:9px;padding:9px 16px;font-weight:600;cursor:pointer}
    .hero-img{width:100%;max-height:360px;object-fit:cover;border-radius:12px;margin-bottom:16px;border:1px solid var(--border)}
    .variants{display:flex;flex-wrap:wrap;gap:8px;margin:14px 0}
    .var-pill{display:inline-block;padding:6px 12px;border-radius:999px;border:1px solid var(--border);color:var(--ink);text-decoration:none;font-size:13px;font-weight:600}
    .var-pill.active{border-color:var(--accent);background:var(--accent);color:#fff}
    footer{margin-top:24px;color:var(--muted);font-size:12px}
  </style>
</head>
<body>
  <div class="wrap">
    <a class="back" href="${escapeHtml(backUrl)}">&larr; ${escapeHtml(L.backToStore)}</a>
    <main class="card">
      ${p.imageUrl ? `<img class="hero-img" src="${escapeHtml(p.imageUrl)}" alt="${escapeHtml(p.imageAlt || p.name)}" />` : ''}
      <div class="brand">${escapeHtml(params.storeName)}</div>
      <h1>${escapeHtml(p.name)}</h1>
      <div class="sku">SKU: ${escapeHtml(p.sku)}</div>
      ${ratingHtml}
      <div class="price">${escapeHtml(params.currency)} ${escapeHtml(p.price)}</div>
      <div class="${stockClass}">${escapeHtml(stockText)}</div>
      ${variantsHtml}
      ${p.description ? `<p class="desc">${escapeHtml(p.description)}</p>` : ''}
      <a class="cta${p.inStock === false ? ' disabled' : ''}" href="${escapeHtml(buyUrl)}">${escapeHtml(p.inStock === false ? L.outOfStock : L.addToBag)}</a>
    </main>
    <section class="card reviews-card">
      <h2 style="margin:0 0 10px;font-size:18px">Customer Reviews</h2>
      ${reviewsListHtml}
      <form id="review-form" class="rev-form">
        <input id="rv-email" type="email" required placeholder="Your email (verified buyers get a badge)" />
        <select id="rv-rating"><option value="5">5 Stars</option><option value="4">4 Stars</option><option value="3">3 Stars</option><option value="2">2 Stars</option><option value="1">1 Star</option></select>
        <input id="rv-title" type="text" required maxlength="120" placeholder="Review headline" />
        <textarea id="rv-body" rows="3" maxlength="2000" placeholder="Share your experience..."></textarea>
        <button type="submit">Submit Review</button>
        <div id="rv-msg" class="sku"></div>
      </form>
    </section>
    <footer>${escapeHtml(L.poweredBy)}${params.supportEmail ? ` · ${escapeHtml(params.supportEmail)}` : ''}</footer>
  </div>
  <script nonce="${nonce}">
    (function(){
      var form=document.getElementById('review-form');
      var msg=document.getElementById('rv-msg');
      if(!form) return;
      form.addEventListener('submit',async function(ev){
        ev.preventDefault();
        msg.textContent='Submitting…';
        try{
          var res=await fetch('/api/storefront/products/'+encodeURIComponent(${serializeSafeJsonLd(String(p.sku ?? ''))})+'/reviews',{
            method:'POST',
            headers:{'Content-Type':'application/json'},
            body:JSON.stringify({
              email:document.getElementById('rv-email').value.trim(),
              rating:Number(document.getElementById('rv-rating').value),
              title:document.getElementById('rv-title').value.trim(),
              body:document.getElementById('rv-body').value.trim()
            })
          });
          var data=await res.json().catch(function(){return {};});
          if(!res.ok) throw new Error(data.error||('HTTP '+res.status));
          msg.textContent=data.review&&data.review.verifiedPurchase?'Submitted (Verified Buyer) — awaiting store approval.':'Review submitted — awaiting store approval.';
          form.reset();
        }catch(e){msg.textContent=e.message;}
      });
    })();
  </script>
</body>
</html>`;

  const csp = [
    "default-src 'none'",
    `style-src 'nonce-${nonce}'`,
    `script-src 'nonce-${nonce}'`,
    "img-src 'self' https: data:",
    "connect-src 'self'",
    "frame-ancestors 'none'",
    "base-uri 'self'",
    "form-action 'self'",
  ].join('; ');

  return { html, csp };
}

/**
 * Generate XML Sitemap (`GET /sitemap.xml`) advertising `/shop`, every active `/shop/p/:sku`,
 * and `/.well-known/agent-commerce.json`.
 *
 * @param {{
 *   origin: string,
 *   storefrontEnabled: boolean,
 *   products?: Array<{ sku: string }>,
 * }} params
 * @returns {string}
 */
export function buildSitemapXml(params) {
  const origin = String(params.origin || '').replace(/\/+$/, '');
  const urls = [];
  if (params.storefrontEnabled) {
    urls.push({ loc: `${origin}/shop`, priority: '1.0' });
    for (const p of params.products || []) {
      if (p?.sku) {
        urls.push({
          loc: `${origin}/shop/p/${encodeURIComponent(p.sku)}`,
          priority: '0.8',
        });
      }
    }
  }
  urls.push({ loc: `${origin}/.well-known/agent-commerce.json`, priority: '0.7' });

  const entries = urls
    .map(
      (u) =>
        `  <url>\n    <loc>${escapeXml(u.loc)}</loc>\n    <priority>${escapeXml(u.priority)}</priority>\n  </url>`,
    )
    .join('\n');

  return `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${entries}\n</urlset>\n`;
}

/**
 * Generate `/robots.txt` allowing public storefront & AI discovery indexing while blocking admin routes.
 *
 * @param {{ origin: string, storefrontEnabled: boolean }} params
 * @returns {string}
 */
export function buildRobotsTxt(params) {
  const origin = String(params.origin || '').replace(/\/+$/, '');
  const lines = ['User-agent: *'];
  if (params.storefrontEnabled) {
    lines.push('Allow: /shop');
    lines.push('Allow: /shop/p/');
  }
  lines.push('Allow: /.well-known/agent-commerce.json');
  lines.push('Disallow: /api/server/');
  lines.push('Disallow: /api/auth/');
  lines.push('Disallow: /api/ai/');
  lines.push('Disallow: /api/commerce/');
  lines.push('Disallow: /mcp');
  lines.push(`Sitemap: ${origin}/sitemap.xml`);
  return `${lines.join('\n')}\n`;
}
