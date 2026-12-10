//! Run each subledger and the final close inside the command's transaction.
use super::*;
use crate::kernel::month_close::{account_item, fx_report, started_step, validate_config};
use crate::sqlite as db;

use stateset_core::{CloseAccountingMonth, CloseMonthReport, CloseMonthStepReport, PeriodStatus};

const PERIOD: &str = "
    SELECT period_name, start_date, end_date, status
    FROM gl_periods
    WHERE id=?1";

const IN_SERVICE_ASSETS: &str = "
    SELECT id, asset_number, in_service_date
    FROM fixed_assets
    WHERE status='in_service'
      AND in_service_date IS NOT NULL
    ORDER BY id";

const DEPRECIATION_SCHEDULE: &str = "
    SELECT COUNT(*), COUNT(*) FILTER (WHERE due), COALESCE(decimal_sum(amount) FILTER (WHERE due),'0')
    FROM (
        SELECT amount,
               (status='scheduled'
                AND period>=1
                AND date(?3,'start of month','+' || period || ' months','-1 day') <= ?2) AS due
        FROM fixed_asset_depreciation_entries
        WHERE asset_id=?1
    ) AS schedule";

const ACTIVE_OBLIGATIONS: &str = "
    SELECT o.id, c.contract_number
    FROM performance_obligations o
    JOIN revenue_contracts c ON o.contract_id=c.id
    WHERE c.status='active'
    ORDER BY o.id";

const REVENUE_SCHEDULE: &str = "
    SELECT COUNT(*), COUNT(*) FILTER (WHERE due), COALESCE(decimal_sum(amount) FILTER (WHERE due),'0')
    FROM (
        SELECT amount, (status='deferred' AND period_start <= ?2) AS due
        FROM revenue_schedule_entries
        WHERE obligation_id=?1
    ) AS schedule";

impl SqliteKernelExecutor {
    pub(super) fn close_month(
        &self,
        tx: &rusqlite::Transaction<'_>,
        p: &CloseAccountingMonth,
        actor: &str,
    ) -> Result<CloseMonthReport> {
        let (name, start, end, status) = tx
            .query_row(PERIOD, [p.period_id.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    db::parse_date_row(&r.get::<_, String>(1)?, "gl_period", "start_date")?,
                    db::parse_date_row(&r.get::<_, String>(2)?, "gl_period", "end_date")?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(db::map_db_error)?;
        let config = db::SqliteGeneralLedgerRepository::get_auto_posting_config_with_conn(tx)
            .map_err(db::map_db_error)?;
        validate_config(p, config)?;
        let mut period_status =
            status.parse::<PeriodStatus>().map_err(CommerceError::DatabaseError)?;
        let mut depreciation = CloseMonthStepReport::skipped(None);
        if !p.skip_depreciation {
            depreciation = started_step(p.dry_run);
            let items = {
                let mut stmt = tx.prepare(IN_SERVICE_ASSETS).map_err(db::map_db_error)?;
                stmt.query_map([], |r| {
                    Ok((
                        db::parse_uuid_row(&r.get::<_, String>(0)?, "close_month", "id")?,
                        r.get::<_, String>(1)?,
                        db::parse_date_row(
                            &r.get::<_, String>(2)?,
                            "fixed_asset",
                            "in_service_date",
                        )?,
                    ))
                })
                .map_err(db::map_db_error)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(db::map_db_error)?
            };
            for (id, label, service) in items {
                let (scheduled, due, amount) = tx
                    .query_row(
                        DEPRECIATION_SCHEDULE,
                        rusqlite::params![id.to_string(), end.to_string(), service.to_string()],
                        |r| {
                            Ok((
                                r.get::<_, i64>(0)?,
                                r.get::<_, i64>(1)?,
                                db::parse_decimal_row(
                                    &r.get::<_, String>(2)?,
                                    "close_month",
                                    "amount",
                                )?,
                            ))
                        },
                    )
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
                    with_item_savepoint(tx, || {
                        db::SqliteFixedAssetRepository::post_depreciation_tx(
                            tx,
                            id,
                            u32::try_from(due).map_err(|_| {
                                CommerceError::ValidationError(
                                    "Too many due depreciation entries".into(),
                                )
                            })?,
                        )
                        .map(|_| ())
                        .map_err(db::map_db_error)
                    })
                };
                account_item(&mut depreciation, &label, due, amount, posted)?;
            }
        }
        let mut revenue_recognition = CloseMonthStepReport::skipped(None);
        if !p.skip_revenue_recognition {
            revenue_recognition = started_step(p.dry_run);
            let items = {
                let mut stmt = tx.prepare(ACTIVE_OBLIGATIONS).map_err(db::map_db_error)?;
                stmt.query_map([], |r| {
                    Ok((
                        db::parse_uuid_row(&r.get::<_, String>(0)?, "close_month", "id")?,
                        r.get::<_, String>(1)?,
                    ))
                })
                .map_err(db::map_db_error)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(db::map_db_error)?
            };
            for (id, label) in items {
                let (scheduled, due, amount) = tx
                    .query_row(
                        REVENUE_SCHEDULE,
                        rusqlite::params![id.to_string(), end.to_string()],
                        |r| {
                            Ok((
                                r.get::<_, i64>(0)?,
                                r.get::<_, i64>(1)?,
                                db::parse_decimal_row(
                                    &r.get::<_, String>(2)?,
                                    "close_month",
                                    "amount",
                                )?,
                            ))
                        },
                    )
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
                    with_item_savepoint(tx, || {
                        db::SqliteRevenueRecognitionRepository::recognize_period_tx(tx, id, end)
                            .map(|_| ())
                            .map_err(db::map_db_error)
                    })
                };
                account_item(&mut revenue_recognition, &label, due, amount, posted)?;
            }
        }
        let fx_revaluation = if p.skip_fx_revaluation {
            CloseMonthStepReport::skipped(None)
        } else {
            fx_report(
                with_item_savepoint(tx, || {
                    db::ledger_fx::revalue(tx, end, None, p.dry_run).map_err(db::map_db_error)
                }),
                p.dry_run,
            )?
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
            let statement = db::SqliteGeneralLedgerRepository::income_statement_on(tx, start, end)?;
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
            let entry =
                db::ledger_close::close(tx, p.period_id, actor).map_err(db::map_db_error)?;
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
/// Lenient month-end runs can record a business refusal without retaining a partial posting.
fn with_item_savepoint<T>(
    tx: &rusqlite::Transaction<'_>,
    post: impl FnOnce() -> Result<T>,
) -> Result<T> {
    tx.execute_batch("SAVEPOINT close_month_item").map_err(db::map_db_error)?;
    let result = post();
    if result.is_err() {
        tx.execute_batch("ROLLBACK TO close_month_item").map_err(db::map_db_error)?;
    }
    tx.execute_batch("RELEASE close_month_item").map_err(db::map_db_error)?;
    result
}
