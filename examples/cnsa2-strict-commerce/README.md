# CNSA 2.0 Strict Commerce Walkthrough

End-to-end runnable walkthrough demonstrating StateSet iCommerce under **NSA CNSA 2.0 Level 5 strict mode** (`STATESET_CNSA2_STRICT=1` / `STATESET_SECURITY_PROFILE=cnsa-2.0`) against an embedded SQLite store with zero external services.

## What It Exercises

1. **Embedded Checkout:** Creates a product, inventory item, customer, cart, and completed order inside a single local SQLite database file.
2. **Full 48-Byte `SHA-384` State Proofs:** Exports and verifies both pure FIPS 204 `mldsa87-sha384` and hybrid `ed25519+mldsa87-sha384` store state proofs under `cnsa2_strict`.
3. **Fail-Closed Policy Enforcement:** Confirms legacy 32-byte-truncated `mldsa87` proofs are rejected under `cnsa2_strict`.
4. **Golden 2-of-3 PQ Quorum Parity:** Verifies `bindings/test-vectors/quorum-state-proof-mldsa87-cnsa2-v1.json` through both native Rust (`KernelAudit.verifyQuorumStateProofWithPolicy`) and standalone `stateset-verify`.
5. **Signed Kernel Audit Checkpoints:** Mints `mldsa87-sha384` and `ed25519+mldsa87-sha384` signed checkpoints, verifies them against a v2.0 `PqcCheckpointKeyRegistry` in both Rust and JS, and proves revoked keys fail closed.
6. **Live CBOM Grade:** Confirms `stateset-verify --crypto-inventory --cnsa2-strict` reports `100/100 (A+)` with `8/8` CNSA 2.0 complete surfaces.

## Run

```bash
npm run demo:cnsa2-strict
# CI / JSON summary form:
npm run test:cnsa2-strict
```
