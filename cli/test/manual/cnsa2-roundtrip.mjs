// Live round trip against a sequencer running with
// VES_SEQUENCER_SECURITY_PROFILE=cnsa-2.0 and AUTH_MODE=disabled:
//   SEQUENCER_URL=http://127.0.0.1:58080 node test/manual/cnsa2-roundtrip.mjs
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

import { SequencerClient } from '../../src/sync/client.js';
import { SyncConfig } from '../../src/sync/config.js';
import {
  bufferToHex,
  computeEventSigningHash,
  computePayloadAad,
  computePayloadPlainHash,
  decryptPayloadAgile,
  hexToBuffer,
} from '../../src/sync/crypto.js';
import { AgentKeyManager } from '../../src/sync/keys.js';
import { Outbox } from '../../src/sync/outbox.js';
import {
  KEY_TYPE_ENCRYPTION,
  KEY_TYPE_SIGNING,
  SECURITY_PROFILE_CNSA2,
} from '../../src/sync/pqc.js';

const url = process.env.SEQUENCER_URL ?? 'http://127.0.0.1:58080';
const tenantId = crypto.randomUUID();
const storeId = crypto.randomUUID();
const agentId = crypto.randomUUID();

const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'cnsa2-roundtrip-'));
try {
  const keys = new AgentKeyManager(dir, { securityProfile: SECURITY_PROFILE_CNSA2 });
  const signingKey = await keys.generateSigningKey(agentId);
  const encryptionKey = await keys.generateEncryptionKey(agentId);

  const client = new SequencerClient(
    new SyncConfig({
      sequencer: { url },
      identity: { tenantId, storeId, agentId },
      sync: { securityProfile: SECURITY_PROFILE_CNSA2 },
    }),
  );

  const signingExport = await keys.exportSigningPublicKey(agentId);
  await client.registerAgentKey({ agentId, keyType: KEY_TYPE_SIGNING, ...signingExport });
  console.log('registered ML-DSA-87 signing key');

  // The sequencer keeps signing keys only. An encryption key must be refused
  // by name, not stored as a signing key.
  const encryptionExport = await keys.exportEncryptionPublicKey(agentId);
  await assert.rejects(
    client.registerAgentKey({ agentId, keyType: KEY_TYPE_ENCRYPTION, ...encryptionExport }),
    (error) => {
      console.log('encryption key registration refused:', error.message.slice(0, 200));
      return true;
    },
  );

  const outbox = Object.create(Outbox.prototype);
  outbox.securityProfile = SECURITY_PROFILE_CNSA2;
  outbox._encryptionProfileCounts = {};
  outbox._signatureProfileCounts = {};

  const payload = { order_id: 'ORD-CNSA-1', amount: '149.95' };
  const base = {
    vesVersion: 1,
    tenantId,
    storeId,
    eventId: crypto.randomUUID(),
    sourceAgentId: agentId,
    agentKeyId: signingKey.keyId,
    entityType: 'order',
    entityId: 'ORD-CNSA-1',
    eventType: 'order.created',
    createdAt: new Date().toISOString(),
  };
  const enc = outbox._encryptPayloadForProfile(
    payload,
    { ...base, payloadPlainHash: computePayloadPlainHash(payload) },
    signingKey,
    {
      encrypt: true,
      recipientKeyId: encryptionKey.keyId,
      recipientPublicKeyBundle: encryptionKey.publicKeyBundle,
    },
  );
  const signingHash = computeEventSigningHash({
    ...base,
    payloadKind: enc.payloadKind,
    payloadPlainHash: enc.payloadPlainHash,
    payloadCipherHash: enc.payloadCipherHash,
  });
  const signed = outbox._signEventForProfile(signingHash, signingKey);
  const envelope = {
    ...base,
    sourceAgent: agentId,
    payload: {},
    payloadKind: enc.payloadKind,
    payloadEncrypted: enc.payloadEncrypted,
    payloadPlainHash: bufferToHex(enc.payloadPlainHash),
    payloadCipherHash: bufferToHex(enc.payloadCipherHash),
    agentSignature: bufferToHex(signed.agentSignature),
    agentSignatureScheme: signed.agentSignatureScheme,
    agentSignatureBundle: signed.agentSignatureBundle,
  };

  const pushed = await client.push({ agentId, events: [envelope] });
  console.log('push:', JSON.stringify(pushed).slice(0, 400));
  assert.equal(pushed.eventsAccepted, 1, 'sequencer must accept the event');

  const pulled = await client.pull(0);
  const received = pulled.events.find((e) => e.envelope.eventId === base.eventId);
  assert.ok(received, 'event must come back on pull');
  const got = received.envelope;
  assert.equal(got.payloadEncrypted.hpke.kdf, 'HKDF-SHA384');
  assert.equal(got.payloadEncrypted.hpke.kem, 'mlkem1024');
  assert.equal(
    client.verifyEventSignature(got, signingKey.publicKeyBundle),
    true,
    'pulled event must verify (integrity + ML-DSA-87 signature)',
  );

  const plainHash = hexToBuffer(got.payloadPlainHash);
  const aad = computePayloadAad({ ...base, payloadPlainHash: plainHash });
  const decrypted = decryptPayloadAgile(
    got.payloadEncrypted,
    aad,
    encryptionKey.keyId,
    { algorithm: 'mlkem1024', pqSeed: encryptionKey.privateKeyBundle.pqSeed },
    plainHash,
    { cnsa2: true },
  );
  assert.deepEqual(decrypted, payload);
  console.log('pulled, verified and decrypted:', JSON.stringify(decrypted));

  // The same envelope relabelled as HKDF-SHA256 is refused twice over: by this
  // client's own profile check, and by the sequencer when a client that does
  // not apply the check (pqc-strict accepts ML-KEM-1024) sends it anyway.
  const tampered = structuredClone(envelope);
  tampered.eventId = crypto.randomUUID();
  tampered.payloadEncrypted.hpke.kdf = 'HKDF-SHA256';
  tampered.payloadEncrypted.keyWrapParams.kdf = 'HKDF-SHA256';
  await assert.rejects(client.push({ agentId, events: [tampered] }), /HKDF-SHA384/);

  const lenient = new SequencerClient(
    new SyncConfig({
      sequencer: { url },
      identity: { tenantId, storeId, agentId },
      sync: { securityProfile: 'pqc-strict' },
    }),
  );
  let refused;
  try {
    const result = await lenient.push({ agentId, events: [tampered] });
    refused = result.eventsAccepted === 0 ? JSON.stringify(result.rejections) : null;
  } catch (error) {
    refused = error.message;
  }
  assert.ok(refused, 'sequencer must refuse the relabelled envelope');
  console.log('sequencer refused the relabelled envelope:', refused.slice(0, 300));

  // So is an event signed with the Ed25519 + ML-DSA-87 hybrid.
  const hybridKeys = new AgentKeyManager(path.join(dir, 'hybrid'), {
    securityProfile: 'hybrid',
    pqcSecurityLevel: 5,
  });
  const hybridKey = await hybridKeys.generateSigningKey(agentId);
  const hybridExport = await hybridKeys.exportSigningPublicKey(agentId);
  const hybridClient = new SequencerClient(
    new SyncConfig({
      sequencer: { url },
      identity: { tenantId, storeId, agentId },
      sync: { securityProfile: 'hybrid' },
    }),
  );
  let hybridRefused;
  try {
    await hybridClient.registerAgentKey({
      agentId,
      keyType: KEY_TYPE_SIGNING,
      ...hybridExport,
      keyId: hybridKey.keyId + 100,
    });
  } catch (error) {
    hybridRefused = error.message;
  }
  assert.ok(hybridRefused, 'sequencer must refuse a hybrid signing key under cnsa-2.0');
  console.log('sequencer refused the hybrid signing key:', hybridRefused.slice(0, 200));
  console.log('OK');
} finally {
  await fs.rm(dir, { recursive: true, force: true });
}
