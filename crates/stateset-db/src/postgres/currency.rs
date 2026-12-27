//! PostgreSQL implementation of currency repository

use super::map_db_error;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::FromRow;
use sqlx::postgres::PgPool;
use stateset_core::{
    BatchError, BatchErrorCode, BatchResult, CommerceError, ConversionResult, ConvertCurrency,
    Currency, CurrencyRepository, ExchangeRate, ExchangeRateFilter, Result, RoundingMode,
    SetExchangeRate, StoreCurrencySettings, validate_batch_size,
};
use std::str::FromStr;
use uuid::Uuid;

/// PostgreSQL currency repository
#[derive(Debug, Clone)]
pub struct PgCurrencyRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct ExchangeRateRow {
    id: Uuid,
    base_currency: String,
    quote_currency: String,
    rate: Decimal,
    source: String,
    rate_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct SettingsRow {
    base_currency: String,
    enabled_currencies: serde_json::Value,
    auto_convert: bool,
    rounding_mode: String,
}

impl PgCurrencyRepository {
    pub(super) async fn get_settings_on<'e>(
        conn: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
    ) -> Result<StoreCurrencySettings> {
        let row = sqlx::query_as::<_, SettingsRow>(
            "SELECT base_currency, enabled_currencies, auto_convert, rounding_mode
             FROM store_currency_settings WHERE id = 'default'",
        )
        .fetch_optional(conn)
        .await
        .map_err(map_db_error)?;

        match row {
            Some(row) => {
                let base_currency = Self::parse_currency(
                    &row.base_currency,
                    "store_currency_settings",
                    "base_currency",
                )?;
                let enabled_currencies: Vec<Currency> =
                    serde_json::from_value(row.enabled_currencies).map_err(|e| {
                        CommerceError::DatabaseError(format!(
                            "Invalid JSON for store_currency_settings.enabled_currencies: {}",
                            e
                        ))
                    })?;
                let rounding_mode_str = row.rounding_mode;
                let rounding_mode: RoundingMode = rounding_mode_str.parse().map_err(|e| {
                    CommerceError::DatabaseError(format!(
                        "Invalid store_currency_settings.rounding_mode '{}': {}",
                        rounding_mode_str, e
                    ))
                })?;

                Ok(StoreCurrencySettings {
                    base_currency,
                    enabled_currencies,
                    auto_convert: row.auto_convert,
                    rounding_mode,
                })
            }
            None => Ok(StoreCurrencySettings::default()),
        }
    }

    pub(super) async fn set_rate_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: SetExchangeRate,
    ) -> Result<ExchangeRate> {
        Self::set_rate_at_in_tx(tx, input, Utc::now()).await
    }

    pub(super) async fn set_rate_at_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: SetExchangeRate,
        rate_at: DateTime<Utc>,
    ) -> Result<ExchangeRate> {
        if input.rate <= Decimal::ZERO {
            return Err(CommerceError::ValidationError("Exchange rate must be positive".into()));
        }
        let id = Uuid::new_v4();
        let now = Utc::now();
        let source = input.source.unwrap_or_else(|| "manual".into());

        // Always record in history with the requested effective timestamp.
        let history_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO exchange_rate_history (id, base_currency, quote_currency, rate, source, rate_at, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(history_id)
        .bind(input.base_currency.code())
        .bind(input.quote_currency.code())
        .bind(input.rate)
        .bind(&source)
        .bind(rate_at)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        // Only advance the live spot quote when this rate is at least as recent
        // as the existing spot quote so historical backfills never overwrite spot.
        let spot_row = sqlx::query_as::<_, ExchangeRateRow>(
            "INSERT INTO exchange_rates (id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (base_currency, quote_currency) DO UPDATE SET
                rate = EXCLUDED.rate,
                source = EXCLUDED.source,
                rate_at = EXCLUDED.rate_at,
                updated_at = EXCLUDED.updated_at
             WHERE exchange_rates.source = 'seed' OR EXCLUDED.rate_at >= exchange_rates.rate_at
             RETURNING id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at",
        )
        .bind(id)
        .bind(input.base_currency.code())
        .bind(input.quote_currency.code())
        .bind(input.rate)
        .bind(&source)
        .bind(rate_at)
        .bind(now)
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let saved = match spot_row {
            Some(row) => Self::row_to_exchange_rate(row)?,
            None => ExchangeRate {
                id: history_id,
                base_currency: input.base_currency,
                quote_currency: input.quote_currency,
                rate: input.rate,
                source: source.clone(),
                rate_at,
                created_at: now,
                updated_at: now,
            },
        };
        let rate_id = saved.id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "currency.exchange_rate_set",
                aggregate_type: "exchange_rate",
                aggregate_id: &rate_id,
                payload: serde_json::json!({
                    "rate_id": &rate_id,
                    "base_currency": saved.base_currency.code(),
                    "quote_currency": saved.quote_currency.code(),
                    "rate": saved.rate.to_string(),
                    "rate_at": saved.rate_at.to_rfc3339(),
                    "source": &saved.source,
                }),
            },
        )
        .await?;

        Ok(saved)
    }

    /// Set an effective-dated exchange rate (async)
    pub async fn set_rate_at_async(
        &self,
        input: SetExchangeRate,
        rate_at: DateTime<Utc>,
    ) -> Result<ExchangeRate> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let saved = Self::set_rate_at_in_tx(&mut tx, input, rate_at).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(saved)
    }

    /// Get effective exchange rate on or before `as_of` (async)
    pub async fn get_rate_as_of_async(
        &self,
        from: Currency,
        to: Currency,
        as_of: chrono::NaiveDate,
    ) -> Result<Option<ExchangeRate>> {
        if from == to {
            let now = Utc::now();
            return Ok(Some(ExchangeRate {
                id: Uuid::nil(),
                base_currency: from,
                quote_currency: to,
                rate: Decimal::ONE,
                source: "identity".into(),
                rate_at: now,
                created_at: now,
                updated_at: now,
            }));
        }
        let date_str = as_of.to_string();
        let row = sqlx::query_as::<_, ExchangeRateRow>(
            "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
             FROM (
                 SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, created_at AS updated_at
                 FROM exchange_rate_history
                 WHERE source != 'seed'
                 UNION ALL
                 SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
                 FROM exchange_rates
                 WHERE source != 'seed'
             ) r
             WHERE ((base_currency = $1 AND quote_currency = $2) OR (base_currency = $2 AND quote_currency = $1))
               AND substr(CAST(rate_at AS TEXT), 1, 10) <= $3
             ORDER BY rate_at DESC, created_at DESC, id DESC
             LIMIT 1",
        )
        .bind(from.code())
        .bind(to.code())
        .bind(&date_str)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;
        match row {
            Some(row) => {
                let mut r = Self::row_to_exchange_rate(row)?;
                if r.base_currency == to && r.quote_currency == from {
                    if r.rate.is_zero() {
                        return Ok(None);
                    }
                    r.base_currency = from;
                    r.quote_currency = to;
                    r.rate = Decimal::ONE / r.rate;
                }
                Ok(Some(r))
            }
            None => Ok(None),
        }
    }

    pub(super) async fn delete_rate_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<()> {
        let result = sqlx::query("DELETE FROM exchange_rates WHERE id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        if result.rows_affected() == 0 {
            return Err(CommerceError::NotFound);
        }

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "currency.exchange_rate_deleted",
                aggregate_type: "exchange_rate",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "rate_id": &id_str,
                }),
            },
        )
        .await?;

        Ok(())
    }

    pub(super) async fn update_settings_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        settings: StoreCurrencySettings,
    ) -> Result<StoreCurrencySettings> {
        let enabled_json = serde_json::to_value(&settings.enabled_currencies)
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let rounding_str = settings.rounding_mode.to_string();

        sqlx::query("SELECT pg_advisory_xact_lock(42420020)")
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let current = super::ledger_fx::base_currency(tx).await?;
        if current.as_str() != settings.base_currency.code() {
            let used: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM gl_journal_entries) OR EXISTS(SELECT 1 FROM cost_layers WHERE base_currency IS NOT NULL) OR EXISTS(SELECT 1 FROM cost_transactions WHERE currency IS NOT NULL)")
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            if used {
                return Err(CommerceError::Conflict(
                    "Cannot change functional currency after recording ledger or inventory costs"
                        .into(),
                ));
            }
        }
        sqlx::query(
            "INSERT INTO store_currency_settings (id, base_currency, enabled_currencies, auto_convert, rounding_mode, updated_at)
             VALUES ('default', $1, $2, $3, $4, NOW())
             ON CONFLICT (id) DO UPDATE SET
                base_currency = EXCLUDED.base_currency,
                enabled_currencies = EXCLUDED.enabled_currencies,
                auto_convert = EXCLUDED.auto_convert,
                rounding_mode = EXCLUDED.rounding_mode,
                updated_at = EXCLUDED.updated_at",
        )
        .bind(settings.base_currency.code())
        .bind(enabled_json)
        .bind(settings.auto_convert)
        .bind(&rounding_str)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "currency.settings_updated",
                aggregate_type: "currency_settings",
                aggregate_id: "default",
                payload: serde_json::json!({
                    "base_currency": settings.base_currency.code(),
                    "enabled_currency_count": settings.enabled_currencies.len(),
                    "auto_convert": settings.auto_convert,
                    "rounding_mode": &rounding_str,
                }),
            },
        )
        .await?;

        Self::get_settings_on(tx.as_mut()).await
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn parse_currency(s: &str, entity: &str, field: &str) -> Result<Currency> {
        Currency::from_str(s).map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid {}.{} '{}': {}", entity, field, s, e))
        })
    }

    fn row_to_exchange_rate(row: ExchangeRateRow) -> Result<ExchangeRate> {
        Ok(ExchangeRate {
            id: row.id,
            base_currency: Self::parse_currency(
                &row.base_currency,
                "exchange_rate",
                "base_currency",
            )?,
            quote_currency: Self::parse_currency(
                &row.quote_currency,
                "exchange_rate",
                "quote_currency",
            )?,
            rate: row.rate,
            source: row.source,
            rate_at: row.rate_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    /// Get rate (async)
    pub async fn get_rate_async(
        &self,
        from: Currency,
        to: Currency,
    ) -> Result<Option<ExchangeRate>> {
        // Same currency = rate of 1
        if from == to {
            return Ok(Some(ExchangeRate {
                id: Uuid::nil(),
                base_currency: from,
                quote_currency: to,
                rate: Decimal::ONE,
                source: "identity".into(),
                rate_at: Utc::now(),
                created_at: Utc::now(),
                updated_at: Utc::now(),
            }));
        }

        // Try direct rate
        let row = sqlx::query_as::<_, ExchangeRateRow>(
            "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
             FROM exchange_rates WHERE base_currency = $1 AND quote_currency = $2",
        )
        .bind(from.code())
        .bind(to.code())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        if let Some(row) = row {
            return Ok(Some(Self::row_to_exchange_rate(row)?));
        }

        // Try inverse rate
        let inverse_row = sqlx::query_as::<_, ExchangeRateRow>(
            "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
             FROM exchange_rates WHERE base_currency = $1 AND quote_currency = $2",
        )
        .bind(to.code())
        .bind(from.code())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        if let Some(row) = inverse_row {
            let inverse_rate =
                if row.rate.is_zero() { Decimal::ZERO } else { Decimal::ONE / row.rate };

            return Ok(Some(ExchangeRate {
                id: Uuid::new_v4(),
                base_currency: from,
                quote_currency: to,
                rate: inverse_rate,
                source: format!("inverse:{}", row.source),
                rate_at: row.rate_at,
                created_at: Utc::now(),
                updated_at: Utc::now(),
            }));
        }

        Ok(None)
    }

    /// Get rates for base currency (async)
    pub async fn get_rates_for_async(&self, base: Currency) -> Result<Vec<ExchangeRate>> {
        let rows = sqlx::query_as::<_, ExchangeRateRow>(
            "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
             FROM exchange_rates WHERE base_currency = $1 ORDER BY quote_currency",
        )
        .bind(base.code())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_exchange_rate).collect()
    }

    /// List rates (async)
    pub async fn list_rates_async(&self, filter: ExchangeRateFilter) -> Result<Vec<ExchangeRate>> {
        let mut query = String::from(
            "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
             FROM exchange_rates WHERE 1=1",
        );
        let mut param_idx = 1;

        if filter.base_currency.is_some() {
            query.push_str(&format!(" AND base_currency = ${}", param_idx));
            param_idx += 1;
        }
        if filter.quote_currency.is_some() {
            query.push_str(&format!(" AND quote_currency = ${}", param_idx));
            param_idx += 1;
        }
        if filter.since.is_some() {
            query.push_str(&format!(" AND rate_at >= ${}", param_idx));
        }
        query.push_str(" ORDER BY base_currency, quote_currency");
        let limit = super::effective_limit(filter.limit);
        let offset = i64::from(filter.offset.unwrap_or(0));
        query.push_str(&format!(" LIMIT {limit} OFFSET {offset}"));

        // Build query with bindings
        let mut q = sqlx::query_as::<_, ExchangeRateRow>(&query);

        if let Some(base) = &filter.base_currency {
            q = q.bind(base.code());
        }
        if let Some(quote) = &filter.quote_currency {
            q = q.bind(quote.code());
        }
        if let Some(since) = &filter.since {
            q = q.bind(since);
        }

        let rows = q.fetch_all(&self.pool).await.map_err(map_db_error)?;
        rows.into_iter().map(Self::row_to_exchange_rate).collect()
    }

    /// Set rate (async)
    pub async fn set_rate_async(&self, input: SetExchangeRate) -> Result<ExchangeRate> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::set_rate_in_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Delete rate (async)
    pub async fn delete_rate_async(&self, id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        Self::delete_rate_in_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)
    }

    /// Convert currency (async)
    pub async fn convert_async(&self, input: ConvertCurrency) -> Result<ConversionResult> {
        if input.from == input.to {
            return Ok(ConversionResult {
                original_amount: input.amount,
                original_currency: input.from,
                converted_amount: input.amount,
                target_currency: input.to,
                rate: Decimal::ONE,
                inverse_rate: Decimal::ONE,
                rate_at: Utc::now(),
            });
        }

        let rate = self.get_rate_async(input.from, input.to).await?.ok_or_else(|| {
            CommerceError::ValidationError(format!(
                "No exchange rate found for {} to {}",
                input.from, input.to
            ))
        })?;

        let converted_amount = input.amount * rate.rate;
        let inverse_rate =
            if rate.rate.is_zero() { Decimal::ZERO } else { Decimal::ONE / rate.rate };

        Ok(ConversionResult {
            original_amount: input.amount,
            original_currency: input.from,
            converted_amount,
            target_currency: input.to,
            rate: rate.rate,
            inverse_rate,
            rate_at: rate.rate_at,
        })
    }

    /// Get settings (async)
    pub async fn get_settings_async(&self) -> Result<StoreCurrencySettings> {
        Self::get_settings_on(&self.pool).await
    }

    /// Update settings (async)
    pub async fn update_settings_async(
        &self,
        settings: StoreCurrencySettings,
    ) -> Result<StoreCurrencySettings> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::update_settings_in_tx(&mut tx, settings).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    // === Batch Operations (async) ===

    /// Set multiple exchange rates atomically (async)
    pub async fn set_rates_atomic_async(
        &self,
        rates: Vec<SetExchangeRate>,
    ) -> Result<Vec<ExchangeRate>> {
        validate_batch_size(&rates)?;

        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut results = Vec::with_capacity(rates.len());

        for input in &rates {
            if input.rate <= Decimal::ZERO {
                return Err(CommerceError::ValidationError(
                    "Exchange rate must be positive".into(),
                ));
            }
            let id = Uuid::new_v4();
            let now = Utc::now();
            let source = input.source.clone().unwrap_or_else(|| "manual".into());

            // Upsert the rate within transaction
            sqlx::query(
                "INSERT INTO exchange_rates (id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (base_currency, quote_currency) DO UPDATE SET
                    rate = EXCLUDED.rate,
                    source = EXCLUDED.source,
                    rate_at = EXCLUDED.rate_at,
                    updated_at = EXCLUDED.updated_at",
            )
            .bind(id)
            .bind(input.base_currency.code())
            .bind(input.quote_currency.code())
            .bind(input.rate)
            .bind(&source)
            .bind(now)
            .bind(now)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

            // Record in history within transaction
            sqlx::query(
                "INSERT INTO exchange_rate_history (base_currency, quote_currency, rate, source, rate_at)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(input.base_currency.code())
            .bind(input.quote_currency.code())
            .bind(input.rate)
            .bind(&source)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

            // Fetch the inserted/updated rate
            let row = sqlx::query_as::<_, ExchangeRateRow>(
                "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
                 FROM exchange_rates WHERE base_currency = $1 AND quote_currency = $2",
            )
            .bind(input.base_currency.code())
            .bind(input.quote_currency.code())
            .fetch_one(tx.as_mut())
            .await
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

            let saved = Self::row_to_exchange_rate(row)?;
            let rate_id = saved.id.to_string();
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "currency.exchange_rate_set",
                    aggregate_type: "exchange_rate",
                    aggregate_id: &rate_id,
                    payload: serde_json::json!({
                        "rate_id": &rate_id,
                        "base_currency": saved.base_currency.code(),
                        "quote_currency": saved.quote_currency.code(),
                        "rate": saved.rate.to_string(),
                        "source": &saved.source,
                    }),
                },
            )
            .await?;

            results.push(saved);
        }

        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        Ok(results)
    }

    /// Delete multiple exchange rates with partial success (async)
    pub async fn delete_rates_batch_async(&self, ids: Vec<Uuid>) -> Result<BatchResult<Uuid>> {
        validate_batch_size(&ids)?;

        let mut result = BatchResult::with_capacity(ids.len());

        for (index, id) in ids.into_iter().enumerate() {
            match self.delete_rate_async(id).await {
                Ok(()) => {
                    result.record_success(id);
                }
                Err(CommerceError::NotFound) => {
                    result.failed.push(BatchError {
                        index,
                        id: Some(id.to_string()),
                        error: "Exchange rate not found".to_string(),
                        code: BatchErrorCode::NotFound,
                    });
                    result.failure_count += 1;
                    result.total_attempted += 1;
                }
                Err(e) => {
                    result.failed.push(BatchError {
                        index,
                        id: Some(id.to_string()),
                        error: e.to_string(),
                        code: BatchErrorCode::DatabaseError,
                    });
                    result.failure_count += 1;
                    result.total_attempted += 1;
                }
            }
        }

        Ok(result)
    }

    /// Delete multiple exchange rates atomically (async)
    pub async fn delete_rates_atomic_async(&self, ids: Vec<Uuid>) -> Result<()> {
        validate_batch_size(&ids)?;

        if ids.is_empty() {
            return Ok(());
        }

        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        for id in &ids {
            let result = sqlx::query("DELETE FROM exchange_rates WHERE id = $1")
                .bind(id)
                .execute(tx.as_mut())
                .await
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

            if result.rows_affected() == 0 {
                // Rollback happens automatically when tx is dropped
                return Err(CommerceError::NotFound);
            }

            let id_str = id.to_string();
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "currency.exchange_rate_deleted",
                    aggregate_type: "exchange_rate",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "rate_id": &id_str,
                    }),
                },
            )
            .await?;
        }

        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        Ok(())
    }

    /// Get multiple exchange rates by currency pairs (async)
    pub async fn get_rates_batch_async(
        &self,
        pairs: Vec<(Currency, Currency)>,
    ) -> Result<Vec<ExchangeRate>> {
        validate_batch_size(&pairs)?;

        let mut results = Vec::with_capacity(pairs.len());

        for (from, to) in pairs {
            if let Some(rate) = self.get_rate_async(from, to).await? {
                results.push(rate);
            }
        }

        Ok(results)
    }
}

impl CurrencyRepository for PgCurrencyRepository {
    fn get_rate(&self, from: Currency, to: Currency) -> Result<Option<ExchangeRate>> {
        super::block_on(self.get_rate_async(from, to))
    }

    fn get_rates_for(&self, base: Currency) -> Result<Vec<ExchangeRate>> {
        super::block_on(self.get_rates_for_async(base))
    }

    fn list_rates(&self, filter: ExchangeRateFilter) -> Result<Vec<ExchangeRate>> {
        super::block_on(self.list_rates_async(filter))
    }

    fn set_rate(&self, input: SetExchangeRate) -> Result<ExchangeRate> {
        super::block_on(self.set_rate_async(input))
    }

    fn set_rate_at(&self, input: SetExchangeRate, rate_at: DateTime<Utc>) -> Result<ExchangeRate> {
        super::block_on(self.set_rate_at_async(input, rate_at))
    }

    fn get_rate_as_of(
        &self,
        from: Currency,
        to: Currency,
        as_of: chrono::NaiveDate,
    ) -> Result<Option<ExchangeRate>> {
        super::block_on(self.get_rate_as_of_async(from, to, as_of))
    }

    fn set_rates(&self, rates: Vec<SetExchangeRate>) -> Result<Vec<ExchangeRate>> {
        let mut results = Vec::new();
        for rate in rates {
            results.push(self.set_rate(rate)?);
        }
        Ok(results)
    }

    fn delete_rate(&self, id: Uuid) -> Result<()> {
        super::block_on(self.delete_rate_async(id))
    }

    fn convert(&self, input: ConvertCurrency) -> Result<ConversionResult> {
        super::block_on(self.convert_async(input))
    }

    fn get_settings(&self) -> Result<StoreCurrencySettings> {
        super::block_on(self.get_settings_async())
    }

    fn update_settings(&self, settings: StoreCurrencySettings) -> Result<StoreCurrencySettings> {
        super::block_on(self.update_settings_async(settings))
    }

    // === Batch Operations ===

    fn set_rates_atomic(&self, rates: Vec<SetExchangeRate>) -> Result<Vec<ExchangeRate>> {
        super::block_on(self.set_rates_atomic_async(rates))
    }

    fn delete_rates_batch(&self, ids: Vec<Uuid>) -> Result<BatchResult<Uuid>> {
        super::block_on(self.delete_rates_batch_async(ids))
    }

    fn delete_rates_atomic(&self, ids: Vec<Uuid>) -> Result<()> {
        super::block_on(self.delete_rates_atomic_async(ids))
    }

    fn get_rates_batch(&self, pairs: Vec<(Currency, Currency)>) -> Result<Vec<ExchangeRate>> {
        super::block_on(self.get_rates_batch_async(pairs))
    }
}
