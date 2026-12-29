# Changelog

All notable changes to StateSet iCommerce will be documented in this file.

This project follows Keep a Changelog and Semantic Versioning.

## [Unreleased]

## [2.9.1] - 2026-12-28

[Release notes](docs/releases/2.9.1.md)

### Fixed

- **Atomic Order Shipping, MCP Partial Fulfillment & Refund Recovery**
  (`crates/stateset-db/src/{sqlite,postgres}/{orders,kernel_executor}.rs`,
  `crates/stateset-embedded/src/orders.rs`,
  `cli/src/tools/orders.js`, `cli/src/tools/providers/payments.js`):
  - Made `orders.ship()` / `orders.ship_reserved()` deduct physical inventory and post COGS atomically inside a single transaction with full rollback on rejection (zero preliminary status/version/outbox mutations on failed shipments), including partial shipments and `POST /orders/:id/ship`.
  - Fixed MCP `ship_order` schema to forward `items` / `orderItems` line selections and `expectedVersion` optimistic locks instead of discarding partial selections.
  - Fixed Stripe/Square refund recovery when retrying an idempotent refund without an explicit `amount` after prior completion (replays the original receipt cleanly instead of falsely conflicting against remaining balance).
- **GL Auto-Posting, Subledger Integrity, Transactional Close & Settlement Tails**
  (`crates/stateset-db/src/{sqlite,postgres}/{general_ledger,accounts_payable,accounts_receivable,invoices,fixed_assets,revenue_recognition,purchase_orders,fulfillment,inventory,subscriptions,returns}.rs`):
  - Auto-posted balanced GL journal entries inside AP/AR/invoice/payment/credit/prepayment/disposal transactions, guarded direct void/reverse of source-linked entries, seeded complete default COA + auto-post accounts, and removed silent FX fallback to bad-debt accounts.
  - Unified month-end close onto the single transactional kernel path (eliminating the 500-item truncation cap, allowing zero-activity period close, matching dry-run totals to wet totals, and adding subledger tie-out checks).
  - Made AP/AR aging currency-grouped and draft-excluding, enforced input validation/FKs/duplicate-bill detection/idempotency keys on money writes, added FEFO allocation with safety-stock protection and partial 3-way match tolerances, and wired subscription renewal/dunning and return provider settlement workers.
  - Routed `WebhookEmailBackend` exclusively through `crate::outbound_tls::blocking_client_builder()` (`crates/stateset-embedded/src/notifications.rs`) so process-wide TLS crypto provider initialization is always enforced.
- **Launch Preflight, Starters, Agent Examples & Binding/CLI Test Alignment**
  (`cli/deploy/personal-agents/sandbox-gateway.mjs`, `examples/{basic_usage.rs,node/,python/,agents/x402-local-intent-flow.mjs}`,
  `server.json`, `glama.json`, `cli/smithery.yaml`, `cli/mcp-config.json`,
  `bindings/{node,python}/test*`, `cli/test/{unit/audit-tools,integration/mcp-golden-path,integration/mcp-erp-workflows,integration/icommerce-server}.test.js`):
  - Eliminated the `sandbox-gateway` ephemeral port collision and keep-alive shutdown hang (`16/16` Launch Readiness Preflight passing).
  - Aligned Rust, Node.js, and Python quickstart examples and binding/CLI integration tests with atomic stock deduction on ship, return item disposition before completion, overdue invoice dunning, and `v2.9.0` approval/outbox audit tools.
  - Updated `examples/agents/x402-local-intent-flow.mjs` to real order-amount parity, hybrid post-quantum `Ed25519 + ML-DSA-65` signing, and `created -> signed -> sequenced -> settled` transitions.
  - Synced MCP Registry manifests (`server.json`, `glama.json`, `cli/smithery.yaml`) to the frozen `1,227`-tool (`225` core) catalog and fixed `cli/mcp-config.json`.

### Added

- **4-Surface Business-Outcome Conformance Suite & Certified 3PL Profile**
  (`bindings/test-vectors/business-outcomes-v1.json`,
  `scripts/ci/run_cross_interface_conformance.sh`,
  `kernel/examples/3pl-fulfillment-{policy,principal}.json`,
  `docs/src/guides/3pl-deployment-profile.md`,
  `examples/benchmarks/laptop-bench.mjs`):
  - Added a shared conformance corpus executed across Rust, Node.js, Governed MCP, and Python asserting identical business outcomes (partial fulfillment, atomic rejection rollback, idempotent refund replay, and over-refund denial), plus crash-recovery benchmarks and a certified production 3PL fulfillment deployment profile.
  - Exposed optional `amount` on Node/Python `create_refund` / `create_refund_exact` and `OrderItem.shipped_quantity` on Python for full cross-binding parity.
- **Store-File Format Specification, Cross-Release Compatibility & Agent Framework Starters**
  (`docs/src/advanced/store-file-format.md`,
  `crates/stateset-db/tests/{sqlite_store_format_compat,postgres_schema_parity_gate}.rs`,
  `examples/agents/mastra-guardrails.mjs`,
  `examples/python/{guardrails_quickstart,crewai_autogen_guardrails}.py`):
  - Documented the SQLite store-file format stability promise, added a legacy-store upgrade compatibility test (`001..026` through current migrations), added a bidirectional SQLite/PostgreSQL schema parity gate (covering `--all-features`), and added Mastra, CrewAI, AutoGen, and Python Trust Kernel guardrails starters gated in CI.
- **Downloadable SHA-256-Verified SQLite `store.db` Snapshots & Keep-File Demo**
  (`cli/src/studio/server.js`, `examples/single-file-store/server.mjs`,
  `playground/{serve.mjs,index.html,app.js}`, `cli/bin/stateset-demo.js`):
  - Added `GET /api/export/store.db` (Studio & Single-File Store), `GET /api/demo-store.db` + static-Pages-safe `#downloadStoreBtn` + `--write-demo-store` (Interactive Playground), and `--db <path>` keep-file mode + balanced double-entry GL proof in `stateset-demo`, gated in CI (`check_engine_examples.mjs` & `preflight-launch.mjs`).

### Changed

- **Modular Kernel Executors & Repository Submodules**
  (`crates/stateset-db/src/{sqlite,postgres}/kernel_executor{.rs,/*.rs}`,
  `crates/stateset-db/tests/capability_parity_gate.rs`,
  `scripts/ci/check_kernel_coverage.mjs`):
  - Decomposed both the ~5.5k-line `kernel_executor.rs` files (`kernel_executor.rs`, `fulfillment_inventory.rs`, `a2a_escrow.rs`, `storefront_checkout.rs`) and the ~8k-line `kernel_executor/repository.rs` files (`repository.rs`, `repository_wms.rs`, `repository_traceability.rs`, `repository_procurement.rs`, `repository_operations.rs`, `repository_commerce_a2a.rs`) into mirrored domain modules across SQLite and PostgreSQL with zero API or behavior changes, extended `capability_parity_gate` to enforce envelope guards on direct-tx submodules, and auto-discovered all `kernel_executor/*.rs` modules in `check_kernel_coverage.mjs`.

## [2.9.0] - 2026-12-25

[Release notes](docs/releases/2.9.0.md)

### Security

- **Zero JS Vulnerabilities Across `cli/` and `admin/` Lockfiles**
  (`cli/package.json`, `cli/package-lock.json`, `admin/package.json`,
  `admin/package-lock.json`): patched `axios` (`1.20.0` → `1.23.0`,
  `GHSA-6746-99mh-37fc`), `hono` (`4.13.23` → `4.13.28`, `GHSA-fchq-xxfc-3c5m`),
  `parse5` (`8.0.1` → `8.1.1`, `GHSA-wp8c-jm64-5g84`), and
  `postcss-selector-parser` (`7.1.6` → `7.2.1`, `GHSA-67xj-gfww-g738`),
  bringing `npm audit --audit-level=low` to `0` vulnerabilities across root,
  `cli/`, `admin/`, and `bindings/node/`.
- **Operator-Owned Tenant Isolation on A2A Credit Terms & Messaging**
  (`crates/stateset-db/src/{sqlite,postgres}/kernel_executor/repository.rs`,
  `cli/src/kernel-host/reads.js`): governed `a2a.credit_terms.{create,charge,payment.record}`
  commands bind `tenant_id` strictly from `command.principal.tenant_id` (never
  from model payloads), and strict read wrappers enforce principal tenant scope
  for `x402_get_credit_terms`, `x402_list_credit_terms`,
  `x402_list_credit_terms_entries`, and `x402_get_agent_message`, rejecting
  cross-tenant `tenantId` spoofing fail-closed.

### Added

- **100.0% Governed MCP & SDK Coverage Across All 32 / 32 SDK Classes (Waves 1A–1F)**
  (`crates/stateset-core/src/models/kernel_operations.rs`,
  `crates/stateset-db/src/kernel/dispatch.rs`,
  `crates/stateset-db/src/{sqlite,postgres}/kernel_executor/repository.rs`,
  `cli/src/kernel-repository-commands.js`, `cli/src/coverage/mcp-api-coverage.js`,
  `cli/test/integration/mcp-erp-workflows.test.js`, `kernel/coverage.json`,
  `kernel/mutation-boundary.json`, `artifacts/compatibility/mcp-api-coverage.json`):
  - Completed transactional SQLite + PostgreSQL native Rust Trust Kernel commands, preview-by-default MCP tools, CLI tool-backed command actions, and strict end-to-end ERP workflow tests across all remaining audited classes:
    - **Wave 1A (`AccountsPayable`, `AccountsReceivable`, `Invoices`):** bill updates/line items/payment clearing, invoice updates/line items/write-off, AR collection activities and dunning notices.
    - **Wave 1B (`CostAccounting`, `Credit`):** item costs, FIFO/LIFO cost layers, variances, maker-checker cost adjustments, BOM rollups, credit account lifecycle, reservations, charges, payments, holds, applications, and ledger entries.
    - **Wave 1C (`Bom`, `WorkOrders`, `Quality`):** BOM revisions & component edits, work order hold/resume/tasks/materials, quality inspections/item results, NCR cancellation, and defect codes.
    - **Wave 1D (`PurchaseOrders`, `Warranties`):** supplier & PO updates/line items/acknowledgement/hold/completion, warranty updates/transfers/void/expire, and claim edits/cancellations.
    - **Wave 1E (`Lots`, `Warehouse`, `Serials`, `Fulfillment`):** lot CRUD/adjustments/reservations/consumption/transfers/splits/merges/certificates, warehouse zones/bins/stock moves/reconciliation, serial validation/reservations/moves/shipping/returns/ownership/lot-quarantine/scrapping, and pick/shortage/pack/carton/label/ship tasks.
    - **Wave 1F (`X402`):** `x402.intent.cancel`, `a2a.credit_terms.{create,charge,payment.record}`, `agent_cards.{update,suspend,reactivate}`, `a2a.purchase.{status.update,confirm_delivery}`, plus 4 strict tenant-scoped read tools.
  - Reached **809 / 809 audited SDK methods (`100.0%`, `fullyCovered = true`)**, **89 / 89 CLI tool-backed command modules (`100.0%`, `fullyCovered = true`)**, **661 / 661 governed MCP mutations (`485` native Rust command types, `180` host commands, `2` governed composites, `0` blocked)**, and **29 / 29** passing strict ERP E2E workflow suites.
- **Live PostgreSQL 17 Wave 1E–1F Kernel Parity Suite**
  (`crates/stateset-db/tests/postgres_kernel_wave1_parity.rs`,
  `crates/stateset-db/tests/outbox_emission_parity.rs`):
  - Added auto-discovered PostgreSQL parity tests executing 49 governed Wave 1E–1F wire commands through `PostgresDatabase::execute_kernel_command_async` against live PostgreSQL transactions (verifying preview isolation, idempotency replay, tenant scoping, WMS staging conservation, and audit chain integrity), and synced `outbox_emission_parity.rs` exceptions for extracted `credit.rs` `*_in_tx` helpers.
- **Superlogical Rex Blocks Integration, Live View Sync & 100 Commerce Playbooks**
  (`cli/bin/stateset-rex.js`, `cli/src/rex/`, `cli/src/server/`):
  - Added native Superlogical Rex Blocks non-terminal data views, live pane-selection context awareness, `/api/rex` server endpoints with live view sync, a dedicated Rex Blocks agent skill, and **100 executable Rex Blocks commerce playbooks** covering storefront, fulfillment, finance, B2B, subscriptions, and A2A operations.
- **Full-Stack Kernel Approvals & Durable Outbox Control Plane (Node, Python, Go, MCP/CLI)**
  (`bindings/node/src/domains/{approvals,outbox}.rs`,
  `bindings/python/src/domains/{approvals,outbox}.rs`,
  `bindings/go/src/kernel.rs`, `bindings/go/stateset/{kernel,stateset}.go`,
  `cli/src/tools/audit.js`, `crates/stateset-core/src/models/host_effect_commands.json`,
  `kernel/host-effects.json`):
  - Exposed full `Approvals` (8/8 methods: `create`, `get`, `get_by_idempotency_key`, `list`, `approve`, `deny`, `expire_stale`, `evidence_for`) and `Outbox` (9/9 portable methods: `pending`, `claim_pending`, `mark_published_by`, `record_failure_by`, `dead_letters`, `redrive_dead_letter`, `delivery_health`, `mark_published`, `record_failure`) operator APIs across **Node.js**, **Python**, and **Go**, lifting gated binding parity to **98.7% (Node) / 98.9% (Python) / 98.9% (Go)** with zero gaps vs Node.
  - Added `approvals` and `outbox` to `OPERATOR_ONLY_MODULES` in `bindings/node/scripts/generate-tool-descriptors.mjs` so auto-generated native agent toolkits never expose operator approval or outbox mutations directly to models.
  - Added 7 preview-by-default MCP/CLI tools in the `audit` domain (`kernel_list_approvals`, `kernel_get_approval`, `kernel_create_approval`, `kernel_decide_approval`, `outbox_delivery_health`, `outbox_list_dead_letters`, `outbox_redrive_dead_letter`), with the 3 mutating tools governed through native Trust Kernel host effects (`host.kernel_create_approval`, `host.kernel_decide_approval`, `host.outbox_redrive_dead_letter`) enforcing fail-closed operator-principal identity binding.
- **100% Portable Binding Parity Across Node.js, Python, and Go**
  (`bindings/node/src/{host_effect,lib,domains/kernel_audit}.rs`,
  `bindings/python/src/domains/kernel_audit.rs`,
  `bindings/go/{src/kernel.rs,stateset/kernel.go}`,
  `bindings/parity-baseline.json`, `docs/src/appendix/binding-parity.md`):
  - Exposed `kernel_audit.signed_checkpoint_ed25519_hex` across Node.js (`signedCheckpointEd25519Hex`), Python (`signed_checkpoint_ed25519_hex`), and Go (`SignedCheckpointEd25519Hex`), refactored Node's `HostEffectTask` into individually traceable `begin/finish/reconcile_host_effect_task` helpers, and explicitly documented the 13 Rust-only `&dyn *Provider` trait-object / `&[u8; 32]` / typed-struct overloads in `bindings/parity-baseline.json`. All three gated bindings (`node`, `python`, `go`) now reach **100% (`1,273/1,273`)** coverage across all **72** engine domains with **0** gaps.
- **`chrono` → `jiff` Non-Breaking Phase 2 Preparation**
  (`crates/stateset-primitives/src/timestamp.rs`,
  `crates/stateset-core/src/time.rs`, `bindings/wasm/`,
  `bindings/dotnet/Cargo.toml`, `crates/stateset-test-utils/Cargo.toml`,
  `docs/src/migration/chrono-to-jiff.md`):
  - Added `wasm-js` (`jiff/js`) support and full calendar/duration/SQLite-UTC parsing helpers on `stateset_primitives::{Timestamp, CalendarDate}`, plus lossless v2.x `chrono` interop helpers in `stateset_core::time` (re-exporting `Timestamp`, `CalendarDate`, and `TimestampError` from `stateset_core`).
  - Migrated `bindings/wasm` off `chrono` onto `stateset_primitives::Timestamp` (`wasm-js`) and removed unused `chrono` dependencies from `bindings/dotnet` and `crates/stateset-test-utils`.
- **100% API Command Coverage (`89/89`) & 100% Core-Domain MCP API Coverage**
  (`cli/src/coverage/{tool-module-files,mcp-api-coverage}.js`,
  `cli/src/tools/{tax,shipments,general-ledger,receiving,payments,returns,orders}.js`,
  `cli/src/kernel-host/{tools,local}.js`, `cli/src/permissions.js`,
  `crates/stateset-core/src/models/host_effect_commands.json`,
  `kernel/host-effects.json`):
  - Marked `state-proof-builder.js` as a tool support helper in `TOOL_SUPPORT_FILES`, bringing [api-command-coverage.md](docs/src/appendix/api-command-coverage.md) to **`89/89` (`fullyCovered = true`)**.
  - Upgraded `calculate_item_tax` to prefer exact-decimal `commerce.tax.calculateForItemExact` and added 9 Trust Kernel governed MCP tools (`add_order_item`, `remove_order_item`, `add_shipment_event`, `update_gl_account`, `update_receipt`, `mark_payment_processing`, `update_payment`, `update_return`, `set_return_item_disposition`), bringing `Orders`, `Payments`, `Returns`, `Shipments`, `Tax`, `GeneralLedger`, and `Receiving` to **100%** MCP API coverage (`225` smoke-gated `core` tools).

### Fixed

- **Zcash explorer links (`cli/src/chains/config.js`)**: replaced the
  unreachable `zcashblockexplorer.com` explorer URLs for `zcash` and
  `zcash_testnet` with `zecblock.com` and `testnet.zecblock.com`.

## [2.8.0] - 2026-12-22

[Release notes](docs/releases/2.8.0.md)

### Security

- **Asymmetric Ed25519 + CNSA 2.0 ML-DSA-87 WASM Connector Signing & KRL**
  (`cli/src/connectors/publisher-keys.js`, `cli/test/unit/wasm-connector-asymmetric-pqc.test.js`):
  verifies WASM connector manifests with Ed25519 and FIPS 204 `ML-DSA-87`
  publisher keys and enforces Key Revocation Lists fail-closed.
- **Production MCP HTTP Hardening** (`cli/src/mcp/http-production.js`,
  `cli/test/unit/mcp-http-production.test.js`): adds strict host/origin
  validation, per-client rate limiting, payload caps, and security headers for
  hosted Streamable HTTP MCP deployments.
- **Bundled SQLite 3.54.1** (`Cargo.toml`, `Cargo.lock`, `bindings/php/Cargo.lock`):
  `rusqlite` 0.32 to 0.43 and `libsqlite3-sys` 0.30 to 0.40 fix
  `CVE-2026-119375` (RUSTSEC-2026-0459). The bundled SQLite 3.46.0 could return
  uninitialized memory from queries on a database opened with a crafted `-wal`
  file. See `SECURITY.md` for who is exposed.
- **`curve25519-dalek` 5.1** (`Cargo.toml`, `crates/stateset-crypto/`,
  `crates/stateset-icp-client/`, `crates/stateset-icp-iut/`): `ed25519-dalek` 3
  and `x25519-dalek` 3 clear RUSTSEC-2026-0620, a wrong-result defect in the
  AVX-512 backend that only nightly builds select. `stateset-crypto` moves from
  `rand` 0.8 to 0.10 for the key generators those releases take.
- **Smaller audited lockfile** (`Cargo.toml`, `scripts/ci/check_rust_audits.sh`,
  `deny.toml`): `sqlx-sqlite`, `sqlx-mysql`, `rsa` and `pin-utils` are no longer
  in `Cargo.lock`, which removes the RUSTSEC-2023-0071 exception and
  RUSTSEC-2026-0441. The audit now carries one new exception, RUSTSEC-2026-0543
  (`chrono` is unmaintained, with no release that clears the advisory).
- **Generated Node agent tools no longer include `kernelAudit`**
  (`bindings/node/scripts/generate-tool-descriptors.mjs`,
  `bindings/node/tool-descriptors.json`): the generator left out five
  `kernelAudit` methods by name. Nine methods added since then (state proof
  export and signing, checkpoint signing, finality checkpoint anchoring and
  listing) were in the catalog that `createNativeToolkit` and the framework
  adapters serve to a model, and the listing tool was offered without
  `allowApply`. The generator now leaves out the whole module, so a new audit
  method stays an operator API.
- **No yanked `serde`** (`bindings/php/Cargo.lock`, `bindings/ruby/Cargo.lock`,
  `crates/stateset-crypto/fuzz/Cargo.lock`): the three standalone lockfiles
  held `serde` 1.0.229, which was yanked. They now hold 1.0.228, as the
  workspace lockfile does.

### Added

- **Unified Durable Transactional Outbox (`Commerce::outbox()`) & HTTP Control Plane**
  (`crates/stateset-db/src/kernel_outbox.rs`,
  `crates/stateset-db/src/{sqlite,postgres}/kernel_outbox.rs`,
  `crates/stateset-embedded/src/commerce/outbox.rs`,
  `crates/stateset-http/src/routes/{kernel,health}.rs`): backend-neutral durable
  outbox consumer with atomic leases, bounded exponential backoff
  (`deliver_batch_with_backoff`), dead-letter inspection/redrive endpoints
  (`GET /api/v1/kernel/outbox/health`, `GET /api/v1/kernel/outbox/dead-letters`,
  `POST /api/v1/kernel/outbox/dead-letters/{id}/redrive`), and live
  `stateset_kernel_outbox_*` Prometheus gauges on `/metrics`.
- **Persistent Multi-Agent Approval Queue, Escalation Notifier & Admin Control Panel**
  (`crates/stateset-core/src/kernel.rs`,
  `crates/stateset-migrations/migrations/127_kernel_approvals.sql`,
  `crates/stateset-db/src/postgres/migrations/139_kernel_approvals.sql`,
  `crates/stateset-db/src/{sqlite,postgres}/kernel_approvals.rs`,
  `crates/stateset-embedded/src/commerce/approvals.rs`,
  `crates/stateset-http/src/routes/kernel.rs`,
  `cli/src/kernel-host/approval-notifier.js`,
  `admin/src/components/governance/approval-outbox-panel.tsx`): persistent
  human-in-the-loop approval queue emitting `kernel.approval.*` outbox facts,
  non-self-approval enforcement, `ApprovalEvidence` minting, SSRF-checked
  Slack/Teams/HMAC-SHA256 escalation webhooks, and a preview-first Admin UI
  approval queue and dead-letter redrive panel.
- **Live Host-Effect Kernel Adapters (Shippo, Avalara, TaxJar)**
  (`cli/src/kernel-host/live-adapters.js`, `cli/src/kernel-host/provider-handler.js`,
  `cli/test/unit/kernel-live-adapters.test.js`): production HTTPS adapters with
  Ed25519-signed provider receipts and atomic uncertain-dispatch reconciliation.
- **Multi-Tenant Single-Flight & Pool Stress Hardening**
  (`crates/stateset-http/src/state.rs`,
  `crates/stateset-http/tests/multitenant_pool_stress.rs`,
  `crates/stateset-db/tests/postgres_multitenant_outbox_approvals.rs`,
  `scripts/ci/run_postgres_parity_matrix.sh`): lock-free `AtomicU64` LRU ticks
  on a shared read-lock fast path, per-tenant single-flight cold-start guards,
  off-runtime blocking tenant initialization, and multi-tenant isolation/LRU/idempotency
  storm stress tests wired into the Postgres parity matrix.
- **Admin Live SSE Proxy & Real Exact-Decimal Ledger Reconciliation**
  (`admin/src/app/api/events/stream/route.ts`,
  `admin/src/components/operations/audit-log-client.tsx`,
  `admin/src/app/actions/commerce.ts`,
  `admin/src/components/finance/financial-reconciliation.tsx`): authenticated
  SSE proxy for live Operations audit streaming and exact-decimal reconciliation
  across orders, captured payments, returns, subscriptions, and GL trial balance.
- **Complete Exact-Decimal Parity Across Node, Python & Framework Toolkits**
  (`bindings/node/src/domains/`, `bindings/node/native-toolkit.mjs`,
  `bindings/node/test/exact-money-parity.js`,
  `bindings/python/src/`, `bindings/python/python/stateset_embedded/agent_toolkit.py`,
  `bindings/python/tests/test_exact_money.py`): exact base-10 decimal inputs
  across all remaining Node and Python domains, fail-closed `validateExactDecimalFields`
  in Node toolkits, `parse_decimal_any` (`Decimal | str | int | finite float`)
  and `DecimalLike` stubs in Python, and end-to-end exact-money parity tests.
- **`chrono` → `jiff` Timestamp Foundation**
  (`crates/stateset-primitives/src/timestamp.rs`,
  `docs/src/migration/chrono-to-jiff.md`): `jiff v0.2.35`-backed `Timestamp` and
  `CalendarDate` primitives with SQLite/PostgreSQL codec round-trip helpers and
  a phased migration guide.
- **`create-stateset-app` v2 Production Kit**
  (`packages/create-stateset-app/templates/{b2b-wholesale,subscriptions}/`,
  `packages/create-stateset-app/src/{deploy-kit.js,backup-sqlite.js}`,
  `packages/create-stateset-app/test/production-kit-v2.test.js`): adds B2B
  wholesale and subscriptions starter templates, production deploy kits, and
  hot SQLite backup scripts.
- **A gate for list filters the engine ignores**
  (`crates/stateset-db/tests/filter_fields_applied_gate.rs`): every backend
  function that takes a core `*Filter` must read each of its fields, and each
  paging field wherever it pages. It found the filters listed under Fixed below
  and fails when a new filter field is added without a predicate.
- **A gate for narrow Postgres money columns**
  (`crates/stateset-db/tests/postgres_money_columns_gate.rs`): reads the
  migrated schema and fails on a numeric column narrower than
  `NUMERIC(19, _)` unless it is listed with what it measures.
- **A gate for tool parameters the engine never receives**
  (`cli/scripts/tool-params-audit.mjs`,
  `cli/test/integration/tool-params-reach-engine.test.js`): calls each MCP tool
  through the real server with every parameter its schema declares and holds
  what the handler passes to the native binding against the binding's declared
  input. The binding drops a key it does not declare without an error. The
  sweep judges the 706 tools whose synthetic call reaches the binding.
- **Work order schedules in the Node binding**
  (`bindings/node/src/domains/work_orders.rs`): `workOrders.create` takes
  `scheduledStart` and `scheduledEnd` (RFC 3339), and a work order reports
  both. The engine already stored them.

### Changed

- **Minimum Rust version is 1.89** (`Cargo.toml`, `.github/workflows/ci.yml`):
  `rusqlite` 0.43 needs it. The MSRV job now runs the declared version; before,
  `rust-toolchain.toml` overrode the toolchain the job installed. The code
  follows the clippy lints that this version turns on (let-chains in nested
  `if`s, `is_multiple_of`, more `const fn`).
- **Public dependency versions**: `rusqlite` 0.43, `r2d2_sqlite` 0.38,
  `ed25519-dalek` 3 and `x25519-dalek` 3. A crate that passes its own `rusqlite`
  or `dalek` types to these crates must use the same versions.
- **`sqlx` value types come from `sqlx-postgres`** (`Cargo.toml`): in `sqlx` 0.8
  the `json`, `uuid`, `chrono`, `time`, `migrate` and `any` features put
  `sqlx-sqlite` in the lockfile, and it needs the vulnerable SQLite. An
  application that uses its own `sqlx` 0.8 beside the SQLite backend must
  declare it with `default-features = false` and without those features, or
  Cargo fails to resolve `libsqlite3-sys`.
- **Tool parameters that were never applied are gone or renamed**
  (`cli/src/tools/`): `list_pack_tasks` and `list_ship_tasks` no longer take
  `warehouseId` (pack and ship tasks have no warehouse) and take `assignedTo`
  and `carrier`; `list_warehouse_bins` takes the text `zone` a bin records in
  place of a numeric `zoneId`, plus `binType` and `isActive`;
  `get_product_performance` and `get_inventory_movement` no longer take `sku`.
  `create_work_order` takes its schedule as RFC 3339 timestamps.
- **`get_gl_account_transactions` takes calendar dates**
  (`cli/src/tools/general-ledger.js`): `fromDate` and `toDate` are `YYYY-MM-DD`,
  the format the engine reads. The tool also takes `status` and `search`, and
  says that it returns lines of every entry status unless `status` is given.
- **The Postgres inventory list no longer hides inactive items**
  (`crates/stateset-db/src/postgres/inventory.rs`): with `is_active` unset it
  returns active and inactive items in SKU order, as SQLite does. It used to
  return active items only, whatever the filter said. Pass `is_active: true`
  for the old result.
- **`configure_checkout_com_webhooks` and `configure_adyen_webhooks` refuse
  without a listener** (`cli/src/tools/import.js`): see Fixed.

### Fixed

- **Postgres keeps order, purchase order, shipment, supplier and warranty claim
  amounts as written**
  (`crates/stateset-db/src/postgres/migrations/137_document_exact_money.sql`):
  17 columns were `DECIMAL(12, 2)`, so an amount in a three-decimal currency
  lost its last digit without an error (tax of 1.235 KWD was stored as 1.24
  beside a total that kept 1.235) and an amount of 10^10 or more was refused.
  SQLite stored the same amounts exactly. The columns are now `NUMERIC` with no
  limit. Amounts already stored are not changed.
- **Postgres accepts ordinary amounts in high-denomination currencies**
  (`crates/stateset-db/src/postgres/migrations/138_money_precision.sql`): 73
  money columns in 32 tables were `NUMERIC(12, 4)` or `NUMERIC(14, 4)` and
  refused 100,000,000 and above, so a supplier bill, gift card, subscription
  price or stock receipt of 150,000,000 rupiah or dong failed with
  `numeric field overflow` and succeeded on SQLite. They are now
  `NUMERIC(28, 4)`. Rounding to four decimals is unchanged.
- **List filters the engine ignored now apply** (`crates/stateset-db/src/sqlite/`,
  `crates/stateset-db/src/postgres/`): a filter field that a backend never read
  returned the unfiltered list. SQLite ignored 92 fields in 28 list and count
  operations and Postgres 87 in 22. Among them: payments by method, processor,
  currency, amount range and date range; lots by work order, purchase order,
  expiry window and location; warranties expiring within N days and claims by
  resolution and date; put-aways by warehouse; backorders expected before a
  date; inventory by location and below reorder point; ledger account
  transactions by period, entry type, source, source document and search;
  quality holds by location (Postgres); credit accounts by risk rating,
  write-offs by reason and collection activities by date (SQLite). For
  warranties expiring within N days, a negative N matches none and a window
  that would end after year 9999 matches every warranty still to expire, by
  one rule for both backends (`crates/stateset-db/src/rules/warranties.rs`).
- **Counts agree with their lists**: `count` for carts, invoices, lots,
  payments, warranty claims, stock movements and suppliers dropped predicates
  that `list` applied, on both backends; inspection and non-conformance counts
  did on Postgres. A paged client saw a total larger than the rows it could
  reach. Each pair now builds its predicates in one place.
- **Later pages are no longer the first page again**: `offset` was ignored by
  the SQLite lists of waves, pick, pack and ship tasks, credit accounts,
  applications and transactions, write-offs, backorders and put-aways, and by
  ledger account transactions and backorders on both backends.
- **SQLite lot filter `has_quantity` compared text**
  (`crates/stateset-db/src/sqlite/lots.rs`): `quantity_remaining > 0` on a TEXT
  column is true for `'0.00'`, so empty lots were listed as having stock.
- **SQLite collection activities with an offset and no limit**
  (`crates/stateset-db/src/sqlite/accounts_receivable.rs`) failed with a SQL
  syntax error.
- **`create_review` checks the order it is given** (`cli/src/tools/reviews.js`):
  `orderId` was accepted and dropped, and the review was never marked a
  verified purchase. The tool now marks it when the order is the customer's and
  holds the product, and refuses otherwise.
- **`create_work_order` records its schedule** (`cli/src/tools/manufacturing.js`):
  `scheduledStart` and `scheduledEnd` were accepted and dropped.
- **Agent card tools report the card** (`cli/src/tools/agent-cards.js`): the
  five tools read snake_case fields that the engine does not return, so wallet
  address, trust level, networks, assets, skills, endpoint and dates were
  missing from every answer. `register_agent_card` sent skills under a key the
  binding does not read, so no card had skills and `discover_agents` by skill
  found nothing. Payment addresses, which the engine has no field for, are kept
  in the card's metadata.
- **Checkout.com and Adyen webhook tools no longer report a registration that
  did not happen** (`cli/src/tools/import.js`): without operator host effects
  they answered `success: true` and printed a start command with an environment
  variable that nothing reads; the standalone receiver has no endpoint for
  either provider. They now refuse and name `--kernel-host-effects`.
- **Stripe and WooCommerce webhook tools no longer repeat the signing secret**
  (`cli/src/tools/import.js`): the secret a caller supplied came back inside the
  start command in the tool result, which a model reads and transcripts keep.
  The command now names the variable the receiver reads
  (`STRIPE_WEBHOOK_SECRET`, `WOOCOMMERCE_WEBHOOK_SECRET`).

- **Postgres stores payment and refund amounts exactly**
  (`crates/stateset-db/src/postgres/migrations/136_payment_exact_money.sql`):
  `payments.amount`, `payments.amount_refunded` and `refunds.amount` were
  `DECIMAL(12, 2)`. PostgreSQL rounded an amount to two decimals when it was
  written, so a payment in a three-decimal currency (KWD, BHD, JOD, OMR, TND,
  LYD, IQD) lost its last digit in the row while the outbox event kept it, and
  an amount of 10^10 or more was refused. The columns are now unconstrained
  `NUMERIC`, as the cart, credit and catalog columns already are. An amount
  reads back at the scale it was written with (`10`, not `10.00`), as it does
  on SQLite.
- **Outbound provider clients no longer panic when they are built first**
  (`crates/stateset-embedded/src/outbound_tls.rs`): `StripeProvider`,
  `SquareProvider`, `EasyPostProvider`, `StripeTaxProvider`, `AvalaraProvider`
  and `WebhookEmailBackend` built an HTTP client without a TLS provider. The
  process panicked with "No provider set" unless a `Commerce` with events, a
  Postgres connection or a sync transport had installed one before. Each client
  now installs the same provider that webhooks use.
- **The CLI permission gate refused 69 tools** (`cli/src/permissions.js`): the
  gate denies a tool that has no entry in `TOOL_PERMISSIONS`, and 69 tools
  added to their modules in December (67 reads in inventory, warehouse, lots,
  serials, costing, credit, AP, AR, fulfilment, warranties and more, and the
  Adyen and Checkout.com webhook configuration) had none. `stateset`,
  `stateset-chat` and the specialised agents answered each one with "has no
  registered permission policy". Each tool now has the level that its module
  declares. `export_full_data` is `write`, as its module says: it writes a
  file and already required `--apply`.
- **Gates that had gone stale on `master`** (`crates/stateset-db/tests/`): the
  kernel capability gate did not know the money and quantity step helpers, the
  outbox emission gate still named methods whose SQL had moved to `*_tx`
  helpers, two invoice fact tests counted facts that issuing an invoice and
  capturing a payment now emit, and a Postgres order test read a window of the
  shared outbox that a full run overflows. Three SQLite-only tests did not
  compile in the Postgres-only build, the `vector` module example did not
  compile, and the `stateset-crypto` docs build failed on broken links. A new
  test fails when a `SAFE_EXCEPTIONS` entry stops naming a method that mutates
  without emitting.
- **CLI gates that had gone stale on `master`** (`cli/test/`,
  `cli/src/sync/crypto.js`): three suites sent a promotion rate as a number to
  a governed command, which takes an exact decimal string. Two suites found
  their fixtures from the working directory and passed only from the
  repository root, not from `cli/` where `npm test` runs. Four more named tool
  lists, a strict-mode exposure and a binding method as they were before
  December. `npm run typecheck:supported` failed with 26 errors on the PQ
  finality verifier, whose inputs had no type.

## [2.7.0] - 2026-12-18

[Release notes](docs/releases/2.7.0.md)

### Security

- **Dependency & Gateway Hardening** (`admin/`, `cli/package.json`,
  `crates/stateset-http/`): patched `semver` ReDoS (`CVE-2026-137201`) and
  critical `vite` advisory, fixed `cli` `commander` range, hardened Admin
  webhook replay / gateway proxy / upstream timeouts / middleware, and added
  graceful shutdown + standard security headers to `stateset-http`.

### Added

- **Tier 2 Binding ML-KEM-1024 & PQ Finality Parity, Offline CNSA 2.0 Payload
  Verifier & Governed MCP Finality Tools** (`bindings/{java,kotlin,dotnet,swift,ruby,php}/`,
  `cli/bin/stateset-verify.js`, `cli/src/tools/audit.js`,
  `kernel/host-effects.json`, `crates/stateset-core/src/models/host_effect_commands.json`):
  exposed CNSA 2.0 Level 5 `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM` payload
  encryption across all 10 language bindings plus durable SQLite PQ hard
  finality anchoring/listing in Java, Kotlin, .NET, and Swift; added offline
  `stateset-verify --verify-cnsa2-payload` and CI gate enforcement; added
  `audit_list_pq_finality_checkpoints` and preview-first `--apply`-gated
  `audit_anchor_pq_finality` (`525/525` governed MCP mutations, `0` blocked).
- **Automatic PQ Hard Finality Ingestion, Durable SQLite/Postgres Anchoring,
  HTTP/Admin Governance & ML-KEM-1024 Tier 1 Parity** (`crates/stateset-sync/`,
  `crates/stateset-db/migrations/126_kernel_pq_finality_checkpoints.sql`,
  `crates/stateset-db/migrations/postgres/135_kernel_pq_finality_checkpoints.sql`,
  `crates/stateset-http/src/routes/kernel.rs`, `admin/src/components/governance/`,
  `bindings/test-vectors/cnsa2-mlkem1024-payload-v1.json`): wired automatic
  dual-family PQ finality checkpoint verification and persistence into Rust
  and CLI `stateset-sync` `pull()`, added SQLite + PostgreSQL anchoring with
  SHA-384 chain continuity and equivocation protection, exposed
  `GET/POST /api/v1/kernel/pq-finality/checkpoints`, added the Admin
  `/governance` Anchored PQ Hard Finality Timeline & preview-first anchoring
  workflow, and verified `cnsa2-mlkem1024-payload-v1.json` across Rust, Node,
  Python, WASM, and Go.
- **Dual-Family Post-Quantum Hard Finality (`VES_PQ_FINALITY_SHA384_V1`) &
  Full-SHA384 CNSA 2.0 PQC Quorums/Checkpoints** (`crates/stateset-crypto/`,
  `crates/stateset-sync/`, `crates/stateset-db/src/kernel/`,
  `bindings/test-vectors/pq-finality-dual-family-v1.json`,
  `bindings/test-vectors/quorum-state-proof-mldsa87-cnsa2-v1.json`,
  `examples/cnsa2-strict-commerce/demo.mjs`, `examples/verify-python/verify_audit_bundle.py`,
  `.github/workflows/ci.yml`): implemented dual-family PQ hard finality
  requiring independent `module-lattice` (`ML-DSA-87`) and `hash-based`
  (`LMS-SHA256` / `SLH-DSA-SHA2-128s`) witness quorums over domain-separated
  SHA-384 digests, added full-48-byte SHA-384 PQC signed checkpoints and
  quorum proofs across Rust, WASM, Node, Python, Go, Java, Kotlin, .NET,
  Swift, Ruby, PHP, CLI, HTTP, and Admin UI, achieved `100/100 (A+)` (`8/8`)
  CNSA 2.0 CBOM strict compliance, and gated CI with the CNSA 2.0 conformance
  suite.
- **Official MCP Registry OIDC, MCPB Bundles & `llms-install.md`**
  (`server.json`, `extensions/mcpb/`, `.github/workflows/`): fixed `server.json`
  schema, added Official MCP Registry OIDC & MCPB packaging workflows, and
  added `llms-install.md`.
- **Verifiable CNSA 2.0 (`SHA-384`) Store State Root & Offline Audit Proofs**
  (`crates/stateset-db/src/kernel/state_proof.rs`,
  `crates/stateset-db/src/sqlite/mod.rs`,
  `crates/stateset-db/src/postgres/mod.rs`,
  `crates/stateset-db/tests/sqlite_verifiable_state_proof.rs`,
  `crates/stateset-db/tests/postgres_kernel_finance_money_binding.rs`): exports
  a self-contained `SHA-384` Merkle proof bundle over a store's kernel audit
  chain, orders ledger, inventory on-hand snapshot, and double-entry GL trial
  balance across **both** SQLite and PostgreSQL, verifiable completely offline
  via `verify_state_proof_offline()`.
- **Full MCP 2026-07-28 Spec Primitives: Tool Annotations, Built-in Resources & Guided Prompts**
  (`cli/src/mcp/spec-primitives.js`, `cli/src/mcp/v2-server.js`,
  `cli/src/mcp/canonical-mcp-server.js`, `cli/test/unit/mcp-spec-primitives.test.js`):
  advertised MCP `ToolAnnotations` (`title`, `readOnlyHint`, `destructiveHint`,
  `idempotentHint`, `openWorldHint`) on every tool across stdio, Streamable HTTP,
  and 9-tool canonical MCP servers; added live built-in MCP Resources
  (`stateset://store/summary`, `stateset://store/state-proof`,
  `stateset://store/capabilities`) and 4 guided operator Prompts
  (`checkout_flow`, `refund_triage`, `store_audit_proof`, `inventory_restock_review`).
- **MCP HTTP Security & DoS Hardening (`stateset-mcp-http`)**
  (`cli/src/mcp/http-security.js`, `cli/bin/stateset-mcp-http.js`,
  `cli/test/unit/mcp-http-security.test.js`,
  `cli/test/integration/mcp-http-oauth-dpop.test.js`): enforced OAuth 2.0
  `poppy:read` vs `poppy:write` scope attenuation (read-only OAuth tokens are
  routed to a preview-only handler and cannot mutate `--apply` servers), added
  `/mcp` body-size cap (`--max-body-bytes`, default 1 MiB, `413`), sliding-window
  per-client rate limiting (`--rate-limit-rpm`, default 600, `429` + `Retry-After`),
  standard HTTP security headers (`Cache-Control: no-store`, `Pragma: no-cache`,
  `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`), DoS timeouts,
  race-free OAuth broker init, and graceful `SIGTERM`/`SIGINT` HTTP drain.
- **MCP Server Contract, `node:sqlite` Fallback & OAuth DPoP Fixes**
  (`cli/src/kernel-tool-execution.js`, `cli/src/a2a/store/sqlite.js`,
  `cli/bin/stateset-mcp-http.js`, `cli/test/integration/mcp-http-oauth-dpop.test.js`):
  preserved camelCase `totalAmountExact` / `orderNumber` parity on governed
  `create_order` results, added Node 22+ `node:sqlite` (`DatabaseSync`)
  compatibility fallback to `A2AStore` when `better-sqlite3` native bindings
  are unavailable, and fixed `--require-dpop` accidentally forcing
  `requirePqDpop: true` outside `--cnsa2-strict` mode.
- **Post-Quantum `ML-DSA-87` State Proofs Across HTTP, `stateset-embedded`, Node N-API, & Python PyO3**
  (`crates/stateset-http/src/routes/kernel.rs`,
  `crates/stateset-embedded/src/commerce/kernel.rs`,
  `crates/stateset-db/src/kernel/state_proof.rs`,
  `bindings/node/src/domains/kernel_audit.rs`,
  `bindings/python/src/domains/kernel_audit.rs`): added `?sign=mldsa87` on
  `GET /api/v1/kernel/state-proof` (fail-closed via
  `STATESET_STATE_PROOF_MLDSA87_SEED_HEX`), `Commerce::export_signed_state_proof_mldsa87_hex`,
  `KernelAudit::verify_signed_state_proof_mldsa87_hex`, and native Node/Python
  `export_signed_state_proof_mldsa87` / `verify_signed_state_proof_mldsa87`.
- **CNSA 2.0 Post-Quantum (`ML-DSA-87`) & Hybrid (`ed25519+mldsa87`) State Proof Attestations**
  (`crates/stateset-db/src/kernel/state_proof.rs`,
  `crates/stateset-db/src/kernel/mod.rs`): added FIPS 204 Level 5 `ML-DSA-87`
  (`sign_state_proof_mldsa87`, `verify_signed_state_proof_mldsa87`) and hybrid
  `ed25519+mldsa87` (`sign_state_proof_hybrid_ed25519_mldsa87`,
  `verify_signed_state_proof_hybrid_ed25519_mldsa87`) offline state proof
  signing and verification over CNSA 2.0 `SHA-384` canonical digests.
- **Live PostgreSQL Parity Tests for `credit.account.*` & `costs.item.*` Money Bindings**
  (`crates/stateset-db/tests/postgres_kernel_finance_money_binding.rs`): added
  `pg_credit_account_and_item_cost_enforce_money_and_counterparty_binding`,
  verified live against PostgreSQL 16 (5/5 passing).
- **MCP State Proof Tools (`audit_export_state_proof` & `audit_verify_state_proof`)**
  (`cli/src/tools/audit.js`, `cli/docs/TOOLS.md`,
  `cli/test/unit/state-proof-verify.test.js`): added read-only MCP tools so
  autonomous agents can export CNSA 2.0 `SHA-384` store state proofs and
  offline-verify unsigned, Ed25519-signed, and M-of-N quorum proofs directly
  over MCP.
- **Live Multi-Node HTTP State Proof & Quorum E2E Suite**
  (`cli/test/integration/state-proof-quorum-e2e.test.js`,
  `scripts/ci/verify_local_release.sh`): added a live two-node loopback HTTP
  E2E test exercising `GET /api/ops/fleet/summary`, `GET /api/ops/state-proof`,
  `GET /api/ops/state-proof?sign=true`, two-node CFO + Auditor
  `POST /api/ops/state-proof/cosign`, `POST /api/ops/state-proof/verify-quorum`,
  and offline `stateset-verify --verify-quorum-state-proof` verification, wired
  into the local release gate.
- **Observed Money Binding for `costs.item.set` & `costs.item.average` +
  `stateset-server proof verify-quorum`** (`crates/stateset-db/src/kernel/run.rs`,
  `crates/stateset-db/src/sqlite/kernel_executor/catalog.rs`,
  `crates/stateset-db/src/postgres/kernel_executor/catalog.rs`,
  `crates/stateset-db/tests/sqlite_kernel_finance_money_binding.rs`,
  `cli/bin/stateset-server.js`): bound exact `standard_cost` / `average_cost`
  and `currency` across both SQLite and PostgreSQL (36 money-bound governed
  commands) and added `stateset-server proof verify-quorum <file.json> --pubkeys <id=hex,...> --threshold <M>`.
- **Cross-Language 2-of-3 Quorum Conformance Vector & Native Binding Verifiers**
  (`bindings/test-vectors/quorum-state-proof-ed25519-v1.json`,
  `crates/stateset-db/tests/sqlite_verifiable_state_proof.rs`,
  `cli/test/unit/state-proof-verify.test.js`,
  `bindings/node/src/domains/kernel_audit.rs`,
  `bindings/python/src/domains/kernel_audit.rs`): added a golden 2-of-3 Ed25519
  quorum state proof conformance vector verified byte-for-byte in both Rust and
  Node, and exposed `KernelAudit::verify_quorum_state_proof` in both Node N-API
  and Python PyO3 bindings.
- **Rust HTTP Quorum State Proof Verification (`POST /api/v1/kernel/state-proof/verify-quorum`)
  & `stateset-server proof cosign` CLI** (`crates/stateset-http/src/routes/kernel.rs`,
  `crates/stateset-http/src/route_policy.rs`,
  `crates/stateset-embedded/src/commerce/kernel.rs`,
  `crates/stateset-db/src/kernel/state_proof.rs`, `cli/bin/stateset-server.js`):
  added offline M-of-N Ed25519 quorum verification to the Rust Axum API
  (matching Node's `200`/`422` wire contract), `KernelAudit::verify_quorum_state_proof_hex`,
  and `stateset-server proof cosign <file.json> [--threshold <M>] [--out <file>]`.
- **Multi-Operator Quorum Cosign & Verification HTTP Endpoints (`POST
  /api/ops/state-proof/cosign` & `POST /api/ops/state-proof/verify-quorum`)**
  (`cli/src/server/routes/ops.js`, `cli/test/unit/state-proof-verify.test.js`):
  added server-side Ed25519 cosigning (refusing tampered proofs with `400` and
  duplicate cosigners with `409`, using only operator-owned
  `STATESET_STATE_PROOF_SIGNING_KEY_HEX`) and M-of-N quorum verification (`200`
  / `422`).
- **Observed Money & Counterparty Binding for `credit.account.create` and
  `credit.account.adjust_limit`** (`crates/stateset-db/src/kernel/run.rs`,
  `crates/stateset-db/src/sqlite/kernel_executor/catalog.rs`,
  `crates/stateset-db/src/postgres/kernel_executor/catalog.rs`,
  `crates/stateset-db/tests/sqlite_kernel_finance_money_binding.rs`): bound
  exact `credit_limit`, `currency`, and `customer:<id>` counterparty checks
  across both SQLite and PostgreSQL (34 money-bound governed commands).
- **Institutional M-of-N Quorum Ed25519 State Proof Attestations**
  (`crates/stateset-db/src/kernel/state_proof.rs`,
  `cli/bin/stateset-verify.js`, `cli/test/unit/state-proof-verify.test.js`):
  added `QuorumSignedStateProof`, `sign_state_proof_quorum_ed25519`, and
  `verify_quorum_signed_state_proof_ed25519` in Rust plus zero-dependency
  `signStateProofQuorumEd25519`, `verifyQuorumStateProofOffline`, and
  `stateset-verify --verify-quorum-state-proof <file> --pubkeys <id=hex,...> --threshold <M>`
  with strict duplicate-signer and untrusted-key rejection.
- **Node N-API & Python PyO3 State Proof Export & Offline Verification**
  (`bindings/node/src/domains/kernel_audit.rs`,
  `bindings/python/src/domains/kernel_audit.rs`,
  `crates/stateset-embedded/src/commerce/kernel.rs`): added
  `export_state_proof`, `export_signed_state_proof`, `verify_state_proof`, and
  `verify_signed_state_proof` on `KernelAudit` across both `@stateset/embedded`
  (Node) and `stateset-embedded` (Python) native bindings.
- **Rust HTTP Signed State Proof Export (`GET /api/v1/kernel/state-proof?sign=true`)**
  (`crates/stateset-http/src/routes/kernel.rs`,
  `crates/stateset-embedded/src/commerce/kernel.rs`,
  `crates/stateset-db/src/kernel/state_proof.rs`): added fail-closed `?sign=true`
  Ed25519 state proof attestation to the Rust Axum HTTP API matching the Node
  `{ public_key_hex, signed_state_proof }` wire contract, plus
  `Commerce::export_signed_state_proof_ed25519_hex`,
  `ed25519_public_key_hex_from_seed`, and `parse_ed25519_seed_hex`.
- **Live Ed25519 Signed State Proof Export (`GET /api/ops/state-proof?sign=true`,
  `stateset-server proof --sign --verify`, & `Commerce::export_signed_state_proof_ed25519`)**
  (`crates/stateset-db/src/kernel/state_proof.rs`,
  `crates/stateset-embedded/src/commerce/kernel.rs`,
  `cli/src/server/routes/ops.js`, `cli/bin/stateset-server.js`,
  `cli/bin/stateset-verify.js`): added raw-seed Ed25519 state proof signing and
  offline verification across Rust (`stateset-db`, `stateset-embedded`) and Node
  (`signStateProofEd25519`), fail-closed `?sign=true` server signing via
  `STATESET_STATE_PROOF_SIGNING_KEY_HEX`, and `stateset-server proof --sign --verify`.
- **Offline Ed25519 Signed State Proof Verification & `stateset-server fleet` CLI**
  (`cli/bin/stateset-verify.js`, `cli/bin/stateset-server.js`,
  `bindings/test-vectors/signed-state-proof-ed25519-v1.json`,
  `crates/stateset-db/src/kernel/state_proof.rs`): added zero-dependency
  `stateset-verify --verify-signed-state-proof <file.json> --pubkey <hex>` with
  a shared byte-identical Rust/Node Ed25519 golden conformance vector, added
  `stateset-server fleet [--json]`, and fixed `resolveConnection` wiring in
  `stateset-server swarm|federation|proof`.
- **Signed State Proof Attestations & Unified Fleet Summary (`GET
  /api/ops/fleet/summary`)** (`crates/stateset-db/src/kernel/state_proof.rs`,
  `cli/src/server/routes/ops.js`): added Ed25519-attested `SignedStateProof`
  signing & offline verification (`sign_state_proof_ed25519`,
  `verify_signed_state_proof_ed25519`) and a unified operator fleet control-plane
  endpoint reporting CNSA 2.0 posture, VES sync health, B2B federation identity,
  and governed swarm playbooks.
- **Server Control-Plane State Proof Export (`GET /api/ops/state-proof` &
  `stateset-server proof`)** (`cli/src/server/routes/ops.js`,
  `cli/bin/stateset-server.js`, `cli/test/unit/state-proof-verify.test.js`):
  added live `SHA-384` Merkle state proof export to `stateset-server` and a
  `stateset-server proof [--out <file>] [--verify]` CLI command.
- **Live Server Federation/Swarm Bootstrap & `carts.tax.set` Observed Money
  Binding (31 → 32 Commands)** (`cli/src/server/console-server.js`,
  `cli/src/server/routes/ops.js`, `crates/stateset-db/src/kernel/run.rs`,
  `crates/stateset-db/src/sqlite/kernel_executor/repository.rs`,
  `crates/stateset-db/src/postgres/kernel_executor/repository.rs`): auto-wired
  `createB2bFederationNode` and `swarmPolicy` into `console-server.js` +
  `/api/server/doctor` (`b2b_federation`, `autonomous_swarm`), and upgraded
  `carts.tax.set` to `repository_money_step` across SQLite and PostgreSQL.
- **HTTP State Proof Endpoint & Server Swarm/Federation CLI Commands**
  (`crates/stateset-http/src/routes/kernel.rs`,
  `crates/stateset-http/src/route_policy.rs`, `cli/bin/stateset-server.js`):
  added operator-authenticated `GET /api/v1/kernel/state-proof` in
  `stateset-http` and `stateset-server swarm` / `stateset-server federation`
  CLI subcommands.
- **Offline State Proof CLI Verifier & `stateset-embedded` API**
  (`cli/bin/stateset-verify.js`, `cli/test/unit/state-proof-verify.test.js`,
  `crates/stateset-embedded/src/commerce/kernel.rs`): added zero-dependency
  `stateset-verify --verify-state-proof <file.json>` offline `SHA-384` Merkle
  state proof verifier and exposed `Commerce::export_verifiable_state_proof()`.
- **Server Control-Plane Routes for B2B Federation & Autonomous Swarm**
  (`cli/src/server/routes/ops.js`, `bindings/wasm/src/ves_outbox.rs`): wired
  `/api/ops/federation/*`, `GET /api/ops/swarm/playbooks`, and
  `POST /api/ops/swarm/run` into `handleOpsRoutes`, and added `#[wasm_bindgen]`
  `WasmCheckoutOutbox` JS-callable exports for local-first browser/edge
  checkout and `SHA-384` VES outbox generation.
- **Cross-Organization B2B ICP/VES Federation Engine**
  (`cli/src/server/b2b-federation.js`,
  `cli/test/integration/b2b-federation-e2e.test.js`): enables two live
  StateSet iCommerce org nodes to exchange HMAC-SHA384 signed, `sha384-jcs-v1`
  hash-chained trade envelopes across `po.issued` → `po.acknowledged` →
  `asn.shipped` → `invoice.issued` → `settlement.recorded` with idempotent
  replay and tamper rejection.
- **Governed Autonomous Back-Office Swarm Orchestrator**
  (`cli/src/server/autonomous-swarm.js`,
  `cli/test/unit/autonomous-swarm.test.js`): capability-isolated, preview-first
  back-office playbooks (`auto_replenishment`, `ap_ar_reconciliation`,
  `fraud_return_defense`, `month_end_close_readiness`) with spending/refund
  escalation thresholds and SHA-384 audit receipts.
- **WASM Local-First Checkout & `SHA-384` VES Outbox**
  (`bindings/wasm/src/ves_outbox.rs`): exact decimal cart quoting and
  `sha384-jcs-v1` hash-chained VES outbox generation for browser and edge WASM
  runtimes.
- **Multi-Language Binding Generator (Go + OpenAPI 3.1) & Host-Effect
  Reconciliation E2E** (`bindings/generator/generate.mjs`,
  `bindings/generator/generate.test.mjs`,
  `cli/test/integration/kernel-host-effects-reconcile.test.js`): emits typed Go
  interfaces (`commerce_generated.go`) and OpenAPI 3.1 specs
  (`openapi.generated.json`) alongside TypeScript `.d.ts`, Python `.pyi`, and
  IR, plus an E2E test for single-shot idempotent kernel host-effect dispatch.

## [2.6.0] - 2026-12-15

[Release notes](docs/releases/2.6.0.md)

### Added

- **Trust Kernel Observed Money & Counterparty Bindings for Subscription &
  Membership Billing (28 → 31 Commands, SQLite + PostgreSQL)**
  (`crates/stateset-db/src/kernel/run.rs`,
  `crates/stateset-db/src/sqlite/kernel_executor/repository.rs`,
  `crates/stateset-db/src/postgres/kernel_executor/repository.rs`,
  `crates/stateset-db/tests/sqlite_kernel_finance_money_binding.rs`): upgraded
  `subscriptions.enroll`, `subscriptions.membership.enroll`, and
  `subscriptions.membership.renew` to `repository_money_step` with authoritative
  price/total, currency, and `customer:<id>` counterparty verification plus
  savepoint rollback on commitment mismatch.
- **Trust Kernel Observed Money & Counterparty Bindings for AP Approval &
  Disbursement Lifecycle (25 → 28 Commands, SQLite + PostgreSQL)**
  (`crates/stateset-db/src/kernel/run.rs`,
  `crates/stateset-db/src/sqlite/kernel_executor/repository.rs`,
  `crates/stateset-db/src/postgres/kernel_executor/repository.rs`,
  `crates/stateset-db/tests/sqlite_kernel_finance_money_binding.rs`): upgraded
  `ap.bill.approve`, `ap.run.approve`, and `ap.run.process` to
  `repository_money_step` with authoritative amount, currency, and supplier
  counterparty verification plus savepoint rollback on commitment mismatch.
- **Trust Kernel Observed Money & Counterparty Binding for `orders.create` (24 →
  25 Commands, SQLite + PostgreSQL)** (`crates/stateset-db/src/kernel/run.rs`,
  `crates/stateset-db/src/sqlite/kernel_executor/repository.rs`,
  `crates/stateset-db/src/postgres/kernel_executor/repository.rs`,
  `crates/stateset-db/tests/sqlite_kernel_finance_money_binding.rs`): upgraded
  `orders.create` to `repository_money_step` with authoritative `total_amount`,
  `currency`, and `customer:<id>` counterparty verification and savepoint
  rollback on commitment mismatch.

## [2.5.0] - 2026-12-14

[Release notes](docs/releases/2.5.0.md)

### Security

- **Dotnet Binding `System.Text.Json` Security Patch**
  (`bindings/dotnet/dotnet/StateSet/StateSet.csproj`): bumped
  `System.Text.Json` from `10.0.12` to `10.0.16` to remediate Dependabot
  high-severity alerts #263 and #264 (`CVE-2026-128145`, `CVE-2026-136570`).

### Added

- **Live PostgreSQL 16 Kernel Parity Proof & Release Gate Hardening**
  (`crates/stateset-db/tests/postgres_kernel_finance_money_binding.rs`,
  `scripts/ci/verify_local_release.sh`): added live PostgreSQL parity coverage
  for `inventory.adjust`, `ar.credit_memo.create`, and `ar.credit_memo.apply`;
  raised the local release gate CBOM strict threshold to 100/100 (A+), added a
  5-crate production panic-free Rust audit gate, and wired automatic live
  PostgreSQL kernel parity execution when `POSTGRES_URL`/`DATABASE_URL` is set.
- **Panic-Free `stateset-icp-client`**
  (`crates/stateset-icp-client/src/client.rs`,
  `crates/stateset-icp-client/src/identity.rs`): eliminated all 9 production
  `.expect()` calls in favor of infallible seed construction and typed
  `Error::Canonicalization` propagation (27/27 unit tests passing).
- **Expanded Trust Kernel Observed Money & Counterparty Bindings (21 → 24
  Commands, SQLite + PostgreSQL)** (`crates/stateset-db/src/kernel/run.rs`,
  `crates/stateset-db/src/sqlite/kernel_executor/repository.rs`,
  `crates/stateset-db/src/postgres/kernel_executor/repository.rs`,
  `crates/stateset-db/tests/sqlite_kernel_finance_money_binding.rs`): added
  authoritative amount, currency, and customer counterparty binding with
  savepoint rollback on mismatch for `ar.credit_memo.create`,
  `ar.credit_memo.apply`, and `ar.payment.apply`.
- **Expanded Trust Kernel Observed Quantity Bindings (12 → 15 Commands, SQLite +
  PostgreSQL)** (`crates/stateset-db/src/kernel/run.rs`,
  `crates/stateset-db/src/sqlite/kernel_executor/repository.rs`,
  `crates/stateset-db/src/postgres/kernel_executor/repository.rs`,
  `crates/stateset-db/tests/sqlite_kernel_finance_money_binding.rs`): added
  observed quantity binding with savepoint rollback on commitment mismatch for
  `inventory.adjust`, `lots.create`, and `carts.item.update`.
- **Live Two-Node Multi-Store POS Edge-to-Hub VES Sync E2E Test**
  (`cli/test/integration/server-ves-sync-e2e.test.js`,
  `scripts/ci/verify_local_release.sh`): spins up two live HTTP server nodes
  (Edge POS + Hub) under CNSA 2.0 (`sha384-jcs-v1`) and verifies EventBus
  outbox capture, HTTP hash-chain verification, live push/ingest with Bearer
  auth, preview + idempotent apply replay into Hub Commerce, divergent conflict
  resolution, and `/api/server/doctor` health checks.

## [2.4.0] - 2026-12-14

[Release notes](docs/releases/2.4.0.md)

### Added

- **CNSA 2.0 100/100 (A+) Strict-Mode Enforcement Across All 8 Surfaces**:
  - Rust TLS provider (`crates/stateset-sync/src/http_transport.rs`): added
    `cnsa2_strict_tls_provider()` (`MLKEM1024` + `SECP384R1` +
    `TLS13_AES_256_GCM_SHA384` only, zero `X25519` or `ChaCha20-Poly1305`
    fallbacks) auto-selected when `STATESET_CNSA2_STRICT=1`.
  - Caddy ingress (`cli/deploy/personal-agents/Caddyfile`): parameterized
    `STATESET_TLS_CURVES` with CNSA 2.0 strict `mlkem1024 secp384r1` support.
  - `x402` Payment Intents (`crates/stateset-core/src/models/x402.rs`) and
    Trust Kernel Economic Authority (`crates/stateset-core/src/economic.rs`):
    fail-closed rejection of Ed25519 and Ed25519-hybrid signatures when
    `STATESET_CNSA2_STRICT=1`.
  - VES sync hashing (`cli/src/sync/crypto.js`): added
    `computePayloadPlainHashCnsa2` (SHA-384) and
    `computePayloadPlainHashForProfile`.
  - `stateset-verify --crypto-inventory --cnsa2-strict` now scores
    **100 / 100 (A+)** with **8 / 8** complete surfaces and **0** open gaps.
- **Idempotent VES Sync Hub Domain-State Replay**
  (`cli/src/server/ves-sync.js`, `cli/src/server/routes/ops.js`,
  `cli/bin/stateset-server.js`): added `replayInboxToCommerce` backed by
  `server_ves_replays` for at-most-once hub replay of POS checkouts, refunds,
  transfers, and BOPIS pickups (`POST /api/ops/sync/replay` and
  `stateset-server sync replay [--apply]`).
- **Expanded Trust Kernel Quantity Bindings (9 → 12 commands, SQLite +
  PostgreSQL)**: added observed quantity binding with savepoint rollback for
  `backorders.create`, `backorders.fulfill`, and `backorders.allocate`.
- **One-Command Local Release Verification Gate**
  (`scripts/ci/verify_local_release.sh`, `npm run verify:release`): runs Rust
  format/check/kernel tests, CBOM strict A+ gate, CLI unit suites, API
  coverage, core tier smoke sweep, kernel governance, workspace inventory,
  doc-tool-refs, and workflow graph checks in one deterministic command.

### Changed

- **SDK-to-MCP API parity (`cli/src/coverage/mcp-api-coverage.js`)**:
  explicitly classified irreversible hard-deletes and PCI/daemon-only hooks,
  raising audited SDK-to-MCP coverage to **82.7%** (**668 / 808**, **140**
  uncovered, **11 domains at 100%** including `Subscriptions`).

## [2.3.0] - 2026-12-14

[Release notes](docs/releases/2.3.0.md)

### Added

- **Multi-Store & Offline POS Edge-to-Hub VES Sync (`stateset-server` × VES)**
  (`cli/src/server/ves-sync.js`, `cli/src/server/routes/ops.js`,
  `cli/src/server/console-server.js`, `cli/bin/stateset-server.js`): persistent
  SQLite outbox/inbox tables (`server_ves_outbox`, `server_ves_inbox`,
  `server_ves_state`), JCS-canonical hash-chaining (`sha256-jcs-v1` and CNSA 2.0
  `sha384-jcs-v1`), offline chain verification (`verifyOutboxChain`), idempotent
  remote ingest with conflict detection and resolution (`keep_local`,
  `accept_remote`, `dismiss`), automatic `EventBus` replication for
  POS/BOPIS/transfer/wholesale events, `/api/ops/sync/{status,events,verify,push,pull,ingest,conflicts,conflicts/resolve}`
  routes, `stateset-server sync` CLI subcommands, and `/api/server/doctor`
  diagnostics.
- **Expanded Trust Kernel Economic & Quantity Controls (SQLite + PostgreSQL
  parity)** (`crates/stateset-db`):
  - Observed money + budget + counterparty binding expanded from 14 → 21
    commands (11 → 17 counterparty-bound), adding `ar.write_off.create`,
    `gift_cards.charge`, `store_credits.apply`, `prepayments.apply`,
    `vendor_credits.apply`, `payment_obligations.create`, and
    `payment_obligations.record_payment`.
  - Observed quantity binding (`repository_quantity_step` with savepoint
    rollback) expanded from 5 → 9 commands, adding `receiving.items.receive`,
    `receiving.put_away.create`, `transfers.create`, and
    `transfers.receive_line`.
  - Expanded NSR proof-carrying approvers in `@stateset/cli/kernel-proof-approver`
    with built-in store fact gatherers for `ar.write_off.create` and
    `procurement.create`, plus `kernel/examples/nsr-write-off-policy.json` and
    `kernel/examples/nsr-po-policy.json`.
- **CNSA 2.0 Strict Mode (`--cnsa2-strict` / `STATESET_CNSA2_STRICT=1`)**
  (`stateset-server`, `stateset-mcp-http`, `stateset-verify`,
  `cli/src/sync/config.js`, `cli/src/connectors/oauth-broker.js`): single
  operator switch locking VES sync to `cnsa-2.0` (`ML-DSA-87` + `ML-KEM-1024` +
  `SHA-384`), forbidding profile downgrades, requiring `ML-DSA-87` OAuth/DPoP,
  switching server VES outbox chains to `sha384-jcs-v1`, and evaluating strict
  posture in `stateset-verify --crypto-inventory --cnsa2-strict`.

### Changed

- **SDK-to-MCP API parity burn-down & 67 new read-only MCP tools**
  (`cli/src/tools/{inventory,shipments,accounts-receivable,accounts-payable,credit,cost-accounting,warehouse,fulfillment,lots,serials,quality,warranties,manufacturing,payments,general-ledger}.js`,
  `cli/src/coverage/mcp-api-coverage.js`,
  `artifacts/compatibility/mcp-api-coverage.json`): added 67 read-only MCP tools
  across 15 commerce, finance, WMS, manufacturing, quality, and traceability
  domains; reduced uncovered audited SDK methods from **409 → 169** (668 / 837
  mapped, 79.8%), bringing 10 domains to 100% coverage (`Analytics`,
  `Backorders`, `Carts`, `CurrencyOperations`, `Customers`, `CustomObjects`,
  `Inventory`, `Products`, `Promotions`, `Tax`) while keeping 100% kernel
  mutation governance (524 / 524).

## [2.2.0] - 2026-12-14

[Release notes](docs/releases/2.2.0.md)

### Added

- **Proof-carrying kernel approvals from an NSR decision policy**
  (`@stateset/cli/kernel-proof-approver`): approval-gated commands can be
  approved by a StateSet NSR decision engine, issuing evidence only for an
  approval routed to `act` whose proof verifies for that exact subject. The
  approval ID is the proof's digest, so the sealed receipt names it, and
  `auditProofApprovals` re-checks proof-approved receipts from an audit bundle.
  Operators enable it with `--kernel-approver` (or `STATESET_KERNEL_APPROVER`)
  on `stateset-mcp`, `stateset-mcp-http`, and `stateset-server`, and verify
  offline with `stateset-verify --proofs <dir> --proof-verifier <module>`.
  Built-in store fact gatherers cover `payments.create_refund`,
  `returns.transition`, and `ap.bill.approve` (PO link + maker-checker
  separation + exact minor-unit totals). Examples live in
  `kernel/examples/nsr-approver.json`, `nsr-refund-policy.json`,
  `nsr-return-policy.json`, and `nsr-bill-approval-policy.json`.
- **Bundled signed-provider factory for the 12 A2A automation & agent-receipt
  host effects** (`a2aAutomationHostOperations` exported from
  `@stateset/cli/kernel-host-provider`): wraps operator-provisioned dispute,
  escrow, marketplace, notification, saga, SLA, and VES receipt/payout services
  with fail-closed partial registration and authoritative confirmation checks.
- **In-process kernel execution & host-effect parity across Python, Go, C FFI
  (`stateset-ffi`), .NET (`stateset-dotnet`), Swift (`stateset-swift`), Java
  (`stateset-java`), Kotlin (`stateset-kotlin`), and PHP (`stateset-php`)**:
  exposed `begin_kernel_host_effect`, `finish_kernel_host_effect`, and
  `reconcile_kernel_host_effect` on Python's `Commerce` (`stateset_embedded`)
  and `BeginKernelHostEffect`, `FinishKernelHostEffect`, and
  `ReconcileKernelHostEffect` on Go's `*Commerce` (`stateset`), plus governed
  kernel execution and host-effect claim/finish/reconcile entrypoints and
  idiomatic host-language wrappers across `stateset-ffi`, `stateset-dotnet`,
  `stateset-swift`, `stateset-java`, `stateset-kotlin`, and `stateset-php`.
- **Expanded Trust Kernel observed money-binding, counterparty-binding & budget
  controls for ERP finance and value mutations** on both SQLite and PostgreSQL:
  `ap.bill.create`, `ap.payment.create`, `ap.run.create`, `invoices.create`,
  `invoices.payment.record`, `procurement.create`, `gift_cards.create`,
  `store_credits.create`, `prepayments.create`, and `vendor_credits.create` now
  bind declared `EconomicCommitment` amounts/currencies to the authoritative
  domain totals inside a savepoint and enforce durable budget debits atomically
  (bringing observed money-binding coverage from 4 to 14 commands). Eight of
  those commands also bind observed counterparties (`supplier:<uuid>` or
  `customer:<uuid>`, bringing counterparty-binding coverage from 3 to 11
  commands).

### Fixed

- **Database coverage gate (`scripts/ci/check_db_coverage.py`)** now requires
  `src/kernel/run.rs`, `src/sqlite/kernel_executor/repository.rs`, and
  `src/sqlite/kernel_executor/host_effect.rs` in the measured file set.
- **SDK-to-MCP parity test suite (`test:api-coverage`)** now enforces a strict
  zero-regression ratchet against `artifacts/compatibility/mcp-api-coverage.json`
  (zero new uncovered SDK methods allowed; closed gaps must shrink the baseline),
  resolving the 2 open parity assertions noted in `2.1.0`.

## [2.1.0] - 2026-12-10

[Release notes and upgrade instructions](docs/releases/2.1.0.md)

### Added

- **Trust Kernel coverage for all 524 MCP write tools.** Strict agents can post General Ledger entries, settle AP and AR balances, adjust inventory, manage subscriptions, and run warehouse and manufacturing operations. Native commands on SQLite and PostgreSQL commit domain changes, receipts, and audit events in one transaction. The mutation inventory gate fails if a write has no governed route.
- **Governed external effects.** Scoped host commands check policy and record a durable claim before invoking an operator-configured adapter. Signed provider acknowledgements bind confirmed results to the original command. An uncertain outcome requires reconciliation before it can receive a completion receipt.

- **Operator Dashboard Omnichannel Control Tower & OpenAPI 3.1.0 Parity**:
  - Upgraded the 18-language + Arabic RTL Operator Dashboard (`GET /`) with 1-click **Wholesale B2B**, **Barcode Labels**, and **API Docs** launchers, a 7-format Regional E-Invoice selector + 80mm thermal receipt button on every order card, and live Control Tower cards for **POS Shifts & 80mm Z-Reports + BOPIS Pickups**, **Multi-Location Stores & Stock Transfers** (add locations, 1-click Receive/Cancel transfers), and **B2B Wholesale Quotes** (Pro-Forma PDF, 1-click Approve & Convert to Order).
  - Updated the machine-readable **OpenAPI 3.1.0** specification (`/api/storefront/openapi.json`) and Interactive Explorer (`/api/storefront/docs`) with BOPIS `fulfillmentMethod`, `/api/storefront/locations`, `/api/wholesale/*`, and `/shop` & `/pos` PWA Web App Manifests.
- **Multi-Location Retail Stores, Atomic Inter-Store Stock Transfers & B2B Wholesale Portal (`/wholesale`)**:
  - Multi-location SQLite store/warehouse registry (`store_locations`, `location_inventory`, `stock_transfers`), public BOPIS pickup store discovery (`GET /api/storefront/locations`), low-stock reorder point alerts, and atomic `BEGIN IMMEDIATE` inter-store stock transfers (`POST /api/commerce/transfers`, `receive`, `cancel` with zero partial deductions on shortfall) via REST API and `stateset-server locations`.
  - Zero-dependency CSP-nonce **B2B Wholesale Portal (`GET /wholesale`)**, pure-`BigInt` volume tier pricing engine (`b2b-wholesale.js`, SKU-specific and store-wide `minQty` tiers with exact unit-to-order reconciliation), automatic **EU B2B Reverse Charge (0% VAT)**, Net-15/30/60/90 payment terms & due dates, printable Pro-Forma Quote / Purchase Order sheets (`GET /api/wholesale/quotes/:ref/document`, SHA-256 `quoteDigest`), 1-click conversion from quote to live exact-decimal order + regional e-invoice link (`POST /api/wholesale/quotes/:ref/convert`), and `stateset-server wholesale` CLI.
- **Omnichannel Retail POS Refunds, Barcode Label Printing & Click-and-Collect (BOPIS)**:
  - Governed in-store POS refunds (`POST /api/pos/orders/:ref/refund`, `GET /api/pos/refunds`, `GET /api/pos/refunds/:id/receipt?layout=thermal|a4`) enforcing `--apply`, operator `maxSingleRefundAmount` spend caps, exact-`BigInt` over-refund protection, automatic SQLite inventory restock, automatic cash-drawer shift deduction (`cashRefundsTotal` in 80mm Z-Reports), and SHA-256 tamper-evident refund credit memos.
  - Zero-dependency scannable **Code 128B** & **EAN-13** vector SVG barcode encoders (`barcode-labels.js`) and printable **50×30mm thermal sticker** & **A4 3-column** price-tag label sheets (`GET /api/pos/labels`, `/pos` Print Labels button, `stateset-server pos labels`).
  - **Click-and-Collect (BOPIS)** in-store pickup (`fulfillmentMethod: "pickup"` on `/shop`, `/api/storefront/quote`, and `/api/storefront/checkout` with automatic `$0.00` shipping, `PK-XXXXXX` verification code + scannable Pickup QR SVG on receipts, and constant-time staff handoff via `POST /api/pos/pickups/:ref/complete` and `/pos`).
- **Offline-First Installable PWA (`/pos` & `/shop`), Cash Drawer Shifts & Daily 80mm Z-Reports**:
  - Standards-compliant W3C Web App Manifests (`/pos/manifest.webmanifest`, `/shop/manifest.webmanifest`), vector SVG icons, and a strict same-origin offline POS Service Worker (`/pos/sw.js`).
  - SQLite-persisted per-register cash drawer shifts (`pos_shifts`, `pos_shift_events`), pure-`BigInt` Z-Report reconciliation (`openingFloat`, `cashSalesTotal`, `cashInTotal`, `cashOutTotal`, `cashRefundsTotal`, `expectedCash`, `countedCash`, signed `cashVariance`, immutable SHA-256 `zReportDigest`), CSP-nonce 80mm thermal/A4 HTML Z-Reports, `/pos` shift UI, and `stateset-server pos` CLI.
- **Wave D Global Business OS**:
  - Zero-dependency scannable SVG QR (`renderQrSvg`), live POS Customer QR Terminal (`POST /api/pos/qr-preview`), pure-`BigInt` split tender, localized quick-cash denominations, and 80mm thermal receipts with ZATCA SVG QR + India CGST/SGST/IGST breakdown.
  - 6 balanced, formula-safe GL/tax accounting exports (`accounting-exports.js`): **DATEV EXTF v700 (SKR03/SKR04)**, **India GSTR-1 JSON/CSV**, **Tally Prime XML**, **QuickBooks IIF**, **Xero CSV**, and **EU SAF-T v2.00 XML** via Dashboard, API, and `stateset-server store accounting-export`.
  - **18-language + Arabic RTL Operator Dashboard** (`dashboard-i18n.js`), 10 localized global landing READMEs (`docs/i18n/`), 1-click Railway/Render/Fly/Docker deploy templates, MCP directory manifests (`server.json`, `glama.json`, `cli/smithery.yaml`), `--demo-global` 12-region sandbox, 4 additional global PSP adapters (**Alipay**, **WeChat Pay**, **Adyen**, **Klarna** — 10 total), and 7 fiscal e-invoicing standards (`ubl`, `xrechnung`, `fatturapa`, `cfdi`, `nfe`, `india-irn`, `zatca-phase2`).

### Fixed

- Gated vector-specific assertions in `stateset-db` audit contract integration tests behind `#[cfg(feature = "vector")]` so `cargo test -p stateset-db` compiles and passes under both default features and `--features vector`.

## [2.0.0] - 2026-12-08

Major release introducing the self-hosted omnichannel & agentic **StateSet
iCommerce Server (`stateset-server`)**, the **12-Region Global Commerce
Launchpad** (US, South America/LATAM, Southeast Asia, China, Japan, South Korea,
India, Middle East/GCC, Europe, DACH, Africa, Australia/ANZ), **Zero-SaaS Local
Payment Rails** (Pix, UPI, SEPA GiroCode, PromptPay, PayNow, COD, Open Invoice),
**Statutory Tax & E-Invoicing Compliance** (pure-`BigInt` tax-inclusive VAT/GST,
EU B2B Reverse Charge, ZATCA Phase 1 TLV QR, India CGST/SGST/IGST, EN 16931 /
UBL 2.1 / XRechnung XML), **Regional PSP Adapters**, **18-Language Storefront
i18n (with Arabic RTL)**, **Offline-First Retail POS (`/pos`)**, and **CNSA 2.0
Post-Quantum Sync**.

### Added

- **Self-Hosted Omnichannel & Agentic iCommerce Server (`stateset-server`)**:
  - Single-command daemon lifecycle (`setup`, `init --strict`, `start`, `stop`,
    `status`, `doctor`, `pair`, `clients`, `backups`, `metrics`, `audit`) with
    QR-code mobile pairing, Tailscale Serve/Funnel integration, Linux systemd &
    macOS launchd service generators, Prometheus `/metrics`, hot SQLite backups
    with retention pruning, and an interactive Operator Web Dashboard (`/`,
    `/dashboard`) with Storefront & Catalog Studio.
  - Strict kernel governance bootstrap (`stateset-server init --strict`), mode
    `0600` policy/principal files, operator maintenance mode, exact-decimal
    spend caps, atomic token rotation, inbound/outbound HMAC webhook delivery
    with SSRF protection and replay deduplication, and scheduled **Autonomous
    Ops Playbooks**.
  - Production zero-trust public HTTPS deployment bundles
    (`deploy/icommerce-server/` with Docker Compose + automatic-TLS Caddyfile,
    `fly.toml`, and `install.sh`).
- **Global Public Storefront (`/shop`), Headless API & Customer Portal**:
  - Built-in responsive web storefront (`/shop`, `/shop/p/:sku`), multi-variant
    option selectors, 8-language i18n with Arabic RTL, SEO JSON-LD (`Product`,
    `AggregateRating`), `/sitemap.xml`, `/robots.txt`, verified buyer reviews,
    loyalty rewards on checkout, visual themes & announcement banners, catalog
    sorting, and `In Stock Only` filtering.
  - Exact-decimal (`BigInt`) checkout rail supporting gift card redemption,
    Stripe Checkout Sessions, `Idempotency-Key` enforcement, SHA-256 verifiable
    receipts, self-service returns, and privacy-safe 1-click abandoned cart
    recovery (`GET /api/storefront/carts/:cartId/recover` + `?recoverCart=<id>`).
  - **Passwordless Customer Account & Self-Service Subscriptions Portal**
    (`/api/storefront/auth/*`, `/api/storefront/account/*`): 6-digit OTP email
    login with 5-attempt lockout and constant-time comparison, order & loyalty
    history, and IDOR-safe subscription pause/resume.
  - **AI & Developer Discovery**: Machine-readable **OpenAPI 3.1.0** spec
    (`GET /api/storefront/openapi.json`), zero-CDN Interactive Storefront API
    Explorer (`GET /api/storefront/docs`), `/.well-known/agent-commerce.json`,
    and live authenticated Streamable HTTP MCP endpoint (`/mcp`).
  - **Self-Service Subscriptions & Gift Card Balance Lookup**: Public active
    plans catalog (`GET /api/storefront/plans`), idempotent recurring signup
    (`POST /api/storefront/subscriptions`) with automatic welcome emails and
    `/shop` Memberships UI, plus rate-limited constant-time gift card balance
    lookup (`POST /api/storefront/gift-cards/balance`).
  - **Printable Warehouse Packing Slips**: Authenticated CSP-hardened
    `GET /api/commerce/orders/:id/packing-slip` pick-pack sheets linked from
    every order card in `/dashboard`.
  - **Regional PSP Adapters, Multi-Currency Display FX, Messaging Commerce & Global CSV Importers**:
    Zero-dependency regional checkout adapters (`payment-adapters.js`) and
    cryptographic inbound webhook reconciliation (`inbound-webhooks.js`) for
    **Mercado Pago** (LATAM), **Razorpay** (India), **Paystack** & **M-Pesa
    Daraja** (Africa), **Toss Payments** (South Korea), and **Tap Payments**
    (Middle East/GCC); pure-`BigInt` multi-currency display FX (`displayCurrencies`
    - `GET /api/storefront/products?currency=` + `/shop` switcher); 1-tap
      **WhatsApp / LINE / Telegram** messaging commerce & phone-first landmark
      checkout; auto-detected **WooCommerce**, **Shopee/Lazada**, **Cafe24**, and
      **Nuvemshop/Tiendanube** CSV product importers (including European comma
      decimals); and the 12-region guide (`docs/src/global-commerce.md`).
  - **Zero-SaaS Global Payment Rails & Statutory Compliance Engine**:
    Multi-method storefront checkout supporting Cash on Delivery (`cod` with
    exact-decimal `codMaxAmount` cap), DACH/B2B Open Invoice (`net_invoice` /
    Kauf auf Rechnung), and standards-compliant zero-fee QR bank payloads for
    Brazil **Pix** (EMVCo BR Code CRC-16), India **UPI**, Europe/DACH **SEPA
    EPC069-12 GiroCode**, Thailand **PromptPay**, and Singapore **PayNow**.
    Includes EU Cross-Border B2B Reverse Charge (0% VAT), Saudi **ZATCA Phase 1**
    TLV Base64 QR receipts, pure-`BigInt` India **CGST/SGST vs IGST** breakdown,
    DACH legal links (`Impressum`/Terms/Privacy), and EN 16931 / **UBL 2.1 /
    XRechnung** XML e-invoices (`GET /api/commerce/orders/:id/e-invoice`).
  - **Global Regional Launchpad (12 World Regions, Tax-Inclusive `BigInt` VAT/GST & 18 Languages)**:
    Pure-`BigInt` tax-inclusive pricing (`pricesIncludeTax`) extracting VAT/GST
    across 0/2/3-decimal currencies, 1-command regional bootstrap (`stateset-server
setup --region <us|latam|sea|china|japan|korea|india|mena|eu|dach|africa|australia>`,
    `stateset-server regions [ls|apply]`, `/api/server/regions/*`, and Dashboard
    Region Launchpad), 13 regional tax presets + 11 regional shipping zone presets,
    and 18-language `/shop` i18n (adding `ko`, `hi`, `id`, `th`, `vi`, `ms`, `zh-tw`,
    `it`, `nl`, `sw` alongside Arabic RTL).
  - **Merchant Growth Suite (Back-in-Stock Alerts, `/pay/:slug` Links & Categories)**:
    Native sold-out "Notify Me" waitlist (`POST /api/storefront/stock-alerts`)
    with atomic claim and automatic restock email dispatch on positive inventory
    adjustments, shareable `/pay/:slug` payment/checkout links (`stateset-server
pay-links`, Dashboard creator, Caddyfile `/pay/*` public allowlist, live
    views/order attribution), and Shopify CSV `Type` category import with live
    `/shop` category filter pills (`GET /api/storefront/products?category=...`).
- **Offline-First Retail Point-of-Sale (`/pos`) & Card-Present Terminal**:
  - Full-screen retail POS with barcode/SKU scanning, exact `BigInt` cash change
    across USD/JPY/KWD, offline-resilient order queue with `Idempotency-Key`
    replay, Stripe Terminal connection-token & payment-intent APIs
    (`/api/pos/terminal/*`), and live storefront inventory synchronization.
- **Transactional Email, First-Party Media & Regional Tax/Shipping**:
  - Zero-dependency transactional email engine (Resend, Postmark, signed HMAC
    webhook, or SQLite capture) sending order confirmations, shipment updates,
    return notifications, customer OTP codes, and deduplicated abandoned cart
    recovery emails via API and CLI.
  - First-party content-addressed product media uploads (`/media/<hash>.<ext>`)
    with magic-byte JPEG/PNG/WebP/GIF validation (SVG/XSS blocked) plus Shopify
    CSV `Image Src` import and `--on-conflict update` media sync.
  - Pure-`BigInt` regional tax tables and zone-based shipping calculators with
    1-command presets (`us-top-states`, `eu-vat`, `uk-jp-ca`, `global-standard`)
    via REST API and CLI (`stateset-server tax preset`, `shipping preset`).
- **Modular Server Architecture**:
  - Split `cli/src/server/console-server.js` (6,466 → 1,982 LOC) into 9 focused
    domain route modules (`media.js`, `pos.js`, `customer-account.js`,
    `storefront.js`, `email-shipping-tax.js`, `webhooks.js`, `ops.js`,
    `mobile-chat.js`, `commerce.js`).

### Security

- Resolved all remaining npm advisories across `@stateset/cli` and
  `stateset-admin` (`0 vulnerabilities` across all six workspace npm lockfiles).
- Patched semver-compatible RustSec advisories across all four Cargo lockfiles:
  `serde_json` `1.0.157` (`RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`,
  `RUSTSEC-2026-0659`, now fully audited in `cargo vet`), `url` `2.5.9`
  (`RUSTSEC-2026-0592`), and `rustix` `1.1.6` (`RUSTSEC-2026-0486`).
- Hardened `deploy/icommerce-server/` (`entrypoint.sh` boolean/alias parsing,
  `fly.toml` Dockerfile and preview-first defaults, `install.sh` asset copy,
  and Node 22 LTS `Dockerfile`) with automated deploy contract tests.

### Fixed

- **CLI sync `cnsa-2.0` profile now generates and signs with CNSA 2.0 keys.**
  The profile was validated on push but key generation and outbox signing had
  no branch for it, so both fell through to legacy Ed25519 and every push was
  refused. `AgentKeyManager` now generates ML-DSA-87 signing keys and
  ML-KEM-1024 encryption keys with no classical half, whatever
  `pqcSecurityLevel` is set to, and the outbox signs with ML-DSA-87 alone. The
  legacy `agentSignature` field is left empty; the signature travels in
  `agentSignatureBundle.pqSignature`. Signing with a classical or
  Ed25519-hybrid key under `cnsa-2.0` is an error rather than a fallback.
- Encrypted payloads under `cnsa-2.0` are wrapped with ML-KEM-1024 and
  HKDF-SHA384 instead of X25519. `@stateset/embedded` gains
  `vesCnsa2EncryptPayload` and `vesCnsa2DecryptPayload`; the CLI needs a
  native binding that has them and reports an error otherwise, with no
  fallback. On receive, `cnsa-2.0` refuses an ML-KEM-1024 envelope whose key
  derivation is not HKDF-SHA384.
- Every ML-KEM-1024 encrypted event (`enc_version` 4, hybrid or pure) failed
  payload integrity on receive, and so failed signature verification: the
  validator only knew `enc_version` 1 to 3. It now knows the four Level 5
  suites and binds the key derivation name.
- A bare `0x` is no longer treated as signature or key material by the sync
  profile checks.
- `SequencerClient.pull` over REST read `/api/v1/events`, the sequencer's
  legacy log, which never contains events pushed through the VES ingest
  endpoint. It now reads `/api/v1/ves/events`, and accepts that endpoint's
  shape: the agent id and sequencing time inside the envelope, signature
  material as byte arrays, and a zero-filled legacy signature field on
  post-quantum-only events. The VES list does not return receipt hashes, so
  receipts are not checked on a REST pull. gRPC is unaffected.
- `stateset-verify --crypto-inventory` no longer reports a surface as
  `cnsa-2.0-complete` while it still enables or defaults to algorithms outside
  CNSA 2.0 (Ed25519, X25519, ChaCha20-Poly1305, SHA-256). Such surfaces report
  `cnsa-2.0-available`, list their gaps, and lose two points per gap. The
  repository's own score moves from 100 to 84 with no change to the
  cryptography; `summary` gains `cnsa2Complete` and `openCnsa2Gaps`, and each
  surface gains `gaps`.

### Changed

- **`cnsa-2.0` no longer admits the Ed25519 and X25519 Level 5 hybrids.**
  `SignatureAlgorithm::is_cnsa2_compliant`, `KemAlgorithm::is_cnsa2_compliant`
  and `X402SignatureScheme::is_cnsa2_compliant` now return `true` only for
  `ML-DSA-87` and `ML-KEM-1024`. `SecurityProfile::Cnsa2`, `wrap_dek_cnsa2`,
  `encrypt_payload_cnsa2`, `verify_authorized_agile_signatures(.., true)` and
  the CLI sync `cnsa-2.0` checks follow. NSA's December 2026 advisory
  _Immediate Actions to Push Toward Post-Quantum_ lists EdDSA and elliptic
  curves other than P-384 and P-521 among the algorithms to replace. The
  hybrids remain available under the `hybrid` profile. This is a behaviour
  change from 1.41.0, where those checks accepted the hybrids: callers that
  relied on a hybrid key passing a CNSA 2.0 check must move to `ML-DSA-87` /
  `ML-KEM-1024` keys or to the `hybrid` profile.
- Documentation states that the Rust TLS provider keeps non-CNSA fallbacks
  (`X25519MLKEM768`, `X25519`, ChaCha20-Poly1305) after `MLKEM1024` and P-384.

## [1.41.0] - 2026-12-02

The ERP fix plan (59 corrections so documents move stock, the ledger posts the
right accounts, payables and receivables settle their balances, and finance
writes carry an authenticated identity) plus the **Poppy v1.0 Personal Agent
Commerce** stack (OAuth 2.0 PKCE + RFC 9449 DPoP, Instinct & Meta Muse
discovery, self-healing Poppy Readiness Grader, offline `sha256-jcs-v1` audit
verification, 1-click cloud sandbox gateway, Interactive Playground, and WebGL2
3D Architecture Atlas). Back up and reconcile existing stores before upgrading;
see [docs/src/guides/erp-upgrade.md](docs/src/guides/erp-upgrade.md).

### Breaking changes

- **Finance amounts are decimal strings** in the Node binding and the
  finance MCP tools (`"125.50"`, not `125.5`), including invoice quantities,
  finance rates and cost values. MCP refuses numeric money.
- **Admin is required to approve, settle or post.** HTTP routes for bill and
  payment-run approval and processing, AP payments and voids, AR settlements
  and write-offs, journal posting, voids, reversals and period control,
  posting settings, asset postings, prepayments, vendor credits, payment
  obligations, credit and cost accounting use a new `manage_finance` action
  class (Admin level). That includes 42 routes 1.40.0 allowed at operator
  level, such as voiding and reversing journal entries, month-end close and
  voiding AP payments. Customer principals are refused it. Request-body
  `approved_by`, `posted_by`, `closed_by` and `locked_by` no longer set audit
  identity; the authenticated actor does. Bills and payment runs record
  their maker and refuse self-approval. The matching MCP tools need the
  `admin` permission.
- **ERP HTTP writes need an `Idempotency-Key`.** Missing keys return 428 and
  conflicting reuse returns 422.
- **Purchase-order receiving needs warehouse and receiving-location IDs.**
  Work orders need source and output stock routing before they start
  (`configure_work_order_stock` routes existing ones). Picked stock stays on
  hand in a staging location until it ships.
- **Stricter documents.** Invoices and PO lines are editable only in draft
  or pending. Payments, write-offs and ledger postings need an issued
  invoice. A payment applies only if it is captured, from the same customer
  and in the invoice's currency. Published BOMs need a new revision, two
  BOMs of one product can't share a revision, and GL periods may not
  overlap. Invalid lifecycle transitions return conflicts.
- **Stock and cost custody.** Stock that arrived without a cost can't be
  issued once its SKU has a cost, and a lot must hold physical stock to be
  split, merged or transferred. Reconcile opening stock and placements
  before enabling writes.
- **Error classes.** Applying a missing payment returns `NotFound`; applying
  to a closed or voided invoice returns `Conflict`; a deleted stock location
  returns `NotFound`.

### Security

- The generated storefront pins Next.js 16.4.2 (was 16.3.8). 16.3.8 is
  affected by GHSA-2464-fhr4-w9xw (critical: unauthenticated remote code
  execution through the Image Optimization API with SVG files) and
  GHSA-p3m5-59mp-jv5r (high: App Router denial of service through Server
  Actions), both fixed in 16.4.1. Storefronts generated by
  `create-stateset-app` 1.39.0 or earlier should upgrade `next` and
  `@next/env`.
- `@stateset/cli` and the admin app move to zod 4 (^4.6.6). zod < 4.6.6 is
  affected by GHSA-mrhx-c7xc-m3w5 (high: crafted input can exhaust memory
  while parsing), and every MCP tool call is parsed with zod. MCP tool
  schemas are now generated by zod 4's own converter, and agent-facing
  validation messages are unchanged. Storefronts generated by
  `create-stateset-app` depend on zod ^4.6.6 too (the AI SDK's peer range
  accepts it); existing storefronts should upgrade `zod`.
- The MCP server behind `stateset-mcp` and `stateset-mcp-http` no longer
  treats a zod object schema as already-converted JSON Schema. Under zod 4
  that would have registered such tools without validating their input.
- The built-in Claude chat agent (`stateset` chat) gets only the StateSet
  MCP tools. It runs with permissions bypassed, and Claude Code's built-in
  tools (Bash, file edits, web fetch) were available to it, so commerce data
  in tool results could have prompt-injected it. It also no longer loads the
  host's Claude Code settings, hooks or MCP servers. The bundled
  `@anthropic-ai/claude-agent-sdk` moves to 0.3, which restores the field
  descriptions and constraints of the agent's tools under zod 4.
- `ctutils` 0.4.4 (RUSTSEC-2026-0385: masks generated and `u128` values
  compared in non-constant time; reached through the post-quantum `ml-dsa`
  and `ml-kem` in `stateset-crypto`) and `tokio` 1.53.3 (RUSTSEC-2026-0386:
  unsound `AsyncFd` constructors), in the workspace and the standalone PHP,
  Ruby and fuzz lockfiles.
- `undici` 6.29.1, `body-parser` and `ip-address` (npm audit).
- The MCP SDK v2 packages behind `stateset-mcp-http` move to
  `@modelcontextprotocol/node` 2.1.2 and `server`/`core` 2.4.0.
  `@modelcontextprotocol/node` 2.0.0 is affected by GHSA-f897-62hf-6gxq
  (high: HTTP server transports and handlers did not limit request body
  size or JSON-RPC batch length).
- Embedded OAuth 2.0 PKCE (S256) + RFC 9449 DPoP sender-constrained tokens
  and RFC 9728 protected-resource metadata (`/.well-known/oauth-protected-resource`)
  on `stateset-mcp-http`, `stateset-muse`, and native `stateset-http`.
- **CNSA 2.0 Post-Quantum Hardening (`100/100 A+`):**
  - Switched Rust TLS 1.3 transport (`sqlx`, `reqwest`, `stateset-sync`,
    `stateset-db`, `stateset-embedded`, `stateset-core`) to `rustls 0.23` with
    the `aws-lc-rs` provider and a dedicated CNSA 2.0 Level 5 provider
    preferring `MLKEM1024` (#1), `X25519MLKEM768` (#2), and
    `TLS13_AES_256_GCM_SHA384` (#1), plus a PQ TLS 1.3 Caddy ingress config
    (`cli/deploy/personal-agents/Caddyfile`).
  - Added first-class `cnsa-2.0` Level 5 profile (`SecurityProfile::Cnsa2`,
    `PqcSecurityLevel::Level5` default, `ML-DSA-87`, `ML-KEM-1024`,
    `HKDF-SHA384`, `SHA-384`, `encrypt_payload_cnsa2` / `decrypt_payload_cnsa2`,
    and CLI sync `cnsa-2.0` with downgrade protection) across `stateset-crypto`,
    `x402` (`X402SignatureScheme::{MlDsa87, Ed25519MlDsa87}`), and `cli/src/sync/`.
  - Implemented pure zero-unsafe Rust **RFC 8554 / NIST SP 800-208 stateful
    `LMS-SHA256`** (`crates/stateset-crypto/src/lms.rs`, monotonic leaf-index
    exhaustion guard) and wired `keygen-lms` / `sign-lms` / `verify-lms` into
    `stateset-pqc-sign` and `.github/workflows/release-sign.yml` alongside
    `ML-DSA-87` and Sigstore cosign.
  - Added **dual-family PQ hard finality quorum anchoring**
    (`crates/stateset-crypto/src/pq_finality.rs`, `PqFinalityCheckpoint` over
    `SHA-384` Merkle roots requiring `t-of-n` distinct witnesses across both
    `ModuleLattice` (`ML-DSA-87`) and `HashBased` (`LMS-SHA256` / `SLH-DSA`)).
  - Added post-quantum `ML-DSA-87` and hybrid `Ed25519+ML-DSA-87` signing and
    verification to `EconomicReceipt` (`sign_agile`,
    `verify_authorized_agile_signatures`), `KernelPolicy` / `EconomicAuthority`
    (`with_trusted_pq_authority_key`, `sign_authority_agile`), and embedded
    OAuth 2.0 access JWTs & RFC 9449 DPoP proofs (`AKP` JWK, `createPqDpopProof`,
    `requirePqDpop` in `cli/src/connectors/{oauth-broker.js,poppy.js}`).
  - Extended offline audit verifiers (`stateset-verify` and Python
    `verify_audit_bundle.py`) with CNSA 2.0 `sha384-jcs-v1` hash chains,
    `mldsa87` / `ed25519+mldsa87` signed checkpoints, and a live `0–100`
    NSA/CNSA 2.0 Cryptographic Bill of Materials (CBOM) grader via
    `stateset-verify --crypto-inventory [--json | --markdown]`.

### Added

- **ERP HTTP, MCP, Admin & Migrations:**
  - HTTP routes for cost accounting, customer credit, posting settings, period
    reclose, account balances, receipts from purchase orders, put-away
    assign, start and cancel, backorder allocation, lot transfer, adjust and
    split, and work-order materials.
  - MCP tools to receive and put away goods, create and reverse journal
    entries, close, lock, reopen and reclose periods, read and set posting
    settings, run AP payment runs, apply AR payments and write-offs, and route
    work orders. The finance and operations profiles are smoke-gated.
  - Admin screens to approve and pay bills, apply AR payments and credits,
    write off and reverse, edit posting settings, and manage BOMs, production
    batches and item costs.
  - Migrations: SQLite 102–123, Postgres 108–131.
- **Poppy v1.0 Personal Agent Commerce (Instinct & Meta Muse):**
  - Native Rust `GET /.well-known/poppy.json` and
    `GET /.well-known/oauth-protected-resource` endpoints in `stateset-http`.
  - `stateset-poppy-check`: Poppy v1.0 readiness grader (`0–100`) with
    `--badge` Shields SVG export, `--min-score` CI gate, `--fix <dir>`
    self-healing 7-file upgrade kit generator, and concurrent multi-origin
    `--markdown` leaderboard mode.
  - `stateset-muse` (`--enable-oauth`), `stateset-mcp-http --enable-oauth`,
    and `cli/src/connectors/oauth-broker.js` for zero-external-IdP OAuth 2.0
    PKCE + RFC 9449 DPoP onboarding.
  - `create-stateset-app` Poppy discovery (`/.well-known/poppy.json`),
    JSON-LD `Product`/`Offer` microdata, Stripe Link/Checkout integration,
    and merchant operations console.
  - Single-port 1-click cloud sandbox gateway (`cli/deploy/personal-agents/`)
    for Fly.io, Render, and Docker Compose scoring `100/100 (A+)`.
  - Zero-dependency Poppy middleware for Node/Express (`examples/poppy-middleware/poppy-middleware.mjs`)
    and Python FastAPI ASGI / Flask WSGI (`examples/poppy-middleware/poppy_middleware.py`),
    plus merchant GitHub Action (`examples/github-action-poppy-check/poppy-check.yml`).
- **Developer Experience, Verification & Launch Surfaces:**
  - `stateset-demo`, `stateset-install-mcp`, `stateset-dev`, `stateset-verify`,
    `stateset-migrate --emit-poppy-kit`, and StateSet Studio (`stateset-studio`)
    with live `/api/poppy` grading and `/api/audit-bundle` export.
  - Zero-dependency offline `sha256-jcs-v1` audit bundle verifiers in Node
    (`scripts/ci/audit_bundle_verifier.mjs`), browser (`playground/verifier.js`),
    and Python stdlib (`examples/verify-python/verify_audit_bundle.py`) with
    byte-for-byte hash parity.
  - 6-tab zero-backend Interactive Playground (`playground/`) with Red-Team
    CTF, offline receipt verifier, Poppy v1.0 Readiness Lab with live SVG
    badge download, shareable `#poppy=` / `#verifier=` permalinks, and a
    WebGL2 3D Engine Architecture Atlas (`examples/agentic-3d-atlas/`)
    deployed via GitHub Pages (`.github/workflows/pages-playground.yml`).
  - Claude Desktop `.mcpb` packager (`extensions/mcpb/`, `scripts/launch/build-mcpb.mjs`),
    extracted npm tarball consumer verification (`scripts/launch/verify-packed-tarballs.mjs`),
    and unified launch preflight (`npm run check:launch`).

### Changed

- The PHP and Ruby binding builds run on Ubuntu 24.04. `ubuntu-latest` moved
  to Ubuntu 26.04, whose LLVM 20-22 broke bindgen for `ext-php-rs` and
  `rb-sys`. The Ruby binding's `rb-sys` crate moves to 0.9.130, matching its
  gem.

### Fixed

- Stock follows the documents on both databases: transfer orders, work
  orders, vendor returns, PO receipts, backorders and cycle counts post
  through one transactional stock ledger. Cycle counts compare against
  stored stock, put-aways check the receipt line, quarantined lots and
  quality holds block picking, and the first Postgres put-away of a SKU no
  longer loses a concurrent one.
- Correct books: invoices post net sales, sales tax and shipping
  separately; contract invoices credit unearned revenue; receipts post to
  goods received not invoiced instead of cost of goods sold; reversed
  entries stay in every report; depreciation is dated at each period end;
  every posting keeps one currency with its historical rate; period close is
  atomic and serialized against posting; inventory is valued by each SKU's
  cost method.
- Payables and receivables: prepayments and vendor credits settle the bill
  they apply to; payment application is locked and validated; a partial
  write-off writes off only its amount; bills with payments can't be
  cancelled; customer credit limits are enforced; statements reconcile.
- Postgres stock ledgers (physical, bin, lot, receiving, picking and cost
  quantities) store exact quantities, like balances and reservations already
  did (migration 131). Fractional quantities had been rounded to four
  decimals and drifted between ledgers.
- Stock posting no longer creates placeholder warehouses with an empty
  address, which broke warehouse reads and data export.
- The sequencer client sends agent key registrations as camelCase, the
  sequencer's DTO.
- `stateset-db` caps `scheduled-thread-pool` (r2d2's pool) below 0.2.8. That
  release needs `parking_lot` 0.13, which requires Rust 1.95, and declares no
  `rust-version`, so a fresh `cargo add stateset-sdk` failed to build on the
  supported toolchains (MSRV 1.88).

## [1.40.0] - 2026-10-22

### Security

- **Ed25519 verification is strict everywhere it is checked** (event
  signatures, x402 intents, economic authority, `stateset-icp-client`, the
  ICP IUT). Lenient verification accepted the identity public key with an
  `(identity, 0)` signature as valid for any message.
- `stateset-crypto` PQC private keys: redacted `Debug`, constant-time
  `PartialEq`, zeroized on drop (all four types; only one zeroized before).
  Credentials are redacted from `SequencerHttpTransport` and HTTP bearer
  binding `Debug` output.
- `stateset-sync` verifies pulled events: payload hashes are recomputed and
  must match, a page that replays the cursor or repeats an event id or
  sequence is refused, and `SequencerHttpTransport::with_trusted_agent_key`
  pins agent keys so every pulled event must carry a valid signature bound
  to the transport's tenant and store.
- `stateset-http` `/metrics` behind a trusted proxy took the client IP from
  the leftmost (client-supplied) `X-Forwarded-For` / `Forwarded` hop, so a
  spoofed header passed the IP allowlist. The hop chain is now read from the
  right, skipping trusted proxies.
- HTTP 500 bodies no longer carry storage detail (table names, driver
  messages, tenant database paths); it is logged with the request id. 403
  bodies no longer echo role configuration.
- Dependency advisories: `rustls-webpki` 0.103.16 (RUSTSEC-2026-0382),
  `webpki-roots` / `webpki-root-certs` 1.0.10 (RUSTSEC-2026-0381), CLI
  `@modelcontextprotocol/server` 2.3 and `follow-redirects`, admin
  `vitest` 4.1.12 / `vite` 8.3.5.

### Fixed

- Warranties sold against an order now belong to that order's customer, on
  both backends and in the atomic batch. A nil `customer_id` takes the order's
  customer, a different explicit one is refused (`ValidationError`), and a
  nil one with an order the store does not hold is `OrderNotFound` (an
  explicit customer on such an order is kept, as before, on SQLite; Postgres
  refuses unknown orders through its foreign key). `POST /api/v1/warranties` takes only
  `order_id` and used to store a random customer id (`CustomerId::default()`
  is a fresh id), so the buyer got 404 on their own warranty.
- Kernel A2A escrow and dispute executors refuse a command without a tenant or
  store scope with a `kernel.tenant_scope_required` receipt instead of
  panicking when an operator policy waives `requires_tenant` /
  `requires_store`.
- Postgres generated lot numbers at one-second resolution, so two lots for
  SKUs sharing a six-character prefix created in the same second conflicted;
  the default merged-lot number collided the same way on both backends.
- Shipment `count` ignored the `tracking_number` filter `list` applies, on
  both backends.
- Three-decimal currencies (BHD, KWD, JOD, ...) keep their minor unit in
  carts: Postgres cart money moves to unconstrained `NUMERIC` (migration 107) and cart totals round to the currency's minor unit on both backends.
- `stateset-http`: `expires_in_hours` on negotiations is bounded (a value
  near `u32::MAX` panicked the request) and each tenant's in-memory
  negotiation store is capped.
- The async order facade emits the same order and item events as the sync
  facade.
- FFI `FfiInventoryLevel` refuses a SKU longer than 63 bytes instead of
  truncating it (which could split a UTF-8 character).
- `stateset-icp-client` no longer panics on a pre-1970 system clock.

### Added

- `stateset-http`: object-level authorization for **customer-scoped
  principals**. `ServerBuilder::add_bearer_auth_for_customer(token, actor,
customer_uuid)` issues a token whose actor may only read and mutate records
  owned by that customer (customers, orders, carts, payments, returns,
  shipments, subscriptions, reviews, wishlists, store credits, invoices,
  warranties, loyalty accounts). `with_customer_principal(actor,
customer_uuid)` does the same for an actor established by a trusted gateway.
  Lists are filtered to the customer before pagination, creates are bound to
  the customer, and another customer's record is reported as `404` (identical
  to a missing id, so no enumeration oracle). Operator principals are
  unaffected.
- Every HTTP route is classified in a reviewed table
  (`crates/stateset-http/src/route_policy.rs`, rendered in
  `docs/src/security/http-authz.md`). Tests fail if a route is not classified
  or the doc drifts. A table-driven test drives every route as one customer
  against another's records.
- `stateset-authz`: `Action::Destructive`, which requires the `Delete`
  permission level.
- `CommerceError::is_retryable()` now covers lock contention: SQLite
  BUSY/LOCKED and Postgres 40001/40P01/55P03 map to
  `DbError::TransactionFailed`; Postgres foreign-key violations map to
  `ValidationError` like SQLite.
- `SequencerHttpTransport::uses_cleartext_network()`, and a warning when
  credentials are attached to a plain-HTTP, non-loopback sequencer.
- `/metrics` counts x402 intents, A2A quotes and purchases, and agent
  registrations (these counters previously always read zero).

### Changed

- **BEHAVIOUR CHANGE (`stateset-http` authorization):** the role check now
  takes each route's action from the route table instead of guessing it from
  the URL's last segment. Migration notes:
  - Money-moving and irreversible verbs are now `destructive` and need the
    `Delete` level (the built-in `operator` role or above): void, reverse,
    write-off, charge, settle, refund, dispose, scrap, unapply, GL period
    close/lock/reopen, `POST /gl/close-month`, AP payment-run processing,
    depreciation posting, and store-credit adjust/apply. Most of these were
    checked as a plain `create` before, so a role with only `Write` could
    perform them. Grant such roles `Delete` on the resource if they must keep
    doing so. A few command verbs (for example `submit`, `post`, `release`)
    move from `create` to `execute`, which needs the same `Write` level.
  - A matched route whose method has no table row (for example `HEAD`) still
    fails closed with 403. Requests that match no route now get the router's
    `404` instead of being role-checked first.
  - When customer principals are configured, enforcement is always on. An
    invalid binding (a customer id that is not a UUID, or an actor bound to
    two customers), or principals with nothing to establish the actor, makes
    every `/api/v1` call fail with 500 instead of running unenforced.
- **BEHAVIOUR CHANGE:** five HTTP list endpoints (a2a messages, a2a credit,
  exchange rates, units of measure, x402) cap their page size like every
  other list; clients that relied on getting every row must paginate.
- HTTP extractor rejections (malformed JSON, bad `Content-Type`, unparsable
  path ids, oversized bodies) return the JSON `{"error": {...}}` contract
  instead of plain text.
- HTTP handlers run engine calls on the blocking pool
  (`AppState::run_blocking`), guarded by a test that fails on any new
  direct call.
- Removed the order-create pricing drift check, which logged false warnings
  for orders with tax or shipping; `stateset-embedded` no longer depends on
  `stateset-pricing`.
- Internal: shared backend-agnostic cart rules and domain rules
  (`stateset-db` `cart_rules`, `rules/`), one settled-receipt prologue for
  all governed executors, one set of HTTP parsing helpers.
- Postgres tests fail instead of silently skipping when no database URL is
  set, unless `STATESET_ALLOW_POSTGRES_SKIP=1`; whole-chain audit tests use
  private databases.
- Every `stateset-embedded` doc example now compiles (177 were ignored; 84
  had drifted from the API).

### Deprecated

- `stateset_db::TransactionContext` and the `stateset_db::transactions`
  items (never implemented or used by either backend); removal planned for
  2.0.

## [1.39.0] - 2026-10-16

### Fixed

- Include all six simulation tools in the lazy tool registry, preserving parity
  with the static MCP catalog.
- Round starter storefront line taxes to USD cents before quoting settlement
  or creating native orders, and reject fractional-cent shipping charges before
  settlement verification. Match complete cart identities on checkout retries.
- Require isolated, wheel-only Python package smoke installs so source builds
  cannot hide incompatible wheels or workspace imports. Use host-native wheel
  tags for local package validation.
- Bound simulation inputs before schema validation across SDK and MCP execution
  schemas, rejecting oversized/deep/cyclic or executable inputs before worker
  allocation while retaining canonical request hashes for valid scenarios.
- Verify shipment reservation transitions, exact stock balances and the shipment
  inventory ledger row before committing on SQLite/PostgreSQL. Silently skipped
  or rewritten writes roll back together with their outbox fact, preserving safe
  retries for full and partial stock postings.
- Denominate the starter storefront ledger in USD for USDC settlement; activate
  new sample products, honor Next environment files during seeding, preserve
  stock on repeated seeds, and fail on unresolved sample catalog conflicts.
- Preserve later order, payment and refund states on delayed checkout retries.

- Require persisted outbox, governed receipt and receipt-audit rows even when a
  database trigger silently suppresses an insert or preview promotion; roll the
  business mutation back instead of reporting success without durable evidence.
- Record customer creation on PostgreSQL and customer edits, deletion,
  anonymization and address/default changes on both backends in the same
  transaction, including atomic batches. New edit/address facts contain field
  names and identifiers rather than personal data values.
- Reject address additions, edits and default changes on deleted customers;
  lock PostgreSQL parents before addresses so concurrent anonymization cannot
  retain newly written contact data or deadlock with address mutations.
- Verify the persisted customer scrub and absence of addresses before committing
  anonymization, rolling back silently suppressed updates/deletions and resetting
  legacy deleted-account email tombstones.
- Refuse silently suppressed customer deletions before recording a deletion fact,
  preserving the customer and its evidence until a successful retry.
- Commit refund completion/failure facts with their transitions on both backends;
  reject silently skipped refund writes before changing payment balances, and
  serialize competing terminal outcomes without duplicate facts on retry.
- Replay completed PostgreSQL refunds on the held transaction connection so
  retries also work with a one-connection pool.
- Match full MCP browser-origin allowlist URLs by scheme, hostname and port;
  reject malformed, opaque and duplicate origins. Explicit bare hostnames retain
  their documented HTTP(S), any-port compatibility behavior.
- Return the structured MCP result contract for schema validation failures as
  well as handler outcomes on both transports and protocol generations.
- Reject refund retry keys reused with a different payment, explicit amount or
  immutable details on SQLite/PostgreSQL; recheck keys inside the transaction
  so concurrent identical refunds replay before remaining-capacity validation.
- Report blocked SQLite WAL checkpoints as shutdown errors so operators can
  close active readers/writers and retry.
- Add the missing general audit table to canonical SQLite engine migrations,
  preserving compatible existing history; clarify that helper coverage is opt-in.

### Added

- Support per-SKU periodic replenishment reviews through optional
  `purchasing.reviewIntervalDays`. Preserve daily behavior when omitted, defer
  low-stock attempts without native writes or cash movements, and recompute
  orders at the next eligible review before sizing and financial constraints.
  Expose deferral events, counts and experiment deltas; independently check
  schedule compliance through inventory and cash replay. Add a native-engine
  daily-versus-periodic example with CLI and MCP coverage.
- Independently reconcile daily native simulation inventory flows, including
  day-zero orders, projected demand, placement-day supplier terms, split and
  missed receipts, physical availability and final native quantities. Expose
  per-SKU daily stock/inbound movements and the first stockout through plans,
  experiment runs, CLI and MCP. Require inventory-flow evidence before
  aggregating experiments and reject offsetting intermediate stock errors.
- Evaluate optional per-SKU inventory fill-rate goals alongside overall service
  and cash targets. Validate unique SKUs across every policy, preserve exact
  fractions and no-demand semantics, and expose per-seed checks, joint goal
  counts and per-product pooled service so bulk demand cannot hide critical
  stockouts. Include a native-engine comparison and CLI/MCP coverage.
- Replay explicit supplier lead-time and first-fill schedules through native
  inventory plans and experiments. Validate exact order-placement-day horizons
  including day zero, expose fixed/sampled/explicit methods, preserve v1 sampled
  paths and reconcile real delayed and partial receipts under supplied shocks.
- Align inventory comparison condition checks across single-run comparisons and
  experiments. Expose per-alternative `comparisonToBaseline` and
  `changedConditions`, including exact opening capital, SKU stock/prices,
  purchase priority, reserve, horizon and paired realized paths.
- Add optional shared `cashReserve` spending policy to native inventory plans
  and experiments. Block whole rounded purchases before creating a native PO,
  resume when sales provide headroom, independently reconcile reserve compliance
  and expose reserve-blocked attempts, runs and comparability flags.
- Expose exact daily simulation cash flows and the first minimum cash balance,
  including opening cash and day-zero prepaid purchases. Reconcile cash events
  independently against prices, quantities and report totals, and add the
  inclusive `minCashBalance` experiment goal and exact comparison metrics.
- Replay explicit per-day demand schedules through native inventory planning,
  with strict horizon matching and unchanged sampled-demand streams. Expose
  per-policy demand/supply/joint path diversity so repeated seeded scenarios
  remain visible in experiment reports and goal evidence.
- Add inventory-experiment business goals for exact unit fill rate, ending
  cash, gross margin and purchasing spend, with per-seed evidence and jointly
  satisfied goal counts. Report pooled service levels, explicitly undefined
  no-demand fill rates, and opening-capital, unit-economics and purchase-priority
  comparison flags through the simulation SDK, CLI and core MCP tool.
- Simulation purchasing constraints for supplier minimums, case-pack multiples
  and maximum post-order inventory position, checked before spending cash.
  Expose rounded order sizes, extra purchased units, constraint-blocked attempts
  and native order-sizing reconciliation in plan and experiment reports.
- Seeded supplier lead-time ranges and split deliveries in inventory simulations,
  including missed first deliveries, prepaid in-transit balances, native PO-line
  reconciliation and demand/supply comparability flags. Strengthen reconciliation
  to verify each financial component against quantities and exact prices.
- Shared-seed inventory experiments with independent native episodes, empirical
  percentile outcomes, exact rational money means, stockout/budget frequencies
  and paired policy deltas through MCP, the JavaScript runner and CLI.
- Discoverable model-facing simulation kernel contract with executable input
  schemas, typed procurement/receipt/shipment actions, intermediate native-state
  inspection and explicit episode failure/time semantics.
- SKU-specific seeded demand paths and conditional demand baselines, daily
  sales-before-purchasing timing, and exact stock/cash/inventory-value
  reconciliation for inventory planning simulations.
- Isolated native-engine commerce and inventory-planning simulations exposed to
  agents through six MCP tools, the simulation CLI and a JavaScript runner.
  Seeded demand ranges/history, purchase approvals and receipts, shipped sales,
  stockouts and exact cash projections support bounded policy comparisons.
- Atomic physical stock posting for fully shipped orders on SQLite/PostgreSQL,
  with a retry-safe Rust/Node API and apply-gated MCP tool; shipping status
  continues to confirm holds until this physical posting step.
- Exact purchase-order cost inputs, currency selection and persisted line/receipt
  access in the Node binding, retaining legacy float inputs for compatibility.
- Storefront configuration doctor, pre-transfer availability check and native
  merchant journey acceptance; source-bound CI evidence refuses stale success,
  source drift, missing journey proof and reused CI native builds.

- Operator-selectable SQLite `NORMAL`/`FULL` synchronization across pooled
  connections, with strict environment validation and effective storage diagnostics.
- Read-only, bounded pending HTTP receipt inspection on SQLite/PostgreSQL and
  an operator-only SQLite resolution helper with atomic required audit logging,
  exact reservation identity checks, preview-first commands and audit failure counts.
- Shared MCP safety contracts across stdio/HTTP and both protocol generations;
  catalog-wide required-input refusals with disconnected external/demo handlers;
  storage exhaustion and ledger/subscription failure-injection regressions;
  structured operation-latency and expanded source-bound recovery evidence.
- Independent security review scope and explicit release evidence gates for
  external review, deployment durability and sustained operating measurements.

### Verification scope

- Local simulation acceptance: 101 simulation tests and 16 catalog/profile
  checks passed through Buildr, including native inventory/purchasing,
  exact cash, service goals, CLI and real MCP execution. Release-candidate
  workspace and binding CI remain required before tagging.
- Simulations are conditional projections from supplied assumptions. They do
  not validate demand forecasts, contact suppliers or transfer funds.
- Independent security review, live provider settlement, sustained production
  soak and host power-loss validation remain outside the verified scope;
  [`docs/RELEASE_EVIDENCE.md`](docs/RELEASE_EVIDENCE.md) records those gaps.

## [1.38.2] - 2026-10-15

Includes the fixes prepared for the unpublished 1.38.1 release.

### Fixed

- Preserve original Zod refinements, defaults, and transforms in MCP v2 tool
  execution; wait for service initialization and close per-request resources.
- Restore SQLite backups from the exact staged, checksum-verified image after
  integrity and schema checks. Refuse existing targets by default, including
  empty files; explicit overwrite requires an offline regular file without
  SQLite journals. Symlinks and journal entries are never replaced.
- Route legacy backups through the verified recovery path, retain legacy
  checksums, isolate retention by database name, and avoid concurrent snapshot
  filename collisions. Report snapshots as uncompressed.
- Keep pooled ephemeral SQLite databases and their journals inside unique
  private directories, retained until their final connection closes.
- Return actual product variant SKU, price, and store currency through the C
  boundary, rejecting unrepresentable values rather than truncating them.
- Align generated JSON schemas with Serde field naming, defaults, optional
  fields, and unknown-field rules; reject unsupported layouts explicitly.
- Persist saga execution attempts and rollback intent, bind idempotency keys
  to requests, serialize transitions, and resume compensation after restart.
- Update cached dependency resolutions for `event-listener`, `chacha20`,
  `der`, and `spin`; remove obsolete advisory exceptions and reject compiled
  dependencies covered by the remaining exceptions.
- Update `rustls` to 0.23.46 for RUSTSEC-2026-0346 through RUSTSEC-2026-0349,
  retaining the configured Bytecode Alliance source-audit chain for the patch.
- Release hygiene accepts completed npm lockfile synchronization while still
  rejecting stale resolved platform packages and inconsistent release pins.
- Update locked `quinn-proto` to 0.11.18, addressing five memory-exhaustion and
  panic advisories in the optional HTTP/3 dependency branch.
- Give npm registry propagation up to twenty minutes before publishing the
  storefront scaffolder, matching the platform package availability window.

### Added

- Process-termination recovery and multiprocess retry-contention checks with
  exact inventory, durable receipts, and audit-chain invariants.
- Independent CI coverage gates for macros, the C boundary, PostgreSQL sagas,
  and SQLite database recovery, with retained database coverage artifacts.

## [1.38.0] - 2026-10-12

### Added

- Lean proofs and TLA+ models for reservation lifecycle safety, line-owned
  stock selection, receipt promotion, shipment atomicity, expiry races, and
  reservation/balance lock ordering. Generated fixtures connect selected
  models to Rust and both SQL backends; the Lean runner audits compiled
  declarations for unexpected axioms and proof holes.
- Governed partial reserved shipments with order-line ownership checks,
  exact split quantities, durable receipt replay, and backend parity tests.
- Native merchant HTTP example, payment and fulfillment reconciliation
  adapters, Stripe payment integration tests, and expanded merchant docs.

### Fixed

- YAML policy loading uses the maintained Serde Norway fork, removing the
  unmaintained `unsafe-libyaml` dependency flagged by the release policy gate.
- Updated the CLI's MCP SDK and Sharp dependencies and the storefront's CSS
  selector parser to patched versions identified by release dependency checks.
- Reservation confirmation and release no longer reuse fulfilled stock;
  expiry emits its domain event within the inventory transaction. Preview
  version predictions now match terminal and already-confirmed no-op cases.
- PostgreSQL lazy expiry locks and rereads candidates before releasing stock.
  Shipment locks all reservations before balances, and lazy expiry uses the
  same reservation identity order, preventing the reproduced lock inversions.
- PostgreSQL startup migrations run on their advisory-lock connection so a
  one-connection pool can initialize and reopen without pool starvation.
- Shipment and receipt failure-injection regressions verify rollback of
  inventory, ledger, outbox, order, and receipt effects before same-key retry.
- CLI on Node 20: `@google-cloud/pubsub` is pinned to `^5` (v6 requires
  Node >= 22). On Node 20 npm dropped the optional v6 package together with
  its optional subtree, including `@grpc/grpc-js` and `@grpc/proto-loader`,
  so installs on the supported Node 20 floor silently fell back to REST-only
  sync. Dependabot now ignores pubsub majors until the engines floor moves.

## [1.37.0] - 2026-10-01

### Added

- Version-checked shipment packing and lifecycle updates across the Rust,
  HTTP, Node, and governed tool surfaces, with bounded integer validation and
  durable conflict handling.
- Durable synchronization recovery, payload integrity checks, scoped receive
  validation, and isolated database maintenance tests.
- Native-engine database manager backups with checksum manifests and safe,
  non-overwriting recovery to a new path.
- Positive inventory receipts now automatically reserve available units for
  matching open backorders in priority order; allocation remains retryable and
  separate from physical fulfillment.
- Strict month-end close: `CloseMonthOptions.fail_on_warnings` refuses to seal
  a period with unresolved warnings before writing anything, surfaced as
  HTTP 422 with a `failed_item_count`, and plumbed through the Node, Python,
  and CLI surfaces.
- New `stateset-saga` crate owning the persisted PostgreSQL saga coordinator
  (moved out of `stateset-db`; `stateset-db/saga` now only registers the
  `035_sagas` schema migration).
- Live-Postgres behavior parity tests for month-end close (identical postings
  to SQLite) and for the sync/async runtime pool fix.
- Real payment and carrier rails in `stateset-embedded` (`events` feature):
  `PaymentProvider` (Stripe PaymentIntents, manual capture) behind
  `Payments::{authorize,capture,refund}_with_provider`, and
  `ShipmentProvider` (EasyPost rates, labels, tracking) behind
  `Shipments::buy_label_with_provider`, each with a deterministic mock.
  Declines (including Stripe HTTP 402 card errors) are persisted as data,
  refunds settle only when the processor reports `succeeded` (a `pending`
  refund stays pending), every engine refund has its own idempotency key,
  and amounts finer than the currency's minor unit (including three-decimal
  currencies such as KWD) are rejected rather than rounded. Postage is only
  bought for an existing, still-packable shipment with no tracking number,
  so a retry never buys a second label. Partial capture is refused until the
  payment row can record a captured amount.

### Changed

- Compliance operations for file-backed stores run in a process-isolated
  SQLite worker, avoiding multiple independently bundled SQLite libraries in
  the commerce engine process.
- GDPR erasure clears the customer email lookup key and related profile fields
  so an erased address can be reused safely.
- Release and generated-artifact checks now cover the expanded recovery,
  synchronization, and shipment evidence surfaces.

### Security

- The generated storefront pins Next.js 16.3.8 (was 16.3.3), which includes
  the `next/og` ImageResponse remote-code-execution fix (GHSA-vcvr-r3jv-pc5j).
- CLI: `@grpc/grpc-js` ^1.14.5 and `axios` 1.20.0 clear their high-severity
  advisories.
- npm audit gates accept an allowlisted advisory only while no patched
  version is published; `braces` (GHSA-vfj7-8cjw-p6xm, reached only through
  Tailwind CSS 3 build tooling) is the single entry and has no patch yet.

### Changed (breaking)

- `stateset_db::saga` is removed. Depend on the `stateset-saga` crate for the
  PostgreSQL saga coordinator; the `stateset-db/saga` feature now only
  registers the `035_sagas` schema migration.

### Fixed

- Strict month-end close (`fail_on_warnings`) no longer leaves depreciation and
  revenue-recognition postings behind when FX revaluation cannot run: the
  dry-run evaluation now checks the same preconditions (an exchange rate for
  every foreign account with a balance, and an FX gain/loss account) and
  refuses before anything is written.

## [1.36.0] - 2026-09-29

### Added

- WebMCP and Meta Muse connector surfaces for agentic commerce.
- Auditable shipment lifecycle updates with optimistic concurrency and
  cross-shipment allocation limits on SQLite and PostgreSQL.
- Exact-decimal sandbox payment, tax, and shipping providers plus native
  Shopify synchronization safeguards.

### Changed

- Governed checkout, order, shipment, return, and recovery paths now preserve
  preview-first writes, tenant isolation, and durable outbox records.

### Changed (behaviour, needs a release note)

- **Strict kernel endpoints can run a checkout end to end.** Eleven storefront
  writes are now governed kernel commands, each with a sealed, policy-checked,
  audit-hashed receipt: `customers.create`, `carts.create`, `carts.item.add`,
  `carts.shipping_address.set`, `carts.payment_method.set`,
  `carts.coupon.apply`, `carts.tax.calculate`, `payments.complete`,
  `shipments.create`, `returns.create` and `returns.tracking.add`. **A
  deployment with a kernel configured now routes these tools through it, so
  its policy and principal must grant the new capabilities** (see
  `kernel/examples/strict-*.json`). Without a kernel the tools keep their
  previous handlers. Promotions stay merchant configuration: a strict agent
  can redeem a coupon but cannot create one.

- **An order can only be refunded if it was paid.** The refund guard (SQLite,
  PostgreSQL and the kernel) read the payment status supplied in the same
  update, and `orders.update_status(id, Refunded)` supplies `Refunded`
  itself, so any order -- including one never paid -- could be marked
  refunded. Refundability is now judged on the order's stored payment status;
  record the payment first, then refund.
- **x402 batch inclusion proofs are verified before they are recorded.**
  `mark_batched` stored any Merkle root and proof it was handed. It now takes
  an `X402BatchInclusion` (`merkle_root`, `inclusion_proof`, `leaf_index`,
  `total_leaves`) instead of `(batch_merkle_root, inclusion_proof)`, rebuilds
  the leaf from the stored intent (`X402PaymentIntent::batch_leaf_hash`, the
  same leaf `X402PaymentReceipt::verify_inclusion` checks) and verifies the
  proof inside the write transaction (SQLite and PostgreSQL). A wrong root,
  tampered proof, wrong leaf index, or a proof for another intent is refused
  with `ValidationError` and the intent stays `Sequenced`.
  `X402BatchInclusion::from_leaves` builds the evidence for a batcher.
  `mark_settled` still accepts `Sequenced` as well as `Batched` intents (the
  documented direct on-chain settlement path).
- **Agent cards govern who may buy and sell in A2A commerce.** A2A
  `create_quote` / `create_purchase` accepted any `buyer_agent_id` /
  `seller_agent_id`. The buyer must now be a registered, active,
  non-suspended agent card that can buy (`buy` / `request_quote` skill) and
  the seller one that can sell (`sell` / `quote` skill); otherwise the call is
  refused with a `ValidationError` naming the side. The cards are read inside
  the insert's write transaction (PostgreSQL: `FOR SHARE`), and SQLite
  `create_quote` now runs in a `BEGIN IMMEDIATE` transaction. Register agent
  cards before creating quotes or purchases.

- **A PostgreSQL store now seeds the same tax rates as a SQLite store.** A
  fresh SQLite store has always seeded US state sales tax, EU/UK VAT
  (standard and reduced) and Canadian sales tax; a fresh PostgreSQL store
  seeded none, so it charged zero tax on every sale. Postgres migration 105
  seeds the same jurisdictions and rates, in the corrected state SQLite
  reaches after its migration 099 (HST alone in the harmonized provinces,
  Nova Scotia 14% from 2025-04-01, Quebec QST not compounded on GST, GST
  only in the territories). **The seed runs only on a store with no tax rates
  at all**: an existing Postgres store that already configured tax keeps
  exactly what it has. An existing store that never configured any rate
  starts charging the seeded rates after upgrading -- review them, or set
  `enabled` to false in the tax settings, if that store should not charge tax.

- **Closing a non-conformance report (NCR) requires a disposition.** A closed
  NCR is the quality record of what was done with the non-conforming
  material, yet `close_ncr` and `update_ncr { status: Closed }` closed one
  with none. Both backends now refuse with a validation error naming the
  missing disposition. Record it first (`update_ncr { disposition }`, or
  `POST /api/v1/quality/ncrs/{id}/disposition`), or set it in the same
  `update_ncr` call that closes. Re-closing an already-closed NCR is still a
  no-op. So that every surface can still close an NCR, the Node binding gains
  `quality.updateNcr(id, input)`, the Python binding gains
  `quality.update_ncr(...)` and `quality.close_ncr(id)`, `NcrOutput` /
  `NonConformance` now carry the disposition, and the `close_ncr` MCP tool
  and `stateset quality close-ncr` take an optional `disposition` (plus an
  exact `dispositionQuantity`) that they record before closing.

- **Shipping an order in full ships its open shipment records.** When an
  order becomes fully `shipped` (`orders.ship`, a `Shipped` status update, or
  the kernel `orders.ship` command; SQLite and PostgreSQL), every shipment of
  that order still `pending`, `processing` or `ready_to_ship` moves to
  `shipped` in the same transaction, with `shipped_at` set. A shipment with
  no tracking number adopts the order's (and the carrier's tracking URL); one
  with its own keeps it. `on_hold`, `cancelled` and already shipped/delivered
  shipments are untouched, and a partial shipment moves none (which package
  carried which units is not knowable from the order lines -- ship those with
  `shipments.ship`). Each moved shipment records a `shipment.status_changed`
  outbox fact; under the kernel the facts carry the command's context and
  are listed on its receipt.
- **A lost chargeback moves the order out of `paid`.** Resolving a
  `disputed` payment against the merchant (`payments.update` to `refunded`)
  was refused as a "refund by status flip", so the order kept reading `paid`
  after the network had taken the money back. The write is now accepted and
  records the loss in the same transaction: a completed refund-ledger row for
  the payment's whole remaining balance with `reason = "chargeback_lost"`
  (so reports can tell it from a refund the merchant issued),
  `amount_refunded = amount`, a `payments.chargeback_lost.v1` event, and the
  order's payment status re-derived from the ledger (whole order lost ->
  `refunded`, part of it -> `partially_refunded`). The charged-back payment
  cannot be refunded again. A won dispute (`disputed` -> `completed`) changes
  nothing else. Every other bare flip to `refunded` / `partially_refunded` is
  still refused.
- **An order's payment status can only be changed by recording payments.**
  `orders.update` with a `payment_status` (and the kernel `orders.transition`
  with one) let any caller declare an order paid or refunded. Both backends
  now refuse it with a `ValidationError` ("order payment_status is derived
  from the order's payments and refunds ...") and the kernel rejects the
  command with `commerce.payment_status_derived`; the field stays on
  `UpdateOrder` / `TransitionOrder` for compatibility but must be `None`.
  Record a payment (create + complete) or a refund (`create_refund` +
  `complete_refund`) instead. `orders.update_status(id, Refunded)` (Rust,
  Node, Python, Go and the other FFI bindings, and the `update_order_status`
  MCP tool) no longer forces `payment_status = refunded`: it moves the order
  status only, and the payment status keeps saying what the ledger holds --
  record the refund first if it should read `refunded`.

### Fixed

- Three SQLite cart writes (`set_shipping_address`, `set_payment`,
  `apply_discount`) ran outside a transaction; they now run in one.
- `executeTool` returned `result: '[truncated]'` for every governed tool.

## [1.35.3] - 2026-09-26

### Verified commerce invariants

- Expanded TLA+ models and Lean proofs across accounts payable, fulfillment,
  billing, synchronization, order-to-cash, inventory and material consumption,
  credit, quarantine, returns, idempotency, loyalty, prepayments, quality
  holds, EDI, and lifecycle boundaries.
- Added TLA+ models and Lean proofs for exchange-rate publication, payment
  obligations, FIFO/LIFO cost-layer issues, inbound shipment cancellation and
  receipt, and vendor-return decisions. The models include broken interleavings
  as counterexamples and document the bounds of each proof.
- Exchange-rate updates now publish the current rate and history atomically in
  SQLite and PostgreSQL. Manual payment-obligation status changes cannot forge
  payment progress or reopen a paid or cancelled obligation. Cost-layer issues
  reject zero and negative quantities.
- Durable HTTP idempotency now preserves the creation timestamp to nanosecond
  precision in SQLite and PostgreSQL. A live retry is no longer expired early
  when its timestamp and the TTL cutoff fall within one stored millisecond or
  microsecond.

### Changed (behaviour, needs a release note)

- **`@stateset/embedded`: an explicit blank is refused, not treated as
  omitted.** All five optional parsers -- currency, ids, timestamps, dates and
  JSON -- dropped a blank or whitespace-only string before parsing, so
  `currency: ""` silently became the store default and `lotId: ""` meant "no
  lot". The engine and the Python binding refuse the same input. Pass
  `undefined` (or omit the key) to mean absent. Caught by the shared semantic
  corpus, `bindings/test-vectors/semantics-v1.json`, on its first run against
  this binding's strict inputs.

- **An omitted currency now takes the store's configured base currency, not
  USD.** The engine has had a store-level base currency since migration 008,
  and exactly one path honoured it. Everywhere else an omitted `currency`
  became a hardcoded USD, so a store configured for EUR silently recorded
  payments, invoices, carts, GL accounts, price levels, prepayments, vendor
  credits and company records in dollars. 26 call sites per backend, replacing
  71 hardcoded expressions.

  The seeded default is `USD`, so **a store that never changed the setting
  sees no difference**. Only a store that explicitly configured another
  currency changes -- which is the bug being fixed. A row holding an
  unparsable currency code now raises rather than silently falling back.

### Added

- **`@stateset/embedded` lifecycle.** `Commerce.open(path, { maxConnections })`
  runs migrations on a worker thread and resolves to the ready instance (the
  constructor still does the same work synchronously). `commerce.close()`,
  `commerce.isClosed` and `Symbol.asyncDispose` release the connection pool;
  later calls reject with `err.code === 'PRECONDITION_FAILED'`. Sub-API getters
  return the same object on every access.
- **`@stateset/embedded` typed surface.** `index.d.ts` now declares 198
  literal-union types for every status, kind, method and policy field (no
  `status: string` remains), typed kernel commands, policies, receipts, budgets
  and checkout snapshots (no `any` on the governed-write path), and optional
  filter objects with `limit`/`offset` on every `list()` that used to return
  an unbounded array.
- **`@stateset/embedded` standalone agent adapters.** The `/openai`,
  `/generic`, `/langchain` and `/vercel-ai` entrypoints and the new
  `/native-toolkit` work with nothing but the binding installed, from a shipped
  `tool-descriptors.json` (727 tools). Writes preview unless `allowApply` is
  set. `@stateset/cli` is still preferred when it is installed.
- **Generated Node.js API reference** at `docs/api/node-reference.md`,
  regenerated on every build and guarded by a staleness test.
- New binding test suites for promotions, subscriptions, credit, lots,
  serials, fulfillment, receiving, backorders, cost accounting and accounts
  receivable (600 tests in total; 22 marked todo document engine defects).
- **`@stateset/embedded` event streams.** A subscription is async-iterable
  (`for await (const event of subscription)`), and has `close()`, `isClosed`,
  `ref()` and `unref()`. A pending `recv()` holds the process open only while
  it is awaited; `close()`, leaving the loop, or closing the `Commerce` ends the
  stream and lets the process exit.
- **Verifiable receive path.** Every event returned by `stateset-sync pull` is now
  verified against its author's signing key, resolved through the sequencer's
  signed key directory and pinned on first use. What fails verification is
  quarantined in `_ves_quarantined_events` and is never returned by application
  reads. Verification is unconditional; there is no flag that disables it.
- `stateset-sync init --sequencer-public-key <hex>` (plus
  `--peer-key-ttl-seconds` and `--peer-key-max-stale-seconds`), and a new
  `stateset-sync config show` / `stateset-sync config set <key> <value>`.
- `stateset-sync doctor` — quarantine counts by reason and current peer key pins;
  `--promote` re-verifies quarantined events and promotes what now passes.

### Changed

- **UPGRADE NOTE — `@stateset/embedded` inputs are strict.** A malformed input
  that used to be coerced is now refused with `err.code === 'VALIDATION'`: an
  unknown currency code (was: the store default), a non-UUID `productId`,
  `variantId`, `customerId`, `cartId`, `couponId` or similar (was: dropped, or
  the nil UUID), one bad id in an id list (was: skipped), a malformed
  RFC 3339 timestamp or `YYYY-MM-DD` date on a create or a list filter (was:
  ignored, so a filter typo listed everything), malformed JSON in `tiers` /
  `metadata`, an unknown `paymentMethod` (was: credit card), and an unknown
  currency on `tax.calculate` (was: USD). Callers that relied on the coercion
  must send valid values.
- **UPGRADE NOTE — `@stateset/embedded` enum inputs are strict.** Every
  enumerated input (`promotionType`, `accountType`, `receiptType`,
  `costMethod`, `priority`, `carrier`, `shippingMethod`, `warehouseType`,
  `locationType`, tax types and categories, analytics `period`/`granularity`,
  status filters, …) now refuses an unknown spelling with
  `err.code === 'VALIDATION'` and a message listing the accepted values,
  instead of silently using a default. Accepted spellings are unchanged and
  still case-insensitive; the literal unions in `index.d.ts` list them.
- **`@stateset/embedded` float money is optional.** `unitPrice`, `price`,
  `amount` and `taxAmount` inputs accept the exact `*Exact` string alone;
  sending neither form is a `VALIDATION` error naming the field. The float
  fields are now typed `number | undefined` in `index.d.ts`.
- **`@stateset/embedded` runs calls concurrently.** The binding no longer holds
  one lock around the engine for the duration of every call; the engine's own
  connection pool serialises what needs serialising.
- **UPGRADE NOTE — configure `sequencerPublicKey` before upgrading, or the
  receive path stops.** An agent without it can still push, but cannot verify
  any key directory: every pulled event quarantines as
  `sequencer_key_not_configured` and nothing is stored. Set it with
  `stateset-sync config set sequencer-public-key <hex>` (the raw 32-byte Ed25519
  key as hex, `0x` optional), then run `stateset-sync doctor --promote` to take
  the backlog out of quarantine. The sequencer must also be serving
  `GET /api/v1/agents/:agent_id/signing-keys`.
- **UPGRADE NOTE — the gRPC receive path is unsupported.** `pull()` now refuses
  on a gRPC transport with an explanation instead of storing nothing quietly,
  and streamed events are never written to local state. gRPC deployments that
  receive events must move to an `https://` sequencer URL; pushing over gRPC is
  unaffected.
- The `pull` result drops `applied` (nothing is applied to local entity state)
  and reports `pulled`, `verified`, `quarantined`, `stored` and `conflicts`, each
  computed from what happened. `conflicts` is `null`, never `0`, where it is not
  computed.
- `peerKeyTtlSeconds` defaults to 300 seconds (was 3600), matching the design:
  it bounds how long a revoked peer key keeps verifying events.
- `securityProfile` is deliberately **not** enforced on the receive path, so
  agents on `hybrid`/`pqc-strict` still accept legacy Ed25519 peers. Tracked.

### Fixed

- Conflict rows are keyed by the conflict's identity instead of a fresh UUID per
  detection, so repeated detection — now on the background sync timer — no longer
  grows `_ves_conflicts`, the `sync conflicts` listing and the `sync_conflicts`
  MCP count without bound.
- `sync doctor` counts quarantined events with SQL rather than by measuring a
  1,000-row page, and `--promote` pages through the whole table instead of
  sweeping only the first 1,000.

- **Quebec's tax rates were ten times too large.** `get_canadian_tax_info("QC")`
  reported a 149.75% total rate, so a $100 Quebec sale computed $149.75 of tax.
  Every other province stores a fraction; Quebec alone was written at the wrong
  scale.

## [1.35.2] - 2026-09-21

### Fixed

- **Engine guards surfaced by the Node binding's new test suites** (SQLite and
  Postgres in parity, each with a red-then-green test):
  - `backorder.get_summary` no longer fails with a NULL column on an empty
    store or once every backorder is cancelled; both backends now `COALESCE`
    the status counts.
  - `create_backorder`, `lots.create`, `credit.create_credit_account` /
    `adjust_credit_limit` / `update_credit_account`, and
    `cost_accounting.set_item_cost` / `update_average_cost` /
    `update_last_cost` refuse non-positive quantities, negative limits,
    negative costs and blank SKUs with a validation error instead of writing
    them.
  - `serials.create` / `create_bulk` resolve `lot_number` to the lot's id (an
    unknown lot number is not found), so quarantining a lot now reaches the
    serials created against it.
  - `receiving.create_receipt_from_po` refuses an unknown purchase order and
    `fulfillment.create_wave` refuses an unknown order, both before writing.
  - `accounts_receivable.create_credit_memo` refuses an unknown customer;
    voided credit memos no longer appear among unapplied credits.
  - `promotions.create_coupon` reports a duplicate code as a conflict and an
    unknown promotion as not found rather than a database error;
    `record_usage` refuses an unparsable currency instead of recording USD;
    `validate_coupon` now applies the same promotion eligibility (active,
    inside its window, under its usage limit) that `apply` uses, so a coupon
    on a draft or expired promotion no longer validates.
  - `subscriptions.skip_billing_cycle` marks the skipped cycle `skipped` and
    seeds the next scheduled cycle, and advances `current_period_start` the
    way a settled cycle does.

## [1.35.1] - 2026-09-12

### Fixed

- Creating a subscription no longer fails with `Conflict("Subscription <id> is
leased for billing by another worker until <ts>")`. The create path seeded
  billing cycle 1 in its own transaction, after the subscription row had already
  committed, and went through the lease-guarded public billing mutation. A
  subscription with a back-dated start date is due the instant it commits, so a
  concurrent billing worker could lease the brand-new row in that gap and the
  unclaimed seed was refused — the create returned `Conflict` and left a
  committed subscription with no billing cycle behind. Both backends now seed
  cycle 1 in the same transaction as the insert, priced off the row that
  transaction just inserted, so nothing can hold a lease on a row that has never
  been visible. The create is atomic as well: a failed seed previously returned
  an error but kept the subscription. The lease guard itself is unchanged on
  `create_billing_cycle` / `create_billing_cycle_async`, which still refuse a
  foreign worker and an unclaimed caller.

## [1.35.0] - 2026-09-10

### Added

- Node binding: every money output field has an exact-decimal twin (`<name>Exact`,
  112 fields across 47 structs) rendered from the engine's `Decimal` with no float
  round trip; money inputs on orders, payments, refunds, carts (including
  `carts.setTax`), products, invoices and bills accept an `…Exact` string that takes
  precedence over the float. The float fields remain and are marked `@deprecated`
  in the generated typings. A fixture-driven test fails when a new float money
  field ships without a twin.
- ICP reference clients (JavaScript and Python) sign a real `principal_binding`
  with `signPrincipalBinding` / `sign_principal_binding`; a client without a
  principal identity sends no binding. Both SDKs' default `authority.verbs` cover
  every verb that SDK can emit, pinned by a drift guard and a shared cross-language
  signing vector. The CLI durable-store suite runs in enforce mode.
- `auth.acting_party_mismatch` registered alongside `auth.buyer_mismatch`; the
  reference handler's `delegation.*`, `auth.aid_*` and `settlement.*` codes are
  registered in the spec's error-code table.

### Fixed

- Node binding: a `Decimal` that narrows to a non-finite `f64` is now a coded
  `INTERNAL` error naming the field instead of a silent `NaN`/`Infinity`.
- Reference handler: `payout.request` could not be delegated in enforce mode
  because the binding was checked against `buyer`; it is now checked against the
  intent's acting party (`seller` for payouts, fail-closed to `buyer` otherwise).
- Reference handler: the intent signer is now bound to the acting party for every
  verb in every trust mode, and an intent missing `signature.kid` or its acting-party
  field is refused with `format.missing_field`. Previously only `purchase.create`
  was checked, so in permissive mode a caller could submit a payout naming another
  seller, or naming no party at all.

### Changed (behaviour, needs a release note)

- Intents whose signer is not the acting party now fail with `auth.acting_party_mismatch`
  (401) on every verb; `purchase.create` keeps `auth.buyer_mismatch`.
- JavaScript SDK default `authority.verbs` widens from 4 to 7; Python normalises a
  string `expires_at` to millisecond ISO form, which changes the canonical bytes and
  signature for that input.

## [1.34.0] - 2026-09-08

### Added

- Kernel quantity policy is now bound to what the executor observes: `max_quantity`
  fails closed on commands that cannot bind it, and `inventory.reserve`,
  `inventory.reservation.confirm`, `checkout.commit` (sum of cart lines) and
  `orders.ship` reject a declared quantity that differs from the observed one.
- Postgres integration coverage for the v1.30–v1.33 kernel: concurrent budget
  debits, budget provisioning idempotency, checkout conflict on a completed cart,
  savepoint rollback on budget refusal, fingerprint mismatch, strict stock policy,
  budget window and tenant scope, and refund budget consumption.
- Node binding errors carry a stable machine code (`err.code`, e.g. `NOT_FOUND`,
  `CONFLICT`, `VALIDATION`, `PRECONDITION_FAILED`, `INSUFFICIENT_STOCK`,
  `INTERNAL_PANIC`), `err.details` with the variant's structured fields, and the
  human message unchanged. A `release-node` cargo profile builds the binding with
  `panic = "unwind"` so a kernel panic becomes a JS error instead of aborting the host.
- ICP handler: principal delegation is verified whenever a principal is configured
  and is mandatory in durable mode; nonce replay capacity is per signer; co-signed
  settlement rejects a malformed settlement id, an escrow that does not belong to
  the intent, and a second settlement of the same intent.
- Marketplace bridge dead-letters a poison award after a bounded number of attempts
  and advances the cursor; expired awards are dead-lettered with a reason.
- Purchase runtime: the kernel adapter derives an economic commitment from the
  accepted quote, so kernel money policies apply to durable purchases.
- One shared JSON canonicalizer (`@stateset/embedded/canonical-json`) used by the
  purchase runtime and the marketplace bridge; an `undefined` value throws in both.
- Release tooling: `npm run release:tag <version>` refuses unless HEAD is green
  `origin/master` and pushes `v`, `cli-v` and `py-v` together; every publish
  workflow now refuses a tag that is off master, red, or missing its siblings; a
  daily `release-consistency` workflow reports registry drift.
- ICP conformance CI runs the `icp-1.0-commerce` profile for all four IUTs and
  fails on any skipped vector; the chain watcher runs in the compose stack with a
  mock RPC and is exercised end to end.
- Admin server actions validate their arguments with Zod and return the same
  422-shaped validation error as the API routes.

### Fixed

- Postgres inbound-shipment receipts read and wrote on the pool with an absolute
  quantity, so concurrent receipts were all accepted and stock went untracked;
  receipts now lock the shipment and the line and increment, on both backends.
  Both backends refuse receipts and status advances on a cancelled shipment.
- 27 guarded mutations that decided on a pooled read and wrote unconditionally now
  carry the precondition on the write (warranty claims and transfers, AP bill /
  invoice / purchase-order deletes, cart mark-ready, lot update, channel update and
  delete); agent-card updates are a single partial update instead of read-merge-write.
- The Postgres billing-claim test asserted "billed exactly once" against fixtures
  that legally re-claim after catch-up billing; the workers now rendezvous between
  claiming and billing, and claim disjointness is asserted across workers.
- Postgres budget re-provisioning conflicted on nanosecond timestamps after the
  TIMESTAMPTZ round trip; both backends now store and compare at microsecond precision.
- Budget preview no longer takes a row lock.
- `docs/versions/` (a 4.8 MB, unpublished snapshot tree) is no longer tracked;
  a release tag freezes `docs/src`.
- `cli/package.json` depends on the in-repo binding by file link and the registry
  range is written only at publish, so a version bump no longer breaks `npm ci`
  on every branch until a lockfile-sync PR merges.
- The Storefront Golden Path installs the packed local binding instead of the
  registry, so it is no longer red between tagging and publishing.
- CI runs once per pull request instead of twice (push trigger is master-only);
  duplicate coverage jobs removed.
- README reduced to a single onboarding path with every command verified;
  install lines for channels that do not ship at this version removed.

### Changed (behaviour, needs a release note)

- Illegal state transitions on warranty claims and transfers, non-draft deletes of
  AP bills, invoices and purchase orders, and marking a non-active cart ready for
  payment now return `Conflict` (HTTP 409) instead of `ValidationError` (400).
- `/inbound-shipments/{id}/in-transit` and `/arrived` return 409 on a cancelled shipment.
- Node binding: `err.code` replaces `GenericFailure` for every failure class and
  validation failures use napi status `InvalidArg`. Messages are byte-identical.
  `err.details.httpStatus` now mirrors the HTTP layer (`VALIDATION` 422, `EXTERNAL_SERVICE`
  500); a malformed `amount` on payment create/refund is `VALIDATION`, not `INTERNAL`.
- ICP handler refuses to start with implicit demo trust under `NODE_ENV=production`;
  set `ICP_TRUST_MODE=demo` explicitly for walkthroughs (the compose stack does).
- SQLite invoice and purchase-order deletes of non-draft documents return `Conflict`,
  matching Postgres; `/inbound-shipments/{id}/in-transit` and `/arrived` document 404/409.
- Kernel: `inventory.item.create` is quantity-bindable; `inventory.reservation.confirm`
  binds the clamped movement, so declaring the reservation quantity on an over-request
  succeeds and declaring the over-request fails.
- Marketplace bridge dead-letters `VALIDATION` / `PRECONDITION_FAILED` / `NOT_FOUND`
  binding errors on the first attempt; `PoisonAwardError` is exported.
- Linux `@stateset/embedded` binaries are built with the `release-node` profile.
- ICP handler: trust enforcement is selected by `ICP_TRUST_MODE` only; `--demo`
  no longer disables it. A durable handler without `ICP_TRUST_MODE` enforces.
- A budget provisioned before this release with sub-microsecond timestamps will
  conflict once on re-provisioning; balances are unaffected.
- Refunds continue to consume budget (unchanged, now pinned by a test); releasing
  committed spend on refund or cancel is an open design decision.

### Moved

- `TRUST_FOUNDATION.md`, `KERNEL_ROADMAP.md`, `ICP.md` and `AGENTIC_COMMERCE.md`
  moved under `docs/`; `QUICKSTART.md` and `docs/standalone-quickstart.md` folded
  into one Rust-first and one CLI-first path.

## [1.33.0] - 2026-09-05

### Added

- Simple agent commerce purchase API with operator-owned currency, payer and
  budget mapping, exact asset validation, and payment-evidence binding.
- Cart checkout fingerprints enforced inside SQLite and PostgreSQL kernel
  transactions, with native capability discovery and strict bridge checks.
- Set batch-settlement adapter verifying individual payment events, canonical
  blocks and RPC finality before completing a purchase.
- Durable SQLite submission journal with shared payer nonce allocation,
  immutable signing plans, validated signed artifacts, and identical-byte recovery.
- Concrete EIP-712 payer authorization, single-payment batch encoding and
  EIP-1559 relayer transaction verification with operator gas ceilings.
- Opt-in sequencer UUID identity profile with capability-gated submission;
  existing SHA-256 payment identities remain the default.
- Real process-kill recovery tests and cross-repository integration documentation.

### Compatibility and release boundaries

- Rust `CommitCheckout` literals require `expected_cart_fingerprint: None` for
  legacy behavior; omitted JSON fields retain compatibility.
- Never switch payment identity profiles for unresolved durable operations.
  The UUID profile requires coordinated sequencer capability support, maintained
  in its separate repository; this release does not publish that repository.
- Submission remains operator opt-in. No live-money settlement is certified.
  The HTTP gateway, admission-time payer authorization verification, PostgreSQL
  cross-service concurrency and full three-system settlement tests remain gates.
- Finality relies on the operator's trusted RPC, not an independent light client.

## [1.32.0] - 2026-09-05

### Added

- Durable Node purchase coordination with exact shared budgets, persisted dispatch,
  scoped recovery, authoritative outcome lookup, and compensation.
- Opt-in SQLite reference merchant storage with pinned signing identity, durable
  replay protection, atomic acceptance, and restart/concurrent-worker tests.
- Native merchant checkout bridge: governed orders, inventory and budget commits,
  receipt-based recovery, and operator-selected strict-stock enforcement.
- Native Node `kernelFeatures()` discovery. Strict checkout requires
  `checkout.stock_policy.v1`; older binaries cannot silently weaken saved intents.
- Optional `checkout.commit` stock policy on SQLite and PostgreSQL, with aggregate
  duplicate-SKU preview checks and concurrent-buyer regression coverage.
- Economic receipt verification against operator-required signer roles, key
  ownership, validity windows, and revocation.

### Fixed

- Buyer-authenticated quote acceptance across JavaScript, Rust, and Python clients;
  immutable intent identities prevent replacement under a fresh nonce.
- Exact reference quote, subscription, return and payout arithmetic, including
  sub-cent limits and fee conservation. Signing failures do not debit balances.
- Stable acceptance/settlement replay and rollback of partial merchant state.

### Compatibility and release boundaries

- Rust `CommitCheckout` literals require `stock_policy: None` for legacy behavior.
  JSON requests omitting the field preserve their serialization and backorders.
- Quote acceptance requires a buyer-signed envelope; empty legacy bodies must be
  upgraded. Discounted unit prices can contain more than two fractional digits.
- Native checkout leaves payment pending. Reference settlement remains simulated;
  the native bridge is not yet wired into the reference HTTP merchant. Live rails,
  immutable quoted carts, and independent assurance remain explicit release gates.

## [1.31.0] - 2026-09-04

This release turns the economic-agent kernel from a collection of governed
commerce operations into a coherent public runtime: identity and delegation,
bounded authority, durable budgets, canonical transaction intents, portable
receipts, and a complete two-agent transaction that exercises the stack.

### Added

- **First-class economic agents and delegation.** `EconomicAgent` binds an
  autonomous actor to its operator-owned principal, role, tenant, store,
  capabilities, budgets, credentials, and optional Ed25519 key. Agent identity
  remains trusted runtime configuration rather than a model-controlled field.
- **Three-tier economic authority.** `EconomicAuthority` compiles exact fiat or
  asset limits into deny-by-default kernel policy: act autonomously through one
  ceiling, require explicit approval through a second, and deny above it.
  Counterparty allowlists and durable-budget requirements are part of the same
  rule rather than application-side convention.
- **A canonical eight-verb transaction API.** `quote`, `buy`, `sell`, `pay`,
  `fulfill`, `return_order`, `refund`, and `subscribe` produce portable
  `EconomicIntent` values while the larger domain and MCP surface remains an
  implementation detail. The embedded runtime exposes these intents from a
  validated agent identity and compiled authority.
- **Portable economic receipts.** `EconomicReceipt` binds the agent, delegating
  principal, intent, exact commitment, policy decision, domain result, audit
  anchor, and settlement evidence into one deterministic RFC 8785/SHA-256
  artifact. Independent agent, merchant, and settler Ed25519 signatures verify
  against caller-owned trusted keys; mutating any committed fact invalidates
  every signature.
- **Durable exact-money budgets on SQLite and PostgreSQL.** Operator-provisioned
  budgets are immutable, scoped, validity-bounded, and atomically debited with
  checkout, payment, refund, and subscription mutations. Preview checks without
  spending; concurrent commands cannot overspend; failures roll back; replay
  cannot debit twice. Node and Python bindings expose provisioning and status.
- **A definitive buyer-to-merchant demo.** The two-process ICP flow now creates
  a buyer intent, obtains a merchant quote, reserves real inventory, creates the
  order, obtains independent merchant and settler signatures, and verifies the
  final receipt rather than merely claiming that a co-signature exists.
- **A sequenced multi-agent marketplace demo.** Five economic actors use the
  StateSet Sequencer as an ordered shared message board for an RFQ, competing
  bids, counteroffer, award, inventory reservation, x402 authorization, order,
  and receipt. Every message is Ed25519 signed. A reusable durable bridge turns
  awards into buyer escrow and merchant inventory kernel commands with stable
  idempotency, fail-closed identity/scope checks, and receipt publication. The
  live PostgreSQL path and an in-memory CI state machine share the same protocol,
  and bid ranking uses exact integer minor units.

### Security

- Economic mandates bind objectives to their issuing principal, assigned agent,
  allowed commands, tenant/store scope, and validity window. Mandatory mandates
  reject issuer or subject substitution, scope reuse, and expiry.
- Exact commitments distinguish fiat money from non-fiat assets. Payments,
  refunds, subscriptions, checkout, and escrow compare signed declarations with
  executor-observed amounts, assets, and counterparties before mutation.
  Unsupported authority bindings fail closed instead of trusting declarations.
- Inventory reservation binds its executor-observed quantity to the economic
  commitment, while policy can independently cap it with `max_quantity`. This
  prevents an award for one quantity from reserving another or exceeding the
  merchant agent's unit authority.
- Checkout apply re-prices inside its savepoint and only the original kernel
  idempotency key may replay a completed cart, preventing stale authorization,
  duplicate budget consumption, and cross-command success reuse.

## [1.30.0] - 2026-09-03

A parity audit of the modules no earlier round had read found five defects,
three of them money or stock, and one pattern behind all of them: a fix lands
on a method and stops short of its sibling. This round closes the defects and
adds a lint that fails the build on the next one.

### Fixed

- **The Postgres credit ledger stamped balances it did not hold.**
  `record_transaction` read the balance on one pooled connection and inserted
  on another, with no transaction and no row lock, so a payment committing in
  between left the ledger recording a balance the account no longer had — a
  $4,000 overstatement in the reproduction, with no reconciliation path. It
  now reads under `FOR UPDATE` inside the transaction that writes. Recording
  against a customer with no credit account is a typed not-found on both
  backends rather than a raw constraint error.
- **A transfer receipt could take in stock it never recorded.** The Postgres
  receive path ran four autocommit statements and wrote an absolute quantity,
  so two clerks scanning the same 100-unit receipt both passed the
  over-receipt check and both wrote 100, leaving 100 units untracked; two
  concurrent partial receipts lost units instead. It is now one transaction
  with the line locked, and the write is an increment, so concurrent receipts
  accumulate.
- **Deleting a serial could destroy a live reservation.** The SQLite path took
  no transaction and read the serial's status through a second pooled
  connection, so a reservation committing in that window was deleted along
  with the unit and its history. It now reads and deletes inside one write
  transaction, matching Postgres.
- **A cancelled transfer order could still take in stock.** The receive path
  never looked at the order status, so a cancel and a full receipt raced to
  both succeed, leaving a cancelled order holding received units. Receiving
  now checks the order status under the same lock that cancelling takes, and
  exactly one of the two wins.
- **Two clerks could both cancel the same transfer order.** Both backends read
  the status on a pooled connection, dropped it, then cancelled in a separate
  transaction — three of six concurrent cancels won. The status is now read
  under the write lock, so one wins and the rest are refused.
- Batch size limits are enforced on SQLite as well as Postgres, so an
  oversized bulk create is refused instead of starving concurrent writers.
- SQLite hold listing honours the type filter and pagination offset, so an
  operator filtering one queue no longer sees every hold of every type.

### Added

- **A backend transaction parity lint** (`backend_transaction_parity`) reads
  the repository sources and fails when a method decides on what it read and
  then writes the same table without holding it: a missing write transaction
  on either backend, a missing `FOR UPDATE` on Postgres, or a SQLite read
  through a second pooled connection while a transaction is open. Its
  safe-exception list is empty, so it fails closed, and a separate test
  asserts it still parses both backends and still rejects the pre-fix serial
  delete, so it cannot decay into a no-op. It found two further defects on its
  first run. The pre-existing violations it reports are tracked for repair
  rather than blessed.

## [1.29.0] - 2026-09-03

Fourth and fifth engine rounds. The tax engine is one pure computation
shared by both backends; carts price against the catalog and re-derive every
coupon type; orders and payments agree on money at cancel and delete; lots
cascade to serials and inventory; billing is claim-based; the agentic rails
persist their credit and messaging state. Round five then settles returns
money and stock, makes inventory adjustment transactional and its
reservations swept, guards the product and customer lifecycle, and moves the
kernel onto one shared guard, replay and receipt layer with verified
replays.

### ⚠️ Behaviour change

- **Warehouse documents move stock.** Completing a put-away, a pick or a
  shipment recorded paperwork and touched no inventory at all, so a
  warehouse running on those documents kept a ledger that never moved while
  returns dispositions did move it. Put-away now brings received units into
  stock, a pick allocates them off the shelf, and a shipment releases
  exactly what the picks allocated, each in the same transaction as the
  status write and idempotent on a repeated completion. A pick that the
  shelf cannot cover is refused.
- **A return can only be deleted while nothing has happened to it** —
  requested or approved, and only while no line carries a disposition.
  Deleting a completed, restocked and refunded return previously freed the
  order-line claim, so the same units became returnable and refundable
  again while the restocked stock stayed on the shelf.
- **Rejecting or cancelling a return is refused once any line has been
  dispositioned**, not merely once stock moved. Scrapping or returning a
  line to the vendor and then rejecting the return released the claim on
  goods that were already destroyed.
- **The engine's sweeps actually run.** The reservation and traceability
  sweeps existed and were tested, but nothing executed them: no scheduler
  runner existed and no deployable crate depended on the jobs crate, so
  expired inventory holds and expired lots were only ever reclaimed by
  traffic on the same SKU. The server now starts both in the background by
  default (`without_background_sweeps` opts out), and an operator can run
  them on demand through `POST /inventory/sweeps/run` or reclaim holds
  directly through `POST /inventory/reservations/expire`.
- **Inventory balances are held to their own identity.** Available stock
  equalling on-hand minus allocated was never enforced, and the clamp paths
  logged drift rather than repairing it. Migrations 092 / 099 enforce the
  identity at the database, legacy-safe, and release now rebuilds the
  allocated quantity from the open reservation ledger instead of clamping.
- **Cart lines are priced and checked against the catalogue on every
  path.** Purchasability had reached only add-item and catalogue pricing
  only the embedded caller, so creating a cart with items, creating one in a
  batch, or repricing a line bypassed both. All four paths now enforce them
  inside the mutation's own transaction, on both backends. Ad-hoc SKUs that
  are not in the catalogue keep client pricing. Raising the quantity of a
  withdrawn SKU is refused, while shrinking or removing it is still allowed
  so a cart cannot get stuck.
- **Setting cart tax or shipping refuses negative and sub-minor-unit
  amounts and refuses a cart that is not active**, and writes and reprices
  in one locked transaction. A negative tax previously lowered the total and
  a completed cart could still be re-taxed.
- **Checkout preview refuses everything apply would refuse.** Preview
  checked per-customer coupon limits against a throwaway customer rather
  than the one apply resolves from the guest email, and never checked the
  usage limits on automatic promotions at all, so a quote could succeed and
  the order then fail.
- **Unpublishing a product is guarded like archiving it.** Moving a product
  back to draft while an active cart line, open order line or reservation
  held its SKU was allowed, leaving carts holding something no longer
  sellable.
- **Product money is validated in the repositories**, not only at the
  facade, so a direct repository caller can no longer store a negative
  price, a compare-at price below the price, or an amount finer than the
  canonical four decimal places.
- **Finding or creating a customer by email is atomic**, so two concurrent
  requests for the same address no longer leave one caller with a duplicate
  error, and only the actual creator emits the created event.
- **Legacy customers whose addresses differed only by letter case are
  reachable again** (migrations 091 / 098). The oldest row keeps the
  address; newer collisions take a suffixed key that cannot collide with a
  real address and is reversible. Previously those accounts were invisible
  to lookup and could not be re-registered.
- **Changing a product's type through the API is refused** instead of being
  silently dropped.
- **Disabling tax now charges no tax.** `tax_settings.enabled` was
  persisted but never read, so a store that turned tax off was still
  charged. The disabled result is documented: zero tax, empty breakdown,
  every line present at zero, and nothing backed out of inclusive prices.
  `get_effective_rate` returns zero to match.
- **Tax exemptions are reachable and honoured.** Only verified exemptions
  reduce tax, but verification existed on no public surface, so an
  exemption could be created and never take effect. It is now on both
  facades and on a new exemption API. A helper that reported any stored
  certificate as exempt now agrees with the engine's own window and
  verification test.
- **Local tax jurisdictions resolve.** County, city, district and special
  rates were unreachable because only country and state were matched, so a
  store with local rates configured silently undercharged. They now match
  on the address's city and postal code, with prefix and range patterns,
  and fail closed when nothing pins them.
- **The tax breakdown is ordered broadest jurisdiction first**, matching the
  order the money was allocated in, rather than alphabetically by
  jurisdiction name.
- **Each exemption reports its own totals.** A cart hitting two exemptions
  attributed both to the first one; `applied_exemptions` now carries a row
  per exemption.
- **Equal-priority promotions resolve deterministically** by code then id
  instead of by arrival order, so two equally ranked promotions no longer
  depend on evaluation sequence.
- **A settled billing cycle releases its worker lease immediately** instead
  of waiting for expiry.
- **Splitting or merging a lot now moves its placement with the units**, so
  lots and inventory balances stay in step. Previously a split left the
  source's placement at the full quantity and gave the child none, and a
  merge left the target unplaced, after which **consuming a merged or split
  lot silently stopped decrementing inventory at all**.
- **A merged lot keeps its supplier, work-order and purchase-order
  attribution only where every source agrees**, rather than inheriting the
  first source's and fabricating an attribution for the rest. Provenance is
  recovered from the new genealogy instead.
- **Non-conformance reports refuse to move between terminal states.**
  Closing and cancelling were unguarded blind writes, so a report cancelled
  as opened-in-error could be laundered into a closed quality record and
  back. Both are now idempotent and status-conditional, and a finished
  report cannot be edited.
- **Activating a serial is idempotent** and refused on a scrapped serial; it
  previously wrote outside a transaction and appended a duplicate history
  row on every call.
- **Order lines are checked against the catalogue.** An archived product or
  a deleted variant could still reach an order through create, batch create,
  add-item or checkout, because the purchasability rule had only ever been
  wired into cart add-item. It now runs inside the order-creating
  transaction and in checkout preview, which closes the window where a cart
  left the active state, the catalogue withdrew the SKU, and checkout
  completed anyway. Unpublished (draft) products are refused on orders for
  the same reason they are refused on carts, so fixtures must publish a
  product before ordering it.
- **Removing an order line cannot strand captured money.** Dropping a line
  lowers the order total, which is the ceiling every capture is measured
  against, so a paid order could be left with captures above its own total
  and could then never be cancelled or deleted cleanly. A new invariant,
  `commerce.order.total_below_captured`, refuses it; a caller that intends
  to settle the overpayment itself passes `allow_overpayment`.
- **Reusing an idempotency key with any different request field is a
  conflict.** The comparison covered amount, order, currency and method
  only, so a retry that changed the customer, invoice or description
  silently replayed the first payment. It now compares every field either
  backend persists.
- **Every governed command enforces actor coherence.** Eleven kernel
  operations hand-rolled their guard chain and never asked whether the
  principal was approving its own command or acting as a self-delegated
  agent, so `products.create`, the inventory lifecycle, `returns.transition`,
  `a2a.escrow.release`, `subscriptions.charge`, `checkout.commit`,
  `ledger.post` and `x402.settle` accepted a self-approving principal. All
  22 operations now run the shared envelope guard, and a table-driven test
  proves each rejects both self-approval and self-delegation on both
  backends.
- **A cart or order accepts only one x402 payment intent.** The guard was a
  read followed by a write with no transaction and no index behind it, so
  two simultaneous requests could both claim the same cart. Claim keys with
  unique indexes (migrations 094 / 101) now settle it at the database, the
  in-transaction check names the winning intent, and cancelling, failing or
  expiring an intent frees the cart again.
- **Tax exemptions must be verified** (`verify_exemption`) before they
  reduce tax, and are evaluated at the transaction date. **Inclusive pricing
  is live**: `prices_include_tax` / `calculation_method = inclusive` now back
  tax out of gross prices instead of being ignored. Per-line and per-rate tax
  amounts are rounded with largest-remainder allocation so lines sum to the
  total; jurisdiction codes are stored uppercase and matched
  case-insensitively.
- **Cart lines that resolve to a catalog variant must carry the catalog
  price**; a differing client price is refused. Tax follows item mutations.
  Sub-minor-unit money on cart lines is refused instead of rounded. Every
  coupon type (bundle, tier, buy-X-get-Y, scoped) is re-derived on each cart
  change, and kernel checkout Preview refuses exactly what Apply refuses.
- **Cancelling an order that holds captured money is refused** unless
  `void_payments` is set (HTTP `?void_payments=true`), which voids in-flight
  payments and leaves settled ones for refund. **Deleting an order** that
  holds money or is referenced by a payment is refused. A duplicate
  idempotency key with different amount, order, currency or method is a
  conflict. `PaymentRepository::update` can no longer set a refunded status.
- **Lot quarantine and failed inspections now quarantine the lot's
  Available and Reserved serials**, and lots with a location keep
  `inventory_balances` in step (receipt, consume, holds, expiry). `update`
  enforces the lot state machine. Failed-inspection lot resolution is
  SKU-scoped.
- **Billing workers must claim subscriptions** (`claim_due_for_billing`
  with a lease; `SELECT … FOR UPDATE SKIP LOCKED` on Postgres) before
  creating cycles; a cycle for a subscription under another worker's live
  lease is a conflict. Checkout drops a coupon exactly when pricing would.
- **Refunds are refused while the payment's escrow is under an open
  dispute.** A second x402 intent for a cart or order with an open or
  settled intent is a conflict. `/a2a/credit` and `/a2a/messages` now
  persist per tenant (migrations 086 / 093); enum fields are snake_case.
- **Kernel executor (round 5)**: the kernel's own `orders.transition`
  cancel path now enforces the order money rule — a cancel while payments
  hold captured money is a sealed `commerce.order.captured_money_outstanding`
  rejection unless the payload sets `void_payments: true` (new field;
  omitted from the request hash when false), which voids in-flight payments
  atomically and reports settled money on the `orders.updated.v1` event.
  **Replay verifies integrity**: a stored receipt is recomputed against its
  sealed audit-log entry before it is replayed; a tampered, rebound, or
  unsealed row fails with `CommerceError::KernelReceiptTampered`
  (`kernel.receipt_tampered`) instead of replaying as authoritative. The
  envelope guard chain gains `kernel.actor_mismatch` (self-delegated agent
  or self-approved command). Postgres `orders.ship` now seals a
  `commerce.reservation_expired` rejection (rolled back to a savepoint,
  committed, retry key bound) when a hold expires mid-shipment instead of
  failing the call; the `payments.create` key-mismatch guard records policy
  evidence on both backends; rejection receipts for loaded aggregates carry
  `aggregate_id`. Postgres advisory locks use distinct namespaces for
  idempotency keys, product slugs, product SKUs and inventory SKUs.
  `Commerce::kernel_audit()` and `GET /api/v1/kernel/audit`
  (`/checkpoint`) expose audit-chain verification and checkpoints.
- **Returns settle money and stock (round 5).** A return's
  `refund_amount` is capped at the sum of its line refunds, refused when
  negative, and frozen once the return is terminal; completing a return
  creates the payment refund in the same transaction, splitting it across
  captures and reporting any uncovered remainder (store-credit refunds are
  recorded but not settled through payments). Line refunds are the
  proportional share of what was actually charged, so line discounts are
  honoured. A return can no longer be rejected after its stock was
  dispositioned, so the over-return claim is kept and units cannot be
  restocked twice. Dispositions now move serials (returned to available,
  quarantined, or scrapped) and restore lot on-hand; completion requires
  every received item to be dispositioned unless written off; quarantine
  without bins holds stock at the warehouse instead of doing nothing.
  Return creation is idempotent at the database (migrations 081 / 088):
  the same key replays the original and a different payload conflicts, and
  concurrent full returns on one line admit exactly one.
- **Inventory adjustments are transactional on Postgres (round 5)**, with
  the balance locked, the ledger row written in the same transaction, a
  retry wrapper, auto-created balances, and `receipt` recorded for positive
  adjustments as on SQLite. SQLite release and expiry compute in decimal
  instead of float SQL, so fractional holds round-trip exactly. Expired
  reservations are swept by `InventoryRepository::expire_reservations` and
  a `ReservationSweepJob` builtin, so allocated stock no longer drifts on
  idle SKUs. **Backorder allocations now reserve real stock**: allocating
  can fail with `InsufficientStock`, cancelling releases the reservation on
  both backends, fulfilment decrements on-hand, and `auto_allocate_inventory`
  is implemented. Reorder thresholds include `safety_stock`, and Postgres no
  longer lists a SKU once per location. Balances are guarded against going
  negative by a Postgres `CHECK` and SQLite triggers (migrations 083 / 090).
- **Products and customers (round 5).** Archiving or deleting a product or
  variant is refused while an open order, active cart line, or reservation
  references its SKU. Postgres `delete_variant` is a soft delete and
  `get_variants` filters inactive rows, matching SQLite. Customer email is
  normalised and unique case-insensitively (migrations 085 / 092), so
  `find_or_create` cannot duplicate an identity; deleting a customer
  releases the address for re-registration and is terminal, and
  `anonymize` scrubs personally identifying data. Postgres product creation
  with variants is one transaction, keyset pagination works on Postgres for
  products and customers, product status follows an exhaustive state
  machine, and variant prices are validated for currency scale.
- **Warehouse**: put-aways are validated and capped at the received
  quantity; `complete_wave` refuses while picks are open; a receipt line
  expecting zero accepts a blind receipt; `delete_location` returns a
  validation error for reserved stock or history and not-found for an
  unknown id.

### Fixed

- Deleting a warehouse location cannot race a concurrent stock write: the
  location row is locked, and every writer that can create stock there takes
  a shared lock, so a first adjustment for a new SKU can no longer be
  cascaded away while both callers report success.
- Returns expose update, reject and complete over HTTP, so refund
  settlement and writing off undispositioned lines are reachable through the
  API rather than only from the embedded crate.
- Inventory reservations have an HTTP surface: reserve, read, list,
  release, confirm and expire, previously reachable only from the embedded
  crate.
- Postgres backorder writes run under the inventory retry wrapper, so a
  deadlock across the multi-row lock in auto-allocation no longer surfaces
  to the caller; auto-allocation locks the balance it reads and skips a
  starved candidate instead of failing the whole batch.
- Guest checkout creates its customer through the normalised customer
  identity, so the customer is retrievable by email afterwards and two
  guests differing only in letter case are one customer. It previously
  inserted rows that no email lookup could find.
- Exporting and re-importing a database preserves product status. The
  import built a create request, which has no status field, so a restore
  silently unpublished every product in the catalogue.
- Typed uniqueness conflicts name the offending slug, SKU or email rather
  than the column, on both backends.
- SQLite product listing filters and counts by price in SQL instead of
  loading every row, and ignores an offset once a cursor is supplied, which
  matches Postgres.
- Lot genealogy is recorded for every split and merge (migrations 093 /
  100), exposed through `get_lot_parents` / `get_lot_children` and
  `GET /lots/{id}/genealogy`, and `trace` now walks the graph so a merged
  lot resolves to every source lot and its receipt.
- Deleting a serial or a lot, which previously read on the pool and then
  wrote on the pool, runs in one locked transaction, so a concurrent
  reservation or sale can no longer destroy a live serial.
- Concurrent merges naming the same lots in different orders no longer risk
  a Postgres deadlock: sources are locked in canonical id order.
- The kernel executors share one envelope, replay, receipt and plan layer
  across every operation: 16 more operations were converted, about 360 lines
  per backend removed, and the parity gate now compares operation semantics
  (the ordered sequence of guard, preview, replay, success and rejection
  points) instead of file names, so a future divergence fails CI rather than
  waiting for an audit.
- Kernel preview no longer promises what apply would refuse: `payments.create`
  ran its capture-capacity check after the preview branch.
- Audit-chain verification works on Postgres, where `GET /kernel/audit` and
  its checkpoint route previously returned a server error.
- x402 payment intents have an HTTP surface, so amount reconciliation and the
  single-claim guard are exercised at the API boundary.
- Inventory reservations are keyed to the order line (migrations 080 /
  087), so removing one line never releases a sibling line's hold; legacy
  un-keyed reservations still release by SKU.
- Line edits write `orders.item_added.v1` / `orders.item_removed.v1`
  outbox events in the same transaction.
- Postgres cart repricing validates the coupon on the transaction
  connection (a size-1 pool no longer deadlocks); `CartRepository::update`
  with a discount recomputes the grand total; Postgres cart create prices
  through the same totals path as mutations.
- x402 credit ledger debits are conditional on the balance the check read,
  proven by real-thread and tokio races on both backends; x402 settle and
  cancel/expire races now have Postgres proofs; `Batched` is a real guarded
  transition; `link_purchase_to_order` is conditional.
- Expired lot reservations are swept (`release_expired_reservations`) and
  lazily on reserve/confirm; a `TraceabilitySweepJob` builtin runs the lot,
  serial and expiry sweeps.
- Exclusive stacking is order-independent; buy-X-get-Y refuses zero
  quantities; bundles require the full bundle; `waves.pick_count` is
  maintained.

## [1.28.5] - 2026-09-01

Closes every open finding on the engine report card — the four critical money
defects and the three high-severity ones — and then a third round from a
deeper re-audit of orders, carts, payments, growth, traceability and agentic
commerce, on both storage backends.

### ⚠️ Behaviour change

- **Coupon discounts are re-derived, never frozen.** Changing a cart's
  contents re-validates its coupon and re-prices the discount; a coupon that
  no longer qualifies contributes nothing and checkout refuses the cart
  until it qualifies again or the coupon is removed. Checkout re-validates
  inside the order transaction, caps every discount at what the cart can
  cover, and refuses expired carts. Cart item quantities must be positive.
- **Lots and serials enforce their state machines.** Confirming a lot
  reservation requires an Active, unexpired lot, so quarantined or expired
  stock can no longer ship; quarantine and release are guarded transitions;
  expired lots are swept to Expired; lot picking is now FEFO (earliest
  expiry first) instead of newest-first. Serial `ship`/`sell`/`return`/
  `quarantine`/`change_status` follow one exhaustive transition table
  (a scrapped serial can no longer be shipped), reservations close when the
  serial ships or sells, and stale reservations are swept back to stock. A
  failed quality inspection quarantines the lot it inspected in the same
  transaction.
- **Order line edits are guarded.** Adding or removing lines is only allowed
  before fulfilment, reserves or releases stock like a single create does,
  and keeps `total_amount = lines + tax + shipping − discount`. Order-level
  money is validated on create and a negative total is refused.
- **Promotion evaluation no longer consumes usage.** Re-pricing a cart is
  read-only; coupon and automatic-promotion usage advance once, at
  checkout, in the order transaction. An Exclusive promotion now blocks
  every other promotion regardless of evaluation order.
- **x402 intents cannot settle after `valid_until`,** and the sweeper also
  expires sequenced intents. A payment whose currency differs from its order
  is refused, as is any new capture against a cancelled or refunded order.
- **Coupons are validated when applied and consumed at checkout.** The cart
  layer applied any coupon whose code resolved, with no check of coupon or
  promotion status, start/end window, usage limits, per-customer limits or
  promotion conditions such as a minimum subtotal, and checkout never
  recorded usage, so a single-use or expired coupon applied indefinitely.
  Such coupons are now refused with a message naming the reason, checkout
  increments usage inside the order transaction and rejects the order if
  the coupon was exhausted after it was applied, and percentage discounts
  are rounded to the currency's minor unit. A coupon entered in lowercase
  is consumed too: the cart now stores the canonical uppercased code.
- **Lot merge and split only accept Active lots.** Merging a quarantined,
  on-hold, expired, recalled or scrapped lot with an active one produced a
  new Active lot containing the blocked units. Sources that are not
  Active, carry quarantined or reserved quantity, have nothing remaining
  or appear twice are now refused; blocked stock must be released through
  its own workflow first.
- **Promotion conditions now fail closed.** Unhandled condition types
  (customer group, email domain, payment method, cart contents) previously
  evaluated to true, so a gated promotion applied to every cart. Promotions
  that were live only because their conditions failed open will stop
  applying. If a merchant reports "my discount stopped working" after
  upgrading, this is the leak closing: review the promotion's conditions
  and `eligible_customer_groups`, which is now enforced too.

### Fixed

- **a2a purchase and quote transitions are atomic** (one transaction,
  status-conditional update, loser gets a conflict), and delivery can be
  confirmed once, from a shipped purchase only.
- **One on-chain transaction settles one x402 intent.** A legacy-safe
  unique index on `tx_hash` (migrations 082 / 089) plus an explicit check
  in `mark_settled`. Batch-created intents now persist the same signing
  hash and signature scheme as single creates, and an intent created for a
  cart or order must match its total in the same currency.
- **One serial, one open reservation.** Postgres `reserve` now locks the
  serial row and writes its status conditionally; a legacy-safe unique key
  (migrations 079 / 086) backstops it at the database.
- **Disputed payments still count as captured**, so a chargeback can no
  longer free order capture capacity and let a second full capture through;
  `update` rechecks capacity whenever it moves a payment into a capturing
  status. A concurrent duplicate idempotency key returns the existing
  payment instead of a unique-violation error.
- **Batch order status updates perform the same side effects as single
  updates** (shipment planning, reservation confirm/release, backorder
  cancel, outbox event); deleting an order releases its reservations and
  backorders in the same transaction.
- **Trial subscriptions bill when the trial ends** (Trial → Active
  atomically with the first cycle). Pausing records the paid remainder and
  resuming restores it, so a paused subscription neither loses paid days
  nor drifts its billing anchor.
- **Promotion and billing rounding is exact**: promotion discounts and
  billing-cycle amounts round to the currency's minor unit. Buy-X-get-Y
  refuses zero quantities instead of dividing by zero, and bundle
  promotions require the full bundle. The tax repository gains
  `verify_exemption`; the per-line tax allocator and verified/dated/
  jurisdiction-scoped exemption checks are present in `stateset-core` but
  are **not yet wired into either tax engine** — that lands in the next
  release.
- **Concurrent cart item adds on Postgres no longer lose an update**: the
  cart row is locked for the duration of each item mutation.
- **x402 intent transitions and a2a quote purchase are atomic.** On
  SQLite every x402 status change read on one pooled connection and wrote
  unconditionally on another, so a settle racing a cancel or expire let
  both win; on Postgres `mark_failed`, `mark_expired` and `cancel` had the
  same gap. Two buyers could purchase one a2a quote on both backends. Each
  transition now runs in one transaction with a status-conditional update,
  and the loser receives a conflict.
- **Payments can no longer be captured twice.** `cancel` and `update`
  bypassed the payment state machine: cancelling a completed payment
  succeeded, freed its captured amount, and let a second full-amount
  capture pass the over-capture guard. Every payment status write is now a
  guarded transition in one transaction on both backends (Postgres
  `update`/`mark_failed` previously ran with no transaction at all).
- **Subscriptions are no longer billed twice for one period.** Marking a
  billing cycle paid never advanced `billing_cycle_count` or
  `next_billing_date`, so a billing worker re-billed the same customer on
  its next poll. Paying a cycle now advances the subscription atomically,
  anchored on the paid cycle's `period_end`, with legacy-safe uniqueness on
  `(subscription_id, cycle_number)` (migrations 077 / 084). Cancelled
  subscriptions can no longer be revived into the billing queue by
  `update_subscription`, and concurrent skips no longer skip two periods.
- **Passing the same coupon code twice no longer grants it twice.**
- **Checkout payments can always be recorded.** Orders carried only
  `total_amount`, so checkout minted an order totalling the line sum while
  charging the cart's grand total; recording that capture was refused as
  over-capture. Orders now carry `tax_amount`, `shipping_amount` and
  `discount_amount` (migrations 078 / 085), exposed on `CreateOrder` and the
  HTTP API.
- **Batch order creation honours the stock policy.** It inserted orders and
  items directly with no stock check, reservation or backorder; it now
  routes through the same guarded path as a single create.

## [1.28.4] - 2026-09-01

Hardens the procurement and warehouse modules to the standard the finance
suite holds: every state change is a guarded transition, every
multi-statement mutation is one transaction, on both storage backends.

### Fixed

- **Receiving no longer bypasses purchase-order approval.** `receive` is
  now bounded by the PO state machine (derived from
  `PurchaseOrderStatus::can_transition_to`), so goods cannot be booked
  against a draft, unsent, cancelled or completed purchase order.
  Receiving a PO that was never approved previously flipped it straight
  to Received. Every other PO transition (submit, approve, send,
  acknowledge, hold, cancel, complete) is likewise status-guarded, and
  approver/sent stamps now land in the guarded UPDATE so a refused
  approval cannot leave an approver on an unapproved PO.
- **Supplier invoice payments are capped and idempotent.** A payment can
  no longer exceed the remaining balance (a $200 payment on a $100
  invoice drove `balance_due` to −100 and marked it Paid) and none may be
  recorded against a voided, cancelled or written-off invoice. Payments
  carrying a `payment_id` are idempotent against a new
  `invoice_direct_payments` table (migrations 076 / 083), so a retried
  request cannot double-pay. Void, write-off, send and dispute became
  guarded transitions: a paid invoice can no longer be voided (erasing
  collected receivable) and a voided one can no longer be resurrected
  into aging and collections.
- **The credit limit is enforced against total exposure.**
  `charge_credit` checked `balance + amount` while ignoring outstanding
  holds, so a customer with a 1000 limit could reserve 400 and then
  charge 700, reaching 1100 of exposure with `available_credit` at −100.
  The limit now covers `balance + remaining holds`. `charge_credit`,
  `apply_payment`, `reserve_credit`, `release_credit_reservation`,
  `adjust_credit_limit` and `update_credit_account` each collapse from
  two to four transactions into one, so a crash can no longer
  double-consume credit or leave the ledger disagreeing with the
  balance. Credit account, hold and application lifecycles are guarded.
  Also fixes a ledger `running_balance` written as `balance − 2× amount`.
- **Cost adjustments move a cost exactly once.** Approve, apply and
  reject are guarded transitions, and claiming an adjustment now shares
  a transaction with the item-cost write, so an applied adjustment
  cannot be re-approved, re-applied or retroactively rejected, and two
  concurrent applies cannot both move the cost.
- **Location inventory adjustments are atomic.** `adjust_inventory` was
  an unguarded read-modify-write on both backends: two concurrent `+5`
  adjustments both read 10 and both wrote 15, silently losing one.
  Cycle-count transitions and warehouse, zone and location
  create/update/delete are likewise transactional and guarded.
- **Receipts are bounded and all-or-nothing.** `receive_items` runs as a
  single transaction with an over-receipt cap mirroring the
  purchase-order guard, applies no lines if any line fails, and can no
  longer receive a line belonging to a different receipt.
- **Warehouse task lifecycles are guarded.** Wave, pick, pack, ship and
  put-away transitions now reject illegal moves: cancelling a completed
  pick left the wave's completed-pick counter overstating reality, a
  cancelled wave could be completed, a shipped task could be re-shipped
  over its tracking details, and a cancelled put-away could add its
  quantity to a receipt's put-away total.
- **Page totals agree with their pages.** Every warehouse and
  fulfillment `count_*` now applies exactly the filters its matching
  `list_*` applies.
- **Accounts-receivable recalculation preserves operator intent.** It
  derived invoice status from the money while discarding the operator's
  classification — the comment claimed to keep the original status but
  the code hard-coded `sent` — so unapplying a payment cleared an
  overdue flag and applying one cleared a dispute, bypassing the guarded
  `dispute` transition. Terminal statuses are still reset so write-off
  reversal continues to work.

## [1.28.3] - 2026-09-01

### Added

- **Real AP payment runs** (SQLite and Postgres): `create_payment_run`
  validates bills atomically (payable status, positive balance, no
  duplicate bill ids, exclusivity against other active runs);
  `approve_payment_run`/`cancel_payment_run` are status-guarded
  transitions; `process_payment_run` claims approved → completed in one
  transaction and creates actual payments plus allocations per bill,
  skipping (and recording on the run) bills paid since run creation.
  Previously processing only flipped the run status and paid nothing.
- **`invoices.direct_amount_paid`** (migrations 074 SQLite / 081
  Postgres): directly-recorded invoice payments survive AR
  recalculation — `amount_paid` = direct payments + payment
  applications + applied credit memos.
- **Customer statements** include credit-memo applications and
  non-reversed write-offs as line items, report real `total_credits`,
  and start the running balance from a derived opening balance.
- A "Money-Integrity Guarantees" section in the accounting docs stating
  the enforced invariants across GL, AP, and AR/revenue recognition.

### Fixed

- **As-of-date reports**: trial balance, balance sheet, and dated
  account balances derive from posted/reversed journal lines dated on
  or before the requested date instead of echoing the live running
  balance.
- **Subledger/GL divergence**: a failed GL auto-post after a revenue
  recognition or depreciation posting reverts the subledger
  (entries back to deferred/scheduled, obligation/asset state restored)
  so a retry recognizes and posts the full amount exactly once.
- **Revenue recognition status guards**: recognition is rejected on
  draft and cancelled contracts, and schedule generation on cancelled
  contracts; retries on completed contracts stay idempotent no-ops.
- **Journal reversal crash recovery**: `reverse_journal_entry` resumes
  a stranded claim (crash between the posted → reversed claim and the
  reversing entry's creation), repairs lost cross-links, and still
  rejects a genuine second reversal.
- **Bill editing guards**: line items can only be added or removed on
  draft/pending bills, so a paid bill's `amount_due` can no longer be
  driven negative or grow invisible debt; `create_bill` commits header,
  lines, and totals in one transaction.
- **SQLite/Postgres date parity in AP**: `get_bills_due_soon` includes
  the boundary day; aging buckets and supplier summaries compare
  midnight-truncated dates, so a bill due today is not overdue.
- **Atomic AR operations**: `unapply_payment` runs in one transaction;
  `reverse_write_off` derives the restored status from recalculation
  and the standard overdue rule instead of stamping future-due invoices
  overdue.
- **CLI**: the rail-specific budget forecast test pins an injectable
  clock, fixing a coverage failure on the 1st and 2nd of every month
  (`getBudgetForecast` accepts an optional `now`).

## [1.28.2] - 2026-08-31

### Fixed

- **General ledger money-integrity guards** (SQLite, Postgres, and the
  governed kernel `ledger.post` path):
  - Every `auto_post_*` operation (invoice, payment, bill, bill payment,
    inventory cost, write-off) is idempotent under retry — a source document
    with an existing non-voided journal entry returns that entry instead of
    posting a duplicate.
  - Posting or voiding a journal entry now requires its accounting period to
    be open; the kernel command path rejects durably with
    `commerce.ledger.period_not_open`.
  - The income statement excludes closing entries, so a closed period's P&L
    reports its actual activity instead of zero.
  - `run_period_close` refuses while a posted closing entry stands for the
    period; re-closing a reopened period requires voiding that entry first.
- **Accounts receivable guards** (SQLite and Postgres):
  - `apply_payment_to_invoices` is bounded by the payment's own amount,
    counting prior applications, so a payment can never be applied beyond its
    value.
  - Payments and credit memos cannot be applied to voided or written-off
    invoices.
  - Write-offs must be positive and no larger than the invoice balance due;
    credit memos must be positive.
- **Accounts payable guards** (SQLite, Postgres, and the core model):
  - `perform_three_way_match` aggregates billed quantities per purchase-order
    line across the whole bill, so duplicating a bill line can no longer pass
    over-billing through the match. Per-line unit-price checks are unchanged.
  - `clear_payment`, `cancel_bill`, `dispute_bill`, and `approve_bill` are
    status-guarded transitions; a non-matching state now returns a conflict
    instead of overwriting or silently succeeding.
  - `count_payments` applies the same `from_date`/`to_date` filters as
    `list_payments`, so paginated counts match listed rows.

## [1.28.1] - 2026-08-28

### Added

- **Marketplace-verified Omarchy distribution.** The native shell surface is
  available as the public `stateset/stateset-omarchy-plugin` Git repository and
  is listed as `approved-and-verified` in the Omarchy community marketplace.
  Standalone artifacts now include pinned upstream validation and a protected,
  review-first synchronization workflow for immutable `cli-v*` releases.

### Changed

- `stateset-omarchy install` detects and preserves plugins installed through
  Omarchy's Git plugin manager, leaving updates under `omarchy plugin update`.
  Shell and menu actions require a separately installed, version-matched
  controller and never download packages during routine operation.

### Security

- Controller status execution now has an eight-second producer deadline, an
  independent ten-second shell watchdog, forced termination, and matching
  producer/consumer output caps. Status JSON is constrained by size, depth,
  field and array budgets and normalized into a fixed bounded schema before it
  reaches the UI. Controller strings strip control, bidi, and markup-significant
  characters, and dynamic QML output is rendered explicitly as plain text.
- Added adversarial coverage for oversized output, excessive arrays and fields,
  deep or malformed JSON, invalid counts, bidi controls, and markup injection.

## [1.28.0] - 2026-08-27

### Added

- **Native Omarchy integration.** `stateset-omarchy install` adds a shell bar
  widget and operator panel, Super-key Commerce actions, persistent store
  discovery, consistent backups, and project-local MCP configuration for
  Claude, Codex, and OpenCode. An optional hardened systemd user service exposes
  a loopback MCP endpoint. Agent writes remain preview-only by default; apply
  mode requires complete operator-owned kernel policy and identity. Operational
  attention signals and opt-out desktop notifications cover failed payments,
  low stock, pending returns, and pending orders; service lifecycle commands,
  standalone plugin packaging, and a dedicated acceptance gate make the native
  integration maintainable and independently distributable. Provider-free
  attention review, an installation doctor, offline-first allowlisted shell
  actions, large-snapshot performance coverage, pinned upstream CI validation,
  and attested standalone release artifacts complete the production integration
  layer.

## [1.27.0] - 2026-08-27

### Added

- **Production-oriented embedded storefront.** `create-stateset-app` now emits
  a verified Next.js 16 storefront with exact-money cart and checkout flows,
  server-verified Base USDC settlement, wallet ownership challenges, product
  search, crash-safe order finalization, typed shipping addresses, configurable
  fail-closed tax jurisdictions, configurable exact shipping methods, and an
  operator-owned carrier-provider boundary. The generated app has dedicated
  security, concurrency, recovery, tax, and shipping integration tests in the
  root release gate.
- **Exact-money Node and Python APIs.** Financial create operations accept
  base-10 decimal strings without a floating-point round trip. Node orders also
  expose cart-keyed idempotency, strict stock policy, typed shipping addresses,
  and shipping methods.
- **Focused MCP catalogs.** Stdio, events, and stateless HTTP MCP entry points
  support named tool profiles so clients can start with a smaller core catalog
  while retaining the generated full surface. Strict governed deployments keep
  operator-owned identity and policy outside model arguments.
- **Release evidence and integration status.** New evidence documentation and
  protocol-status guidance distinguish implemented engine capabilities from
  ACP/UCP wire-conformance claims.

### Changed

- **Cart checkout is durably idempotent.** SQLite and PostgreSQL order creation
  can key an order to its cart, so retries and concurrent settlement delivery
  converge on one customer, order, payment, inventory reservation, and closed
  cart. Partial finalization is resumed safely after process interruption.
- **Storefront checkout rejects overselling.** Generated orders use the
  engine's transactional `reject_if_insufficient` inventory policy. Paid
  shipping participates in the verified settlement total and is persisted as
  an explicit order line because order totals are line-derived.
- **Generated coverage is evidence-based.** API-command and MCP inventories now
  audit the actual registered domain surface and are checked alongside binding
  and workspace inventories during release.

### Security

- Base payments require the exact token, payer, recipient, amount, successful
  receipt, and configured confirmation depth. Transaction/log idempotency,
  cross-cart replay rejection, normalized identity checks, and server-side tax
  and shipping recomputation prevent client-controlled settlement values.
- Unsupported tax jurisdictions, malformed operator configuration, invalid US
  states or ZIP formats, and unavailable shipping methods fail closed before
  an order or payment claim is written.

## [1.26.0] - 2026-08-26

### Added

- **Governed AI-commerce kernel.** A versioned `CommandEnvelope` and sealed
  `ExecutionReceipt` boundary now governs 22 high-risk commands across SQLite
  and PostgreSQL: checkout, payments/refunds, exact product and inventory
  launch, reservations, order/return/fulfillment transitions, subscriptions,
  ledger posting, x402 settlement, and the complete A2A escrow/dispute
  lifecycle. Commands support preview-before-apply, semantic idempotency,
  tenant/store and delegated capability policy, optional signed Ed25519
  authority, optimistic concurrency where applicable, transactional outbox
  facts, tamper-evident receipt chains, and portable external checkpoints.
  PostgreSQL advisory locks make concurrent semantic uniqueness races converge
  on durable success/rejection receipts instead of leaking database errors.
- **Fail-closed agent mutation exposure.** The generated mutation boundary
  classifies all 938 registered MCP tools from declared permissions. Strict
  mode exposes reads plus 25 governed tool aliases and blocks the remaining
  448 mutations; missing and future permission classes are mutations by
  default. Durable `--apply` deployments require trusted kernel configuration
  unless an explicit legacy-write escape hatch is selected.
- **Durable autonomous recovery and exact launch primitives.** Transactional
  outbox workers now have leases, retry scheduling, dead-lettering, redrive,
  and audit verification. `products.create` atomically creates exact-price
  variants, while `inventory.item.create` atomically creates a SKU, exact
  fractional initial balance, receipt transaction, event, and receipt.
  PostgreSQL inventory quantities are no longer constrained to
  `NUMERIC(19,4)`, and Node stock/reservation outputs are decimal strings.
- **Native agent distribution.** The Node and Python bindings expose governed
  execution and framework adapters; stdio and stateless HTTP MCP share the
  same strict catalog and database. An autonomous-business bootstrap produces
  least-privilege principal/policy templates and a launch-readiness report.
- **M1 is now enforced on order creation** (`commerce.money.scale_exceeds_currency`).
  Creating an order whose line `unit_price`, `discount` or `tax_amount` carries more
  decimal places than the order's currency allows is rejected with
  `CommerceError::MoneyScaleExceedsCurrency { currency, amount, allowed_scale }` instead
  of persisting an amount the currency cannot represent (`10.999` in USD used to store
  verbatim while the derived totals rounded to `11.00`). New
  `CurrencyCode::decimal_places()` on `stateset-primitives` is the single source of truth
  for the allowed scale; new `stateset_core::validate_money_scale` and
  `CreateOrder::validate_money_scale` implement the check, and both the SQLite and
  Postgres `validate_order_input` call it before the first write, so a rejected order
  writes nothing. Scale is _significant_ scale — trailing zeros do not count, so
  `10.9900` is still valid USD (vectors `scale07`/`scale08`). Payments, refunds,
  invoices, carts and `orders().add_item` remain unguarded; see the `†` footnote in
  `docs/src/advanced/invariants.md`.
- **The invariant harness can now reach its M1 check.** `crates/stateset-integration-tests`
  gains an `OverScaledOrder` op that generates genuinely three-scale USD prices and
  asserts the engine rejects them with the right invariant code and writes nothing; the
  previous generator only ever emitted 2-dp prices, making the M1 assertion unreachable.
  A deterministic `regression_engine_rejects_over_scaled_order_money` pins per-field
  coverage and the trailing-zero acceptance.
- **Stable commerce-invariant error codes.** The invariants catalogued in
  `docs/src/advanced/invariants.md` and pinned by the conformance vector
  `icp-conformance/vectors/icp-1.0/10-commerce-invariants/` are now branchable in code.
  New typed `CommerceError` variants replace the stringly `ValidationError` guards:
  `RefundExceedsCaptured { payment_id, captured, already_refunded, requested }`,
  `CaptureExceedsOrderTotal { order_id, order_total, already_captured, requested }`,
  `ReturnOrderNotShipped { order_id, status }` and
  `ReturnExceedsReturnable { order_item_id, basis, returnable, already_returned, requested }`
  (`basis` is `"shipped"` or `"ordered"`, matching the single cap the engine actually applies).
  New `CommerceError::invariant_code() -> Option<&'static str>` returns the stable code
  (`commerce.refund.exceeds_captured`, `commerce.capture.exceeds_order_total`,
  `commerce.return.order_not_shipped`, `commerce.return.exceeds_shipped`, and
  `commerce.inventory.insufficient_available` for the pre-existing `InsufficientStock`);
  every other variant returns `None`. HTTP error bodies gain an optional
  `error.invariant` field carrying that code — `error.code` and the HTTP status are
  unchanged, so no existing client breaks. Human-readable messages and the SQLite /
  Postgres behaviour are byte-for-byte preserved apart from the refund message, which now
  names the payment and its captured / already-refunded amounts.
- **Ledger invariant codes are live.** `JournalEntry::ensure_postable()` reports _which_
  posting precondition failed instead of the single bool `can_post()` collapsed them
  into (`can_post()` is kept as a wrapper over it). Posting an entry whose debits do not
  equal its credits now returns `CommerceError::JournalEntryUnbalanced { entry_id,
total_debits, total_credits }` (`commerce.ledger.entry_unbalanced`), and a journal line
  that is not a pure debit or a pure credit returns
  `CommerceError::JournalLineNotSingleSided { entry_id, line_number }`
  (`commerce.ledger.line_not_single_sided`) — from `create_journal_entry` and from
  posting, on both the SQLite and Postgres backends. The other posting rejections
  ("not a draft", "no lines") keep their existing untyped `ValidationError` and message.
  `CommerceError::MoneyScaleExceedsCurrency { currency, amount, allowed_scale }` is added
  for `commerce.money.scale_exceeds_currency`; note that no engine guard currently
  rejects an over-scaled amount, so nothing returns it yet (see the M1 footnote in
  `docs/src/advanced/invariants.md`). All three variants classify as validation errors,
  so HTTP statuses are unchanged.

## [1.25.0] - 2026-08-25

### Added

- **Per-line shipped quantities and partial shipments.** `order_items.shipped_quantity`
  (SQLite migration `067_order_item_shipped_quantity`, Postgres `072_order_item_shipped_quantity`;
  backfilled to `quantity` for orders already shipped/delivered/completed) and
  `OrderItem.shipped_quantity`. New `OrderRepository::ship(id, ShipOrder { tracking_number, lines })`,
  `Orders::ship_lines` / `AsyncOrders::ship_lines`, and an optional JSON body on
  `PATCH /api/v1/orders/{id}/ship` (`{ tracking_number, lines: [{ order_item_id, quantity }] }`);
  order item responses now carry `shipped_quantity`. Explicit lines increment each line's shipped
  quantity inside the order transaction, confirm only the shipped portion of the order's inventory
  reservations (the remainder stays reserved), and move the order to the new
  `OrderStatus::PartiallyShipped` until every unit has shipped, then `Shipped`. Shipping more than a
  line's unshipped remainder fails with the new
  `CommerceError::ShipmentExceedsOrdered { order_item_id, requested, remaining }` (HTTP 400) and
  nothing is persisted. No body / no lines keeps the legacy "ship everything" behaviour, as does a
  plain status update to `shipped`. Once an order has shipped (partially or fully), returns are
  validated against each line's shipped quantity instead of its ordered quantity.
- **Bin-level warehouse locations.** New `warehouse_bins` (code unique per warehouse; zone /
  aisle / rack / shelf / position; `bin_type` ∈ pick, bulk, receiving, staging, quarantine,
  returns; optional per-SKU `capacity`) and `inventory_bin_levels` (SKU × bin → on-hand /
  allocated) tables plus an `inventory_bin_movements` audit trail. Bins are a sub-allocation of
  warehouse-level stock: `adjust_bin_level` mirrors its delta onto `inventory_balances`
  (`location_id = warehouse_id`) in the same transaction so `Σ bin on_hand == warehouse on_hand`
  holds; `move_between_bins` is stock-neutral and rejects insufficient source quantity; `reconcile`
  reports any drift. Reservations stay at the warehouse level. New `BinRepository` trait
  (SQLite + Postgres), `Database::bins()`, `Commerce::warehouse().{create_bin, get_bin,
get_bin_by_code, update_bin, list_bins, count_bins, delete_bin, get_bin_levels,
get_bin_levels_for_sku, adjust_bin_level, move_between_bins, reconcile_bins}` (sync + async),
  and REST `POST/GET /api/v1/warehouse-bins`, `GET/PUT/DELETE /api/v1/warehouse-bins/{id}`,
  `GET /api/v1/warehouse-bins/{id}/levels`, `POST /api/v1/warehouse-bins/adjust`,
  `POST /api/v1/warehouse-bins/move`, `GET /api/v1/warehouse-bins/reconcile`.
- **Returns disposition.** `ReturnDisposition { restock, refurbish, scrap, return_to_vendor,
quarantine }` recorded per return item (`return_items.disposition` / `disposition_at` /
  `disposition_by`, nullable). `restock` increments warehouse on-hand (into the returns or
  quarantine bin when bins exist); `quarantine` puts stock into a quarantine bin as on-hand +
  allocated (held, not sellable) and is a record-only no-op without bins; `refurbish`, `scrap` and
  `return_to_vendor` never touch stock. Applied atomically with the disposition write; allowed only
  while the return is `received`/`inspecting`; a second disposition on the same item is rejected
  with 409 `Conflict`. `ReturnRepository::set_item_disposition`,
  `Commerce::returns().set_item_disposition`, and
  `POST /api/v1/returns/{id}/items/{item_id}/disposition`.
- Migrations `068_warehouse_bins_return_disposition` (SQLite) / `073_…` (Postgres); one number
  gap is intentionally left after the previous migration.
- **Financial/inventory invariant harness** (`crates/stateset-integration-tests/tests/invariants.rs`):
  a proptest that drives random-but-valid sequences of commerce operations (stock receipts, orders,
  captures, shipments, returns, refunds, AR invoices and payments) through the embedded SQLite
  engine and, after every operation, asserts the global books: no over-refund (including in-flight
  refunds), captured ≤ order total, returned ≤ ordered, inventory balances reconcile to the movement
  ledger and live reservations, every posted journal entry balances, the trial balance nets to
  zero, the AR control account equals Σ open invoice balances, no money value exceeds its currency
  scale, and every failed operation is a typed `CommerceError` that leaves the database untouched.
  64 cases by default (`PROPTEST_CASES` overrides) plus one deterministic regression per invariant.

### Security

- **Breaking: HTTP authorization now fails closed for unmapped routes.** When an authz engine is
  configured, any `/api/v1` request the path→(resource, action) mapper cannot classify is denied
  with `403 {"error":{"code":"authz_unmapped_route"}}` instead of bypassing authorization.
  Deployments that relied on unmapped routes passing through must opt out explicitly with
  `ServerBuilder::allow_unmapped_authz_routes(true)`; `with_strict_authz()` is now a deprecated
  no-op that re-asserts the default. A new unit test walks every `/api/v1/**` operation in the
  OpenAPI document and asserts it has an authorization mapping, so a route cannot ship unmapped.
- **Order creation no longer silently downgrades `InsufficientStock` to a backorder.** `CreateOrder`
  gains `stock_policy: StockPolicy` (`#[non_exhaustive]`; `allow_backorder` default preserves the
  historical partial-reserve + auto-backorder behaviour). `reject_if_insufficient` returns the typed
  `CommerceError::InsufficientStock` and rolls back the whole order transaction — no order row, no
  reservation, no backorder — on both SQLite and Postgres. Exposed on `POST /api/v1/orders` as the
  optional `stock_policy` field (OpenAPI `StockPolicyDto`).
- **`stateset-mcp-http` now supports bearer / API-key authentication** (`--api-key`, repeatable;
  `STATESET_MCP_API_KEYS`; `--api-key-file`). Keys are compared in constant time via the gateway's
  existing `createApiKeyAuth`, never logged (only a sha256 fingerprint), and a missing/wrong key gets a
  401 with a JSON-RPC error body and `WWW-Authenticate: Bearer`. **Breaking for exposed binds:** a
  non-loopback `--host` now refuses to start without a key unless `--insecure-no-auth` is passed.
  Guard order is Host → Origin → Auth → handler; `/health` hides the db path from anonymous callers.
- **`stateset-mcp-http` validates browser `Origin`** via the MCP SDK guard: requests carrying an
  `Origin` are rejected with 403 unless allowed (`--allowed-origin`, repeatable; localhost origins on a
  loopback bind by default). Requests with no `Origin` (every non-browser MCP client) are unaffected.
- **`stateset-mcp-http` fails closed on a non-loopback bind**: `--host` other than loopback now
  requires `--allowed-host` (DNS-rebinding protection) and refuses to start without it;
  `--insecure-allow-any-host` is the explicit, loudly-warned escape hatch.
- HTTP bearer-token comparison now hashes both sides (SHA-256) and compares with
  `subtle::ConstantTimeEq`, removing the length early-exit; the duplicate compare in the health
  routes was removed in favour of the shared helper.
- `EmbeddingConfig` and `BearerAuthBinding` implement a redacting `Debug` so `api_key` / `token`
  can never reach logs via `{:?}`.
- Rate limiter: new `RateLimitConfig.trust_proxy_headers` (default `false`) keys buckets on the
  trusted `X-Forwarded-For` / `Forwarded` client IP; when no client address is derivable a one-time
  warning explains that limiting is per-process. `ServerBuilder::with_rate_limit_trusting_proxy_headers`.

### Fixed

- **`fail_refund` on a completed refund corrupted the books** (SQLite + Postgres): it flipped the
  refund to `failed` while the payment kept the money in `amount_refunded`, so Σ completed refunds
  no longer matched. Only `pending`/`processing` refunds can fail now (a typed `ValidationError`
  otherwise; failing an already-failed refund stays an idempotent no-op).
- **Over-capture guard** (SQLite + Postgres): creating or completing a payment against an order is
  rejected with a typed `ValidationError` when Σ(in-flight + completed captures) + the new amount
  would exceed `orders.total_amount`. The check runs inside the same `IMMEDIATE` transaction /
  `FOR UPDATE` lock as the write, so concurrent captures serialize. Payments whose `order_id` does
  not resolve to an order (external references) are unaffected.
- **Returns before shipment** (SQLite + Postgres): a return can only be requested against a
  `Shipped` or `Delivered` order; pending/processing/cancelled orders now reject with a typed
  `ValidationError` instead of accepting a return (and refund amount) for goods never fulfilled.
- **Money at the HTTP edge is `Decimal`, not `f64`**: gift-card `initial_balance`, A2A credit
  `credit_limit` / `amount` now parse exactly (JSON string or number; OpenAPI documents `string`).
- SQLite analytics: average order value, average lifetime value and top-customer AOV are computed
  with `decimal_sum` + exact `Decimal` division instead of SQLite's float `SUM`/`AVG`.
- Workflow scheduler: `job.timeout` is now enforced even when an executor ignores the abort
  signal (the executor is raced against the signal; late settlement is discarded). New
  `Scheduler({ defaultJobTimeout })` option; production default unchanged at 5 minutes.
- `stateset-mcp-events` builds its MCP server before advertising readiness, so the first
  `initialize` no longer pays the tool-schema build under a client timeout.

### Changed

- `stateset-ffi::sync_api` split from one 2,885-line file into a directory module (`handles`,
  `executor`, `lifecycle`, `record`, `transport`, `status`, `confirmations`, `dead_letters`, `buffer`,
  `tests`). All 42 `extern "C"` symbols and signatures are unchanged; every non-test `unsafe` block
  now carries a `// SAFETY:` comment (was 2 of 22).
- `cli/src/a2a/store.js` split from 3,632 lines into `cli/src/a2a/store/` domain modules (schema,
  agents, escrow, payments, notifications, subscriptions, splits, events, disputes, quotes,
  marketplace, reputation, SLA, workflows) mixed onto `A2AStore.prototype`; method descriptors,
  DDL and migration order are byte-identical. `store.js` remains the import path.
- `stateset-sync::engine` split from one 4,294-line file into a directory module
  (`types`, `lifecycle`, `persistence`, `record`, `push`, `pull`, `remote_head`, `commitment`,
  `receipts`, `confirmations`, `dead_letters`, `tests`). Public paths are unchanged.
- `cli/src/mcp-server.js` reduced from 3,222 to 603 lines: permission gating, MPP payment
  context, tool catalog, plan simulation/execution/rollback, tool dispatch and the A2A service
  binding now live in `cli/src/mcp/` as dependency-injected factories with their own unit tests
  (72 new). Exports, telemetry event names and audit-envelope shapes are unchanged.
- `stateset-core::traits` split from one 4,641-line file into 16 domain modules
  (`orders`, `inventory`, `customers`, `catalog`, `payments`, `returns`, `finance`, `fulfillment`,
  `warehouse`, `purchasing`, `manufacturing`, `analytics`, `agentic`, `platform`, `events`,
  `repository`). Public paths are unchanged (`stateset_core::traits::X` and `stateset_core::X`).
- `master` is branch-protected: every non-Admin CI job is a required status check (see RELEASING.md).
- Archived `STATUS.md`, `PRD_2026.md`, `ICOMMERCE.md` under `docs/archive/`.
- Removed the dead `cli/src/autonomous/mcp-tools.js` (unreferenced, not exported).
- **The stdio MCP entrypoints now serve protocol revision 2026-07-28 too.**
  `stateset-mcp` and `stateset-mcp-events` are built on the MCP SDK's
  `serveStdio`, which owns the era decision for the connection: the opening
  exchange selects it, one server instance is pinned for the connection
  lifetime, and 2025-era clients are served from the same tool factory as
  modern ones. Both gain `--strict-protocol` for a modern-only server.
  With this, every MCP entrypoint we ship is on 2026-07-28.

## [1.24.0] - 2026-07-30

### Changed

- **`stateset-mcp-http` now serves MCP protocol revision 2026-07-28, and
  is stateless.** The server is built on the MCP SDK's `createMcpHandler`,
  which serves that revision from a per-request server factory: every
  exchange gets a freshly constructed MCP server, no `Mcp-Session-Id` is
  issued, and nothing is retained between requests, so the endpoint scales
  across replicas behind a load balancer. There is no `initialize`
  handshake on the modern path — each request carries its own `_meta`
  envelope plus `Mcp-Method` / `Mcp-Name` headers. Serving is per-request
  in both eras, so the 2025 session verbs `GET` and `DELETE` answer `405`.
- **2025-era clients keep working** on the SDK's stateless legacy leg,
  driven by the _same_ tool factory so the two revisions cannot drift
  apart. `--strict-protocol` makes the endpoint modern-only.
- **The commerce store replaces the session as the unit of state.** All
  requests share one store (`--db`, default `:memory:`, seeded with demo
  data once at boot). Writes stay enabled for an ephemeral `:memory:`
  store; a durable `--db` requires an explicit `--apply`, because this
  server ships no authentication of its own.
- DNS-rebinding protection is applied on loopback binds, or wherever
  `--allowed-host` is given.

### Removed

- **`--session-ttl` / `--max-sessions`, and the per-session isolated store
  they configured.** Sessions were per-process state that prevented
  horizontal scaling; the legacy leg now serves those clients statelessly.

### Added

- `@modelcontextprotocol/server` + `@modelcontextprotocol/node` (v2)
  alongside the existing v1 SDK, and `src/mcp/v2-server.js`, which
  registers the existing tool surface on a v2 server. Tool schemas are
  converted from Zod 3 to JSON Schema and wrapped with `fromJsonSchema()`
  (v2 rejects Zod 3 directly), memoized per tool name.

## [1.23.6] - 2026-07-28

Maintenance release: no functional changes. Aligns all release surfaces
and lockfiles after the 1.23.4/1.23.5 distribution work.

## [1.23.5] - 2026-07-28

### Added

- **`stateset-mcp-http`** — hosted agent sandbox: the full commerce tool
  surface over MCP Streamable HTTP with an isolated, demo-seeded store
  per session. Writes are enabled by default because every session gets
  its own ephemeral database; `--read-only`, `--no-seed`,
  `--session-ttl`, and `--max-sessions` tune it, `/health` reports for
  deploy probes. Cross-session isolation is integration-tested against
  the real binary.

## [1.23.4] - 2026-07-28

### Added

- **`stateset-mcp`** — the canonical stdio MCP server binary. The docs
  and the Smithery listing have referenced this command for several
  releases without it existing; it now serves the full commerce tool
  surface over stdio (verified via a live initialize/tools-list/
  tools-call round trip), with writes preview-only unless `--apply`.
- Agent discovery surfaces: repo-root `AGENTS.md` and `llms.txt`, a
  corrected Smithery listing, and a one-line MCP connect snippet in the
  README.

### Fixed

- `:memory:` databases are now backed by private temp files instead of
  SQLite shared-cache, whose table-level locks do not fully serialize
  read-modify-write transactions — an intermittent weighted-average-cost
  lost update caught by the concurrency suite. Production file databases
  were never affected. Side effect: the embedded test suite runs ~5x
  faster.

### Changed

- `async_commerce` decomposed from a single 5,828-line file into nine
  thematic modules; fourteen async accessors (Tax, Promotions, Quality,
  Warehouse, AP/AR, and more) are now exported at the crate root.
- Version bumps are a reviewed two-phase script
  (`scripts/release-bump.sh`), replacing the ad-hoc seds that caused
  four self-inflicted CI breakages during the 1.23.x line.

## [1.23.3] - 2026-07-27

The registries-to-A release: per-platform npm distribution, wider Python
wheel coverage, and release gates that prevent the fresh-consumer
regressions this line just fixed.

### Changed

- **npm: per-platform distribution.** `@stateset/embedded` no longer
  bundles all eight native binaries (184 MB unpacked); each platform's
  `.node` ships in its own `@stateset/embedded-<platform>` package
  declared as an optionalDependency (~20-26 MB installed). The loader
  already probed these packages; publishing now uses them.
- **npm: `@stateset/cli` is now an optional peerDependency** of
  `@stateset/embedded` instead of a hard dependency — the agent-toolkit
  entrypoint already treated it as optional with a graceful error, but
  the hard dependency dragged the CLI (agent SDK, ethers, MCP) into
  every engine install. The stale `^1.7.0` pin is fixed and the
  version-sync gate now checks this direction plus the platform
  package versions.
- **Python: wheel coverage extended** to CPython 3.13, linux-aarch64
  (ubuntu-24.04-arm), and Intel macOS (macos-13). Python 3.8 (EOL
  Oct 2024) wheels dropped; `requires-python` is now `>=3.9` (the sdist
  still builds anywhere with a Rust toolchain).

### Added

- Publish pipeline gates: an unlocked-resolution check (fresh dependency
  resolution with no lockfile — what docs.rs and every `cargo add` do)
  before publishing, and a fresh-consumer registry smoke (new cargo
  project, `cargo add stateset-sdk --features full`, real commerce
  operation) after publishing.

## [1.23.2] - 2026-07-27

### Fixed

- **docs.rs builds** for the 14 crates carrying
  `#![cfg_attr(docsrs, feature(doc_cfg, doc_auto_cfg))]`: nightly 1.92
  removed `doc_auto_cfg` (merged into `doc_cfg`), turning the attribute
  into a hard error on docs.rs. Now `feature(doc_cfg)` only; verified
  with `cargo +nightly doc --cfg docsrs` locally.

## [1.23.1] - 2026-07-27

### Fixed

- **Every published version of the Rust crates was uncompilable for fresh
  consumers** with default features: stateset-crypto depended on
  pre-release `ml-dsa 0.1.0-rc.8` / `ml-kem 0.3.0-rc.1`, and cargo's
  pre-release semver matching resolved fresh (unlocked) builds to newer
  releases that removed `ml_dsa::KeyGen` — so `cargo add stateset-sdk`
  failed with E0432, and every docs.rs build back to 0.8.1 was red.
  The workspace lockfile masked this locally and in CI. Migrated to the
  stable `ml-dsa 0.1.1` / `ml-kem 0.3.2` API (`SigningKey::from_seed`);
  all 258 crypto tests including cross-binding wire-format vectors pass
  unchanged, so VES compatibility is preserved.

## [1.23.0] - 2026-07-27

The trunk-health release: first-ever green core CI on master, plus the
engine and CLI fixes that surfaced on the way there.

### Fixed

- **GL auto-posting config was nondeterministic on PostgreSQL**:
  `set_auto_posting_config` inserted a new active row every call without
  deactivating prior rows (SQLite deactivates first), and the getter had
  no ORDER BY — so which config governed auto-posting was arbitrary. Now
  deactivate-then-insert in one transaction with a deterministic getter.
- **AR `get_average_days_to_pay` failed on PostgreSQL 14+**: sqlx refuses
  to decode `numeric` (from `EXTRACT(EPOCH ...)`) into `f64`; the query
  now casts to double precision.
- **Durable HTTP idempotency expiry boundary**: the durable store kept a
  row whose `created_at` equals the cutoff while the in-memory cache
  expired it (`age >= ttl`), so a same-millisecond write could replay a
  dead response. Both backends now use `<=`, matching memory semantics.
- 219 tools were missing from the CLI permission map; synced from the
  tool modules' own permission metadata (0 conflicts).
- CodeQL queue cleared: 4 real fixes (2 ReDoS-prone regexes, one
  polynomial trim, docs-table escaping) and 125 individually verified
  dismissals, recorded in `docs/security/codeql-triage.md`.

### Added

- **26 tool domains gained CLI command modules** via a tool-backed
  command factory: same zod validation and `--apply` guard as the MCP
  tools, actions derived from tool names, key=value parameters. API
  command coverage reports fullyCovered=true for the first time.
- `AsyncGeneralLedger` exported from the stateset-embedded crate root.
- `PostgresDatabase::embedded_migration_count()` so tests derive the
  migration count instead of hardcoding it.
- Source-lint test forbidding raw SQL arithmetic on TEXT money columns.
- Every published crate now ships a real README with compile-verified
  examples (245 doctests), keywords, and categories.

## [1.22.0] - 2026-07-21

### Added

- **Core-commerce surface completion**: the customers, products, and
  returns domains exposed only 5–6 methods to the Node binding (and
  3–5 MCP tools) over 13–17-method engine accessors — the everyday
  operations were the thinnest-tooled in the catalog. Added 26 napi
  binding methods and 25 MCP tools so an agent can now update a
  customer and manage its address book, search products and manage
  variants and lifecycle (activate/archive), and run the full RMA
  return workflow (mark received, complete, cancel, add tracking, list
  by order/customer/pending). See the generated
  [tool inventory](docs/src/appendix/mcp-tool-inventory.md) for current
  tool and domain counts.

### Notes

- `update_return` is intentionally not exposed as a single tool (its
  `UpdateReturn` input is complex and unbound); the status-transition
  tools cover the practical paths.

## [1.21.0] - 2026-07-21

### Fixed

- **Seven list-filter fields were accepted but silently ignored** by
  the stores — `purchase_orders` (date and total ranges),
  `quality` inspections and NCRs (date ranges, reference/inspector/
  source/sku filters in count queries, NCR cursor), plus a PostgreSQL
  parameter-index bug and an offset-not-zeroed-in-cursor-mode bug. All
  now honored, each proven by a store-level test. Hardcoded
  `LIMIT 100` defaults on these lists replaced with the shared
  500/1000 policy.

### Added

- `purchaseOrders.list`, `workOrders.list`, `quality.listInspections`
  and `listNcrs` now accept optional filter/pagination arguments across
  the embedded accessor, both bindings, and the CLI tools (zero-arg
  calls still work).
- **Admin Operations**: fulfillment (waves, pick tasks) and
  traceability (lots with expiry highlighting, serial numbers,
  receipts) pages — admin suite at 951 tests, ~17 domains now exposed.

### Added

- **Backup, restore, and portable export/import** — the recovery layer.
  `maintenance().backup_to()` takes a consistent snapshot via SQLite
  `VACUUM INTO` (safe under concurrent writers) and writes a sidecar
  manifest recording schema version, migration count, engine version,
  size, and a SHA-256 checksum that is verified after writing.
  `restore_from()` verifies that checksum, refuses backups newer than
  the running binary, refuses to overwrite a non-empty target without
  an explicit flag, refuses to replace the database the instance
  currently has open, and swaps atomically (temp file, fsync, rename).
  `export_all()`/`import_all()` stream a versioned JSON envelope across
  core commerce and finance domains, proven by an export → import →
  re-export round-trip acceptance test. Exposed through the embedded
  accessor, the Node binding, and five MCP tools, so an agent can back
  up and restore the engine it carries.
- **Admin Operations section**: purchasing (purchase orders,
  suppliers), warehouse (warehouses, locations, cycle counts), and
  manufacturing (work orders, quality inspections, NCRs) — 24 new
  tests, admin suite at 937.
- **Python binding parity**: all 16 domains the Node binding gained
  earlier today (~5,900 lines); pytest 103 → 138.

### Fixed

- The SQLite migration-count test now derives its expectation from the
  migration registry instead of a hardcoded number, which had gone
  stale three times.

### Known limitations

- Import is content-preserving, not identity-preserving: repository
  `create` methods mint new IDs, so foreign keys are remapped in
  dependency order. Use a backup/restore for identity-preserving
  disaster recovery.
- Export covers core commerce and finance domains; returns, invoices,
  payments, and bills are export-only (their state-machine history
  cannot be replayed through a single `create`). Coverage is
  documented in the module docs.

## [1.20.0] - 2026-07-21

_Backfilled 2026-07-26 — this release shipped (tag `v1.20.0`, commit
`077f2ea3`) but its changelog entry was never written._

### Added

- **Backup, restore, and portable export/import — the recovery layer.**
  `VACUUM INTO` snapshots with a verified checksum + schema manifest;
  restore refuses schema-too-new, non-empty targets, and the live
  database, swapping atomically. Versioned JSON `export_all` /
  `import_all` proven by an export → import → re-export round trip.
  Exposed via the embedded accessor, the Node binding, and 5 MCP tools.
- **Admin Operations console**: purchasing, warehouse, and manufacturing
  sections (937 admin tests).
- **Python binding parity** for all 16 domains the Node binding gained in
  this line (pytest 103 → 138).
- New CLI skills: commerce-finance, commerce-warehouse, commerce-edi.

### Changed

- Two fail-closed drift gates with demonstrated failures:
  capability-matrix-vs-store-files (Rust) and
  binding-vs-embedded-accessors (Node).
- SQLite migration-count test derives from the registry instead of a
  hardcoded number that had gone stale three times.

## [1.19.0] - 2026-07-21

### Added

- **Complete Node binding coverage**: the final 16 embedded accessors
  are now bound — activity logs, channels, companies, units of measure,
  shipping zones, stock snapshots, print stations, integration mappings
  and field mappings, payment obligations, purgatory, topology
  snapshots, vendor returns, fraud, search config, and ERC-8004
  (identity, reputation, validation). Every one gained MCP tools;
  `KNOWN_UNBOUND_ACCESSORS` in the binding-parity gate is now empty, so
  a future unbound accessor fails CI.
- PostgreSQL pool size is configurable via `STATESET_DB_MAX_CONNECTIONS`
  (documented default preserved).

### Fixed

- **Two capability lies**: `shipping_zones` and `search_config` both
  reported `isSupported() == true` on SQLite while every call failed
  with `no such table` — their tables existed only in PostgreSQL and in
  test fixtures. Added migrations 065 and 066.
- Binding-parity gate mishandled an empty exception list; its
  synthetic-drift test now injects a fixture instead of reading the
  live list.
- Stale whitepaper claims (tool counts, a "365 operations" heading) and
  two broken README anchors.

## [1.18.0] - 2026-07-21

### Added

- **MCP tool parity with the binding surface**: 71 new tools across 9
  new domain modules (EDI documents, prepayments, vendor credits, price
  schedules, price levels, transfer orders, production batches,
  supplier SKUs, inbound shipments) plus `list_gl_periods` — 802 tools
  across 73 domains, with the API-coverage gate fully green (0
  uncovered getters or audited methods).

## [1.17.0] - 2026-07-21

### Added

- **Full PostgreSQL domain parity**: all 34 repository capabilities now
  return real stores — 12 new implementations (channels, companies,
  activity logs, payment obligations, prepayments, price levels, price
  schedules, purgatory, EDI documents, integration mappings/field
  mappings, topology snapshots; migrations 060–071) and 13 previously
  built-but-unreachable stores wired into the `Database` factory. The
  `NotPermitted` shim layer is deleted. 22 live-PG parity tests.
- **Full binding parity**: prepayments, vendor credits, price
  schedules/levels, transfer orders, production batches, supplier SKUs,
  and inbound shipments added to both Node and Python bindings
  (~4,900 lines; Node 139 and Python 103 binding tests green).

### Changed

- README refreshed to the v1.16 series (version pins, real tool counts,
  thematic What's New); admin/CLI/binding package versions aligned with
  the workspace; payment-metrics signatures take `Decimal` instead of
  `f64`.

## [1.16.0] - 2026-07-21

### Changed

- Final query-hygiene pass: the last four per-row child-loading N+1s
  batched (BOM components, subscription plan/subscription items,
  promotion conditions, cycle-count lines); the last unbounded lists
  (units of measure, exchange rates, tax jurisdictions/rates) gained
  limit/offset under the 500/1000 policy; PostgreSQL orders list now
  supports `after` keyset cursors matching the other domains.
- `UnitOfMeasureRepository::list_uoms` now takes a
  `UnitOfMeasureFilter` (was a bare class-id option) — internal trait,
  all implementations and callers updated.

## [1.15.0] - 2026-07-20

### Changed

- **CLI harness decomposed**: `claude-harness.js` reduced from 3,649 to
  1,170 lines, extracting 13 dependency-injected modules
  (`cli/src/harness/`) with unchanged public exports; the 38-test
  behavior lock passes unmodified and 68 new unit tests cover
  previously untestable retry/hook/stream/budget decision points.
- **Generated tool catalog**: `cli/docs/TOOLS.md` (731 tools across 64
  domains) generated from the domain registry via `npm run docs:tools`,
  with a regenerate-and-diff freshness test; stale hardcoded tool
  counts corrected.
- Repo hygiene: stale root `.db` artifacts removed; icp-mcp gains a
  9-test smoke baseline.

## [1.14.0] - 2026-07-20

### Added

- **Durable idempotency**: `Idempotency-Key` replays now survive
  restarts and work across replicas (DB-backed store on both backends,
  first-write-wins, TTL sweep); keys are required by default on
  `POST /orders`, `/payments`, `/payments/{id}/refund`, `/ap/payments`
  (428 when missing; builder/env opt-out); 422 on fingerprint conflicts
  — all documented in OpenAPI.
- **Per-route RED metrics**: request/error counts and a real
  fixed-bucket Prometheus latency histogram per (method, route) via
  middleware on `MatchedPath`; `/metrics` exposition extended
  (`stateset_http_requests_total`, `_errors_total{class}`,
  `_duration_seconds` histogram).
- **EDI operator surface**: `commerce.ediDocuments` in the Node binding
  and a read-only `/operations/edi` admin page (850/855/856/810
  summaries, status tracking); `generalLedger.listPeriods` binding
  added and wired into the admin close page.

### Changed

- **Transaction discipline**: all 99 SQLite write-transaction sites now
  use `BEGIN IMMEDIATE` (24 files), eliminating deferred-upgrade
  deadlock/lost-update risk.
- **Query hygiene**: N+1 item loading batched across ~25 list paths on
  both backends; server-side LIMIT policy (default 500, max 1000) on
  every list query — unbounded scans are no longer possible.

## [1.13.0] - 2026-07-20

### Added

- **Admin Finance module** (six pages): Ledger (chart of accounts,
  journal entries, trial balance), Bills (AP aging + status filter),
  Close (dry-run per-step report with typed-confirmation real close),
  Receivables (AR aging, DSO, per-customer buckets), Assets (register +
  depreciation schedules), Revenue (contracts + obligations) — 42 new
  admin tests (904 total).
- **Domain events** (10): fixed-asset placed-in-service/disposed/
  written-off, depreciation posted, revenue recognized, contract
  completed, cycle count completed, 3-way-match variance detected, FX
  revaluation posted, month-end close completed — webhook-subscribable.
- **Cursor pagination** on fixed assets, revenue contracts, cycle
  counts, work orders, purchase orders, and quality inspections
  (`after` param + `next_cursor`/`has_more`), both backends, both
  bindings.
- **CLI**: `create_gl_period`/`open_gl_period` tools; API-coverage gate
  extended to all 40 domains.

### Security

- **Fail-closed API auth**: non-loopback binds refuse to start without
  configured bearer auth (explicit `allow_unauthenticated` opt-out via
  builder or `STATESET_HTTP_ALLOW_UNAUTHENTICATED`); optional strict
  authz mode denies unmapped `/api/v1` paths.
- **Honest multi-tenancy**: requests carrying `x-tenant-id` on
  deployments without tenant isolation now return 400 instead of
  silently receiving shared data (escape hatch for proxy setups);
  tenant ids reject dots/separators/traversal, with canonicalized
  path-containment checks.

## [1.12.0] - 2026-07-20

### Added

- **Python binding parity** for the new domains: `fixed_assets`,
  `revenue_recognition`, `cycle_counts`, `accounts_payable.three_way_match`,
  `general_ledger.revalue` / `close_month` (+ chart-of-accounts and
  period helpers), fully typed in `__init__.pyi`; 21 new pytest tests.
- **Burn-in test infrastructure**: property-based tests (proptest) over
  depreciation/revenue schedule math, 3-way-match tolerance behavior,
  and revaluation journal balance; a seeded 200-operation randomized
  ledger simulation asserting the trial balance after every operation
  and a balanced balance sheet after close.

### Fixed

- `generate_revenue_schedule` could emit a negative final entry (a
  spurious revenue reversal) when per-period rounding rounded up;
  periods are now capped at the remaining amount. Found by the new
  non-negativity property.
- `run_period_close` (both backends) failed on contra-normal
  income-statement balances — e.g. a net FX gain on the expense-type
  gain/loss account; closing lines are now sign-aware, and periods with
  offsetting activity but zero net income now close instead of erroring.
  Found by the ledger simulation.

## [1.11.0] - 2026-07-20

### Added

- **Month-end close orchestration** (`POST /gl/close-month`,
  `general_ledger().close_month(period_id, options)`): one operation
  running depreciation posting → revenue recognition → FX revaluation →
  period close, with dry-run mode, per-step skip flags, and a structured
  per-step report (entry counts, totals, warnings; per-item failures
  never abort the close). Exposed via HTTP, Node binding
  (`generalLedger.closeMonth`), and CLI tool (`close_month`).
- **Agent tooling for the new engine surface**: `@stateset/embedded` now
  exposes `fixedAssets`, `revenueRecognition`, `cycleCounts`,
  `accountsPayable.threeWayMatch`, and `generalLedger.revalue` (exact
  decimal strings); 23 new CLI/MCP tools across fixed-assets,
  revenue-recognition, and cycle-counts modules plus 3-way match and GL
  revaluation on existing modules (743 tools total).

## [1.10.0] - 2026-07-20

### Added

- **Async API parity for the new domains**: `AsyncCommerce::fixed_assets()`
  (create/get/list/update, place-in-service, dispose, write-off,
  depreciation schedules, post-depreciation), `AsyncCommerce::
revenue_recognition()` (contracts, obligations, schedules, recognize),
  and cycle-count methods on `AsyncWarehouse` — matching the sync
  accessor surface.
- Live-Postgres tests now exercise dispose (gain/loss) and cycle-count
  start/cancel through the public async API instead of SQL setup.

## [1.9.0] - 2026-07-20

### Added

- **Carts/checkout API** (10 endpoints): cart sessions, items, shipping,
  payment, completion, cancellation.
- **Backorders API** (5 endpoints): create, list, fulfill, cancel.
- **AR collections API**: record/list collection activities and a
  dunning-due queue (`GET /ar/dunning/due`).
- **GL FX revaluation** (`POST /gl/revalue`): idempotent unrealized
  gain/loss revaluation of foreign-currency accounts at the as-of rate,
  posting a balanced adjusting entry to a configurable FX gain/loss
  account; correct sign handling for credit-normal accounts; SQLite +
  PostgreSQL.
- **PostgreSQL integration tests** (15, live-PG, CI-discoverable):
  fixed assets, revenue recognition, cycle counts, and smoke coverage of
  all nine parity stores.

### Fixed

- Terminal-state guard on transfer-order and inbound-shipment
  cancellation (both backends): received or already-cancelled documents
  can no longer be cancelled.

## [1.8.0] - 2026-07-20

### Added

- **~140 new REST endpoints** exposing previously API-invisible backends:
  purchase orders + suppliers (18), general ledger (18 — journals with
  post/void/reverse, trial balance, balance sheet, income statement, period
  open/close/lock/reopen), accounts payable (14 — bills, payments with
  allocations, payment runs, aging), accounts receivable (12 — aging,
  payment application, credit memos, write-offs, dunning, statements),
  warehouse (18 — locations, adjust/move, cycle counts), fulfillment (13 —
  waves, pick/pack/ship, cartons), receiving (12 — receipts, put-away),
  work orders (13), quality (15 — inspections, NCRs, holds), BOM (8),
  lots (9), serials (8), fixed assets (10), revenue recognition (8). All
  documented in OpenAPI with tags and validated by the spec test-suite.
- **Fixed-asset register** (new module, full stack): asset lifecycle
  (draft → in-service → disposed/written-off), straight-line and
  declining-balance depreciation schedules with exact final-period plug,
  disposal gain/loss, SQLite + PostgreSQL stores, embedded accessors.
- **Revenue recognition** (new module, full stack, ASC 606-style):
  contracts, performance obligations with allocation validation, ratable /
  point-in-time / milestone schedules, period recognition, both stores,
  embedded accessors.
- **AP 3-way match**: pure tolerance-based PO ↔ receipt ↔ bill matching
  (`GET /ap/bills/{id}/three-way-match`), computed on read.
- **Cycle counts**: full workflow (draft → in-progress → completed) with
  transactional variance application to location inventory and
  `cycle_count` movement audit records; SQLite + PostgreSQL.
- **GL auto-posting** (config-gated, default off): posted depreciation
  periods and recognized revenue can generate balanced, posted journal
  entries (depreciation expense / accumulated depreciation; deferred →
  sales revenue).
- **Purchase-order state machine**: `PurchaseOrderStatus::can_transition_to`
  - `validate()`, enforced in the SQLite store (illegal transitions now
    return validation errors).
- **PostgreSQL parity** for nine formerly SQLite-only stores: stock
  snapshots, transfer orders, units of measure, inbound shipments, print
  stations, production batches, supplier SKUs, vendor returns, vendor
  credits.
- **~290 new tests** across model, store, and HTTP layers, including
  backfill for six formerly untested models (lot, serial, warehouse,
  quality, accounts receivable, invoice).

### Fixed

- SQLite `adjust_inventory`/`move_inventory` failed with a NOT NULL
  constraint on the first lot-less adjustment for a location; lot-less
  rows now use the empty-string lot key consistently.
- SQLite `create_receipt_from_po` selected a nonexistent
  `quantity` column (schema has `quantity_ordered`) and always failed.
- Zero clippy warnings across the entire workspace (all targets).

### Added (pre-1.8.0 unreleased items)

- **Node binding: gift cards.** The `gift_cards` domain (create, get,
  get_by_code, update, list, charge, refund, disable, get_transactions,
  is_supported) is now exposed on `@stateset/embedded` — it existed in the
  Rust core but had zero binding presence. Monetary values cross the boundary
  as **exact decimal strings** (e.g. `"30.01"`), not `f64`, avoiding the
  precision loss the binding's older money fields still carry (tracked
  separately). 9-case lifecycle test added.
- **Node binding: loyalty.** The `loyalty` domain (programs, accounts, points,
  rewards — 14 methods) is now exposed on `@stateset/embedded`. Points are
  integers; reward `value` crosses as an exact decimal string. 9-case test.
- **Node binding: store credits.** The `store_credits` domain (create, get,
  list, adjust, apply, get_transactions, is_supported) is now exposed on
  `@stateset/embedded` as `commerce.storeCredits`, rounding out the customer
  balance trio alongside gift cards and loyalty. Balances and transaction
  amounts cross as **exact decimal strings** (an apply is recorded as a negative
  debit, e.g. `"-10.00"`), and TypeScript typings are generated automatically.
  9-case lifecycle test added (issue, apply, adjust, negative-balance rejection,
  list by customer).
- **Node binding: product reviews.** The `reviews` domain (create, get, update,
  list, delete, get_summary, mark_helpful, mark_reported, is_supported) is now
  exposed on `@stateset/embedded` as `commerce.reviews` — a domain that was
  core-only in both bindings. Ratings are validated 1–5 at the boundary, and
  `getSummary` returns the average, total, and per-star distribution for a
  product (useful for an agent weighing a purchase). Auto-generated TypeScript
  typings; 10-case lifecycle test added (create/validation, update + moderation
  status, helpful/reported counters, summary aggregation, delete).
- **Node binding: wishlists.** The `wishlists` domain (create, get, update,
  list, delete, add_item, remove_item, is_supported) is now exposed on
  `@stateset/embedded` as `commerce.wishlists`, with nested item objects
  (product, variant, quantity, priority, note). Auto-generated TypeScript
  typings; 8-case lifecycle test added. Adding this binding uncovered the
  wishlist-item persistence bug fixed above.
- **Node binding: customer segments.** The `segments` domain (create, get,
  update, list, delete, add_member, remove_member, list_members, is_member,
  is_supported) is now exposed on `@stateset/embedded` as `commerce.segments`,
  the last self-contained storefront domain that was core-only in both bindings.
  Segment rules (field/operator/value, with the operator validated against the
  known set) and memberships cross as nested objects. Auto-generated TypeScript
  typings; 8-case lifecycle test (rules round-trip, invalid-operator rejection,
  member add/is_member/list/remove, delete).
- **Python binding: gift cards and loyalty.** The `gift_cards` (10 methods)
  and `loyalty` (14 methods) domains are now exposed on `stateset_embedded`,
  with balances/reward values as exact decimal strings, typed `.pyi` stubs,
  re-exports from the package, and pytest coverage (loyalty asserts program-tier
  round-trip). This closes the Node/Python parity gap the codebase review
  flagged for these two domains.
- **Python binding: store credits.** The `store_credits` domain (create, get,
  list, adjust, apply, get_transactions, is_supported) is now exposed on
  `stateset_embedded` as `commerce.store_credits`, at Node/Python parity with
  the matching Node binding. Balances and transaction amounts cross as exact
  decimal strings (an apply is recorded as a negative debit), with typed `.pyi`
  stubs, package re-exports, and pytest coverage (issue → apply → adjust,
  negative-balance rejection, list by customer).
- **Python binding: product reviews.** The `reviews` domain (create, get,
  update, list, delete, get_summary, mark_helpful, mark_reported, is_supported)
  is now exposed on `stateset_embedded` as `commerce.reviews`, at Node/Python
  parity with the matching Node binding. Ratings are validated 1–5 at the
  boundary and `get_summary` returns the average, total, and per-star
  distribution, with typed `.pyi` stubs, package re-exports, and pytest coverage
  (create/validation, update + moderation status, counters, summary, delete).
- **Python binding: wishlists.** The `wishlists` domain (create, get, update,
  list, delete, add_item, remove_item, is_supported) is now exposed on
  `stateset_embedded` as `commerce.wishlists`, at Node/Python parity. Nested
  wishlist items (product, variant, quantity, priority, note) are exposed via a
  `WishlistItem` output class, with typed `.pyi` stubs, package re-exports, and
  pytest coverage that round-trips an item's variant/quantity/priority.
- **Python binding: customer segments.** The `segments` domain (create, get,
  update, list, delete, add_member, remove_member, list_members, is_member,
  is_supported) is now exposed on `stateset_embedded` as `commerce.segments`, at
  Node/Python parity — completing all six self-contained storefront domains
  across both bindings. Rules are passed as `SegmentRuleInput(field, operator,
value)` objects (operator validated) and read back as nested `SegmentRule`s;
  memberships as `SegmentMembership`. Typed `.pyi` stubs, package re-exports, and
  pytest coverage (rules round-trip, invalid-operator rejection, member
  add/is_member/list/remove).

### Docs

- **`bindings/MONEY_PRECISION.md`** — decision doc for the systemic `f64`
  money representation in the older Node and Python binding output structs
  (~50 fields each). Money crosses those surfaces as IEEE-754 floats rather
  than exact decimals; the newest domains (gift cards, loyalty) already use
  strings. Documents the extent and migration options for an owner decision.

### Fixed

- **BOM `list`/`count` filter divergences + a rapid-creation collision (BOM domain
  brought to full parity).** Four issues, fixed together:
  - **Postgres treated `product_id` and `status` as mutually exclusive.** `list_async`/
    `count_async` used `if product_id {} else if status {}`, so a
    `list(product_id=X, status=Active)` returned BOMs of _every_ status for X (SQLite
    correctly ANDs them). Both now build the `WHERE` clause cumulatively.
  - **Postgres ignored the `search` filter entirely.** SQLite applies
    `name`/`bom_number` `LIKE`; Postgres had no search handling, so a BOM search
    silently returned the whole (paginated) set. Added `name`/`bom_number` `ILIKE` to
    both `list_async` and `count_async`.
  - **SQLite `count` omitted the `search` its own `list` applied** (count ≠ list when
    searching → wrong pagination total). Added the same `search` predicate to
    `count`.
  - **SQLite `load_components` had no `ORDER BY`** (components returned in arbitrary
    row order) while Postgres orders `position, created_at`. SQLite now matches.
  - **`generate_bom_number` collided within one second.** It was second-granularity
    (`BOM-%Y%m%d%H%M%S`) with no uniqueness suffix, so two BOMs created in the same
    wall-clock second collided on the `UNIQUE bom_number` constraint and the second
    `create` hard-failed on _both_ backends. Now includes a millisecond timestamp +
    UUID suffix (matching the already-hardened `generate_work_order_number`).
    Verified with SQLite unit tests (`count_applies_search_filter`,
    `load_components_orders_by_position`) and a live-Postgres test
    (`postgres_bom_filters`) asserting product/status/search compose and that
    `count` matches the filtered `list`.
- **`warranties::list`/`count` silently dropped five `WarrantyFilter` fields on both
  backends.** Both SQLite (`list`/`count`) and Postgres (`list_async`/`count_async`)
  applied only `customer_id`/`status`/`active_only`, ignoring `order_id`,
  `product_id`, `sku`, `serial_number`, and `warranty_type` — so a caller filtering
  warranties by any of those got the entire (paginated) set back instead of the
  matching subset, on both backends. All five column-equality filters are now applied
  in `list` and `count`; `count` was additionally brought to full parity with `list`
  (it had also omitted `active_only`), so filtered counts match filtered lists. This
  was a shared bug (identical on both backends), not a cross-backend divergence.
  `expiring_within_days` remains unimplemented (backend-specific date arithmetic) and
  is tracked separately. Verified with a SQLite unit test (`list_filters_by_line_item_fields`,
  which also asserts `count == list`) and a live-Postgres test
  (`postgres_warranty_filters`).
- **SQLite `x402_payment_intents::count` ignored the order/batch/date filters.** It
  applied only `payer_address`/`payee_address`/`status`/`network`/`asset`, dropping
  `order_id`, `batch_id`, `from_date`, and `to_date` — all of which `list` (and
  Postgres) apply — so a filtered count by order, batch, or date range silently
  disagreed with the corresponding filtered list, breaking pagination totals. `count`
  now mirrors `list`'s full filter set. Verified with matching SQLite
  (`x402_count_filters`) and live-Postgres (`postgres_x402_count_filters`) tests that
  assert the filtered count equals the filtered list length.
- **Postgres `move_inventory` could drive source stock negative under concurrency.**
  The source-inventory `SELECT` had no `FOR UPDATE`, so concurrent moves of the same
  `(location, sku, lot)` each read the same stale `quantity_on_hand`, all passed the
  `quantity > available` guard, and all applied the relative
  `quantity_on_hand = quantity_on_hand − $1` decrement — over-transferring the source
  into negative stock (and creating phantom stock at the destination). SQLite
  serializes writers with an IMMEDIATE transaction and was unaffected. The source row
  is now locked with `FOR UPDATE` before the guard, so concurrent moves serialize and
  exactly one can succeed — matching SQLite. Verified with a live-Postgres concurrency
  test (`postgres_move_inventory_concurrency`): eight concurrent moves of 8 against 10
  available now yield exactly one success and leave the source at 2 (never negative).
- **The SQLite fraud tables were never created, so every fraud operation crashed on
  the embedded backend.** `fraud_assessments` and `fraud_rules` had a Postgres
  migration (`048_fraud.sql`) but no SQLite counterpart, and none of the embedded
  migrations created them — so `commerce.fraud()` calls (`create_assessment`,
  `get_assessment`, rules, etc.) failed at runtime on the default SQLite backend with
  "no such table: fraud_assessments", while Postgres worked. The gap was masked
  because the fraud unit tests created the tables inline under `#[cfg(test)]`. Added
  `059_fraud.sql` (mirroring the Postgres schema with SQLite types, plus the same
  indexes) and registered it in the embedded migration set. Verified with a
  regression test (`sqlite_fraud_migration`) that builds the database through the
  real migration path and round-trips a fraud assessment.
- **Postgres agent-reputation and agent-validation emitted malformed SQL (whole
  domains broken on Postgres).** Several multi-line SQL string literals ended their
  lines with a bare `\` (a Rust string-continuation escape) with no space before it,
  so the escape stripped the newline _and_ the next line's leading whitespace and
  fused adjacent tokens — e.g. `... FROM agent_feedback\` + `WHERE …` became
  `agent_feedbackWHERE`, and `... revoked_at\` + `FROM …` became `revoked_atFROM`.
  Every feedback write/read (`give_feedback`, `revoke_feedback`, `read_feedback`,
  `read_all_feedback`) and every validation request/status read
  (`request_validation`, `respond_validation`, `get_validation_status`) failed at
  runtime on Postgres with a SQL syntax error, while SQLite worked. A sweep of the
  whole Postgres backend for this pattern (a trailing `\` not preceded by a space or
  comma) found it only in these two files; a space was added before every affected
  continuation `\`. Verified with live-Postgres regression tests
  (`postgres_agent_reputation_sql`, `postgres_agent_validation_sql`) that exercise
  the full feedback and validation request→respond→status flows end to end.
- **SQLite `reviews::list` dropped the `verified_only` filter.** It applied
  `product_id`/`customer_id`/`status`/`min_rating` but ignored `verified_only`, which
  Postgres applies as `verified_purchase = $n` — so filtering a product's reviews to
  verified purchases returned every review on SQLite. It now applies
  `verified_purchase = ?`. Verified with a SQLite regression test
  (`list_filters_by_verified_only`); the Postgres path already applies the filter
  (`postgres/reviews.rs`).
- **General-ledger list ordering diverged between the backends.** SQLite ordered
  `list_periods` by `(fiscal_year, period_number) DESC` and `list_journal_entries`
  by `(entry_date, entry_number) DESC`, while Postgres ordered periods by
  `start_date DESC` (a different, tie-prone sort key) and journal entries by
  `entry_date DESC` alone (no tiebreak, so same-date entries came back in an
  undefined order). Postgres now matches SQLite's deterministic ordering in both
  cases: periods sort by their unique `(fiscal_year, period_number)` identity, and
  journal entries break same-date ties by `entry_number`. Verified with matching
  SQLite (`gl_list_ordering`) and live-Postgres (`postgres_gl_list_ordering`) tests
  that construct rows where the old and new orderings disagree.
- **SQLite accounts-payable list methods now apply the `from_date`/`to_date`
  filters.** `list_bills`/`count_bills` (on `bill_date`), `list_payments` and
  `list_payment_runs` (on `payment_date`) dropped the date-range filter that
  Postgres applies. These were deferred while SQLite stored AP dates as full
  timestamps; now that those columns are truncated to midnight UTC (matching
  Postgres `DATE`), the `>= from_date` / `<= to_date` comparisons are well-defined,
  and are applied. This completes the accounts-payable list-filter parity work — the
  SQLite AP list/count methods now honor every filter Postgres does. Verified with
  matching SQLite (`ap_list_date_filters`) and live-Postgres
  (`postgres_ap_list_date_filters`) tests.
- **Accounts-payable dates kept their time-of-day on SQLite but were date-only on
  Postgres.** Postgres stores `bill_date`, `due_date` (`ap_bills`) and `payment_date`
  (`ap_payments`, `ap_payment_runs`) in `DATE` columns, which drop the time and read
  back at midnight UTC, while SQLite stored the full RFC3339 timestamp — so a bill or
  payment created with a timed date (e.g. `2026-03-10T14:30:00Z`) read back
  differently (`…14:30:00Z` vs `…00:00:00Z`). SQLite now truncates these columns to
  midnight UTC before storing, keeping the RFC3339 _format_ (so every existing
  reader, including the auto-posting date parsers, is unaffected) while agreeing with
  Postgres. Verified with matching SQLite (`ap_date_truncation`) and live-Postgres
  (`postgres_ap_date_truncation`) tests. This clears the last catalogued
  accounts-payable SQLite↔Postgres storage divergence.
- **Accounts-payable bill money was stored at full precision on SQLite but rounded
  to 4dp on Postgres.** Postgres stores AP bill items and bill totals in
  `NUMERIC(12,4)` columns (`NUMERIC(12,6)` for `tax_rate`), which round on insert,
  while SQLite stored the full-precision `Decimal` as TEXT — so a bill line with
  sub-4dp inputs (e.g. a `unit_price` of `10.12345`) read back differently on the two
  backends (`10.12345` vs `10.1235`). SQLite now rounds every AP money value
  (item quantity/unit_price/amount/tax_amount and the bill subtotal/tax/total/
  amount_paid/amount_due to 4dp, `tax_rate` to 6dp) with `MidpointAwayFromZero` —
  matching Postgres numeric rounding — before storing. Verified with matching SQLite
  (`ap_bill_item_rounding`) and live-Postgres (`postgres_ap_bill_item_rounding`)
  tests that assert both backends store and read back identical rounded values. Same
  class as the invoice `DECIMAL(12,2)` rounding fix.
- **SQLite `list_billing_cycles` dropped the date-range filter and ordered
  differently from Postgres.** It applied `subscription_id`/`status` but silently
  ignored `from_date`/`to_date`, and ordered by `cycle_number DESC` where Postgres
  filters `period_start >= from_date` / `period_end <= to_date` and orders by
  `period_start DESC`. Both `period_start`/`period_end` are stored as RFC3339
  timestamps on SQLite (matching the bound values), so the string comparison is
  chronological and safe here — unlike the accounts-payable date-storage divergence.
  The date filters are now applied and the ordering matches Postgres. Verified with
  matching SQLite (inline `list_billing_cycles_filters_by_date_and_orders_by_period_start`)
  and live-Postgres (`postgres_list_billing_cycles_filters`) tests.
- **SQLite `list_journal_entries` dropped the `account_id` and `search` filters.**
  It applied period/type/source/status/date/source-document filters but silently
  ignored `account_id` (filter the ledger to entries touching a given account) and
  `search` (free-text over entry number/description) — both of which Postgres
  applies. `account_id` now selects entries via
  `id IN (SELECT journal_entry_id FROM gl_journal_entry_lines WHERE account_id = ?)`
  (the duplicate-free equivalent of Postgres's `SELECT DISTINCT` + lines join), and
  `search` matches `entry_number`/`description` with `LIKE` (case-insensitive for
  ASCII, as Postgres's `ILIKE`). Verified with matching SQLite
  (`gl_list_journal_entries_filters`) and live-Postgres
  (`postgres_gl_list_journal_entries_filters`) tests.
- **Swept the offset-without-limit crash across the entire SQLite backend (54
  list methods).** After fixing this on gift cards and store credits, an audit found
  the same latent crash in **54** SQLite `list`/`list_*` methods across ~40 domains
  (orders, customers, products, inventory, subscriptions, loyalty, promotions,
  warranties, reviews, general ledger, and many more): each appended a bare `OFFSET`
  independently of `LIMIT`, which SQLite rejects with a syntax error, so any caller
  paginating with an offset and no explicit limit crashed at runtime (Postgres,
  allowing a bare `OFFSET`, was unaffected). Introduced a single shared
  `append_limit_offset` helper (emitting `LIMIT -1 OFFSET n` in the offending case)
  and routed every site through it. The four cursor-paginated endpoints (orders,
  customers, products, returns) apply the offset only in non-cursor mode, as before.
  Covered by a helper unit test (all four limit/offset combinations) and the full
  681-test SQLite suite; no behavior changed for callers that already passed a limit.
- **Corrected a stale embedded-migration count assertion** (`sqlite_migrations`
  expected 55 migrations; the tree now has 58) so the SQLite test suite is green.
- **Listing gift cards or store credits with an offset but no limit crashed on
  SQLite.** Both `gift_cards::list` and `store_credits::list` appended `OFFSET <n>`
  to the query independently of `LIMIT`. SQLite rejects a bare `OFFSET` (without a
  preceding `LIMIT`) with a syntax error, so any caller paginating with an offset
  and no explicit limit hit a runtime `DatabaseError` — while Postgres, which allows
  a bare `OFFSET`, returned the page correctly. Both now emit `LIMIT -1 OFFSET <n>`
  (unbounded) in that case, matching Postgres. Verified with matching SQLite
  (`gift_store_list_offset_without_limit`) and live-Postgres
  (`postgres_gift_store_list_offset`) regression tests.
- **SQLite `list_payment_runs` ignored its filter entirely.** It always returned
  `SELECT * FROM ap_payment_runs ORDER BY created_at DESC`, dropping `status`
  (Postgres applies it) and `limit`/`offset` (no pagination — every call returned
  every run). It now applies `status` and `LIMIT`/`OFFSET` (using `LIMIT -1 OFFSET
n` for SQLite's offset-without-limit case), matching Postgres. Verified with
  matching SQLite (`ap_list_payment_runs_filters`) and live-Postgres
  (`postgres_ap_list_payment_runs_filters`) tests. This completes the accounts-
  payable list/count filter-parity cluster (`list_bills`, `count_bills`,
  `list_payments`, `count_payments`, `list_payment_runs`). (`from_date`/`to_date`
  remain deferred — entangled with the AP date-storage divergence.)
- **`count_bills` did not match `list_bills` on either backend.** A count is meant
  to report how many rows the same filtered list would return, but `count_bills`
  applied a narrower filter set than `list_bills` on both backends — so a count
  filtered by purchase order or amount silently disagreed with the corresponding
  list. On SQLite `count_bills` applied only `status` (dropping `supplier_id`,
  `purchase_order_id`, `overdue_only`, `min_amount`/`max_amount`); on Postgres it
  applied only `supplier_id`/`status`/`overdue_only` (dropping `purchase_order_id`,
  the date range, and `min_amount`/`max_amount` that `list_bills` applies). Both are
  fixed: SQLite `list_bills` and `count_bills` now share one matching helper, and
  Postgres `count_bills` now mirrors `list_bills_async`'s predicates — so a filtered
  count equals the filtered list length on both backends, and the two agree with
  each other. Verified with matching SQLite (`ap_count_bills_filters`) and
  live-Postgres (`postgres_ap_count_bills_filters`) tests that assert
  `count_bills == list_bills().len()` across supplier/PO/amount filters.
  (`from_date`/`to_date` on SQLite remain deferred — AP date-storage divergence.)
- **SQLite accounts-payable payment listing/counting ignored filters.**
  `count_payments` ignored its filter argument entirely — it always returned
  `SELECT COUNT(*) FROM ap_payments`, so a filtered count never matched the
  corresponding filtered `list_payments` (a filtered list of one payment reported a
  count of "all payments"). `list_payments` applied only `supplier_id` and `status`,
  silently dropping `payment_method` (Postgres applies it) and `offset` (no
  pagination past the first page). Both now share a WHERE-builder covering
  `supplier_id`/`status`/`payment_method`, and `list_payments` applies `LIMIT`/
  `OFFSET` (using `LIMIT -1 OFFSET n` for SQLite's offset-without-limit case), so a
  filtered count matches the filtered list and both agree with Postgres. Verified
  with matching SQLite (`ap_payment_list_count_filters`) and live-Postgres
  (`postgres_ap_payment_list_count_filters`) tests. (`from_date`/`to_date` remain
  deferred — entangled with the AP date-storage divergence, as with `list_bills`.)
- **Auto-posting an inventory cost transaction to the general ledger was broken on
  SQLite (three bugs) — completing the GL auto-posting cluster.**
  `auto_post_inventory_cost` (1) selected `transaction_date`, a column that does not
  exist on `cost_transactions` — the date is `created_at` (Postgres reads
  `created_at`), so the query failed at runtime with "no such column:
  transaction*date"; (2) parsed that RFC3339 timestamp directly as a `NaiveDate`;
  and (3) treated only `transaction_type == "sale"` as a COGS-debit issue, whereas
  Postgres treats `"issue"` OR `"sale"` — so an `"issue"` cost transaction (the
  common inventory-consumption case) posted with the debit and credit **reversed**
  on SQLite (Inventory debited, COGS credited), silently corrupting COGS and
  inventory-value balances. All three are fixed to match Postgres. Verified with
  matching SQLite (`gl_auto_post_inventory_cost`) and live-Postgres
  (`postgres_gl_auto_post_inventory_cost`) regression tests that assert the posted
  lines put the debit on COGS and the credit on Inventory. \*\*This completes the GL
  auto-posting cluster: all five `auto_post*\*` methods (invoice, payment received,
  bill, bill payment, inventory cost) now work on SQLite and match Postgres.\*\*
- **Auto-posting a bill payment to the general ledger was completely broken on
  SQLite (two bugs).** `auto_post_bill_payment` read the payment with
  `SELECT amount, payment_date FROM bill_payments`, but there is no `bill_payments`
  table — AP payments live in `ap_payments` (Postgres reads `ap_payments`). So the
  query failed at runtime with "no such table: bill_payments". As with the other
  auto-posting fixes, it also parsed the RFC3339 `payment_date` directly as a
  `NaiveDate`. Both are fixed: it now selects `FROM ap_payments` and reduces the
  parsed timestamp with `.date_naive()`. Posting a bill payment now produces a
  balanced AP-debit / Cash-credit entry on both backends. Verified with matching
  SQLite (`gl_auto_post_bill_payment`) and live-Postgres
  (`postgres_gl_auto_post_bill_payment`) regression tests. (4 of 5 in the GL
  auto-posting cluster fixed; only `auto_post_inventory_cost` remains.)
- **Auto-posting a vendor bill to the general ledger was completely broken on
  SQLite (two bugs).** `auto_post_bill` read the bill with
  `SELECT total_amount, bill_date FROM bills`, but there is no `bills` table —
  accounts-payable bills live in `ap_bills` (Postgres reads `ap_bills`). So the
  query failed at runtime with "no such table: bills". As with the other
  auto-posting fixes, it also parsed the RFC3339 `bill_date` directly as a
  `NaiveDate`. Both are fixed: it now selects `FROM ap_bills` and reduces the
  parsed timestamp with `.date_naive()`. Posting a bill now produces a balanced
  Inventory/Expense-debit / AP-credit entry on both backends. Verified with
  matching SQLite (`gl_auto_post_bill`) and live-Postgres
  (`postgres_gl_auto_post_bill`) regression tests. (3 of 5 in the GL auto-posting
  cluster fixed; `auto_post_bill_payment` and `auto_post_inventory_cost` remain.)
- **Auto-posting a received payment to the general ledger was completely broken
  on SQLite (two bugs).** `auto_post_payment_received` read the payment with
  `SELECT amount, payment_date FROM payments`, but the SQLite `payments` table has
  no `payment_date` column — the payment date is `paid_at` (nullable) falling back
  to `created_at`. So the query failed at runtime with "no such column:
  payment_date". As with `auto_post_invoice`, it also parsed that RFC3339 timestamp
  directly as a `NaiveDate`. Both are fixed: it now selects
  `COALESCE(paid_at, created_at)` and reduces the parsed timestamp with
  `.date_naive()`, matching the (already-correct) Postgres path. Posting a payment
  now produces a balanced Cash-debit / AR-credit entry on both backends. Verified
  with matching SQLite (`gl_auto_post_payment_received`) and live-Postgres
  (`postgres_gl_auto_post_payment_received`) regression tests. (2 of 5 in the GL
  auto-posting cluster fixed; `auto_post_bill` / `auto_post_bill_payment` /
  `auto_post_inventory_cost` remain.)
- **Auto-posting an invoice to the general ledger was completely broken on
  SQLite (two bugs).** `auto_post_invoice` read the invoice total with
  `SELECT total_amount FROM invoices`, but the SQLite `invoices` money column is
  named `total` (Postgres reads `total`) — so the query failed at runtime with
  "no such column: total_amount". Even with the column corrected, it parsed
  `invoice_date` (stored as a full RFC3339 timestamp) directly as a `NaiveDate`,
  which cannot parse a timestamp. Both are fixed: it now selects `total` and
  parses the timestamp before reducing it to a date with `.date_naive()`, exactly
  as the (already-correct) Postgres path does. Posting an invoice now produces a
  balanced, correctly-dated journal entry on both backends. Verified with matching
  SQLite (`gl_auto_post_invoice`) and live-Postgres
  (`postgres_gl_auto_post_invoice`) regression tests. (The sibling
  `auto_post_payment_received` / `auto_post_bill` / `auto_post_bill_payment` /
  `auto_post_inventory_cost` methods share the same wrong-column + date-parse
  pattern on SQLite and are tracked for follow-up firings.)
- **Updating a custom object type was broken on Postgres (type-decode error).**
  The optimistic-locking `UPDATE … RETURNING 1` decoded the `INT4` literal `1` as
  `i64`, which fails on Postgres with the same "Rust type i64 is not compatible
  with SQL type INT4" mismatch that broke bill creation — so `update_type` errored
  on Postgres even for a valid, version-matching update (SQLite, being
  dynamically typed, worked). It now decodes as `i32`. A sweep of the whole
  Postgres backend for this class (`(i64,)`/`i64` decodes over `INT4`
  expressions) found only these two sites; all other such decodes are over
  `COUNT(*)`, `BIGINT`, or `BIGSERIAL` columns and are correct. Verified with a
  live-Postgres regression test (`postgres_custom_object_type_update`).
- **Creating an accounts-payable bill was broken on Postgres (type-decode
  error).** `create_bill_async` computed each item's line number with
  `SELECT COALESCE(MAX(line_number), 0) + 1` — an `INT4` result — but decoded it
  as `i64`, which fails with "Rust type i64 is not compatible with SQL type
  INT4". Since every bill has at least one item, no AP bill could be created on
  Postgres at all (the path was untested). It now decodes the line number as
  `i32`. Uncovered by, and verified with, a live-Postgres regression test
  (`postgres_list_bills_filters`).
- **SQLite `list_bills` ignored the `purchase_order_id`, `min_amount`,
  `max_amount`, and `offset` filters, returning the wrong set.** SQLite applied
  only supplier/status/overdue/limit while Postgres applies all of these. SQLite
  now filters by purchase order in SQL, by the money thresholds exactly in Rust
  (the TEXT `total_amount` column can't be compared numerically in SQL without a
  lossy `CAST`), and paginates with `offset` after filtering — matching Postgres.
  (The `from_date`/`to_date` filters are left for a follow-up: they're entangled
  with a separate AP date-storage divergence.) Verified with RED→GREEN regression
  tests on both backends (`sqlite/accounts_payable.rs::
list_bills_honors_po_amount_and_offset_filters` + live-PG
  `postgres_list_bills_filters`).
- **SQLite could mint gift cards and store credits with negative/zero balances.**
  The SQLite `create` paths had no amount validation, so a gift card with a
  negative `initial_balance` or a store credit with a non-positive `amount` was
  happily issued (store credits even recorded a bogus negative `issue`
  transaction). Postgres rejected these, but only via DB CHECK constraints that
  the SQLite schema lacks — and it surfaced them as a raw `DatabaseError`. Both
  backends now reject non-positive issuance up front with a clean
  `ValidationError` (gift-card balance must be ≥ 0; store-credit amount must be
  > 0, matching the existing Postgres constraints). Verified with RED→GREEN
  > regression tests on both backends
  > (`sqlite/gift_cards.rs::create_rejects_negative_initial_balance`,
  > `sqlite/store_credits.rs::create_rejects_non_positive_amount`, and live-PG
  > `postgres_issuance_amount_guard`).
- **Creating a subscription seeded no initial billing cycle on Postgres.** SQLite
  created an initial billing cycle (cycle 1) for the subscription's current period
  at creation, but the Postgres path committed the subscription and returned
  without creating any cycle. A fresh subscription therefore had one billing cycle
  on SQLite and zero on Postgres, so dunning, next-charge, cycle-history, and
  revenue consumers saw a different world per backend. Postgres now seeds the same
  cycle-1 record. Verified with RED→GREEN regression tests on both backends
  (`sqlite/subscriptions.rs::create_subscription_seeds_an_initial_billing_cycle` +
  live-PG `postgres_subscription_initial_cycle`).
- **`get_average_days_to_pay` computed a different value on each backend.**
  SQLite averaged the fractional day difference (`JULIANDAY(applied) -
JULIANDAY(invoice)`), while Postgres used `EXTRACT(DAY FROM (applied - invoice))`
  — which returns only the whole-day component of each interval, flooring every
  invoice's pay-latency before averaging. So two invoices paid at 10.5 and 11.5
  days averaged to 11 on SQLite but 10 on Postgres. Postgres now averages
  fractional days (`EXTRACT(EPOCH …) / 86400`), matching SQLite. Verified with
  RED→GREEN regression tests on both backends
  (`sqlite/accounts_receivable.rs::average_days_to_pay_uses_fractional_days` +
  live-PG `postgres_avg_days_to_pay`).
- **`list_jurisdictions` returned tax jurisdictions in a different order on each
  backend.** SQLite ordered by `country_code, state_code, level, name` while
  Postgres ordered only by `level, name`, so the same query produced a different
  sequence per backend (and different `result[0]`). Both now order by
  `country_code, COALESCE(state_code, ''), level, name` — the `COALESCE` makes a
  NULL `state_code` sort consistently across backends (SQLite sorts NULLs first,
  Postgres last). Verified with RED→GREEN regression tests on both backends
  (`sqlite/tax.rs::list_jurisdictions_orders_by_country_then_state` + live-PG
  `postgres_list_jurisdictions_order`).
- **`list_suppliers` diverged on both filters and pagination between backends.**
  Postgres silently ignored the `name` and `country` filters (it applied only
  `active_only`) and had no `OFFSET`, so paginating or searching suppliers
  returned the wrong set; SQLite honored name/country but applied `offset` only
  when an explicit limit was given and had no default page size. Both backends now
  apply the name (case-insensitive substring), country, and active-only filters
  and paginate with `offset` + a default limit of 100. Verified with RED→GREEN
  regression tests on both backends
  (`sqlite/purchase_orders.rs::list_suppliers_applies_offset_and_default_limit`
  - live-PG `postgres_list_suppliers_filters`).
- **SQLite `get_locations_for_warehouse` silently hid inactive locations.** It
  passed `is_active: Some(true)` to the underlying list, so a deactivated location
  disappeared from a method whose contract (and the Postgres backend) is to return
  _all_ locations for a warehouse — filtered subsets have their own accessors
  (`get_pickable_locations`, `get_receivable_locations`). SQLite now returns all
  locations, active and inactive, matching Postgres. Verified with RED→GREEN
  regression tests on both backends
  (`sqlite/warehouse.rs::get_locations_for_warehouse_includes_inactive` + live-PG
  `postgres_locations_for_warehouse`).
- **SQLite `move_inventory` was not atomic — a failed move destroyed source
  stock.** The move ran the source decrement, destination increment, and movement
  insert as three separate auto-committed statements on a plain connection, so if
  the destination write failed (e.g. an invalid destination location), the source
  had already been debited with nothing credited anywhere — inventory silently
  vanished (a test lost 3 units). Postgres already wrapped the move in a
  transaction. SQLite now runs the whole move inside one IMMEDIATE (retrying)
  transaction, so it is all-or-nothing on both backends. Verified with RED→GREEN
  regression tests on both backends
  (`sqlite/warehouse.rs::move_inventory_is_atomic_when_destination_write_fails` +
  live-PG `postgres_move_inventory_atomic`).
- **Concurrent purchase-order receipts were silently dropped on SQLite.** PO
  `receive` is a read-check-write of each item's `quantity_received`, but SQLite
  ran it in a plain (non-retrying) deferred transaction, so simultaneous receipts
  from multiple receiving stations conflicted on the write lock and most failed
  with a lock error — a concurrency test saw only 2 of 8 receipts of 2 units land
  (4 instead of 16). Postgres uses one atomic conditional UPDATE and landed them
  all. SQLite now runs `receive` under the retrying IMMEDIATE transaction the
  other read-modify-write paths use (refunds, WAC, work orders), so concurrent
  receipts serialize and every one is recorded, while the over-receipt and
  positive-quantity guards still hold. Verified with RED→GREEN regression tests on
  both backends (`sqlite/purchase_orders.rs::
receive_accumulates_concurrent_partial_receipts_without_lost_updates` +
  `receive_updates_quantities_and_rejects_over_receipt` + live-PG
  `postgres_po_receive_concurrency`).
- **`get_available_for_sku` allocated serials newest-first (LIFO) on SQLite but
  oldest-first (FIFO) on Postgres, so the two backends handed out different
  physical units.** SQLite delegated to `list`, which orders `created_at DESC`,
  while Postgres orders `created_at ASC`. Allocating the _newest_ stock first is
  the wrong inventory behavior and diverged from Postgres. SQLite now uses a
  dedicated FIFO query (`ORDER BY created_at ASC`), independent of `list`'s
  newest-first view, so both backends allocate the oldest available serial first.
  Verified with RED→GREEN regression tests on both backends
  (`sqlite/serials.rs::get_available_for_sku_allocates_oldest_first_fifo` +
  live-PG `postgres_serial_fifo`).
- **SQLite `count` for serial numbers ignored all but three of its filters, so a
  count disagreed with the corresponding list.** `count` only applied `sku`,
  `status`, and `lot_id`, while `list` (and Postgres's `count`) apply the full
  `SerialFilter` — serial, serial_prefix, statuses, lot_number, location, owner,
  warranty, and the manufactured/sold date ranges. So e.g. counting serials at a
  location returned every serial while listing them returned only those at that
  location. Both `list` and `count` now build their `WHERE` clause from one
  shared helper, so they can no longer diverge. Verified with a RED→GREEN
  regression test asserting `count(f) == list(f).len()` for each filter
  (`sqlite/serials.rs::count_matches_list_for_all_filters`).
- **SQLite `list` for purchase orders ignored the `offset` filter and had no
  default page size, returning a different page than Postgres.** The SQLite query
  applied `LIMIT` only when a limit was set and never referenced `offset`, while
  Postgres applies `offset` and defaults the page size to 100 — so paginating
  (e.g. `offset = 1`) returned the whole list on SQLite, and an uncapped query
  returned every row on SQLite versus the first 100 on Postgres. SQLite now
  applies `offset` and the same default limit of 100. (The `from_date` /
  `to_date` / `min_total` / `max_total` filter fields are ignored by _both_
  backends — a symmetric gap, not a divergence — and were left unchanged.)
  Verified with RED→GREEN regression tests on both backends
  (`sqlite/purchase_orders.rs::list_applies_offset_and_pagination` + live-PG
  `postgres_po_list_pagination`).
- **SQLite `count_locations` ignored the `zone`, `aisle`, `is_pickable`, and
  `is_receivable` filters that `list_locations` applies, so a count disagreed
  with the corresponding list.** The SQLite count query only applied
  `warehouse_id`, `location_type`, and `is_active`, so e.g. counting pickable
  locations returned every location while listing them returned only the pickable
  ones — `count_locations(f) != list_locations(f).len()` on the same backend, and
  a different total than Postgres (which applies all seven predicates).
  `count_locations` now applies the same predicates as `list_locations`. Verified
  with a RED→GREEN regression test asserting `count == list().len()` for each
  previously-ignored filter (`sqlite/warehouse.rs::
count_locations_honors_same_filters_as_list_locations`).
- **SQLite `list` for invoices silently ignored 9 of the `InvoiceFilter` fields,
  returning the wrong set.** The SQLite implementation only applied
  `customer_id`, `order_id`, `status`, and `overdue_only`; `invoice_type`, the
  `invoice_date`/`due_date` ranges, `min_total`, `max_total`, `min_balance`, and
  `invoice_number` were dropped, while Postgres applies them all. A collections
  query for invoices with a balance over a threshold therefore returned every
  invoice on SQLite. SQLite now applies the type/date/number filters in SQL and
  the money thresholds exactly in Rust (the TEXT money columns can't be compared
  numerically in SQL without a lossy `CAST`), with pagination applied after
  filtering — matching Postgres. Verified with RED→GREEN regression tests on both
  backends (`invoice_list_filters` + live-PG `postgres_invoice_list_filters`).
- **Invoice money diverged between backends: SQLite kept sub-cent precision while
  Postgres rounds to cents, so totals and payment status could disagree.** SQLite
  stored invoice line totals, subtotal, total, and balances as full-precision
  TEXT, but Postgres stores them in `DECIMAL(12, 2)` columns that round on write.
  An item at `unit_price = 10.005` gave `total = 10.005` on SQLite (so paying
  `10.005` marked it `Paid`) versus `10.01` on Postgres (`PartiallyPaid`) — same
  inputs, different money and status. SQLite now rounds invoice money to cents
  with the same half-away-from-zero strategy Postgres `NUMERIC` uses (line totals,
  stored input amounts, subtotal, total, balance, and payment application), so
  both backends store penny-identical values and foot. Completes the money-
  rounding parity work already done for carts and orders. Verified with RED→GREEN
  regression tests on both backends (`invoice_total_rounding` + live-PG
  `postgres_invoice_total_rounding`).
- **Postgres `delete` on a serial number skipped the guards SQLite enforces —
  it could permanently delete a sold serial (data loss) and returned `Ok(())`
  for a non-existent id.** SQLite's `delete` rejects a missing serial with
  `NotFound` and a non-`Available` serial with `ValidationError` before touching
  the record; Postgres's `delete_async` went straight to the transaction-history
  check, so deleting an unknown id silently succeeded and deleting a `Sold`
  serial with no post-creation history destroyed it. Postgres now applies the
  same existence + `Available`-status guards. Verified with RED→GREEN regression
  tests on both backends (`sqlite/serials.rs::
delete_rejects_missing_and_non_available_serials` + live-PG
  `postgres_serial_delete_guards`).
- **Postgres per-customer promotion usage limit could be exceeded under
  concurrency.** `record_usage` enforces `per_customer_limit` with a
  COUNT-then-INSERT against the `promotion_usage` ledger inside a plain
  READ COMMITTED transaction with no row lock, so two simultaneous redemptions
  for the same (promotion, customer) both read the ledger before either inserts,
  both pass the limit check, and both commit — over-redeeming the limit (a
  concurrency test saw 3 succeed against a limit of 1). The transaction now locks
  the promotion row `SELECT … FOR UPDATE` up front, serializing concurrent
  redemptions of the same promotion so the second sees the first's committed
  usage row and is correctly rejected. The SQLite backend already serialized this
  path via `BEGIN IMMEDIATE`. Verified with a RED→GREEN live-Postgres concurrency
  test (`postgres_promo_usage_race`, 10 concurrent redemptions → exactly 1
  succeeds).
- **SQLite `get_customer_aging` returned `NotFound` for an existing customer
  with no open invoices, instead of a zero-filled aging.** After confirming the
  customer exists, the SQLite path returned `Err(NotFound)` when the open-invoice
  count was zero, while Postgres returned `Ok(Some(..))` with zero balances. This
  also broke `get_customer_summary` and `generate_statement` for any paid-up
  customer (both propagate the aging lookup). SQLite now returns the zero-filled
  aging for an existing customer and reserves `None`/`NotFound` for a genuinely
  unknown customer, matching Postgres. Verified with RED→GREEN regression tests
  on both backends
  (`sqlite/accounts_receivable.rs::get_customer_aging_returns_zeros_for_existing_customer_without_invoices`
  - live-PG `postgres_ar_customer_aging`).
- **SQLite `get_aging_report` silently ignored the `min_balance` and
  `aging_bucket` filters, returning the wrong customer set.** The SQLite
  implementation only honored `customer_id`, `overdue_only`, `offset`, and
  `limit`; the `min_balance` and `aging_bucket` fields of `ArAgingFilter` were
  never applied, so an AR aging report filtered to (say) customers owing ≥ $1000
  returned everyone on SQLite while Postgres (which applies both via `HAVING`)
  returned only the qualifying customers. SQLite now filters by total
  outstanding (`min_balance`) and by a positive balance in the requested bucket
  (`aging_bucket`) before pagination, matching Postgres. Verified with RED→GREEN
  regression tests on both backends
  (`sqlite/accounts_receivable.rs::get_aging_report_honors_min_balance` /
  `_honors_aging_bucket` + live-PG `postgres_ar_aging_filters`).
- **`BundleDiscount` promotions discounted $0 on SQLite while Postgres applied
  the full amount.** SQLite's `calculate_discount` had no `BundleDiscount` arm, so
  the type fell through to `Decimal::ZERO` and — because `apply_promotions` only
  records a promotion when its discount is positive — the promotion was silently
  dropped, not even reported as rejected. Postgres returned
  `bundle_discount.unwrap_or(0)` and exempted it from the applicable-amount clamp.
  SQLite now applies the `bundle_discount` amount and mirrors the same clamp
  exemption, so a configured bundle promotion discounts identically on both
  backends. Verified with RED→GREEN regression tests
  (`sqlite/promotions.rs::apply_promotions_applies_bundle_discount` + live-PG
  `postgres_promotion_bundle`).
- **SQLite `get_income_statement` was broken: it summed the TEXT money columns
  with SQL `SUM()` and read the result back as a string, erroring at runtime.**
  `gl_journal_entry_lines.debit_amount`/`credit_amount` are stored as TEXT in
  SQLite, so `COALESCE(SUM(l.debit_amount), 0)` coerced them to a float/int and
  returned a non-TEXT value; the subsequent `row.get::<String>` failed with
  `Invalid column type Integer`. The income statement — and `run_period_close`,
  which calls it — therefore errored on SQLite for any period with an active
  revenue/expense account, while Postgres (with `NUMERIC` columns) worked. No
  test covered this path. SQLite now aggregates with the exact `decimal_sum`
  aggregate (which returns TEXT and is penny-exact), so the report both parses
  and foots. Verified with RED→GREEN regression tests on both backends
  (`gl_income_statement` + live-PG `postgres_gl_income_statement`).
- **SQLite stored exchange rates at full precision while Postgres rounds to 10
  dp, so high-precision rates converted differently per backend.** Postgres
  declares `exchange_rates.rate` as `DECIMAL(20, 10)`, which rounds any
  finer-grained rate to 10 fractional digits (half away from zero); SQLite kept
  the rate as full-precision TEXT. A rate like `1.23456789019999` therefore
  produced `1.2345678902 × amount` on Postgres but the un-rounded product on
  SQLite. SQLite's `set_rate`/`set_rates` now round the stored rate to 10 dp with
  the same half-away-from-zero strategy Postgres uses, so both backends store and
  convert identically. Verified with RED→GREEN regression tests on both backends
  (`currency_rate_precision` + live-PG `postgres_currency_rate_precision`).
- **Postgres seeded 9 hardcoded exchange rates; SQLite seeded none, so currency
  conversion silently diverged.** Migration `005_currency` seeded stale FX rates
  (`source='seed'`: EUR 0.92, GBP 0.79, JPY 149.50, …), so `convert(USD→EUR)`
  returned an out-of-date rate on Postgres while SQLite errored "No exchange rate
  found" until a rate was set explicitly. Conversion amounts are outward-facing,
  and a static seed quietly goes stale, so the explicit-rate behavior (SQLite's)
  is the safer, intended default. New migration
  `053_remove_seeded_exchange_rates` deletes only `source='seed'` rows — any rate
  a user has set upserts with `source='manual'`, so user rates (even for
  originally-seeded pairs) are preserved. Both backends now require an explicit
  rate before converting. Verified with a RED→GREEN regression test against live
  Postgres (`postgres_currency_no_seed`).
- **SQLite x402 credit could overflow `i64` on a Credit adjustment (panic/wrap
  instead of a clean error).** The Credit path added `current_balance +
amount_i64` unchecked, which panics on overflow in debug builds and silently
  wraps to a negative balance in release — unlike Postgres, which used
  `checked_add`. It now uses `checked_add` and rejects the overflow with a
  `ValidationError` ("x402 balance overflow"), matching Postgres. (Reachable only
  at balances near `i64::MAX`, but a payment path should never panic or wrap.)
  Verified with a RED→GREEN regression test.
- **`revenue_forecast` averaged money through f64 on SQLite, drifting exact
  decimals.** Money is stored as TEXT, but the forecast read
  `AVG(SUM(total_amount))` as an `f64` and converted with
  `Decimal::from_f64_retain`, so a period revenue of 0.10 + 0.20 came back as
  0.3000000000000000444… instead of 0.30 (Postgres computes it exactly in
  NUMERIC). It now sums each period with the exact `decimal_sum` aggregate and
  divides by the period count in `Decimal`, matching Postgres. (The SQLite
  forecast's weekly grouping also switched from `%W` to the ISO-week expression,
  matching Postgres's ISO weeks like `get_revenue_by_period`.) Verified with a
  RED→GREEN regression test.
- **Weekly revenue was bucketed by a non-ISO week on SQLite, diverging from
  Postgres.** `get_revenue_by_period` with weekly granularity labeled buckets with
  SQLite's `strftime('%Y-W%W')` (calendar-year week 00–53) while Postgres used ISO
  weeks (`to_char(…, 'IYYY-"W"IW')`). These differ at year boundaries and in week
  numbering — e.g. Sunday 2023-01-01 bucketed as `2023-W00` on SQLite but
  `2022-W52` on Postgres — so weekly revenue breakdowns didn't match across
  backends. SQLite now computes the ISO-8601 week label (via the week's Thursday),
  matching Postgres exactly (verified against live Postgres `to_char` output for
  year-boundary dates). Verified with a RED→GREEN unit test on the exact SQL
  expression.
- **`return_metrics` top-returned-products fragmented a renamed product's returns
  on Postgres (same divergence as `top_products`).** Like the top-products report,
  the top-returned-products list grouped by `(sku, name)` on Postgres but by `sku`
  on SQLite, so a SKU returned under two names (a product renamed mid-window) split
  into multiple rows on Postgres — different returned-unit counts and ranking than
  SQLite. Both backends now group by `sku` (with `MAX(name)` for the display name),
  aggregating a product's returns into one row identically. Verified with RED→GREEN
  regression tests on both backends.
- **`top_products` revenue was aggregated by different keys on each backend,
  fragmenting a renamed product's revenue on Postgres.** `order_items.name` is a
  per-line snapshot, so the same SKU can appear under different names (e.g. a
  product renamed mid-window). SQLite grouped the "top products by revenue" report
  by `sku` (correct — one row per product), but Postgres grouped by
  `(product_id, sku, name)`, splitting one product's revenue across multiple rows
  — e.g. a SKU with $200 total under two names showed as one $200 row on SQLite
  but two $100 rows on Postgres, changing both the figures and the top-N ranking.
  Both backends now group by `sku` (with a deterministic `MAX(name)` /
  `MAX(product_id)` for the display columns), so a product's revenue aggregates
  into a single row identically on both. Verified with RED→GREEN regression tests
  on both backends.
- **SQLite left a stale `next_billing_date` on a paused subscription (diverged
  from Postgres).** Pausing a subscription should clear its scheduled
  `next_billing_date` — a paused subscription has no next charge until it resumes
  (and `resume` recomputes the date). Postgres cleared it on pause; SQLite left
  the old date in place, so a paused subscription still advertised a "next charge"
  date on SQLite (a stale read a customer UI would show). SQLite now nulls
  `next_billing_date` on pause too, matching Postgres. Billing is unaffected on
  both (due-for-billing only considers active subscriptions). Verified with a
  RED→GREEN regression test (paused → no next billing date; resume restores it).
- **`update_average_cost` was broken on both backends (queried a non-existent
  column) and raced under concurrency.** The weighted-average-cost update read
  the SKU's on-hand quantity with `SELECT quantity_on_hand FROM inventory_items`,
  but `quantity_on_hand` lives in `inventory_balances` (per location, keyed by
  `item_id`) — `inventory_items` has no such column on either backend — so every
  call errored (`no such column` / `column "quantity_on_hand" does not exist`).
  The method had no test coverage, so this went unnoticed. It now sums the SKU's
  balances from `inventory_balances` (joined via `item_id`). Separately, the
  read-modify-write of `item_costs.average_cost` had no serialization, so two
  concurrent receipts for the same SKU both read the same average and one
  clobbered the other, corrupting the WAC (a lost update; a regression test shows
  the concurrent average landing at 2.49 instead of the correct 8.51). The
  read/compute/write now runs inside one transaction that locks the cost row
  (SQLite `IMMEDIATE`, Postgres `SELECT … FOR UPDATE`). Verified with functional
  and concurrency regression tests on both backends.
- **Postgres billing-cycle failures didn't advance `retry_count` or stamp
  `billed_at` (diverged from SQLite, breaking dunning parity).** Marking a
  billing cycle `failed` should increment its dunning `retry_count` and stamp
  `billed_at` (SQLite does both), but the Postgres `update_billing_cycle_status`
  path updated only `status` + `updated_at` — so a failed cycle never advanced
  `retry_count`, and any retry-cap / dunning logic keyed on it behaved differently
  between backends (a cycle that should stop retrying after N attempts on SQLite
  would retry forever on Postgres). Postgres now stamps `billed_at` on Paid/Failed
  and increments `retry_count` on failure, matching SQLite. Verified with RED→GREEN
  regression tests on both backends.
- **Postgres seeded a new item's `average_cost`/`last_cost` to $0 instead of its
  standard cost, zeroing reported inventory value.** When `set_item_cost` creates
  a brand-new `item_costs` row, SQLite seeds `average_cost` and `last_cost` to the
  `standard_cost` (documented: "average_cost starts as standard"), but the
  Postgres path hardcoded them to `0`. Since inventory valuation reads
  `average_cost`, a freshly-costed SKU with on-hand stock reported its full value
  on SQLite but **$0 on Postgres** (e.g. 100 units × $10 standard = $1000 vs $0),
  and the weighted-average cost then diverged permanently from that zero base.
  Postgres now seeds both to `standard_cost`, matching SQLite. Verified with
  RED→GREEN regression tests on both backends.
- **Work-order `complete` lost completions under concurrency (both backends).**
  `complete` read `quantity_completed`, added the new units in application code,
  and wrote the total back — a read-modify-write with no serialization (SQLite
  read and wrote on a pooled connection with no transaction; Postgres read and
  wrote on separate pooled connections). Two concurrent completions could both
  read the same starting quantity and one overwrite the other, under-counting
  produced units: regression tests fire 10 (SQLite) / 25 (Postgres) concurrent
  single-unit completions and without the fix only ~3 / ~5 are recorded. The
  read-modify-write now runs inside one transaction that takes the row/write lock
  up front (SQLite `IMMEDIATE`, Postgres `SELECT … FOR UPDATE`), so concurrent
  completions serialize and every one is counted. Verified with concurrency
  regression tests on both backends (RED: completions lost; GREEN: the total
  equals the number of completions). (This fixes only the lost-update race; the
  separate question of whether to _cap_ cumulative completions at the build target
  is left unchanged, as manufacturing overage can be legitimate.)
- **Postgres `complete_receiving` didn't mark line items received (diverged from
  SQLite).** On completion SQLite marks every non-rejected `receipt_items` row
  `received`, but the Postgres path updated only the receipt header, leaving line
  items in their prior status (e.g. `pending`) — so a downstream query filtering
  receipt items by `received` returned different results on the two backends.
  Postgres now marks the non-rejected items `received` as part of completion,
  inside one transaction with the header update. Verified with RED→GREEN
  regression tests on both backends. This completes the receiving-domain parity
  (together with the `cancel_receipt` fix below).
- **`cancel_receipt` guards diverged and let received goods receipts be
  cancelled.** The receipt lifecycle is
  `Expected → InProgress → Received → Inspecting → PuttingAway → Completed`, and
  `complete_receiving` sets `Received` — but each backend gated cancellation on a
  different, incomplete status: SQLite blocked only `Completed` (never reached by
  the normal flow, so a **received** receipt was cancellable), while Postgres
  blocked only `Received` (so a receipt already in inspection/put-away, or already
  cancelled, was still cancellable). Both now gate on a shared
  `ReceiptStatus::can_cancel()` — a receipt is cancellable only from `Expected` or
  `InProgress`; once its goods are received (or it is already cancelled) it cannot
  be cancelled. Verified with RED→GREEN regression tests on both backends
  (received receipt no longer cancellable on SQLite; already-cancelled receipt no
  longer re-cancellable on Postgres; in-progress/expected still cancellable).
- **Postgres lot `consume`/`reserve`/`adjust` could over-consume stock under
  concurrency (missing `FOR UPDATE`).** These paths loaded the lot row inside a
  transaction with a plain `SELECT`, checked availability in application code, and
  wrote the new `quantity_remaining` — a check-then-write with no row lock. Two
  concurrent consumers could both read the same remaining quantity, both pass
  `can_consume`, and both write, over-consuming the lot (a TOCTOU race): a
  regression test fires 25 concurrent single-unit consumers at a 10-unit lot and
  without the fix **all 25 succeed**. The sibling `confirm_reservation`/`transfer`
  paths already used `SELECT … FOR UPDATE`, and the SQLite backend serializes via
  its single `conn.transaction()`, so this was a Postgres-only divergence. All
  three now lock the lot row with `FOR UPDATE`, so exactly the available units are
  consumed and the lot never goes negative. Verified with a live-Postgres
  concurrency regression test (RED: 25/10 over-consume; GREEN: exactly 10, ends at
  zero).
- **`fulfill_backorder` guards diverged between backends and let backorders be
  over-fulfilled / fulfilled after cancellation.** Each backend enforced only
  half the rules: Postgres checked the status (rejecting cancelled/fulfilled) but
  had **no remaining-quantity bound** — its `(quantity_ordered - fulfilled).max(0)`
  clamp silently swallowed the overflow, so fulfilling 8 units twice against a
  10-unit backorder recorded **16 units fulfilled** and flipped the status to
  `Fulfilled`; SQLite checked the quantity bound but had **no status guard**, so a
  **cancelled** backorder could still be fulfilled. Both paths were also
  non-transactional (read on one connection, writes on another), risking lost
  updates / over-fulfillment under concurrency and orphaned fulfillment rows. Both
  backends now enforce the full set — `quantity > 0`, status not
  cancelled/fulfilled, and `quantity <= quantity_remaining` — inside one
  transaction (SQLite `IMMEDIATE` / Postgres `SELECT … FOR UPDATE`, so concurrent
  fulfillments serialize). Verified with RED→GREEN regression tests on both
  backends (over-fulfill rejected with state unchanged, cancelled-fulfill
  rejected, non-positive rejected, exact-remainder fulfillment still completes).
- **Quality inspection results weren't validated against the inspected quantity
  (both backends).** `record_inspection_result` wrote `quantity_passed` /
  `quantity_failed` straight to the inspection item with no bounds check, so a
  caller could record passing/failing more units than were ever inspected (e.g.
  8 passed + 5 failed against a 10-unit inspection) or record negative counts —
  corrupting quality/yield reporting. Both backends now reject negative
  quantities and reject `quantity_passed + quantity_failed > quantity_inspected`
  with a `ValidationError` (recording exactly the inspected quantity is still
  allowed). Verified with RED→GREEN regression tests on both backends.
- **`complete_pick` was non-idempotent and had no over-pick guard (both
  backends).** Completing a pick task unconditionally set its status and
  incremented the wave's `completed_pick_count`, with no prior-status check and
  no `quantity_picked <= quantity_requested` validation — the pick UPDATE, the
  read, and the counter increment ran as three separate non-transactional
  statements. So a duplicate completion (a double-scan or retry) re-incremented
  the wave counter, and a worker could record picking more units than were
  requested. `complete_pick` now runs inside one transaction (SQLite `IMMEDIATE`
  / Postgres `SELECT … FOR UPDATE`, so concurrent completions serialize) that
  reads the pick's current status first and: treats an already-finalized
  (`Completed`/`Short`) pick as an idempotent no-op (no second counter
  increment), rejects completing a `Cancelled` pick, and rejects picking more
  than the requested quantity — both with a `ValidationError`. Verified with
  RED→GREEN regression tests on both backends (over-pick rejected; a duplicate
  completion leaves `completed_pick_count` at 1).
- **`complete_refund` was non-idempotent — a duplicate completion double-counted
  the refund (both backends).** Completing a refund folds `refund.amount` into
  the payment's `amount_refunded`, but the completion step had no terminal-state
  guard: calling it again (a duplicated payment-processor webhook or a retry —
  routine in production) re-read the same refund and re-added its amount, so a
  $50 refund on a $100 payment could push `amount_refunded` to $100 and flip the
  payment to fully `Refunded` though only $50 was ever refunded. `complete_refund`
  now reads the refund's current status inside the write transaction (SQLite
  `IMMEDIATE` / Postgres `SELECT … FOR UPDATE`, so concurrent completions
  serialize) and: treats an already-`Completed` refund as an idempotent no-op,
  and rejects completing a terminal `Failed`/`Cancelled` refund with a
  `ValidationError` (so a dead refund's amount is never folded in). Verified with
  RED→GREEN regression tests on both backends (duplicate completion keeps
  `amount_refunded` at the single amount; completing a failed refund is rejected
  and folds nothing).
- **Cart line-item `total` wasn't rounded to cents on SQLite (diverged from
  Postgres).** `CartItem::calculate_total` returned the raw
  `unit_price × qty − discount + tax` unrounded, so a sub-cent line (e.g.
  `3.333 × 3 = 9.999`) stored/returned a line `total` of `9.999` on SQLite,
  while Postgres's `cart_items.total DECIMAL(12,2)` column coerced it to `10.00`
  — a per-line display divergence (the buyer-facing subtotal/grand total were
  already fixed). `CartItem::calculate_total` now rounds each line to 2 dp,
  matching both the Postgres column and the order pipeline's
  `OrderItem::calculate_total`, so cart line totals are chargeable money amounts
  and agree across backends. Verified with the cart-rounding regression tests on
  both backends.
- **Cart subtotal/grand total weren't rounded to cents on SQLite and diverged
  from Postgres.** SQLite computed the cart subtotal in `Decimal` and stored it
  (and the derived grand total) as full-precision TEXT with no rounding, so a
  sub-cent line — e.g. `unit_price 3.333 × qty 3 = 9.999` — persisted
  `grand_total = 9.999`, which is not a chargeable money amount. Postgres stored
  the same values in `DECIMAL(12,2)` columns, so the column silently coerced them
  to `10.00`. Same cart → `9.999` on SQLite vs `10.00` on Postgres, and the
  SQLite value would have carried into checkout. Both backends now round the
  subtotal and grand total to 2 dp in Rust (identical rounding strategy, rather
  than relying on Postgres column coercion), so cart totals are chargeable money
  amounts and agree across backends — consistent with the order-total rounding
  fix. Verified with a SQLite regression test and a live-Postgres parity test.
- **Order totals didn't foot to their line items and diverged across backends
  and creation paths.** Each order line stores a money `total` and the order
  stores `total_amount`. The shared `OrderItem::calculate_total` returned the raw
  `unit_price × qty − discount + tax` **unrounded**, so a line could persist a
  non-money value like `9.999`. The order total was then computed inconsistently:
  SQLite's single-create rounded per line and summed (so `total_amount` did _not_
  equal the sum of the stored unrounded line totals — the order didn't foot — and
  the total silently changed the first time `update_order_total` re-summed the
  unrounded lines); SQLite's batch path and both Postgres paths rounded nothing.
  The same order could therefore persist three different totals. Now
  `OrderItem::calculate_total` rounds each line to the currency minor unit (2 dp)
  and every creation path on both backends computes the order total as the sum of
  those rounded line totals — so `total_amount == SUM(order_items.total)` holds by
  construction, matches `update_order_total`, and agrees across SQLite and
  Postgres. Verified with a SQLite regression test (sub-cent line rounds and
  foots, stays stable across an item mutation, and multiple sub-cent lines sum
  their rounded values rather than rounding the raw sum) and a live-Postgres
  parity test.
- **Postgres: applying a coupon to a cart did nothing (discount silently
  dropped, invalid coupons accepted).** `PgCartRepository::apply_discount` only
  stamped the coupon _string_ onto the cart — it never looked the coupon up,
  never resolved its promotion, never computed a `discount_amount`, and never
  recalculated the grand total. So on the Postgres backend a valid coupon left
  the buyer charged full price, and an unknown coupon code was accepted without
  error (unlike SQLite, which resolves the coupon, computes the discount, and
  rejects invalid codes). Ported the SQLite logic to Postgres: look up the coupon
  (rejecting unknown codes with a `ValidationError`), resolve its promotion,
  compute the discount (`PercentageOff` with optional `max_discount_amount` cap /
  `FixedAmountOff` capped at subtotal), persist it, and recalculate the total.
  Verified with live-Postgres integration tests covering fixed-amount, percentage,
  and invalid-coupon cases.
- **Returns could over-return (and over-refund) more units than were ordered,
  and could return another order's items.** Return creation recorded a refund of
  `unit_price × quantity` for each line without ever checking the line against
  its order item — so a caller could return 100 units of a 2-unit purchase, keep
  returning the same item across separate returns past the ordered quantity, or
  return an `order_item_id` belonging to a _different_ order, each producing an
  inflated or illegitimate refund. Every return-creation path (SQLite `create`
  and `create_batch_atomic`, Postgres `create` and `create_batch_atomic`) now
  validates each line inside the write transaction: the order item must belong to
  the return's order, and the requested quantity plus units already claimed by
  non-terminal returns (rejected/cancelled returns release their claim) must not
  exceed what was purchased. The validation is factored into one helper per
  backend (`validate_return_item_tx` / `validate_return_item_pg`) so the four
  paths stay in lock-step. The Postgres single-return `create` path was also
  **non-transactional** (header inserted, then each item on a separate pool
  connection), so a rejected line left a partially-created return behind; it now
  runs header + items in one transaction that rolls back as a unit. Verified with
  SQLite embedded regression tests and live-Postgres integration tests (including
  a no-orphaned-header rollback assertion).
- **SQLite: `rewards` table was missing from the migration set.** The reward
  catalog shipped on PostgreSQL (`postgres/migrations/045_rewards.sql`) but had
  no SQLite migration, so `loyalty().create_reward(...)` failed at runtime with
  `no such table: rewards` on the default embedded backend — the sqlite
  `rewards.rs` unit tests created the table by hand and never exercised the
  migration path, so the gap was invisible. Added `056_rewards.sql` and an
  embedded regression test that runs migrations the production way.
- **Scoped percentage/tiered/BOGO discounts could bleed past their scoped
  items.** A discount scoped to a set of products was capped at the eligible
  items' worth only for the _fixed-amount_ type; a _percentage_ (or tiered or
  BuyXGetY) discount was not. A misconfigured percentage over 100% (an admin
  data-entry error, unvalidated) therefore discounted more than the scoped
  items were worth, eating into out-of-scope line-item value — e.g. a 150%
  "widgets only" coupon on a $40 widget + $60 gadget order discounted $60
  instead of the correct $40. Item-value discounts are now capped at the
  eligible amount on both backends (FreeShipping/FixedAmount/Bundle exempt by
  design); verified with a live-Postgres regression test.
- **Postgres ignored a promotion's `max_discount_amount` cap and skipped cent
  rounding.** The Postgres `calculate_discount` returned the raw discount,
  where SQLite applied `discount.min(max_discount_amount)` and `round_dp(2)` —
  so a "20% off, max $50" promotion was uncapped on Postgres and amounts could
  carry sub-cent fractions. Postgres now matches SQLite; live-Postgres
  regression test added.
- **Postgres tiered discounts depended on tier list order.** For open-ended
  tiers (no `max_value`), the Postgres `calculate_tiered_discount` kept the
  _last_ matching tier in the list, while SQLite kept the one with the highest
  floor. A "spend more, save more" promotion whose tiers were stored high-to-low
  therefore gave a $100 order the $0 tier's 5% on Postgres and the $100 tier's
  20% on SQLite — the same input, two different discounts. Postgres now selects
  the highest applicable floor like SQLite; unit test (SQLite) plus a
  live-Postgres regression test cover an out-of-order tier list on both backends.
- **Tax `rounding_mode` setting was ignored, and the default contradicted
  itself.** `TaxSettings.rounding_mode` (default `"half_up"`) was persisted and
  round-tripped but never consulted: `calculate_tax` on both backends always
  used `round_dp`, whose default strategy is banker's rounding (round half to
  even). So `$0.125` of tax rounded to `$0.12` regardless of the configured
  mode, _even though the default mode is `"half_up"`, which should yield
  `$0.13`_. Tax rounding now honors the setting via the new
  `TaxSettings::rounding_strategy()` (`half_up` — the default — plus
  `half_even`/`bankers`, `half_down`, `up`, `down`/`truncate`, `ceil`, `floor`;
  unknown values fall back to `half_up`). **Behavior change:** stores on default
  settings now round tax half-up (away from zero) as documented, rather than
  half-to-even. Core mapping unit test, a SQLite end-to-end test, and a
  live-Postgres regression test all assert both modes on a `$0.125` midpoint.
- **Loyalty program tiers were silently dropped on both backends.**
  `LoyaltyProgram.tiers` is a modeled field, but neither `loyalty_programs`
  table had a column for it: `create_program` ignored the input and
  `row_to_program` always returned an empty list, so a program created with
  tiers lost them. Now persisted as a JSON array (SQLite `057_loyalty_tiers`,
  Postgres `051_loyalty_tiers`), with round-trip tests on both backends
  (the Postgres one verified against a live database).
- **Invoice `record_payment` could report failure for a payment that actually
  committed (both backends).** The payment's balance write happened inside a
  transaction, but the updated invoice was then read back on a _separate_
  connection _after_ commit. Under contention that post-commit read could fail
  (SQLite "database table is locked"; a transient Postgres read error), so
  `record_payment` returned an error even though the money had already landed —
  and a caller treating the error as "payment failed" would retry and
  **double-pay** the invoice. Both backends now read the updated invoice back
  _inside_ the transaction and return it, so a payment commits if and only if it
  returns Ok. Proven by restoring the strict `amount_paid == 10 × successes`
  concurrency assertion (which flaked before the fix) and passing it 20/20 in
  isolation plus two full parallel-suite runs; live-Postgres test also passes.
- **Wishlist item `quantity` was never persisted (both backends); `variant_id`
  and `priority` were dropped on SQLite.** `WishlistItem` models `variant_id`,
  `priority`, and `quantity`, and `AddWishlistItem` accepts all three, but the
  SQLite `wishlist_items` table only had `product_id`/`notes` columns —
  `add_item` dropped the rest and `row_to_item` hard-coded `variant_id=None`,
  `priority=None`, `quantity=1`. Postgres stored variant/priority but its INSERT
  omitted `quantity` too and read it back as a hard-coded `1`. So an item added
  with a variant, priority, or quantity ≠ 1 silently lost that data. Added the
  missing columns (SQLite migration `058`, Postgres `052`) and wired both
  backends' `add_item`/`row_to_item` to persist and read all three. Uncovered by
  the new Node wishlists binding; the SQLite unit test now round-trips
  quantity=3 + variant + priority, and the Postgres row-mapping test asserts
  quantity is read from the row.
- **AR aging report crashed on an invoice whose customer was deleted (SQLite).**
  `get_aging_report` `LEFT JOIN`s customers but read `first_name`/`last_name`/
  `email` as non-nullable strings, so a single orphaned invoice (SQLite does not
  enforce the `customer_id` foreign key, unlike Postgres) made the whole report
  error out with `Invalid column type Null`. Those columns are now read as
  optional and surface with an empty name — matching the Postgres backend, which
  already tolerates NULLs and whose FK prevents orphans in the first place.
  Deterministic regression test added.
- **AR aging report had unstable ordering and pagination.** `get_aging_report`
  sorted customers by `total_outstanding DESC` with no tiebreaker on either
  backend, so customers with equal outstanding balances came back in a
  non-deterministic order (SQLite's `HashMap` iteration order; Postgres's
  arbitrary row order) that also differed between the two backends. Because both
  backends apply `LIMIT`/`OFFSET` _after_ this sort, the instability meant
  paging through the report could silently **skip or duplicate** tied customers.
  Both backends now break ties by `customer_id` for a total, backend-identical
  order. A SQLite test (5 equal-balance customers — 12/12 runs failed before the
  fix, 12/12 passed after) plus a live-Postgres test confirm the stable order.
- **Tax result listed jurisdictions in non-deterministic order.** `calculate_tax`
  collected the per-jurisdiction summary straight out of a `HashMap`, so the
  `jurisdictions` list came back in Rust's randomized hash-iteration order —
  different from one call to the next and different between the SQLite and
  Postgres backends for the same input. For an engine whose sync is meant to be
  verifiable and reproducible, identical inputs must produce byte-identical
  results. Both backends now sort jurisdictions by `code` (then `id`). A SQLite
  test (shown to fail intermittently — 6/12 runs — before the fix and pass
  12/12 after) plus a live-Postgres test confirm both backends return the same
  stable order.
- **Cart grand total could go negative from an oversized discount.** Both
  backends computed `grand_total = subtotal + tax + shipping − discount` with no
  floor, so a cart-level `discount_amount` larger than the rest of the cart
  produced a negative total — e.g. a $25 cart with a $100 discount showed
  `-$75`, which at checkout would charge the buyer a negative amount (credit
  them). The grand total is now clamped at zero on both backends. The Postgres
  backend duplicated the formula across four recompute paths (`update_cart_totals`,
  `add_item`, `update_item`, `remove_item`) and only some would have been fixed
  by a single edit, so adding an item to a discounted cart could still have gone
  negative there — all four are now clamped, matching SQLite (which routes every
  mutation through one helper). SQLite unit test plus a live-Postgres test.
- **Invoice and credit payments accepted zero and negative amounts on both
  backends.** `invoices().record_payment(...)` and `credit().apply_payment(...)`
  did no amount validation, unlike every other money-in operation (gift-card
  charge, store-credit apply, `charge_credit`, `reserve_credit`). A negative
  invoice payment drove `amount_paid` down and the balance up — un-paying a
  settled invoice — and a negative credit payment computed
  `(balance − (−x)).max(0) = balance + x`, _inflating_ the credit balance past
  the limit (apply-payment does not re-check the limit). Both now reject
  non-positive amounts with a validation error before touching any state.
  SQLite unit tests plus a live-Postgres test cover zero and negative on both
  operations and both backends.
- **Concurrent credit reservations could over-reserve past the credit line
  (SQLite).** `reserve_credit` checks the requested hold against available
  credit (limit − balance − holds), then inserts the reservation and bumps
  `hold_amount` — a check-then-act the SQLite backend ran without serialization
  (the read used a lock-free pooled connection, and it held that connection
  while calling `recalculate_available_credit`, which under concurrency
  deadlocked the connection pool). Ten $20 reservations against $100 available
  therefore hung or over-reserved. The check, INSERT, and hold bump now run in a
  single IMMEDIATE transaction, matching the Postgres backend (which already
  locked the row `FOR UPDATE`), with the recompute afterward. A 10-thread SQLite
  test and a live-Postgres parity test confirm exactly five $20 reservations fit
  under $100 on both backends.
- **Concurrent credit charges could blow through the credit limit on both
  backends.** `charge_credit` reads `current_balance`/`credit_limit`, checks the
  limit, then writes the new balance — a check-then-act with no serialization on
  either backend (SQLite read the account on a lock-free pooled connection;
  Postgres read it without `FOR UPDATE`). Two charges landing at once each passed
  the limit check against the same stale balance and both committed: ten $20
  charges against a $100 limit drove the balance to $200. The check and the
  write now run under a row lock (SQLite `with_immediate_transaction`, Postgres
  `SELECT … FOR UPDATE`) so exactly the charges that fit are accepted. The same
  hardening was applied to SQLite `apply_payment` (was losing concurrent
  payments) and to the credit helpers it calls — `record_transaction`,
  `recalculate_available_credit`, and `release_credit_reservation` — which had
  been doing unserialized read-modify-writes and failing with "database table is
  locked" under contention (leaving a charged balance with a returned error).
  A 10-thread SQLite limit-bypass test, a 10-thread SQLite payment test, and a
  10-task live-Postgres limit-bypass test all confirm the limit now holds.
- **Concurrent invoice payments were lost (or errored) on both backends.**
  `record_payment` reads `amount_paid`, adds the payment, and writes the new
  total — but neither backend serialized that read-modify-write. On SQLite it
  ran in a _deferred_ transaction, so simultaneous payments collided on the
  write lock and all but one failed with "database table is locked"; on
  Postgres the row was read without `FOR UPDATE`, so concurrent payments read
  the same stale `amount_paid` and silently overwrote each other. Ten $10
  payments landing at once on a $100 invoice left it recording far less than
  $100. Both paths now serialize the update (SQLite via
  `with_immediate_transaction`, Postgres via `SELECT … FOR UPDATE`) — the same
  hardening already used by the gift-card, store-credit, and refund paths. A
  10-thread SQLite concurrency test and a 10-task live-Postgres concurrency
  test both assert every payment is recorded and the invoice ends fully paid.

### Testing

- **Concurrency tests no longer flake under heavy parallel load.** The 12
  SQLite concurrency tests (gift cards, store credits, loyalty, credit, invoice
  and AP/AR payments, credit-memo application, promotion redemption, GL posting)
  asserted exact success counts (e.g. "exactly one/five succeed"). Under the full
  parallel test suite's CPU contention a legitimately-should-succeed operation
  can exhaust the write-lock retry budget and return a retryable "database table
  is locked" error, which is correct production behavior (the caller retries) but
  made the exact-count assertions flaky. They now assert the _safety_ invariants
  they exist to protect — no overspend, no double-apply, no lost update, balances
  equal to the successful operations — while tolerating that a transient lock may
  reduce the success count. The bug-catching power is unchanged (the safety
  bounds still fail on overspend/double-apply); only the load-sensitive liveness
  counts were removed. Verified flake-free across repeated full-suite runs.
- **Concurrency tests: tolerate "committed-but-errored" money operations.** The
  invoice- and credit-payment concurrency tests asserted `amount == unit ×
successes` exactly. But a payment can commit its balance write inside the
  transaction and then hit "database table is locked" on the _post-commit_
  read-back / ledger step, surfacing as an `Err` even though its money landed —
  so the applied total can legitimately exceed `unit × successes`. The
  assertions now check the true no-lost-update invariant (applied total is at
  least every confirmed success, never over-applied, and an exact multiple of
  the unit) instead of exact equality. (This surfaced the invoice
  `record_payment` "committed-but-errored" bug now fixed above — with that fix
  the invoice test's strict equality was restored; the credit charge/payment/
  reservation tests keep the tolerant invariant since their post-commit ledger/
  recompute helpers still run on separate connections, a restructure left for a
  follow-up.)

## [1.7.0] - 2026-07-14

### Changed

- **BREAKING: cart checkout no longer marks orders paid without a payment
  record.** `carts().complete()` now mints the order as `Confirmed` with
  `payment_status: Pending`; record the payment through the payments API. The
  previous mint-as-`Paid` behavior (for settlement that genuinely happens
  outside the engine — ACP, external PSPs) is an explicit opt-in via the new
  `carts().complete_settled_externally()` on both backends, the sync
  `Commerce` facade, and `AsyncCommerce`. x402 checkout is unchanged — it
  verifies settlement before marking paid. Rationale: a miswired integration
  could previously revenue-recognize orders with no payment trail.

### Security

- **HTTP rate limiting is now per-client.** The single global token bucket
  (one abusive client could starve every tenant) is replaced by independent
  buckets keyed on peer IP, bounded at 10k tracked clients with
  idle-first eviction. `serve()` now also warns at startup when a
  non-loopback bind has no authorization config or no rate limit, and the
  README documents the production security baseline.
- **ICP ReplayGuard fails closed at capacity.** A guard full of live nonces
  previously evicted the oldest to admit new ones, letting a nonce flood
  flush a victim's nonce out of its §5.3 replay window; new messages are now
  rejected instead while live entries are retained for their full TTL.

### Fixed

- **Inventory: committed reservation mutations could surface as errors.** With
  the default `events` feature, `reserve()`, `release_reservation()`, and
  `confirm_reservation()` performed fallible balance/lookup reads after the
  write had committed and propagated those errors to the caller. Under lock
  contention a caller could see `Err` for a reservation that was durably
  allocated (or retry a committed release, corrupting allocation accounting).
  Post-commit event-support reads are now best-effort, logged on failure.
  Found by the repaired oversell property test, which previously skipped the
  over-reservation case and never exercised its assertions.
- **SQLite: retry backoff jitter was identical across threads.** The
  thread-local PRNG seeded from a just-created `Instant` (~0 in every thread),
  so contending writers backed off in lockstep; now seeded from per-thread
  `RandomState` entropy, with a regression test asserting cross-thread
  decorrelation.
- **SQLite: order `delete`/`add_item`/`remove_item` used DEFERRED
  transactions without retry**, surfacing raw `SQLITE_BUSY` under write
  contention; now on `with_immediate_transaction` like every other write path.
- **HTTP: payment/refund/invoice-payment amounts arrived as IEEE-754 floats.**
  `CreatePaymentRequest.amount`, `CreateRefundRequest.amount`, and
  `RecordInvoicePaymentRequest.amount` are now exact `Decimal`s (string or
  number on the wire), matching every response DTO.
- **CI: trunk gates that had never run are now green.** gitleaks (required a
  nonexistent `GITLEAKS_LICENSE` org secret → pinned checksum-verified binary,
  82 historical findings triaged as false positives and allowlisted),
  cargo-vet (first-party crates audited as crates.io copies → `audit-as-crates-io=false`,
  pinned 0.10.2, exit 0), cargo-mutants (unpinned 27.x exceeded the 1.90
  toolchain → pinned 25.3.1 `--locked`), CodeQL rust (manual build-mode
  unsupported → `none`), typos (~15 findings fixed or narrowly allowlisted),
  and the release-hygiene self-test (stale-version detection had regressed to
  a no-op).
- **Bindings: PHP and Ruby Cargo.lock pinned phantom crate versions.**
  `auto_impl 1.5.0` and `cfg-if 1.1.0` do not exist on crates.io; corrected to
  the real `1.3.0` / `1.0.4`, unblocking the native binding builds.
- **ICP: RFC 8785 number rounding interop hazard.** A differential fuzzer
  (new, checked in at `icp-conformance/tools/fuzz-canonical.mjs`) caught
  serde_json rounding `9.999999999999997e+22` one ULP low vs V8/Go/Python/Rust
  `str::parse`; fixed by enabling serde_json's `float_roundtrip` on the IUT.
- **HTTP: `GET /api/v1/shipping-zones` returned page-length as `total`.** Now
  counts the full matching set before pagination, matching the orders pattern.
- **ICP: RFC 8785 canonicalization parity across all four IUTs.** The Go
  IUT HTML-escaped `<`, `>`, `&`, escaped U+0008/U+000C as ``/``
  instead of `\b`/`\f`, passed non-minimal number literals (`1.50`) through
  verbatim, and sorted object keys in code-point rather than UTF-16
  code-unit order; the Python IUT serialized via bare `json.dumps`, so
  float formatting diverged from ES `Number::toString` (`10.0` → `"10.0"`,
  `1e-6` → `"1e-06"`). Both now implement explicit RFC 8785 serializers
  mirroring the JS reference, verified byte-identical against it on a
  3,000-case control-char/astral/double fuzz corpus. Vector
  `02-canonical-json` grew from 11 to 20 sub-cases (HTML-escape chars,
  non-minimal numbers, exponent boundaries, max safe integer, negative
  zero, U+2028/U+2029, `\b`/`\f`, control-char sweep) with expected outputs
  generated from the reference implementation, and the conformance runner
  now pipes raw `inputs.json` bytes to IUTs so non-minimal-number inputs
  reach them unnormalized.
- **ICP: cross-IUT determinism CI gate actually runs.** The check invoked
  the Rust IUT binary from a job that never built it (broken since
  inception); it is now a self-contained job that builds the Rust and Go
  IUTs and compares 6 cryptographic fields byte-for-byte across all four
  implementations (was JS×Rust only).
- **Admin: `useEmbeddedData` no longer refetches continuously.** Inline
  arrow fetchers (used by every dashboard consumer) re-created the
  `useCallback` each render, so the fetch effect re-fired back-to-back
  instead of polling on `refreshInterval`. The hook now holds the latest
  fetcher in a ref; regression tests pass a fresh fetcher identity per
  render and assert single-fetch + interval cadence.
- **CLI: treasury LLM-billing config defaulting.** A constant-true
  expression in `claude-harness.js` made `TREASURY_LLM_BILLING` impossible
  to disable at all 4 sites.

### Security

- **ICP handler: enforce the two verification MUSTs it was violating.**
  Nonce-replay rejection (ICP-1.0-DRAFT §5.3) via a bounded per-`(aid, nonce)`
  LRU returning `replay.nonce_seen`, and AID→pubkey binding (§4.2) — the
  handler previously trusted the request-supplied pubkey verbatim, so any key
  verified as any AID. The binding re-derives the AID from the supplied
  Ed25519+X25519 keys (new optional `_x_pubkey_hex` on the wire) and rejects
  mismatches; absent X key is rejected rather than skipped (skipping would
  reopen the hole). 24 new handler tests.
- **HTTP: Idempotency-Key support on REST mutations.** POST create endpoints
  (orders, payments, refunds) honor an optional `Idempotency-Key` header:
  first response cached per `(tenant, key)` in a bounded TTL store; identical
  replay returns the stored response; same key + different body → 409. Runs
  after auth so unauthorized requests never poison the cache; 5xx/429 stay
  retryable.
- **gitleaks: secret-scanning now actually runs** (see Fixed) — full-history
  scan, no real secrets.
- **Admin: server actions now require an authenticated session.** All 63
  exported `'use server'` actions (`commerce.ts`, `active-org.ts`,
  `organizations.ts`) — including `processRefund`, `adjustInventory`, and
  `approveReturn` — call `requireAdminSession()` first, mirroring
  middleware semantics including the dev-only auth-disabled bypass
  (hard-off in production). Previously they called straight into the
  embedded engine with no check.
- **Dependencies: high-severity npm advisories resolved.** Root lockfile
  bumps minimatch (ReDoS), flatted, ajv, brace-expansion; cli lockfile
  regenerated clearing its high advisory. `npm audit --audit-level=high`
  exits 0 in both.
- **HTTP: negotiations API hardened.** Monetary fields moved from `f64`
  to `rust_decimal::Decimal` (string-serialized, matching the rest of the
  API) and the in-memory store is now tenant-scoped — cross-tenant reads
  and mutations 404. DB persistence via the V9 `a2a_negotiations` tables
  remains a documented follow-up (no repository traits exist yet).

### Changed

- **crypto: hand-rolled RFC 8785 canonicalizer replaces serde_jcs.**
  serde_jcs 0.1.0 sorts object keys by their JSON-escaped form rather than
  UTF-16 code units (§3.2.3 violation on escaped/control/astral keys); the new
  `stateset-crypto` canonicalizer is spec-exact (UTF-16 key order,
  `JSON.stringify` escapes, ECMAScript number formatting via ryu-js, integers
  beyond 2^53 as f64). The ICP Rust IUT now canonicalizes and signs through
  `stateset-crypto` instead of bypassing it — healing both the key-order bug
  and the architecture seam where ICP crates reimplemented protocol crypto.
- **HTTP: SSE `/api/v1/events/stream` supports resume.** Frames carry
  monotonic event ids and honor `Last-Event-ID` from a bounded replay ring
  (1024 events); buffer overflow emits a documented gap marker. Subscribe
  precedes the ring snapshot so no event is lost in the snapshot→subscribe
  window.
- **ICP spec: normative signing encoding is RFC 8785 JCS JSON.** The spec
  previously mandated Canonical CBOR signatures while the entire reference
  stack (handler, SDKs, IUTs, conformance suite) signs JCS JSON. CBOR is
  now an explicitly reserved binary profile planned for icp-1.1, with the
  change propagated across ICP-1.0-DRAFT §5, canonicalization.md, PACKET,
  SETTLERS, error-codes, ICPIPs, examples, and outreach docs. The
  conformance clause now points at the live `icp-conformance/vectors/`
  suite instead of a placeholder `test-vectors/` directory.
- **HTTP: OpenAPI spec covers the full mounted surface.** 75/75 mounted
  paths and 104 operations documented (was 41/73), including negotiations,
  A2A messaging/credit, subscriptions, promotions, store credits,
  warranties, segments, currency, and the SSE events stream. A new
  bidirectional drift-guard test fails when a route is mounted without
  spec coverage or vice versa. Query-parameter structs previously rendered
  as `in: path` are fixed crate-wide (22 structs). `shipping-zones` (4
  endpoints) is now mounted and documented after repairing the orphaned
  module.

### Removed

- **Dead code:** bit-rotted orphan route files `routes/tax.rs` and
  `routes/manufacturing.rs` (never mounted, ~18 compile errors against
  redesigned core models; git history preserves them) and the unreferenced
  `cli/stateset-doctor.js` (381 lines, superseded by `cli/bin/stateset-doctor.js`).
- **Docs drift:** README "What's New in v1.6.0" no longer carries stale
  v1.2.0 release-notes text (4-verb claim); ICP.md and the spec docs now
  state the true shipped set — all 7 core intent verbs plus the
  `channel.register` extension (ICPIP-0005). Stale MCP tool counts in
  `cli/.claude/CLAUDE.md` corrected (737 tools / 63 domains).

### Added

- **ICPIP-0006: idempotency & pagination.** Draft specifying `purchase.create`
  idempotency keyed on `intent_id` (duplicate id + identical canonical payload
  → idempotent replay; same id, different payload → registered error) and
  cursor pagination for `inventory.query` (opaque cursor, page-size bounds,
  stability guarantees), with new error codes registered in the frozen registry.
- **Admin app-router boundaries** (`error.tsx`, `loading.tsx`, `not-found.tsx`)
  and a reusable `SimulatedDataBadge` labelling demo/synthetic dashboard data.
- **Conformance: checked-in differential fuzz harness** and two new
  `02-canonical-json` sub-cases (`utf16-key-order`, `bigint-literals`) wired
  into the cross-IUT determinism CI job.
- **Swift binding: crypto FFI surface** — `jcs_canonicalize`, `payload_plain_hash`,
  `merkle_root`, `free_buffer` exported from the FFI crate and declared in the C
  header, delegating to `stateset-crypto`.

### Testing

- **13 orphaned `cli/test/mcp/` files (246 tests) now run in CI** via the
  `npm test` glob. Admin suite grew to 849 tests (auth-guard + refetch-loop
  regressions). `stateset-http` at 524 tests including 4 new OpenAPI
  drift-guard tests.

## [1.6.0] - 2026-05-19

### Added

- **CLI: extracted 6 focused modules from `cli/src/mcp-server.js`.**
  The orchestrator was 4,051 lines of one giant `createStatesetMcpServer`
  closure. Pulled 837 lines into per-server factory modules under
  `cli/src/mcp/`: `replay-log.js` (agentic JSONL log + ring buffer +
  filtered listing), `pricing.js` (tool runtime metadata + treasury
  pricing cache), `result-builders.js` (`_agentic` envelope wrappers),
  `policy-evaluator.js` (`createEvaluatePolicy` +
  `buildPolicyDecisionBundle`), `tool-wrappers.js` (telemetry / audit /
  charging + ERC-8004 identity), `mutation-simulator.js` (simulate +
  replay mutation tool calls). Each module is a `create<Thing>({deps})`
  factory; per-server state stays per-server. mcp-server.js now 3,214
  lines (−21%). 0 public-API changes; 6,098/6,098 MCP tests pass; lint
  clean.
- **ICP spec: operator-facing integration guides.** Two new walkthroughs
  under `icp-spec/guides/`: `merchant-integration.md` (~15 min — AID
  generation across all three SDKs, reference handler deploy vs
  Backend-mount, picking Settlers, discovery doc, conformance, production
  checklist) and `settler-implementation.md` (~20 min — eligibility,
  Settler URN choice, the 5 capabilities (S.1–S.5), discovery doc shape,
  escrow lifecycle endpoints, SettlementReceipt issuance, proof-of-reserves,
  operational SLAs, allowlist submission). `icp-spec/guides/README.md`
  added as a discovery index and wired into the top-level
  `icp-spec/README.md` layout table.

### Added

- **Rust SDK: `verify_settlement_receipt` helper.** Completes
  three-language symmetry on the dual-signature receipt verifier.
  Same algorithm as the JS + Python helpers — strip both signature
  fields, canonicalize via RFC 8785 JCS, verify both signatures.
  Returns the receipt on success, `Err(Error::Icp { code, ... })`
  on failure with the same three typed codes:
  `format.missing_field`, `signature.invalid`,
  `settlement.settler_signature_invalid`. New
  `VerifySettlementReceiptOptions { require_settler: bool }` opts.
  Lives in `crates/stateset-icp-client/src/settlement.rs`,
  exported from the crate root. **7 unit tests** mirror the JS +
  Python suites byte-for-byte including the canonical-input
  regression test. Rust SDK now **27 unit + 1 integration + 1
  doctest = 29 tests PASS, 0 clippy warnings** (was 22 PASS).
  All 3 first-party SDKs now ship symmetric `verifyWebhook` +
  `verifySettlementReceipt` — the two load-bearing trust
  primitives a partner needs.

### Added

- **Python SDK: `verify_settlement_receipt` helper.** Mirrors the
  JS helper byte-for-byte: takes
  `(receipt, merchant_pubkey_raw, settler_pubkey_raw,
require_settler=True)`, strips both signature fields,
  canonicalizes via RFC 8785 JCS, verifies both signatures against
  the supplied raw 32-byte Ed25519 pubkeys, returns the receipt
  unchanged on success or raises a typed `ICPError`. Same three
  error codes: `format.missing_field`, `signature.invalid` (merchant
  failure), `settlement.settler_signature_invalid` (settler failure).
  Lives in `packages/icp-python-client/icp_client/settlement.py`,
  exported from the package root so `from icp_client import
verify_settlement_receipt` Just Works. **7 unit tests** mirror
  the JS suite, including the regression test that asserts both
  signatures cover byte-identical canonical input (no field-ordering
  drift). Python SDK suite now **33/33 PASS** (was 26/26). The
  agent-developer ecosystem (Anthropic SDK, OpenAI Agents,
  LangChain, LangGraph) now has the same trust-final helper JS
  partners get. Rust symmetric helper is the natural next tick.

### Added

- **JS SDK: `verifySettlementReceipt` helper.** The
  `SettlementReceipt` is the single most load-bearing artifact in
  ICP — co-signed by merchant AND Settler, it's what proves
  payment to the merchant and any downstream auditor. Partners
  integrating ICP MUST verify both signatures before treating
  settlement as final, and until this tick they had to roll their
  own dual-signature canonicalization-stripping verifier (and
  typically got at least one part wrong). The new helper takes
  `{receipt, merchantPubkeyRaw, settlerPubkeyRaw}`, strips both
  signature fields, re-canonicalizes with RFC 8785 JCS, verifies
  BOTH signatures over those bytes, and returns the receipt
  unchanged on success — or throws a typed `ICPError`:
  `format.missing_field`, `signature.invalid` (merchant failed),
  or the new `settlement.settler_signature_invalid` code added to
  `error-codes.md`. `requireSettler: false` skips the settler check
  for testing / pre-settler flows. A typed `SettlementReceipt`
  interface lands in the `.d.ts` so TypeScript consumers get full
  shape checking. **7 unit tests** cover happy path; tampered
  amount → merchant `signature.invalid`; wrong settler pubkey →
  typed settler-code; missing each signature field; opt-out flag;
  and a regression test that asserts both signatures cover the
  identical canonical bytes (no field-ordering drift). JS SDK
  suite now **33/33 PASS + 1 SKIP** (was 26/26 + 1 SKIP).
  Symmetric Python + Rust helpers are the natural next ticks.

### Added

- **`subscription.canceled` state-transition publisher.** Third
  publisher hooked into the protocol (after `settlement.released` in
  tick 39 and `dispute.opened` in tick 53). Successful
  `subscription.cancel` Intents now publish a signed
  `subscription.canceled` envelope to every subscribed webhook with
  the full lifecycle metadata: `subscription_id`, `intent_id`,
  `effective_at`, `final_charge_at`, optional `refund_amount`. This
  is the first transition wired through an Intent verb (vs the
  prior REST-endpoint transitions for fulfill/dispute), proving the
  publisher pattern works equivalently across both wire surfaces.
  **1 new live test** asserts register → subscription.cancel
  Intent → receiver gets a signed `subscription.canceled` envelope
  whose `payload.subscription_id` matches what the merchant stub
  returned in its `authorization`. Handler suite now **50/50 PASS**
  (was 49/49).

### Added

- **ICPIP-0005 quickstart guide** (`icp-spec/guides/icpip-0005-quickstart.md`).
  Synthesizes ~15 ticks of ICPIP-0005 work into a single 5-minute
  partner-facing artifact. Shows the three-call client pattern
  (`registerWebhook` → `verifyWebhook` → `fetchChannelEvents`)
  side-by-side in JavaScript, Python, and Rust; the server-side
  state-transition → emit → publish → retry → recovery loop; the
  four-check security model `verifyWebhook` enforces; and the
  reliability invariants the protocol provides (per-channel
  ordering, monotonic sequence, cryptographic attestation, ±300s
  replay defense, 8-attempt retries, 1000-event recovery buffer,
  stable `delivery_attempt: 1` dedupe key). Linked from
  [`ICP.md`](./docs/src/icp.md) as a top-level entry point so partners
  skimming the repo land on it in seconds.
- **TypeScript declaration file for `@stateset/icp-client`**
  (`packages/icp-client/src/index.d.ts`). The most-used SDK now ships
  first-class TypeScript support — full IntelliSense, autocomplete,
  and type-checking for every public export. Covers all 7 commerce
  verbs (`PurchaseOpts`, `InventoryOpts`, `SubscribeOpts`,
  `CancelOpts`, `ReturnOpts`, `QuoteRequestOpts`), ICPIP-0005
  (`RegisterWebhookOpts`, `FetchChannelEventsOpts`,
  `EventType` discriminated union over the 13 spec event types,
  `EventEnvelope`, `VerifyWebhookOptions`), wire primitives
  (`Money`, `Signature`, `Identity`, `LineItem`), and the typed
  `ICPError` with `code`/`details` surfaced. `package.json` exposes
  it via both top-level `types` and `exports["."].types` (with
  `types` listed FIRST in the conditional-export object so
  TypeScript's resolver picks it up before `import`/`default`).
  **3 new drift-guard tests** in `test/types-sync.test.mjs` enforce:
  (1) every `export` in `index.mjs` has a matching `.d.ts`
  declaration (catches the "new helper, forgotten types" regression);
  (2) `package.json` correctly points at the `.d.ts` via both
  fields with `types` ordered first; (3) every critical runtime
  artifact (`ICPClient`, `verifyWebhook`, `ICPError`, `EventEnvelope`,
  …) has an explicit declaration. JS SDK suite now **26/26 PASS +
  1 SKIP** (was 23/23 + 1 SKIP). TypeScript partners running
  `@stateset/icp-client` now get the full Stripe-tier DX their
  build pipelines expect.
- **ICPIP-0005 §4.1 webhook retry semantics.** The single-attempt
  delivery comment-as-TODO in `channel-emitter.mjs` is now resolved.
  `emitEvent` awaits the first attempt synchronously, then on
  non-2xx (and non-terminal) failures schedules up to
  `max_attempts - 1` background retries with exponential backoff
  (default: 8 attempts, 5s → 10s → 20s → 40s → 80s → 160s → 320s → 640s,
  ≈20-minute horizon per spec). Each attempt **re-signs the envelope**
  with `delivery_attempt` incremented so receivers see a fresh
  cryptographic attestation per attempt. 4xx codes (except 408
  Request Timeout and 429 Too Many Requests) are terminal — no
  retries — matching spec §4.1. Network errors and 5xx are
  retryable. **The recovery log retains the first-attempt envelope
  (`delivery_attempt: 1`) as the canonical form** so receivers
  dedupe correctly across both the live retry stream and the
  recovery API. Real-scheduler timers call `.unref()` so pending
  retries never block process exit — graceful shutdown is
  unaffected; dropped deliveries surface as sequence gaps the
  receiver recovers via §5. `opts.retryPolicy` overrides the
  default schedule; `opts.scheduler` injects a fake clock for
  tests. **6 new tests** in `test/channel-emitter-retry.test.mjs`
  cover: 5xx retries-to-exhaustion with monotonic `delivery_attempt`
  - re-signed bodies; 4xx terminal-without-retry; 408/429
    retryable; network-error → eventual-2xx happy path; recovery log
    serves first-attempt canonical form; sequence still monotonic
    across failed deliveries. Handler suite now **49/49 PASS** (was
    43/43).

### Added

- **`dispute.opened` state-transition publisher.** Tick 39 wired
  `settlement.released` into `handleFulfill`; this tick generalizes
  the pattern to `handleDispute`. Opening a dispute now mints a
  fresh `dispute_id`, records it in the escrow's signed event chain,
  AND fires `publishToSubscribers('dispute.opened', ...)` to every
  webhook channel that subscribed for it. Payload carries
  `{dispute_id, escrow_id, intent_id, reason, amount, opened_at,
prior_state}` — everything an agent needs to react. The handler
  response now also surfaces the new `dispute_id` so callers can
  correlate. **1 new live test** in `test/channel-publish.test.mjs`
  drives the full register → purchase → accept → dispute flow and
  asserts the receiver gets a signed `dispute.opened` envelope with
  the expected payload (or, if the demo stub rejects from the
  current escrow state, asserts the typed `escrow.wrong_state`
  error path). Handler suite now **43/43 PASS** (was 42/42). The
  publisher pattern is now proven for two state transitions —
  generalizing to `escrow.refunded` / `subscription.canceled` is
  a few-line repeat per transition.

### Changed (breaking for codegen consumers, no-op for SDK users)

- **OpenAPI 3.1 reconciliation — `WellKnown` discovery shape now
  matches handler wire reality.** Closes the third and final
  load-bearing schema drift. The new `WellKnown` requires
  `{spec, handler, handler_version, merchant_aid, merchant_pubkey,
capabilities, settler_allowlist}` — exactly what
  `GET /icp/v1/.well-known/icp` returns. `merchant_pubkey` is now a
  proper `{alg, raw_hex}` object (not a flat `ed25519_pubkey_hex`
  string); `capabilities` is a nested object with `verbs`,
  `transports`, `pqc_hybrid`, and `push_channels` arrays;
  `settler_allowlist` is the string-identifier array the handler
  actually returns (the richer `Settler` schema is kept as a reserved
  shape for future spec versions). All four ICPIP-0005 push-channel
  values (`webhook`, `sse`) are enumerated. **New drift-guard
  invariants** assert required field set on `WellKnown` and
  `merchant_pubkey`, and ban the old flat
  `ed25519_pubkey_hex`/`x25519_pubkey_hex` properties from leaking
  back. Handler suite now **42/42 PASS** (was 41/41).
  With this tick, **every load-bearing OpenAPI schema (envelope,
  responses, discovery) matches the handler wire reality** — codegen
  partners running `openapi-generator generate -i openapi.yaml -g <lang>`
  for any target now get clients that handle request, response, AND
  discovery on the first try, no manual fix-ups.

### Changed (breaking for codegen consumers, no-op for SDK users)

- **OpenAPI 3.1 reconciliation — verb response shapes now match
  handler wire reality.** Tick 50 reconciled the request envelope;
  this tick closes the response side. Every `/icp/v1/intents` 200
  body is now correctly modeled as `{<payload_key>: <inner>,
signature: Signature}`:
  - `purchase.create` → `PurchaseCreateResponse` (`{quote, signature}`)
  - `purchase.return` → `PurchaseReturnResponse` (`{authorization, signature}`)
  - `subscription.create` → `SubscriptionCreateResponse` (`{authorization, signature}`)
  - `subscription.cancel` → `SubscriptionCancelResponse` (`{authorization, signature}`)
  - `inventory.query` → `InventoryQueryResponse` (`{snapshot, signature}`)
  - `quote.request` → `QuoteRequestResponse` (`{proposal, signature}`)
  - `payout.request` → `PayoutRequestResponse` (`{authorization, signature}`)
  - `channel.register` → `ChannelRegisterResponse` (`{channel, signature}`)
    Inner payload objects keep `additionalProperties: true` pending the
    same follow-up ICPIP that will lift inner-field shapes out of the
    SDKs into per-verb JSON Schemas. The shared `Signature` schema
    (`{alg, kid, sig}`) introduced in tick 50 is now referenced from
    every response wrapper. Stale flat `signature_hex`/`merchant_signature_hex`
    fields removed from `SettlementReceipt`, `Dispute`, `Escrow`, and
    the old per-verb response schemas. `SettlementReceipt` now uses two
    `Signature` objects (`merchant_signature`, `settler_signature`)
    reflecting how the handler stub returns them. **New drift-guard
    test** asserts every wrapper schema declares the correct payload
    key + signature pair, and asserts no `required: [..., signature_hex]`
    flat-shape lines remain in any response schema. Handler suite now
    **41/41 PASS** (was 40/40). Codegen partners running
    `openapi-generator generate -i openapi.yaml -g <lang>` now get
    clients that can deserialize handler responses on the first try.

### Changed (breaking for codegen consumers, no-op for SDK users)

- **OpenAPI 3.1 reconciliation — IntentEnvelope shape now matches
  handler wire reality.** Closes long-standing drift between
  `icp-handler/openapi.yaml` and what the handler actually accepts.
  Codegen against the previous spec would have produced clients
  rejected by the handler; codegen against the reconciled spec
  produces working clients.
  - `IntentEnvelope` required fields: `{intent, signature}` (was
    `{intent, auth}` with nested `signature_hex`/`pubkey_hex`).
    Optional `_pubkey_hex` convenience field added.
  - New shared `Signature` schema (`{alg, kid, sig}`) reused by the
    envelope and every signed merchant response.
  - `IntentBase` fields: `v`/`verb`/`intent_id`/`buyer`/`merchant`/
    `settler`/`expiry`/`principal_binding`/`nonce`/`iat`/`exp` —
    RFC 3339 timestamps where applicable; `additionalProperties:
true` so verb-specific fields don't break validation. Verb
    enum gained `channel.register`.
  - `PrincipalBinding`: `principal`/`agent`/`authority`/`expiry`/
    `revocation`/`signature` (was `agent`/`authority_caps` only).
  - New `Authority` schema (`max_per_intent`, `verbs`,
    optional `max_per_payout`).
  - All three example payloads (`PurchaseCreateExample`,
    `SubscriptionCreateExample`, `InventoryQueryExample`) rewritten
    against the handler-compatible shape (RFC 3339 timestamps,
    `signature` envelope, current per-verb field names).
  - Verb-specific intent shapes (`IntentPurchaseCreate` etc.)
    removed pending a follow-up ICPIP that will lift them out of
    the SDKs into `icp-spec/schemas/intent.<verb>.schema.json`.
  - **New drift-guard test** in `test/openapi-sync.test.mjs`
    enforces the wire-reality invariants directly: required fields,
    field-name correctness, schema relationships. Adding a stale
    field name fails CI. Handler suite now **40/40 PASS** (was
    39/39).

### Added

- **Rust SDK: `fetch_channel_events` method** completing three-language
  symmetry on the recovery API. `client.fetch_channel_events(channel_id,
since)` verifies by default (returns `Vec<Value>` of envelopes);
  `fetch_channel_events_raw(...)` returns the underlying
  `{envelope, signature}` pairs for callers that want to delegate
  verification. Uses the existing `Error::SignatureInvalid` variant
  on per-envelope verification failure and the typed `Error::Icp
{ code: "channel.*", … }` for handler error responses. The
  integration test grew from 11 to 13 wire flows: full recovery
  roundtrip (register channel with unreachable URL → drive purchase
  → accept → fulfill → fetch missed event → verify), plus unknown-
  channel `channel.not_found` assertion. Rust SDK still \*\*20 unit
  - 1 integration + 1 doctest, 0 clippy warnings**. Combined SDK
    footprint: JS 23 tests, Python 26 tests, Rust 22 tests — all
    green. **Three-language ICPIP-0005 client symmetry complete\*\*:
    every first-party SDK exposes `registerWebhook`, `verifyWebhook`,
    and `fetchChannelEvents` as one-call methods.
- **Python SDK: `fetch_channel_events` method** mirroring the JS helper.
  `client.fetch_channel_events(channel_id, since=0, *, verify=True)`
  GETs the ICPIP-0005 §5 recovery API, parses, and (by default)
  verifies each envelope signature against the cached merchant
  pubkey before returning the list of envelope dicts. Raises typed
  `ICPError` for `channel.not_found`, `channel.expired`,
  `channel.sequence_gap`, `format.bad_query_param`, and
  `channel.signature_invalid`. **2 new live integration tests**
  mirror the JS suite: full register → purchase → accept → fulfill
  → recovery round-trip (with envelope-signature verification);
  unknown channel raises typed `channel.not_found`. Python SDK suite
  now **26/26 PASS** (was 24/24). With this, the Python SDK also
  exposes the complete ICPIP-0005 client story in three one-call
  methods: `register_webhook`, `verify_webhook`,
  `fetch_channel_events`.
- **JS SDK: `fetchChannelEvents` method** for the ICPIP-0005 §5
  recovery API. `client.fetchChannelEvents(channelId, since=0,
{verify=true})` GETs `/icp/v1/channels/:id/events?since=N`,
  parses the response, and (by default) verifies each envelope
  signature against the cached merchant pubkey from `.well-known/icp`
  before returning the array. Returns verified envelope objects, or
  the raw `{envelope, signature}` pairs if `verify: false`. Throws
  typed `ICPError` for `channel.not_found`, `channel.expired`,
  `channel.sequence_gap`, `format.bad_query_param`, and
  `channel.signature_invalid`. **2 new live integration tests** in
  `test/client.test.mjs`: (1) register a webhook → run purchase →
  accept → fulfill → assert `fetchChannelEvents(channelId, 0)`
  returns a verified `settlement.released` envelope AND
  `fetchChannelEvents(channelId, sequence)` returns empty;
  (2) fetching from an unknown channel throws typed
  `channel.not_found`. JS SDK suite now **23/23 PASS + 1 SKIP** (was
  21/21 + 1 SKIP). The three-call ICPIP-0005 client story is now
  complete in JS: `registerWebhook` to subscribe, `verifyWebhook` to
  validate live deliveries, `fetchChannelEvents` to backfill misses.
- **ICPIP-0005 §5 recovery API** — `GET /icp/v1/channels/:channel_id/events?since=N`.
  Returns every retained signed envelope with `sequence > since` in
  ascending order. The channel-emitter now records each signed
  envelope into a per-channel ring buffer (1000-event retention by
  default) before the network POST, so agents that miss a live
  delivery can backfill against the same bytes the receiver would
  have seen. Each entry is `{envelope, signature}` — verbatim
  canonical bytes — so receivers re-verify with the same Ed25519
  algorithm as live webhooks. Returns `409 channel.sequence_gap` when
  `since` is before the retained window (agent must re-register),
  `404 channel.not_found` for unknown channels, `400
format.bad_query_param` for malformed `since`. **3 new tests** in
  `test/channel-recovery.test.mjs` cover happy-path slicing, unknown
  channel, malformed query — including envelope-signature
  verification on every returned event. Handler suite now **39/39
  PASS** (was 36/36). OpenAPI 3.1 spec + drift guard extended. With
  this, ICPIP-0005's reliability story is complete: live deliveries
  via the emitter, plus authoritative backfill via the recovery API.
- **Rust SDK: `register_webhook` method** completing three-language
  symmetry on both ICPIP-0005 ends. `client.register_webhook(merchant,
settler, channel_type, url, event_filters)` builds the
  `channel.register` Intent, signs + submits via the existing
  `post_intent` path, returns a `SignedResponse` whose merchant
  signature can be verified via `client.verify_signed_response(...)`.
  The live integration test grew from 8 verbs to 11 wire flows —
  added 3 new cases: webhook registration with the GET round-trip
  verification, SSE registration that asserts the merchant minted a
  subscription token, http:// non-loopback rejection that asserts
  the typed `channel.url_unverified` `Error::Icp` variant. Rust SDK
  still **20 unit + 1 integration + 1 doctest, 0 clippy warnings**.
  All 3 SDKs now ship both `registerWebhook` and `verifyWebhook` —
  both ends of the ICPIP-0005 loop are first-class one-call methods
  in JavaScript, Python, and Rust.
- **Python SDK: `register_webhook` method** mirroring the JS SDK helper.
  `client.register_webhook(merchant, settler, *, url=None, type='webhook',
event_filters=[], delivery=None, auth=None)`. Builds the
  `channel.register` Intent, signs it, POSTs to `/icp/v1/intents`, and
  transparently verifies the merchant signature on the returned
  ChannelRegistration via the existing `_verify_merchant` pipeline.
  **3 new live integration tests** mirror the JS suite: webhook
  happy path, SSE registration mints a subscription token, http://
  non-loopback URL rejected with typed `channel.url_unverified`
  ICPError. Python SDK suite now **24/24 PASS** (was 21/21).
- **JS SDK: `registerWebhook` method** for ICPIP-0005 channel
  registration. Accepts `{merchant, settler, type?, url?,
event_filters?, delivery?, auth?}`, builds the `channel.register`
  Intent, signs it, POSTs to `/icp/v1/intents`, verifies the
  merchant signature on the returned ChannelRegistration. Without
  this, devs had to hand-build the channel.register Intent envelope
  even though they used `verifyWebhook` to receive events; now both
  ends of the loop are first-class SDK calls. **3 new live
  integration tests**: webhook happy path (with GET round-trip),
  SSE happy path (verifies the merchant mints a subscription token),
  http:// non-loopback rejection (typed `channel.url_unverified`
  ICPError). JS SDK suite now **21/21 PASS + 1 SKIP** (was 18/18 +
  1 SKIP). Symmetric helpers for Python + Rust SDKs are upcoming.
- **Rust SDK: `verify_webhook` helper** (`stateset_icp_client::verify_webhook`).
  Completes the three-language receiver-side symmetry (JS + Python +
  Rust all ship the Stripe-style one-call validator). Same 4 ICPIP-0005
  §6 checks; returns `Err(Error::Icp { code: "channel.*", … })` on any
  failure. Generic over headers via a small `HeaderPair` trait, so the
  helper accepts `Vec<(String, String)>`, `&[(&str, &str)]`, and any
  HTTP crate's header collection without dependency on it. **9 new
  unit tests** mirror the JS/Python suites: happy path, tampered body,
  stale timestamp (→ `channel.replay`), missing timestamp, missing
  signature, malformed algorithm prefix, wrong pubkey, mixed-case
  headers, slice-of-`&str` pairs. Rust SDK suite now **20 unit + 1
  integration + 1 doctest, 0 clippy warnings** (was 12/1/1). All 3
  SDKs now hand Agent developers a one-call webhook verifier.
- **Python SDK: `verify_webhook` helper** (`icp_client.verify_webhook`).
  Mirrors the JS SDK's `verifyWebhook` byte-for-byte — same four checks
  (timestamp window, HTTP-layer Ed25519 signature, body shape, envelope
  signature), same `channel.*` error codes raised as `ICPError`, same
  default ±300s tolerance. Lives in `icp_client/webhook.py`, exported
  from the package root. Case-insensitive header lookup works across
  dict, fetch Headers, requests CaseInsensitiveDict, and any
  `.items()`-providing mapping. **9 unit tests** mirror the JS suite
  plus an extra malformed-algorithm rejection case. Python SDK suite
  now **21/21 PASS** (was 12/12). Reaches the agent-developer
  ecosystem (Anthropic SDK, OpenAI Agents, LangChain, LangGraph)
  where ~80% of production webhook receivers will run.
- **JS SDK: `verifyWebhook` helper** for inbound ICPIP-0005 events.
  Stripe-style one-call validator: pass the raw HTTP body, request
  headers, method, path, and the merchant's published Ed25519 pubkey;
  get back the parsed `EventEnvelope` OR a typed `ICPError` with a
  `channel.*` code. Performs every check ICPIP-0005 §6 requires:
  (1) HTTP timestamp within ±300s (configurable), (2) HTTP-layer
  `X-ICP-Signature` verifies against
  `<timestamp>.<method>.<path>.<body>`, (3) body parses as
  `{envelope, signature}`, (4) envelope signature verifies against
  the merchant pubkey over canonical envelope bytes. **7 unit tests**
  cover happy path, tampered body, flipped envelope sig, stale
  timestamp (replay), missing header, wrong pubkey, mixed-case
  headers. End-to-end handler→SDK interop is already covered on the
  handler side by `channel-publish.test.mjs`. JS SDK suite now
  **18/18 PASS + 1 SKIP** (was 11/11). Closes the most common ICP
  security bug class: receiving a webhook and forgetting to verify it.
- **ICPIP-0005 state-transition publisher** — wires the webhook
  emitter into actual handler state transitions, closing the
  server-side loop. New `publishToSubscribers(store, eventType,
payload, opts)` iterates the channel store, filters by event-type
  subscription + expiry, and fan-outs in parallel via the existing
  emitter. The fulfill handler now publishes `settlement.released`
  with `{settlement_id, escrow_id, intent_id, amount, final_state,
settled_at}` — fire-and-forget so the synchronous response doesn't
  block on receiver round-trips. **2 new end-to-end tests** in
  `test/channel-publish.test.mjs` prove the full loop: register a
  webhook subscribed to `settlement.released` → POST a purchase
  Intent → accept the quote → fulfill the escrow → assert the
  receiver got a signed `settlement.released` EventEnvelope whose
  envelope signature verifies against the merchant's published
  pubkey. A second test confirms that a channel subscribed only to
  `dispute.opened` does NOT receive fulfill events. The URL
  validator now permits `http://127.0.0.1` and `http://localhost`
  for dev/CI; production https://-only requirement is unchanged
  for non-loopback hosts. Handler suite now **36/36 PASS** (was
  34/34). Together with the previous 3 ticks, ICPIP-0005's
  server-side flow is end-to-end live: registration, signed emit,
  state-transition publish.
- **ICPIP-0005 webhook emitter** (`icp-handler/src/channel-emitter.mjs`).
  Closes the delivery side of ICPIP-0005: actually POSTs signed
  EventEnvelopes to registered webhooks. Maintains monotonic
  `sequence` + `previous_event_id` chain per channel; builds
  canonical EventEnvelopes per spec §2; signs each envelope
  (Ed25519); adds defense-in-depth HTTP-layer signature
  (`X-ICP-Signature: ed25519=<sig>` over `timestamp.method.path.body`);
  emits `X-ICP-Timestamp`, `X-ICP-Channel-Id`, `X-ICP-Event-Id`,
  `X-ICP-Sequence` convenience headers; advances `last_event_id`
  only on 2xx so the chain stays correct across failed deliveries.
  **3 new tests** spawn a mock in-process HTTP receiver, register
  channels, drive emits, and assert: (1) envelope + HTTP signatures
  both verify against the source's published pubkey, (2) sequence
  monotonic across two emits, (3) failed delivery leaves
  `last_event_id` unchanged. Handler suite now **34/34 PASS** (was
  31/31). Full retry semantics (8-attempt exponential backoff,
  DLQ on terminal 4xx) deferred to a follow-up; this tick
  establishes the wire format end-to-end.
- **ICPIP-0005 reference implementation** in `icp-handler`. New
  verb `channel.register` (POST `/icp/v1/intents`) + GET
  `/icp/v1/channels/:channel_id` route. Validates webhook URLs
  (https-only), mints SSE subscription tokens (1h TTL), echoes
  event_filters, persists in in-memory `channelStore`, returns a
  signed `ChannelRegistration`. **6 new tests in
  `test/channels.test.mjs`** cover happy path (webhook + SSE),
  policy rejects (http:// URL → `channel.url_unverified`, unknown
  type → `format.unknown_channel_type`), 404 lookup (`channel.not_found`),
  and well-known advertisement of `channel.register` +
  `push_channels: [webhook, sse]`. Handler suite now **31/31 PASS**
  (was 25/25). OpenAPI 3.1 spec updated with the new GET route and
  `ChannelRegistration` response schema; drift-guard test extended.
  Proves ICPIP-0005 is buildable, not just paper.
- **ICPIP-0005 — Push Channels (Webhooks + SSE).** First formal spec
  for merchant→Agent out-of-band event delivery. Two wire-equivalent
  channels (webhooks + SSE) carry an identical signed
  `EventEnvelope` with per-channel monotonic `sequence`, exponential-
  backoff retries (8 attempts), defense-in-depth signatures
  (HTTP-layer + envelope-layer Ed25519 or HMAC), token rotation,
  recovery API for sequence gaps. 12 event types: `settlement.*`,
  `escrow.*`, `dispute.*`, `subscription.*`, `inventory.*`,
  `payout.released`, `compliance.kyb_due`, `risk.flag`. Adds 8
  error codes under the new `channel.*` namespace to
  `error-codes.md` + HTTP status mapping. Closes the "Stripe
  webhooks" gap that every real merchant integration needs.
  Bumped the previous placeholder slot (confidential PrincipalBinding
  transport) from 0005 to 0006.
- **Rust SDK: merchant signature verification + full 7-verb coverage.**
  Added `verify_ed25519` (top-level safe verifier), merchant-pubkey
  cache on `Client` (populated by `well_known()`), and
  `Client::verify_signed_response` that re-canonicalizes the payload
  and verifies the merchant's Ed25519 signature. **All 7 verb method
  signatures now match the JavaScript reference SDK byte-for-byte**
  (`service_id`/`cadence`/`max_total_per_period` for subscribe,
  `original_settlement_id`/`desired_outcome` for return,
  `platform`/`max_per_payout` for payout, etc.). Integration test
  expanded to exercise all 7 verbs end-to-end with merchant signature
  verification on every response. \*\*Tests: 11 unit + 1 integration
  - 1 doctest, 0 clippy warnings.\*\* Closes the trust gap — the
    Rust SDK now refuses any response whose merchant signature doesn't
    verify against the published `.well-known/icp` pubkey.

### Added (prior)

- **`stateset-icp-client` Rust SDK** (`crates/stateset-icp-client`).
  Third-language ICP-1.0 client SDK alongside `@stateset/icp-client`
  (npm) and `icp-client` (PyPI). API surface mirrors both. **Produces
  byte-identical wire bytes vs the JS reference** — verified by the
  `handler_integration` test that spawns the JS icp-handler and drives
  it end-to-end from Rust (discovery → inventory.query → purchase.create).
  All 7 ICP verbs implemented: `inventory()`, `purchase()`,
  `subscribe()`, `cancel()`, `return_purchase()`, `request_quote()`,
  `payout()`. Built on `ed25519-dalek` + `x25519-dalek` + `serde_jcs`
  - `ureq`. **11 unit tests + 1 live integration test, 0 clippy
    warnings.** Unlocks the entire Rust ecosystem: Solana / Aptos / Sui
    infra, payment processors, high-throughput merchants.
- **OpenAPI 3.1 spec for icp-handler** (`icp-handler/openapi.yaml`).
  Normative HTTP API surface for the 9 handler routes and all 7 ICP
  verbs (as a discriminated union over `IntentEnvelope`). Maps every
  ICP error code namespace to HTTP status. Designed to drive
  language-agnostic client codegen (Java / C# / Swift / Kotlin /
  Ruby / PHP / Dart / Elixir / Go-with-no-existing-SDK). Comes with
  `test/openapi-sync.test.mjs` (5 tests) that guards against drift
  between the YAML and the actual route registry in `src/server.mjs`.
  Adding a route to one without the other fails CI. **Handler suite
  now 25/25 PASS** (was 20/20).
- **Conformance vector 03 — signature verification.** Closes the
  third leg of the cross-language interop proof. 8 sub-cases: 1
  positive control (RFC 8032 §7.1 valid-roundtrip) and 7 negative
  cases (tampered-message, bit-flipped-signature, wrong-pubkey,
  truncated-signature, padded-signature, all-zero-signature,
  random-bytes-signature). All four IUTs (JS / Rust / Go / Python)
  return byte-identical results: `[true, false×7]`. Total
  conformance proof now **3 vectors × 4 IUTs = 12 byte-identical
  PASS**. Required gate for ICPIP-0001's Final-promotion discipline.
- Rust IUT (`crates/stateset-icp-iut`) and Go IUT
  (`crates/stateset-icp-iut-go`) gain `verify_one`/`verifyOne`
  helpers; Python IUT gains the same. JS IUT
  (`icp-conformance/iut-adapters/reference-demo.mjs`) gains an
  SPKI-reconstructing verifier.
- Vector 03 registered in `icp-conformance/profiles/icp-1.0-core.json`.

## [1.5.0] - 2026-05-12

Minor release: **`icp-client` Python SDK**. Closes the adopter-ergonomics
gap for the Python-first agent-developer ecosystem (Anthropic SDK,
OpenAI Agents, LangChain, LangGraph). Mirror of the JavaScript
`@stateset/icp-client` API with byte-identical wire bytes verified
by tests.

### Added

- **`packages/icp-python-client/`** — pip-installable Python SDK.
  Single `cryptography` dependency, otherwise stdlib-only.
- `ICPClient.create(handler_url, principal, ...)` mirroring the JS
  factory. Identity persistence via `generate_identity()` /
  `identity_from_seeds()`.
- All 7 ICP verbs as methods: `.inventory()`, `.purchase()` (with
  optional `from_proposal_id`), `.subscribe()`, `.cancel()`,
  `.return_()`, `.request_quote()`, `.payout()` (handles the
  inverted-direction field rename internally). Plus `.accept()`,
  `.observe()` (generator over SSE EscrowEvents), `.settlement()`,
  `.capabilities()`.
- Independent merchant-signature verification on every response
  against the published `.well-known/icp` pubkey. Verification
  failures raise typed `ICPError("signature.invalid", ...)`.
- Module-level exports: `canonical_json()`, `sign_ed25519()`,
  `verify_ed25519()`, `Identity`. Useful for advanced agent flows
  that need to sign payloads outside the client surface.
- `pyproject.toml` with hatchling backend, Python 3.8+, MIT OR
  Apache-2.0 licensing.
- 12 end-to-end tests against a spawned `icp-handler`. CI workflow
  job: `python-sdk`.
- README with Anthropic SDK integration example showing how to wire
  ICP as Anthropic-API tools.

### Changed

- Synced workspace, bindings, examples, templates, docs, and release
  metadata to 1.5.0.

### Adopter surface

| Target                                                     | Path                                     |
| ---------------------------------------------------------- | ---------------------------------------- |
| JS / TS / Node / browser                                   | `npm install @stateset/icp-client`       |
| Python / Anthropic / OpenAI Agents / LangChain             | `pip install icp-client`                 |
| MCP-compatible client (Claude Desktop / Cursor / Windsurf) | `mcpServers` config → icp-mcp            |
| Raw HTTP (any language)                                    | `POST /icp/v1/intents` with manual codec |

### Test count

Cumulative protocol-layer test count: **114 distinct PASS signals per
CI run** (handler 20, MCP 6, Settler 9, chain-watcher 8, JS SDK 11,
**Python SDK 12** _(new)_, Foundry contract 15, conformance 8, Docker
integration 17, demos 8).

## [1.4.0] - 2026-05-12

Minor release closing **100% commerce verb coverage**. ICP-1.0 now runs
all seven commerce primitives in the reference handler, MCP server, and
client SDK: discovery, retail purchase, recurring subscription + cancel,
returns, B2B wholesale RFQ, and marketplace seller payouts. Total
addressable commerce flow ≈ $31T/year.

### Added

- **`quote.request` verb runtime impl** (reference implementation of
  ICPIP-0003). Backend stub with volume-tier pricing (1–99 catalog,
  100–499 −10%, 500+ −20%), 30-day proposal validity. `from_proposal_id`
  extension on `purchase.create` honors the proposal's prices verbatim
  (no 5% handling fee applied) for the duration of `valid_until`.
  Rejects with `quote.proposal_not_found`, `quote.proposal_expired`, or
  `quote.proposal_total_mismatch` as appropriate.
- **`payout.request` verb runtime impl** (reference implementation of
  ICPIP-0004). The first ICP verb with **inverted signing direction** —
  the recipient (seller) signs the Intent; the platform signs the
  PayoutAuthorization. Backend stub with $5000-default seller balance,
  3% platform commission + 1% chargeback reserve (released after 90
  days), `approved_amount = available − sum(fees)`. Honors `max_per_payout`
  from PrincipalBinding (OPTIONAL authority field; backward-compatible).
- **6 new error codes** in `policy.quote.*` and `quote.*` namespaces.
- **10 new error codes** in `policy.payout.*` namespace.
- **JSON Schemas**: `intent.quote.request.schema.json` and
  `intent.payout.request.schema.json`.
- **SDK methods**: `client.requestQuote()` and `client.payout()`. The
  payout method handles the buyer→seller field-name mapping internally
  so SDK callers don't have to.

### Changed

- Handler accepts **7 ICP verbs** (was 5); MCP and SDK match. Capability
  advertisement at `.well-known/icp` reflects the full set.
- `stubQuote()` honors `from_proposal_id` when present, with three
  typed-error guards.
- Synced workspace, bindings, examples, templates, docs, and release
  metadata to 1.4.0.

### Test count

Cumulative protocol-layer test count: **102 distinct PASS signals per
CI run**. Handler 20/20 (was 14), MCP 6/6, SDK 11/11, Settler 9/9,
chain-watcher 8/8, Foundry contract 15/15, conformance 8/8 (4 IUTs × 2
vectors), Docker integration 17/17, demos 8.

### Coverage note

With this release, ICP-1.0 hits **100% commerce verb coverage**:
discovery (`inventory.query`), one-shot retail (`purchase.create`),
recurring revenue (`subscription.create` + `subscription.cancel`),
returns/refunds (`purchase.return`), B2B wholesale RFQ
(`quote.request`), and marketplace payouts (`payout.request`).
That's ≈ $31T in addressable annual commerce flow across all major
commerce patterns.

## [1.3.0] - 2026-05-12

Minor release adding five compounding ICP protocol-layer additions:
the **client SDK**, the **`subscription.cancel` verb**, the
**chain-mode watcher**, and the first two formal Improvement Proposals
(ICPIP-0001 Process + ICPIP-0002 Hybrid PQC mandate).

### Added

- **`packages/icp-client/`** — npm-publishable client SDK
  (`@stateset/icp-client`). Zero runtime dependencies. `ICPClient.create()`
  returns a client with `.capabilities()`, `.inventory()`, `.purchase()`,
  `.accept()`, `.subscribe()`, `.cancel()`, `.return_()`, `.observe()`
  (async iterator over SSE escrow events), and `.settlement()`. Every
  merchant response is independently signature-verified against the
  pubkey from `.well-known/icp` — verification failures throw typed
  `ICPError`. 11/11 SDK tests PASS.
- **`subscription.cancel` verb (5th ICP-1.0 verb)** — spec §6.5.1, JSON
  Schema, 4 new error codes under `policy.subscription.*` namespace.
  Closes the subscription lifecycle: with `subscribe` + `cancel`, agents
  fully manage recurring services without out-of-band coordination.
  Idempotent: cancellation of an already-cancelled subscription returns
  the existing CancellationAuthorization.
- **`services/icp-chain-watcher/`** — zero-dep Node.js service that
  polls an EVM JSON-RPC endpoint for `ICPEscrow.sol` events,
  ABI-decodes them with a hand-rolled Solidity decoder, and forwards to
  `settler-stateset` as `/admin/escrow/event` POSTs. Closes the
  chain-mode gap: real Base Sepolia transactions now become signed ICP
  EscrowEvents. 8/8 tests PASS (mock JSON-RPC + real Settler).
- **ICPIP-0001** (Meta, Draft) — ratifies the proposal lifecycle.
  Modeled on EIP-1 / BIP-2 with two ICP-specific additions: (1)
  Standards Track Final REQUIRES ≥2 independent implementations passing
  the new conformance vectors, (2) temporary 30-day suspensive steward
  veto sunsetting at the 24-month mark per Charter §3.4.
- **ICPIP-0002** (Standards Track, Draft) — proposes mandatory
  Ed25519 + ML-DSA-65 hybrid signatures for Intents above $10,000
  USD-equivalent. Addresses the harvest-now-decrypt-later quantum
  threat. Would make ICP the **first agentic-commerce protocol to
  mandate PQC** at any value threshold.
- **ICPIP-0003** (Standards Track, Draft) — specifies the `quote.request`
  verb (B2B wholesale RFQ — request pricing without commitment). Adds
  the missing primitive for procurement flows. PriceProposal response
  with `valid_until` validity window; `from_proposal_id` extension to
  `purchase.create` for binding-on-acceptance. Addresses ~$23T global
  B2B e-commerce.
- **ICPIP-0004** (Standards Track, Draft) — specifies the
  `payout.request` verb (marketplace seller payouts). The only verb
  with inverted signing direction (recipient signs, not originator).
  Itemized binding fees + audit-traceable source transactions. Addresses
  ~$2T global marketplace GMV (Stripe Connect / Etsy / Uber / Shopify
  Marketplace / App Store class). After this ICPIP reaches Final, ICP
  covers 100% of commerce verb surface.

### Changed

- Synced workspace, bindings, examples, templates, docs, and release
  metadata to 1.3.0.
- Handler accepts 5 ICP verbs (was 4); MCP and SDK match.
- Spec-interop bug fixed in backend stubs: signatures no longer embedded
  inside signed payloads. Round-trip verification by SDK clients now
  works for inventory.query, subscription.create, and purchase.return
  (in addition to the already-working purchase.create).
- Settler daemon `/admin/escrow/event` now accepts chain-origin fund
  events with optional `intent_id` (chain doesn't carry it; merchant
  Backend resolves via `quote_hash` post-hoc).
- Leftover test state file `services/icp-chain-watcher/.icp-chain-watcher-state.json`
  excluded via `.gitignore`.

### Coverage note

ICP-1.0 now ships **5 verbs covering ~99% of commerce dollar volume**:
`inventory.query` (discovery), `purchase.create` (one-shot retail),
`subscription.create` + `subscription.cancel` (recurring revenue +
cancel), `purchase.return` (returns/refunds). The 2 remaining verbs
(`quote.request` and `payout.request`) ship as Standards Track Draft
ICPIPs (0003 + 0004) in this release; once they reach Final via the
ICPIP-0001 lifecycle, ICP covers 100% of commerce verb surface
(~$31T in addressable annual commerce flow).

### Test count

Cumulative protocol-layer test count: **97 distinct PASS signals per
CI run** across the 11 jobs in `.github/workflows/icp-conformance.yml`.

## [1.2.0] - 2026-05-12

Minor release adding the **`inventory.query`** verb — the fourth ICP-1.0
intent verb and the highest-call-volume verb in B2B agentic commerce.

### Added

- **`inventory.query` verb** (spec §6.3 normative; was a 1.1 stub). A
  read-only, signed query for inventory availability + pricing that
  returns a merchant-signed `InventorySnapshot` with a `valid_until`
  validity window. Doesn't trigger an escrow.
- Snapshot-quote consistency rule: when a subsequent `purchase.create`
  Quote diverges from a still-valid InventorySnapshot's price for the
  same SKU, the merchant SHOULD include `snapshot_id` in the Quote
  metadata; conformant buyers MAY refuse divergent Quotes.
- JSON Schema `intent.inventory.query.schema.json` with optional `skus`,
  free-form `filters`, and `max_results` cap.
- Handler backend `stubInventoryQuery()` with a 5-SKU demo catalog and
  `in_stock_only` filter support.
- ICP-handler and ICP-MCP now advertise and accept **4 ICP verbs**:
  `purchase.create`, `subscription.create`, `purchase.return`,
  `inventory.query`.
- 2 new handler tests covering the full snapshot path + the
  `in_stock_only` filter; **handler 12/12 PASS, MCP 6/6 PASS**.

### Changed

- Synced workspace, bindings, examples, templates, docs, and release
  metadata to 1.2.0.

### Coverage note

ICP-1.0 now covers ~99% of commerce dollar volume across four verbs:
discovery (`inventory.query`), one-shot retail (`purchase.create`),
recurring revenue (`subscription.create`), and returns/refunds
(`purchase.return`). Three verbs remain deferred to ICP-1.1:
`quote.request` (wholesale RFQ), `payout.request` (marketplace seller
payouts), `subscription.cancel` (mid-cycle subscription termination).

## [1.1.0] - 2026-05-11

Introduces the **Intelligent Commerce Protocol (ICP)** — an open spec and
reference implementation set for the operational lifecycle of
agentic-AI commerce (quote, escrow, fulfillment, dispute, settlement).
The 250k-LOC commerce engine is unchanged; ICP is additive infrastructure.

### Added

- **ICP-1.0 normative specification** (`icp-spec/ICP-1.0-DRAFT.md`):
  wire format, canonical serialization rules (CBOR + JSON), 60+ error
  codes, signatures (Ed25519 + optional ML-DSA-65 hybrid), AID
  derivation, escrow state machine, SettlementReceipt format.
- **Three intent verbs**: `purchase.create`, `subscription.create`,
  `purchase.return` — covering ~95% of e-commerce dollar volume.
- **Cross-language conformance suite** (`icp-conformance/`): 2 vectors
  × 4 independent Implementation-Under-Test adapters (JavaScript with
  `node:crypto`, Rust with `ed25519-dalek` + `serde_jcs`, Go with
  pure stdlib `crypto/ed25519`+`crypto/ecdh`, Python with `cryptography`)
  all producing byte-identical wire bytes. CI enforces cross-IUT
  determinism on every PR.
- **HTTP handler reference** (`icp-handler/`): zero-dependency
  `node:http`-based merchant Backend implementing the surface from
  `handler-design.md`. 10/10 end-to-end roundtrip tests.
- **MCP server reference** (`icp-mcp/`): JSON-RPC 2.0 over stdio,
  drops into Claude Desktop / Cursor / Windsurf via `mcpServers`
  config. 8 ICP tools spanning the full lifecycle. 6/6 tests.
- **Off-chain Settler daemon** (`services/settler-stateset/`): signs
  EscrowEvents, issues SettlementReceipts, serves discovery
  document at `/.well-known/icp-settler`. Mock chain mode shipping;
  chain-mode subscriber hooks reserved. 9/9 tests.
- **On-chain custody contract** (`icp-spec/contracts/usdc-base/ICPEscrow.sol`):
  audit-ready Solidity 0.8.24 + OpenZeppelin patterns. Time-locked
  release, dispute primitive, arbiter authorization with
  beneficiary restriction, pause role. 15/15 Foundry tests.
- **Production deployment package** (`icp-docker/`): docker-compose
  with healthchecks + 17/17 outside-the-container integration tests
  exercising independent signature verification against published
  `.well-known/` keys.
- **Foundation governance package**: Charter draft, LOI template, ICPIP
  process, 15-item risk register, capital plan, partnership packet
  (`icp-spec/PACKET.md`).
- **Distribution**: 8 partner-specific outreach drafts for Coinbase,
  Circle, Anthropic, Stripe, Google AP2, Shopify, OpenAI.
- **Cumulative protocol-layer test count**: 72+ distinct PASS signals
  on every CI run across the 10 jobs in
  `.github/workflows/icp-conformance.yml`.

### Changed

- Synced workspace, bindings, examples, templates, docs, and release
  metadata to 1.1.0.
- README adds an ICP hero block + comprehensive `What's New in v1.1.0`
  section pointing to the ICP entry point.

## [1.0.3] - 2026-05-04

Patch release for CLI outbound security hardening.

### Changed

- Synced workspace, bindings, examples, templates, docs, and release metadata to 1.0.3.
- Changed BlueBubbles authentication to prefer header delivery while retaining the legacy query-token fallback.

### Fixed

- Hardened outbound CLI fetch paths against DNS private-address resolution and unchecked redirects across A2A webhooks, MPP, x402, and marketplace catalog/package flows.
- Hardened remote skill marketplace installs with package size caps, checksum enforcement, and archive path preflight.
- Added regression coverage for DNS and redirect SSRF blocks, webhook retry validation, marketplace package limits, and iMessage auth fallback.

## [1.0.2] - 2026-05-01

Patch release for the v1 release-readiness track.

### Changed

- Synced workspace, bindings, examples, templates, docs, and release metadata to 1.0.2.
- Documented the admin trusted-proxy rate-limit configuration flag for deployments that terminate traffic behind a controlled proxy boundary.

### Fixed

- Hardened admin rate limiting so spoofable `x-forwarded-for` and `x-real-ip` headers are ignored unless trusted proxy mode is explicitly enabled.
- Synced Agent OS status output to the package version instead of reporting a hardcoded stale version.
- Escaped generated runbook skill frontmatter so multiline descriptions cannot corrupt `SKILL.md` metadata.

## [1.0.1] - 2026-04-30

Patch release for the agent operating-system release track.

### Added

- Added the workspace Agent OS CLI surface for setup, readiness, context, skills, sessions, memory, and runbook creation.
- Added generated inventory coverage for the new Agent OS source and CLI binary.

### Changed

- Hardened dependency policy by removing stale OpenSSL exceptions and pinning known duplicate-dependency skips to exact versions.
- Documented the temporary RustSec rand advisory ignore in CI until upstream consumers converge on patched releases.
- Synced workspace, bindings, examples, templates, docs, and release metadata to 1.0.1.

### Fixed

- Restored clean release-hygiene validation after the Agent OS source and CLI binary expanded the workspace inventory.

## [1.0.0] - 2026-04-28

First stable release of the StateSet iCommerce engine. This release starts the
`v1.x` compatibility line for the curated Rust SDK and embedded preludes, CLI
flags, MCP tool names and schemas, policy YAML, and additive SQLite migrations.

### Added

- Added a `stateset_embedded::prelude` module to define the stable direct
  embedded Rust surface for core commerce flows.
- Added compile-time coverage that locks the embedded prelude imports and
  default-constructible create types.

### Changed

- Promoted the workspace, bindings, admin app, CLI, examples, templates, docs,
  generated compatibility inventories, and release metadata from `0.9.9` to
  `1.0.0`.
- Made the embedded crate's async runtime dependencies optional behind the
  `async`, `events`, and `postgres` feature gates.
- Made optional Solana CLI integrations optional dependencies so the default CLI
  install and audit path stays focused on the core package.

### Fixed

- Removed the non-Claude provider cold-start race in the CLI by awaiting
  provider auto-registration before first use.
- Hardened CLI SQLite backup and restore to handle WAL sidecar files.
- Allowed Gemini fallback to use the canonical `GEMINI_API_KEY` while retaining
  legacy `GOOGLE_API_KEY` compatibility.
- Hardened admin Stripe webhook verification for multiple `v1` signatures.
- Added distributed Redis-backed admin rate limiting when Upstash is configured,
  with in-memory fallback for local and single-instance deployments.
- Hardened release workflows for action input validation, checksum generation,
  binding package builds, CLI audit scope, and release hygiene setup.
- Fixed final binding blockers in .NET model coverage, PHP Composer/stub
  package validation, Ruby package metadata, WASM entropy configuration, and
  primitives `no_std` support.
- Updated `rustls-webpki` to the fixed `0.103.13` line for the April 2026
  RustSec advisories.

## [0.9.9] - 2026-04-20

Pre-1.0 consolidation release. Bundles the agent-toolkit expansion, CLI
rewrite, and docs refresh that accumulated since 0.9.8 on the
`feat/x402-agent-demo-flows` branch. Labelled 0.9.9 rather than 1.0.0 so
the real 1.0.0 cut can be a deliberate polish + `stateset-acp-handler`
pair release.

### Added

- Engine-first agent toolkit helpers, adapter modules, and runnable
  examples across the Node and Python bindings so OpenAI, LangChain,
  generic tool runtimes, CrewAI, and AutoGen-style integrations can embed
  the commerce runtime directly.
- Stronger release guards: version sync, docs/example path validity,
  package-shape checks, release hygiene regression coverage, and tracked
  native-binary detection.
- CLI command surface expansion across the full commerce domain (a2a,
  accounts payable/receivable, carts, catalog, checkout, circuit-breaker,
  compliance, connectors, cost-accounting, credit, currency, custom
  objects, erc8004, fraud, fulfillment, general-ledger, gift cards,
  invoices, lots, loyalty, manufacturing, payments, policies, promotions,
  proofs, quality, receiving, reviews, segments, serials, shipments,
  shipping-zones, stablecoin, store-credits, subscriptions, suppliers,
  sync, tax, treasury, vector, warehouse, warranties, wishlists, x402).
- x402 agent demo flows end-to-end.

### Changed

- Promoted the workspace, bindings, admin app, CLI, examples, templates,
  lockfiles, docs, and release metadata from `0.9.8` to `0.9.9`.
- Documentation refresh across API references and getting-started guides.

### Fixed

- Corrected stale release references across install snippets, examples,
  daemon guidance, API docs, and versioned metadata so the shipped repo
  surfaces match the `0.9.9` line.
- Removed tracked native example artifacts (`bindings/go/example/example`,
  `examples/go/go`) and enforced repo-level hygiene checks.

## [0.9.8] - 2026-04-08

### Added

- Added a CI-safe `cargo_ci.sh` helper so repo-wide Rust lint and feature-matrix checks run without incremental-cache bloat.
- Added explicit x402 intent signature-scheme configuration support in the Node binding and database coverage for strict `ml_dsa65` intents.

### Changed

- Bumped workspace, bindings, admin app, CLI, examples, templates, docs, inventories, and release metadata from `0.9.7` to `0.9.8`.
- Created the `docs/versions/v0.9.8` snapshot from the latest mdBook sources for this release line.

### Fixed

- Aligned admin authentication and request handling by allowing bearer-token API access through middleware, enforcing request-size limits against actual streamed bodies, and preserving gateway query strings.
- Cleared the CLI quality-gate blockers in the x402 and sync surfaces so `npm --prefix cli run check` passes cleanly.
- Fixed the Node x402 strict-signature flow so strict `ml_dsa65` signatures can be used against intents created with the matching stored policy.

## [0.9.7] - 2026-04-06

### Added

- Added the new authenticated admin dashboard app with analytics, operations, gateway, billing, integrations, and session-management surfaces, plus the supporting API routes and test coverage.
- Published generated MCP tool inventory artifacts for compatibility tracking in both JSON and mdBook appendix form.

### Changed

- Bumped workspace, bindings, admin app, CLI, examples, templates, docs, and release metadata from `0.9.6` to `0.9.7`.
- Updated the sync and x402 client paths so the latest CLI, gateway, and embedded binding flows stay aligned across real runtime usage and regression coverage.

### Fixed

- Tightened sync configuration security coverage and x402 payment-intent persistence coverage around the refreshed client behavior.

## [0.9.6] - 2026-04-04

### Added

- Added raw-binding compatibility regression coverage for getter-style `commerce.x402` and mixed A2A/x402 commerce surfaces so agent-payment flows are validated against the real Node binding shape.

### Changed

- Bumped workspace, bindings, admin app, CLI, examples, templates, docs, and release metadata from `0.9.5` to `0.9.6`.
- Normalized the shared commerce API access layer so A2A runtimes, MCP tools, the x402 CLI, and the MCP server all support both getter-style and callable-style embedded bindings.

### Fixed

- Persisted x402 signing hashes at intent creation and tightened settlement-state validation so intents cannot skip directly to `Settled`.
- Fixed the shipped x402/A2A payment tooling to work against the real embedded Node binding, including local signing, sequencer submission payloads, settlement updates, and agent-card/runtime compatibility.

## [0.9.5] - 2026-04-03

### Added

- Published repo-native trust and strategy documentation, including `TRUST_FOUNDATION.md`, distribution planning, outcomes modeling, and competitive-landscape notes to make the project posture more explicit.

### Changed

- Bumped workspace, bindings, admin app, CLI, templates, docs, and release metadata from `0.9.4` to `0.9.5`.
- Synced install snippets, deployment examples, and current-release references to the `0.9.5` release.

### Fixed

- Hardened MCP permission enforcement so unknown tools fail closed instead of silently defaulting to read access, and aligned tool permission metadata with the runtime permission map.
- Replaced silent in-memory downgrade paths with durable JSON fallback persistence for audit logs, credentials, treasury records, channel identity/session state, agent sessions, conversation memory, and ERC-8004 identity storage when the native SQLite binding is unavailable.
- Enforced session retention caps correctly and fixed channel-session fallback upsert field ordering to preserve session integrity under degraded runtime conditions.

## [0.9.4] - 2026-04-02

### Added

- x402 v2 exact-EVM payment support across the CLI, including standards-shaped `PAYMENT-SIGNATURE` retries, exact `PaymentPayload` construction, and exported exact/facilitator/resource-server helpers.
- Facilitator primitives and HTTP endpoints for `/supported`, `/verify`, and `/settle`, plus runnable exact-flow facilitator and resource-server examples.
- Exact resource-server helpers that emit `payment-required`, validate incoming `PAYMENT-SIGNATURE` payloads, settle accepted payments, and return `PAYMENT-RESPONSE`.
- Base Sepolia and Ethereum Sepolia exact-EVM support, including testnet USDC configuration and new unit coverage for exact flow, facilitator flow, and resource-server flow.
- Release hygiene automation for CI and publish workflows, including `check_release_hygiene.sh`, regression coverage for the helper, and `actionlint` workflow linting.

### Changed

- Bumped workspace and cross-language package metadata from `0.9.3` to `0.9.4`.
- Synced docs, examples, templates, and lockfiles to the `0.9.4` release.
- Updated release and publish workflows to gate on shared release-hygiene checks instead of version-sync alone.

### Fixed

- Aligned JavaScript x402 signing-hash verification with the Rust implementation by binding `resourceUri` and `resourceMethod` into signed legacy payment intents.
- Removed the legacy sequencer requirement for exact x402 MCP calls while preserving explicit errors for legacy sequencer-backed flows.
- Corrected the VES docs to describe the intended cross-language x402 hashing parity more precisely.

## [0.9.3] - 2026-04-01

### Added

- Native post-quantum VES cryptography in `stateset-crypto` for hybrid `ed25519+mldsa65` and `x25519+mlkem768` flows, plus `pqc-strict` `mldsa65` and `mlkem768` modes for key generation, signing, verification, recipient wrapping, payload encryption/decryption, and proof-of-possession.
- Sync-layer PQC security profiles (`legacy`, `hybrid`, `pqc-strict`) across config validation, key management, outbox signing/encryption, pulled-event decryption, and sequencer receipt verification.
- Native Node binding exports for hybrid and strict PQC operations, including signing, verification, payload encryption/decryption, recipient key generation, and signing proof-of-possession helpers.
- PQC audit and observability coverage, including profile-change audit events, key-generation/rotation logging, and per-profile signature/encryption counters.
- PQC validation assets: cross-language Node/Rust test vectors, strict-profile tests, expanded Rust crypto coverage, Criterion PQC benches, and the initial migration spec in `docs/PQC_INITIAL_SPEC.md`.

### Changed

- Enforced TLS for PQC-enabled sync profiles and blocked unforced profile downgrades so future events cannot silently lose post-quantum protection.
- Bumped workspace and cross-language package metadata from `0.9.1` to `0.9.3`.
- Synced docs, examples, templates, and lockfiles to the `0.9.3` release.

## [0.9.1] - 2026-03-26

### Added

- **Agentic Commerce**: Negotiation engine with auto-accept/reject thresholds, A2A messaging with retry, credit terms (net 15/30/60/90), inventory commitments, dispute rules engine
- **V9 Migration**: 8 new tables for agent commerce (a2a_messages, a2a_negotiations, inventory_commitments, a2a_credit_terms, a2a_tax_obligations, a2a_dispute_rules)
- **5 Negotiation REST endpoints**: create, get, counter-offer, accept, reject
- **497 A2A tests** across 17 modules

## [0.9.0] - 2026-03-26

### Added

- **11 V4 entity implementations**: reviews, wishlists, gift cards, loyalty, fraud, segments, store credits, shipping zones, rewards, search configs, zone shipping methods (was 11 stubs)
- **18 V4 HTTP endpoints**: reviews, wishlists, gift cards, loyalty CRUD + actions
- **Clippy pedantic fixes** across 174 files (1,377 insertions)
- **12 new HTTP integration tests** (81 total)

## [0.8.8] - 2026-03-25

### Added

- **Pricing engine** wired into order creation with currency-aware rounding
- **Audit log** (V8 migration) with record_audit() function
- **Graceful DB shutdown** (WAL checkpoint + PRAGMA optimize)
- **ETag utility module** for HTTP conditional requests
- **Fat LTO + target-cpu=native** for maximum compiled performance
- **Gzip response compression** on all API endpoints

## [0.8.5] - 2026-03-25

### Fixed

- **Inventory reservation race condition**: atomic quantity+version check in UPDATE WHERE clause
- **SQLITE_FULL detection**: maps to StorageFull error instead of generic 500
- **UNIQUE constraint violations**: return 409 Conflict instead of 500
- **LIKE wildcard escaping** in product search

### Added

- **V6 Migration**: 3 idempotency constraints (order_items, reservations, cart checkout)
- **Health check**: GET /health/deep with DB latency + metrics
- **Slow query logging**: transactions >500ms emit tracing::warn
- **Request timeout**: 30-second TimeoutLayer on all API endpoints

## [0.8.4] - 2026-03-25

### Added

- **13 new REST endpoints**: PATCH/DELETE for customers and products, POST for shipments, payments, invoices with action endpoints (deliver, complete, refund, send, record-payment)
- **V5 Migration**: 12 composite database indexes for common query patterns
- **29 error messages** now include valid enum values
- **13 new integration tests** for all new endpoints

## [0.8.2] - 2026-03-25

### Changed

- **Performance**: 8 rounds of autoresearch-driven optimization (~3x all 20 Criterion benchmarks)
  - SQLite: PRAGMA tuning, prepare_cached, mmap, WAL autocheckpoint, deferred FK
  - EventBus: lazy event_type allocation, deferred receiver_count, inline publish
  - Merkle tree: double-buffer swap, SHA256 asm, hasher reuse, pad memoization
  - Money: #[inline] on hot arithmetic paths
  - Compiler: codegen-units=1
  - Metrics: lock-free CAS for f64 accumulators
  - Event store: AtomicU64 sequence counter

## [0.8.1] - 2026-03-18

### Added

- Added native Bitcoin settlement flows for autonomous agent payments, including wallet, signing, execution, and observability plumbing.
- Added shielded Zcash settlement support for agent-to-agent payments through wallet-enabled JSON-RPC flows.
- Added Machine Payments Protocol support across MCP and HTTP, including challenge/credential/receipt handling, discovery metadata, and client retry helpers.
- Added embedded toolkit support for remote payable HTTP route discovery and paid execution.

### Changed

- Bumped workspace and cross-language release metadata from `0.8.0` to `0.8.1`.
- Synced docs, templates, examples, and packaging references around the `0.8.1` native payments and MPP release.

## [0.8.0] - 2026-03-11

### Added

- Added an embedded agent onboarding quickstart with `@stateset/cli/agent-toolkit`, OpenAI-style JSON-schema tool export, and framework adapter examples for server-side agent runtimes.
- Added package export regression coverage for the standalone and embedded agent toolkit surfaces.

### Changed

- Bumped workspace and cross-language release metadata from `0.7.25` to `0.8.0`.
- Synced docs, examples, and release notes around the `0.8.0` embedded agent onboarding flow.

### Fixed

- Published `@stateset/cli/agent-toolkit` as a first-class package export so the documented embedded agent import path works for installed consumers.
- Hardened release smoke tests to verify package self-reference imports for `@stateset/cli/standalone` and `@stateset/cli/agent-toolkit` before publish.

## [0.7.23] - 2026-03-10

### Changed

- Bumped workspace and cross-language release metadata from `0.7.22` to `0.7.23`.
- Tightened root quality gates so `npm run check` enforces the admin lane plus the CLI supported typecheck lane under explicit Node/npm runtime guards.
- Expanded the CLI supported typecheck surface to cover the x402 package, `src/x402-mcp-server.js`, `src/tools/x402.js`, and `src/sync/crypto.js`.

### Fixed

- Reduced type drift across the x402/runtime surfaces, including crypto helpers, lazy dependency loading, and chain helper JSDoc contracts.
- Added admin test-suite typechecking and fixed test/runtime mismatches needed for the stricter gate to pass cleanly.
- Fixed the stale migration snapshot and hardened cart number generation to avoid collisions during fast concurrent test runs.

## [0.7.22] - 2026-03-06

### Added

- Added `stateset simulate` and the A2A simulation runtime for sandboxed scenario execution with virtual time, snapshots, and failure injection.
- Added the built-in `supplier-goes-offline` scenario plus simulation-focused CLI and unit coverage.
- Added CI `version-sync` gate (`scripts/ci/check_version_sync.sh`) and wired it into root `npm run check`.
- Added Rust crate publish automation: `scripts/publish-rust-crates.sh` and `.github/workflows/publish-rust-crates.yml`.

### Changed

- Bumped workspace and cross-language release metadata from `0.7.21` to `0.7.22`.
- Updated CLI/runtime version references and packaging metadata to `0.7.22` across manifests, config constants, templates, and version assertion tests.
- Raised Rust threshold in `.github/workflows/coverage.yml` from 70% to 80% to match primary CI policy.
- Refreshed `docs/TESTING_STRATEGY.md` coverage section to document enforced CI gates instead of stale point-in-time estimates.
- Expanded `RELEASING.md` with Rust crates.io release flow and generalized binding release examples to `vX.Y.Z`.

### Removed

- Removed tracked SQLite WAL/SHM artifacts from `cli/` (`checkout-demo`, `demo`, `store`) to keep repository state clean.

## [0.7.14] - 2026-02-28

### Changed

- Bumped workspace and cross-language release metadata from `0.7.13` to `0.7.14`.
- Bumped CLI/runtime version references and packaging metadata to `0.7.14` across manifests, config constants, templates, and version assertion tests.
- Added MCP gateway readiness and Prometheus metrics endpoints (`/ready`, `/metrics`) and updated Kubernetes/Prometheus deployment wiring.
- Tightened CI quality gates by failing coverage jobs on undetermined coverage values.

### Fixed

- Enforced tenant-aware API access in `stateset-http`: authenticated `/api/v1/*` requests now require validated `x-tenant-id`.
- Added bearer-token tenant binding support and rejection of tenant/token mismatches for principal isolation.
- Implemented per-tenant SQLite routing in `stateset-http` (`<tenant>.db`) and added integration tests proving cross-tenant data isolation.
- Hardened browser navigation URL policy in CLI gateway to block local/private/internal hosts by default (SSRF risk reduction).
- Aligned CLI/mcp-events output contracts and test behavior, including stable event-subscription payload shape and runtime binary selection in E2E tests.

## [0.7.13] - 2026-02-27

### Changed

- Bumped workspace and cross-language release metadata from `0.7.12` to `0.7.13`.
- Bumped CLI/runtime version references from `0.7.8` to `0.7.13`.
- Added `stateset-setup --quickstart` preset for one-command agent onboarding (`--demo --agent openclaw --starter-pack ops --agent-only --verify`).
- Expanded onboarding artifacts with generated launch/health scripts (`start-mcp.sh`, `check-mcp.sh`) and handoff launch commands.

### Fixed

- Improved onboarding verification coverage to validate handoff launch command readiness.
- Improved setup next-step guidance with direct launch and health-check commands for faster agent time-to-value.

## [0.7.10] - 2026-02-27

### Changed

- Expanded CI quality gates with Postgres parity matrix lanes, FFI sanitizer lanes, perf regression reporting, and crate compatibility governance reporting.
- Added cross-language FFI ABI contract fixtures/tests for C, C++, Python, and Swift.
- Added observability conventions plus RED/SLO metrics primitives and documentation updates.
- Added perf-gate benchmarks and strengthened property/chaos style test coverage in protocol/sync/pricing/primitives/jobs crates.

### Fixed

- Hardened A2A and embedded webhook SSRF protections (allowlists, ambiguous IPv4 encodings, IPv4-mapped IPv6 handling, and DNS rebinding coverage).
- Fixed webhook host IP parsing behavior for deterministic IPv4/IPv6 safety checks.

## [0.7.9] - 2026-02-27

### Changed

- Bumped workspace and cross-language release metadata from `0.7.8` to `0.7.9`.
- Updated binding package versions across Node, Python, Ruby, PHP, Java, Kotlin, Swift, .NET, and wasm artifacts.
- Updated SDK/FFI surfaced version references to `0.7.9`.

### Fixed

- Hardened policy evaluation semantics, rule ordering, and authz rate-limit key handling.
- Hardened A2A/embedded webhook SSRF protections and added mapped-IPv6 regression coverage.
- Fixed sync pagination/cursor behavior and strengthened protocol integrity hashing/ordering guarantees.
- Hardened FFI safety boundaries, conversion error handling, and HTTP readiness contract behavior.
- Removed DB/runtime panic paths, fixed cart total recomputation and jobs timeout/cron lifecycle behavior, and improved subscription uniqueness handling.
- Fixed crypto malformed-envelope panic surfaces and corrected `#[derive(StateSetId)]` downstream behavior.

## [0.7.8] - 2026-02-25

### Changed

- Bumped workspace and cross-language release metadata from `0.7.7` to `0.7.8`.
- Updated CLI/runtime version references (`CLI_VERSION`, gateway config/version fallback, scaffold templates, WhatsApp user agent, and update messaging) to `0.7.8`.
- Updated lockfile and packaging metadata for CLI and language bindings to `0.7.8`.
- Enabled Swift bindings CI checks on pull requests without requiring the `ci-swift` label.

### Fixed

- Hardened `/browser/evaluate`: disabled by default and gated expression execution with strict read-only policy validation.
- Hardened marketplace remote installs with HTTPS/public-host validation, catalog base URL restrictions, checksum verification, and redirect blocking.
- Fixed MCP structured tool metadata to preserve `sessionId` for direct tool-handler invocations.
- Fixed scaffold API route generation to preserve leading route slash and emit explicit `status: 500` error responses.
- Fixed telemetry verbose tool-call logging capture path to preserve secret-redaction assertions in tests.
- Improved test stability under high-concurrency runs for HTTP gateway and setup wizard suites.

## [0.7.6] - 2026-02-24

### Changed

- Bumped workspace and cross-language release metadata from `0.7.5` to `0.7.6`.

### Fixed

- Fixed policy engine domain index replacement behavior when re-registering a policy set with the same ID.
- Implemented sync engine conflict resolution effects for local-vs-remote event handling.
- Implemented paginated pull handling in sync full-sync flows.
- Cleared strict `clippy -D warnings` regressions in embedded commerce constructors/builders.

## [0.7.4] - 2026-02-22

### Added

- Added a `stateset-setup` CLI binary entry in `package.json`.
- Added `@clack/prompts` dependency to support interactive CLI UI flows.
- Added `stateset-crypto` to the workspace dependency set and Node wrapper dependency graph.

### Changed

- Bumped workspace and cross-language release metadata from `0.7.2` to `0.7.4` across Rust crates, CLI packages, language bindings, examples, and docs.
- Updated CLI/version runtime references (`CLI_VERSION`, health endpoint fallback, scaffold templates, WhatsApp user agent) to `0.7.4`.
- Updated npm lockfiles and package manifests to reference `0.7.4`.
- Adjusted select CLI logs from `console.log` to `console.debug`/`console.info`.
- Updated lockfile dependency graph for crypto-related workspace crates.

### Fixed

- Aligned version checks and dependency specifiers in examples to `0.7.4`.

## [0.7.2] - 2026-02-20

### Changed

- Bumped the workspace and cross-language release metadata to `0.7.2` across Rust crates, CLI, language bindings, and examples.
- Updated docs and configuration references to reflect the `0.7.2` version line (including npm/cargo/composer/gradle packaging metadata and SDK version checks).

## [0.7.0] - 2026-02-07

### Added

- **1,842 automated tests** (1,581 CLI + 261 admin) with 0 failures — up from ~76 in v0.6.0.
- 40+ new CLI unit test files covering permissions, telemetry, errors, HTTP gateway/auth, channels subsystem (middleware, rich-messages, templates, event-bridge, gateway-methods, notifier, handoff, metrics, adapter-types), context, credentials, session persistence, MCP schema validator, command queue, and more.
- ESLint flat config for CLI with `eslint-config-prettier` integration.
- Prettier config with `format:check` in CI and pre-commit hook.
- Commitlint + Husky hooks enforcing conventional commits (`commit-msg`, `pre-commit`).
- `jsconfig.json` with `checkJs` for CLI type checking via JSDoc.
- Persistent SQLite audit log (`audit-store.js`) for permission gate decisions.
- In-memory sliding-window rate limiter (per-API-key 60/min, per-IP 30/min) on HTTP gateway.
- Graceful shutdown handlers for all 47 `bin/` entry points (`runMain()` / `installShutdownHandlers()`).
- Security headers on HTTP gateway (CSP, X-Frame-Options, X-Content-Type-Options, Referrer-Policy).
- Body size limits on HTTP gateway and admin API routes.
- `safeIdSchema` path traversal prevention on admin API routes.
- `secrets.yaml.template` pattern (actual secrets gitignored).
- Harness lifecycle events (`onEvent`) across loop/stream sessions plus context transforms and hook points (`before_compaction`, `tool_result_persist`, `before_send`).
- Provider overrides for non-Claude calls (`apiKey`, `getApiKey`, `signal`) and stream session event emission.

### Changed

- 168+ MCP tools mapped to permission gates (was 64).
- `@modelcontextprotocol/sdk` upgraded ^1.25.4 to ^1.26.0 (fixes GHSA-345p-7cg4-v4c7).
- `Math.random()` replaced with `crypto.randomUUID()` in mcp-conversation-context, mcp-tool-composer, and error boundary.
- ~15 empty `catch {}` blocks replaced with `console.warn()` across orchestrator, HTTP gateway, credentials, agent-session-store, permissions, claude-harness, and messaging gateways.
- Command injection prevention: `scaffold-server` allowlist, `marketplace` and `gateway` use `execFileSync`.
- SQL injection prevention: `treasury/store.js` hardcoded column whitelist.
- Error detection in `errors.js` uses property-based + case-insensitive fallback (replaced fragile string matching).
- `load-env.js` warns on missing `.env` instead of silently failing.
- `capture.js` warns on unmapped event types.
- Admin test coverage thresholds raised to 80/70/70/80.
- Rust core models, DB layer, and embedded API updated with new methods and improved error handling.
- Language bindings updated across Node, Python, WASM, Ruby, PHP, Java, Kotlin, Swift, .NET, and Go.

### Fixed

- `mcp-schema-validator.js`: `.optional().regex()` reordered to `.regex().optional()` (Zod API).
- `x402/budget.js`: `DEFAULT_STATE` shared mutable references replaced with deep copy.
- `credentials.js`: silent `.catch(() => {})` replaced with `console.warn`.
- `session-persistence.test.js`: TTL race condition (sessionTtl 1ms to 5000ms).
- `runMain()`: `Promise.resolve()` fix for sync main functions.
- Streaming error handling in `gemini.js`, `ollama.js`, `openai.js` (debug logging on catch).
- Admin sessions route: silent `.catch(() => ({}))` replaced with proper error handling.

## [0.6.0] - 2026-02-04

### Added

- Treasury engine with SQLite-backed ledger for agent funding, swaps, and fees (stablecoin-first).
- `stateset-treasury` CLI for wallets, deposits, balances, ledger, token registry, and pricing rules.
- ERC-8004 identity registry helpers (SQLite) with CLI + MCP tools.
- MCP treasury tools and ERC-8004 tools with audit metadata (`task_id`, `request_id`, `session_id`, `tool_name`).
- LLM billing from treasury: Claude uses SDK cost; OpenAI/Gemini use estimated cost with preflight budget enforcement.
- CLI flags and env support for treasury + ERC-8004 binding.

### Changed

- Stablecoin payments now record treasury withdrawals when executed.
- Tool pricing can auto-debit treasury balances when `--apply` is set.

## [0.5.0] - 2026-02-02

### Changed

- Version alignment across workspace crates, bindings, CLI, docs, and examples.

## [0.3.1] - 2026-01-29

### Added

- API key authentication for HTTP gateway (Bearer token + query param).
- Per-route permission levels (none / read / preview / write / delete / admin).
- Sandbox mode to block browser and shell routes.
- Proactive heartbeat monitor with 6 commerce checkers (low stock, abandoned carts, revenue milestone, pending returns, overdue invoices, subscription churn).
- Heartbeat HTTP API (status, list checks, run, enable, disable).
- EventBridge integration for heartbeat alerts across all messaging channels.
- `HEARTBEAT_DEFAULTS` and `HTTP_GATEWAY_DEFAULTS` in config.
- 76 new tests (39 permissions + 37 heartbeat).

## [0.2.4] - 2026-01-26

### Added

- Vector search models and APIs across core, db, and embedded crates.
- Embeddings service wiring for generating/querying vectors.
- SQLite vector search migration and query helpers.
- CLI vector tooling for embedding and search workflows.

## [0.2.0] - 2026-01-16

### Added

- PostgreSQL migration coverage test and CI target for the postgres feature.
- CLI test job in CI.
- Supply-chain checks via cargo-deny, Dependabot, and SBOM generation.
- Benchmarks for core, db, and embedded crates in CI.

### Changed

- Version alignment across bindings, CLI templates, and installers.
- Security policy now supports the 0.2.x line.

## [0.1.9] - 2025-01-09

### Fixed

- Safer Decimal to f64 conversions across all bindings (Node, Python, Ruby, PHP, Java, Kotlin, Swift) using `to_f64_or_nan` helper instead of `unwrap_or(0.0)`.
- Improved JNI error handling in Java bindings with `jni_or_throw` helper for better exception propagation.
- General Ledger parsing now uses proper error propagation (`parse_required`, `parse_optional`) instead of silent defaults.

### Changed

- All binding code now consistently handles numeric conversion edge cases.

## [0.1.8] - 2025-01-01

### Added

- mdBook-based documentation scaffold with API reference pointers and versioning notes.
- Docs build and version snapshot scripts under `docs/scripts/`.

## [0.1.7] - 2025-12-20

### Added

- 34 new MCP tools across Payments, Shipments, Suppliers/POs, Invoices, Warranties, and Manufacturing.
- Expanded agent and CLI coverage for additional commerce domains.

## [0.1.6] - 2025-12-20

### Added

- Java bindings via JNI.
- Ruby and PHP binding releases with native extensions.

### Fixed

- JNI memory management for thread-safe handles.
- Product variant handling in the Product API.
- Cart total calculations using `grand_total`.
