//! Payment allocation locks and validates the funding source before any invoice.
use super::map_db_error;
use rust_decimal::Decimal;
use stateset_core::*;
use uuid::Uuid;
type DbResult<T> = stateset_core::Result<T>;
fn invalid(s: &str) -> CommerceError {
    CommerceError::ValidationError(s.into())
}
fn conflict(s: &str) -> CommerceError {
    CommerceError::Conflict(s.into())
}
pub(super) async fn apply_payment(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pool: &sqlx::PgPool,
    input: &ApplyPaymentToInvoices,
) -> DbResult<Vec<ArPaymentApplication>> {
    if input.applications.is_empty() {
        return Ok(Vec::new());
    }
    let (amount, refunded, status, customer, currency, payment_date_str) = sqlx::query_as::<_, (Decimal, Decimal, String, Option<Uuid>, String, String)>("SELECT amount,amount_refunded,status,customer_id,currency,substr(CAST(COALESCE(paid_at, created_at) AS TEXT),1,10) FROM payments WHERE id=$1 FOR UPDATE").bind(input.payment_id).fetch_one(tx.as_mut()).await.map_err(map_db_error)?;
    if !matches!(status.as_str(), "completed" | "partially_refunded") {
        return Err(conflict("Only successfully captured funds can be applied to invoices"));
    }
    let customer = customer
        .ok_or_else(|| invalid("Invoice application requires an identified payment customer"))?;
    if refunded < Decimal::ZERO || refunded > amount {
        return Err(invalid("Invalid refunded payment balance"));
    }
    let available = amount - refunded;
    let applied = sqlx::query_scalar::<_, Decimal>(
        "SELECT applied_amount FROM ar_payment_applications WHERE payment_id=$1",
    )
    .bind(input.payment_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(map_db_error)?;
    let sum = |a: Decimal, b: Decimal| {
        a.checked_add(b).ok_or_else(|| invalid("Payment allocation overflow"))
    };
    let existing = applied.into_iter().try_fold(Decimal::ZERO, sum)?;
    let mut requested = Decimal::ZERO;
    for app in &input.applications {
        if app.amount <= Decimal::ZERO {
            return Err(invalid("Payment application amount must be positive"));
        }
        requested = sum(requested, app.amount)?;
    }
    if sum(existing, requested)? > available {
        return Err(invalid("Applications exceed captured payment less refunds"));
    }
    let mut ordered: Vec<_> = input.applications.iter().enumerate().collect();
    ordered.sort_by_key(|(_, app)| app.invoice_id);
    let now = chrono::Utc::now();
    let mut result = Vec::new();
    let base_currency = super::ledger_fx::base_currency(tx).await?;
    let pay_currency: CurrencyCode =
        currency.parse().map_err(|_| invalid("Invalid payment currency"))?;
    let active_gl_config =
        super::general_ledger::PgGeneralLedgerRepository::get_auto_posting_config_tx(tx).await?;
    let gl_repo = super::general_ledger::PgGeneralLedgerRepository::new(pool.clone());
    for (index, app) in ordered {
        let (owner, status, denomination, due, invoice_date_str) = sqlx::query_as::<_, (Uuid, String, String, Decimal, String)>("SELECT customer_id,status,currency,balance_due,substr(CAST(invoice_date AS TEXT),1,10) FROM invoices WHERE id=$1 FOR UPDATE").bind(app.invoice_id).fetch_one(tx.as_mut()).await.map_err(map_db_error)?;
        if !matches!(status.as_str(), "sent" | "viewed" | "partially_paid" | "overdue" | "disputed")
        {
            return Err(conflict(&format!(
                "Invoice {} is {status}; it must be issued and open to receive a payment application",
                app.invoice_id
            )));
        }
        if owner != customer {
            return Err(invalid("Payment and invoice must belong to the same customer"));
        }
        if denomination != currency {
            return Err(invalid("Payment and invoice currencies must match"));
        }
        if app.amount > due {
            return Err(invalid("Payment application exceeds the invoice balance"));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ar_payment_applications (id,payment_id,invoice_id,applied_amount,applied_date,created_at) VALUES ($1,$2,$3,$4,$5,$5)").bind(id).bind(input.payment_id).bind(app.invoice_id).bind(app.amount).bind(now).execute(tx.as_mut()).await.map_err(map_db_error)?;
        super::accounts_receivable::PgAccountsReceivableRepository::recalculate_invoice_tx(
            tx,
            app.invoice_id,
        )
        .await?;
        if let Some(ref config) = active_gl_config
            && pay_currency != base_currency
        {
            let base_precision: Currency = base_currency
                .as_str()
                .parse()
                .map_err(|_| invalid("Unsupported base currency precision"))?;
            let places = u32::from(base_precision.decimal_places());
            let inv_rate = super::ledger_fx::frozen_or_as_of_rate(
                tx,
                "invoice",
                app.invoice_id,
                pay_currency,
                base_currency,
                &invoice_date_str,
            )
            .await?;
            let pay_rate = super::ledger_fx::frozen_or_as_of_rate(
                tx,
                "payment",
                input.payment_id,
                pay_currency,
                base_currency,
                &payment_date_str,
            )
            .await?;
            let inv_base = (app.amount * inv_rate).round_dp(places);
            let pay_base = (app.amount * pay_rate).round_dp(places);
            let ar_delta_debit = pay_base - inv_base;
            let entry_date =
                payment_date_str.parse::<chrono::NaiveDate>().unwrap_or_else(|_| now.date_naive());
            super::ledger_fx::post_realized_fx(
                tx,
                &gl_repo,
                "ar_fx_settlement",
                id,
                entry_date,
                config.accounts_receivable_account_id,
                pay_currency,
                ar_delta_debit,
                format!("Realized FX on AR payment application {id}"),
            )
            .await?;
        }
        let invoice_str = app.invoice_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ar_payment.applied",
                aggregate_type: "invoice",
                aggregate_id: &invoice_str,
                payload: serde_json::json!({
                    "application_id": id,
                    "payment_id": input.payment_id,
                    "invoice_id": app.invoice_id,
                    "applied_amount": app.amount.to_string(),
                }),
            },
        )
        .await?;
        result.push((
            index,
            ArPaymentApplication {
                id,
                payment_id: input.payment_id,
                invoice_id: app.invoice_id,
                applied_amount: app.amount,
                applied_date: now,
                created_at: now,
            },
        ));
    }
    result.sort_by_key(|(index, _)| *index);
    Ok(result.into_iter().map(|(_, app)| app).collect())
}
pub(super) async fn unapply_payment(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pool: &sqlx::PgPool,
    application_id: Uuid,
) -> DbResult<()> {
    let (payment_id, invoice_id) = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT payment_id,invoice_id FROM ar_payment_applications WHERE id=$1",
    )
    .bind(application_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(map_db_error)?;
    // Keep lock order identical to application: payment, invoice, then application.
    let _payment = sqlx::query_scalar::<_, Uuid>("SELECT id FROM payments WHERE id=$1 FOR UPDATE")
        .bind(payment_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
    let status =
        sqlx::query_scalar::<_, String>("SELECT status FROM invoices WHERE id=$1 FOR UPDATE")
            .bind(invoice_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
    if matches!(status.as_str(), "voided" | "cancelled" | "written_off") {
        return Err(conflict(
            "Reverse the invoice write-off before unapplying payments; terminal invoices cannot be changed",
        ));
    }
    let _application = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM ar_payment_applications WHERE id=$1 FOR UPDATE",
    )
    .bind(application_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(map_db_error)?;
    sqlx::query("INSERT INTO ar_reversed_payment_applications(id,payment_id,invoice_id,applied_amount,applied_date,reversed_at) SELECT id,payment_id,invoice_id,applied_amount,applied_date,$2 FROM ar_payment_applications WHERE id=$1").bind(application_id).bind(chrono::Utc::now()).execute(tx.as_mut()).await.map_err(map_db_error)?;
    let deleted = sqlx::query("DELETE FROM ar_payment_applications WHERE id=$1")
        .bind(application_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
    if deleted.rows_affected() != 1 {
        return Err(CommerceError::NotFound);
    }
    super::accounts_receivable::PgAccountsReceivableRepository::recalculate_invoice_tx(
        tx, invoice_id,
    )
    .await?;
    let gl_repo = super::general_ledger::PgGeneralLedgerRepository::new(pool.clone());
    super::ledger_reversal::reverse_source(
        tx,
        &gl_repo,
        "ar_fx_settlement",
        application_id,
        chrono::Utc::now().date_naive(),
    )
    .await?;
    let invoice_str = invoice_id.to_string();
    super::kernel_outbox::record_outbox_fact(
        tx.as_mut(),
        crate::kernel_outbox::RecordedFact {
            event_type: "ar_payment.unapplied",
            aggregate_type: "invoice",
            aggregate_id: &invoice_str,
            payload: serde_json::json!({
                "application_id": application_id,
                "payment_id": payment_id,
                "invoice_id": invoice_id,
            }),
        },
    )
    .await?;
    Ok(())
}

/// Refunds and allocations serialize on the payment parent. An operator must
/// release allocated funds before refunding them, preserving invoice history.
pub(super) async fn require_unallocated(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    payment: Uuid,
    remaining: Decimal,
) -> DbResult<()> {
    let amounts = sqlx::query_scalar::<_, Decimal>(
        "SELECT applied_amount FROM ar_payment_applications WHERE payment_id=$1",
    )
    .bind(payment)
    .fetch_all(tx.as_mut())
    .await
    .map_err(map_db_error)?;
    let applied = amounts.into_iter().try_fold(Decimal::ZERO, |sum, n| {
        sum.checked_add(n).ok_or_else(|| invalid("Payment application overflow"))
    })?;
    if applied > remaining {
        return Err(conflict("Unapply invoice allocations before refunding their funds"));
    }
    Ok(())
}
