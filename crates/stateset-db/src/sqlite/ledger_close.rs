//! Close the period, its balances and its closing entry as one fact.
use rusqlite::OptionalExtension;
use rust_decimal::Decimal;
use stateset_core::{
    CommerceError, CreateJournalEntry, CreateJournalEntryLine, JournalEntry, JournalEntryType,
};
use uuid::Uuid;
fn invalid(message: &str) -> rusqlite::Error {
    super::bins::smuggle(CommerceError::ValidationError(message.into()))
}
pub(super) fn close(
    tx: &rusqlite::Transaction<'_>,
    period_id: Uuid,
    closed_by: &str,
) -> rusqlite::Result<JournalEntry> {
    close_period(tx, period_id, closed_by, false, false)?
        .ok_or_else(|| invalid("No net income to close"))
}

pub(super) fn close_optional(
    tx: &rusqlite::Transaction<'_>,
    period_id: Uuid,
    closed_by: &str,
) -> rusqlite::Result<Option<JournalEntry>> {
    close_period(tx, period_id, closed_by, false, true)
}

pub(super) fn reclose(
    tx: &rusqlite::Transaction<'_>,
    period_id: Uuid,
    closed_by: &str,
) -> rusqlite::Result<JournalEntry> {
    close_period(tx, period_id, closed_by, true, false)?
        .ok_or_else(|| invalid("No net income to close"))
}

fn close_period(
    tx: &rusqlite::Transaction<'_>,
    period_id: Uuid,
    closed_by: &str,
    replace_closing_entries: bool,
    allow_empty: bool,
) -> rusqlite::Result<Option<JournalEntry>> {
    let (name, status, end) = tx.query_row(
        "SELECT period_name, status, CAST(end_date AS TEXT) FROM gl_periods WHERE id = ?1",
        rusqlite::params![(period_id).to_string()],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
    )?;
    if status != "open" {
        return Err(super::bins::smuggle(CommerceError::Conflict(
            "Period must be open to close".into(),
        )));
    }
    if replace_closing_entries {
        let mut query = tx.prepare("SELECT id FROM gl_journal_entries WHERE source_document_type = 'period_close' AND source_document_id = ?1 AND status = 'posted' ORDER BY id")?;
        let entries = query
            .query_map([period_id.to_string()], |row| {
                super::parse_uuid_row(&row.get::<_, String>(0)?, "gl_journal_entry", "id")
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(query);
        for id in entries {
            super::SqliteGeneralLedgerRepository::void_internal_entry_tx(tx, id)?;
        }
    }
    let existing = tx.query_row("SELECT id FROM gl_journal_entries WHERE source_document_type = 'period_close' AND source_document_id = ?1 AND status != 'voided' LIMIT 1", rusqlite::params![(period_id).to_string()], |r| super::parse_uuid_row(&r.get::<_, String>(0)?, "stock", "id")).optional()?;
    if existing.is_some() {
        return Err(invalid("Period already has a closing entry; void it before re-closing"));
    }
    let unreconciled = tx.query_row("SELECT l.id FROM gl_journal_entry_lines l JOIN gl_journal_entries e ON e.id = l.journal_entry_id WHERE e.period_id = ?1 AND e.status IN ('posted','reversed') AND (l.transaction_currency IS NULL OR l.currency != COALESCE((SELECT base_currency FROM store_currency_settings LIMIT 1),'USD')) LIMIT 1", rusqlite::params![(period_id).to_string()], |r| super::parse_uuid_row(&r.get::<_, String>(0)?, "stock", "id")).optional()?;
    if unreconciled.is_some() {
        return Err(invalid("Reconcile historical currencies before closing the period"));
    }
    let balances = {
        let mut stmt = tx.prepare("SELECT a.id, a.name, decimal_sum(l.debit_amount), decimal_sum(l.credit_amount) FROM gl_journal_entry_lines l JOIN gl_journal_entries e ON e.id = l.journal_entry_id JOIN gl_accounts a ON a.id = l.account_id WHERE e.period_id = ?1 AND e.status IN ('posted','reversed') AND e.entry_type != 'closing' AND a.account_type IN ('revenue','expense') GROUP BY a.id,a.name ORDER BY a.id")?;
        let rows = stmt.query_map(rusqlite::params![(period_id).to_string()], |r| {
            Ok((
                super::parse_uuid_row(&r.get::<_, String>(0)?, "stock", "id")?,
                r.get::<_, String>(1)?,
                super::parse_decimal_row(&r.get::<_, String>(2)?, "stock", "quantity")?,
                super::parse_decimal_row(&r.get::<_, String>(3)?, "stock", "quantity")?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let mut lines = Vec::new();
    let mut income = Decimal::ZERO;
    for (id, name, debits, credits) in balances {
        let net = credits.checked_sub(debits).ok_or_else(|| invalid("Period balance overflow"))?;
        income = income.checked_add(net).ok_or_else(|| invalid("Period income overflow"))?;
        let memo = Some(format!("Close {name} to retained earnings"));
        if net > Decimal::ZERO {
            lines.push(CreateJournalEntryLine::debit(id, net, memo));
        } else if net < Decimal::ZERO {
            lines.push(CreateJournalEntryLine::credit(id, -net, memo));
        }
    }
    let entry = if lines.is_empty() {
        if !allow_empty {
            return Err(invalid("No net income to close"));
        }
        None
    } else {
        let earnings = {
            let mut stmt = tx.prepare("SELECT id FROM gl_accounts WHERE account_sub_type = 'retained_earnings' AND account_type = 'equity' AND status = 'active' AND is_posting = 1 AND is_header = 0 ORDER BY account_number")?;
            let rows = stmt.query_map(rusqlite::params![], |r| {
                super::parse_uuid_row(&r.get::<_, String>(0)?, "stock", "id")
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if earnings.len() != 1 {
            return Err(invalid(
                "Exactly one active retained earnings posting account is required",
            ));
        }
        let account = earnings[0];
        if income > Decimal::ZERO {
            lines.push(CreateJournalEntryLine::credit(
                account,
                income,
                Some("Net income to retained earnings".into()),
            ));
        } else if income < Decimal::ZERO {
            lines.push(CreateJournalEntryLine::debit(
                account,
                -income,
                Some("Net loss to retained earnings".into()),
            ));
        }
        let entry_date = end.parse().map_err(|_| invalid("Invalid period end date"))?;
        let input = CreateJournalEntry {
            entry_date,
            entry_type: Some(JournalEntryType::Closing),
            description: format!("Closing entries for {name}"),
            lines,
            source_document_type: Some("period_close".into()),
            source_document_id: Some(period_id),
            auto_post: Some(true),
            fx: None,
        };
        Some(super::general_ledger::SqliteGeneralLedgerRepository::create_posted_entry_with_conn(
            tx, &input, closed_by,
        )?)
    };
    let rows = tx.execute(
        "UPDATE gl_periods SET status = 'closed', closed_at = ?1, closed_by = ?2 WHERE id = ?3",
        rusqlite::params![chrono::Utc::now().to_rfc3339(), closed_by, (period_id).to_string()],
    )?;
    if rows != 1 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    let period_id_str = period_id.to_string();
    super::kernel_outbox::record_outbox_fact(
        tx,
        crate::kernel_outbox::RecordedFact {
            event_type: "ledger.period_closed.v1",
            aggregate_type: "gl_period",
            aggregate_id: &period_id_str,
            payload: serde_json::json!({
                "period_id": period_id_str,
                "closing_journal_entry_id": entry.as_ref().map(|e| e.id),
                "net_income": income.to_string(),
                "status": "closed",
            }),
        },
    )?;
    Ok(entry)
}
