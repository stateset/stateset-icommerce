# Mutation evidence coverage

Required evidence must commit in the business transaction. A successful database
call that affects zero rows is insufficient: SQLite triggers can use
`RAISE(IGNORE)` and PostgreSQL triggers can return `NULL`. The outbox, governed
receipt, and receipt-chain insert helpers reject that condition, including
preview-to-apply updates of the materialized receipt.

## Customer repository contract

Both SQLite and PostgreSQL record these domain facts in `kernel_outbox` with
`tier = recorded`. Failure to persist the fact rolls back the business write.

| Entry points | Required facts | Boundaries verified |
| --- | --- | --- |
| Create, get-or-create, guest checkout's shared creation helper, atomic create batch | `customer.created` | An existing account emits no new creation fact; failure on a later batch member rolls back prior customers and facts |
| Update, atomic update batch | `customer.updated` | Supplied field names and before/after status; rejected status changes emit nothing; late batch failure rolls back earlier edits |
| Delete, atomic delete batch | `customer.deleted` | Only an actual transition emits; missing/already-deleted accounts remain no-ops; late batch failure rolls back earlier deletions |
| Anonymize | `customer.anonymized`, plus `customer.deleted` if deletion is needed | The PII scrub, address removal, deletion transition, and both facts commit together; fact includes the removed-address count |
| Add/update/delete address | `customer_address.created`, `.updated`, `.deleted` | Facts identify the address and its owning customer; default-pointer and derived-flag changes roll back with a failed fact |
| Set default address | `customer.default_address_changed` | The requested role, pointers, flags, and fact commit together |

Non-atomic batch entry points call the same single-record operations and retain
their documented partial-success behavior. Default pointers and address flags
are derived parts of their containing address operation; they do not emit extra
independent facts. Empty customer updates retain the existing behavior of
advancing update time/version and emit an update fact with no supplied fields.

Deleted customers reject address additions, edits, and default changes. Removing
existing addresses remains allowed for cleanup. SQLite's IMMEDIATE transaction
serializes these operations with anonymization. PostgreSQL locks the parent
customer before any address row, matching anonymization's lock order; concurrent
writers either complete before the scrub or fail without restoring contact data.
The shared contract tests this terminal-state rule and races all four address
mutation entry points against anonymization.

Anonymization also reads back the customer and checks that no customer addresses
remain before committing. Suppressed profile updates or address deletions must
roll back the whole scrub and its facts. The final profile update always resets
the email tombstone and email key, including already-deleted legacy accounts.
Soft deletion requires exactly one updated row before recording its transition;
a trigger that silently suppresses the update cannot produce a deletion fact.

New edit, deletion, anonymization, and address payloads contain identifiers,
field names, counts, status, address type and default flags. They omit names,
contact details, street addresses, tags, and metadata values. The existing
`customer.created` contract includes email; PostgreSQL now mirrors that contract.
Anonymization does **not** erase previously recorded or externally exported
facts. Retention and privacy reviews must account for that history.
Identifiers can also be personal data when linkable; these payloads are not
anonymous records.

These facts do not assert an operator identity: native repository calls leave
principal fields empty. Recorded facts are not the governed receipt hash chain
or a complete, immutable compliance archive. Outbox delivery/retention remains
an operator responsibility. General `audit_log` helper coverage is still opt-in.

## Acceptance evidence

`crates/stateset-db/tests/customer_audit_contract.rs` runs the same real-repository
scenarios on both backends. It covers lifecycle payloads, no-ops, address/default
invariants, all new mutation refusal paths, creation/get-or-create, and late
atomic-batch failures. Every failure matrix exercises both an explicit database
error and silent trigger suppression, then retries and verifies one new fact.
Separate cases suppress the profile scrub and address removal themselves and
verify that anonymization cannot claim success with contact data still present.
Another case suppresses the deletion transition, verifies unchanged customer,
addresses and facts, then retries and checks exactly one deletion fact.

The required-row regression in `sqlite_kernel_outbox.rs` and
`postgres_kernel_executor.rs` suppresses outbox, audit-chain, and receipt inserts
and a receipt update during preview promotion. It checks business rollback,
retained preview state, and successful retry/replay without duplicate effects.

The `AI Kernel Contract & Adversarial Evals` CI job runs the shared customer
contract with a live PostgreSQL service as well as both governed-command suites.
Local success is development evidence; release acceptance requires the CI run
and immutable artifacts for the release commit.

## Refund settlement contract

The public payment repository's refund completion and failure entry points on
SQLite and PostgreSQL require `payments.refund_completed.v1` and
`payments.refund_failed.v1` facts respectively. Each transition and its fact
share one transaction; completion includes the payment balance and derived
order payment status. Already-settled retries emit nothing, and completion and
failure serialize so only one terminal outcome can commit.

Facts carry refund/payment identifiers, exact decimal-string amount, currency,
and previous/new status. They omit processor failure text and other contact or
payment credentials. As with customer facts, native calls assert no operator
identity and do not provide an immutable compliance archive.

Both backends' refund correctness suites inject explicit and silently skipped
outbox inserts, skipped refund updates and skipped payment-balance updates.
They verify unchanged business state and absent facts after refusal, successful
retry and one fact, stable replay, rejected opposite transitions, and competing
completion/failure calls. The refund transition itself must affect exactly one
row before completion may advance the payment balance.
PostgreSQL also runs terminal retries through a one-connection pool to verify
that replay does not acquire a second connection while holding its transaction.

These entry points do not establish coverage for every internal return,
chargeback or payment mutation; those paths need their own evidence.

## Orders repository contract

Both SQLite and PostgreSQL now have zero remaining untracked write paths in
`orders.rs` (`outbox_emission_parity.rs`):

| Entry points | Required facts | Boundaries verified |
| --- | --- | --- |
| Create, cart-checkout creation (`create_internal_in_tx` / `create_in_tx`) | `order.created` (`tier = recorded`) | Emitted in the same transaction after idempotent-cart replay checks; omits shipping/billing addresses and notes; blocked/suppressed fact rolls back order & items |
| Add / remove order line (`add_item`, `remove_item_with`) | `orders.item_added.v1`, `orders.item_removed.v1` | Emitted atomically with line mutation, derived total recalculation, and stock/capture guards |
| Status / shipment / cancellation transitions | `orders.updated.v1`, `orders.shipped.v1`, `orders.cancelled.v1` | Committed with status transitions and side effects |
| Delete (`delete_in_tx`) | `order.deleted` (`tier = recorded`) | Requires `DELETE FROM orders` to affect exactly 1 row; missing order remains a no-op; suppressed delete or blocked fact rolls back order & items |

`crates/stateset-db/tests/order_audit_contract.rs` verifies SQLite lifecycle
payloads, PII omission, exact-row enforcement on `DELETE FROM orders`, and
rollback under both explicit abort errors and silent `RAISE(IGNORE)` triggers.
PostgreSQL mirrors the same SQL/outbox contract in `crates/stateset-db/src/postgres/orders.rs`;
live PostgreSQL execution remains part of the CI PostgreSQL gate.

## Returns repository contract

Both SQLite and PostgreSQL now have zero remaining untracked write paths in
`returns.rs` (`outbox_emission_parity.rs`):

| Entry points | Required facts | Boundaries verified |
| --- | --- | --- |
| Create / status transitions / completion | `returns.created.v1`, `returns.updated.v1` | Emitted atomically with return lifecycle writes and settlement refunds |
| Item disposition (`set_item_disposition`) | `return_item.dispositioned` (`tier = recorded`) | Requires `UPDATE return_items` to affect 1 row; emitted atomically with stock/serial/lot effects; omits free-form `disposition_by` PII |
| Delete (`delete_return_tx` / `delete_return_pg`) | `return.deleted` (`tier = recorded`) | Requires `DELETE FROM returns` to affect exactly 1 row after `check_deletable()`; omits customer complaint notes; missing return remains a no-op |

`crates/stateset-db/tests/return_audit_contract.rs` verifies SQLite deletion
and disposition payloads, PII omission, exact-row suppression checks, and full
rollback under both explicit errors and silent `RAISE(IGNORE)` triggers.
PostgreSQL mirrors the same SQL/outbox contract in `crates/stateset-db/src/postgres/returns.rs`.

## Products, Inventory, Payments & Shipments contracts

All four remaining core commerce repositories now have **zero** remaining entries
in `OUTBOX_EMISSION_BACKLOG` (`outbox_emission_parity.rs`), with mirrored
SQLite and PostgreSQL transactional outbox emission:

| Domain | Required facts (`tier = recorded` / `.v1`) | Verification contract |
| --- | --- | --- |
| Products & variants (`products.rs`) | `product.created`, `product.updated`, `product.archived`, `product_variant.created`, `product_variant.updated`, `product_variant.deleted` | `crates/stateset-db/tests/product_audit_contract.rs` (PII/description omission, exact-row checks, repeat-delete no-ops, rollback under explicit abort & `RAISE(IGNORE)`) |
| Inventory (`inventory.rs`) | `inventory_item.created`, `inventory.adjusted`, `inventory.consumed`, `inventory_transaction.recorded`, plus existing reservation lifecycle events | `crates/stateset-db/tests/inventory_audit_contract.rs` (single & atomic batches, rollback under abort & `RAISE(IGNORE)`) |
| Payments & methods (`payments.rs`) | `payments.completed.v1`, `payment.updated`, `payment.failed`, `payment.voided`, `payment.deleted`, `payment_method.created`, `payment_method.default_changed`, `payment_method.deleted`, plus existing refund settlement facts | `crates/stateset-db/tests/payment_audit_contract.rs` (omits cardholder/last4/billing address/failure prose, exact-row enforcement, rollback under abort & `RAISE(IGNORE)`) |
| Shipments (`shipments.rs`) | `shipments.created.v1`, `shipments.updated.v1`, `shipments.item_added.v1`, `shipments.item_removed.v1`, `shipment.status_changed` | All public shipment mutations route through `create` / `update_tx` / `record_item_change_tx` / governed `shipments.create` |
| Gift Cards (`gift_cards.rs`) | `gift_card.created`, `gift_card.updated`, `gift_card.charged`, `gift_card.refunded`, `gift_card.disabled` | `crates/stateset-db/tests/storefront_value_audit_contract.rs` (omits gift card code, recipient email, sender name & message; exact-row checks & rollback under abort/`RAISE(IGNORE)`) |
| Store Credits (`store_credits.rs`) | `store_credit.created`, `store_credit.adjusted`, `store_credit.applied` | `crates/stateset-db/tests/storefront_value_audit_contract.rs` (omits free-form notes; exact-row checks & rollback under abort/`RAISE(IGNORE)`) |
| Promotions & Coupons (`promotions.rs`) | `promotion.created`, `promotion.updated`, `promotion.deleted`, `promotion.condition_added`, `coupon_code.created`, `coupon_code.status_changed`, `promotion.usage_recorded`, `promotion.usage_linked` | `crates/stateset-db/tests/storefront_value_audit_contract.rs` (omits raw coupon codes & internal notes; exact-row checks, repeat-delete no-ops & rollback) |
| Subscriptions (`subscriptions.rs`) | `subscription_plan.created`, `subscription_plan.updated`, `subscription.updated`, `subscription.billing_claimed`, `subscription.billing_claim_released`, plus existing lifecycle/billing events | `crates/stateset-db/tests/storefront_value_audit_contract.rs` (omits shipping/billing addresses; exact-row checks & rollback) |
| Carts & Checkout (`carts.rs`) | `carts.created.v1`, `carts.item_added.v1`, `cart.item_updated`, `cart.item_removed`, `cart.items_cleared`, `cart.updated`, `cart.deleted`, `carts.shipping_address_set.v1`, `cart.billing_address_set`, `cart.shipping_set`, `carts.payment_method_set.v1`, `cart.x402_payment_set`, `carts.coupon_applied.v1`, `cart.discount_removed`, `cart.tax_set`, `cart.recalculated`, `cart.inventory_reserved`, `cart.inventory_released`, `cart.status_changed`, `cart.checked_out` | `crates/stateset-db/tests/cart_audit_contract.rs` (omits emails, names, street addresses, notes, `payment_token`, and x402 payer address; exact-row checks, `get_expired` & atomic batch rollback under abort/`RAISE(IGNORE)`) |
| General Ledger & Reversals (`general_ledger.rs`, `ledger_reversal.rs`) | `ledger.account_created.v1`, `ledger.account_updated.v1`, `ledger.account_deleted.v1`, `ledger.period_created.v1`, `ledger.period_status_changed.v1`, `ledger.journal_entry_created.v1`, `ledger.journal_entry_posted.v1`, `ledger.journal_entry_voided.v1`, `ledger.journal_entry_reversed.v1`, `ledger.auto_posting_config_updated.v1` | `crates/stateset-db/tests/finance_audit_contract.rs` (accounts, periods, auto-posting config, draft/post/reverse lifecycle & rollback under abort/`RAISE(IGNORE)`) |
| B2B Invoices (`invoices.rs`) | `invoice.created`, `invoice.updated`, `invoice.deleted`, `invoice.status_changed`, `invoice.viewed`, `invoice.payment_recorded`, `invoice.item_added`, `invoice.item_updated`, `invoice.item_removed` | `crates/stateset-db/tests/finance_audit_contract.rs` (omits billing PII & notes; idempotent payment replay emits no duplicate fact; atomic batches & rollback under abort/`RAISE(IGNORE)`) |
| Tax Engine (`tax.rs`) | `tax.jurisdiction_created`, `tax.rate_created`, `tax.exemption_created`, `tax.exemption_verification_updated`, `tax.settings_updated`, `tax.calculation_saved` | `crates/stateset-db/tests/commerce_extensions_audit_contract.rs` (omits `provider_credentials`, certificate numbers, notes & street address PII; single-tx writes & rollback under abort/`RAISE(IGNORE)`) |
| Currency & FX (`currency.rs`) | `currency.exchange_rate_set`, `currency.exchange_rate_deleted`, `currency.settings_updated` | `crates/stateset-db/tests/commerce_extensions_audit_contract.rs` (single & atomic batch set/delete, exact-row enforcement & rollback) |
| Fraud Detection (`fraud.rs`) | `fraud.assessment_created`, `fraud.assessment_reviewed`, `fraud.rule_created`, `fraud.rule_updated`, `fraud.rule_deleted` | `crates/stateset-db/tests/commerce_extensions_audit_contract.rs` (omits `review_notes`, reviewer identity & raw signal details; repeat-delete no-op & rollback) |
| Revenue Recognition / ASC 606 (`revenue_recognition.rs`) | `revenue_contract.created`, `revenue_contract.updated`, `revenue_schedule.generated`, `revenue_period.recognized` | `crates/stateset-db/tests/commerce_extensions_audit_contract.rs` (contract lifecycle, schedule generation, period recognition & atomic rollback) |
| Loyalty & Rewards (`loyalty.rs`, `rewards.rs`) | `loyalty.program_created`, `loyalty.account_enrolled`, `loyalty.points_adjusted`, `reward.created`, `reward.deleted` | `crates/stateset-db/tests/commerce_extensions_audit_contract.rs` (omits transaction descriptions/notes; repeat-delete no-op & rollback) |
| Reviews, Wishlists, Segments & Shipping Zones (`reviews.rs`, `wishlists.rs`, `segments.rs`, `shipping_zones.rs`, `zone_shipping_methods.rs`) | `review.{created,updated,deleted,marked_helpful,marked_reported}`, `wishlist.{created,updated,deleted,item_added,item_removed}`, `segment.{created,updated,deleted,member_added,member_removed}`, `shipping_zone.{created,updated,deleted}`, `zone_shipping_method.{created,deleted}` | `crates/stateset-db/tests/commerce_extensions_audit_contract.rs` (omits review `title`/`body` & wishlist item `note`; exact-row checks, repeat-delete no-ops & rollback) |
| Accounts Payable, Three-Way Match & Settlement (`accounts_payable.rs`, `ap_match.rs`, `ap_settlement.rs`) | `bill.{created,updated,deleted,approved,cancelled,disputed,dispute_resolved,item_added,item_removed}`, `ap_payment.{created,voided,cleared}`, `ap_payment_run.{created,approved,processed,cancelled}` | `crates/stateset-db/tests/b2b_finance_audit_contract.rs` (omits `bank_account`, `check_number`, `reference_number`, `memo`, `created_by`/`approved_by`; single-tx writes & rollback under abort/`RAISE(IGNORE)`) |
| Accounts Receivable & Settlement (`accounts_receivable.rs`, `ar_settlement.rs`) | `ar_collection.activity_logged`, `invoice.collection_status_changed`, `ar_dunning.letter_sent`, `ar_write_off.{created,reversed}`, `ar_credit_memo.{created,applied,voided}`, `ar_payment.{applied,unapplied}`, `invoice.status_changed` | `crates/stateset-db/tests/b2b_finance_audit_contract.rs` (omits notes, contact details & staff PII; single-tx dunning & rollback under abort/`RAISE(IGNORE)`) |
| B2B Credit Management (`credit.rs`) | `credit_account.{created,updated,suspended,reactivated,transaction_recorded}`, `credit_reservation.{created,released}`, `credit_hold.{placed,released}`, `credit_application.{submitted,reviewed,withdrawn}` | `crates/stateset-db/tests/b2b_finance_audit_contract.rs` (redacts `tax_id`, `bank_reference`, `trade_references`, `business_name`, reviewer & hold notes; exact-row guards & rollback) |
| Fixed Assets, GL Close & FX Revaluation (`fixed_assets.rs`, `ledger_close.rs`, `ledger_fx.rs`) | `fixed_asset.{created,updated,status_changed,schedule_generated,depreciation_posted}`, `ledger.period_closed.v1`, `ledger.fx_revaluation_recorded.v1` | `crates/stateset-db/tests/b2b_finance_audit_contract.rs` (omits disposal/asset description notes; schedule & depreciation rollback under abort/`RAISE(IGNORE)`) |
| B2B Companies, Obligations, Prepayments & Vendor Credits/Returns (`companies.rs`, `payment_obligations.rs`, `prepayments.rs`, `vendor_credits.rs`, `vendor_returns.rs`, `vendor_return_stock.rs`) | `company.{created,updated,deleted}`, `contact.created`, `payment_obligation.{created,payment_recorded,status_changed,bill_linked}`, `prepayment.{created,applied,application_reversed,refunded}`, `vendor_credit.{created,applied,application_reversed,cancelled}`, `vendor_return.{created,submitted,processed,cancelled}` | `crates/stateset-db/tests/b2b_finance_audit_contract.rs` (omits contact PII, company email/phone, notes & memos; idempotent `link_bill`, repeat-delete no-op & rollback) |
| Governed Kernel & Agentic Economy (`kernel_executor.rs`, `a2a.rs`, `a2a_credit_terms.rs`, `a2a_messaging.rs`, `agent_cards.rs`, `agent_identities.rs`, `agent_reputation.rs`, `agent_validation.rs`, `x402_credits.rs`, `x402_payment_intents.rs`) | `kernel.economic_budget_provisioned`, `a2a_quote.{created,status_changed}`, `a2a_purchase.{created,status_changed,order_linked,delivery_confirmed}`, `a2a_credit_terms.{created,movement_recorded}`, `a2a_message.{sent,acknowledged,failed}`, `agent_card.{created,updated,deleted,verified,suspended,reactivated}`, `agent_identity.{registered,updated,wallet_set,wallet_cleared,metadata_set,metadata_deleted}`, `agent_feedback.{recorded,revoked,response_appended}`, `agent_validation.{requested,responded}`, `x402_credit.{account_created,adjusted}`, `x402_intent.{created,signed,sequenced,batched,settled,failed,expired,cancelled,stale_expired}` | `crates/stateset-db/tests/agentic_economy_audit_contract.rs` (redacts `public_key`, `wallet_proof`, `registration`, raw `metadata_value`, `payload`, `error`, `delivery_confirmation_signature`, `buyer_feedback`, `suspension_reason`, `payer_signature`, `failure_reason`, `notes`, `reason`; idempotent replays & 0-row sweeps emit no facts; full rollback under abort/`RAISE(IGNORE)`) |
| Procure-to-Fulfill Supply Chain & WMS (`bins.rs`, `inbound_shipments.rs`, `transfer_orders.rs`, `purchase_orders.rs`, `receiving.rs`, `warehouse.rs`, `fulfillment.rs`) | `warehouse_bin.{created,updated,deleted}`, `inbound_shipment.{created,status_changed,line_received,cancelled}`, `transfer_order.{created,shipped,line_received,receiving_completed,cancelled}`, `supplier.{created,updated,deactivated}`, `purchase_order.{created,updated,deleted,status_changed,received,item_added,item_updated,item_removed}`, `receipt.{created,updated,deleted,started,items_received,completed,cancelled}`, `put_away.{created,assigned,started,completed,cancelled}`, `warehouse.{created,updated,deleted}`, `warehouse_zone.{created,updated,deleted}`, `warehouse_location.{created,updated,deleted}`, `warehouse_inventory.{adjusted,moved}`, `cycle_count.{created,status_changed,counts_recorded,completed}`, `wave.{created,released,completed,cancelled}`, `pick_task.{created,assigned,started,completed,short_reported,cancelled}`, `pack_task.{created,assigned,started,completed,cancelled}`, `carton.{added,item_added,label_printed}`, `ship_task.{created,assigned,label_printed,completed,cancelled}` | `crates/stateset-db/tests/supply_chain_wms_audit_contract.rs` (redacts supplier contact/tax/address PII, notes, tracking numbers, label URLs, serial numbers, and staff identifiers; idempotent completions & 0-row no-ops emit no duplicate facts; full transactional rollback under abort/`RAISE(IGNORE)`) |
| Manufacturing, Traceability, Quality, Backorders & Warranties (`bom.rs`, `production_batches.rs`, `work_orders.rs`, `work_order_stock.rs`, `quality.rs`, `backorder.rs`, `warranties.rs`, `lots.rs`, `serials.rs`) | `bom.{created,updated}`, `bom_component.{added,updated,removed}`, `production_batch.{created,updated,deleted,work_orders_added,work_order_removed}`, `work_order.{created,updated,status_changed,completed}`, `work_order_material.{added,consumed}`, `work_order_task.{added,updated,removed,started,completed}`, `inspection.{created,updated,deleted,started,completed,result_recorded}`, `ncr.{created,updated,closed,cancelled}`, `quality_hold.{created,released}`, `defect_code.{created,deactivated}`, `backorder.{created,updated,cancelled,fulfilled}`, `backorder_allocation.{created,released,confirmed,expired}`, `warranty.{created,updated,transferred,voided}`, `warranty_claim.{created,updated,approved,denied,completed,cancelled}`, `lot.{created,updated,deleted,adjusted,consumed,transferred,split,merged,quarantined,quarantine_released,expired}`, `lot_reservation.{created,released,confirmed}`, `lot_certificate.{added,deleted}`, `serial.{created,updated,deleted,status_changed,moved,activated}`, `serial_reservation.{created,released,confirmed,expired}` | `crates/stateset-db/tests/manufacturing_traceability_audit_contract.rs` (redacts warranty PII/addresses/claim prose, inspection/NCR/hold notes & root causes, staff/operator identifiers, lot/serial reasons/notes/attributes & certificate URLs; idempotent cancels/activations/deactivations & 0-row deletes emit no duplicate facts; full transactional rollback under abort/`RAISE(IGNORE)`) |
| Cost Accounting, Catalog Pricing, Integrations, Operations & Search (`cost_accounting.rs`, `channels.rs`, `custom_objects.rs`, `edi_documents.rs`, `price_levels.rs`, `price_schedules.rs`, `supplier_skus.rs`, `units_of_measure.rs`, `integration_mappings.rs`, `integration_field_mappings.rs`, `print_stations.rs`, `purgatory.rs`, `search_configs.rs`, `stock_snapshots.rs`, `topology_snapshots.rs`, `activity_logs.rs`, `vector.rs`) | `item_cost.{set,average_updated,last_updated}`, `cost_layer.{created,issued_fifo,issued_lifo}`, `cost_transaction.recorded`, `cost_variance.recorded`, `cost_adjustment.{created,approved,applied,rejected}`, `cost_rollup.calculated`, `channel.{created,updated,deleted,lock_changed,products_synced}`, `custom_object_type.{created,updated,deleted}`, `custom_object.{created,updated,deleted}`, `edi_document.{created,status_changed}`, `price_level.{created,updated,deleted,entry_set,entry_deleted}`, `price_schedule.{created,updated,deleted,entry_set,entry_deleted}`, `supplier_sku.{created,updated,deleted,bulk_upserted}`, `unit_class.{created,deleted}`, `unit_of_measure.{created,base_set,deleted}`, `unit_conversion_rule.{created,deleted}`, `integration_mapping.{created,updated,deleted,bulk_upserted}`, `integration_field_mapping.{created,updated,deleted,bulk_deleted}`, `print_station.{paired,revoked}`, `print_job.{enqueued,picked_up,completed}`, `purgatory_order.{ingested,line_mapped,posted,deleted}`, `search_config.{created,updated,deleted,activated}`, `stock_snapshot.{captured,deleted}`, `topology_snapshot.{captured,deleted}`, `activity_log.recorded`, `vector.{embedding_stored,embedding_deleted,embeddings_cleared}` | `crates/stateset-db/tests/catalog_costing_integrations_audit_contract.rs` (redacts print-station pairing tokens/hashes & ZPL label payloads, raw EDI payloads & error prose, custom-object JSON values, integration templates/accounts & mapping values, purgatory/channel/activity metadata & summaries, cost notes/reasons/staff identifiers, snapshot labels/signals, and vector blobs; suppresses 0-row/idempotent no-ops; full transactional rollback under abort/`RAISE(IGNORE)`) |

## Remaining coverage

The source-based inventory lives in
`crates/stateset-db/tests/outbox_emission_parity.rs`. Its backlog is now **0
entries remaining (100% engine-wide coverage)** across every mutating domain
repository in `stateset-db` (SQLite and PostgreSQL): storefront checkout,
stored value, subscriptions, tax/FX/fraud, loyalty/rewards, customer
engagement, shipping zones, the complete B2B & Finance Suite, the complete
Governed Kernel & Agentic Economy, the complete Procure-to-Fulfill Supply Chain
& WMS pipeline, the complete Manufacturing, Traceability, Quality, Backorders &
Warranties pipeline, and Cost Accounting, Catalog Pricing, Channels, Custom
Objects, EDI, Integrations, Print Stations, Purgatory, Search Configs,
Snapshots, Activity Logs, and Vector Search. Only verified infrastructure caches
(`kernel_outbox.rs`, `http_idempotency.rs`) and strictly parent-transaction
internal sub-ledger helpers (`stock_*`, `receipt_serials`, derived-column
recalculators) remain in `SAFE_EXCEPTIONS`.
The source lint catches drift but does not prove transaction boundaries or
payload correctness; every resolved area needs behavioral coverage comparable
to the core domain contracts. PostgreSQL coverage must be checked explicitly on
live CI PostgreSQL rather than inferred from SQLite call sites.

Do not infer complete auditing from a valid governed receipt chain, a zero
general-audit failure counter, or a passing source inventory.
