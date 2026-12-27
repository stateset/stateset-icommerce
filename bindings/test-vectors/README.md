# Cross-binding compatibility test vectors

This directory holds canonical test vectors that **every** language binding
must produce identical output for. The Rust core is the ground truth; each
binding consumes the same JSON file and asserts byte-equal results.

## Why

Phase 5 of the engineering elevation plan calls for a "shared compatibility
test corpus — JSON test vectors generated from Rust ground truth — and run
across Node/Python/Go/Java/Kotlin/Swift/.NET/Ruby/PHP/WASM bindings." This
directory is that corpus.

Without it, a subtle change in (say) JSON canonicalization would silently
diverge bindings from each other. With it, any divergence is a CI failure.

## Files

- `fulfillment-v1.json` — replay the same incremental shipment quantities
  against a processing order in Rust, Python, Node and MCP. Each step checks
  persisted order status and shipped units by SKU, including the untouched
  line. A rejected step must preserve the order version. The MCP test also
  previews each valid step and repeats it with the original idempotency key.
  Run `cargo test -p stateset-embedded --test fulfillment_vectors`, then
  `python -m pytest bindings/python/tests/test_fulfillment_vectors.py` and
  `node --test cli/test/integration/fulfillment-vectors.test.js` with local
  bindings built from the same checkout.

- `v1.json` — version 1 vectors. Stable: rows may be appended, never
  removed or reordered. Renaming the file requires a major-version bump
  on the bindings.
- `semantics-v1.json` — money-semantics vectors; see the dedicated section
  below.
- `audit-bundle-v1.json` — trust-kernel audit-bundle and signed-checkpoint
  vectors. The Rust verifier and the independent JavaScript verifier at
  `scripts/ci/audit_bundle_verifier.mjs` consume the same cases.
- `state-proof-cnsa2-v1.json` — unsigned CNSA 2.0 `SHA-384` + RFC 8785 JCS
  store state proof Merkle tree vector (including GL trial balance checks).
- `signed-state-proof-ed25519-v1.json` — classical Ed25519 signed state proof
  vector.
- `quorum-state-proof-ed25519-v1.json` — classical 2-of-3 Ed25519 quorum state
  proof vector.
- `quorum-state-proof-mldsa87-cnsa2-v1.json` — pure CNSA 2.0 Level 5 FIPS 204
  `ML-DSA-87` over full 48-byte `SHA-384` (`mldsa87-sha384`) 2-of-3 quorum state
  proof vector verified under `cnsa2_strict`.
- `pq-finality-dual-family-v1.json` — dual-family post-quantum hard finality
  checkpoint (`VES_PQ_FINALITY_SHA384_V1`: `ML-DSA-87` module-lattice +
  `SLH-DSA-SHA2-128s` / `LMS-SHA256` hash-based witness quorum) verified across
  Rust, Node, Python, WASM, Go, Java, Kotlin, .NET, Swift, Ruby, PHP, and CLI.
- `cnsa2-mlkem1024-payload-v1.json` — NSA CNSA 2.0 Level 5 FIPS 203
  `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM` confidential payload encryption
  vector verified across Rust, Node, Python, WASM, and Go.

## Format

```json
{
  "version": 1,
  "description": "...",
  "categories": {
    "canonical_json": [
      { "id": "<stable-slug>", "input": <serde_json::Value>, "expected_hex": "<hex>" }
    ],
    "payload_plain_hash": [
      { "id": "<stable-slug>", "input": <serde_json::Value>,
        "salt_hex": "<32-hex chars or null>", "expected_hex": "<64-hex>" }
    ],
    "merkle_root": [
      { "id": "<stable-slug>", "leaves_hex": ["<64-hex>", ...],
        "expected_hex": "<64-hex>" }
    ]
  }
}
```

Each `expected_hex` is a lowercase hex string. The Rust integration test
at `crates/stateset-crypto/tests/test_vectors.rs` enforces that the file
matches what `stateset-crypto` produces. Bindings consume the same file
and assert their output equals `expected_hex`.

## Adding a new vector

1. Append an entry to the appropriate category in `v1.json` with a stable
   `id` and a placeholder `expected_hex` value (any 64-char hex will do).
2. Run `cargo test --package stateset-crypto --test test_vectors -- --nocapture`.
   The test emits the actual computed value in its failure message.
3. Update `expected_hex` with the actual value. Re-run; test should pass.
4. Each binding's test suite picks up the new vector automatically.

## Adding a new category

Coordinate with the bindings owner — adding a category requires every
binding to gain support for it. Once landed, the new category should
ship in `v1.json`; do *not* create `v2.json` for additive changes.

## Verification recipe

```bash
# Rust ground truth (always runs in CI)
cargo test --package stateset-crypto --test cross_binding_vectors

# Node binding (already wired)
cd bindings/node && node --test test/cross-binding-vectors.js

# Python binding (already wired — requires `maturin develop` first)
cd bindings/python && pytest tests/test_cross_binding_vectors.py

# Go binding (already wired — requires `cargo build --release -p stateset-go` first)
cd bindings/go/stateset && go test -v -run TestCorpus -run TestCanonical -run TestPayload -run TestMerkle ./

# WASM binding (already wired — requires `wasm-pack build --release --target nodejs --out-dir pkg-node` first)
cd bindings/wasm && node --test test/cross-binding-vectors.js

# Java binding (already wired — requires `cargo build --release -p stateset-java` first)
# Local needs JDK 11+ and gradle. CI exercises this in the `jvm-bindings` job.
cd bindings/java/java && gradle test --tests CryptoVectorTests

# Kotlin binding (already wired — requires `cargo build --release -p stateset-kotlin` first)
# Local needs JDK 11+ and gradle. CI exercises this in the `jvm-bindings` job.
cd bindings/kotlin/kotlin && gradle test --tests CryptoVectorTest

# .NET binding (already wired — requires `cargo build --release -p stateset-dotnet` first)
# Local needs dotnet 8+. CI exercises this in the `dotnet-bindings` job.
cd bindings/dotnet/tests && dotnet test --filter FullyQualifiedName~CryptoVectorTests

# Swift binding (already wired — requires `cargo build --release -p stateset-swift` first)
# Local needs Swift 5.7+ on macOS. CI exercises this in the `swift-bindings` job.
cd bindings/swift && swift test --filter CryptoVectorTests

# Ruby binding (already wired)
# Local needs Ruby 3.0+ with dev headers (ruby.h) and `bundle install` first.
# CI exercises this in the `ruby-bindings` job which runs `bundle exec rake`.
cd bindings/ruby && bundle exec rake compile && bundle exec rspec spec/crypto_vector_spec.rb

# PHP binding (already wired)
# Local needs PHP 8.1+ with dev headers and Composer.
# CI exercises this in the extended `php-bindings` job (now compiles + tests).
cd bindings/php && cargo build --features runtime --release && \
  php -d extension="$PWD/target/release/libstateset_embedded.so" \
    vendor/bin/phpunit --filter CryptoVectorTest tests/CryptoVectorTest.php

# All 10 bindings now wired. Phase 5 complete.
# follow the 3-step recipe — read v1.json, run binding primitives,
# assert byte-equal hex against expected_hex.
```

## Wiring a new binding

For each binding, expose three primitives that delegate to
`stateset-crypto` (or re-implement against the same JCS spec):

| Primitive          | Inputs                                | Output             |
|--------------------|---------------------------------------|--------------------|
| `jcs_canonicalize` | JSON value                            | canonical bytes    |
| `payload_plain_hash` | JSON value, optional 16-byte salt   | 32-byte digest     |
| `merkle_root`      | list of 32-byte leaves                | 32-byte digest     |

Then write a test that loads `v1.json`, iterates the three categories,
runs the binding's primitives, and asserts byte-equal hex vs. `expected_hex`.

The domain prefix used by `payload_plain_hash` is hardcoded in each binding
to match `crates/stateset-crypto/src/lib.rs::domain::PAYLOAD_PLAIN`
(`b"VES_PAYLOAD_PLAIN_V1"`). If Rust ever changes a domain prefix the
corresponding bindings must update in lockstep.

## `semantics-v1.json` — what money MEANS

`v1.json` pins byte-identical hashing. `semantics-v1.json` pins the meaning
of money: currency scale, the exact decimal a value renders to, the published
tax tables, and which inputs must be refused (and which must stay accepted).

It exists because every defect it covers shipped past its absence. Node
returned exact decimals while Python returned floats. The engine said every
tax rate is a fraction; Quebec's was ten times too large and reported a
149.75% total. The WASM binding carries its own `Money(i64)` with a hardcoded
`SCALE = 100`, so a zero-decimal currency like JPY is scaled wrongly. Each was a
stated contract with no failing check behind it.

Every category carries a `why` naming the defect its absence allowed. The
Rust test at `crates/stateset-embedded/tests/semantics_vectors.rs` asserts
the FILE matches the engine, so the corpus cannot drift into a lie that every
binding then conforms to — it caught two wrong assumptions while being
written (Ontario charges no separate GST, and `0.1 + 0.2` renders `"0.3"`,
not `"0.30"`, because addition keeps the widest operand's scale).

### Adopting it in a binding

Assert the categories your surface can reach, and **declare the ones it
cannot, with a reason**. Compare that declaration against the corpus so a new
category cannot slip in unnoticed and a silent skip cannot hide standing
still. `bindings/python/tests/test_semantics_vectors.py` is the reference:
its declaration check is what revealed that the whole Tax API was registered
in the native module but never exported from the Python package.

Current consumers: Rust (ground truth) and Python. Node's strict-input
surface lands with the phase-B binding round; Go, .NET, Swift, Java, Kotlin,
PHP and WASM have not adopted it yet.
