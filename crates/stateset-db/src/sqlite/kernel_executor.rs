//! Envelope-aware execution for high-risk SQLite commerce commands.

mod a2a_escrow;
mod catalog;
mod fulfillment_inventory;
mod host_effect;
mod month_close;
mod repository;
mod repository_commerce_a2a;
mod repository_operations;
mod repository_procurement;
mod repository_traceability;
mod repository_wms;
mod storefront_checkout;
mod wishlist_conversion;

use super::backorder::cancel_backorders_for_order_in_tx;
use super::carts::SqliteCartRepository;
use super::customers::SqliteCustomerRepository;
use super::general_ledger::SqliteGeneralLedgerRepository;
use super::inventory::SqliteInventoryRepository;
use super::kernel_outbox::{
    append_kernel_event_tx, append_kernel_receipt_tx, receipt_by_idempotency_key_tx,
    sealed_audit_entry_tx,
};
use super::orders::{ShipMode, SqliteOrderRepository};
use super::payments::mark_completed_tx;
use super::payments::{
    SqlitePaymentRepository, check_order_capture_capacity_tx, derive_order_payment_status_conn,
    open_captures_for_order_conn, sync_order_payment_status_tx,
    void_in_flight_payments_for_order_conn,
};
use super::returns::{
    SqliteReturnRepository, apply_update_tx, insert_return_tx, row_to_return_item,
};
use super::shipments::create_shipment_tx;
use super::subscriptions::SqliteSubscriptionRepository;
use super::tax::SqliteTaxRepository;
use super::x402_payment_intents::SqliteX402PaymentIntentRepository;
use super::{
    map_db_error, parse_datetime_opt_row, parse_datetime_row, parse_decimal_row, parse_uuid_row,
    resolve_currency_with_conn, with_immediate_transaction,
};
use crate::kernel::plans::PlanOutcome;
use crate::kernel::plans::catalog::{create_inventory_item_guard, create_product_guard};
use crate::kernel::plans::escrow::{
    ESCROW_UNVERSIONED, canonical_escrow_asset, create_escrow_guard, dispute_escrow_guard,
    economic_asset_guard, escrow_id_guard, escrow_legacy_amount, escrow_settlement_guard,
    file_dispute_guard, plan_fund_escrow, resolve_dispute_guard, submit_evidence_guard,
};
use crate::kernel::plans::finance::{
    BILLING_CYCLE_UNVERSIONED, CART_UNVERSIONED, JOURNAL_ENTRY_UNVERSIONED,
    X402_INTENT_UNVERSIONED, charge_subscription_guard, commit_checkout_guard,
    post_journal_entry_guard, settle_x402_guard,
};
use crate::kernel::plans::inventory::{
    declares_quantity, economic_quantity_guard, reservation_changes_balance,
    reservation_lifecycle_guard, reserve_inventory_guard,
};
use crate::kernel::plans::orders::{
    CART_UNITS_SQL_SQLITE, OrderTransitionSnapshot, ReservedShipmentStock, ShipOrderSnapshot,
    plan_order_transition, plan_reserved_stock, plan_ship_order,
    reservation_expired_during_shipment, ship_order_guard, shipped_units, transition_order_guard,
};
use crate::kernel::plans::payments::{
    RefundSnapshot, create_payment_guard, economic_counterparty_guard, economic_money_guard,
    plan_refund,
};
use crate::kernel::plans::returns::transition_return_guard;
use crate::kernel::plans::storefront::{
    DomainOutcome, PAYMENT_UNVERSIONED, REFUND_UNVERSIONED, RETURN_TRACKING_UNVERSIONED,
    SealDecision, StorefrontAggregate, add_cart_item_guard, add_return_tracking_guard,
    apply_cart_coupon_guard, calculate_cart_tax_guard, cart_tax_request, complete_payment_guard,
    complete_refund_guard, create_cart_guard, create_customer_guard, create_return_guard,
    create_shipment_guard, domain_rejection, order_status_refuses_shipment, outcome,
    redact_payment_token, refuse_recapture, seal_decision, set_cart_payment_method_guard,
    set_cart_shipping_address_guard, tax_basis, tax_basis_changed,
};
use crate::kernel::receipt::{
    attach_command_context, checkout_error_code, preview_receipt, principal_kind_name,
    receipt_record, rejected_receipt, succeeded_receipt,
};
use crate::kernel::{
    BudgetSnapshot, CommandRun, EnvelopeGuard, Replay, budget_at_storage_precision, plan_budget,
    resolve_replay,
};
use crate::{KernelOutboxEvent, KernelReceiptRecord};
use chrono::Utc;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::OptionalExtension;
use rusqlite::params;
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use stateset_core::{
    A2ADispute, A2ADisputeEvidence, A2ADisputeResolution, A2ADisputeResolutionType,
    A2ADisputeStatus, A2AEscrow, A2AEscrowStatus, BillingCycleStatus, ChargeSubscription,
    CheckoutResult, CommandEnvelope, CommerceError, CommitCheckout, ConfirmInventoryReservation,
    CreateA2AEscrow, CreateInventoryItem, CreatePayment, CreateProduct, CreateRefund,
    DisputeA2AEscrow, EconomicBudget, EconomicBudgetCommitment, EconomicBudgetFilter,
    EconomicBudgetStatus, ExecutionMode, ExecutionReceipt, ExecutionStatus, FileA2ADispute,
    FulfillmentStatus, FundA2AEscrow, InventoryItem, InventoryReservation, JournalEntry,
    JournalEntryStatus, KernelPolicy, Money, Order, OrderStatus, Payment, PaymentTransactionStatus,
    PostJournalEntry, Product, ProductId, ProductStatus, Refund, RefundA2AEscrow, RefundStatus,
    ReleaseA2AEscrow, ReleaseInventoryReservation, ReservationStatus, ReserveInventory,
    ResolveA2ADispute, Result, RetryDisposition, Return, SettleX402Intent, ShipOrderCommand,
    SubmitA2ADisputeEvidence, SubscriptionCharge, SubscriptionStatus, TransitionOrder,
    TransitionReturn, Validate, X402IntentStatus, X402PaymentIntent,
};
use stateset_core::{
    AddCartItemCommand, AddReturnTracking, ApplyCartCoupon, CalculateCartTax, Cart, CartRepository,
    CartTaxCalculated, CompletePayment, CompleteRefund, CreateCart, CreateCustomer, CreateReturn,
    CreateShipment, Customer, SetCartPaymentMethod, SetCartShippingAddress, Shipment, UpdateReturn,
};
use uuid::Uuid;

const CREATE_PAYMENT_COMMAND: &str = "payments.create";
const CREATE_PRODUCT_COMMAND: &str = "products.create";
const CREATE_INVENTORY_ITEM_COMMAND: &str = "inventory.item.create";
const CREATE_REFUND_COMMAND: &str = "payments.create_refund";
const RESERVE_INVENTORY_COMMAND: &str = "inventory.reserve";
const CONFIRM_RESERVATION_COMMAND: &str = "inventory.reservation.confirm";
const RELEASE_RESERVATION_COMMAND: &str = "inventory.reservation.release";
const TRANSITION_ORDER_COMMAND: &str = "orders.transition";
const SHIP_ORDER_COMMAND: &str = "orders.ship";
const TRANSITION_RETURN_COMMAND: &str = "returns.transition";
const POST_LEDGER_COMMAND: &str = "ledger.post";
const SETTLE_X402_COMMAND: &str = "x402.settle";
const COMMIT_CHECKOUT_COMMAND: &str = "checkout.commit";
const CHARGE_SUBSCRIPTION_COMMAND: &str = "subscriptions.charge";
const CREATE_A2A_ESCROW_COMMAND: &str = "a2a.escrow.create";
const DISPUTE_A2A_ESCROW_COMMAND: &str = "a2a.escrow.dispute";
const FUND_A2A_ESCROW_COMMAND: &str = "a2a.escrow.fund";
const RELEASE_A2A_ESCROW_COMMAND: &str = "a2a.escrow.release";
const REFUND_A2A_ESCROW_COMMAND: &str = "a2a.escrow.refund";
const FILE_A2A_DISPUTE_COMMAND: &str = "a2a.dispute.file";
const SUBMIT_A2A_EVIDENCE_COMMAND: &str = "a2a.dispute.evidence.submit";
const RESOLVE_A2A_DISPUTE_COMMAND: &str = "a2a.dispute.resolve";
const CREATE_CUSTOMER_COMMAND: &str = "customers.create";
const CREATE_CART_COMMAND: &str = "carts.create";
const ADD_CART_ITEM_COMMAND: &str = "carts.item.add";
const SET_CART_SHIPPING_ADDRESS_COMMAND: &str = "carts.shipping_address.set";
const SET_CART_PAYMENT_METHOD_COMMAND: &str = "carts.payment_method.set";
const APPLY_CART_COUPON_COMMAND: &str = "carts.coupon.apply";
const CALCULATE_CART_TAX_COMMAND: &str = "carts.tax.calculate";
const COMPLETE_PAYMENT_COMMAND: &str = "payments.complete";
const COMPLETE_REFUND_COMMAND: &str = "payments.complete_refund";
const CREATE_SHIPMENT_COMMAND: &str = "shipments.create";
const CREATE_RETURN_COMMAND: &str = "returns.create";
const ADD_RETURN_TRACKING_COMMAND: &str = "returns.tracking.add";

fn to_sql_err(error: CommerceError) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}

/// Run a storefront domain step inside a savepoint and seal its outcome.
///
/// The step is the same repository function the ungoverned API calls, run on
/// the kernel transaction. A business refusal rolls the savepoint back and is
/// sealed as a typed rejection; a preview rolls it back only after the step
/// proved it would apply; an apply releases it, appends the command-context
/// event and seals success — all in the receipt's transaction. The decision
/// itself is `kernel::plans::storefront::seal_decision`, shared with Postgres.
fn seal_storefront_step<C: Serialize, T: Serialize>(
    tx: &rusqlite::Transaction<'_>,
    run: &CommandRun<'_, C>,
    request_hash: &str,
    aggregate: StorefrontAggregate,
    target_id: Option<String>,
    step: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<DomainOutcome<T>>,
) -> rusqlite::Result<ExecutionReceipt<T>> {
    tx.execute_batch("SAVEPOINT kernel_storefront_step")?;
    let decision = match seal_decision(aggregate, step(tx), run.is_preview()) {
        Ok(decision) => decision,
        Err(error) => {
            tx.execute_batch(
                "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
            )?;
            return Err(to_sql_err(error));
        }
    };
    let mut receipt = match decision {
        SealDecision::Reject(rejection) => {
            tx.execute_batch(
                "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
            )?;
            let mut receipt = run.rejected_by(&rejection);
            receipt.aggregate_id = target_id;
            receipt
        }
        SealDecision::Preview(outcome) => {
            tx.execute_batch(
                "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
            )?;
            let mut receipt = run.previewed();
            receipt.aggregate_id = target_id;
            receipt.version_before = outcome.version_before;
            receipt
        }
        SealDecision::Apply(outcome) => {
            tx.execute_batch("RELEASE SAVEPOINT kernel_storefront_step")?;
            let event = run.event(
                outcome.event_type,
                aggregate.label(),
                outcome.aggregate_id.clone(),
                outcome.event_payload,
            );
            append_kernel_event_tx(tx, &event)?;
            run.succeeded(
                outcome.result,
                Some(outcome.aggregate_id),
                outcome.version_before,
                outcome.version_after,
                vec![event.id],
            )
        }
    };
    append_receipt(tx, request_hash, &mut receipt)?;
    Ok(receipt)
}

type EconomicBudgetSqliteRow =
    (String, String, Option<String>, Option<String>, String, String, String, String, String);

fn budget_snapshot_from_sqlite_row(
    row: EconomicBudgetSqliteRow,
) -> rusqlite::Result<BudgetSnapshot> {
    let (
        budget_id,
        principal_id,
        tenant_id,
        store_id,
        limit,
        committed,
        currency,
        valid_from,
        expires_at,
    ) = row;
    Ok(BudgetSnapshot {
        budget_id,
        principal_id,
        tenant_id,
        store_id,
        limit: limit.parse().map_err(|error| {
            to_sql_err(CommerceError::DatabaseError(format!(
                "invalid economic budget limit: {error}"
            )))
        })?,
        committed: committed.parse().map_err(|error| {
            to_sql_err(CommerceError::DatabaseError(format!(
                "invalid economic budget committed amount: {error}"
            )))
        })?,
        currency: currency.parse().map_err(|error| {
            to_sql_err(CommerceError::DatabaseError(format!(
                "invalid economic budget currency: {error}"
            )))
        })?,
        valid_from: chrono::DateTime::parse_from_rfc3339(&valid_from)
            .map_err(|error| {
                to_sql_err(CommerceError::DatabaseError(format!(
                    "invalid economic budget valid_from: {error}"
                )))
            })?
            .with_timezone(&Utc),
        expires_at: chrono::DateTime::parse_from_rfc3339(&expires_at)
            .map_err(|error| {
                to_sql_err(CommerceError::DatabaseError(format!(
                    "invalid economic budget expires_at: {error}"
                )))
            })?
            .with_timezone(&Utc),
    })
}

fn budget_status_from_snapshot(snapshot: BudgetSnapshot) -> rusqlite::Result<EconomicBudgetStatus> {
    let available = snapshot.limit.checked_sub(snapshot.committed).ok_or_else(|| {
        to_sql_err(CommerceError::DatabaseError("economic budget balance overflow".into()))
    })?;
    Ok(EconomicBudgetStatus {
        budget: EconomicBudget {
            budget_id: snapshot.budget_id,
            principal_id: snapshot.principal_id,
            tenant_id: snapshot.tenant_id,
            store_id: snapshot.store_id,
            limit: Money::new(snapshot.limit, snapshot.currency).to_wire(),
            valid_from: snapshot.valid_from,
            expires_at: snapshot.expires_at,
        },
        committed: Money::new(snapshot.committed, snapshot.currency).to_wire(),
        available: Money::new(available, snapshot.currency).to_wire(),
    })
}

fn budget_snapshot_tx(
    connection: &rusqlite::Connection,
    budget_id: &str,
) -> rusqlite::Result<Option<BudgetSnapshot>> {
    let row: Option<EconomicBudgetSqliteRow> = connection
        .query_row(
            "SELECT budget_id, principal_id, tenant_id, store_id, limit_amount,
                    committed_amount, currency, valid_from, expires_at
             FROM kernel_economic_budgets WHERE budget_id = ?",
            [budget_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                ))
            },
        )
        .optional()?;
    row.map(budget_snapshot_from_sqlite_row).transpose()
}

fn budget_status_tx(
    connection: &rusqlite::Connection,
    budget_id: &str,
) -> rusqlite::Result<Option<EconomicBudgetStatus>> {
    budget_snapshot_tx(connection, budget_id)?.map(budget_status_from_snapshot).transpose()
}

/// Exact units a cart would move through checkout, summed over its lines.
///
/// This is the observed figure a declared `commitment.quantity` binds
/// against; `checkout.commit` carries no quantity of its own, so without it a
/// quantity ceiling on checkout would be advisory.
fn cart_units_tx(
    tx: &rusqlite::Transaction<'_>,
    cart_id: stateset_core::CartId,
) -> rusqlite::Result<rust_decimal::Decimal> {
    let units: i64 =
        tx.query_row(CART_UNITS_SQL_SQLITE, [cart_id.to_string()], |row| row.get(0))?;
    Ok(rust_decimal::Decimal::from(units))
}

fn enforce_budget_tx<C>(
    tx: &rusqlite::Transaction<'_>,
    command: &CommandEnvelope<C>,
    amount: rust_decimal::Decimal,
    currency: stateset_core::CurrencyCode,
    apply: bool,
) -> rusqlite::Result<Option<crate::kernel::GuardRejection>> {
    let budget_id =
        command.commitment.as_ref().and_then(|commitment| commitment.budget_id.as_deref());
    let snapshot =
        budget_id.map(|budget_id| budget_snapshot_tx(tx, budget_id)).transpose()?.flatten();
    let debit = match plan_budget(command, amount, currency, snapshot.as_ref(), Utc::now()) {
        Ok(debit) => debit,
        Err(rejection) => return Ok(Some(rejection)),
    };
    if apply && let Some(debit) = debit {
        tx.execute(
            "UPDATE kernel_economic_budgets
             SET committed_amount = ?, updated_at = ? WHERE budget_id = ?",
            params![debit.committed_after.to_string(), Utc::now().to_rfc3339(), debit.budget_id],
        )?;
        tx.execute(
            "INSERT INTO kernel_budget_commitments (
                command_id, idempotency_key, budget_id, amount, currency, created_at
             ) VALUES (?, ?, ?, ?, ?, ?)",
            params![
                command.command_id.to_string(),
                command.idempotency_key,
                debit.budget_id,
                debit.amount.to_string(),
                debit.currency,
                Utc::now().to_rfc3339(),
            ],
        )?;
    }
    Ok(None)
}

#[derive(Clone, Copy)]
enum InventoryLifecycleAction {
    Confirm(Option<rust_decimal::Decimal>),
    Release,
}

/// Executes kernel commands with durable idempotency and policy receipts.
#[derive(Debug, Clone)]
pub struct SqliteKernelExecutor {
    pool: Pool<SqliteConnectionManager>,
    policy: KernelPolicy,
}

impl SqliteKernelExecutor {
    pub(crate) const fn new(pool: Pool<SqliteConnectionManager>, policy: KernelPolicy) -> Self {
        Self { pool, policy }
    }

    /// Provision immutable monetary authority for a principal.
    ///
    /// This is an operator API and is intentionally outside the governed agent
    /// command catalog. Reusing an identifier is rejected rather than silently
    /// resetting already committed spend.
    pub fn provision_economic_budget(
        &self,
        budget: &EconomicBudget,
    ) -> Result<EconomicBudgetStatus> {
        // Postgres stores these timestamps at microsecond precision; SQLite
        // normalises to the same precision so one definition means one stored
        // budget on either backend.
        let budget = &budget_at_storage_precision(budget);
        let limit =
            budget.validate().map_err(|error| CommerceError::ValidationError(error.to_string()))?;
        let now = Utc::now();
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(existing) = budget_status_tx(tx, &budget.budget_id)? {
                if existing.budget == *budget {
                    return Ok(existing);
                }
                return Err(to_sql_err(CommerceError::Conflict(format!(
                    "economic budget `{}` already exists with a different definition",
                    budget.budget_id
                ))));
            }
            let rows = tx.execute(
                "INSERT INTO kernel_economic_budgets (
                    budget_id, principal_id, tenant_id, store_id, limit_amount,
                    committed_amount, currency, valid_from, expires_at, created_at, updated_at
                 ) VALUES (?, ?, ?, ?, ?, '0', ?, ?, ?, ?, ?)",
                params![
                    budget.budget_id,
                    budget.principal_id,
                    budget.tenant_id,
                    budget.store_id,
                    limit.amount().to_string(),
                    limit.currency(),
                    budget.valid_from.to_rfc3339(),
                    budget.expires_at.to_rfc3339(),
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            )?;
            if rows != 1 {
                return Err(to_sql_err(CommerceError::DatabaseError(
                    "economic budget insert affected unexpected row count".into(),
                )));
            }
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "kernel.economic_budget_provisioned",
                    aggregate_type: "economic_budget",
                    aggregate_id: &budget.budget_id,
                    payload: serde_json::json!({
                        "budget_id": budget.budget_id,
                        "principal_id": budget.principal_id,
                        "tenant_id": budget.tenant_id,
                        "store_id": budget.store_id,
                        "limit_amount": limit.amount().to_string(),
                        "currency": limit.currency(),
                        "valid_from": budget.valid_from.to_rfc3339(),
                        "expires_at": budget.expires_at.to_rfc3339(),
                    }),
                },
            )?;
            budget_status_tx(tx, &budget.budget_id)?.ok_or_else(|| {
                to_sql_err(CommerceError::DatabaseError(
                    "provisioned economic budget disappeared".into(),
                ))
            })
        })
    }

    /// Read the exact committed and available balance of a durable budget.
    pub fn economic_budget_status(&self, budget_id: &str) -> Result<Option<EconomicBudgetStatus>> {
        let connection =
            self.pool.get().map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        budget_status_tx(&connection, budget_id)
            .map_err(|error| CommerceError::DatabaseError(error.to_string()))
    }

    /// List operator-provisioned economic budgets matching an optional filter.
    pub fn list_economic_budgets(
        &self,
        filter: &EconomicBudgetFilter,
    ) -> Result<Vec<EconomicBudgetStatus>> {
        let connection =
            self.pool.get().map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        let mut clauses: Vec<&str> = Vec::new();
        let mut values: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(principal_id) = &filter.principal_id {
            clauses.push("principal_id = ?");
            values.push(rusqlite::types::Value::Text(principal_id.clone()));
        }
        if let Some(tenant_id) = &filter.tenant_id {
            clauses.push("tenant_id = ?");
            values.push(rusqlite::types::Value::Text(tenant_id.clone()));
        }
        if let Some(store_id) = &filter.store_id {
            clauses.push("store_id = ?");
            values.push(rusqlite::types::Value::Text(store_id.clone()));
        }
        if let Some(currency) = &filter.currency {
            clauses.push("UPPER(currency) = UPPER(?)");
            values.push(rusqlite::types::Value::Text(currency.clone()));
        }
        let where_sql = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {} ", clauses.join(" AND "))
        };
        let limit = i64::from(filter.limit.unwrap_or(100).clamp(1, 1000));
        values.push(rusqlite::types::Value::Integer(limit));
        let sql = format!(
            "SELECT budget_id, principal_id, tenant_id, store_id, limit_amount,
                    committed_amount, currency, valid_from, expires_at
             FROM kernel_economic_budgets
             {where_sql}ORDER BY created_at DESC, budget_id ASC LIMIT ?"
        );
        let mut stmt = connection.prepare(&sql).map_err(map_db_error)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                ))
            })
            .map_err(map_db_error)?;
        let mut statuses = Vec::new();
        for row in rows {
            let snapshot = budget_snapshot_from_sqlite_row(row.map_err(map_db_error)?)
                .map_err(map_db_error)?;
            statuses.push(budget_status_from_snapshot(snapshot).map_err(map_db_error)?);
        }
        Ok(statuses)
    }

    /// List immutable debit commitments recorded against one economic budget.
    pub fn list_economic_budget_commitments(
        &self,
        budget_id: &str,
        limit: Option<u32>,
    ) -> Result<Vec<EconomicBudgetCommitment>> {
        let connection =
            self.pool.get().map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        let limit = i64::from(limit.unwrap_or(100).clamp(1, 1000));
        let mut stmt = connection
            .prepare(
                "SELECT command_id, idempotency_key, budget_id, amount, currency, created_at
                 FROM kernel_budget_commitments
                 WHERE budget_id = ?
                 ORDER BY created_at DESC, command_id ASC LIMIT ?",
            )
            .map_err(map_db_error)?;
        let rows = stmt
            .query_map(params![budget_id, limit], |row| {
                let command_id_raw: String = row.get(0)?;
                let idempotency_key: String = row.get(1)?;
                let budget_id: String = row.get(2)?;
                let amount_raw: String = row.get(3)?;
                let currency_raw: String = row.get(4)?;
                let created_at_raw: String = row.get(5)?;
                let command_id = Uuid::parse_str(&command_id_raw).map_err(|error| {
                    to_sql_err(CommerceError::DatabaseError(format!(
                        "invalid budget commitment command_id: {error}"
                    )))
                })?;
                let amount: rust_decimal::Decimal = amount_raw.parse().map_err(|error| {
                    to_sql_err(CommerceError::DatabaseError(format!(
                        "invalid budget commitment amount: {error}"
                    )))
                })?;
                let currency: stateset_core::CurrencyCode =
                    currency_raw.parse().map_err(|error| {
                        to_sql_err(CommerceError::DatabaseError(format!(
                            "invalid budget commitment currency: {error}"
                        )))
                    })?;
                let created_at = chrono::DateTime::parse_from_rfc3339(&created_at_raw)
                    .map_err(|error| {
                        to_sql_err(CommerceError::DatabaseError(format!(
                            "invalid budget commitment created_at: {error}"
                        )))
                    })?
                    .with_timezone(&Utc);
                Ok(EconomicBudgetCommitment {
                    command_id,
                    idempotency_key,
                    budget_id,
                    amount: Money::new(amount, currency).to_wire(),
                    created_at,
                })
            })
            .map_err(map_db_error)?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(map_db_error)
    }

    /// Preview or atomically create a SKU master, initial exact quantity,
    /// inventory transaction, outbox fact, and sealed receipt.
    pub fn execute_create_inventory_item(
        &self,
        command: &CommandEnvelope<CreateInventoryItem>,
    ) -> Result<ExecutionReceipt<InventoryItem>> {
        let input = command.payload.clone();
        let run = CommandRun::prepare(
            command,
            &input,
            &self.policy,
            EnvelopeGuard::create(CREATE_INVENTORY_ITEM_COMMAND),
            "inventory_item",
        )?
        .then_guard(|_| create_inventory_item_guard(&input))
        // The opening stock figure is the quantity this command moves, so a
        // declared quantity ceiling has to bind to it. Without this the
        // command was listed as unbindable and every quantity rule over it
        // failed closed; with it, a commitment that declares one unit cannot
        // seed a thousand.
        .then_guard(|_| {
            economic_quantity_guard(
                command.commitment.as_ref(),
                input.initial_quantity.unwrap_or_default(),
            )
        });
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        let location_id = input.location_id.unwrap_or(1);
        let initial_quantity = input.initial_quantity.unwrap_or_default();

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "inventory_item")?
            {
                return Ok(receipt);
            }
            let sku_exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM inventory_items WHERE sku = ?)",
                [&input.sku],
                |row| row.get(0),
            )?;
            let location_exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM inventory_locations WHERE id = ?)",
                [location_id],
                |row| row.get(0),
            )?;
            if sku_exists || !location_exists {
                let (code, message) = if sku_exists {
                    (
                        "commerce.inventory.sku_conflict",
                        format!("inventory SKU '{}' already exists", input.sku),
                    )
                } else {
                    (
                        "commerce.inventory.location_not_found",
                        format!("inventory location {location_id} does not exist"),
                    )
                };
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    code,
                    &message,
                    RetryDisposition::Never,
                    "inventory_item",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "inventory_item");
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let now = Utc::now();
            let unit = input.unit_of_measure.clone().unwrap_or_else(|| "EA".into());
            tx.execute(
                "INSERT INTO inventory_items (sku, name, description, unit_of_measure, is_active, created_at, updated_at) VALUES (?, ?, ?, ?, 1, ?, ?)",
                params![&input.sku, &input.name, &input.description, &unit, now.to_rfc3339(), now.to_rfc3339()],
            )?;
            let id = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO inventory_balances (item_id, location_id, quantity_on_hand, quantity_allocated, quantity_available, reorder_point, safety_stock, version, updated_at) VALUES (?, ?, ?, '0', ?, ?, ?, 1, ?)",
                params![id, location_id, initial_quantity.to_string(), initial_quantity.to_string(), input.reorder_point.map(|v| v.to_string()), input.safety_stock.map(|v| v.to_string()), now.to_rfc3339()],
            )?;
            if initial_quantity > rust_decimal::Decimal::ZERO {
                tx.execute(
                    "INSERT INTO inventory_transactions (item_id, location_id, transaction_type, quantity, reason, created_by, created_at) VALUES (?, ?, 'receipt', ?, 'Initial stock', ?, ?)",
                    params![id, location_id, initial_quantity.to_string(), &command.principal.id, now.to_rfc3339()],
                )?;
            }
            let item = InventoryItem {
                id,
                sku: input.sku.clone(),
                name: input.name.clone(),
                description: input.description.clone(),
                unit_of_measure: unit,
                is_active: true,
                created_at: now,
                updated_at: now,
            };
            let mut event = KernelOutboxEvent::domain(
                "inventory.item.created.v1",
                "inventory_item",
                id.to_string(),
                serde_json::json!({"item_id": id, "sku": &item.sku, "location_id": location_id, "initial_quantity": initial_quantity.to_string()}),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = succeeded_kernel_receipt(
                command,
                policy.clone(),
                item,
                "inventory_item",
                id.to_string(),
                vec![event.id],
                started_at,
            );
            receipt.version_after = Some(1);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically apply `products.create`, including every supplied
    /// exact-decimal variant, its outbox fact, and sealed receipt.
    pub fn execute_create_product(
        &self,
        command: &CommandEnvelope<CreateProduct>,
    ) -> Result<ExecutionReceipt<Product>> {
        let input = command.payload.clone();
        let run = CommandRun::prepare(
            command,
            &input,
            &self.policy,
            EnvelopeGuard::create(CREATE_PRODUCT_COMMAND),
            "product",
        )?
        .then_guard(|_| create_product_guard(&input));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let now = run.started_at;
        let slug = input.slug.clone().unwrap_or_else(|| Product::generate_slug(&input.name));
        let attributes_json = serde_json::to_string(&input.attributes.clone().unwrap_or_default())
            .map_err(|error| CommerceError::ValidationError(error.to_string()))?;
        let seo_json = input
            .seo
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| CommerceError::ValidationError(error.to_string()))?;

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "product")?
            {
                return Ok(receipt);
            }

            let slug_exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM products WHERE slug = ?)",
                [&slug],
                |row| row.get(0),
            )?;
            let duplicate_sku = if let Some(variants) = &input.variants {
                let mut duplicate = None;
                for variant in variants {
                    let exists: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM product_variants WHERE sku = ?)",
                        [&variant.sku],
                        |row| row.get(0),
                    )?;
                    if exists {
                        duplicate = Some(variant.sku.clone());
                        break;
                    }
                }
                duplicate
            } else {
                None
            };
            if slug_exists || duplicate_sku.is_some() {
                let (code, message) = if slug_exists {
                    (
                        "commerce.product.slug_conflict",
                        format!("product slug '{slug}' already exists"),
                    )
                } else {
                    let sku = duplicate_sku.as_deref().unwrap_or_default();
                    ("commerce.product.sku_conflict", format!("product SKU '{sku}' already exists"))
                };
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    code,
                    &message,
                    RetryDisposition::Never,
                    "product",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "product");
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let id = ProductId::new();
            let created_at = Utc::now();
            let description = input.description.clone().unwrap_or_default();
            let product_type = input.product_type.unwrap_or_default();
            tx.execute(
                "INSERT INTO products (
                    id, name, slug, description, status, product_type,
                    attributes, seo, created_at, updated_at
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id.to_string(),
                    &input.name,
                    &slug,
                    &description,
                    ProductStatus::Draft.to_string(),
                    product_type.to_string(),
                    &attributes_json,
                    &seo_json,
                    created_at.to_rfc3339(),
                    created_at.to_rfc3339(),
                ],
            )?;

            if let Some(variants) = &input.variants {
                for (index, variant) in variants.iter().enumerate() {
                    let options =
                        serde_json::to_string(&variant.options.clone().unwrap_or_default())
                            .map_err(|error| {
                                rusqlite::Error::ToSqlConversionFailure(Box::new(error))
                            })?;
                    tx.execute(
                        "INSERT INTO product_variants (
                            id, product_id, sku, name, price, compare_at_price, cost,
                            barcode, weight, weight_unit, options, is_default, is_active,
                            created_at, updated_at
                         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?)",
                        params![
                            Uuid::new_v4().to_string(),
                            id.to_string(),
                            &variant.sku,
                            variant.name.as_deref().unwrap_or(&variant.sku),
                            variant.price.to_string(),
                            variant.compare_at_price.map(|value| value.to_string()),
                            variant.cost.map(|value| value.to_string()),
                            &variant.barcode,
                            variant.weight.map(|value| value.to_string()),
                            &variant.weight_unit,
                            options,
                            i32::from(index == 0),
                            created_at.to_rfc3339(),
                            created_at.to_rfc3339(),
                        ],
                    )?;
                }
            }

            let product = Product {
                id,
                name: input.name.clone(),
                slug: slug.clone(),
                description,
                status: ProductStatus::Draft,
                product_type,
                attributes: input.attributes.clone().unwrap_or_default(),
                seo: input.seo.clone(),
                created_at,
                updated_at: created_at,
            };
            let mut event = KernelOutboxEvent::domain(
                "products.created.v1",
                "product",
                id.to_string(),
                serde_json::json!({
                    "product_id": id.to_string(),
                    "name": &product.name,
                    "slug": &product.slug,
                    "status": product.status.to_string(),
                    "variants": input.variants.as_ref().map(|variants| variants.iter().map(|variant| {
                        serde_json::json!({"sku": &variant.sku, "price": variant.price.to_string()})
                    }).collect::<Vec<_>>()).unwrap_or_default(),
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = succeeded_kernel_receipt(
                command,
                policy.clone(),
                product,
                "product",
                id.to_string(),
                vec![event.id],
                now,
            );
            receipt.version_after = Some(1);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically apply `payments.create`.
    pub fn execute_create_payment(
        &self,
        command: &CommandEnvelope<CreatePayment>,
    ) -> Result<ExecutionReceipt<Payment>> {
        let mut input = command.payload.clone();
        if input.idempotency_key.is_none() {
            input.idempotency_key = Some(command.idempotency_key.clone());
        }
        // Resolved once, up front: the economic money guard runs before the
        // transaction opens, so guard, capacity check, budget check and INSERT
        // must all see the same currency.
        let currency = {
            let conn = self
                .pool
                .get()
                .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;
            resolve_currency_with_conn(input.currency, &conn)?
        };
        let run = CommandRun::prepare(
            command,
            &input,
            &self.policy,
            EnvelopeGuard::create(CREATE_PAYMENT_COMMAND)
                .with_payload_key(input.idempotency_key.as_deref()),
            "payment",
        )?
        .then_guard(|_| create_payment_guard(&input))
        .then_guard(|_| economic_money_guard(command.commitment.as_ref(), input.amount, currency))
        .then_guard(|_| {
            let counterparty = input.customer_id.map(|id| format!("customer:{id}"));
            economic_counterparty_guard(command.commitment.as_ref(), counterparty.as_deref())
        });
        let request_hash = run.request_hash.clone();
        let started_at = run.started_at;

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "payment")?
            {
                return Ok(receipt);
            }
            // Every check apply performs must run before the preview answer
            // is sealed, or a preview would promise a capture apply refuses.
            if let Some(order_id) = input.order_id {
                check_order_capture_capacity_tx(
                    tx,
                    &order_id.to_string(),
                    None,
                    input.amount,
                    currency,
                )?;
            }
            if let Some(rejection) =
                enforce_budget_tx(tx, command, input.amount, currency, !run.is_preview())?
            {
                let mut receipt = run.rejected_by(&rejection);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if run.is_preview() {
                let mut receipt = run.previewed();
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let id = Uuid::new_v4();
            let created_at = Utc::now();
            let payment_number = stateset_core::generate_payment_number();
            tx.execute(
                "INSERT INTO payments (id, payment_number, order_id, invoice_id, customer_id, status,
                 payment_method, amount, currency, amount_refunded, external_id, idempotency_key, processor,
                 card_brand, card_last4, card_exp_month, card_exp_year, billing_email, billing_name,
                 billing_address, description, metadata, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id.to_string(),
                    payment_number,
                    input.order_id.map(|value| value.to_string()),
                    input.invoice_id.map(|value| value.to_string()),
                    input.customer_id.map(|value| value.to_string()),
                    PaymentTransactionStatus::Pending.to_string(),
                    input.payment_method.to_string(),
                    input.amount.to_string(),
                    currency,
                    "0",
                    input.external_id,
                    input.idempotency_key,
                    input.processor,
                    input.card_brand.map(|value| value.to_string()),
                    input.card_last4,
                    input.card_exp_month,
                    input.card_exp_year,
                    input.billing_email,
                    input.billing_name,
                    input.billing_address,
                    input.description,
                    input.metadata,
                    created_at.to_rfc3339(),
                    created_at.to_rfc3339(),
                ],
            )?;

            let payment = tx.query_row(
                "SELECT * FROM payments WHERE id = ?",
                [id.to_string()],
                SqlitePaymentRepository::row_to_payment,
            )?;
            let event = run.event(
                "payments.created.v1",
                "payment",
                id.to_string(),
                serde_json::json!({
                    "payment_id": id.to_string(),
                    "payment_number": payment.payment_number,
                    "order_id": payment.order_id.map(|value| value.to_string()),
                    "amount": payment.amount.to_string(),
                    "currency": payment.currency.as_str(),
                    "status": payment.status.to_string(),
                }),
            );
            append_kernel_event_tx(tx, &event)?;
            let _ = started_at;
            let mut event_ids = vec![event.id];
            if let Some(order_id) = input.order_id {
                event_ids.extend(sync_order_payment_status_tx(
                    tx,
                    &order_id.to_string(),
                    created_at,
                )?);
            }
            let mut receipt =
                run.succeeded(payment, Some(id.to_string()), None, Some(1), event_ids);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically apply `payments.create_refund`.
    pub fn execute_create_refund(
        &self,
        command: &CommandEnvelope<CreateRefund>,
    ) -> Result<ExecutionReceipt<Refund>> {
        let mut input = command.payload.clone();
        if input.idempotency_key.is_none() {
            input.idempotency_key = Some(command.idempotency_key.clone());
        }
        let run = CommandRun::prepare(
            command,
            &input,
            &self.policy,
            EnvelopeGuard::create(CREATE_REFUND_COMMAND)
                .with_payload_key(input.idempotency_key.as_deref()),
            "refund",
        )?;
        let request_hash = run.request_hash.clone();
        let payment_id = input.payment_id.to_string();

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "refund")? {
                return Ok(receipt);
            }

            let snapshot = tx
                .query_row(
                    "SELECT * FROM payments WHERE id = ?",
                    [&payment_id],
                    SqlitePaymentRepository::row_to_payment,
                )
                .optional()?
                .map(|payment| {
                    let mut in_flight_refunds = rust_decimal::Decimal::ZERO;
                    let mut statement = tx.prepare(
                        "SELECT amount FROM refunds
                         WHERE payment_id = ? AND status IN ('pending', 'processing')",
                    )?;
                    let rows = statement.query_map([&payment_id], |row| {
                        let amount: String = row.get(0)?;
                        parse_decimal_row(&amount, "refund", "amount")
                    })?;
                    for row in rows {
                        in_flight_refunds += row?;
                    }
                    let open_dispute = open_dispute_for_payment(tx, &payment_id)?;
                    Ok::<_, rusqlite::Error>(RefundSnapshot {
                        payment,
                        in_flight_refunds,
                        open_dispute,
                    })
                })
                .transpose()?;
            let effects = match plan_refund(&input, snapshot.as_ref()) {
                PlanOutcome::Reject { rejection, .. } => {
                    let mut receipt = run.rejected_by(&rejection);
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                PlanOutcome::Proceed(effects) => effects,
            };
            if let Some(rejection) =
                economic_money_guard(command.commitment.as_ref(), effects.amount, effects.currency)
            {
                let mut receipt = run.rejected_by(&rejection);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let counterparty = snapshot
                .as_ref()
                .and_then(|snapshot| snapshot.payment.customer_id)
                .map(|id| format!("customer:{id}"));
            if let Some(rejection) =
                economic_counterparty_guard(command.commitment.as_ref(), counterparty.as_deref())
            {
                let mut receipt = run.rejected_by(&rejection);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Some(rejection) =
                enforce_budget_tx(tx, command, effects.amount, effects.currency, !run.is_preview())?
            {
                let mut receipt = run.rejected_by(&rejection);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if run.is_preview() {
                let mut receipt = run.previewed();
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let id = Uuid::new_v4();
            let created_at = Utc::now();
            let refund_number = stateset_core::generate_refund_number();
            tx.execute(
                "INSERT INTO refunds (id, refund_number, payment_id, status, amount, currency,
                 reason, external_id, idempotency_key, notes, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id.to_string(),
                    refund_number,
                    payment_id,
                    RefundStatus::Pending.to_string(),
                    effects.amount.to_string(),
                    effects.currency,
                    input.reason,
                    input.external_id,
                    input.idempotency_key,
                    input.notes,
                    created_at.to_rfc3339(),
                    created_at.to_rfc3339(),
                ],
            )?;
            let refund = tx.query_row(
                "SELECT * FROM refunds WHERE id = ?",
                [id.to_string()],
                SqlitePaymentRepository::row_to_refund,
            )?;
            let event = run.event(
                "payments.refund_created.v1",
                "refund",
                id.to_string(),
                serde_json::json!({
                    "refund_id": id.to_string(),
                    "refund_number": refund.refund_number,
                    "payment_id": refund.payment_id.to_string(),
                    "amount": refund.amount.to_string(),
                    "currency": refund.currency.as_str(),
                    "status": refund.status.to_string(),
                }),
            );
            append_kernel_event_tx(tx, &event)?;
            let mut receipt =
                run.succeeded(refund, Some(id.to_string()), None, Some(1), vec![event.id]);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }
}

fn succeeded_kernel_receipt<C, T>(
    command: &CommandEnvelope<C>,
    policy: stateset_core::PolicyDecisionEvidence,
    result: T,
    aggregate_type: &str,
    aggregate_id: String,
    event_ids: Vec<Uuid>,
    started_at: chrono::DateTime<Utc>,
) -> ExecutionReceipt<T> {
    succeeded_receipt(
        command,
        policy,
        result,
        aggregate_type,
        Some(aggregate_id),
        None,
        None,
        event_ids,
        started_at,
    )
}

fn sqlite_commerce_error(error: &rusqlite::Error) -> Option<&CommerceError> {
    match error {
        rusqlite::Error::ToSqlConversionFailure(source) => source.downcast_ref::<CommerceError>(),
        _ => None,
    }
}

/// Escrow (and its dispute id, if one was filed) that holds `payment_id` and
/// is currently frozen: either the escrow itself is `disputed` or a dispute
/// row for it is still open. Returns `None` when the payment is unencumbered.
fn open_dispute_for_payment(
    tx: &rusqlite::Transaction<'_>,
    payment_id: &str,
) -> rusqlite::Result<Option<(String, Option<String>)>> {
    tx.query_row(
        "SELECT e.id,
                COALESCE(e.dispute_id, (
                    SELECT d.id FROM a2a_disputes d
                    WHERE d.escrow_id = e.id
                      AND d.status IN ('filed', 'evidence_period', 'under_review', 'escalated')
                    LIMIT 1
                ))
         FROM a2a_escrows e
         WHERE e.payment_id = ?
           AND (
                e.status = 'disputed'
                OR EXISTS (
                    SELECT 1 FROM a2a_disputes d
                    WHERE d.escrow_id = e.id
                      AND d.status IN ('filed', 'evidence_period', 'under_review', 'escalated')
                )
           )
         LIMIT 1",
        [payment_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
}

/// The receipt a governed command already settles to without executing: a
/// replay of the receipt stored under its idempotency key, or the sealed
/// rejection its envelope/domain guard demands. `None` means execute.
///
/// A durable preview being promoted to apply is not settled: it continues.
fn settled_receipt_tx<C: Serialize, T: Serialize + DeserializeOwned>(
    tx: &rusqlite::Transaction<'_>,
    command: &CommandEnvelope<C>,
    run: &CommandRun<'_, C>,
    request_hash: &str,
    aggregate_type: &str,
) -> rusqlite::Result<Option<ExecutionReceipt<T>>> {
    if let Some(existing) = receipt_by_idempotency_key_tx(tx, &command.idempotency_key)?
        && let Replay::Return(stored) =
            replay_or_conflict(tx, command, request_hash, existing, aggregate_type)?
    {
        return Ok(Some(stored));
    }
    if let Some(mut receipt) = run.guard_receipt() {
        append_receipt(tx, request_hash, &mut receipt)?;
        return Ok(Some(receipt));
    }
    Ok(None)
}

fn replay_or_conflict<C, T: DeserializeOwned>(
    tx: &rusqlite::Transaction<'_>,
    command: &CommandEnvelope<C>,
    request_hash: &str,
    existing: KernelReceiptRecord,
    aggregate_type: &str,
) -> rusqlite::Result<Replay<T>> {
    let audit = sealed_audit_entry_tx(tx, &existing)?;
    resolve_replay(command, request_hash, existing, audit.as_ref(), aggregate_type)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}

fn append_receipt<T: Serialize>(
    tx: &rusqlite::Transaction<'_>,
    request_hash: &str,
    receipt: &mut ExecutionReceipt<T>,
) -> rusqlite::Result<()> {
    let record = receipt_record(request_hash, receipt)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    receipt.audit_hash = Some(append_kernel_receipt_tx(tx, &record)?);
    Ok(())
}
