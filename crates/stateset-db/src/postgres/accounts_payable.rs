//! PostgreSQL implementation for Accounts Payable

use super::{block_on, map_db_error, resolve_currency_with_executor};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use rust_decimal::Decimal;
use sqlx::postgres::PgPool;
use sqlx::{FromRow, Postgres, QueryBuilder};
use stateset_core::{
    AccountsPayableRepository, ApAgingSummary, BatchResult, Bill, BillFilter, BillItem,
    BillPayment, BillPaymentFilter, BillStatus, CommerceError, CreateBill, CreateBillItem,
    CreateBillPayment, CreatePaymentRun, CurrencyCode, PaymentAllocation, PaymentMethodAP,
    PaymentRun, PaymentRunFilter, PaymentRunStatus, PaymentStatusAP, Result, SupplierApSummary,
    UpdateBill, generate_ap_payment_number, generate_bill_number, generate_payment_run_number,
    validate_batch_size,
};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PgAccountsPayableRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct BillRow {
    id: Uuid,
    bill_number: String,
    supplier_id: Uuid,
    supplier_name: Option<String>,
    purchase_order_id: Option<Uuid>,
    status: String,
    bill_date: NaiveDate,
    due_date: NaiveDate,
    payment_terms: Option<String>,
    subtotal: Decimal,
    tax_amount: Decimal,
    shipping_amount: Decimal,
    discount_amount: Decimal,
    total_amount: Decimal,
    amount_paid: Decimal,
    amount_due: Decimal,
    currency: CurrencyCode,
    reference_number: Option<String>,
    memo: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    match_override_reason: Option<String>,
    created_by: Option<String>,
    approved_by: Option<String>,
}

#[derive(FromRow)]
struct BillItemRow {
    id: Uuid,
    bill_id: Uuid,
    line_number: i32,
    description: String,
    account_code: Option<String>,
    quantity: Decimal,
    unit_price: Decimal,
    amount: Decimal,
    tax_rate: Option<Decimal>,
    tax_amount: Decimal,
    po_line_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct PaymentRow {
    id: Uuid,
    payment_number: String,
    supplier_id: Uuid,
    payment_date: NaiveDate,
    payment_method: String,
    amount: Decimal,
    currency: CurrencyCode,
    reference_number: Option<String>,
    bank_account: Option<String>,
    check_number: Option<String>,
    memo: Option<String>,
    status: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct PaymentAllocationRow {
    id: Uuid,
    payment_id: Uuid,
    bill_id: Uuid,
    amount: Decimal,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct PaymentRunRow {
    id: Uuid,
    run_number: String,
    status: String,
    payment_date: NaiveDate,
    payment_method: String,
    currency: Option<CurrencyCode>,
    total_amount: Decimal,
    payment_count: i32,
    notes: Option<String>,
    created_by: Option<String>,
    approved_by: Option<String>,
    approved_at: Option<DateTime<Utc>>,
    processed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl PgAccountsPayableRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_bill(row: BillRow) -> Result<Bill> {
        let BillRow {
            id,
            bill_number,
            supplier_id,
            supplier_name,
            purchase_order_id,
            status,
            bill_date,
            due_date,
            payment_terms,
            subtotal,
            tax_amount,
            shipping_amount,
            discount_amount,
            total_amount,
            amount_paid,
            amount_due,
            currency,
            reference_number,
            memo,
            match_override_reason,
            created_by,
            approved_by,
            created_at,
            updated_at,
        } = row;

        let status: BillStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid bill.status '{}': {}", status, e))
        })?;

        Ok(Bill {
            id,
            bill_number,
            supplier_id,
            supplier_name,
            purchase_order_id,
            status,
            bill_date: from_date(bill_date),
            due_date: from_date(due_date),
            payment_terms,
            subtotal,
            tax_amount,
            shipping_amount,
            discount_amount,
            total_amount,
            amount_paid,
            amount_due,
            currency,
            reference_number,
            memo,
            match_override_reason,
            created_by,
            approved_by,
            created_at,
            updated_at,
        })
    }

    fn row_to_bill_item(row: BillItemRow) -> BillItem {
        BillItem {
            id: row.id,
            bill_id: row.bill_id,
            line_number: row.line_number,
            description: row.description,
            account_code: row.account_code,
            quantity: row.quantity,
            unit_price: row.unit_price,
            amount: row.amount,
            tax_rate: row.tax_rate,
            tax_amount: row.tax_amount,
            po_line_id: row.po_line_id,
            created_at: row.created_at,
        }
    }

    fn row_to_payment(row: PaymentRow) -> Result<BillPayment> {
        let PaymentRow {
            id,
            payment_number,
            supplier_id,
            payment_date,
            payment_method,
            amount,
            currency,
            reference_number,
            bank_account,
            check_number,
            memo,
            status,
            created_at,
            updated_at,
        } = row;

        let payment_method: PaymentMethodAP = payment_method.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid bill_payment.payment_method '{}': {}",
                payment_method, e
            ))
        })?;
        let status: PaymentStatusAP = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid bill_payment.status '{}': {}", status, e))
        })?;

        Ok(BillPayment {
            id,
            payment_number,
            supplier_id,
            payment_date: from_date(payment_date),
            payment_method,
            amount,
            currency,
            reference_number,
            bank_account,
            check_number,
            memo,
            status,
            created_at,
            updated_at,
        })
    }

    const fn row_to_payment_allocation(row: PaymentAllocationRow) -> PaymentAllocation {
        PaymentAllocation {
            id: row.id,
            payment_id: row.payment_id,
            bill_id: row.bill_id,
            amount: row.amount,
            created_at: row.created_at,
        }
    }

    fn row_to_payment_run(row: PaymentRunRow) -> Result<PaymentRun> {
        let PaymentRunRow {
            id,
            run_number,
            status,
            payment_date,
            payment_method,
            currency,
            total_amount,
            payment_count,
            notes,
            created_by,
            approved_by,
            approved_at,
            processed_at,
            created_at,
            updated_at,
        } = row;

        let status: PaymentRunStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid payment_run.status '{}': {}", status, e))
        })?;
        let payment_method: PaymentMethodAP = payment_method.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid payment_run.payment_method '{}': {}",
                payment_method, e
            ))
        })?;

        Ok(PaymentRun {
            id,
            run_number,
            status,
            payment_date: from_date(payment_date),
            payment_method,
            currency,
            total_amount,
            payment_count,
            notes,
            created_by,
            approved_by,
            approved_at,
            processed_at,
            created_at,
            updated_at,
        })
    }

    async fn recalculate_bill_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        bill_id: Uuid,
    ) -> Result<()> {
        let (shipping_amount, discount_amount): (Decimal, Decimal) = sqlx::query_as(
            "SELECT shipping_amount, discount_amount FROM ap_bills WHERE id=$1 FOR UPDATE",
        )
        .bind(bill_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let (subtotal, tax_amount): (Decimal, Decimal) = sqlx::query_as(
            "SELECT COALESCE(SUM(amount), 0), COALESCE(SUM(tax_amount), 0)
             FROM ap_bill_items
             WHERE bill_id = $1",
        )
        .bind(bill_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let total = subtotal + tax_amount + shipping_amount - discount_amount;

        let (amount_paid,): (Decimal,) = sqlx::query_as(
            "SELECT COALESCE(SUM(a.amount), 0)
             FROM ap_payment_allocations a
             JOIN ap_payments p ON p.id = a.payment_id
             WHERE a.bill_id = $1
               AND p.status NOT IN ('voided', 'failed')",
        )
        .bind(bill_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let credits = super::ap_settlement::bill_credits(tx, bill_id).await?;
        let amount_paid = amount_paid
            .checked_add(credits)
            .ok_or_else(|| CommerceError::ValidationError("Bill settlement overflow".into()))?;
        let amount_due = total - amount_paid;

        sqlx::query(
            "UPDATE ap_bills
             SET subtotal = $1, tax_amount = $2, total_amount = $3, amount_paid = $4, amount_due = $5
             WHERE id = $6",
        )
        .bind(subtotal)
        .bind(tax_amount)
        .bind(total)
        .bind(amount_paid)
        .bind(amount_due)
        .bind(bill_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        Ok(())
    }

    pub async fn create_bill_async(&self, input: CreateBill) -> Result<Bill> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_bill_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    fn validate_bill_item(item: &CreateBillItem) -> Result<()> {
        if item.description.trim().is_empty() {
            return Err(CommerceError::ValidationError("Bill item description is required".into()));
        }
        if item.quantity <= Decimal::ZERO {
            return Err(CommerceError::ValidationError(
                "Bill item quantity must be greater than zero".into(),
            ));
        }
        if item.unit_price < Decimal::ZERO {
            return Err(CommerceError::ValidationError(
                "Bill item unit_price must be non-negative".into(),
            ));
        }
        if let Some(rate) = item.tax_rate
            && (rate < Decimal::ZERO || rate > Decimal::from(100))
        {
            return Err(CommerceError::ValidationError(
                "Bill item tax_rate must be between 0 and 100".into(),
            ));
        }
        Ok(())
    }

    pub(super) async fn create_bill_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateBill,
    ) -> Result<Bill> {
        if input.supplier_id.is_nil() {
            return Err(CommerceError::ValidationError("supplier_id must not be nil".into()));
        }
        if let Some(bd) = input.bill_date
            && input.due_date.date_naive() < bd.date_naive()
        {
            return Err(CommerceError::ValidationError(
                "Bill due_date cannot be earlier than bill_date".into(),
            ));
        }
        for item in &input.items {
            Self::validate_bill_item(item)?;
        }
        if let Some(po_id) = input.purchase_order_id {
            let po_supplier: Option<Uuid> =
                sqlx::query_scalar("SELECT supplier_id FROM purchase_orders WHERE id = $1")
                    .bind(po_id)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
            let Some(po_supplier_id) = po_supplier else {
                return Err(CommerceError::ValidationError(format!(
                    "Purchase order {po_id} not found"
                )));
            };
            if po_supplier_id != input.supplier_id {
                return Err(CommerceError::ValidationError(
                    "Bill supplier_id does not match purchase order supplier".into(),
                ));
            }
        }
        if let Some(ref ref_num) = input.reference_number
            && !ref_num.trim().is_empty()
        {
            let duplicate: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ap_bills WHERE supplier_id = $1 AND reference_number IS NOT NULL AND LOWER(TRIM(reference_number)) = LOWER(TRIM($2)) AND status <> 'cancelled' LIMIT 1",
            )
            .bind(input.supplier_id)
            .bind(ref_num)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            if duplicate.is_some() {
                return Err(CommerceError::Conflict(format!(
                    "Duplicate bill reference_number '{}' for supplier {}",
                    ref_num.trim(),
                    input.supplier_id
                )));
            }
        }
        let now = Utc::now();
        let id = Uuid::new_v4();
        let bill_number = input.bill_number.unwrap_or_else(generate_bill_number);
        let bill_date = to_date(input.bill_date.unwrap_or(now));
        let due_date = to_date(input.due_date);

        // Header, every line, and the recalculated totals commit together: a
        // failing line insert must not leave a partial draft bill behind
        // (previously each item was added in its own transaction, so a 5-line
        // bill could persist with 3 lines and an understated total).
        let currency = resolve_currency_with_executor(input.currency, tx.as_mut()).await?;
        sqlx::query(
            r#"
            INSERT INTO ap_bills (id, bill_number, supplier_id, purchase_order_id, status, bill_date, due_date,
             payment_terms, currency, reference_number, memo, created_at, updated_at, created_by)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$12,$13)
            "#,
        )
        .bind(id)
        .bind(&bill_number)
        .bind(input.supplier_id)
        .bind(input.purchase_order_id)
        .bind(BillStatus::Draft.to_string())
        .bind(bill_date)
        .bind(due_date)
        .bind(&input.payment_terms)
        .bind(currency)
        .bind(&input.reference_number)
        .bind(&input.memo)
        .bind(now)
        .bind(&input.created_by)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        for item in &input.items {
            Self::insert_bill_item_tx(tx, Uuid::new_v4(), id, item, now).await?;
        }

        Self::recalculate_bill_tx(tx, id).await?;

        let row = sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE id = $1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let bill = Self::row_to_bill(row)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "bill.created",
                aggregate_type: "bill",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "bill_number": bill.bill_number,
                    "supplier_id": bill.supplier_id,
                    "purchase_order_id": bill.purchase_order_id,
                    "currency": bill.currency,
                    "total_amount": bill.total_amount.to_string(),
                    "item_count": input.items.len(),
                    "status": bill.status.to_string(),
                }),
            },
        )
        .await?;
        Ok(bill)
    }

    pub async fn get_bill_async(&self, id: Uuid) -> Result<Option<Bill>> {
        let row = sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_bill).transpose()
    }

    pub async fn get_bill_by_number_async(&self, number: &str) -> Result<Option<Bill>> {
        let row = sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE bill_number = $1")
            .bind(number)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_bill).transpose()
    }

    pub async fn update_bill_async(&self, id: Uuid, input: UpdateBill) -> Result<Bill> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let bill = Self::update_bill_tx(&mut tx, id, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(bill)
    }

    pub(super) async fn update_bill_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        input: UpdateBill,
    ) -> Result<Bill> {
        let due_date = input.due_date.map(to_date);
        let id_str = id.to_string();

        let existing_row =
            sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let existing = Self::row_to_bill(existing_row)?;
        if matches!(existing.status, BillStatus::Paid | BillStatus::Cancelled) {
            return Err(CommerceError::Conflict(format!(
                "Cannot update bill in {} status",
                existing.status
            )));
        }
        if let Some(ref ref_num) = input.reference_number
            && !ref_num.trim().is_empty()
        {
            let duplicate: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ap_bills WHERE supplier_id = $1 AND id <> $2 AND reference_number IS NOT NULL AND LOWER(TRIM(reference_number)) = LOWER(TRIM($3)) AND status <> 'cancelled' LIMIT 1",
            )
            .bind(existing.supplier_id)
            .bind(id)
            .bind(ref_num)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            if duplicate.is_some() {
                return Err(CommerceError::Conflict(format!(
                    "Duplicate bill reference_number '{}' for supplier {}",
                    ref_num.trim(),
                    existing.supplier_id
                )));
            }
        }

        let updated = sqlx::query(
            r#"
            UPDATE ap_bills SET
                due_date = COALESCE($1, due_date),
                payment_terms = COALESCE($2, payment_terms),
                reference_number = COALESCE($3, reference_number),
                memo = COALESCE($4, memo)
            WHERE id = $5
            "#,
        )
        .bind(due_date)
        .bind(&input.payment_terms)
        .bind(&input.reference_number)
        .bind(&input.memo)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if updated.rows_affected() != 1 {
            return Err(CommerceError::NotFound);
        }

        let row = sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE id = $1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let bill = Self::row_to_bill(row)?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "bill.updated",
                aggregate_type: "bill",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "due_date": bill.due_date.to_rfc3339(),
                    "payment_terms": bill.payment_terms,
                    "status": bill.status.to_string(),
                }),
            },
        )
        .await?;

        Ok(bill)
    }

    pub async fn list_bills_async(&self, filter: BillFilter) -> Result<Vec<Bill>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM ap_bills WHERE 1=1");

        if let Some(supplier_id) = filter.supplier_id {
            builder.push(" AND supplier_id = ").push_bind(supplier_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(purchase_order_id) = filter.purchase_order_id {
            builder.push(" AND purchase_order_id = ").push_bind(purchase_order_id);
        }
        if filter.overdue_only == Some(true) {
            builder.push(
                " AND due_date < CURRENT_DATE AND status IN ('approved', 'partially_paid', 'overdue')",
            );
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND bill_date >= ").push_bind(to_date(from_date));
        }
        if let Some(to_date_value) = filter.to_date {
            builder.push(" AND bill_date <= ").push_bind(to_date(to_date_value));
        }
        if let Some(min_amount) = filter.min_amount {
            builder.push(" AND total_amount >= ").push_bind(min_amount);
        }
        if let Some(max_amount) = filter.max_amount {
            builder.push(" AND total_amount <= ").push_bind(max_amount);
        }

        builder.push(" ORDER BY due_date");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<BillRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_bill).collect::<Result<Vec<_>>>()
    }

    /// Delete a bill, but only while it is still a draft.
    ///
    /// Status-guarded DELETE, like `approve_bill_async` / `cancel_bill_async`:
    /// reading the status on the pool and then deleting unconditionally decided
    /// on a value nobody held, so an approval that committed in between was
    /// erased along with the bill it had just approved. The existence probe runs
    /// only when the guard matched nothing, and only to tell "gone" from "not a
    /// draft any more".
    pub async fn delete_bill_async(&self, id: Uuid) -> Result<()> {
        let id_str = id.to_string();
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let deleted = sqlx::query("DELETE FROM ap_bills WHERE id = $1 AND status = $2")
            .bind(id)
            .bind(BillStatus::Draft.to_string())
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        if deleted.rows_affected() == 0 {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM ap_bills WHERE id = $1)")
                    .bind(id)
                    .fetch_one(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
            return Err(if exists {
                CommerceError::Conflict("Can only delete draft bills".into())
            } else {
                CommerceError::NotFound
            });
        }

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "bill.deleted",
                aggregate_type: "bill",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                }),
            },
        )
        .await?;

        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    pub async fn approve_bill_async(&self, id: Uuid) -> Result<Bill> {
        self.approve_bill_checked(id, None, None).await
    }
    pub async fn approve_bill_with_override_async(&self, id: Uuid, reason: &str) -> Result<Bill> {
        self.approve_bill_checked(id, Some(reason), None).await
    }
    async fn approve_bill_checked(
        &self,
        id: Uuid,
        reason: Option<&str>,
        actor: Option<&str>,
    ) -> Result<Bill> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let bill = Self::approve_bill_tx(&mut tx, &self.pool, id, reason, actor).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(bill)
    }

    async fn read_bill_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Bill> {
        let row = sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE id=$1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        Self::row_to_bill(row)
    }

    pub(super) async fn approve_bill_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        pool: &PgPool,
        id: Uuid,
        reason: Option<&str>,
        actor: Option<&str>,
    ) -> Result<Bill> {
        super::ap_match::approve(tx, id, reason, actor).await?;
        if super::general_ledger::PgGeneralLedgerRepository::get_auto_posting_config_tx(tx)
            .await?
            .is_some()
        {
            super::general_ledger::PgGeneralLedgerRepository::new(pool.clone())
                .auto_post_bill_tx(tx, id)
                .await?;
        }
        Self::read_bill_tx(tx, id).await
    }

    pub async fn cancel_bill_async(&self, id: Uuid) -> Result<Bill> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = self.cancel_bill_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn cancel_bill_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Bill> {
        Self::recalculate_bill_tx(tx, id).await?;
        let paid: Decimal = sqlx::query_scalar("SELECT amount_paid FROM ap_bills WHERE id=$1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        if !paid.is_zero() {
            return Err(CommerceError::Conflict(
                "Release all bill payments and credits before cancellation".into(),
            ));
        }
        // A bill with payments applied (paid/partially paid) or already
        // cancelled cannot be cancelled; void the payments first.
        let updated = sqlx::query(
            "UPDATE ap_bills SET status = $1 WHERE id = $2
             AND status IN ('draft','pending','approved','overdue','disputed')",
        )
        .bind(BillStatus::Cancelled.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(
                "Bill not found or not in a cancellable status".into(),
            ));
        }

        super::ledger_reversal::reverse_source(
            tx,
            &super::general_ledger::PgGeneralLedgerRepository::new(self.pool.clone()),
            "bill",
            id,
            chrono::Utc::now().date_naive(),
        )
        .await?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "bill.cancelled",
                aggregate_type: "bill",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "status": BillStatus::Cancelled.to_string(),
                }),
            },
        )
        .await?;
        Self::read_bill_tx(tx, id).await
    }

    pub async fn dispute_bill_async(&self, id: Uuid) -> Result<Bill> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::dispute_bill_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn dispute_bill_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Bill> {
        let id_str = id.to_string();
        // Only an open (unpaid or partially paid) bill can be disputed — never a
        // cancelled or fully paid one.
        let updated = sqlx::query(
            "UPDATE ap_bills SET disputed_from_status = status, updated_at=CURRENT_TIMESTAMP, status = $1 WHERE id = $2
             AND status IN ('draft','pending','approved','partially_paid','overdue')",
        )
        .bind(BillStatus::Disputed.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(
                "Bill not found or not in a disputable status".into(),
            ));
        }

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "bill.disputed",
                aggregate_type: "bill",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "status": BillStatus::Disputed.to_string(),
                }),
            },
        )
        .await?;
        Self::read_bill_tx(tx, id).await
    }

    pub async fn resolve_bill_dispute_async(&self, id: Uuid) -> Result<Bill> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let bill = Self::resolve_dispute_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(bill)
    }

    pub(super) async fn resolve_dispute_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Bill> {
        Self::recalculate_bill_tx(tx, id).await?;
        super::ap_settlement::resolve_dispute(tx, id).await?;
        Self::read_bill_tx(tx, id).await
    }
    pub async fn get_bill_items_async(&self, bill_id: Uuid) -> Result<Vec<BillItem>> {
        let rows = sqlx::query_as::<_, BillItemRow>(
            "SELECT * FROM ap_bill_items WHERE bill_id = $1 ORDER BY line_number",
        )
        .bind(bill_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(rows.into_iter().map(Self::row_to_bill_item).collect())
    }

    pub async fn add_bill_item_async(
        &self,
        bill_id: Uuid,
        item: CreateBillItem,
    ) -> Result<BillItem> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let created = Self::add_bill_item_tx(&mut tx, bill_id, item).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(created)
    }

    pub(super) async fn add_bill_item_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        bill_id: Uuid,
        item: CreateBillItem,
    ) -> Result<BillItem> {
        let now = Utc::now();
        let id = Uuid::new_v4();

        let status: (String,) =
            sqlx::query_as("SELECT status FROM ap_bills WHERE id = $1 FOR UPDATE")
                .bind(bill_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let bill_status: BillStatus = status.0.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid bill status '{}' while adding bill item: {}",
                status.0, e
            ))
        })?;
        if !matches!(bill_status, BillStatus::Draft | BillStatus::Pending) {
            return Err(CommerceError::Conflict(format!(
                "Cannot add items to a bill in status '{}'; only draft or pending bills may be edited",
                status.0
            )));
        }

        Self::validate_bill_item(&item)?;
        Self::insert_bill_item_tx(tx, id, bill_id, &item, now).await?;
        Self::recalculate_bill_tx(tx, bill_id).await?;

        let row = sqlx::query_as::<_, BillItemRow>("SELECT * FROM ap_bill_items WHERE id = $1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        Ok(Self::row_to_bill_item(row))
    }

    /// Insert one bill line (next line number, computed amounts) on the given
    /// transaction. Status guards are the caller's responsibility.
    async fn insert_bill_item_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        item_id: Uuid,
        bill_id: Uuid,
        item: &CreateBillItem,
        now: DateTime<Utc>,
    ) -> Result<()> {
        // `line_number` is INTEGER (INT4), so `MAX(line_number) + 1` is INT4 —
        // decode it as i32, not i64 (an i64 decode fails with a type mismatch and
        // was breaking every bill-item insert on Postgres).
        let line_number: (i32,) = sqlx::query_as(
            "SELECT COALESCE(MAX(line_number), 0) + 1 FROM ap_bill_items WHERE bill_id = $1",
        )
        .bind(bill_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let amount = item.quantity * item.unit_price;
        let tax_amount =
            item.tax_rate.map(|r| amount * r / Decimal::from(100)).unwrap_or(Decimal::ZERO);

        sqlx::query(
            r#"
            INSERT INTO ap_bill_items (id, bill_id, line_number, description, account_code, quantity, unit_price, amount, tax_rate, tax_amount, po_line_id, created_at)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)
            "#,
        )
        .bind(item_id)
        .bind(bill_id)
        .bind(line_number.0)
        .bind(&item.description)
        .bind(&item.account_code)
        .bind(item.quantity)
        .bind(item.unit_price)
        .bind(amount)
        .bind(item.tax_rate)
        .bind(tax_amount)
        .bind(item.po_line_id)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let bill_str = bill_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "bill.item_added",
                aggregate_type: "bill",
                aggregate_id: &bill_str,
                payload: serde_json::json!({
                    "bill_id": bill_id,
                    "item_id": item_id,
                    "line_number": line_number.0,
                    "amount": amount.to_string(),
                    "tax_amount": tax_amount.to_string(),
                }),
            },
        )
        .await?;
        Ok(())
    }

    pub async fn remove_bill_item_async(&self, item_id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        Self::remove_bill_item_tx(&mut tx, item_id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    pub(super) async fn remove_bill_item_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        item_id: Uuid,
    ) -> Result<Uuid> {
        let row = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT b.id, b.status FROM ap_bill_items i
             JOIN ap_bills b ON b.id = i.bill_id
             WHERE i.id = $1
             FOR UPDATE OF b",
        )
        .bind(item_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;

        let bill_status: BillStatus = row.1.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid bill status '{}' while removing bill item: {}",
                row.1, e
            ))
        })?;
        if !matches!(bill_status, BillStatus::Draft | BillStatus::Pending) {
            return Err(CommerceError::Conflict(format!(
                "Cannot remove items from a bill in status '{}'; only draft or pending bills may be edited",
                row.1
            )));
        }

        let deleted = sqlx::query("DELETE FROM ap_bill_items WHERE id = $1")
            .bind(item_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        if deleted.rows_affected() != 1 {
            return Err(CommerceError::NotFound);
        }

        Self::recalculate_bill_tx(tx, row.0).await?;

        let bill_str = row.0.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "bill.item_removed",
                aggregate_type: "bill",
                aggregate_id: &bill_str,
                payload: serde_json::json!({
                    "bill_id": bill_str,
                    "item_id": item_id,
                }),
            },
        )
        .await?;

        Ok(row.0)
    }

    pub async fn count_bills_async(&self, filter: BillFilter) -> Result<u64> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM ap_bills WHERE 1=1");

        if let Some(supplier_id) = filter.supplier_id {
            builder.push(" AND supplier_id = ").push_bind(supplier_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        // The remaining predicates mirror `list_bills_async` exactly so a filtered
        // count always matches the filtered list (previously purchase_order_id,
        // the date range, and min/max amount were dropped here).
        if let Some(purchase_order_id) = filter.purchase_order_id {
            builder.push(" AND purchase_order_id = ").push_bind(purchase_order_id);
        }
        if filter.overdue_only == Some(true) {
            builder.push(
                " AND due_date < CURRENT_DATE AND status IN ('approved', 'partially_paid', 'overdue')",
            );
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND bill_date >= ").push_bind(to_date(from_date));
        }
        if let Some(to_date_value) = filter.to_date {
            builder.push(" AND bill_date <= ").push_bind(to_date(to_date_value));
        }
        if let Some(min_amount) = filter.min_amount {
            builder.push(" AND total_amount >= ").push_bind(min_amount);
        }
        if let Some(max_amount) = filter.max_amount {
            builder.push(" AND total_amount <= ").push_bind(max_amount);
        }

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    pub async fn get_overdue_bills_async(&self) -> Result<Vec<Bill>> {
        self.list_bills_async(BillFilter { overdue_only: Some(true), ..Default::default() }).await
    }

    pub async fn get_bills_due_soon_async(&self, days: i32) -> Result<Vec<Bill>> {
        let rows = sqlx::query_as::<_, BillRow>(
            "SELECT * FROM ap_bills WHERE due_date <= CURRENT_DATE + $1 AND status IN ('approved', 'partially_paid', 'overdue') ORDER BY due_date",
        )
        .bind(days)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_bill).collect::<Result<Vec<_>>>()
    }

    pub async fn create_payment_async(&self, input: CreateBillPayment) -> Result<BillPayment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_payment_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn create_payment_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateBillPayment,
    ) -> Result<BillPayment> {
        let CreateBillPayment {
            supplier_id,
            payment_date,
            payment_method,
            amount,
            currency,
            reference_number,
            bank_account,
            check_number,
            memo,
            allocations,
        } = input;

        if amount <= Decimal::ZERO {
            return Err(CommerceError::ValidationError(
                "Payment amount must be greater than zero".to_string(),
            ));
        }
        if allocations.is_empty() {
            return Err(CommerceError::ValidationError(
                "At least one payment allocation is required".to_string(),
            ));
        }

        let now = Utc::now();
        let id = Uuid::new_v4();
        let payment_number = generate_ap_payment_number();
        let payment_date = to_date(payment_date.unwrap_or(now));

        let mut allocation_total = Decimal::ZERO;
        let mut allocations_by_bill: BTreeMap<Uuid, Decimal> = BTreeMap::new();
        for alloc in &allocations {
            if alloc.amount <= Decimal::ZERO {
                return Err(CommerceError::ValidationError(
                    "Allocation amount must be greater than zero".to_string(),
                ));
            }
            allocation_total += alloc.amount;
            *allocations_by_bill.entry(alloc.bill_id).or_insert(Decimal::ZERO) += alloc.amount;
        }
        if allocation_total != amount {
            return Err(CommerceError::ValidationError(
                "Payment amount must equal allocation total".to_string(),
            ));
        }

        let mut payment_currency = currency;
        for (bill_id, allocated_amount) in &allocations_by_bill {
            let bill =
                sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE id = $1 FOR UPDATE")
                    .bind(*bill_id)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(map_db_error)?
                    .ok_or(CommerceError::NotFound)?;

            if payment_currency.is_some_and(|code| code != bill.currency) {
                return Err(CommerceError::ValidationError("Payment allocations must use the bill currency; create separate payments for different currencies".into()));
            }
            payment_currency = Some(bill.currency);
            if bill.supplier_id != supplier_id {
                return Err(CommerceError::ValidationError(
                    "Allocation bill supplier does not match payment supplier".to_string(),
                ));
            }

            let bill_status: BillStatus = bill.status.parse().map_err(|e| {
                CommerceError::DatabaseError(format!(
                    "Invalid bill status '{}' while creating payment: {}",
                    bill.status, e
                ))
            })?;
            if !matches!(
                bill_status,
                BillStatus::Approved | BillStatus::PartiallyPaid | BillStatus::Overdue
            ) {
                return Err(CommerceError::ValidationError(
                    "Bill is not in a payable status".to_string(),
                ));
            }
            if *allocated_amount > bill.amount_due {
                return Err(CommerceError::ValidationError(
                    "Allocation amount exceeds bill amount due".to_string(),
                ));
            }
        }

        let currency = payment_currency
            .ok_or_else(|| CommerceError::ValidationError("Payment has no bill currency".into()))?;
        sqlx::query(
            r#"
            INSERT INTO ap_payments (
                id, payment_number, supplier_id, payment_date, payment_method, amount, currency,
                reference_number, bank_account, check_number, memo, status, created_at, updated_at
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$13)
            "#,
        )
        .bind(id)
        .bind(&payment_number)
        .bind(supplier_id)
        .bind(payment_date)
        .bind(payment_method.to_string())
        .bind(amount)
        .bind(currency)
        .bind(&reference_number)
        .bind(&bank_account)
        .bind(&check_number)
        .bind(&memo)
        .bind(PaymentStatusAP::Pending.to_string())
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        for alloc in &allocations {
            let alloc_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ap_payment_allocations (id, payment_id, bill_id, amount, created_at) VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(alloc_id)
            .bind(id)
            .bind(alloc.bill_id)
            .bind(alloc.amount)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }

        for alloc in &allocations {
            Self::recalculate_bill_tx(tx, alloc.bill_id).await?;

            let bill = sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE id = $1")
                .bind(alloc.bill_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            let existing_status: BillStatus = bill.status.parse().map_err(|e| {
                CommerceError::DatabaseError(format!(
                    "Invalid bill status '{}' while creating payment: {}",
                    bill.status, e
                ))
            })?;
            let new_status = if bill.amount_due <= Decimal::ZERO {
                BillStatus::Paid
            } else if bill.amount_paid > Decimal::ZERO {
                BillStatus::PartiallyPaid
            } else {
                existing_status
            };

            sqlx::query("UPDATE ap_bills SET status = $1 WHERE id = $2")
                .bind(new_status.to_string())
                .bind(alloc.bill_id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        }

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ap_payment.created",
                aggregate_type: "ap_payment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "payment_number": payment_number,
                    "supplier_id": supplier_id,
                    "amount": amount.to_string(),
                    "currency": currency,
                    "payment_method": payment_method.to_string(),
                    "allocation_count": allocations.len(),
                    "status": PaymentStatusAP::Pending.to_string(),
                }),
            },
        )
        .await?;
        Self::read_payment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn get_payment_async(&self, id: Uuid) -> Result<Option<BillPayment>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::read_payment_on(&mut conn, id).await
    }

    async fn read_payment_on(
        conn: &mut sqlx::PgConnection,
        id: Uuid,
    ) -> Result<Option<BillPayment>> {
        let row = sqlx::query_as::<_, PaymentRow>("SELECT * FROM ap_payments WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_payment).transpose()
    }

    pub async fn get_payment_by_number_async(&self, number: &str) -> Result<Option<BillPayment>> {
        let row =
            sqlx::query_as::<_, PaymentRow>("SELECT * FROM ap_payments WHERE payment_number = $1")
                .bind(number)
                .fetch_optional(&self.pool)
                .await
                .map_err(map_db_error)?;

        row.map(Self::row_to_payment).transpose()
    }

    pub async fn list_payments_async(&self, filter: BillPaymentFilter) -> Result<Vec<BillPayment>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM ap_payments WHERE 1=1");

        if let Some(supplier_id) = filter.supplier_id {
            builder.push(" AND supplier_id = ").push_bind(supplier_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(method) = filter.payment_method {
            builder.push(" AND payment_method = ").push_bind(method.to_string());
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND payment_date >= ").push_bind(to_date(from_date));
        }
        if let Some(to_date_value) = filter.to_date {
            builder.push(" AND payment_date <= ").push_bind(to_date(to_date_value));
        }

        builder.push(" ORDER BY payment_date DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<PaymentRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_payment).collect::<Result<Vec<_>>>()
    }

    async fn release_payment_allocations_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<usize> {
        let allocations = sqlx::query_as::<_, PaymentAllocationRow>(
            "SELECT * FROM ap_payment_allocations WHERE payment_id = $1",
        )
        .bind(id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let allocation_count = allocations.len();
        sqlx::query("DELETE FROM ap_payment_allocations WHERE payment_id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        for alloc in allocations {
            Self::recalculate_bill_tx(tx, alloc.bill_id).await?;

            let bill = sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE id = $1")
                .bind(alloc.bill_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            let existing_status: BillStatus = bill.status.parse().map_err(|e| {
                CommerceError::DatabaseError(format!(
                    "Invalid bill status '{}' while releasing payment: {}",
                    bill.status, e
                ))
            })?;
            let new_status =
                if matches!(existing_status, BillStatus::Cancelled | BillStatus::Disputed) {
                    existing_status
                } else if bill.amount_due <= Decimal::ZERO {
                    BillStatus::Paid
                } else if bill.amount_paid > Decimal::ZERO {
                    BillStatus::PartiallyPaid
                } else if existing_status == BillStatus::Overdue {
                    BillStatus::Overdue
                } else {
                    BillStatus::Approved
                };

            sqlx::query("UPDATE ap_bills SET status = $1 WHERE id = $2")
                .bind(new_status.to_string())
                .bind(alloc.bill_id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        }

        Ok(allocation_count)
    }

    pub async fn void_payment_async(&self, id: Uuid) -> Result<BillPayment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = self.void_payment_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn void_payment_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<BillPayment> {
        let voided = sqlx::query(
            "UPDATE ap_payments SET status = $1 WHERE id = $2 AND status NOT IN ('voided', 'failed')",
        )
        .bind(PaymentStatusAP::Voided.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if voided.rows_affected() == 0 {
            return Err(CommerceError::Conflict(
                "Payment not found or already voided/failed".into(),
            ));
        }

        let allocation_count = Self::release_payment_allocations_tx(tx, id).await?;

        let gl_repo = super::general_ledger::PgGeneralLedgerRepository::new(self.pool.clone());
        let today = chrono::Utc::now().date_naive();
        super::ledger_reversal::reverse_source(tx, &gl_repo, "bill_payment", id, today).await?;
        super::ledger_reversal::reverse_source(tx, &gl_repo, "ap_fx_settlement", id, today).await?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ap_payment.voided",
                aggregate_type: "ap_payment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "allocation_count": allocation_count,
                    "status": PaymentStatusAP::Voided.to_string(),
                }),
            },
        )
        .await?;
        Self::read_payment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn process_payment_async(&self, id: Uuid) -> Result<BillPayment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let payment = Self::process_payment_tx(&mut tx, &self.pool, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(payment)
    }

    pub(super) async fn process_payment_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        pool: &PgPool,
        id: Uuid,
    ) -> Result<BillPayment> {
        let id_str = id.to_string();
        let updated =
            sqlx::query("UPDATE ap_payments SET status = $1 WHERE id = $2 AND status = 'pending'")
                .bind(PaymentStatusAP::Processed.to_string())
                .bind(id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(
                "Payment not found or not in pending status".into(),
            ));
        }
        if super::general_ledger::PgGeneralLedgerRepository::get_auto_posting_config_tx(tx)
            .await?
            .is_some()
        {
            super::general_ledger::PgGeneralLedgerRepository::new(pool.clone())
                .auto_post_bill_payment_tx(tx, id)
                .await?;
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ap_payment.processed",
                aggregate_type: "ap_payment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "status": PaymentStatusAP::Processed.to_string(),
                }),
            },
        )
        .await?;
        Self::read_payment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn fail_payment_async(&self, id: Uuid, reason: Option<&str>) -> Result<BillPayment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let payment = Self::fail_payment_tx(&mut tx, &self.pool, id, reason).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(payment)
    }

    pub(super) async fn fail_payment_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        pool: &PgPool,
        id: Uuid,
        reason: Option<&str>,
    ) -> Result<BillPayment> {
        let id_str = id.to_string();
        let reason_trimmed = reason.map(str::trim).filter(|s| !s.is_empty());
        let updated = if let Some(note) = reason_trimmed {
            sqlx::query(
                "UPDATE ap_payments SET status = $1, memo = CASE WHEN memo IS NULL OR memo = '' THEN $2 ELSE memo || '; failed: ' || $2 END WHERE id = $3 AND status IN ('pending', 'processed')",
            )
            .bind(PaymentStatusAP::Failed.to_string())
            .bind(note)
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
        } else {
            sqlx::query(
                "UPDATE ap_payments SET status = $1 WHERE id = $2 AND status IN ('pending', 'processed')",
            )
            .bind(PaymentStatusAP::Failed.to_string())
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
        };
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(
                "Payment not found or not in a failable status".into(),
            ));
        }
        let allocation_count = Self::release_payment_allocations_tx(tx, id).await?;
        let gl_repo = super::general_ledger::PgGeneralLedgerRepository::new(pool.clone());
        let today = chrono::Utc::now().date_naive();
        super::ledger_reversal::reverse_source(tx, &gl_repo, "bill_payment", id, today).await?;
        super::ledger_reversal::reverse_source(tx, &gl_repo, "ap_fx_settlement", id, today).await?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ap_payment.failed",
                aggregate_type: "ap_payment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "allocation_count": allocation_count,
                    "reason": reason_trimmed,
                    "status": PaymentStatusAP::Failed.to_string(),
                }),
            },
        )
        .await?;
        Self::read_payment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn clear_payment_async(&self, id: Uuid) -> Result<BillPayment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let payment = Self::clear_payment_tx(&mut tx, &self.pool, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(payment)
    }

    pub(super) async fn clear_payment_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        pool: &PgPool,
        id: Uuid,
    ) -> Result<BillPayment> {
        let id_str = id.to_string();
        let updated = sqlx::query(
            "UPDATE ap_payments SET status = $1 WHERE id = $2 AND status IN ('pending','processed')",
        )
        .bind(PaymentStatusAP::Cleared.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(
                "Payment not found or not in a clearable status".into(),
            ));
        }
        if super::general_ledger::PgGeneralLedgerRepository::get_auto_posting_config_tx(tx)
            .await?
            .is_some()
        {
            super::general_ledger::PgGeneralLedgerRepository::new(pool.clone())
                .auto_post_bill_payment_tx(tx, id)
                .await?;
        }

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ap_payment.cleared",
                aggregate_type: "ap_payment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "status": PaymentStatusAP::Cleared.to_string(),
                }),
            },
        )
        .await?;

        Self::read_payment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn get_payment_allocations_async(
        &self,
        payment_id: Uuid,
    ) -> Result<Vec<PaymentAllocation>> {
        let rows = sqlx::query_as::<_, PaymentAllocationRow>(
            "SELECT * FROM ap_payment_allocations WHERE payment_id = $1",
        )
        .bind(payment_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(rows.into_iter().map(Self::row_to_payment_allocation).collect())
    }

    pub async fn get_payments_for_bill_async(&self, bill_id: Uuid) -> Result<Vec<BillPayment>> {
        let rows = sqlx::query_as::<_, PaymentRow>(
            "SELECT p.* FROM ap_payments p JOIN ap_payment_allocations a ON p.id = a.payment_id WHERE a.bill_id = $1",
        )
        .bind(bill_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_payment).collect::<Result<Vec<_>>>()
    }

    pub async fn count_payments_async(&self, filter: BillPaymentFilter) -> Result<u64> {
        let mut builder =
            QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM ap_payments WHERE 1=1");

        if let Some(supplier_id) = filter.supplier_id {
            builder.push(" AND supplier_id = ").push_bind(supplier_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(method) = filter.payment_method {
            builder.push(" AND payment_method = ").push_bind(method.to_string());
        }
        // Mirror `list_payments_async` exactly so a filtered count always
        // matches the filtered list.
        if let Some(from_date) = filter.from_date {
            builder.push(" AND payment_date >= ").push_bind(to_date(from_date));
        }
        if let Some(to_date_value) = filter.to_date {
            builder.push(" AND payment_date <= ").push_bind(to_date(to_date_value));
        }

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    pub async fn create_payment_run_async(&self, input: CreatePaymentRun) -> Result<PaymentRun> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_payment_run_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn create_payment_run_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreatePaymentRun,
    ) -> Result<PaymentRun> {
        if input.bill_ids.is_empty() {
            return Err(CommerceError::ValidationError(
                "Payment run requires at least one bill".into(),
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for bill_id in &input.bill_ids {
            if !seen.insert(*bill_id) {
                return Err(CommerceError::ValidationError("Duplicate bill in payment run".into()));
            }
        }

        let now = Utc::now();
        let id = Uuid::new_v4();
        let run_number = generate_payment_run_number();
        let payment_date = to_date(input.payment_date);

        // Single transaction with FOR UPDATE reads so bill validation, the run
        // header, and the run-bill rows commit atomically, and concurrent run
        // creation serializes: a bill cannot land in two active runs. Each bill
        // must exist, be in a payable status with a positive balance, and not
        // already sit in another draft/pending/approved/processing run.

        let mut bill_ids = input.bill_ids.clone();
        bill_ids.sort_unstable();
        let mut run_currency = None;
        let mut total = Decimal::ZERO;
        for bill_id in &bill_ids {
            let bill =
                sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE id = $1 FOR UPDATE")
                    .bind(*bill_id)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(map_db_error)?
                    .ok_or(CommerceError::NotFound)?;

            let bill_status: BillStatus = bill.status.parse().map_err(|e| {
                CommerceError::DatabaseError(format!(
                    "Invalid bill status '{}' while creating payment run: {}",
                    bill.status, e
                ))
            })?;
            if !matches!(
                bill_status,
                BillStatus::Approved | BillStatus::PartiallyPaid | BillStatus::Overdue
            ) {
                return Err(CommerceError::ValidationError(
                    "Bill is not in a payable status".into(),
                ));
            }
            if bill.amount_due <= Decimal::ZERO {
                return Err(CommerceError::ValidationError("Bill has no amount due".into()));
            }

            let (active_runs,): (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM ap_payment_run_bills rb
                 JOIN ap_payment_runs r ON r.id = rb.run_id
                 WHERE rb.bill_id = $1
                   AND r.status IN ('draft', 'pending', 'approved', 'processing')",
            )
            .bind(*bill_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            if active_runs > 0 {
                return Err(CommerceError::ValidationError(
                    "Bill is already included in an active payment run".into(),
                ));
            }

            if run_currency.is_some_and(|currency| currency != bill.currency) {
                return Err(CommerceError::ValidationError(
                    "Payment runs must contain one currency; group bills into separate runs".into(),
                ));
            }
            run_currency = Some(bill.currency);
            total += bill.amount_due;
        }

        sqlx::query(
            r#"
            INSERT INTO ap_payment_runs (id, run_number, status, payment_date, payment_method, total_amount, payment_count, notes, created_by, created_at, updated_at)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$10)
            "#,
        )
        .bind(id)
        .bind(&run_number)
        .bind(PaymentRunStatus::Draft.to_string())
        .bind(payment_date)
        .bind(input.payment_method.to_string())
        .bind(total)
        .bind(input.bill_ids.len() as i32)
        .bind(&input.notes)
        .bind(&input.created_by)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        sqlx::query("UPDATE ap_payment_runs SET currency=$1 WHERE id=$2")
            .bind(run_currency.map(|code: CurrencyCode| code.to_string()))
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        for bill_id in &input.bill_ids {
            sqlx::query("INSERT INTO ap_payment_run_bills (run_id, bill_id) VALUES ($1,$2)")
                .bind(id)
                .bind(*bill_id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        }

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ap_payment_run.created",
                aggregate_type: "ap_payment_run",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "run_number": run_number,
                    "payment_method": input.payment_method.to_string(),
                    "currency": run_currency.map(|c: CurrencyCode| c.to_string()),
                    "total_amount": total.to_string(),
                    "payment_count": input.bill_ids.len(),
                    "status": PaymentRunStatus::Draft.to_string(),
                }),
            },
        )
        .await?;
        Self::read_payment_run_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn get_payment_run_async(&self, id: Uuid) -> Result<Option<PaymentRun>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::read_payment_run_on(&mut conn, id).await
    }

    async fn read_payment_run_on(
        conn: &mut sqlx::PgConnection,
        id: Uuid,
    ) -> Result<Option<PaymentRun>> {
        let row = sqlx::query_as::<_, PaymentRunRow>("SELECT * FROM ap_payment_runs WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_payment_run).transpose()
    }

    pub async fn list_payment_runs_async(
        &self,
        filter: PaymentRunFilter,
    ) -> Result<Vec<PaymentRun>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM ap_payment_runs WHERE 1=1");

        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND payment_date >= ").push_bind(to_date(from_date));
        }
        if let Some(to_date_value) = filter.to_date {
            builder.push(" AND payment_date <= ").push_bind(to_date(to_date_value));
        }

        builder.push(" ORDER BY created_at DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<PaymentRunRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_payment_run).collect::<Result<Vec<_>>>()
    }

    pub async fn approve_payment_run_async(
        &self,
        id: Uuid,
        approved_by: &str,
    ) -> Result<PaymentRun> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::approve_payment_run_tx(&mut tx, id, approved_by).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn approve_payment_run_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        approved_by: &str,
    ) -> Result<PaymentRun> {
        let approved_by = approved_by.trim();
        if approved_by.is_empty() {
            return Err(CommerceError::ValidationError("Approver identity is required".into()));
        }
        let now = Utc::now();
        let id_str = id.to_string();

        // Status-guarded UPDATE (same pattern as `clear_payment_async`): only a
        // draft/pending run can be approved — a cancelled, completed, or
        // in-flight run cannot.
        let updated = sqlx::query(
            "UPDATE ap_payment_runs SET status = $1, approved_by = $2, approved_at = $3 WHERE id = $4 AND status IN ('draft', 'pending') AND (created_by IS NULL OR TRIM(created_by) <> $2)",
        )
        .bind(PaymentRunStatus::Approved.to_string())
        .bind(approved_by)
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(
                "Payment run not found or not in an approvable status".into(),
            ));
        }

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ap_payment_run.approved",
                aggregate_type: "ap_payment_run",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "status": PaymentRunStatus::Approved.to_string(),
                }),
            },
        )
        .await?;
        Self::read_payment_run_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn process_payment_run_async(&self, id: Uuid) -> Result<PaymentRun> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::process_payment_run_tx(&mut tx, &self.pool, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn process_payment_run_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        pool: &PgPool,
        id: Uuid,
    ) -> Result<PaymentRun> {
        let now = Utc::now();

        // One transaction for the whole disbursement: the status claim
        // (approved → completed), every payment + allocation row, the bill
        // updates, and the run totals commit atomically. A failure anywhere
        // rolls everything back, leaving the run approved (retry-safe) and no
        // money moved.

        // Claim: only an approved run may process (also locks the run row).
        let claimed = sqlx::query(
            "UPDATE ap_payment_runs SET status = $1, processed_at = $2 WHERE id = $3 AND status = $4",
        )
        .bind(PaymentRunStatus::Completed.to_string())
        .bind(now)
        .bind(id)
        .bind(PaymentRunStatus::Approved.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if claimed.rows_affected() == 0 {
            return Err(CommerceError::Conflict(
                "Payment run not found or not in a processable status".into(),
            ));
        }

        let run: PaymentRunRow = sqlx::query_as("SELECT * FROM ap_payment_runs WHERE id = $1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        let run_currency = run.currency.ok_or_else(|| {
            CommerceError::Conflict(
                "Reconcile the legacy payment run currency before processing".into(),
            )
        })?;
        let bill_rows = sqlx::query_as::<_, BillRow>(
            "SELECT b.* FROM ap_bills b JOIN ap_payment_run_bills rb ON b.id = rb.bill_id WHERE rb.run_id = $1 ORDER BY b.id FOR UPDATE OF b",
        )
        .bind(id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let mut disbursed_total = Decimal::ZERO;
        let mut disbursed_count: i32 = 0;
        let mut skipped: u32 = 0;

        for bill in bill_rows {
            if bill.currency != run_currency {
                return Err(CommerceError::ValidationError(
                    "Payment run contains mixed currencies".into(),
                ));
            }

            let bill_status: BillStatus = bill.status.parse().map_err(|e| {
                CommerceError::DatabaseError(format!(
                    "Invalid bill status '{}' while processing payment run: {}",
                    bill.status, e
                ))
            })?;

            // Balance/status were re-read under the row lock (FOR UPDATE
            // above). A bill paid off or made unpayable (paid/cancelled/
            // disputed) since run creation is skipped, not double-paid —
            // recorded below.
            if bill.amount_due <= Decimal::ZERO
                || !matches!(
                    bill_status,
                    BillStatus::Approved | BillStatus::PartiallyPaid | BillStatus::Overdue
                )
            {
                skipped += 1;
                continue;
            }

            let amount = bill.amount_due;
            let payment_id = Uuid::new_v4();
            let payment_number = generate_ap_payment_number();
            sqlx::query(
                r#"
                INSERT INTO ap_payments (
                    id, payment_number, supplier_id, payment_date, payment_method, amount, currency,
                    reference_number, bank_account, check_number, memo, status, created_at, updated_at
                ) VALUES ($1,$2,$3,$4,$5,$6,$7,NULL,NULL,NULL,NULL,$8,$9,$9)
                "#,
            )
            .bind(payment_id)
            .bind(&payment_number)
            .bind(bill.supplier_id)
            .bind(run.payment_date)
            .bind(&run.payment_method)
            .bind(amount)
            .bind(bill.currency)
            .bind(PaymentStatusAP::Processed.to_string())
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let alloc_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ap_payment_allocations (id, payment_id, bill_id, amount, created_at) VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(alloc_id)
            .bind(payment_id)
            .bind(bill.id)
            .bind(amount)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            Self::recalculate_bill_tx(tx, bill.id).await?;

            let updated = sqlx::query_as::<_, BillRow>("SELECT * FROM ap_bills WHERE id = $1")
                .bind(bill.id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            let new_status = if updated.amount_due <= Decimal::ZERO {
                BillStatus::Paid
            } else if updated.amount_paid > Decimal::ZERO {
                BillStatus::PartiallyPaid
            } else {
                bill_status
            };
            sqlx::query("UPDATE ap_bills SET status = $1 WHERE id = $2")
                .bind(new_status.to_string())
                .bind(bill.id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;

            if super::general_ledger::PgGeneralLedgerRepository::get_auto_posting_config_tx(tx)
                .await?
                .is_some()
            {
                super::general_ledger::PgGeneralLedgerRepository::new(pool.clone())
                    .auto_post_bill_payment_tx(tx, payment_id)
                    .await?;
            }

            disbursed_total += amount;
            disbursed_count += 1;
        }

        // Reflect what was actually disbursed on the run row, and record any
        // bills skipped between run creation and processing.
        sqlx::query(
            "UPDATE ap_payment_runs SET total_amount = $1, payment_count = $2 WHERE id = $3",
        )
        .bind(disbursed_total)
        .bind(disbursed_count)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if skipped > 0 {
            let note =
                format!("{skipped} bill(s) skipped at processing: fully paid or no longer payable");
            sqlx::query(
                "UPDATE ap_payment_runs SET notes = CASE WHEN notes IS NULL OR notes = '' THEN $1 ELSE notes || '; ' || $1 END WHERE id = $2",
            )
            .bind(note)
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ap_payment_run.processed",
                aggregate_type: "ap_payment_run",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "currency": run_currency.to_string(),
                    "disbursed_total": disbursed_total.to_string(),
                    "disbursed_count": disbursed_count,
                    "skipped_count": skipped,
                    "status": PaymentRunStatus::Completed.to_string(),
                }),
            },
        )
        .await?;
        Self::read_payment_run_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn cancel_payment_run_async(&self, id: Uuid) -> Result<PaymentRun> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::cancel_payment_run_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn cancel_payment_run_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<PaymentRun> {
        let id_str = id.to_string();
        // Status-guarded UPDATE (same pattern as `clear_payment_async`): only a
        // run that has not started disbursing (draft/pending/approved) can be
        // cancelled — a processing, completed, or already-cancelled run cannot.
        let updated = sqlx::query(
            "UPDATE ap_payment_runs SET status = $1 WHERE id = $2 AND status IN ('draft', 'pending', 'approved')",
        )
        .bind(PaymentRunStatus::Cancelled.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(
                "Payment run not found or not in a cancellable status".into(),
            ));
        }

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ap_payment_run.cancelled",
                aggregate_type: "ap_payment_run",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "status": PaymentRunStatus::Cancelled.to_string(),
                }),
            },
        )
        .await?;
        Self::read_payment_run_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn get_payment_run_bills_async(&self, run_id: Uuid) -> Result<Vec<Bill>> {
        let rows = sqlx::query_as::<_, BillRow>(
            "SELECT b.* FROM ap_bills b JOIN ap_payment_run_bills rb ON b.id = rb.bill_id WHERE rb.run_id = $1",
        )
        .bind(run_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_bill).collect::<Result<Vec<_>>>()
    }

    pub async fn get_aging_summary_async(&self) -> Result<ApAgingSummary> {
        let (current, days_1_30, days_31_60, days_61_90, days_over_90): (
            Decimal,
            Decimal,
            Decimal,
            Decimal,
            Decimal,
        ) = sqlx::query_as(
            "SELECT
                COALESCE(SUM(CASE WHEN due_date >= CURRENT_DATE THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE AND due_date >= CURRENT_DATE - INTERVAL '30 days' THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '30 days' AND due_date >= CURRENT_DATE - INTERVAL '60 days' THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '60 days' AND due_date >= CURRENT_DATE - INTERVAL '90 days' THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '90 days' THEN amount_due ELSE 0 END), 0)
             FROM ap_bills
             WHERE status IN ('approved', 'partially_paid', 'overdue')",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let total = current + days_1_30 + days_31_60 + days_61_90 + days_over_90;

        Ok(ApAgingSummary { current, days_1_30, days_31_60, days_61_90, days_over_90, total })
    }

    pub async fn get_aging_summary_for_currency_async(
        &self,
        currency: CurrencyCode,
    ) -> Result<ApAgingSummary> {
        let (current, days_1_30, days_31_60, days_61_90, days_over_90): (
            Decimal,
            Decimal,
            Decimal,
            Decimal,
            Decimal,
        ) = sqlx::query_as(
            "SELECT
                COALESCE(SUM(CASE WHEN due_date >= CURRENT_DATE THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE AND due_date >= CURRENT_DATE - INTERVAL '30 days' THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '30 days' AND due_date >= CURRENT_DATE - INTERVAL '60 days' THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '60 days' AND due_date >= CURRENT_DATE - INTERVAL '90 days' THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '90 days' THEN amount_due ELSE 0 END), 0)
             FROM ap_bills
             WHERE currency = $1 AND status IN ('approved', 'partially_paid', 'overdue')",
        )
        .bind(currency)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let total = current + days_1_30 + days_31_60 + days_61_90 + days_over_90;
        Ok(ApAgingSummary { current, days_1_30, days_31_60, days_61_90, days_over_90, total })
    }

    pub async fn get_aging_summary_by_currency_async(
        &self,
    ) -> Result<BTreeMap<CurrencyCode, ApAgingSummary>> {
        let rows: Vec<(CurrencyCode, Decimal, Decimal, Decimal, Decimal, Decimal)> = sqlx::query_as(
            "SELECT
                currency,
                COALESCE(SUM(CASE WHEN due_date >= CURRENT_DATE THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE AND due_date >= CURRENT_DATE - INTERVAL '30 days' THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '30 days' AND due_date >= CURRENT_DATE - INTERVAL '60 days' THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '60 days' AND due_date >= CURRENT_DATE - INTERVAL '90 days' THEN amount_due ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '90 days' THEN amount_due ELSE 0 END), 0)
             FROM ap_bills
             WHERE status IN ('approved', 'partially_paid', 'overdue')
             GROUP BY currency
             ORDER BY currency",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        let mut out = BTreeMap::new();
        for (currency, current, days_1_30, days_31_60, days_61_90, days_over_90) in rows {
            let total = current + days_1_30 + days_31_60 + days_61_90 + days_over_90;
            out.insert(
                currency,
                ApAgingSummary { current, days_1_30, days_31_60, days_61_90, days_over_90, total },
            );
        }
        Ok(out)
    }

    pub async fn get_supplier_summary_async(
        &self,
        supplier_id: Uuid,
    ) -> Result<Option<SupplierApSummary>> {
        let supplier_exists: Option<i32> =
            sqlx::query_scalar("SELECT 1 FROM suppliers WHERE id = $1")
                .bind(supplier_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(map_db_error)?;

        if supplier_exists.is_none() {
            return Ok(None);
        }

        let row: (Decimal, Decimal, i32) = sqlx::query_as(
            "SELECT COALESCE(SUM(amount_due), 0), COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE THEN amount_due ELSE 0 END), 0), COUNT(*) FROM ap_bills WHERE supplier_id = $1 AND status IN ('approved', 'partially_paid', 'overdue')",
        )
        .bind(supplier_id)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(Some(SupplierApSummary {
            supplier_id,
            supplier_name: None,
            total_outstanding: row.0,
            total_overdue: row.1,
            bill_count: row.2,
        }))
    }

    pub async fn get_total_outstanding_async(&self) -> Result<Decimal> {
        let row: (Decimal,) = sqlx::query_as(
            "SELECT COALESCE(SUM(amount_due), 0) FROM ap_bills WHERE status IN ('approved', 'partially_paid', 'overdue')",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(row.0)
    }

    pub async fn create_bills_batch_async(
        &self,
        inputs: Vec<CreateBill>,
    ) -> Result<BatchResult<Bill>> {
        validate_batch_size(&inputs)?;

        let mut result = BatchResult::new();
        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_bill_async(input).await {
                Ok(bill) => result.record_success(bill),
                Err(e) => result.record_failure(index, None, &e),
            }
        }
        Ok(result)
    }

    pub async fn get_bills_batch_async(&self, ids: Vec<Uuid>) -> Result<Vec<Bill>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM ap_bills WHERE id IN (");
        {
            let mut separated = builder.separated(", ");
            for id in ids {
                separated.push_bind(id);
            }
        }
        builder.push(")");

        let rows = builder
            .build_query_as::<BillRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_bill).collect::<Result<Vec<_>>>()
    }
}

impl AccountsPayableRepository for PgAccountsPayableRepository {
    fn resolve_bill_dispute(&self, id: Uuid) -> Result<Bill> {
        block_on(self.resolve_bill_dispute_async(id))
    }

    fn create_bill(&self, input: CreateBill) -> Result<Bill> {
        block_on(self.create_bill_async(input))
    }

    fn get_bill(&self, id: Uuid) -> Result<Option<Bill>> {
        block_on(self.get_bill_async(id))
    }

    fn get_bill_by_number(&self, number: &str) -> Result<Option<Bill>> {
        block_on(self.get_bill_by_number_async(number))
    }

    fn update_bill(&self, id: Uuid, input: UpdateBill) -> Result<Bill> {
        block_on(self.update_bill_async(id, input))
    }

    fn list_bills(&self, filter: BillFilter) -> Result<Vec<Bill>> {
        block_on(self.list_bills_async(filter))
    }

    fn delete_bill(&self, id: Uuid) -> Result<()> {
        block_on(self.delete_bill_async(id))
    }

    fn approve_bill_with_override(&self, id: Uuid, reason: &str) -> Result<Bill> {
        block_on(self.approve_bill_with_override_async(id, reason))
    }

    fn approve_bill_as(&self, id: Uuid, actor: &str, reason: Option<&str>) -> Result<Bill> {
        block_on(self.approve_bill_checked(id, reason, Some(actor)))
    }

    fn approve_bill(&self, id: Uuid) -> Result<Bill> {
        block_on(self.approve_bill_async(id))
    }

    fn cancel_bill(&self, id: Uuid) -> Result<Bill> {
        block_on(self.cancel_bill_async(id))
    }

    fn dispute_bill(&self, id: Uuid) -> Result<Bill> {
        block_on(self.dispute_bill_async(id))
    }

    fn get_bill_items(&self, bill_id: Uuid) -> Result<Vec<BillItem>> {
        block_on(self.get_bill_items_async(bill_id))
    }

    fn add_bill_item(&self, bill_id: Uuid, item: CreateBillItem) -> Result<BillItem> {
        block_on(self.add_bill_item_async(bill_id, item))
    }

    fn remove_bill_item(&self, item_id: Uuid) -> Result<()> {
        block_on(self.remove_bill_item_async(item_id))
    }

    fn count_bills(&self, filter: BillFilter) -> Result<u64> {
        block_on(self.count_bills_async(filter))
    }

    fn get_overdue_bills(&self) -> Result<Vec<Bill>> {
        block_on(self.get_overdue_bills_async())
    }

    fn get_bills_due_soon(&self, days: i32) -> Result<Vec<Bill>> {
        block_on(self.get_bills_due_soon_async(days))
    }

    fn create_payment(&self, input: CreateBillPayment) -> Result<BillPayment> {
        block_on(self.create_payment_async(input))
    }

    fn get_payment(&self, id: Uuid) -> Result<Option<BillPayment>> {
        block_on(self.get_payment_async(id))
    }

    fn get_payment_by_number(&self, number: &str) -> Result<Option<BillPayment>> {
        block_on(self.get_payment_by_number_async(number))
    }

    fn list_payments(&self, filter: BillPaymentFilter) -> Result<Vec<BillPayment>> {
        block_on(self.list_payments_async(filter))
    }

    fn void_payment(&self, id: Uuid) -> Result<BillPayment> {
        block_on(self.void_payment_async(id))
    }

    fn process_payment(&self, id: Uuid) -> Result<BillPayment> {
        block_on(self.process_payment_async(id))
    }

    fn fail_payment(&self, id: Uuid, reason: Option<&str>) -> Result<BillPayment> {
        block_on(self.fail_payment_async(id, reason))
    }

    fn clear_payment(&self, id: Uuid) -> Result<BillPayment> {
        block_on(self.clear_payment_async(id))
    }

    fn get_payment_allocations(&self, payment_id: Uuid) -> Result<Vec<PaymentAllocation>> {
        block_on(self.get_payment_allocations_async(payment_id))
    }

    fn get_payments_for_bill(&self, bill_id: Uuid) -> Result<Vec<BillPayment>> {
        block_on(self.get_payments_for_bill_async(bill_id))
    }

    fn count_payments(&self, filter: BillPaymentFilter) -> Result<u64> {
        block_on(self.count_payments_async(filter))
    }

    fn create_payment_run(&self, input: CreatePaymentRun) -> Result<PaymentRun> {
        block_on(self.create_payment_run_async(input))
    }

    fn get_payment_run(&self, id: Uuid) -> Result<Option<PaymentRun>> {
        block_on(self.get_payment_run_async(id))
    }

    fn list_payment_runs(&self, filter: PaymentRunFilter) -> Result<Vec<PaymentRun>> {
        block_on(self.list_payment_runs_async(filter))
    }

    fn approve_payment_run(&self, id: Uuid, approved_by: &str) -> Result<PaymentRun> {
        block_on(self.approve_payment_run_async(id, approved_by))
    }

    fn process_payment_run(&self, id: Uuid) -> Result<PaymentRun> {
        block_on(self.process_payment_run_async(id))
    }

    fn cancel_payment_run(&self, id: Uuid) -> Result<PaymentRun> {
        block_on(self.cancel_payment_run_async(id))
    }

    fn get_payment_run_bills(&self, run_id: Uuid) -> Result<Vec<Bill>> {
        block_on(self.get_payment_run_bills_async(run_id))
    }

    fn get_aging_summary(&self) -> Result<ApAgingSummary> {
        block_on(self.get_aging_summary_async())
    }

    fn get_aging_summary_for_currency(&self, currency: CurrencyCode) -> Result<ApAgingSummary> {
        block_on(self.get_aging_summary_for_currency_async(currency))
    }

    fn get_aging_summary_by_currency(&self) -> Result<BTreeMap<CurrencyCode, ApAgingSummary>> {
        block_on(self.get_aging_summary_by_currency_async())
    }

    fn get_supplier_summary(&self, supplier_id: Uuid) -> Result<Option<SupplierApSummary>> {
        block_on(self.get_supplier_summary_async(supplier_id))
    }

    fn get_total_outstanding(&self) -> Result<Decimal> {
        block_on(self.get_total_outstanding_async())
    }

    fn create_bills_batch(&self, inputs: Vec<CreateBill>) -> Result<BatchResult<Bill>> {
        block_on(self.create_bills_batch_async(inputs))
    }

    fn get_bills_batch(&self, ids: Vec<Uuid>) -> Result<Vec<Bill>> {
        block_on(self.get_bills_batch_async(ids))
    }
}

fn to_date(dt: DateTime<Utc>) -> NaiveDate {
    dt.date_naive()
}

const fn from_date(date: NaiveDate) -> DateTime<Utc> {
    DateTime::from_naive_utc_and_offset(date.and_time(NaiveTime::MIN), Utc)
}
