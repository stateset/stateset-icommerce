import { describe, it, before, after } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { scaffold } from '../src/index.js';
import {
  backupSqlite,
  verifyBackup,
  restoreSqlite,
  signAwsV4Request,
} from '../src/backup-sqlite.js';
import {
  calculateWholesaleQuote,
  evaluateNetTermsCredit,
} from '../templates/b2b-wholesale/lib/b2b-wholesale.js';
import {
  hasSubscriptionEntitlement,
  summarizeDunningState,
} from '../templates/subscriptions/lib/subscriptions-portal.js';

const tmpBase = path.join(os.tmpdir(), 'create-stateset-app-v2-tests');

function uniqueDir(prefix = 'app') {
  return path.join(tmpBase, `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`);
}

before(() => {
  fs.mkdirSync(tmpBase, { recursive: true });
});

after(() => {
  fs.rmSync(tmpBase, { recursive: true, force: true });
});

describe('create-stateset-app v2 production kit', () => {
  it('scaffolds b2b-wholesale template via CLI with deploy kit and zero leftover placeholders', () => {
    const dir = uniqueDir('acme-wholesale');
    const cli = path.resolve(import.meta.dirname, '../bin/create-stateset-app.js');
    const res = spawnSync(
      process.execPath,
      [cli, dir, '--template', 'b2b-wholesale', '--yes', '--skip-install'],
      { encoding: 'utf8', timeout: 10_000 },
    );
    assert.equal(res.status, 0, res.stderr || res.stdout);
    assert.ok(fs.existsSync(path.join(dir, 'app', 'wholesale', 'page.tsx')));
    assert.ok(fs.existsSync(path.join(dir, 'app', 'api', 'b2b', 'quotes', 'route.ts')));
    assert.ok(fs.existsSync(path.join(dir, 'app', 'api', 'b2b', 'credit', 'route.ts')));
    assert.ok(fs.existsSync(path.join(dir, 'lib', 'b2b-wholesale.js')));
    assert.ok(fs.existsSync(path.join(dir, 'scripts', 'seed-b2b.js')));
    assert.ok(fs.existsSync(path.join(dir, 'docker-compose.yml')));
    assert.ok(fs.existsSync(path.join(dir, 'fly.toml')));
    assert.ok(fs.existsSync(path.join(dir, 'railway.json')));
    assert.ok(fs.existsSync(path.join(dir, 'scripts', 'backup-sqlite.mjs')));

    const wholesalePage = fs.readFileSync(path.join(dir, 'app', 'wholesale', 'page.tsx'), 'utf8');
    assert.equal(wholesalePage.includes('{{STORE_NAME}}'), false);
    const pkg = JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8'));
    assert.equal(pkg.scripts['seed:b2b'], 'node scripts/seed-b2b.js');
    assert.equal(pkg.scripts['backup:create'], 'node scripts/backup-sqlite.mjs backup');
  });

  it('scaffolds subscriptions template and supports --no-deploy opt-out', async () => {
    const dir = uniqueDir('club-subs');
    await scaffold({
      projectName: 'club-subs',
      storeName: 'Club Subs',
      targetDir: dir,
      skipInstall: true,
      pm: 'npm',
      template: 'subscriptions',
      includeDeployKit: false,
    });
    assert.ok(fs.existsSync(path.join(dir, 'app', 'subscriptions', 'page.tsx')));
    assert.ok(fs.existsSync(path.join(dir, 'app', 'api', 'subscriptions', 'route.ts')));
    assert.ok(fs.existsSync(path.join(dir, 'app', 'api', 'subscriptions', 'portal', 'route.ts')));
    assert.ok(fs.existsSync(path.join(dir, 'scripts', 'seed-subscriptions.js')));
    assert.equal(fs.existsSync(path.join(dir, 'fly.toml')), false);
    const subsPage = fs.readFileSync(path.join(dir, 'app', 'subscriptions', 'page.tsx'), 'utf8');
    assert.ok(subsPage.includes('Club Subs'));
    assert.equal(subsPage.includes('{{STORE_NAME}}'), false);
  });

  it('rejects unsupported template names cleanly', async () => {
    await assert.rejects(
      () =>
        scaffold({
          projectName: 'bad-tpl',
          storeName: 'Bad',
          targetDir: uniqueDir('bad'),
          skipInstall: true,
          pm: 'npm',
          template: 'unknown-template',
        }),
      /Unsupported template/,
    );
  });

  it('computes exact-decimal B2B volume quotes and Net-30 credit checks without float drift', () => {
    const quote = calculateWholesaleQuote([
      { sku: 'CASE-1', name: 'Widget Case', unitPrice: '19.99', quantity: 50 },
      { sku: 'CASE-2', name: 'Bolt Pack', unitPrice: '0.10', quantity: 10 },
    ]);
    // 50 * 19.99 = 999.50; 12% discount = 119.94 => 879.56
    // 10 * 0.10 = 1.00; 5% discount = 0.05 => 0.95
    // Total = 880.51
    assert.equal(quote.subtotal, '1000.50');
    assert.equal(quote.discountTotal, '119.99');
    assert.equal(quote.total, '880.51');

    const ok = evaluateNetTermsCredit({
      creditLimit: '5000.00',
      currentBalance: '1200.00',
      orderTotal: quote.total,
      terms: 'net_30',
    });
    assert.equal(ok.approved, true);
    assert.equal(ok.dueInDays, 30);
    assert.equal(ok.remainingAfterOrder, '2919.49');

    const denied = evaluateNetTermsCredit({
      creditLimit: '1000.00',
      currentBalance: '500.00',
      orderTotal: '600.00',
      terms: 'net_60',
    });
    assert.equal(denied.approved, false);
  });

  it('evaluates subscription entitlements and dunning grace periods accurately', () => {
    assert.equal(
      hasSubscriptionEntitlement({ status: 'active', planCode: 'pro-annual' }, 'api:access'),
      true,
    );
    assert.equal(
      hasSubscriptionEntitlement({ status: 'cancelled', planCode: 'pro-annual' }, 'api:access'),
      false,
    );
    const dunning = summarizeDunningState({
      id: 'sub_1',
      status: 'past_due_grace',
      failedAttempts: 1,
    });
    assert.equal(dunning.inGracePeriod, true);
    assert.equal(dunning.nextRetryInDays, 3);
    assert.equal(dunning.actionRequired, true);
  });

  it('encrypts, verifies, detects tampering, and atomically restores SQLite backups (AES-256-GCM)', async () => {
    const workDir = uniqueDir('backup');
    fs.mkdirSync(workDir, { recursive: true });
    const srcDb = path.join(workDir, 'store.db');
    const payload = Buffer.concat([
      Buffer.from('SQLite format 3\0', 'ascii'),
      Buffer.from('exact-ledger-snapshot-v2.7.0-' + 'A'.repeat(2048), 'utf8'),
    ]);
    fs.writeFileSync(srcDb, payload);

    const key = '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef';
    const backupDir = path.join(workDir, 'backups');
    const created = await backupSqlite({
      dbPath: srcDb,
      dest: backupDir,
      encryptionKey: key,
      storeName: 'Vault Store',
    });
    assert.ok(fs.existsSync(created.backupPath));
    assert.ok(fs.existsSync(created.manifestPath));
    assert.equal(created.manifest.algorithm, 'aes-256-gcm');

    const verified = verifyBackup({
      backupPath: created.backupPath,
      manifestPath: created.manifestPath,
      encryptionKey: key,
    });
    assert.equal(verified.verified, true);
    assert.equal(verified.storeName, 'Vault Store');

    // Wrong key must fail authentication
    assert.throws(
      () =>
        verifyBackup({
          backupPath: created.backupPath,
          manifestPath: created.manifestPath,
          encryptionKey: 'ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff',
        }),
      /authentication failed/i,
    );

    // Restoring produces byte-for-byte identical SQLite DB
    const restoredDb = path.join(workDir, 'restored', 'store.db');
    const restored = restoreSqlite({
      backupPath: created.backupPath,
      manifestPath: created.manifestPath,
      targetDbPath: restoredDb,
      encryptionKey: key,
    });
    assert.equal(restored.plaintextSha256, created.manifest.plaintextSha256);
    assert.equal(Buffer.compare(fs.readFileSync(restoredDb), payload), 0);

    // Tampered ciphertext must fail verification
    const tamperedPath = path.join(workDir, 'tampered.ssbk');
    const raw = fs.readFileSync(created.backupPath);
    raw[raw.length - 5] ^= 0xff;
    fs.writeFileSync(tamperedPath, raw);
    assert.throws(
      () => verifyBackup({ backupPath: tamperedPath, encryptionKey: key }),
      /authentication failed/i,
    );
  });

  it('signs S3/R2 SigV4 requests and rejects non-HTTPS object storage endpoints', async () => {
    assert.throws(
      () =>
        signAwsV4Request({
          method: 'PUT',
          url: 'http://insecure-r2.example.com/bucket/a.ssbk',
          accessKeyId: 'AKIAEXAMPLE',
          secretAccessKey: 'secret',
          payloadHash: '0'.repeat(64),
        }),
      /non-HTTPS/i,
    );

    const headers = signAwsV4Request({
      method: 'PUT',
      url: 'https://acct.r2.cloudflarestorage.com/my-bucket/store.ssbk',
      region: 'auto',
      accessKeyId: 'AKIAEXAMPLE',
      secretAccessKey: 'super-secret-key',
      payloadHash: 'a'.repeat(64),
      now: new Date('2026-12-21T00:00:00.000Z'),
    });
    assert.match(
      headers.authorization,
      /^AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE\/20261221\/auto\/s3\/aws4_request, SignedHeaders=/,
    );
    assert.equal(headers['x-amz-content-sha256'], 'a'.repeat(64));

    // Exercise S3/R2 upload path via mock fetch
    const workDir = uniqueDir('s3-backup');
    fs.mkdirSync(workDir, { recursive: true });
    const srcDb = path.join(workDir, 'store.db');
    fs.writeFileSync(srcDb, Buffer.from('SQLite format 3\0demo', 'ascii'));
    const requests = [];
    const res = await backupSqlite({
      dbPath: srcDb,
      dest: 's3://my-bucket/nightly',
      encryptionKey: 'strong-passphrase-for-s3-test',
      s3: {
        endpoint: 'https://acct.r2.cloudflarestorage.com',
        region: 'auto',
        accessKeyId: 'AKIAEXAMPLE',
        secretAccessKey: 'super-secret-key',
      },
      fetchImpl: async (url, init) => {
        requests.push({
          url,
          method: init.method,
          redirect: init.redirect,
          auth: init.headers.authorization,
        });
        return { ok: true, status: 200 };
      },
    });
    assert.equal(requests.length, 2);
    assert.equal(requests[0].redirect, 'error');
    assert.match(
      requests[0].url,
      /^https:\/\/acct\.r2\.cloudflarestorage\.com\/my-bucket\/nightly\/.+\.ssbk$/,
    );
    assert.match(requests[1].url, /\.manifest\.json$/);
    assert.ok(res.target.endsWith('.ssbk'));
  });
});
