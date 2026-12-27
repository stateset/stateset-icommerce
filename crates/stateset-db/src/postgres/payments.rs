//! PostgreSQL implementation of payment repository

use super::kernel_outbox::{append_kernel_event_tx, record_outbox_fact};
use super::map_db_error;
use super::resolve_currency_with_executor;
use crate::KernelOutboxEvent;
use crate::kernel_outbox::RecordedFact;
use crate::rules::payments::{
    ensure_not_refund_by_status_flip, payment_transition_allowed, transition_conflict,
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::FromRow;
use sqlx::postgres::PgPool;
use stateset_core::{
    BatchResult, CommerceError, CreatePayment, CreatePaymentMethod, CreateRefund, CurrencyCode,
    CustomerId, InvoiceId, OrderId, OrderPaymentLedger, OrderStatus, Payment, PaymentFilter,
    PaymentId, PaymentMethod, PaymentMethodType, PaymentRepository, PaymentStatus,
    PaymentTransactionStatus, Refund, RefundStatus, Result, UpdatePayment, Validate,
    generate_payment_number, generate_refund_number, validate_batch_size,
};
use uuid::Uuid;

/// Payment statuses that hold (or are about to hold) a slice of the order's
/// total; in-flight captures count so concurrent captures cannot both pass.
///
/// `Disputed` is included: a chargeback under dispute is contested money, not a
/// settled loss — the capture is still on the books (and the dispute may
/// resolve back to `Completed`), so it must keep consuming its slice of the
/// order total. Mirrors the SQLite backend exactly.
pub(crate) const CAPTURING_STATUSES: [PaymentTransactionStatus; 7] = [
    PaymentTransactionStatus::Pending,
    PaymentTransactionStatus::Processing,
    PaymentTransactionStatus::RequiresAction,
    PaymentTransactionStatus::Completed,
    PaymentTransactionStatus::PartiallyRefunded,
    PaymentTransactionStatus::Refunded,
    PaymentTransactionStatus::Disputed,
];

/// Whether `status` holds a slice of its order's total (see
/// [`CAPTURING_STATUSES`]).
pub(crate) fn is_capturing(status: PaymentTransactionStatus) -> bool {
    CAPTURING_STATUSES.contains(&status)
}

/// [`CAPTURING_STATUSES`] as strings, to bind to a `status = ANY($n)` predicate.
fn capturing_statuses() -> Vec<String> {
    CAPTURING_STATUSES.iter().map(ToString::to_string).collect()
}

/// Every payment status, so the transition guards below can be derived from the
/// domain state machine instead of from hand-written status lists that drift
/// away from it. `PaymentTransactionStatus` is `#[non_exhaustive]` and does not
/// derive `EnumIter`, so the variants are enumerated once, here.
const ALL_PAYMENT_STATUSES: [PaymentTransactionStatus; 9] = [
    PaymentTransactionStatus::Pending,
    PaymentTransactionStatus::Processing,
    PaymentTransactionStatus::RequiresAction,
    PaymentTransactionStatus::Completed,
    PaymentTransactionStatus::Failed,
    PaymentTransactionStatus::Cancelled,
    PaymentTransactionStatus::Refunded,
    PaymentTransactionStatus::PartiallyRefunded,
    PaymentTransactionStatus::Disputed,
];

/// Every status a payment may currently be in for a write that sets its status
/// to `target`, to bind to a `status = ANY($n)` predicate. Keeping the check
/// inside the UPDATE means a concurrent writer cannot slip between the check and
/// the write.
fn statuses_allowing_transition_to(target: PaymentTransactionStatus) -> Vec<String> {
    ALL_PAYMENT_STATUSES
        .iter()
        .filter(|from| payment_transition_allowed(**from, target))
        .map(ToString::to_string)
        .collect()
}

/// Order-side guards for a capture against `order_id`, all evaluated on ONE
/// `SELECT ... FOR UPDATE` of the order row (so concurrent captures for the
/// same order serialize on the row lock):
///
/// 1. **order status** — a `Cancelled` or `Refunded` order has no money owed on
///    it; creating or completing a capturing payment against it would orphan
///    the captured money (`ValidationError` naming the order status);
/// 2. **currency** — the payment's currency must equal the order's, otherwise
///    the capacity sum below would add unlike units (JPY 100 against a USD 100
///    order used to pass) (`ValidationError` naming both currencies);
/// 3. **capacity** — reject when Σ(captures for the order in a capturing
///    status, excluding `exclude_payment_id`) + `amount` would exceed
///    `orders.total_amount` (`CaptureExceedsOrderTotal`).
///
/// A payment whose `order_id` does not resolve to an order has nothing to cap
/// against and passes. Mirrors the SQLite backend exactly.
pub(crate) async fn check_order_capture_capacity_pg(
    conn: &mut sqlx::PgConnection,
    order_id: Uuid,
    exclude_payment_id: Option<Uuid>,
    amount: Decimal,
    payment_currency: CurrencyCode,
) -> Result<()> {
    let order: Option<(Decimal, String, CurrencyCode)> = sqlx::query_as(
        "SELECT total_amount, status, currency FROM orders WHERE id = $1 FOR UPDATE",
    )
    .bind(order_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(map_db_error)?;
    let Some((total, raw_status, order_currency)) = order else { return Ok(()) };
    let order_status: OrderStatus = raw_status.parse().map_err(|_| {
        CommerceError::DatabaseError(format!("Invalid order.status '{raw_status}'"))
    })?;

    if matches!(order_status, OrderStatus::Cancelled | OrderStatus::Refunded) {
        return Err(CommerceError::ValidationError(format!(
            "Order {order_id} is {order_status}; a payment cannot be captured against it"
        )));
    }
    if payment_currency != order_currency {
        return Err(CommerceError::ValidationError(format!(
            "Payment currency {payment_currency} does not match order {order_id} currency {order_currency}"
        )));
    }

    let (captured,): (Decimal,) = sqlx::query_as(
        "SELECT COALESCE(SUM(CASE WHEN status IN ('completed', 'partially_refunded', 'refunded', 'disputed') AND amount_captured > 0 THEN amount_captured ELSE amount END), 0) FROM payments \
         WHERE order_id = $1 AND status = ANY($2) AND id IS DISTINCT FROM $3",
    )
    .bind(order_id)
    .bind(capturing_statuses())
    .bind(exclude_payment_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(map_db_error)?;

    if captured + amount > total {
        return Err(CommerceError::CaptureExceedsOrderTotal {
            order_id,
            order_total: total.to_string(),
            already_captured: captured.to_string(),
            requested: amount.to_string(),
        });
    }
    Ok(())
}

/// Payments for `order_id` still holding captured money: every payment in a
/// capturing status whose `amount` exceeds its `amount_refunded`. Runs on the
/// caller's connection so the orders module can consult it inside its own
/// cancel transaction.
pub(crate) async fn open_captures_for_order_pg(
    conn: &mut sqlx::PgConnection,
    order_id: Uuid,
) -> Result<Vec<Payment>> {
    let rows = sqlx::query_as::<_, PaymentRow>(
        "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
         amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
         card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
         description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
         FROM payments WHERE order_id = $1 AND status = ANY($2)
         AND (CASE WHEN status IN ('completed', 'partially_refunded', 'refunded', 'disputed') AND amount_captured > 0 THEN amount_captured ELSE amount END) > amount_refunded
         ORDER BY created_at",
    )
    .bind(order_id)
    .bind(capturing_statuses())
    .fetch_all(&mut *conn)
    .await
    .map_err(map_db_error)?;
    rows.into_iter().map(PgPaymentRepository::row_to_payment).collect()
}

/// Money still refundable on `payment`, on the caller's connection: the
/// payment's remaining balance minus every in-flight (`pending`/`processing`)
/// refund, exactly as `create_refund_async` reserves it. Zero when the payment
/// is not in a refundable status.
pub(crate) async fn refundable_remaining_pg(
    conn: &mut sqlx::PgConnection,
    payment: &Payment,
) -> Result<Decimal> {
    if !payment.status.is_refundable() {
        return Ok(Decimal::ZERO);
    }
    let in_flight: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount), 0) FROM refunds \
         WHERE payment_id = $1 AND status IN ($2, $3)",
    )
    .bind(payment.id.into_uuid())
    .bind(RefundStatus::Pending.to_string())
    .bind(RefundStatus::Processing.to_string())
    .fetch_one(&mut *conn)
    .await
    .map_err(map_db_error)?;
    Ok((payment.refundable_remaining() - in_flight).max(Decimal::ZERO))
}

/// Create a `pending` refund of `amount` against `payment` on the caller's
/// connection/transaction, returning the refund id. The in-transaction twin of
/// [`PgPaymentRepository::create_refund_async`] for callers (the returns
/// module) that must settle a refund in the SAME commit as their own state
/// change. The caller must already hold the payment row lock (`FOR UPDATE`).
/// `idempotency_key` is honoured inside the transaction: an existing refund
/// with the key is returned as-is.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn create_refund_pg_tx(
    conn: &mut sqlx::PgConnection,
    payment: &Payment,
    amount: Decimal,
    reason: Option<&str>,
    idempotency_key: Option<&str>,
    notes: Option<&str>,
    now: DateTime<Utc>,
) -> Result<Uuid> {
    if let Some(key) = idempotency_key {
        let existing: Option<RefundRow> = sqlx::query_as(
            "SELECT id, refund_number, payment_id, status, amount, currency, reason, external_id,
                    idempotency_key, failure_reason, notes, refunded_at, created_at, updated_at
             FROM refunds WHERE idempotency_key = $1",
        )
        .bind(key)
        .fetch_optional(&mut *conn)
        .await
        .map_err(map_db_error)?;
        if let Some(row) = existing {
            let existing = PgPaymentRepository::row_to_refund(row)?;
            crate::refund_replay::check_refund_replay(
                &existing,
                &CreateRefund {
                    payment_id: payment.id,
                    amount: Some(amount),
                    reason: reason.map(str::to_owned),
                    idempotency_key: Some(key.into()),
                    notes: notes.map(str::to_owned),
                    ..Default::default()
                },
            )?;
            return Ok(existing.id);
        }
    }
    let mut reserved = payment.clone();
    reserved.amount_refunded +=
        payment.refundable_remaining() - refundable_remaining_pg(conn, payment).await?;
    let refund_amount = reserved.validate_refund(Some(amount))?;

    let id = Uuid::new_v4();
    let refund_number = generate_refund_number();
    sqlx::query(
        "INSERT INTO refunds (id, refund_number, payment_id, status, amount, currency, reason, external_id, idempotency_key, notes, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, $8, $9, $10, $11)",
    )
    .bind(id)
    .bind(&refund_number)
    .bind(payment.id.into_uuid())
    .bind(RefundStatus::Pending.to_string())
    .bind(refund_amount)
    .bind(payment.currency)
    .bind(reason)
    .bind(idempotency_key)
    .bind(notes)
    .bind(now)
    .bind(now)
    .execute(&mut *conn)
    .await
    .map_err(map_db_error)?;
    append_kernel_event_tx(
        conn,
        &KernelOutboxEvent::domain(
            "payments.refund_created.v1",
            "refund",
            id.to_string(),
            serde_json::json!({
                "refund_id": id.to_string(),
                "refund_number": refund_number,
                "payment_id": payment.id.to_string(),
                "amount": refund_amount.to_string(),
                "currency": payment.currency.as_str(),
                "status": RefundStatus::Pending.to_string(),
            }),
            idempotency_key.map(str::to_string),
        ),
    )
    .await?;
    Ok(id)
}

/// Statuses a payment can be voided from when its order is force-cancelled:
/// money that is in flight but not yet captured.
const IN_FLIGHT_STATUSES: [PaymentTransactionStatus; 3] = [
    PaymentTransactionStatus::Pending,
    PaymentTransactionStatus::Processing,
    PaymentTransactionStatus::RequiresAction,
];

/// Void (`cancelled`) every in-flight payment against `order_id`, returning the
/// ids voided. Runs on the caller's connection/transaction so a forced order
/// cancel (`UpdateOrder::void_payments`) voids the holds in the same commit as
/// the status change. Settled payments are NOT touched: captured money leaves
/// through a refund. Mirrors the SQLite implementation.
pub(crate) async fn void_in_flight_payments_for_order_pg(
    conn: &mut sqlx::PgConnection,
    order_id: Uuid,
    now: DateTime<Utc>,
) -> Result<Vec<Uuid>> {
    let in_flight: Vec<String> = IN_FLIGHT_STATUSES.iter().map(ToString::to_string).collect();
    let targets: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, status FROM payments
         WHERE order_id = $1 AND status = ANY($2)
         ORDER BY created_at
         FOR UPDATE",
    )
    .bind(order_id)
    .bind(&in_flight)
    .fetch_all(&mut *conn)
    .await
    .map_err(map_db_error)?;
    let mut voided = Vec::with_capacity(targets.len());
    for (id, previous_status) in targets {
        let rows = sqlx::query(
            "UPDATE payments SET status = $1, updated_at = $2
             WHERE id = $3 AND status = ANY($4)",
        )
        .bind(PaymentTransactionStatus::Cancelled.to_string())
        .bind(now)
        .bind(id)
        .bind(&in_flight)
        .execute(&mut *conn)
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if rows != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "payment {id} void affected {rows} rows, expected 1"
            )));
        }
        let id_str = id.to_string();
        record_outbox_fact(
            conn,
            RecordedFact {
                event_type: "payment.voided",
                aggregate_type: "payment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "payment_id": id_str,
                    "order_id": order_id.to_string(),
                    "previous_status": previous_status,
                    "status": PaymentTransactionStatus::Cancelled.to_string(),
                }),
            },
        )
        .await?;
        voided.push(id);
    }
    Ok(voided)
}

/// The order's payment ledger (every payment row against `order_id`), summed
/// in exact `Decimal`. Mirrors the SQLite `order_payment_ledger_conn`.
pub(crate) async fn order_payment_ledger_pg(
    conn: &mut sqlx::PgConnection,
    order_id: Uuid,
) -> Result<OrderPaymentLedger> {
    let rows: Vec<(String, Decimal, Decimal)> = sqlx::query_as(
        "SELECT status, \
         CASE WHEN status IN ('completed', 'partially_refunded', 'refunded', 'disputed') AND amount_captured > 0 THEN amount_captured ELSE amount END, \
         amount_refunded FROM payments WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(map_db_error)?;
    let mut ledger = OrderPaymentLedger::default();
    for (raw_status, amount, refunded) in rows {
        let status: PaymentTransactionStatus = raw_status.parse().map_err(|_| {
            CommerceError::DatabaseError(format!("Invalid payment status '{raw_status}'"))
        })?;
        ledger.record(status, amount, refunded);
    }
    Ok(ledger)
}

/// The payment status `order_id`'s ledger implies, given the order's stored
/// `total` and `current` payment status ([`PaymentStatus::derive`]).
pub(crate) async fn derive_order_payment_status_pg(
    conn: &mut sqlx::PgConnection,
    order_id: Uuid,
    total: Decimal,
    current: PaymentStatus,
) -> Result<PaymentStatus> {
    Ok(PaymentStatus::derive(total, &order_payment_ledger_pg(conn, order_id).await?, current))
}

/// Recompute `orders.payment_status` for `order_id` from its payment ledger,
/// on the caller's transaction, and write it when it changed (bumping the
/// order's `version` and `updated_at`, and emitting
/// `orders.payment_status_changed.v1` in the same commit).
///
/// The order row is locked `FOR UPDATE` BEFORE the ledger is read, so two
/// concurrent payment/refund writes on one order serialize here and the second
/// derives from a ledger that includes the first's committed change (READ
/// COMMITTED re-reads per statement). A payment whose `order_id` does not
/// resolve to an order is a no-op. Returns the emitted event's id, or `None`
/// when nothing changed. Mirrors the SQLite `sync_order_payment_status_tx`.
pub(crate) async fn sync_order_payment_status_pg(
    conn: &mut sqlx::PgConnection,
    order_id: Uuid,
    now: DateTime<Utc>,
) -> Result<Option<Uuid>> {
    let order: Option<(Decimal, String, i32)> = sqlx::query_as(
        "SELECT total_amount, payment_status, version FROM orders WHERE id = $1 FOR UPDATE",
    )
    .bind(order_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(map_db_error)?;
    let Some((total, raw_status, version)) = order else { return Ok(None) };
    let before: PaymentStatus = raw_status.parse().map_err(|_| {
        CommerceError::DatabaseError(format!("Invalid order.payment_status '{raw_status}'"))
    })?;
    let after = derive_order_payment_status_pg(conn, order_id, total, before).await?;
    if after == before {
        return Ok(None);
    }
    let rows = sqlx::query(
        "UPDATE orders SET payment_status = $1, updated_at = $2, version = version + 1
         WHERE id = $3 AND version = $4",
    )
    .bind(after.to_string())
    .bind(now)
    .bind(order_id)
    .bind(version)
    .execute(&mut *conn)
    .await
    .map_err(map_db_error)?
    .rows_affected();
    if rows == 0 {
        return Err(CommerceError::VersionConflict {
            entity: "order".to_string(),
            id: order_id.to_string(),
            expected_version: version,
        });
    }
    let event = KernelOutboxEvent::domain(
        "orders.payment_status_changed.v1",
        "order",
        order_id.to_string(),
        serde_json::json!({
            "order_id": order_id.to_string(),
            "payment_status_before": before.to_string(),
            "payment_status_after": after.to_string(),
            "version_before": version,
            "version_after": version + 1,
            "total_amount": total.to_string(),
        }),
        None,
    );
    append_kernel_event_tx(conn, &event).await?;
    Ok(Some(event.id))
}

/// [`sync_order_payment_status_pg`] for the order `payment_id` belongs to.
pub(crate) async fn sync_order_payment_status_for_payment_pg(
    conn: &mut sqlx::PgConnection,
    payment_id: Uuid,
    now: DateTime<Utc>,
) -> Result<Option<Uuid>> {
    let order_id: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT order_id FROM payments WHERE id = $1")
            .bind(payment_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(map_db_error)?;
    match order_id.flatten() {
        Some(order_id) => sync_order_payment_status_pg(conn, order_id, now).await,
        None => Ok(None),
    }
}

/// Whether any payment row references `order_id`, on the caller's connection.
/// The orders module consults it inside its delete transaction.
pub(crate) async fn order_has_payments_pg(
    conn: &mut sqlx::PgConnection,
    order_id: Uuid,
) -> Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM payments WHERE order_id = $1)")
        .bind(order_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(map_db_error)
}

/// Record a lost chargeback on `payment` (currently `Disputed`, being moved to
/// `Refunded` by the caller's status write) inside the caller's transaction.
///
/// PostgreSQL twin of the SQLite `record_lost_chargeback_tx`: a `completed`
/// refund-ledger row for the whole remaining balance, stamped `reason =`
/// [`stateset_core::LOST_CHARGEBACK_REFUND_REASON`], `amount_refunded =
/// amount`, and a `payments.chargeback_lost.v1` event. The caller then
/// re-derives the order's payment status from the ledger. Returns the ledger
/// row's id.
pub(crate) async fn record_lost_chargeback_pg(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    payment: &Payment,
    now: DateTime<Utc>,
) -> Result<Uuid> {
    super::ar_settlement::require_unallocated(
        tx,
        payment.id.into_uuid(),
        rust_decimal::Decimal::ZERO,
    )
    .await?;
    let conn = tx.as_mut();
    let captured = payment.captured_amount();
    let reversed = (captured - payment.amount_refunded).max(Decimal::ZERO);
    let id = Uuid::new_v4();
    let refund_number = generate_refund_number();
    sqlx::query(
        "INSERT INTO refunds (id, refund_number, payment_id, status, amount, currency, reason,
                              external_id, idempotency_key, notes, refunded_at, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, NULL, $8, $9, $9, $9)",
    )
    .bind(id)
    .bind(&refund_number)
    .bind(payment.id.into_uuid())
    .bind(RefundStatus::Completed.to_string())
    .bind(reversed)
    .bind(payment.currency)
    .bind(stateset_core::LOST_CHARGEBACK_REFUND_REASON)
    .bind("chargeback lost: the card network reversed the charge")
    .bind(now)
    .execute(&mut *conn)
    .await
    .map_err(map_db_error)?;
    let rows = sqlx::query(
        "UPDATE payments SET amount_refunded = $1, updated_at = $2 WHERE id = $3 AND status = $4",
    )
    .bind(captured)
    .bind(now)
    .bind(payment.id.into_uuid())
    .bind(PaymentTransactionStatus::Refunded.to_string())
    .execute(&mut *conn)
    .await
    .map_err(map_db_error)?
    .rows_affected();
    if rows == 0 {
        return Err(transition_conflict(
            PaymentTransactionStatus::Disputed,
            PaymentTransactionStatus::Refunded,
        ));
    }
    append_kernel_event_tx(
        conn,
        &KernelOutboxEvent::domain(
            "payments.chargeback_lost.v1",
            "payment",
            payment.id.to_string(),
            serde_json::json!({
                "payment_id": payment.id.to_string(),
                "order_id": payment.order_id.map(|id| id.to_string()),
                "refund_id": id.to_string(),
                "refund_number": refund_number,
                "amount": reversed.to_string(),
                "currency": payment.currency.as_str(),
            }),
            None,
        ),
    )
    .await?;
    super::ledger_payment::refund(tx, id).await?;
    Ok(id)
}

#[derive(Debug, Clone)]
pub struct PgPaymentRepository {
    pool: PgPool,
}

#[derive(FromRow)]
pub(crate) struct PaymentRow {
    id: Uuid,
    payment_number: String,
    order_id: Option<Uuid>,
    invoice_id: Option<Uuid>,
    customer_id: Option<Uuid>,
    status: String,
    payment_method: String,
    amount: Decimal,
    #[sqlx(default)]
    amount_captured: Decimal,
    currency: CurrencyCode,
    amount_refunded: Decimal,
    external_id: Option<String>,
    idempotency_key: Option<String>,
    processor: Option<String>,
    card_brand: Option<String>,
    card_last4: Option<String>,
    card_exp_month: Option<i32>,
    card_exp_year: Option<i32>,
    billing_email: Option<String>,
    billing_name: Option<String>,
    billing_address: Option<String>,
    description: Option<String>,
    failure_reason: Option<String>,
    failure_code: Option<String>,
    metadata: Option<String>,
    paid_at: Option<DateTime<Utc>>,
    version: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
pub(crate) struct RefundRow {
    id: Uuid,
    refund_number: String,
    payment_id: Uuid,
    status: String,
    amount: Decimal,
    currency: CurrencyCode,
    reason: Option<String>,
    external_id: Option<String>,
    idempotency_key: Option<String>,
    failure_reason: Option<String>,
    notes: Option<String>,
    refunded_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct PaymentMethodRow {
    id: Uuid,
    customer_id: Uuid,
    method_type: String,
    is_default: bool,
    card_brand: Option<String>,
    card_last4: Option<String>,
    card_exp_month: Option<i32>,
    card_exp_year: Option<i32>,
    cardholder_name: Option<String>,
    bank_name: Option<String>,
    account_last4: Option<String>,
    external_id: Option<String>,
    billing_address: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

/// Capture payment `id` on the caller's transaction, optionally for a partial
/// amount (`0 < partial <= payment.amount`).
pub(crate) async fn capture_pg(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    amount: Option<Decimal>,
    now: DateTime<Utc>,
) -> Result<()> {
    let conn = tx.as_mut();
    let target = PaymentTransactionStatus::Completed;

    let (raw_status, order_id, authorized, currency): (
        String,
        Option<Uuid>,
        Decimal,
        CurrencyCode,
    ) = sqlx::query_as(
        "SELECT status, order_id, amount, currency FROM payments WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(map_db_error)?
    .ok_or(CommerceError::NotFound)?;
    let current: PaymentTransactionStatus = raw_status.parse().map_err(|_| {
        CommerceError::DatabaseError(format!("Invalid payment status '{raw_status}'"))
    })?;
    if !payment_transition_allowed(current, target) {
        return Err(transition_conflict(current, target));
    }

    let capture_amount = match amount {
        Some(partial) => {
            if partial <= Decimal::ZERO {
                return Err(CommerceError::ValidationError(
                    "Capture amount must be greater than zero".into(),
                ));
            }
            if partial > authorized {
                return Err(CommerceError::ValidationError(format!(
                    "Capture amount {partial} exceeds authorized amount {authorized}"
                )));
            }
            stateset_core::validate_money_scale(currency, partial)?;
            partial
        }
        None => authorized,
    };

    if let Some(order_id) = order_id {
        check_order_capture_capacity_pg(&mut *conn, order_id, Some(id), capture_amount, currency)
            .await?;
    }

    let rows = sqlx::query(
        "UPDATE payments SET status = $1, amount_captured = $2, paid_at = $3, updated_at = $4
         WHERE id = $5 AND status = ANY($6)",
    )
    .bind(target.to_string())
    .bind(capture_amount)
    .bind(now)
    .bind(now)
    .bind(id)
    .bind(statuses_allowing_transition_to(target))
    .execute(&mut *conn)
    .await
    .map_err(map_db_error)?
    .rows_affected();
    if rows == 0 {
        return Err(transition_conflict(current, target));
    }
    if let Some(order_id) = order_id {
        sync_order_payment_status_pg(&mut *conn, order_id, now).await?;
    }
    super::ledger_payment::payment(tx, id).await?;
    Ok(())
}

/// Capture payment `id` in full on the caller's transaction (shared by
/// [`PgPaymentRepository::mark_completed_async`] and the governed
/// `payments.complete` kernel command).
pub(crate) async fn mark_completed_pg(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    now: DateTime<Utc>,
) -> Result<()> {
    capture_pg(tx, id, None, now).await
}

/// Shared repository/kernel settlement step. Lock the payment before its
/// refund, matching capture/chargeback lock order and serializing sibling refunds.
pub(crate) async fn complete_refund_pg(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    now: DateTime<Utc>,
) -> Result<(Refund, Option<RefundStatus>)> {
    let payment_id: Uuid = sqlx::query_scalar("SELECT payment_id FROM refunds WHERE id = $1")
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
    let row = sqlx::query_as::<_, PaymentRow>("SELECT * FROM payments WHERE id = $1 FOR UPDATE")
        .bind(payment_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
    let payment = PgPaymentRepository::row_to_payment(row)?;
    let row = sqlx::query_as::<_, RefundRow>("SELECT * FROM refunds WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
    let refund = PgPaymentRepository::row_to_refund(row)?;
    if refund.payment_id != payment.id {
        return Err(CommerceError::Conflict("Refund payment changed".into()));
    }
    let previous = refund.status;
    if previous == RefundStatus::Completed {
        return Ok((refund, None));
    }
    if previous.is_terminal() {
        return Err(CommerceError::ValidationError(format!("Cannot complete a {previous} refund")));
    }
    let (new_refunded, new_status) =
        crate::rules::payments::refund_completion_balance(&payment, &refund)?;
    super::ar_settlement::require_unallocated(
        tx,
        payment_id,
        payment.captured_amount() - new_refunded,
    )
    .await?;
    let rows = sqlx::query(
        "UPDATE refunds SET status = 'completed', refunded_at = $1, updated_at = $1 WHERE id = $2",
    )
    .bind(now)
    .bind(id)
    .execute(tx.as_mut())
    .await
    .map_err(map_db_error)?
    .rows_affected();
    if rows != 1 {
        return Err(CommerceError::DatabaseError(
            "refund completion did not persist its status transition".into(),
        ));
    }
    let rows = sqlx::query("UPDATE payments SET amount_refunded = $1, status = $2, updated_at = $3 WHERE id = $4 AND status = ANY($5)")
        .bind(new_refunded).bind(new_status.to_string()).bind(now).bind(payment_id).bind(statuses_allowing_transition_to(new_status))
        .execute(tx.as_mut()).await.map_err(map_db_error)?.rows_affected();
    if rows != 1 {
        return Err(transition_conflict(payment.status, new_status));
    }
    super::ledger_payment::refund(tx, id).await?;
    sync_order_payment_status_for_payment_pg(tx.as_mut(), payment_id, now).await?;
    let row = sqlx::query_as::<_, RefundRow>("SELECT * FROM refunds WHERE id = $1")
        .bind(id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
    Ok((PgPaymentRepository::row_to_refund(row)?, Some(previous)))
}

/// Append the predicates of a [`PaymentFilter`]. `list_async` and
/// `count_async` both build their query from this, so a filtered count always
/// describes the filtered list.
fn push_payment_filters(
    query: &mut sqlx::QueryBuilder<'_, sqlx::Postgres>,
    filter: &PaymentFilter,
) {
    if let Some(order_id) = filter.order_id {
        query.push(" AND order_id = ").push_bind(order_id.into_uuid());
    }
    if let Some(invoice_id) = filter.invoice_id {
        query.push(" AND invoice_id = ").push_bind(invoice_id);
    }
    if let Some(customer_id) = filter.customer_id {
        query.push(" AND customer_id = ").push_bind(customer_id.into_uuid());
    }
    if let Some(status) = &filter.status {
        query.push(" AND status = ").push_bind(status.to_string());
    }
    if let Some(payment_method) = &filter.payment_method {
        query.push(" AND payment_method = ").push_bind(payment_method.to_string());
    }
    if let Some(processor) = &filter.processor {
        query.push(" AND processor = ").push_bind(processor.clone());
    }
    if let Some(currency) = &filter.currency {
        query.push(" AND currency = ").push_bind(currency.as_str().to_string());
    }
    if let Some(min_amount) = filter.min_amount {
        query.push(" AND amount >= ").push_bind(min_amount);
    }
    if let Some(max_amount) = filter.max_amount {
        query.push(" AND amount <= ").push_bind(max_amount);
    }
    if let Some(from_date) = filter.from_date {
        query.push(" AND created_at >= ").push_bind(from_date);
    }
    if let Some(to_date) = filter.to_date {
        query.push(" AND created_at <= ").push_bind(to_date);
    }
}

impl PgPaymentRepository {
    async fn read_payment_on(conn: &mut sqlx::PgConnection, id: Uuid) -> Result<Option<Payment>> {
        let row = sqlx::query_as::<_, PaymentRow>(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
             amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
             card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
             description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
             FROM payments WHERE id = $1"
        )
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_payment).transpose()
    }
    pub(super) async fn update_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        input: UpdatePayment,
    ) -> Result<Payment> {
        let now = Utc::now();

        let row = sqlx::query_as::<_, PaymentRow>(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
             amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
             card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
             description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
             FROM payments WHERE id = $1 FOR UPDATE"
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        let payment = Self::row_to_payment(row)?;
        let current = payment.status;
        let target = input.status.unwrap_or(current);
        if !payment_transition_allowed(current, target) {
            return Err(transition_conflict(current, target));
        }
        ensure_not_refund_by_status_flip(current, target)?;

        // A write that moves the payment from a non-capturing status into a
        // capturing one re-acquires a slice of the order total, so it gets the
        // same in-transaction order guards as `mark_completed_async` (capacity,
        // order status, currency). Today no legal edge does this (every
        // non-capturing status is terminal), so this is the guard that keeps
        // `update` honest if the state machine ever grows one.
        if !is_capturing(current)
            && is_capturing(target)
            && let Some(order_id) = payment.order_id
        {
            check_order_capture_capacity_pg(
                tx.as_mut(),
                order_id.into_uuid(),
                Some(id),
                payment.amount,
                payment.currency,
            )
            .await?;
        }

        // A lost chargeback is recorded on the ledger after the status write;
        // keep the pre-write payment for it.
        let chargeback = current.is_lost_chargeback(target).then(|| payment.clone());
        let captured_after =
            if target == PaymentTransactionStatus::Completed && payment.amount_captured.is_zero() {
                payment.amount
            } else {
                payment.amount_captured
            };
        let paid_at_after = if target == PaymentTransactionStatus::Completed {
            Some(payment.paid_at.unwrap_or(now))
        } else {
            payment.paid_at
        };
        let rows = sqlx::query(
            "UPDATE payments SET status = $1, amount_captured = $2, paid_at = $3, external_id = $4, failure_reason = $5,
             failure_code = $6, metadata = $7, updated_at = $8
             WHERE id = $9 AND status = ANY($10)",
        )
        .bind(target.to_string())
        .bind(captured_after)
        .bind(paid_at_after)
        .bind(input.external_id.or(payment.external_id))
        .bind(input.failure_reason.or(payment.failure_reason))
        .bind(input.failure_code.or(payment.failure_code))
        .bind(input.metadata.or(payment.metadata))
        .bind(now)
        .bind(id)
        .bind(statuses_allowing_transition_to(target))
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if rows == 0 {
            return Err(transition_conflict(current, target));
        }
        if target == PaymentTransactionStatus::Cancelled {
            let gl = super::general_ledger::PgGeneralLedgerRepository::new(self.pool.clone());
            super::ledger_reversal::reverse_source(tx, &gl, "payment", id, now.date_naive())
                .await?;
        }
        if target == PaymentTransactionStatus::Completed {
            super::ledger_payment::payment(tx, id).await?;
        }
        if let Some(disputed) = &chargeback {
            record_lost_chargeback_pg(tx, disputed, now).await?;
        }
        if current != target
            && let Some(order_id) = payment.order_id
        {
            sync_order_payment_status_pg(tx.as_mut(), order_id.into_uuid(), now).await?;
        }
        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
            RecordedFact {
                event_type: "payment.updated",
                aggregate_type: "payment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "payment_id": id_str,
                    "order_id": payment.order_id.map(|oid| oid.to_string()),
                    "previous_status": current.to_string(),
                    "status": target.to_string(),
                    "amount": payment.amount.to_string(),
                    "currency": payment.currency.as_str(),
                }),
            },
        )
        .await?;

        Self::read_payment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }
    pub(super) async fn mark_failed_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        reason: &str,
        code: Option<&str>,
    ) -> Result<Payment> {
        let now = Utc::now();
        let target = PaymentTransactionStatus::Failed;

        let (raw_status,): (String,) =
            sqlx::query_as("SELECT status FROM payments WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let current: PaymentTransactionStatus = raw_status.parse().map_err(|_| {
            CommerceError::DatabaseError(format!("Invalid payment status '{raw_status}'"))
        })?;

        let rows = sqlx::query(
            "UPDATE payments SET status = $1, failure_reason = $2, failure_code = $3,
             updated_at = $4 WHERE id = $5 AND status = ANY($6)",
        )
        .bind(target.to_string())
        .bind(reason)
        .bind(code)
        .bind(now)
        .bind(id)
        .bind(statuses_allowing_transition_to(target))
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if rows == 0 {
            return Err(transition_conflict(current, target));
        }
        sync_order_payment_status_for_payment_pg(tx.as_mut(), id, now).await?;
        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
            RecordedFact {
                event_type: "payment.failed",
                aggregate_type: "payment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "payment_id": id_str,
                    "previous_status": current.to_string(),
                    "status": target.to_string(),
                    "failure_code": code,
                }),
            },
        )
        .await?;

        Self::read_payment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub(crate) fn row_to_payment(row: PaymentRow) -> Result<Payment> {
        let PaymentRow {
            id,
            payment_number,
            order_id,
            invoice_id,
            customer_id,
            status,
            payment_method,
            amount,
            amount_captured,
            currency,
            amount_refunded,
            external_id,
            idempotency_key,
            processor,
            card_brand,
            card_last4,
            card_exp_month,
            card_exp_year,
            billing_email,
            billing_name,
            billing_address,
            description,
            failure_reason,
            failure_code,
            metadata,
            paid_at,
            version,
            created_at,
            updated_at,
        } = row;

        let status: PaymentTransactionStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid payment.status '{}': {}", status, e))
        })?;
        let payment_method: PaymentMethodType = payment_method.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid payment.payment_method '{}': {}",
                payment_method, e
            ))
        })?;
        let card_brand = match card_brand {
            Some(value) => Some(value.parse().map_err(|e| {
                CommerceError::DatabaseError(format!(
                    "Invalid payment.card_brand '{}': {}",
                    value, e
                ))
            })?),
            None => None,
        };

        Ok(Payment {
            id: PaymentId::from(id),
            payment_number,
            order_id: order_id.map(OrderId::from),
            invoice_id,
            customer_id: customer_id.map(CustomerId::from),
            status,
            payment_method,
            amount,
            amount_captured,
            currency,
            amount_refunded,
            external_id,
            idempotency_key,
            processor,
            card_brand,
            card_last4,
            card_exp_month,
            card_exp_year,
            blockchain_network: None,
            stablecoin_type: None,
            from_wallet_address: None,
            to_wallet_address: None,
            tx_hash: None,
            block_number: None,
            confirmations: None,
            token_address: None,
            ves_intent_id: None,
            billing_email,
            billing_name,
            billing_address,
            description,
            failure_reason,
            failure_code,
            metadata,
            paid_at,
            version,
            created_at,
            updated_at,
        })
    }

    pub(crate) fn row_to_refund(row: RefundRow) -> Result<Refund> {
        let RefundRow {
            id,
            refund_number,
            payment_id,
            status,
            amount,
            currency,
            reason,
            external_id,
            idempotency_key,
            failure_reason,
            notes,
            refunded_at,
            created_at,
            updated_at,
        } = row;

        let status: RefundStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid refund.status '{}': {}", status, e))
        })?;

        Ok(Refund {
            id,
            refund_number,
            payment_id: PaymentId::from(payment_id),
            status,
            amount,
            currency,
            reason,
            external_id,
            idempotency_key,
            failure_reason,
            notes,
            refunded_at,
            created_at,
            updated_at,
        })
    }

    fn row_to_payment_method(row: PaymentMethodRow) -> Result<PaymentMethod> {
        let PaymentMethodRow {
            id,
            customer_id,
            method_type,
            is_default,
            card_brand,
            card_last4,
            card_exp_month,
            card_exp_year,
            cardholder_name,
            bank_name,
            account_last4,
            external_id,
            billing_address,
            created_at,
            updated_at,
        } = row;

        let method_type: PaymentMethodType = method_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid payment_method.method_type '{}': {}",
                method_type, e
            ))
        })?;
        let card_brand = match card_brand {
            Some(value) => Some(value.parse().map_err(|e| {
                CommerceError::DatabaseError(format!(
                    "Invalid payment_method.card_brand '{}': {}",
                    value, e
                ))
            })?),
            None => None,
        };

        Ok(PaymentMethod {
            id,
            customer_id: CustomerId::from(customer_id),
            method_type,
            is_default,
            card_brand,
            card_last4,
            card_exp_month,
            card_exp_year,
            cardholder_name,
            bank_name,
            account_last4,
            wallet_address: None,
            blockchain_network: None,
            stablecoin_type: None,
            external_id,
            billing_address,
            created_at,
            updated_at,
        })
    }

    /// Create payment (async)
    pub async fn create_async(&self, input: CreatePayment) -> Result<Payment> {
        input.validate()?;
        // A duplicate idempotency key is only a replay when it carries the
        // SAME request (`Payment::check_idempotent_replay`); a different
        // amount/order/currency/method under a reused key is a `Conflict`.
        if let Some(key) = input.idempotency_key.as_deref()
            && let Some(existing) = self.get_by_idempotency_key_async(key).await?
        {
            existing.check_idempotent_replay(&input)?;
            return Ok(existing);
        }

        let id = Uuid::new_v4();
        let now = Utc::now();
        let payment_number = generate_payment_number();
        // Currency resolution, the over-capture check and the INSERT share one
        // transaction; the guard locks the order row so concurrent captures
        // serialize. The outbox event is built from the resolved currency so
        // the event and the row always agree.
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let currency = resolve_currency_with_executor(input.currency, tx.as_mut()).await?;
        let outbox_event = KernelOutboxEvent::domain(
            "payments.created.v1",
            "payment",
            id.to_string(),
            serde_json::json!({
                "payment_id": id.to_string(),
                "payment_number": payment_number,
                "order_id": input.order_id.map(|value| value.to_string()),
                "amount": input.amount.to_string(),
                "currency": currency.as_str(),
                "status": PaymentTransactionStatus::Pending.to_string(),
            }),
            input.idempotency_key.clone(),
        );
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

        let inserted = sqlx::query(
            "INSERT INTO payments (id, payment_number, order_id, invoice_id, customer_id, status,
             payment_method, amount, currency, amount_refunded, external_id, idempotency_key, processor,
             card_brand, card_last4, card_exp_month, card_exp_year, billing_email, billing_name,
             billing_address, description, metadata, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24)"
        )
        .bind(id)
        .bind(&payment_number)
        .bind(input.order_id.map(|oid| oid.into_uuid()))
        .bind(input.invoice_id)
        .bind(input.customer_id.map(|cid| cid.into_uuid()))
        .bind(PaymentTransactionStatus::Pending.to_string())
        .bind(input.payment_method.to_string())
        .bind(input.amount)
        .bind(currency)
        .bind(Decimal::ZERO)
        .bind(&input.external_id)
        .bind(&input.idempotency_key)
        .bind(&input.processor)
        .bind(input.card_brand.map(|b| b.to_string()))
        .bind(&input.card_last4)
        .bind(input.card_exp_month)
        .bind(input.card_exp_year)
        .bind(&input.billing_email)
        .bind(&input.billing_name)
        .bind(&input.billing_address)
        .bind(&input.description)
        .bind(&input.metadata)
        .bind(now)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error);

        // Two callers racing the same idempotency key can both miss the
        // pre-transaction lookup; the loser's INSERT then trips the UNIQUE index
        // on `idempotency_key`. That is the idempotent case, not an error: roll
        // back and return the row the winner wrote.
        if let Err(err) = inserted {
            if let (CommerceError::Conflict(_), Some(key)) =
                (&err, input.idempotency_key.as_deref())
            {
                drop(tx);
                if let Some(existing) = self.get_by_idempotency_key_async(key).await? {
                    existing.check_idempotent_replay(&input)?;
                    return Ok(existing);
                }
            }
            return Err(err);
        }
        append_kernel_event_tx(tx.as_mut(), &outbox_event).await?;
        if let Some(order_id) = input.order_id {
            sync_order_payment_status_pg(tx.as_mut(), order_id.into_uuid(), now).await?;
        }
        tx.commit().await.map_err(map_db_error)?;

        self.get_async(id).await?.ok_or(CommerceError::NotFound)
    }

    /// Get payment by ID (async)
    pub async fn get_async(&self, id: Uuid) -> Result<Option<Payment>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::read_payment_on(&mut conn, id).await
    }

    /// Get payment by number (async)
    pub async fn get_by_number_async(&self, payment_number: &str) -> Result<Option<Payment>> {
        let row = sqlx::query_as::<_, PaymentRow>(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
             amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
             card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
             description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
             FROM payments WHERE payment_number = $1"
        )
        .bind(payment_number)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_payment).transpose()
    }

    /// Get payment by external ID (async)
    pub async fn get_by_external_id_async(&self, external_id: &str) -> Result<Option<Payment>> {
        let row = sqlx::query_as::<_, PaymentRow>(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
             amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
             card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
             description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
             FROM payments WHERE external_id = $1"
        )
        .bind(external_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_payment).transpose()
    }

    async fn get_by_idempotency_key_async(&self, key: &str) -> Result<Option<Payment>> {
        let row = sqlx::query_as::<_, PaymentRow>(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
             amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
             card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
             description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
             FROM payments WHERE idempotency_key = $1"
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_payment).transpose()
    }

    /// Update payment (async)
    ///
    /// The read, the transition check and the write share ONE transaction with
    /// `SELECT ... FOR UPDATE` on the payment row, and the status check is a
    /// `status = ANY(...)` predicate on the UPDATE itself, so a concurrent
    /// writer cannot slip between them. (Previously the status was written
    /// unconditionally on a lock-free pool connection, which let
    /// `cancel`/`mark_failed` — both of which funnel through here — flip a
    /// `Completed` payment into a status that releases its slice of the order
    /// total, so the same order could be captured twice.)
    ///
    /// A request that does not change the status (`input.status == None`, or the
    /// status it already has) is always a legal self-transition and never
    /// conflicts.
    pub async fn update_async(&self, id: Uuid, input: UpdatePayment) -> Result<Payment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let payment = self.update_tx(&mut tx, id, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(payment)
    }

    /// List payments (async)
    pub async fn list_async(&self, filter: PaymentFilter) -> Result<Vec<Payment>> {
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
             amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
             card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
             description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
             FROM payments WHERE 1=1",
        );
        push_payment_filters(&mut query, &filter);
        query
            .push(" ORDER BY created_at DESC LIMIT ")
            .push_bind(super::effective_limit(filter.limit))
            .push(" OFFSET ")
            .push_bind(i64::from(filter.offset.unwrap_or(0)));

        let rows = query
            .build_query_as::<PaymentRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;
        let mut payments = Vec::with_capacity(rows.len());
        for row in rows {
            payments.push(Self::row_to_payment(row)?);
        }
        Ok(payments)
    }

    /// Get payments for order (async)
    pub async fn for_order_async(&self, order_id: Uuid) -> Result<Vec<Payment>> {
        self.list_async(PaymentFilter {
            order_id: Some(OrderId::from(order_id)),
            ..Default::default()
        })
        .await
    }

    /// Get payments for invoice (async)
    pub async fn for_invoice_async(&self, invoice_id: Uuid) -> Result<Vec<Payment>> {
        self.list_async(PaymentFilter { invoice_id: Some(invoice_id), ..Default::default() }).await
    }

    /// Payments for `order_id` still holding captured money (async); see
    /// [`PaymentRepository::open_captures_for_order`].
    pub async fn open_captures_for_order_async(&self, order_id: Uuid) -> Result<Vec<Payment>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        open_captures_for_order_pg(conn.as_mut(), order_id).await
    }

    /// Mark payment as processing (async)
    pub async fn mark_processing_async(&self, id: Uuid) -> Result<Payment> {
        self.update_async(
            id,
            UpdatePayment {
                status: Some(PaymentTransactionStatus::Processing),
                ..Default::default()
            },
        )
        .await
    }

    /// Mark payment as completed (async)
    pub async fn mark_completed_async(&self, id: Uuid) -> Result<Payment> {
        self.capture_async(id, None).await
    }

    /// Capture payment in full (`None`) or partially (`Some(amount)`) (async)
    pub async fn capture_async(&self, id: Uuid, amount: Option<Decimal>) -> Result<Payment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        capture_pg(&mut tx, id, amount, Utc::now()).await?;
        let payment =
            Self::read_payment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)?;
        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
            RecordedFact {
                event_type: "payments.completed.v1",
                aggregate_type: "payment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "payment_id": id_str,
                    "order_id": payment.order_id.map(|oid| oid.to_string()),
                    "amount": payment.amount.to_string(),
                    "amount_captured": payment.captured_amount().to_string(),
                    "currency": payment.currency.as_str(),
                    "status": payment.status.to_string(),
                }),
            },
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;

        Ok(payment)
    }

    /// Mark payment as failed (async)
    ///
    /// Status-guarded, for the same reason as [`Self::update_async`]: a
    /// `Completed` payment is settled money whose refund ledger points at it,
    /// and `failed` is not a capturing status — flipping it would release the
    /// order-total slice the capture is consuming and let the order be captured
    /// again.
    pub async fn mark_failed_async(
        &self,
        id: Uuid,
        reason: &str,
        code: Option<&str>,
    ) -> Result<Payment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let payment = Self::mark_failed_tx(&mut tx, id, reason, code).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(payment)
    }

    /// Cancel payment (async)
    ///
    /// Routes through [`Self::update_async`], so the state machine guard
    /// applies: a `Completed`/`PartiallyRefunded`/`Refunded` payment cannot be
    /// cancelled.
    pub async fn cancel_async(&self, id: Uuid) -> Result<Payment> {
        self.update_async(
            id,
            UpdatePayment {
                status: Some(PaymentTransactionStatus::Cancelled),
                ..Default::default()
            },
        )
        .await
    }

    /// Create refund (async)
    ///
    /// The payment read, the over-refund validation, and the refund `INSERT` all
    /// run inside ONE transaction, and the payment row is locked with
    /// `SELECT ... FOR UPDATE` up front. The lock serializes concurrent
    /// `create_refund_async` calls for the same payment: each caller sees the
    /// other's freshly-inserted in-flight refund and cannot both pass the
    /// remaining-balance check. (Previously the read+validate happened on a
    /// lock-free pool connection with no transaction, so two callers could each
    /// validate against the same stale balance and together over-refund the
    /// payment once both were completed — the TOCTOU race that the SQLite
    /// backend already closed with its `IMMEDIATE` transaction.)
    pub async fn create_refund_async(&self, input: CreateRefund) -> Result<Refund> {
        if let Some(key) = input.idempotency_key.as_deref()
            && let Some(existing) = self.get_refund_by_idempotency_key_async(key).await?
        {
            crate::refund_replay::check_refund_replay(&existing, &input)?;
            return Ok(existing);
        }

        let raw_payment_id = input.payment_id.into_uuid();
        let id = Uuid::new_v4();
        let now = Utc::now();
        let refund_number = generate_refund_number();

        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        // Lock the payment row for the duration of the transaction so a
        // concurrent refund of the same payment is serialized behind us.
        let row = sqlx::query_as::<_, PaymentRow>(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
             amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
             card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
             description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
             FROM payments WHERE id = $1 FOR UPDATE"
        )
        .bind(raw_payment_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        let mut payment = Self::row_to_payment(row)?;
        // A concurrent identical request may have inserted its refund while
        // we waited for this payment's row lock. Replay before capacity checks.
        if let Some(key) = input.idempotency_key.as_deref() {
            let existing = sqlx::query_as::<_, RefundRow>(
                "SELECT id, refund_number, payment_id, status, amount, currency, reason, external_id,
                        idempotency_key, failure_reason, notes, refunded_at, created_at, updated_at
                 FROM refunds WHERE idempotency_key = $1"
            ).bind(key).fetch_optional(tx.as_mut()).await.map_err(map_db_error)?;
            if let Some(existing) = existing {
                let existing = Self::row_to_refund(existing)?;
                crate::refund_replay::check_refund_replay(&existing, &input)?;
                tx.commit().await.map_err(map_db_error)?;
                return Ok(existing);
            }
        }
        input.validate_for_currency(payment.currency)?;

        // Reserve against in-flight (non-terminal) refunds as well as the
        // already-committed `amount_refunded`. A `Pending`/`Processing` refund
        // has not yet folded its amount into `amount_refunded`, but it WILL once
        // completed, so it must count against the remaining refundable balance to
        // prevent concurrent over-refund. `Failed`/`Cancelled` refunds release
        // their reservation and are excluded.
        //
        // The `amount` column is `DECIMAL`, so `SUM` is exact NUMERIC arithmetic;
        // a missing row (`NULL`) coalesces to zero.
        let in_flight: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount), 0) FROM refunds \
             WHERE payment_id = $1 AND status IN ($2, $3)",
        )
        .bind(raw_payment_id)
        .bind(RefundStatus::Pending.to_string())
        .bind(RefundStatus::Processing.to_string())
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        // Fold the in-flight reservation into the payment's refunded total so the
        // unmodified `validate_refund` guard sees the true remaining balance.
        // `validate_refund` still owns all of the rules (refundable status,
        // positive amount, not exceeding remaining), resolving `None` to a full
        // remaining refund.
        payment.amount_refunded += in_flight;
        let refund_amount = payment.validate_refund(input.amount)?;

        sqlx::query(
            "INSERT INTO refunds (id, refund_number, payment_id, status, amount, currency, reason, external_id, idempotency_key, notes, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)"
        )
        .bind(id)
        .bind(&refund_number)
        .bind(raw_payment_id)
        .bind(RefundStatus::Pending.to_string())
        .bind(refund_amount)
        .bind(payment.currency)
        .bind(&input.reason)
        .bind(&input.external_id)
        .bind(&input.idempotency_key)
        .bind(&input.notes)
        .bind(now)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let outbox_event = KernelOutboxEvent::domain(
            "payments.refund_created.v1",
            "refund",
            id.to_string(),
            serde_json::json!({
                "refund_id": id.to_string(),
                "refund_number": refund_number,
                "payment_id": raw_payment_id.to_string(),
                "amount": refund_amount.to_string(),
                "currency": payment.currency.as_str(),
                "status": RefundStatus::Pending.to_string(),
            }),
            input.idempotency_key.clone(),
        );
        append_kernel_event_tx(tx.as_mut(), &outbox_event).await?;

        tx.commit().await.map_err(map_db_error)?;

        self.get_refund_async(id).await?.ok_or(CommerceError::NotFound)
    }

    /// Get refund by ID (async)
    pub async fn get_refund_async(&self, id: Uuid) -> Result<Option<Refund>> {
        let row = sqlx::query_as::<_, RefundRow>(
            "SELECT id, refund_number, payment_id, status, amount, currency, reason, external_id, idempotency_key,
             failure_reason, notes, refunded_at, created_at, updated_at
             FROM refunds WHERE id = $1"
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_refund).transpose()
    }

    async fn get_refund_by_idempotency_key_async(&self, key: &str) -> Result<Option<Refund>> {
        let row = sqlx::query_as::<_, RefundRow>(
            "SELECT id, refund_number, payment_id, status, amount, currency, reason, external_id, idempotency_key,
             failure_reason, notes, refunded_at, created_at, updated_at
             FROM refunds WHERE idempotency_key = $1"
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_refund).transpose()
    }

    /// Get refunds for payment (async)
    pub async fn get_refunds_async(&self, payment_id: Uuid) -> Result<Vec<Refund>> {
        let rows = sqlx::query_as::<_, RefundRow>(
            "SELECT id, refund_number, payment_id, status, amount, currency, reason, external_id, idempotency_key,
             failure_reason, notes, refunded_at, created_at, updated_at
             FROM refunds WHERE payment_id = $1 ORDER BY created_at DESC"
        )
        .bind(payment_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        let mut refunds = Vec::with_capacity(rows.len());
        for row in rows {
            refunds.push(Self::row_to_refund(row)?);
        }
        Ok(refunds)
    }

    /// Complete refund (async)
    ///
    /// Marks the refund as completed and advances the parent payment's
    /// `amount_refunded` / status in a single transaction. Both writes must
    /// succeed or fail together: a partial failure would otherwise leave the
    /// refund flagged complete while the payment balance lagged behind (or vice
    /// versa). Both backends recheck captured capacity using the same exact
    /// Rust decimal rule under the payment lock before recording settlement.
    pub async fn complete_refund_async(&self, id: Uuid) -> Result<Refund> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let (refund, previous) = complete_refund_pg(&mut tx, id, Utc::now()).await?;
        if let Some(previous_status) = previous {
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "payments.refund_completed.v1",
                    aggregate_type: "refund",
                    aggregate_id: &id.to_string(),
                    payload: serde_json::json!({
                        "refund_id": id, "payment_id": refund.payment_id,
                        "amount": refund.amount.to_string(), "currency": refund.currency,
                        "previous_status": previous_status, "status": RefundStatus::Completed,
                    }),
                },
            )
            .await?;
        }
        tx.commit().await.map_err(map_db_error)?;
        Ok(refund)
    }

    /// Fail refund (async)
    pub async fn fail_refund_async(&self, id: Uuid, reason: &str) -> Result<Refund> {
        let now = Utc::now();

        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let refund =
            sqlx::query_as::<_, RefundRow>("SELECT * FROM refunds WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let refund = Self::row_to_refund(refund)?;
        if refund.status == RefundStatus::Failed {
            return Ok(refund);
        }
        if !matches!(refund.status, RefundStatus::Pending | RefundStatus::Processing) {
            return Err(CommerceError::ValidationError(format!(
                "Cannot fail a {} refund",
                refund.status
            )));
        }

        // Lock and update on the same transaction used for the required fact.
        let rows = sqlx::query(
            "UPDATE refunds SET status = $1, failure_reason = $2, updated_at = $3 \
             WHERE id = $4 AND status IN ('pending', 'processing')",
        )
        .bind(RefundStatus::Failed.to_string())
        .bind(reason)
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        if rows != 1 {
            return Err(CommerceError::DatabaseError(
                "refund failure did not persist its status transition".into(),
            ));
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "payments.refund_failed.v1",
                aggregate_type: "refund",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "refund_id": id, "payment_id": refund.payment_id,
                    "amount": refund.amount.to_string(), "currency": refund.currency,
                    "previous_status": refund.status, "status": RefundStatus::Failed,
                }),
            },
        )
        .await?;
        let row = sqlx::query_as::<_, RefundRow>("SELECT * FROM refunds WHERE id = $1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let refund = Self::row_to_refund(row)?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(refund)
    }

    /// Create payment method (async)
    pub async fn create_payment_method_async(
        &self,
        input: CreatePaymentMethod,
    ) -> Result<PaymentMethod> {
        let id = Uuid::new_v4();
        let now = Utc::now();

        // Clearing the old default and inserting the new one share ONE
        // transaction (as they already do in SQLite): a failure between the two
        // statements would otherwise leave the customer with no default payment
        // method at all.
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        // If setting as default, clear existing default
        if input.is_default.unwrap_or(false) {
            sqlx::query("UPDATE payment_methods SET is_default = false WHERE customer_id = $1")
                .bind(input.customer_id.into_uuid())
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        }

        let inserted = sqlx::query(
            "INSERT INTO payment_methods (id, customer_id, method_type, is_default, card_brand,
             card_last4, card_exp_month, card_exp_year, cardholder_name, bank_name, account_last4,
             external_id, billing_address, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
        )
        .bind(id)
        .bind(input.customer_id.into_uuid())
        .bind(input.method_type.to_string())
        .bind(input.is_default.unwrap_or(false))
        .bind(input.card_brand.map(|b| b.to_string()))
        .bind(&input.card_last4)
        .bind(input.card_exp_month)
        .bind(input.card_exp_year)
        .bind(&input.cardholder_name)
        .bind(&input.bank_name)
        .bind(&input.account_last4)
        .bind(&input.external_id)
        .bind(&input.billing_address)
        .bind(now)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if inserted != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "payment method {id} insert affected {inserted} rows, expected 1"
            )));
        }
        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
            RecordedFact {
                event_type: "payment_method.created",
                aggregate_type: "payment_method",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "payment_method_id": id_str,
                    "customer_id": input.customer_id.to_string(),
                    "method_type": input.method_type.to_string(),
                    "is_default": input.is_default.unwrap_or(false),
                }),
            },
        )
        .await?;

        tx.commit().await.map_err(map_db_error)?;

        let row = sqlx::query_as::<_, PaymentMethodRow>(
            "SELECT id, customer_id, method_type, is_default, card_brand, card_last4, card_exp_month,
             card_exp_year, cardholder_name, bank_name, account_last4, external_id, billing_address,
             created_at, updated_at FROM payment_methods WHERE id = $1"
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        Self::row_to_payment_method(row)
    }

    /// Get payment methods for customer (async)
    pub async fn get_payment_methods_async(&self, customer_id: Uuid) -> Result<Vec<PaymentMethod>> {
        let rows = sqlx::query_as::<_, PaymentMethodRow>(
            "SELECT id, customer_id, method_type, is_default, card_brand, card_last4, card_exp_month,
             card_exp_year, cardholder_name, bank_name, account_last4, external_id, billing_address,
             created_at, updated_at FROM payment_methods WHERE customer_id = $1
             ORDER BY is_default DESC, created_at DESC"
        )
        .bind(customer_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        let mut methods = Vec::with_capacity(rows.len());
        for row in rows {
            methods.push(Self::row_to_payment_method(row)?);
        }
        Ok(methods)
    }

    /// Delete payment method (async)
    pub async fn delete_payment_method_async(&self, id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let customer_id: Option<Uuid> =
            sqlx::query_scalar("SELECT customer_id FROM payment_methods WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        let Some(customer_id) = customer_id else {
            return Ok(());
        };
        let deleted = sqlx::query("DELETE FROM payment_methods WHERE id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
        if deleted != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "payment method {id} delete affected {deleted} rows, expected 1"
            )));
        }
        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
            RecordedFact {
                event_type: "payment_method.deleted",
                aggregate_type: "payment_method",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "payment_method_id": id_str,
                    "customer_id": customer_id.to_string(),
                }),
            },
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;

        Ok(())
    }

    /// Set default payment method (async)
    pub async fn set_default_payment_method_async(
        &self,
        customer_id: Uuid,
        method_id: Uuid,
    ) -> Result<()> {
        // Both statements share ONE transaction (as they already do in SQLite):
        // a failure between them would leave the customer with no default.
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM payment_methods WHERE id = $1 AND customer_id = $2)",
        )
        .bind(method_id)
        .bind(customer_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        sqlx::query("UPDATE payment_methods SET is_default = false WHERE customer_id = $1")
            .bind(customer_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        let updated = sqlx::query(
            "UPDATE payment_methods SET is_default = true WHERE id = $1 AND customer_id = $2",
        )
        .bind(method_id)
        .bind(customer_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if exists && updated != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "payment method {method_id} default update affected {updated} rows, expected 1"
            )));
        }
        if updated == 1 {
            let method_id_str = method_id.to_string();
            record_outbox_fact(
                tx.as_mut(),
                RecordedFact {
                    event_type: "payment_method.default_changed",
                    aggregate_type: "payment_method",
                    aggregate_id: &method_id_str,
                    payload: serde_json::json!({
                        "payment_method_id": method_id_str,
                        "customer_id": customer_id.to_string(),
                    }),
                },
            )
            .await?;
        }

        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    /// Count payments (async)
    pub async fn count_async(&self, filter: PaymentFilter) -> Result<u64> {
        let mut query =
            sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT COUNT(*) FROM payments WHERE 1=1");
        push_payment_filters(&mut query, &filter);
        let (count,): (i64,) =
            query.build_query_as().fetch_one(&self.pool).await.map_err(map_db_error)?;
        Ok(count as u64)
    }

    /// Delete payment (async) - hard delete
    pub async fn delete_async(&self, id: Uuid) -> Result<()> {
        // Both deletes share ONE transaction (as they already do in
        // `delete_batch_atomic_async` and in SQLite): a failure between them
        // would orphan the refund rows from their payment.
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let existing: Option<(Option<Uuid>, String, Decimal, String)> = sqlx::query_as(
            "SELECT order_id, status, amount, currency FROM payments WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let Some((order_id, previous_status, amount, currency)) = existing else {
            return Err(CommerceError::NotFound);
        };

        // Delete associated refunds first
        sqlx::query("DELETE FROM refunds WHERE payment_id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        let deleted = sqlx::query("DELETE FROM payments WHERE id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
        if deleted != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "payment {id} delete affected {deleted} rows, expected 1"
            )));
        }
        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
            RecordedFact {
                event_type: "payment.deleted",
                aggregate_type: "payment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "payment_id": id_str,
                    "order_id": order_id.map(|oid| oid.to_string()),
                    "previous_status": previous_status,
                    "amount": amount.to_string(),
                    "currency": currency,
                }),
            },
        )
        .await?;

        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    // =========================================================================
    // Batch Operations (async)
    // =========================================================================

    /// Create multiple payments - partial success allowed (async)
    pub async fn create_batch_async(
        &self,
        inputs: Vec<CreatePayment>,
    ) -> Result<BatchResult<Payment>> {
        validate_batch_size(&inputs)?;

        let mut result = BatchResult::with_capacity(inputs.len());

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_async(input).await {
                Ok(payment) => result.record_success(payment),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    /// Create multiple payments - atomic (all-or-nothing) (async)
    pub async fn create_batch_atomic_async(
        &self,
        inputs: Vec<CreatePayment>,
    ) -> Result<Vec<Payment>> {
        validate_batch_size(&inputs)?;

        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let mut payments = Vec::with_capacity(inputs.len());

        for input in inputs {
            input.validate()?;
            let id = Uuid::new_v4();
            let now = Utc::now();
            let payment_number = generate_payment_number();
            let currency = resolve_currency_with_executor(input.currency, tx.as_mut()).await?;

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

            sqlx::query(
            "INSERT INTO payments (id, payment_number, order_id, invoice_id, customer_id, status,
                 payment_method, amount, currency, amount_refunded, external_id, idempotency_key, processor,
                 card_brand, card_last4, card_exp_month, card_exp_year, billing_email, billing_name,
                 billing_address, description, metadata, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24)"
            )
            .bind(id)
            .bind(&payment_number)
            .bind(input.order_id.map(|oid| oid.into_uuid()))
            .bind(input.invoice_id)
            .bind(input.customer_id.map(|cid| cid.into_uuid()))
            .bind(PaymentTransactionStatus::Pending.to_string())
            .bind(input.payment_method.to_string())
            .bind(input.amount)
            .bind(currency)
            .bind(Decimal::ZERO)
            .bind(&input.external_id)
            .bind(&input.idempotency_key)
            .bind(&input.processor)
            .bind(input.card_brand.map(|b| b.to_string()))
            .bind(&input.card_last4)
            .bind(input.card_exp_month)
            .bind(input.card_exp_year)
            .bind(&input.billing_email)
            .bind(&input.billing_name)
            .bind(&input.billing_address)
            .bind(&input.description)
            .bind(&input.metadata)
            .bind(now)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let outbox_event = KernelOutboxEvent::domain(
                "payments.created.v1",
                "payment",
                id.to_string(),
                serde_json::json!({
                    "payment_id": id.to_string(),
                    "payment_number": payment_number,
                    "order_id": input.order_id.map(|value| value.to_string()),
                    "amount": input.amount.to_string(),
                    "currency": currency.as_str(),
                    "status": PaymentTransactionStatus::Pending.to_string(),
                }),
                input.idempotency_key.clone(),
            );
            append_kernel_event_tx(tx.as_mut(), &outbox_event).await?;
            if let Some(order_id) = input.order_id {
                sync_order_payment_status_pg(tx.as_mut(), order_id.into_uuid(), now).await?;
            }

            payments.push(Payment {
                id: PaymentId::from(id),
                payment_number,
                order_id: input.order_id,
                invoice_id: input.invoice_id,
                customer_id: input.customer_id,
                status: PaymentTransactionStatus::Pending,
                payment_method: input.payment_method,
                amount: input.amount,
                amount_captured: Decimal::ZERO,
                currency,
                amount_refunded: Decimal::ZERO,
                external_id: input.external_id,
                idempotency_key: input.idempotency_key,
                processor: input.processor,
                card_brand: input.card_brand,
                card_last4: input.card_last4,
                card_exp_month: input.card_exp_month,
                card_exp_year: input.card_exp_year,
                blockchain_network: None,
                stablecoin_type: None,
                from_wallet_address: None,
                to_wallet_address: None,
                tx_hash: None,
                block_number: None,
                confirmations: None,
                token_address: None,
                ves_intent_id: None,
                billing_email: input.billing_email,
                billing_name: input.billing_name,
                billing_address: input.billing_address,
                description: input.description,
                failure_reason: None,
                failure_code: None,
                metadata: input.metadata,
                paid_at: None,
                version: 1,
                created_at: now,
                updated_at: now,
            });
        }

        tx.commit().await.map_err(map_db_error)?;
        Ok(payments)
    }

    /// Update multiple payments - partial success allowed (async)
    pub async fn update_batch_async(
        &self,
        updates: Vec<(PaymentId, UpdatePayment)>,
    ) -> Result<BatchResult<Payment>> {
        validate_batch_size(&updates)?;

        let mut result = BatchResult::with_capacity(updates.len());

        for (index, (id, input)) in updates.into_iter().enumerate() {
            let raw_id = id.into_uuid();
            match self.update_async(raw_id, input).await {
                Ok(payment) => result.record_success(payment),
                Err(e) => result.record_failure(index, Some(raw_id.to_string()), &e),
            }
        }

        Ok(result)
    }

    /// Update multiple payments - atomic (all-or-nothing) (async)
    pub async fn update_batch_atomic_async(
        &self,
        updates: Vec<(PaymentId, UpdatePayment)>,
    ) -> Result<Vec<Payment>> {
        validate_batch_size(&updates)?;

        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let mut payments = Vec::with_capacity(updates.len());

        for (id, input) in updates {
            let raw_id = id.into_uuid();
            let payment = sqlx::query_as::<_, PaymentRow>(
                "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
                 amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
                 card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
                 description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
                 FROM payments WHERE id = $1 FOR UPDATE"
            )
            .bind(raw_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .map(Self::row_to_payment)
            .transpose()?
            .ok_or(CommerceError::NotFound)?;

            let now = Utc::now();

            // Same state-machine guard as the single-row `update_async`, inside
            // the batch's own transaction: one illegal status write aborts the
            // whole atomic batch rather than silently landing.
            let current = payment.status;
            let target = input.status.unwrap_or(current);
            if !payment_transition_allowed(current, target) {
                return Err(transition_conflict(current, target));
            }
            ensure_not_refund_by_status_flip(current, target)?;
            // Same order guards as the single-row `update_async` when the
            // write re-acquires a slice of the order total.
            if !is_capturing(current)
                && is_capturing(target)
                && let Some(order_id) = payment.order_id
            {
                check_order_capture_capacity_pg(
                    tx.as_mut(),
                    order_id.into_uuid(),
                    Some(raw_id),
                    payment.amount,
                    payment.currency,
                )
                .await?;
            }
            let chargeback = current.is_lost_chargeback(target).then(|| payment.clone());
            let captured_after = if target == PaymentTransactionStatus::Completed
                && payment.amount_captured.is_zero()
            {
                payment.amount
            } else {
                payment.amount_captured
            };
            let paid_at_after = if target == PaymentTransactionStatus::Completed {
                Some(payment.paid_at.unwrap_or(now))
            } else {
                payment.paid_at
            };
            let rows = sqlx::query(
                "UPDATE payments SET status = $1, amount_captured = $2, paid_at = $3, external_id = $4, failure_reason = $5,
                 failure_code = $6, metadata = $7, updated_at = $8
                 WHERE id = $9 AND status = ANY($10)",
            )
            .bind(target.to_string())
            .bind(captured_after)
            .bind(paid_at_after)
            .bind(input.external_id.or(payment.external_id))
            .bind(input.failure_reason.or(payment.failure_reason))
            .bind(input.failure_code.or(payment.failure_code))
            .bind(input.metadata.or(payment.metadata))
            .bind(now)
            .bind(raw_id)
            .bind(statuses_allowing_transition_to(target))
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
            if rows == 0 {
                return Err(transition_conflict(current, target));
            }
            if target == PaymentTransactionStatus::Cancelled {
                let gl = super::general_ledger::PgGeneralLedgerRepository::new(self.pool.clone());
                super::ledger_reversal::reverse_source(
                    &mut tx,
                    &gl,
                    "payment",
                    raw_id,
                    now.date_naive(),
                )
                .await?;
            }
            if target == PaymentTransactionStatus::Completed {
                super::ledger_payment::payment(&mut tx, id.into()).await?;
            }
            if let Some(disputed) = &chargeback {
                record_lost_chargeback_pg(&mut tx, disputed, now).await?;
            }
            if current != target
                && let Some(order_id) = payment.order_id
            {
                sync_order_payment_status_pg(tx.as_mut(), order_id.into_uuid(), now).await?;
            }

            // Fetch the updated payment
            let updated_row = sqlx::query_as::<_, PaymentRow>(
                "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
                 amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
                 card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
                 description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
                 FROM payments WHERE id = $1"
            )
            .bind(raw_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let updated = Self::row_to_payment(updated_row)?;
            let id_str = raw_id.to_string();
            record_outbox_fact(
                tx.as_mut(),
                RecordedFact {
                    event_type: "payment.updated",
                    aggregate_type: "payment",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "payment_id": id_str,
                        "order_id": payment.order_id.map(|oid| oid.to_string()),
                        "previous_status": current.to_string(),
                        "status": target.to_string(),
                        "amount": payment.amount.to_string(),
                        "currency": payment.currency.as_str(),
                    }),
                },
            )
            .await?;

            payments.push(updated);
        }

        tx.commit().await.map_err(map_db_error)?;
        Ok(payments)
    }

    /// Delete multiple payments - partial success allowed (async)
    pub async fn delete_batch_async(&self, ids: Vec<PaymentId>) -> Result<BatchResult<Uuid>> {
        validate_batch_size(&ids)?;

        let mut result = BatchResult::with_capacity(ids.len());

        for (index, id) in ids.into_iter().enumerate() {
            let raw_id = id.into_uuid();
            match self.delete_async(raw_id).await {
                Ok(()) => result.record_success(raw_id),
                Err(e) => result.record_failure(index, Some(raw_id.to_string()), &e),
            }
        }

        Ok(result)
    }

    /// Delete multiple payments - atomic (all-or-nothing) (async)
    pub async fn delete_batch_atomic_async(&self, ids: Vec<PaymentId>) -> Result<()> {
        validate_batch_size(&ids)?;

        if ids.is_empty() {
            return Ok(());
        }

        let raw_ids: Vec<Uuid> = ids.into_iter().map(|id| id.into_uuid()).collect();

        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        let existing_rows: Vec<(Uuid, Option<Uuid>, String, Decimal, String)> = sqlx::query_as(
            "SELECT id, order_id, status, amount, currency FROM payments
             WHERE id = ANY($1)
             ORDER BY id
             FOR UPDATE",
        )
        .bind(&raw_ids)
        .fetch_all(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        // Delete associated refunds first (foreign key constraint)
        sqlx::query("DELETE FROM refunds WHERE payment_id = ANY($1)")
            .bind(&raw_ids)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        // Delete payments
        let deleted = sqlx::query("DELETE FROM payments WHERE id = ANY($1)")
            .bind(&raw_ids)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
        if deleted != existing_rows.len() as u64 {
            return Err(CommerceError::DatabaseError(format!(
                "payment atomic batch delete affected {deleted} rows, expected {}",
                existing_rows.len()
            )));
        }

        for (id, order_id, previous_status, amount, currency) in existing_rows {
            let id_str = id.to_string();
            record_outbox_fact(
                tx.as_mut(),
                RecordedFact {
                    event_type: "payment.deleted",
                    aggregate_type: "payment",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "payment_id": id_str,
                        "order_id": order_id.map(|oid| oid.to_string()),
                        "previous_status": previous_status,
                        "amount": amount.to_string(),
                        "currency": currency,
                    }),
                },
            )
            .await?;
        }

        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    /// Get multiple payments by ID (async)
    pub async fn get_batch_async(&self, ids: Vec<PaymentId>) -> Result<Vec<Payment>> {
        validate_batch_size(&ids)?;

        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let raw_ids: Vec<Uuid> = ids.into_iter().map(|id| id.into_uuid()).collect();

        let rows = sqlx::query_as::<_, PaymentRow>(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
             amount, amount_captured, currency, amount_refunded, external_id, idempotency_key, processor, card_brand, card_last4,
             card_exp_month, card_exp_year, billing_email, billing_name, billing_address,
             description, failure_reason, failure_code, metadata, paid_at, version, created_at, updated_at
             FROM payments WHERE id = ANY($1)"
        )
        .bind(&raw_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        let mut payments = Vec::with_capacity(rows.len());
        for row in rows {
            payments.push(Self::row_to_payment(row)?);
        }
        Ok(payments)
    }
}

impl PaymentRepository for PgPaymentRepository {
    fn create(&self, input: CreatePayment) -> Result<Payment> {
        super::block_on(self.create_async(input))
    }

    fn get(&self, id: PaymentId) -> Result<Option<Payment>> {
        super::block_on(self.get_async(id.into_uuid()))
    }

    fn get_by_number(&self, payment_number: &str) -> Result<Option<Payment>> {
        super::block_on(self.get_by_number_async(payment_number))
    }

    fn get_by_external_id(&self, external_id: &str) -> Result<Option<Payment>> {
        super::block_on(self.get_by_external_id_async(external_id))
    }

    fn update(&self, id: PaymentId, input: UpdatePayment) -> Result<Payment> {
        super::block_on(self.update_async(id.into_uuid(), input))
    }

    fn list(&self, filter: PaymentFilter) -> Result<Vec<Payment>> {
        super::block_on(self.list_async(filter))
    }

    fn for_order(&self, order_id: OrderId) -> Result<Vec<Payment>> {
        super::block_on(self.for_order_async(order_id.into_uuid()))
    }

    fn for_invoice(&self, invoice_id: InvoiceId) -> Result<Vec<Payment>> {
        super::block_on(self.for_invoice_async(invoice_id.into_uuid()))
    }

    fn open_captures_for_order(&self, order_id: OrderId) -> Result<Vec<Payment>> {
        super::block_on(self.open_captures_for_order_async(order_id.into_uuid()))
    }

    fn mark_processing(&self, id: PaymentId) -> Result<Payment> {
        super::block_on(self.mark_processing_async(id.into_uuid()))
    }

    fn mark_completed(&self, id: PaymentId) -> Result<Payment> {
        super::block_on(self.mark_completed_async(id.into_uuid()))
    }

    fn capture(&self, id: PaymentId, amount: Option<Decimal>) -> Result<Payment> {
        super::block_on(self.capture_async(id.into_uuid(), amount))
    }

    fn mark_failed(&self, id: PaymentId, reason: &str, code: Option<&str>) -> Result<Payment> {
        super::block_on(self.mark_failed_async(id.into_uuid(), reason, code))
    }

    fn cancel(&self, id: PaymentId) -> Result<Payment> {
        super::block_on(self.cancel_async(id.into_uuid()))
    }

    fn create_refund(&self, input: CreateRefund) -> Result<Refund> {
        super::block_on(self.create_refund_async(input))
    }

    fn get_refund(&self, id: Uuid) -> Result<Option<Refund>> {
        super::block_on(self.get_refund_async(id))
    }

    fn get_refunds(&self, payment_id: PaymentId) -> Result<Vec<Refund>> {
        super::block_on(self.get_refunds_async(payment_id.into_uuid()))
    }

    fn complete_refund(&self, id: Uuid) -> Result<Refund> {
        super::block_on(self.complete_refund_async(id))
    }

    fn fail_refund(&self, id: Uuid, reason: &str) -> Result<Refund> {
        super::block_on(self.fail_refund_async(id, reason))
    }

    fn create_payment_method(&self, input: CreatePaymentMethod) -> Result<PaymentMethod> {
        super::block_on(self.create_payment_method_async(input))
    }

    fn get_payment_methods(&self, customer_id: CustomerId) -> Result<Vec<PaymentMethod>> {
        super::block_on(self.get_payment_methods_async(customer_id.into_uuid()))
    }

    fn delete_payment_method(&self, id: Uuid) -> Result<()> {
        super::block_on(self.delete_payment_method_async(id))
    }

    fn set_default_payment_method(&self, customer_id: CustomerId, method_id: Uuid) -> Result<()> {
        super::block_on(self.set_default_payment_method_async(customer_id.into_uuid(), method_id))
    }

    fn count(&self, filter: PaymentFilter) -> Result<u64> {
        super::block_on(self.count_async(filter))
    }

    // =========================================================================
    // Batch Operations
    // =========================================================================

    fn create_batch(&self, inputs: Vec<CreatePayment>) -> Result<BatchResult<Payment>> {
        super::block_on(self.create_batch_async(inputs))
    }

    fn create_batch_atomic(&self, inputs: Vec<CreatePayment>) -> Result<Vec<Payment>> {
        super::block_on(self.create_batch_atomic_async(inputs))
    }

    fn update_batch(
        &self,
        updates: Vec<(PaymentId, UpdatePayment)>,
    ) -> Result<BatchResult<Payment>> {
        super::block_on(self.update_batch_async(updates))
    }

    fn update_batch_atomic(
        &self,
        updates: Vec<(PaymentId, UpdatePayment)>,
    ) -> Result<Vec<Payment>> {
        super::block_on(self.update_batch_atomic_async(updates))
    }

    fn delete_batch(&self, ids: Vec<PaymentId>) -> Result<BatchResult<Uuid>> {
        super::block_on(self.delete_batch_async(ids))
    }

    fn delete_batch_atomic(&self, ids: Vec<PaymentId>) -> Result<()> {
        super::block_on(self.delete_batch_atomic_async(ids))
    }

    fn get_batch(&self, ids: Vec<PaymentId>) -> Result<Vec<Payment>> {
        super::block_on(self.get_batch_async(ids))
    }
}
