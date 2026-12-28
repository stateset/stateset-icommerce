//! Source lint: every mutating write path must emit its outbox fact inside the
//! same transaction as the mutation.
//!
//! Text/filesystem based (no `sqlite` feature, no live database) so it always
//! runs under a plain `cargo test -p stateset-db --test outbox_emission_parity`,
//! exactly like `backend_transaction_parity.rs` and `money_sql_lint.rs`.
//!
//! # Why
//!
//! A mutation that commits without its event silently desynchronises the local
//! store from the replicated log. That is invisible: the write succeeds, the
//! read-back is correct, and only a peer notices — much later, if ever. The
//! previous mechanism (`cli/src/sync/capture.js`) made a miss cost a
//! `console.warn`, so misses accumulated.
//!
//! # The rule
//!
//! A method is a **mutating write path** when its body contains an
//! `INSERT INTO`, `UPDATE` or `DELETE FROM` against a domain table. Every such
//! method must, in the same `with_immediate_transaction` / `begin_immediate`
//! block, call `append_kernel_event_tx` or `record_outbox_fact`.
//!
//! # Known blind spots (see task-1-report.md for detail)
//!
//! - Splitting is done at top-level `fn` line boundaries. A `fn` nested inside
//!   another function's body (a local closure-like helper, rare in this crate)
//!   would prematurely close the outer method and start a new one, which can
//!   misattribute a violation. None were observed in `src/sqlite/*.rs` at the
//!   time this lint was written, but this is a real limitation, not a
//!   theoretical one, and any future nested `fn` should be checked by hand.
//! - `mutates()` is a substring match on `"INSERT INTO"` / `"UPDATE "` /
//!   `"DELETE FROM"` against comment-filtered code. A string literal
//!   containing one of these phrases would still false-positive as a
//!   mutation — the filter only removes `//`-prefixed lines, not embedded
//!   string contents. None were observed in this crate's `src/sqlite/*.rs`.
//! - `emits()` only checks for the two known emitter call names anywhere in
//!   the method body — it does not verify the call happens inside the same
//!   transaction as the mutating statement (a `with_immediate_transaction`
//!   block above/below a raw connection write, say). A method could call an
//!   emitter incidentally elsewhere in its body and pass this lint without
//!   satisfying the atomicity requirement in the module doc comment above.
//!   Verifying that requires understanding transaction boundaries, which is
//!   out of scope for a text lint; later tasks that wire emission into the
//!   transactional helpers close this gap structurally instead.
//! - `strip_test_module()` assumes a file's only column-0 `#[cfg(test)]` is
//!   its single, trailing test module (see that function's doc comment for
//!   the two counterexamples found and fixed in fix round 1).
//! - The `(file, method)` backlog key is not unique — the same method name
//!   recurs across `impl` blocks or trait impls in one file.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Methods that mutate but must not emit, with the reason. Adding an entry is
/// a visible diff and needs a justification a reviewer can check.
const SAFE_EXCEPTIONS: &[(&str, &str, &str)] = &[
    ("kernel_outbox.rs", "*", "the outbox itself: emitting would recurse"),
    (
        "customers.rs",
        "sync_default_flags",
        "derived address flags: add/update/delete/default-address operations emit their own fact in the same transaction; anonymize emits its bulk removal fact",
    ),
    (
        "customers.rs",
        "set_default_pointer_tx",
        "derived customer pointers: add/update/default-address callers emit their own fact in the same transaction",
    ),
    (
        "customers.rs",
        "clear_pointers_to_tx",
        "derived customer pointers: update/delete-address callers emit their own fact in the same transaction",
    ),
    (
        "http_idempotency.rs",
        "*",
        "the HTTP response cache (`get` lazy expiry cleanup, `put` claim, `complete`, `purge_expired`) is infrastructure state replayed locally; it is not a commerce fact",
    ),
    (
        "shipments.rs",
        "add_item_with_version_tx",
        "the method emits the item fact through `record_item_change_tx` in the same transaction; the helper owns the shared emission for both versioned and unversioned entry points",
    ),
    (
        "shipments.rs",
        "remove_item_with_version_tx",
        "the method emits the item fact through `record_item_change_tx` in the same transaction; the helper owns the shared emission for both versioned and unversioned entry points",
    ),
    (
        "subscriptions.rs",
        "create_plan_item_with_conn",
        "a plan line is part of the plan's definition, not a fact of its own: \
         the only caller is `create_plan`, in its transaction, and one event \
         per line would multiply one domain action into N",
    ),
    (
        "subscriptions.rs",
        "create_subscription_item_with_conn",
        "the domain fact is `subscription.created`, which `create_subscription` \
         emits through `record_event_with_conn` in the same transaction; the \
         items are that subscription's lines",
    ),
    (
        "subscriptions.rs",
        "activate_if_trial_elapsed_with_tx",
        "the activation fact is `subscription.activated`, emitted by \
         `record_event_with_conn` in this same transaction three lines below \
         the UPDATE; emitting again would duplicate it",
    ),
    (
        "accounts_payable.rs",
        "recalculate_bill_with_conn",
        "bill subtotal/tax/total/amount_paid/amount_due are derived by summing \
         `ap_bill_items` and unvoided allocations; the facts are the line and \
         the payment that moved, which their own write paths emit",
    ),
    (
        "invoices.rs",
        "recalculate_with_conn",
        "invoice subtotal/total/balance_due are derived by summing \
         `invoice_items` against the stored discount, tax, shipping and \
         amount_paid; the fact is whichever line or payment changed",
    ),
    (
        "general_ledger.rs",
        "update_account_balance_with_conn",
        "an account balance is derived from its postings: the fact is the \
         journal entry that posted, and a balance event per posted line would \
         restate it without adding anything a peer can act on",
    ),
    (
        "credit.rs",
        "recalculate_available_credit_with_conn",
        "`available_credit` is a derived column (limit - balance - holds), not \
         an independent fact: every caller emits the domain fact for the limit, \
         balance, or hold move that made this recompute necessary in the same \
         transaction",
    ),
    (
        "credit.rs",
        "adjust_credit_limit_with_conn",
        "the limit move is already recorded as a `credit_account.transaction_recorded` \
         ledger row (transaction_type `limit_change`, amount = the delta, notes \
         = the reason) by `insert_transaction_with_conn` in this same \
         transaction",
    ),
    (
        "credit.rs",
        "charge_credit_in_tx",
        "emits `credit_account.transaction_recorded` (transaction_type `charge`) \
         via `insert_transaction_with_conn` and `credit_reservation.released` via \
         `release_reservation_with_conn` in this same transaction",
    ),
    (
        "credit.rs",
        "apply_payment_in_tx",
        "emits `credit_account.transaction_recorded` (transaction_type `payment`) \
         via `insert_transaction_with_conn` in this same transaction",
    ),
    (
        "subscriptions.rs",
        "advance_subscription_after_paid_cycle_with_tx",
        "the fact is `subscription.renewed`, emitted by `record_event_with_conn` \
         in this same transaction and carrying the cycle number and the new \
         billing date; moving the clock is the subscription's own bookkeeping",
    ),
    (
        "subscriptions.rs",
        "insert_subscription_tx",
        "emits via `record_event_with_conn` (`subscription.created`) in the \
         same transaction; a second emission here would duplicate it",
    ),
    (
        "subscriptions.rs",
        "renew_membership_tx",
        "emits via `record_event_with_conn` (`subscription.renewed`) in the \
         same transaction; a second emission here would duplicate it",
    ),
    (
        "subscriptions.rs",
        "pause_subscription_tx",
        "emits via `record_event_with_conn` (`subscription.paused`) in the \
         same transaction; a second emission here would duplicate it",
    ),
    (
        "subscriptions.rs",
        "resume_subscription_tx",
        "emits via `record_event_with_conn` (`subscription.resumed`) in the \
         same transaction; a second emission here would duplicate it",
    ),
    (
        "subscriptions.rs",
        "cancel_subscription_tx",
        "emits via `record_event_with_conn` (`subscription.cancelled`) in the \
         same transaction; a second emission here would duplicate it",
    ),
    (
        "subscriptions.rs",
        "skip_billing_cycle_tx",
        "emits via `record_event_with_conn` (`subscription.skipped`) in the \
         same transaction; a second emission here would duplicate it",
    ),
    (
        "payments.rs",
        "complete_refund_tx",
        "shared transactional refund-completion helper called exclusively by \
         `SqlitePaymentRepository::complete_refund` and `SqliteKernelExecutor::execute_complete_refund`, \
         each of which appends `payments.refund_completed.v1` in the same transaction",
    ),
    (
        "payments.rs",
        "capture_tx",
        "shared transactional payment-capture helper called exclusively by \
         `SqlitePaymentRepository::capture` (and `mark_completed`) and `SqliteKernelExecutor::execute_complete_payment`, \
         each of which appends `payments.completed.v1` in the same transaction",
    ),
    (
        "shipments.rs",
        "create_shipment_tx",
        "transactional shipment-creation helper called exclusively by \
         `SqliteKernelExecutor::execute_create_shipment`, which appends \
         `shipments.created.v1` and seals the governed receipt in the same transaction",
    ),
    (
        "returns.rs",
        "serial_hop",
        "serial status and history transition helper called exclusively inside \
         `set_item_disposition`'s single transaction, which records `return_item.dispositioned`",
    ),
    (
        "returns.rs",
        "apply_lot_restore_tx",
        "lot restoration helper called exclusively inside `set_item_disposition`'s \
         single transaction, which records `return_item.dispositioned`",
    ),
    (
        "inventory.rs",
        "apply_allocation_delta_in_tx",
        "balance-allocation bookkeeping helper called exclusively inside \
         `expire_reservation_in_tx` and `release_reservation_in_tx`, each of which \
         appends its reservation lifecycle outbox event in the same transaction",
    ),
    (
        "orders.rs",
        "add_item",
        "emits `orders.item_added.v1` via `append_line_event_tx` in the same \
         transaction as the item insert and total recomputation",
    ),
    (
        "orders.rs",
        "remove_item_with",
        "emits `orders.item_removed.v1` via `append_line_event_tx` in the same \
         transaction as the item delete, stock release and capture-coverage guard",
    ),
    (
        "orders.rs",
        "update_order_total",
        "order total_amount is derived by summing `order_items` against tax, \
         shipping and discount; callers (`add_item` / `remove_item_with`) emit \
         the line fact carrying the recomputed total in the same transaction",
    ),
    (
        "carts.rs",
        "update_cart_totals",
        "cart subtotal/tax/discount/grand_total are derived from cart lines and \
         cart inputs; every mutating caller emits its domain fact carrying the \
         recomputed totals in the same transaction",
    ),
    (
        "carts.rs",
        "add_item_internal",
        "internal line-insert helper called exclusively inside `create_in_tx` \
         and `add_item_in_tx`; callers emit `carts.created.v1` / `carts.item_added.v1` \
         in the same transaction",
    ),
    (
        "carts.rs",
        "create_in_tx",
        "shared transactional helper called exclusively by `SqliteCartRepository::create`, \
         `SqliteCartRepository::create_batch_atomic`, and `SqliteKernelExecutor::execute_create_cart`, \
         each of which emits `carts.created.v1` in the same transaction",
    ),
    (
        "carts.rs",
        "set_shipping_address_in_tx",
        "shared transactional helper called exclusively by `SqliteCartRepository::set_shipping_address` \
         and `SqliteKernelExecutor::execute_set_cart_shipping_address`, each of which emits \
         `carts.shipping_address_set.v1` in the same transaction",
    ),
    (
        "carts.rs",
        "set_payment_in_tx",
        "shared transactional helper called exclusively by `SqliteCartRepository::set_payment` \
         and `SqliteKernelExecutor::execute_set_cart_payment_method`, each of which emits \
         `carts.payment_method_set.v1` in the same transaction",
    ),
    (
        "carts.rs",
        "apply_discount_in_tx",
        "shared transactional helper called exclusively by `SqliteCartRepository::apply_discount` \
         and `SqliteKernelExecutor::execute_apply_cart_coupon`, each of which emits \
         `carts.coupon_applied.v1` in the same transaction",
    ),
    (
        "carts.rs",
        "set_tax_in_tx",
        "shared transactional helper called exclusively by `SqliteCartRepository::set_tax` \
         and `SqliteKernelExecutor::execute_calculate_cart_tax`, each of which emits its \
         tax fact in the same transaction",
    ),
    (
        "fixed_assets.rs",
        "auto_post_depreciation_entry_on_date_with_conn",
        "called exclusively inside `post_depreciation` and `post_usage_depreciation`'s single transaction, \
         which emits `fixed_asset.depreciation_posted`, while this helper posts the GL \
         journal entry (`ledger.journal_entry_posted.v1`) via `create_posted_entry_with_conn`",
    ),
    (
        "asset_posting.rs",
        "revise",
        "schedule-revision bookkeeping helper called exclusively inside \
         `fixed_assets::{update,transition}`'s single transaction, which emits \
         `fixed_asset.updated` / `fixed_asset.status_changed`",
    ),
    (
        "ap_settlement.rs",
        "apply",
        "shared supplier-settlement balance sync helper called exclusively inside \
         `prepayments::{apply,reverse_application}` and `vendor_credits::{apply,reverse_application}`'s \
         single transactions, each of which emits its application/reversal fact",
    ),
    (
        "ledger_fx.rs",
        "prepare",
        "freezes document exchange rates strictly inside `SqliteGeneralLedgerRepository::create_journal_entry` \
         / `create_posted_entry_with_conn`'s single transaction, which emits the journal-entry fact",
    ),
    (
        "ledger_source.rs",
        "link",
        "backlinks `gl_journal_entry_id` onto AR write-offs / credit memos strictly inside \
         `SqliteGeneralLedgerRepository`'s posting transaction, which emits `ledger.journal_entry_posted.v1`",
    ),
    (
        "kernel_executor.rs",
        "enforce_budget_tx",
        "budget-enforcement helper called strictly inside governed command apply transactions \
         (`execute_checkout_cart`, `execute_create_payment`, etc.) that already append their \
         governed outbox event and seal the receipt chain in the same transaction",
    ),
    (
        "kernel_executor/fulfillment_inventory.rs",
        "execute_reserve_inventory",
        "delegates reservation creation to `SqliteInventoryRepository::reserve_in_tx` (which \
         appends `inventory.reserved.v1` inside the same transaction), then enriches that \
         outbox row with `command_id` and seals the governed receipt",
    ),
    (
        "kernel_executor/fulfillment_inventory.rs",
        "execute_inventory_lifecycle",
        "delegates lifecycle mutation to `SqliteInventoryRepository::{confirm_reservation_*, \
         release_reservation_in_tx}` (which appends the inventory lifecycle outbox event inside \
         the same transaction), then enriches that outbox row with `command_id` and seals the receipt",
    ),
    (
        "x402_credits.rs",
        "insert_account_if_missing",
        "private account-initialization helper called strictly inside `adjust_balance`'s \
         single `BEGIN IMMEDIATE` transaction, which emits `x402_credit.adjusted`",
    ),
    (
        "purchase_orders.rs",
        "recalculate_totals_with_conn",
        "purchase-order subtotal and total are derived by summing `purchase_order_items` \
         against header tax, shipping, and discount; every mutating caller (`create`, `update`, \
         `add_item`, `update_item`, `remove_item`, `create_batch_atomic`, `update_batch_atomic`) \
         emits its domain fact carrying the recomputed total in the same transaction",
    ),
    (
        "receiving.rs",
        "update_receipt_totals_tx",
        "receipt header `expected_quantity` and `received_quantity` are derived by summing \
         `receipt_items`; called strictly inside `receive_items_tx`'s transaction, which \
         emits `receipt.items_received` with the updated totals",
    ),
    (
        "backorder.rs",
        "release_open_allocations_in_tx",
        "releases backing inventory reservations and marks open allocations released strictly \
         inside `cancel_backorder`, `cancel_backorders_for_order_in_tx`, \
         `cancel_backorders_for_order_line_in_tx`, and `fulfill_backorder`'s transactions, \
         each of which emits its backorder domain fact",
    ),
    (
        "backorder.rs",
        "settle_backorder_allocation_status_in_tx",
        "derived backorder status rollback (`allocated` -> `pending`) when no open allocations \
         remain; called strictly inside `release_allocation`, `confirm_allocation`, and \
         `expire_allocations`'s transactions, each of which emits its allocation fact",
    ),
    (
        "backorder.rs",
        "consume_stock_for_fulfilment_in_tx",
        "consumes open allocations and available stock strictly inside `fulfill_backorder`'s \
         single transaction, which emits `backorder.fulfilled`",
    ),
    (
        "backorder_receipt.rs",
        "consume",
        "consumes PO-sourced receipt stock strictly inside `backorder::fulfill_backorder`'s \
         single transaction, which emits `backorder.fulfilled`",
    ),
    (
        "bom_integrity.rs",
        "prepare_update",
        "retires superseded active BOM revisions strictly inside `bom::update_batch_atomic`'s \
         single transaction, which emits `bom.updated`",
    ),
    (
        "production_batch_members.rs",
        "add",
        "inserts batch work-order membership rows strictly inside `production_batches::{create, \
         add_work_orders}`'s transactions, which emit `production_batch.{created,work_orders_added}`",
    ),
    (
        "production_batch_members.rs",
        "sync",
        "recomputes derived production-batch status from member work orders strictly inside \
         `production_batches`'s transactions, each of which emits its domain fact",
    ),
    (
        "production_batch_members.rs",
        "update_status",
        "applies derived batch status transitions strictly inside `production_batches::update`'s \
         transaction, which emits `production_batch.updated`",
    ),
    (
        "work_order_stock.rs",
        "save_stock",
        "persists work-order stock routing columns strictly inside `work_order_stock::{create, \
         update}`'s transactions, which emit `work_order.{created,updated}`",
    ),
    (
        "work_order_stock.rs",
        "reserve",
        "reserves component inventory and links reservation IDs strictly inside \
         `work_order_stock::transition`'s transaction, which emits `work_order.status_changed`",
    ),
    (
        "work_order_stock.rs",
        "consume",
        "consumes reserved component inventory strictly inside `work_order_stock::{complete, \
         consume_material}`'s transactions, which emit `work_order.completed` / \
         `work_order_material.consumed`",
    ),
    (
        "lots.rs",
        "record_transaction",
        "appends a `lot_transactions` ledger row strictly inside the containing lot mutation \
         transaction (`adjust`, `consume`, `reserve`, `confirm_reservation`, `transfer`, \
         `split`, `merge`, `quarantine_lot_on`, `release_quarantine_on`, `release_reservation_on`), \
         each of which emits its lot domain fact",
    ),
    (
        "lots.rs",
        "record_genealogy_on",
        "inserts parent->child `lot_genealogy` edges strictly inside `lots::{split, merge}`'s \
         transactions, which emit `lot.{split,merged}`",
    ),
    (
        "stock_lot.rs",
        "record_hold",
        "updates physical lot hold ownership in `lot_stock_holds` strictly inside \
         `stock_lot::{allocate, finish_hold}`, which run inside `lots`'s emitting transactions",
    ),
    (
        "serials.rs",
        "record_history",
        "appends a `serial_history` ledger row strictly inside the containing serial mutation \
         transaction, each of which emits its serial domain fact",
    ),
    (
        "serials.rs",
        "close_open_reservations",
        "closes open `serial_reservations` rows when a serial leaves `reserved` status; called \
         strictly inside `write_transition` and `reserve`'s emitting transactions",
    ),
    (
        "receipt_serials.rs",
        "register",
        "registers received serial numbers strictly inside `receiving::receive_items_tx`'s \
         transaction, which emits `receipt.items_received`",
    ),
    (
        "receipt_serials.rs",
        "place",
        "assigns put-away locations to received serial numbers strictly inside \
         `receiving::complete_put_away`'s transaction, which emits `put_away.completed`",
    ),
    (
        "stock_cost.rs",
        "*",
        "internal transactional costing sub-ledger (`change`, `post`, `relabel`, `revalue`); \
         called exclusively inside emitting parent transactions (`stock_move::post_inner`, \
         `stock_lot::{split,merge}`, and `cost_accounting::apply_adjustment`)",
    ),
    (
        "stock_custody.rs",
        "*",
        "internal physical custody posting helpers (`pick`, `ship`) called exclusively inside \
         `fulfillment::{complete_pick,complete_ship}`'s emitting transactions",
    ),
    (
        "stock_move.rs",
        "*",
        "internal unified shelf/bin/warehouse/lot posting path (`bin_for_location`, `hold`, \
         `location_for_bin`, `lot_effect`, `post_from_slices`, `post_inner`, `role_location`, \
         `shelf_delta`, `warehouse_delta`); asserts `!conn.is_autocommit()` and is called \
         exclusively inside emitting parent domain transactions",
    ),
    (
        "stock_placement.rs",
        "*",
        "internal physical placement projection helpers (`baseline`, `ensure_warehouse`) called \
         exclusively inside emitting inventory, returns, and lot transactions",
    ),
    (
        "stock_reservation.rs",
        "*",
        "internal physical reservation allocation helpers (`allocate`, `consume`, `release`, \
         `split`) called exclusively inside emitting `inventory` transactions",
    ),
    (
        "accounts_payable.rs",
        "release_payment_allocations_tx",
        "internal helper called exclusively inside `void_payment_tx` and `fail_payment_tx`, \
         each of which emits its AP payment lifecycle outbox fact in the same transaction",
    ),
    (
        "receiving.rs",
        "allocate_landed_costs_tx",
        "internal landed-cost allocation helper called exclusively inside `create_receipt_tx` \
         and `update_receipt_tx`, each of which emits its receipt outbox fact in the same transaction",
    ),
    (
        "returns.rs",
        "settle_refund_tx",
        "internal completion settlement helper called exclusively inside `apply_update_inner_tx`; \
         payment refunds and store credits emit their own facts and the caller appends `returns.updated.v1`",
    ),
    (
        "returns.rs",
        "apply_update_inner_tx",
        "shared transactional return-update helper called exclusively by `apply_update_tx` \
         and `SqliteKernelExecutor::execute_transition_return`, each of which appends `returns.updated.v1` in the same transaction",
    ),
];

/// Mutating write paths that do not yet emit. **Drained to zero across the
/// entire engine**: any new mutating write path in `src/sqlite/*.rs` must emit
/// an outbox fact inside its transaction (or be justified in `SAFE_EXCEPTIONS`).
const OUTBOX_EMISSION_BACKLOG: &[(&str, &str)] = &[];

/// Drop a whole-file test fixture or the trailing `#[cfg(test)]` module.
/// A leading inner attribute gates the entire file out of production builds.
///
/// Every `src/sqlite/*.rs` file in this crate puts its `#[cfg(test)] mod
/// tests { ... }` block as a single trailing module at column 0. Without
/// this cut, the `fn`-boundary splitter below treats test helpers
/// (`seed_inventory`, `seed_customer`, ...) and `#[test]` functions that
/// build fixtures with raw `INSERT INTO` calls as if they were production
/// write paths, which would flood the backlog with fixture code that was
/// never meant to emit an outbox fact.
///
/// The split is anchored to `"\n#[cfg(test)]"` (column 0), matching
/// `backend_transaction_parity.rs`'s `methods()`, precisely so an
/// *indented* `#[cfg(test)]` on a test-only helper that lives ahead of the
/// real trailing module — e.g. `carts.rs`'s `checkout_money_in_tx` at
/// column >0 — does not truncate early. An unanchored `source.find(...)`
/// match here previously discarded 759 lines of production code in
/// `carts.rs` (14 methods, including `complete_checkout_with_policy_in_tx`,
/// which mutates `orders`/`carts` without emitting) and 427 lines in
/// `mod.rs` (a mid-file `mod unique_constraint_mapping_tests`). If a file
/// ever grows a second, non-trailing, column-0 `#[cfg(test)]` module, this
/// truncates too much and silently drops real production code from the
/// scan — there is no structural guard against that here, only the
/// convention that trailing test modules are the only column-0 occurrence.
fn strip_test_module(source: &str) -> &str {
    if source.lines().next() == Some("#![cfg(test)]") {
        return "";
    }
    source.split_once("\n#[cfg(test)]").map_or(source, |(head, _)| head)
}

#[test]
fn test_only_file_attribute_does_not_hide_production_code() {
    assert_eq!(strip_test_module("#![cfg(test)]\nfn seed() { UPDATE fixtures }"), "");
    let production = "fn write() { UPDATE orders }";
    assert_eq!(strip_test_module(production), production);
    assert_eq!(
        strip_test_module("fn write() { UPDATE orders }\n#[cfg(test)]\nmod tests {}"),
        production
    );
    // An attribute-looking string in a production function is not a file guard.
    let literal = "fn write() { let text = \"#![cfg(test)]\"; UPDATE orders }";
    assert_eq!(strip_test_module(literal), literal);
}

fn collect_rs_sources(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).expect("read src/sqlite") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_rs_sources(root, &path, out);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .expect("relative path under src/sqlite")
            .to_string_lossy()
            .replace('\\', "/");
        let full = fs::read_to_string(&path).expect("read source");
        let production = strip_test_module(&full).to_string();
        out.push((rel, production));
    }
}

fn sqlite_sources() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sqlite");
    let mut out = Vec::new();
    collect_rs_sources(&dir, &dir, &mut out);
    out.sort();
    out
}

/// The function name declared on this line, if it declares one.
///
/// Strips any combination of visibility/qualifier prefixes before `fn `,
/// the same generic approach `backend_transaction_parity.rs::declared_fn`
/// uses — not a fixed list of 5 forms. A fixed list
/// (`pub fn `/`fn `/`pub(crate) fn `/`pub async fn `/`async fn `) misses
/// `pub const fn`, `pub(crate) const fn`, `const fn` and `pub(super) fn`,
/// all of which occur in `src/sqlite/*.rs`; a method declared with one of
/// those forms would never open a new method here, so its body — and any
/// mutation or emission in it — silently merges into whichever method
/// happened to precede it in the file.
fn declared_fn(line: &str) -> Option<&str> {
    let mut rest = line.trim_start();
    loop {
        let stripped = ["pub(crate) ", "pub(super) ", "pub ", "async ", "const ", "unsafe "]
            .iter()
            .find_map(|prefix| rest.strip_prefix(prefix));
        match stripped {
            Some(next) => rest = next,
            None => break,
        }
    }
    let rest = rest.strip_prefix("fn ")?;
    let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_')?;
    (end > 0).then(|| &rest[..end])
}

/// Split a source file into `(method_name, code)` pairs at `fn` boundaries.
///
/// `code` excludes lines whose trimmed start is `//`, matching
/// `backend_transaction_parity.rs::methods()`'s comment filter. Without it,
/// `methods()` runs each method's body to the line *before* the next `fn`,
/// which includes the next method's leading doc comment; `mutates()` then
/// matches English prose like "the UPDATE is additionally guarded" as if it
/// were a SQL statement.
fn methods(source: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut current: Option<(String, String)> = None;

    for line in source.lines() {
        if let Some(name) = declared_fn(line) {
            if let Some(finished) = current.take() {
                out.push(finished);
            }
            current = Some((name.to_string(), String::new()));
        } else if let Some((_, code)) = current.as_mut()
            && !line.trim_start().starts_with("//")
        {
            code.push_str(line);
            code.push('\n');
        }
    }
    if let Some(finished) = current {
        out.push(finished);
    }
    out
}

fn mutates(body: &str) -> bool {
    body.contains("INSERT INTO") || body.contains("UPDATE ") || body.contains("DELETE FROM")
}

fn emits(body: &str) -> bool {
    body.contains("append_kernel_event_tx") || body.contains("record_outbox_fact")
}

fn exempt(file: &str, method: &str) -> bool {
    SAFE_EXCEPTIONS.iter().any(|(f, m, _)| *f == file && (*m == "*" || *m == method))
}

/// An exception is honest only while the method it names still mutates without
/// emitting. When a refactor moves the SQL into a helper, the old entry stops
/// describing anything and the helper fails the gate below with no exception
/// of its own; this test names the entries to move.
#[test]
fn every_safe_exception_still_names_a_mutating_method_that_does_not_emit() {
    let sources = sqlite_sources();
    let stale: Vec<(&str, &str)> = SAFE_EXCEPTIONS
        .iter()
        .filter(|(file, method, _)| {
            !sources.iter().filter(|(name, _)| name == file).any(|(_, source)| {
                methods(source).iter().any(|(name, body)| {
                    (*method == "*" || name == method) && mutates(body) && !emits(body)
                })
            })
        })
        .map(|(file, method, _)| (*file, *method))
        .collect();
    assert!(
        stale.is_empty(),
        "these SAFE_EXCEPTIONS entries no longer name a mutating method that skips emission; \
         remove each one, or move it to the helper that now holds the SQL:\n{stale:#?}"
    );
}

#[test]
fn every_mutating_write_path_emits_an_outbox_fact() {
    let backlog: BTreeSet<(&str, &str)> = OUTBOX_EMISSION_BACKLOG.iter().copied().collect();
    let mut violations: Vec<(String, String)> = Vec::new();
    let mut stale_backlog: Vec<(&str, &str)> = Vec::new();

    for (file, source) in sqlite_sources() {
        for (method, body) in methods(&source) {
            if exempt(&file, &method) || !mutates(&body) {
                continue;
            }
            let tracked = backlog.contains(&(file.as_str(), method.as_str()));
            match (emits(&body), tracked) {
                (false, false) => violations.push((file.clone(), method.clone())),
                (true, true) => {
                    // Fixed but still listed: the backlog must shrink honestly.
                    stale_backlog.push((
                        OUTBOX_EMISSION_BACKLOG
                            .iter()
                            .find(|(f, m)| *f == file && *m == method)
                            .map(|(f, _)| *f)
                            .unwrap_or_default(),
                        OUTBOX_EMISSION_BACKLOG
                            .iter()
                            .find(|(f, m)| *f == file && *m == method)
                            .map(|(_, m)| *m)
                            .unwrap_or_default(),
                    ));
                }
                _ => {}
            }
        }
    }

    assert!(
        violations.is_empty(),
        "these mutating write paths commit without emitting an outbox fact, and \
         are not tracked in OUTBOX_EMISSION_BACKLOG:\n{}",
        violations
            .iter()
            .map(|(f, m)| format!("    (\"{f}\", \"{m}\"),"))
            .collect::<Vec<_>>()
            .join("\n")
    );

    assert!(
        stale_backlog.is_empty(),
        "these entries now emit and must be removed from OUTBOX_EMISSION_BACKLOG:\n{stale_backlog:#?}"
    );
}
