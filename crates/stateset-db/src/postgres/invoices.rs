//! PostgreSQL implementation of invoice repository

use super::map_db_error;
use super::resolve_currency_with_executor;
use chrono::{DateTime, Utc};
use rust_decimal::{Decimal, RoundingStrategy};
use sqlx::{FromRow, postgres::PgPool};
use stateset_core::{
    BatchResult, CommerceError, CreateInvoice, CreateInvoiceItem, CurrencyCode, CustomerId,
    Invoice, InvoiceFilter, InvoiceId, InvoiceItem, InvoiceRepository, InvoiceStatus, InvoiceType,
    OrderId, RecordInvoicePayment, Result, UpdateInvoice, generate_invoice_number,
    validate_batch_size,
};
use uuid::Uuid;

/// Statuses that close a receivable for good.
///
/// No money may be recorded against them and no status flip may resurrect
/// them: an invoice flipped out of one of these reappears in AR aging,
/// statements and the collection reports with its full balance. This is the
/// same set the AR module guards its payment and credit-memo applications
/// with (see `postgres/accounts_receivable.rs`), including the legacy
/// `cancelled` value that predates the `InvoiceStatus` enum.
const TERMINAL_STATUSES: [&str; 3] = ["voided", "cancelled", "written_off"];

/// SQL fragment listing the statuses an invoice may be voided, written off or
/// (re)sent from: everything that is neither terminal nor fully paid. Voiding
/// or writing off a `paid` invoice would erase receivable that has already
/// been collected and recognized, so `paid` is deliberately excluded —
/// reverse the payment first.
const OPEN_STATUS_SQL_LIST: &str =
    "('draft', 'sent', 'viewed', 'partially_paid', 'overdue', 'disputed')";

fn is_terminal(status: &str) -> bool {
    TERMINAL_STATUSES.contains(&status)
}

#[derive(Debug, FromRow)]
struct InvoiceRow {
    id: Uuid,
    invoice_number: String,
    customer_id: Uuid,
    order_id: Option<Uuid>,
    status: String,
    invoice_type: String,
    invoice_date: DateTime<Utc>,
    due_date: DateTime<Utc>,
    payment_terms: Option<String>,
    currency: CurrencyCode,
    billing_name: Option<String>,
    billing_email: Option<String>,
    billing_address: Option<String>,
    billing_city: Option<String>,
    billing_state: Option<String>,
    billing_postal_code: Option<String>,
    billing_country: Option<String>,
    subtotal: Decimal,
    discount_amount: Decimal,
    discount_percent: Option<Decimal>,
    tax_amount: Decimal,
    tax_rate: Option<Decimal>,
    shipping_amount: Decimal,
    total: Decimal,
    amount_paid: Decimal,
    balance_due: Decimal,
    po_number: Option<String>,
    notes: Option<String>,
    terms: Option<String>,
    footer: Option<String>,
    sent_at: Option<DateTime<Utc>>,
    viewed_at: Option<DateTime<Utc>>,
    paid_at: Option<DateTime<Utc>>,
    voided_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl InvoiceRow {
    fn into_invoice(self, items: Vec<InvoiceItem>) -> Result<Invoice> {
        let status: InvoiceStatus = self.status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid invoice.status '{}': {}", self.status, e))
        })?;
        let invoice_type: InvoiceType = self.invoice_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid invoice.invoice_type '{}': {}",
                self.invoice_type, e
            ))
        })?;

        Ok(Invoice {
            id: self.id.into(),
            invoice_number: self.invoice_number,
            customer_id: self.customer_id.into(),
            order_id: self.order_id.map(Into::into),
            status,
            invoice_type,
            invoice_date: self.invoice_date,
            due_date: self.due_date,
            payment_terms: self.payment_terms,
            currency: self.currency,
            billing_name: self.billing_name,
            billing_email: self.billing_email,
            billing_address: self.billing_address,
            billing_city: self.billing_city,
            billing_state: self.billing_state,
            billing_postal_code: self.billing_postal_code,
            billing_country: self.billing_country,
            subtotal: self.subtotal,
            discount_amount: self.discount_amount,
            discount_percent: self.discount_percent,
            tax_amount: self.tax_amount,
            tax_rate: self.tax_rate,
            shipping_amount: self.shipping_amount,
            total: self.total,
            amount_paid: self.amount_paid,
            balance_due: self.balance_due,
            po_number: self.po_number,
            notes: self.notes,
            terms: self.terms,
            footer: self.footer,
            sent_at: self.sent_at,
            viewed_at: self.viewed_at,
            paid_at: self.paid_at,
            voided_at: self.voided_at,
            items,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

#[derive(Debug, FromRow)]
struct InvoiceItemRow {
    id: Uuid,
    invoice_id: Uuid,
    order_item_id: Option<Uuid>,
    product_id: Option<Uuid>,
    sku: Option<String>,
    description: String,
    quantity: Decimal,
    unit_of_measure: Option<String>,
    unit_price: Decimal,
    discount_amount: Decimal,
    tax_amount: Decimal,
    line_total: Decimal,
    sort_order: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<InvoiceItemRow> for InvoiceItem {
    fn from(row: InvoiceItemRow) -> Self {
        Self {
            id: row.id,
            invoice_id: row.invoice_id.into(),
            order_item_id: row.order_item_id.map(Into::into),
            product_id: row.product_id.map(Into::into),
            sku: row.sku,
            description: row.description,
            quantity: row.quantity,
            unit_of_measure: row.unit_of_measure,
            unit_price: row.unit_price,
            discount_amount: row.discount_amount,
            tax_amount: row.tax_amount,
            line_total: row.line_total,
            sort_order: row.sort_order,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// PostgreSQL invoice repository
#[derive(Debug, Clone)]
pub struct PgInvoiceRepository {
    pool: PgPool,
}

impl PgInvoiceRepository {
    async fn require_draft_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<()> {
        let status: String =
            sqlx::query_scalar("SELECT status FROM invoices WHERE id=$1 FOR UPDATE")
                .bind(id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        if status != "draft" {
            return Err(CommerceError::Conflict(
                "Only draft invoices can be edited; use a credit memo after issue".into(),
            ));
        }
        Ok(())
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn get_invoice_items_async(&self, invoice_id: Uuid) -> Result<Vec<InvoiceItem>> {
        let rows: Vec<InvoiceItemRow> =
            sqlx::query_as("SELECT * FROM invoice_items WHERE invoice_id = $1 ORDER BY sort_order")
                .bind(invoice_id)
                .fetch_all(&self.pool)
                .await
                .map_err(map_db_error)?;

        Ok(rows.into_iter().map(|r| r.into()).collect())
    }

    async fn get_invoice_items_batch_async(
        &self,
        ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, Vec<InvoiceItem>>> {
        let mut map: std::collections::HashMap<Uuid, Vec<InvoiceItem>> =
            std::collections::HashMap::with_capacity(ids.len());
        if ids.is_empty() {
            return Ok(map);
        }
        let rows: Vec<InvoiceItemRow> = sqlx::query_as(
            "SELECT * FROM invoice_items WHERE invoice_id = ANY($1) ORDER BY sort_order",
        )
        .bind(ids.to_vec())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;
        for row in rows {
            let parent = row.invoice_id;
            map.entry(parent).or_default().push(row.into());
        }
        Ok(map)
    }

    async fn get_invoice_with_items(&self, id: Uuid) -> Result<Option<Invoice>> {
        let row: Option<InvoiceRow> = sqlx::query_as("SELECT * FROM invoices WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        match row {
            Some(invoice_row) => {
                let items = self.get_invoice_items_async(id).await?;
                Ok(Some(invoice_row.into_invoice(items)?))
            }
            None => Ok(None),
        }
    }

    /// Read an invoice and its items on a connection that is already inside a
    /// transaction, so callers see their own uncommitted writes.
    async fn fetch_invoice_in_tx(conn: &mut sqlx::PgConnection, id: Uuid) -> Result<Invoice> {
        let invoice_row: InvoiceRow = sqlx::query_as("SELECT * FROM invoices WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .map_err(map_db_error)?;
        let item_rows: Vec<InvoiceItemRow> =
            sqlx::query_as("SELECT * FROM invoice_items WHERE invoice_id = $1 ORDER BY sort_order")
                .bind(id)
                .fetch_all(&mut *conn)
                .await
                .map_err(map_db_error)?;
        invoice_row.into_invoice(item_rows.into_iter().map(Into::into).collect())
    }

    /// Flip an invoice's status under a guard, inside one transaction.
    ///
    /// An unguarded status UPDATE is a money bug: it can void a fully paid
    /// invoice (erasing recognized receivable) or flip a voided/written-off
    /// invoice back into an open state (resurrecting its balance into AR aging
    /// and statements). The row is taken `FOR UPDATE` and the UPDATE repeats
    /// `guard_sql`, so the check and the write cannot be separated by a
    /// concurrent writer; 0 affected rows is reported as a
    /// [`CommerceError::Conflict`] naming the blocking status.
    async fn guarded_status_change_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        new_status: InvoiceStatus,
        guard_sql: &str,
        timestamp_column: Option<&str>,
        action: &str,
    ) -> Result<Invoice> {
        let now = Utc::now();

        let current: String =
            sqlx::query_scalar("SELECT status FROM invoices WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;

        let sql = timestamp_column.map_or_else(
            || {
                format!(
                    "UPDATE invoices SET status = $1, updated_at = $2
                     WHERE id = $3 AND {guard_sql}"
                )
            },
            |column| {
                let value = if column == "sent_at" { "COALESCE(sent_at, $2)" } else { "$2" };
                format!(
                    "UPDATE invoices SET status = $1, {column} = {value}, updated_at = $2
                     WHERE id = $3 AND {guard_sql}"
                )
            },
        );

        let rows = sqlx::query(&sql)
            .bind(new_status.to_string())
            .bind(now)
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
        if rows == 0 {
            return Err(CommerceError::Conflict(format!(
                "Cannot {action} invoice {id} with status {current}"
            )));
        }

        if new_status == InvoiceStatus::Sent {
            super::credit_control::check_invoice(tx, id).await?;
        }
        if new_status == InvoiceStatus::Voided {
            let (total, balance) = sqlx::query_as::<_, (Decimal, Decimal)>(
                "SELECT total,balance_due FROM invoices WHERE id=$1",
            )
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            if total != balance {
                return Err(CommerceError::Conflict(
                    "Reverse settlements before voiding an invoice".into(),
                ));
            }

            let credits: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ar_credit_memos WHERE original_invoice_id = $1 AND status != 'voided'").bind(id).fetch_one(tx.as_mut()).await.map_err(map_db_error)?;
            if credits > 0 {
                return Err(CommerceError::Conflict(
                    "Void the invoice's credit memos before voiding the invoice".into(),
                ));
            }
            super::ledger_reversal::reverse_source(
                tx,
                &super::general_ledger::PgGeneralLedgerRepository::new(self.pool.clone()),
                "invoice",
                id,
                now.date_naive(),
            )
            .await?;
        }
        let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), id).await?;
        let id_str = id.to_string();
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
        )
        .await?;
        Ok(invoice)
    }

    async fn recalculate_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<()> {
        Self::require_draft_tx(tx, id).await?;
        // Calculate subtotal from items
        let subtotal: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(line_total), 0) FROM invoice_items WHERE invoice_id = $1",
        )
        .bind(id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        // Get current discount, tax, shipping, and amount_paid
        let row: (Decimal, Decimal, Decimal, Decimal) = sqlx::query_as(
            "SELECT discount_amount, tax_amount, shipping_amount, amount_paid FROM invoices WHERE id = $1",
        )
        .bind(id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let (discount_amount, tax_amount, shipping_amount, amount_paid) = row;
        let total = subtotal - discount_amount + tax_amount + shipping_amount;
        let balance_due = total - amount_paid;

        sqlx::query(
            "UPDATE invoices SET subtotal = $1, total = $2, balance_due = $3, updated_at = $4 WHERE id = $5",
        )
        .bind(subtotal)
        .bind(total)
        .bind(balance_due)
        .bind(Utc::now())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        Ok(())
    }

    // Async implementations
    pub async fn create_async(&self, input: CreateInvoice) -> Result<Invoice> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let invoice = Self::create_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(invoice)
    }

    pub(super) async fn create_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateInvoice,
    ) -> Result<Invoice> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let invoice_number = generate_invoice_number();
        let invoice_date = input.invoice_date.unwrap_or(now);
        let due_date = input.due_date.unwrap_or_else(|| {
            invoice_date + chrono::Duration::days(input.days_until_due.unwrap_or(30) as i64)
        });

        let currency = resolve_currency_with_executor(input.currency, tx.as_mut()).await?;

        sqlx::query(
            r#"INSERT INTO invoices (
                id, invoice_number, customer_id, order_id, status, invoice_type,
                invoice_date, due_date, payment_terms, currency, billing_name, billing_email,
                billing_address, billing_city, billing_state, billing_postal_code, billing_country,
                subtotal, discount_amount, discount_percent, tax_amount, tax_rate, shipping_amount,
                total, amount_paid, balance_due, po_number, notes, terms, footer, created_at, updated_at
            ) VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $30, $31, $32
            )"#,
        )
        .bind(id)
        .bind(&invoice_number)
        .bind(input.customer_id)
        .bind(input.order_id)
        .bind(InvoiceStatus::Draft.to_string())
        .bind(input.invoice_type.unwrap_or_default().to_string())
        .bind(invoice_date)
        .bind(due_date)
        .bind(&input.payment_terms)
        .bind(currency)
        .bind(&input.billing_name)
        .bind(&input.billing_email)
        .bind(&input.billing_address)
        .bind(&input.billing_city)
        .bind(&input.billing_state)
        .bind(&input.billing_postal_code)
        .bind(&input.billing_country)
        .bind(Decimal::ZERO)
        .bind(input.discount_amount.unwrap_or_default())
        .bind(input.discount_percent)
        .bind(input.tax_amount.unwrap_or_default())
        .bind(input.tax_rate)
        .bind(input.shipping_amount.unwrap_or_default())
        .bind(Decimal::ZERO)
        .bind(Decimal::ZERO)
        .bind(Decimal::ZERO)
        .bind(&input.po_number)
        .bind(&input.notes)
        .bind(&input.terms)
        .bind(&input.footer)
        .bind(now)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        // Add items
        for (i, item) in input.items.into_iter().enumerate() {
            let item_id = Uuid::new_v4();
            let sort_order = item.sort_order.unwrap_or(i as i32);
            let line_total = item.quantity * item.unit_price
                - item.discount_amount.unwrap_or_default()
                + item.tax_amount.unwrap_or_default();

            sqlx::query(
                r#"INSERT INTO invoice_items (
                    id, invoice_id, order_item_id, product_id, sku, description,
                    quantity, unit_of_measure, unit_price, discount_amount, tax_amount, line_total,
                    sort_order, created_at, updated_at
                ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)"#,
            )
            .bind(item_id)
            .bind(id)
            .bind(item.order_item_id)
            .bind(item.product_id)
            .bind(&item.sku)
            .bind(&item.description)
            .bind(item.quantity)
            .bind(&item.unit_of_measure)
            .bind(item.unit_price)
            .bind(item.discount_amount.unwrap_or_default())
            .bind(item.tax_amount.unwrap_or_default())
            .bind(line_total)
            .bind(sort_order)
            .bind(now)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }

        // Recalculate totals within transaction
        let subtotal: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(line_total), 0) FROM invoice_items WHERE invoice_id = $1",
        )
        .bind(id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let discount_amount = input.discount_amount.unwrap_or_default();
        let tax_amount = input.tax_amount.unwrap_or_default();
        let shipping_amount = input.shipping_amount.unwrap_or_default();
        let total = subtotal - discount_amount + tax_amount + shipping_amount;
        let balance_due = total;

        sqlx::query(
            "UPDATE invoices SET subtotal = $1, total = $2, balance_due = $3 WHERE id = $4",
        )
        .bind(subtotal)
        .bind(total)
        .bind(balance_due)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), id).await?;
        let id_str = id.to_string();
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
        .await?;

        Ok(invoice)
    }

    pub async fn get_async(&self, id: Uuid) -> Result<Option<Invoice>> {
        self.get_invoice_with_items(id).await
    }

    pub async fn get_by_number_async(&self, invoice_number: &str) -> Result<Option<Invoice>> {
        let row: Option<InvoiceRow> =
            sqlx::query_as("SELECT * FROM invoices WHERE invoice_number = $1")
                .bind(invoice_number)
                .fetch_optional(&self.pool)
                .await
                .map_err(map_db_error)?;

        match row {
            Some(invoice_row) => {
                let items = self.get_invoice_items_async(invoice_row.id).await?;
                Ok(Some(invoice_row.into_invoice(items)?))
            }
            None => Ok(None),
        }
    }

    pub async fn update_async(&self, id: Uuid, input: UpdateInvoice) -> Result<Invoice> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        Self::require_draft_tx(&mut tx, id).await?;
        let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), id).await?;
        let now = Utc::now();

        sqlx::query(
            r#"UPDATE invoices SET
                due_date = $1, payment_terms = $2, billing_name = $3, billing_email = $4,
                billing_address = $5, billing_city = $6, billing_state = $7, billing_postal_code = $8,
                billing_country = $9, discount_amount = $10, discount_percent = $11, tax_amount = $12,
                tax_rate = $13, shipping_amount = $14, po_number = $15, notes = $16, terms = $17,
                footer = $18, updated_at = $19
            WHERE id = $20"#,
        )
        .bind(input.due_date.unwrap_or(invoice.due_date))
        .bind(input.payment_terms.or(invoice.payment_terms))
        .bind(input.billing_name.or(invoice.billing_name))
        .bind(input.billing_email.or(invoice.billing_email))
        .bind(input.billing_address.or(invoice.billing_address))
        .bind(input.billing_city.or(invoice.billing_city))
        .bind(input.billing_state.or(invoice.billing_state))
        .bind(input.billing_postal_code.or(invoice.billing_postal_code))
        .bind(input.billing_country.or(invoice.billing_country))
        .bind(input.discount_amount.unwrap_or(invoice.discount_amount))
        .bind(input.discount_percent.or(invoice.discount_percent))
        .bind(input.tax_amount.unwrap_or(invoice.tax_amount))
        .bind(input.tax_rate.or(invoice.tax_rate))
        .bind(input.shipping_amount.unwrap_or(invoice.shipping_amount))
        .bind(input.po_number.or(invoice.po_number))
        .bind(input.notes.or(invoice.notes))
        .bind(input.terms.or(invoice.terms))
        .bind(input.footer.or(invoice.footer))
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        Self::recalculate_tx(&mut tx, id).await?;

        let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), id).await?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            &mut tx,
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
        .await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(invoice)
    }

    pub async fn list_async(&self, filter: InvoiceFilter) -> Result<Vec<Invoice>> {
        let mut sql = "SELECT * FROM invoices WHERE 1=1".to_string();
        let mut param_count = 0;

        if filter.customer_id.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND customer_id = ${}", param_count));
        }
        if filter.order_id.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND order_id = ${}", param_count));
        }
        if filter.status.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND status = ${}", param_count));
        }
        if filter.invoice_type.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND invoice_type = ${}", param_count));
        }
        if filter.overdue_only.unwrap_or(false) {
            sql.push_str(" AND due_date < NOW() AND status NOT IN ('paid', 'voided')");
        }
        if filter.from_date.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND invoice_date >= ${}", param_count));
        }
        if filter.to_date.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND invoice_date <= ${}", param_count));
        }
        if filter.due_from.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND due_date >= ${}", param_count));
        }
        if filter.due_to.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND due_date <= ${}", param_count));
        }
        if filter.min_total.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND total >= ${}", param_count));
        }
        if filter.max_total.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND total <= ${}", param_count));
        }
        if filter.min_balance.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND balance_due >= ${}", param_count));
        }
        if filter.invoice_number.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND invoice_number ILIKE ${}", param_count));
        }

        sql.push_str(" ORDER BY invoice_date DESC");

        param_count += 1;
        sql.push_str(&format!(" LIMIT ${}", param_count));
        if filter.offset.is_some() {
            param_count += 1;
            sql.push_str(&format!(" OFFSET ${}", param_count));
        }

        let mut query = sqlx::query_as::<_, InvoiceRow>(&sql);

        if let Some(customer_id) = filter.customer_id {
            query = query.bind(customer_id);
        }
        if let Some(order_id) = filter.order_id {
            query = query.bind(order_id);
        }
        if let Some(status) = filter.status {
            query = query.bind(status.to_string());
        }
        if let Some(invoice_type) = filter.invoice_type {
            query = query.bind(invoice_type.to_string());
        }
        if let Some(from_date) = filter.from_date {
            query = query.bind(from_date);
        }
        if let Some(to_date) = filter.to_date {
            query = query.bind(to_date);
        }
        if let Some(due_from) = filter.due_from {
            query = query.bind(due_from);
        }
        if let Some(due_to) = filter.due_to {
            query = query.bind(due_to);
        }
        if let Some(min_total) = filter.min_total {
            query = query.bind(min_total);
        }
        if let Some(max_total) = filter.max_total {
            query = query.bind(max_total);
        }
        if let Some(min_balance) = filter.min_balance {
            query = query.bind(min_balance);
        }
        if let Some(invoice_number) = filter.invoice_number {
            query = query.bind(format!("%{}%", invoice_number));
        }
        query = query.bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            query = query.bind(offset as i64);
        }

        let rows: Vec<InvoiceRow> = query.fetch_all(&self.pool).await.map_err(map_db_error)?;

        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let mut items_by_id = self.get_invoice_items_batch_async(&ids).await?;
        let mut invoices = Vec::new();
        for row in rows {
            let items = items_by_id.remove(&row.id).unwrap_or_default();
            invoices.push(row.into_invoice(items)?);
        }

        Ok(invoices)
    }

    pub async fn for_customer_async(&self, customer_id: Uuid) -> Result<Vec<Invoice>> {
        self.list_async(InvoiceFilter {
            customer_id: Some(customer_id.into()),
            ..Default::default()
        })
        .await
    }

    pub async fn for_order_async(&self, order_id: Uuid) -> Result<Vec<Invoice>> {
        self.list_async(InvoiceFilter { order_id: Some(order_id.into()), ..Default::default() })
            .await
    }

    /// Delete an invoice, but only while it is still a draft.
    ///
    /// The draft check reads the status and the deletes act on it, so both are
    /// in one transaction with the invoice row locked `FOR UPDATE`. Reading on
    /// the pool and then opening the transaction decided on a status nobody
    /// held: a `send` that committed in between was erased along with the
    /// invoice it had just put into AR aging.
    pub async fn delete_async(&self, id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM invoices WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        let status = status.ok_or(CommerceError::NotFound)?;

        let parsed_status: InvoiceStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid invoice.status '{}': {}", status, e))
        })?;
        if parsed_status != InvoiceStatus::Draft {
            return Err(CommerceError::Conflict("Can only delete draft invoices".to_string()));
        }

        sqlx::query("DELETE FROM invoice_items WHERE invoice_id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        let deleted = sqlx::query("DELETE FROM invoices WHERE id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
        if deleted != 1 {
            return Err(CommerceError::DatabaseError(format!(
                "Expected 1 invoice row deleted, affected {deleted}"
            )));
        }

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            &mut tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.deleted",
                aggregate_type: "invoice",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "invoice_id": &id_str,
                }),
            },
        )
        .await?;

        tx.commit().await.map_err(map_db_error)?;

        Ok(())
    }

    pub async fn send_async(&self, id: Uuid) -> Result<Invoice> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let invoice = self.send_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(invoice)
    }

    pub(super) async fn send_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Invoice> {
        // `send` was an unguarded status flip too: sending a voided or
        // written-off invoice pushed it back to `sent`, which puts its full
        // balance back into AR aging and the collection reports, and sending a
        // paid invoice discarded the `paid` status while leaving `paid_at` set.
        self.guarded_status_change_tx(
            tx,
            id,
            InvoiceStatus::Sent,
            "status IN ('draft','sent','viewed')",
            Some("sent_at"),
            "send",
        )
        .await
    }

    pub async fn mark_viewed_async(&self, id: Uuid) -> Result<Invoice> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        let updated = sqlx::query(
            r#"UPDATE invoices SET
                status = CASE WHEN status = 'sent' THEN 'viewed' ELSE status END,
                viewed_at = COALESCE(viewed_at, $1),
                updated_at = $2
            WHERE id = $3"#,
        )
        .bind(now)
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if updated != 1 {
            return Err(CommerceError::NotFound);
        }

        let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), id).await?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            &mut tx,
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
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;

        Ok(invoice)
    }

    pub async fn record_payment_async(
        &self,
        id: Uuid,
        payment: RecordInvoicePayment,
    ) -> Result<Invoice> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let invoice = Self::record_payment_tx(&mut tx, id, payment).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(invoice)
    }

    pub(super) async fn record_payment_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        payment: RecordInvoicePayment,
    ) -> Result<Invoice> {
        if payment.payment_id.is_some_and(|id| id.is_nil()) {
            return Err(CommerceError::ValidationError("Payment ID cannot be nil".to_string()));
        }
        if payment.amount <= Decimal::ZERO {
            return Err(CommerceError::ValidationError(
                "Invoice payment amount must be positive".to_string(),
            ));
        }

        let now = Utc::now();

        // Lock the invoice row for the duration of the transaction so concurrent
        // payments on the same invoice serialize (each reads the prior payment's
        // committed total) rather than racing on a stale read and losing a
        // payment — matching the refund path's `FOR UPDATE` hardening.
        let (status, _total, amount_paid, direct_amount_paid): (String, Decimal, Decimal, Decimal) =
            sqlx::query_as(
                "SELECT status, total, amount_paid, direct_amount_paid
                 FROM invoices WHERE id = $1 FOR UPDATE",
            )
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        // Idempotency: `payment_id` used to be accepted and ignored, so a
        // retried payment (client timeout, queue redelivery) applied the amount
        // twice. The check and the ledger write below share this transaction —
        // and the invoice row is already held `FOR UPDATE` — so a concurrent
        // retry cannot slip between them. A NULL payment_id records nothing and
        // keeps the old behavior.
        if let Some(payment_id) = payment.payment_id {
            let already: Option<Decimal> = sqlx::query_scalar(
                "SELECT amount FROM invoice_direct_payments
                 WHERE invoice_id = $1 AND payment_id = $2",
            )
            .bind(id)
            .bind(payment_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            if let Some(recorded) = already {
                if recorded
                    != payment
                        .amount
                        .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
                {
                    return Err(CommerceError::ValidationError(
                        "Payment ID is already bound to a different amount".to_string(),
                    ));
                }
                // Return the invoice unchanged: the payment already landed.
                let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), id).await?;

                return Ok(invoice);
            }
        }

        // A closed receivable takes no more money: paying a voided, cancelled
        // or written-off invoice would reopen a balance the ledger has already
        // disposed of. Same guard (and same terminal set) as the AR
        // payment/credit-memo applications.
        if status == "draft" || is_terminal(&status) {
            return Err(CommerceError::ValidationError(format!(
                "Cannot record a payment on invoice {id} with status {status}"
            )));
        }

        let remaining: Decimal = sqlx::query_scalar("SELECT balance_due FROM invoices WHERE id=$1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        if payment.amount > remaining {
            return Err(CommerceError::ValidationError(format!(
                "Invoice payment amount ({}) exceeds invoice {id} balance due ({remaining})",
                payment.amount
            )));
        }

        let new_amount_paid = amount_paid + payment.amount;
        // A direct payment is not backed by an ar_payment_applications row, so
        // track it separately: the AR recalculation rebuilds amount_paid as
        // direct_amount_paid + application sums and would otherwise erase it.
        let new_direct = direct_amount_paid + payment.amount;
        let new_balance = remaining - payment.amount;

        let new_status = if new_balance <= Decimal::ZERO {
            InvoiceStatus::Paid
        } else {
            InvoiceStatus::PartiallyPaid
        };

        let paid_at: Option<DateTime<Utc>> =
            if new_status == InvoiceStatus::Paid { Some(now) } else { None };

        sqlx::query(
            r#"UPDATE invoices SET
                amount_paid = $1, direct_amount_paid = $2, balance_due = $3, status = $4,
                paid_at = COALESCE($5, paid_at), updated_at = $6
            WHERE id = $7"#,
        )
        .bind(new_amount_paid)
        .bind(new_direct)
        .bind(new_balance)
        .bind(new_status.to_string())
        .bind(paid_at)
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        // Record the idempotency key only once the payment has actually been
        // applied: a rejected payment must not burn the key, so the caller can
        // retry with a corrected amount.
        let payment_id = payment.payment_id.unwrap_or_else(Uuid::new_v4);
        sqlx::query(
            "INSERT INTO invoice_direct_payments (invoice_id, payment_id, amount, recorded_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(payment_id)
        .bind(payment.amount)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        // Read the updated invoice back INSIDE the transaction (it sees the
        // uncommitted UPDATE) and return it, so there is no separate post-commit
        // read that could fail after the payment already committed — which would
        // surface an error for a payment that actually landed and tempt the
        // caller to retry and double-pay.
        super::accounts_receivable::PgAccountsReceivableRepository::recalculate_invoice_tx(tx, id)
            .await?;
        let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), id).await?;
        let id_str = id.to_string();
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
                    "amount": payment.amount.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero).to_string(),
                    "amount_paid": invoice.amount_paid.to_string(),
                    "balance_due": invoice.balance_due.to_string(),
                    "status": invoice.status.to_string(),
                    "currency": invoice.currency.as_str(),
                }),
            },
        )
        .await?;

        Ok(invoice)
    }

    pub async fn void_async(&self, id: Uuid) -> Result<Invoice> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let invoice = self.void_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(invoice)
    }

    pub(super) async fn void_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Invoice> {
        // Voiding a *paid* invoice silently erases recognized receivable, and
        // re-voiding an already terminal invoice is a no-op that reads as
        // success; both are rejected.
        self.guarded_status_change_tx(
            tx,
            id,
            InvoiceStatus::Voided,
            &format!("status IN {OPEN_STATUS_SQL_LIST}"),
            Some("voided_at"),
            "void",
        )
        .await
    }

    pub async fn write_off_async(&self, id: Uuid) -> Result<Invoice> {
        let invoice = self.get_async(id).await?.ok_or(CommerceError::NotFound)?;
        // The direct write-off keeps its contract: a closed invoice is a conflict
        // that names its status. The receivables write-off does the rest.
        if !crate::rules::invoices::open_for_write_off(invoice.status) {
            return Err(CommerceError::Conflict(format!(
                "Cannot write off invoice {} with status {}",
                invoice.id, invoice.status
            )));
        }
        let input = stateset_core::CreateWriteOff {
            invoice_id: invoice.id.into(),
            amount: invoice.balance_due,
            reason: stateset_core::WriteOffReason::Uncollectible,
            notes: Some("Invoice write-off".into()),
            approved_by: None,
        };
        super::accounts_receivable::PgAccountsReceivableRepository::new(self.pool.clone())
            .create_write_off_async(input)
            .await?;
        self.get_async(id).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn dispute_async(&self, id: Uuid) -> Result<Invoice> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let invoice = self.dispute_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(invoice)
    }

    pub(super) async fn dispute_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Invoice> {
        // A paid invoice may legitimately be disputed (chargeback), so only the
        // terminal set is rejected: flipping a voided or written-off invoice to
        // `disputed` would resurrect its balance into AR aging, which excludes
        // only paid/voided/written_off.
        self.guarded_status_change_tx(
            tx,
            id,
            InvoiceStatus::Disputed,
            "status NOT IN ('voided', 'cancelled', 'written_off')",
            None,
            "dispute",
        )
        .await
    }

    pub async fn add_item_async(
        &self,
        invoice_id: Uuid,
        item: CreateInvoiceItem,
    ) -> Result<InvoiceItem> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        Self::require_draft_tx(&mut tx, invoice_id).await?;

        let id = Uuid::new_v4();
        let now = Utc::now();
        let line_total = item.quantity * item.unit_price - item.discount_amount.unwrap_or_default()
            + item.tax_amount.unwrap_or_default();

        sqlx::query(
            r#"INSERT INTO invoice_items (
                id, invoice_id, order_item_id, product_id, sku, description,
                quantity, unit_of_measure, unit_price, discount_amount, tax_amount, line_total,
                sort_order, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)"#,
        )
        .bind(id)
        .bind(invoice_id)
        .bind(item.order_item_id)
        .bind(item.product_id)
        .bind(&item.sku)
        .bind(&item.description)
        .bind(item.quantity)
        .bind(&item.unit_of_measure)
        .bind(item.unit_price)
        .bind(item.discount_amount.unwrap_or_default())
        .bind(item.tax_amount.unwrap_or_default())
        .bind(line_total)
        .bind(item.sort_order.unwrap_or(0))
        .bind(now)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let row: InvoiceItemRow = sqlx::query_as("SELECT * FROM invoice_items WHERE id = $1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let created_item: InvoiceItem = row.into();

        Self::recalculate_tx(&mut tx, invoice_id).await?;
        let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), invoice_id).await?;
        let invoice_id_str = invoice_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            &mut tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "invoice.item_added",
                aggregate_type: "invoice",
                aggregate_id: &invoice_id_str,
                payload: serde_json::json!({
                    "invoice_id": &invoice_id_str,
                    "item_id": created_item.id.to_string(),
                    "sku": &created_item.sku,
                    "quantity": created_item.quantity.to_string(),
                    "unit_price": created_item.unit_price.to_string(),
                    "line_total": created_item.line_total.to_string(),
                    "invoice_total": invoice.total.to_string(),
                    "balance_due": invoice.balance_due.to_string(),
                }),
            },
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(created_item)
    }

    pub async fn update_item_async(
        &self,
        item_id: Uuid,
        item: CreateInvoiceItem,
    ) -> Result<InvoiceItem> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let invoice_id: Uuid =
            sqlx::query_scalar("SELECT invoice_id FROM invoice_items WHERE id=$1")
                .bind(item_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        Self::require_draft_tx(&mut tx, invoice_id).await?;

        let now = Utc::now();
        let line_total = item.quantity * item.unit_price - item.discount_amount.unwrap_or_default()
            + item.tax_amount.unwrap_or_default();

        sqlx::query(
            r#"UPDATE invoice_items SET
                sku = $1, description = $2, quantity = $3, unit_of_measure = $4,
                unit_price = $5, discount_amount = $6, tax_amount = $7, line_total = $8,
                sort_order = $9, updated_at = $10
            WHERE id = $11"#,
        )
        .bind(&item.sku)
        .bind(&item.description)
        .bind(item.quantity)
        .bind(&item.unit_of_measure)
        .bind(item.unit_price)
        .bind(item.discount_amount.unwrap_or_default())
        .bind(item.tax_amount.unwrap_or_default())
        .bind(line_total)
        .bind(item.sort_order.unwrap_or(0))
        .bind(now)
        .bind(item_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let row: InvoiceItemRow = sqlx::query_as("SELECT * FROM invoice_items WHERE id = $1")
            .bind(item_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let updated_item: InvoiceItem = row.into();

        Self::recalculate_tx(&mut tx, invoice_id).await?;
        let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), invoice_id).await?;
        let invoice_id_str = invoice_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            &mut tx,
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
        .await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(updated_item)
    }

    pub async fn remove_item_async(&self, item_id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let invoice_id: Uuid =
            sqlx::query_scalar("SELECT invoice_id FROM invoice_items WHERE id=$1")
                .bind(item_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        Self::require_draft_tx(&mut tx, invoice_id).await?;

        sqlx::query("DELETE FROM invoice_items WHERE id = $1")
            .bind(item_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        Self::recalculate_tx(&mut tx, invoice_id).await?;
        let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), invoice_id).await?;
        let invoice_id_str = invoice_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            &mut tx,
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
        .await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    pub async fn get_items_async(&self, invoice_id: Uuid) -> Result<Vec<InvoiceItem>> {
        self.get_invoice_items_async(invoice_id).await
    }

    pub async fn recalculate_invoice_async(&self, id: Uuid) -> Result<Invoice> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        Self::recalculate_tx(&mut tx, id).await?;
        let invoice = Self::fetch_invoice_in_tx(tx.as_mut(), id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(invoice)
    }

    pub async fn get_overdue_async(&self) -> Result<Vec<Invoice>> {
        self.list_async(InvoiceFilter { overdue_only: Some(true), ..Default::default() }).await
    }

    pub async fn count_async(&self, filter: InvoiceFilter) -> Result<u64> {
        let mut sql = "SELECT COUNT(*) FROM invoices WHERE 1=1".to_string();
        let mut param_count = 0;

        if filter.customer_id.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND customer_id = ${}", param_count));
        }
        if filter.status.is_some() {
            param_count += 1;
            sql.push_str(&format!(" AND status = ${}", param_count));
        }
        if filter.overdue_only.unwrap_or(false) {
            sql.push_str(" AND due_date < NOW() AND status NOT IN ('paid', 'voided')");
        }

        let mut query = sqlx::query_scalar::<_, i64>(&sql);

        if let Some(customer_id) = filter.customer_id {
            query = query.bind(customer_id);
        }
        if let Some(status) = filter.status {
            query = query.bind(status.to_string());
        }

        let count = query.fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(count as u64)
    }

    // ========================================================================
    // Batch Operations (async)
    // ========================================================================

    /// Create multiple invoices in a batch (async, non-atomic with partial success)
    pub async fn create_batch_async(
        &self,
        inputs: Vec<CreateInvoice>,
    ) -> Result<BatchResult<Invoice>> {
        validate_batch_size(&inputs)?;
        let mut result = BatchResult::with_capacity(inputs.len());

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_async(input).await {
                Ok(invoice) => result.record_success(invoice),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    /// Update multiple invoices in a batch (async, non-atomic with partial success)
    pub async fn update_batch_async(
        &self,
        updates: Vec<(Uuid, UpdateInvoice)>,
    ) -> Result<BatchResult<Invoice>> {
        validate_batch_size(&updates)?;
        let mut result = BatchResult::with_capacity(updates.len());

        for (index, (id, input)) in updates.into_iter().enumerate() {
            match self.update_async(id, input).await {
                Ok(invoice) => result.record_success(invoice),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    /// Delete multiple invoices in a batch (async, non-atomic with partial success)
    pub async fn delete_batch_async(&self, ids: Vec<Uuid>) -> Result<BatchResult<Uuid>> {
        validate_batch_size(&ids)?;
        let mut result = BatchResult::with_capacity(ids.len());

        for (index, id) in ids.into_iter().enumerate() {
            match self.delete_async(id).await {
                Ok(()) => result.record_success(id),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    /// Create multiple invoices in a batch atomically (async, all-or-nothing)
    pub async fn create_batch_atomic_async(
        &self,
        inputs: Vec<CreateInvoice>,
    ) -> Result<Vec<Invoice>> {
        validate_batch_size(&inputs)?;
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let mut invoices = Vec::with_capacity(inputs.len());

        for input in inputs {
            let id = Uuid::new_v4();
            let now = Utc::now();
            let invoice_number = generate_invoice_number();
            let invoice_date = input.invoice_date.unwrap_or(now);
            let due_date = input.due_date.unwrap_or_else(|| {
                invoice_date + chrono::Duration::days(input.days_until_due.unwrap_or(30) as i64)
            });
            let currency = resolve_currency_with_executor(input.currency, tx.as_mut()).await?;

            sqlx::query(
                r#"INSERT INTO invoices (
                    id, invoice_number, customer_id, order_id, status, invoice_type,
                    invoice_date, due_date, payment_terms, currency, billing_name, billing_email,
                    billing_address, billing_city, billing_state, billing_postal_code, billing_country,
                    subtotal, discount_amount, discount_percent, tax_amount, tax_rate, shipping_amount,
                    total, amount_paid, balance_due, po_number, notes, terms, footer, created_at, updated_at
                ) VALUES (
                    $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                    $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $30, $31, $32
                )"#,
            )
            .bind(id)
            .bind(&invoice_number)
            .bind(input.customer_id)
            .bind(input.order_id)
            .bind(InvoiceStatus::Draft.to_string())
            .bind(input.invoice_type.unwrap_or_default().to_string())
            .bind(invoice_date)
            .bind(due_date)
            .bind(&input.payment_terms)
            .bind(currency)
            .bind(&input.billing_name)
            .bind(&input.billing_email)
            .bind(&input.billing_address)
            .bind(&input.billing_city)
            .bind(&input.billing_state)
            .bind(&input.billing_postal_code)
            .bind(&input.billing_country)
            .bind(Decimal::ZERO)
            .bind(input.discount_amount.unwrap_or_default())
            .bind(input.discount_percent)
            .bind(input.tax_amount.unwrap_or_default())
            .bind(input.tax_rate)
            .bind(input.shipping_amount.unwrap_or_default())
            .bind(Decimal::ZERO)
            .bind(Decimal::ZERO)
            .bind(Decimal::ZERO)
            .bind(&input.po_number)
            .bind(&input.notes)
            .bind(&input.terms)
            .bind(&input.footer)
            .bind(now)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            // Add items
            let mut items = Vec::new();
            for (i, item) in input.items.into_iter().enumerate() {
                let item_id = Uuid::new_v4();
                let sort_order = item.sort_order.unwrap_or(i as i32);
                let line_total = item.quantity * item.unit_price
                    - item.discount_amount.unwrap_or_default()
                    + item.tax_amount.unwrap_or_default();

                sqlx::query(
                    r#"INSERT INTO invoice_items (
                        id, invoice_id, order_item_id, product_id, sku, description,
                        quantity, unit_of_measure, unit_price, discount_amount, tax_amount, line_total,
                        sort_order, created_at, updated_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)"#,
                )
                .bind(item_id)
                .bind(id)
                .bind(item.order_item_id)
                .bind(item.product_id)
                .bind(&item.sku)
                .bind(&item.description)
                .bind(item.quantity)
                .bind(&item.unit_of_measure)
                .bind(item.unit_price)
                .bind(item.discount_amount.unwrap_or_default())
                .bind(item.tax_amount.unwrap_or_default())
                .bind(line_total)
                .bind(sort_order)
                .bind(now)
                .bind(now)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;

                items.push(InvoiceItem {
                    id: item_id,
                    invoice_id: id.into(),
                    order_item_id: item.order_item_id,
                    product_id: item.product_id,
                    sku: item.sku,
                    description: item.description,
                    quantity: item.quantity,
                    unit_of_measure: item.unit_of_measure,
                    unit_price: item.unit_price,
                    discount_amount: item.discount_amount.unwrap_or_default(),
                    tax_amount: item.tax_amount.unwrap_or_default(),
                    line_total,
                    sort_order,
                    created_at: now,
                    updated_at: now,
                });
            }

            // Recalculate totals within transaction
            let subtotal: Decimal = sqlx::query_scalar(
                "SELECT COALESCE(SUM(line_total), 0) FROM invoice_items WHERE invoice_id = $1",
            )
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let discount_amount = input.discount_amount.unwrap_or_default();
            let tax_amount = input.tax_amount.unwrap_or_default();
            let shipping_amount = input.shipping_amount.unwrap_or_default();
            let total = subtotal - discount_amount + tax_amount + shipping_amount;
            let balance_due = total;

            sqlx::query(
                "UPDATE invoices SET subtotal = $1, total = $2, balance_due = $3 WHERE id = $4",
            )
            .bind(subtotal)
            .bind(total)
            .bind(balance_due)
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let id_str = id.to_string();
            super::kernel_outbox::record_outbox_fact(
                &mut tx,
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
                        "total": total.to_string(),
                        "balance_due": balance_due.to_string(),
                        "currency": currency.as_str(),
                        "item_count": items.len(),
                    }),
                },
            )
            .await?;

            invoices.push(Invoice {
                id: id.into(),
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
                subtotal,
                discount_amount,
                discount_percent: input.discount_percent,
                tax_amount,
                tax_rate: input.tax_rate,
                shipping_amount,
                total,
                amount_paid: Decimal::ZERO,
                balance_due,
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

        tx.commit().await.map_err(map_db_error)?;
        Ok(invoices)
    }

    /// Update multiple invoices in a batch atomically (async, all-or-nothing)
    pub async fn update_batch_atomic_async(
        &self,
        updates: Vec<(Uuid, UpdateInvoice)>,
    ) -> Result<Vec<Invoice>> {
        validate_batch_size(&updates)?;
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let mut invoices = Vec::with_capacity(updates.len());
        let now = Utc::now();

        for (id, input) in updates {
            Self::require_draft_tx(&mut tx, id).await?;
            // Get existing invoice with lock
            let existing_row: InvoiceRow =
                sqlx::query_as("SELECT * FROM invoices WHERE id = $1 FOR UPDATE")
                    .bind(id)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(map_db_error)?
                    .ok_or(CommerceError::NotFound)?;

            sqlx::query(
                r#"UPDATE invoices SET
                    due_date = $1, payment_terms = $2, billing_name = $3, billing_email = $4,
                    billing_address = $5, billing_city = $6, billing_state = $7, billing_postal_code = $8,
                    billing_country = $9, discount_amount = $10, discount_percent = $11, tax_amount = $12,
                    tax_rate = $13, shipping_amount = $14, po_number = $15, notes = $16, terms = $17,
                    footer = $18, updated_at = $19
                WHERE id = $20"#,
            )
            .bind(input.due_date.unwrap_or(existing_row.due_date))
            .bind(input.payment_terms.or(existing_row.payment_terms.clone()))
            .bind(input.billing_name.or(existing_row.billing_name.clone()))
            .bind(input.billing_email.or(existing_row.billing_email.clone()))
            .bind(input.billing_address.or(existing_row.billing_address.clone()))
            .bind(input.billing_city.or(existing_row.billing_city.clone()))
            .bind(input.billing_state.or(existing_row.billing_state.clone()))
            .bind(input.billing_postal_code.or(existing_row.billing_postal_code.clone()))
            .bind(input.billing_country.or(existing_row.billing_country.clone()))
            .bind(input.discount_amount.unwrap_or(existing_row.discount_amount))
            .bind(input.discount_percent.or(existing_row.discount_percent))
            .bind(input.tax_amount.unwrap_or(existing_row.tax_amount))
            .bind(input.tax_rate.or(existing_row.tax_rate))
            .bind(input.shipping_amount.unwrap_or(existing_row.shipping_amount))
            .bind(input.po_number.or(existing_row.po_number.clone()))
            .bind(input.notes.or(existing_row.notes.clone()))
            .bind(input.terms.or(existing_row.terms.clone()))
            .bind(input.footer.or(existing_row.footer.clone()))
            .bind(now)
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            // Recalculate totals
            let subtotal: Decimal = sqlx::query_scalar(
                "SELECT COALESCE(SUM(line_total), 0) FROM invoice_items WHERE invoice_id = $1",
            )
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let discount_amount = input.discount_amount.unwrap_or(existing_row.discount_amount);
            let tax_amount = input.tax_amount.unwrap_or(existing_row.tax_amount);
            let shipping_amount = input.shipping_amount.unwrap_or(existing_row.shipping_amount);
            let total = subtotal - discount_amount + tax_amount + shipping_amount;

            // Get current amount_paid to calculate balance
            let amount_paid: Decimal =
                sqlx::query_scalar("SELECT amount_paid FROM invoices WHERE id = $1")
                    .bind(id)
                    .fetch_one(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
            let balance_due = total - amount_paid;

            sqlx::query(
                "UPDATE invoices SET subtotal = $1, total = $2, balance_due = $3, updated_at = $4 WHERE id = $5",
            )
            .bind(subtotal)
            .bind(total)
            .bind(balance_due)
            .bind(now)
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            // Fetch updated invoice
            let updated_row: InvoiceRow = sqlx::query_as("SELECT * FROM invoices WHERE id = $1")
                .bind(id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;

            let items: Vec<InvoiceItemRow> = sqlx::query_as(
                "SELECT * FROM invoice_items WHERE invoice_id = $1 ORDER BY sort_order",
            )
            .bind(id)
            .fetch_all(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let updated_invoice =
                updated_row.into_invoice(items.into_iter().map(|r| r.into()).collect())?;
            let id_str = id.to_string();
            super::kernel_outbox::record_outbox_fact(
                &mut tx,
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
            .await?;
            invoices.push(updated_invoice);
        }

        tx.commit().await.map_err(map_db_error)?;
        Ok(invoices)
    }

    /// Delete multiple invoices in a batch atomically (async, all-or-nothing)
    pub async fn delete_batch_atomic_async(&self, ids: Vec<Uuid>) -> Result<()> {
        validate_batch_size(&ids)?;
        if ids.is_empty() {
            return Ok(());
        }
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        // Verify all invoices are in draft status before deleting. `FOR UPDATE`
        // holds every row this batch is about to decide on: without it a `send`
        // could commit between the check and the DELETE and the batch would
        // erase an invoice that had just entered AR aging. Ordered by id to
        // reduce the chance that two overlapping batches take the same rows in
        // opposite orders and deadlock.
        let statuses: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, status FROM invoices WHERE id = ANY($1) ORDER BY id FOR UPDATE",
        )
        .bind(&ids)
        .fetch_all(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        for (id, status) in &statuses {
            let parsed_status: InvoiceStatus = status.parse().map_err(|e| {
                CommerceError::DatabaseError(format!("Invalid invoice.status '{}': {}", status, e))
            })?;
            if parsed_status != InvoiceStatus::Draft {
                return Err(CommerceError::Conflict(format!(
                    "Invoice {} is not in draft status and cannot be deleted",
                    id
                )));
            }
        }

        // Delete invoice items first (foreign key constraint)
        sqlx::query("DELETE FROM invoice_items WHERE invoice_id = ANY($1)")
            .bind(&ids)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        // Delete invoices
        let deleted = sqlx::query("DELETE FROM invoices WHERE id = ANY($1)")
            .bind(&ids)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
        if deleted as usize != statuses.len() {
            return Err(CommerceError::DatabaseError(format!(
                "Expected {} invoice rows deleted in batch, affected {deleted}",
                statuses.len()
            )));
        }

        for (deleted_id, _) in &statuses {
            let id_str = deleted_id.to_string();
            super::kernel_outbox::record_outbox_fact(
                &mut tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "invoice.deleted",
                    aggregate_type: "invoice",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "invoice_id": &id_str,
                    }),
                },
            )
            .await?;
        }

        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    /// Get multiple invoices by IDs (async)
    pub async fn get_batch_async(&self, ids: Vec<Uuid>) -> Result<Vec<Invoice>> {
        validate_batch_size(&ids)?;

        let rows: Vec<InvoiceRow> = sqlx::query_as("SELECT * FROM invoices WHERE id = ANY($1)")
            .bind(&ids)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        let row_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let mut items_by_id = self.get_invoice_items_batch_async(&row_ids).await?;
        let mut invoices = Vec::with_capacity(rows.len());
        for row in rows {
            let items = items_by_id.remove(&row.id).unwrap_or_default();
            invoices.push(row.into_invoice(items)?);
        }

        Ok(invoices)
    }
}

impl InvoiceRepository for PgInvoiceRepository {
    fn create(&self, input: CreateInvoice) -> Result<Invoice> {
        super::block_on(self.create_async(input))
    }

    fn get(&self, id: InvoiceId) -> Result<Option<Invoice>> {
        super::block_on(self.get_async(id.into_uuid()))
    }

    fn get_by_number(&self, invoice_number: &str) -> Result<Option<Invoice>> {
        super::block_on(self.get_by_number_async(invoice_number))
    }

    fn update(&self, id: InvoiceId, input: UpdateInvoice) -> Result<Invoice> {
        super::block_on(self.update_async(id.into_uuid(), input))
    }

    fn list(&self, filter: InvoiceFilter) -> Result<Vec<Invoice>> {
        super::block_on(self.list_async(filter))
    }

    fn for_customer(&self, customer_id: CustomerId) -> Result<Vec<Invoice>> {
        super::block_on(self.for_customer_async(customer_id.into_uuid()))
    }

    fn for_order(&self, order_id: OrderId) -> Result<Vec<Invoice>> {
        super::block_on(self.for_order_async(order_id.into_uuid()))
    }

    fn delete(&self, id: InvoiceId) -> Result<()> {
        super::block_on(self.delete_async(id.into_uuid()))
    }

    fn send(&self, id: InvoiceId) -> Result<Invoice> {
        super::block_on(self.send_async(id.into_uuid()))
    }

    fn mark_viewed(&self, id: InvoiceId) -> Result<Invoice> {
        super::block_on(self.mark_viewed_async(id.into_uuid()))
    }

    fn record_payment(&self, id: InvoiceId, payment: RecordInvoicePayment) -> Result<Invoice> {
        super::block_on(self.record_payment_async(id.into_uuid(), payment))
    }

    fn void(&self, id: InvoiceId) -> Result<Invoice> {
        super::block_on(self.void_async(id.into_uuid()))
    }

    fn write_off(&self, id: InvoiceId) -> Result<Invoice> {
        super::block_on(self.write_off_async(id.into_uuid()))
    }

    fn dispute(&self, id: InvoiceId) -> Result<Invoice> {
        super::block_on(self.dispute_async(id.into_uuid()))
    }

    fn add_item(&self, invoice_id: InvoiceId, item: CreateInvoiceItem) -> Result<InvoiceItem> {
        super::block_on(self.add_item_async(invoice_id.into_uuid(), item))
    }

    fn update_item(&self, item_id: Uuid, item: CreateInvoiceItem) -> Result<InvoiceItem> {
        super::block_on(self.update_item_async(item_id, item))
    }

    fn remove_item(&self, item_id: Uuid) -> Result<()> {
        super::block_on(self.remove_item_async(item_id))
    }

    fn get_items(&self, invoice_id: InvoiceId) -> Result<Vec<InvoiceItem>> {
        super::block_on(self.get_items_async(invoice_id.into_uuid()))
    }

    fn recalculate(&self, id: InvoiceId) -> Result<Invoice> {
        super::block_on(self.recalculate_invoice_async(id.into_uuid()))
    }

    fn get_overdue(&self) -> Result<Vec<Invoice>> {
        super::block_on(self.get_overdue_async())
    }

    fn count(&self, filter: InvoiceFilter) -> Result<u64> {
        super::block_on(self.count_async(filter))
    }

    // === Batch Operations ===

    fn create_batch(&self, inputs: Vec<CreateInvoice>) -> Result<BatchResult<Invoice>> {
        super::block_on(self.create_batch_async(inputs))
    }

    fn create_batch_atomic(&self, inputs: Vec<CreateInvoice>) -> Result<Vec<Invoice>> {
        super::block_on(self.create_batch_atomic_async(inputs))
    }

    fn update_batch(
        &self,
        updates: Vec<(InvoiceId, UpdateInvoice)>,
    ) -> Result<BatchResult<Invoice>> {
        let raw_updates: Vec<(Uuid, UpdateInvoice)> =
            updates.into_iter().map(|(id, input)| (id.into_uuid(), input)).collect();
        super::block_on(self.update_batch_async(raw_updates))
    }

    fn update_batch_atomic(
        &self,
        updates: Vec<(InvoiceId, UpdateInvoice)>,
    ) -> Result<Vec<Invoice>> {
        let raw_updates: Vec<(Uuid, UpdateInvoice)> =
            updates.into_iter().map(|(id, input)| (id.into_uuid(), input)).collect();
        super::block_on(self.update_batch_atomic_async(raw_updates))
    }

    fn delete_batch(&self, ids: Vec<InvoiceId>) -> Result<BatchResult<Uuid>> {
        let raw_ids: Vec<Uuid> = ids.into_iter().map(|id| id.into_uuid()).collect();
        super::block_on(self.delete_batch_async(raw_ids))
    }

    fn delete_batch_atomic(&self, ids: Vec<InvoiceId>) -> Result<()> {
        let raw_ids: Vec<Uuid> = ids.into_iter().map(|id| id.into_uuid()).collect();
        super::block_on(self.delete_batch_atomic_async(raw_ids))
    }

    fn get_batch(&self, ids: Vec<InvoiceId>) -> Result<Vec<Invoice>> {
        let raw_ids: Vec<Uuid> = ids.into_iter().map(|id| id.into_uuid()).collect();
        super::block_on(self.get_batch_async(raw_ids))
    }
}
