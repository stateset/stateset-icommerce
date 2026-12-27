//! PostgreSQL revenue recognition (ASC 606) repository implementation

use super::{map_db_error, resolve_currency_with_executor};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::FromRow;
use sqlx::postgres::PgPool;
use stateset_core::{
    CommerceError, CreateRevenueContract, CurrencyCode, PerformanceObligation, RecognitionMethod,
    Result, RevenueContract, RevenueContractFilter, RevenueContractStatus, RevenueEntryStatus,
    RevenueRecognitionRepository, RevenueSchedule, RevenueScheduleEntry, UpdateRevenueContract,
    Validate, generate_revenue_contract_number, generate_revenue_schedule_for_currency,
};
use uuid::Uuid;

/// PostgreSQL implementation of `RevenueRecognitionRepository`
#[derive(Debug, Clone)]
pub struct PgRevenueRecognitionRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct RevenueContractRow {
    id: Uuid,
    contract_number: String,
    customer_id: Uuid,
    order_id: Option<Uuid>,
    invoice_id: Option<Uuid>,
    transaction_price: Decimal,
    currency: String,
    status: String,
    effective_date: NaiveDate,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct PerformanceObligationRow {
    id: Uuid,
    contract_id: Uuid,
    description: String,
    standalone_selling_price: Option<Decimal>,
    allocated_amount: Decimal,
    recognition_method: String,
    recognized_amount: Decimal,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct RevenueScheduleEntryRow {
    period: i32,
    period_start: NaiveDate,
    amount: Decimal,
    status: String,
}

impl PgRevenueRecognitionRepository {
    async fn load_full_on(
        conn: &mut sqlx::PgConnection,
        id: Uuid,
    ) -> Result<Option<RevenueContract>> {
        let row = sqlx::query_as::<_, RevenueContractRow>(
            "SELECT * FROM revenue_contracts WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(map_db_error)?;
        match row {
            Some(row) => {
                let mut head = Self::row_to_contract(row)?;
                head.obligations = Self::load_obligations_on(conn, id).await?;
                Ok(Some(head))
            }
            None => Ok(None),
        }
    }
    async fn load_obligations_on(
        conn: &mut sqlx::PgConnection,
        contract_id: Uuid,
    ) -> Result<Vec<PerformanceObligation>> {
        let rows = sqlx::query_as::<_, PerformanceObligationRow>(
            "SELECT * FROM performance_obligations WHERE contract_id = $1 ORDER BY created_at, id",
        )
        .bind(contract_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(map_db_error)?;
        rows.into_iter().map(Self::row_to_obligation).collect()
    }
    async fn load_entries_on(
        conn: &mut sqlx::PgConnection,
        obligation_id: Uuid,
    ) -> Result<Vec<RevenueScheduleEntry>> {
        let rows = sqlx::query_as::<_, RevenueScheduleEntryRow>(
            "SELECT * FROM revenue_schedule_entries WHERE obligation_id = $1 ORDER BY period",
        )
        .bind(obligation_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(map_db_error)?;
        rows.into_iter().map(Self::row_to_entry).collect()
    }
    pub(super) async fn create_contract_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: &CreateRevenueContract,
    ) -> Result<RevenueContract> {
        input.validate()?;
        let id = Uuid::new_v4();
        let now = Utc::now();
        let contract_number =
            input.contract_number.clone().unwrap_or_else(generate_revenue_contract_number);
        let currency = resolve_currency_with_executor(input.currency, tx.as_mut()).await?;
        if let Some(invoice) = input.invoice_id {
            super::revenue_invoice::validate_link(
                tx,
                id,
                invoice,
                input.customer_id,
                input.transaction_price,
                currency.as_str(),
            )
            .await?;
        }
        sqlx::query(
            "INSERT INTO revenue_contracts (id, contract_number, customer_id, order_id, invoice_id, transaction_price, currency, status, effective_date, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'draft', $8, $9, $9)",
        )
        .bind(id)
        .bind(&contract_number)
        .bind(input.customer_id)
        .bind(input.order_id)
        .bind(input.invoice_id)
        .bind(input.transaction_price)
        .bind(currency.to_string())
        .bind(input.effective_date)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        for ob in &input.obligations {
            let method_json = serde_json::to_string(&ob.recognition_method)
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            sqlx::query(
                "INSERT INTO performance_obligations (id, contract_id, description, standalone_selling_price, allocated_amount, recognition_method, recognized_amount, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, 0, $7, $7)",
            )
            .bind(Uuid::new_v4())
            .bind(id)
            .bind(&ob.description)
            .bind(ob.standalone_selling_price)
            .bind(ob.allocated_amount)
            .bind(&method_json)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "revenue_contract.created",
                aggregate_type: "revenue_contract",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "contract_id": &id_str,
                    "contract_number": &contract_number,
                    "customer_id": input.customer_id.to_string(),
                    "order_id": input.order_id.map(|u| u.to_string()),
                    "invoice_id": input.invoice_id.map(|u| u.to_string()),
                    "transaction_price": input.transaction_price.to_string(),
                    "currency": currency.as_str(),
                    "obligation_count": input.obligations.len(),
                    "status": "draft",
                }),
            },
        )
        .await?;
        Self::load_full_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }
    pub(super) async fn generate_schedule_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        obligation_id: Uuid,
    ) -> Result<RevenueSchedule> {
        let obligation = Self::require_obligation_locked(tx, obligation_id).await?;
        // A cancelled contract is dead: generating (or regenerating) a
        // recognition schedule for it would tee up revenue that must never
        // be recognized.
        let contract_status: String =
            sqlx::query_scalar("SELECT status FROM revenue_contracts WHERE id = $1")
                .bind(obligation.contract_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        if contract_status == "cancelled" {
            return Err(CommerceError::Conflict(
                "cannot generate a revenue schedule for a cancelled contract".into(),
            ));
        }
        let recognized: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM revenue_schedule_entries WHERE obligation_id = $1 AND status = 'recognized'",
        )
        .bind(obligation_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if recognized > 0 {
            return Err(CommerceError::Conflict(
                "cannot regenerate a schedule with recognized revenue entries".into(),
            ));
        }
        let recognition_date: NaiveDate =
            sqlx::query_scalar("SELECT effective_date FROM revenue_contracts WHERE id = $1")
                .bind(obligation.contract_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        let currency: CurrencyCode =
            sqlx::query_scalar::<_, String>("SELECT currency FROM revenue_contracts WHERE id = $1")
                .bind(obligation.contract_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .parse()
                .map_err(|_| CommerceError::ValidationError("Invalid contract currency".into()))?;
        let entries = generate_revenue_schedule_for_currency(
            obligation.recognition_method,
            obligation.allocated_amount,
            recognition_date,
            currency,
        );
        if entries.is_empty() {
            return Err(CommerceError::ValidationError(
                "cannot generate a time-based revenue schedule for this obligation".into(),
            ));
        }
        sqlx::query("DELETE FROM revenue_schedule_entries WHERE obligation_id = $1")
            .bind(obligation_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        for e in &entries {
            sqlx::query(
                "INSERT INTO revenue_schedule_entries (obligation_id, period, period_start, amount, status)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(obligation_id)
            .bind(i32::try_from(e.period).unwrap_or(i32::MAX))
            .bind(e.period_start)
            .bind(e.amount)
            .bind(e.status.to_string())
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }
        let ob_str = obligation_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "revenue_schedule.generated",
                aggregate_type: "revenue_obligation",
                aggregate_id: &ob_str,
                payload: serde_json::json!({
                    "obligation_id": &ob_str,
                    "contract_id": obligation.contract_id.to_string(),
                    "total_amount": obligation.allocated_amount.to_string(),
                    "period_count": entries.len(),
                }),
            },
        )
        .await?;
        Ok(RevenueSchedule {
            obligation_id,
            method: obligation.recognition_method,
            total_amount: obligation.allocated_amount,
            entries,
        })
    }
    pub(super) async fn recognize_period_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        obligation_id: Uuid,
        through: NaiveDate,
    ) -> Result<RevenueSchedule> {
        let obligation = Self::require_obligation_locked(tx, obligation_id).await?;
        // Revenue may only be recognized on a live contract: a draft has not
        // been agreed and a cancelled contract is dead. Completed stays
        // allowed so a retry after a final recognition remains an idempotent
        // no-op. Mirrors the SQLite backend.
        let contract_status: String =
            sqlx::query_scalar("SELECT status FROM revenue_contracts WHERE id = $1")
                .bind(obligation.contract_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        if matches!(contract_status.as_str(), "draft" | "cancelled") {
            return Err(CommerceError::Conflict(format!(
                "cannot recognize revenue on a {contract_status} contract"
            )));
        }
        let total_entries: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM revenue_schedule_entries WHERE obligation_id = $1",
        )
        .bind(obligation_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if total_entries == 0 {
            return Err(CommerceError::Conflict(
                "no revenue schedule has been generated for this obligation".into(),
            ));
        }
        let newly_recognized: Option<Decimal> = sqlx::query_scalar(
            "SELECT SUM(amount) FROM revenue_schedule_entries WHERE obligation_id = $1 AND status = 'deferred' AND period_start <= $2",
        )
        .bind(obligation_id)
        .bind(through)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let newly_recognized = newly_recognized.unwrap_or(Decimal::ZERO);
        let entries_recognized = sqlx::query(
            "UPDATE revenue_schedule_entries SET status = 'recognized' WHERE obligation_id = $1 AND status = 'deferred' AND period_start <= $2",
        )
        .bind(obligation_id)
        .bind(through)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        let now = Utc::now();
        let total_recognized = obligation.recognized_amount + newly_recognized;
        sqlx::query(
            "UPDATE performance_obligations SET recognized_amount = recognized_amount + $1, updated_at = $2 WHERE id = $3",
        )
        .bind(newly_recognized)
        .bind(now)
        .bind(obligation_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        // Complete the contract when every obligation is fully recognized.
        let contract_completed = sqlx::query(
            "UPDATE revenue_contracts SET status = 'completed', updated_at = $1
             WHERE id = $2 AND status = 'active' AND NOT EXISTS (
                 SELECT 1 FROM performance_obligations
                 WHERE contract_id = $2 AND recognized_amount < allocated_amount
             )",
        )
        .bind(now)
        .bind(obligation.contract_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected()
            > 0;
        // The GL entry posts on THIS transaction: the subledger recognition
        // and its journal entry are one atomic fact — a GL failure rolls back
        // the recognition, so a retry recognizes and posts the full amount.
        // Mirrors the SQLite backend.
        self.auto_post_recognition_entry_tx(tx, obligation_id, newly_recognized, through).await?;

        let ob_str = obligation_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "revenue_period.recognized",
                aggregate_type: "revenue_obligation",
                aggregate_id: &ob_str,
                payload: serde_json::json!({
                    "obligation_id": &ob_str,
                    "contract_id": obligation.contract_id.to_string(),
                    "through": through.to_string(),
                    "newly_recognized": newly_recognized.to_string(),
                    "total_recognized": total_recognized.to_string(),
                    "entries_recognized": entries_recognized,
                    "contract_completed": contract_completed,
                }),
            },
        )
        .await?;
        let entries = Self::load_entries_on(tx.as_mut(), obligation_id).await?;
        Ok(RevenueSchedule {
            obligation_id,
            method: obligation.recognition_method,
            total_amount: entries.iter().map(|e| e.amount).sum(),
            entries,
        })
    }

    pub(super) async fn recognize_milestone_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        obligation_id: Uuid,
        amount: Decimal,
        achieved_date: NaiveDate,
        description: Option<&str>,
    ) -> Result<RevenueSchedule> {
        if amount <= Decimal::ZERO {
            return Err(CommerceError::ValidationError("milestone amount must be positive".into()));
        }
        let obligation = Self::require_obligation_locked(tx, obligation_id).await?;
        if !matches!(obligation.recognition_method, RecognitionMethod::Milestone) {
            return Err(CommerceError::ValidationError(
                "recognize_milestone is only valid for milestone performance obligations".into(),
            ));
        }
        let contract_status: String =
            sqlx::query_scalar("SELECT status FROM revenue_contracts WHERE id = $1 FOR UPDATE")
                .bind(obligation.contract_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        if contract_status != "active" {
            return Err(CommerceError::Conflict(format!(
                "cannot recognize milestone on a {contract_status} contract"
            )));
        }
        if amount > obligation.deferred_amount() {
            return Err(CommerceError::ValidationError(format!(
                "milestone amount {amount} exceeds remaining deferred balance {}",
                obligation.deferred_amount()
            )));
        }
        let max_period: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(period), 0) FROM revenue_schedule_entries WHERE obligation_id = $1",
        )
        .bind(obligation_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let next_period = max_period + 1;
        sqlx::query(
            "INSERT INTO revenue_schedule_entries (obligation_id, period, period_start, amount, status)
             VALUES ($1, $2, $3, $4, 'recognized')",
        )
        .bind(obligation_id)
        .bind(next_period)
        .bind(achieved_date)
        .bind(amount)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let now = Utc::now();
        let total_recognized = obligation.recognized_amount + amount;
        sqlx::query(
            "UPDATE performance_obligations SET recognized_amount = recognized_amount + $1, updated_at = $2 WHERE id = $3",
        )
        .bind(amount)
        .bind(now)
        .bind(obligation_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let contract_completed = sqlx::query(
            "UPDATE revenue_contracts SET status = 'completed', updated_at = $1
             WHERE id = $2 AND status = 'active' AND NOT EXISTS (
                 SELECT 1 FROM performance_obligations
                 WHERE contract_id = $2 AND recognized_amount < allocated_amount
             )",
        )
        .bind(now)
        .bind(obligation.contract_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected()
            > 0;
        self.auto_post_recognition_entry_tx(tx, obligation_id, amount, achieved_date).await?;
        let ob_str = obligation_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "revenue_milestone.recognized",
                aggregate_type: "revenue_obligation",
                aggregate_id: &ob_str,
                payload: serde_json::json!({
                    "obligation_id": &ob_str,
                    "contract_id": obligation.contract_id.to_string(),
                    "achieved_date": achieved_date.to_string(),
                    "amount": amount.to_string(),
                    "total_recognized": total_recognized.to_string(),
                    "description": description,
                    "contract_completed": contract_completed,
                }),
            },
        )
        .await?;
        let entries = Self::load_entries_on(tx.as_mut(), obligation_id).await?;
        Ok(RevenueSchedule {
            obligation_id,
            method: obligation.recognition_method,
            total_amount: obligation.allocated_amount,
            entries,
        })
    }

    pub(super) async fn cancel_contract_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        cancellation_date: NaiveDate,
        reason: Option<&str>,
    ) -> Result<RevenueContract> {
        let row = sqlx::query_as::<_, RevenueContractRow>(
            "SELECT * FROM revenue_contracts WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let mut contract =
            row.map(Self::row_to_contract).transpose()?.ok_or(CommerceError::NotFound)?;
        contract.obligations = Self::load_obligations_on(tx.as_mut(), id).await?;
        if !contract.status.can_transition_to(RevenueContractStatus::Cancelled) {
            return Err(CommerceError::Conflict(format!(
                "revenue contract cannot transition from {} to cancelled",
                contract.status
            )));
        }
        let remaining_deferred = contract.deferred_balance();
        let cancelled_entries = sqlx::query(
            "UPDATE revenue_schedule_entries
             SET status = 'cancelled'
             WHERE status = 'deferred'
               AND obligation_id IN (SELECT id FROM performance_obligations WHERE contract_id = $1)",
        )
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        let now = Utc::now();
        sqlx::query(
            "UPDATE revenue_contracts SET status = 'cancelled', updated_at = $1 WHERE id = $2",
        )
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let mut released_gl = Decimal::ZERO;
        if remaining_deferred > Decimal::ZERO
            && let Some(invoice_id) = contract.invoice_id
        {
            use super::general_ledger::PgGeneralLedgerRepository as Gl;
            if let Some(config) = Gl::get_auto_posting_config_tx(tx).await?
                && config.auto_post_revenue_recognition
            {
                let deferred_account_id = Self::resolve_deferred_account_tx(tx, &config).await?;
                let funded: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM gl_journal_entries e
                     JOIN gl_journal_entry_lines l ON l.journal_entry_id = e.id
                     WHERE e.source_document_type = 'invoice'
                       AND e.source_document_id = $1
                       AND e.status = 'posted'
                       AND l.account_id = $2
                       AND l.credit_amount > 0",
                )
                .bind(invoice_id)
                .bind(deferred_account_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
                if funded > 0 {
                    let gl = Gl::new(self.pool.clone());
                    gl.create_posted_entry_tx(
                        tx,
                        &stateset_core::CreateJournalEntry {
                            entry_date: cancellation_date,
                            entry_type: Some(stateset_core::JournalEntryType::Standard),
                            description: format!(
                                "Revenue contract cancellation {}{}",
                                contract.contract_number,
                                reason.map(|r| format!(": {r}")).unwrap_or_default()
                            ),
                            lines: vec![
                                stateset_core::CreateJournalEntryLine::debit(
                                    deferred_account_id,
                                    remaining_deferred,
                                    Some(
                                        "Release unearned revenue on contract cancellation".into(),
                                    ),
                                ),
                                stateset_core::CreateJournalEntryLine::credit(
                                    config.accounts_receivable_account_id,
                                    remaining_deferred,
                                    Some("AR credit on contract cancellation".into()),
                                ),
                            ],
                            source_document_type: Some("revenue_contract_cancellation".into()),
                            source_document_id: Some(contract.id),
                            auto_post: Some(true),
                            fx: None,
                        },
                        "system",
                    )
                    .await?;
                    released_gl = remaining_deferred;
                }
            }
        }
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "revenue_contract.cancelled",
                aggregate_type: "revenue_contract",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "contract_id": &id_str,
                    "previous_status": contract.status.to_string(),
                    "status": "cancelled",
                    "cancellation_date": cancellation_date.to_string(),
                    "cancelled_schedule_entries": cancelled_entries,
                    "released_deferred_amount": released_gl.to_string(),
                    "reason": reason,
                }),
            },
        )
        .await?;
        Self::load_full_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn parse_field<T: std::str::FromStr>(raw: &str, field: &str) -> Result<T>
    where
        T::Err: std::fmt::Display,
    {
        raw.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid revenue_contract.{field} '{raw}': {e}"))
        })
    }

    fn row_to_contract(row: RevenueContractRow) -> Result<RevenueContract> {
        Ok(RevenueContract {
            id: row.id,
            contract_number: row.contract_number,
            customer_id: row.customer_id,
            order_id: row.order_id,
            invoice_id: row.invoice_id,
            transaction_price: row.transaction_price,
            currency: Self::parse_field::<CurrencyCode>(&row.currency, "currency")?,
            status: Self::parse_field::<RevenueContractStatus>(&row.status, "status")?,
            effective_date: row.effective_date,
            obligations: Vec::new(),
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    fn row_to_obligation(row: PerformanceObligationRow) -> Result<PerformanceObligation> {
        Ok(PerformanceObligation {
            id: row.id,
            contract_id: row.contract_id,
            description: row.description,
            standalone_selling_price: row.standalone_selling_price,
            allocated_amount: row.allocated_amount,
            recognition_method: serde_json::from_str::<RecognitionMethod>(&row.recognition_method)
                .map_err(|e| {
                    CommerceError::DatabaseError(format!(
                        "Invalid performance_obligation.recognition_method: {e}"
                    ))
                })?,
            recognized_amount: row.recognized_amount,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    fn row_to_entry(row: RevenueScheduleEntryRow) -> Result<RevenueScheduleEntry> {
        Ok(RevenueScheduleEntry {
            period: u32::try_from(row.period).unwrap_or(0),
            period_start: row.period_start,
            amount: row.amount,
            status: Self::parse_field::<RevenueEntryStatus>(&row.status, "entry.status")?,
        })
    }

    async fn load_obligations_async(
        &self,
        contract_id: Uuid,
    ) -> Result<Vec<PerformanceObligation>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::load_obligations_on(&mut conn, contract_id).await
    }

    async fn load_full_async(&self, id: Uuid) -> Result<Option<RevenueContract>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::load_full_on(&mut conn, id).await
    }

    async fn load_entries_async(&self, obligation_id: Uuid) -> Result<Vec<RevenueScheduleEntry>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::load_entries_on(&mut conn, obligation_id).await
    }

    async fn require_obligation_locked(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<PerformanceObligation> {
        let row = sqlx::query_as::<_, PerformanceObligationRow>(
            "SELECT * FROM performance_obligations WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        row.map(Self::row_to_obligation).transpose()?.ok_or(CommerceError::NotFound)
    }

    /// Create a revenue contract with obligations (async)
    pub async fn create_contract_async(
        &self,
        input: CreateRevenueContract,
    ) -> Result<RevenueContract> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_contract_tx(&mut tx, &input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Get a revenue contract with obligations (async)
    pub async fn get_contract_async(&self, id: Uuid) -> Result<Option<RevenueContract>> {
        self.load_full_async(id).await
    }

    /// List revenue contracts (async)
    pub async fn list_contracts_async(
        &self,
        filter: RevenueContractFilter,
    ) -> Result<Vec<RevenueContract>> {
        let after_cursor = super::parse_after_cursor(filter.after_cursor.as_ref())?;
        let limit = super::effective_limit(filter.limit);
        // Offset pagination applies only in non-cursor mode.
        let offset = if after_cursor.is_none() { i64::from(filter.offset.unwrap_or(0)) } else { 0 };
        let mut query = String::from("SELECT * FROM revenue_contracts WHERE 1=1");
        let mut idx = 1;
        if filter.customer_id.is_some() {
            query.push_str(&format!(" AND customer_id = ${idx}"));
            idx += 1;
        }
        if filter.order_id.is_some() {
            query.push_str(&format!(" AND order_id = ${idx}"));
            idx += 1;
        }
        if filter.invoice_id.is_some() {
            query.push_str(&format!(" AND invoice_id = ${idx}"));
            idx += 1;
        }
        if filter.status.is_some() {
            query.push_str(&format!(" AND status = ${idx}"));
            idx += 1;
        }
        if filter.effective_from.is_some() {
            query.push_str(&format!(" AND effective_date >= ${idx}"));
            idx += 1;
        }
        if filter.effective_to.is_some() {
            query.push_str(&format!(" AND effective_date <= ${idx}"));
            idx += 1;
        }
        if filter.search.is_some() {
            query.push_str(&format!(" AND contract_number ILIKE ${idx}"));
            idx += 1;
        }
        if after_cursor.is_some() {
            // Keyset cursor: (created_at, id) for stable DESC ordering
            query.push_str(&format!(
                " AND (created_at < ${idx} OR (created_at = ${idx} AND id < ${}))",
                idx + 1
            ));
            idx += 2;
        }
        query.push_str(&format!(
            " ORDER BY created_at DESC, id DESC LIMIT ${} OFFSET ${}",
            idx,
            idx + 1
        ));

        let mut q = sqlx::query_as::<_, RevenueContractRow>(&query);
        if let Some(customer) = filter.customer_id {
            q = q.bind(customer);
        }
        if let Some(order) = filter.order_id {
            q = q.bind(order);
        }
        if let Some(invoice) = filter.invoice_id {
            q = q.bind(invoice);
        }
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }
        if let Some(from) = filter.effective_from {
            q = q.bind(from);
        }
        if let Some(to) = filter.effective_to {
            q = q.bind(to);
        }
        if let Some(search) = filter.search {
            q = q.bind(format!("%{search}%"));
        }
        if let Some((cursor_created, cursor_id)) = after_cursor {
            q = q.bind(cursor_created).bind(cursor_id);
        }
        let rows = q.bind(limit).bind(offset).fetch_all(&self.pool).await.map_err(map_db_error)?;
        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let mut obligations_by_contract: std::collections::HashMap<
            Uuid,
            Vec<PerformanceObligation>,
        > = std::collections::HashMap::with_capacity(ids.len());
        if !ids.is_empty() {
            let ob_rows = sqlx::query_as::<_, PerformanceObligationRow>(
                "SELECT * FROM performance_obligations WHERE contract_id = ANY($1) ORDER BY created_at, id",
            )
            .bind(&ids)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;
            for ob_row in ob_rows {
                let ob = Self::row_to_obligation(ob_row)?;
                obligations_by_contract.entry(ob.contract_id).or_default().push(ob);
            }
        }
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let id = row.id;
            let mut head = Self::row_to_contract(row)?;
            head.obligations = obligations_by_contract.remove(&id).unwrap_or_default();
            out.push(head);
        }
        Ok(out)
    }

    /// Update a revenue contract (async)
    pub async fn update_contract_async(
        &self,
        id: Uuid,
        input: UpdateRevenueContract,
    ) -> Result<RevenueContract> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let row = sqlx::query_as::<_, RevenueContractRow>(
            "SELECT * FROM revenue_contracts WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let contract =
            row.map(Self::row_to_contract).transpose()?.ok_or(CommerceError::NotFound)?;
        if let Some(invoice) = input.invoice_id.filter(|id| Some(*id) != contract.invoice_id) {
            if contract.invoice_id.is_some()
                || contract.status != stateset_core::RevenueContractStatus::Draft
            {
                return Err(CommerceError::Conflict(
                    "A contract invoice link is immutable once assigned or activated".into(),
                ));
            }
            super::revenue_invoice::validate_link(
                &mut tx,
                id,
                invoice,
                contract.customer_id,
                contract.transaction_price,
                contract.currency.as_str(),
            )
            .await?;
        }
        let status = match input.status {
            Some(next) if next != contract.status => {
                if !contract.status.can_transition_to(next) {
                    return Err(CommerceError::Conflict(format!(
                        "revenue contract cannot transition from {} to {next}",
                        contract.status
                    )));
                }
                next
            }
            _ => contract.status,
        };
        if status == RevenueContractStatus::Cancelled
            && contract.status != RevenueContractStatus::Cancelled
        {
            let cancelled =
                self.cancel_contract_tx(&mut tx, id, Utc::now().date_naive(), None).await?;
            tx.commit().await.map_err(map_db_error)?;
            return Ok(cancelled);
        }
        let order_id = input.order_id.or(contract.order_id);
        let invoice_id = input.invoice_id.or(contract.invoice_id);
        let effective_date = input.effective_date.unwrap_or(contract.effective_date);
        sqlx::query(
            "UPDATE revenue_contracts SET order_id = $1, invoice_id = $2, status = $3, effective_date = $4, updated_at = $5 WHERE id = $6",
        )
        .bind(order_id)
        .bind(invoice_id)
        .bind(status.to_string())
        .bind(effective_date)
        .bind(Utc::now())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "revenue_contract.updated",
                aggregate_type: "revenue_contract",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "contract_id": &id_str,
                    "previous_status": contract.status.to_string(),
                    "status": status.to_string(),
                    "order_id": order_id.map(|u| u.to_string()),
                    "invoice_id": invoice_id.map(|u| u.to_string()),
                    "effective_date": effective_date.to_string(),
                }),
            },
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;
        self.load_full_async(id).await?.ok_or(CommerceError::NotFound)
    }

    /// Generate and persist the recognition schedule (async)
    pub async fn generate_schedule_async(&self, obligation_id: Uuid) -> Result<RevenueSchedule> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::generate_schedule_tx(&mut tx, obligation_id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Get the persisted recognition schedule (async)
    pub async fn get_schedule_async(&self, obligation_id: Uuid) -> Result<Option<RevenueSchedule>> {
        let row = sqlx::query_as::<_, PerformanceObligationRow>(
            "SELECT * FROM performance_obligations WHERE id = $1",
        )
        .bind(obligation_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;
        let Some(obligation) = row.map(Self::row_to_obligation).transpose()? else {
            return Ok(None);
        };
        let entries = self.load_entries_async(obligation_id).await?;
        if entries.is_empty() {
            return Ok(None);
        }
        Ok(Some(RevenueSchedule {
            obligation_id,
            method: obligation.recognition_method,
            total_amount: entries.iter().map(|e| e.amount).sum(),
            entries,
        }))
    }

    /// Recognize deferred entries through a date (async)
    pub async fn recognize_period_async(
        &self,
        obligation_id: Uuid,
        through: NaiveDate,
    ) -> Result<RevenueSchedule> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = self.recognize_period_tx(&mut tx, obligation_id, through).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Look up the revenue contract that owns `obligation_id` (async)
    pub async fn get_contract_for_obligation_async(
        &self,
        obligation_id: Uuid,
    ) -> Result<Option<RevenueContract>> {
        let contract_id: Option<Uuid> =
            sqlx::query_scalar("SELECT contract_id FROM performance_obligations WHERE id = $1")
                .bind(obligation_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(map_db_error)?;
        match contract_id {
            Some(cid) => self.load_full_async(cid).await,
            None => Ok(None),
        }
    }

    /// Recognize a milestone achievement on a `Milestone` obligation (async)
    pub async fn recognize_milestone_async(
        &self,
        obligation_id: Uuid,
        amount: Decimal,
        achieved_date: NaiveDate,
        description: Option<&str>,
    ) -> Result<RevenueSchedule> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = self
            .recognize_milestone_tx(&mut tx, obligation_id, amount, achieved_date, description)
            .await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Cancel a revenue contract with schedule and GL cleanup (async)
    pub async fn cancel_contract_async(
        &self,
        id: Uuid,
        cancellation_date: NaiveDate,
        reason: Option<&str>,
    ) -> Result<RevenueContract> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = self.cancel_contract_tx(&mut tx, id, cancellation_date, reason).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    async fn resolve_deferred_account_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        config: &stateset_core::AutoPostingConfig,
    ) -> Result<Uuid> {
        match config.unearned_revenue_account_id {
            Some(id) => Ok(id),
            None => sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM gl_accounts
                 WHERE account_sub_type = 'unearned_revenue'
                   AND status = 'active' AND is_posting = TRUE
                 ORDER BY account_number LIMIT 1",
            )
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or_else(|| {
                CommerceError::ValidationError(
                    "auto-post revenue recognition requires an unearned_revenue account in the auto-posting config or chart of accounts"
                        .to_string(),
                )
            }),
        }
    }

    /// Create and post a balanced revenue-recognition journal entry
    /// (debit deferred/unearned revenue, credit sales revenue) when the active
    /// GL auto-posting config has `auto_post_revenue_recognition` enabled.
    async fn auto_post_recognition_entry_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        obligation_id: Uuid,
        amount: Decimal,
        through: NaiveDate,
    ) -> Result<()> {
        use super::general_ledger::PgGeneralLedgerRepository as Gl;
        let Some(config) = Gl::get_auto_posting_config_tx(tx).await? else { return Ok(()) };
        if !config.auto_post_revenue_recognition || amount <= Decimal::ZERO {
            return Ok(());
        }
        let deferred_account_id = Self::resolve_deferred_account_tx(tx, &config).await?;
        super::revenue_invoice::require_funded(tx, obligation_id, deferred_account_id).await?;
        let gl = Gl::new(self.pool.clone());
        gl.create_posted_entry_tx(
            tx,
            &stateset_core::CreateJournalEntry {
                entry_date: through,
                entry_type: Some(stateset_core::JournalEntryType::Standard),
                description: format!("Revenue recognition for obligation {obligation_id}"),
                lines: vec![
                    stateset_core::CreateJournalEntryLine::debit(
                        deferred_account_id,
                        amount,
                        Some("Deferred Revenue".to_string()),
                    ),
                    stateset_core::CreateJournalEntryLine::credit(
                        config.sales_revenue_account_id,
                        amount,
                        Some("Sales Revenue".to_string()),
                    ),
                ],
                source_document_type: Some("revenue_recognition".to_string()),
                source_document_id: Some(obligation_id),
                auto_post: Some(true),
                fx: None,
            },
            "system",
        )
        .await?;
        Ok(())
    }

    /// List the obligations under a contract (async)
    pub async fn list_obligations_async(
        &self,
        contract_id: Uuid,
    ) -> Result<Vec<PerformanceObligation>> {
        self.load_obligations_async(contract_id).await
    }
}

impl RevenueRecognitionRepository for PgRevenueRecognitionRepository {
    fn create_contract(&self, input: CreateRevenueContract) -> Result<RevenueContract> {
        super::block_on(self.create_contract_async(input))
    }

    fn get_contract(&self, id: Uuid) -> Result<Option<RevenueContract>> {
        super::block_on(self.get_contract_async(id))
    }

    fn list_contracts(&self, filter: RevenueContractFilter) -> Result<Vec<RevenueContract>> {
        super::block_on(self.list_contracts_async(filter))
    }

    fn update_contract(&self, id: Uuid, input: UpdateRevenueContract) -> Result<RevenueContract> {
        super::block_on(self.update_contract_async(id, input))
    }

    fn list_obligations(&self, contract_id: Uuid) -> Result<Vec<PerformanceObligation>> {
        super::block_on(self.list_obligations_async(contract_id))
    }

    fn generate_schedule(&self, obligation_id: Uuid) -> Result<RevenueSchedule> {
        super::block_on(self.generate_schedule_async(obligation_id))
    }

    fn get_schedule(&self, obligation_id: Uuid) -> Result<Option<RevenueSchedule>> {
        super::block_on(self.get_schedule_async(obligation_id))
    }

    fn recognize_period(&self, obligation_id: Uuid, through: NaiveDate) -> Result<RevenueSchedule> {
        super::block_on(self.recognize_period_async(obligation_id, through))
    }

    fn get_contract_for_obligation(&self, obligation_id: Uuid) -> Result<Option<RevenueContract>> {
        super::block_on(self.get_contract_for_obligation_async(obligation_id))
    }

    fn recognize_milestone(
        &self,
        obligation_id: Uuid,
        amount: Decimal,
        achieved_date: NaiveDate,
        description: Option<&str>,
    ) -> Result<RevenueSchedule> {
        super::block_on(self.recognize_milestone_async(
            obligation_id,
            amount,
            achieved_date,
            description,
        ))
    }

    fn cancel_contract(
        &self,
        id: Uuid,
        cancellation_date: NaiveDate,
        reason: Option<&str>,
    ) -> Result<RevenueContract> {
        super::block_on(self.cancel_contract_async(id, cancellation_date, reason))
    }
}
