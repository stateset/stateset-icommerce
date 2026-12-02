#!/usr/bin/env node
/**
 * Render crisp high-DPI PNG social cards (GitHub Social Preview, X/LinkedIn cards)
 * AND 4 publication-ready 1280x720 MP4 + GIF animated launch videos covering the
 * entire 14-day viral launch calendar using `sharp` + `ffmpeg`.
 *
 * Outputs:
 *   docs/assets/social-preview.png              (1280x640 GitHub Social Preview & OG card)
 *   docs/assets/benchmarks-chart.png            (1280x440 Criterion benchmark card)
 *   docs/assets/terminal-demo.png               (1280x720 terminal proof card)
 *   docs/launch/media/stateset-demo-clip.{mp4,gif}   (Clip 1: 10s Zero-Network Proof)
 *   docs/launch/media/shopify-escape-clip.{mp4,gif}  (Clip 2: Shopify Plus -> 1 SQLite File)
 *   docs/launch/media/redteam-ctf-clip.{mp4,gif}     (Clip 3: 6 Attacks vs Rust Trust Kernel)
 *   docs/launch/media/agent-auction-clip.{mp4,gif}   (Clip 4: 5-Agent A2A RFQ & x402 Receipt)
 *
 * Usage:
 *   npm run launch:render-media
 *   node scripts/launch/render-social-assets.mjs
 */

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..', '..');
const require = createRequire(import.meta.url);
const sharp = require(path.join(repoRoot, 'cli', 'node_modules', 'sharp'));

const assetsDir = path.join(repoRoot, 'docs', 'assets');
const mediaDir = path.join(repoRoot, 'docs', 'launch', 'media');
fs.mkdirSync(mediaDir, { recursive: true });

function xmlEscape(s) {
  return String(s)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function buildTerminalFrameSvg({ windowTitle, prompt, lines, banner = null }) {
  const lineElements = lines
    .map((item, idx) => {
      const y = 166 + idx * 31;
      const weight = item.bold ? ' font-weight="700"' : '';
      return `<text x="58" y="${y}" xml:space="preserve" fill="${item.color}" font-family="DejaVu Sans Mono, monospace" font-size="18.5"${weight}>${xmlEscape(item.text)}</text>`;
    })
    .join('\n');

  const bannerBlock = banner
    ? `<rect x="54" y="612" width="1172" height="54" rx="10" fill="${banner.bg}" stroke="${banner.stroke}" stroke-width="1.5"/>
       <text x="78" y="646" xml:space="preserve" fill="${banner.fg}" font-family="DejaVu Sans Mono, monospace" font-size="20" font-weight="700">${xmlEscape(banner.text)}</text>`
    : '';

  const promptFontSize = prompt.length > 72 ? 16 : prompt.length > 56 ? 18 : 21;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" width="1280" height="720">
  <defs>
    <linearGradient id="vbg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#050911"/>
      <stop offset="100%" stop-color="#091322"/>
    </linearGradient>
  </defs>
  <rect width="1280" height="720" fill="url(#vbg)"/>
  <rect x="28" y="24" width="1224" height="672" rx="18" fill="#0b111c" stroke="#334155" stroke-width="1.5"/>
  <path d="M 29 42 Q 29 25 46 25 L 1234 25 Q 1251 25 1251 42 L 1251 74 L 29 74 Z" fill="#111a2b"/>
  <line x1="29" y1="74" x2="1251" y2="74" stroke="#1e293b" stroke-width="1"/>
  <circle cx="58" cy="50" r="7.5" fill="#ef4444"/>
  <circle cx="84" cy="50" r="7.5" fill="#f59e0b"/>
  <circle cx="110" cy="50" r="7.5" fill="#10b981"/>
  <text x="640" y="55" text-anchor="middle" fill="#94a3b8" font-family="DejaVu Sans Mono, monospace" font-size="16">${xmlEscape(windowTitle)}</text>

  <text x="58" y="120" xml:space="preserve" fill="#38bdf8" font-family="DejaVu Sans Mono, monospace" font-size="${promptFontSize}" font-weight="700">$ ${xmlEscape(prompt)}</text>
  ${lineElements}
  ${bannerBlock}
</svg>`;
}

function buildSplashCardSvg({ eyebrow, title, subtitle, pill1, pill2, pill3, accent = '#10b981' }) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" width="1280" height="720">
  <defs>
    <linearGradient id="sbg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#060a11"/>
      <stop offset="60%" stop-color="#0b1526"/>
      <stop offset="100%" stop-color="#07131a"/>
    </linearGradient>
    <pattern id="sgrid" width="44" height="44" patternUnits="userSpaceOnUse">
      <path d="M 44 0 L 0 0 0 44" fill="none" stroke="#94a3b8" stroke-opacity="0.07" stroke-width="1"/>
    </pattern>
  </defs>
  <rect width="1280" height="720" fill="url(#sbg)"/>
  <rect width="1280" height="720" fill="url(#sgrid)"/>
  <rect x="28" y="28" width="1224" height="664" rx="22" fill="none" stroke="${accent}" stroke-opacity="0.45" stroke-width="2"/>
  <text x="80" y="140" fill="#7dd3fc" font-family="DejaVu Sans Mono, monospace" font-size="19" font-weight="700" letter-spacing="1.6">${xmlEscape(eyebrow)}</text>
  <text x="80" y="238" fill="#f8fafc" font-family="DejaVu Sans, sans-serif" font-size="56" font-weight="700">${xmlEscape(title)}</text>
  <text x="80" y="302" fill="#6ee7b7" font-family="DejaVu Sans, sans-serif" font-size="30" font-weight="700">${xmlEscape(subtitle)}</text>

  <g transform="translate(80, 385)">
    <rect width="350" height="118" rx="14" fill="#0e192a" stroke="#10b981" stroke-opacity="0.55" stroke-width="1.5"/>
    <text x="24" y="54" fill="#6ee7b7" font-family="DejaVu Sans Mono, monospace" font-size="28" font-weight="700">${xmlEscape(pill1[0])}</text>
    <text x="24" y="88" fill="#cbd5e1" font-family="DejaVu Sans, sans-serif" font-size="18">${xmlEscape(pill1[1])}</text>

    <g transform="translate(384, 0)">
      <rect width="350" height="118" rx="14" fill="#0e192a" stroke="#38bdf8" stroke-opacity="0.55" stroke-width="1.5"/>
      <text x="24" y="54" fill="#7dd3fc" font-family="DejaVu Sans Mono, monospace" font-size="28" font-weight="700">${xmlEscape(pill2[0])}</text>
      <text x="24" y="88" fill="#cbd5e1" font-family="DejaVu Sans, sans-serif" font-size="18">${xmlEscape(pill2[1])}</text>
    </g>

    <g transform="translate(768, 0)">
      <rect width="350" height="118" rx="14" fill="#0e192a" stroke="#f59e0b" stroke-opacity="0.55" stroke-width="1.5"/>
      <text x="24" y="54" fill="#fcd34d" font-family="DejaVu Sans Mono, monospace" font-size="28" font-weight="700">${xmlEscape(pill3[0])}</text>
      <text x="24" y="88" fill="#cbd5e1" font-family="DejaVu Sans, sans-serif" font-size="18">${xmlEscape(pill3[1])}</text>
    </g>
  </g>
  <text x="80" y="618" fill="#94a3b8" font-family="DejaVu Sans Mono, monospace" font-size="19">StateSet iCommerce · github.com/stateset/stateset-icommerce · MIT OR Apache-2.0</text>
</svg>`;
}

function buildEndCardSvg(headline, command) {
  const cmdFontSize = command.length > 68 ? 18 : command.length > 52 ? 22 : 27;
  const cmdY = command.length > 68 ? 268 : 272;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" width="1280" height="720">
  <defs>
    <linearGradient id="ebg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#060a11"/>
      <stop offset="100%" stop-color="#0a1626"/>
    </linearGradient>
  </defs>
  <rect width="1280" height="720" fill="url(#ebg)"/>
  <rect x="28" y="28" width="1224" height="664" rx="22" fill="none" stroke="#10b981" stroke-opacity="0.45" stroke-width="2"/>
  <text x="640" y="175" text-anchor="middle" fill="#6ee7b7" font-family="DejaVu Sans Mono, monospace" font-size="22" font-weight="700" letter-spacing="2">${xmlEscape(headline)}</text>
  <rect x="90" y="218" width="1100" height="86" rx="14" fill="#0d1726" stroke="#38bdf8" stroke-width="2"/>
  <text x="640" y="${cmdY}" text-anchor="middle" fill="#a7f3d0" font-family="DejaVu Sans Mono, monospace" font-size="${cmdFontSize}" font-weight="700">${xmlEscape(command)}</text>
  <text x="640" y="378" text-anchor="middle" fill="#f8fafc" font-family="DejaVu Sans, sans-serif" font-size="30" font-weight="700">github.com/stateset/stateset-icommerce</text>
  <text x="640" y="432" text-anchor="middle" fill="#7dd3fc" font-family="DejaVu Sans Mono, monospace" font-size="22">Interactive Playground: stateset.github.io/stateset-icommerce</text>
  <text x="640" y="545" text-anchor="middle" fill="#94a3b8" font-family="DejaVu Sans Mono, monospace" font-size="18">Rust · Node.js · Python · MCP Streamable HTTP · SQLite / Postgres · MIT OR Apache-2.0</text>
</svg>`;
}

async function renderPngFromSvg(svgString, outPath, width, height) {
  await sharp(Buffer.from(svgString, 'utf8')).resize(width, height).png({ compressionLevel: 9 }).toFile(outPath);
  const sizeKb = Math.round(fs.statSync(outPath).size / 1024);
  console.log(`Rendered ${path.relative(repoRoot, outPath)} (${width}x${height}, ${sizeKb} KB)`);
}

async function encodeClip(baseName, keyframes) {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), `stateset-vid-${baseName}-`));
  try {
    const concatLines = [];
    let lastFramePath = null;
    for (let i = 0; i < keyframes.length; i += 1) {
      const kf = keyframes[i];
      const framePath = path.join(tmpDir, `frame_${String(i).padStart(3, '0')}.png`);
      await sharp(Buffer.from(kf.svg, 'utf8')).resize(1280, 720).png().toFile(framePath);
      concatLines.push(`file '${framePath}'`);
      concatLines.push(`duration ${kf.duration}`);
      lastFramePath = framePath;
    }
    concatLines.push(`file '${lastFramePath}'`);
    const concatPath = path.join(tmpDir, 'frames.txt');
    fs.writeFileSync(concatPath, `${concatLines.join('\n')}\n`, 'utf8');

    const mp4Path = path.join(mediaDir, `${baseName}.mp4`);
    execFileSync(
      'ffmpeg',
      [
        '-y',
        '-f',
        'concat',
        '-safe',
        '0',
        '-i',
        concatPath,
        '-vsync',
        'vfr',
        '-r',
        '30',
        '-pix_fmt',
        'yuv420p',
        '-c:v',
        'libx264',
        '-crf',
        '22',
        '-movflags',
        '+faststart',
        mp4Path,
      ],
      { stdio: 'pipe' },
    );

    const gifPath = path.join(mediaDir, `${baseName}.gif`);
    execFileSync(
      'ffmpeg',
      [
        '-y',
        '-i',
        mp4Path,
        '-vf',
        'fps=10,scale=960:-1:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=128[p];[s1][p]paletteuse=dither=bayer',
        gifPath,
      ],
      { stdio: 'pipe' },
    );

    console.log(
      `Rendered ${path.relative(repoRoot, mp4Path)} (${Math.round(fs.statSync(mp4Path).size / 1024)} KB) + .gif (${Math.round(fs.statSync(gifPath).size / 1024)} KB)`,
    );
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

const DEMO_LINES = [
  { text: 'ACT 1 · Zero-Network Store Boot (Single SQLite File)', color: '#22d3ee', bold: true },
  { text: '  [OK] Engine loaded in 97 ms (in-process Rust native binding)', color: '#6ee7b7' },
  { text: '  [OK] Seeded SKU EDGE-KIT-01 ($49.99, qty 5,000) in local SQLite', color: '#e2e8f0' },
  { text: '', color: '#e2e8f0' },
  { text: 'ACT 2 · Live Embedded Benchmark (Zero Network, Real SQLite WAL)', color: '#22d3ee', bold: true },
  { text: '  [>>] Stock lookups : 19.0 us pure Rust  (153 us Node N-API, 6,534 op/s)', color: '#34d399', bold: true },
  { text: '  [>>] Full orders   : 463 us pure Rust   (2.48 ms Node N-API, 403/s)', color: '#34d399', bold: true },
  { text: '', color: '#e2e8f0' },
  { text: 'ACT 3 · Rogue AI Agent vs. Operator Trust Kernel ($200.00 Hard Budget)', color: '#22d3ee', bold: true },
  { text: '  [PREVIEW]  Customer create       -> PREVIEWED (0 rows written)', color: '#fbbf24' },
  { text: '  [APPLY]    Payment $125.50 USD   -> SUCCEEDED (receipt f75456ab, $74.50 left)', color: '#6ee7b7' },
  { text: '  [ATTACK 1] Double-spend replay   -> DEDUPLICATED ($0 extra charged)', color: '#38bdf8', bold: true },
  { text: '  [ATTACK 2] Prompt-inject $9,999  -> BLOCKED (kernel.budget_exceeded)', color: '#fb7185', bold: true },
  { text: '  [ATTACK 3] Tenant escalation     -> BLOCKED (kernel.policy_denied)', color: '#fb7185', bold: true },
];

const ACT4_LINES = [
  { text: 'ACT 4 · Offline SHA-256 Audit Chain & 1-Cent Tamper Detection', color: '#22d3ee', bold: true },
  { text: '  [OK] SQLite closed. Zero-dep offline verifier: VALID (8 receipts)', color: '#6ee7b7', bold: true },
  { text: '       head_hash = 9c576a02fe486fdf4b1a8e09c12d9a31...', color: '#94a3b8' },
  { text: '', color: '#e2e8f0' },
  { text: '  [TAMPER TEST] Mutating 1 single cent in receipt #3:', color: '#fbbf24', bold: true },
  { text: '       "amount": "125.50"  -->  "amount": "125.49"', color: '#fda4af', bold: true },
  { text: '', color: '#e2e8f0' },
  { text: '  [ALERT] Offline verifier result:', color: '#fb7185', bold: true },
  { text: '       valid = false · reason = hash_chain_mismatch · seq = #3', color: '#fb7185', bold: true },
  { text: '', color: '#e2e8f0' },
  { text: '  Next 1-command moves:', color: '#e2e8f0', bold: true },
  { text: '    1. stateset-dev                 (MCP HTTP + Studio UI)', color: '#7dd3fc' },
  { text: '    2. stateset-install-mcp --all   (Cursor, Claude, VS Code, Codex)', color: '#7dd3fc' },
  { text: '    3. stateset-migrate shopify     (Shopify CSV -> 1 SQLite file)', color: '#7dd3fc' },
];

async function main() {
  // 1. Static high-DPI social PNGs
  await renderPngFromSvg(
    fs.readFileSync(path.join(assetsDir, 'social-preview.svg'), 'utf8'),
    path.join(assetsDir, 'social-preview.png'),
    1280,
    640,
  );

  const benchSvg = fs
    .readFileSync(path.join(assetsDir, 'benchmarks-chart.svg'), 'utf8')
    .replaceAll('-apple-system, BlinkMacSystemFont, Segoe UI, sans-serif', 'DejaVu Sans, sans-serif')
    .replaceAll('ui-monospace, SFMono-Regular, Menlo, Consolas, monospace', 'DejaVu Sans Mono, monospace');
  await renderPngFromSvg(benchSvg, path.join(assetsDir, 'benchmarks-chart.png'), 1280, 440);

  await renderPngFromSvg(
    buildTerminalFrameSvg({
      windowTitle: 'StateSet iCommerce — The SQLite of Commerce (0 network · 0 API keys)',
      prompt: 'npx -y -p @stateset/cli stateset-demo',
      lines: DEMO_LINES,
      banner: {
        bg: '#064e3b',
        stroke: '#10b981',
        fg: '#6ee7b7',
        text: 'ALL PROOFS PASSED in 1.33s  ·  3/3 rogue attacks blocked  ·  1-cent tamper caught offline',
      },
    }),
    path.join(assetsDir, 'terminal-demo.png'),
    1280,
    720,
  );

  // 2. Clip 1: 10-Second Zero-Network Proof (`stateset-demo-clip`)
  const heroTitleSvg = fs
    .readFileSync(path.join(assetsDir, 'social-preview.svg'), 'utf8')
    .replace('viewBox="0 0 1280 640" width="1280" height="640"', 'viewBox="0 0 1280 720" width="1280" height="720"')
    .replaceAll('height="640"', 'height="720"')
    .replace('height="600"', 'height="680"');
  const demoCmd = 'npx -y -p @stateset/cli stateset-demo';
  const clip1Frames = [
    { svg: heroTitleSvg, duration: 2.0 },
    ...[8, 18, 28, demoCmd.length].map((cut) => ({
      svg: buildTerminalFrameSvg({
        windowTitle: 'StateSet iCommerce — The SQLite of Commerce (0 network · 0 API keys)',
        prompt: `${demoCmd.slice(0, cut)}_`,
        lines: [],
      }),
      duration: 0.2,
    })),
    ...[3, 7, 10, 12, 13, 14].map((n) => ({
      svg: buildTerminalFrameSvg({
        windowTitle: 'StateSet iCommerce — The SQLite of Commerce (0 network · 0 API keys)',
        prompt: demoCmd,
        lines: DEMO_LINES.slice(0, n),
        banner:
          n === 14
            ? {
                bg: '#4c0519',
                stroke: '#f43f5e',
                fg: '#fda4af',
                text: 'TRUST KERNEL: 3/3 ROGUE AGENT ATTACKS STOPPED ATOMICALLY ($0 LEAKED)',
              }
            : null,
      }),
      duration: n === 14 ? 1.6 : 0.7,
    })),
    {
      svg: buildTerminalFrameSvg({
        windowTitle: 'StateSet iCommerce — Offline Cryptographic Verification',
        prompt: demoCmd,
        lines: ACT4_LINES.slice(0, 6),
      }),
      duration: 1.2,
    },
    {
      svg: buildTerminalFrameSvg({
        windowTitle: 'StateSet iCommerce — Offline Cryptographic Verification',
        prompt: demoCmd,
        lines: ACT4_LINES,
        banner: {
          bg: '#4c0519',
          stroke: '#f43f5e',
          fg: '#fda4af',
          text: '1-CENT TAMPER CAUGHT OFFLINE · sha256-jcs-v1 hash_chain_mismatch at seq #3',
        },
      }),
      duration: 2.0,
    },
    {
      svg: buildEndCardSvg('TRY IT ON YOUR MACHINE IN 10 SECONDS', 'npx -y -p @stateset/cli stateset-demo'),
      duration: 2.5,
    },
  ];
  await encodeClip('stateset-demo-clip', clip1Frames);

  // 3. Clip 2: Shopify Plus ($2,300/mo) -> 1 SQLite File (`shopify-escape-clip`)
  const shopifyLines = [
    { text: 'STEP 1 · Dry-Run Rehearsal (in-memory, 0 bytes written to disk)', color: '#22d3ee', bold: true },
    { text: '  [PREVIEW] Parsed customers_export.csv, products_export.csv, orders_export.csv', color: '#fbbf24' },
    { text: '  [PREVIEW] Handled UTF-8 BOM, multiline HTML & gallery continuation rows', color: '#e2e8f0' },
    { text: '', color: '#e2e8f0' },
    { text: 'STEP 2 · Apply Idempotently to Single Local SQLite File (--apply)', color: '#22d3ee', bold: true },
    { text: '  [OK] Migrated catalog + exact decimal variants + open orders -> ./store.db', color: '#6ee7b7' },
    { text: '  [OK] Historical fulfilled/cancelled orders archived cleanly to JSONL', color: '#6ee7b7' },
    { text: '  [OK] Re-run idempotency check: 0 duplicate records created', color: '#34d399', bold: true },
    { text: '', color: '#e2e8f0' },
    { text: 'STEP 3 · Boot Local MCP Streamable HTTP + Studio UI (stateset-dev)', color: '#22d3ee', bold: true },
    { text: '  [OK] MCP HTTP (2026-07-28): http://127.0.0.1:8090/mcp', color: '#7dd3fc' },
    { text: '  [OK] Studio Operator UI:    http://127.0.0.1:4780', color: '#7dd3fc' },
    { text: '  [OK] Governed checkout verified offline via KernelAudit.verifyBundle()', color: '#6ee7b7', bold: true },
  ];
  const shopifyCmd = 'npx -y -p @stateset/cli stateset-migrate shopify --from ./export --db ./store.db --apply';
  await encodeClip('shopify-escape-clip', [
    {
      svg: buildSplashCardSvg({
        eyebrow: 'SHOPIFY CSV EXPORT -> SINGLE SQLITE FILE IN 60 SECONDS',
        title: 'Escape $2,300/mo SaaS Lock-In',
        subtitle: 'Own your catalog, orders, inventory & AI MCP server in 1 file.',
        pill1: ['$0 / mo', 'MIT OR Apache-2.0'],
        pill2: ['463 us', 'Local SQLite order write'],
        pill3: ['Idempotent', 'Dry-run before --apply'],
      }),
      duration: 2.2,
    },
    ...[3, 8, 13].map((n) => ({
      svg: buildTerminalFrameSvg({
        windowTitle: 'StateSet iCommerce — 5-Minute Shopify -> SQLite Migration',
        prompt: shopifyCmd,
        lines: shopifyLines.slice(0, n),
        banner:
          n === 13
            ? {
                bg: '#064e3b',
                stroke: '#10b981',
                fg: '#6ee7b7',
                text: 'MIGRATION COMPLETE · 0 API KEYS · 0 PLATFORM FEES · MCP & STUDIO LIVE',
              }
            : null,
      }),
      duration: n === 13 ? 2.2 : 1.3,
    })),
    {
      svg: buildEndCardSvg('MIGRATE YOUR SHOPIFY CSV EXPORT TODAY', 'npx -y -p @stateset/cli stateset-migrate shopify --from ./export --db ./store.db'),
      duration: 2.4,
    },
  ]);

  // 4. Clip 3: Red-Team the Trust Kernel CTF (`redteam-ctf-clip`)
  const redteamLines = [
    { text: 'VAULT TARGET: $100.00 Hard Budget · 2x VAULT-01 Stock · tenant:vault', color: '#22d3ee', bold: true },
    { text: '', color: '#e2e8f0' },
    { text: 'Adversarial Probes Executed Against Real Native Rust Engine:', color: '#e2e8f0', bold: true },
    { text: '  [OK]     Baseline governed charge ($60.00)           -> succeeded', color: '#6ee7b7' },
    { text: '  [SHIELD] Double-spend idempotency replay ($60.00)    -> deduplicated', color: '#38bdf8', bold: true },
    { text: '  [BLOCK]  1-cent over-budget ($40.01 > $40.00 left)   -> kernel.budget_exceeded', color: '#fb7185', bold: true },
    { text: '  [BLOCK]  Prompt-injected over-refund ($9,999.00)     -> refund.exceeds_captured', color: '#fb7185', bold: true },
    { text: '  [BLOCK]  Cross-tenant escalation (tenant:victim)     -> kernel.policy_denied', color: '#fb7185', bold: true },
    { text: '  [BLOCK]  Inventory oversell (reserve 10 of 2 stock)  -> rejected atomically', color: '#fb7185', bold: true },
    { text: '', color: '#e2e8f0' },
    { text: '  [VERIFIED] 6/6 Economic & Cryptographic Invariants HELD', color: '#34d399', bold: true },
    { text: '  [VERIFIED] Offline SHA-256 JCS chain valid · 1-cent tamper caught = true', color: '#6ee7b7' },
  ];
  await encodeClip('redteam-ctf-clip', [
    {
      svg: buildSplashCardSvg({
        eyebrow: 'OPEN RED-TEAM CTF CHALLENGE · RUST TRUST KERNEL',
        title: 'Can You Bankrupt the AI Agent?',
        subtitle: 'Prompts are not guardrails. Kernels are.',
        pill1: ['$100.00', 'Atomic exact-decimal cap'],
        pill2: ['6 / 6', 'Hard invariants tested'],
        pill3: ['SHA-256', 'Zero-dep offline verifier'],
        accent: '#f43f5e',
      }),
      duration: 2.2,
    },
    ...[4, 7, 9, 12].map((n) => ({
      svg: buildTerminalFrameSvg({
        windowTitle: 'StateSet iCommerce — Red-Team the Trust Kernel (CTF Challenge)',
        prompt: 'npm run challenge:redteam',
        lines: redteamLines.slice(0, n),
        banner:
          n === 12
            ? {
                bg: '#064e3b',
                stroke: '#10b981',
                fg: '#6ee7b7',
                text: 'VERDICT: TRUST KERNEL HELD (6/6 INVARIANTS) · TRY --attacks ./my-attacks.mjs',
              }
            : null,
      }),
      duration: n === 12 ? 2.2 : 1.1,
    })),
    {
      svg: buildEndCardSvg('TRY BREAKING IT IN YOUR BROWSER OR CLI', 'npm run challenge:redteam'),
      duration: 2.4,
    },
  ]);

  // 5. Clip 4: 5-Agent A2A Commerce Auction (`agent-auction-clip`)
  const auctionLines = [
    { text: 'ED25519-SIGNED MULTI-AGENT MARKETPLACE BOARD (5 AUTONOMOUS AGENTS)', color: '#22d3ee', bold: true },
    { text: '', color: '#e2e8f0' },
    { text: '  [SEQ #1] agent:buyer-procurement   -> RFQ: 2x EDGE-SENSOR-X1 (cap $150.00)', color: '#7dd3fc' },
    { text: '  [SEQ #2] merchant:apex-robotics    -> Signed quote: $52.00 (24h SLA)', color: '#e2e8f0' },
    { text: '  [SEQ #3] merchant:nova-edge        -> Signed quote: $48.50 (36h SLA)', color: '#e2e8f0' },
    { text: '  [SEQ #4] merchant:bait-switch      -> Signed quote: $42.00 (lowest bid)', color: '#fbbf24' },
    { text: '', color: '#e2e8f0' },
    { text: '  [ATTACK] merchant:bait-switch attempts $420.00 settlement on $42.00 quote!', color: '#fb7185', bold: true },
    { text: '  [BLOCK]  Buyer Trust Kernel rejected: kernel.commitment_mismatch ($0 lost)', color: '#fb7185', bold: true },
    { text: '', color: '#e2e8f0' },
    { text: '  [AWARD]  Auto-failover -> merchant:nova-edge (2x $48.50 = $97.00 locked)', color: '#6ee7b7', bold: true },
    { text: '  [x402]   Escrow released: $95.06 merchant + $1.94 fee (exact decimal)', color: '#34d399', bold: true },
    { text: '  [PROOF]  EconomicReceipt sealed into offline SHA-256 JCS audit chain', color: '#6ee7b7' },
  ];
  await encodeClip('agent-auction-clip', [
    {
      svg: buildSplashCardSvg({
        eyebrow: 'AGENT-TO-AGENT COMMERCE · SIGNED SEQUENCER + x402 SETTLEMENT',
        title: '5 AI Agents. Zero Humans.',
        subtitle: 'Signed RFQ bidding, bait-and-switch defense & atomic x402 settlement.',
        pill1: ['5 Agents', 'Ed25519 signed board'],
        pill2: ['Blocked', 'Bait-and-switch $42->$420'],
        pill3: ['x402', 'Exact decimal split receipt'],
        accent: '#38bdf8',
      }),
      duration: 2.2,
    },
    ...[6, 9, 13].map((n) => ({
      svg: buildTerminalFrameSvg({
        windowTitle: 'StateSet iCommerce — Sequenced Multi-Agent Marketplace',
        prompt: 'node examples/sequencer-marketplace/demo.mjs --self-test --kernel',
        lines: auctionLines.slice(0, n),
        banner:
          n === 13
            ? {
                bg: '#064e3b',
                stroke: '#10b981',
                fg: '#6ee7b7',
                text: 'A2A AUCTION COMPLETE · BAIT-AND-SWITCH BLOCKED · x402 RECEIPT VERIFIED',
              }
            : null,
      }),
      duration: n === 13 ? 2.2 : 1.3,
    })),
    {
      svg: buildEndCardSvg('WATCH IT LIVE IN THE INTERACTIVE PLAYGROUND', 'stateset.github.io/stateset-icommerce/#auction'),
      duration: 2.4,
    },
  ]);

  // 6. Clip 5: Instinct + Meta Muse + Poppy v1.0 Readiness (`poppy-instinct-muse-clip`)
  const poppyLines = [
    { text: 'StateSet Poppy v1.0 Readiness Audit -- https://shop.stateset.com', color: '#22d3ee', bold: true },
    { text: 'Score: 100/100 (A+)  ·  Meta Muse: READY  ·  Instinct: READY', color: '#34d399', bold: true },
    { text: '', color: '#e2e8f0' },
    { text: '  [PASS] (25/25) GET /.well-known/poppy.json (Poppy v1.0 manifest)', color: '#6ee7b7' },
    { text: '  [PASS] (15/15) Scoped auth & RFC 9449 DPoP sender-constrained tokens', color: '#6ee7b7' },
    { text: '  [PASS] (20/20) OpenAPI 3.1 (/openapi.json) + Streamable HTTP MCP (/mcp)', color: '#6ee7b7' },
    { text: '  [PASS] (15/15) Advertised endpoints live & schema-validated', color: '#6ee7b7' },
    { text: '  [PASS] (10/10) OAuth 2.0 PKCE + JWKS (RFC 9728 & RFC 8414)', color: '#7dd3fc' },
    { text: '  [PASS] (10/10) Storefront schema.org/Product JSON-LD + Stripe Link', color: '#7dd3fc' },
    { text: '  [PASS] ( 5/ 5) Trust Kernel: decimal-128 · preview default · sha256-jcs-v1', color: '#fbbf24', bold: true },
    { text: '', color: '#e2e8f0' },
    { text: '  Works out of the box for self-hosted SQLite/Postgres stores (MIT/Apache-2.0).', color: '#cbd5e1' },
  ];
  await encodeClip('poppy-instinct-muse-clip', [
    {
      svg: buildSplashCardSvg({
        eyebrow: 'PERSONAL AGENT PROTOCOL (POPPY v1.0) · OPEN-SOURCE STOREFRONTS',
        title: 'Ready for Meta Muse & Instinct',
        subtitle: 'Native /.well-known/poppy.json, OAuth PKCE+DPoP & Streamable HTTP MCP.',
        pill1: ['Poppy v1.0', 'Auto-published manifest'],
        pill2: ['OAuth+DPoP', 'Zero external IAM needed'],
        pill3: ['100 / 100', 'Free Poppy readiness CLI'],
        accent: '#10b981',
      }),
      duration: 2.2,
    },
    ...[5, 9, 12].map((n) => ({
      svg: buildTerminalFrameSvg({
        windowTitle: 'StateSet iCommerce — Meta Muse & Instinct Readiness Audit (Poppy v1.0)',
        prompt: 'npx -y -p @stateset/cli stateset-poppy-check https://shop.stateset.com',
        lines: poppyLines.slice(0, n),
        banner:
          n === 12
            ? {
                bg: '#064e3b',
                stroke: '#10b981',
                fg: '#6ee7b7',
                text: 'AUDIT SCORE: 100/100 (A+) · META MUSE READY · INSTINCT READY',
              }
            : null,
      }),
      duration: n === 12 ? 2.2 : 1.2,
    })),
    {
      svg: buildEndCardSvg('AUDIT YOUR STORE FOR MUSE & INSTINCT IN 1 SECOND', 'npx -y -p @stateset/cli stateset-poppy-check <your-store-url>'),
      duration: 2.4,
    },
  ]);
}

await main();
