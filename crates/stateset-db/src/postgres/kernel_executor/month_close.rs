//! Run each subledger and the final close inside the command's transaction.
use super::*;
use crate::kernel::month_close::{account_item, fx_report, started_step, validate_config};
use crate::postgres as db;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use stateset_core::{CloseAccountingMonth, CloseMonthReport, CloseMonthStepReport, PeriodStatus};

const PERIOD: &str = "
    SELECT period_name, start_date, end_date, status
    FROM gl_periods
    WHERE id=$1
    FOR UPDATE";

const IN_SERVICE_ASSETS: &str = "
    SELECT id, asset_number, in_service_date
    FROM fixed_assets
    WHERE status='in_service'
      AND in_service_date IS NOT NULL
    ORDER BY id
    FOR UPDATE";

const DEPRECIATION_SCHEDULE: &str = "
    SELECT COUNT(*), COUNT(*) FILTER (WHERE due), COALESCE(SUM(amount) FILTER (WHERE due),0)
    FROM (
        SELECT amount,
               (status='scheduled'
                AND period>=1
                AND (date_trunc('month', $3::date)::date + make_interval(months => period) - interval '1 day')::date <= $2::date) AS due
        FROM fixed_asset_depreciation_entries
        WHERE asset_id=$1
    ) AS schedule";

const ACTIVE_OBLIGATIONS: &str = "
    SELECT o.id, c.contract_number
    FROM performance_obligations o
    JOIN revenue_contracts c ON o.contract_id=c.id
    WHERE c.status='active'
    ORDER BY o.id
    FOR UPDATE OF o, c";

const REVENUE_SCHEDULE: &str = "
    SELECT COUNT(*), COUNT(*) FILTER (WHERE due), COALESCE(SUM(amount) FILTER (WHERE due),0)
    FROM (
        SELECT amount, (status='deferred' AND period_start <= $2) AS due
        FROM revenue_schedule_entries
        WHERE obligation_id=$1
    ) AS schedule";

impl PgKernelExecutor {
    pub(super) async fn close_month(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        p: &CloseAccountingMonth,
        actor: &str,
    ) -> Result<CloseMonthReport> {
        let (name, start, end, status) =
            sqlx::query_as::<_, (String, NaiveDate, NaiveDate, String)>(PERIOD)
                .bind(p.period_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(db::map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let config = db::PgGeneralLedgerRepository::get_auto_posting_config_tx(tx).await?;
        let ledger = db::PgGeneralLedgerRepository::new(self.pool.clone());
        validate_config(p, config)?;
        let mut period_status =
            status.parse::<PeriodStatus>().map_err(CommerceError::DatabaseError)?;
        let mut depreciation = CloseMonthStepReport::skipped(None);
        if !p.skip_depreciation {
            depreciation = started_step(p.dry_run);
            let items = sqlx::query_as::<_, (Uuid, String, NaiveDate)>(IN_SERVICE_ASSETS)
                .fetch_all(tx.as_mut())
                .await
                .map_err(db::map_db_error)?;
            for (id, label, service) in items {
                let (scheduled, due, amount) =
                    sqlx::query_as::<_, (i64, i64, Decimal)>(DEPRECIATION_SCHEDULE)
                        .bind(id)
                        .bind(end)
                        .bind(service)
                        .fetch_one(tx.as_mut())
                        .await
                        .map_err(db::map_db_error)?;
                let label = format!("asset {label}");
                if scheduled == 0 {
                    depreciation
                        .warnings
                        .push(format!("{label}: no depreciation schedule generated"));
                    depreciation.failed_item_count += 1;
                    continue;
                }
                if due == 0 {
                    continue;
                }
                let posted = if p.dry_run {
                    Ok(())
                } else {
                    let mut item =
                        sqlx::Acquire::begin(&mut *tx).await.map_err(db::map_db_error)?;
                    let posted = db::PgFixedAssetRepository::new(self.pool.clone())
                        .post_depreciation_tx(
                            &mut item,
                            id,
                            u32::try_from(due).map_err(|_| {
                                CommerceError::ValidationError(
                                    "Too many due depreciation entries".into(),
                                )
                            })?,
                        )
                        .await
                        .map(|_| ());
                    if posted.is_ok() {
                        item.commit().await.map_err(db::map_db_error)?;
                    } else {
                        item.rollback().await.map_err(db::map_db_error)?;
                    }
                    posted
                };
                account_item(&mut depreciation, &label, due, amount, posted)?;
            }
        }
        let mut revenue_recognition = CloseMonthStepReport::skipped(None);
        if !p.skip_revenue_recognition {
            revenue_recognition = started_step(p.dry_run);
            let items = sqlx::query_as::<_, (Uuid, String)>(ACTIVE_OBLIGATIONS)
                .fetch_all(tx.as_mut())
                .await
                .map_err(db::map_db_error)?;
            for (id, label) in items {
                let (scheduled, due, amount) =
                    sqlx::query_as::<_, (i64, i64, Decimal)>(REVENUE_SCHEDULE)
                        .bind(id)
                        .bind(end)
                        .fetch_one(tx.as_mut())
                        .await
                        .map_err(db::map_db_error)?;
                let label = format!("contract {label} obligation {id}");
                if scheduled == 0 {
                    revenue_recognition
                        .warnings
                        .push(format!("{label}: no revenue schedule generated"));
                    revenue_recognition.failed_item_count += 1;
                    continue;
                }
                if due == 0 {
                    continue;
                }
                let posted = if p.dry_run {
                    Ok(())
                } else {
                    let mut item =
                        sqlx::Acquire::begin(&mut *tx).await.map_err(db::map_db_error)?;
                    let posted = db::PgRevenueRecognitionRepository::new(self.pool.clone())
                        .recognize_period_tx(&mut item, id, end)
                        .await
                        .map(|_| ());
                    if posted.is_ok() {
                        item.commit().await.map_err(db::map_db_error)?;
                    } else {
                        item.rollback().await.map_err(db::map_db_error)?;
                    }
                    posted
                };
                account_item(&mut revenue_recognition, &label, due, amount, posted)?;
            }
        }
        let fx_revaluation = if p.skip_fx_revaluation {
            CloseMonthStepReport::skipped(None)
        } else {
            let mut item = sqlx::Acquire::begin(&mut *tx).await.map_err(db::map_db_error)?;
            let result = db::ledger_fx::revalue(&mut item, &ledger, end, None, p.dry_run).await;
            if result.is_ok() {
                item.commit().await.map_err(db::map_db_error)?;
            } else {
                item.rollback().await.map_err(db::map_db_error)?;
            }
            fx_report(result, p.dry_run)?
        };
        if p.fail_on_warnings {
            if let Some(first) = depreciation
                .warnings
                .first()
                .or(revenue_recognition.warnings.first())
                .or(fx_revaluation.warnings.first())
            {
                return Err(CommerceError::ValidationError(format!(
                    "Month-end close refused: {first}"
                )));
            }
        }
        let mut closing_entry = None;
        let period_close = if p.skip_period_close {
            CloseMonthStepReport::skipped(None)
        } else if p.dry_run {
            let statement =
                db::PgGeneralLedgerRepository::income_statement_on(tx.as_mut(), start, end).await?;
            let mut step = started_step(true);
            step.entry_count = u64::from(
                !statement.total_revenue.is_zero() || !statement.total_expenses.is_zero(),
            );
            step.total_amount =
                statement.total_revenue.checked_add(statement.total_expenses).ok_or_else(|| {
                    CommerceError::ValidationError("Income statement total overflow".into())
                })?;
            step
        } else {
            let entry = db::ledger_close::close(tx, &ledger, p.period_id, actor).await?;
            let mut step = started_step(false);
            step.entry_count = 1;
            step.total_amount = entry.total_debits;
            closing_entry = Some(entry);
            period_status = PeriodStatus::Closed;
            step
        };
        Ok(CloseMonthReport {
            period_id: p.period_id,
            period_name: name,
            dry_run: p.dry_run,
            depreciation,
            revenue_recognition,
            fx_revaluation,
            period_close,
            closing_entry,
            period_status,
        })
    }
}
