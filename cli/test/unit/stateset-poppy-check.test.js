import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { execFile, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createServer } from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  auditPoppyOrigin,
  formatMarkdownLeaderboard,
  formatShareScorecard,
  generatePoppyFixKit,
  renderPoppyBadgeSvg,
} from '../../bin/stateset-poppy-check.js';

function runCliAsync(args) {
  return new Promise((resolve) => {
    execFile(process.execPath, args, { encoding: 'utf8' }, (error, stdout, stderr) => {
      resolve({ status: error ? (error.code ?? 1) : 0, stdout, stderr });
    });
  });
}

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const CHECK_BIN = path.resolve(__dirname, '../../bin/stateset-poppy-check.js');

describe('stateset-poppy-check Meta Muse & Instinct readiness auditor', () => {
  it('scores 100/100 (A+) in --self-test mode against StateSet Muse + OAuth + Poppy server', () => {
    const out = execFileSync(process.execPath, [CHECK_BIN, '--self-test', '--json'], {
      encoding: 'utf8',
    });
    const report = JSON.parse(out);
    assert.equal(report.ok, true);
    assert.equal(report.score, 100);
    assert.equal(report.grade, 'A+');
    assert.equal(report.museReady, true);
    assert.equal(report.instinctReady, true);

    const share = formatShareScorecard(report);
    assert.match(share, /100\/100 \(A\+\)/);
    assert.match(share, /stateset-poppy-check/);
  });

  it('scores 0/100 (F) cleanly on a bare store with no Poppy, OAuth, or JSON-LD', async () => {
    const srv = createServer((_req, res) => {
      res.writeHead(404, { 'Content-Type': 'text/plain' });
      res.end('Not found');
    });
    await new Promise((resolve) => srv.listen(0, '127.0.0.1', resolve));
    const { port } = srv.address();
    try {
      const report = await auditPoppyOrigin(`http://127.0.0.1:${port}`, { timeoutMs: 2000 });
      assert.equal(report.score, 0);
      assert.equal(report.grade, 'F');
      assert.equal(report.museReady, false);
      assert.equal(report.instinctReady, false);

      // Verify --min-score CI gate exits 1 on a 0/100 store (async so parent HTTP server stays responsive)
      const failed = await runCliAsync([
        CHECK_BIN,
        `http://127.0.0.1:${port}`,
        '--timeout',
        '2000',
        '--min-score',
        '80',
        '--json',
      ]);
      assert.equal(failed.status, 1);
      const failedJson = JSON.parse(failed.stdout);
      assert.equal(failedJson.minScore, 80);
      assert.equal(failedJson.passedMinScore, false);
    } finally {
      await new Promise((resolve) => srv.close(resolve));
    }
  });

  it('generates shields-style SVG readiness badges via renderPoppyBadgeSvg and --badge', () => {
    const emerald = renderPoppyBadgeSvg({ score: 100, maxScore: 100, grade: 'A+' });
    assert.match(emerald, /^<svg /);
    assert.match(emerald, /#10b981/);
    assert.match(emerald, /100\/100 A\+/);

    const red = renderPoppyBadgeSvg({ score: 0, maxScore: 100, grade: 'F' });
    assert.match(red, /#e11d48/);
    assert.match(red, /0\/100 F/);

    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'poppy-badge-'));
    const badgeFile = path.join(tmpDir, 'nested', 'poppy-badge.svg');
    try {
      const out = execFileSync(
        process.execPath,
        [CHECK_BIN, '--self-test', '--badge', badgeFile, '--min-score', '95', '--json'],
        { encoding: 'utf8' },
      );
      const parsed = JSON.parse(out);
      assert.equal(parsed.score, 100);
      assert.equal(parsed.passedMinScore, true);
      const svg = fs.readFileSync(badgeFile, 'utf8');
      assert.match(svg, /Poppy v1\.0/);
      assert.match(svg, /100\/100 A\+/);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('generates a complete 7-file drop-in Poppy upgrade kit via --fix', () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'poppy-fix-kit-'));
    try {
      const kit = generatePoppyFixKit(
        {
          origin: 'https://shop.acme.example',
          score: 0,
          maxScore: 100,
          grade: 'F',
          checks: [
            {
              id: 'poppy_manifest',
              label: 'GET /.well-known/poppy.json',
              points: 0,
              maxPoints: 25,
              pass: false,
              detail: 'HTTP 404',
            },
          ],
        },
        tmpDir,
        { storeName: 'Acme Hardware' },
      );
      assert.equal(kit.files.length, 7);
      const poppy = JSON.parse(
        fs.readFileSync(path.join(tmpDir, '.well-known/poppy.json'), 'utf8'),
      );
      assert.equal(poppy.protocol_version, '1.0');
      assert.equal(poppy.organization.name, 'Acme Hardware');
      assert.equal(poppy.organization.domain, 'shop.acme.example');
      assert.equal(poppy.apis.length, 2);
      const oauthMeta = JSON.parse(
        fs.readFileSync(path.join(tmpDir, '.well-known/oauth-protected-resource'), 'utf8'),
      );
      assert.equal(oauthMeta.resource, 'https://shop.acme.example');
      assert.match(
        fs.readFileSync(path.join(tmpDir, 'Caddyfile.snippet'), 'utf8'),
        /shop\.acme\.example/,
      );
      assert.match(
        fs.readFileSync(path.join(tmpDir, 'next-poppy-route.ts'), 'utf8'),
        /NextResponse/,
      );
      assert.match(
        fs.readFileSync(path.join(tmpDir, 'product-jsonld.snippet.html'), 'utf8'),
        /schema\.org/,
      );
      assert.match(
        fs.readFileSync(path.join(tmpDir, 'README.md'), 'utf8'),
        /Gaps Fixed by This Kit/,
      );
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('audits multiple origins concurrently and renders a sorted Markdown leaderboard', async () => {
    const bareSrv = createServer((_req, res) => {
      res.writeHead(404, { 'Content-Type': 'text/plain' });
      res.end('Not found');
    });
    const basicSrv = createServer((req, res) => {
      if (req.url === '/.well-known/poppy.json') {
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(
          JSON.stringify({
            protocol_version: '1.0',
            organization: { name: 'Basic Store' },
            auth: { scopes: ['poppy:read'], dpop_supported: true },
          }),
        );
        return;
      }
      res.writeHead(404, { 'Content-Type': 'text/plain' });
      res.end('Not found');
    });

    await Promise.all([
      new Promise((resolve) => bareSrv.listen(0, '127.0.0.1', resolve)),
      new Promise((resolve) => basicSrv.listen(0, '127.0.0.1', resolve)),
    ]);
    const bareUrl = `http://127.0.0.1:${bareSrv.address().port}`;
    const basicUrl = `http://127.0.0.1:${basicSrv.address().port}`;
    try {
      const mdRes = await runCliAsync([
        CHECK_BIN,
        bareUrl,
        basicUrl,
        '--timeout',
        '2000',
        '--markdown',
      ]);
      assert.equal(mdRes.status, 0);
      assert.match(mdRes.stdout, /\| #1 \| `http:\/\/127\.0\.0\.1:/);
      // Higher-scoring basicUrl (40/100) must rank above bareUrl (0/100)
      assert.ok(mdRes.stdout.indexOf(basicUrl) < mdRes.stdout.indexOf(bareUrl));

      const table = formatMarkdownLeaderboard([
        {
          origin: 'https://bare.example',
          score: 0,
          maxScore: 100,
          grade: 'F',
          museReady: false,
          instinctReady: false,
          checks: [],
        },
        {
          origin: 'https://stateset.example',
          score: 100,
          maxScore: 100,
          grade: 'A+',
          museReady: true,
          instinctReady: true,
          checks: [],
        },
      ]);
      assert.ok(table.indexOf('https://stateset.example') < table.indexOf('https://bare.example'));
    } finally {
      await Promise.all([
        new Promise((resolve) => bareSrv.close(resolve)),
        new Promise((resolve) => basicSrv.close(resolve)),
      ]);
    }
  });
});
