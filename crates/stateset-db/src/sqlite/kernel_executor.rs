//! Envelope-aware execution for high-risk SQLite commerce commands.

mod catalog;
mod host_effect;
mod month_close;
mod repository;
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

    /// Preview or atomically apply `inventory.reserve`.
    pub fn execute_reserve_inventory(
        &self,
        command: &CommandEnvelope<ReserveInventory>,
    ) -> Result<ExecutionReceipt<InventoryReservation>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::aggregate(RESERVE_INVENTORY_COMMAND),
            "inventory_reservation",
        )?
        .then_guard(|_| reserve_inventory_guard(input))
        .then_guard(|_| economic_quantity_guard(command.commitment.as_ref(), input.quantity));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "inventory_reservation")?
            {
                return Ok(receipt);
            }

            let item_id = match tx.query_row(
                "SELECT id FROM inventory_items WHERE sku = ?",
                [&input.sku],
                |row| row.get::<_, i64>(0),
            ) {
                Ok(item_id) => item_id,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.inventory_item_not_found",
                        "inventory item does not exist",
                        RetryDisposition::Never,
                        "inventory_reservation",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            let location_id = input.location_id.unwrap_or(1);
            let balance = tx.query_row(
                "SELECT quantity_available, version FROM inventory_balances
                 WHERE item_id = ? AND location_id = ?",
                params![item_id, location_id],
                |row| {
                    let available: String = row.get(0)?;
                    Ok((
                        parse_decimal_row(&available, "inventory_balance", "quantity_available")?,
                        row.get::<_, i32>(1)?,
                    ))
                },
            );
            let (mut effective_available, version_before) = match balance {
                Ok(balance) => balance,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.inventory_balance_not_found",
                        "inventory balance does not exist at the requested location",
                        RetryDisposition::Never,
                        "inventory_reservation",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };

            let mut expired_count = 0_i32;
            let mut statement = tx.prepare(
                "SELECT quantity FROM inventory_reservations
                 WHERE item_id = ? AND location_id = ?
                   AND status IN ('pending', 'confirmed', 'allocated')
                   AND expires_at IS NOT NULL AND expires_at < ?",
            )?;
            let expired = statement.query_map(
                params![item_id, location_id, started_at.to_rfc3339()],
                |row| {
                    let quantity: String = row.get(0)?;
                    parse_decimal_row(&quantity, "inventory_reservation", "quantity")
                },
            )?;
            for quantity in expired {
                effective_available += quantity?;
                expired_count += 1;
            }
            drop(statement);

            if command.expected_version.is_some_and(|expected| expected != version_before) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "kernel.version_conflict",
                    "inventory balance version does not match expected_version",
                    RetryDisposition::AfterConflict,
                    "inventory_reservation",
                );
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if effective_available < input.quantity {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.insufficient_stock",
                    &format!("requested {}, available {}", input.quantity, effective_available),
                    RetryDisposition::Never,
                    "inventory_reservation",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "inventory_reservation");
                receipt.version_before = Some(version_before);
                receipt.version_after = Some(version_before + expired_count + 1);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let (reservation, event_id) = SqliteInventoryRepository::reserve_in_tx(tx, input)?;
            tx.execute(
                "UPDATE kernel_outbox SET command_id = ?, idempotency_key = ?,
                    principal_type = ?, principal_id = ?, correlation_id = ?, causation_id = ?
                 WHERE id = ?",
                params![
                    command.command_id.to_string(),
                    command.idempotency_key,
                    principal_kind_name(command),
                    command.principal.id,
                    command.correlation_id.map(|id| id.to_string()),
                    command.causation_id.map(|id| id.to_string()),
                    event_id.to_string(),
                ],
            )?;
            let version_after: i32 = tx.query_row(
                "SELECT version FROM inventory_balances WHERE item_id = ? AND location_id = ?",
                params![item_id, location_id],
                |row| row.get(0),
            )?;
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(reservation.clone()),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("inventory_reservation".into()),
                aggregate_id: Some(reservation.id.to_string()),
                version_before: Some(version_before),
                version_after: Some(version_after),
                event_ids: vec![event_id],
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically confirm all or part of a reservation.
    pub fn execute_confirm_inventory_reservation(
        &self,
        command: &CommandEnvelope<ConfirmInventoryReservation>,
    ) -> Result<ExecutionReceipt<InventoryReservation>> {
        self.execute_inventory_lifecycle(
            command,
            command.payload.reservation_id,
            CONFIRM_RESERVATION_COMMAND,
            InventoryLifecycleAction::Confirm(command.payload.quantity),
        )
    }

    /// Preview or atomically release a reservation.
    pub fn execute_release_inventory_reservation(
        &self,
        command: &CommandEnvelope<ReleaseInventoryReservation>,
    ) -> Result<ExecutionReceipt<InventoryReservation>> {
        self.execute_inventory_lifecycle(
            command,
            command.payload.reservation_id,
            RELEASE_RESERVATION_COMMAND,
            InventoryLifecycleAction::Release,
        )
    }

    fn execute_inventory_lifecycle<C: Serialize>(
        &self,
        command: &CommandEnvelope<C>,
        reservation_id: Uuid,
        expected_command_type: &str,
        action: InventoryLifecycleAction,
    ) -> Result<ExecutionReceipt<InventoryReservation>> {
        let confirm_quantity = match action {
            InventoryLifecycleAction::Confirm(quantity) => quantity,
            InventoryLifecycleAction::Release => None,
        };
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::aggregate(expected_command_type),
            "inventory_reservation",
        )?
        .then_guard(|_| reservation_lifecycle_guard(reservation_id, confirm_quantity));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "inventory_reservation")?
            {
                return Ok(receipt);
            }

            let reservation = match load_inventory_reservation_tx(tx, reservation_id)? {
                Some(reservation) => reservation,
                None => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.reservation_not_found",
                        "inventory reservation does not exist",
                        RetryDisposition::Never,
                        "inventory_reservation",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
            };
            let version_before: i32 = tx.query_row(
                "SELECT version FROM inventory_balances WHERE item_id = ? AND location_id = ?",
                params![reservation.item_id, reservation.location_id],
                |row| row.get(0),
            )?;
            if command.expected_version.is_some_and(|expected| expected != version_before) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "kernel.version_conflict",
                    "inventory balance version does not match expected_version",
                    RetryDisposition::AfterConflict,
                    "inventory_reservation",
                );
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if matches!(action, InventoryLifecycleAction::Confirm(_))
                && matches!(
                    reservation.status,
                    ReservationStatus::Released | ReservationStatus::Cancelled
                )
            {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.reservation_not_confirmable",
                    "released or cancelled reservations cannot be confirmed",
                    RetryDisposition::Never,
                    "inventory_reservation",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if matches!(action, InventoryLifecycleAction::Confirm(Some(_)))
                && reservation.status == ReservationStatus::Confirmed
            {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.reservation_not_confirmable",
                    "an already-confirmed reservation cannot be partially confirmed",
                    RetryDisposition::Never,
                    "inventory_reservation",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            // A confirmation moves the held units into allocated stock, so the
            // declared quantity must bind to what is confirmed. The repository
            // clamps an over-request to the reservation (`quantity >= reserved`
            // confirms in full), so the figure the domain acts on is the
            // minimum of the two — binding to the raw payload amount would let
            // a commitment declare 1000 for a movement of 10.
            if let InventoryLifecycleAction::Confirm(quantity) = action
                && let Some(rejection) = economic_quantity_guard(
                    command.commitment.as_ref(),
                    quantity.map_or(reservation.quantity, |declared| {
                        declared.min(reservation.quantity)
                    }),
                )
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(reservation_id.to_string());
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let changes_balance = reservation_changes_balance(
                reservation.status,
                matches!(action, InventoryLifecycleAction::Release),
                reservation.expires_at.is_some_and(|expiry| expiry < started_at),
            );
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "inventory_reservation");
                receipt.result = Some(reservation);
                receipt.version_before = Some(version_before);
                receipt.version_after = Some(version_before + i32::from(changes_balance));
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            match action {
                InventoryLifecycleAction::Confirm(Some(quantity)) => {
                    SqliteInventoryRepository::confirm_reservation_quantity_in_tx_with_now(
                        tx,
                        reservation_id,
                        quantity,
                        started_at,
                    )?;
                }
                InventoryLifecycleAction::Confirm(None) => {
                    SqliteInventoryRepository::confirm_reservation_in_tx_with_now(
                        tx,
                        reservation_id,
                        started_at,
                    )?;
                }
                InventoryLifecycleAction::Release => {
                    SqliteInventoryRepository::release_reservation_in_tx(tx, reservation_id)?;
                }
            }

            let event_id =
                find_inventory_lifecycle_event_tx(tx, reservation_id, started_at, action)?;
            if let Some(event_id) = event_id {
                tx.execute(
                    "UPDATE kernel_outbox SET command_id = ?, idempotency_key = ?,
                        principal_type = ?, principal_id = ?, correlation_id = ?, causation_id = ?
                     WHERE id = ?",
                    params![
                        command.command_id.to_string(),
                        command.idempotency_key,
                        principal_kind_name(command),
                        command.principal.id,
                        command.correlation_id.map(|id| id.to_string()),
                        command.causation_id.map(|id| id.to_string()),
                        event_id.to_string(),
                    ],
                )?;
            }
            let result_id = event_id
                .and_then(|event_id| {
                    tx.query_row(
                        "SELECT aggregate_id FROM kernel_outbox WHERE id = ?",
                        [event_id.to_string()],
                        |row| row.get::<_, String>(0),
                    )
                    .ok()
                })
                .and_then(|id| Uuid::parse_str(&id).ok())
                .unwrap_or(reservation_id);
            let result = load_inventory_reservation_tx(tx, result_id)?.ok_or_else(|| {
                rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::ReservationNotFound(result_id),
                ))
            })?;
            let version_after: i32 = tx.query_row(
                "SELECT version FROM inventory_balances WHERE item_id = ? AND location_id = ?",
                params![reservation.item_id, reservation.location_id],
                |row| row.get(0),
            )?;
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(result.clone()),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("inventory_reservation".into()),
                aggregate_id: Some(result.id.to_string()),
                version_before: Some(version_before),
                version_after: Some(version_after),
                event_ids: event_id.into_iter().collect(),
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically apply an order state-machine transition.
    ///
    /// Cancellations honour the same money rule as
    /// `OrderRepository::update`: captured money must be refunded (or
    /// `void_payments` set to void in-flight payments) before the order can
    /// be cancelled, and every inventory hold is released atomically.
    pub fn execute_transition_order(
        &self,
        command: &CommandEnvelope<TransitionOrder>,
    ) -> Result<ExecutionReceipt<Order>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::aggregate(TRANSITION_ORDER_COMMAND),
            "order",
        )?
        .then_guard(|_| transition_order_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let started_at = run.started_at;
        let order_id = command.payload.order_id.to_string();

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "order")? {
                return Ok(receipt);
            }

            let snapshot = tx
                .query_row(
                    "SELECT * FROM orders WHERE id = ?",
                    [&order_id],
                    SqliteOrderRepository::row_to_order,
                )
                .optional()?
                .map(|mut order| {
                    order.items = SqliteOrderRepository::load_order_items_with_conn(tx, order.id)
                        .map_err(to_sql_err)?;
                    let open_captures = if command.payload.status == OrderStatus::Cancelled {
                        open_captures_for_order_conn(tx, &order_id)?
                    } else {
                        Vec::new()
                    };
                    Ok::<_, rusqlite::Error>(OrderTransitionSnapshot { order, open_captures })
                })
                .transpose()?;
            let effects = match plan_order_transition(command, snapshot.as_ref()) {
                PlanOutcome::Reject { rejection, version_before, aggregate_id } => {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.version_before = version_before;
                    receipt.aggregate_id = aggregate_id;
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                PlanOutcome::Proceed(effects) => effects,
            };
            let Some(OrderTransitionSnapshot { order, .. }) = snapshot else {
                return Err(to_sql_err(CommerceError::Internal(
                    "order transition planned without a loaded order".into(),
                )));
            };
            let version_before = effects.version_before;
            if run.is_preview() {
                let mut receipt = run.previewed();
                receipt.aggregate_id = Some(order_id.clone());
                receipt.result = Some(order);
                receipt.version_before = Some(version_before);
                receipt.version_after = Some(version_before + 1);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            // Void first: the voids change the payment ledger the order's
            // money status is derived from, and the derived value belongs in
            // the same UPDATE (one version bump). A command never declares a
            // payment status (`transition_order_guard` refuses one).
            let mut voided_payment_ids = Vec::new();
            if effects.void_in_flight_payments {
                voided_payment_ids =
                    void_in_flight_payments_for_order_conn(tx, &order_id, started_at)?;
            }
            let next_payment_status = if voided_payment_ids.is_empty() {
                effects.next_payment_status
            } else {
                derive_order_payment_status_conn(
                    tx,
                    &order_id,
                    order.total_amount,
                    effects.next_payment_status,
                )?
            };
            let next_fulfillment_status = FulfillmentStatus::for_order_status(effects.next_status)
                .unwrap_or(order.fulfillment_status);
            let rows = tx.execute(
                "UPDATE orders SET status = ?, payment_status = ?, fulfillment_status = ?,
                        updated_at = ?, version = version + 1 WHERE id = ? AND version = ?",
                params![
                    effects.next_status.to_string(),
                    next_payment_status.to_string(),
                    next_fulfillment_status.to_string(),
                    started_at.to_rfc3339(),
                    order_id,
                    version_before,
                ],
            )?;
            if rows == 0 {
                return Err(to_sql_err(CommerceError::VersionConflict {
                    entity: "order".into(),
                    id: order_id.clone(),
                    expected_version: version_before,
                }));
            }
            let mut related_event_ids = Vec::new();
            if effects.release_holds {
                let reservation_ids =
                    SqliteInventoryRepository::list_reservation_ids_by_reference_in_tx(
                        tx, "order", &order_id,
                    )?;
                for reservation_id in reservation_ids {
                    SqliteInventoryRepository::release_reservation_in_tx(tx, reservation_id)?;
                    let event_id = tx.query_row(
                        "SELECT id FROM kernel_outbox
                         WHERE event_type = 'inventory.reservation_released.v1'
                           AND aggregate_id = ? AND created_at >= ?
                         ORDER BY rowid DESC LIMIT 1",
                        params![reservation_id.to_string(), started_at.to_rfc3339()],
                        |row| parse_uuid_row(&row.get::<_, String>(0)?, "kernel_outbox", "id"),
                    );
                    if let Ok(event_id) = event_id {
                        tx.execute(
                            "UPDATE kernel_outbox SET command_id = ?, idempotency_key = ?,
                                principal_type = ?, principal_id = ?, correlation_id = ?, causation_id = ?
                             WHERE id = ?",
                            params![
                                command.command_id.to_string(), command.idempotency_key,
                                principal_kind_name(command), command.principal.id,
                                command.correlation_id.map(|id| id.to_string()),
                                command.causation_id.map(|id| id.to_string()), event_id.to_string(),
                            ],
                        )?;
                        related_event_ids.push(event_id);
                    }
                }
                cancel_backorders_for_order_in_tx(tx, command.payload.order_id.into_uuid())?;
            }
            let outstanding_payment_ids: Vec<String> = effects
                .outstanding_capture_ids
                .iter()
                .filter(|id| !voided_payment_ids.contains(id))
                .map(ToString::to_string)
                .collect();

            let event = run.event(
                "orders.updated.v1",
                "order",
                order_id.clone(),
                serde_json::json!({
                    "order_id": order_id,
                    "status_before": effects.status_before.to_string(),
                    "status_after": effects.next_status.to_string(),
                    "payment_status_before": effects.payment_status_before.to_string(),
                    "payment_status_after": next_payment_status.to_string(),
                    "fulfillment_status_after": next_fulfillment_status.to_string(),
                    "version_before": version_before,
                    "version_after": version_before + 1,
                    "total_amount": order.total_amount.to_string(),
                    "void_payments": command.payload.void_payments,
                    "voided_payment_ids": voided_payment_ids.iter().map(ToString::to_string).collect::<Vec<_>>(),
                    "outstanding_payment_ids": outstanding_payment_ids,
                }),
            );
            append_kernel_event_tx(tx, &event)?;
            related_event_ids.push(event.id);

            let mut order = tx.query_row(
                "SELECT * FROM orders WHERE id = ?",
                [&order_id],
                SqliteOrderRepository::row_to_order,
            )?;
            order.items = SqliteOrderRepository::load_order_items_with_conn(tx, order.id)
                .map_err(to_sql_err)?;
            let version_after = order.version;
            let mut receipt = run.succeeded(
                order,
                Some(order_id.clone()),
                Some(version_before),
                Some(version_after),
                related_event_ids,
            );
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically ship all or selected order-line quantities.
    ///
    /// A reservation that expires while it is being confirmed rolls the
    /// shipment back to its savepoint and seals a
    /// `commerce.reservation_expired` rejection instead of failing the call.
    pub fn execute_ship_order(
        &self,
        command: &CommandEnvelope<ShipOrderCommand>,
    ) -> Result<ExecutionReceipt<Order>> {
        self.execute_ship_order_inventory(command, false)
    }

    /// Atomically ship all or selected units of a paid order and consume its reserved stock.
    pub fn execute_ship_reserved_order(
        &self,
        command: &CommandEnvelope<ShipOrderCommand>,
    ) -> Result<ExecutionReceipt<Order>> {
        self.execute_ship_order_inventory(command, true)
    }

    fn execute_ship_order_inventory(
        &self,
        command: &CommandEnvelope<ShipOrderCommand>,
        consume_stock: bool,
    ) -> Result<ExecutionReceipt<Order>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::aggregate(if consume_stock {
                "orders.ship_reserved"
            } else {
                SHIP_ORDER_COMMAND
            }),
            "order",
        )?
        .then_guard(|_| ship_order_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let started_at = run.started_at;
        let order_id = command.payload.order_id.to_string();

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "order")? {
                return Ok(receipt);
            }
            let lines = command.payload.lines.as_deref().unwrap_or_default();
            let mode = if lines.is_empty() { ShipMode::All } else { ShipMode::Lines(lines) };
            let snapshot = tx
                .query_row(
                    "SELECT * FROM orders WHERE id = ?",
                    [&order_id],
                    SqliteOrderRepository::row_to_order,
                )
                .optional()?
                .map(|mut order| {
                    order.items = SqliteOrderRepository::load_order_items_with_conn(tx, order.id)
                        .map_err(to_sql_err)?;
                    let shipment = SqliteOrderRepository::plan_shipment_in_tx(
                        tx,
                        command.payload.order_id,
                        &mode,
                    )
                    .map_err(|error| error.to_string());
                    let expired_reservation = tx
                        .query_row(
                            "SELECT id FROM inventory_reservations
                             WHERE reference_type = 'order' AND reference_id = ?
                               AND status IN ('pending', 'confirmed', 'allocated')
                               AND expires_at IS NOT NULL AND expires_at < ? LIMIT 1",
                            params![order_id, started_at.to_rfc3339()],
                            |row| row.get::<_, String>(0),
                        )
                        .optional()?
                        .is_some();
                    Ok::<_, rusqlite::Error>(ShipOrderSnapshot {
                        order,
                        shipment,
                        expired_reservation,
                    })
                })
                .transpose()?;
            let effects = match plan_ship_order(command, snapshot.as_ref()) {
                PlanOutcome::Reject { rejection, version_before, aggregate_id } => {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.version_before = version_before;
                    receipt.aggregate_id = aggregate_id;
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                PlanOutcome::Proceed(effects) => effects,
            };
            let Some(ShipOrderSnapshot { order, .. }) = snapshot else {
                return Err(to_sql_err(CommerceError::Internal(
                    "shipment planned without a loaded order".into(),
                )));
            };
            let version_before = effects.version_before;
            // The units this shipment will actually move, whether the command
            // named lines or asked to ship the remainder of the order.
            if let Some(rejection) = economic_quantity_guard(
                command.commitment.as_ref(),
                shipped_units(effects.deltas.iter().map(|delta| delta.delta)),
            ) {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(order_id.clone());
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let stock = if consume_stock {
                let mut tracked = Vec::new();
                for item in &order.items {
                    if tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM inventory_items WHERE sku=?)",
                        [&item.sku],
                        |row| row.get::<_, bool>(0),
                    )? {
                        tracked.push(item.sku.clone());
                    }
                }
                let mut stmt = tx.prepare(
                    "SELECT r.id, i.sku, r.quantity, r.item_id, r.location_id,
                            b.quantity_on_hand, b.quantity_allocated, r.expires_at, b.quantity_available, r.order_item_id
                     FROM inventory_reservations r JOIN inventory_items i ON i.id=r.item_id
                     JOIN inventory_balances b ON b.item_id=r.item_id AND b.location_id=r.location_id
                     WHERE r.reference_type='order' AND r.reference_id=?
                       AND r.status IN ('pending','confirmed','allocated')
                     ORDER BY r.item_id, r.location_id, r.id")?;
                let rows = stmt
                    .query_map([&order_id], |row| {
                        Ok(ReservedShipmentStock {
                            id: parse_uuid_row(
                                &row.get::<_, String>(0)?,
                                "inventory_reservations",
                                "id",
                            )?,
                            order_item_id: row.get(9)?,
                            sku: row.get(1)?,
                            quantity: parse_decimal_row(
                                &row.get::<_, String>(2)?,
                                "inventory_reservations",
                                "quantity",
                            )?,
                            item_id: row.get(3)?,
                            location_id: row.get(4)?,
                            on_hand: parse_decimal_row(
                                &row.get::<_, String>(5)?,
                                "inventory_balances",
                                "quantity_on_hand",
                            )?,
                            allocated: parse_decimal_row(
                                &row.get::<_, String>(6)?,
                                "inventory_balances",
                                "quantity_allocated",
                            )?,
                            expires_at: parse_datetime_opt_row(
                                row.get(7)?,
                                "inventory_reservations",
                                "expires_at",
                            )?,
                            available: parse_decimal_row(
                                &row.get::<_, String>(8)?,
                                "inventory_balances",
                                "quantity_available",
                            )?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                let previous = if order.items.iter().any(|item| item.shipped_quantity > 0) {
                    let raw: Option<String> = tx.query_row(
                        "SELECT json_extract(receipt, '$.result') FROM kernel_receipts
                         WHERE command_type='orders.ship_reserved' AND status='succeeded'
                           AND json_extract(receipt, '$.result.id')=?
                         ORDER BY CAST(json_extract(receipt, '$.version_after') AS INTEGER) DESC LIMIT 1",
                        [&order_id], |row| row.get(0),
                    ).optional()?;
                    raw.map(|raw| serde_json::from_str::<Order>(&raw)).transpose().map_err(
                        |error| {
                            rusqlite::Error::FromSqlConversionFailure(
                                0,
                                rusqlite::types::Type::Text,
                                Box::new(error),
                            )
                        },
                    )?
                } else {
                    None
                };
                let deltas: Vec<_> = effects
                    .deltas
                    .iter()
                    .map(|delta| (delta.item_id.clone(), delta.delta))
                    .collect();
                match plan_reserved_stock(&order, &tracked, &rows, &deltas, previous.as_ref()) {
                    Ok(stock) => stock,
                    Err(rejection) => {
                        let mut receipt = run.rejected_by(&rejection);
                        receipt.aggregate_id = Some(order_id.clone());
                        receipt.version_before = Some(version_before);
                        append_receipt(tx, &request_hash, &mut receipt)?;
                        return Ok(receipt);
                    }
                }
            } else {
                Vec::new()
            };
            if run.is_preview() {
                let mut receipt = run.previewed();
                receipt.aggregate_id = Some(order_id.clone());
                receipt.result = Some(order);
                receipt.version_before = Some(version_before);
                receipt.version_after = Some(version_before + 1);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let reservation_ids =
                SqliteInventoryRepository::list_reservation_ids_by_reference_in_tx(
                    tx, "order", &order_id,
                )?;
            tx.execute_batch("SAVEPOINT kernel_ship")?;
            let mut stock_event_ids = Vec::new();
            if consume_stock {
                for row in &stock {
                    let event_id = SqliteInventoryRepository::fulfil_reservation_in_tx(
                        tx,
                        row.id,
                        row.quantity,
                        "governed reserved order shipment",
                        started_at,
                    )
                    .map_err(to_sql_err)?;
                    stock_event_ids.push(event_id);
                }
            } else if SqliteOrderRepository::confirm_shipped_reservations_in_tx(
                tx,
                command.payload.order_id,
                &mode,
                &effects.deltas,
                started_at,
            )?
            .is_some()
            {
                tx.execute_batch("ROLLBACK TO kernel_ship; RELEASE kernel_ship")?;
                let mut receipt = run.rejected_by(&reservation_expired_during_shipment());
                receipt.aggregate_id = Some(order_id.clone());
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            tx.execute_batch("RELEASE kernel_ship")?;
            for delta in effects.deltas.iter().filter(|d| d.delta > 0) {
                tx.execute(
                    "UPDATE order_items SET shipped_quantity = shipped_quantity + ? WHERE id = ?",
                    params![delta.delta, delta.item_id],
                )?;
            }
            let next_fulfillment_status =
                FulfillmentStatus::for_order_status(effects.resolved_status)
                    .unwrap_or(order.fulfillment_status);
            let rows = tx.execute(
                "UPDATE orders SET status = ?, fulfillment_status = ?,
                        tracking_number = COALESCE(?, tracking_number),
                        updated_at = ?, version = version + 1 WHERE id = ? AND version = ?",
                params![
                    effects.resolved_status.to_string(),
                    next_fulfillment_status.to_string(),
                    command.payload.tracking_number,
                    started_at.to_rfc3339(),
                    order_id,
                    version_before
                ],
            )?;
            if rows == 0 {
                return Err(to_sql_err(CommerceError::VersionConflict {
                    entity: "order".into(),
                    id: order_id.clone(),
                    expected_version: version_before,
                }));
            }
            let mut event_ids = stock_event_ids;
            // Stock consumption returns its exact event IDs. A timestamp range
            // can include a previous dispatch that committed while this caller
            // waited for the order lock, and must never relink that history.
            if !consume_stock {
                for reservation_id in reservation_ids {
                    let mut stmt = tx.prepare(
                        "SELECT id FROM kernel_outbox WHERE created_at >= ?
                           AND event_type = 'inventory.reservation_confirmed.v1'
                           AND (aggregate_id = ? OR json_extract(payload, '$.source_reservation_id') = ?)
                         ORDER BY rowid",
                    )?;
                    let ids = stmt.query_map(
                        params![
                            started_at.to_rfc3339(),
                            reservation_id.to_string(),
                            reservation_id.to_string()
                        ],
                        |row| parse_uuid_row(&row.get::<_, String>(0)?, "kernel_outbox", "id"),
                    )?;
                    for event_id in ids {
                        let event_id = event_id?;
                        if !event_ids.contains(&event_id) {
                            event_ids.push(event_id);
                        }
                    }
                }
            }
            for event_id in &event_ids {
                tx.execute("UPDATE kernel_outbox SET command_id = ?, idempotency_key = ?, principal_type = ?, principal_id = ?, correlation_id = ?, causation_id = ? WHERE id = ?",
                    params![command.command_id.to_string(), command.idempotency_key, principal_kind_name(command), command.principal.id,
                        command.correlation_id.map(|id| id.to_string()), command.causation_id.map(|id| id.to_string()), event_id.to_string()])?;
            }
            // Same rule as `OrderRepository::ship`: a full shipment carries
            // the order's open shipment records to `shipped`, and their facts
            // carry this command's context like the reservation facts above.
            if effects.resolved_status == OrderStatus::Shipped
                && effects.status_before != OrderStatus::Shipped
            {
                let tracking =
                    command.payload.tracking_number.as_deref().or(order.tracking_number.as_deref());
                for event_id in super::shipments::ship_open_shipments_for_order_in_tx(
                    tx, &order_id, tracking, started_at,
                )? {
                    tx.execute("UPDATE kernel_outbox SET command_id = ?, idempotency_key = ?, principal_type = ?, principal_id = ?, correlation_id = ?, causation_id = ? WHERE id = ?",
                        params![command.command_id.to_string(), command.idempotency_key, principal_kind_name(command), command.principal.id,
                            command.correlation_id.map(|id| id.to_string()), command.causation_id.map(|id| id.to_string()), event_id.to_string()])?;
                    event_ids.push(event_id);
                }
            }
            let event = run.event(
                "orders.updated.v1",
                "order",
                order_id.clone(),
                serde_json::json!({
                    "order_id": order_id, "status_before": effects.status_before.to_string(),
                    "status_after": effects.resolved_status.to_string(), "payment_status_before": order.payment_status.to_string(),
                    "payment_status_after": order.payment_status.to_string(), "fulfillment_status_after": next_fulfillment_status.to_string(),
                    "version_before": version_before, "version_after": version_before + 1, "total_amount": order.total_amount.to_string(),
                }),
            );
            append_kernel_event_tx(tx, &event)?;
            event_ids.push(event.id);
            let mut order = tx.query_row(
                "SELECT * FROM orders WHERE id = ?",
                [&order_id],
                SqliteOrderRepository::row_to_order,
            )?;
            order.items = SqliteOrderRepository::load_order_items_with_conn(tx, order.id)
                .map_err(to_sql_err)?;
            let version_after = order.version;
            let mut receipt = run.succeeded(
                order,
                Some(order_id.clone()),
                Some(version_before),
                Some(version_after),
                event_ids,
            );
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically apply a return state-machine transition.
    pub fn execute_transition_return(
        &self,
        command: &CommandEnvelope<TransitionReturn>,
    ) -> Result<ExecutionReceipt<Return>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::aggregate(TRANSITION_RETURN_COMMAND),
            "return",
        )?
        .then_guard(|_| transition_return_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "return")? {
                return Ok(receipt);
            }
            let mut returned = match tx.query_row(
                "SELECT * FROM returns WHERE id = ?",
                [command.payload.return_id.to_string()],
                SqliteReturnRepository::row_to_return,
            ) {
                Ok(value) => value,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.return_not_found",
                        "return does not exist",
                        RetryDisposition::Never,
                        "return",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(e) => return Err(e),
            };
            let mut stmt = tx.prepare(
                "SELECT id, return_id, order_item_id, sku, name, quantity, condition,
                        refund_amount, disposition, disposition_at, disposition_by,
                        lot_id, serial_ids
                 FROM return_items WHERE return_id = ? ORDER BY rowid",
            )?;
            returned.items = stmt
                .query_map([command.payload.return_id.to_string()], row_to_return_item)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            drop(stmt);
            let version_before = returned.version;
            if command.expected_version.is_some_and(|v| v != version_before) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "kernel.version_conflict",
                    "return version does not match expected_version",
                    RetryDisposition::AfterConflict,
                    "return",
                );
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if !returned.status.can_transition_to(command.payload.status) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.invalid_return_status_transition",
                    &format!(
                        "return cannot transition from {} to {}",
                        returned.status, command.payload.status
                    ),
                    RetryDisposition::Never,
                    "return",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "return");
                receipt.result = Some(returned);
                receipt.version_before = Some(version_before);
                receipt.version_after = Some(version_before + 1);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let changed = tx.execute(
                "UPDATE returns SET status = ?, updated_at = ?, version = version + 1
                 WHERE id = ? AND version = ?",
                params![
                    command.payload.status.to_string(),
                    started_at.to_rfc3339(),
                    command.payload.return_id.to_string(),
                    version_before
                ],
            )?;
            if changed == 0 {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::VersionConflict {
                        entity: "return".into(),
                        id: command.payload.return_id.to_string(),
                        expected_version: version_before,
                    },
                )));
            }
            let mut event = KernelOutboxEvent::domain(
                "returns.updated.v1",
                "return",
                command.payload.return_id.to_string(),
                serde_json::json!({"return_id": command.payload.return_id.to_string(),
                    "status_before": returned.status.to_string(), "status_after": command.payload.status.to_string(),
                    "version_before": version_before, "version_after": version_before + 1,
                    "refund_amount": returned.refund_amount.map(|amount| amount.to_string())}),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            returned = tx.query_row(
                "SELECT * FROM returns WHERE id = ?",
                [command.payload.return_id.to_string()],
                SqliteReturnRepository::row_to_return,
            )?;
            let mut stmt = tx.prepare(
                "SELECT id, return_id, order_item_id, sku, name, quantity, condition,
                        refund_amount, disposition, disposition_at, disposition_by,
                        lot_id, serial_ids
                 FROM return_items WHERE return_id = ? ORDER BY rowid",
            )?;
            returned.items = stmt
                .query_map([command.payload.return_id.to_string()], row_to_return_item)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            drop(stmt);
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(returned.clone()),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("return".into()),
                aggregate_id: Some(returned.id.to_string()),
                version_before: Some(version_before),
                version_after: Some(returned.version),
                event_ids: vec![event.id],
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically create an A2A escrow in `created` status.
    pub fn execute_create_a2a_escrow(
        &self,
        command: &CommandEnvelope<CreateA2AEscrow>,
    ) -> Result<ExecutionReceipt<A2AEscrow>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::create(CREATE_A2A_ESCROW_COMMAND),
            "a2a_escrow",
        )?
        .require_tenant_scope()
        .then_guard(|run| create_escrow_guard(input, run.started_at))
        .then_guard(|_| {
            economic_asset_guard(
                command.commitment.as_ref(),
                input.amount,
                &canonical_escrow_asset(&input.asset),
            )
        });
        let request_hash = run.request_hash.clone();
        let started_at = run.started_at;

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_escrow")?
            {
                return Ok(receipt);
            }
            if run.is_preview() {
                let mut receipt = run.previewed();
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let id = Uuid::new_v4().to_string();
            let created = A2AEscrow {
                id: id.clone(),
                tenant_id: run.tenant_scope().0.to_string(),
                store_id: run.tenant_scope().1.to_string(),
                status: A2AEscrowStatus::Created,
                quote_id: input.quote_id.clone(),
                payment_id: input.payment_id.clone(),
                buyer_address: input.buyer_address.clone(),
                seller_address: input.seller_address.clone(),
                amount: escrow_legacy_amount(input).ok_or_else(|| {
                    to_sql_err(CommerceError::ValidationError(
                        "escrow amount cannot be represented in legacy minor units".into(),
                    ))
                })?,
                amount_decimal: input.amount,
                asset: canonical_escrow_asset(&input.asset),
                network: input.network.clone(),
                release_conditions: input.release_conditions.clone(),
                funded_at: None,
                released_at: None,
                disputed_at: None,
                dispute_id: None,
                expires_at: input.expires_at,
                auto_release_after: input.auto_release_after,
                metadata: input.metadata.clone(),
                created_at: started_at,
                updated_at: started_at,
            };
            let release_conditions = serde_json::to_string(&created.release_conditions)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            let metadata = created
                .metadata
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            tx.execute(
                "INSERT INTO a2a_escrows (
                    id, status, quote_id, payment_id, buyer_address, seller_address,
                    amount, amount_decimal, asset, network, release_conditions,
                    funded_at, released_at, disputed_at, dispute_id, expires_at,
                    auto_release_after, metadata, created_at, updated_at, tenant_id, store_id
                 ) VALUES (?, 'created', ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, NULL, NULL, NULL, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    &created.id,
                    &created.quote_id,
                    &created.payment_id,
                    &created.buyer_address,
                    &created.seller_address,
                    created.amount,
                    created.amount_decimal.to_string(),
                    &created.asset,
                    &created.network,
                    release_conditions,
                    created.expires_at.to_rfc3339(),
                    created.auto_release_after.map(|value| value.to_rfc3339()),
                    metadata,
                    created.created_at.to_rfc3339(),
                    created.updated_at.to_rfc3339(),
                    &created.tenant_id,
                    &created.store_id,
                ],
            )?;
            let event = run.event(
                "a2a.escrow_created.v1",
                "a2a_escrow",
                id.clone(),
                serde_json::json!({
                    "escrow_id": &created.id,
                    "quote_id": &created.quote_id,
                    "payment_id": &created.payment_id,
                    "buyer_address": &created.buyer_address,
                    "seller_address": &created.seller_address,
                    "amount_decimal": created.amount_decimal.to_string(),
                    "asset": &created.asset,
                    "network": &created.network,
                    "status": "created",
                }),
            );
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = run.succeeded(created, Some(id), None, None, vec![event.id]);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically move a created A2A escrow into active custody.
    pub fn execute_fund_a2a_escrow(
        &self,
        command: &CommandEnvelope<FundA2AEscrow>,
    ) -> Result<ExecutionReceipt<A2AEscrow>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(FUND_A2A_ESCROW_COMMAND, ESCROW_UNVERSIONED),
            "a2a_escrow",
        )?
        .require_tenant_scope()
        .then_guard(|_| escrow_id_guard(&command.payload.escrow_id));
        let request_hash = run.request_hash.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_escrow")?
            {
                return Ok(receipt);
            }
            let loaded = load_a2a_escrow_sqlite(
                tx,
                &command.payload.escrow_id,
                run.tenant_scope().0,
                run.tenant_scope().1,
            )
            .optional()?;
            let escrow = match plan_fund_escrow(loaded, started_at) {
                PlanOutcome::Reject { rejection, aggregate_id, .. } => {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.aggregate_id = aggregate_id;
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                PlanOutcome::Proceed(escrow) => escrow,
            };
            if let Some(rejection) = economic_asset_guard(
                command.commitment.as_ref(),
                escrow.amount_decimal,
                &escrow.asset,
            ) {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if run.is_preview() {
                let mut receipt = run.previewed();
                receipt.aggregate_id = Some(escrow.id.clone());
                receipt.result = Some(escrow);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if tx.execute(
                "UPDATE a2a_escrows SET status = 'active', funded_at = ?, updated_at = ?
                 WHERE id = ? AND status = 'created'",
                params![started_at.to_rfc3339(), started_at.to_rfc3339(), &escrow.id],
            )? == 0
            {
                return Err(to_sql_err(CommerceError::Conflict(
                    "A2A escrow was modified concurrently".into(),
                )));
            }
            let mut event =
                a2a_transition_event(command, &escrow, "a2a.escrow_funded.v1", "active", None);
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let aggregate_id = escrow.id.clone();
            let mut receipt = run.succeeded(escrow, Some(aggregate_id), None, None, vec![event.id]);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically freeze an active escrow for dispute resolution.
    pub fn execute_dispute_a2a_escrow(
        &self,
        command: &CommandEnvelope<DisputeA2AEscrow>,
    ) -> Result<ExecutionReceipt<A2AEscrow>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(DISPUTE_A2A_ESCROW_COMMAND, ESCROW_UNVERSIONED),
            "a2a_escrow",
        )?
        .require_tenant_scope()
        .then_guard(|_| dispute_escrow_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_escrow")?
            {
                return Ok(receipt);
            }
            let mut escrow = match load_a2a_escrow_sqlite(
                tx,
                &command.payload.escrow_id,
                run.tenant_scope().0,
                run.tenant_scope().1,
            ) {
                Ok(escrow) => escrow,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.a2a.escrow_not_found",
                        "A2A escrow does not exist",
                        RetryDisposition::Never,
                        "a2a_escrow",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if !matches!(escrow.status, A2AEscrowStatus::Funded | A2AEscrowStatus::Active) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_not_disputable",
                    &format!("cannot dispute escrow in {} status", escrow.status),
                    RetryDisposition::Never,
                    "a2a_escrow",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            escrow.status = A2AEscrowStatus::Disputed;
            escrow.disputed_at = Some(started_at);
            escrow.updated_at = started_at;
            let mut metadata = escrow
                .metadata
                .take()
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_default();
            metadata.insert(
                "dispute".into(),
                serde_json::json!({
                    "reason": command.payload.reason,
                    "category": command.payload.category,
                    "disputed_at": started_at,
                    "principal_id": command.principal.id,
                }),
            );
            escrow.metadata = Some(serde_json::Value::Object(metadata));
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_escrow");
                receipt.aggregate_id = Some(escrow.id.clone());
                receipt.result = Some(escrow);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let metadata = serde_json::to_string(&escrow.metadata)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            if tx.execute(
                "UPDATE a2a_escrows
                 SET status = 'disputed', disputed_at = ?, metadata = ?, updated_at = ?
                 WHERE id = ? AND status IN ('funded', 'active')",
                params![started_at.to_rfc3339(), metadata, started_at.to_rfc3339(), &escrow.id],
            )? == 0
            {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("A2A escrow was modified concurrently".into()),
                )));
            }
            let mut event = a2a_transition_event(
                command,
                &escrow,
                "a2a.escrow_disputed.v1",
                "disputed",
                Some(&command.payload.reason),
            );
            event.payload["category"] = serde_json::json!(command.payload.category);
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt =
                succeeded_a2a_receipt(command, policy.clone(), escrow, event.id, started_at);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically file a tenant-scoped dispute and freeze its escrow.
    pub fn execute_file_a2a_dispute(
        &self,
        command: &CommandEnvelope<FileA2ADispute>,
    ) -> Result<ExecutionReceipt<A2ADispute>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(FILE_A2A_DISPUTE_COMMAND, ESCROW_UNVERSIONED),
            "a2a_dispute",
        )?
        .require_tenant_scope()
        .then_guard(|run| {
            file_dispute_guard(
                input,
                run.started_at,
                principal_controls_address(command, &input.claimant_address),
            )
        });
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_dispute")?
            {
                return Ok(receipt);
            }
            let tenant_id = run.tenant_scope().0;
            let store_id = run.tenant_scope().1;
            let escrow = match load_a2a_escrow_sqlite(tx, &input.escrow_id, tenant_id, store_id) {
                Ok(value) => value,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.a2a.escrow_not_found",
                        "A2A escrow does not exist in the command scope",
                        RetryDisposition::Never,
                        "a2a_dispute",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if !matches!(escrow.status, A2AEscrowStatus::Funded | A2AEscrowStatus::Active) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_not_disputable",
                    &format!("cannot file dispute for escrow in {} status", escrow.status),
                    RetryDisposition::Never,
                    "a2a_dispute",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let respondent_address = if input.claimant_address == escrow.buyer_address {
                escrow.seller_address.clone()
            } else if input.claimant_address == escrow.seller_address {
                escrow.buyer_address.clone()
            } else {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.dispute.claimant_not_participant",
                    "claimant must be the escrow buyer or seller",
                    RetryDisposition::Never,
                    "a2a_dispute",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            };
            let dispute = A2ADispute {
                id: format!("dsp_{}", &request_hash[..32]),
                tenant_id: tenant_id.into(),
                store_id: store_id.into(),
                status: A2ADisputeStatus::Filed,
                escrow_id: escrow.id.clone(),
                quote_id: escrow.quote_id.clone(),
                claimant_address: input.claimant_address.clone(),
                respondent_address,
                reason: input.reason.trim().into(),
                category: input.category.trim().into(),
                amount: escrow.amount_decimal,
                asset: escrow.asset.clone(),
                resolution_type: None,
                buyer_amount: None,
                seller_amount: None,
                resolution_note: None,
                resolved_by: None,
                evidence_deadline: input.evidence_deadline,
                review_deadline: input.review_deadline,
                metadata: input.metadata.clone(),
                created_at: started_at,
                updated_at: started_at,
                resolved_at: None,
            };
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_dispute");
                receipt.aggregate_id = Some(dispute.id.clone());
                receipt.result = Some(dispute);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let metadata = dispute
                .metadata
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            tx.execute(
                "INSERT INTO a2a_disputes (
                    id, tenant_id, store_id, status, escrow_id, quote_id,
                    claimant_address, respondent_address, reason, category,
                    amount_decimal, asset, evidence_deadline, review_deadline,
                    metadata, created_at, updated_at
                 ) VALUES (?, ?, ?, 'filed', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    &dispute.id,
                    &dispute.tenant_id,
                    &dispute.store_id,
                    &dispute.escrow_id,
                    &dispute.quote_id,
                    &dispute.claimant_address,
                    &dispute.respondent_address,
                    &dispute.reason,
                    &dispute.category,
                    dispute.amount.to_string(),
                    &dispute.asset,
                    dispute.evidence_deadline.to_rfc3339(),
                    dispute.review_deadline.to_rfc3339(),
                    metadata,
                    dispute.created_at.to_rfc3339(),
                    dispute.updated_at.to_rfc3339(),
                ],
            )?;
            if tx.execute(
                "UPDATE a2a_escrows
                 SET status = 'disputed', disputed_at = ?, dispute_id = ?, updated_at = ?
                 WHERE id = ? AND tenant_id = ? AND store_id = ?
                   AND status IN ('funded', 'active')",
                params![
                    started_at.to_rfc3339(),
                    &dispute.id,
                    started_at.to_rfc3339(),
                    &escrow.id,
                    tenant_id,
                    store_id,
                ],
            )? == 0
            {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("A2A escrow was modified concurrently".into()),
                )));
            }
            let mut event = KernelOutboxEvent::domain(
                "a2a.dispute_filed.v1",
                "a2a_dispute",
                dispute.id.clone(),
                serde_json::json!({
                    "dispute_id": &dispute.id,
                    "escrow_id": &dispute.escrow_id,
                    "claimant_address": &dispute.claimant_address,
                    "respondent_address": &dispute.respondent_address,
                    "category": &dispute.category,
                    "amount_decimal": dispute.amount.to_string(),
                    "asset": &dispute.asset,
                    "status": "filed"
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = succeeded_kernel_receipt(
                command,
                policy.clone(),
                dispute,
                "a2a_dispute",
                event.aggregate_id.clone(),
                vec![event.id],
                started_at,
            );
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically append immutable, content-addressed dispute evidence.
    pub fn execute_submit_a2a_dispute_evidence(
        &self,
        command: &CommandEnvelope<SubmitA2ADisputeEvidence>,
    ) -> Result<ExecutionReceipt<A2ADisputeEvidence>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(SUBMIT_A2A_EVIDENCE_COMMAND, ESCROW_UNVERSIONED),
            "a2a_dispute_evidence",
        )?
        .require_tenant_scope()
        .then_guard(|_| {
            submit_evidence_guard(input, principal_controls_address(command, &input.submitted_by))
        });
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_dispute_evidence")?
            {
                return Ok(receipt);
            }
            let tenant_id = run.tenant_scope().0;
            let store_id = run.tenant_scope().1;
            let dispute = match load_a2a_dispute_sqlite(tx, &input.dispute_id, tenant_id, store_id)
            {
                Ok(value) => value,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.a2a.dispute_not_found",
                        "A2A dispute does not exist in the command scope",
                        RetryDisposition::Never,
                        "a2a_dispute_evidence",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if !matches!(
                dispute.status,
                A2ADisputeStatus::Filed
                    | A2ADisputeStatus::EvidencePeriod
                    | A2ADisputeStatus::UnderReview
            ) || started_at > dispute.evidence_deadline
            {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.dispute.evidence_closed",
                    "evidence is closed for this dispute",
                    RetryDisposition::Never,
                    "a2a_dispute_evidence",
                );
                receipt.aggregate_id = Some(dispute.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if input.submitted_by != dispute.claimant_address
                && input.submitted_by != dispute.respondent_address
            {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.dispute.submitter_not_participant",
                    "evidence submitter must be a dispute participant",
                    RetryDisposition::Never,
                    "a2a_dispute_evidence",
                );
                receipt.aggregate_id = Some(dispute.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let evidence = A2ADisputeEvidence {
                id: format!("evd_{}", &request_hash[..32]),
                tenant_id: tenant_id.into(),
                store_id: store_id.into(),
                dispute_id: dispute.id.clone(),
                submitted_by: input.submitted_by.clone(),
                evidence_type: input.evidence_type.trim().into(),
                title: input.title.trim().into(),
                description: input.description.clone(),
                content: input.content.clone(),
                content_hash: format!("sha256:{:x}", Sha256::digest(input.content.as_bytes())),
                created_at: started_at,
            };
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_dispute_evidence");
                receipt.aggregate_id = Some(evidence.id.clone());
                receipt.result = Some(evidence);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            tx.execute(
                "INSERT INTO a2a_dispute_evidence (
                    id, tenant_id, store_id, dispute_id, submitted_by, evidence_type,
                    title, description, content, content_hash, created_at
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    &evidence.id,
                    &evidence.tenant_id,
                    &evidence.store_id,
                    &evidence.dispute_id,
                    &evidence.submitted_by,
                    &evidence.evidence_type,
                    &evidence.title,
                    &evidence.description,
                    &evidence.content,
                    &evidence.content_hash,
                    evidence.created_at.to_rfc3339(),
                ],
            )?;
            tx.execute(
                "UPDATE a2a_disputes SET status = CASE WHEN status = 'filed' THEN 'evidence_period' ELSE status END,
                        updated_at = ?
                 WHERE id = ? AND tenant_id = ? AND store_id = ?",
                params![
                    started_at.to_rfc3339(),
                    &dispute.id,
                    tenant_id,
                    store_id,
                ],
            )?;
            let mut event = KernelOutboxEvent::domain(
                "a2a.dispute_evidence_submitted.v1",
                "a2a_dispute",
                dispute.id.clone(),
                serde_json::json!({
                    "dispute_id": &dispute.id,
                    "evidence_id": &evidence.id,
                    "submitted_by": &evidence.submitted_by,
                    "evidence_type": &evidence.evidence_type,
                    "title": &evidence.title,
                    "content_hash": &evidence.content_hash
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = succeeded_kernel_receipt(
                command,
                policy.clone(),
                evidence,
                "a2a_dispute_evidence",
                event.aggregate_id.clone(),
                vec![event.id],
                started_at,
            );
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically resolve a dispute and move its escrow in the same transaction.
    pub fn execute_resolve_a2a_dispute(
        &self,
        command: &CommandEnvelope<ResolveA2ADispute>,
    ) -> Result<ExecutionReceipt<A2ADisputeResolution>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(RESOLVE_A2A_DISPUTE_COMMAND, ESCROW_UNVERSIONED),
            "a2a_dispute",
        )?
        .require_tenant_scope()
        .then_guard(|_| resolve_dispute_guard(input));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_dispute")?
            {
                return Ok(receipt);
            }
            let tenant_id = run.tenant_scope().0;
            let store_id = run.tenant_scope().1;
            let mut dispute =
                match load_a2a_dispute_sqlite(tx, &input.dispute_id, tenant_id, store_id) {
                    Ok(value) => value,
                    Err(rusqlite::Error::QueryReturnedNoRows) => {
                        let mut receipt = rejected_receipt(
                            command,
                            Some(policy.clone()),
                            "commerce.a2a.dispute_not_found",
                            "A2A dispute does not exist in the command scope",
                            RetryDisposition::Never,
                            "a2a_dispute",
                        );
                        append_receipt(tx, &request_hash, &mut receipt)?;
                        return Ok(receipt);
                    }
                    Err(error) => return Err(error),
                };
            if !matches!(
                dispute.status,
                A2ADisputeStatus::Filed
                    | A2ADisputeStatus::EvidencePeriod
                    | A2ADisputeStatus::UnderReview
                    | A2ADisputeStatus::Escalated
            ) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.dispute_not_resolvable",
                    &format!("cannot resolve dispute in {} status", dispute.status),
                    RetryDisposition::Never,
                    "a2a_dispute",
                );
                receipt.aggregate_id = Some(dispute.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let mut escrow =
                match load_a2a_escrow_sqlite(tx, &dispute.escrow_id, tenant_id, store_id) {
                    Ok(value) => value,
                    Err(rusqlite::Error::QueryReturnedNoRows) => {
                        return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                            CommerceError::DatabaseError(
                                "scoped dispute references a missing escrow".into(),
                            ),
                        )));
                    }
                    Err(error) => return Err(error),
                };
            if escrow.status != A2AEscrowStatus::Disputed
                || escrow.dispute_id.as_deref() != Some(dispute.id.as_str())
            {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.dispute.escrow_state_mismatch",
                    "escrow is not frozen by this dispute",
                    RetryDisposition::Never,
                    "a2a_dispute",
                );
                receipt.aggregate_id = Some(dispute.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let zero = rust_decimal::Decimal::ZERO;
            let (buyer_amount, seller_amount, dispute_status, escrow_status, final_resolution) =
                match input.resolution_type {
                    A2ADisputeResolutionType::FullRefund => (
                        dispute.amount,
                        zero,
                        A2ADisputeStatus::Resolved,
                        A2AEscrowStatus::Refunded,
                        true,
                    ),
                    A2ADisputeResolutionType::ReleaseToSeller => (
                        zero,
                        dispute.amount,
                        A2ADisputeStatus::Resolved,
                        A2AEscrowStatus::Released,
                        true,
                    ),
                    A2ADisputeResolutionType::Split => {
                        let (Some(buyer), Some(seller)) = (input.buyer_amount, input.seller_amount)
                        else {
                            return Err(to_sql_err(CommerceError::ValidationError(
                                "split resolution requires buyer_amount and seller_amount".into(),
                            )));
                        };
                        if buyer < zero || seller < zero || buyer + seller != dispute.amount {
                            let mut receipt = rejected_receipt(
                                command,
                                Some(policy.clone()),
                                "commerce.a2a.dispute.allocations_do_not_balance",
                                "buyer and seller allocations must be non-negative and sum exactly to escrow amount",
                                RetryDisposition::Never,
                                "a2a_dispute",
                            );
                            receipt.aggregate_id = Some(dispute.id);
                            append_receipt(tx, &request_hash, &mut receipt)?;
                            return Ok(receipt);
                        }
                        (buyer, seller, A2ADisputeStatus::Resolved, A2AEscrowStatus::Resolved, true)
                    }
                    A2ADisputeResolutionType::Escalated => {
                        (zero, zero, A2ADisputeStatus::Escalated, A2AEscrowStatus::Disputed, false)
                    }
                    _ => {
                        let mut receipt = rejected_receipt(
                            command,
                            Some(policy.clone()),
                            "commerce.a2a.dispute.unsupported_resolution",
                            "resolution type is not supported by this kernel version",
                            RetryDisposition::Never,
                            "a2a_dispute",
                        );
                        receipt.aggregate_id = Some(dispute.id);
                        append_receipt(tx, &request_hash, &mut receipt)?;
                        return Ok(receipt);
                    }
                };
            dispute.status = dispute_status;
            dispute.resolution_type = Some(input.resolution_type);
            dispute.buyer_amount = final_resolution.then_some(buyer_amount);
            dispute.seller_amount = final_resolution.then_some(seller_amount);
            dispute.resolution_note = input.note.clone();
            dispute.resolved_by = Some(command.principal.id.clone());
            dispute.updated_at = started_at;
            dispute.resolved_at = final_resolution.then_some(started_at);
            escrow.status = escrow_status;
            escrow.updated_at = started_at;
            if matches!(escrow_status, A2AEscrowStatus::Released | A2AEscrowStatus::Resolved) {
                escrow.released_at = Some(started_at);
            }
            let result = A2ADisputeResolution { dispute: dispute.clone(), escrow: escrow.clone() };
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_dispute");
                receipt.aggregate_id = Some(dispute.id);
                receipt.result = Some(result);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            tx.execute(
                "UPDATE a2a_disputes SET status = ?, resolution_type = ?,
                        buyer_amount_decimal = ?, seller_amount_decimal = ?, resolution_note = ?,
                        resolved_by = ?, resolved_at = ?, updated_at = ?
                 WHERE id = ? AND tenant_id = ? AND store_id = ?
                   AND status IN ('filed', 'evidence_period', 'under_review', 'escalated')",
                params![
                    dispute.status.to_string(),
                    dispute.resolution_type.map(|value| value.to_string()),
                    dispute.buyer_amount.map(|value| value.to_string()),
                    dispute.seller_amount.map(|value| value.to_string()),
                    &dispute.resolution_note,
                    &dispute.resolved_by,
                    dispute.resolved_at.map(|value| value.to_rfc3339()),
                    started_at.to_rfc3339(),
                    &dispute.id,
                    tenant_id,
                    store_id,
                ],
            )?;
            tx.execute(
                "UPDATE a2a_escrows SET status = ?, released_at = ?, updated_at = ?
                 WHERE id = ? AND tenant_id = ? AND store_id = ?
                   AND status = 'disputed' AND dispute_id = ?",
                params![
                    escrow.status.to_string(),
                    escrow.released_at.map(|value| value.to_rfc3339()),
                    started_at.to_rfc3339(),
                    &escrow.id,
                    tenant_id,
                    store_id,
                    &dispute.id,
                ],
            )?;
            let mut dispute_event = KernelOutboxEvent::domain(
                if final_resolution {
                    "a2a.dispute_resolved.v1"
                } else {
                    "a2a.dispute_escalated.v1"
                },
                "a2a_dispute",
                dispute.id.clone(),
                serde_json::json!({
                    "dispute_id": &dispute.id,
                    "escrow_id": &escrow.id,
                    "resolution_type": input.resolution_type.to_string(),
                    "buyer_amount_decimal": dispute.buyer_amount.map(|value| value.to_string()),
                    "seller_amount_decimal": dispute.seller_amount.map(|value| value.to_string()),
                    "resolved_by": &dispute.resolved_by,
                    "status": dispute.status.to_string()
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut dispute_event, command);
            append_kernel_event_tx(tx, &dispute_event)?;
            let mut event_ids = vec![dispute_event.id];
            if final_resolution {
                let mut escrow_event = KernelOutboxEvent::domain(
                    "a2a.escrow_dispute_resolved.v1",
                    "a2a_escrow",
                    escrow.id.clone(),
                    serde_json::json!({
                        "escrow_id": &escrow.id,
                        "dispute_id": &dispute.id,
                        "status": escrow.status.to_string(),
                        "amount_decimal": escrow.amount_decimal.to_string(),
                        "buyer_amount_decimal": buyer_amount.to_string(),
                        "seller_amount_decimal": seller_amount.to_string(),
                        "asset": &escrow.asset
                    }),
                    Some(command.idempotency_key.clone()),
                );
                attach_command_context(&mut escrow_event, command);
                append_kernel_event_tx(tx, &escrow_event)?;
                event_ids.push(escrow_event.id);
            }
            let mut receipt = succeeded_kernel_receipt(
                command,
                policy.clone(),
                result,
                "a2a_dispute",
                dispute.id,
                event_ids,
                started_at,
            );
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically return escrowed value to its buyer.
    pub fn execute_refund_a2a_escrow(
        &self,
        command: &CommandEnvelope<RefundA2AEscrow>,
    ) -> Result<ExecutionReceipt<A2AEscrow>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(REFUND_A2A_ESCROW_COMMAND, ESCROW_UNVERSIONED),
            "a2a_escrow",
        )?
        .require_tenant_scope()
        .then_guard(|_| escrow_settlement_guard(&command.payload.escrow_id));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_escrow")?
            {
                return Ok(receipt);
            }
            let mut escrow = match load_a2a_escrow_sqlite(
                tx,
                &command.payload.escrow_id,
                run.tenant_scope().0,
                run.tenant_scope().1,
            ) {
                Ok(escrow) => escrow,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.a2a.escrow_not_found",
                        "A2A escrow does not exist",
                        RetryDisposition::Never,
                        "a2a_escrow",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if !matches!(
                escrow.status,
                A2AEscrowStatus::Created
                    | A2AEscrowStatus::Funded
                    | A2AEscrowStatus::Active
                    | A2AEscrowStatus::Disputed
            ) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_not_refundable",
                    &format!("cannot refund escrow in {} status", escrow.status),
                    RetryDisposition::Never,
                    "a2a_escrow",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            escrow.status = A2AEscrowStatus::Refunded;
            escrow.updated_at = started_at;
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_escrow");
                receipt.aggregate_id = Some(escrow.id.clone());
                receipt.result = Some(escrow);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if tx.execute(
                "UPDATE a2a_escrows SET status = 'refunded', updated_at = ?
                 WHERE id = ? AND status IN ('created', 'funded', 'active', 'disputed')",
                params![started_at.to_rfc3339(), &escrow.id],
            )? == 0
            {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("A2A escrow was modified concurrently".into()),
                )));
            }
            let mut event = a2a_transition_event(
                command,
                &escrow,
                "a2a.escrow_refunded.v1",
                "refunded",
                command.payload.reason.as_deref(),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt =
                succeeded_a2a_receipt(command, policy.clone(), escrow, event.id, started_at);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically release an A2A escrow whose conditions are met.
    pub fn execute_release_a2a_escrow(
        &self,
        command: &CommandEnvelope<ReleaseA2AEscrow>,
    ) -> Result<ExecutionReceipt<A2AEscrow>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(RELEASE_A2A_ESCROW_COMMAND, ESCROW_UNVERSIONED),
            "a2a_escrow",
        )?
        .require_tenant_scope()
        .then_guard(|_| escrow_settlement_guard(&command.payload.escrow_id));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_escrow")?
            {
                return Ok(receipt);
            }
            let escrow = match load_a2a_escrow_sqlite(
                tx,
                &command.payload.escrow_id,
                run.tenant_scope().0,
                run.tenant_scope().1,
            ) {
                Ok(escrow) => escrow,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.a2a.escrow_not_found",
                        "A2A escrow does not exist",
                        RetryDisposition::Never,
                        "a2a_escrow",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if !matches!(escrow.status, A2AEscrowStatus::Funded | A2AEscrowStatus::Active) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_not_releasable",
                    &format!("cannot release escrow in {} status", escrow.status),
                    RetryDisposition::Never,
                    "a2a_escrow",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if escrow.expires_at <= started_at {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_expired",
                    "escrow has reached its expiry and must be refunded",
                    RetryDisposition::Never,
                    "a2a_escrow",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if !a2a_release_conditions_met_sqlite(tx, &escrow, started_at)? {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_conditions_unmet",
                    "not all escrow release conditions are met",
                    RetryDisposition::Never,
                    "a2a_escrow",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let mut released = escrow;
            released.status = A2AEscrowStatus::Released;
            released.released_at = Some(started_at);
            released.updated_at = started_at;
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_escrow");
                receipt.aggregate_id = Some(released.id.clone());
                receipt.result = Some(released);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if tx.execute(
                "UPDATE a2a_escrows SET status = 'released', released_at = ?, updated_at = ?
                 WHERE id = ? AND status IN ('funded', 'active')",
                params![started_at.to_rfc3339(), started_at.to_rfc3339(), &released.id],
            )? == 0
            {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("A2A escrow was modified concurrently".into()),
                )));
            }
            let mut event = KernelOutboxEvent::domain(
                "a2a.escrow_released.v1",
                "a2a_escrow",
                released.id.clone(),
                serde_json::json!({
                    "escrow_id": released.id,
                    "quote_id": released.quote_id,
                    "payment_id": released.payment_id,
                    "buyer_address": released.buyer_address,
                    "seller_address": released.seller_address,
                    "amount": released.amount.to_string(),
                    "amount_decimal": released.amount_decimal.to_string(),
                    "asset": released.asset,
                    "network": released.network,
                    "status": "released",
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let aggregate_id = released.id.clone();
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(released),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("a2a_escrow".into()),
                aggregate_id: Some(aggregate_id),
                version_before: None,
                version_after: None,
                event_ids: vec![event.id],
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically begin collecting a subscription billing cycle.
    pub fn execute_charge_subscription(
        &self,
        command: &CommandEnvelope<ChargeSubscription>,
    ) -> Result<ExecutionReceipt<SubscriptionCharge>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(CHARGE_SUBSCRIPTION_COMMAND, BILLING_CYCLE_UNVERSIONED),
            "billing_cycle",
        )?
        .then_guard(|_| charge_subscription_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        let subscription_repo = SqliteSubscriptionRepository::new(self.pool.clone());

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "billing_cycle")?
            {
                return Ok(receipt);
            }
            let cycle = match tx.query_row(
                "SELECT * FROM billing_cycles WHERE id = ?",
                [command.payload.billing_cycle_id.to_string()],
                |row| subscription_repo.row_to_billing_cycle(row),
            ) {
                Ok(cycle) => cycle,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.subscription.billing_cycle_not_found",
                        "billing cycle does not exist",
                        RetryDisposition::Never,
                        "billing_cycle",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            let (subscription_status, customer_id): (
                SubscriptionStatus,
                stateset_core::CustomerId,
            ) = tx.query_row(
                "SELECT status, customer_id FROM subscriptions WHERE id = ?",
                [cycle.subscription_id.to_string()],
                |row| {
                    Ok((
                        super::parse_enum_row(&row.get::<_, String>(0)?, "subscription", "status")?,
                        stateset_core::CustomerId::from(parse_uuid_row(
                            &row.get::<_, String>(1)?,
                            "subscription",
                            "customer_id",
                        )?),
                    ))
                },
            )?;
            let status_allowed =
                matches!(cycle.status, BillingCycleStatus::Scheduled | BillingCycleStatus::Failed);
            let subscription_allowed = matches!(
                subscription_status,
                SubscriptionStatus::Active | SubscriptionStatus::PastDue
            );
            let retry_due =
                cycle.next_retry_at.is_none_or(|next_retry_at| next_retry_at <= started_at);
            if !status_allowed || !subscription_allowed || !retry_due {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.subscription.billing_cycle_not_chargeable",
                    &format!(
                        "billing cycle in {} for {} subscription is not chargeable now",
                        cycle.status, subscription_status
                    ),
                    RetryDisposition::Never,
                    "billing_cycle",
                );
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if cycle.total <= rust_decimal::Decimal::ZERO {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.subscription.non_positive_charge",
                    "billing cycle total must be positive before collection",
                    RetryDisposition::Never,
                    "billing_cycle",
                );
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Some(rejection) =
                economic_money_guard(command.commitment.as_ref(), cycle.total, cycle.currency)
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let counterparty = format!("customer:{customer_id}");
            if let Some(rejection) =
                economic_counterparty_guard(command.commitment.as_ref(), Some(&counterparty))
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let payment_input = CreatePayment {
                customer_id: Some(customer_id),
                payment_method: command.payload.payment_method,
                amount: cycle.total,
                currency: Some(cycle.currency),
                idempotency_key: Some(command.idempotency_key.clone()),
                processor: command.payload.processor.clone(),
                description: Some(format!(
                    "Subscription {} billing cycle {}",
                    cycle.subscription_id, cycle.cycle_number
                )),
                metadata: Some(
                    serde_json::json!({
                        "subscription_id": cycle.subscription_id.to_string(),
                        "billing_cycle_id": cycle.id.to_string(),
                    })
                    .to_string(),
                ),
                ..Default::default()
            };
            if let Err(error) = payment_input.validate() {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    error
                        .invariant_code()
                        .unwrap_or("commerce.subscription.charge_validation_failed"),
                    &error.to_string(),
                    RetryDisposition::Never,
                    "billing_cycle",
                );
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Some(rejection) =
                enforce_budget_tx(tx, command, cycle.total, cycle.currency, !run.is_preview())?
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "billing_cycle");
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let payment_id = Uuid::new_v4();
            let payment_number = stateset_core::generate_payment_number();
            tx.execute(
                "INSERT INTO payments (id, payment_number, order_id, invoice_id, customer_id, status,
                 payment_method, amount, currency, amount_refunded, external_id, idempotency_key,
                 processor, card_brand, card_last4, card_exp_month, card_exp_year, billing_email,
                 billing_name, billing_address, description, metadata, created_at, updated_at)
                 VALUES (?, ?, NULL, NULL, ?, 'pending', ?, ?, ?, '0', NULL, ?, ?, NULL, NULL,
                         NULL, NULL, NULL, NULL, NULL, ?, ?, ?, ?)",
                params![
                    payment_id.to_string(),
                    payment_number,
                    customer_id.to_string(),
                    command.payload.payment_method.to_string(),
                    cycle.total.to_string(),
                    cycle.currency,
                    &command.idempotency_key,
                    &command.payload.processor,
                    &payment_input.description,
                    &payment_input.metadata,
                    started_at.to_rfc3339(),
                    started_at.to_rfc3339(),
                ],
            )?;
            if tx.execute(
                "UPDATE billing_cycles SET status = 'processing', payment_id = ?,
                 failure_reason = NULL, updated_at = ? WHERE id = ? AND status IN ('scheduled', 'failed')",
                params![
                    payment_id.to_string(),
                    started_at.to_rfc3339(),
                    cycle.id.to_string()
                ],
            )? == 0
            {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("billing cycle was modified concurrently".into()),
                )));
            }
            let payment = tx.query_row(
                "SELECT * FROM payments WHERE id = ?",
                [payment_id.to_string()],
                SqlitePaymentRepository::row_to_payment,
            )?;
            let billing_cycle = tx.query_row(
                "SELECT * FROM billing_cycles WHERE id = ?",
                [cycle.id.to_string()],
                |row| subscription_repo.row_to_billing_cycle(row),
            )?;
            let result = SubscriptionCharge { billing_cycle, payment };
            let mut event = KernelOutboxEvent::domain(
                "subscriptions.charge_requested.v1",
                "billing_cycle",
                cycle.id.to_string(),
                serde_json::json!({
                    "billing_cycle_id": cycle.id.to_string(),
                    "subscription_id": cycle.subscription_id.to_string(),
                    "payment_id": payment_id.to_string(),
                    "amount": cycle.total.to_string(),
                    "currency": cycle.currency.as_str(),
                    "payment_method": command.payload.payment_method.to_string(),
                    "processor": command.payload.processor,
                    "status": "processing",
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(result),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("billing_cycle".into()),
                aggregate_id: Some(cycle.id.to_string()),
                version_before: None,
                version_after: None,
                event_ids: vec![event.id],
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically commit a checkout-ready cart to an order.
    pub fn execute_commit_checkout(
        &self,
        command: &CommandEnvelope<CommitCheckout>,
    ) -> Result<ExecutionReceipt<CheckoutResult>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(COMMIT_CHECKOUT_COMMAND, CART_UNVERSIONED),
            "checkout",
        )?
        .then_guard(|_| commit_checkout_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        let cart_repo = SqliteCartRepository::new(self.pool.clone());

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "checkout")?
            {
                return Ok(receipt);
            }

            if command.mode == ExecutionMode::Preview {
                let (amount, currency) = match cart_repo.checkout_money_with_policy_in_tx(
                    tx,
                    command.payload.cart_id,
                    command.payload.stock_policy.unwrap_or_default(),
                    command.payload.expected_cart_fingerprint.as_deref(),
                ) {
                    Ok(money) => money,
                    Err(error) => {
                        if let Some(commerce_error) = sqlite_commerce_error(&error) {
                            let mut receipt = rejected_receipt(
                                command,
                                Some(policy.clone()),
                                checkout_error_code(commerce_error),
                                &commerce_error.to_string(),
                                RetryDisposition::Never,
                                "checkout",
                            );
                            receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                            append_receipt(tx, &request_hash, &mut receipt)?;
                            return Ok(receipt);
                        }
                        return Err(error);
                    }
                };
                // The SUM is the observation, so only pay for it when a
                // quantity was actually declared: without one the guard
                // returns `None` regardless.
                if declares_quantity(command.commitment.as_ref())
                    && let Some(rejection) = economic_quantity_guard(
                        command.commitment.as_ref(),
                        cart_units_tx(tx, command.payload.cart_id)?,
                    )
                {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                if let Some(rejection) =
                    economic_money_guard(command.commitment.as_ref(), amount, currency)
                {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                if let Some(rejection) = enforce_budget_tx(tx, command, amount, currency, false)? {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                let mut receipt = preview_receipt(command, policy.clone(), "checkout");
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            if let Err(error) = cart_repo.checkout_money_with_policy_in_tx(
                tx,
                command.payload.cart_id,
                command.payload.stock_policy.unwrap_or_default(),
                command.payload.expected_cart_fingerprint.as_deref(),
            ) {
                if let Some(commerce_error) = sqlite_commerce_error(&error) {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        checkout_error_code(commerce_error),
                        &commerce_error.to_string(),
                        RetryDisposition::Never,
                        "checkout",
                    );
                    receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                return Err(error);
            }
            // Bind the declared units to the cart the order will be cut from,
            // before anything is applied. Preview refuses wherever apply does.
            if declares_quantity(command.commitment.as_ref())
                && let Some(rejection) = economic_quantity_guard(
                    command.commitment.as_ref(),
                    cart_units_tx(tx, command.payload.cart_id)?,
                )
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            // A savepoint lets expected business rejections become durable
            // receipts without retaining a partially-created order or stock
            // reservation.
            tx.execute_batch("SAVEPOINT kernel_checkout_apply")?;
            let attempted = cart_repo.complete_checkout_with_policy_in_tx(
                tx,
                command.payload.cart_id,
                false,
                false,
                command.payload.stock_policy.unwrap_or_default(),
            );

            let checkout = match attempted {
                Ok(checkout) => checkout,
                Err(error) => {
                    tx.execute_batch(
                        "ROLLBACK TO SAVEPOINT kernel_checkout_apply; RELEASE SAVEPOINT kernel_checkout_apply",
                    )?;
                    if let Some(commerce_error) = sqlite_commerce_error(&error) {
                        let code = checkout_error_code(commerce_error);
                        let mut receipt = rejected_receipt(
                            command,
                            Some(policy.clone()),
                            code,
                            &commerce_error.to_string(),
                            RetryDisposition::Never,
                            "checkout",
                        );
                        receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                        append_receipt(tx, &request_hash, &mut receipt)?;
                        return Ok(receipt);
                    }
                    return Err(error);
                }
            };

            if let Some(rejection) = economic_money_guard(
                command.commitment.as_ref(),
                checkout.total_charged,
                checkout.currency,
            ) {
                tx.execute_batch(
                    "ROLLBACK TO SAVEPOINT kernel_checkout_apply; RELEASE SAVEPOINT kernel_checkout_apply",
                )?;
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Some(rejection) =
                enforce_budget_tx(tx, command, checkout.total_charged, checkout.currency, true)?
            {
                tx.execute_batch(
                    "ROLLBACK TO SAVEPOINT kernel_checkout_apply; RELEASE SAVEPOINT kernel_checkout_apply",
                )?;
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            tx.execute_batch("RELEASE SAVEPOINT kernel_checkout_apply")?;

            let mut event = KernelOutboxEvent::domain(
                "checkout.committed.v1",
                "checkout",
                command.payload.cart_id.to_string(),
                serde_json::json!({
                    "cart_id": checkout.cart_id.to_string(),
                    "order_id": checkout.order_id.to_string(),
                    "order_number": checkout.order_number,
                    "total": checkout.total_charged.to_string(),
                    "currency": checkout.currency.as_str(),
                    "payment_status": "pending",
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(checkout),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("checkout".into()),
                aggregate_id: Some(command.payload.cart_id.to_string()),
                version_before: None,
                version_after: None,
                event_ids: vec![event.id],
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically post a balanced draft journal entry.
    pub fn execute_post_journal_entry(
        &self,
        command: &CommandEnvelope<PostJournalEntry>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(POST_LEDGER_COMMAND, JOURNAL_ENTRY_UNVERSIONED),
            "journal_entry",
        )?
        .then_guard(|_| post_journal_entry_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "journal_entry")?
            {
                return Ok(receipt);
            }
            let mut entry = match SqliteGeneralLedgerRepository::load_journal_entry_with_conn(
                tx,
                command.payload.journal_entry_id,
            ) {
                Ok(entry) => entry,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.ledger.entry_not_found",
                        "journal entry does not exist",
                        RetryDisposition::Never,
                        "journal_entry",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(e) => return Err(e),
            };
            let base = super::ledger_fx::base_currency(tx)?;
            if let Err(error) = entry
                .ensure_postable()
                .and_then(|_| crate::ledger_fx::validate_recorded_entry(&entry, base))
            {
                let code = error.invariant_code().unwrap_or("commerce.ledger.entry_not_postable");
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    code,
                    &error.to_string(),
                    RetryDisposition::Never,
                    "journal_entry",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Err(error) = super::ledger_source::validate(
                tx,
                entry.source_document_type.as_deref(),
                entry.source_document_id,
            ) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.ledger.source_not_postable",
                    &error.to_string(),
                    RetryDisposition::Never,
                    "journal_entry",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            // Same guard as `post_journal_entry`: the entry's period must be
            // open, or posting would mutate a closed/locked period's balances.
            let period_status: String = tx.query_row(
                "SELECT status FROM gl_periods WHERE id = ?1",
                params![entry.period_id.to_string()],
                |row| row.get(0),
            )?;
            if period_status != "open" {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.ledger.period_not_open",
                    &format!("cannot post journal entry: its period is {period_status}, not open"),
                    RetryDisposition::Never,
                    "journal_entry",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Err(error) = SqliteGeneralLedgerRepository::validate_posting_accounts(
                tx,
                entry.lines.iter().map(|line| line.account_id).collect(),
            ) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.ledger.account_not_postable",
                    &error.to_string(),
                    RetryDisposition::Never,
                    "journal_entry",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if command.mode == ExecutionMode::Preview {
                entry.status = JournalEntryStatus::Posted;
                entry.posted_at = Some(started_at);
                entry.posted_by = Some(command.payload.posted_by.clone());
                entry.updated_at = started_at;
                let mut receipt = preview_receipt(command, policy.clone(), "journal_entry");
                receipt.result = Some(entry);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            for line in &entry.lines {
                SqliteGeneralLedgerRepository::update_account_balance_with_conn(
                    tx,
                    line.account_id,
                    line.debit_amount,
                    line.credit_amount,
                )
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            }
            if tx.execute(
                "UPDATE gl_journal_entries SET status = 'posted', posted_at = ?, posted_by = ? WHERE id = ? AND status = 'draft'",
                params![started_at.to_rfc3339(), command.payload.posted_by, command.payload.journal_entry_id.to_string()],
            )? == 0 {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(CommerceError::Conflict("Journal entry was modified concurrently".into()))));
            }
            super::ledger_source::link(
                tx,
                entry.source_document_type.as_deref(),
                entry.source_document_id,
                entry.id,
            )?;
            let mut event = KernelOutboxEvent::domain(
                "ledger.journal_entry_posted.v1",
                "journal_entry",
                command.payload.journal_entry_id.to_string(),
                serde_json::json!({"journal_entry_id": command.payload.journal_entry_id.to_string(), "entry_number": entry.entry_number,
                    "source": entry.source.to_string(), "total_debits": entry.total_debits.to_string(), "total_credits": entry.total_credits.to_string(),
                    "line_count": entry.lines.len(), "posted_by": command.payload.posted_by, "status": JournalEntryStatus::Posted.to_string()}),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            entry.status = JournalEntryStatus::Posted;
            entry.posted_at = Some(started_at);
            entry.posted_by = Some(command.payload.posted_by.clone());
            entry.updated_at = started_at;
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(entry.clone()),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("journal_entry".into()),
                aggregate_id: Some(entry.id.to_string()),
                version_before: None,
                version_after: None,
                event_ids: vec![event.id],
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically record confirmed x402 settlement.
    pub fn execute_settle_x402_intent(
        &self,
        command: &CommandEnvelope<SettleX402Intent>,
    ) -> Result<ExecutionReceipt<X402PaymentIntent>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(SETTLE_X402_COMMAND, X402_INTENT_UNVERSIONED),
            "x402_payment_intent",
        )?
        .then_guard(|_| settle_x402_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "x402_payment_intent")?
            {
                return Ok(receipt);
            }
            let mut intent = match tx.query_row(
                "SELECT * FROM x402_payment_intents WHERE id = ?",
                [command.payload.intent_id.to_string()],
                SqliteX402PaymentIntentRepository::row_to_intent,
            ) {
                Ok(intent) => intent,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.x402.intent_not_found",
                        "x402 payment intent does not exist",
                        RetryDisposition::Never,
                        "x402_payment_intent",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if intent.status != X402IntentStatus::Sequenced {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.x402.intent_not_sequenced",
                    &format!("cannot settle intent in {} status", intent.status),
                    RetryDisposition::Never,
                    "x402_payment_intent",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let settled_at = Utc::now();
            intent.status = X402IntentStatus::Settled;
            intent.tx_hash = Some(command.payload.tx_hash.clone());
            intent.block_number = Some(command.payload.block_number);
            intent.settled_at = Some(settled_at);
            intent.updated_at = settled_at;
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "x402_payment_intent");
                receipt.aggregate_id = Some(intent.id.to_string());
                receipt.result = Some(intent);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if tx.execute(
                "UPDATE x402_payment_intents SET status = ?, tx_hash = ?, block_number = ?, settled_at = ?, updated_at = ? WHERE id = ? AND status = ?",
                params![X402IntentStatus::Settled.to_string(), command.payload.tx_hash,
                    i64::try_from(command.payload.block_number).map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?,
                    settled_at.to_rfc3339(), settled_at.to_rfc3339(), command.payload.intent_id.to_string(),
                    X402IntentStatus::Sequenced.to_string()],
            )? == 0 {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("x402 intent was modified concurrently".into()),
                )));
            }
            let mut event = KernelOutboxEvent::domain(
                "x402.intent_settled.v1",
                "x402_payment_intent",
                intent.id.to_string(),
                serde_json::json!({"intent_id": intent.id.to_string(), "tx_hash": command.payload.tx_hash,
                    "block_number": command.payload.block_number, "amount": intent.amount.to_string(),
                    "amount_decimal": intent.amount_decimal.to_string(), "asset": intent.asset.to_string(),
                    "network": intent.network.to_string()}),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(intent.clone()),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("x402_payment_intent".into()),
                aggregate_id: Some(intent.id.to_string()),
                version_before: None,
                version_after: None,
                event_ids: vec![event.id],
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically create a customer (`customers.create`).
    pub fn execute_create_customer(
        &self,
        command: &CommandEnvelope<CreateCustomer>,
    ) -> Result<ExecutionReceipt<Customer>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::create(CREATE_CUSTOMER_COMMAND),
            "customer",
        )?
        .then_guard(|_| create_customer_guard(input));
        let request_hash = run.request_hash.clone();
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "customer")?
            {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Customer,
                None,
                |tx| {
                    SqliteCustomerRepository::validate_create(input)?;
                    let customer = SqliteCustomerRepository::insert_customer_tx(tx, input)
                        .map_err(map_db_error)?;
                    let payload = serde_json::json!({
                        "customer_id": customer.id.to_string(),
                        "email": &customer.email,
                    });
                    outcome(
                        customer.clone(),
                        customer.id.to_string(),
                        "customers.created.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Preview or atomically create a cart and any initial lines (`carts.create`).
    pub fn execute_create_cart(
        &self,
        command: &CommandEnvelope<CreateCart>,
    ) -> Result<ExecutionReceipt<Cart>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::create(CREATE_CART_COMMAND),
            "cart",
        )?
        .then_guard(|_| create_cart_guard(input));
        let request_hash = run.request_hash.clone();
        let carts = SqliteCartRepository::new(self.pool.clone());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(tx, &run, &request_hash, StorefrontAggregate::Cart, None, |tx| {
                let cart = carts.create_in_tx(tx, input.clone())?;
                let payload = serde_json::json!({
                    "cart_id": cart.id.to_string(),
                    "cart_number": &cart.cart_number,
                    "customer_id": cart.customer_id.map(|id| id.to_string()),
                    "currency": cart.currency.as_str(),
                    "grand_total": cart.grand_total.to_string(),
                });
                outcome(cart.clone(), cart.id.to_string(), "carts.created.v1", payload)
            })
        })
    }

    /// Preview or atomically add a line to an active cart (`carts.item.add`).
    pub fn execute_add_cart_item(
        &self,
        command: &CommandEnvelope<AddCartItemCommand>,
    ) -> Result<ExecutionReceipt<Cart>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(ADD_CART_ITEM_COMMAND, CART_UNVERSIONED),
            "cart",
        )?
        .then_guard(|_| add_cart_item_guard(input));
        let request_hash = run.request_hash.clone();
        let carts = SqliteCartRepository::new(self.pool.clone());
        let target = Some(input.cart_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Cart,
                target.clone(),
                |tx| {
                    let item = carts.add_item_in_tx(tx, input.cart_id, input.item.clone())?;
                    let cart = SqliteCartRepository::load_cart_in_tx(tx, input.cart_id)?;
                    let payload = serde_json::json!({
                        "cart_id": cart.id.to_string(),
                        "item_id": item.id.to_string(),
                        "sku": &item.sku,
                        "quantity": item.quantity,
                        "unit_price": item.unit_price.to_string(),
                        "subtotal": cart.subtotal.to_string(),
                        "grand_total": cart.grand_total.to_string(),
                    });
                    outcome(
                        redact_payment_token(cart),
                        input.cart_id.to_string(),
                        "carts.item_added.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Preview or atomically set a cart's shipping address
    /// (`carts.shipping_address.set`).
    pub fn execute_set_cart_shipping_address(
        &self,
        command: &CommandEnvelope<SetCartShippingAddress>,
    ) -> Result<ExecutionReceipt<Cart>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(SET_CART_SHIPPING_ADDRESS_COMMAND, CART_UNVERSIONED),
            "cart",
        )?
        .then_guard(|_| set_cart_shipping_address_guard(input));
        let request_hash = run.request_hash.clone();
        let target = Some(input.cart_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Cart,
                target.clone(),
                |tx| {
                    let cart = SqliteCartRepository::set_shipping_address_in_tx(
                        tx,
                        input.cart_id,
                        &input.address,
                    )?;
                    let payload = serde_json::json!({
                        "cart_id": cart.id.to_string(),
                        "country": &input.address.country,
                        "postal_code": &input.address.postal_code,
                    });
                    outcome(
                        redact_payment_token(cart),
                        input.cart_id.to_string(),
                        "carts.shipping_address_set.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Preview or atomically record a cart's payment method
    /// (`carts.payment_method.set`). The token is redacted on the receipt.
    pub fn execute_set_cart_payment_method(
        &self,
        command: &CommandEnvelope<SetCartPaymentMethod>,
    ) -> Result<ExecutionReceipt<Cart>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(SET_CART_PAYMENT_METHOD_COMMAND, CART_UNVERSIONED),
            "cart",
        )?
        .then_guard(|_| set_cart_payment_method_guard(input));
        let request_hash = run.request_hash.clone();
        let target = Some(input.cart_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Cart,
                target.clone(),
                |tx| {
                    let cart =
                        SqliteCartRepository::set_payment_in_tx(tx, input.cart_id, &input.payment)?;
                    let payload = serde_json::json!({
                        "cart_id": cart.id.to_string(),
                        "payment_method": &input.payment.payment_method,
                    });
                    outcome(
                        redact_payment_token(cart),
                        input.cart_id.to_string(),
                        "carts.payment_method_set.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Preview or atomically redeem a coupon on a cart (`carts.coupon.apply`).
    pub fn execute_apply_cart_coupon(
        &self,
        command: &CommandEnvelope<ApplyCartCoupon>,
    ) -> Result<ExecutionReceipt<Cart>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(APPLY_CART_COUPON_COMMAND, CART_UNVERSIONED),
            "cart",
        )?
        .then_guard(|_| apply_cart_coupon_guard(input));
        let request_hash = run.request_hash.clone();
        let carts = SqliteCartRepository::new(self.pool.clone());
        let target = Some(input.cart_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Cart,
                target.clone(),
                |tx| {
                    let cart = carts.apply_discount_in_tx(tx, input.cart_id, &input.coupon_code)?;
                    let payload = serde_json::json!({
                        "cart_id": cart.id.to_string(),
                        "coupon_code": &cart.coupon_code,
                        "discount_amount": cart.discount_amount.to_string(),
                        "grand_total": cart.grand_total.to_string(),
                    });
                    outcome(
                        redact_payment_token(cart),
                        input.cart_id.to_string(),
                        "carts.coupon_applied.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Preview or atomically price a cart's tax and write it onto the cart
    /// (`carts.tax.calculate`).
    ///
    /// The tax is priced from reference data (settings, rates, exemptions)
    /// before the write lock is taken; under the lock the cart is re-read and
    /// its tax request must equal the one that was priced, or the command is
    /// refused (`commerce.conflict`, retry after conflict) instead of writing
    /// a tax computed on a cart that has since changed.
    pub fn execute_calculate_cart_tax(
        &self,
        command: &CommandEnvelope<CalculateCartTax>,
    ) -> Result<ExecutionReceipt<CartTaxCalculated>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(CALCULATE_CART_TAX_COMMAND, CART_UNVERSIONED),
            "cart",
        )?
        .then_guard(|_| calculate_cart_tax_guard(input));
        let carts = SqliteCartRepository::new(self.pool.clone());
        // Price before the write lock; a business refusal (no cart, no
        // shipping address) is sealed as the command's rejection, an
        // infrastructure failure aborts without a receipt.
        let mut priced = None;
        let mut infrastructure = None;
        let run = run.then_guard(|_| {
            let attempt = carts.get(input.cart_id).and_then(|cart| {
                let request = cart_tax_request(&cart.ok_or(CommerceError::NotFound)?)?;
                let calculation =
                    SqliteTaxRepository::new(self.pool.clone()).calculate_tax(request.clone())?;
                Ok((tax_basis(&request)?, calculation))
            });
            match attempt {
                Ok(value) => {
                    priced = Some(value);
                    None
                }
                Err(error) => domain_rejection(StorefrontAggregate::Cart, &error).or_else(|| {
                    infrastructure = Some(error);
                    None
                }),
            }
        });
        if let Some(error) = infrastructure {
            return Err(error);
        }
        let request_hash = run.request_hash.clone();
        let target = Some(input.cart_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Cart,
                target.clone(),
                |tx| {
                    let (basis, calculation) = priced.clone().ok_or_else(|| {
                        CommerceError::Internal(
                            "cart tax was not priced before the write lock".into(),
                        )
                    })?;
                    let current = SqliteCartRepository::load_cart_in_tx(tx, input.cart_id)?;
                    if tax_basis(&cart_tax_request(&current)?)? != basis {
                        return Err(tax_basis_changed());
                    }
                    let cart = carts.set_tax_in_tx(tx, input.cart_id, calculation.total_tax)?;
                    let payload = serde_json::json!({
                        "cart_id": cart.id.to_string(),
                        "total_tax": calculation.total_tax.to_string(),
                        "tax_amount": cart.tax_amount.to_string(),
                        "grand_total": cart.grand_total.to_string(),
                    });
                    outcome(
                        CartTaxCalculated { cart, calculation },
                        input.cart_id.to_string(),
                        "carts.tax_calculated.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Record a refund settlement with balances, journals, outbox and receipt.
    pub fn execute_complete_refund(
        &self,
        command: &CommandEnvelope<CompleteRefund>,
    ) -> Result<ExecutionReceipt<Refund>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(COMPLETE_REFUND_COMMAND, REFUND_UNVERSIONED),
            "refund",
        )?
        .then_guard(|_| complete_refund_guard(input));
        let request_hash = run.request_hash.clone();
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "refund")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Refund,
                Some(input.refund_id.to_string()),
                |tx| {
                    let (refund, previous) =
                        super::payments::complete_refund_tx(tx, input.refund_id, Utc::now())
                            .map_err(super::payments::map_refund_completion_error)?;
                    let previous = previous.ok_or_else(|| {
                        CommerceError::NotPermitted("refund is already completed".into())
                    })?;
                    let payload = serde_json::json!({
                        "refund_id": refund.id, "payment_id": refund.payment_id,
                        "amount": refund.amount.to_string(), "currency": refund.currency,
                        "previous_status": previous, "status": refund.status,
                    });
                    outcome(
                        refund,
                        input.refund_id.to_string(),
                        "payments.refund_completed.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Preview or atomically capture a pending payment (`payments.complete`).
    pub fn execute_complete_payment(
        &self,
        command: &CommandEnvelope<CompletePayment>,
    ) -> Result<ExecutionReceipt<Payment>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(COMPLETE_PAYMENT_COMMAND, PAYMENT_UNVERSIONED),
            "payment",
        )?
        .then_guard(|_| complete_payment_guard(input));
        let request_hash = run.request_hash.clone();
        let target = Some(input.payment_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "payment")?
            {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Payment,
                target.clone(),
                |tx| {
                    let status: String = tx
                        .query_row(
                            "SELECT status FROM payments WHERE id = ?",
                            [input.payment_id.to_string()],
                            |row| row.get(0),
                        )
                        .optional()
                        .map_err(map_db_error)?
                        .ok_or(CommerceError::NotFound)?;
                    refuse_recapture(&status)?;
                    mark_completed_tx(tx, input.payment_id, Utc::now()).map_err(map_db_error)?;
                    let payment = tx
                        .query_row(
                            "SELECT * FROM payments WHERE id = ?",
                            [input.payment_id.to_string()],
                            SqlitePaymentRepository::row_to_payment,
                        )
                        .map_err(map_db_error)?;
                    let payload = serde_json::json!({
                        "payment_id": payment.id.to_string(),
                        "order_id": payment.order_id.map(|value| value.to_string()),
                        "amount": payment.amount.to_string(),
                        "currency": payment.currency.as_str(),
                        "status": payment.status.to_string(),
                    });
                    outcome(payment, input.payment_id.to_string(), "payments.completed.v1", payload)
                },
            )
        })
    }

    /// Preview or atomically create a shipment for an order (`shipments.create`).
    pub fn execute_create_shipment(
        &self,
        command: &CommandEnvelope<CreateShipment>,
    ) -> Result<ExecutionReceipt<Shipment>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::create(CREATE_SHIPMENT_COMMAND),
            "shipment",
        )?
        .then_guard(|_| create_shipment_guard(input));
        let request_hash = run.request_hash.clone();
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "shipment")?
            {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Shipment,
                None,
                |tx| {
                    let status: String = tx
                        .query_row(
                            "SELECT status FROM orders WHERE id = ?",
                            [input.order_id.to_string()],
                            |row| row.get(0),
                        )
                        .optional()
                        .map_err(map_db_error)?
                        .ok_or(CommerceError::OrderNotFound(input.order_id.into_uuid()))?;
                    if order_status_refuses_shipment(&status) {
                        return Err(CommerceError::ValidationError(format!(
                            "cannot create a shipment for a {status} order"
                        )));
                    }
                    let shipment = create_shipment_tx(tx, input.clone())?;
                    let payload = serde_json::json!({
                        "shipment_id": shipment.id.to_string(),
                        "shipment_number": &shipment.shipment_number,
                        "order_id": shipment.order_id.to_string(),
                        "carrier": shipment.carrier.to_string(),
                        "tracking_number": &shipment.tracking_number,
                    });
                    outcome(
                        shipment.clone(),
                        shipment.id.to_string(),
                        "shipments.created.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Preview or atomically open a return request (`returns.create`).
    pub fn execute_create_return(
        &self,
        command: &CommandEnvelope<CreateReturn>,
    ) -> Result<ExecutionReceipt<Return>> {
        let mut input = command.payload.clone();
        if input.idempotency_key.is_none() {
            input.idempotency_key = Some(command.idempotency_key.clone());
        }
        let run = CommandRun::prepare(
            command,
            &input,
            &self.policy,
            EnvelopeGuard::create(CREATE_RETURN_COMMAND)
                .with_payload_key(input.idempotency_key.as_deref()),
            "return",
        )?
        .then_guard(|_| create_return_guard(&input));
        let request_hash = run.request_hash.clone();
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "return")? {
                return Ok(receipt);
            }
            seal_storefront_step(tx, &run, &request_hash, StorefrontAggregate::Return, None, |tx| {
                let returned = insert_return_tx(tx, &input, Utc::now()).map_err(map_db_error)?;
                let payload = serde_json::json!({
                    "return_id": returned.id.to_string(),
                    "order_id": returned.order_id.to_string(),
                    "status": returned.status.to_string(),
                    "refund_amount": returned.refund_amount.map(|amount| amount.to_string()),
                });
                let mut done = outcome(
                    returned.clone(),
                    returned.id.to_string(),
                    "returns.requested.v1",
                    payload,
                )?;
                done.version_after = Some(returned.version);
                Ok(done)
            })
        })
    }

    /// Preview or atomically record a return's shipment tracking and move it
    /// to `in_transit` (`returns.tracking.add`).
    pub fn execute_add_return_tracking(
        &self,
        command: &CommandEnvelope<AddReturnTracking>,
    ) -> Result<ExecutionReceipt<Return>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(ADD_RETURN_TRACKING_COMMAND, RETURN_TRACKING_UNVERSIONED),
            "return",
        )?
        .then_guard(|_| add_return_tracking_guard(input));
        let request_hash = run.request_hash.clone();
        let target = Some(input.return_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "return")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Return,
                target.clone(),
                |tx| {
                    let update = UpdateReturn {
                        tracking_number: Some(input.tracking_number.clone()),
                        status: Some(stateset_core::ReturnStatus::InTransit),
                        ..Default::default()
                    };
                    let returned = apply_update_tx(tx, input.return_id, &update, Utc::now())
                        .map_err(map_db_error)?;
                    let payload = serde_json::json!({
                        "return_id": returned.id.to_string(),
                        "tracking_number": &input.tracking_number,
                        "status": returned.status.to_string(),
                    });
                    let mut done = outcome(
                        returned.clone(),
                        returned.id.to_string(),
                        "returns.tracking_added.v1",
                        payload,
                    )?;
                    done.version_before = Some(returned.version - 1);
                    done.version_after = Some(returned.version);
                    Ok(done)
                },
            )
        })
    }
}

fn load_inventory_reservation_tx(
    tx: &rusqlite::Transaction<'_>,
    reservation_id: Uuid,
) -> rusqlite::Result<Option<InventoryReservation>> {
    let result = tx.query_row(
        "SELECT id, item_id, location_id, quantity, status, reference_type, reference_id,
                expires_at, created_at
         FROM inventory_reservations WHERE id = ?",
        [reservation_id.to_string()],
        |row| {
            let status: String = row.get("status")?;
            Ok(InventoryReservation {
                id: parse_uuid_row(&row.get::<_, String>("id")?, "inventory_reservation", "id")?,
                item_id: row.get("item_id")?,
                location_id: row.get("location_id")?,
                quantity: parse_decimal_row(
                    &row.get::<_, String>("quantity")?,
                    "inventory_reservation",
                    "quantity",
                )?,
                status: status.parse().map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        0,
                        rusqlite::types::Type::Text,
                        Box::new(CommerceError::DatabaseError(format!(
                            "invalid inventory reservation status '{status}': {error}"
                        ))),
                    )
                })?,
                reference_type: row.get("reference_type")?,
                reference_id: row.get("reference_id")?,
                expires_at: parse_datetime_opt_row(
                    row.get("expires_at")?,
                    "inventory_reservation",
                    "expires_at",
                )?,
                created_at: parse_datetime_row(
                    &row.get::<_, String>("created_at")?,
                    "inventory_reservation",
                    "created_at",
                )?,
            })
        },
    );
    match result {
        Ok(reservation) => Ok(Some(reservation)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) => Err(error),
    }
}

fn find_inventory_lifecycle_event_tx(
    tx: &rusqlite::Transaction<'_>,
    reservation_id: Uuid,
    started_at: chrono::DateTime<Utc>,
    action: InventoryLifecycleAction,
) -> rusqlite::Result<Option<Uuid>> {
    let event_types = match action {
        InventoryLifecycleAction::Confirm(_) => {
            "('inventory.reservation_confirmed.v1', 'inventory.reservation_expired.v1')"
        }
        InventoryLifecycleAction::Release => {
            "('inventory.reservation_released.v1', 'inventory.reservation_expired.v1')"
        }
    };
    let sql = format!(
        "SELECT id FROM kernel_outbox
         WHERE created_at >= ? AND event_type IN {event_types}
           AND (aggregate_id = ? OR json_extract(payload, '$.source_reservation_id') = ?)
         ORDER BY rowid DESC LIMIT 1"
    );
    let result = tx.query_row(
        &sql,
        params![started_at.to_rfc3339(), reservation_id.to_string(), reservation_id.to_string()],
        |row| parse_uuid_row(&row.get::<_, String>(0)?, "kernel_outbox", "id"),
    );
    match result {
        Ok(event_id) => Ok(Some(event_id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) => Err(error),
    }
}

fn a2a_transition_event<T>(
    command: &CommandEnvelope<T>,
    escrow: &A2AEscrow,
    event_type: &str,
    status: &str,
    reason: Option<&str>,
) -> KernelOutboxEvent {
    KernelOutboxEvent::domain(
        event_type,
        "a2a_escrow",
        escrow.id.clone(),
        serde_json::json!({
            "escrow_id": &escrow.id,
            "quote_id": &escrow.quote_id,
            "payment_id": &escrow.payment_id,
            "buyer_address": &escrow.buyer_address,
            "seller_address": &escrow.seller_address,
            "amount_decimal": escrow.amount_decimal.to_string(),
            "asset": &escrow.asset,
            "network": &escrow.network,
            "status": status,
            "reason": reason,
        }),
        Some(command.idempotency_key.clone()),
    )
}

fn succeeded_a2a_receipt<C>(
    command: &CommandEnvelope<C>,
    policy: stateset_core::PolicyDecisionEvidence,
    escrow: A2AEscrow,
    event_id: Uuid,
    started_at: chrono::DateTime<Utc>,
) -> ExecutionReceipt<A2AEscrow> {
    let aggregate_id = escrow.id.clone();
    succeeded_receipt(
        command,
        policy,
        escrow,
        "a2a_escrow",
        Some(aggregate_id),
        None,
        None,
        vec![event_id],
        started_at,
    )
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

fn principal_controls_address<C>(command: &CommandEnvelope<C>, address: &str) -> bool {
    command.principal.id == address || command.principal.delegated_by.as_deref() == Some(address)
}

fn load_a2a_escrow_sqlite(
    tx: &rusqlite::Transaction<'_>,
    escrow_id: &str,
    tenant_id: &str,
    store_id: &str,
) -> rusqlite::Result<A2AEscrow> {
    tx.query_row(
        "SELECT id, status, quote_id, payment_id, buyer_address, seller_address, amount,
                CAST(amount_decimal AS TEXT), asset, network, release_conditions, funded_at,
                released_at, disputed_at, dispute_id, expires_at, auto_release_after,
                metadata, created_at, updated_at, tenant_id, store_id
                FROM a2a_escrows WHERE id = ? AND tenant_id = ? AND store_id = ?",
        params![escrow_id, tenant_id, store_id],
        |row| {
            let status_raw: String = row.get(1)?;
            let status = status_raw.parse::<A2AEscrowStatus>().map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            let conditions_raw: String = row.get(10)?;
            let release_conditions = serde_json::from_str(&conditions_raw).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    10,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            let metadata_raw: Option<String> = row.get(17)?;
            let metadata = metadata_raw.map(|raw| serde_json::from_str(&raw)).transpose().map_err(
                |error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        17,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                },
            )?;
            Ok(A2AEscrow {
                id: row.get(0)?,
                tenant_id: row.get(20)?,
                store_id: row.get(21)?,
                status,
                quote_id: row.get(2)?,
                payment_id: row.get(3)?,
                buyer_address: row.get(4)?,
                seller_address: row.get(5)?,
                amount: row.get(6)?,
                amount_decimal: parse_decimal_row(
                    &row.get::<_, String>(7)?,
                    "a2a_escrow",
                    "amount_decimal",
                )?,
                asset: row.get(8)?,
                network: row.get(9)?,
                release_conditions,
                funded_at: parse_datetime_opt_row(row.get(11)?, "a2a_escrow", "funded_at")?,
                released_at: parse_datetime_opt_row(row.get(12)?, "a2a_escrow", "released_at")?,
                disputed_at: parse_datetime_opt_row(row.get(13)?, "a2a_escrow", "disputed_at")?,
                dispute_id: row.get(14)?,
                expires_at: parse_datetime_row(
                    &row.get::<_, String>(15)?,
                    "a2a_escrow",
                    "expires_at",
                )?,
                auto_release_after: parse_datetime_opt_row(
                    row.get(16)?,
                    "a2a_escrow",
                    "auto_release_after",
                )?,
                metadata,
                created_at: parse_datetime_row(
                    &row.get::<_, String>(18)?,
                    "a2a_escrow",
                    "created_at",
                )?,
                updated_at: parse_datetime_row(
                    &row.get::<_, String>(19)?,
                    "a2a_escrow",
                    "updated_at",
                )?,
            })
        },
    )
}

fn load_a2a_dispute_sqlite(
    tx: &rusqlite::Transaction<'_>,
    dispute_id: &str,
    tenant_id: &str,
    store_id: &str,
) -> rusqlite::Result<A2ADispute> {
    tx.query_row(
        "SELECT id, tenant_id, store_id, status, escrow_id, quote_id,
                claimant_address, respondent_address, reason, category,
                CAST(amount_decimal AS TEXT), asset, resolution_type,
                CAST(buyer_amount_decimal AS TEXT), CAST(seller_amount_decimal AS TEXT),
                resolution_note, resolved_by, evidence_deadline, review_deadline,
                metadata, created_at, updated_at, resolved_at
         FROM a2a_disputes
         WHERE id = ? AND tenant_id = ? AND store_id = ?",
        params![dispute_id, tenant_id, store_id],
        |row| {
            let status_raw: String = row.get(3)?;
            let status = status_raw.parse::<A2ADisputeStatus>().map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    3,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            let resolution_type_raw: Option<String> = row.get(12)?;
            let resolution_type = resolution_type_raw
                .map(|value| value.parse::<A2ADisputeResolutionType>())
                .transpose()
                .map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        12,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?;
            let buyer_raw: Option<String> = row.get(13)?;
            let buyer_amount = buyer_raw
                .map(|value| parse_decimal_row(&value, "a2a_dispute", "buyer_amount_decimal"))
                .transpose()?;
            let seller_raw: Option<String> = row.get(14)?;
            let seller_amount = seller_raw
                .map(|value| parse_decimal_row(&value, "a2a_dispute", "seller_amount_decimal"))
                .transpose()?;
            let metadata_raw: Option<String> = row.get(19)?;
            let metadata = metadata_raw
                .map(|value| serde_json::from_str(&value))
                .transpose()
                .map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        19,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?;
            Ok(A2ADispute {
                id: row.get(0)?,
                tenant_id: row.get(1)?,
                store_id: row.get(2)?,
                status,
                escrow_id: row.get(4)?,
                quote_id: row.get(5)?,
                claimant_address: row.get(6)?,
                respondent_address: row.get(7)?,
                reason: row.get(8)?,
                category: row.get(9)?,
                amount: parse_decimal_row(
                    &row.get::<_, String>(10)?,
                    "a2a_dispute",
                    "amount_decimal",
                )?,
                asset: row.get(11)?,
                resolution_type,
                buyer_amount,
                seller_amount,
                resolution_note: row.get(15)?,
                resolved_by: row.get(16)?,
                evidence_deadline: parse_datetime_row(
                    &row.get::<_, String>(17)?,
                    "a2a_dispute",
                    "evidence_deadline",
                )?,
                review_deadline: parse_datetime_row(
                    &row.get::<_, String>(18)?,
                    "a2a_dispute",
                    "review_deadline",
                )?,
                metadata,
                created_at: parse_datetime_row(
                    &row.get::<_, String>(20)?,
                    "a2a_dispute",
                    "created_at",
                )?,
                updated_at: parse_datetime_row(
                    &row.get::<_, String>(21)?,
                    "a2a_dispute",
                    "updated_at",
                )?,
                resolved_at: parse_datetime_opt_row(row.get(22)?, "a2a_dispute", "resolved_at")?,
            })
        },
    )
}

fn a2a_release_conditions_met_sqlite(
    tx: &rusqlite::Transaction<'_>,
    escrow: &A2AEscrow,
    now: chrono::DateTime<Utc>,
) -> rusqlite::Result<bool> {
    for condition in &escrow.release_conditions {
        let condition_type = condition.get("type").and_then(serde_json::Value::as_str);
        let met = match condition_type {
            Some("seller_fulfilled") => {
                let quote_id = condition
                    .get("quoteId")
                    .or_else(|| condition.get("quote_id"))
                    .and_then(serde_json::Value::as_str)
                    .or(escrow.quote_id.as_deref());
                if let Some(quote_id) = quote_id {
                    let core_quote_met = tx
                        .query_row(
                            "SELECT status = 'fulfilled' FROM a2a_quotes WHERE id = ?",
                            [quote_id],
                            |row| row.get::<_, bool>(0),
                        )
                        .unwrap_or(false);
                    if core_quote_met {
                        true
                    } else {
                        // The JavaScript A2A runtime keeps its richer negotiation
                        // projection under a distinct name so it can coexist with
                        // the native quote schema in one commerce database.
                        tx.query_row(
                            "SELECT status = 'fulfilled' FROM a2a_market_quotes WHERE id = ?",
                            [quote_id],
                            |row| row.get::<_, bool>(0),
                        )
                        .unwrap_or(false)
                    }
                } else {
                    false
                }
            }
            Some("time_lock") => condition
                .get("releaseAfter")
                .or_else(|| condition.get("release_after"))
                .and_then(serde_json::Value::as_str)
                .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
                .is_some_and(|release_after| now >= release_after.with_timezone(&Utc)),
            Some("buyer_confirmed") | Some("milestone") | Some(_) | None => {
                condition.get("completed").and_then(serde_json::Value::as_bool) == Some(true)
            }
        };
        if !met {
            return Ok(false);
        }
    }
    Ok(true)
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
