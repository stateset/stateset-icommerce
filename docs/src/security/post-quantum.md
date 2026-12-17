# Post-Quantum Cryptography (CNSA 2.0)

StateSet iCommerce implements end-to-end **post-quantum cryptographic (PQC)**
primitives aligned with NIST FIPS 203/204/205, RFC 8554, and the NSA Commercial
National Security Algorithm Suite 2.0 (**CNSA 2.0**, NIST Security Category 5 /
192-bit quantum collision resistance).

This document specifies what is implemented and verified today, how to enforce
strict CNSA 2.0 mode in production, and which external boundaries remain outside
the embedded engine.

## Cryptographic Primitive Matrix

| Surface                         | Primitive / Standard                                                                                                                                                                                                                   | Security Level                         | Implementation                                                                                                                                           |
| ------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Symmetric AEAD                  | `AES-256-GCM`                                                                                                                                                                                                                          | 128-bit quantum (Grover)               | `crates/stateset-crypto/src/encrypt.rs`, `pqc.rs`                                                                                                        |
| Hashing & KDF                   | `SHA-384` (48-byte) + `HKDF-SHA-384` / `SHA-256`                                                                                                                                                                                       | CNSA 2.0 (192-bit collision)           | `crates/stateset-crypto/src/pqc_agile.rs`, `state_proof.rs`                                                                                              |
| Key Encapsulation (KEM)         | `ML-KEM-1024` (FIPS 203) & Hybrid `X25519 + ML-KEM-1024` (`ML-KEM-768` also supported)                                                                                                                                                 | NIST Category 5                        | `crates/stateset-crypto/src/pqc_backend.rs`, `pqc_agile.rs`                                                                                              |
| Lattice Signatures              | `ML-DSA-87` (FIPS 204) & Hybrid `Ed25519 + ML-DSA-87` (`ML-DSA-65` also supported)                                                                                                                                                     | NIST Category 5                        | `crates/stateset-crypto/src/pqc_backend.rs`, `pqc_agile.rs`                                                                                              |
| Stateless Hash-Based Signatures | `SLH-DSA-SHA2-128s` (FIPS 205) & Hybrid `Ed25519 + SLH-DSA-SHA2-128s`                                                                                                                                                                  | Hash-only (lattice-independent)        | `crates/stateset-crypto/src/pqc_backend.rs`, `pq_finality.rs`                                                                                            |
| Stateful Hash-Based Signatures  | `LMS / HSS` (RFC 8554 / SP 800-208)                                                                                                                                                                                                    | Hash-only (CNSA 2.0 software/firmware) | `crates/stateset-crypto/src/lms.rs`                                                                                                                      |
| Store State Proofs              | `SHA-384` + RFC 8785 JCS Merkle tree, signed over **full 48-byte `SHA-384`** (`mldsa87-sha384`, `ed25519+mldsa87-sha384`)                                                                                                              | CNSA 2.0 Level 5                       | `crates/stateset-crypto/src/state_proof.rs`, `crates/stateset-db/src/kernel/state_proof.rs`                                                              |
| Institutional Quorums           | Algorithm-agile `M-of-N` (`mldsa87-sha384`, `ed25519+mldsa87-sha384`, `ed25519`) with anti-duplication                                                                                                                                 | CNSA 2.0 Level 5                       | `crates/stateset-crypto/src/state_proof.rs`, `crates/stateset-http/src/routes/kernel.rs`                                                                 |
| Kernel Audit Checkpoints        | `SHA-384` checkpoint signing (`mldsa87-sha384`, `ed25519+mldsa87-sha384`) with key revocation & validity windows                                                                                                                       | CNSA 2.0 Level 5                       | `crates/stateset-db/src/kernel_outbox.rs`, `crates/stateset-embedded/src/commerce/kernel.rs`                                                             |
| Dual-Family Hard Finality       | Quorum requiring independent `ML-DSA-87` (lattice) + `LMS-SHA256`/`SLH-DSA-SHA2-128s` (hash-based) signers over `VES_PQ_FINALITY_SHA384_V1`, plus CNSA 2.0 `SHA-384` commitment manifests (`mldsa87-sha384`, `ed25519+mldsa87-sha384`) | Dual mathematical assumption           | `crates/stateset-crypto/src/pq_finality.rs`, `crates/stateset-sync/src/{commitment,finality}.rs`, `cli/src/sync/crypto.js`, `cli/bin/stateset-verify.js` |

All core crypto code enforces `#![deny(unsafe_code)]`,
`#![cfg_attr(not(test), deny(clippy::unwrap_used))]`, strict Ed25519 signature
verification (`verify_strict` to reject malleable/small-order keys and
signatures), and `zeroize` on secret key material.

## Full 48-Byte SHA-384 Signing & Security Policies

Earlier PQC state-proof prototypes truncated the 48-byte `SHA-384` attestation
digest to 32 bytes (`mldsa87`, `ed25519+mldsa87`), capping collision resistance
at 128 bits. StateSet iCommerce eliminates this truncation:

- **`mldsa87-sha384`** — Pure FIPS 204 `ML-DSA-87` over the **full 48-byte
  `SHA-384` digest** (192-bit quantum collision resistance).
- **`ed25519+mldsa87-sha384`** — Hybrid classical `Ed25519` + post-quantum
  `ML-DSA-87`, both signing the **full 48-byte `SHA-384` digest**.
- Legacy **`mldsa87`**, **`ed25519+mldsa87`**, and classical **`ed25519`**
  remain verifiable only when permitted by policy.

Every state-proof, quorum, and kernel checkpoint verifier accepts a
`StateProofSecurityPolicy`:

| Policy                        | Accepts                                                                             | Rejects                                                                            |
| ----------------------------- | ----------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| `legacy_compatible` (default) | `ed25519`, `mldsa87`, `ed25519+mldsa87`, `mldsa87-sha384`, `ed25519+mldsa87-sha384` | Unknown algorithms                                                                 |
| `post_quantum_required`       | `mldsa87`, `ed25519+mldsa87`, `mldsa87-sha384`, `ed25519+mldsa87-sha384`            | Classical-only `ed25519`                                                           |
| `cnsa2_strict`                | **`mldsa87-sha384`**, **`ed25519+mldsa87-sha384`** only                             | Classical `ed25519` **and** legacy 32-byte-truncated `mldsa87` / `ed25519+mldsa87` |

## Enforcing Strict CNSA 2.0 Mode Over HTTP

Set either environment variable on `stateset-http` to fail closed against
classical and legacy-truncated state proofs:

```bash
export STATESET_SECURITY_PROFILE=cnsa-2.0
# or:
export STATESET_KERNEL_CNSA2_STRICT=1

export STATESET_STATE_PROOF_MLDSA87_SEED_HEX="<64-hex-char 32-byte seed>"
export STATESET_STATE_PROOF_SIGNING_KEY_HEX="<64-hex-char Ed25519 seed for hybrid>"
export STATESET_STATE_PROOF_SIGNER_ID="node:prod-cnsa2-1"
```

With strict mode active:

1. **`GET /api/v1/kernel/state-proof?sign=mldsa87-sha384`** (or `?sign=cnsa2`,
   `?sign=ed25519+mldsa87-sha384`, `?sign=hybrid-sha384`) exports a full
   48-byte `SHA-384` CNSA 2.0 Level 5 signed proof.
2. **`GET /api/v1/kernel/audit/checkpoint?sign=mldsa87-sha384`** (or
   `?sign=ed25519+mldsa87-sha384`) exports a full 48-byte `SHA-384` signed
   kernel audit checkpoint using the configured PQC signing seed (`STATESET_AUDIT_CHECKPOINT_KEY_ID`
   controls the emitted `key_id`). Classical `?sign=ed25519` requests are
   **rejected with `400 Bad Request`** under strict mode.
3. Classical (`?sign=ed25519`, `?sign=true`) and legacy truncated
   (`?sign=mldsa87`, `?sign=ed25519+mldsa87`) state-proof requests are
   **rejected with `400 Bad Request`**.
4. **`POST /api/v1/kernel/state-proof/verify-quorum`** defaults to
   `security_policy: "cnsa2_strict"` and accepts algorithm-agile
   `trusted_pqc_keys`:
5. **`POST /api/v1/kernel/pq-finality/verify`** verifies dual-family
   `VES_PQ_FINALITY_SHA384_V1` hard-finality checkpoints (`ML-DSA-87` lattice +
   `LMS-SHA256` / `SLH-DSA-SHA2-128s` hash-based quorum) and rejects policies
   with `require_dual_family: false` fail-closed under strict mode.

```json
{
  "required_threshold": 2,
  "security_policy": "cnsa2_strict",
  "trusted_pqc_keys": {
    "cfo@stateset.example": {
      "algorithm": "mldsa87",
      "public_key_hex": "<5184-hex-char ML-DSA-87 public key>"
    },
    "auditor@stateset.example": {
      "algorithm": "mldsa87",
      "public_key_hex": "<5184-hex-char ML-DSA-87 public key>"
    },
    "controller@stateset.example": {
      "algorithm": "ed25519+mldsa87",
      "ed25519_public_key_hex": "<64-hex-char Ed25519 public key>",
      "mldsa87_public_key_hex": "<5184-hex-char ML-DSA-87 public key>"
    }
  },
  "quorum_state_proof": { "...": "..." }
}
```

## Post-Quantum Kernel Audit Checkpoints

In addition to legacy Ed25519 checkpoints (`KernelAudit::signed_checkpoint`),
`stateset-embedded` and `stateset-db` provide full 48-byte `SHA-384` PQ and
hybrid audit checkpoints:

- `KernelAudit::signed_checkpoint_mldsa87_sha384(signer, mldsa87_seed, key_id)`
- `KernelAudit::signed_checkpoint_hybrid_sha384(signer, ed25519_seed, mldsa87_seed, key_id)`
- `KernelAudit::verify_signed_checkpoint_pqc(signed, registry, required_signer, policy)`

`PqcCheckpointKeyRegistry` enforces key revocation (`revoked: true`), validity
windows (`valid_from` / `valid_until`), checkpoint hash integrity, required
signer binding, and `StateProofSecurityPolicy` (`Cnsa2Strict` rejects classical
Ed25519 checkpoints).

## Cross-Binding & CLI Verification Parity

All 10 language bindings (`Node`, `Python`, `Go`, `Java`, `Kotlin`, `.NET`,
`Swift`, `Ruby`, `PHP`, and `WASM`) plus the standalone `stateset-verify` CLI
and `audit_verify_state_proof` MCP tool expose full 48-byte `SHA-384` signing
and policy-enforced verification (`legacy_compatible`, `post_quantum_required`,
`cnsa2_strict`) against the canonical golden vectors under `bindings/test-vectors/`:

- `state-proof-cnsa2-v1.json` — Unsigned CNSA 2.0 `SHA-384` Merkle proof with
  GL trial balance verification
- `signed-state-proof-ed25519-v1.json` — Classical Ed25519 signed proof
- `quorum-state-proof-ed25519-v1.json` — Classical 2-of-3 Ed25519 quorum
- `quorum-state-proof-mldsa87-cnsa2-v1.json` — Pure CNSA 2.0 Level 5
  `mldsa87-sha384` 2-of-3 quorum verified under `cnsa2_strict`
- `pq-finality-dual-family-v1.json` — Dual-family PQ hard-finality checkpoint
  (`VES_PQ_FINALITY_SHA384_V1`) attested by independent FIPS 204 `ML-DSA-87`
  (`module-lattice`) and FIPS 205 `SLH-DSA-SHA2-128s` (`hash-based`) witnesses

Verify the golden CNSA 2.0 quorum and dual-family PQ hard-finality checkpoint
offline from the command line:

```bash
stateset-verify \
  --verify-quorum-state-proof bindings/test-vectors/quorum-state-proof-mldsa87-cnsa2-v1.json \
  --trusted-pqc-keys bindings/test-vectors/quorum-state-proof-mldsa87-cnsa2-v1.json \
  --threshold 2 \
  --security-policy cnsa2_strict \
  --json

stateset-verify \
  --verify-pq-finality bindings/test-vectors/pq-finality-dual-family-v1.json \
  --json

python3 examples/verify-python/verify_audit_bundle.py \
  --verify-pq-finality bindings/test-vectors/pq-finality-dual-family-v1.json \
  --json
```

The Admin Dashboard (`/governance`) also provides a built-in **Dual-Family PQ Hard
Finality** verifier tab alongside **State Proofs & M-of-N Quorums** and **Signed
Audit Checkpoints**.

## Sync Engine CNSA 2.0 Commitments & Dual-Family PQ Hard Finality

`stateset-sync` supports CNSA 2.0 `SHA-384` batch commitment manifests
(`mldsa87-sha384` and `ed25519+mldsa87-sha384`) alongside durable, epoch-chained
dual-family PQ hard-finality anchoring (`SyncEngine::verify_pq_finality_checkpoint`,
`SyncEngine::is_sequence_pq_finalized`, and `SyncState::finalized_epoch` /
`finalized_sequence`):

- Call `SyncConfig::with_cnsa2_strict_commitments()` to reject classical Ed25519
  commitment manifests fail-closed.
- Call `SyncConfig::with_pq_finality_policy(policy)` to require a dual-family
  witness quorum (`module-lattice` + `hash-based`) before advancing local hard
  finality across snapshot restarts.
- In Node.js / CLI sync (`cli/src/sync/crypto.js`), use
  `computePqFinalityDigestSha384`, `attestPqFinalityAgile`, and
  `verifyPqFinalityCheckpoint` for byte-identical cross-language verification.

WebAssembly (`bindings/wasm`) compiles `ML-DSA-87` natively to
`wasm32-unknown-unknown` with a 4 MiB stack configured in `.cargo/config.toml`
so browsers, Cloudflare Workers, Deno, Bun, and Node.js can verify and sign
CNSA 2.0 Level 5 proofs completely offline.

## Honest Deployment Caveats & External Boundaries

Engine-level cryptography is only one layer of a post-quantum deployment.
Operators targeting strict post-quantum assurance should account for the
following external boundaries:

1. **Transport-layer TLS (Harvest-Now, Decrypt-Later):** Application payloads
   can be wrapped with `ML-KEM-1024` / `X25519+ML-KEM-1024`, but standard
   HTTPS/TLS termination in front of `stateset-http` or `stateset-mcp-http`
   must be configured with a PQ-hybrid TLS 1.3 key exchange (such as
   `X25519MLKEM768` via Envoy, Cloudflare, NGINX/BoringSSL, or aws-lc-rs).
2. **FIPS 140-3 CMVP Certification Status:** `stateset-crypto` uses pure-Rust
   RustCrypto (`ml-dsa`, `ml-kem`, `slh-dsa`) crates which implement the final
   NIST FIPS 203/204/205 standards and pass cross-binding test vectors, but are
   currently pre-1.0 crates and are **not** FIPS 140-3 CMVP-certified modules.
   Regulated deployments requiring CMVP validation should terminate signing keys
   in a FIPS-validated HSM.
3. **Stateful Hash-Based Signatures (`LMS/HSS`):** `crates/stateset-crypto/src/lms.rs`
   implements RFC 8554 `LMS/HSS`, where reusing a one-time signature leaf index
   breaks security. Production use of `LMS` requires atomic, crash-safe
   monotonic state persistence (e.g. HSM or WAL-synced counter before signing);
   stateless `ML-DSA-87` and `SLH-DSA-SHA2-128s` are strongly preferred for
   general server workloads.
4. **External Blockchain & Wallet Rails:** On-chain integrations (`x402`,
   ERC-8004, Ethereum/Base `secp256k1`, Solana `Ed25519`) necessarily follow
   the classical signature curves required by those external L1/L2 networks.
5. **Sequencer Hard Finality Rollout:** Dual-family PQ hard finality
   (`VES_PQ_FINALITY_SHA384_V1`) and CNSA 2.0 `SHA-384` commitment manifests are
   implemented, cross-language tested (`bindings/test-vectors/pq-finality-dual-family-v1.json`),
   and persisted across restarts in `stateset-sync`, `cli/src/sync/crypto.js`,
   and `stateset-verify`; fleet-wide enforcement requires operators to enable
   `with_cnsa2_strict_commitments()` and provision independent lattice +
   hash-based witness keys in their `PqFinalityPolicy`.
