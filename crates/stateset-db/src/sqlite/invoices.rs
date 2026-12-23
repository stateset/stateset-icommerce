//! SQLite implementation of invoice repository

use super::parse_helpers::parse_decimal as parse_decimal_with_context;
use super::{
    build_in_clause, map_db_error, params_refs, parse_datetime_opt_row, parse_datetime_row,
    parse_decimal_opt_row, parse_decimal_row, parse_enum, parse_enum_row, parse_uuid_opt_row,
    parse_uuid_row, resolve_currency_with_conn, sum_decimal_query, uuid_params,
    with_immediate_transaction,
};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{OptionalExtension, Row, params};
use rust_decimal::{Decimal, RoundingStrategy};
use stateset_core::{
    BatchResult, CommerceError, CreateInvoice, CreateInvoiceItem, CustomerId, Invoice,
    InvoiceFilter, InvoiceId, InvoiceItem, InvoiceRepository, InvoiceStatus, OrderId, OrderItemId,
    ProductId, RecordInvoicePayment, Result, UpdateInvoice, generate_invoice_number,
    validate_batch_size,
};
use uuid::Uuid;

/// Round a money value to cents (2 dp, half away from zero).
///
/// The Postgres backend stores invoice money in `DECIMAL(12, 2)` columns, which
/// round on write; SQLite stores money as TEXT and would otherwise keep
/// sub-cent precision, so line totals, invoice totals, and balances could differ
/// between backends (and flip an invoice between `Paid` and `PartiallyPaid`).
/// Rounding here with the same half-away-from-zero strategy Postgres `NUMERIC`
/// uses keeps the two backends penny-identical.
fn money(amount: Decimal) -> Decimal {
    amount.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// Statuses that close a receivable for good.
///
/// No money may be recorded against them and no status flip may resurrect
/// them: an invoice flipped out of one of these reappears in AR aging,
/// statements and the collection reports with its full balance. This is the
/// same set the AR module guards its payment and credit-memo applications
/// with (see `sqlite/accounts_receivable.rs`), including the legacy
/// `cancelled` value that predates the `InvoiceStatus` enum and can still
/// exist in older rows.
const TERMINAL_STATUSES: [&str; 3] = ["voided", "cancelled", "written_off"];

/// SQL fragment listing the statuses an invoice may be voided or written off
/// from: everything that is neither terminal nor fully paid. Voiding or
/// writing off a `paid` invoice would erase receivable that has already been
/// collected and recognized, so `paid` is deliberately excluded — reverse the
/// payment first.
const OPEN_STATUS_SQL_LIST: &str =
    "('draft', 'sent', 'viewed', 'partially_paid', 'overdue', 'disputed')";

fn is_terminal(status: &str) -> bool {
    TERMINAL_STATUSES.contains(&status)
}

#[derive(Debug)]
pub struct SqliteInvoiceRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqliteInvoiceRepository {
    pub(super) fn record_payment_tx(
        tx: &rusqlite::Transaction<'_>,
        id: InvoiceId,
        payment: &RecordInvoicePayment,
    ) -> rusqlite::Result<Invoice> {
        if payment.payment_id.is_some_and(|id| id.is_nil()) {
            return Err(Self::to_rusqlite(CommerceError::ValidationError(
                "Payment ID cannot be nil".to_string(),
            )));
        }
        if payment.amount <= Decimal::ZERO {
            return Err(Self::to_rusqlite(CommerceError::ValidationError(
                "Invoice payment amount must be positive".to_string(),
            )));
        }

        let now = chrono::Utc::now();
        let id_str = id.to_string();

        // Recording a payment is a read-modify-write of `amount_paid`. Run it in
        // an IMMEDIATE transaction so concurrent payments on the same invoice are
        // serialized (each sees the prior payment's committed total) rather than
        // racing on a stale read and either losing a payment or failing with a
        // "table is locked" error — the same hardening the gift-card, store-credit
        // and refund paths use.
        //
        // The updated invoice is read back INSIDE the transaction and returned,
        // so there is no separate post-commit read that could fail with "table
        // is locked" *after* the payment already committed — which would surface
        // an error for a payment that actually landed and tempt the caller to
        // retry and double-pay. (`tx` deref-coerces to `&Connection`.)
        // Idempotency: `payment_id` used to be accepted and ignored, so a
        // retried payment (client timeout, queue redelivery) applied the
        // amount twice. The check and the ledger write below share this
        // transaction — exactly how GL auto-posting dedupes source
        // documents — so a concurrent retry cannot slip between them.
        // A missing key records a new receipt with an internally generated ID.
        if let Some(payment_id) = payment.payment_id {
            let already: Option<String> = tx
                .query_row(
                    "SELECT amount FROM invoice_direct_payments
                 WHERE invoice_id = ?1 AND payment_id = ?2",
                    params![&id_str, payment_id.to_string()],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(recorded) = already {
                let recorded = parse_decimal_row(&recorded, "invoice_direct_payment", "amount")?;
                if recorded != money(payment.amount) {
                    return Err(Self::to_rusqlite(CommerceError::ValidationError(
                        "Payment ID is already bound to a different amount".to_string(),
                    )));
                }
                // Return the invoice unchanged: the payment already landed.
                return Self::get_invoice_with_conn(tx, id)
                    .map_err(Self::to_rusqlite)?
                    .ok_or_else(|| Self::to_rusqlite(CommerceError::NotFound));
            }
        }

        let (status, total, amount_paid, direct_amount_paid): (String, String, String, String) = tx
            .query_row(
                "SELECT status, total, amount_paid, direct_amount_paid FROM invoices WHERE id = ?",
                [&id_str],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;

        // A closed receivable takes no more money: paying a voided,
        // cancelled or written-off invoice would reopen a balance the
        // ledger has already disposed of. Same guard (and same terminal
        // set) as the AR payment/credit-memo applications.
        if status == "draft" || is_terminal(&status) {
            return Err(Self::to_rusqlite(CommerceError::ValidationError(format!(
                "Cannot record a payment on invoice {id} with status {status}"
            ))));
        }

        let _total_dec = parse_decimal_row(&total, "invoice", "total")?;
        let amount_paid_dec = parse_decimal_row(&amount_paid, "invoice", "amount_paid")?;
        let direct_dec = parse_decimal_row(&direct_amount_paid, "invoice", "direct_amount_paid")?;

        let remaining: String =
            tx.query_row("SELECT balance_due FROM invoices WHERE id=?1", [id.to_string()], |r| {
                r.get(0)
            })?;
        let remaining = parse_decimal_row(&remaining, "invoice", "balance_due")?;
        if payment.amount > remaining {
            return Err(Self::to_rusqlite(CommerceError::ValidationError(format!(
                "Invoice payment amount ({}) exceeds invoice {id} balance due ({remaining})",
                payment.amount
            ))));
        }

        let new_amount_paid = money(amount_paid_dec + payment.amount);
        // A direct payment is not backed by an ar_payment_applications row,
        // so track it separately: the AR recalculation rebuilds amount_paid
        // as direct_amount_paid + application sums and would otherwise
        // erase this payment.
        let new_direct = money(direct_dec + payment.amount);
        let new_balance = money(remaining - payment.amount);

        let new_status = if new_balance <= Decimal::ZERO {
            InvoiceStatus::Paid
        } else {
            InvoiceStatus::PartiallyPaid
        };

        let paid_at = if new_status == InvoiceStatus::Paid { Some(now) } else { None };

        let updated = tx.execute(
            "UPDATE invoices SET amount_paid = ?, direct_amount_paid = ?, balance_due = ?,
             status = ?, paid_at = COALESCE(?, paid_at), updated_at = ? WHERE id = ?",
            params![
                new_amount_paid.to_string(),
                new_direct.to_string(),
                new_balance.to_string(),
                new_status.to_string(),
                paid_at.map(|d| d.to_rfc3339()),
                now.to_rfc3339(),
                &id_str,
            ],
        )?;
        if updated != 1 {
            return Err(Self::to_rusqlite(CommerceError::DatabaseError(format!(
                "Expected 1 invoice row updated recording payment, affected {updated}"
            ))));
        }

        // Record the idempotency key only once the payment has actually
        // been applied: a rejected payment must not burn the key, so the
        // caller can retry with a corrected amount.
        let payment_id = payment.payment_id.unwrap_or_else(Uuid::new_v4);
        let inserted = tx.execute(
            "INSERT INTO invoice_direct_payments
             (invoice_id, payment_id, amount, recorded_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                &id_str,
                payment_id.to_string(),
                money(payment.amount).to_string(),
                now.to_rfc3339(),
            ],
        )?;
        if inserted != 1 {
            return Err(Self::to_rusqlite(CommerceError::DatabaseError(format!(
                "Expected 1 invoice_direct_payments row inserted, affected {inserted}"
            ))));
        }

        super::accounts_receivable::SqliteAccountsReceivableRepository::recalculate_invoice_with_conn(tx, id).map_err(Self::to_rusqlite)?;
        let invoice = Self::get_invoice_with_conn(tx, id)
            .map_err(Self::to_rusqlite)?
            .ok_or_else(|| Self::to_rusqlite(CommerceError::NotFound))?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.payment_recorded",
                aggregate_type: "invoice",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "invoice_id": &id_str,
                    "invoice_number": &invoice.invoice_number,
                    "payment_id": payment_id.to_string(),
                    "amount": money(payment.amount).to_string(),
                    "amount_paid": invoice.amount_paid.to_string(),
                    "balance_due": invoice.balance_due.to_string(),
                    "status": invoice.status.to_string(),
                    "currency": invoice.currency.as_str(),
                }),
            },
        )?;
        Ok(invoice)
    }

    pub(super) fn dispute_tx(
        tx: &rusqlite::Transaction<'_>,
        id: InvoiceId,
    ) -> rusqlite::Result<Invoice> {
        // A paid invoice may legitimately be disputed (chargeback), so only
        // the terminal set is rejected: flipping a voided or written-off
        // invoice to `disputed` would resurrect its balance into AR aging,
        // which excludes only paid/voided/written_off.
        Self::guarded_status_change_tx(
            tx,
            id,
            InvoiceStatus::Disputed,
            "status NOT IN ('voided', 'cancelled', 'written_off')",
            None,
            "dispute",
        )
    }

    pub(super) fn void_tx(
        tx: &rusqlite::Transaction<'_>,
        id: InvoiceId,
    ) -> rusqlite::Result<Invoice> {
        // Voiding a *paid* invoice silently erases recognized receivable, and
        // re-voiding an already terminal invoice is a no-op that reads as
        // success; both are rejected.
        Self::guarded_status_change_tx(
            tx,
            id,
            InvoiceStatus::Voided,
            &format!("status IN {OPEN_STATUS_SQL_LIST}"),
            Some("voided_at"),
            "void",
        )
    }

    pub(super) fn send_tx(
        tx: &rusqlite::Transaction<'_>,
        id: InvoiceId,
    ) -> rusqlite::Result<Invoice> {
        // `send` was an unguarded status flip too: sending a voided or
        // written-off invoice pushed it back to `sent`, which puts its full
        // balance back into AR aging and the collection reports, and sending a
        // paid invoice discarded the `paid` status while leaving `paid_at` set.
        Self::guarded_status_change_tx(
            tx,
            id,
            InvoiceStatus::Sent,
            "status IN ('draft','sent','viewed')",
            Some("sent_at"),
            "send",
        )
    }

    pub(super) fn update_tx(
        tx: &rusqlite::Transaction<'_>,
        id: InvoiceId,
        input: &UpdateInvoice,
    ) -> Result<Invoice> {
        Self::require_draft(tx, id)?;
        let now = chrono::Utc::now();
        let invoice = tx
            .query_row(
                "SELECT * FROM invoices WHERE id = ?",
                [id.to_string()],
                Self::row_to_invoice,
            )
            .map_err(map_db_error)?;

        let id_str = id.to_string();
        let updated = tx
            .execute(
                "UPDATE invoices SET due_date = ?, payment_terms = ?, billing_name = ?, billing_email = ?,
                 billing_address = ?, billing_city = ?, billing_state = ?, billing_postal_code = ?,
                 billing_country = ?, discount_amount = ?, discount_percent = ?, tax_amount = ?,
                 tax_rate = ?, shipping_amount = ?, po_number = ?, notes = ?, terms = ?, footer = ?,
                 updated_at = ? WHERE id = ?",
                params![
                    input.due_date.map_or_else(|| invoice.due_date.to_rfc3339(), |d| d.to_rfc3339()),
                    input.payment_terms.clone().or(invoice.payment_terms),
                    input.billing_name.clone().or(invoice.billing_name),
                    input.billing_email.clone().or(invoice.billing_email),
                    input.billing_address.clone().or(invoice.billing_address),
                    input.billing_city.clone().or(invoice.billing_city),
                    input.billing_state.clone().or(invoice.billing_state),
                    input.billing_postal_code.clone().or(invoice.billing_postal_code),
                    input.billing_country.clone().or(invoice.billing_country),
                    input.discount_amount.unwrap_or(invoice.discount_amount).to_string(),
                    input.discount_percent.map(|d| d.to_string()).or(invoice.discount_percent.map(|d| d.to_string())),
                    input.tax_amount.unwrap_or(invoice.tax_amount).to_string(),
                    input.tax_rate.map(|d| d.to_string()).or(invoice.tax_rate.map(|d| d.to_string())),
                    input.shipping_amount.unwrap_or(invoice.shipping_amount).to_string(),
                    input.po_number.clone().or(invoice.po_number),
                    input.notes.clone().or(invoice.notes),
                    input.terms.clone().or(invoice.terms),
                    input.footer.clone().or(invoice.footer),
                    now.to_rfc3339(),
                    &id_str,
                ],
            )
            .map_err(map_db_error)?;
        if updated != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "Expected 1 invoice row updated, affected {updated}"
            )));
        }

        Self::recalculate_with_conn(tx, id)?;
        let invoice = Self::get_invoice_with_conn(tx, id)?.ok_or(CommerceError::NotFound)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.updated",
                aggregate_type: "invoice",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "invoice_id": &id_str,
                    "invoice_number": &invoice.invoice_number,
                    "status": invoice.status.to_string(),
                    "subtotal": invoice.subtotal.to_string(),
                    "discount_amount": invoice.discount_amount.to_string(),
                    "tax_amount": invoice.tax_amount.to_string(),
                    "shipping_amount": invoice.shipping_amount.to_string(),
                    "total": invoice.total.to_string(),
                    "balance_due": invoice.balance_due.to_string(),
                    "currency": invoice.currency.as_str(),
                }),
            },
        )
        .map_err(map_db_error)?;
        Ok(invoice)
    }

    pub(super) fn mark_viewed_tx(
        tx: &rusqlite::Transaction<'_>,
        id: InvoiceId,
    ) -> rusqlite::Result<Invoice> {
        let now = chrono::Utc::now();
        let now_str = now.to_rfc3339();
        let id_str = id.to_string();

        let updated = tx.execute(
            "UPDATE invoices SET status = CASE WHEN status = 'sent' THEN 'viewed' ELSE status END,
             viewed_at = COALESCE(viewed_at, ?), updated_at = ? WHERE id = ?",
            params![&now_str, &now_str, &id_str],
        )?;
        if updated != 1 {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM invoices WHERE id = ?)",
                [&id_str],
                |row| row.get(0),
            )?;
            return Err(Self::to_rusqlite(if exists {
                CommerceError::DatabaseError(format!(
                    "Expected 1 invoice row updated marking viewed, affected {updated}"
                ))
            } else {
                CommerceError::NotFound
            }));
        }

        let invoice = Self::get_invoice_with_conn(tx, id)
            .map_err(Self::to_rusqlite)?
            .ok_or_else(|| Self::to_rusqlite(CommerceError::NotFound))?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.viewed",
                aggregate_type: "invoice",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "invoice_id": &id_str,
                    "invoice_number": &invoice.invoice_number,
                    "status": invoice.status.to_string(),
                }),
            },
        )?;
        Ok(invoice)
    }

    pub(super) fn write_off_tx(
        tx: &rusqlite::Transaction<'_>,
        id: InvoiceId,
    ) -> Result<(Invoice, Decimal)> {
        let invoice = Self::get_invoice_with_conn(tx, id)?.ok_or(CommerceError::NotFound)?;
        if !crate::rules::invoices::open_for_write_off(invoice.status) {
            return Err(CommerceError::Conflict(format!(
                "Cannot write off invoice {} with status {}",
                invoice.id, invoice.status
            )));
        }
        let amount = invoice.balance_due;
        let input = stateset_core::CreateWriteOff {
            invoice_id: invoice.id.into(),
            amount,
            reason: stateset_core::WriteOffReason::Uncollectible,
            notes: Some("Invoice write-off".into()),
            approved_by: None,
        };
        super::accounts_receivable::SqliteAccountsReceivableRepository::create_write_off_tx(
            tx, &input,
        )
        .map_err(map_db_error)?;
        let updated = Self::get_invoice_with_conn(tx, id)?.ok_or(CommerceError::NotFound)?;
        Ok((updated, amount))
    }

    pub(super) fn add_item_tx(
        tx: &rusqlite::Transaction<'_>,
        invoice_id: InvoiceId,
        item: &CreateInvoiceItem,
    ) -> Result<InvoiceItem> {
        Self::require_draft(tx, invoice_id)?;
        let id = Uuid::new_v4();
        let now = chrono::Utc::now();
        let line_total = item.quantity * item.unit_price - item.discount_amount.unwrap_or_default()
            + item.tax_amount.unwrap_or_default();

        let inserted = tx
            .execute(
                "INSERT INTO invoice_items (id, invoice_id, order_item_id, product_id, sku, description,
                 quantity, unit_of_measure, unit_price, discount_amount, tax_amount, line_total,
                 sort_order, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id.to_string(),
                    invoice_id.to_string(),
                    item.order_item_id.map(|id| id.to_string()),
                    item.product_id.map(|id| id.to_string()),
                    &item.sku,
                    &item.description,
                    item.quantity.to_string(),
                    &item.unit_of_measure,
                    item.unit_price.to_string(),
                    item.discount_amount.unwrap_or_default().to_string(),
                    item.tax_amount.unwrap_or_default().to_string(),
                    line_total.to_string(),
                    item.sort_order.unwrap_or(0),
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            )
            .map_err(map_db_error)?;
        if inserted != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "Expected 1 invoice_item row inserted, affected {inserted}"
            )));
        }

        let mut stmt =
            tx.prepare("SELECT * FROM invoice_items WHERE id = ?").map_err(map_db_error)?;
        let created =
            stmt.query_row([id.to_string()], Self::row_to_invoice_item).map_err(map_db_error)?;
        drop(stmt);
        Self::recalculate_with_conn(tx, invoice_id)?;
        let invoice =
            Self::get_invoice_with_conn(tx, invoice_id)?.ok_or(CommerceError::NotFound)?;
        let invoice_id_str = invoice_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.item_added",
                aggregate_type: "invoice",
                aggregate_id: &invoice_id_str,
                payload: serde_json::json!({
                    "invoice_id": &invoice_id_str,
                    "item_id": created.id.to_string(),
                    "sku": &created.sku,
                    "quantity": created.quantity.to_string(),
                    "unit_price": created.unit_price.to_string(),
                    "line_total": created.line_total.to_string(),
                    "invoice_total": invoice.total.to_string(),
                    "balance_due": invoice.balance_due.to_string(),
                }),
            },
        )
        .map_err(map_db_error)?;
        Ok(created)
    }

    pub(super) fn update_item_tx(
        tx: &rusqlite::Transaction<'_>,
        item_id: Uuid,
        item: &CreateInvoiceItem,
    ) -> Result<InvoiceItem> {
        let invoice_id: String = tx
            .query_row(
                "SELECT invoice_id FROM invoice_items WHERE id=?1",
                [item_id.to_string()],
                |r| r.get(0),
            )
            .map_err(map_db_error)?;
        let invoice_id = invoice_id
            .parse::<InvoiceId>()
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Self::require_draft(tx, invoice_id)?;
        let now = chrono::Utc::now();
        let line_total = item.quantity * item.unit_price - item.discount_amount.unwrap_or_default()
            + item.tax_amount.unwrap_or_default();

        let updated = tx
            .execute(
                "UPDATE invoice_items SET sku = ?, description = ?, quantity = ?, unit_of_measure = ?,
                 unit_price = ?, discount_amount = ?, tax_amount = ?, line_total = ?, sort_order = ?,
                 updated_at = ? WHERE id = ?",
                params![
                    &item.sku,
                    &item.description,
                    item.quantity.to_string(),
                    &item.unit_of_measure,
                    item.unit_price.to_string(),
                    item.discount_amount.unwrap_or_default().to_string(),
                    item.tax_amount.unwrap_or_default().to_string(),
                    line_total.to_string(),
                    item.sort_order.unwrap_or(0),
                    now.to_rfc3339(),
                    item_id.to_string(),
                ],
            )
            .map_err(map_db_error)?;
        if updated != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "Expected 1 invoice_item row updated, affected {updated}"
            )));
        }

        let mut stmt =
            tx.prepare("SELECT * FROM invoice_items WHERE id = ?").map_err(map_db_error)?;
        let updated_item = stmt
            .query_row([item_id.to_string()], Self::row_to_invoice_item)
            .map_err(map_db_error)?;
        drop(stmt);
        Self::recalculate_with_conn(tx, invoice_id)?;
        let invoice =
            Self::get_invoice_with_conn(tx, invoice_id)?.ok_or(CommerceError::NotFound)?;
        let invoice_id_str = invoice_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.item_updated",
                aggregate_type: "invoice",
                aggregate_id: &invoice_id_str,
                payload: serde_json::json!({
                    "invoice_id": &invoice_id_str,
                    "item_id": updated_item.id.to_string(),
                    "sku": &updated_item.sku,
                    "quantity": updated_item.quantity.to_string(),
                    "unit_price": updated_item.unit_price.to_string(),
                    "line_total": updated_item.line_total.to_string(),
                    "invoice_total": invoice.total.to_string(),
                    "balance_due": invoice.balance_due.to_string(),
                }),
            },
        )
        .map_err(map_db_error)?;
        Ok(updated_item)
    }

    pub(super) fn remove_item_tx(
        tx: &rusqlite::Transaction<'_>,
        item_id: Uuid,
    ) -> Result<InvoiceId> {
        let invoice_id: String = tx
            .query_row(
                "SELECT invoice_id FROM invoice_items WHERE id=?1",
                [item_id.to_string()],
                |r| r.get(0),
            )
            .map_err(map_db_error)?;
        let invoice_id = invoice_id
            .parse::<InvoiceId>()
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Self::require_draft(tx, invoice_id)?;
        let deleted = tx
            .execute("DELETE FROM invoice_items WHERE id = ?", [item_id.to_string()])
            .map_err(map_db_error)?;
        if deleted != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "Expected 1 invoice_item row deleted, affected {deleted}"
            )));
        }
        Self::recalculate_with_conn(tx, invoice_id)?;
        let invoice =
            Self::get_invoice_with_conn(tx, invoice_id)?.ok_or(CommerceError::NotFound)?;
        let invoice_id_str = invoice_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.item_removed",
                aggregate_type: "invoice",
                aggregate_id: &invoice_id_str,
                payload: serde_json::json!({
                    "invoice_id": &invoice_id_str,
                    "item_id": item_id.to_string(),
                    "invoice_total": invoice.total.to_string(),
                    "balance_due": invoice.balance_due.to_string(),
                }),
            },
        )
        .map_err(map_db_error)?;
        Ok(invoice_id)
    }

    pub(super) fn recalculate_tx(tx: &rusqlite::Transaction<'_>, id: InvoiceId) -> Result<Invoice> {
        Self::recalculate_with_conn(tx, id)?;
        Self::get_invoice_with_conn(tx, id)?.ok_or(CommerceError::NotFound)
    }

    pub(super) fn create_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreateInvoice,
    ) -> Result<Invoice> {
        let id = InvoiceId::new();
        let now = chrono::Utc::now();
        let invoice_number = generate_invoice_number();
        let invoice_date = input.invoice_date.unwrap_or(now);
        let due_date = input.due_date.unwrap_or_else(|| {
            invoice_date + chrono::Duration::days(i64::from(input.days_until_due.unwrap_or(30)))
        });
        let currency = resolve_currency_with_conn(input.currency, tx)?;

        let id_str = id.to_string();
        let inserted = tx
            .execute(
                "INSERT INTO invoices (id, invoice_number, customer_id, order_id, status, invoice_type,
                 invoice_date, due_date, payment_terms, currency, billing_name, billing_email,
                 billing_address, billing_city, billing_state, billing_postal_code, billing_country,
                 subtotal, discount_amount, discount_percent, tax_amount, tax_rate, shipping_amount,
                 total, amount_paid, balance_due, po_number, notes, terms, footer, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    &id_str,
                    &invoice_number,
                    input.customer_id.to_string(),
                    input.order_id.map(|id| id.to_string()),
                    InvoiceStatus::Draft.to_string(),
                    input.invoice_type.unwrap_or_default().to_string(),
                    invoice_date.to_rfc3339(),
                    due_date.to_rfc3339(),
                    input.payment_terms,
                    currency,
                    input.billing_name,
                    input.billing_email,
                    input.billing_address,
                    input.billing_city,
                    input.billing_state,
                    input.billing_postal_code,
                    input.billing_country,
                    "0",
                    money(input.discount_amount.unwrap_or_default()).to_string(),
                    input.discount_percent.map(|d| d.to_string()),
                    money(input.tax_amount.unwrap_or_default()).to_string(),
                    input.tax_rate.map(|d| d.to_string()),
                    money(input.shipping_amount.unwrap_or_default()).to_string(),
                    "0",
                    "0",
                    "0",
                    input.po_number,
                    input.notes,
                    input.terms,
                    input.footer,
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            )
            .map_err(map_db_error)?;
        if inserted != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "Expected 1 invoice row inserted, affected {inserted}"
            )));
        }

        // Add items
        for (i, item) in input.items.iter().enumerate() {
            let item_id = Uuid::new_v4();
            let mut item_with_order = item.clone();
            if item_with_order.sort_order.is_none() {
                item_with_order.sort_order = Some(i as i32);
            }

            let line_total = money(
                item_with_order.quantity * item_with_order.unit_price
                    - item_with_order.discount_amount.unwrap_or_default()
                    + item_with_order.tax_amount.unwrap_or_default(),
            );

            let line_inserted = tx
                .execute(
                    "INSERT INTO invoice_items (id, invoice_id, order_item_id, product_id, sku, description,
                     quantity, unit_of_measure, unit_price, discount_amount, tax_amount, line_total,
                     sort_order, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![
                        item_id.to_string(),
                        &id_str,
                        item_with_order.order_item_id.map(|id| id.to_string()),
                        item_with_order.product_id.map(|id| id.to_string()),
                        item_with_order.sku,
                        item_with_order.description,
                        item_with_order.quantity.to_string(),
                        item_with_order.unit_of_measure,
                        item_with_order.unit_price.to_string(),
                        money(item_with_order.discount_amount.unwrap_or_default()).to_string(),
                        money(item_with_order.tax_amount.unwrap_or_default()).to_string(),
                        line_total.to_string(),
                        item_with_order.sort_order.unwrap_or(0),
                        now.to_rfc3339(),
                        now.to_rfc3339(),
                    ],
                )
                .map_err(map_db_error)?;
            if line_inserted != 1 {
                return Err(CommerceError::DatabaseError(format!(
                    "Expected 1 invoice_item row inserted, affected {line_inserted}"
                )));
            }
        }

        // Recalculate totals
        Self::recalculate_with_conn(tx, id)?;
        let invoice = Self::get_invoice_with_conn(tx, id)?.ok_or(CommerceError::NotFound)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.created",
                aggregate_type: "invoice",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "invoice_id": &id_str,
                    "invoice_number": &invoice.invoice_number,
                    "customer_id": invoice.customer_id.to_string(),
                    "order_id": invoice.order_id.map(|oid| oid.to_string()),
                    "status": invoice.status.to_string(),
                    "total": invoice.total.to_string(),
                    "balance_due": invoice.balance_due.to_string(),
                    "currency": invoice.currency.as_str(),
                    "item_count": invoice.items.len(),
                }),
            },
        )
        .map_err(map_db_error)?;

        Ok(invoice)
    }

    fn require_draft(conn: &rusqlite::Connection, id: InvoiceId) -> Result<()> {
        let status: String = conn
            .query_row("SELECT status FROM invoices WHERE id=?1", [id.to_string()], |r| r.get(0))
            .map_err(map_db_error)?;
        if status != "draft" {
            return Err(CommerceError::Conflict(
                "Only draft invoices can be edited; use a credit memo after issue".into(),
            ));
        }
        Ok(())
    }

    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn conn(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))
    }

    /// Wrap a `CommerceError` for propagation out of a rusqlite transaction
    /// closure; `map_db_error` unwraps it again on the way out.
    fn to_rusqlite(e: CommerceError) -> rusqlite::Error {
        rusqlite::Error::ToSqlConversionFailure(Box::new(e))
    }

    /// Read an invoice's current status on the caller's own connection.
    ///
    /// A missing invoice surfaces as `QueryReturnedNoRows`, which
    /// `map_db_error` turns into [`CommerceError::NotFound`].
    fn status_with_conn(conn: &rusqlite::Connection, id: InvoiceId) -> rusqlite::Result<String> {
        conn.query_row("SELECT status FROM invoices WHERE id = ?", [id.to_string()], |row| {
            row.get(0)
        })
    }

    /// Flip an invoice's status under a guard, inside one IMMEDIATE transaction.
    ///
    /// An unguarded status UPDATE is a money bug: it can void a fully paid
    /// invoice (erasing recognized receivable) or flip a voided/written-off
    /// invoice back into an open state (resurrecting its balance into AR aging
    /// and statements). `guard_sql` is the status predicate the transition is
    /// allowed to start from; the UPDATE repeats it so the check and the write
    /// cannot be separated by a concurrent writer, and 0 affected rows is
    /// reported as a [`CommerceError::Conflict`] naming the blocking status —
    /// the same shape as the AR write-off guard.
    fn guarded_status_change_tx(
        tx: &rusqlite::Transaction<'_>,
        id: InvoiceId,
        new_status: InvoiceStatus,
        guard_sql: &str,
        timestamp_column: Option<&str>,
        action: &str,
    ) -> rusqlite::Result<Invoice> {
        let id_str = id.to_string();
        let now = chrono::Utc::now();
        let sql = timestamp_column.map_or_else(
            || {
                format!(
                    "UPDATE invoices SET status = ?1, updated_at = ?2
                     WHERE id = ?3 AND {guard_sql}"
                )
            },
            |column| {
                let value = if column == "sent_at" { "COALESCE(sent_at, ?2)" } else { "?2" };
                format!(
                    "UPDATE invoices SET status = ?1, {column} = {value}, updated_at = ?2
                     WHERE id = ?3 AND {guard_sql}"
                )
            },
        );

        // Read the status first so the rejection can name it; the UPDATE
        // below re-checks it, so this read is for the message only.
        let current = Self::status_with_conn(tx, id)?;
        let rows = tx.execute(&sql, params![new_status.to_string(), now.to_rfc3339(), &id_str])?;
        if rows == 0 {
            return Err(Self::to_rusqlite(CommerceError::Conflict(format!(
                "Cannot {action} invoice {id} with status {current}"
            ))));
        }

        if new_status == InvoiceStatus::Sent {
            super::credit_control::check_invoice(tx, id.into())?;
        }
        if new_status == InvoiceStatus::Voided {
            let (total, balance) = tx.query_row(
                "SELECT total,balance_due FROM invoices WHERE id=?1",
                rusqlite::params![(id).to_string()],
                |r| {
                    Ok((
                        super::parse_decimal_row(&r.get::<_, String>(0)?, "stock", "quantity")?,
                        super::parse_decimal_row(&r.get::<_, String>(1)?, "stock", "quantity")?,
                    ))
                },
            )?;
            if total != balance {
                return Err(Self::to_rusqlite(CommerceError::Conflict(
                    "Reverse settlements before voiding an invoice".into(),
                )));
            }

            let credits: i64 = tx.query_row("SELECT COUNT(*) FROM ar_credit_memos WHERE original_invoice_id = ?1 AND status != 'voided'", [&id_str], |r| r.get(0))?;
            if credits > 0 {
                return Err(Self::to_rusqlite(CommerceError::Conflict(
                    "Void the invoice's credit memos before voiding the invoice".into(),
                )));
            }
            super::ledger_reversal::reverse_source(tx, "invoice", id.into(), now.date_naive())?;
        }
        let invoice = Self::get_invoice_with_conn(tx, id)
            .map_err(Self::to_rusqlite)?
            .ok_or_else(|| Self::to_rusqlite(CommerceError::NotFound))?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.status_changed",
                aggregate_type: "invoice",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "invoice_id": &id_str,
                    "invoice_number": &invoice.invoice_number,
                    "previous_status": &current,
                    "status": invoice.status.to_string(),
                    "total": invoice.total.to_string(),
                    "balance_due": invoice.balance_due.to_string(),
                    "currency": invoice.currency.as_str(),
                }),
            },
        )?;
        Ok(invoice)
    }

    fn row_to_invoice(row: &Row<'_>) -> rusqlite::Result<Invoice> {
        Ok(Invoice {
            id: InvoiceId::from(parse_uuid_row(&row.get::<_, String>("id")?, "invoice", "id")?),
            invoice_number: row.get("invoice_number")?,
            customer_id: CustomerId::from(parse_uuid_row(
                &row.get::<_, String>("customer_id")?,
                "invoice",
                "customer_id",
            )?),
            order_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("order_id")?,
                "invoice",
                "order_id",
            )?
            .map(OrderId::from),
            status: parse_enum_row(&row.get::<_, String>("status")?, "invoice", "status")?,
            invoice_type: parse_enum_row(
                &row.get::<_, String>("invoice_type")?,
                "invoice",
                "invoice_type",
            )?,
            invoice_date: parse_datetime_row(
                &row.get::<_, String>("invoice_date")?,
                "invoice",
                "invoice_date",
            )?,
            due_date: parse_datetime_row(
                &row.get::<_, String>("due_date")?,
                "invoice",
                "due_date",
            )?,
            payment_terms: row.get("payment_terms")?,
            currency: row.get("currency")?,
            billing_name: row.get("billing_name")?,
            billing_email: row.get("billing_email")?,
            billing_address: row.get("billing_address")?,
            billing_city: row.get("billing_city")?,
            billing_state: row.get("billing_state")?,
            billing_postal_code: row.get("billing_postal_code")?,
            billing_country: row.get("billing_country")?,
            subtotal: parse_decimal_row(&row.get::<_, String>("subtotal")?, "invoice", "subtotal")?,
            discount_amount: parse_decimal_row(
                &row.get::<_, String>("discount_amount")?,
                "invoice",
                "discount_amount",
            )?,
            discount_percent: parse_decimal_opt_row(
                row.get::<_, Option<String>>("discount_percent")?,
                "invoice",
                "discount_percent",
            )?,
            tax_amount: parse_decimal_row(
                &row.get::<_, String>("tax_amount")?,
                "invoice",
                "tax_amount",
            )?,
            tax_rate: parse_decimal_opt_row(
                row.get::<_, Option<String>>("tax_rate")?,
                "invoice",
                "tax_rate",
            )?,
            shipping_amount: parse_decimal_row(
                &row.get::<_, String>("shipping_amount")?,
                "invoice",
                "shipping_amount",
            )?,
            total: parse_decimal_row(&row.get::<_, String>("total")?, "invoice", "total")?,
            amount_paid: parse_decimal_row(
                &row.get::<_, String>("amount_paid")?,
                "invoice",
                "amount_paid",
            )?,
            balance_due: parse_decimal_row(
                &row.get::<_, String>("balance_due")?,
                "invoice",
                "balance_due",
            )?,
            po_number: row.get("po_number")?,
            notes: row.get("notes")?,
            terms: row.get("terms")?,
            footer: row.get("footer")?,
            sent_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("sent_at")?,
                "invoice",
                "sent_at",
            )?,
            viewed_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("viewed_at")?,
                "invoice",
                "viewed_at",
            )?,
            paid_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("paid_at")?,
                "invoice",
                "paid_at",
            )?,
            voided_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("voided_at")?,
                "invoice",
                "voided_at",
            )?,
            items: Vec::new(),
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "invoice",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "invoice",
                "updated_at",
            )?,
        })
    }

    fn row_to_invoice_item(row: &Row<'_>) -> rusqlite::Result<InvoiceItem> {
        Ok(InvoiceItem {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "invoice_item", "id")?,
            invoice_id: InvoiceId::from(parse_uuid_row(
                &row.get::<_, String>("invoice_id")?,
                "invoice_item",
                "invoice_id",
            )?),
            order_item_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("order_item_id")?,
                "invoice_item",
                "order_item_id",
            )?
            .map(OrderItemId::from),
            product_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("product_id")?,
                "invoice_item",
                "product_id",
            )?
            .map(ProductId::from),
            sku: row.get("sku")?,
            description: row.get("description")?,
            quantity: parse_decimal_row(
                &row.get::<_, String>("quantity")?,
                "invoice_item",
                "quantity",
            )?,
            unit_of_measure: row.get("unit_of_measure")?,
            unit_price: parse_decimal_row(
                &row.get::<_, String>("unit_price")?,
                "invoice_item",
                "unit_price",
            )?,
            discount_amount: parse_decimal_row(
                &row.get::<_, String>("discount_amount")?,
                "invoice_item",
                "discount_amount",
            )?,
            tax_amount: parse_decimal_row(
                &row.get::<_, String>("tax_amount")?,
                "invoice_item",
                "tax_amount",
            )?,
            line_total: parse_decimal_row(
                &row.get::<_, String>("line_total")?,
                "invoice_item",
                "line_total",
            )?,
            sort_order: row.get("sort_order")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "invoice_item",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "invoice_item",
                "updated_at",
            )?,
        })
    }

    fn get_invoice_items_with_conn(
        conn: &rusqlite::Connection,
        invoice_id: InvoiceId,
    ) -> Result<Vec<InvoiceItem>> {
        let mut stmt = conn
            .prepare("SELECT * FROM invoice_items WHERE invoice_id = ? ORDER BY sort_order")
            .map_err(map_db_error)?;
        let rows = stmt
            .query_map([invoice_id.to_string()], Self::row_to_invoice_item)
            .map_err(map_db_error)?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(map_db_error)?);
        }
        Ok(items)
    }

    fn get_invoice_items_batch(
        conn: &rusqlite::Connection,
        ids: &[InvoiceId],
    ) -> Result<std::collections::HashMap<String, Vec<InvoiceItem>>> {
        let mut map: std::collections::HashMap<String, Vec<InvoiceItem>> =
            std::collections::HashMap::with_capacity(ids.len());
        let id_strs: Vec<String> = ids.iter().map(ToString::to_string).collect();
        for chunk in id_strs.chunks(500) {
            let placeholders = build_in_clause(chunk.len());
            let sql = format!(
                "SELECT * FROM invoice_items WHERE invoice_id IN ({placeholders}) ORDER BY sort_order"
            );
            let param_refs: Vec<&dyn rusqlite::ToSql> =
                chunk.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
            let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
            let rows = stmt
                .query_map(param_refs.as_slice(), |row| {
                    let parent: String = row.get("invoice_id")?;
                    Ok((parent, Self::row_to_invoice_item(row)?))
                })
                .map_err(map_db_error)?;
            for row in rows {
                let (parent, item) = row.map_err(map_db_error)?;
                map.entry(parent).or_default().push(item);
            }
        }
        Ok(map)
    }

    fn get_invoice_with_conn(
        conn: &rusqlite::Connection,
        id: InvoiceId,
    ) -> Result<Option<Invoice>> {
        let result = conn.query_row(
            "SELECT * FROM invoices WHERE id = ?",
            [id.to_string()],
            Self::row_to_invoice,
        );

        match result {
            Ok(mut invoice) => {
                invoice.items = Self::get_invoice_items_with_conn(conn, id)?;
                Ok(Some(invoice))
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn recalculate_with_conn(conn: &rusqlite::Connection, id: InvoiceId) -> Result<()> {
        Self::require_draft(conn, id)?;
        // Calculate subtotal from items
        let invoice_id_param = id.to_string();
        let invoice_params: [&dyn rusqlite::ToSql; 1] = [&invoice_id_param];
        let subtotal = sum_decimal_query(
            conn,
            "SELECT line_total FROM invoice_items WHERE invoice_id = ?",
            &invoice_params,
            "invoice_item",
            "line_total",
        )?;

        let (discount_amount, tax_amount, shipping_amount, amount_paid): (String, String, String, String) = conn
            .query_row(
                "SELECT discount_amount, tax_amount, shipping_amount, amount_paid FROM invoices WHERE id = ?",
                [id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .map_err(map_db_error)?;

        let subtotal = money(subtotal);
        let total = money(
            subtotal - parse_decimal_with_context(&discount_amount, "invoice", "discount_amount")?
                + parse_decimal_with_context(&tax_amount, "invoice", "tax_amount")?
                + parse_decimal_with_context(&shipping_amount, "invoice", "shipping_amount")?,
        );
        let balance_due =
            money(total - parse_decimal_with_context(&amount_paid, "invoice", "amount_paid")?);

        conn.execute(
            "UPDATE invoices SET subtotal = ?, total = ?, balance_due = ?, updated_at = ? WHERE id = ?",
            params![
                subtotal.to_string(),
                total.to_string(),
                balance_due.to_string(),
                chrono::Utc::now().to_rfc3339(),
                id.to_string()
            ],
        )
        .map_err(map_db_error)?;

        Ok(())
    }

    fn get_invoice_items(&self, invoice_id: InvoiceId) -> Result<Vec<InvoiceItem>> {
        let conn = self.conn()?;
        Self::get_invoice_items_with_conn(&conn, invoice_id)
    }
}

/// The money thresholds of an [`InvoiceFilter`]. The money columns are TEXT,
/// which SQLite cannot compare numerically without a lossy `CAST`, so these
/// are checked on the parsed `Decimal`s.
#[must_use = "a money threshold that is not applied returns invoices outside it"]
struct InvoiceMoneyBounds {
    total: super::DecimalBounds,
    balance_due: super::DecimalBounds,
}

impl InvoiceMoneyBounds {
    const fn is_set(&self) -> bool {
        self.total.is_set() || self.balance_due.is_set()
    }

    fn contains(&self, total: Decimal, balance_due: Decimal) -> bool {
        self.total.contains(total) && self.balance_due.contains(balance_due)
    }
}

/// Append the SQL predicates of an [`InvoiceFilter`]. `list` and `count` both
/// build their query from this, so a filtered count always describes the
/// filtered list. Returns the money thresholds, which SQL cannot apply.
fn push_invoice_filters(
    sql: &mut String,
    params: &mut Vec<Box<dyn rusqlite::ToSql>>,
    filter: &InvoiceFilter,
) -> InvoiceMoneyBounds {
    if let Some(customer_id) = &filter.customer_id {
        sql.push_str(" AND customer_id = ?");
        params.push(Box::new(customer_id.to_string()));
    }
    if let Some(order_id) = &filter.order_id {
        sql.push_str(" AND order_id = ?");
        params.push(Box::new(order_id.to_string()));
    }
    if let Some(status) = &filter.status {
        sql.push_str(" AND status = ?");
        params.push(Box::new(status.to_string()));
    }
    if let Some(invoice_type) = &filter.invoice_type {
        sql.push_str(" AND invoice_type = ?");
        params.push(Box::new(invoice_type.to_string()));
    }
    if filter.overdue_only.unwrap_or(false) {
        sql.push_str(" AND due_date < datetime('now') AND status NOT IN ('paid', 'voided')");
    }
    if let Some(from_date) = &filter.from_date {
        sql.push_str(" AND invoice_date >= ?");
        params.push(Box::new(from_date.to_rfc3339()));
    }
    if let Some(to_date) = &filter.to_date {
        sql.push_str(" AND invoice_date <= ?");
        params.push(Box::new(to_date.to_rfc3339()));
    }
    if let Some(due_from) = &filter.due_from {
        sql.push_str(" AND due_date >= ?");
        params.push(Box::new(due_from.to_rfc3339()));
    }
    if let Some(due_to) = &filter.due_to {
        sql.push_str(" AND due_date <= ?");
        params.push(Box::new(due_to.to_rfc3339()));
    }
    if let Some(invoice_number) = &filter.invoice_number {
        // Case-insensitive substring match, mirroring Postgres `ILIKE '%..%'`
        // (SQLite `LIKE` is case-insensitive for ASCII by default).
        sql.push_str(" AND invoice_number LIKE ?");
        params.push(Box::new(format!("%{invoice_number}%")));
    }
    InvoiceMoneyBounds {
        total: super::DecimalBounds::new(filter.min_total, filter.max_total),
        balance_due: super::DecimalBounds::new(filter.min_balance, None),
    }
}

impl InvoiceRepository for SqliteInvoiceRepository {
    fn create(&self, input: CreateInvoice) -> Result<Invoice> {
        with_immediate_transaction(&self.pool, |tx| {
            Self::create_tx(tx, &input).map_err(Self::to_rusqlite)
        })
    }

    fn get(&self, id: InvoiceId) -> Result<Option<Invoice>> {
        let conn = self.conn()?;
        Self::get_invoice_with_conn(&conn, id)
    }

    fn get_by_number(&self, invoice_number: &str) -> Result<Option<Invoice>> {
        let conn = self.conn()?;
        let result = conn.query_row(
            "SELECT * FROM invoices WHERE invoice_number = ?",
            [invoice_number],
            Self::row_to_invoice,
        );

        match result {
            Ok(mut invoice) => {
                invoice.items = Self::get_invoice_items_with_conn(&conn, invoice.id)?;
                Ok(Some(invoice))
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn update(&self, id: InvoiceId, input: UpdateInvoice) -> Result<Invoice> {
        with_immediate_transaction(&self.pool, |tx| {
            Self::update_tx(tx, id, &input).map_err(Self::to_rusqlite)
        })
    }

    fn list(&self, filter: InvoiceFilter) -> Result<Vec<Invoice>> {
        let conn = self.conn()?;

        let mut sql = "SELECT * FROM invoices WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        let money = push_invoice_filters(&mut sql, &mut params_vec, &filter);

        sql.push_str(" ORDER BY invoice_date DESC");

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let rows =
            stmt.query_map(params_refs.as_slice(), Self::row_to_invoice).map_err(map_db_error)?;

        // The money thresholds compare TEXT money columns, which SQLite cannot
        // compare numerically without a lossy `CAST(... AS REAL)`. Filter them
        // exactly in Rust (the fields are already parsed to `Decimal`), before
        // pagination — matching the Postgres order (WHERE then LIMIT/OFFSET).
        let mut matched: Vec<Invoice> = Vec::new();
        for row in rows {
            let invoice = row.map_err(map_db_error)?;
            if money.contains(invoice.total, invoice.balance_due) {
                matched.push(invoice);
            }
        }

        let offset = filter.offset.unwrap_or(0) as usize;
        let mut page = if offset >= matched.len() { Vec::new() } else { matched.split_off(offset) };
        if let Some(limit) = filter.limit {
            page.truncate(limit as usize);
        }

        // Load items only for the rows actually returned, in one batched query.
        let ids: Vec<InvoiceId> = page.iter().map(|i| i.id).collect();
        let mut items_by_id = Self::get_invoice_items_batch(&conn, &ids)?;
        for invoice in &mut page {
            invoice.items = items_by_id.remove(&invoice.id.to_string()).unwrap_or_default();
        }
        Ok(page)
    }

    fn for_customer(&self, customer_id: CustomerId) -> Result<Vec<Invoice>> {
        self.list(InvoiceFilter { customer_id: Some(customer_id), ..Default::default() })
    }

    fn for_order(&self, order_id: OrderId) -> Result<Vec<Invoice>> {
        self.list(InvoiceFilter { order_id: Some(order_id), ..Default::default() })
    }

    fn delete(&self, id: InvoiceId) -> Result<()> {
        let mut conn = self.conn()?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;

        let status: String = tx
            .query_row("SELECT status FROM invoices WHERE id = ?", [id.to_string()], |row| {
                row.get(0)
            })
            .map_err(map_db_error)?;

        if parse_enum::<InvoiceStatus>(&status, "invoice", "status")? != InvoiceStatus::Draft {
            // A non-draft invoice is a state conflict, not a malformed
            // request — and the Postgres twin has always said Conflict.
            return Err(CommerceError::Conflict("Can only delete draft invoices".to_string()));
        }

        let id_str = id.to_string();
        tx.execute("DELETE FROM invoice_items WHERE invoice_id = ?", [&id_str])
            .map_err(map_db_error)?;
        let deleted =
            tx.execute("DELETE FROM invoices WHERE id = ?", [&id_str]).map_err(map_db_error)?;
        if deleted != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "Expected 1 invoice row deleted, affected {deleted}"
            )));
        }
        super::kernel_outbox::record_outbox_fact(
            &tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.deleted",
                aggregate_type: "invoice",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "invoice_id": &id_str,
                }),
            },
        )
        .map_err(map_db_error)?;
        tx.commit().map_err(map_db_error)?;
        Ok(())
    }

    fn send(&self, id: InvoiceId) -> Result<Invoice> {
        with_immediate_transaction(&self.pool, |tx| Self::send_tx(tx, id))
    }

    fn mark_viewed(&self, id: InvoiceId) -> Result<Invoice> {
        with_immediate_transaction(&self.pool, |tx| Self::mark_viewed_tx(tx, id))
    }

    fn record_payment(&self, id: InvoiceId, payment: RecordInvoicePayment) -> Result<Invoice> {
        with_immediate_transaction(&self.pool, |tx| Self::record_payment_tx(tx, id, &payment))
    }

    fn void(&self, id: InvoiceId) -> Result<Invoice> {
        with_immediate_transaction(&self.pool, |tx| Self::void_tx(tx, id))
    }

    fn write_off(&self, id: InvoiceId) -> Result<Invoice> {
        with_immediate_transaction(&self.pool, |tx| {
            Self::write_off_tx(tx, id).map(|(invoice, _)| invoice).map_err(Self::to_rusqlite)
        })
    }

    fn dispute(&self, id: InvoiceId) -> Result<Invoice> {
        with_immediate_transaction(&self.pool, |tx| Self::dispute_tx(tx, id))
    }

    fn add_item(&self, invoice_id: InvoiceId, item: CreateInvoiceItem) -> Result<InvoiceItem> {
        with_immediate_transaction(&self.pool, |tx| {
            Self::add_item_tx(tx, invoice_id, &item).map_err(Self::to_rusqlite)
        })
    }

    fn update_item(&self, item_id: Uuid, item: CreateInvoiceItem) -> Result<InvoiceItem> {
        with_immediate_transaction(&self.pool, |tx| {
            Self::update_item_tx(tx, item_id, &item).map_err(Self::to_rusqlite)
        })
    }

    fn remove_item(&self, item_id: Uuid) -> Result<()> {
        with_immediate_transaction(&self.pool, |tx| {
            Self::remove_item_tx(tx, item_id).map(|_| ()).map_err(Self::to_rusqlite)
        })
    }

    fn get_items(&self, invoice_id: InvoiceId) -> Result<Vec<InvoiceItem>> {
        self.get_invoice_items(invoice_id)
    }

    fn recalculate(&self, id: InvoiceId) -> Result<Invoice> {
        with_immediate_transaction(&self.pool, |tx| {
            Self::recalculate_tx(tx, id).map_err(Self::to_rusqlite)
        })
    }

    fn get_overdue(&self) -> Result<Vec<Invoice>> {
        self.list(InvoiceFilter { overdue_only: Some(true), ..Default::default() })
    }

    fn count(&self, filter: InvoiceFilter) -> Result<u64> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut predicates = String::new();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        let money = push_invoice_filters(&mut predicates, &mut params_vec, &filter);
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();

        if !money.is_set() {
            let sql = format!("SELECT COUNT(*) FROM invoices WHERE 1=1{predicates}");
            let count: i64 = conn
                .query_row(&sql, params_refs.as_slice(), |row| row.get(0))
                .map_err(map_db_error)?;
            return Ok(count as u64);
        }

        // Count the rows `list` would return: the money columns are TEXT, so
        // the thresholds are checked on the parsed `Decimal`s.
        let sql = format!("SELECT total, balance_due FROM invoices WHERE 1=1{predicates}");
        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let rows = stmt
            .query_map(params_refs.as_slice(), |row| {
                Ok((
                    parse_decimal_row(&row.get::<_, String>(0)?, "invoice", "total")?,
                    parse_decimal_row(&row.get::<_, String>(1)?, "invoice", "balance_due")?,
                ))
            })
            .map_err(map_db_error)?;
        let mut count = 0_u64;
        for row in rows {
            let (total, balance_due) = row.map_err(map_db_error)?;
            if money.contains(total, balance_due) {
                count += 1;
            }
        }
        Ok(count)
    }

    // === Batch Operations ===

    fn create_batch(&self, inputs: Vec<CreateInvoice>) -> Result<BatchResult<Invoice>> {
        validate_batch_size(&inputs)?;
        let mut result = BatchResult::with_capacity(inputs.len());

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create(input) {
                Ok(invoice) => result.record_success(invoice),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    fn create_batch_atomic(&self, inputs: Vec<CreateInvoice>) -> Result<Vec<Invoice>> {
        validate_batch_size(&inputs)?;
        if inputs.is_empty() {
            return Ok(vec![]);
        }

        let mut conn = self.conn()?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;
        let mut results = Vec::with_capacity(inputs.len());

        for input in inputs {
            let id = InvoiceId::new();
            let now = chrono::Utc::now();
            let invoice_number = generate_invoice_number();
            let invoice_date = input.invoice_date.unwrap_or(now);
            let due_date = input.due_date.unwrap_or_else(|| {
                invoice_date + chrono::Duration::days(i64::from(input.days_until_due.unwrap_or(30)))
            });
            let currency = resolve_currency_with_conn(input.currency, &tx)?;

            tx.execute(
                "INSERT INTO invoices (id, invoice_number, customer_id, order_id, status, invoice_type,
                 invoice_date, due_date, payment_terms, currency, billing_name, billing_email,
                 billing_address, billing_city, billing_state, billing_postal_code, billing_country,
                 subtotal, discount_amount, discount_percent, tax_amount, tax_rate, shipping_amount,
                 total, amount_paid, balance_due, po_number, notes, terms, footer, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id.to_string(),
                    invoice_number.clone(),
                    input.customer_id.to_string(),
                    input.order_id.map(|id| id.to_string()),
                    InvoiceStatus::Draft.to_string(),
                    input.invoice_type.unwrap_or_default().to_string(),
                    invoice_date.to_rfc3339(),
                    due_date.to_rfc3339(),
                    input.payment_terms.clone(),
                    currency,
                    input.billing_name.clone(),
                    input.billing_email.clone(),
                    input.billing_address.clone(),
                    input.billing_city.clone(),
                    input.billing_state.clone(),
                    input.billing_postal_code.clone(),
                    input.billing_country.clone(),
                    "0",
                    input.discount_amount.unwrap_or_default().to_string(),
                    input.discount_percent.map(|d| d.to_string()),
                    input.tax_amount.unwrap_or_default().to_string(),
                    input.tax_rate.map(|d| d.to_string()),
                    input.shipping_amount.unwrap_or_default().to_string(),
                    "0",
                    "0",
                    "0",
                    input.po_number.clone(),
                    input.notes.clone(),
                    input.terms.clone(),
                    input.footer.clone(),
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            ).map_err(map_db_error)?;

            // Add items
            let mut items = Vec::with_capacity(input.items.len());
            for (i, item) in input.items.into_iter().enumerate() {
                let item_id = Uuid::new_v4();
                let mut item_with_order = item;
                if item_with_order.sort_order.is_none() {
                    item_with_order.sort_order = Some(i as i32);
                }

                let line_total = item_with_order.quantity * item_with_order.unit_price
                    - item_with_order.discount_amount.unwrap_or_default()
                    + item_with_order.tax_amount.unwrap_or_default();

                tx.execute(
                    "INSERT INTO invoice_items (id, invoice_id, order_item_id, product_id, sku, description,
                     quantity, unit_of_measure, unit_price, discount_amount, tax_amount, line_total,
                     sort_order, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![
                        item_id.to_string(),
                        id.to_string(),
                        item_with_order.order_item_id.map(|id| id.to_string()),
                        item_with_order.product_id.map(|id| id.to_string()),
                        item_with_order.sku.clone(),
                        item_with_order.description.clone(),
                        item_with_order.quantity.to_string(),
                        item_with_order.unit_of_measure.clone(),
                        item_with_order.unit_price.to_string(),
                        item_with_order.discount_amount.unwrap_or_default().to_string(),
                        item_with_order.tax_amount.unwrap_or_default().to_string(),
                        line_total.to_string(),
                        item_with_order.sort_order.unwrap_or(0),
                        now.to_rfc3339(),
                        now.to_rfc3339(),
                    ],
                )
                .map_err(map_db_error)?;

                items.push(InvoiceItem {
                    id: item_id,
                    invoice_id: id,
                    order_item_id: item_with_order.order_item_id,
                    product_id: item_with_order.product_id,
                    sku: item_with_order.sku,
                    description: item_with_order.description,
                    quantity: item_with_order.quantity,
                    unit_of_measure: item_with_order.unit_of_measure,
                    unit_price: item_with_order.unit_price,
                    discount_amount: item_with_order.discount_amount.unwrap_or_default(),
                    tax_amount: item_with_order.tax_amount.unwrap_or_default(),
                    line_total,
                    sort_order: item_with_order.sort_order.unwrap_or(0),
                    created_at: now,
                    updated_at: now,
                });
            }

            // Recalculate totals
            Self::recalculate_with_conn(&tx, id)?;

            // Query for the computed invoice values
            let invoice = tx
                .query_row(
                    "SELECT * FROM invoices WHERE id = ?",
                    [id.to_string()],
                    Self::row_to_invoice,
                )
                .map_err(map_db_error)?;

            let id_str = id.to_string();
            super::kernel_outbox::record_outbox_fact(
                &tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "invoice.created",
                    aggregate_type: "invoice",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "invoice_id": &id_str,
                        "invoice_number": &invoice_number,
                        "customer_id": input.customer_id.to_string(),
                        "order_id": input.order_id.map(|oid| oid.to_string()),
                        "status": InvoiceStatus::Draft.to_string(),
                        "total": invoice.total.to_string(),
                        "balance_due": invoice.balance_due.to_string(),
                        "currency": currency.as_str(),
                        "item_count": items.len(),
                    }),
                },
            )
            .map_err(map_db_error)?;

            results.push(Invoice {
                id,
                invoice_number,
                customer_id: input.customer_id,
                order_id: input.order_id,
                status: InvoiceStatus::Draft,
                invoice_type: input.invoice_type.unwrap_or_default(),
                invoice_date,
                due_date,
                payment_terms: input.payment_terms,
                currency,
                billing_name: input.billing_name,
                billing_email: input.billing_email,
                billing_address: input.billing_address,
                billing_city: input.billing_city,
                billing_state: input.billing_state,
                billing_postal_code: input.billing_postal_code,
                billing_country: input.billing_country,
                subtotal: invoice.subtotal,
                discount_amount: input.discount_amount.unwrap_or_default(),
                discount_percent: input.discount_percent,
                tax_amount: input.tax_amount.unwrap_or_default(),
                tax_rate: input.tax_rate,
                shipping_amount: input.shipping_amount.unwrap_or_default(),
                total: invoice.total,
                amount_paid: Decimal::ZERO,
                balance_due: invoice.balance_due,
                po_number: input.po_number,
                notes: input.notes,
                terms: input.terms,
                footer: input.footer,
                sent_at: None,
                viewed_at: None,
                paid_at: None,
                voided_at: None,
                items,
                created_at: now,
                updated_at: now,
            });
        }

        tx.commit().map_err(map_db_error)?;
        Ok(results)
    }

    fn update_batch(
        &self,
        updates: Vec<(InvoiceId, UpdateInvoice)>,
    ) -> Result<BatchResult<Invoice>> {
        validate_batch_size(&updates)?;
        let mut result = BatchResult::with_capacity(updates.len());

        for (index, (id, input)) in updates.into_iter().enumerate() {
            match self.update(id, input) {
                Ok(invoice) => result.record_success(invoice),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    fn update_batch_atomic(
        &self,
        updates: Vec<(InvoiceId, UpdateInvoice)>,
    ) -> Result<Vec<Invoice>> {
        validate_batch_size(&updates)?;
        if updates.is_empty() {
            return Ok(vec![]);
        }

        let mut conn = self.conn()?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;
        let mut results = Vec::with_capacity(updates.len());

        for (id, input) in updates {
            Self::require_draft(&tx, id)?;
            let now = chrono::Utc::now();
            let invoice = tx
                .query_row(
                    "SELECT * FROM invoices WHERE id = ?",
                    [id.to_string()],
                    Self::row_to_invoice,
                )
                .map_err(map_db_error)?;

            tx.execute(
                "UPDATE invoices SET due_date = ?, payment_terms = ?, billing_name = ?, billing_email = ?,
                 billing_address = ?, billing_city = ?, billing_state = ?, billing_postal_code = ?,
                 billing_country = ?, discount_amount = ?, discount_percent = ?, tax_amount = ?,
                 tax_rate = ?, shipping_amount = ?, po_number = ?, notes = ?, terms = ?, footer = ?,
                 updated_at = ? WHERE id = ?",
                params![
                    input.due_date.map_or_else(|| invoice.due_date.to_rfc3339(), |d| d.to_rfc3339()),
                    input.payment_terms.or(invoice.payment_terms.clone()),
                    input.billing_name.or(invoice.billing_name.clone()),
                    input.billing_email.or(invoice.billing_email.clone()),
                    input.billing_address.or(invoice.billing_address.clone()),
                    input.billing_city.or(invoice.billing_city.clone()),
                    input.billing_state.or(invoice.billing_state.clone()),
                    input.billing_postal_code.or(invoice.billing_postal_code.clone()),
                    input.billing_country.or(invoice.billing_country.clone()),
                    input.discount_amount.unwrap_or(invoice.discount_amount).to_string(),
                    input.discount_percent.map(|d| d.to_string()).or(invoice.discount_percent.map(|d| d.to_string())),
                    input.tax_amount.unwrap_or(invoice.tax_amount).to_string(),
                    input.tax_rate.map(|d| d.to_string()).or(invoice.tax_rate.map(|d| d.to_string())),
                    input.shipping_amount.unwrap_or(invoice.shipping_amount).to_string(),
                    input.po_number.or(invoice.po_number.clone()),
                    input.notes.or(invoice.notes.clone()),
                    input.terms.or(invoice.terms.clone()),
                    input.footer.or(invoice.footer.clone()),
                    now.to_rfc3339(),
                    id.to_string(),
                ],
            ).map_err(map_db_error)?;

            Self::recalculate_with_conn(&tx, id)?;

            let updated_invoice = tx
                .query_row(
                    "SELECT * FROM invoices WHERE id = ?",
                    [id.to_string()],
                    Self::row_to_invoice,
                )
                .map_err(map_db_error)?;

            let id_str = id.to_string();
            super::kernel_outbox::record_outbox_fact(
                &tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "invoice.updated",
                    aggregate_type: "invoice",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "invoice_id": &id_str,
                        "invoice_number": &updated_invoice.invoice_number,
                        "status": updated_invoice.status.to_string(),
                        "subtotal": updated_invoice.subtotal.to_string(),
                        "discount_amount": updated_invoice.discount_amount.to_string(),
                        "tax_amount": updated_invoice.tax_amount.to_string(),
                        "shipping_amount": updated_invoice.shipping_amount.to_string(),
                        "total": updated_invoice.total.to_string(),
                        "balance_due": updated_invoice.balance_due.to_string(),
                        "currency": updated_invoice.currency.as_str(),
                    }),
                },
            )
            .map_err(map_db_error)?;

            results.push(updated_invoice);
        }

        tx.commit().map_err(map_db_error)?;

        // Load items for all invoices in one batched query
        let conn = self.conn()?;
        let ids: Vec<InvoiceId> = results.iter().map(|i| i.id).collect();
        let mut items_by_id = Self::get_invoice_items_batch(&conn, &ids)?;
        for invoice in &mut results {
            invoice.items = items_by_id.remove(&invoice.id.to_string()).unwrap_or_default();
        }

        Ok(results)
    }

    fn delete_batch(&self, ids: Vec<InvoiceId>) -> Result<BatchResult<Uuid>> {
        validate_batch_size(&ids)?;
        let mut result = BatchResult::with_capacity(ids.len());

        for (index, id) in ids.into_iter().enumerate() {
            match self.delete(id) {
                Ok(()) => result.record_success(id.into_uuid()),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    fn delete_batch_atomic(&self, ids: Vec<InvoiceId>) -> Result<()> {
        validate_batch_size(&ids)?;
        if ids.is_empty() {
            return Ok(());
        }

        let mut conn = self.conn()?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;

        // Check that all invoices are in Draft status before deleting
        let placeholders = build_in_clause(ids.len());
        let raw_ids: Vec<Uuid> = ids.iter().map(|id| id.into_uuid()).collect();
        let params = uuid_params(&raw_ids);
        let params_refs = params_refs(&params);

        let mut existing_ids = Vec::new();
        {
            let sql = format!("SELECT id, status FROM invoices WHERE id IN ({placeholders})");
            let mut stmt = tx.prepare(&sql).map_err(map_db_error)?;
            let rows = stmt
                .query_map(params_refs.as_slice(), |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(map_db_error)?;

            for row in rows {
                let (id_str, status) = row.map_err(map_db_error)?;
                if parse_enum::<InvoiceStatus>(&status, "invoice", "status")?
                    != InvoiceStatus::Draft
                {
                    return Err(CommerceError::Conflict(format!(
                        "Can only delete draft invoices. Invoice {id_str} has status {status}"
                    )));
                }
                existing_ids.push(id_str);
            }
        }

        // Delete invoice items first
        let sql = format!("DELETE FROM invoice_items WHERE invoice_id IN ({placeholders})");
        tx.execute(&sql, params_refs.as_slice()).map_err(map_db_error)?;

        // Delete invoices
        let sql = format!("DELETE FROM invoices WHERE id IN ({placeholders})");
        let deleted = tx.execute(&sql, params_refs.as_slice()).map_err(map_db_error)?;
        if deleted != existing_ids.len() {
            return Err(CommerceError::DatabaseError(format!(
                "Expected {} invoice rows deleted in batch, affected {deleted}",
                existing_ids.len()
            )));
        }

        for id_str in &existing_ids {
            super::kernel_outbox::record_outbox_fact(
                &tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "invoice.deleted",
                    aggregate_type: "invoice",
                    aggregate_id: id_str,
                    payload: serde_json::json!({
                        "invoice_id": id_str,
                    }),
                },
            )
            .map_err(map_db_error)?;
        }

        tx.commit().map_err(map_db_error)?;
        Ok(())
    }

    fn get_batch(&self, ids: Vec<InvoiceId>) -> Result<Vec<Invoice>> {
        validate_batch_size(&ids)?;
        if ids.is_empty() {
            return Ok(vec![]);
        }

        let conn = self.conn()?;
        let placeholders = build_in_clause(ids.len());
        let sql = format!("SELECT * FROM invoices WHERE id IN ({placeholders})");

        let raw_ids: Vec<Uuid> = ids.iter().map(|id| id.into_uuid()).collect();
        let params = uuid_params(&raw_ids);
        let params_refs = params_refs(&params);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let invoices = stmt
            .query_map(params_refs.as_slice(), Self::row_to_invoice)
            .map_err(map_db_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_db_error)?;

        // Load items for all invoices in one batched query
        let ids: Vec<InvoiceId> = invoices.iter().map(|i| i.id).collect();
        let mut items_by_id = Self::get_invoice_items_batch(&conn, &ids)?;
        let mut result = vec![];
        for mut invoice in invoices {
            invoice.items = items_by_id.remove(&invoice.id.to_string()).unwrap_or_default();
            result.push(invoice);
        }

        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DatabaseConfig, SqliteDatabase};
    use rust_decimal_macros::dec;
    use stateset_core::{
        CreateInvoice, CreateInvoiceItem, CustomerId, InvoiceFilter, InvoiceId, InvoiceRepository,
        InvoiceStatus, RecordInvoicePayment,
    };

    fn fresh_repo() -> SqliteInvoiceRepository {
        SqliteDatabase::in_memory().expect("in-memory").invoices()
    }

    fn make_invoice(repo: &SqliteInvoiceRepository, customer: CustomerId) -> Invoice {
        repo.create(CreateInvoice {
            customer_id: customer,
            order_id: None,
            invoice_type: None,
            invoice_date: None,
            due_date: None,
            days_until_due: Some(30),
            payment_terms: Some("NET30".into()),
            currency: None,
            billing_name: Some("Ada Lovelace".into()),
            billing_email: Some("ada@example.com".into()),
            billing_address: None,
            billing_city: None,
            billing_state: None,
            billing_postal_code: None,
            billing_country: None,
            discount_amount: None,
            discount_percent: None,
            tax_amount: None,
            tax_rate: None,
            shipping_amount: None,
            po_number: None,
            notes: None,
            terms: None,
            footer: None,
            items: vec![CreateInvoiceItem {
                description: "Widget".into(),
                quantity: dec!(2),
                unit_price: dec!(50),
                ..Default::default()
            }],
        })
        .expect("create invoice")
    }

    #[test]
    fn concurrent_payments_are_not_lost() {
        // Ten partial payments of $10 land simultaneously on a $100 invoice.
        // Each is a read-modify-write of amount_paid; without serialization the
        // reads race and payments are silently overwritten (lost updates). All
        // ten must be recorded, leaving the invoice fully paid.
        use std::sync::{Arc, Barrier};
        use std::thread;

        let db = Arc::new(SqliteDatabase::new(&DatabaseConfig::in_memory()).unwrap());
        let repo = SqliteInvoiceRepository::new(db.pool().clone());
        let invoice = make_invoice(&repo, CustomerId::new()); // total $100
        assert_eq!(invoice.balance_due, dec!(100.00));
        repo.send(invoice.id).unwrap();

        let thread_count = 10;
        let barrier = Arc::new(Barrier::new(thread_count));
        let mut handles = Vec::new();
        for _ in 0..thread_count {
            let db = Arc::clone(&db);
            let barrier = Arc::clone(&barrier);
            let invoice_id = invoice.id;
            handles.push(thread::spawn(move || {
                let repo = SqliteInvoiceRepository::new(db.pool().clone());
                barrier.wait();
                repo.record_payment(
                    invoice_id,
                    RecordInvoicePayment {
                        amount: dec!(10.00),
                        payment_id: None,
                        payment_method: None,
                        reference: None,
                        notes: None,
                    },
                )
            }));
        }

        let results: Vec<_> = handles.into_iter().map(|h| h.join().expect("thread")).collect();
        let successes = results.iter().filter(|r| r.is_ok()).count();
        // Every failure must be a transient lock (the caller retries), never a
        // lost/garbled update.
        let _ = thread_count;
        assert!(
            results
                .iter()
                .all(|r| r.is_ok() || format!("{:?}", r.as_ref().unwrap_err()).contains("locked")),
            "every failure must be a transient lock: {results:?}"
        );
        assert!(successes >= 1, "at least one payment must succeed: {results:?}");

        let fetched = repo.get(invoice.id).expect("get").expect("found");
        // amount_paid reflects EXACTLY the successful $10 payments — no lost
        // updates and no phantom errors. record_payment reads the updated invoice
        // back inside its transaction, so a payment commits if and only if it
        // returns Ok: a payment can never quietly land while surfacing an error
        // (which previously happened when a post-commit read hit "table is
        // locked", and could tempt the caller to retry and double-pay).
        assert_eq!(
            fetched.amount_paid,
            dec!(10.00) * Decimal::from(successes as u64),
            "amount_paid must equal exactly the successful payments (Ok iff committed): {results:?}"
        );
        assert_eq!(fetched.balance_due, dec!(100.00) - fetched.amount_paid);
        let expected_status = if fetched.balance_due <= dec!(0) {
            InvoiceStatus::Paid
        } else {
            InvoiceStatus::PartiallyPaid
        };
        assert_eq!(fetched.status, expected_status);
    }

    #[test]
    fn record_payment_rejects_nonpositive_amount() {
        // A zero or negative "payment" would drive amount_paid down and the
        // balance up — un-paying an invoice. It must be rejected, leaving the
        // invoice untouched, like every other money-in operation in the engine.
        let repo = fresh_repo();
        let invoice = make_invoice(&repo, CustomerId::new()); // total $100

        let pay = |amount| RecordInvoicePayment {
            amount,
            payment_id: None,
            payment_method: None,
            reference: None,
            notes: None,
        };
        assert!(repo.record_payment(invoice.id, pay(dec!(0))).is_err(), "zero must be rejected");
        assert!(
            repo.record_payment(invoice.id, pay(dec!(-10))).is_err(),
            "negative must be rejected"
        );

        let fetched = repo.get(invoice.id).expect("get").expect("found");
        assert_eq!(fetched.amount_paid, dec!(0), "rejected payment must not touch amount_paid");
        assert_eq!(fetched.balance_due, dec!(100.00));
    }

    #[test]
    fn create_invoice_starts_in_draft_with_items() {
        let repo = fresh_repo();
        let cust = CustomerId::new();
        let inv = make_invoice(&repo, cust);
        assert_eq!(inv.customer_id, cust);
        assert_eq!(inv.status, InvoiceStatus::Draft);
        assert!(!inv.invoice_number.is_empty());

        let items = repo.get_items(inv.id).expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].quantity, dec!(2));
    }

    #[test]
    fn get_and_get_by_number_round_trip() {
        let repo = fresh_repo();
        let inv = make_invoice(&repo, CustomerId::new());
        let by_id = repo.get(inv.id).expect("ok").expect("found");
        assert_eq!(by_id.id, inv.id);
        let by_num = repo.get_by_number(&inv.invoice_number).expect("ok").expect("found");
        assert_eq!(by_num.id, inv.id);
        assert!(repo.get_by_number("missing").expect("ok").is_none());
    }

    #[test]
    fn send_transitions_to_sent() {
        let repo = fresh_repo();
        let inv = make_invoice(&repo, CustomerId::new());
        let sent = repo.send(inv.id).expect("send");
        assert_eq!(sent.status, InvoiceStatus::Sent);
    }

    #[test]
    fn void_transitions_to_voided() {
        let repo = fresh_repo();
        let inv = make_invoice(&repo, CustomerId::new());
        let voided = repo.void(inv.id).expect("void");
        assert_eq!(voided.status, InvoiceStatus::Voided);
    }

    /// A non-draft delete is a state conflict, not a malformed request. The
    /// Postgres twin has always answered `Conflict`; SQLite answered
    /// `ValidationError`, so the same call produced a 422 on one backend and a
    /// 409 on the other.
    #[test]
    fn delete_of_a_non_draft_invoice_is_a_conflict() {
        let repo = fresh_repo();

        let sent = make_invoice(&repo, CustomerId::new());
        repo.send(sent.id).expect("send");
        let err = repo.delete(sent.id).expect_err("a sent invoice cannot be deleted");
        assert!(matches!(err, CommerceError::Conflict(_)), "got {err:?}");

        let batched = make_invoice(&repo, CustomerId::new());
        repo.send(batched.id).expect("send");
        let err = repo
            .delete_batch_atomic(vec![batched.id])
            .expect_err("a sent invoice cannot be batch-deleted");
        assert!(matches!(err, CommerceError::Conflict(_)), "got {err:?}");

        // A draft still deletes, and a missing id is still NotFound.
        let draft = make_invoice(&repo, CustomerId::new());
        repo.delete(draft.id).expect("a draft deletes");
        let err = repo.delete(InvoiceId::new()).expect_err("deleting nothing");
        assert!(matches!(err, CommerceError::NotFound), "got {err:?}");
    }

    #[test]
    fn list_filters_by_customer() {
        let repo = fresh_repo();
        let cust_a = CustomerId::new();
        let cust_b = CustomerId::new();
        make_invoice(&repo, cust_a);
        make_invoice(&repo, cust_a);
        make_invoice(&repo, cust_b);

        let for_a = repo
            .list(InvoiceFilter { customer_id: Some(cust_a), ..Default::default() })
            .expect("list");
        assert_eq!(for_a.len(), 2);
        assert!(for_a.iter().all(|i| i.customer_id == cust_a));
    }

    #[test]
    fn list_filters_by_status() {
        let repo = fresh_repo();
        let cust = CustomerId::new();
        let draft = make_invoice(&repo, cust);
        let to_send = make_invoice(&repo, cust);
        repo.send(to_send.id).expect("send");

        let drafts = repo
            .list(InvoiceFilter { status: Some(InvoiceStatus::Draft), ..Default::default() })
            .expect("drafts");
        let sents = repo
            .list(InvoiceFilter { status: Some(InvoiceStatus::Sent), ..Default::default() })
            .expect("sents");
        assert!(drafts.iter().any(|i| i.id == draft.id));
        assert!(sents.iter().any(|i| i.id == to_send.id));
    }

    #[test]
    fn get_overdue_empty_on_fresh_db() {
        let repo = fresh_repo();
        assert!(repo.get_overdue().expect("ok").is_empty());
    }

    #[test]
    fn create_batch_returns_per_input_results() {
        let repo = fresh_repo();
        let cust = CustomerId::new();
        let mk = |desc: &str| CreateInvoice {
            customer_id: cust,
            days_until_due: Some(30),
            items: vec![CreateInvoiceItem {
                description: desc.into(),
                quantity: dec!(1),
                unit_price: dec!(10),
                ..Default::default()
            }],
            ..Default::default()
        };
        let result = repo.create_batch(vec![mk("A"), mk("B"), mk("C")]).expect("batch");
        assert_eq!(result.success_count, 3);
        assert_eq!(result.failure_count, 0);
    }

    #[test]
    fn get_unknown_invoice_returns_none() {
        let repo = fresh_repo();
        assert!(repo.get(stateset_core::InvoiceId::new()).expect("ok").is_none());
    }

    #[test]
    fn get_batch_returns_only_existing() {
        let repo = fresh_repo();
        let cust = CustomerId::new();
        let i1 = make_invoice(&repo, cust);
        let i2 = make_invoice(&repo, cust);
        let stranger = stateset_core::InvoiceId::new();
        let fetched = repo.get_batch(vec![i1.id, i2.id, stranger]).expect("ok");
        assert_eq!(fetched.len(), 2);
    }
}
