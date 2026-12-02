# Binding Support Matrix

StateSet iCommerce ships one canonical Rust commerce engine (`stateset-embedded`, `1,251` tracked engine operations) and exposes language bindings across three explicit support tiers so adopters know exactly which SDKs are CI-gated against the native engine and which are preview or experimental shells.

> [!NOTE]
> All coverage numbers below are measured mechanically by `npm run test:binding-parity`, `npm run check:binding-spec`, and `npm run check:binding-api-inventory` against the real Rust engine — never hand-estimated.

## Tier 1 — Production-Gated SDKs

Every Tier 1 SDK links directly to the native Rust engine (`stateset-embedded`), enforces exact-decimal money semantics, and is CI-gated for zero parity regression against the Node.js reference surface.

| Language | Package | Backing Engine | Engine Reach (of 1,251) | Parity Gaps vs Node | `spec.yaml` Sync | Production Status |
| --- | --- | --- | ---: | ---: | ---: | --- |
| **Rust** | `stateset-sdk` / `stateset-embedded` | Native engine (canonical) | `1,251` (`100.0%`) | Reference | `100.0%` | **GA / Production** |
| **Node.js / TypeScript** | `@stateset/embedded` (napi-rs) | Native Rust (`stateset-embedded`) | `1,243` (`99.4%`) | Reference baseline | `100.0%` | **GA / Production** |
| **Python** | `stateset-embedded` (PyO3) | Native Rust (`stateset-embedded`) | `1,243` (`99.4%`) | **`0`** (`100%` Node parity) | `100.0%` | **GA / Production** |
| **Go** | `github.com/stateset/stateset-icommerce/bindings/go/stateset` | Native C ABI (`libstateset_go`) | `1,243` (`99.4%`) | **`0`** (`100%` Node parity) | CI-gated (`35+` suites) | **GA / Production** |

All four Tier 1 SDKs support:
- Embedded SQLite WAL persistence (`:memory:` or file-backed) and optional PostgreSQL connectivity
- Governed Trust Kernel execution (`executeKernelCommand`, `KernelAudit.verifyChain`, `signedCheckpoint`, `exportBundle`, `EconomicBudget`)
- Exact-decimal money strings / `Decimal` end-to-end (zero IEEE-754 float money math)
- Core commerce, ERP/GL finance, manufacturing, WMS, lots/serials traceability, subscriptions, promotions, tax, vector search, ERC-8004, and A2A/x402 rails (the remaining 8 of 1,251 tracked engine methods are Rust-only closure/trait APIs)

## Tier 2 — Community / Preview Engine-Backed Bindings

Tier 2 bindings wrap the native C FFI layer (`stateset-ffi`) for core storefront workflows (customers, products, orders, inventory, carts, payments, returns) but do **not** yet cover the full Node/Python/Go ERP or Trust Kernel surface.

| Language | Directory | Backing Engine | Engine Reach (of 1,251) | Status |
| --- | --- | --- | ---: | --- |
| **PHP** | `bindings/php` | Native C FFI (`stateset-ffi`) | `178` (`14.2%`) | Community Preview |
| **Java** | `bindings/java` | JNI / native C FFI | `77` (`6.2%`) | Community Preview |
| **Kotlin** | `bindings/kotlin` | JNI / native C FFI | `61` (`4.9%`) | Community Preview |
| **C# / .NET** | `bindings/dotnet` | P/Invoke / native C FFI | `48` (`3.8%`) | Community Preview |

For production workloads in JVM, .NET, or PHP environments that require the full finance, WMS, or governed AI agent surface, connect over HTTP/MCP to `stateset-http` or `stateset-mcp-http` (or run one of the Tier 1 SDKs).

## Tier 3 — Experimental / Non-Engine Shells

Tier 3 packages are experimental or host-level prototypes and should **not** be treated as production equivalents of the native Rust engine:

| Language | Directory | Reality Check | Status |
| --- | --- | --- | --- |
| **Swift** | `bindings/swift` | Partial C FFI reach (`51/1,251` = `4.1%`); higher-level Swift wrappers include in-memory convenience scaffolds not backed by the full SQLite ERP/kernel engine. | **Experimental** |
| **WASM** | `bindings/wasm` | In-memory browser reimplementation (`0%` native SQLite/Rust engine reach). Suitable for browser UI demos and offline prototypes only — not persistent production ledgers. | **Experimental (In-Memory Demo)** |
| **Ruby** | `bindings/ruby` | Early FFI scaffold (`0%` traced parity). | **Experimental / Unverified** |

## Upgrading a Binding to Tier 1

To promote a binding to Tier 1:
1. Link all operations directly to `stateset-embedded` (via native FFI, PyO3, napi-rs, or C ABI) — zero in-memory reimplementations.
2. Achieve `0` parity gaps against `bindings/parity-baseline.json` as measured by `npm run test:binding-parity`.
3. Add an integration test suite running against real SQLite persistence (including financial decimal precision and kernel audit chain verification) to `.github/workflows/`.
