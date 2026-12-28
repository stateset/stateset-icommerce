//! Envelope-aware execution for high-risk PostgreSQL commerce commands.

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

use super::backorder::PgBackorderRepository;
use super::carts::PgCartRepository;
use super::customers::PgCustomerRepository;
use super::general_ledger::{JournalEntryLineRow, JournalEntryRow, PgGeneralLedgerRepository};
use super::inventory::{PgInventoryRepository, ReservationConfirmOutcome, ReservationRow};
use super::kernel_outbox::{
    append_kernel_event_tx, append_kernel_receipt_tx, receipt_by_idempotency_key_tx,
    sealed_audit_entry_tx,
};
use super::orders::{OrderItemRow, OrderRow, PgOrderRepository, ShipMode};
use super::payments::mark_completed_pg;
use super::payments::{
    PaymentRow, PgPaymentRepository, RefundRow, check_order_capture_capacity_pg,
    derive_order_payment_status_pg, open_captures_for_order_pg, sync_order_payment_status_pg,
    void_in_flight_payments_for_order_pg,
};
use super::resolve_currency_with_executor;
use super::returns::{
    PgReturnRepository, ReturnItemRow, ReturnRow, apply_update_pg, insert_return_pg,
};
use super::shipments::create_shipment_pg;
use super::subscriptions::{BillingCycleRow, PgSubscriptionRepository};
use super::tax::PgTaxRepository;
use super::x402_payment_intents::{IntentRow, PgX402PaymentIntentRepository};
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
    CART_UNITS_SQL_POSTGRES, OrderTransitionSnapshot, ReservedShipmentStock, ShipOrderSnapshot,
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
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use stateset_core::{
    A2ADispute, A2ADisputeEvidence, A2ADisputeResolution, A2ADisputeResolutionType,
    A2ADisputeStatus, A2AEscrow, A2AEscrowStatus, BillingCycleStatus, ChargeSubscription,
    CheckoutResult, CommandEnvelope, CommerceError, CommitCheckout, ConfirmInventoryReservation,
    CreateA2AEscrow, CreateInventoryItem, CreatePayment, CreateProduct, CreateRefund, CurrencyCode,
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
    AddCartItemCommand, AddReturnTracking, ApplyCartCoupon, CalculateCartTax, Cart,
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

#[derive(Clone, Copy)]
enum InventoryLifecycleAction {
    Confirm(Option<rust_decimal::Decimal>),
    Release,
}

#[derive(sqlx::FromRow)]
struct A2AEscrowRow {
    id: String,
    tenant_id: String,
    store_id: String,
    status: String,
    quote_id: Option<String>,
    payment_id: Option<String>,
    buyer_address: String,
    seller_address: String,
    amount: i64,
    amount_decimal: rust_decimal::Decimal,
    asset: String,
    network: String,
    release_conditions: serde_json::Value,
    funded_at: Option<chrono::DateTime<Utc>>,
    released_at: Option<chrono::DateTime<Utc>>,
    disputed_at: Option<chrono::DateTime<Utc>>,
    dispute_id: Option<String>,
    expires_at: chrono::DateTime<Utc>,
    auto_release_after: Option<chrono::DateTime<Utc>>,
    metadata: Option<serde_json::Value>,
    created_at: chrono::DateTime<Utc>,
    updated_at: chrono::DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct A2ADisputeRow {
    id: String,
    tenant_id: String,
    store_id: String,
    status: String,
    escrow_id: String,
    quote_id: Option<String>,
    claimant_address: String,
    respondent_address: String,
    reason: String,
    category: String,
    amount_decimal: rust_decimal::Decimal,
    asset: String,
    resolution_type: Option<String>,
    buyer_amount_decimal: Option<rust_decimal::Decimal>,
    seller_amount_decimal: Option<rust_decimal::Decimal>,
    resolution_note: Option<String>,
    resolved_by: Option<String>,
    evidence_deadline: chrono::DateTime<Utc>,
    review_deadline: chrono::DateTime<Utc>,
    metadata: Option<serde_json::Value>,
    created_at: chrono::DateTime<Utc>,
    updated_at: chrono::DateTime<Utc>,
    resolved_at: Option<chrono::DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct EconomicBudgetRow {
    budget_id: String,
    principal_id: String,
    tenant_id: Option<String>,
    store_id: Option<String>,
    limit_amount: rust_decimal::Decimal,
    committed_amount: rust_decimal::Decimal,
    currency: stateset_core::CurrencyCode,
    valid_from: chrono::DateTime<Utc>,
    expires_at: chrono::DateTime<Utc>,
}

/// Finish a storefront domain step that ran in the savepoint `step`.
///
/// The step is the same repository function the ungoverned API calls, run on
/// the kernel transaction. A business refusal rolls the savepoint back and is
/// a typed rejection; a preview rolls it back only after the step proved it
/// would apply; an apply appends the command-context event and releases the
/// savepoint. The caller seals the returned receipt on the outer transaction.
/// The decision itself is `kernel::plans::storefront::seal_decision`, shared
/// with SQLite.
async fn finish_storefront_step_pg<C: Serialize, T: Serialize>(
    mut step: sqlx::Transaction<'_, sqlx::Postgres>,
    run: &CommandRun<'_, C>,
    aggregate: StorefrontAggregate,
    target_id: Option<String>,
    attempted: Result<DomainOutcome<T>>,
) -> Result<ExecutionReceipt<T>> {
    let decision = match seal_decision(aggregate, attempted, run.is_preview()) {
        Ok(decision) => decision,
        Err(error) => {
            step.rollback().await.map_err(pg_err)?;
            return Err(error);
        }
    };
    Ok(match decision {
        SealDecision::Reject(rejection) => {
            step.rollback().await.map_err(pg_err)?;
            let mut receipt = run.rejected_by(&rejection);
            receipt.aggregate_id = target_id;
            receipt
        }
        SealDecision::Preview(outcome) => {
            step.rollback().await.map_err(pg_err)?;
            let mut receipt = run.previewed();
            receipt.aggregate_id = target_id;
            receipt.version_before = outcome.version_before;
            receipt
        }
        SealDecision::Apply(outcome) => {
            let event = run.event(
                outcome.event_type,
                aggregate.label(),
                outcome.aggregate_id.clone(),
                outcome.event_payload,
            );
            append_kernel_event_tx(step.as_mut(), &event).await?;
            step.commit().await.map_err(pg_err)?;
            run.succeeded(
                outcome.result,
                Some(outcome.aggregate_id),
                outcome.version_before,
                outcome.version_after,
                vec![event.id],
            )
        }
    })
}

/// Async kernel executor with transactionally durable receipts.
#[derive(Debug, Clone)]
pub struct PgKernelExecutor {
    pool: PgPool,
    policy: KernelPolicy,
}

impl PgKernelExecutor {
    pub(crate) const fn new(pool: PgPool, policy: KernelPolicy) -> Self {
        Self { pool, policy }
    }

    /// Provision immutable monetary authority for a principal.
    pub async fn provision_economic_budget(
        &self,
        budget: &EconomicBudget,
    ) -> Result<EconomicBudgetStatus> {
        // Store and compare the definition at the precision TIMESTAMPTZ keeps,
        // so re-provisioning the identical struct is idempotent instead of
        // conflicting with its own truncated round trip.
        let budget = &budget_at_storage_precision(budget);
        let limit =
            budget.validate().map_err(|error| CommerceError::ValidationError(error.to_string()))?;
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        let inserted = sqlx::query(
            "INSERT INTO kernel_economic_budgets (
                budget_id, principal_id, tenant_id, store_id, limit_amount,
                committed_amount, currency, valid_from, expires_at, created_at, updated_at
             ) VALUES ($1, $2, $3, $4, $5, 0, $6, $7, $8, $9, $9)
             ON CONFLICT (budget_id) DO NOTHING",
        )
        .bind(&budget.budget_id)
        .bind(&budget.principal_id)
        .bind(&budget.tenant_id)
        .bind(&budget.store_id)
        .bind(limit.amount())
        .bind(limit.currency())
        .bind(budget.valid_from)
        .bind(budget.expires_at)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(pg_err)?;
        if inserted.rows_affected() == 0 {
            tx.rollback().await.map_err(pg_err)?;
            let existing =
                self.economic_budget_status(&budget.budget_id).await?.ok_or_else(|| {
                    CommerceError::DatabaseError("conflicting economic budget disappeared".into())
                })?;
            if existing.budget == *budget {
                return Ok(existing);
            }
            return Err(CommerceError::Conflict(format!(
                "economic budget `{}` already exists with a different definition",
                budget.budget_id
            )));
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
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
        )
        .await?;
        tx.commit().await.map_err(pg_err)?;
        self.economic_budget_status(&budget.budget_id).await?.ok_or_else(|| {
            CommerceError::DatabaseError("provisioned economic budget disappeared".into())
        })
    }

    /// Read the exact committed and available balance of a durable budget.
    pub async fn economic_budget_status(
        &self,
        budget_id: &str,
    ) -> Result<Option<EconomicBudgetStatus>> {
        let row = sqlx::query_as::<_, EconomicBudgetRow>(
            "SELECT budget_id, principal_id, tenant_id, store_id, limit_amount,
                    committed_amount, currency, valid_from, expires_at
             FROM kernel_economic_budgets WHERE budget_id = $1",
        )
        .bind(budget_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(pg_err)?;
        row.map(budget_status_from_pg_row).transpose()
    }

    /// List operator-provisioned economic budgets matching an optional filter.
    pub async fn list_economic_budgets(
        &self,
        filter: &EconomicBudgetFilter,
    ) -> Result<Vec<EconomicBudgetStatus>> {
        let limit = i64::from(filter.limit.unwrap_or(100).clamp(1, 1000));
        let rows = sqlx::query_as::<_, EconomicBudgetRow>(
            "SELECT budget_id, principal_id, tenant_id, store_id, limit_amount,
                    committed_amount, currency, valid_from, expires_at
             FROM kernel_economic_budgets
             WHERE ($1::TEXT IS NULL OR principal_id = $1)
               AND ($2::TEXT IS NULL OR tenant_id = $2)
               AND ($3::TEXT IS NULL OR store_id = $3)
               AND ($4::TEXT IS NULL OR UPPER(currency) = UPPER($4))
             ORDER BY created_at DESC, budget_id ASC
             LIMIT $5",
        )
        .bind(&filter.principal_id)
        .bind(&filter.tenant_id)
        .bind(&filter.store_id)
        .bind(&filter.currency)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(pg_err)?;
        rows.into_iter().map(budget_status_from_pg_row).collect()
    }

    /// List immutable debit commitments recorded against one economic budget.
    pub async fn list_economic_budget_commitments(
        &self,
        budget_id: &str,
        limit: Option<u32>,
    ) -> Result<Vec<EconomicBudgetCommitment>> {
        #[derive(sqlx::FromRow)]
        struct CommitmentRow {
            command_id: Uuid,
            idempotency_key: String,
            budget_id: String,
            amount: Decimal,
            currency: CurrencyCode,
            created_at: DateTime<Utc>,
        }
        let limit = i64::from(limit.unwrap_or(100).clamp(1, 1000));
        let rows = sqlx::query_as::<_, CommitmentRow>(
            "SELECT command_id, idempotency_key, budget_id, amount, currency, created_at
             FROM kernel_budget_commitments
             WHERE budget_id = $1
             ORDER BY created_at DESC, command_id ASC
             LIMIT $2",
        )
        .bind(budget_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(pg_err)?;
        Ok(rows
            .into_iter()
            .map(|row| EconomicBudgetCommitment {
                command_id: row.command_id,
                idempotency_key: row.idempotency_key,
                budget_id: row.budget_id,
                amount: Money::new(row.amount, row.currency).to_wire(),
                created_at: row.created_at,
            })
            .collect())
    }

    /// Preview or atomically create a SKU master and its exact initial stock.
    pub async fn execute_create_inventory_item_async(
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
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        advisory_lock_pg(tx.as_mut(), LOCK_NS_INVENTORY_SKU, &input.sku).await?;

        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "inventory_item").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let sku_exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM inventory_items WHERE sku = $1)")
                .bind(&input.sku)
                .fetch_one(tx.as_mut())
                .await
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let location_exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM inventory_locations WHERE id = $1)")
                .bind(location_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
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
                Some(policy),
                code,
                &message,
                RetryDisposition::Never,
                "inventory_item",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if command.mode == ExecutionMode::Preview {
            let mut receipt = preview_receipt(command, policy, "inventory_item");
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }

        let now = Utc::now();
        let unit = input.unit_of_measure.clone().unwrap_or_else(|| "EA".into());
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO inventory_items (sku, name, description, unit_of_measure, is_active, created_at, updated_at) VALUES ($1, $2, $3, $4, TRUE, $5, $5) RETURNING id",
        ).bind(&input.sku).bind(&input.name).bind(&input.description).bind(&unit).bind(now)
            .fetch_one(tx.as_mut()).await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        sqlx::query(
            "INSERT INTO inventory_balances (item_id, location_id, quantity_on_hand, quantity_allocated, quantity_available, reorder_point, safety_stock, version, updated_at) VALUES ($1, $2, $3, 0, $3, $4, $5, 1, $6)",
        ).bind(id).bind(location_id).bind(initial_quantity).bind(input.reorder_point).bind(input.safety_stock).bind(now)
            .execute(tx.as_mut()).await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if initial_quantity > rust_decimal::Decimal::ZERO {
            sqlx::query(
                "INSERT INTO inventory_transactions (item_id, location_id, transaction_type, quantity, reason, created_by, created_at) VALUES ($1, $2, 'receipt', $3, 'Initial stock', $4, $5)",
            ).bind(id).bind(location_id).bind(initial_quantity).bind(&command.principal.id).bind(now)
                .execute(tx.as_mut()).await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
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
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let mut receipt = succeeded_kernel_receipt_pg(
            command,
            policy,
            item,
            "inventory_item",
            id.to_string(),
            vec![event.id],
            started_at,
        );
        receipt.version_after = Some(1);
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(receipt)
    }

    /// Preview or atomically apply `products.create` with exact-decimal variants.
    pub async fn execute_create_product_async(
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
        let started_at = run.started_at;
        let slug = input.slug.clone().unwrap_or_else(|| Product::generate_slug(&input.name));

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        // Serialize semantic uniqueness keys so two distinct command keys cannot
        // race through the preview/check window and surface an unsealed SQL error.
        advisory_lock_pg(tx.as_mut(), LOCK_NS_PRODUCT_SLUG, &slug).await?;
        let mut skus = input
            .variants
            .as_ref()
            .map(|variants| variants.iter().map(|variant| variant.sku.clone()).collect::<Vec<_>>())
            .unwrap_or_default();
        skus.sort();
        skus.dedup();
        for sku in &skus {
            advisory_lock_pg(tx.as_mut(), LOCK_NS_PRODUCT_SKU, sku).await?;
        }

        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "product").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }

        let slug_exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM products WHERE slug = $1)")
                .bind(&slug)
                .fetch_one(tx.as_mut())
                .await
                .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        let duplicate_sku: Option<String> = if skus.is_empty() {
            None
        } else {
            sqlx::query_scalar(
                "SELECT sku FROM product_variants WHERE sku = ANY($1) ORDER BY sku LIMIT 1",
            )
            .bind(&skus)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| CommerceError::DatabaseError(error.to_string()))?
        };
        if slug_exists || duplicate_sku.is_some() {
            let (code, message) = if slug_exists {
                ("commerce.product.slug_conflict", format!("product slug '{slug}' already exists"))
            } else {
                let sku = duplicate_sku.as_deref().unwrap_or_default();
                ("commerce.product.sku_conflict", format!("product SKU '{sku}' already exists"))
            };
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                code,
                &message,
                RetryDisposition::Never,
                "product",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }

        if command.mode == ExecutionMode::Preview {
            let mut receipt = preview_receipt(command, policy, "product");
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }

        let id = ProductId::new();
        let created_at = Utc::now();
        let description = input.description.clone().unwrap_or_default();
        let product_type = input.product_type.unwrap_or_default();
        let attributes = input.attributes.clone().unwrap_or_default();
        let attributes_json = serde_json::to_value(&attributes)
            .map_err(|error| CommerceError::ValidationError(error.to_string()))?;
        let seo_json = input
            .seo
            .as_ref()
            .map(serde_json::to_value)
            .transpose()
            .map_err(|error| CommerceError::ValidationError(error.to_string()))?;
        sqlx::query(
            "INSERT INTO products (
                id, name, slug, description, status, product_type,
                attributes, seo, created_at, updated_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9)",
        )
        .bind(id.into_uuid())
        .bind(&input.name)
        .bind(&slug)
        .bind(&description)
        .bind(ProductStatus::Draft.to_string())
        .bind(product_type.to_string())
        .bind(&attributes_json)
        .bind(&seo_json)
        .bind(created_at)
        .execute(tx.as_mut())
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;

        if let Some(variants) = &input.variants {
            for (index, variant) in variants.iter().enumerate() {
                let options = serde_json::to_value(variant.options.clone().unwrap_or_default())
                    .map_err(|error| CommerceError::ValidationError(error.to_string()))?;
                sqlx::query(
                    "INSERT INTO product_variants (
                        id, product_id, sku, name, price, compare_at_price, cost,
                        barcode, weight, weight_unit, options, is_default, is_active,
                        created_at, updated_at
                     ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, TRUE, $13, $13)",
                )
                .bind(Uuid::new_v4())
                .bind(id.into_uuid())
                .bind(&variant.sku)
                .bind(variant.name.as_deref().unwrap_or(&variant.sku))
                .bind(variant.price)
                .bind(variant.compare_at_price)
                .bind(variant.cost)
                .bind(&variant.barcode)
                .bind(variant.weight)
                .bind(&variant.weight_unit)
                .bind(options)
                .bind(index == 0)
                .bind(created_at)
                .execute(tx.as_mut())
                .await
                .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            }
        }

        let product = Product {
            id,
            name: input.name.clone(),
            slug: slug.clone(),
            description,
            status: ProductStatus::Draft,
            product_type,
            attributes,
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
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let mut receipt = succeeded_kernel_receipt_pg(
            command,
            policy,
            product,
            "product",
            id.to_string(),
            vec![event.id],
            started_at,
        );
        receipt.version_after = Some(1);
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        Ok(receipt)
    }

    /// Preview or atomically apply `payments.create`.
    pub async fn execute_create_payment_async(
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
        let currency = resolve_currency_with_executor(input.currency, &self.pool).await?;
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

        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "payment").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        // Every check apply performs must run before the preview answer is
        // sealed, or a preview would promise a capture apply refuses.
        if let Some(order_id) = input.order_id {
            check_order_capture_capacity_pg(
                tx.as_mut(),
                order_id.into_uuid(),
                None,
                input.amount,
                currency,
            )
            .await?;
        }
        if let Some(rejection) =
            enforce_budget_pg(tx.as_mut(), command, input.amount, currency, !run.is_preview())
                .await?
        {
            let mut receipt = run.rejected_by(&rejection);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        if run.is_preview() {
            let mut receipt = run.previewed();
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }

        let id = Uuid::new_v4();
        let created_at = Utc::now();
        let payment_number = stateset_core::generate_payment_number();
        sqlx::query(
            "INSERT INTO payments (id, payment_number, order_id, invoice_id, customer_id, status,
             payment_method, amount, currency, amount_refunded, external_id, idempotency_key, processor,
             card_brand, card_last4, card_exp_month, card_exp_year, billing_email, billing_name,
             billing_address, description, metadata, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                     $17, $18, $19, $20, $21, $22, $23, $24)",
        )
        .bind(id)
        .bind(&payment_number)
        .bind(input.order_id.map(|value| value.into_uuid()))
        .bind(input.invoice_id)
        .bind(input.customer_id.map(|value| value.into_uuid()))
        .bind(PaymentTransactionStatus::Pending.to_string())
        .bind(input.payment_method.to_string())
        .bind(input.amount)
        .bind(currency)
        .bind(rust_decimal::Decimal::ZERO)
        .bind(&input.external_id)
        .bind(&input.idempotency_key)
        .bind(&input.processor)
        .bind(input.card_brand.map(|value| value.to_string()))
        .bind(&input.card_last4)
        .bind(input.card_exp_month)
        .bind(input.card_exp_year)
        .bind(&input.billing_email)
        .bind(&input.billing_name)
        .bind(&input.billing_address)
        .bind(&input.description)
        .bind(&input.metadata)
        .bind(created_at)
        .bind(created_at)
        .execute(tx.as_mut())
        .await
        .map_err(pg_err)?;

        let row = sqlx::query_as::<_, PaymentRow>(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
                    amount, currency, amount_refunded, external_id, idempotency_key, processor,
                    card_brand, card_last4, card_exp_month, card_exp_year, billing_email, billing_name,
                    billing_address, description, failure_reason, failure_code, metadata, paid_at,
                    version, created_at, updated_at
             FROM payments WHERE id = $1",
        )
        .bind(id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(pg_err)?;
        let payment = PgPaymentRepository::row_to_payment(row)?;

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
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let mut event_ids = vec![event.id];
        if let Some(order_id) = input.order_id {
            event_ids.extend(
                sync_order_payment_status_pg(tx.as_mut(), order_id.into_uuid(), created_at).await?,
            );
        }
        let mut receipt = run.succeeded(payment, Some(id.to_string()), None, Some(1), event_ids);
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically apply `payments.create_refund`.
    pub async fn execute_create_refund_async(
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
        let payment_id = input.payment_id.into_uuid();

        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "refund").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }

        let payment_row = sqlx::query_as::<_, PaymentRow>(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
                    amount, currency, amount_refunded, external_id, idempotency_key, processor,
                    card_brand, card_last4, card_exp_month, card_exp_year, billing_email, billing_name,
                    billing_address, description, failure_reason, failure_code, metadata, paid_at,
                    version, created_at, updated_at
             FROM payments WHERE id = $1 FOR UPDATE",
        )
        .bind(payment_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(pg_err)?;
        let snapshot = match payment_row {
            Some(row) => {
                let payment = PgPaymentRepository::row_to_payment(row)?;
                let open_dispute: Option<(String, Option<String>)> = sqlx::query_as(
                    "SELECT e.id,
                            COALESCE(e.dispute_id, (
                                SELECT d.id FROM a2a_disputes d
                                WHERE d.escrow_id = e.id
                                  AND d.status IN ('filed', 'evidence_period', 'under_review', 'escalated')
                                LIMIT 1
                            ))
                     FROM a2a_escrows e
                     WHERE e.payment_id = $1
                       AND (
                            e.status = 'disputed'
                            OR EXISTS (
                                SELECT 1 FROM a2a_disputes d
                                WHERE d.escrow_id = e.id
                                  AND d.status IN ('filed', 'evidence_period', 'under_review', 'escalated')
                            )
                       )
                     LIMIT 1",
                )
                .bind(payment_id.to_string())
                .fetch_optional(tx.as_mut())
                .await
                .map_err(pg_err)?;
                let in_flight_refunds: rust_decimal::Decimal = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(amount), 0) FROM refunds
                     WHERE payment_id = $1 AND status IN ($2, $3)",
                )
                .bind(payment_id)
                .bind(RefundStatus::Pending.to_string())
                .bind(RefundStatus::Processing.to_string())
                .fetch_one(tx.as_mut())
                .await
                .map_err(pg_err)?;
                Some(RefundSnapshot { payment, in_flight_refunds, open_dispute })
            }
            None => None,
        };
        let effects = match plan_refund(&input, snapshot.as_ref()) {
            PlanOutcome::Reject { rejection, .. } => {
                let mut receipt = run.rejected_by(&rejection);
                append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                tx.commit().await.map_err(pg_err)?;
                return Ok(receipt);
            }
            PlanOutcome::Proceed(effects) => effects,
        };
        if let Some(rejection) =
            economic_money_guard(command.commitment.as_ref(), effects.amount, effects.currency)
        {
            let mut receipt = run.rejected_by(&rejection);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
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
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        if let Some(rejection) = enforce_budget_pg(
            tx.as_mut(),
            command,
            effects.amount,
            effects.currency,
            !run.is_preview(),
        )
        .await?
        {
            let mut receipt = run.rejected_by(&rejection);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        if run.is_preview() {
            let mut receipt = run.previewed();
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }

        let id = Uuid::new_v4();
        let created_at = Utc::now();
        let refund_number = stateset_core::generate_refund_number();
        sqlx::query(
            "INSERT INTO refunds (id, refund_number, payment_id, status, amount, currency,
             reason, external_id, idempotency_key, notes, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(&refund_number)
        .bind(payment_id)
        .bind(RefundStatus::Pending.to_string())
        .bind(effects.amount)
        .bind(effects.currency)
        .bind(&input.reason)
        .bind(&input.external_id)
        .bind(&input.idempotency_key)
        .bind(&input.notes)
        .bind(created_at)
        .bind(created_at)
        .execute(tx.as_mut())
        .await
        .map_err(pg_err)?;
        let row = sqlx::query_as::<_, RefundRow>(
            "SELECT id, refund_number, payment_id, status, amount, currency, reason, external_id,
                    idempotency_key, failure_reason, notes, refunded_at, created_at, updated_at
             FROM refunds WHERE id = $1",
        )
        .bind(id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(pg_err)?;
        let refund = PgPaymentRepository::row_to_refund(row)?;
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
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let mut receipt =
            run.succeeded(refund, Some(id.to_string()), None, Some(1), vec![event.id]);
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }
}

/// Advisory lock namespaces so an idempotency key can never collide with a
/// catalog uniqueness key.
const LOCK_NS_IDEMPOTENCY: i64 = 0x5353_4B49_4445_4D50; // "SSKIDEMP"
const LOCK_NS_PRODUCT_SLUG: i64 = 0x5353_4B53_4C55_4700; // "SSKSLUG"
const LOCK_NS_PRODUCT_SKU: i64 = 0x5353_4B53_4B55_0000; // "SSKSKU"
const LOCK_NS_INVENTORY_SKU: i64 = 0x5353_4B49_4E56_534B; // "SSKINVSK"

fn pg_err(error: sqlx::Error) -> CommerceError {
    CommerceError::DatabaseError(error.to_string())
}

fn budget_snapshot_from_pg_row(row: EconomicBudgetRow) -> BudgetSnapshot {
    BudgetSnapshot {
        budget_id: row.budget_id,
        principal_id: row.principal_id,
        tenant_id: row.tenant_id,
        store_id: row.store_id,
        limit: row.limit_amount,
        committed: row.committed_amount,
        currency: row.currency,
        valid_from: row.valid_from,
        expires_at: row.expires_at,
    }
}

fn budget_status_from_pg_row(row: EconomicBudgetRow) -> Result<EconomicBudgetStatus> {
    let snapshot = budget_snapshot_from_pg_row(row);
    let available = snapshot
        .limit
        .checked_sub(snapshot.committed)
        .ok_or_else(|| CommerceError::DatabaseError("economic budget balance overflow".into()))?;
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

/// Exact units a cart would move through checkout, summed over its lines.
///
/// This is the observed figure a declared `commitment.quantity` binds
/// against; `checkout.commit` carries no quantity of its own, so without it a
/// quantity ceiling on checkout would be advisory.
async fn cart_units_pg(
    tx: &mut sqlx::PgConnection,
    cart_id: Uuid,
) -> Result<rust_decimal::Decimal> {
    let units: i64 = sqlx::query_scalar(CART_UNITS_SQL_POSTGRES)
        .bind(cart_id)
        .fetch_one(tx)
        .await
        .map_err(pg_err)?;
    Ok(rust_decimal::Decimal::from(units))
}

/// Read one durable budget. An apply must serialize against every other
/// debit of the same budget, so it takes the row lock; a preview commits
/// nothing and must not queue behind an in-flight debit, so it reads without
/// one.
const fn budget_lookup_sql(apply: bool) -> &'static str {
    if apply {
        "SELECT budget_id, principal_id, tenant_id, store_id, limit_amount,
                committed_amount, currency, valid_from, expires_at
         FROM kernel_economic_budgets WHERE budget_id = $1 FOR UPDATE"
    } else {
        "SELECT budget_id, principal_id, tenant_id, store_id, limit_amount,
                committed_amount, currency, valid_from, expires_at
         FROM kernel_economic_budgets WHERE budget_id = $1"
    }
}

async fn enforce_budget_pg<C>(
    tx: &mut sqlx::PgConnection,
    command: &CommandEnvelope<C>,
    amount: rust_decimal::Decimal,
    currency: stateset_core::CurrencyCode,
    apply: bool,
) -> Result<Option<crate::kernel::GuardRejection>> {
    let budget_id =
        command.commitment.as_ref().and_then(|commitment| commitment.budget_id.as_deref());
    let row = match budget_id {
        None => None,
        Some(budget_id) => sqlx::query_as::<_, EconomicBudgetRow>(budget_lookup_sql(apply))
            .bind(budget_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(pg_err)?,
    };
    let snapshot = row.map(budget_snapshot_from_pg_row);
    let debit = match plan_budget(command, amount, currency, snapshot.as_ref(), Utc::now()) {
        Ok(debit) => debit,
        Err(rejection) => return Ok(Some(rejection)),
    };
    if apply && let Some(debit) = debit {
        sqlx::query(
            "UPDATE kernel_economic_budgets
             SET committed_amount = $1, updated_at = $2 WHERE budget_id = $3",
        )
        .bind(debit.committed_after)
        .bind(Utc::now())
        .bind(&debit.budget_id)
        .execute(&mut *tx)
        .await
        .map_err(pg_err)?;
        sqlx::query(
            "INSERT INTO kernel_budget_commitments (
                command_id, idempotency_key, budget_id, amount, currency, created_at
             ) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(command.command_id)
        .bind(&command.idempotency_key)
        .bind(&debit.budget_id)
        .bind(debit.amount)
        .bind(debit.currency)
        .bind(Utc::now())
        .execute(&mut *tx)
        .await
        .map_err(pg_err)?;
    }
    Ok(None)
}

async fn load_pg_order(
    tx: &mut sqlx::PgConnection,
    order_id: Uuid,
    row: OrderRow,
) -> Result<Order> {
    let items = sqlx::query_as::<_, OrderItemRow>(
        "SELECT * FROM order_items WHERE order_id = $1 ORDER BY id",
    )
    .bind(order_id)
    .fetch_all(tx)
    .await
    .map_err(pg_err)?
    .into_iter()
    .map(PgOrderRepository::row_to_item)
    .collect();
    PgOrderRepository::row_to_order(row, items)
}

/// Transaction-scoped advisory lock on `key` within `namespace`.
async fn advisory_lock_pg(tx: &mut sqlx::PgConnection, namespace: i64, key: &str) -> Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, $2))")
        .bind(key)
        .bind(namespace)
        .execute(tx)
        .await
        .map_err(pg_err)?;
    Ok(())
}

async fn lock_kernel_idempotency_pg(
    tx: &mut sqlx::PgConnection,
    idempotency_key: &str,
) -> Result<()> {
    advisory_lock_pg(tx, LOCK_NS_IDEMPOTENCY, idempotency_key).await
}

fn succeeded_kernel_receipt_pg<C, T>(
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

/// The receipt a governed command already settles to without executing: a
/// replay of the receipt stored under its idempotency key, or the sealed
/// rejection its envelope/domain guard demands. `None` means execute; the
/// caller commits the transaction before returning a settled receipt.
///
/// A durable preview being promoted to apply is not settled: it continues.
async fn settled_receipt_tx<C: Serialize, T: Serialize + DeserializeOwned>(
    tx: &mut sqlx::PgConnection,
    command: &CommandEnvelope<C>,
    run: &CommandRun<'_, C>,
    request_hash: &str,
    aggregate_type: &str,
) -> Result<Option<ExecutionReceipt<T>>> {
    if let Some(existing) =
        receipt_by_idempotency_key_tx(&mut *tx, &command.idempotency_key).await?
        && let Replay::Return(stored) =
            replay_or_conflict(&mut *tx, command, request_hash, existing, aggregate_type).await?
    {
        return Ok(Some(stored));
    }
    if let Some(mut receipt) = run.guard_receipt() {
        append_receipt(tx, request_hash, &mut receipt).await?;
        return Ok(Some(receipt));
    }
    Ok(None)
}

async fn replay_or_conflict<C, T: DeserializeOwned>(
    tx: &mut sqlx::PgConnection,
    command: &CommandEnvelope<C>,
    request_hash: &str,
    existing: KernelReceiptRecord,
    aggregate_type: &str,
) -> Result<Replay<T>> {
    let audit = sealed_audit_entry_tx(tx, &existing).await?;
    resolve_replay(command, request_hash, existing, audit.as_ref(), aggregate_type)
}

async fn append_receipt<T: Serialize>(
    tx: &mut sqlx::PgConnection,
    request_hash: &str,
    receipt: &mut ExecutionReceipt<T>,
) -> Result<()> {
    let record = receipt_record(request_hash, receipt)?;
    receipt.audit_hash = Some(append_kernel_receipt_tx(tx, &record).await?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::budget_lookup_sql;

    #[test]
    fn only_an_apply_locks_the_budget_row() {
        assert!(
            budget_lookup_sql(true).trim_end().ends_with("FOR UPDATE"),
            "an applied debit must serialize against every other debit"
        );
        assert!(
            !budget_lookup_sql(false).contains("FOR UPDATE"),
            "a preview commits nothing and must not queue behind an in-flight debit"
        );
    }
}
