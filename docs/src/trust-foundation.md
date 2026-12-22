# Trust Foundation

Status: active repo policy
Last reviewed: 2026-12-18
Applies to: `stateset-icommerce` and the adjacent trilogy repos referenced from this workspace

This document is the canonical trust inventory for this repository.

It separates claims into three buckets:

- `implemented in this repo`
- `documented for adjacent repos`
- `planned / open gap`

If a capability does not fit one of those buckets, it must not be marketed as generally available.

## Scope

This workspace is the application-layer repo in a larger documented stack:

- `stateset-icommerce`: commerce engine, bindings, CLI, MCP, A2A
- `stateset-sequencer`: ordering, receipts, commitments, x402 batch processing
- `stateset-stark`: STARK proving and verification
- `set`: settlement chain, registry contracts, anchor service

## Current posture

- Current workspace release: `2.8.0`
- Compatibility line: `v2.x`

The current workspace release line is `2.8.0`.

### Source release 2.0.0 purchase hardening

The [durable Node purchase runtime](durable-purchases.md) adds local
SQLite coordination, exact shared asset-budget holds, idempotent adapter steps,
reconciliation and compensation. Its summary digest binds local evidence but
is not a settlement signature. Payment tests use simulated providers; live
settlement and merchant order adoption remain operator integrations. Its budget
ledger governs this entrypoint only, not every commerce mutation.

Core `EconomicReceipt::verify_authorized_signatures` checks operator-required
role/signer pairs, key ownership, validity and revocation in addition to signature
bytes. The old `verify_signatures` remains a cryptographic-only check. The new
check requires keys to remain valid at verification time; archival verification
after key expiry needs a separately defined historical trust policy.

The reference ICP handler now requires buyer-signed quote acceptance. JavaScript,
Rust and Python clients send this envelope; clients sending an empty acceptance
body must upgrade. Intent IDs cannot be overwritten with a fresh nonce. This
does not make the handler's demo principal bindings or simulated settlement
production-ready. Optional [SQLite reference mode](durable-merchant.md)
persists protocol state, nonces and acceptance/settlement transactions with pinned
merchant keys. Its tests exercise process kills, rollback and competing workers;
it remains separate from native order aggregates and disables channel registration.
Reference purchase/proposal quotes, subscription
caps, returns and payouts now use exact integer money arithmetic; regression
tests cover malformed input, sub-cent ceilings, fee conservation and signing
failure without debiting funds. Inventory snapshots use current reservation
balances. Provider conversions and asset precision still require verification.
The remaining [release gates](kernel-release-gates.md) are explicit.

## Trust Levels

| Level | Meaning | Dependency | Status |
|-------|---------|------------|--------|
| `local acceptance` | The local runtime accepted the operation and persisted it | application policy, local DB, local runtime | implemented in this repo |
| `pq soft finality` | Hybrid or PQ receipt plus local proof and payload-binding validation | PQC migration, signed receipts, verifier discipline | documented migration target, partially implemented |
| `classical hard finality` | A batch commitment is anchored on an EVM-compatible chain and can be independently checked | sequencer, anchor service, SET Chain / EVM substrate | documented for adjacent repos |
| `pq hard finality` | Hard finality via dual-family PQ witness quorum (`ML-DSA-87` + `LMS-SHA256` / `SLH-DSA` over `SHA-384` roots) | `stateset-crypto::pq_finality` (in-repo); external public EVM L2 anchoring remains classical | implemented in this repo (`pq_finality`); external EVM bridge open |

The current PQC specification is explicit about this boundary:

- `pq soft finality` is implemented across VES sync, receipts, and store state proofs.
- `classical hard finality` is documented for adjacent EVM L2 anchoring repos (`set`).
- **In-repo dual-family `pq hard finality` (`VES_PQ_FINALITY_SHA384_V1`)** is implemented in `stateset-crypto::pq_finality`, automatically verified & ingested by Rust and CLI `stateset-sync`, durably anchored in SQLite (`126_kernel_pq_finality_checkpoints.sql`) and PostgreSQL (`135_kernel_pq_finality_checkpoints.sql`), exposed via HTTP (`GET/POST /api/v1/kernel/pq-finality/checkpoints`), Admin `/governance`, and governed MCP tools (`audit_verify_pq_finality`, `audit_list_pq_finality_checkpoints`, `audit_anchor_pq_finality`), and verified offline by Node `stateset-verify` and Python `verify_audit_bundle.py`.
- **External public EVM L2 anchoring** in the adjacent `set` settlement repository remains classical (`secp256k1`); never conflate EVM L2 anchoring with in-repo dual-family PQ witness finality.

### CNSA 2.0 & Dual-Family PQ Hard Finality Operational Runbook

1. **Inspect live cryptographic posture (CBOM):**
   `node cli/bin/stateset-verify.js --crypto-inventory --cnsa2-strict --json` (targets `100/100 (A+)`, `8/8` CNSA 2.0 controls; full walkthrough via `npm run test:cnsa2-strict`).
2. **Verify offline `SHA-384` store state proofs and M-of-N PQC quorums:**
   `node cli/bin/stateset-verify.js --verify-quorum-state-proof <file.json> --trusted-pqc-keys <keys.json> --threshold <M> --security-policy cnsa2_strict --json`.
3. **Verify and durably anchor a dual-family PQ hard finality checkpoint:**
   - Offline check (Node or Python): `node cli/bin/stateset-verify.js --verify-pq-finality <checkpoint.json> --json` or `python3 examples/verify-python/verify_audit_bundle.py --verify-pq-finality <checkpoint.json> --json`.
   - Governed MCP / Admin / HTTP anchoring: preview first (default), then apply with `audit_anchor_pq_finality` (`host.audit_anchor_pq_finality`, `--apply`, strict CNSA 2.0 dual-family enforcement cannot be disabled in strict kernel mode), `POST /api/v1/kernel/pq-finality/checkpoints`, or Admin `/governance` → **Dual-Family PQ Hard Finality**.
   - Automatic sync ingestion: configure `pqFinalityPolicy` on `stateset-sync`; `pull()` verifies every epoch checkpoint fail-closed and enforces SHA-384 chain continuity and equivocation protection.
4. **Inspect `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM` encrypted payloads offline:**
   `node cli/bin/stateset-verify.js --verify-cnsa2-payload <envelope.json> [--seed-hex <128-hex>] --json` or `python3 examples/verify-python/verify_audit_bundle.py --verify-cnsa2-payload <envelope.json> [--seed-hex <128-hex>] --json` (or Admin `/governance` → **ML-KEM-1024 Payloads**). Enforces `enc_version=4`, `profile="cnsa-2.0"`, 1568-byte ML-KEM-1024 ciphertexts, `HKDF-SHA384`, and `VES_PAYLOAD_AAD_V1` integrity while rejecting X25519 shares and KDF downgrades.

## Residual Classical Dependencies

The repo and its companion specs maintain explicit cryptographic boundaries:

- **Transport TLS 1.3** across Rust (`sqlx`, `reqwest`, `stateset-sync`, `stateset-db`, `stateset-embedded`, `stateset-core`) uses `rustls 0.23` + `aws-lc-rs` preferring **CNSA 2.0 Level 5 `MLKEM1024`** + **`TLS13_AES_256_GCM_SHA384`** first (`X25519MLKEM768` second), paired with a PQ TLS 1.3 Caddy reverse-proxy config ([Caddyfile](../../cli/deploy/personal-agents/Caddyfile)) for Node HTTP servers. The provider keeps `X25519MLKEM768`, `X25519` and `TLS13_CHACHA20_POLY1305_SHA256` as fallbacks so connections to servers without `MLKEM1024` or P-384 still succeed. Those are outside CNSA 2.0 and CNSA 1.0, so the transport prefers CNSA algorithms but is not restricted to them.
- **CNSA 2.0 Level 5 primitives & profiles** (`ML-DSA-87`, `ML-KEM-1024`, `HKDF-SHA384`, `SHA-384`, `AES-256-GCM`, and RFC 8554 / NIST SP 800-208 stateful `LMS-SHA256`) are implemented in `stateset-crypto`, wired into `x402`, `EconomicReceipt`, `KernelPolicy`, CLI sync (`cnsa-2.0`), OAuth 2.0 / RFC 9449 DPoP (`ML-DSA-87` & `EdDSA+ML-DSA-87`), offline verifiers (`sha384-jcs-v1` + `mldsa87`), and `stateset-pqc-sign`. The `cnsa-2.0` profile and the `is_cnsa2_compliant` checks admit `ML-DSA-87` and `ML-KEM-1024` only. The `Ed25519`+`ML-DSA-87` and `X25519`+`ML-KEM-1024` Level 5 hybrids belong to the `hybrid` profile: NSA's December 2026 advisory lists EdDSA and curves other than P-384/P-521 among the algorithms to replace. Run `stateset-verify --crypto-inventory` for the live `0–100` CBOM.
- **Dual-family PQ hard finality** (`stateset-crypto::pq_finality::PqFinalityCheckpoint`) provides zero-classical quorum anchoring combining `ML-DSA-87` + `LMS-SHA256`/`SLH-DSA` witnesses over `SHA-384` roots; external public **EVM L2 chain anchoring** (`secp256k1`) and exact-EVM `x402` on-chain settlement in adjacent repos remain classical.
- **Live release signing keys** (`RELEASE_ML_DSA_87_SEED` and offline RFC 8554 LMS keys) are operator-provisioned outside this public repository; keyless `cosign` remains active alongside them.
- **The STARK proof plane** is PQ-friendly, but it does not replace signature, KEM, receipt, or quorum-finality layers.

Do not collapse external EVM anchoring into a "post-quantum" claim.

## Compatibility Contract

Within `v2.x`, minor releases add capabilities and patch releases carry
compatible fixes. See the [versioning policy](versioning.md).

The original compatibility contract continues to govern the published `v1.x` line:

- patch releases in `v1.x` are non-breaking bug, security, performance, and
  documentation updates;
- minor releases in `v1.x` are additive for the documented stable surfaces;
- stable surfaces for `v1.x` are the curated Rust SDK and embedded preludes,
  language binding version line, MCP tool names and schemas, CLI flags, policy
  YAML, and additive SQLite migrations;
- deprecations require runtime warnings and documentation updates, and remain
  supported for at least two minor releases and 90 days before removal in the
  next major;
- `v1.0.x` is the initial stabilization/LTS line: critical regressions and
  security fixes are eligible for backport there until `v2.0.0` ships;
- after `v2.0.0`, the latest `v1.y` and previous `v1.(y-1)` lines receive
  security and release-blocking bug backports.

## Evidence Matrix

| Area | Status | Evidence in or from this repo | What is still missing |
|------|--------|-------------------------------|-----------------------|
| PQC control-plane, transport & CNSA 2.0 | implemented; in-repo strict CBOM scores `100/100 (A+)` (`8/8` controls complete under `--cnsa2-strict`) | `stateset-crypto` (`ML-DSA-87`, `ML-KEM-1024`, `HKDF-SHA384`, `SHA-384`, RFC 8554 `LMS-SHA256`, `SLH-DSA-SHA2-128s`, `PqFinalityCheckpoint`), `rustls` + `aws-lc-rs` (`MLKEM1024` + `TLS13_AES_256_GCM_SHA384`), PQ Caddy ingress, `cnsa-2.0` sync profile, full-SHA384 PQC state proofs & quorums, `ML-KEM-1024` across all 10 bindings, `stateset-verify` + Python offline verifiers, Admin `/governance` PQC & ML-KEM-1024 console, and CI CNSA 2.0 conformance gate (`npm run test:cnsa2-strict`) | external public EVM L2 chain anchoring (`secp256k1` in adjacent `set` repo), operator provisioning of live offline LMS/ML-DSA-87 release keys, stable upstream `slh-dsa` crate release |
| Finality model | implemented in-repo (`VES_PQ_FINALITY_SHA384_V1`); external EVM bridge open | dual-family `PqFinalityCheckpoint` (`ML-DSA-87` + `LMS-SHA256`/`SLH-DSA-SHA2-128s`), automatic Rust/CLI sync ingestion, durable SQLite/PostgreSQL anchoring, `GET/POST /api/v1/kernel/pq-finality/checkpoints`, Admin timeline, and governed `audit_anchor_pq_finality` MCP tool | external public EVM L2 PQ settlement bridge in adjacent `set` repo |
| Security disclosure process | implemented in this repo | `SECURITY.md` defines reporting channel and response targets | public advisory index, CVE process, bug bounty |
| Independent security audits | open gap | no public third-party audit reports are linked from this repo | published audit reports and remediation tracking |
| General mutation auditing | partial | governed receipt chains and domain facts; transaction-bound customer lifecycle/address facts on both backends; opt-in SQLite `audit_log` helper and required atomic auditing for operator receipt resolution; coverage: `docs/MUTATION_AUDIT_COVERAGE.md` | drain the remaining mutation-fact backlog with backend-specific rollback and payload tests; a zero audit-failure counter does not prove complete coverage |
| Formal verification | scoped, machine-checked results | `formal/tla/` checks bounded refund, inventory, x402, escrow, returns, close, billing, warehouse, receipt, outbox, saga, checkout and promotion protocols against broken variants; `formal/lean/` proves tax allocation, idealized Merkle path binding, revenue and depreciation conservation, FX and journal balance, promotion budgets and credit allocation, with focused Rust tests | proof of the Rust implementations themselves, SHA-256 collision resistance, authenticated remote roots, AIR proofs, ordering proofs, PQ composition proofs |
| Versioning and deprecation policy | implemented policy | `docs/src/versioning.md` and `RELEASING.md` define the `v1.0` contract, deprecation window, and backport rules | GitHub branch protection and release permissions live outside this repo |
| Observability primitives | implemented in this repo | `crates/stateset-observability`, `deploy/grafana`, `deploy/prometheus` | published SLOs, runbooks, correlated production dashboards, chaos results |
| Bench harness and perf gates | implemented & measured locally | `crates/stateset-benches`, `scripts/ci/perf-thresholds.json`, `scripts/ci/perf_regression_gate.sh`, and reproducible single-node report in [docs/src/guides/benchmarks.md](guides/benchmarks.md) | hosted CI soak/load runs and multi-worker PostgreSQL concurrency SLOs |
| A2A discovery and reputation data model | implemented in this repo | agent-card, identity, and reputation traits and models exist in core crates | standalone normative spec, conformance suite, multi-language reference agents |
| Economic agent identity and authority | implemented for operator-owned runtime configuration | `EconomicAgent` binds principal, role, scope, capabilities, credentials, keys, and budgets; `EconomicAuthority` compiles autonomous/approval/deny tiers into kernel policy | external organizational identity resolution, revocation distribution, hosted credential lifecycle |
| Portable economic receipts | implemented for local execution and reference ICP co-signing | `EconomicReceipt` binds canonical result hashes, policy decisions, commitments, audit anchors, settlement evidence, and independent Ed25519 signatures; the two-sided demo verifies merchant and Settler signatures | hosted key registry, public transparency service, hard-finality anchor integration |
| Canonical transaction vocabulary | implemented as a framework-neutral intent facade | `quote/buy/sell/pay/fulfill/return/refund/subscribe` create scoped `EconomicIntent` values; governed adapters execute the currently mapped domain commands | governed executor coverage for every verb as one atomic orchestration |
| Two-agent purchase demonstration | executable reference implementation | `icp-spec/examples/03-two-sided-flow` exercises delegated intent, quote ceiling, inventory reservation, order state, mock rail lifecycle, verified co-signing, and tamper rejection | replace in-memory merchant state and mock chain injection with embedded production state and a live rail |
| Regulatory and compliance posture | partially documented | compliance, GDPR, AML, and audit guidance exist in docs | jurisdiction-by-jurisdiction mapping, legal opinions, hosted-service controls, code-verified tool inventory |
| Hosted control environment | open gap in this repo | no SOC 2 report, DPA, retention schedule, or control matrix is linked from this workspace | SOC 2 Type II, retention and deletion map, evidence collection policy |

## Documentation Integrity Findings

This repo had documentation drift that directly affected trust, and some of it still exists in historical materials:

1. Hard-coded MCP tool counts diverged across top-level docs.
   The live README and mdBook surfaces have been normalized in this pass, but historical documents such as `docs/whitepaper.md` still contain older counts like `365+`.
2. Some mdBook pages name operational or compliance tools that were not located in a code search of this workspace on 2026-04-02.
   Examples include `a2a_health_status`, `a2a_agent_introspection`, `export_soc2_evidence`, `audit_compliance_cert`, `export_gdpr_subject_data`, `request_gdpr_erasure`, and `generate_compliance_package`.
3. Release and support docs had stale version markers relative to the workspace release line before this pass.

The operating rule from this point forward is:

- do not hard-code MCP tool counts unless they are generated from the codebase or runtime registry;
- do not present a tool as shipped unless it is discoverable in the target runtime or clearly marked as tier-specific or planned;
- keep support/version docs updated in the same change that updates the release line.

## What Can Be Claimed Today

These are defensible claims today:

- strong embedded commerce engineering in a multi-crate Rust workspace with broad bindings coverage;
- end-to-end CNSA 2.0 strict-mode PQC posture (`100/100 A+` CBOM) including `ML-KEM-1024` confidentiality across all 10 bindings, verifiable `SHA-384` store state proofs & M-of-N PQC quorums, and in-repo dual-family PQ hard finality (`VES_PQ_FINALITY_SHA384_V1`) with explicit scoping of classical external EVM L2 anchoring;
- observability primitives, benchmark harnesses, and deployment assets present in-repo;
- A2A identity, discovery, and reputation primitives in code;
- operator-owned economic agent identities and tiered authority compiled into
  fail-closed kernel policy;
- result-bound, independently co-signable economic receipts and an executable
  two-agent reference flow using a simulated rail;
- a frozen `v1.0` OSS compatibility contract with documented deprecation and backport rules;
- a defined vulnerability-reporting process;
- bounded TLA+ model-checking of refund, inventory, x402, escrow, returns,
  period close, subscription billing, warehouse, kernel receipts, outbox leases,
  saga rollback, checkout and promotion exclusivity, plus Lean proofs of
  allocation, idealized Merkle path binding, revenue and depreciation
  conservation, FX and journal balance, promotion budgets and credit
  allocation, with assumptions and
  code-conformance limits documented in `formal/README.md`;

These are not yet defensible as shipped, globally trustworthy claims:

- public EVM L2 post-quantum on-chain settlement finality (external `set` chain remains classical `secp256k1`)
- end-to-end formal verification of the commerce engine
- public third-party audit coverage
- SOC 2 readiness or hosted control assurance
- exact, stable MCP tool counts across all surfaces
- universal availability of every tool named in the docs

## Immediate Trust Priorities

1. Publish third-party audit scope, reports, and remediation history.
2. Turn benchmark and observability scaffolding into public operating evidence.
3. Split A2A into a standalone normative spec with conformance tests.
4. Bridge external `set` EVM L2 anchoring to post-quantum settlement once L2 verification precompiles are live.
5. Replace hand-maintained tool-count marketing with generated inventories.

## Non-Negotiable Selling Rules

- Distinguish in-repo dual-family PQ witness hard finality (`VES_PQ_FINALITY_SHA384_V1`) from external public EVM L2 anchoring; never claim classical EVM anchoring is post-quantum.
- Name the exact checked models and theorems when claiming formal results;
  do not claim that the whole engine or its Rust code has been proved.
- Do not claim public audit coverage until reports are linked.
- Do not claim SOC 2 posture unless a hosted control environment and evidence package exist.
- Do not claim exact MCP tool counts unless they come from a generated inventory.
- Do not market doc-only compliance or observability interfaces as shipped GA features.
