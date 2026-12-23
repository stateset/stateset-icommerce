/**
 * Encrypted SQLite backup, verification, and restore engine for StateSet stores.
 *
 * Uses gzip compression + AES-256-GCM authenticated encryption with HKDF-SHA256
 * key derivation and SHA-256 manifest verification. Supports both local directory
 * targets and S3/Cloudflare R2 object storage via AWS Signature Version 4.
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

const MAGIC_HEADER = Buffer.from('SSBK0001', 'ascii'); // 8 bytes
const IV_BYTES = 12;
const TAG_BYTES = 16;
const SALT_BYTES = 16;
const HKDF_INFO = Buffer.from('stateset-sqlite-backup-v1', 'ascii');

function deriveAesKey(rawKey, salt) {
  if (typeof rawKey !== 'string' || rawKey.trim().length < 16) {
    throw new Error(
      'Backup encryption key must be a string of at least 16 characters (set STATESET_BACKUP_ENCRYPTION_KEY).',
    );
  }
  const ikm = /^[0-9a-fA-F]{64}$/.test(rawKey.trim())
    ? Buffer.from(rawKey.trim(), 'hex')
    : Buffer.from(rawKey.trim(), 'utf8');
  return Buffer.from(crypto.hkdfSync('sha256', ikm, salt, HKDF_INFO, 32));
}

function sha256Hex(buffer) {
  return crypto.createHash('sha256').update(buffer).digest('hex');
}

function hmacSha256(key, data) {
  return crypto.createHmac('sha256', key).update(data).digest();
}

/**
 * Compute AWS Signature Version 4 headers for S3 / Cloudflare R2 requests.
 */
export function signAwsV4Request({
  method,
  url,
  region = 'auto',
  service = 's3',
  accessKeyId,
  secretAccessKey,
  payloadHash,
  contentType = 'application/octet-stream',
  now = new Date(),
}) {
  if (!accessKeyId || !secretAccessKey) {
    throw new Error('S3/R2 upload requires S3_ACCESS_KEY_ID and S3_SECRET_ACCESS_KEY.');
  }
  const parsed = new URL(url);
  if (parsed.protocol !== 'https:') {
    throw new Error(`Refusing non-HTTPS object storage endpoint: ${parsed.origin}`);
  }
  const amzDate = now.toISOString().replace(/[:-]|\.\d{3}/g, '');
  const dateStamp = amzDate.slice(0, 8);
  const canonicalUri = parsed.pathname
    .split('/')
    .map((seg) => encodeURIComponent(decodeURIComponent(seg)))
    .join('/');
  const canonicalQuery = [...parsed.searchParams.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(v)}`)
    .join('&');

  const headerPairs = [
    ['content-type', contentType],
    ['host', parsed.host],
    ['x-amz-content-sha256', payloadHash],
    ['x-amz-date', amzDate],
  ];
  const canonicalHeaders = headerPairs.map(([k, v]) => `${k}:${v}\n`).join('');
  const signedHeaders = headerPairs.map(([k]) => k).join(';');
  const canonicalRequest = [
    method.toUpperCase(),
    canonicalUri,
    canonicalQuery,
    canonicalHeaders,
    signedHeaders,
    payloadHash,
  ].join('\n');

  const credentialScope = `${dateStamp}/${region}/${service}/aws4_request`;
  const stringToSign = [
    'AWS4-HMAC-SHA256',
    amzDate,
    credentialScope,
    sha256Hex(Buffer.from(canonicalRequest, 'utf8')),
  ].join('\n');

  const kDate = hmacSha256(`AWS4${secretAccessKey}`, dateStamp);
  const kRegion = hmacSha256(kDate, region);
  const kService = hmacSha256(kRegion, service);
  const kSigning = hmacSha256(kService, 'aws4_request');
  const signature = crypto.createHmac('sha256', kSigning).update(stringToSign).digest('hex');

  return {
    'content-type': contentType,
    'x-amz-content-sha256': payloadHash,
    'x-amz-date': amzDate,
    authorization: `AWS4-HMAC-SHA256 Credential=${accessKeyId}/${credentialScope}, SignedHeaders=${signedHeaders}, Signature=${signature}`,
  };
}

/**
 * Encrypt raw SQLite bytes into the authenticated SSBK0001 envelope.
 */
export function encryptBackupBuffer(plaintextBuffer, encryptionKey, metadata = {}) {
  const compressed = zlib.gzipSync(plaintextBuffer, { level: 9 });
  const salt = crypto.randomBytes(SALT_BYTES);
  const iv = crypto.randomBytes(IV_BYTES);
  const key = deriveAesKey(encryptionKey, salt);
  const plaintextSha256 = sha256Hex(plaintextBuffer);
  const aad = Buffer.from(
    JSON.stringify({
      v: 1,
      store: String(metadata.storeName || 'stateset-store'),
      sha256: plaintextSha256,
    }),
    'utf8',
  );
  const aadLen = Buffer.alloc(4);
  aadLen.writeUInt32BE(aad.length, 0);

  const cipher = crypto.createCipheriv('aes-256-gcm', key, iv);
  cipher.setAAD(aad);
  const ciphertext = Buffer.concat([cipher.update(compressed), cipher.final()]);
  const authTag = cipher.getAuthTag();

  const envelope = Buffer.concat([MAGIC_HEADER, salt, iv, aadLen, aad, ciphertext, authTag]);
  return {
    envelope,
    manifest: {
      schemaVersion: 1,
      algorithm: 'aes-256-gcm',
      kdf: 'hkdf-sha256',
      compression: 'gzip',
      storeName: String(metadata.storeName || 'stateset-store'),
      createdAt: new Date().toISOString(),
      plaintextBytes: plaintextBuffer.length,
      plaintextSha256,
      envelopeBytes: envelope.length,
      envelopeSha256: sha256Hex(envelope),
    },
  };
}

/**
 * Decrypt and verify an SSBK0001 encrypted backup envelope.
 */
export function decryptBackupBuffer(envelopeBuffer, encryptionKey) {
  const minSize = MAGIC_HEADER.length + SALT_BYTES + IV_BYTES + 4 + TAG_BYTES;
  if (!Buffer.isBuffer(envelopeBuffer) || envelopeBuffer.length < minSize) {
    throw new Error('Encrypted backup is truncated or malformed.');
  }
  const magic = envelopeBuffer.subarray(0, MAGIC_HEADER.length);
  if (!crypto.timingSafeEqual(magic, MAGIC_HEADER)) {
    throw new Error('Invalid backup magic header.');
  }
  let offset = MAGIC_HEADER.length;
  const salt = envelopeBuffer.subarray(offset, offset + SALT_BYTES);
  offset += SALT_BYTES;
  const iv = envelopeBuffer.subarray(offset, offset + IV_BYTES);
  offset += IV_BYTES;
  const aadLen = envelopeBuffer.readUInt32BE(offset);
  offset += 4;
  if (aadLen > 65_536 || offset + aadLen + TAG_BYTES > envelopeBuffer.length) {
    throw new Error('Corrupted backup AAD header length.');
  }
  const aad = envelopeBuffer.subarray(offset, offset + aadLen);
  offset += aadLen;
  const ciphertext = envelopeBuffer.subarray(offset, envelopeBuffer.length - TAG_BYTES);
  const authTag = envelopeBuffer.subarray(envelopeBuffer.length - TAG_BYTES);

  const key = deriveAesKey(encryptionKey, salt);
  const decipher = crypto.createDecipheriv('aes-256-gcm', key, iv);
  decipher.setAAD(aad);
  decipher.setAuthTag(authTag);

  let compressed;
  try {
    compressed = Buffer.concat([decipher.update(ciphertext), decipher.final()]);
  } catch {
    throw new Error('Backup authentication failed: invalid key or tampered ciphertext.');
  }

  const plaintext = zlib.gunzipSync(compressed);
  const parsedAad = JSON.parse(aad.toString('utf8'));
  const actualSha = sha256Hex(plaintext);
  if (parsedAad.sha256 !== actualSha) {
    throw new Error('Decrypted SQLite checksum mismatch.');
  }
  return { plaintext, aad: parsedAad, plaintextSha256: actualSha };
}

/**
 * Create an encrypted backup of a SQLite database file to a local directory
 * or an S3/R2 bucket URI (`s3://bucket/prefix`).
 */
export async function backupSqlite({
  dbPath,
  dest,
  encryptionKey,
  storeName = 'stateset-store',
  s3 = {},
  fetchImpl = globalThis.fetch,
}) {
  if (!dbPath || !fs.existsSync(dbPath)) {
    throw new Error(`SQLite database not found: ${dbPath}`);
  }
  const rawDb = fs.readFileSync(dbPath);
  const { envelope, manifest } = encryptBackupBuffer(rawDb, encryptionKey, { storeName });
  const stamp = manifest.createdAt.replace(/[:.]/g, '-');
  const baseName = `${path.basename(dbPath, path.extname(dbPath))}-${stamp}`;

  if (typeof dest === 'string' && dest.startsWith('s3://')) {
    const withoutScheme = dest.slice('s3://'.length);
    const slashIdx = withoutScheme.indexOf('/');
    const bucket = slashIdx === -1 ? withoutScheme : withoutScheme.slice(0, slashIdx);
    const prefix = slashIdx === -1 ? '' : withoutScheme.slice(slashIdx + 1).replace(/^\/|\/$/g, '');
    const endpoint = (
      s3.endpoint ||
      process.env.S3_ENDPOINT ||
      `https://${bucket}.s3.amazonaws.com`
    ).replace(/\/$/, '');
    const keyPrefix = prefix ? `${prefix}/${baseName}` : baseName;
    const objectUrl = endpoint.includes(bucket)
      ? `${endpoint}/${keyPrefix}.ssbk`
      : `${endpoint}/${bucket}/${keyPrefix}.ssbk`;
    const manifestUrl = endpoint.includes(bucket)
      ? `${endpoint}/${keyPrefix}.manifest.json`
      : `${endpoint}/${bucket}/${keyPrefix}.manifest.json`;

    const headers = signAwsV4Request({
      method: 'PUT',
      url: objectUrl,
      region: s3.region || process.env.S3_REGION || 'auto',
      accessKeyId: s3.accessKeyId || process.env.S3_ACCESS_KEY_ID,
      secretAccessKey: s3.secretAccessKey || process.env.S3_SECRET_ACCESS_KEY,
      payloadHash: manifest.envelopeSha256,
    });
    const uploadRes = await fetchImpl(objectUrl, {
      method: 'PUT',
      headers,
      body: envelope,
      redirect: 'error',
      signal: AbortSignal.timeout(30_000),
    });
    if (!uploadRes.ok) {
      throw new Error(`S3/R2 backup upload failed with HTTP ${uploadRes.status}`);
    }

    const manifestBuf = Buffer.from(JSON.stringify(manifest, null, 2) + '\n', 'utf8');
    const manifestHeaders = signAwsV4Request({
      method: 'PUT',
      url: manifestUrl,
      region: s3.region || process.env.S3_REGION || 'auto',
      accessKeyId: s3.accessKeyId || process.env.S3_ACCESS_KEY_ID,
      secretAccessKey: s3.secretAccessKey || process.env.S3_SECRET_ACCESS_KEY,
      payloadHash: sha256Hex(manifestBuf),
      contentType: 'application/json',
    });
    const manifestRes = await fetchImpl(manifestUrl, {
      method: 'PUT',
      headers: manifestHeaders,
      body: manifestBuf,
      redirect: 'error',
      signal: AbortSignal.timeout(30_000),
    });
    if (!manifestRes.ok) {
      throw new Error(`S3/R2 manifest upload failed with HTTP ${manifestRes.status}`);
    }
    return { target: objectUrl, manifestTarget: manifestUrl, manifest };
  }

  const outDir = path.resolve(dest || './backups');
  fs.mkdirSync(outDir, { recursive: true });
  const backupPath = path.join(outDir, `${baseName}.ssbk`);
  const manifestPath = path.join(outDir, `${baseName}.manifest.json`);
  fs.writeFileSync(backupPath, envelope, { mode: 0o600 });
  fs.writeFileSync(manifestPath, JSON.stringify(manifest, null, 2) + '\n', { mode: 0o600 });
  return { backupPath, manifestPath, manifest };
}

/**
 * Verify an encrypted local backup against its key and optional manifest sidecar.
 */
export function verifyBackup({ backupPath, manifestPath = null, encryptionKey }) {
  const envelope = fs.readFileSync(backupPath);
  const actualEnvelopeSha = sha256Hex(envelope);
  if (manifestPath && fs.existsSync(manifestPath)) {
    const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
    if (manifest.envelopeSha256 !== actualEnvelopeSha) {
      throw new Error('Backup manifest envelopeSha256 mismatch.');
    }
  }
  const { plaintext, aad, plaintextSha256 } = decryptBackupBuffer(envelope, encryptionKey);
  return {
    verified: true,
    storeName: aad.store,
    plaintextBytes: plaintext.length,
    plaintextSha256,
    envelopeSha256: actualEnvelopeSha,
  };
}

/**
 * Atomically restore an encrypted backup to a target SQLite file path.
 */
export function restoreSqlite({ backupPath, manifestPath = null, targetDbPath, encryptionKey }) {
  const envelope = fs.readFileSync(backupPath);
  if (manifestPath && fs.existsSync(manifestPath)) {
    const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
    if (manifest.envelopeSha256 !== sha256Hex(envelope)) {
      throw new Error('Backup manifest envelopeSha256 mismatch before restore.');
    }
  }
  const { plaintext, plaintextSha256, aad } = decryptBackupBuffer(envelope, encryptionKey);
  const resolvedTarget = path.resolve(targetDbPath);
  fs.mkdirSync(path.dirname(resolvedTarget), { recursive: true });
  const tempTarget = `${resolvedTarget}.restore-${crypto.randomBytes(6).toString('hex')}.tmp`;
  fs.writeFileSync(tempTarget, plaintext, { mode: 0o600 });
  fs.renameSync(tempTarget, resolvedTarget);
  return {
    restoredPath: resolvedTarget,
    storeName: aad.store,
    plaintextBytes: plaintext.length,
    plaintextSha256,
  };
}
