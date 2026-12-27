//! SQLite implementation of payment repository

use super::kernel_outbox::{append_kernel_event_tx, record_outbox_fact};
use super::{
    build_in_clause, map_db_error, params_refs, parse_datetime_opt_row, parse_datetime_row,
    parse_decimal_row, parse_enum_row, parse_uuid_opt_row, parse_uuid_row, resolve_currency_in_tx,
    resolve_currency_with_conn, uuid_params, with_immediate_transaction,
};
use crate::KernelOutboxEvent;
use crate::kernel_outbox::RecordedFact;
use crate::rules::payments::{
    ensure_not_refund_by_status_flip, payment_transition_allowed, transition_conflict,
};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{OptionalExtension, Row, params};
use stateset_core::{
    BatchResult, CommerceError, CreatePayment, CreatePaymentMethod, CreateRefund, CurrencyCode,
    CustomerId, InvoiceId, OrderId, OrderPaymentLedger, OrderStatus, Payment, PaymentFilter,
    PaymentId, PaymentMethod, PaymentRepository, PaymentStatus, PaymentTransactionStatus, Refund,
    RefundStatus, Result, UpdatePayment, Validate, generate_payment_number, generate_refund_number,
    validate_batch_size,
};
use uuid::Uuid;

/// Payment statuses that hold (or are about to hold) a slice of the order's
/// total: in-flight captures count as well as completed ones so two concurrent
/// captures cannot each pass the check against the same stale balance.
///
/// `Disputed` is included: a chargeback under dispute is contested money, not a
/// settled loss — the capture is still on the books (and the dispute may
/// resolve back to `Completed`), so it must keep consuming its slice of the
/// order total. Mirrored exactly in the Postgres backend.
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

/// SQL `IN (...)` body listing [`CAPTURING_STATUSES`].
fn capturing_statuses() -> String {
    CAPTURING_STATUSES.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(", ")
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

/// SQL fragment listing every status a payment may currently be in for a write
/// that sets its status to `target`, for a `status IN (...)` predicate. Keeping
/// the check inside the UPDATE means a concurrent writer cannot slip between the
/// check and the write.
fn statuses_allowing_transition_to(target: PaymentTransactionStatus) -> String {
    ALL_PAYMENT_STATUSES
        .iter()
        .filter(|from| payment_transition_allowed(**from, target))
        .map(|status| format!("'{status}'"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Wrap a domain error for propagation out of a `rusqlite` transaction closure;
/// `map_db_error` unwraps it back to its original variant.
fn domain_err(error: CommerceError) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}

/// Order-side guards for a capture against `order_id`, all evaluated on ONE
/// read of the order row inside the caller's IMMEDIATE transaction (so
/// concurrent captures serialize on the write lock):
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
/// A payment whose `order_id` does not resolve to an order (standalone /
/// external reference) has nothing to cap against and passes.
///
/// `amount` / `total_amount` are TEXT money columns, so the sum is done in
/// `Decimal` in Rust rather than in SQL. Mirrored exactly in the Postgres
/// backend.
pub(crate) fn check_order_capture_capacity_tx(
    tx: &rusqlite::Transaction<'_>,
    order_id: &str,
    exclude_payment_id: Option<&str>,
    amount: rust_decimal::Decimal,
    payment_currency: CurrencyCode,
) -> std::result::Result<(), rusqlite::Error> {
    let (total, order_status, order_currency) = match tx.query_row(
        "SELECT total_amount, status, currency FROM orders WHERE id = ?",
        [order_id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)),
    ) {
        Ok((total, status, currency)) => (
            parse_decimal_row(&total, "order", "total_amount")?,
            parse_enum_row::<OrderStatus>(&status, "order", "status")?,
            parse_enum_row::<CurrencyCode>(&currency, "order", "currency")?,
        ),
        Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(()),
        Err(e) => return Err(e),
    };

    if matches!(order_status, OrderStatus::Cancelled | OrderStatus::Refunded) {
        return Err(domain_err(CommerceError::ValidationError(format!(
            "Order {order_id} is {order_status}; a payment cannot be captured against it"
        ))));
    }
    if payment_currency != order_currency {
        return Err(domain_err(CommerceError::ValidationError(format!(
            "Payment currency {payment_currency} does not match order {order_id} currency {order_currency}"
        ))));
    }

    let sql = format!(
        "SELECT id, status, amount, COALESCE(amount_captured, '0') FROM payments WHERE order_id = ? AND status IN ({})",
        capturing_statuses()
    );
    let mut stmt = tx.prepare(&sql)?;
    let rows = stmt.query_map([order_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
        ))
    })?;
    let mut captured = rust_decimal::Decimal::ZERO;
    for row in rows {
        let (id, raw_status, raw_amount, raw_captured) = row?;
        if exclude_payment_id == Some(id.as_str()) {
            continue;
        }
        let status: PaymentTransactionStatus = parse_enum_row(&raw_status, "payment", "status")?;
        let auth_amount = parse_decimal_row(&raw_amount, "payment", "amount")?;
        let cap_amount = parse_decimal_row(&raw_captured, "payment", "amount_captured")?;
        let effective = if matches!(
            status,
            PaymentTransactionStatus::Completed
                | PaymentTransactionStatus::PartiallyRefunded
                | PaymentTransactionStatus::Refunded
                | PaymentTransactionStatus::Disputed
        ) && cap_amount > rust_decimal::Decimal::ZERO
        {
            cap_amount
        } else {
            auth_amount
        };
        captured += effective;
    }

    if captured + amount > total {
        return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
            CommerceError::CaptureExceedsOrderTotal {
                order_id: parse_uuid_row(order_id, "order", "id")?,
                order_total: total.to_string(),
                already_captured: captured.to_string(),
                requested: amount.to_string(),
            },
        )));
    }
    Ok(())
}

/// Payments for `order_id` still holding captured money: every payment in a
/// capturing status whose `amount` exceeds its `amount_refunded`. Runs on the
/// caller's connection/transaction so the orders module can consult it inside
/// its own cancel transaction. TEXT money columns are compared in `Decimal`.
pub(crate) fn open_captures_for_order_conn(
    conn: &rusqlite::Connection,
    order_id: &str,
) -> std::result::Result<Vec<Payment>, rusqlite::Error> {
    let sql = format!(
        "SELECT * FROM payments WHERE order_id = ? AND status IN ({}) ORDER BY created_at",
        capturing_statuses()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([order_id], SqlitePaymentRepository::row_to_payment)?;
    let mut open = Vec::new();
    for row in rows {
        let payment = row?;
        let effective = if matches!(
            payment.status,
            PaymentTransactionStatus::Completed
                | PaymentTransactionStatus::PartiallyRefunded
                | PaymentTransactionStatus::Refunded
                | PaymentTransactionStatus::Disputed
        ) {
            payment.captured_amount()
        } else {
            payment.amount
        };
        if effective > payment.amount_refunded {
            open.push(payment);
        }
    }
    Ok(open)
}

/// Money still refundable on `payment`, on the caller's transaction: the
/// payment's remaining balance minus every in-flight (`pending`/`processing`)
/// refund, exactly as `create_refund` reserves it. Zero when the payment is
/// not in a refundable status.
pub(crate) fn refundable_remaining_in_tx(
    tx: &rusqlite::Transaction<'_>,
    payment: &Payment,
) -> rusqlite::Result<rust_decimal::Decimal> {
    if !payment.status.is_refundable() {
        return Ok(rust_decimal::Decimal::ZERO);
    }
    let mut in_flight = rust_decimal::Decimal::ZERO;
    let mut stmt = tx.prepare(
        "SELECT amount FROM refunds WHERE payment_id = ? AND status IN ('pending', 'processing')",
    )?;
    let rows = stmt.query_map([payment.id.to_string()], |row| {
        let amount: String = row.get(0)?;
        parse_decimal_row(&amount, "refund", "amount")
    })?;
    for row in rows {
        in_flight += row?;
    }
    Ok((payment.refundable_remaining() - in_flight).max(rust_decimal::Decimal::ZERO))
}

/// Create a `pending` refund of `amount` against `payment` on the caller's
/// transaction, returning the refund id. The in-transaction twin of
/// [`PaymentRepository::create_refund`] for callers (the returns module) that
/// must settle a refund in the SAME commit as their own state change. Applies
/// the same rules: refundable status, positive amount, and `amount` within the
/// remaining balance net of in-flight refunds. `idempotency_key` is honoured
/// inside the transaction: an existing refund is returned only when its
/// immutable request fields match.
pub(crate) fn create_refund_in_tx(
    tx: &rusqlite::Transaction<'_>,
    payment: &Payment,
    amount: rust_decimal::Decimal,
    reason: Option<&str>,
    idempotency_key: Option<&str>,
    notes: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
) -> rusqlite::Result<Uuid> {
    if let Some(key) = idempotency_key {
        let existing: Option<Refund> = tx
            .query_row(
                "SELECT * FROM refunds WHERE idempotency_key = ?",
                [key],
                SqlitePaymentRepository::row_to_refund,
            )
            .optional()?;
        if let Some(existing) = existing {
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
            )
            .map_err(domain_err)?;
            return Ok(existing.id);
        }
    }
    let smuggle = |e: CommerceError| rusqlite::Error::ToSqlConversionFailure(Box::new(e));
    let mut reserved = payment.clone();
    reserved.amount_refunded +=
        payment.refundable_remaining() - refundable_remaining_in_tx(tx, payment)?;
    let refund_amount = reserved.validate_refund(Some(amount)).map_err(smuggle)?;

    let id = Uuid::new_v4();
    let refund_number = generate_refund_number();
    tx.execute(
        "INSERT INTO refunds (id, refund_number, payment_id, status, amount, currency, reason, external_id, idempotency_key, notes, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, NULL, ?, ?, ?, ?)",
        params![
            id.to_string(),
            refund_number,
            payment.id.to_string(),
            RefundStatus::Pending.to_string(),
            refund_amount.to_string(),
            payment.currency,
            reason,
            idempotency_key,
            notes,
            now.to_rfc3339(),
            now.to_rfc3339(),
        ],
    )?;
    append_kernel_event_tx(
        tx,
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
    )?;
    Ok(id)
}

/// Record a lost chargeback on `payment` (currently `Disputed`, being moved to
/// `Refunded` by the caller's status write) inside the caller's transaction.
///
/// The card network has already reversed the charge, so the payment's whole
/// remaining balance (`amount - amount_refunded`) has left the merchant. It is
/// recorded where every other money-out is: a `completed` refund-ledger row
/// for that balance, stamped `reason =`
/// [`stateset_core::LOST_CHARGEBACK_REFUND_REASON`] so it is distinguishable
/// from a refund the merchant issued, and `amount_refunded = amount`. That
/// keeps `amount_refunded == Σ completed refunds`, makes the payment
/// unrefundable (nothing remains to refund), frees the order for cancel/delete
/// guards, and lets the caller's `sync_order_payment_status_tx` re-derive the
/// order from the ledger (full order lost -> `refunded`, part ->
/// `partially_refunded`). Emits `payments.chargeback_lost.v1`. Returns the
/// ledger row's id. Mirrored exactly in the Postgres backend.
pub(crate) fn record_lost_chargeback_tx(
    tx: &rusqlite::Transaction<'_>,
    payment: &Payment,
    now: chrono::DateTime<chrono::Utc>,
) -> rusqlite::Result<Uuid> {
    super::ar_settlement::require_unallocated(
        tx,
        payment.id.into_uuid(),
        rust_decimal::Decimal::ZERO,
    )?;
    let captured = payment.captured_amount();
    let reversed = (captured - payment.amount_refunded).max(rust_decimal::Decimal::ZERO);
    let id = Uuid::new_v4();
    let refund_number = generate_refund_number();
    tx.execute(
        "INSERT INTO refunds (id, refund_number, payment_id, status, amount, currency, reason,
                              external_id, idempotency_key, notes, refunded_at, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, NULL, NULL, ?, ?, ?, ?)",
        params![
            id.to_string(),
            refund_number,
            payment.id.to_string(),
            RefundStatus::Completed.to_string(),
            reversed.to_string(),
            payment.currency,
            stateset_core::LOST_CHARGEBACK_REFUND_REASON,
            "chargeback lost: the card network reversed the charge",
            now.to_rfc3339(),
            now.to_rfc3339(),
            now.to_rfc3339(),
        ],
    )?;
    let rows = tx.execute(
        "UPDATE payments SET amount_refunded = ?, updated_at = ? WHERE id = ? AND status = ?",
        params![
            captured.to_string(),
            now.to_rfc3339(),
            payment.id.to_string(),
            PaymentTransactionStatus::Refunded.to_string(),
        ],
    )?;
    if rows == 0 {
        return Err(domain_err(transition_conflict(
            PaymentTransactionStatus::Disputed,
            PaymentTransactionStatus::Refunded,
        )));
    }
    append_kernel_event_tx(
        tx,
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
    )?;
    super::ledger_payment::refund(tx, id)?;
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
/// ids voided. Runs on the caller's transaction so a forced order cancel
/// (`UpdateOrder::void_payments`) voids the holds in the same commit as the
/// status change. Settled payments (`completed`/`partially_refunded`/
/// `disputed`) are NOT touched: captured money leaves through a refund, never
/// through a status flip (see `payment_transition_allowed`).
pub(crate) fn void_in_flight_payments_for_order_conn(
    tx: &rusqlite::Transaction<'_>,
    order_id: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> std::result::Result<Vec<Uuid>, rusqlite::Error> {
    let in_flight =
        IN_FLIGHT_STATUSES.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(", ");
    let rows_to_void: Vec<(String, String)> = tx
        .prepare(&format!(
            "SELECT id, status FROM payments WHERE order_id = ? AND status IN ({in_flight}) ORDER BY created_at"
        ))?
        .query_map([order_id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut voided = Vec::with_capacity(rows_to_void.len());
    for (id, previous_status) in rows_to_void {
        let rows = tx.execute(
            &format!(
                "UPDATE payments SET status = ?, updated_at = ? WHERE id = ? AND status IN ({in_flight})"
            ),
            params![PaymentTransactionStatus::Cancelled.to_string(), now.to_rfc3339(), &id],
        )?;
        if rows != 1 {
            return Err(domain_err(CommerceError::DatabaseError(format!(
                "payment {id} void affected {rows} rows, expected 1"
            ))));
        }
        record_outbox_fact(
            tx,
            RecordedFact {
                event_type: "payment.voided",
                aggregate_type: "payment",
                aggregate_id: &id,
                payload: serde_json::json!({
                    "payment_id": id,
                    "order_id": order_id,
                    "previous_status": previous_status,
                    "status": PaymentTransactionStatus::Cancelled.to_string(),
                }),
            },
        )?;
        voided.push(parse_uuid_row(&id, "payment", "id")?);
    }
    Ok(voided)
}

/// Whether any payment row references `order_id`, on the caller's connection.
/// The orders module consults it inside its delete transaction: an order with
/// payment history is a financial record and must not be erased.
pub(crate) fn order_has_payments_conn(
    conn: &rusqlite::Connection,
    order_id: &str,
) -> std::result::Result<bool, rusqlite::Error> {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM payments WHERE order_id = ?)", [order_id], |row| {
        row.get::<_, bool>(0)
    })
}

/// The order's payment ledger (every payment row against `order_id`), summed
/// in exact `Decimal` — `amount`/`amount_refunded` are TEXT money columns, so
/// nothing is added in SQL.
pub(crate) fn order_payment_ledger_conn(
    conn: &rusqlite::Connection,
    order_id: &str,
) -> rusqlite::Result<OrderPaymentLedger> {
    let mut stmt = conn.prepare(
        "SELECT status, amount, COALESCE(amount_captured, '0'), amount_refunded FROM payments WHERE order_id = ?",
    )?;
    let rows = stmt.query_map([order_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
        ))
    })?;
    let mut ledger = OrderPaymentLedger::default();
    for row in rows {
        let (raw_status, amount, captured, refunded) = row?;
        let status: PaymentTransactionStatus = parse_enum_row(&raw_status, "payment", "status")?;
        let auth_amount = parse_decimal_row(&amount, "payment", "amount")?;
        let cap_amount = parse_decimal_row(&captured, "payment", "amount_captured")?;
        let effective = if matches!(
            status,
            PaymentTransactionStatus::Completed
                | PaymentTransactionStatus::PartiallyRefunded
                | PaymentTransactionStatus::Refunded
                | PaymentTransactionStatus::Disputed
        ) && cap_amount > rust_decimal::Decimal::ZERO
        {
            cap_amount
        } else {
            auth_amount
        };
        ledger.record(
            status,
            effective,
            parse_decimal_row(&refunded, "payment", "amount_refunded")?,
        );
    }
    Ok(ledger)
}

/// The payment status `order_id`'s ledger implies, given the order's stored
/// `total` and `current` payment status ([`PaymentStatus::derive`]).
pub(crate) fn derive_order_payment_status_conn(
    conn: &rusqlite::Connection,
    order_id: &str,
    total: rust_decimal::Decimal,
    current: PaymentStatus,
) -> rusqlite::Result<PaymentStatus> {
    Ok(PaymentStatus::derive(total, &order_payment_ledger_conn(conn, order_id)?, current))
}

/// Recompute `orders.payment_status` for `order_id` from its payment ledger,
/// on the caller's transaction, and write it when it changed (bumping the
/// order's `version` and `updated_at` like every other order write, and
/// emitting `orders.payment_status_changed.v1` in the same commit).
///
/// Every payment/refund write that moves money on an order calls this before
/// its transaction commits, so the order never disagrees with its ledger.
/// A payment whose `order_id` does not resolve to an order is a no-op.
/// Returns the emitted event's id, or `None` when nothing changed. Mirrored
/// exactly in the Postgres backend (`sync_order_payment_status_pg`).
pub(crate) fn sync_order_payment_status_tx(
    tx: &rusqlite::Transaction<'_>,
    order_id: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> rusqlite::Result<Option<Uuid>> {
    let Some((raw_total, raw_status, version)) = tx
        .query_row(
            "SELECT total_amount, payment_status, version FROM orders WHERE id = ?",
            [order_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i32>(2)?)),
        )
        .optional()?
    else {
        return Ok(None);
    };
    let total = parse_decimal_row(&raw_total, "order", "total_amount")?;
    let before: PaymentStatus = parse_enum_row(&raw_status, "order", "payment_status")?;
    let after = derive_order_payment_status_conn(tx, order_id, total, before)?;
    if after == before {
        return Ok(None);
    }
    let rows = tx.execute(
        "UPDATE orders SET payment_status = ?, updated_at = ?, version = version + 1
         WHERE id = ? AND version = ?",
        params![after.to_string(), now.to_rfc3339(), order_id, version],
    )?;
    if rows == 0 {
        return Err(domain_err(CommerceError::VersionConflict {
            entity: "order".to_string(),
            id: order_id.to_string(),
            expected_version: version,
        }));
    }
    let event = KernelOutboxEvent::domain(
        "orders.payment_status_changed.v1",
        "order",
        order_id,
        serde_json::json!({
            "order_id": order_id,
            "payment_status_before": before.to_string(),
            "payment_status_after": after.to_string(),
            "version_before": version,
            "version_after": version + 1,
            "total_amount": total.to_string(),
        }),
        None,
    );
    append_kernel_event_tx(tx, &event)?;
    Ok(Some(event.id))
}

/// [`sync_order_payment_status_tx`] for the order `payment_id` belongs to.
pub(crate) fn sync_order_payment_status_for_payment_tx(
    tx: &rusqlite::Transaction<'_>,
    payment_id: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> rusqlite::Result<Option<Uuid>> {
    let order_id: Option<String> = tx
        .query_row("SELECT order_id FROM payments WHERE id = ?", [payment_id], |row| row.get(0))
        .optional()?
        .flatten();
    match order_id {
        Some(order_id) => sync_order_payment_status_tx(tx, &order_id, now),
        None => Ok(None),
    }
}

#[derive(Debug)]
pub struct SqlitePaymentRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqlitePaymentRepository {
    fn read_payment_on(conn: &rusqlite::Connection, id: PaymentId) -> rusqlite::Result<Payment> {
        conn.query_row(
            "SELECT * FROM payments WHERE id = ?",
            [id.to_string()],
            Self::row_to_payment,
        )
    }
    pub(super) fn update_tx(
        tx: &rusqlite::Transaction<'_>,
        id: PaymentId,
        input: &UpdatePayment,
    ) -> rusqlite::Result<Payment> {
        let now = chrono::Utc::now();

        let payment = Self::read_payment_on(tx, id).map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => domain_err(CommerceError::NotFound),
            other => other,
        })?;
        let current = payment.status;
        let target = input.status.unwrap_or(current);
        if !payment_transition_allowed(current, target) {
            return Err(domain_err(transition_conflict(current, target)));
        }
        ensure_not_refund_by_status_flip(current, target).map_err(domain_err)?;

        // A write that moves the payment from a non-capturing status into a
        // capturing one re-acquires a slice of the order total, so it gets
        // the same in-transaction order guards as `mark_completed`
        // (capacity, order status, currency). Today no legal edge does this
        // (every non-capturing status is terminal), so this is the guard
        // that keeps `update` honest if the state machine ever grows one.
        if !is_capturing(current)
            && is_capturing(target)
            && let Some(order_id) = payment.order_id
        {
            check_order_capture_capacity_tx(
                tx,
                &order_id.to_string(),
                Some(&id.to_string()),
                payment.amount,
                payment.currency,
            )?;
        }

        // A lost chargeback is recorded on the ledger after the status
        // write; keep the pre-write payment for it.
        let chargeback = current.is_lost_chargeback(target).then(|| payment.clone());
        let captured_after =
            if target == PaymentTransactionStatus::Completed && payment.amount_captured.is_zero() {
                payment.amount
            } else {
                payment.amount_captured
            };
        let paid_at_after = if target == PaymentTransactionStatus::Completed {
            Some(payment.paid_at.unwrap_or(now).to_rfc3339())
        } else {
            payment.paid_at.map(|dt| dt.to_rfc3339())
        };
        let sql = format!(
            "UPDATE payments SET status = ?, amount_captured = ?, paid_at = ?, external_id = ?, failure_reason = ?,
             failure_code = ?, metadata = ?, updated_at = ? WHERE id = ? AND status IN ({})",
            statuses_allowing_transition_to(target)
        );
        let rows = tx.execute(
            &sql,
            params![
                target.to_string(),
                captured_after.to_string(),
                paid_at_after,
                input.external_id.clone().or(payment.external_id),
                input.failure_reason.clone().or(payment.failure_reason),
                input.failure_code.clone().or(payment.failure_code),
                input.metadata.clone().or(payment.metadata),
                now.to_rfc3339(),
                id.to_string(),
            ],
        )?;
        if rows == 0 {
            return Err(domain_err(transition_conflict(current, target)));
        }
        if target == PaymentTransactionStatus::Cancelled {
            super::ledger_reversal::reverse_source(tx, "payment", id.into(), now.date_naive())?;
        }
        if target == PaymentTransactionStatus::Completed {
            super::ledger_payment::payment(tx, id.into())?;
        }
        if let Some(disputed) = &chargeback {
            record_lost_chargeback_tx(tx, disputed, now)?;
        }
        if current != target
            && let Some(order_id) = payment.order_id
        {
            sync_order_payment_status_tx(tx, &order_id.to_string(), now)?;
        }
        let id_str = id.to_string();
        record_outbox_fact(
            tx,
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
        )?;
        Self::read_payment_on(tx, id)
    }
    pub(super) fn mark_failed_tx(
        tx: &rusqlite::Transaction<'_>,
        id: PaymentId,
        reason: &str,
        code: Option<&str>,
    ) -> rusqlite::Result<Payment> {
        let now = chrono::Utc::now();
        let target = PaymentTransactionStatus::Failed;

        let raw_status: String = tx
            .query_row("SELECT status FROM payments WHERE id = ?", [id.to_string()], |row| {
                row.get(0)
            })
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => domain_err(CommerceError::NotFound),
                other => other,
            })?;
        let current: PaymentTransactionStatus = parse_enum_row(&raw_status, "payment", "status")?;

        let sql = format!(
            "UPDATE payments SET status = ?, failure_reason = ?, failure_code = ?,
             updated_at = ? WHERE id = ? AND status IN ({})",
            statuses_allowing_transition_to(target)
        );
        let rows = tx.execute(
            &sql,
            params![target.to_string(), reason, code, now.to_rfc3339(), id.to_string()],
        )?;
        if rows == 0 {
            return Err(domain_err(transition_conflict(current, target)));
        }
        sync_order_payment_status_for_payment_tx(tx, &id.to_string(), now)?;
        let id_str = id.to_string();
        record_outbox_fact(
            tx,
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
        )?;
        Self::read_payment_on(tx, id)
    }

    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn conn(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))
    }

    pub(crate) fn row_to_payment(row: &Row<'_>) -> rusqlite::Result<Payment> {
        Ok(Payment {
            id: PaymentId::from(parse_uuid_row(&row.get::<_, String>("id")?, "payment", "id")?),
            payment_number: row.get("payment_number")?,
            order_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("order_id")?,
                "payment",
                "order_id",
            )?
            .map(OrderId::from),
            invoice_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("invoice_id")?,
                "payment",
                "invoice_id",
            )?,
            customer_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("customer_id")?,
                "payment",
                "customer_id",
            )?
            .map(CustomerId::from),
            status: parse_enum_row(&row.get::<_, String>("status")?, "payment", "status")?,
            payment_method: parse_enum_row(
                &row.get::<_, String>("payment_method")?,
                "payment",
                "payment_method",
            )?,
            amount: parse_decimal_row(&row.get::<_, String>("amount")?, "payment", "amount")?,
            amount_captured: match row.get::<_, Option<String>>("amount_captured").ok().flatten() {
                Some(raw) if !raw.is_empty() => {
                    parse_decimal_row(&raw, "payment", "amount_captured")?
                }
                _ => rust_decimal::Decimal::ZERO,
            },
            currency: row.get("currency")?,
            amount_refunded: parse_decimal_row(
                &row.get::<_, String>("amount_refunded")?,
                "payment",
                "amount_refunded",
            )?,
            external_id: row.get("external_id")?,
            idempotency_key: row.get("idempotency_key")?,
            processor: row.get("processor")?,
            card_brand: match row.get::<_, Option<String>>("card_brand")? {
                Some(value) => Some(parse_enum_row(&value, "payment", "card_brand")?),
                None => None,
            },
            card_last4: row.get("card_last4")?,
            card_exp_month: row.get("card_exp_month")?,
            card_exp_year: row.get("card_exp_year")?,
            // Blockchain/Stablecoin fields
            blockchain_network: match row
                .get::<_, Option<String>>("blockchain_network")
                .ok()
                .flatten()
            {
                Some(value) => Some(parse_enum_row(&value, "payment", "blockchain_network")?),
                None => None,
            },
            stablecoin_type: match row.get::<_, Option<String>>("stablecoin_type").ok().flatten() {
                Some(value) => Some(parse_enum_row(&value, "payment", "stablecoin_type")?),
                None => None,
            },
            from_wallet_address: row.get("from_wallet_address").ok().flatten(),
            to_wallet_address: row.get("to_wallet_address").ok().flatten(),
            tx_hash: row.get("tx_hash").ok().flatten(),
            block_number: row.get("block_number").ok().flatten(),
            confirmations: row.get("confirmations").ok().flatten(),
            token_address: row.get("token_address").ok().flatten(),
            ves_intent_id: row.get("ves_intent_id").ok().flatten(),
            billing_email: row.get("billing_email")?,
            billing_name: row.get("billing_name")?,
            billing_address: row.get("billing_address")?,
            description: row.get("description")?,
            failure_reason: row.get("failure_reason")?,
            failure_code: row.get("failure_code")?,
            metadata: row.get("metadata")?,
            paid_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("paid_at")?,
                "payment",
                "paid_at",
            )?,
            version: row.get::<_, Option<i32>>("version")?.unwrap_or(1),
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "payment",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "payment",
                "updated_at",
            )?,
        })
    }

    pub(crate) fn row_to_refund(row: &Row<'_>) -> rusqlite::Result<Refund> {
        Ok(Refund {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "refund", "id")?,
            refund_number: row.get("refund_number")?,
            payment_id: PaymentId::from(parse_uuid_row(
                &row.get::<_, String>("payment_id")?,
                "refund",
                "payment_id",
            )?),
            status: parse_enum_row(&row.get::<_, String>("status")?, "refund", "status")?,
            amount: parse_decimal_row(&row.get::<_, String>("amount")?, "refund", "amount")?,
            currency: row.get("currency")?,
            reason: row.get("reason")?,
            external_id: row.get("external_id")?,
            idempotency_key: row.get("idempotency_key")?,
            failure_reason: row.get("failure_reason")?,
            notes: row.get("notes")?,
            refunded_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("refunded_at")?,
                "refund",
                "refunded_at",
            )?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "refund",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "refund",
                "updated_at",
            )?,
        })
    }

    fn row_to_payment_method(row: &Row<'_>) -> rusqlite::Result<PaymentMethod> {
        Ok(PaymentMethod {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "payment_method", "id")?,
            customer_id: CustomerId::from(parse_uuid_row(
                &row.get::<_, String>("customer_id")?,
                "payment_method",
                "customer_id",
            )?),
            method_type: parse_enum_row(
                &row.get::<_, String>("method_type")?,
                "payment_method",
                "method_type",
            )?,
            is_default: row.get::<_, i32>("is_default")? != 0,
            card_brand: match row.get::<_, Option<String>>("card_brand")? {
                Some(value) => Some(parse_enum_row(&value, "payment_method", "card_brand")?),
                None => None,
            },
            card_last4: row.get("card_last4")?,
            card_exp_month: row.get("card_exp_month")?,
            card_exp_year: row.get("card_exp_year")?,
            cardholder_name: row.get("cardholder_name")?,
            bank_name: row.get("bank_name")?,
            account_last4: row.get("account_last4")?,
            // Blockchain/Wallet fields
            wallet_address: row.get("wallet_address").ok().flatten(),
            blockchain_network: match row
                .get::<_, Option<String>>("blockchain_network")
                .ok()
                .flatten()
            {
                Some(value) => {
                    Some(parse_enum_row(&value, "payment_method", "blockchain_network")?)
                }
                None => None,
            },
            stablecoin_type: match row.get::<_, Option<String>>("stablecoin_type").ok().flatten() {
                Some(value) => Some(parse_enum_row(&value, "payment_method", "stablecoin_type")?),
                None => None,
            },
            external_id: row.get("external_id")?,
            billing_address: row.get("billing_address")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "payment_method",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "payment_method",
                "updated_at",
            )?,
        })
    }

    fn get_by_idempotency_key(&self, key: &str) -> Result<Option<Payment>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT * FROM payments WHERE idempotency_key = ?")
            .map_err(map_db_error)?;
        let result = stmt.query_row([key], Self::row_to_payment);
        match result {
            Ok(payment) => Ok(Some(payment)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn get_refund_by_idempotency_key(&self, key: &str) -> Result<Option<Refund>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT * FROM refunds WHERE idempotency_key = ?")
            .map_err(map_db_error)?;
        let result = stmt.query_row([key], Self::row_to_refund);
        match result {
            Ok(refund) => Ok(Some(refund)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }
}

/// Capture payment `id` on the caller's transaction, optionally for a partial
/// amount (`amount = Some(partial)` with `0 < partial <= payment.amount`).
pub(crate) fn capture_tx(
    tx: &rusqlite::Transaction<'_>,
    id: PaymentId,
    amount: Option<rust_decimal::Decimal>,
    now: chrono::DateTime<chrono::Utc>,
) -> rusqlite::Result<()> {
    let target = PaymentTransactionStatus::Completed;
    let (raw_status, order_id, raw_amount, currency): (
        String,
        Option<String>,
        String,
        CurrencyCode,
    ) = tx
        .query_row(
            "SELECT status, order_id, amount, currency FROM payments WHERE id = ?",
            [id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => domain_err(CommerceError::NotFound),
            other => other,
        })?;
    let current: PaymentTransactionStatus = parse_enum_row(&raw_status, "payment", "status")?;
    if !payment_transition_allowed(current, target) {
        return Err(domain_err(transition_conflict(current, target)));
    }

    let authorized = parse_decimal_row(&raw_amount, "payment", "amount")?;
    let capture_amount = match amount {
        Some(partial) => {
            if partial <= rust_decimal::Decimal::ZERO {
                return Err(domain_err(CommerceError::ValidationError(
                    "Capture amount must be greater than zero".into(),
                )));
            }
            if partial > authorized {
                return Err(domain_err(CommerceError::ValidationError(format!(
                    "Capture amount {partial} exceeds authorized amount {authorized}"
                ))));
            }
            stateset_core::validate_money_scale(currency, partial).map_err(domain_err)?;
            partial
        }
        None => authorized,
    };

    if let Some(order_id) = &order_id {
        check_order_capture_capacity_tx(
            tx,
            order_id,
            Some(&id.to_string()),
            capture_amount,
            currency,
        )?;
    }

    let sql = format!(
        "UPDATE payments SET status = ?, amount_captured = ?, paid_at = ?, updated_at = ?
         WHERE id = ? AND status IN ({})",
        statuses_allowing_transition_to(target)
    );
    let rows = tx.execute(
        &sql,
        params![
            target.to_string(),
            capture_amount.to_string(),
            now.to_rfc3339(),
            now.to_rfc3339(),
            id.to_string(),
        ],
    )?;
    if rows == 0 {
        return Err(domain_err(transition_conflict(current, target)));
    }
    if let Some(order_id) = order_id {
        sync_order_payment_status_tx(tx, &order_id, now)?;
    }
    super::ledger_payment::payment(tx, id.into())?;
    Ok(())
}

/// Capture payment `id` in full on the caller's transaction (shared by
/// [`PaymentRepository::mark_completed`] and the governed `payments.complete`
/// kernel command).
pub(crate) fn mark_completed_tx(
    tx: &rusqlite::Transaction<'_>,
    id: PaymentId,
    now: chrono::DateTime<chrono::Utc>,
) -> rusqlite::Result<()> {
    capture_tx(tx, id, None, now)
}

/// Complete a refund on the caller's write transaction. The optional previous
/// status distinguishes a new settlement from an idempotent repository replay.
/// The caller appends exactly one required fact or governed event in this transaction.
pub(crate) fn complete_refund_tx(
    tx: &rusqlite::Transaction<'_>,
    id: Uuid,
    now: chrono::DateTime<chrono::Utc>,
) -> rusqlite::Result<(Refund, Option<RefundStatus>)> {
    let refund = tx
        .query_row(
            "SELECT * FROM refunds WHERE id = ?",
            [id.to_string()],
            SqlitePaymentRepository::row_to_refund,
        )
        .optional()?
        .ok_or_else(|| domain_err(CommerceError::NotFound))?;
    let previous = refund.status;
    if previous == RefundStatus::Completed {
        return Ok((refund, None));
    }
    if previous.is_terminal() {
        return Err(domain_err(CommerceError::ValidationError(format!(
            "Cannot complete a {previous} refund"
        ))));
    }
    let payment = tx
        .query_row(
            "SELECT * FROM payments WHERE id = ?",
            [refund.payment_id.to_string()],
            SqlitePaymentRepository::row_to_payment,
        )
        .optional()?
        .ok_or_else(|| domain_err(CommerceError::NotFound))?;
    let (new_refunded, new_status) =
        crate::rules::payments::refund_completion_balance(&payment, &refund).map_err(domain_err)?;
    super::ar_settlement::require_unallocated(
        tx,
        payment.id.into_uuid(),
        payment.captured_amount() - new_refunded,
    )?;
    let rows = tx.execute(
        "UPDATE refunds SET status = 'completed', refunded_at = ?, updated_at = ? WHERE id = ?",
        params![now.to_rfc3339(), now.to_rfc3339(), id.to_string()],
    )?;
    if rows != 1 {
        return Err(domain_err(CommerceError::DatabaseError(
            "refund completion did not persist its status transition".into(),
        )));
    }
    let sql = format!(
        "UPDATE payments SET amount_refunded = ?, status = ?, updated_at = ? WHERE id = ? AND status IN ({})",
        statuses_allowing_transition_to(new_status)
    );
    let rows = tx.execute(
        &sql,
        params![
            new_refunded.to_string(),
            new_status.to_string(),
            now.to_rfc3339(),
            payment.id.to_string()
        ],
    )?;
    if rows != 1 {
        return Err(domain_err(transition_conflict(payment.status, new_status)));
    }
    super::ledger_payment::refund(tx, id)?;
    sync_order_payment_status_for_payment_tx(tx, &payment.id.to_string(), now)?;
    let refund = tx.query_row(
        "SELECT * FROM refunds WHERE id = ?",
        [id.to_string()],
        SqlitePaymentRepository::row_to_refund,
    )?;
    Ok((refund, Some(previous)))
}

/// Business refusals in `complete_refund_tx` carry typed domain errors. Raw SQL
/// failures (including a missing journal row or a rejecting storage trigger)
/// must abort instead of becoming a permanent governed rejection receipt.
pub(crate) fn map_refund_completion_error(error: rusqlite::Error) -> CommerceError {
    match &error {
        rusqlite::Error::ToSqlConversionFailure(_) => map_db_error(error),
        rusqlite::Error::SqliteFailure(code, _)
            if matches!(
                code.code,
                rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
            ) =>
        {
            map_db_error(error)
        }
        _ => CommerceError::DatabaseError(error.to_string()),
    }
}

/// Append the SQL predicates of a [`PaymentFilter`]. `list` and `count` both
/// build their query from this, so a filtered count always describes the
/// filtered list.
///
/// Returns the amount bounds, which SQL cannot apply to a TEXT column.
fn push_payment_filters(
    sql: &mut String,
    params: &mut Vec<Box<dyn rusqlite::ToSql>>,
    filter: &PaymentFilter,
) -> super::DecimalBounds {
    if let Some(order_id) = &filter.order_id {
        sql.push_str(" AND order_id = ?");
        params.push(Box::new(order_id.to_string()));
    }
    if let Some(invoice_id) = &filter.invoice_id {
        sql.push_str(" AND invoice_id = ?");
        params.push(Box::new(invoice_id.to_string()));
    }
    if let Some(customer_id) = &filter.customer_id {
        sql.push_str(" AND customer_id = ?");
        params.push(Box::new(customer_id.to_string()));
    }
    if let Some(status) = &filter.status {
        sql.push_str(" AND status = ?");
        params.push(Box::new(status.to_string()));
    }
    if let Some(payment_method) = &filter.payment_method {
        sql.push_str(" AND payment_method = ?");
        params.push(Box::new(payment_method.to_string()));
    }
    if let Some(processor) = &filter.processor {
        sql.push_str(" AND processor = ?");
        params.push(Box::new(processor.clone()));
    }
    if let Some(currency) = &filter.currency {
        sql.push_str(" AND currency = ?");
        params.push(Box::new(currency.as_str().to_string()));
    }
    // `created_at` is written with `to_rfc3339()` in UTC, so comparing the
    // strings compares the instants.
    if let Some(from_date) = &filter.from_date {
        sql.push_str(" AND created_at >= ?");
        params.push(Box::new(from_date.to_rfc3339()));
    }
    if let Some(to_date) = &filter.to_date {
        sql.push_str(" AND created_at <= ?");
        params.push(Box::new(to_date.to_rfc3339()));
    }
    super::DecimalBounds::new(filter.min_amount, filter.max_amount)
}

impl PaymentRepository for SqlitePaymentRepository {
    fn create(&self, input: CreatePayment) -> Result<Payment> {
        input.validate()?;
        // A duplicate idempotency key is only a replay when it carries the
        // SAME request; a different amount/order/currency/method under a
        // reused key is a `Conflict`, never silently answered with the first
        // payment (`Payment::check_idempotent_replay`).
        if let Some(key) = input.idempotency_key.as_deref()
            && let Some(existing) = self.get_by_idempotency_key(key)?
        {
            existing.check_idempotent_replay(&input)?;
            return Ok(existing);
        }

        let id = Uuid::new_v4();
        let now = chrono::Utc::now();
        let payment_number = generate_payment_number();
        // The currency resolution, the over-capture check and the INSERT share
        // one IMMEDIATE transaction (same pattern as `create_refund`'s
        // over-refund guard). The outbox event is built inside it so the event
        // and the row always agree on the currency.
        let inserted = with_immediate_transaction(&self.pool, |tx| {
            let currency = resolve_currency_in_tx(input.currency, tx)?;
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
                check_order_capture_capacity_tx(
                    tx,
                    &order_id.to_string(),
                    None,
                    input.amount,
                    currency,
                )?;
            }
            tx.execute(
                "INSERT INTO payments (id, payment_number, order_id, invoice_id, customer_id, status,
                 payment_method, amount, currency, amount_refunded, external_id, idempotency_key, processor,
                 card_brand, card_last4, card_exp_month, card_exp_year, billing_email, billing_name,
                 billing_address, description, metadata, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id.to_string(),
                    payment_number,
                    input.order_id.map(|id| id.to_string()),
                    input.invoice_id.map(|id| id.to_string()),
                    input.customer_id.map(|id| id.to_string()),
                    PaymentTransactionStatus::Pending.to_string(),
                    input.payment_method.to_string(),
                    input.amount.to_string(),
                    currency,
                    "0",
                    input.external_id,
                    input.idempotency_key,
                    input.processor,
                    input.card_brand.map(|b| b.to_string()),
                    input.card_last4,
                    input.card_exp_month,
                    input.card_exp_year,
                    input.billing_email,
                    input.billing_name,
                    input.billing_address,
                    input.description,
                    input.metadata,
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            )?;
            append_kernel_event_tx(tx, &outbox_event)?;
            if let Some(order_id) = input.order_id {
                sync_order_payment_status_tx(tx, &order_id.to_string(), now)?;
            }
            Ok(())
        });

        // Two callers racing the same idempotency key can both miss the
        // pre-transaction lookup; the loser's INSERT then trips the UNIQUE index
        // on `idempotency_key`. That is the idempotent case, not an error:
        // return the row the winner wrote.
        if let (Err(CommerceError::Conflict(_)), Some(key)) =
            (&inserted, input.idempotency_key.as_deref())
            && let Some(existing) = self.get_by_idempotency_key(key)?
        {
            existing.check_idempotent_replay(&input)?;
            return Ok(existing);
        }
        inserted?;

        self.get(PaymentId::from(id))?.ok_or(CommerceError::NotFound)
    }

    fn get(&self, id: PaymentId) -> Result<Option<Payment>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Self::read_payment_on(&conn, id).optional().map_err(map_db_error)
    }

    fn get_by_number(&self, payment_number: &str) -> Result<Option<Payment>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT * FROM payments WHERE payment_number = ?")
            .map_err(map_db_error)?;
        let result = stmt.query_row([payment_number], Self::row_to_payment);
        match result {
            Ok(payment) => Ok(Some(payment)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn get_by_external_id(&self, external_id: &str) -> Result<Option<Payment>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt =
            conn.prepare("SELECT * FROM payments WHERE external_id = ?").map_err(map_db_error)?;
        let result = stmt.query_row([external_id], Self::row_to_payment);
        match result {
            Ok(payment) => Ok(Some(payment)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    /// Update a payment.
    ///
    /// The read, the transition check and the write share ONE `IMMEDIATE`
    /// transaction, and the status check is a `status IN (...)` predicate on the
    /// UPDATE itself, so a concurrent writer cannot slip between them.
    /// (Previously the status was written unconditionally on a lock-free
    /// connection, which let `cancel`/`mark_failed` — both of which funnel
    /// through here — flip a `Completed` payment into a status that releases its
    /// slice of the order total, so the same order could be captured twice.)
    ///
    /// A request that does not change the status (`input.status == None`, or the
    /// status it already has) is always a legal self-transition and never
    /// conflicts.
    fn update(&self, id: PaymentId, input: UpdatePayment) -> Result<Payment> {
        with_immediate_transaction(&self.pool, |tx| Self::update_tx(tx, id, &input))
    }

    fn list(&self, filter: PaymentFilter) -> Result<Vec<Payment>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut sql = "SELECT * FROM payments WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        let amount = push_payment_filters(&mut sql, &mut params_vec, &filter);

        sql.push_str(" ORDER BY created_at DESC");

        // An amount bound is checked on the parsed `Decimal`, so the page is
        // cut after it, in Rust.
        if !amount.is_set() {
            crate::sqlite::append_limit_offset(&mut sql, filter.limit, filter.offset);
        }

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let rows =
            stmt.query_map(params_refs.as_slice(), Self::row_to_payment).map_err(map_db_error)?;

        let mut payments = Vec::new();
        for row in rows {
            let payment = row.map_err(map_db_error)?;
            if amount.contains(payment.amount) {
                payments.push(payment);
            }
        }
        if amount.is_set() {
            let limit = crate::sqlite::effective_limit(filter.limit);
            payments = crate::sqlite::page_of(payments, Some(limit), filter.offset);
        }
        Ok(payments)
    }

    fn for_order(&self, order_id: OrderId) -> Result<Vec<Payment>> {
        self.list(PaymentFilter { order_id: Some(order_id), ..Default::default() })
    }

    fn for_invoice(&self, invoice_id: InvoiceId) -> Result<Vec<Payment>> {
        self.list(PaymentFilter { invoice_id: Some(invoice_id.into()), ..Default::default() })
    }

    fn open_captures_for_order(&self, order_id: OrderId) -> Result<Vec<Payment>> {
        let conn = self.conn()?;
        open_captures_for_order_conn(&conn, &order_id.to_string()).map_err(map_db_error)
    }

    fn mark_processing(&self, id: PaymentId) -> Result<Payment> {
        self.update(
            id,
            UpdatePayment {
                status: Some(PaymentTransactionStatus::Processing),
                ..Default::default()
            },
        )
    }

    fn mark_completed(&self, id: PaymentId) -> Result<Payment> {
        self.capture(id, None)
    }

    fn capture(&self, id: PaymentId, amount: Option<rust_decimal::Decimal>) -> Result<Payment> {
        let now = chrono::Utc::now();
        with_immediate_transaction(&self.pool, |tx| {
            capture_tx(tx, id, amount, now)?;
            let payment = tx.query_row(
                "SELECT * FROM payments WHERE id = ?",
                [id.to_string()],
                Self::row_to_payment,
            )?;
            let id_str = id.to_string();
            record_outbox_fact(
                tx,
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
            )?;
            Ok(payment)
        })
    }

    /// Mark a payment failed.
    ///
    /// Status-guarded, for the same reason as [`Self::update`]: a `Completed`
    /// payment is settled money whose refund ledger points at it, and `failed`
    /// is not a capturing status — flipping it would release the order-total
    /// slice the capture is consuming and let the order be captured again.
    fn mark_failed(&self, id: PaymentId, reason: &str, code: Option<&str>) -> Result<Payment> {
        with_immediate_transaction(&self.pool, |tx| Self::mark_failed_tx(tx, id, reason, code))
    }

    /// Cancel a payment. Routes through [`Self::update`], so the state machine
    /// guard applies: a `Completed`/`PartiallyRefunded`/`Refunded` payment
    /// cannot be cancelled.
    fn cancel(&self, id: PaymentId) -> Result<Payment> {
        self.update(
            id,
            UpdatePayment {
                status: Some(PaymentTransactionStatus::Cancelled),
                ..Default::default()
            },
        )
    }

    fn create_refund(&self, input: CreateRefund) -> Result<Refund> {
        if let Some(key) = input.idempotency_key.as_deref()
            && let Some(existing) = self.get_refund_by_idempotency_key(key)?
        {
            crate::refund_replay::check_refund_replay(&existing, &input)?;
            return Ok(existing);
        }

        let id = Uuid::new_v4();
        let now = chrono::Utc::now();
        let refund_number = generate_refund_number();
        let payment_id = input.payment_id;

        // The read of the payment, the over-refund validation, and the refund
        // INSERT all run inside ONE `IMMEDIATE` transaction. IMMEDIATE acquires
        // the database write lock up front, so a concurrent `create_refund` for
        // the same payment is serialized rather than racing: each caller sees
        // the other's freshly-inserted in-flight refund and cannot both pass the
        // remaining-balance check. (Previously the read+validate happened on a
        // separate, lock-free connection from the INSERT, so two callers could
        // each validate against the same stale balance and together over-refund
        // the payment once both were completed.)
        //
        // Domain failures (`NotFound`, `validate_refund`'s `ValidationError`)
        // are smuggled out of the closure as `ToSqlConversionFailure(CommerceError)`
        // and unwrapped back to their original variants by `map_db_error`.
        let resolved_id = with_immediate_transaction(&self.pool, |tx| {
            // Recheck after acquiring the writer lock: concurrent identical
            // requests may both miss the inexpensive lookup above.
            if let Some(key) = input.idempotency_key.as_deref() {
                let existing = tx
                    .query_row(
                        "SELECT * FROM refunds WHERE idempotency_key = ?",
                        [key],
                        Self::row_to_refund,
                    )
                    .optional()?;
                if let Some(existing) = existing {
                    crate::refund_replay::check_refund_replay(&existing, &input)
                        .map_err(domain_err)?;
                    return Ok(existing.id);
                }
            }
            let mut payment = tx
                .query_row(
                    "SELECT * FROM payments WHERE id = ?",
                    [payment_id.to_string()],
                    Self::row_to_payment,
                )
                .map_err(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => {
                        rusqlite::Error::ToSqlConversionFailure(Box::new(CommerceError::NotFound))
                    }
                    other => other,
                })?;

            input
                .validate_for_currency(payment.currency)
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;

            // Reserve against in-flight (non-terminal) refunds as well as the
            // already-committed `amount_refunded`. A `Pending`/`Processing`
            // refund has not yet folded its amount into `amount_refunded`, but
            // it WILL once completed, so it must count against the remaining
            // refundable balance to prevent concurrent over-refund. `Failed` /
            // `Cancelled` refunds release their reservation and are excluded.
            //
            // `amount` is a TEXT column, so the amounts are read as text and
            // summed with `rust_decimal::Decimal` in Rust. Doing `SUM(amount)`
            // in SQL would coerce the TEXT values to IEEE-754 floats (the same
            // money-precision defect avoided on the `complete_refund` write
            // path).
            let mut in_flight = rust_decimal::Decimal::ZERO;
            {
                let mut stmt = tx.prepare(
                    "SELECT amount FROM refunds \
                     WHERE payment_id = ? AND status IN ('pending', 'processing')",
                )?;
                let rows = stmt.query_map([payment_id.to_string()], |row| {
                    let amount: String = row.get(0)?;
                    parse_decimal_row(&amount, "refund", "amount")
                })?;
                for row in rows {
                    in_flight += row?;
                }
            }

            // Fold the in-flight reservation into the payment's refunded total so
            // the unmodified `validate_refund` guard sees the true remaining
            // balance. `validate_refund` still owns all of the rules (refundable
            // status, positive amount, not exceeding remaining).
            payment.amount_refunded += in_flight;
            let refund_amount = payment
                .validate_refund(input.amount)
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;

            tx.execute(
                "INSERT INTO refunds (id, refund_number, payment_id, status, amount, currency, reason, external_id, idempotency_key, notes, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id.to_string(),
                    refund_number,
                    payment_id.to_string(),
                    RefundStatus::Pending.to_string(),
                    refund_amount.to_string(),
                    payment.currency,
                    input.reason,
                    input.external_id,
                    input.idempotency_key,
                    input.notes,
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            )?;

            let outbox_event = KernelOutboxEvent::domain(
                "payments.refund_created.v1",
                "refund",
                id.to_string(),
                serde_json::json!({
                    "refund_id": id.to_string(),
                    "refund_number": refund_number,
                    "payment_id": payment_id.to_string(),
                    "amount": refund_amount.to_string(),
                    "currency": payment.currency.as_str(),
                    "status": RefundStatus::Pending.to_string(),
                }),
                input.idempotency_key.clone(),
            );
            append_kernel_event_tx(tx, &outbox_event)?;

            Ok(id)
        })?;

        self.get_refund(resolved_id)?.ok_or(CommerceError::NotFound)
    }

    fn get_refund(&self, id: Uuid) -> Result<Option<Refund>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn.prepare("SELECT * FROM refunds WHERE id = ?").map_err(map_db_error)?;
        let result = stmt.query_row([id.to_string()], Self::row_to_refund);
        match result {
            Ok(refund) => Ok(Some(refund)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn get_refunds(&self, payment_id: PaymentId) -> Result<Vec<Refund>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT * FROM refunds WHERE payment_id = ? ORDER BY created_at DESC")
            .map_err(map_db_error)?;
        let rows =
            stmt.query_map([payment_id.to_string()], Self::row_to_refund).map_err(map_db_error)?;

        let mut refunds = Vec::new();
        for row in rows {
            refunds.push(row.map_err(map_db_error)?);
        }
        Ok(refunds)
    }

    fn complete_refund(&self, id: Uuid) -> Result<Refund> {
        with_immediate_transaction(&self.pool, |tx| {
            let (refund, previous) = complete_refund_tx(tx, id, chrono::Utc::now())?;
            if let Some(previous_status) = previous {
                super::kernel_outbox::record_outbox_fact(
                    tx,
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
                )?;
            }
            Ok(refund)
        })
    }

    fn fail_refund(&self, id: Uuid, reason: &str) -> Result<Refund> {
        let now = chrono::Utc::now();

        // Serialize the status check, write and required fact with completion.
        // A completed refund is already included in the payment's balance.
        with_immediate_transaction(&self.pool, |tx| {
            let refund = tx
                .query_row(
                    "SELECT * FROM refunds WHERE id = ?",
                    [id.to_string()],
                    Self::row_to_refund,
                )
                .map_err(|error| match error {
                    rusqlite::Error::QueryReturnedNoRows => domain_err(CommerceError::NotFound),
                    error => error,
                })?;
            if refund.status == RefundStatus::Failed {
                return Ok(refund);
            }
            if !matches!(refund.status, RefundStatus::Pending | RefundStatus::Processing) {
                return Err(domain_err(CommerceError::ValidationError(format!(
                    "Cannot fail a {} refund",
                    refund.status
                ))));
            }
            let rows = tx.execute(
                "UPDATE refunds SET status = ?, failure_reason = ?, updated_at = ? \
                 WHERE id = ? AND status IN ('pending', 'processing')",
                params![RefundStatus::Failed.to_string(), reason, now.to_rfc3339(), id.to_string()],
            )?;
            if rows != 1 {
                return Err(domain_err(CommerceError::DatabaseError(
                    "refund failure did not persist its status transition".into(),
                )));
            }
            super::kernel_outbox::record_outbox_fact(
                tx,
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
            )?;
            tx.query_row(
                "SELECT * FROM refunds WHERE id = ?",
                [id.to_string()],
                Self::row_to_refund,
            )
        })
    }

    fn create_payment_method(&self, input: CreatePaymentMethod) -> Result<PaymentMethod> {
        let id = Uuid::new_v4();
        let now = chrono::Utc::now();

        with_immediate_transaction(&self.pool, |tx| {
            // If setting as default, clear existing default
            if input.is_default.unwrap_or(false) {
                tx.execute(
                    "UPDATE payment_methods SET is_default = 0 WHERE customer_id = ?",
                    [input.customer_id.to_string()],
                )?;
            }

            let inserted = tx.execute(
                "INSERT INTO payment_methods (id, customer_id, method_type, is_default, card_brand,
                 card_last4, card_exp_month, card_exp_year, cardholder_name, bank_name, account_last4,
                 external_id, billing_address, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id.to_string(),
                    input.customer_id.to_string(),
                    input.method_type.to_string(),
                    i32::from(input.is_default.unwrap_or(false)),
                    input.card_brand.map(|b| b.to_string()),
                    input.card_last4,
                    input.card_exp_month,
                    input.card_exp_year,
                    input.cardholder_name,
                    input.bank_name,
                    input.account_last4,
                    input.external_id,
                    input.billing_address,
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            )?;
            if inserted != 1 {
                return Err(domain_err(CommerceError::DatabaseError(format!(
                    "payment method {id} insert affected {inserted} rows, expected 1"
                ))));
            }
            let id_str = id.to_string();
            record_outbox_fact(
                tx,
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
            )?;

            Ok(())
        })?;

        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt =
            conn.prepare("SELECT * FROM payment_methods WHERE id = ?").map_err(map_db_error)?;
        stmt.query_row([id.to_string()], Self::row_to_payment_method).map_err(map_db_error)
    }

    fn get_payment_methods(&self, customer_id: CustomerId) -> Result<Vec<PaymentMethod>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn.prepare("SELECT * FROM payment_methods WHERE customer_id = ? ORDER BY is_default DESC, created_at DESC").map_err(map_db_error)?;
        let rows = stmt
            .query_map([customer_id.to_string()], Self::row_to_payment_method)
            .map_err(map_db_error)?;

        let mut methods = Vec::new();
        for row in rows {
            methods.push(row.map_err(map_db_error)?);
        }
        Ok(methods)
    }

    fn delete_payment_method(&self, id: Uuid) -> Result<()> {
        with_immediate_transaction(&self.pool, |tx| {
            let id_str = id.to_string();
            let customer_id: Option<String> = tx
                .query_row(
                    "SELECT customer_id FROM payment_methods WHERE id = ?",
                    [&id_str],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(customer_id) = customer_id else {
                return Ok(());
            };
            let deleted = tx.execute("DELETE FROM payment_methods WHERE id = ?", [&id_str])?;
            if deleted != 1 {
                return Err(domain_err(CommerceError::DatabaseError(format!(
                    "payment method {id} delete affected {deleted} rows, expected 1"
                ))));
            }
            record_outbox_fact(
                tx,
                RecordedFact {
                    event_type: "payment_method.deleted",
                    aggregate_type: "payment_method",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "payment_method_id": id_str,
                        "customer_id": customer_id,
                    }),
                },
            )?;
            Ok(())
        })
    }

    fn set_default_payment_method(&self, customer_id: CustomerId, method_id: Uuid) -> Result<()> {
        with_immediate_transaction(&self.pool, |tx| {
            let method_id_str = method_id.to_string();
            let customer_id_str = customer_id.to_string();
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM payment_methods WHERE id = ? AND customer_id = ?)",
                params![&method_id_str, &customer_id_str],
                |row| row.get(0),
            )?;
            tx.execute(
                "UPDATE payment_methods SET is_default = 0 WHERE customer_id = ?",
                [&customer_id_str],
            )?;

            let updated = tx.execute(
                "UPDATE payment_methods SET is_default = 1 WHERE id = ? AND customer_id = ?",
                params![&method_id_str, &customer_id_str],
            )?;
            if exists && updated != 1 {
                return Err(domain_err(CommerceError::DatabaseError(format!(
                    "payment method {method_id} default update affected {updated} rows, expected 1"
                ))));
            }
            if updated == 1 {
                record_outbox_fact(
                    tx,
                    RecordedFact {
                        event_type: "payment_method.default_changed",
                        aggregate_type: "payment_method",
                        aggregate_id: &method_id_str,
                        payload: serde_json::json!({
                            "payment_method_id": method_id_str,
                            "customer_id": customer_id_str,
                        }),
                    },
                )?;
            }

            Ok(())
        })?;

        Ok(())
    }

    fn count(&self, filter: PaymentFilter) -> Result<u64> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut predicates = String::new();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        let amount = push_payment_filters(&mut predicates, &mut params_vec, &filter);
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();

        if !amount.is_set() {
            let sql = format!("SELECT COUNT(*) FROM payments WHERE 1=1{predicates}");
            let count: i64 = conn
                .query_row(&sql, params_refs.as_slice(), |row| row.get(0))
                .map_err(map_db_error)?;
            return Ok(count as u64);
        }

        // Count the same rows `list` would return: the amount is TEXT, so the
        // bound is checked on the parsed `Decimal`.
        let sql = format!("SELECT amount FROM payments WHERE 1=1{predicates}");
        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let amounts = stmt
            .query_map(params_refs.as_slice(), |row| {
                parse_decimal_row(&row.get::<_, String>(0)?, "payment", "amount")
            })
            .map_err(map_db_error)?;
        let mut count = 0_u64;
        for value in amounts {
            if amount.contains(value.map_err(map_db_error)?) {
                count += 1;
            }
        }
        Ok(count)
    }

    // === Batch Operations ===

    fn create_batch(&self, inputs: Vec<CreatePayment>) -> Result<BatchResult<Payment>> {
        validate_batch_size(&inputs)?;
        let mut result = BatchResult::with_capacity(inputs.len());

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create(input) {
                Ok(payment) => result.record_success(payment),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    fn create_batch_atomic(&self, inputs: Vec<CreatePayment>) -> Result<Vec<Payment>> {
        validate_batch_size(&inputs)?;
        if inputs.is_empty() {
            return Ok(vec![]);
        }

        let mut conn = self.conn()?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;
        let mut results = Vec::with_capacity(inputs.len());

        for input in inputs {
            input.validate()?;
            let id = Uuid::new_v4();
            let now = chrono::Utc::now();
            let payment_number = generate_payment_number();
            let currency = resolve_currency_with_conn(input.currency, &tx)?;

            if let Some(order_id) = input.order_id {
                check_order_capture_capacity_tx(
                    &tx,
                    &order_id.to_string(),
                    None,
                    input.amount,
                    currency,
                )
                .map_err(map_db_error)?;
            }

            tx.execute(
                "INSERT INTO payments (id, payment_number, order_id, invoice_id, customer_id, status,
                 payment_method, amount, currency, amount_refunded, external_id, idempotency_key, processor,
                 card_brand, card_last4, card_exp_month, card_exp_year, billing_email, billing_name,
                 billing_address, description, metadata, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id.to_string(),
                    payment_number.clone(),
                    input.order_id.map(|id| id.to_string()),
                    input.invoice_id.map(|id| id.to_string()),
                    input.customer_id.map(|id| id.to_string()),
                    PaymentTransactionStatus::Pending.to_string(),
                    input.payment_method.to_string(),
                    input.amount.to_string(),
                    currency,
                    "0",
                    input.external_id.clone(),
                    input.idempotency_key.clone(),
                    input.processor.clone(),
                    input.card_brand.map(|b| b.to_string()),
                    input.card_last4.clone(),
                    input.card_exp_month,
                    input.card_exp_year,
                    input.billing_email.clone(),
                    input.billing_name.clone(),
                    input.billing_address.clone(),
                    input.description.clone(),
                    input.metadata.clone(),
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            ).map_err(map_db_error)?;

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
            append_kernel_event_tx(&tx, &outbox_event).map_err(map_db_error)?;
            if let Some(order_id) = input.order_id {
                sync_order_payment_status_tx(&tx, &order_id.to_string(), now)
                    .map_err(map_db_error)?;
            }

            results.push(Payment {
                id: PaymentId::from(id),
                payment_number,
                order_id: input.order_id,
                invoice_id: input.invoice_id,
                customer_id: input.customer_id,
                status: PaymentTransactionStatus::Pending,
                payment_method: input.payment_method,
                amount: input.amount,
                amount_captured: rust_decimal::Decimal::ZERO,
                currency,
                amount_refunded: rust_decimal::Decimal::ZERO,
                external_id: input.external_id,
                idempotency_key: input.idempotency_key,
                processor: input.processor,
                card_brand: input.card_brand,
                card_last4: input.card_last4,
                card_exp_month: input.card_exp_month,
                card_exp_year: input.card_exp_year,
                // Blockchain/Stablecoin fields
                blockchain_network: input.blockchain_network,
                stablecoin_type: input.stablecoin_type,
                from_wallet_address: input.from_wallet_address,
                to_wallet_address: input.to_wallet_address,
                tx_hash: None,
                block_number: None,
                confirmations: None,
                token_address: input.token_address,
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

        tx.commit().map_err(map_db_error)?;
        Ok(results)
    }

    fn update_batch(
        &self,
        updates: Vec<(PaymentId, UpdatePayment)>,
    ) -> Result<BatchResult<Payment>> {
        validate_batch_size(&updates)?;
        let mut result = BatchResult::with_capacity(updates.len());

        for (index, (id, input)) in updates.into_iter().enumerate() {
            match self.update(id, input) {
                Ok(payment) => result.record_success(payment),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    fn update_batch_atomic(
        &self,
        updates: Vec<(PaymentId, UpdatePayment)>,
    ) -> Result<Vec<Payment>> {
        validate_batch_size(&updates)?;
        if updates.is_empty() {
            return Ok(vec![]);
        }

        let mut conn = self.conn()?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;
        let mut results = Vec::with_capacity(updates.len());

        for (id, input) in updates {
            let now = chrono::Utc::now();

            // Get existing payment to merge with updates
            let payment: Payment = tx
                .query_row(
                    "SELECT * FROM payments WHERE id = ?",
                    [id.to_string()],
                    Self::row_to_payment,
                )
                .map_err(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => CommerceError::NotFound,
                    e => map_db_error(e),
                })?;

            // Same state-machine guard as the single-row `update`, inside the
            // batch's own transaction: one illegal status write aborts the whole
            // atomic batch rather than silently landing.
            let current = payment.status;
            let target = input.status.unwrap_or(current);
            if !payment_transition_allowed(current, target) {
                return Err(transition_conflict(current, target));
            }
            ensure_not_refund_by_status_flip(current, target)?;
            // Same order guards as the single-row `update` when the write
            // re-acquires a slice of the order total.
            if !is_capturing(current)
                && is_capturing(target)
                && let Some(order_id) = payment.order_id
            {
                check_order_capture_capacity_tx(
                    &tx,
                    &order_id.to_string(),
                    Some(&id.to_string()),
                    payment.amount,
                    payment.currency,
                )
                .map_err(map_db_error)?;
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
                Some(payment.paid_at.unwrap_or(now).to_rfc3339())
            } else {
                payment.paid_at.map(|dt| dt.to_rfc3339())
            };
            let sql = format!(
                "UPDATE payments SET status = ?, amount_captured = ?, paid_at = ?, external_id = ?, failure_reason = ?,
                 failure_code = ?, metadata = ?, updated_at = ? WHERE id = ? AND status IN ({})",
                statuses_allowing_transition_to(target)
            );
            let rows = tx
                .execute(
                    &sql,
                    params![
                        target.to_string(),
                        captured_after.to_string(),
                        paid_at_after,
                        input.external_id.or(payment.external_id),
                        input.failure_reason.or(payment.failure_reason),
                        input.failure_code.or(payment.failure_code),
                        input.metadata.or(payment.metadata),
                        now.to_rfc3339(),
                        id.to_string(),
                    ],
                )
                .map_err(map_db_error)?;
            if rows == 0 {
                return Err(transition_conflict(current, target));
            }
            if target == PaymentTransactionStatus::Cancelled {
                super::ledger_reversal::reverse_source(&tx, "payment", id.into(), now.date_naive())
                    .map_err(map_db_error)?;
            }
            if target == PaymentTransactionStatus::Completed {
                super::ledger_payment::payment(&tx, id.into()).map_err(map_db_error)?;
            }
            if let Some(disputed) = &chargeback {
                record_lost_chargeback_tx(&tx, disputed, now).map_err(map_db_error)?;
            }
            if current != target
                && let Some(order_id) = payment.order_id
            {
                sync_order_payment_status_tx(&tx, &order_id.to_string(), now)
                    .map_err(map_db_error)?;
            }

            // Fetch the updated payment
            let updated_payment = tx
                .query_row(
                    "SELECT * FROM payments WHERE id = ?",
                    [id.to_string()],
                    Self::row_to_payment,
                )
                .map_err(map_db_error)?;

            let id_str = id.to_string();
            record_outbox_fact(
                &tx,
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
            .map_err(map_db_error)?;

            results.push(updated_payment);
        }

        tx.commit().map_err(map_db_error)?;
        Ok(results)
    }

    fn delete_batch(&self, ids: Vec<PaymentId>) -> Result<BatchResult<Uuid>> {
        validate_batch_size(&ids)?;
        let mut result = BatchResult::with_capacity(ids.len());

        for (index, id) in ids.into_iter().enumerate() {
            let raw_id: Uuid = id.into();
            let id_str = id.to_string();
            let outcome = with_immediate_transaction(&self.pool, |tx| {
                let existing: Option<(Option<String>, String, String, String)> = tx
                    .query_row(
                        "SELECT order_id, status, amount, currency FROM payments WHERE id = ?",
                        [&id_str],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                    )
                    .optional()?;
                let Some((order_id, previous_status, amount, currency)) = existing else {
                    return Err(domain_err(CommerceError::NotFound));
                };
                tx.execute("DELETE FROM refunds WHERE payment_id = ?", [&id_str])?;
                let rows = tx.execute("DELETE FROM payments WHERE id = ?", [&id_str])?;
                if rows != 1 {
                    return Err(domain_err(CommerceError::DatabaseError(format!(
                        "payment {id} delete affected {rows} rows, expected 1"
                    ))));
                }
                record_outbox_fact(
                    tx,
                    RecordedFact {
                        event_type: "payment.deleted",
                        aggregate_type: "payment",
                        aggregate_id: &id_str,
                        payload: serde_json::json!({
                            "payment_id": id_str,
                            "order_id": order_id,
                            "previous_status": previous_status,
                            "amount": amount,
                            "currency": currency,
                        }),
                    },
                )?;
                Ok(())
            });
            match outcome {
                Ok(()) => result.record_success(raw_id),
                Err(e) => result.record_failure(index, Some(id_str), &e),
            }
        }

        Ok(result)
    }

    fn delete_batch_atomic(&self, ids: Vec<PaymentId>) -> Result<()> {
        validate_batch_size(&ids)?;
        if ids.is_empty() {
            return Ok(());
        }

        let mut conn = self.conn()?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;

        let raw_ids: Vec<Uuid> = ids.iter().map(|id| (*id).into()).collect();
        let placeholders = build_in_clause(ids.len());
        let params = uuid_params(&raw_ids);
        let params_refs = params_refs(&params);

        let existing_rows: Vec<(String, Option<String>, String, String, String)> = {
            let sql = format!(
                "SELECT id, order_id, status, amount, currency FROM payments WHERE id IN ({placeholders})"
            );
            let mut stmt = tx.prepare(&sql).map_err(map_db_error)?;
            stmt.query_map(params_refs.as_slice(), |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
            })
            .map_err(map_db_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_db_error)?
        };

        // Delete refunds associated with these payments first
        let sql = format!("DELETE FROM refunds WHERE payment_id IN ({placeholders})");
        tx.execute(&sql, params_refs.as_slice()).map_err(map_db_error)?;

        // Delete payments
        let sql = format!("DELETE FROM payments WHERE id IN ({placeholders})");
        let deleted = tx.execute(&sql, params_refs.as_slice()).map_err(map_db_error)?;
        if deleted != existing_rows.len() {
            return Err(CommerceError::DatabaseError(format!(
                "payment atomic batch delete affected {deleted} rows, expected {}",
                existing_rows.len()
            )));
        }

        for (id_str, order_id, previous_status, amount, currency) in existing_rows {
            record_outbox_fact(
                &tx,
                RecordedFact {
                    event_type: "payment.deleted",
                    aggregate_type: "payment",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "payment_id": id_str,
                        "order_id": order_id,
                        "previous_status": previous_status,
                        "amount": amount,
                        "currency": currency,
                    }),
                },
            )
            .map_err(map_db_error)?;
        }

        tx.commit().map_err(map_db_error)?;
        Ok(())
    }

    fn get_batch(&self, ids: Vec<PaymentId>) -> Result<Vec<Payment>> {
        validate_batch_size(&ids)?;
        if ids.is_empty() {
            return Ok(vec![]);
        }

        let conn = self.conn()?;
        let raw_ids: Vec<Uuid> = ids.iter().map(|id| (*id).into()).collect();
        let placeholders = build_in_clause(ids.len());
        let sql = format!("SELECT * FROM payments WHERE id IN ({placeholders})");

        let params = uuid_params(&raw_ids);
        let params_refs = params_refs(&params);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let payments = stmt
            .query_map(params_refs.as_slice(), Self::row_to_payment)
            .map_err(map_db_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_db_error)?;

        Ok(payments)
    }
}
