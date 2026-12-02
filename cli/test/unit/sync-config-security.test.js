import { afterEach, describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'fs';
import os from 'os';
import path from 'path';

import {
  SyncConfig,
  createSyncConfig,
  loadSyncConfig,
  normalizeSequencerPublicKey,
  normalizeSequencerPublicKeyBundle,
  updateSyncConfig,
  validateSyncConfig,
} from '../../src/sync/config.js';

const tempDirs = [];

function makeTempDir() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-sync-config-'));
  tempDirs.push(dir);
  return dir;
}

afterEach(() => {
  while (tempDirs.length > 0) {
    fs.rmSync(tempDirs.pop(), { recursive: true, force: true });
  }
});

describe('createSyncConfig security defaults', () => {
  it('defaults new configs to hybrid on secure sequencer URLs', () => {
    const config = createSyncConfig(
      {
        sequencerUrl: 'https://sequencer.example.com',
        tenantId: '550e8400-e29b-41d4-a716-446655440001',
        storeId: '550e8400-e29b-41d4-a716-446655440002',
      },
      makeTempDir(),
    );

    assert.equal(config.sync.securityProfile, 'hybrid');
    assert.equal(config.sequencer.tls, true);
    assert.equal(config.sequencer.insecure, false);
  });

  it('rejects insecure legacy transport unless explicitly allowed', () => {
    assert.throws(
      () =>
        createSyncConfig(
          {
            sequencerUrl: 'http://localhost:50051',
            tenantId: '550e8400-e29b-41d4-a716-446655440001',
            storeId: '550e8400-e29b-41d4-a716-446655440002',
            securityProfile: 'legacy',
          },
          makeTempDir(),
        ),
      /explicitly allowed/,
    );
  });

  it('allows insecure legacy transport when explicitly requested', () => {
    const config = createSyncConfig(
      {
        sequencerUrl: 'http://localhost:50051',
        tenantId: '550e8400-e29b-41d4-a716-446655440001',
        storeId: '550e8400-e29b-41d4-a716-446655440002',
        securityProfile: 'legacy',
        allowInsecureTransport: true,
      },
      makeTempDir(),
    );

    assert.equal(config.sync.securityProfile, 'legacy');
    assert.equal(config.sequencer.tls, false);
    assert.equal(config.sequencer.insecure, true);
  });
});

/**
 * `sequencerPublicKey` had no supported way to be set: `init` did not accept
 * it, `updateSyncConfig` had no callers, and its encoding was undocumented. On
 * a stock deployment that made the receive path store nothing.
 */
describe('sequencerPublicKey configuration', () => {
  const IDENTITY = {
    sequencerUrl: 'https://sequencer.example.com',
    tenantId: '550e8400-e29b-41d4-a716-446655440001',
    storeId: '550e8400-e29b-41d4-a716-446655440002',
  };
  const RAW_HEX = 'a'.repeat(64);

  it('normalizes hex with or without the 0x prefix, and Buffers', () => {
    assert.equal(normalizeSequencerPublicKey(RAW_HEX), `0x${RAW_HEX}`);
    assert.equal(normalizeSequencerPublicKey(`0x${RAW_HEX.toUpperCase()}`), `0x${RAW_HEX}`);
    assert.equal(normalizeSequencerPublicKey(Buffer.from(RAW_HEX, 'hex')), `0x${RAW_HEX}`);
    assert.equal(normalizeSequencerPublicKey(null), null);
    assert.equal(normalizeSequencerPublicKey(undefined), null);
  });

  it('refuses a key that is not 32 raw bytes', () => {
    assert.throws(() => normalizeSequencerPublicKey('deadbeef'), /64 hex characters/);
    assert.throws(() => normalizeSequencerPublicKey({ ed25519PublicKey: RAW_HEX }), /hex string/);
  });

  it('is written by createSyncConfig and read back by loadSyncConfig', () => {
    const dir = makeTempDir();
    const created = createSyncConfig({ ...IDENTITY, sequencerPublicKey: RAW_HEX }, dir);

    assert.equal(created.sequencerPublicKey, `0x${RAW_HEX}`);
    assert.equal(loadSyncConfig(dir).sequencerPublicKey, `0x${RAW_HEX}`);
  });

  it('can be set afterwards through updateSyncConfig, the way `config set` does', () => {
    const dir = makeTempDir();
    const created = createSyncConfig(IDENTITY, dir);
    assert.equal(created.sequencerPublicKey, null, 'unset is still the default');

    const updated = updateSyncConfig({ sequencerPublicKey: `0x${RAW_HEX}` }, dir);
    assert.equal(updated.sequencerPublicKey, `0x${RAW_HEX}`);
    assert.equal(loadSyncConfig(dir).sequencerPublicKey, `0x${RAW_HEX}`);
  });

  it('defaults peerKeyTtlSeconds to the 300s the spec specifies', () => {
    const config = createSyncConfig(IDENTITY, makeTempDir());
    assert.equal(config.peerKeyTtlSeconds, 300);
    assert.equal(config.peerKeyMaxStaleSeconds, 86400);
  });

  it('accepts per-agent overrides of both peer-key windows', () => {
    const config = createSyncConfig(
      { ...IDENTITY, peerKeyTtlSeconds: 60, peerKeyMaxStaleSeconds: 120 },
      makeTempDir(),
    );
    assert.equal(config.peerKeyTtlSeconds, 60);
    assert.equal(config.peerKeyMaxStaleSeconds, 120);
  });

  it('reports a malformed key through validateSyncConfig', () => {
    const dir = makeTempDir();
    const config = createSyncConfig(IDENTITY, dir);
    assert.equal(validateSyncConfig(config).valid, true, 'unset is valid: push-only agents exist');

    const broken = { ...config, sequencerPublicKey: 'not-a-key' };
    const result = validateSyncConfig(broken);
    assert.equal(result.valid, false);
    assert.ok(result.errors.some((error) => /64 hex characters/.test(error)));
  });

  it('normalizes and persists sequencerPublicKeyBundle for hybrid/PQ sequencer verification', () => {
    const dir = makeTempDir();
    const mlDsa65Hex = 'b'.repeat(1952 * 2);
    const mlDsa87Hex = 'c'.repeat(2592 * 2);
    const slhDsaHex = 'd'.repeat(32 * 2);

    const normalized = normalizeSequencerPublicKeyBundle({
      ed25519_public_key: RAW_HEX,
      ml_dsa_65_public_key: mlDsa65Hex,
      ml_dsa_87_public_key: mlDsa87Hex,
      pq_signing_public_key: slhDsaHex,
      key_algorithm: 5,
    });
    assert.deepEqual(normalized, {
      ed25519PublicKey: `0x${RAW_HEX}`,
      mlDsa65PublicKey: `0x${mlDsa65Hex}`,
      mlDsa87PublicKey: `0x${mlDsa87Hex}`,
      pqSigningPublicKey: `0x${slhDsaHex}`,
      keyAlgorithm: 5,
    });

    const created = createSyncConfig(
      {
        ...IDENTITY,
        sequencerPublicKeyBundle: { ed25519PublicKey: RAW_HEX, mlDsa65PublicKey: mlDsa65Hex },
      },
      dir,
    );
    assert.equal(created.sequencerPublicKeyBundle.mlDsa65PublicKey, `0x${mlDsa65Hex}`);
    const loaded = loadSyncConfig(dir);
    assert.equal(loaded.sequencerPublicKeyBundle.mlDsa65PublicKey, `0x${mlDsa65Hex}`);
    assert.equal(new SyncConfig(loaded).sequencerPublicKeyBundle.ed25519PublicKey, `0x${RAW_HEX}`);
    assert.equal(validateSyncConfig(loaded).valid, true);

    assert.throws(() => normalizeSequencerPublicKeyBundle({}), /at least one public key/);
    assert.throws(
      () => normalizeSequencerPublicKeyBundle({ mlDsa65PublicKey: 'deadbeef' }),
      /1952 raw bytes/,
    );
    assert.throws(
      () => normalizeSequencerPublicKeyBundle({ mlDsa87PublicKey: 'deadbeef' }),
      /2592 raw bytes/,
    );
    const badBundleConfig = { ...loaded, sequencerPublicKeyBundle: { mlDsa65PublicKey: 'bad' } };
    assert.equal(validateSyncConfig(badBundleConfig).valid, false);
  });
});

describe('securityProfile transition policy', () => {
  const IDENTITY = {
    sequencerUrl: 'https://sequencer.example.com',
    tenantId: '550e8400-e29b-41d4-a716-446655440001',
    storeId: '550e8400-e29b-41d4-a716-446655440002',
  };

  it('allows switching from pqc-strict back to hybrid without forcing (retains PQC + adds classical hedge)', () => {
    const dir = makeTempDir();
    createSyncConfig({ ...IDENTITY, securityProfile: 'pqc-strict' }, dir);
    const updated = updateSyncConfig({ sync: { securityProfile: 'hybrid' } }, dir);
    assert.equal(updated.sync.securityProfile, 'hybrid');
  });

  it('still blocks downgrading from hybrid or pqc-strict to legacy unless forced', () => {
    const dirHybrid = makeTempDir();
    createSyncConfig({ ...IDENTITY, securityProfile: 'hybrid' }, dirHybrid);
    assert.throws(
      () => updateSyncConfig({ sync: { securityProfile: 'legacy' } }, dirHybrid),
      /removes post-quantum protection/,
    );

    const dirStrict = makeTempDir();
    createSyncConfig({ ...IDENTITY, securityProfile: 'pqc-strict' }, dirStrict);
    assert.throws(
      () => updateSyncConfig({ sync: { securityProfile: 'legacy' } }, dirStrict),
      /removes post-quantum protection/,
    );

    const forced = updateSyncConfig(
      { sync: { securityProfile: 'legacy' }, _forceProfileDowngrade: true },
      dirStrict,
    );
    assert.equal(forced.sync.securityProfile, 'legacy');
  });

  it('allows upgrading hybrid -> cnsa-2.0 and blocks downgrading cnsa-2.0 -> hybrid/pqc-strict/legacy', () => {
    const dir = makeTempDir();
    createSyncConfig({ ...IDENTITY, securityProfile: 'hybrid' }, dir);
    const upgraded = updateSyncConfig({ sync: { securityProfile: 'cnsa-2.0' } }, dir);
    assert.equal(upgraded.sync.securityProfile, 'cnsa-2.0');

    assert.throws(
      () => updateSyncConfig({ sync: { securityProfile: 'hybrid' } }, dir),
      /not allowed/,
    );
    assert.throws(
      () => updateSyncConfig({ sync: { securityProfile: 'pqc-strict' } }, dir),
      /not allowed/,
    );
    assert.throws(
      () => updateSyncConfig({ sync: { securityProfile: 'legacy' } }, dir),
      /not allowed/,
    );
  });
});
