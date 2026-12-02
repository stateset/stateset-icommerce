# Trust Kernel — Portable Audit Bundle v1

Status: implemented slice (SQLite + Postgres export, offline verification)
Contract version: `1.0`
Algorithm: `sha256-jcs-v1`

This page freezes the smallest trust-kernel contract needed for an
independent auditor to verify governed-write history without access to a
live StateSet database and without trusting the operator's deployment.

It does not change any existing SDK, MCP tool, CLI flag, or database
schema. All additions are additive under the `v1.x` compatibility contract
in [Trust Foundation](trust-foundation.md).

## Why this exists

Governed writes already seal each `ExecutionReceipt` into an append-only
hash chain (`kernel_receipt_audit_log`) and verify replays against that
chain. See [AI Commerce Kernel Execution](kernel-execution.md).

Until now, verification required a live database
(`verify_audit_chain` / `verify_audit_chain_async`). An auditor who
received only exported rows had no frozen, database-free algorithm to
recompute the chain. The audit bundle closes that gap.

## Threat model

In scope:

- An operator (or attacker with database write access) edits, reorders,
  deletes, or inserts audit-log entries after the fact.
- An operator presents a checkpoint that does not describe the exported
  entries.
- An AI agent or caller replays, duplicates, or re-sequences exported
  entries to fake a different history.

Out of scope for this bundle:

- Whether the live `kernel_receipts` materialized table matches the
  audit log. That check stays in the live-database verifiers, which join
  both tables. A bundle proves audit-log integrity and checkpoint
  binding only.
- Whether the original commands were authorized. Authorization evidence
  is inside each receipt; bundle verification proves the receipts were
  not altered, not that policy was correct.
- SHA-256 collision resistance and JSON Canonicalization Scheme (JCS)
  correctness. Both are assumed, consistent with
  [Trust Foundation](trust-foundation.md).

## Chain definition (frozen)

Each audit entry commits to exactly three values:

```text
audit_hash = SHA-256( JCS({
  "algorithm": "sha256-jcs-v1",
  "previous_audit_hash": <previous entry audit_hash, or null for the first>,
  "request_hash": <semantic request hash bound to the idempotency key>,
  "receipt": <execution receipt with audit_hash set to null>
}) )
```

Rendered as lowercase hex (64 characters). This is the existing
`receipt_audit_hash` computation. It must not change within contract
`1.0`. Any change requires a new contract version and a new algorithm
label.

`sequence` is the database-assigned append order. Sequences must be
strictly increasing in bundle order. Gaps are legal: a rolled-back
append may consume a sequence value without producing an entry, so
verifiers must never require contiguity.

## Bundle format v1

```json
{
  "contract_version": "1.0",
  "algorithm": "sha256-jcs-v1",
  "entries": [
    {
      "sequence": 1,
      "request_hash": "<hex>",
      "previous_audit_hash": null,
      "audit_hash": "<hex>",
      "receipt": { "...": "receipt with audit_hash null" }
    }
  ],
  "checkpoint": {
    "contract_version": "1.0",
    "algorithm": "sha256-jcs-v1",
    "entries": 1,
    "head_hash": "<audit_hash of last entry, or null if empty>",
    "generated_at": "<RFC 3339 timestamp>",
    "checkpoint_hash": "<hex>"
  }
}
```

Rust types: `KernelAuditBundle`, `KernelAuditBundleEntry`, and the
existing `KernelAuditCheckpoint` in `stateset_db::kernel_outbox`.

The checkpoint hash is the existing computation: SHA-256 over the JCS
encoding of every checkpoint field except `checkpoint_hash` itself.
Publishing a checkpoint (or a full bundle) outside the commerce
database — transparency log, object store, ledger, or notarizer —
makes later database rewrites detectable.

## Offline verification algorithm (frozen)

`verify_audit_bundle` is a pure function. It touches no database, no
clock, and no network. Given the same bundle bytes, every conforming
implementation must return the same verdict.

1. Reject with a validation error if the bundle `contract_version` is
   not `1.0` or the bundle `algorithm` is not `sha256-jcs-v1`. An
   unsupported bundle cannot be verified; it must never be reported as
   valid or as merely tampered.
2. Walk `entries` in bundle order, tracking the running head
   (`previous`, initially `null`) and the last seen `sequence`
   (initially none). For each entry, in order:
   - the `sequence` must be strictly greater than the previous entry's
     `sequence`;
   - `previous_audit_hash` must equal the running head;
   - recomputing the chain hash from `previous_audit_hash`,
     `request_hash`, and `receipt` must equal `audit_hash`.
   On the first failure, return `valid: false` with `entries` set to
   the count examined including the failing entry, `head_hash` set to
   the last good head, and `first_invalid_sequence` set to the failing
   entry's `sequence`.
3. After the walk, bind the checkpoint. All of the following must hold,
   or the bundle is `valid: false`:
   - checkpoint `contract_version` and `algorithm` equal the bundle's;
   - the checkpoint hash recomputes correctly;
   - checkpoint `entries` equals the number of bundle entries;
   - checkpoint `head_hash` equals the final running head (`null` for
     an empty bundle).
   On failure, return `valid: false` with `entries` set to the total
   entry count, `head_hash` set to the final running head, and
   `first_invalid_sequence` set to the last entry's `sequence`, or `0`
   for an empty bundle.
4. Otherwise return `valid: true`, `entries` set to the total entry
   count, `head_hash` set to the final running head, and
   `first_invalid_sequence: null`.

Verification fails closed. There is no partial-trust result: any
mismatch, reordering, duplication, truncation, extension, or checkpoint
substitution yields `valid: false` (or a validation error for an
unsupported version).

An empty bundle is valid only with a matching empty checkpoint
(`entries: 0`, `head_hash: null`, correct checkpoint hash).

## Export

- SQLite: `SqliteKernelOutboxRepository::export_audit_bundle`
- Postgres: `PostgresKernelOutboxRepository::export_audit_bundle_async`
- Embedded, backend-neutral: `Commerce::kernel_audit().export_bundle()`,
  plus `signed_checkpoint(...)` for an operator-signed current checkpoint

Both read `kernel_receipt_audit_log` ordered by `sequence`, run the
full live-chain verification first (including the materialized-receipt
join), and refuse to export an invalid chain. The exported checkpoint
is minted from that verification, so an exported bundle always verifies
offline at export time.

Export is read-only. It appends nothing and mutates nothing.

## Compatibility rules

### Node and Python operator APIs

Native audit inspection and export are available through `commerce.kernelAudit`
in Node and `commerce.kernel_audit` in Python. Both expose live chain verification,
checkpoint creation, retained-checkpoint verification and bundle export. Artifacts
and verification reports cross these boundaries as JSON text, preserving the
native integer and decimal representation. Keep the original text for transport
and verification; parsing and re-serializing with a lossy JSON implementation can
change an artifact.

```javascript
import { Commerce, KernelAudit } from '@stateset/embedded';
const commerce = new Commerce('./store.db');
const bundleJson = await commerce.kernelAudit.exportBundle();
const checkpointJson = await commerce.kernelAudit.checkpoint();
const matches = await commerce.kernelAudit.verifyCheckpoint(checkpointJson);
await commerce.close();
const result = JSON.parse(await KernelAudit.verifyBundle(bundleJson));
if (!matches || !result.valid) throw new Error('Audit verification failed');
```

```python
import json
from stateset_embedded import Commerce, KernelAudit

commerce = Commerce('./store.db')
bundle_json = commerce.kernel_audit.export_bundle()
checkpoint_json = commerce.kernel_audit.checkpoint()
assert commerce.kernel_audit.verify_checkpoint(checkpoint_json)
assert json.loads(KernelAudit.verify_bundle(bundle_json))["valid"]
```

`KernelAudit.verifyBundle` / `KernelAudit.verify_bundle` are static native
verifiers: neither needs a Commerce instance, database, clock or network.
Unsupported contracts and malformed JSON raise validation errors; tampering
returns an invalid verification result. Node and Python exercise the shared
`bindings/test-vectors/audit-bundle-v1.json` vectors and real governed receipts.

These APIs inspect the configured database's full receipt chain. They belong
to trusted operator code and are excluded from automatically generated Node
agent tools. Applications exposing receipts to agents must enforce their own
tenant, store and principal scope. Bundle integrity alone does not establish
authorization, provider settlement or an externally trusted checkpoint.

### Contract evolution

- Contract `1.0` and algorithm `sha256-jcs-v1` are frozen. Field
  meanings, hash preimages, and the verification algorithm above must
  not change under these labels.
- New optional fields may be added to receipts; they are covered by the
  chain hash automatically because the whole receipt is in the preimage.
- A future incompatible format must use a new `contract_version` (and a
  new algorithm label if the hash preimage changes). Verifiers must
  reject unknown versions rather than guess.
- Existing tools — `verify_audit_chain`, `audit_checkpoint`,
  `verify_audit_checkpoint`, and their async Postgres counterparts —
  keep their current behavior unchanged.

## Signed checkpoints (origin)

A bundle checkpoint can be wrapped in `SignedKernelAuditCheckpoint`:
an Ed25519 signature over `checkpoint_signing_hash` (SHA-256 of the JCS
encoding of the full checkpoint), plus `signer_id`, `key_id`, and
`algorithm: "ed25519"`. Sign with `sign_checkpoint`; verify with
`verify_signed_checkpoint` against an operator-owned registry of
`CheckpointKey` records (signer binding, validity window, revocation).
Verification fails closed on unknown, revoked, expired, or mismatched
keys and never trusts signer identity from the wrapper alone. Rotation
uses multiple live keys per signer under distinct key ids.

The portable registry document is `CheckpointKeyRegistry` version `1.0`:
a `keys` map from key id to `{signer_id, public_key_hex, valid_from,
valid_until, revoked}`. Parse it with `parse_checkpoint_key_registry`
(the JavaScript verifier exposes the same loader). Loading rejects
unsupported versions, malformed or non-point public keys, blank ids,
and inverted validity windows. The document is a distribution format,
not a trust root: each verifier must obtain and pin it through its own
operator channel.

## What this does not yet prove

- A signature proves origin only relative to a key registry the verifier
  already trusts. Anyone can mint a self-consistent bundle and sign it
  with their own key. Public transparency anchoring and an operated,
  discoverable key registry remain future work, as recorded in
  [Trust Foundation](trust-foundation.md).
- No proof of the Rust implementation itself. Formal results in
  `formal/` cover bounded protocol models, not this code, consistent
  with the evidence matrix in [Trust Foundation](trust-foundation.md).

## Conformance

Minimum conformance for any implementation claiming bundle v1 support:

- Verifies a bundle exported by the reference implementation.
- Rejects a bundle with any single receipt field altered.
- Rejects reordered, duplicated, truncated, and extended entry lists.
- Rejects a checkpoint whose `entries` or `head_hash` do not describe
  the entries, even when the checkpoint hash itself is re-sealed.
- Rejects unsupported contract versions and algorithms with an error,
  never with `valid: true`.
- Accepts legal sequence gaps.

The reference tests live beside the implementation in
`crates/stateset-db` (`kernel_outbox` unit tests and the SQLite kernel
outbox integration tests).

Byte-level vectors for independent implementations live in
`bindings/test-vectors/audit-bundle-v1.json` (valid, tampered,
reordered, truncated, resealed-checkpoint, and unsupported-version
cases, plus signed-checkpoint valid, forged, revoked, expired,
wrong-signer, and edited cases). The Rust verifier and the independent
JavaScript verifier at `scripts/ci/audit_bundle_verifier.mjs` consume the
same file in their test suites, so the vectors and both implementations
cannot drift silently. The signed cases use the RFC 8032 test key; it is
conformance material only and must never be used operationally.

One serialization trap is pinned by those vectors: `generated_at`
enters every hash preimage in its UTC `Z` form
(`2026-01-01T00:00:00Z`), never the `+00:00` offset form. Both denote
the same instant; only one produces the reference hashes.
