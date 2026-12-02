#!/usr/bin/env node
/**
 * stateset-verify — Standalone zero-dependency offline verifier for
 * StateSet iCommerce Trust Kernel audit bundles and signed checkpoints.
 *
 * Uses ONLY Node.js built-ins (`node:crypto`, `node:fs`, `node:url`) — zero
 * Rust/native bindings and zero third-party npm packages — so third-party
 * auditors, compliance pipelines, and air-gapped environments can verify
 * exported `KernelAudit` bundles independently.
 *
 * Exit codes:
 *   0  Valid bundle (and valid checkpoint pin / Ed25519 signature if provided)
 *   1  Invalid / tampered bundle, mismatched checkpoint pin, or bad signature
 *   2  Usage, IO, or JSON parse error
 */

import { createHash, createPublicKey, verify } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

export function canonicalJson(value) {
  if (Array.isArray(value)) return `[${value.map(canonicalJson).join(',')}]`;
  if (value !== null && typeof value === 'object') {
    return `{${Object.keys(value)
      .sort()
      .map((key) => `${JSON.stringify(key)}:${canonicalJson(value[key])}`)
      .join(',')}}`;
  }
  const encoded = JSON.stringify(value);
  if (encoded === undefined) throw new Error('value has no canonical JSON form');
  return encoded;
}

function sha256Hex(value) {
  return createHash('sha256').update(canonicalJson(value)).digest('hex');
}

function receiptAuditHash(previousHash, requestHash, receipt) {
  return sha256Hex({
    algorithm: 'sha256-jcs-v1',
    previous_audit_hash: previousHash,
    request_hash: requestHash,
    receipt,
  });
}

export function checkpointHashIsValid(checkpoint) {
  if (!checkpoint || typeof checkpoint !== 'object') return false;
  return (
    checkpoint.checkpoint_hash ===
    sha256Hex({
      contract_version: checkpoint.contract_version,
      algorithm: checkpoint.algorithm,
      entries: checkpoint.entries,
      head_hash: checkpoint.head_hash,
      generated_at: checkpoint.generated_at,
    })
  );
}

export function verifyAuditBundle(bundle) {
  if (!bundle || typeof bundle !== 'object') {
    throw new Error('audit bundle must be a JSON object');
  }
  if (bundle.contract_version !== '1.0' || bundle.algorithm !== 'sha256-jcs-v1') {
    throw new Error(
      `unsupported audit bundle contract ${bundle.contract_version} / algorithm ${bundle.algorithm}`,
    );
  }
  if (!Array.isArray(bundle.entries)) {
    throw new Error('audit bundle is missing entries array');
  }

  let previous = null;
  let lastSequence = null;
  let entries = 0;

  for (const entry of bundle.entries) {
    entries += 1;
    const computed = receiptAuditHash(previous, entry.request_hash, entry.receipt);
    if (
      (lastSequence !== null && entry.sequence <= lastSequence) ||
      entry.previous_audit_hash !== previous ||
      entry.audit_hash !== computed
    ) {
      return {
        valid: false,
        entries,
        head_hash: previous,
        first_invalid_sequence: entry.sequence,
        reason: 'hash_chain_mismatch',
      };
    }
    lastSequence = entry.sequence;
    previous = entry.audit_hash;
  }

  const checkpoint = bundle.checkpoint;
  if (
    !checkpoint ||
    checkpoint.contract_version !== bundle.contract_version ||
    checkpoint.algorithm !== bundle.algorithm ||
    !checkpointHashIsValid(checkpoint) ||
    checkpoint.entries !== entries ||
    checkpoint.head_hash !== previous
  ) {
    return {
      valid: false,
      entries,
      head_hash: previous,
      first_invalid_sequence: lastSequence ?? 0,
      reason: 'checkpoint_mismatch',
    };
  }

  return {
    valid: true,
    entries,
    head_hash: previous,
    checkpoint_hash: checkpoint.checkpoint_hash,
    first_invalid_sequence: null,
    reason: null,
  };
}

/**
 * Cross-check an externally retained checkpoint against a verified bundle.
 * Allows catching history-rewrite / truncation attacks where an attacker
 * regenerates both the chain and bundle checkpoint from scratch.
 */
export function verifyCheckpointPin(bundle, pinnedCheckpoint) {
  if (!checkpointHashIsValid(pinnedCheckpoint)) {
    return { valid: false, reason: 'pinned_checkpoint_corrupt' };
  }
  const targetEntries = pinnedCheckpoint.entries;
  if (targetEntries > bundle.entries.length) {
    return {
      valid: false,
      reason: `bundle_truncated: expected at least ${targetEntries} entries, found ${bundle.entries.length}`,
    };
  }
  const actualHeadAtPin = targetEntries === 0 ? null : bundle.entries[targetEntries - 1].audit_hash;
  if (actualHeadAtPin !== pinnedCheckpoint.head_hash) {
    return {
      valid: false,
      reason: `history_fork_at_entry_${targetEntries}: expected head ${pinnedCheckpoint.head_hash}, got ${actualHeadAtPin}`,
    };
  }
  return { valid: true, reason: null };
}

export function checkpointSigningHash(checkpoint) {
  return createHash('sha256').update(canonicalJson(checkpoint)).digest();
}

export function verifySignedCheckpoint(signed, registryDoc, requiredSigner, verifyAt) {
  const registry = registryDoc?.keys ?? registryDoc;
  if (!signed || !registry || typeof registry !== 'object') return false;
  const now = Date.parse(verifyAt ?? new Date().toISOString());
  const generated = Date.parse(signed.checkpoint?.generated_at);
  if (
    Number.isNaN(now) ||
    Number.isNaN(generated) ||
    signed.algorithm !== 'ed25519' ||
    !requiredSigner?.trim() ||
    signed.signer_id !== requiredSigner ||
    generated > now
  ) {
    return false;
  }
  const key = registry[signed.key_id];
  if (!key) return false;
  if (
    key.revoked ||
    key.signer_id !== signed.signer_id ||
    generated < Date.parse(key.valid_from) ||
    generated > Date.parse(key.valid_until) ||
    now > Date.parse(key.valid_until) ||
    !checkpointHashIsValid(signed.checkpoint) ||
    !/^[0-9a-f]{128}$/.test(signed.signature ?? '') ||
    !/^[0-9a-f]{64}$/.test(key.public_key_hex ?? '')
  ) {
    return false;
  }
  const der = Buffer.concat([
    Buffer.from('302a300506032b6570032100', 'hex'),
    Buffer.from(key.public_key_hex, 'hex'),
  ]);
  try {
    return verify(
      null,
      checkpointSigningHash(signed.checkpoint),
      createPublicKey({ key: der, format: 'der', type: 'spki' }),
      Buffer.from(signed.signature, 'hex'),
    );
  } catch {
    return false;
  }
}

function usage() {
  return [
    'Usage: stateset-verify <bundle.json | -> [options]',
    '',
    'Zero-dependency offline verifier for StateSet iCommerce Trust Kernel audit bundles.',
    '',
    'Options:',
    '  --json                         Emit machine-readable JSON verdict',
    '  --checkpoint <file.json>       Cross-check against an externally pinned checkpoint',
    '  --signed-checkpoint <file>     Verify an Ed25519-signed checkpoint envelope',
    '  --registry <keys.json>         Checkpoint signer key registry (with --signed-checkpoint)',
    '  --signer <signer-id>           Required signer identity (with --signed-checkpoint)',
    '  --at <iso-timestamp>           Verification timestamp (default: now)',
    '  -h, --help                     Show this help text',
    '',
    'Exit codes: 0 = valid, 1 = tampered/invalid, 2 = usage/IO/parse error',
  ].join('\n');
}

function readJsonFileOrStdin(target) {
  const raw = target === '-' ? readFileSync(0, 'utf8') : readFileSync(target, 'utf8');
  return JSON.parse(raw);
}

export function runVerifyCli(argv) {
  let bundlePath = null;
  let jsonOut = false;
  let checkpointPath = null;
  let signedCheckpointPath = null;
  let registryPath = null;
  let requiredSigner = null;
  let verifyAt = null;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '-h' || arg === '--help') {
      return { exitCode: 0, stdout: `${usage()}\n`, stderr: '' };
    }
    if (arg === '--json') {
      jsonOut = true;
    } else if (arg === '--checkpoint') {
      checkpointPath = argv[++i];
    } else if (arg === '--signed-checkpoint') {
      signedCheckpointPath = argv[++i];
    } else if (arg === '--registry') {
      registryPath = argv[++i];
    } else if (arg === '--signer') {
      requiredSigner = argv[++i];
    } else if (arg === '--at') {
      verifyAt = argv[++i];
    } else if (!arg.startsWith('-') || arg === '-') {
      bundlePath = arg;
    } else {
      return { exitCode: 2, stdout: '', stderr: `Unknown option: ${arg}\n${usage()}\n` };
    }
  }

  if (!bundlePath && !signedCheckpointPath) {
    return { exitCode: 2, stdout: '', stderr: `Missing bundle file path.\n${usage()}\n` };
  }

  const report = {
    valid: true,
    bundle: null,
    checkpointPin: null,
    signedCheckpoint: null,
  };

  try {
    let bundle = null;
    if (bundlePath) {
      bundle = readJsonFileOrStdin(bundlePath);
      const bundleResult = verifyAuditBundle(bundle);
      report.bundle = bundleResult;
      if (!bundleResult.valid) report.valid = false;
    }

    if (checkpointPath) {
      if (!bundle) {
        return {
          exitCode: 2,
          stdout: '',
          stderr: '--checkpoint requires a bundle path to cross-check against.\n',
        };
      }
      const pinned = readJsonFileOrStdin(checkpointPath);
      const pinResult = verifyCheckpointPin(bundle, pinned);
      report.checkpointPin = pinResult;
      if (!pinResult.valid) report.valid = false;
    }

    if (signedCheckpointPath) {
      if (!registryPath || !requiredSigner) {
        return {
          exitCode: 2,
          stdout: '',
          stderr: '--signed-checkpoint requires both --registry <keys.json> and --signer <id>.\n',
        };
      }
      const signed = readJsonFileOrStdin(signedCheckpointPath);
      const registry = readJsonFileOrStdin(registryPath);
      const sigOk = verifySignedCheckpoint(signed, registry, requiredSigner, verifyAt);
      const pinOk = bundle ? verifyCheckpointPin(bundle, signed.checkpoint) : { valid: true };
      report.signedCheckpoint = {
        valid: sigOk && pinOk.valid,
        signatureValid: sigOk,
        checkpointPin: bundle ? pinOk : null,
      };
      if (!report.signedCheckpoint.valid) report.valid = false;
    }
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    if (jsonOut) {
      return {
        exitCode: 2,
        stdout: `${JSON.stringify({ valid: false, error: msg }, null, 2)}\n`,
        stderr: '',
      };
    }
    return { exitCode: 2, stdout: '', stderr: `stateset-verify error: ${msg}\n` };
  }

  if (jsonOut) {
    return {
      exitCode: report.valid ? 0 : 1,
      stdout: `${JSON.stringify(report, null, 2)}\n`,
      stderr: '',
    };
  }

  if (report.valid) {
    const summary = report.bundle
      ? `VALID audit bundle (${report.bundle.entries} entries, head=${report.bundle.head_hash ?? 'empty'})`
      : 'VALID signed checkpoint';
    return { exitCode: 0, stdout: `PASS: ${summary}\n`, stderr: '' };
  }

  const reasons = [];
  if (report.bundle && !report.bundle.valid) {
    reasons.push(
      `bundle ${report.bundle.reason} at sequence ${report.bundle.first_invalid_sequence}`,
    );
  }
  if (report.checkpointPin && !report.checkpointPin.valid) {
    reasons.push(`checkpoint pin: ${report.checkpointPin.reason}`);
  }
  if (report.signedCheckpoint && !report.signedCheckpoint.valid) {
    reasons.push(
      report.signedCheckpoint.signatureValid
        ? `signed checkpoint pin: ${report.signedCheckpoint.checkpointPin?.reason}`
        : 'invalid Ed25519 signature or untrusted/expired key',
    );
  }
  return { exitCode: 1, stdout: '', stderr: `FAIL: ${reasons.join('; ')}\n` };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const result = runVerifyCli(process.argv.slice(2));
  if (result.stdout) process.stdout.write(result.stdout);
  if (result.stderr) process.stderr.write(result.stderr);
  process.exit(result.exitCode);
}
