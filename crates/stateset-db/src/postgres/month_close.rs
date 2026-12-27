//! Unified transactional month-end close for PostgreSQL.
//!
//! Used by both `PgGeneralLedgerRepository::close_month_async` (embedded / HTTP)
//! and `PgKernelExecutor::close_month` (governed kernel). Runs Steps 1–4 plus
//! pre-close subledger tie-outs inside one transaction with no pagination cap.
//! On `dry_run: true`, executes inside a nested savepoint and rolls back so
//! dry-run counts, amounts, and warnings match wet runs identically.

use crate::kernel::month_close::{account_item, fx_report, started_step, validate_config};
use crate::postgres as db;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use sqlx::postgres::PgPool;
use stateset_core::{
    CloseAccountingMonth, CloseMonthReport, CloseMonthStepReport, CloseMonthStepStatus,
    CommerceError, PeriodStatus, Result,
};
use uuid::Uuid;

const PERIOD: &str = "
    SELECT period_name, start_date, end_date, status
    FROM gl_periods
    WHERE id=$1
    FOR UPDATE";

const IN_SERVICE_ASSETS: &str = "
    SELECT id, asset_number, in_service_date, depreciation_method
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
    SELECT o.id, c.contract_number, o.recognition_method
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

pub(super) async fn run_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pool: &PgPool,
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
    validate_config(p, config)?;
    let original_status = status.parse::<PeriodStatus>().map_err(CommerceError::DatabaseError)?;

    let mut report = if p.dry_run {
        let mut savepoint = sqlx::Acquire::begin(&mut *tx).await.map_err(db::map_db_error)?;
        let outcome =
            execute_steps(&mut savepoint, pool, p, actor, &name, start, end, original_status).await;
        savepoint.rollback().await.map_err(db::map_db_error)?;
        outcome?
    } else {
        execute_steps(tx, pool, p, actor, &name, start, end, original_status).await?
    };

    if p.dry_run {
        report.dry_run = true;
        report.closing_entry = None;
        report.period_status = original_status;
        for step in [
            &mut report.depreciation,
            &mut report.revenue_recognition,
            &mut report.fx_revaluation,
            &mut report.period_close,
        ] {
            if step.status == CloseMonthStepStatus::Executed {
                step.status = CloseMonthStepStatus::DryRun;
            }
        }
    }
    Ok(report)
}

#[allow(clippy::too_many_arguments)]
async fn execute_steps(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pool: &PgPool,
    p: &CloseAccountingMonth,
    actor: &str,
    name: &str,
    start: NaiveDate,
    end: NaiveDate,
    original_status: PeriodStatus,
) -> Result<CloseMonthReport> {
    let ledger = db::PgGeneralLedgerRepository::new(pool.clone());
    let mut period_status = original_status;

    // Step 1: Scheduled fixed-asset depreciation (skipping usage-based UOP assets).
    let mut depreciation = CloseMonthStepReport::skipped(None);
    if !p.skip_depreciation {
        depreciation = started_step(false);
        let items = sqlx::query_as::<_, (Uuid, String, NaiveDate, String)>(IN_SERVICE_ASSETS)
            .fetch_all(tx.as_mut())
            .await
            .map_err(db::map_db_error)?;
        for (id, label, service, method_json) in items {
            if method_json.contains("units_of_production") {
                continue;
            }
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
                depreciation.warnings.push(format!("{label}: no depreciation schedule generated"));
                depreciation.failed_item_count += 1;
                continue;
            }
            if due == 0 {
                continue;
            }
            let mut item = sqlx::Acquire::begin(&mut *tx).await.map_err(db::map_db_error)?;
            let posted = db::PgFixedAssetRepository::new(pool.clone())
                .post_depreciation_tx(
                    &mut item,
                    id,
                    u32::try_from(due).map_err(|_| {
                        CommerceError::ValidationError("Too many due depreciation entries".into())
                    })?,
                )
                .await
                .map(|_| ());
            if posted.is_ok() {
                item.commit().await.map_err(db::map_db_error)?;
            } else {
                item.rollback().await.map_err(db::map_db_error)?;
            }
            account_item(&mut depreciation, &label, due, amount, posted)?;
        }
    }

    // Step 2: Deferred revenue recognition (skipping event-driven Milestone obligations).
    let mut revenue_recognition = CloseMonthStepReport::skipped(None);
    if !p.skip_revenue_recognition {
        revenue_recognition = started_step(false);
        let items = sqlx::query_as::<_, (Uuid, String, String)>(ACTIVE_OBLIGATIONS)
            .fetch_all(tx.as_mut())
            .await
            .map_err(db::map_db_error)?;
        for (id, label, method_json) in items {
            if method_json.contains("milestone") {
                continue;
            }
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
            let mut item = sqlx::Acquire::begin(&mut *tx).await.map_err(db::map_db_error)?;
            let posted = db::PgRevenueRecognitionRepository::new(pool.clone())
                .recognize_period_tx(&mut item, id, end)
                .await
                .map(|_| ());
            if posted.is_ok() {
                item.commit().await.map_err(db::map_db_error)?;
            } else {
                item.rollback().await.map_err(db::map_db_error)?;
            }
            account_item(&mut revenue_recognition, &label, due, amount, posted)?;
        }
    }

    // Step 3: FX revaluation as of period end.
    let fx_revaluation = if p.skip_fx_revaluation {
        CloseMonthStepReport::skipped(None)
    } else {
        let mut item = sqlx::Acquire::begin(&mut *tx).await.map_err(db::map_db_error)?;
        let result = db::ledger_fx::revalue(&mut item, &ledger, end, None, false).await;
        if result.is_ok() {
            item.commit().await.map_err(db::map_db_error)?;
        } else {
            item.rollback().await.map_err(db::map_db_error)?;
        }
        fx_report(result, false)?
    };

    // Pre-close subledger tie-outs & unposted draft checks.
    let mut pre_close_warnings = Vec::new();
    let mut pre_close_failures = 0u64;
    if !p.skip_period_close {
        collect_pre_close_checks(
            tx,
            p.period_id,
            start,
            end,
            &mut pre_close_warnings,
            &mut pre_close_failures,
        )
        .await?;
    }

    if p.fail_on_warnings
        && let Some(first) = depreciation
            .warnings
            .first()
            .or(revenue_recognition.warnings.first())
            .or(fx_revaluation.warnings.first())
            .or(pre_close_warnings.first())
    {
        return Err(CommerceError::ValidationError(format!("Month-end close refused: {first}")));
    }

    // Step 4: Period close (allows zero-activity periods cleanly).
    let mut closing_entry = None;
    let period_close = if p.skip_period_close {
        CloseMonthStepReport::skipped(None)
    } else {
        let entry_opt = db::ledger_close::close_optional(tx, &ledger, p.period_id, actor).await?;
        let mut step = started_step(false);
        step.warnings = pre_close_warnings;
        step.failed_item_count = pre_close_failures;
        if let Some(entry) = entry_opt {
            step.entry_count = 1;
            step.total_amount = entry.total_debits;
            closing_entry = Some(entry);
        } else {
            step.entry_count = 0;
            step.total_amount = Decimal::ZERO;
        }
        period_status = PeriodStatus::Closed;
        step
    };

    Ok(CloseMonthReport {
        period_id: p.period_id,
        period_name: name.to_string(),
        dry_run: p.dry_run,
        depreciation,
        revenue_recognition,
        fx_revaluation,
        period_close,
        closing_entry,
        period_status,
    })
}

async fn collect_pre_close_checks(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    period_id: Uuid,
    start: NaiveDate,
    end: NaiveDate,
    warnings: &mut Vec<String>,
    failures: &mut u64,
) -> Result<()> {
    let draft_jes: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM gl_journal_entries WHERE period_id = $1 AND status IN ('draft', 'pending')",
    )
    .bind(period_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(db::map_db_error)?;
    if draft_jes > 0 {
        warnings.push(format!("{draft_jes} unposted draft/pending journal entry(s) in period"));
        *failures += draft_jes as u64;
    }

    let unposted_invoices: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM invoices i
         WHERE i.status IN ('sent', 'viewed', 'partially_paid', 'paid', 'overdue', 'written_off', 'disputed')
           AND i.invoice_type <> 'proforma'
           AND i.invoice_date::date BETWEEN $1 AND $2
           AND NOT EXISTS (
               SELECT 1 FROM gl_journal_entries e
               WHERE e.source_document_type = 'invoice'
                 AND e.source_document_id = i.id
                 AND e.status = 'posted'
           )",
    )
    .bind(start)
    .bind(end)
    .fetch_one(tx.as_mut())
    .await
    .map_err(db::map_db_error)?;
    if unposted_invoices > 0 {
        warnings.push(format!(
            "{unposted_invoices} issued AR invoice(s) in period have no posted GL entry"
        ));
        *failures += unposted_invoices as u64;
    }

    let unposted_bills: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ap_bills b
         WHERE b.status IN ('approved', 'partially_paid', 'paid', 'overdue', 'disputed')
           AND b.bill_date BETWEEN $1 AND $2
           AND NOT EXISTS (
               SELECT 1 FROM gl_journal_entries e
               WHERE e.source_document_type = 'bill'
                 AND e.source_document_id = b.id
                 AND e.status = 'posted'
           )",
    )
    .bind(start)
    .bind(end)
    .fetch_one(tx.as_mut())
    .await
    .map_err(db::map_db_error)?;
    if unposted_bills > 0 {
        warnings.push(format!(
            "{unposted_bills} approved AP bill(s) in period have no posted GL entry"
        ));
        *failures += unposted_bills as u64;
    }

    let pending_ap_payments: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ap_payments
         WHERE status = 'pending'
           AND payment_date BETWEEN $1 AND $2",
    )
    .bind(start)
    .bind(end)
    .fetch_one(tx.as_mut())
    .await
    .map_err(db::map_db_error)?;
    if pending_ap_payments > 0 {
        warnings.push(format!(
            "{pending_ap_payments} AP payment(s) in period are still pending disbursement"
        ));
        *failures += pending_ap_payments as u64;
    }

    let unposted_ap_payments: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ap_payments p
         WHERE p.status IN ('processed', 'cleared')
           AND p.payment_date BETWEEN $1 AND $2
           AND NOT EXISTS (
               SELECT 1 FROM gl_journal_entries e
               WHERE e.source_document_type = 'bill_payment'
                 AND e.source_document_id = p.id
                 AND e.status = 'posted'
           )",
    )
    .bind(start)
    .bind(end)
    .fetch_one(tx.as_mut())
    .await
    .map_err(db::map_db_error)?;
    if unposted_ap_payments > 0 {
        warnings.push(format!(
            "{unposted_ap_payments} processed/cleared AP payment(s) in period have no posted GL entry"
        ));
        *failures += unposted_ap_payments as u64;
    }

    let unposted_write_offs: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ar_write_offs
         WHERE reversed_at IS NULL
           AND gl_journal_entry_id IS NULL
           AND write_off_date BETWEEN $1 AND $2",
    )
    .bind(start)
    .bind(end)
    .fetch_one(tx.as_mut())
    .await
    .map_err(db::map_db_error)?;
    if unposted_write_offs > 0 {
        warnings.push(format!(
            "{unposted_write_offs} AR write-off(s) in period have no posted GL entry"
        ));
        *failures += unposted_write_offs as u64;
    }

    let unposted_credit_memos: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ar_credit_memos
         WHERE status <> 'voided'
           AND gl_journal_entry_id IS NULL
           AND issue_date BETWEEN $1 AND $2",
    )
    .bind(start)
    .bind(end)
    .fetch_one(tx.as_mut())
    .await
    .map_err(db::map_db_error)?;
    if unposted_credit_memos > 0 {
        warnings.push(format!(
            "{unposted_credit_memos} AR credit memo(s) in period have no posted GL entry"
        ));
        *failures += unposted_credit_memos as u64;
    }

    Ok(())
}
