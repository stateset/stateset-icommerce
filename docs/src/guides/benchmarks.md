# Benchmarks & Performance Report

This report records reproducible, offline Criterion benchmark results for StateSet
iCommerce's embedded Rust engine (`stateset-embedded`, `stateset-benches`,
`stateset-primitives`, `stateset-crypto`, `stateset-policy`) together with the
CI performance regression gate (`scripts/ci/perf_regression_gate.sh`).

> **Scope & honesty note:** Every number below is a direct Criterion measurement
> from the exact hardware, toolchain, and commands listed under
> [Test Environment & Provenance](#test-environment--provenance). These are
> **local single-node embedded measurements** — not universal hardware guarantees,
> not cross-network HTTP comparisons, and not multi-tenant PostgreSQL soak SLOs.
> Measure production SLOs on your own hardware and workload before committing
> latency targets.

---

## Test Environment & Provenance

| Property | Value |
| --- | --- |
| **Date (UTC)** | `2026-12-01T21:13:43Z` |
| **Commit** | `84c75aef` (`84c75aefa5d5ba88a2eb34d9395ca20a32c1aa05`) |
| **CPU** | 11th Gen Intel(R) Core(TM) i7-1195G7 @ 2.90 GHz (8 logical CPUs) |
| **Memory** | 31 GiB RAM |
| **OS / Arch** | Linux `5.15.0-139-generic` (`x86_64`) |
| **Toolchain** | `rustc 1.90.0 (1159e78c4 2025-09-14)`, `cargo 1.90.0 (840b83a10 2025-07-30)` |
| **Build Profile** | `bench` (`opt-level = 3`, `CARGO_PROFILE_BENCH_LTO=thin`, offline `--locked`) |
| **Criterion Config** | `--noplot --sample-size 10 --warm-up-time 1 --measurement-time 2` |
| **Threshold File** | `scripts/ci/perf-thresholds.json` (SHA-256 `065f9b5f7b2186bab5a494b14387824eb19490ff956fb268ac95114c0a6c1757`) |

---

## 1. CI Performance Regression Gate (`scripts/ci/perf_regression_gate.sh`)

All **6 / 6** CI regression thresholds passed at multiplier `1.0`:

| Benchmark | Status | Measured Median | CI Budget | Headroom | Approx. Throughput |
| --- | --- | ---: | ---: | ---: | ---: |
| `api/inventory_get_stock` | **PASS** | **19.03 µs** | 4,000 µs | 210× | ~52,550 ops/sec |
| `api/analytics_sales_summary` | **PASS** | **60.57 µs** | 100,000 µs | 1,651× | ~16,510 ops/sec |
| `api/create_customer` | **PASS** | **252.91 µs** | 15,000 µs | 59× | ~3,954 creates/sec |
| `api/create_order_single_item` | **PASS** | **462.98 µs** | 30,000 µs | 65× | ~2,160 orders/sec |
| `sqlite_batch_insert_customers/batch_customers_100` | **PASS** | **38.60 ms** | 200 ms | 5.2× | ~2,591 rows/sec |
| `sqlite_batch_insert_orders/batch_orders_100` | **PASS** | **52.40 ms** | 250 ms | 4.8× | ~1,908 orders/sec |

Additional batch scaling measured in the same `sqlite_batch_insert` run:

| Benchmark | Measured Median | 95% CI | Approx. Throughput |
| --- | ---: | ---: | ---: |
| `sqlite_batch_insert_customers/batch_customers_1000` | **947.90 ms** | [454.92, 1097.48] ms | ~1,055 rows/sec |
| `sqlite_batch_insert_orders/batch_orders_1000` | **630.37 ms** | [515.17, 846.67] ms | ~1,586 orders/sec |

---

## 2. Exact Decimal Money Arithmetic (`stateset-primitives`)

128-bit fixed-point `Decimal` operations (zero floating-point rounding):

| Benchmark | Measured Median | 95% CI | Approx. Throughput |
| --- | ---: | ---: | ---: |
| `currency_code_parse` | **3.45 ns** | [3.40, 3.53] ns | ~290M ops/sec |
| `money_add` | **12.52 ns** | [12.26, 12.71] ns | ~80M ops/sec |
| `money_sub` | **12.86 ns** | [12.44, 13.26] ns | ~78M ops/sec |
| `money_round/dp_6` | **46.49 ns** | [45.96, 48.01] ns | ~21.5M ops/sec |
| `money_round/dp_4` | **54.14 ns** | [51.84, 56.77] ns | ~18.5M ops/sec |
| `money_round/dp_2` | **58.35 ns** | [56.33, 60.38] ns | ~17.1M ops/sec |

---

## 3. Verifiable Event Sync (VES) & Post-Quantum Cryptography (`stateset-crypto`)

### Canonicalization (RFC 8785 JCS) & Merkle Trees (SHA-256)

| Benchmark | Measured Median | 95% CI | Notes |
| --- | ---: | ---: | --- |
| `jcs_canonicalize/jcs_small` | **461.69 ns** | [456.17, 484.00] ns | Small event JSON |
| `jcs_canonicalize/jcs_medium` | **10.10 µs** | [9.60, 10.41] µs | Medium order payload |
| `jcs_canonicalize/jcs_large` | **84.12 µs** | [80.57, 90.02] µs | Large multi-line payload |
| `merkle_tree/merkle_10` | **1.59 µs** | [1.59, 1.62] µs | 10 leaves |
| `merkle_tree/merkle_100` | **13.21 µs** | [13.16, 13.38] µs | 100 leaves |
| `merkle_tree/merkle_1000` | **113.61 µs** | [110.09, 118.40] µs | 1,000 leaves |
| `merkle_tree/merkle_10000` | **1.79 ms** | [1.72, 1.87] ms | 10,000 leaves (~5.59M leaves/sec) |

### Post-Quantum Signatures, Prepared Keys, KEM & Payload Encryption

Benchmarked with `stateset-crypto` (`features = ["pqc"]`), covering FIPS 204
ML-DSA-65 (`strict`), Hybrid Ed25519 + ML-DSA-65 (`hybrid`), FIPS 203 ML-KEM-768
(`strict`), and Hybrid X25519 + ML-KEM-768 (`hybrid`):

| Benchmark | Measured Median | 95% CI | Notes |
| --- | ---: | ---: | --- |
| `pqc_signing/strict_keygen` | **241.59 µs** | [238.78, 249.41] µs | ML-DSA-65 key generation |
| `pqc_signing/hybrid_keygen` | **258.27 µs** | [250.04, 261.15] µs | Ed25519 + ML-DSA-65 keygen |
| `pqc_signing/strict_sign` | **345.88 µs** | [333.43, 376.20] µs | ML-DSA-65 sign (~2,891 sigs/sec) |
| `pqc_signing/hybrid_sign` | **471.44 µs** | [452.20, 488.81] µs | Hybrid sign (~2,121 sigs/sec) |
| `pqc_signing/strict_verify` | **146.41 µs** | [142.55, 155.60] µs | ML-DSA-65 verify (~6,830 verif/sec) |
| `pqc_signing/hybrid_verify` | **185.32 µs** | [176.99, 191.38] µs | Hybrid verify (~5,396 verif/sec) |
| `pqc_prepared/prepared_hybrid_sign` | **425.40 µs** | [410.16, 444.10] µs | Pre-expanded key (1.56× faster than unprepared `662.41 µs`) |
| `pqc_prepared/prepared_hybrid_verify` | **92.69 µs** | [89.53, 94.00] µs | Pre-expanded key (**2.12× faster** than unprepared `196.53 µs`) |
| `pqc_pop/hybrid_pop_generate` | **378.95 µs** | [369.14, 398.82] µs | Hybrid key-registration PoP |
| `pqc_pop/strict_pop_generate` | **452.98 µs** | [424.58, 488.15] µs | Strict key-registration PoP |
| `pqc_kem/strict_recipient_keygen` | **43.36 µs** | [41.33, 46.04] µs | ML-KEM-768 keygen |
| `pqc_kem/hybrid_recipient_keygen` | **58.98 µs** | [57.67, 65.03] µs | X25519 + ML-KEM-768 keygen |
| `pqc_kem/strict_wrap` | **44.91 µs** | [42.73, 45.88] µs | ML-KEM-768 encapsulate |
| `pqc_kem/strict_unwrap` | **84.89 µs** | [83.64, 87.64] µs | ML-KEM-768 decapsulate |
| `pqc_kem/hybrid_wrap` | **105.67 µs** | [101.48, 111.70] µs | Hybrid encapsulate |
| `pqc_kem/hybrid_unwrap` | **128.90 µs** | [127.09, 132.34] µs | Hybrid decapsulate |
| `pqc_payload/strict_encrypt_payload` | **55.41 µs** | [53.63, 58.11] µs | Strict KEM + AES-256-GCM envelope |
| `pqc_payload/hybrid_encrypt_payload` | **119.68 µs** | [115.51, 123.12] µs | Hybrid KEM + AES-256-GCM envelope |

---

## 4. Event Bus & Policy Engine (`stateset-embedded`, `stateset-policy`)

| Benchmark | Measured Median | 95% CI | Effective Throughput |
| --- | ---: | ---: | ---: |
| `publish_1000_no_sub` | **90.26 µs** | [85.51, 91.87] µs | **~11.08M events/sec** |
| `publish_subscribe_1000` | **117.38 µs** | [115.39, 124.61] µs | **~8.52M events/sec** |
| `publish_multi_sub_1000` | **309.41 µs** | [303.75, 320.27] µs | **~3.23M events/sec** (fan-out) |
| `policy_complex_conditions` | **3.32 µs** | [3.22, 3.47] µs | ~301k evals/sec |
| `policy_10_rules` | **9.53 µs** | [9.42, 9.82] µs | ~105k evals/sec |
| `policy_dry_run_10` | **9.63 µs** | [9.45, 10.14] µs | ~104k evals/sec |
| `policy_50_rules` | **48.89 µs** | [47.41, 50.74] µs | ~20.5k evals/sec |
| `policy_100_sets` | **121.97 µs** | [121.07, 125.28] µs | ~8.2k evals/sec |
| `policy_register_100` | **250.19 µs** | [248.03, 260.22] µs | 100 policy sets registered |

---

## 5. On-Disk SQLite Workflow Benchmarks (`sqlite_queries`)

> **Methodology note:** In `crates/stateset-benches/benches/sqlite_queries.rs`,
> each `iter_with_setup` routine owns and drops an on-disk `TempDir` + SQLite
> connection pool (`create_temp_commerce()`). The timings below therefore include
> durable SQLite WAL flush, pool close, and temp-directory unlink on every
> iteration (unlike `api/*` above, which reuses an open DB handle).

| Benchmark | Workload | Measured Median | 95% CI |
| --- | --- | ---: | ---: |
| `order_5_items` | Create 5-line order + teardown | **2.49 ms** | [2.35, 3.09] ms |
| `sqlite_paginated_list/50_orders_page20_offset10` | Paginated query (50 seeded rows) + teardown | **3.44 ms** | [3.03, 5.32] ms |
| `inventory_list_filtered` | Filtered active list (100 seeded rows) + teardown | **5.08 ms** | [4.80, 5.72] ms |
| `sqlite_paginated_list/200_orders_page20_offset10` | Paginated query (200 seeded rows) + teardown | **6.56 ms** | [5.98, 9.58] ms |
| `customer_lookup_email` | Indexed email lookup (500 seeded rows) + teardown | **7.86 ms** | [7.38, 11.95] ms |
| `inventory_reserve_release` | 20× reserve + release cycles (40 durable SQLite writes) + teardown | **17.46 ms** | [16.12, 21.35] ms |

---

## Reproducing These Numbers

From the repository root on an otherwise idle machine:

```bash
# 1. Run the exact CI regression gate (writes report.md + report.json + SHA-256 estimates)
CARGO_PROFILE_BENCH_LTO=thin \
  PERF_SAMPLE_SIZE=10 PERF_WARMUP_SECONDS=1 PERF_MEASUREMENT_SECONDS=2 \
  bash ./scripts/ci/perf_regression_gate.sh

# 2. Run the cross-crate Criterion benches
CARGO_PROFILE_BENCH_LTO=thin cargo bench --locked -p stateset-benches \
  --bench money_arithmetic \
  --bench merkle_tree \
  --bench jcs_canonicalize \
  --bench event_bus_throughput \
  --bench sqlite_queries \
  --bench policy_engine \
  --bench pqc_crypto \
  -- --noplot --sample-size 10 --warm-up-time 1 --measurement-time 2
```

Omit `CARGO_PROFILE_BENCH_LTO=thin` to link with full workspace `lto = "fat"`
(slower compile, equal or slightly faster hot loops). See
[Performance Tuning](performance.md) for SQLite WAL, pool sizing, and batching
guidance.
