//! Shared reporting rules for a transactional month-end close.
use rust_decimal::Decimal;
use stateset_core::{
    AutoPostingConfig, CloseAccountingMonth, CloseMonthStepReport, CloseMonthStepStatus,
    CommerceError, Result, RevaluationResult,
};
pub(crate) fn validate_config(
    p: &CloseAccountingMonth,
    config: Option<AutoPostingConfig>,
) -> Result<()> {
    let config = config.ok_or_else(|| {
        CommerceError::ValidationError(
            "Configure automatic ledger posting before running month-end close".into(),
        )
    })?;
    if !p.skip_depreciation && !config.auto_post_depreciation {
        return Err(CommerceError::ValidationError(
            "Enable depreciation posting or explicitly skip depreciation".into(),
        ));
    }
    if !p.skip_revenue_recognition && !config.auto_post_revenue_recognition {
        return Err(CommerceError::ValidationError(
            "Enable revenue-recognition posting or explicitly skip recognition".into(),
        ));
    }
    Ok(())
}
pub(crate) fn started_step(dry: bool) -> CloseMonthStepReport {
    let mut report = CloseMonthStepReport::skipped(None);
    report.status = if dry { CloseMonthStepStatus::DryRun } else { CloseMonthStepStatus::Executed };
    report
}
pub(crate) fn account_item(
    report: &mut CloseMonthStepReport,
    label: &str,
    due: i64,
    amount: Decimal,
    posted: Result<()>,
) -> Result<()> {
    match posted {
        Ok(()) => {
            report.entry_count += u64::try_from(due)
                .map_err(|_| CommerceError::DatabaseError("Invalid schedule count".into()))?;
            report.total_amount = report
                .total_amount
                .checked_add(amount)
                .ok_or_else(|| CommerceError::ValidationError("Subledger total overflow".into()))?;
        }
        Err(err @ CommerceError::DatabaseError(_)) => return Err(err),
        Err(err) => {
            report.warnings.push(format!("{label}: {err}"));
            report.failed_item_count += 1;
        }
    };
    Ok(())
}
pub(crate) fn fx_report(
    result: Result<RevaluationResult>,
    dry: bool,
) -> Result<CloseMonthStepReport> {
    match result {
        Ok(r) if r.lines.is_empty() => Ok(CloseMonthStepReport::skipped(None)),
        Ok(r) => {
            let mut step = started_step(dry);
            step.entry_count = u64::from(r.lines.iter().any(|l| !l.adjustment.is_zero()));
            step.total_amount = r.total_unrealized_gain_loss;
            Ok(step)
        }
        Err(CommerceError::ValidationError(msg)) => {
            Ok(CloseMonthStepReport::skipped(Some(format!("fx revaluation skipped: {msg}"))))
        }
        Err(e) => Err(e),
    }
}
