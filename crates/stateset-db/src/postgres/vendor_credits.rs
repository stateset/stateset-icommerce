//! PostgreSQL vendor credit repository implementation

use super::{map_db_error, resolve_currency_with_executor};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::FromRow;
use sqlx::postgres::PgPool;
use stateset_core::{
    ApplyVendorCredit, CommerceError, CreateVendorCredit, CurrencyCode, Result, VendorCredit,
    VendorCreditApplication, VendorCreditApplicationId, VendorCreditFilter, VendorCreditId,
    VendorCreditRepository, VendorCreditStatus, VendorCreditTargetType,
};
use uuid::Uuid;

/// PostgreSQL implementation of `VendorCreditRepository`
#[derive(Debug, Clone)]
pub struct PgVendorCreditRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct VendorCreditRow {
    id: Uuid,
    number: String,
    supplier_id: Uuid,
    vendor_return_id: Option<Uuid>,
    amount: Decimal,
    remaining: Decimal,
    currency: String,
    status: String,
    memo: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct VendorCreditApplicationRow {
    id: Uuid,
    vendor_credit_id: Uuid,
    target_type: String,
    target_id: Uuid,
    amount: Decimal,
    reversed: bool,
    created_at: DateTime<Utc>,
}

impl PgVendorCreditRepository {
    async fn fetch_on(conn: &mut sqlx::PgConnection, id: Uuid) -> Result<Option<VendorCredit>> {
        let row =
            sqlx::query_as::<_, VendorCreditRow>("SELECT * FROM vendor_credits WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await
                .map_err(map_db_error)?;
        row.map(Self::row_to_credit).transpose()
    }
    pub(super) async fn create_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateVendorCredit,
    ) -> Result<VendorCredit> {
        if input.amount <= Decimal::ZERO {
            return Err(CommerceError::ValidationError(
                "vendor credit amount must be positive".into(),
            ));
        }
        let id = VendorCreditId::new();
        let id_uuid = Uuid::from(id);
        let now = Utc::now();
        let number = format!("VC-{}", &id_uuid.to_string()[..8]);
        let currency = resolve_currency_with_executor(input.currency, tx.as_mut()).await?;
        if let Some(return_id) = input.vendor_return_id {
            super::vendor_return_stock::validate_credit_link(
                tx,
                input.supplier_id,
                return_id,
                input.amount,
                currency,
                now,
            )
            .await?;
        }

        sqlx::query(
            "INSERT INTO vendor_credits (id, number, supplier_id, vendor_return_id, amount, remaining, currency, status, memo, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $5, $6, 'open', $7, $8, $8)",
        )
        .bind(id_uuid)
        .bind(&number)
        .bind(input.supplier_id)
        .bind(input.vendor_return_id)
        .bind(input.amount)
        .bind(currency.to_string())
        .bind(&input.memo)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let id_str = id_uuid.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "vendor_credit.created",
                aggregate_type: "vendor_credit",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "number": number,
                    "supplier_id": input.supplier_id,
                    "vendor_return_id": input.vendor_return_id,
                    "amount": input.amount.to_string(),
                    "currency": currency.to_string(),
                    "status": VendorCreditStatus::Open.to_string(),
                }),
            },
        )
        .await?;

        Self::fetch_on(tx.as_mut(), id_uuid).await?.ok_or(CommerceError::NotFound)
    }
    pub(super) async fn apply_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: VendorCreditId,
        input: ApplyVendorCredit,
    ) -> Result<VendorCredit> {
        let id_uuid = Uuid::from(id);
        let credit = Self::fetch_locked(tx, id_uuid).await?;
        if credit.status == VendorCreditStatus::Cancelled {
            return Err(CommerceError::Conflict("cannot apply a cancelled vendor credit".into()));
        }
        if input.amount <= Decimal::ZERO {
            return Err(CommerceError::ValidationError(
                "application amount must be positive".into(),
            ));
        }
        if input.amount > credit.remaining {
            return Err(CommerceError::ValidationError(
                "application exceeds remaining balance".into(),
            ));
        }
        super::ap_settlement::apply(
            tx,
            &input.target_type.to_string(),
            input.target_id,
            credit.supplier_id,
            credit.currency,
            input.amount,
        )
        .await?;
        let id_str = id_uuid.to_string();
        let new_remaining = credit.remaining - input.amount;
        let new_status = Self::status_for(new_remaining, credit.status);
        let app_id = VendorCreditApplicationId::new();

        sqlx::query(
            "INSERT INTO vendor_credit_applications (id, vendor_credit_id, target_type, target_id, amount, reversed, created_at)
             VALUES ($1, $2, $3, $4, $5, FALSE, $6)",
        )
        .bind(Uuid::from(app_id))
        .bind(id_uuid)
        .bind(input.target_type.to_string())
        .bind(input.target_id)
        .bind(input.amount)
        .bind(Utc::now())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        Self::store_balance(tx, id_uuid, new_remaining, new_status).await?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "vendor_credit.applied",
                aggregate_type: "vendor_credit",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "application_id": app_id.to_string(),
                    "target_type": input.target_type.to_string(),
                    "target_id": input.target_id,
                    "amount": input.amount.to_string(),
                    "remaining": new_remaining.to_string(),
                    "status": new_status.to_string(),
                }),
            },
        )
        .await?;
        Self::fetch_on(tx.as_mut(), id_uuid).await?.ok_or(CommerceError::NotFound)
    }
    pub(super) async fn reverse_application_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: VendorCreditId,
        application_id: VendorCreditApplicationId,
    ) -> Result<VendorCredit> {
        let id_uuid = Uuid::from(id);
        let app_uuid = Uuid::from(application_id);

        let credit = Self::fetch_locked(tx, id_uuid).await?;
        let row: Option<(Decimal, bool)> = sqlx::query_as(
            "SELECT amount, reversed FROM vendor_credit_applications WHERE id = $1 AND vendor_credit_id = $2 FOR UPDATE",
        )
        .bind(app_uuid)
        .bind(id_uuid)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let (amount, reversed) = row.ok_or(CommerceError::NotFound)?;
        if reversed {
            return Err(CommerceError::Conflict("application already reversed".into()));
        }

        let (target_kind, target_id) = sqlx::query_as::<_, (String, Uuid)>(
            "SELECT target_type,target_id FROM vendor_credit_applications WHERE id = $1",
        )
        .bind(Uuid::from(application_id))
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        super::ap_settlement::apply(
            tx,
            &target_kind,
            target_id,
            credit.supplier_id,
            credit.currency,
            -amount,
        )
        .await?;
        let id_str = id_uuid.to_string();
        let app_str = app_uuid.to_string();
        let new_remaining = credit.remaining + amount;
        let new_status = Self::status_for(new_remaining, credit.status);

        let app_res =
            sqlx::query("UPDATE vendor_credit_applications SET reversed = TRUE WHERE id = $1")
                .bind(app_uuid)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        if app_res.rows_affected() != 1 {
            return Err(CommerceError::NotFound);
        }
        Self::store_balance(tx, id_uuid, new_remaining, new_status).await?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "vendor_credit.application_reversed",
                aggregate_type: "vendor_credit",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "application_id": app_str,
                    "target_type": target_kind,
                    "target_id": target_id,
                    "amount": amount.to_string(),
                    "remaining": new_remaining.to_string(),
                    "status": new_status.to_string(),
                }),
            },
        )
        .await?;
        Self::fetch_on(tx.as_mut(), id_uuid).await?.ok_or(CommerceError::NotFound)
    }
    pub(super) async fn cancel_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: VendorCreditId,
    ) -> Result<VendorCredit> {
        let id_uuid = Uuid::from(id);
        let id_str = id_uuid.to_string();
        // Lock the credit row before counting so a concurrent apply serializes.
        Self::fetch_locked(tx, id_uuid).await?;
        let (active,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM vendor_credit_applications WHERE vendor_credit_id = $1 AND reversed = FALSE",
        )
        .bind(id_uuid)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if active > 0 {
            return Err(CommerceError::Conflict(
                "cannot cancel a vendor credit with active applications".into(),
            ));
        }
        let updated = sqlx::query(
            "UPDATE vendor_credits SET status = 'cancelled', updated_at = $1 WHERE id = $2",
        )
        .bind(Utc::now())
        .bind(id_uuid)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if updated.rows_affected() != 1 {
            return Err(CommerceError::NotFound);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "vendor_credit.cancelled",
                aggregate_type: "vendor_credit",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "status": VendorCreditStatus::Cancelled.to_string(),
                }),
            },
        )
        .await?;
        Self::fetch_on(tx.as_mut(), id_uuid).await?.ok_or(CommerceError::NotFound)
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn parse_field<T: std::str::FromStr>(raw: &str, field: &str) -> Result<T>
    where
        T::Err: std::fmt::Display,
    {
        raw.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid vendor_credit.{field} '{raw}': {e}"))
        })
    }

    fn row_to_credit(row: VendorCreditRow) -> Result<VendorCredit> {
        Ok(VendorCredit {
            id: row.id.into(),
            number: row.number,
            supplier_id: row.supplier_id,
            vendor_return_id: row.vendor_return_id,
            amount: row.amount,
            remaining: row.remaining,
            currency: Self::parse_field::<CurrencyCode>(&row.currency, "currency")?,
            status: Self::parse_field::<VendorCreditStatus>(&row.status, "status")?,
            memo: row.memo,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    fn row_to_app(row: VendorCreditApplicationRow) -> Result<VendorCreditApplication> {
        Ok(VendorCreditApplication {
            id: row.id.into(),
            vendor_credit_id: row.vendor_credit_id.into(),
            target_type: Self::parse_field::<VendorCreditTargetType>(
                &row.target_type,
                "applications.target_type",
            )?,
            target_id: row.target_id,
            amount: row.amount,
            reversed: row.reversed,
            created_at: row.created_at,
        })
    }

    async fn fetch_async(&self, id: Uuid) -> Result<Option<VendorCredit>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::fetch_on(&mut conn, id).await
    }

    /// Lock the credit row and return it, or `NotFound`.
    async fn fetch_locked(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<VendorCredit> {
        let row = sqlx::query_as::<_, VendorCreditRow>(
            "SELECT * FROM vendor_credits WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        Self::row_to_credit(row)
    }

    /// Recompute status from remaining balance (does not touch cancelled).
    fn status_for(remaining: Decimal, current: VendorCreditStatus) -> VendorCreditStatus {
        if current == VendorCreditStatus::Cancelled {
            VendorCreditStatus::Cancelled
        } else if remaining <= Decimal::ZERO {
            VendorCreditStatus::Applied
        } else {
            VendorCreditStatus::Open
        }
    }

    async fn store_balance(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        remaining: Decimal,
        status: VendorCreditStatus,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE vendor_credits SET remaining = $1, status = $2, updated_at = $3 WHERE id = $4",
        )
        .bind(remaining)
        .bind(status.to_string())
        .bind(Utc::now())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        Ok(())
    }

    /// Create a vendor credit (async)
    pub async fn create_async(&self, input: CreateVendorCredit) -> Result<VendorCredit> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Get a vendor credit by ID (async)
    pub async fn get_async(&self, id: VendorCreditId) -> Result<Option<VendorCredit>> {
        self.fetch_async(id.into()).await
    }

    /// List vendor credits (async)
    pub async fn list_async(&self, filter: VendorCreditFilter) -> Result<Vec<VendorCredit>> {
        let limit = super::effective_limit(filter.limit);
        let offset = i64::from(filter.offset.unwrap_or(0));

        let mut query = String::from("SELECT * FROM vendor_credits WHERE 1=1");
        let mut param_idx = 1;
        if filter.supplier_id.is_some() {
            query.push_str(&format!(" AND supplier_id = ${param_idx}"));
            param_idx += 1;
        }
        if filter.status.is_some() {
            query.push_str(&format!(" AND status = ${param_idx}"));
            param_idx += 1;
        }
        query.push_str(&format!(
            " ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
            param_idx,
            param_idx + 1
        ));

        let mut q = sqlx::query_as::<_, VendorCreditRow>(&query);
        if let Some(supplier_id) = filter.supplier_id {
            q = q.bind(supplier_id);
        }
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }
        let rows = q.bind(limit).bind(offset).fetch_all(&self.pool).await.map_err(map_db_error)?;
        rows.into_iter().map(Self::row_to_credit).collect()
    }

    /// Apply a vendor credit against a target (async)
    pub async fn apply_async(
        &self,
        id: VendorCreditId,
        input: ApplyVendorCredit,
    ) -> Result<VendorCredit> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::apply_tx(&mut tx, id, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// List applications for a vendor credit (async)
    pub async fn list_applications_async(
        &self,
        id: VendorCreditId,
    ) -> Result<Vec<VendorCreditApplication>> {
        let rows = sqlx::query_as::<_, VendorCreditApplicationRow>(
            "SELECT * FROM vendor_credit_applications WHERE vendor_credit_id = $1 ORDER BY created_at",
        )
        .bind(Uuid::from(id))
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;
        rows.into_iter().map(Self::row_to_app).collect()
    }

    /// Reverse an application, restoring the balance (async)
    pub async fn reverse_application_async(
        &self,
        id: VendorCreditId,
        application_id: VendorCreditApplicationId,
    ) -> Result<VendorCredit> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::reverse_application_tx(&mut tx, id, application_id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Cancel a vendor credit with no active applications (async)
    pub async fn cancel_async(&self, id: VendorCreditId) -> Result<VendorCredit> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::cancel_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }
}

impl VendorCreditRepository for PgVendorCreditRepository {
    fn create(&self, input: CreateVendorCredit) -> Result<VendorCredit> {
        super::block_on(self.create_async(input))
    }

    fn get(&self, id: VendorCreditId) -> Result<Option<VendorCredit>> {
        super::block_on(self.get_async(id))
    }

    fn list(&self, filter: VendorCreditFilter) -> Result<Vec<VendorCredit>> {
        super::block_on(self.list_async(filter))
    }

    fn apply(&self, id: VendorCreditId, input: ApplyVendorCredit) -> Result<VendorCredit> {
        super::block_on(self.apply_async(id, input))
    }

    fn list_applications(&self, id: VendorCreditId) -> Result<Vec<VendorCreditApplication>> {
        super::block_on(self.list_applications_async(id))
    }

    fn reverse_application(
        &self,
        id: VendorCreditId,
        application_id: VendorCreditApplicationId,
    ) -> Result<VendorCredit> {
        super::block_on(self.reverse_application_async(id, application_id))
    }

    fn cancel(&self, id: VendorCreditId) -> Result<VendorCredit> {
        super::block_on(self.cancel_async(id))
    }
}
