//! SQLite implementation of currency repository

use chrono::{DateTime, Utc};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{OptionalExtension, params};
use rust_decimal::{Decimal, RoundingStrategy};
use stateset_core::{
    CommerceError, ConversionResult, ConvertCurrency, Currency, ExchangeRate, ExchangeRateFilter,
    Result, SetExchangeRate, StoreCurrencySettings,
};
use uuid::Uuid;

use super::{
    build_in_clause, map_db_error, params_refs, parse_datetime_row, parse_decimal_row,
    parse_enum_row, parse_json_row, parse_uuid_row, uuid_params, with_immediate_transaction,
};
use stateset_core::{BatchResult, validate_batch_size};

/// Fractional digits of precision for stored exchange rates.
///
/// Postgres stores `exchange_rates.rate` as `DECIMAL(20, 10)`, which rounds any
/// higher-precision rate to 10 dp (half away from zero). SQLite stores the rate
/// as TEXT with no such constraint, so we round explicitly to keep conversions
/// identical across backends.
const RATE_SCALE: u32 = 10;

/// SQLite currency repository
#[derive(Debug)]
pub struct SqliteCurrencyRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqliteCurrencyRepository {
    pub(super) fn get_settings_on(
        &self,
        conn: &rusqlite::Connection,
    ) -> Result<StoreCurrencySettings> {
        let result = conn.query_row(
            "SELECT base_currency, enabled_currencies, auto_convert, rounding_mode
             FROM store_currency_settings
             WHERE id = 'default'",
            [],
            |row| {
                let base_currency = parse_enum_row(
                    &row.get::<_, String>(0)?,
                    "store_currency_settings",
                    "base_currency",
                )?;
                let enabled_currencies: Vec<Currency> = parse_json_row(
                    &row.get::<_, String>(1)?,
                    "store_currency_settings",
                    "enabled_currencies",
                )?;
                let auto_convert: bool = row.get::<_, i32>(2)? != 0;
                let rounding_mode = parse_enum_row(
                    &row.get::<_, String>(3)?,
                    "store_currency_settings",
                    "rounding_mode",
                )?;

                Ok(StoreCurrencySettings {
                    base_currency,
                    enabled_currencies,
                    auto_convert,
                    rounding_mode,
                })
            },
        );

        match result {
            Ok(settings) => Ok(settings),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(StoreCurrencySettings::default()),
            Err(e) => Err(map_db_error(e)),
        }
    }

    pub(super) fn set_rate_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        input: SetExchangeRate,
    ) -> rusqlite::Result<ExchangeRate> {
        self.set_rate_at_in_tx(tx, input, Utc::now())
    }

    pub(super) fn set_rate_at_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        input: SetExchangeRate,
        rate_at: DateTime<Utc>,
    ) -> rusqlite::Result<ExchangeRate> {
        if input.rate <= Decimal::ZERO {
            return Err(super::bins::smuggle(CommerceError::ValidationError(
                "Exchange rate must be positive".into(),
            )));
        }
        let id = Uuid::new_v4();
        let now = Utc::now();
        let source = input.source.unwrap_or_else(|| "manual".into());

        // Round to the same scale Postgres enforces via `DECIMAL(20, 10)` so a
        // high-precision rate converts identically on both backends.
        let rate =
            input.rate.round_dp_with_strategy(RATE_SCALE, RoundingStrategy::MidpointAwayFromZero);
        let rate_at_str = rate_at.to_rfc3339();
        let now_str = now.to_rfc3339();

        // Always record in history with the requested effective timestamp.
        let history_id = Uuid::new_v4();
        tx.execute(
            "INSERT INTO exchange_rate_history (id, base_currency, quote_currency, rate, source, rate_at, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![
                history_id.to_string(),
                input.base_currency.code(),
                input.quote_currency.code(),
                rate.to_string(),
                &source,
                &rate_at_str,
                &now_str
            ],
        )?;

        // Only advance the live spot quote when this rate is at least as recent
        // as the existing spot quote, so backfilling historical rates never
        // clobbers current spot pricing.
        let spot_updated = tx.execute(
            "INSERT INTO exchange_rates (id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (base_currency, quote_currency) DO UPDATE SET
                rate = excluded.rate,
                source = excluded.source,
                rate_at = excluded.rate_at,
                updated_at = excluded.updated_at
             WHERE exchange_rates.source = 'seed' OR excluded.rate_at >= exchange_rates.rate_at",
            params![
                id.to_string(),
                input.base_currency.code(),
                input.quote_currency.code(),
                rate.to_string(),
                &source,
                &rate_at_str,
                &now_str,
                &now_str
            ],
        )?;

        let saved = if spot_updated > 0 {
            tx.query_row(
                "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
                 FROM exchange_rates WHERE base_currency = ? AND quote_currency = ?",
                params![input.base_currency.code(), input.quote_currency.code()],
                Self::row_to_exchange_rate,
            )?
        } else {
            ExchangeRate {
                id: history_id,
                base_currency: input.base_currency,
                quote_currency: input.quote_currency,
                rate,
                source,
                rate_at,
                created_at: now,
                updated_at: now,
            }
        };

        let rate_id = saved.id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx,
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
        )?;

        Ok(saved)
    }

    pub(super) fn delete_rate_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<()> {
        let id_str = id.to_string();
        let affected = tx.execute("DELETE FROM exchange_rates WHERE id = ?", params![&id_str])?;
        if affected == 0 {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(CommerceError::NotFound)));
        }
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "currency.exchange_rate_deleted",
                aggregate_type: "exchange_rate",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "rate_id": &id_str,
                }),
            },
        )?;
        Ok(())
    }

    pub(super) fn update_settings_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        settings: StoreCurrencySettings,
    ) -> Result<StoreCurrencySettings> {
        let enabled_json = serde_json::to_string(&settings.enabled_currencies)
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let rounding_str = settings.rounding_mode.to_string();

        {
            let conn = tx;
            let current = super::ledger_fx::base_currency(conn).map_err(map_db_error)?;
            if current.as_str() != settings.base_currency.code() {
                let count: i64 = conn
                    .query_row("SELECT (SELECT COUNT(*) FROM gl_journal_entries) + (SELECT COUNT(*) FROM cost_layers WHERE base_currency IS NOT NULL) + (SELECT COUNT(*) FROM cost_transactions WHERE currency IS NOT NULL)", [], |r| r.get(0))
                    .map_err(map_db_error)?;
                if count > 0 {
                    return Err(CommerceError::Conflict(
                        "Cannot change functional currency after recording ledger or inventory costs".into(),
                    ));
                }
            }

            conn.execute(
                "INSERT INTO store_currency_settings (id, base_currency, enabled_currencies, auto_convert, rounding_mode, updated_at)
                 VALUES ('default', ?, ?, ?, ?, datetime('now'))
                 ON CONFLICT (id) DO UPDATE SET
                    base_currency = excluded.base_currency,
                    enabled_currencies = excluded.enabled_currencies,
                    auto_convert = excluded.auto_convert,
                    rounding_mode = excluded.rounding_mode,
                    updated_at = excluded.updated_at",
                params![
                    settings.base_currency.code(),
                    enabled_json,
                    i32::from(settings.auto_convert),
                    rounding_str
                ],
            )
            .map_err(map_db_error)?;
            super::kernel_outbox::record_outbox_fact(
                conn,
                crate::kernel_outbox::RecordedFact {
                    event_type: "currency.settings_updated",
                    aggregate_type: "currency_settings",
                    aggregate_id: "default",
                    payload: serde_json::json!({
                        "base_currency": settings.base_currency.code(),
                        "enabled_currency_count": settings.enabled_currencies.len(),
                        "auto_convert": settings.auto_convert,
                        "rounding_mode": settings.rounding_mode.to_string(),
                    }),
                },
            )
            .map_err(map_db_error)?;
        }

        self.get_settings_on(tx)
    }

    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn row_to_exchange_rate(row: &rusqlite::Row<'_>) -> rusqlite::Result<ExchangeRate> {
        Ok(ExchangeRate {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "exchange_rate", "id")?,
            base_currency: parse_enum_row(
                &row.get::<_, String>("base_currency")?,
                "exchange_rate",
                "base_currency",
            )?,
            quote_currency: parse_enum_row(
                &row.get::<_, String>("quote_currency")?,
                "exchange_rate",
                "quote_currency",
            )?,
            rate: parse_decimal_row(&row.get::<_, String>("rate")?, "exchange_rate", "rate")?,
            source: row.get("source")?,
            rate_at: parse_datetime_row(
                &row.get::<_, String>("rate_at")?,
                "exchange_rate",
                "rate_at",
            )?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "exchange_rate",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "exchange_rate",
                "updated_at",
            )?,
        })
    }
}

impl stateset_core::CurrencyRepository for SqliteCurrencyRepository {
    fn get_rate(&self, from: Currency, to: Currency) -> Result<Option<ExchangeRate>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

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

        let result = conn.query_row(
            "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
             FROM exchange_rates
             WHERE base_currency = ? AND quote_currency = ?",
            params![from.code(), to.code()],
            Self::row_to_exchange_rate,
        );

        match result {
            Ok(rate) => Ok(Some(rate)),
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                // Try to find inverse rate
                let inverse_result = conn.query_row(
                    "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
                     FROM exchange_rates
                     WHERE base_currency = ? AND quote_currency = ?",
                    params![to.code(), from.code()],
                    |row| {
                        let direct = Self::row_to_exchange_rate(row)?;
                        let inverse_rate = direct.rate;
                        let rate = if inverse_rate.is_zero() {
                            Decimal::ZERO
                        } else {
                            Decimal::ONE / inverse_rate
                        };

                        Ok(ExchangeRate {
                            id: Uuid::new_v4(), // Generated for inverse
                            base_currency: from,
                            quote_currency: to,
                            rate,
                            source: format!("inverse:{}", direct.source),
                            rate_at: direct.rate_at,
                            created_at: Utc::now(),
                            updated_at: Utc::now(),
                        })
                    },
                );

                match inverse_result {
                    Ok(rate) => Ok(Some(rate)),
                    Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                    Err(e) => Err(map_db_error(e)),
                }
            }
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn get_rates_for(&self, base: Currency) -> Result<Vec<ExchangeRate>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut stmt = conn
            .prepare(
                "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
                 FROM exchange_rates
                 WHERE base_currency = ?
                 ORDER BY quote_currency",
            )
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map(params![base.code()], Self::row_to_exchange_rate)
            .map_err(map_db_error)?;

        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(map_db_error)
    }

    fn list_rates(&self, filter: ExchangeRateFilter) -> Result<Vec<ExchangeRate>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut query = String::from(
            "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
             FROM exchange_rates WHERE 1=1",
        );
        let mut params_vec: Vec<String> = Vec::new();

        if let Some(base) = &filter.base_currency {
            query.push_str(" AND base_currency = ?");
            params_vec.push(base.code().to_string());
        }

        if let Some(quote) = &filter.quote_currency {
            query.push_str(" AND quote_currency = ?");
            params_vec.push(quote.code().to_string());
        }

        if let Some(since) = &filter.since {
            query.push_str(" AND rate_at >= ?");
            params_vec.push(since.to_rfc3339());
        }

        query.push_str(" ORDER BY base_currency, quote_currency");
        crate::sqlite::append_limit_offset(&mut query, filter.limit, filter.offset);

        let mut stmt = conn.prepare(&query).map_err(map_db_error)?;
        let params: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(|s| s as &dyn rusqlite::ToSql).collect();

        let rows =
            stmt.query_map(params.as_slice(), Self::row_to_exchange_rate).map_err(map_db_error)?;

        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(map_db_error)
    }

    fn set_rate(&self, input: SetExchangeRate) -> Result<ExchangeRate> {
        with_immediate_transaction(&self.pool, |tx| self.set_rate_in_tx(tx, input.clone()))
    }

    fn set_rate_at(&self, input: SetExchangeRate, rate_at: DateTime<Utc>) -> Result<ExchangeRate> {
        with_immediate_transaction(&self.pool, |tx| {
            self.set_rate_at_in_tx(tx, input.clone(), rate_at)
        })
    }

    fn get_rate_as_of(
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
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let date_str = as_of.to_string();
        let row = conn
            .query_row(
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
                 WHERE ((base_currency = ?1 AND quote_currency = ?2) OR (base_currency = ?2 AND quote_currency = ?1))
                   AND substr(CAST(rate_at AS TEXT), 1, 10) <= ?3
                 ORDER BY rate_at DESC, created_at DESC, id DESC
                 LIMIT 1",
                params![from.code(), to.code(), &date_str],
                Self::row_to_exchange_rate,
            )
            .optional()
            .map_err(map_db_error)?;
        match row {
            Some(mut r) if r.base_currency == to && r.quote_currency == from => {
                if r.rate.is_zero() {
                    return Ok(None);
                }
                r.base_currency = from;
                r.quote_currency = to;
                r.rate = Decimal::ONE / r.rate;
                Ok(Some(r))
            }
            other => Ok(other),
        }
    }

    fn set_rates(&self, rates: Vec<SetExchangeRate>) -> Result<Vec<ExchangeRate>> {
        rates.into_iter().map(|r| self.set_rate(r)).collect()
    }

    fn delete_rate(&self, id: Uuid) -> Result<()> {
        with_immediate_transaction(&self.pool, |tx| self.delete_rate_in_tx(tx, id))
    }

    fn convert(&self, input: ConvertCurrency) -> Result<ConversionResult> {
        // Same currency = no conversion needed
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

        let rate = self.get_rate(input.from, input.to)?.ok_or(CommerceError::ValidationError(
            format!("No exchange rate found for {} to {}", input.from, input.to),
        ))?;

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

    fn get_settings(&self) -> Result<StoreCurrencySettings> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        self.get_settings_on(&conn)
    }

    fn update_settings(&self, settings: StoreCurrencySettings) -> Result<StoreCurrencySettings> {
        with_immediate_transaction(&self.pool, |tx| {
            self.update_settings_in_tx(tx, settings.clone()).map_err(super::bins::smuggle)
        })
    }

    // === Batch Operations ===

    fn set_rates_atomic(&self, rates: Vec<SetExchangeRate>) -> Result<Vec<ExchangeRate>> {
        validate_batch_size(&rates)?;

        if rates.is_empty() {
            return Ok(Vec::new());
        }

        let mut conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;

        let now = Utc::now();
        let mut results: Vec<ExchangeRate> = Vec::with_capacity(rates.len());

        for input in &rates {
            if input.rate <= Decimal::ZERO {
                return Err(CommerceError::ValidationError(
                    "Exchange rate must be positive".into(),
                ));
            }
            let id = Uuid::new_v4();
            let source = input.source.clone().unwrap_or_else(|| "manual".into());

            // Match Postgres `DECIMAL(20, 10)` precision (see `RATE_SCALE`).
            let rate = input
                .rate
                .round_dp_with_strategy(RATE_SCALE, RoundingStrategy::MidpointAwayFromZero);

            // Upsert the rate
            tx.execute(
                "INSERT INTO exchange_rates (id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT (base_currency, quote_currency) DO UPDATE SET
                    rate = excluded.rate,
                    source = excluded.source,
                    rate_at = excluded.rate_at,
                    updated_at = excluded.updated_at",
                params![
                    id.to_string(),
                    input.base_currency.code(),
                    input.quote_currency.code(),
                    rate.to_string(),
                    &source,
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                    now.to_rfc3339()
                ],
            )
            .map_err(map_db_error)?;

            // Record in history
            tx.execute(
                "INSERT INTO exchange_rate_history (id, base_currency, quote_currency, rate, source, rate_at)
                 VALUES (?, ?, ?, ?, ?, ?)",
                params![
                    Uuid::new_v4().to_string(),
                    input.base_currency.code(),
                    input.quote_currency.code(),
                    rate.to_string(),
                    &source,
                    now.to_rfc3339()
                ],
            )
            .map_err(map_db_error)?;

            let saved = tx
                .query_row(
                    "SELECT id, base_currency, quote_currency, rate, source, rate_at, created_at, updated_at
                     FROM exchange_rates WHERE base_currency = ? AND quote_currency = ?",
                    params![input.base_currency.code(), input.quote_currency.code()],
                    Self::row_to_exchange_rate,
                )
                .map_err(map_db_error)?;

            let rate_id = saved.id.to_string();
            super::kernel_outbox::record_outbox_fact(
                &tx,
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
            .map_err(map_db_error)?;

            results.push(saved);
        }

        tx.commit().map_err(map_db_error)?;

        Ok(results)
    }

    fn delete_rates_batch(&self, ids: Vec<Uuid>) -> Result<BatchResult<Uuid>> {
        validate_batch_size(&ids)?;

        let mut result = BatchResult::with_capacity(ids.len());

        for (index, id) in ids.into_iter().enumerate() {
            match self.delete_rate(id) {
                Ok(()) => result.record_success(id),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    fn delete_rates_atomic(&self, ids: Vec<Uuid>) -> Result<()> {
        validate_batch_size(&ids)?;

        if ids.is_empty() {
            return Ok(());
        }

        let mut conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;

        let in_clause = build_in_clause(ids.len());
        let query = format!("DELETE FROM exchange_rates WHERE id IN ({in_clause})");

        let params = uuid_params(&ids);
        let params_ref = params_refs(&params);

        let affected = tx.execute(&query, params_ref.as_slice()).map_err(map_db_error)?;

        if affected != ids.len() {
            // Not all rates were found - rollback by not committing
            return Err(CommerceError::NotFound);
        }

        for id in &ids {
            let id_str = id.to_string();
            super::kernel_outbox::record_outbox_fact(
                &tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "currency.exchange_rate_deleted",
                    aggregate_type: "exchange_rate",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "rate_id": &id_str,
                    }),
                },
            )
            .map_err(map_db_error)?;
        }

        tx.commit().map_err(map_db_error)?;
        Ok(())
    }

    fn get_rates_batch(&self, pairs: Vec<(Currency, Currency)>) -> Result<Vec<ExchangeRate>> {
        validate_batch_size(&pairs)?;

        let mut results = Vec::with_capacity(pairs.len());

        for (from, to) in pairs {
            if let Some(rate) = self.get_rate(from, to)? {
                results.push(rate);
            }
        }

        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteDatabase;
    use rust_decimal_macros::dec;
    use stateset_core::{Currency, CurrencyRepository, ExchangeRateFilter};

    fn fresh_repo() -> SqliteCurrencyRepository {
        SqliteDatabase::in_memory().expect("in-memory").currency()
    }

    fn set(repo: &SqliteCurrencyRepository, base: Currency, quote: Currency) {
        repo.set_rate(SetExchangeRate {
            base_currency: base,
            quote_currency: quote,
            rate: dec!(1.5),
            source: None,
        })
        .expect("set rate");
    }

    #[test]
    fn list_rates_applies_limit_and_offset() {
        let repo = fresh_repo();
        set(&repo, Currency::USD, Currency::EUR);
        set(&repo, Currency::USD, Currency::GBP);
        set(&repo, Currency::USD, Currency::JPY);

        // The database pre-seeds exchange rates, so assert relative to the
        // unpaginated result rather than an absolute count.
        let all = repo.list_rates(ExchangeRateFilter::default()).expect("list all");
        assert!(all.len() >= 3, "expected at least the three inserted rates");

        let page = repo
            .list_rates(ExchangeRateFilter { limit: Some(2), ..Default::default() })
            .expect("limited");
        assert_eq!(page.len(), 2, "limit must bound the result set");
        assert_eq!(page[0].id, all[0].id);
        assert_eq!(page[1].id, all[1].id);

        let rest = repo
            .list_rates(ExchangeRateFilter { offset: Some(2), ..Default::default() })
            .expect("offset");
        assert_eq!(rest.len(), all.len() - 2, "offset must skip the first rows");
        assert_eq!(rest[0].id, all[2].id);
    }

    #[test]
    fn failed_history_insert_rolls_back_current_rate() {
        let repo = fresh_repo();
        set(&repo, Currency::USD, Currency::EUR);
        let before = repo.get_rate(Currency::USD, Currency::EUR).expect("get").expect("rate");
        let conn = repo.pool.get().expect("conn");
        conn.execute_batch(
            "CREATE TRIGGER reject_rate_history BEFORE INSERT ON exchange_rate_history
             BEGIN SELECT RAISE(ABORT, 'history unavailable'); END;",
        )
        .expect("install failure trigger");

        assert!(
            repo.set_rate(SetExchangeRate {
                base_currency: Currency::USD,
                quote_currency: Currency::EUR,
                rate: dec!(2.5),
                source: Some("rollback-test".into()),
            })
            .is_err()
        );
        let after = repo.get_rate(Currency::USD, Currency::EUR).expect("get").expect("rate");
        assert_eq!(after.rate, before.rate);
        assert_eq!(after.source, before.source);
        assert_eq!(after.rate_at, before.rate_at);
    }
}
