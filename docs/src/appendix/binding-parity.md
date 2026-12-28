# Binding Parity

This page is generated from the engine's public API (`crates/stateset-embedded/src`) and the
binding sources under `bindings/`. Do not edit it by hand. Regenerate it with:

```bash
node ./scripts/ci/generate_binding_parity.mjs
```

Machine-readable output lives at `artifacts/compatibility/binding-parity.json`. The package-level
inventory this builds on is [Binding API Inventory](binding-api-inventory.md).

## How exposure is measured

- **Domains** are the `Commerce` accessors that return a handle (`commerce.orders()`,
  `commerce.promotions()`, ...) plus the root `commerce` methods. Each domain's engine methods are
  the `pub fn` methods with a `self` receiver on the returned type. The engine exposes
  72 domains and 1313 methods.
- **Traced bindings** (Node, Python, Go): an engine method is *exposed* only when an exported
  binding method (or a helper it calls) actually calls it — `commerce.promotions().get_by_code(`.
  Names do not matter, so renames (`GetLevel` → `get_stock`) are credited correctly. A class
  counts for its primary domain; calls into other domains are recorded as cross-domain reach in the
  JSON but not counted.
- **Native reach** (the other FFI bindings): any engine call in the binding's Rust layer. The host
  language layer is not traced, so this is an upper bound on what users of that binding can reach.
- **Name-matched surfaces** (.NET, Swift, WASM host APIs): host method names mapped to engine
  names across conventions (`getByCode` / `GetByCode` / `get_by_code`) plus the alias map
  below. A match is a claim about the surface, not evidence of engine backing.
- **Exempt** methods are engine APIs that are not meant to cross a language boundary; they are
  listed with reasons in `bindings/parity-baseline.json`.

## Coverage summary

Support tiers are honesty labels, not marketing grades. **reference** anchors parity and is the
most complete traced binding. **gated** bindings are parity-enforced in CI: they cannot lose an
exposed method or gain an unrecorded gap silently. **preview** bindings are real but partial and
ungated; their coverage is an upper-bound reach measurement, so pin exact versions and check the
per-domain matrix before depending on a method. Only reference and gated bindings should be
described as supported for production. A binding moves up a tier by being added to `gated` in
`bindings/parity-baseline.json` and passing, never by editing this page.

| Binding | Tier | Evidence | Gated | Exposed | Coverage | Parity vs Node |
| --- | --- | --- | --- | --- | --- | --- |
| Node.js | reference | traced: #[napi] methods -> engine calls | yes | 1273/1291 | 98.6% | reference |
| Python | gated | traced: #[pymethods] methods -> engine calls | yes | 1273/1291 | 98.6% | 100% |
| Go | gated | traced: Go methods -> C.stateset_* -> Rust FFI -> engine calls | yes | 1273/1291 | 98.6% | 100% |
| .NET | preview | native reach: engine calls anywhere in the Rust layer | no | 59/1291 | 4.6% | 4.6% |
| Java | preview | native reach: engine calls anywhere in the Rust layer | no | 88/1291 | 6.8% | 6.9% |
| Kotlin | preview | native reach: engine calls anywhere in the Rust layer | no | 72/1291 | 5.6% | 5.7% |
| PHP | preview | native reach: engine calls anywhere in the Rust layer | no | 187/1291 | 14.5% | 14.7% |
| Ruby | preview | native reach: engine calls anywhere in the Rust layer | no | 0/1291 | 0% | 0% |
| Swift | preview | native reach: engine calls anywhere in the Rust layer | no | 62/1291 | 4.8% | 4.9% |
| WASM | preview | native reach: engine calls anywhere in the Rust layer | no | 0/1291 | 0% | 0% |

Coverage is exposed / (engine methods − exempt). Parity vs Node is the share of Node-exposed engine
methods the binding also exposes.

## Name-matched host surfaces

| Binding | Host methods | Name-matched | Coverage | Unmatched host methods |
| --- | --- | --- | --- | --- |
| .NET | 245 | 220/1291 | 17% | 7 |
| Swift | 71 | 71/1291 | 5.5% | 0 |
| WASM | 148 | 134/1291 | 10.4% | 14 |

## Per-domain matrix

Cells are exposed / applicable engine methods.

| Domain | Engine methods | Exempt | Node.js | Python | Go | .NET | Java | Kotlin | PHP | Ruby | Swift | WASM |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `commerce` | 32 | 6 | 26/26 | 26/26 | 26/26 | 9/26 | 9/26 | 9/26 | 9/26 | 0/26 | 9/26 | 0/26 |
| `accounts_payable` | 45 | 0 | 41/45 | 41/45 | 41/45 | 2/45 | 3/45 | 3/45 | 4/45 | 0/45 | 3/45 | 0/45 |
| `accounts_receivable` | 30 | 0 | 28/30 | 28/30 | 28/30 | 2/30 | 3/30 | 2/30 | 3/30 | 0/30 | 2/30 | 0/30 |
| `activity_logs` | 5 | 0 | 5/5 | 5/5 | 5/5 | 0/5 | 0/5 | 0/5 | 0/5 | 0/5 | 0/5 | 0/5 |
| `agent` | 6 | 4 | 2/2 | 2/2 | 2/2 | 0/2 | 0/2 | 0/2 | 0/2 | 0/2 | 0/2 | 0/2 |
| `analytics` | 14 | 0 | 14/14 | 14/14 | 14/14 | 3/14 | 1/14 | 3/14 | 1/14 | 0/14 | 3/14 | 0/14 |
| `approvals` | 8 | 0 | 8/8 | 8/8 | 8/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 |
| `backorder` | 21 | 0 | 21/21 | 21/21 | 21/21 | 2/21 | 4/21 | 2/21 | 5/21 | 0/21 | 2/21 | 0/21 |
| `bom` | 13 | 0 | 13/13 | 13/13 | 13/13 | 0/13 | 0/13 | 0/13 | 9/13 | 0/13 | 0/13 | 0/13 |
| `carts` | 33 | 0 | 33/33 | 33/33 | 33/33 | 3/33 | 4/33 | 3/33 | 5/33 | 0/33 | 3/33 | 0/33 |
| `channels` | 9 | 0 | 9/9 | 9/9 | 9/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 |
| `companies` | 11 | 0 | 11/11 | 11/11 | 11/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 |
| `cost_accounting` | 29 | 0 | 29/29 | 29/29 | 29/29 | 2/29 | 3/29 | 2/29 | 3/29 | 0/29 | 2/29 | 0/29 |
| `credit` | 29 | 0 | 29/29 | 29/29 | 29/29 | 1/29 | 3/29 | 2/29 | 3/29 | 0/29 | 2/29 | 0/29 |
| `currency` | 18 | 0 | 16/18 | 16/18 | 16/18 | 0/18 | 0/18 | 0/18 | 7/18 | 0/18 | 0/18 | 0/18 |
| `custom_objects` | 12 | 0 | 12/12 | 12/12 | 12/12 | 0/12 | 0/12 | 0/12 | 0/12 | 0/12 | 0/12 | 0/12 |
| `customers` | 14 | 0 | 14/14 | 14/14 | 14/14 | 4/14 | 5/14 | 4/14 | 5/14 | 0/14 | 4/14 | 0/14 |
| `edi_documents` | 6 | 0 | 6/6 | 6/6 | 6/6 | 0/6 | 0/6 | 0/6 | 0/6 | 0/6 | 0/6 | 0/6 |
| `erc8004` | 26 | 0 | 26/26 | 26/26 | 26/26 | 0/26 | 0/26 | 0/26 | 0/26 | 0/26 | 0/26 | 0/26 |
| `fixed_assets` | 12 | 0 | 11/12 | 11/12 | 11/12 | 0/12 | 0/12 | 0/12 | 0/12 | 0/12 | 0/12 | 0/12 |
| `fraud` | 11 | 0 | 11/11 | 11/11 | 11/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 |
| `fulfillment` | 46 | 0 | 46/46 | 46/46 | 46/46 | 0/46 | 3/46 | 0/46 | 4/46 | 0/46 | 0/46 | 0/46 |
| `general_ledger` | 46 | 0 | 46/46 | 46/46 | 46/46 | 2/46 | 3/46 | 2/46 | 5/46 | 0/46 | 2/46 | 0/46 |
| `gift_cards` | 10 | 0 | 10/10 | 10/10 | 10/10 | 0/10 | 0/10 | 0/10 | 0/10 | 0/10 | 0/10 | 0/10 |
| `inbound_shipments` | 8 | 0 | 8/8 | 8/8 | 8/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 |
| `integration_field_mappings` | 9 | 0 | 9/9 | 9/9 | 9/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 |
| `integration_mappings` | 8 | 0 | 8/8 | 8/8 | 8/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 |
| `inventory` | 17 | 0 | 17/17 | 17/17 | 17/17 | 3/17 | 8/17 | 3/17 | 8/17 | 0/17 | 3/17 | 0/17 |
| `invoices` | 21 | 0 | 21/21 | 21/21 | 21/21 | 0/21 | 0/21 | 0/21 | 10/21 | 0/21 | 0/21 | 0/21 |
| `kernel_audit` | 14 | 4 | 10/10 | 10/10 | 10/10 | 2/10 | 2/10 | 2/10 | 0/10 | 0/10 | 2/10 | 0/10 |
| `lots` | 35 | 0 | 35/35 | 35/35 | 35/35 | 2/35 | 4/35 | 2/35 | 5/35 | 0/35 | 2/35 | 0/35 |
| `loyalty` | 14 | 0 | 14/14 | 14/14 | 14/14 | 0/14 | 0/14 | 0/14 | 0/14 | 0/14 | 0/14 | 0/14 |
| `maintenance` | 10 | 0 | 10/10 | 10/10 | 10/10 | 0/10 | 0/10 | 0/10 | 0/10 | 0/10 | 0/10 | 0/10 |
| `orders` | 19 | 0 | 19/19 | 19/19 | 19/19 | 4/19 | 8/19 | 6/19 | 8/19 | 0/19 | 4/19 | 0/19 |
| `outbox` | 10 | 1 | 9/9 | 9/9 | 9/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 |
| `payment_obligations` | 8 | 0 | 8/8 | 8/8 | 8/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 |
| `payments` | 36 | 4 | 29/32 | 29/32 | 29/32 | 1/32 | 1/32 | 3/32 | 1/32 | 0/32 | 1/32 | 0/32 |
| `prepayments` | 8 | 0 | 8/8 | 8/8 | 8/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 |
| `price_levels` | 9 | 0 | 9/9 | 9/9 | 9/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 |
| `price_schedules` | 10 | 0 | 10/10 | 10/10 | 10/10 | 0/10 | 0/10 | 0/10 | 0/10 | 0/10 | 0/10 | 0/10 |
| `print_stations` | 9 | 0 | 9/9 | 9/9 | 9/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 |
| `production_batches` | 8 | 0 | 8/8 | 8/8 | 8/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 |
| `products` | 17 | 0 | 17/17 | 17/17 | 17/17 | 3/17 | 4/17 | 3/17 | 5/17 | 0/17 | 3/17 | 0/17 |
| `promotions` | 19 | 0 | 19/19 | 19/19 | 19/19 | 0/19 | 0/19 | 0/19 | 9/19 | 0/19 | 0/19 | 0/19 |
| `purchase_orders` | 26 | 0 | 26/26 | 26/26 | 26/26 | 0/26 | 0/26 | 0/26 | 11/26 | 0/26 | 0/26 | 0/26 |
| `purgatory` | 7 | 0 | 7/7 | 7/7 | 7/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 |
| `quality` | 33 | 0 | 33/33 | 33/33 | 33/33 | 1/33 | 4/33 | 2/33 | 4/33 | 0/33 | 2/33 | 0/33 |
| `receiving` | 24 | 0 | 24/24 | 24/24 | 24/24 | 0/24 | 4/24 | 0/24 | 4/24 | 0/24 | 0/24 | 0/24 |
| `returns` | 16 | 0 | 15/16 | 15/16 | 15/16 | 2/16 | 6/16 | 6/16 | 5/16 | 0/16 | 2/16 | 0/16 |
| `revenue_recognition` | 11 | 0 | 9/11 | 9/11 | 9/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 |
| `reviews` | 9 | 0 | 9/9 | 9/9 | 9/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 | 0/9 |
| `search_config` | 8 | 0 | 8/8 | 8/8 | 8/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 |
| `segments` | 11 | 0 | 11/11 | 11/11 | 11/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 |
| `serials` | 36 | 0 | 36/36 | 36/36 | 36/36 | 2/36 | 3/36 | 2/36 | 4/36 | 0/36 | 2/36 | 0/36 |
| `shipments` | 25 | 1 | 24/24 | 24/24 | 24/24 | 6/24 | 0/24 | 8/24 | 9/24 | 0/24 | 6/24 | 0/24 |
| `shipping_zones` | 12 | 0 | 12/12 | 12/12 | 12/12 | 0/12 | 0/12 | 0/12 | 0/12 | 0/12 | 0/12 | 0/12 |
| `stock_snapshots` | 7 | 0 | 7/7 | 7/7 | 7/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 |
| `store_credits` | 7 | 0 | 7/7 | 7/7 | 7/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 |
| `subscriptions` | 38 | 0 | 35/38 | 35/38 | 35/38 | 0/38 | 0/38 | 0/38 | 11/38 | 0/38 | 0/38 | 0/38 |
| `supplier_skus` | 7 | 0 | 7/7 | 7/7 | 7/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 |
| `tax` | 23 | 2 | 21/21 | 21/21 | 21/21 | 0/21 | 0/21 | 0/21 | 8/21 | 0/21 | 0/21 | 0/21 |
| `topology_snapshots` | 6 | 0 | 6/6 | 6/6 | 6/6 | 0/6 | 0/6 | 0/6 | 0/6 | 0/6 | 0/6 | 0/6 |
| `transfer_orders` | 8 | 0 | 8/8 | 8/8 | 8/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 |
| `units_of_measure` | 11 | 0 | 11/11 | 11/11 | 11/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 | 0/11 |
| `vector` | 22 | 0 | 22/22 | 22/22 | 22/22 | 0/22 | 0/22 | 0/22 | 0/22 | 0/22 | 0/22 | 0/22 |
| `vendor_credits` | 8 | 0 | 8/8 | 8/8 | 8/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 |
| `vendor_returns` | 7 | 0 | 7/7 | 7/7 | 7/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 | 0/7 |
| `warehouse` | 52 | 0 | 52/52 | 52/52 | 52/52 | 3/52 | 3/52 | 3/52 | 4/52 | 0/52 | 3/52 | 0/52 |
| `warranties` | 24 | 0 | 24/24 | 24/24 | 24/24 | 0/24 | 0/24 | 0/24 | 9/24 | 0/24 | 0/24 | 0/24 |
| `wishlists` | 8 | 0 | 8/8 | 8/8 | 8/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 | 0/8 |
| `work_orders` | 23 | 0 | 23/23 | 23/23 | 23/23 | 0/23 | 0/23 | 0/23 | 9/23 | 0/23 | 0/23 | 0/23 |
| `x402` | 69 | 0 | 69/69 | 69/69 | 69/69 | 0/69 | 0/69 | 0/69 | 0/69 | 0/69 | 0/69 | 0/69 |

## Gate

`scripts/ci/check_release_hygiene.sh` runs `node ./scripts/ci/generate_binding_parity.mjs --check`,
which fails when this page or the JSON artifact is stale, or when the current state disagrees with
`bindings/parity-baseline.json`:

1. a gated binding **loses** an engine method it exposed;
2. Node exposes a method that a gated binding lacks and the baseline does **not list the gap** —
   new gaps must be explicit;
3. a listed gap has been **closed** (stale entry — the gap list only shrinks);
4. a binding **gains** a method the baseline has not recorded (so a later loss is caught).

`--update-baseline` rewrites the baseline from the current state and refuses to record losses
unless `--allow-loss` is also passed. Gated bindings: `node`, `python`, `go`
(reference: `node`).

| Binding | Known gaps vs Node (baseline) |
| --- | --- |
| python | 0 |
| go | 0 |

## Exemptions

| Scope | Engine method | Reason |
| --- | --- | --- |
| all | `commerce.database` | returns a borrowed &dyn Database trait object; no language boundary can carry it |
| all | `commerce.events` | returns a borrowed &EventSystem; bindings expose subscribe_events / webhooks instead |
| all | `commerce.metrics` | returns a borrowed &Metrics handle; metrics_snapshot is the portable form |
| all | `commerce.kernel_executor` | returns the typed SqliteKernelExecutor; bindings use execute_kernel_command |
| all | `commerce.transactions` | returns a Rust-typed CanonicalTransactionApi builder; bindings use execute_kernel_command |
| all | `commerce.export_signed_state_proof_ed25519` | Rust &[u8; 32] seed overload; bindings expose export_signed_state_proof_ed25519_hex |
| all | `agent.command` | generic over a Rust payload type (T: Serialize); bindings use execute_kernel_command |
| all | `agent.executor` | returns a borrowed &SqliteKernelExecutor |
| all | `agent.identity` | returns a borrowed &EconomicAgent |
| all | `agent.transactions` | returns a borrowed &CanonicalTransactionApi |
| all | `kernel_audit.anchor_pq_finality_checkpoint_record` | Rust typed AnchoredPqFinalityCheckpoint overload; bindings expose anchor_pq_finality_checkpoint_json |
| all | `kernel_audit.list_pq_finality_checkpoints` | Rust typed Vec<AnchoredPqFinalityCheckpoint> overload; bindings expose list_pq_finality_checkpoints_json |
| all | `kernel_audit.signed_checkpoint_mldsa87_sha384` | Rust &[u8; 32] seed overload; bindings expose signed_checkpoint_mldsa87_sha384_hex |
| all | `kernel_audit.signed_checkpoint_hybrid_sha384` | Rust &[u8; 32] seed overload; bindings expose signed_checkpoint_hybrid_sha384_hex |
| all | `outbox.deliver_batch_with_backoff` | generic over a Rust closure (F: FnMut(&KernelOutboxEvent) -> Result<(), String>); bindings use claim_pending + mark_published_by / record_failure_by |
| all | `payments.authorize_routed` | takes &[ProcessorRoute<'_>] carrying borrowed &dyn PaymentProvider trait objects; no language boundary can carry it |
| all | `payments.authorize_with_provider` | takes a borrowed &dyn PaymentProvider trait object; no language boundary can carry it |
| all | `payments.capture_with_provider` | takes a borrowed &dyn PaymentProvider trait object; no language boundary can carry it |
| all | `payments.refund_with_provider` | takes a borrowed &dyn PaymentProvider trait object; no language boundary can carry it |
| all | `shipments.buy_label_with_provider` | takes a borrowed &dyn ShipmentProvider trait object; no language boundary can carry it |
| all | `tax.calculate_with_provider` | takes a borrowed &dyn TaxProvider trait object; no language boundary can carry it |
| all | `tax.commit_with_provider` | takes a borrowed &dyn TaxProvider trait object; no language boundary can carry it |

## Name mapping

Host methods whose name differs from the engine method they call. These do not affect coverage
(exposure is traced), but undocumented renames are where binding docs drift from the engine docs.
The documented alias map lives under `aliases` in `bindings/parity-baseline.json` and is also used for the
name-matched surfaces.

| Alias (domain.host_name) | Engine method |
| --- | --- |
| `analytics.get_sales_summary` | `analytics.sales_summary` |
| `analytics.get_top_customers` | `analytics.top_customers` |
| `analytics.get_top_products` | `analytics.top_products` |
| `currency.get_base_currency` | `currency.base_currency` |
| `currency.get_enabled_currencies` | `currency.enabled_currencies` |
| `inventory.get_level` | `inventory.get_stock` |
| `lots.create_lot` | `lots.create` |
| `lots.get_lot` | `lots.get` |
| `lots.get_lots_by_sku` | `lots.get_available_lots_for_sku` |
| `lots.list_lots` | `lots.list` |
| `lots.quarantine_lot` | `lots.quarantine` |
| `maintenance.backup` | `maintenance.backup_to` |
| `maintenance.import` | `maintenance.import_from_file` |
| `maintenance.is_supported` | `maintenance.supports_backup` |
| `maintenance.restore` | `maintenance.restore_from` |
| `payments.complete` | `payments.mark_completed` |
| `payments.fail` | `payments.mark_failed` |
| `payments.refund` | `payments.create_refund` |
| `promotions.activate_promotion` | `promotions.activate` |
| `promotions.apply_promotions` | `promotions.apply` |
| `promotions.create_promotion` | `promotions.create` |
| `promotions.deactivate_promotion` | `promotions.deactivate` |
| `promotions.delete_promotion` | `promotions.delete` |
| `promotions.get_active_promotions` | `promotions.get_active` |
| `promotions.get_promotion` | `promotions.get` |
| `promotions.get_promotion_by_code` | `promotions.get_by_code` |
| `promotions.list_promotions` | `promotions.list` |
| `promotions.update_promotion` | `promotions.update` |
| `revenue_recognition.recognize` | `revenue_recognition.recognize_period` |
| `shipments.deliver` | `shipments.mark_delivered` |
| `subscriptions.skip_billing` | `subscriptions.skip_next_cycle` |
| `vector.index_all_customers` | `vector.index_customers` |
| `vector.index_all_inventory` | `vector.index_inventory_items` |
| `vector.index_all_orders` | `vector.index_orders` |
| `vector.index_all_products` | `vector.index_products` |

| Binding | Host method | Engine method(s) called | Documented |
| --- | --- | --- | --- |
| go | `AnalyticsAPI.GetSalesSummary` | `analytics.sales_summary` | yes |
| go | `AnalyticsAPI.GetTopCustomers` | `analytics.top_customers` | yes |
| go | `AnalyticsAPI.GetTopProducts` | `analytics.top_products` | yes |
| go | `BOMAPI.CreateDetailed` | `bom.create` | no |
| go | `BOMAPI.ListFiltered` | `bom.list` | no |
| go | `CartsAPI.AddLineItem` | `carts.add_item` | no |
| go | `CurrencyAPI.ConvertExact` | `currency.convert` | no |
| go | `CurrencyAPI.SetRateExact` | `currency.set_rate` | no |
| go | `EventsAPI.Subscribe` | `commerce.subscribe_events` | no |
| go | `InventoryAPI.GetLevel` | `inventory.get_stock` | yes |
| go | `KernelAuditAPI.AnchorPqFinalityCheckpoint` | `kernel_audit.anchor_pq_finality_checkpoint_json` | no |
| go | `KernelAuditAPI.ExportSignedStateProof` | `commerce.export_signed_state_proof_ed25519_hex` | no |
| go | `KernelAuditAPI.ExportSignedStateProofHybridSha384` | `commerce.export_signed_state_proof_hybrid_sha384_hex` | no |
| go | `KernelAuditAPI.ExportSignedStateProofMlDsa87` | `commerce.export_signed_state_proof_mldsa87_hex` | no |
| go | `KernelAuditAPI.ExportSignedStateProofMlDsa87Sha384` | `commerce.export_signed_state_proof_mldsa87_sha384_hex` | no |
| go | `KernelAuditAPI.ExportStateProof` | `commerce.export_verifiable_state_proof` | no |
| go | `KernelAuditAPI.ListPqFinalityCheckpoints` | `kernel_audit.list_pq_finality_checkpoints_json` | no |
| go | `KernelAuditAPI.SignedCheckpointHybridSha384` | `kernel_audit.signed_checkpoint_hybrid_sha384_hex` | no |
| go | `KernelAuditAPI.SignedCheckpointMlDsa87Sha384` | `kernel_audit.signed_checkpoint_mldsa87_sha384_hex` | no |
| go | `OrdersAPI.ShipWithTracking` | `orders.ship` | no |
| go | `PaymentsAPI.Complete` | `payments.mark_completed` | yes |
| go | `PaymentsAPI.Fail` | `payments.mark_failed` | yes |
| go | `PaymentsAPI.Refund` | `payments.create_refund` | yes |
| go | `PaymentsAPI.RouteCard` | `payments.authorize_interactive`, `payments.capture_routed`, `payments.expire_unstarted_authorization`, `payments.reconcile_routed_authorization`, `payments.refund_routed`, `payments.selected_processor` | no |
| go | `ProductsAPI.Publish` | `products.update` | no |
| go | `ShipmentsAPI.Deliver` | `shipments.mark_delivered` | yes |
| go | `SuppliersAPI.Count` | `purchase_orders.count_suppliers` | no |
| go | `SuppliersAPI.Create` | `purchase_orders.create_supplier` | no |
| go | `SuppliersAPI.Delete` | `purchase_orders.delete_supplier` | no |
| go | `SuppliersAPI.Get` | `purchase_orders.get_supplier` | no |
| go | `SuppliersAPI.GetByCode` | `purchase_orders.get_supplier_by_code` | no |
| go | `SuppliersAPI.List` | `purchase_orders.list_suppliers` | no |
| go | `SuppliersAPI.Update` | `purchase_orders.update_supplier` | no |
| go | `WarrantiesAPI.CreateClaimDetailed` | `warranties.create_claim` | no |
| go | `WarrantiesAPI.CreateDetailed` | `warranties.create` | no |
| go | `WarrantiesAPI.ListFiltered` | `warranties.list` | no |
| go | `WorkOrdersAPI.CreateDetailed` | `work_orders.create` | no |
| go | `WorkOrdersAPI.ListFiltered` | `work_orders.list` | no |
| node | `Carts.addItemExact` | `carts.add_item` | no |
| node | `CurrencyOperations.getBaseCurrency` | `currency.base_currency` | yes |
| node | `CurrencyOperations.getEnabledCurrencies` | `currency.enabled_currencies` | yes |
| node | `CycleCounts.cancel` | `warehouse.cancel_cycle_count` | no |
| node | `CycleCounts.complete` | `warehouse.complete_cycle_count` | no |
| node | `CycleCounts.create` | `warehouse.create_cycle_count` | no |
| node | `CycleCounts.get` | `warehouse.get_cycle_count` | no |
| node | `CycleCounts.list` | `warehouse.list_cycle_counts` | no |
| node | `CycleCounts.recordCounts` | `warehouse.record_cycle_counts` | no |
| node | `CycleCounts.start` | `warehouse.start_cycle_count` | no |
| node | `Events.subscribe` | `commerce.subscribe_events` | no |
| node | `Events.subscribeFiltered` | `commerce.subscribe_events` | no |
| node | `KernelAudit.anchorPqFinalityCheckpoint` | `kernel_audit.anchor_pq_finality_checkpoint_json` | no |
| node | `KernelAudit.exportSignedStateProof` | `commerce.export_signed_state_proof_ed25519_hex` | no |
| node | `KernelAudit.exportSignedStateProofHybridSha384` | `commerce.export_signed_state_proof_hybrid_sha384_hex` | no |
| node | `KernelAudit.exportSignedStateProofMldsa87` | `commerce.export_signed_state_proof_mldsa87_hex` | no |
| node | `KernelAudit.exportSignedStateProofMldsa87Sha384` | `commerce.export_signed_state_proof_mldsa87_sha384_hex` | no |
| node | `KernelAudit.exportStateProof` | `commerce.export_verifiable_state_proof` | no |
| node | `KernelAudit.listPqFinalityCheckpoints` | `kernel_audit.list_pq_finality_checkpoints_json` | no |
| node | `KernelAudit.signedCheckpointHybridSha384` | `kernel_audit.signed_checkpoint_hybrid_sha384_hex` | no |
| node | `KernelAudit.signedCheckpointMldsa87Sha384` | `kernel_audit.signed_checkpoint_mldsa87_sha384_hex` | no |
| node | `Maintenance.backup` | `maintenance.backup_to` | yes |
| node | `Maintenance.export` | `maintenance.export_to_file_with` | no |
| node | `Maintenance.import` | `maintenance.import_from_file` | yes |
| node | `Maintenance.isSupported` | `maintenance.supports_backup` | yes |
| node | `Maintenance.listPortableDomains` | `maintenance.exportable_domains`, `maintenance.importable_domains` | no |
| node | `Maintenance.restore` | `maintenance.restore_from` | yes |
| node | `Orders.createExact` | `orders.create`, `orders.create_from_cart`, `orders.create_from_cart_with_coupon` | no |
| node | `Orders.createWithCouponExact` | `orders.create`, `orders.create_from_cart`, `orders.create_from_cart_with_coupon` | no |
| node | `Payments.createExact` | `payments.create` | no |
| node | `Payments.createRefundExact` | `payments.create_refund`, `payments.get` | no |
| node | `Payments.routeCard` | `payments.authorize_interactive`, `payments.capture_routed`, `payments.expire_unstarted_authorization`, `payments.reconcile_routed_authorization`, `payments.refund_routed`, `payments.selected_processor` | no |
| node | `Promotions.applyToCart` | `commerce.apply_cart_promotions` | no |
| node | `RevenueRecognition.recognize` | `revenue_recognition.recognize_period` | yes |
| node | `Shipments.deliver` | `shipments.mark_delivered`, `shipments.update` | yes |
| node | `Subscriptions.skipBilling` | `subscriptions.skip_next_cycle` | yes |
| node | `Tax.calculateForItemExact` | `tax.calculate_for_item` | no |
| node | `VectorSearch.indexAllCustomers` | `vector.index_customers` | yes |
| node | `VectorSearch.indexAllInventory` | `vector.index_inventory_items` | yes |
| node | `VectorSearch.indexAllOrders` | `vector.index_orders` | yes |
| node | `VectorSearch.indexAllProducts` | `vector.index_products` | yes |
| node | `WorkOrders.completeExact` | `work_orders.complete` | no |
| node | `WorkOrders.configureStock` | `work_orders.update` | no |
| python | `CycleCounts.cancel` | `warehouse.cancel_cycle_count` | no |
| python | `CycleCounts.complete` | `warehouse.complete_cycle_count` | no |
| python | `CycleCounts.create` | `warehouse.create_cycle_count` | no |
| python | `CycleCounts.get` | `warehouse.get_cycle_count` | no |
| python | `CycleCounts.list` | `warehouse.list_cycle_counts` | no |
| python | `CycleCounts.record_counts` | `warehouse.record_cycle_counts` | no |
| python | `CycleCounts.start` | `warehouse.start_cycle_count` | no |
| python | `KernelAudit.anchor_pq_finality_checkpoint` | `kernel_audit.anchor_pq_finality_checkpoint_json` | no |
| python | `KernelAudit.export_signed_state_proof` | `commerce.export_signed_state_proof_ed25519_hex` | no |
| python | `KernelAudit.export_signed_state_proof_hybrid_sha384` | `commerce.export_signed_state_proof_hybrid_sha384_hex` | no |
| python | `KernelAudit.export_signed_state_proof_mldsa87` | `commerce.export_signed_state_proof_mldsa87_hex` | no |
| python | `KernelAudit.export_signed_state_proof_mldsa87_sha384` | `commerce.export_signed_state_proof_mldsa87_sha384_hex` | no |
| python | `KernelAudit.export_state_proof` | `commerce.export_verifiable_state_proof` | no |
| python | `KernelAudit.list_pq_finality_checkpoints` | `kernel_audit.list_pq_finality_checkpoints_json` | no |
| python | `KernelAudit.signed_checkpoint_hybrid_sha384` | `kernel_audit.signed_checkpoint_hybrid_sha384_hex` | no |
| python | `KernelAudit.signed_checkpoint_mldsa87_sha384` | `kernel_audit.signed_checkpoint_mldsa87_sha384_hex` | no |
| python | `LotsApi.create_lot` | `lots.create` | yes |
| python | `LotsApi.get_lot` | `lots.get` | yes |
| python | `LotsApi.get_lots_by_sku` | `lots.get_available_lots_for_sku` | yes |
| python | `LotsApi.list_lots` | `lots.list` | yes |
| python | `LotsApi.quarantine_lot` | `lots.quarantine` | yes |
| python | `Payments.complete` | `payments.mark_completed` | yes |
| python | `Payments.create_exact` | `payments.create` | no |
| python | `Payments.create_refund_exact` | `payments.create_refund`, `payments.get` | no |
| python | `Payments.route_card` | `payments.authorize_interactive`, `payments.capture_routed`, `payments.expire_unstarted_authorization`, `payments.reconcile_routed_authorization`, `payments.refund_routed`, `payments.selected_processor` | no |
| python | `PromotionsApi.apply_to_cart` | `commerce.apply_cart_promotions` | no |
| python | `RevenueRecognition.recognize` | `revenue_recognition.recognize_period` | yes |
| python | `VectorSearch.index_all_customers` | `vector.index_customers` | yes |
| python | `VectorSearch.index_all_inventory` | `vector.index_inventory_items` | yes |
| python | `VectorSearch.index_all_orders` | `vector.index_orders` | yes |
| python | `VectorSearch.index_all_products` | `vector.index_products` | yes |

## Hollow signals (report only)

Struct literals in engine-backed bindings that hand the engine an always-empty collection
(`items: vec![]` and similar). Each is a place where a binding may accept a call that can never
carry the data the engine supports — the defect class behind Python's line-item-less invoices,
purchase orders and promotions. They are not a CI failure; review each one.

None found.

## Unmatched host methods (name-matched surfaces)

| Binding | Host method |
| --- | --- |
| .NET | `AccountsReceivableApi.ListReceivables` |
| .NET | `CostAccountingApi.ListCostEntries` |
| .NET | `CreditApi.GetCreditLimit` |
| .NET | `CreditApi.SetCreditLimit` |
| .NET | `FulfillmentApi.ListPickLists` |
| .NET | `SerialsApi.ListSerials` |
| .NET | `SerialsApi.RegisterSerial` |
| WASM | `Orders.getItems` |
| WASM | `Promotions.countCoupons` |
| WASM | `Promotions.countPromotions` |
| WASM | `Promotions.new` |
| WASM | `Subscriptions.countPlans` |
| WASM | `Subscriptions.countSubscriptions` |
| WASM | `Tax.countExemptions` |
| WASM | `Tax.countJurisdictions` |
| WASM | `Tax.countRates` |
| WASM | `Tax.getCanadianTaxInfo` |
| WASM | `Tax.getEuVatInfo` |
| WASM | `Tax.getUsStateInfo` |
| WASM | `Tax.isEuCountry` |
| WASM | `WorkOrders.recordOutput` |

## Per-domain detail (traced bindings)

### `commerce` (root methods)

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `apply_cart_promotions` | yes | yes | yes |
| `backend` | yes | yes | yes |
| `begin_kernel_host_effect` | yes | yes | yes |
| `calculate_cart_tax` | yes | yes | yes |
| `database` | exempt | exempt | exempt |
| `economic_budget_status` | yes | yes | yes |
| `emit_event` | yes | yes | yes |
| `events` | exempt | exempt | exempt |
| `execute_kernel_command` | yes | yes | yes |
| `export_signed_state_proof_ed25519` | exempt | exempt | exempt |
| `export_signed_state_proof_ed25519_hex` | yes | yes | yes |
| `export_signed_state_proof_hybrid_sha384_hex` | yes | yes | yes |
| `export_signed_state_proof_mldsa87_hex` | yes | yes | yes |
| `export_signed_state_proof_mldsa87_sha384_hex` | yes | yes | yes |
| `export_verifiable_state_proof` | yes | yes | yes |
| `finish_kernel_host_effect` | yes | yes | yes |
| `health_check` | yes | yes | yes |
| `kernel_executor` | exempt | exempt | exempt |
| `list_economic_budget_commitments` | yes | yes | yes |
| `list_economic_budgets` | yes | yes | yes |
| `list_webhooks` | yes | yes | yes |
| `metrics` | exempt | exempt | exempt |
| `metrics_snapshot` | yes | yes | yes |
| `provision_economic_budget` | yes | yes | yes |
| `reconcile_kernel_host_effect` | yes | yes | yes |
| `register_webhook` | yes | yes | yes |
| `register_webhook_strict` | yes | yes | yes |
| `subscribe_events` | yes | yes | yes |
| `transactions` | exempt | exempt | exempt |
| `try_register_webhook` | yes | yes | yes |
| `unregister_webhook` | yes | yes | yes |
| `webhook_deliveries` | yes | yes | yes |

### `commerce.accounts_payable()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_bill_item` | yes | yes | yes |
| `approve_bill` | yes | yes | yes |
| `approve_bill_as` | yes | yes | yes |
| `approve_bill_with_override` | yes | yes | yes |
| `approve_payment_run` | yes | yes | yes |
| `cancel_bill` | yes | yes | yes |
| `cancel_payment_run` | yes | yes | yes |
| `clear_payment` | yes | yes | yes |
| `count_bills` | yes | yes | yes |
| `count_payments` | yes | yes | yes |
| `create_bill` | yes | yes | yes |
| `create_bills_batch` | yes | yes | yes |
| `create_payment` | yes | yes | yes |
| `create_payment_run` | yes | yes | yes |
| `delete_bill` | yes | yes | yes |
| `dispute_bill` | yes | yes | yes |
| `fail_payment` | — | — | — |
| `get_aging_summary` | yes | yes | yes |
| `get_aging_summary_by_currency` | — | — | — |
| `get_aging_summary_for_currency` | — | — | — |
| `get_bill` | yes | yes | yes |
| `get_bill_by_number` | yes | yes | yes |
| `get_bill_items` | yes | yes | yes |
| `get_bills_batch` | yes | yes | yes |
| `get_bills_due_soon` | yes | yes | yes |
| `get_overdue_bills` | yes | yes | yes |
| `get_payment` | yes | yes | yes |
| `get_payment_allocations` | yes | yes | yes |
| `get_payment_by_number` | yes | yes | yes |
| `get_payment_run` | yes | yes | yes |
| `get_payment_run_bills` | yes | yes | yes |
| `get_payments_for_bill` | yes | yes | yes |
| `get_supplier_summary` | yes | yes | yes |
| `get_total_outstanding` | yes | yes | yes |
| `list_bills` | yes | yes | yes |
| `list_payment_runs` | yes | yes | yes |
| `list_payments` | yes | yes | yes |
| `pay_bill` | yes | yes | yes |
| `process_payment` | — | — | — |
| `process_payment_run` | yes | yes | yes |
| `remove_bill_item` | yes | yes | yes |
| `resolve_bill_dispute` | yes | yes | yes |
| `three_way_match` | yes | yes | yes |
| `update_bill` | yes | yes | yes |
| `void_payment` | yes | yes | yes |

### `commerce.accounts_receivable()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `apply_credit_memo` | yes | yes | yes |
| `apply_payment_to_invoices` | yes | yes | yes |
| `create_credit_memo` | yes | yes | yes |
| `create_write_off` | yes | yes | yes |
| `generate_statement` | yes | yes | yes |
| `get_aging_report` | yes | yes | yes |
| `get_aging_summary` | yes | yes | yes |
| `get_aging_summary_by_currency` | — | — | — |
| `get_aging_summary_for_currency` | — | — | — |
| `get_average_days_to_pay` | yes | yes | yes |
| `get_credit_memo` | yes | yes | yes |
| `get_credit_memo_by_number` | yes | yes | yes |
| `get_customer_aging` | yes | yes | yes |
| `get_customer_summary` | yes | yes | yes |
| `get_customers_batch` | yes | yes | yes |
| `get_dso` | yes | yes | yes |
| `get_invoices_due_for_dunning` | yes | yes | yes |
| `get_payment_applications` | yes | yes | yes |
| `get_total_outstanding` | yes | yes | yes |
| `get_unapplied_credits` | yes | yes | yes |
| `get_write_off` | yes | yes | yes |
| `list_collection_activities` | yes | yes | yes |
| `list_credit_memos` | yes | yes | yes |
| `list_write_offs` | yes | yes | yes |
| `log_collection_activity` | yes | yes | yes |
| `reverse_write_off` | yes | yes | yes |
| `send_dunning_letter` | yes | yes | yes |
| `unapply_payment` | yes | yes | yes |
| `update_collection_status` | yes | yes | yes |
| `void_credit_memo` | yes | yes | yes |

### `commerce.activity_logs()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `get` | yes | yes | yes |
| `history_for_subject` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `record` | yes | yes | yes |

### `commerce.agent()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `apply_intent` | yes | yes | yes |
| `command` | exempt | exempt | exempt |
| `executor` | exempt | exempt | exempt |
| `identity` | exempt | exempt | exempt |
| `preview_intent` | yes | yes | yes |
| `transactions` | exempt | exempt | exempt |

### `commerce.analytics()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `customer_metrics` | yes | yes | yes |
| `demand_forecast` | yes | yes | yes |
| `fulfillment_metrics` | yes | yes | yes |
| `inventory_health` | yes | yes | yes |
| `inventory_movement` | yes | yes | yes |
| `low_stock_items` | yes | yes | yes |
| `order_status_breakdown` | yes | yes | yes |
| `product_performance` | yes | yes | yes |
| `return_metrics` | yes | yes | yes |
| `revenue_by_period` | yes | yes | yes |
| `revenue_forecast` | yes | yes | yes |
| `sales_summary` | yes | yes | yes |
| `top_customers` | yes | yes | yes |
| `top_products` | yes | yes | yes |

### `commerce.approvals()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `approve` | yes | yes | yes |
| `create` | yes | yes | yes |
| `deny` | yes | yes | yes |
| `evidence_for` | yes | yes | yes |
| `expire_stale` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_idempotency_key` | yes | yes | yes |
| `list` | yes | yes | yes |

### `commerce.backorder()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `allocate_backorder` | yes | yes | yes |
| `auto_allocate_inventory` | yes | yes | yes |
| `cancel_backorder` | yes | yes | yes |
| `confirm_allocation` | yes | yes | yes |
| `count_pending` | yes | yes | yes |
| `create_backorder` | yes | yes | yes |
| `expire_allocations` | yes | yes | yes |
| `fulfill_backorder` | yes | yes | yes |
| `get_allocations` | yes | yes | yes |
| `get_backorder` | yes | yes | yes |
| `get_backorder_by_number` | yes | yes | yes |
| `get_backorders_for_customer` | yes | yes | yes |
| `get_backorders_for_order` | yes | yes | yes |
| `get_backorders_for_sku` | yes | yes | yes |
| `get_fulfillment_history` | yes | yes | yes |
| `get_overdue_backorders` | yes | yes | yes |
| `get_sku_summary` | yes | yes | yes |
| `get_summary` | yes | yes | yes |
| `list_backorders` | yes | yes | yes |
| `release_allocation` | yes | yes | yes |
| `update_backorder` | yes | yes | yes |

### `commerce.bom()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `activate` | yes | yes | yes |
| `add_component` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `for_product` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `get_components` | yes | yes | yes |
| `list` | yes | yes | yes |
| `remove_component` | yes | yes | yes |
| `update` | yes | yes | yes |
| `update_component` | yes | yes | yes |

### `commerce.carts()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `abandon` | yes | yes | yes |
| `add_item` | yes | yes | yes |
| `apply_discount` | yes | yes | yes |
| `begin_checkout` | yes | yes | yes |
| `cancel` | yes | yes | yes |
| `clear_items` | yes | yes | yes |
| `complete` | yes | yes | yes |
| `complete_settled_externally` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `expire` | yes | yes | yes |
| `for_customer` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_abandoned` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `get_expired` | yes | yes | yes |
| `get_items` | yes | yes | yes |
| `get_shipping_rates` | yes | yes | yes |
| `list` | yes | yes | yes |
| `mark_ready_for_payment` | yes | yes | yes |
| `recalculate` | yes | yes | yes |
| `release_inventory` | yes | yes | yes |
| `remove_discount` | yes | yes | yes |
| `remove_item` | yes | yes | yes |
| `reserve_inventory` | yes | yes | yes |
| `set_billing_address` | yes | yes | yes |
| `set_payment` | yes | yes | yes |
| `set_shipping` | yes | yes | yes |
| `set_shipping_address` | yes | yes | yes |
| `set_tax` | yes | yes | yes |
| `update` | yes | yes | yes |
| `update_item` | yes | yes | yes |

### `commerce.channels()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_product_mappings` | yes | yes | yes |
| `set_lock` | yes | yes | yes |
| `sync_products` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.companies()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create` | yes | yes | yes |
| `create_contact` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_contact` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_addresses` | yes | yes | yes |
| `list_contacts` | yes | yes | yes |
| `list_price_overrides` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.cost_accounting()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `apply_adjustment` | yes | yes | yes |
| `approve_adjustment` | yes | yes | yes |
| `calculate_rollup` | yes | yes | yes |
| `close_books_check` | yes | yes | yes |
| `create_adjustment` | yes | yes | yes |
| `create_cost_layer` | yes | yes | yes |
| `get_adjustment` | yes | yes | yes |
| `get_cost_layer` | yes | yes | yes |
| `get_inventory_valuation` | yes | yes | yes |
| `get_item_cost` | yes | yes | yes |
| `get_layers_remaining` | yes | yes | yes |
| `get_rollup` | yes | yes | yes |
| `get_sku_cost_summary` | yes | yes | yes |
| `get_total_inventory_value` | yes | yes | yes |
| `get_variance_summary` | yes | yes | yes |
| `issue_fifo` | yes | yes | yes |
| `issue_lifo` | yes | yes | yes |
| `list_adjustments` | yes | yes | yes |
| `list_cost_layers` | yes | yes | yes |
| `list_cost_transactions` | yes | yes | yes |
| `list_item_costs` | yes | yes | yes |
| `list_variances` | yes | yes | yes |
| `record_cost_transaction` | yes | yes | yes |
| `record_variance` | yes | yes | yes |
| `reject_adjustment` | yes | yes | yes |
| `set_item_cost` | yes | yes | yes |
| `transaction_cogs` | yes | yes | yes |
| `update_average_cost` | yes | yes | yes |
| `update_last_cost` | yes | yes | yes |

### `commerce.credit()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `adjust_credit_limit` | yes | yes | yes |
| `apply_payment` | yes | yes | yes |
| `charge_credit` | yes | yes | yes |
| `check_credit` | yes | yes | yes |
| `create_credit_account` | yes | yes | yes |
| `get_active_holds` | yes | yes | yes |
| `get_aging_report` | yes | yes | yes |
| `get_application` | yes | yes | yes |
| `get_credit_account` | yes | yes | yes |
| `get_credit_account_by_customer` | yes | yes | yes |
| `get_customer_summary` | yes | yes | yes |
| `get_hold` | yes | yes | yes |
| `get_holds_for_order` | yes | yes | yes |
| `get_over_limit_customers` | yes | yes | yes |
| `list_applications` | yes | yes | yes |
| `list_credit_accounts` | yes | yes | yes |
| `list_holds` | yes | yes | yes |
| `list_transactions` | yes | yes | yes |
| `place_hold` | yes | yes | yes |
| `reactivate_credit_account` | yes | yes | yes |
| `record_transaction` | yes | yes | yes |
| `release_credit_reservation` | yes | yes | yes |
| `release_hold` | yes | yes | yes |
| `reserve_credit` | yes | yes | yes |
| `review_application` | yes | yes | yes |
| `submit_application` | yes | yes | yes |
| `suspend_credit_account` | yes | yes | yes |
| `update_credit_account` | yes | yes | yes |
| `withdraw_application` | yes | yes | yes |

### `commerce.currency()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `base_currency` | yes | yes | yes |
| `convert` | yes | yes | yes |
| `convert_amount` | yes | yes | yes |
| `delete_rate` | yes | yes | yes |
| `enable_currencies` | yes | yes | yes |
| `enabled_currencies` | yes | yes | yes |
| `format` | yes | yes | yes |
| `get_rate` | yes | yes | yes |
| `get_rate_as_of` | — | — | — |
| `get_rates_for` | yes | yes | yes |
| `get_settings` | yes | yes | yes |
| `is_enabled` | yes | yes | yes |
| `list_rates` | yes | yes | yes |
| `set_base_currency` | yes | yes | yes |
| `set_rate` | yes | yes | yes |
| `set_rate_at` | — | — | — |
| `set_rates` | yes | yes | yes |
| `update_settings` | yes | yes | yes |

### `commerce.custom_objects()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create_object` | yes | yes | yes |
| `create_type` | yes | yes | yes |
| `delete_object` | yes | yes | yes |
| `delete_type` | yes | yes | yes |
| `get_object` | yes | yes | yes |
| `get_object_by_handle` | yes | yes | yes |
| `get_type` | yes | yes | yes |
| `get_type_by_handle` | yes | yes | yes |
| `list_objects` | yes | yes | yes |
| `list_types` | yes | yes | yes |
| `update_object` | yes | yes | yes |
| `update_type` | yes | yes | yes |

### `commerce.customers()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_address` | yes | yes | yes |
| `anonymize` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `delete_address` | yes | yes | yes |
| `find_or_create` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_addresses` | yes | yes | yes |
| `get_by_email` | yes | yes | yes |
| `list` | yes | yes | yes |
| `set_default_address` | yes | yes | yes |
| `update` | yes | yes | yes |
| `update_address` | yes | yes | yes |

### `commerce.edi_documents()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `set_status` | yes | yes | yes |
| `summary` | yes | yes | yes |

### `commerce.erc8004()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `agent_validations` | yes | yes | yes |
| `append_feedback_response` | yes | yes | yes |
| `clear_agent_wallet` | yes | yes | yes |
| `count_identities` | yes | yes | yes |
| `delete_identity_metadata` | yes | yes | yes |
| `feedback_clients` | yes | yes | yes |
| `feedback_response_count` | yes | yes | yes |
| `feedback_summary` | yes | yes | yes |
| `get_identity` | yes | yes | yes |
| `get_identity_by_wallet` | yes | yes | yes |
| `get_identity_metadata` | yes | yes | yes |
| `give_feedback` | yes | yes | yes |
| `last_feedback_index` | yes | yes | yes |
| `list_identities` | yes | yes | yes |
| `read_all_feedback` | yes | yes | yes |
| `read_feedback` | yes | yes | yes |
| `register_identity` | yes | yes | yes |
| `request_validation` | yes | yes | yes |
| `respond_validation` | yes | yes | yes |
| `revoke_feedback` | yes | yes | yes |
| `set_agent_wallet` | yes | yes | yes |
| `set_identity_metadata` | yes | yes | yes |
| `update_identity` | yes | yes | yes |
| `validation_status` | yes | yes | yes |
| `validation_summary` | yes | yes | yes |
| `validator_requests` | yes | yes | yes |

### `commerce.fixed_assets()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create` | yes | yes | yes |
| `dispose` | yes | yes | yes |
| `generate_schedule` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_schedule` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `place_in_service` | yes | yes | yes |
| `post_depreciation` | yes | yes | yes |
| `post_usage_depreciation` | — | — | — |
| `update` | yes | yes | yes |
| `write_off` | yes | yes | yes |

### `commerce.fraud()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create_assessment` | yes | yes | yes |
| `create_rule` | yes | yes | yes |
| `delete_rule` | yes | yes | yes |
| `get_active_rules` | yes | yes | yes |
| `get_assessment` | yes | yes | yes |
| `get_rule` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list_assessments` | yes | yes | yes |
| `list_rules` | yes | yes | yes |
| `review_assessment` | yes | yes | yes |
| `update_rule` | yes | yes | yes |

### `commerce.fulfillment()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_carton` | yes | yes | yes |
| `add_carton_item` | yes | yes | yes |
| `assign_pack` | yes | yes | yes |
| `assign_pick` | yes | yes | yes |
| `assign_ship` | yes | yes | yes |
| `cancel_pack` | yes | yes | yes |
| `cancel_pick` | yes | yes | yes |
| `cancel_ship` | yes | yes | yes |
| `cancel_wave` | yes | yes | yes |
| `complete_pack` | yes | yes | yes |
| `complete_pick` | yes | yes | yes |
| `complete_ship` | yes | yes | yes |
| `complete_wave` | yes | yes | yes |
| `count_packs` | yes | yes | yes |
| `count_picks` | yes | yes | yes |
| `count_ships` | yes | yes | yes |
| `count_waves` | yes | yes | yes |
| `create_pack` | yes | yes | yes |
| `create_pick` | yes | yes | yes |
| `create_picks_for_order` | yes | yes | yes |
| `create_ship` | yes | yes | yes |
| `create_wave` | yes | yes | yes |
| `create_waves_batch` | yes | yes | yes |
| `get_carton_items` | yes | yes | yes |
| `get_cartons` | yes | yes | yes |
| `get_pack` | yes | yes | yes |
| `get_pick` | yes | yes | yes |
| `get_picks_batch` | yes | yes | yes |
| `get_picks_for_order` | yes | yes | yes |
| `get_picks_for_wave` | yes | yes | yes |
| `get_ship` | yes | yes | yes |
| `get_wave` | yes | yes | yes |
| `get_wave_by_number` | yes | yes | yes |
| `get_wave_orders` | yes | yes | yes |
| `is_order_ready_to_pack` | yes | yes | yes |
| `is_order_ready_to_ship` | yes | yes | yes |
| `list_packs` | yes | yes | yes |
| `list_picks` | yes | yes | yes |
| `list_ships` | yes | yes | yes |
| `list_waves` | yes | yes | yes |
| `mark_label_printed` | yes | yes | yes |
| `print_label` | yes | yes | yes |
| `release_wave` | yes | yes | yes |
| `report_short` | yes | yes | yes |
| `start_pack` | yes | yes | yes |
| `start_pick` | yes | yes | yes |

### `commerce.general_ledger()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `auto_post_bill` | yes | yes | yes |
| `auto_post_bill_payment` | yes | yes | yes |
| `auto_post_credit_memo` | yes | yes | yes |
| `auto_post_inventory_cost` | yes | yes | yes |
| `auto_post_invoice` | yes | yes | yes |
| `auto_post_payment_received` | yes | yes | yes |
| `auto_post_write_off` | yes | yes | yes |
| `close_month` | yes | yes | yes |
| `close_period` | yes | yes | yes |
| `create_account` | yes | yes | yes |
| `create_accounts_batch` | yes | yes | yes |
| `create_journal_entry` | yes | yes | yes |
| `create_journal_entry_as` | yes | yes | yes |
| `create_period` | yes | yes | yes |
| `delete_account` | yes | yes | yes |
| `get_account` | yes | yes | yes |
| `get_account_balance` | yes | yes | yes |
| `get_account_by_number` | yes | yes | yes |
| `get_account_hierarchy` | yes | yes | yes |
| `get_account_transactions` | yes | yes | yes |
| `get_accounts_batch` | yes | yes | yes |
| `get_auto_posting_config` | yes | yes | yes |
| `get_balance_sheet` | yes | yes | yes |
| `get_current_period` | yes | yes | yes |
| `get_income_statement` | yes | yes | yes |
| `get_journal_entry` | yes | yes | yes |
| `get_journal_entry_by_number` | yes | yes | yes |
| `get_journal_entry_lines` | yes | yes | yes |
| `get_period` | yes | yes | yes |
| `get_period_for_date` | yes | yes | yes |
| `get_trial_balance` | yes | yes | yes |
| `initialize_chart_of_accounts` | yes | yes | yes |
| `list_accounts` | yes | yes | yes |
| `list_journal_entries` | yes | yes | yes |
| `list_periods` | yes | yes | yes |
| `lock_period` | yes | yes | yes |
| `open_period` | yes | yes | yes |
| `post_journal_entry` | yes | yes | yes |
| `reclose_period` | yes | yes | yes |
| `reopen_period` | yes | yes | yes |
| `revalue` | yes | yes | yes |
| `reverse_journal_entry` | yes | yes | yes |
| `run_period_close` | yes | yes | yes |
| `set_auto_posting_config` | yes | yes | yes |
| `update_account` | yes | yes | yes |
| `void_journal_entry` | yes | yes | yes |

### `commerce.gift_cards()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `charge` | yes | yes | yes |
| `create` | yes | yes | yes |
| `disable` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_code` | yes | yes | yes |
| `get_transactions` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `refund` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.inbound_shipments()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `cancel` | yes | yes | yes |
| `create` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `mark_arrived` | yes | yes | yes |
| `mark_in_transit` | yes | yes | yes |
| `receive_line` | yes | yes | yes |

### `commerce.integration_field_mappings()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `bulk_create` | yes | yes | yes |
| `bulk_delete` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `distinct_groups` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.integration_mappings()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `bulk_upsert` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `resolve` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.inventory()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `adjust` | yes | yes | yes |
| `adjust_at_location` | yes | yes | yes |
| `confirm_reservation` | yes | yes | yes |
| `create_item` | yes | yes | yes |
| `expire_reservations` | yes | yes | yes |
| `fulfill_order_stock` | yes | yes | yes |
| `get_item` | yes | yes | yes |
| `get_item_by_sku` | yes | yes | yes |
| `get_reorder_needed` | yes | yes | yes |
| `get_reservation` | yes | yes | yes |
| `get_stock` | yes | yes | yes |
| `get_transactions` | yes | yes | yes |
| `has_stock` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_reservations_by_reference` | yes | yes | yes |
| `release_reservation` | yes | yes | yes |
| `reserve` | yes | yes | yes |

### `commerce.invoices()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_item` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `customer_balance` | yes | yes | yes |
| `dispute` | yes | yes | yes |
| `for_customer` | yes | yes | yes |
| `for_order` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `get_items` | yes | yes | yes |
| `get_overdue` | yes | yes | yes |
| `list` | yes | yes | yes |
| `mark_viewed` | yes | yes | yes |
| `recalculate` | yes | yes | yes |
| `record_payment` | yes | yes | yes |
| `remove_item` | yes | yes | yes |
| `send` | yes | yes | yes |
| `update` | yes | yes | yes |
| `update_item` | yes | yes | yes |
| `void` | yes | yes | yes |
| `write_off` | yes | yes | yes |

### `commerce.kernel_audit()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `anchor_pq_finality_checkpoint_json` | yes | yes | yes |
| `anchor_pq_finality_checkpoint_record` | exempt | exempt | exempt |
| `checkpoint` | yes | yes | yes |
| `export_bundle` | yes | yes | yes |
| `list_pq_finality_checkpoints` | exempt | exempt | exempt |
| `list_pq_finality_checkpoints_json` | yes | yes | yes |
| `signed_checkpoint` | yes | yes | yes |
| `signed_checkpoint_ed25519_hex` | yes | yes | yes |
| `signed_checkpoint_hybrid_sha384` | exempt | exempt | exempt |
| `signed_checkpoint_hybrid_sha384_hex` | yes | yes | yes |
| `signed_checkpoint_mldsa87_sha384` | exempt | exempt | exempt |
| `signed_checkpoint_mldsa87_sha384_hex` | yes | yes | yes |
| `verify_chain` | yes | yes | yes |
| `verify_checkpoint` | yes | yes | yes |

### `commerce.lots()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_certificate` | yes | yes | yes |
| `adjust` | yes | yes | yes |
| `confirm_reservation` | yes | yes | yes |
| `consume` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `create_batch` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `delete_certificate` | yes | yes | yes |
| `expire_lots` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_active_lots` | yes | yes | yes |
| `get_available_lots_for_sku` | yes | yes | yes |
| `get_batch` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `get_certificates` | yes | yes | yes |
| `get_children` | yes | yes | yes |
| `get_expired_lots` | yes | yes | yes |
| `get_expiring_lots` | yes | yes | yes |
| `get_locations` | yes | yes | yes |
| `get_parents` | yes | yes | yes |
| `get_quantity_at_location` | yes | yes | yes |
| `get_quarantined` | yes | yes | yes |
| `get_transactions` | yes | yes | yes |
| `list` | yes | yes | yes |
| `merge` | yes | yes | yes |
| `quarantine` | yes | yes | yes |
| `release_expired_reservations` | yes | yes | yes |
| `release_quarantine` | yes | yes | yes |
| `release_reservation` | yes | yes | yes |
| `reserve` | yes | yes | yes |
| `split` | yes | yes | yes |
| `trace` | yes | yes | yes |
| `transfer` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.loyalty()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `adjust_points` | yes | yes | yes |
| `create_program` | yes | yes | yes |
| `create_reward` | yes | yes | yes |
| `delete_reward` | yes | yes | yes |
| `enroll` | yes | yes | yes |
| `get_account` | yes | yes | yes |
| `get_account_by_customer` | yes | yes | yes |
| `get_program` | yes | yes | yes |
| `get_reward` | yes | yes | yes |
| `get_transactions` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list_accounts` | yes | yes | yes |
| `list_programs` | yes | yes | yes |
| `list_rewards` | yes | yes | yes |

### `commerce.maintenance()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `backup_to` | yes | yes | yes |
| `export_all` | yes | yes | yes |
| `export_to_file` | yes | yes | yes |
| `export_to_file_with` | yes | yes | yes |
| `exportable_domains` | yes | yes | yes |
| `import_all` | yes | yes | yes |
| `import_from_file` | yes | yes | yes |
| `importable_domains` | yes | yes | yes |
| `restore_from` | yes | yes | yes |
| `supports_backup` | yes | yes | yes |

### `commerce.orders()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_item` | yes | yes | yes |
| `cancel` | yes | yes | yes |
| `cancel_with` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `create_from_cart` | yes | yes | yes |
| `create_from_cart_with_coupon` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `deliver` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_for_customer` | yes | yes | yes |
| `remove_item` | yes | yes | yes |
| `remove_item_with` | yes | yes | yes |
| `ship` | yes | yes | yes |
| `ship_lines` | yes | yes | yes |
| `update` | yes | yes | yes |
| `update_status` | yes | yes | yes |

### `commerce.outbox()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `claim_pending` | yes | yes | yes |
| `dead_letters` | yes | yes | yes |
| `deliver_batch_with_backoff` | exempt | exempt | exempt |
| `delivery_health` | yes | yes | yes |
| `mark_published` | yes | yes | yes |
| `mark_published_by` | yes | yes | yes |
| `pending` | yes | yes | yes |
| `record_failure` | yes | yes | yes |
| `record_failure_by` | yes | yes | yes |
| `redrive_dead_letter` | yes | yes | yes |

### `commerce.payment_obligations()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create` | yes | yes | yes |
| `dashboard` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `link_bill` | yes | yes | yes |
| `list` | yes | yes | yes |
| `record_payment` | yes | yes | yes |
| `set_status` | yes | yes | yes |

### `commerce.payments()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `authorize_interactive` | yes | yes | yes |
| `authorize_routed` | exempt | exempt | exempt |
| `authorize_with_provider` | exempt | exempt | exempt |
| `cancel` | yes | yes | yes |
| `capture` | — | — | — |
| `capture_routed` | yes | yes | yes |
| `capture_with_provider` | exempt | exempt | exempt |
| `complete_refund` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `create_payment_method` | yes | yes | yes |
| `create_refund` | yes | yes | yes |
| `delete_payment_method` | yes | yes | yes |
| `expire_unstarted_authorization` | yes | yes | yes |
| `fail_refund` | yes | yes | yes |
| `for_invoice` | yes | yes | yes |
| `for_order` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_external_id` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `get_payment_methods` | yes | yes | yes |
| `get_refund` | yes | yes | yes |
| `get_refunds` | yes | yes | yes |
| `list` | yes | yes | yes |
| `mark_completed` | yes | yes | yes |
| `mark_failed` | yes | yes | yes |
| `mark_processing` | yes | yes | yes |
| `open_captures_for_order` | yes | yes | yes |
| `reconcile_routed_authorization` | yes | yes | yes |
| `refund_routed` | yes | yes | yes |
| `refund_with_provider` | exempt | exempt | exempt |
| `refund_with_provider_idempotent` | — | — | — |
| `selected_processor` | yes | yes | yes |
| `set_default_payment_method` | yes | yes | yes |
| `update` | yes | yes | yes |
| `void_with_provider` | — | — | — |

### `commerce.prepayments()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `apply` | yes | yes | yes |
| `create` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_applications` | yes | yes | yes |
| `refund` | yes | yes | yes |
| `reverse_application` | yes | yes | yes |

### `commerce.price_levels()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `delete_entry` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_entries` | yes | yes | yes |
| `set_entry` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.price_schedules()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `delete_entry` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_entries` | yes | yes | yes |
| `resolve_price` | yes | yes | yes |
| `set_entry` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.print_stations()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `complete_job` | yes | yes | yes |
| `enqueue_job` | yes | yes | yes |
| `get_station` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list_jobs` | yes | yes | yes |
| `list_stations` | yes | yes | yes |
| `next_job` | yes | yes | yes |
| `pair` | yes | yes | yes |
| `revoke_station` | yes | yes | yes |

### `commerce.production_batches()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_work_orders` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `remove_work_order` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.products()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `activate` | yes | yes | yes |
| `add_variant` | yes | yes | yes |
| `archive` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `delete_variant` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_slug` | yes | yes | yes |
| `get_variant` | yes | yes | yes |
| `get_variant_by_sku` | yes | yes | yes |
| `get_variants` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_active` | yes | yes | yes |
| `search` | yes | yes | yes |
| `update` | yes | yes | yes |
| `update_variant` | yes | yes | yes |

### `commerce.promotions()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `activate` | yes | yes | yes |
| `add_condition` | yes | yes | yes |
| `apply` | yes | yes | yes |
| `create` | yes | yes | yes |
| `create_coupon` | yes | yes | yes |
| `deactivate` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_active` | yes | yes | yes |
| `get_by_code` | yes | yes | yes |
| `get_coupon` | yes | yes | yes |
| `get_coupon_by_code` | yes | yes | yes |
| `is_valid` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_coupons` | yes | yes | yes |
| `list_usage` | yes | yes | yes |
| `record_usage` | yes | yes | yes |
| `update` | yes | yes | yes |
| `validate_coupon` | yes | yes | yes |

### `commerce.purchase_orders()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `acknowledge` | yes | yes | yes |
| `add_item` | yes | yes | yes |
| `approve` | yes | yes | yes |
| `cancel` | yes | yes | yes |
| `complete` | yes | yes | yes |
| `count` | yes | yes | yes |
| `count_suppliers` | yes | yes | yes |
| `create` | yes | yes | yes |
| `create_supplier` | yes | yes | yes |
| `delete_supplier` | yes | yes | yes |
| `for_supplier` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `get_items` | yes | yes | yes |
| `get_supplier` | yes | yes | yes |
| `get_supplier_by_code` | yes | yes | yes |
| `hold` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_suppliers` | yes | yes | yes |
| `receive` | yes | yes | yes |
| `remove_item` | yes | yes | yes |
| `send` | yes | yes | yes |
| `submit` | yes | yes | yes |
| `update` | yes | yes | yes |
| `update_item` | yes | yes | yes |
| `update_supplier` | yes | yes | yes |

### `commerce.purgatory()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `ingest` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `map_line` | yes | yes | yes |
| `post` | yes | yes | yes |

### `commerce.quality()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `cancel_ncr` | yes | yes | yes |
| `close_ncr` | yes | yes | yes |
| `complete_inspection` | yes | yes | yes |
| `count_active_holds` | yes | yes | yes |
| `count_inspections` | yes | yes | yes |
| `count_ncrs` | yes | yes | yes |
| `create_defect_code` | yes | yes | yes |
| `create_hold` | yes | yes | yes |
| `create_inspection` | yes | yes | yes |
| `create_ncr` | yes | yes | yes |
| `deactivate_defect_code` | yes | yes | yes |
| `delete_inspection` | yes | yes | yes |
| `get_active_holds` | yes | yes | yes |
| `get_active_holds_for_lot` | yes | yes | yes |
| `get_active_holds_for_sku` | yes | yes | yes |
| `get_defect_code` | yes | yes | yes |
| `get_hold` | yes | yes | yes |
| `get_inspection` | yes | yes | yes |
| `get_inspection_by_number` | yes | yes | yes |
| `get_inspection_items` | yes | yes | yes |
| `get_ncr` | yes | yes | yes |
| `get_ncr_by_number` | yes | yes | yes |
| `get_open_ncrs` | yes | yes | yes |
| `get_pending_inspections` | yes | yes | yes |
| `list_defect_codes` | yes | yes | yes |
| `list_holds` | yes | yes | yes |
| `list_inspections` | yes | yes | yes |
| `list_ncrs` | yes | yes | yes |
| `record_inspection_result` | yes | yes | yes |
| `release_hold` | yes | yes | yes |
| `start_inspection` | yes | yes | yes |
| `update_inspection` | yes | yes | yes |
| `update_ncr` | yes | yes | yes |

### `commerce.receiving()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `assign_put_away` | yes | yes | yes |
| `cancel_put_away` | yes | yes | yes |
| `cancel_receipt` | yes | yes | yes |
| `complete_put_away` | yes | yes | yes |
| `complete_receiving` | yes | yes | yes |
| `count_put_aways` | yes | yes | yes |
| `count_receipts` | yes | yes | yes |
| `create_put_away` | yes | yes | yes |
| `create_receipt` | yes | yes | yes |
| `create_receipt_from_po` | yes | yes | yes |
| `create_receipts_batch` | yes | yes | yes |
| `delete_receipt` | yes | yes | yes |
| `get_pending_put_aways` | yes | yes | yes |
| `get_put_away` | yes | yes | yes |
| `get_receipt` | yes | yes | yes |
| `get_receipt_by_number` | yes | yes | yes |
| `get_receipt_items` | yes | yes | yes |
| `get_receipts_batch` | yes | yes | yes |
| `list_put_aways` | yes | yes | yes |
| `list_receipts` | yes | yes | yes |
| `receive_items` | yes | yes | yes |
| `start_put_away` | yes | yes | yes |
| `start_receiving` | yes | yes | yes |
| `update_receipt` | yes | yes | yes |

### `commerce.returns()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_tracking` | yes | yes | yes |
| `approve` | yes | yes | yes |
| `cancel` | yes | yes | yes |
| `complete` | yes | yes | yes |
| `complete_with_provider` | — | — | — |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `get` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_for_customer` | yes | yes | yes |
| `list_for_order` | yes | yes | yes |
| `list_pending` | yes | yes | yes |
| `mark_received` | yes | yes | yes |
| `reject` | yes | yes | yes |
| `set_item_disposition` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.revenue_recognition()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `cancel_contract` | — | — | — |
| `create_contract` | yes | yes | yes |
| `generate_schedule` | yes | yes | yes |
| `get_contract` | yes | yes | yes |
| `get_schedule` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list_contracts` | yes | yes | yes |
| `list_obligations` | yes | yes | yes |
| `recognize_milestone` | — | — | — |
| `recognize_period` | yes | yes | yes |
| `update_contract` | yes | yes | yes |

### `commerce.reviews()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_summary` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `mark_helpful` | yes | yes | yes |
| `mark_reported` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.search_config()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_active` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `set_active` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.segments()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_member` | yes | yes | yes |
| `count_members` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_member` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_members` | yes | yes | yes |
| `remove_member` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.serials()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `activate` | yes | yes | yes |
| `can_ship` | yes | yes | yes |
| `change_status` | yes | yes | yes |
| `confirm_reservation` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `create_batch` | yes | yes | yes |
| `create_bulk` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_available` | yes | yes | yes |
| `get_batch` | yes | yes | yes |
| `get_batch_by_serial` | yes | yes | yes |
| `get_by_serial` | yes | yes | yes |
| `get_for_customer` | yes | yes | yes |
| `get_for_lot` | yes | yes | yes |
| `get_history` | yes | yes | yes |
| `get_reservation` | yes | yes | yes |
| `is_available` | yes | yes | yes |
| `list` | yes | yes | yes |
| `lookup` | yes | yes | yes |
| `mark_returned` | yes | yes | yes |
| `mark_shipped` | yes | yes | yes |
| `mark_sold` | yes | yes | yes |
| `move_serial` | yes | yes | yes |
| `quarantine` | yes | yes | yes |
| `quarantine_for_lot` | yes | yes | yes |
| `release_expired_reservations` | yes | yes | yes |
| `release_quarantine` | yes | yes | yes |
| `release_quarantine_for_lot` | yes | yes | yes |
| `release_reservation` | yes | yes | yes |
| `reserve` | yes | yes | yes |
| `scrap` | yes | yes | yes |
| `transfer_ownership` | yes | yes | yes |
| `update` | yes | yes | yes |
| `validate` | yes | yes | yes |

### `commerce.shipments()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_event` | yes | yes | yes |
| `add_item` | yes | yes | yes |
| `add_item_with_version` | yes | yes | yes |
| `buy_label_with_provider` | exempt | exempt | exempt |
| `cancel` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `for_order` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `get_by_tracking` | yes | yes | yes |
| `get_events` | yes | yes | yes |
| `get_items` | yes | yes | yes |
| `hold` | yes | yes | yes |
| `list` | yes | yes | yes |
| `mark_delivered` | yes | yes | yes |
| `mark_failed` | yes | yes | yes |
| `mark_in_transit` | yes | yes | yes |
| `mark_out_for_delivery` | yes | yes | yes |
| `mark_processing` | yes | yes | yes |
| `mark_ready` | yes | yes | yes |
| `remove_item` | yes | yes | yes |
| `remove_item_with_version` | yes | yes | yes |
| `ship` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.shipping_zones()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `calculate_rates` | yes | yes | yes |
| `create` | yes | yes | yes |
| `create_method` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `delete_method` | yes | yes | yes |
| `find_matching_zones` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_method` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_methods` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.stock_snapshots()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `capture` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `inventory_aging` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `latest` | yes | yes | yes |
| `list` | yes | yes | yes |

### `commerce.store_credits()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `adjust` | yes | yes | yes |
| `apply` | yes | yes | yes |
| `create` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_transactions` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |

### `commerce.subscriptions()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `activate_plan` | yes | yes | yes |
| `archive_plan` | yes | yes | yes |
| `cancel` | yes | yes | yes |
| `change_plan` | — | — | — |
| `claim_due_for_billing` | yes | yes | yes |
| `create_billing_cycle` | yes | yes | yes |
| `create_claimed_billing_cycle` | yes | yes | yes |
| `create_plan` | yes | yes | yes |
| `enroll_paid_membership` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_active_customer_subscriptions` | yes | yes | yes |
| `get_active_plans` | yes | yes | yes |
| `get_billing_cycle` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `get_customer_subscriptions` | yes | yes | yes |
| `get_due_for_billing` | yes | yes | yes |
| `get_events` | yes | yes | yes |
| `get_plan` | yes | yes | yes |
| `get_plan_by_code` | yes | yes | yes |
| `get_trials_ending` | yes | yes | yes |
| `is_active` | yes | yes | yes |
| `is_in_trial` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_billing_cycles` | yes | yes | yes |
| `list_plans` | yes | yes | yes |
| `mark_cycle_failed` | yes | yes | yes |
| `mark_cycle_paid` | yes | yes | yes |
| `pause` | yes | yes | yes |
| `record_paid_renewal` | yes | yes | yes |
| `release_billing_claim` | yes | yes | yes |
| `resume` | yes | yes | yes |
| `run_billing_tick` | — | — | — |
| `run_billing_tick_at` | — | — | — |
| `skip_next_cycle` | yes | yes | yes |
| `subscribe` | yes | yes | yes |
| `update` | yes | yes | yes |
| `update_billing_cycle_status` | yes | yes | yes |
| `update_plan` | yes | yes | yes |

### `commerce.supplier_skus()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `bulk_upsert` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.tax()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `calculate` | yes | yes | yes |
| `calculate_for_item` | yes | yes | yes |
| `calculate_with_provider` | exempt | exempt | exempt |
| `commit_with_provider` | exempt | exempt | exempt |
| `create_exemption` | yes | yes | yes |
| `create_jurisdiction` | yes | yes | yes |
| `create_rate` | yes | yes | yes |
| `customer_is_exempt` | yes | yes | yes |
| `customer_is_exempt_on` | yes | yes | yes |
| `get_customer_exemptions` | yes | yes | yes |
| `get_effective_rate` | yes | yes | yes |
| `get_exemption` | yes | yes | yes |
| `get_jurisdiction` | yes | yes | yes |
| `get_jurisdiction_by_code` | yes | yes | yes |
| `get_rate` | yes | yes | yes |
| `get_rates_for_address` | yes | yes | yes |
| `get_settings` | yes | yes | yes |
| `is_enabled` | yes | yes | yes |
| `list_jurisdictions` | yes | yes | yes |
| `list_rates` | yes | yes | yes |
| `set_enabled` | yes | yes | yes |
| `update_settings` | yes | yes | yes |
| `verify_exemption` | yes | yes | yes |

### `commerce.topology_snapshots()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `capture` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `latest` | yes | yes | yes |
| `list` | yes | yes | yes |

### `commerce.transfer_orders()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `cancel` | yes | yes | yes |
| `complete_receiving` | yes | yes | yes |
| `create` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `receive_line` | yes | yes | yes |
| `ship` | yes | yes | yes |

### `commerce.units_of_measure()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `create_class` | yes | yes | yes |
| `create_rule` | yes | yes | yes |
| `create_uom` | yes | yes | yes |
| `delete_class` | yes | yes | yes |
| `delete_rule` | yes | yes | yes |
| `delete_uom` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list_classes` | yes | yes | yes |
| `list_rules` | yes | yes | yes |
| `list_uoms` | yes | yes | yes |
| `set_base_uom` | yes | yes | yes |

### `commerce.vector()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `clear` | yes | yes | yes |
| `clear_all` | yes | yes | yes |
| `embed` | yes | yes | yes |
| `index_customer` | yes | yes | yes |
| `index_customers` | yes | yes | yes |
| `index_inventory_item` | yes | yes | yes |
| `index_inventory_items` | yes | yes | yes |
| `index_order` | yes | yes | yes |
| `index_orders` | yes | yes | yes |
| `index_product` | yes | yes | yes |
| `index_products` | yes | yes | yes |
| `is_indexed` | yes | yes | yes |
| `search_customers` | yes | yes | yes |
| `search_inventory` | yes | yes | yes |
| `search_orders` | yes | yes | yes |
| `search_products` | yes | yes | yes |
| `search_products_by_embedding` | yes | yes | yes |
| `stats` | yes | yes | yes |
| `unindex_customer` | yes | yes | yes |
| `unindex_inventory_item` | yes | yes | yes |
| `unindex_order` | yes | yes | yes |
| `unindex_product` | yes | yes | yes |

### `commerce.vendor_credits()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `apply` | yes | yes | yes |
| `cancel` | yes | yes | yes |
| `create` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_applications` | yes | yes | yes |
| `reverse_application` | yes | yes | yes |

### `commerce.vendor_returns()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `cancel` | yes | yes | yes |
| `create` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `process` | yes | yes | yes |
| `submit` | yes | yes | yes |

### `commerce.warehouse()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `adjust_bin_level` | yes | yes | yes |
| `adjust_inventory` | yes | yes | yes |
| `cancel_cycle_count` | yes | yes | yes |
| `complete_cycle_count` | yes | yes | yes |
| `count_bins` | yes | yes | yes |
| `count_locations` | yes | yes | yes |
| `count_movements` | yes | yes | yes |
| `count_warehouses` | yes | yes | yes |
| `create_bin` | yes | yes | yes |
| `create_cycle_count` | yes | yes | yes |
| `create_location` | yes | yes | yes |
| `create_locations_batch` | yes | yes | yes |
| `create_warehouse` | yes | yes | yes |
| `create_zone` | yes | yes | yes |
| `delete_bin` | yes | yes | yes |
| `delete_location` | yes | yes | yes |
| `delete_warehouse` | yes | yes | yes |
| `delete_zone` | yes | yes | yes |
| `get_bin` | yes | yes | yes |
| `get_bin_by_code` | yes | yes | yes |
| `get_bin_levels` | yes | yes | yes |
| `get_bin_levels_for_sku` | yes | yes | yes |
| `get_cycle_count` | yes | yes | yes |
| `get_inventory_for_sku` | yes | yes | yes |
| `get_location` | yes | yes | yes |
| `get_location_by_code` | yes | yes | yes |
| `get_location_inventory` | yes | yes | yes |
| `get_locations_batch` | yes | yes | yes |
| `get_locations_for_warehouse` | yes | yes | yes |
| `get_movements` | yes | yes | yes |
| `get_pickable_locations` | yes | yes | yes |
| `get_receivable_locations` | yes | yes | yes |
| `get_total_available` | yes | yes | yes |
| `get_total_on_hand` | yes | yes | yes |
| `get_warehouse` | yes | yes | yes |
| `get_warehouse_by_code` | yes | yes | yes |
| `get_zone` | yes | yes | yes |
| `get_zones` | yes | yes | yes |
| `list_bins` | yes | yes | yes |
| `list_cycle_counts` | yes | yes | yes |
| `list_location_inventory` | yes | yes | yes |
| `list_locations` | yes | yes | yes |
| `list_warehouses` | yes | yes | yes |
| `move_between_bins` | yes | yes | yes |
| `move_inventory` | yes | yes | yes |
| `reconcile_bins` | yes | yes | yes |
| `record_cycle_counts` | yes | yes | yes |
| `start_cycle_count` | yes | yes | yes |
| `update_bin` | yes | yes | yes |
| `update_location` | yes | yes | yes |
| `update_warehouse` | yes | yes | yes |
| `update_zone` | yes | yes | yes |

### `commerce.warranties()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `approve_claim` | yes | yes | yes |
| `cancel_claim` | yes | yes | yes |
| `complete_claim` | yes | yes | yes |
| `count` | yes | yes | yes |
| `count_claims` | yes | yes | yes |
| `create` | yes | yes | yes |
| `create_claim` | yes | yes | yes |
| `deny_claim` | yes | yes | yes |
| `expire` | yes | yes | yes |
| `for_customer` | yes | yes | yes |
| `for_order` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `get_by_serial` | yes | yes | yes |
| `get_claim` | yes | yes | yes |
| `get_claim_by_number` | yes | yes | yes |
| `get_claims` | yes | yes | yes |
| `is_valid` | yes | yes | yes |
| `list` | yes | yes | yes |
| `list_claims` | yes | yes | yes |
| `transfer` | yes | yes | yes |
| `update` | yes | yes | yes |
| `update_claim` | yes | yes | yes |
| `void` | yes | yes | yes |

### `commerce.wishlists()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_item` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `get` | yes | yes | yes |
| `is_supported` | yes | yes | yes |
| `list` | yes | yes | yes |
| `remove_item` | yes | yes | yes |
| `update` | yes | yes | yes |

### `commerce.work_orders()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `add_material` | yes | yes | yes |
| `add_task` | yes | yes | yes |
| `cancel` | yes | yes | yes |
| `complete` | yes | yes | yes |
| `complete_task` | yes | yes | yes |
| `consume_material` | yes | yes | yes |
| `count` | yes | yes | yes |
| `create` | yes | yes | yes |
| `delete` | yes | yes | yes |
| `for_bom` | yes | yes | yes |
| `for_product` | yes | yes | yes |
| `get` | yes | yes | yes |
| `get_by_number` | yes | yes | yes |
| `get_materials` | yes | yes | yes |
| `get_tasks` | yes | yes | yes |
| `hold` | yes | yes | yes |
| `list` | yes | yes | yes |
| `remove_task` | yes | yes | yes |
| `resume` | yes | yes | yes |
| `start` | yes | yes | yes |
| `start_task` | yes | yes | yes |
| `update` | yes | yes | yes |
| `update_task` | yes | yes | yes |

### `commerce.x402()`

| Engine method | Node.js | Python | Go |
| --- | --- | --- | --- |
| `acknowledge_agent_message` | yes | yes | yes |
| `active_agents` | yes | yes | yes |
| `active_intent_for_cart` | yes | yes | yes |
| `adjust_credit_balance` | yes | yes | yes |
| `agents_by_trust_level` | yes | yes | yes |
| `cancel_intent` | yes | yes | yes |
| `charge_credit_terms` | yes | yes | yes |
| `confirm_delivery` | yes | yes | yes |
| `count_agents` | yes | yes | yes |
| `count_intents` | yes | yes | yes |
| `count_purchases` | yes | yes | yes |
| `count_quotes` | yes | yes | yes |
| `create_cart_payment` | yes | yes | yes |
| `create_credit_terms` | yes | yes | yes |
| `create_intent` | yes | yes | yes |
| `create_purchase` | yes | yes | yes |
| `create_quote` | yes | yes | yes |
| `credit_account` | yes | yes | yes |
| `debit_account` | yes | yes | yes |
| `delete_agent` | yes | yes | yes |
| `discover_agents` | yes | yes | yes |
| `expire_stale_intents` | yes | yes | yes |
| `fail_agent_message` | yes | yes | yes |
| `get_agent` | yes | yes | yes |
| `get_agent_by_wallet` | yes | yes | yes |
| `get_agent_message` | yes | yes | yes |
| `get_credit_account` | yes | yes | yes |
| `get_credit_balance` | yes | yes | yes |
| `get_credit_terms` | yes | yes | yes |
| `get_intent` | yes | yes | yes |
| `get_next_nonce` | yes | yes | yes |
| `get_or_create_credit_account` | yes | yes | yes |
| `get_purchase` | yes | yes | yes |
| `get_purchase_by_number` | yes | yes | yes |
| `get_quote` | yes | yes | yes |
| `get_quote_by_number` | yes | yes | yes |
| `has_valid_signature` | yes | yes | yes |
| `intents_by_status` | yes | yes | yes |
| `intents_for_cart` | yes | yes | yes |
| `intents_for_order` | yes | yes | yes |
| `is_ready_for_settlement` | yes | yes | yes |
| `link_purchase_to_order` | yes | yes | yes |
| `list_agent_messages` | yes | yes | yes |
| `list_agents` | yes | yes | yes |
| `list_credit_terms` | yes | yes | yes |
| `list_credit_terms_entries` | yes | yes | yes |
| `list_credit_transactions` | yes | yes | yes |
| `list_intents` | yes | yes | yes |
| `list_purchases` | yes | yes | yes |
| `list_quotes` | yes | yes | yes |
| `mark_batched` | yes | yes | yes |
| `mark_expired` | yes | yes | yes |
| `mark_failed` | yes | yes | yes |
| `mark_sequenced` | yes | yes | yes |
| `mark_settled` | yes | yes | yes |
| `pending_intents` | yes | yes | yes |
| `reactivate_agent` | yes | yes | yes |
| `record_credit_terms_payment` | yes | yes | yes |
| `register_agent` | yes | yes | yes |
| `send_agent_message` | yes | yes | yes |
| `settled_intents` | yes | yes | yes |
| `sign_intent` | yes | yes | yes |
| `signed_intents` | yes | yes | yes |
| `suspend_agent` | yes | yes | yes |
| `update_agent` | yes | yes | yes |
| `update_purchase_status` | yes | yes | yes |
| `update_quote_status` | yes | yes | yes |
| `verified_agents` | yes | yes | yes |
| `verify_agent` | yes | yes | yes |
