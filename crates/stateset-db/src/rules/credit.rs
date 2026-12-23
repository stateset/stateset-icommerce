//! Credit aging and delinquency rules shared by both backends.

use chrono::{DateTime, Duration, Utc};
use rust_decimal::Decimal;
use stateset_core::CreditAgingBucket;

/// Derive the earliest open invoice due date and days past due relative to `now`.
pub(crate) fn delinquency_from_invoices(
    open_invoices: &[(DateTime<Utc>, Decimal)],
    now: DateTime<Utc>,
) -> (Option<DateTime<Utc>>, i32) {
    let oldest_due = open_invoices
        .iter()
        .filter(|(_, balance)| *balance > Decimal::ZERO)
        .map(|(due_date, _)| *due_date)
        .min();

    let days_past_due = match oldest_due {
        Some(due) if due < now => {
            let days = (now - due).num_days().max(0);
            i32::try_from(days).unwrap_or(i32::MAX)
        }
        _ => 0,
    };

    (oldest_due, days_past_due)
}

/// Bucket open invoices into standard AR aging intervals relative to `now`,
/// attributing any uninvoiced credit account balance residual to `current`.
pub(crate) fn aging_bucket_from_invoices(
    current_balance: Decimal,
    open_invoices: &[(DateTime<Utc>, Decimal)],
    now: DateTime<Utc>,
) -> CreditAgingBucket {
    let cutoff_30 = now - Duration::days(30);
    let cutoff_60 = now - Duration::days(60);
    let cutoff_90 = now - Duration::days(90);

    let mut current = Decimal::ZERO;
    let mut days_1_30 = Decimal::ZERO;
    let mut days_31_60 = Decimal::ZERO;
    let mut days_61_90 = Decimal::ZERO;
    let mut days_over_90 = Decimal::ZERO;

    for &(due_date, balance) in open_invoices {
        if balance <= Decimal::ZERO {
            continue;
        }
        if due_date >= now {
            current += balance;
        } else if due_date >= cutoff_30 {
            days_1_30 += balance;
        } else if due_date >= cutoff_60 {
            days_31_60 += balance;
        } else if due_date >= cutoff_90 {
            days_61_90 += balance;
        } else {
            days_over_90 += balance;
        }
    }

    let invoiced_total = current + days_1_30 + days_31_60 + days_61_90 + days_over_90;
    if current_balance > invoiced_total {
        current += current_balance - invoiced_total;
    }

    let total = current + days_1_30 + days_31_60 + days_61_90 + days_over_90;
    CreditAgingBucket { current, days_1_30, days_31_60, days_61_90, days_over_90, total }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use rust_decimal_macros::dec;

    #[test]
    fn buckets_overdue_invoices_and_uninvoiced_residual() {
        let now = Utc.with_ymd_and_hms(2026, 12, 21, 12, 0, 0).unwrap();
        let invoices = vec![
            (now + Duration::days(10), dec!(100)),
            (now - Duration::days(15), dec!(200)),
            (now - Duration::days(45), dec!(300)),
            (now - Duration::days(75), dec!(400)),
            (now - Duration::days(120), dec!(500)),
        ];

        let bucket = aging_bucket_from_invoices(dec!(1550), &invoices, now);
        assert_eq!(bucket.current, dec!(150)); // 100 current invoice + 50 uninvoiced residual
        assert_eq!(bucket.days_1_30, dec!(200));
        assert_eq!(bucket.days_31_60, dec!(300));
        assert_eq!(bucket.days_61_90, dec!(400));
        assert_eq!(bucket.days_over_90, dec!(500));
        assert_eq!(bucket.total, dec!(1550));

        let (oldest, days) = delinquency_from_invoices(&invoices, now);
        assert_eq!(oldest, Some(now - Duration::days(120)));
        assert_eq!(days, 120);
    }

    #[test]
    fn no_invoices_keeps_balance_current_and_zero_past_due() {
        let now = Utc.with_ymd_and_hms(2026, 12, 21, 12, 0, 0).unwrap();
        let bucket = aging_bucket_from_invoices(dec!(250), &[], now);
        assert_eq!(bucket.current, dec!(250));
        assert_eq!(bucket.days_1_30, Decimal::ZERO);
        assert_eq!(bucket.total, dec!(250));
        assert_eq!(delinquency_from_invoices(&[], now), (None, 0));
    }
}
