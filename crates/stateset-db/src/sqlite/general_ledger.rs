//! SQLite implementation of General Ledger repository

use crate::KernelOutboxEvent;
use crate::rules::general_ledger::source_document_key;
use crate::sqlite::kernel_outbox::append_kernel_event_tx;
use crate::sqlite::{
    map_db_error, parse_uuid, resolve_currency_with_conn, with_immediate_transaction,
};
use chrono::{NaiveDate, Utc};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{OptionalExtension, params, types::Type};
use rust_decimal::Decimal;
use stateset_core::{
    AccountStatus, AccountSubType, AccountType, AutoPostingConfig, BalanceSheet, BalanceSide,
    BatchResult, CreateAutoPostingConfig, CreateGlAccount, CreateGlPeriod, CreateJournalEntry,
    Currency, GeneralLedgerRepository, GlAccount, GlAccountFilter, GlPeriod, GlPeriodFilter,
    IncomeStatement, IncomeStatementLine, InvoiceId, JournalEntry, JournalEntryFilter,
    JournalEntryLine, JournalEntrySource, JournalEntryStatus, JournalEntryType, PeriodStatus,
    Result, RevaluationResult, TrialBalance, TrialBalanceLine, UpdateGlAccount,
    create_default_chart_of_accounts, generate_journal_entry_number,
};
use uuid::Uuid;

/// Reduce a stored RFC3339 timestamp to its calendar date, erroring in
/// `rusqlite` terms for use inside transaction closures.
fn parse_rfc3339_date_with_conn(raw: &str, field: &str) -> rusqlite::Result<NaiveDate> {
    chrono::DateTime::parse_from_rfc3339(raw).map(|dt| dt.date_naive()).map_err(|e| {
        rusqlite::Error::ToSqlConversionFailure(Box::new(
            stateset_core::CommerceError::DatabaseError(format!("invalid {field} {raw:?}: {e}")),
        ))
    })
}

#[derive(Debug)]
pub struct SqliteGeneralLedgerRepository {
    pool: Pool<SqliteConnectionManager>,
}

fn parse_required<T>(value: String, column: usize) -> rusqlite::Result<T>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    value.parse::<T>().map_err(|err: T::Err| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            Type::Text,
            Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, err.to_string())),
        )
    })
}

fn parse_optional<T>(value: Option<String>, column: usize) -> rusqlite::Result<Option<T>>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    match value {
        Some(value) => parse_required(value, column).map(Some),
        None => Ok(None),
    }
}

fn parse_decimal_required(value: String, column: usize) -> rusqlite::Result<Decimal> {
    parse_required(value, column)
}

impl SqliteGeneralLedgerRepository {
    pub(super) fn income_statement_on(
        conn: &rusqlite::Connection,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<IncomeStatement> {
        super::ledger_fx::require_reconciled(conn, end_date).map_err(map_db_error)?;

        let mut revenue_lines = Vec::new();
        let mut expense_lines = Vec::new();
        let mut total_revenue = Decimal::ZERO;
        let mut total_expenses = Decimal::ZERO;

        // Get account activity for the period from posted journal entries
        let mut stmt = conn
            .prepare(
                // `debit_amount` / `credit_amount` are TEXT money columns; the
                // built-in SQL `SUM()` coerces them to float (lossy) and returns
                // a non-TEXT value that the `String` read below rejects. The
                // `decimal_sum` aggregate accumulates exactly and returns TEXT
                // ("0" for accounts with no lines).
                "SELECT a.id, a.account_number, a.name, a.account_type, a.account_sub_type,
                    decimal_sum(l.debit_amount) as total_debits,
                    decimal_sum(l.credit_amount) as total_credits
             FROM gl_accounts a
             LEFT JOIN gl_journal_entry_lines l ON a.id = l.account_id
             LEFT JOIN gl_journal_entries je ON l.journal_entry_id = je.id
             WHERE a.is_posting = 1
               AND a.account_type IN ('revenue', 'expense')
               AND (je.status IN ('posted', 'reversed') OR je.id IS NULL)
               AND (je.entry_type != 'closing' OR je.id IS NULL)
               AND (je.entry_date >= ?1 AND je.entry_date <= ?2 OR je.id IS NULL)
             GROUP BY a.id
             ORDER BY a.account_number",
            )
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map(params![start_date.to_string(), end_date.to_string()], |row| {
                let total_debits = parse_decimal_required(row.get::<_, String>(5)?, 5)?;
                let total_credits = parse_decimal_required(row.get::<_, String>(6)?, 6)?;
                let account_type: AccountType = parse_required(row.get::<_, String>(3)?, 3)?;

                // Revenue has credit normal balance, expense has debit
                let amount = match account_type {
                    AccountType::Revenue => total_credits - total_debits,
                    AccountType::Expense => total_debits - total_credits,
                    _ => Decimal::ZERO,
                };

                Ok((
                    parse_required(row.get::<_, String>(0)?, 0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    account_type,
                    parse_optional(row.get::<_, Option<String>>(4)?, 4)?,
                    amount,
                ))
            })
            .map_err(map_db_error)?;

        for row in rows {
            let (id, number, name, account_type, sub_type, amount): (
                Uuid,
                String,
                String,
                AccountType,
                Option<AccountSubType>,
                Decimal,
            ) = row.map_err(map_db_error)?;

            if amount == Decimal::ZERO {
                continue;
            }

            let line = IncomeStatementLine {
                account_id: id,
                account_number: number,
                account_name: name,
                account_sub_type: sub_type,
                amount,
                indent_level: 0,
                is_total: false,
            };

            match account_type {
                AccountType::Revenue => {
                    total_revenue += amount;
                    revenue_lines.push(line);
                }
                AccountType::Expense => {
                    total_expenses += amount;
                    expense_lines.push(line);
                }
                _ => {}
            }
        }

        Ok(IncomeStatement {
            period_start: start_date,
            period_end: end_date,
            total_revenue,
            total_expenses,
            net_income: total_revenue - total_expenses,
            revenue_lines,
            expense_lines,
        })
    }

    pub(super) fn set_auto_posting_config_tx(
        conn: &rusqlite::Transaction<'_>,
        input: &CreateAutoPostingConfig,
    ) -> rusqlite::Result<AutoPostingConfig> {
        let accounts = crate::ledger_posting::config_accounts(input)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        for (account, expected) in accounts {
            let (kind, status, posting, header): (String, String, bool, bool) = conn.query_row(
                "SELECT account_type, status, is_posting, is_header FROM gl_accounts WHERE id = ?1",
                [account.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
            crate::ledger_posting::validate_config_account(
                &kind, &status, posting, header, expected,
            )
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        }
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let now = Utc::now();

        // Deactivate existing configs
        conn.execute("UPDATE gl_auto_posting_config SET is_active = 0", [])?;

        let inserted = conn.execute(
            "INSERT INTO gl_auto_posting_config (id, config_name, cash_account_id,
             accounts_receivable_account_id, inventory_account_id, accounts_payable_account_id,
             unearned_revenue_account_id, sales_revenue_account_id, shipping_revenue_account_id,
             cogs_account_id, bad_debt_expense_account_id, fx_gain_loss_account_id,
             auto_post_depreciation,
             auto_post_revenue_recognition, is_active, created_at, updated_at, sales_tax_payable_account_id, goods_received_not_invoiced_account_id, inventory_adjustment_account_id, work_in_progress_account_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
            params![
                &id_str,
                input.config_name,
                input.cash_account_id.to_string(),
                input.accounts_receivable_account_id.to_string(),
                input.inventory_account_id.to_string(),
                input.accounts_payable_account_id.to_string(),
                input.unearned_revenue_account_id.map(|id| id.to_string()),
                input.sales_revenue_account_id.to_string(),
                input.shipping_revenue_account_id.map(|id| id.to_string()),
                input.cogs_account_id.to_string(),
                input.bad_debt_expense_account_id.map(|id| id.to_string()),
                input.fx_gain_loss_account_id.map(|id| id.to_string()),
                i32::from(input.auto_post_depreciation),
                i32::from(input.auto_post_revenue_recognition),
                1,
                now.to_rfc3339(),
                now.to_rfc3339(),
                input.sales_tax_payable_account_id.map(|id| id.to_string()),
                input.goods_received_not_invoiced_account_id.map(|id| id.to_string()),
                input.inventory_adjustment_account_id.map(|id| id.to_string()),
                input.work_in_progress_account_id.map(|id| id.to_string()),
            ],
        )?;
        if inserted != 1 {
            return Err(super::bins::smuggle(stateset_core::CommerceError::DatabaseError(
                format!("Expected 1 gl_auto_posting_config row inserted, affected {inserted}"),
            )));
        }

        let config = Self::require_auto_posting_config_with_conn(conn)?;
        super::kernel_outbox::record_outbox_fact(
            conn,
            crate::kernel_outbox::RecordedFact {
                event_type: "ledger.auto_posting_config_updated.v1",
                aggregate_type: "gl_auto_posting_config",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "config_id": &id_str,
                    "auto_post_depreciation": config.auto_post_depreciation,
                    "auto_post_revenue_recognition": config.auto_post_revenue_recognition,
                    "is_active": config.is_active,
                }),
            },
        )?;
        Ok(config)
    }

    pub(super) fn create_draft_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreateJournalEntry,
    ) -> Result<JournalEntry> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let entry_number = generate_journal_entry_number();

        if let Some((index, _)) = input.lines.iter().enumerate().find(|(_, l)| {
            !(input.source_document_type.as_deref() == Some("reversal")
                && l.debit_amount.is_zero()
                && l.credit_amount.is_zero())
                && !((l.debit_amount > Decimal::ZERO && l.credit_amount == Decimal::ZERO)
                    || (l.debit_amount == Decimal::ZERO && l.credit_amount > Decimal::ZERO))
        }) {
            return Err(stateset_core::CommerceError::JournalLineNotSingleSided {
                entry_id: id,
                line_number: i32::try_from(index + 1).unwrap_or(i32::MAX),
            });
        }
        super::ledger_source::validate(
            tx,
            input.source_document_type.as_deref(),
            input.source_document_id,
        )
        .map_err(map_db_error)?;
        let period_id = Self::posting_period(tx, input.entry_date).map_err(map_db_error)?;
        let prepared = super::ledger_fx::prepare(tx, input).map_err(map_db_error)?;
        let input = &prepared.input;
        let total_debits: Decimal = input.lines.iter().map(|l| l.debit_amount).sum();
        let total_credits: Decimal = input.lines.iter().map(|l| l.credit_amount).sum();
        let is_balanced = prepared.transaction_balanced && total_debits == total_credits;
        // Invariant `commerce.ledger.line_not_single_sided`: a line is a pure
        // debit or a pure credit, never both and never neither.

        Self::validate_posting_accounts(
            tx,
            input.lines.iter().map(|line| line.account_id).collect(),
        )?;
        let inserted = tx
            .execute(
                "INSERT INTO gl_journal_entries (id, entry_number, entry_date, period_id,
                 entry_type, source, source_document_type, source_document_id,
                 source_document_key, description,
                 total_debits, total_credits, is_balanced, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
                params![
                    id.to_string(),
                    &entry_number,
                    input.entry_date.to_string(),
                    &period_id,
                    input.entry_type.unwrap_or(JournalEntryType::Standard).to_string(),
                    JournalEntrySource::Manual.to_string(),
                    input.source_document_type,
                    input.source_document_id.map(|id| id.to_string()),
                    source_document_key(
                        input.source_document_type.as_deref(),
                        input.source_document_id,
                    ),
                    input.description,
                    total_debits.to_string(),
                    total_credits.to_string(),
                    i32::from(is_balanced),
                    JournalEntryStatus::Draft.to_string(),
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            )
            .map_err(map_db_error)?;
        if inserted != 1 {
            return Err(stateset_core::CommerceError::DatabaseError(format!(
                "Expected 1 gl_journal_entry row inserted, affected {inserted}"
            )));
        }

        // Insert lines
        for (line_num, line) in input.lines.iter().enumerate() {
            let line_id = Uuid::new_v4();

            // Get account info in the same transaction
            let account: GlAccount = tx
                .query_row(
                    "SELECT id, account_number, name, description, account_type, account_sub_type,
                            parent_account_id, is_header, is_posting, normal_balance, currency,
                            status, current_balance, created_at, updated_at
                     FROM gl_accounts WHERE id = ?1",
                    params![line.account_id.to_string()],
                    Self::map_account_row,
                )
                .map_err(map_db_error)?;

            let line_inserted = tx
                .execute(
                    "INSERT INTO gl_journal_entry_lines (id, journal_entry_id, line_number,
                     account_id, account_number, account_name, description, debit_amount,
                     credit_amount, currency, reference_type, reference_id, created_at, transaction_currency, transaction_debit_amount, transaction_credit_amount, exchange_rate)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                    params![
                        line_id.to_string(),
                        id.to_string(),
                        (line_num + 1) as i32,
                        line.account_id.to_string(),
                        account.account_number,
                        account.name,
                        line.description,
                        line.debit_amount.to_string(),
                        line.credit_amount.to_string(),
                        prepared.base_currency,
                        line.reference_type,
                        line.reference_id.map(|id| id.to_string()),
                        now.to_rfc3339(),
                        prepared.transaction_currencies[line_num],
                        prepared.amounts[line_num].transaction_debit.to_string(),
                        prepared.amounts[line_num].transaction_credit.to_string(),
                        prepared.rates[line_num].map(|v| v.to_string()),
                    ],
                )
                .map_err(map_db_error)?;
            if line_inserted != 1 {
                return Err(stateset_core::CommerceError::DatabaseError(format!(
                    "Expected 1 gl_journal_entry_line row inserted, affected {line_inserted}"
                )));
            }
        }

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ledger.journal_entry_created.v1",
                aggregate_type: "journal_entry",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "journal_entry_id": &id_str,
                    "entry_number": &entry_number,
                    "period_id": &period_id,
                    "entry_date": input.entry_date.to_string(),
                    "total_debits": total_debits.to_string(),
                    "total_credits": total_credits.to_string(),
                    "is_balanced": is_balanced,
                    "line_count": input.lines.len(),
                    "status": JournalEntryStatus::Draft.to_string(),
                }),
            },
        )
        .map_err(map_db_error)?;
        Self::load_journal_entry_with_conn(tx, id).map_err(map_db_error)
    }

    pub(super) fn void_entry_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<JournalEntry> {
        Self::void_entry_with_options_tx(tx, id, false)
    }

    pub(super) fn void_internal_entry_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<JournalEntry> {
        Self::void_entry_with_options_tx(tx, id, true)
    }

    fn void_entry_with_options_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        allow_sourced: bool,
    ) -> rusqlite::Result<JournalEntry> {
        // Re-read inside the write transaction so a concurrent voider
        // cannot pass validation against stale state.
        let entry = Self::load_journal_entry_with_conn(tx, id)?;

        crate::rules::general_ledger::guard_manual_mutation(&entry, "void", allow_sourced)
            .map_err(super::bins::smuggle)?;

        if !entry.can_void() {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                stateset_core::CommerceError::ValidationError(
                    "Entry cannot be voided - must be posted".to_string(),
                ),
            )));
        }

        Self::ensure_period_open_with_conn(tx, entry.period_id, "void")?;

        // Reverse account balances
        for line in &entry.lines {
            Self::update_account_balance_with_conn(
                tx,
                line.account_id,
                line.credit_amount,
                line.debit_amount,
            )
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        }

        // Guard on status so the balance reversal above can only commit
        // together with exactly one posted -> voided transition.
        let rows_affected = tx.execute(
            "UPDATE gl_journal_entries SET status = 'voided', source_document_key = NULL
             WHERE id = ?1 AND status = 'posted'",
            params![id.to_string()],
        )?;
        if rows_affected == 0 {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                stateset_core::CommerceError::Conflict(
                    "Journal entry was modified concurrently".to_string(),
                ),
            )));
        }

        append_kernel_event_tx(
            tx,
            &KernelOutboxEvent::domain(
                "ledger.journal_entry_voided.v1",
                "journal_entry",
                id.to_string(),
                serde_json::json!({
                    "journal_entry_id": id.to_string(),
                    "entry_number": entry.entry_number,
                    "source": entry.source.to_string(),
                    "total_debits": entry.total_debits.to_string(),
                    "total_credits": entry.total_credits.to_string(),
                    "line_count": entry.lines.len(),
                    "status": JournalEntryStatus::Voided.to_string(),
                }),
                None,
            ),
        )?;
        Self::load_journal_entry_with_conn(tx, id)
    }

    pub(super) fn initialize_chart_tx(
        tx: &rusqlite::Transaction<'_>,
    ) -> rusqlite::Result<Vec<GlAccount>> {
        let mut accounts = Vec::new();
        for input in create_default_chart_of_accounts() {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM gl_accounts WHERE account_number = ?1)",
                [&input.account_number],
                |row| row.get(0),
            )?;
            if !exists {
                accounts.push(Self::create_account_tx(tx, &input)?);
            }
        }
        Ok(accounts)
    }

    pub(super) fn create_account_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreateGlAccount,
    ) -> rusqlite::Result<GlAccount> {
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let normal_balance = input.account_type.normal_balance();
        let account_type_str = input.account_type.to_string();
        let sub_type_str = input.account_sub_type.map(|s| s.to_string());
        let parent_id_str = input.parent_account_id.map(|pid| pid.to_string());
        let is_header = i32::from(input.is_header.unwrap_or(false));
        let is_posting = i32::from(input.is_posting.unwrap_or(true));
        let normal_balance_str = normal_balance.to_string();
        let status_str = AccountStatus::Active.to_string();

        let currency =
            resolve_currency_with_conn(input.currency, tx).map_err(super::bins::smuggle)?;
        let inserted = tx.execute(
            "INSERT INTO gl_accounts (id, account_number, name, description, account_type,
             account_sub_type, parent_account_id, is_header, is_posting, normal_balance,
             currency, status, current_balance, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                &id_str,
                &input.account_number,
                &input.name,
                &input.description,
                &account_type_str,
                &sub_type_str,
                &parent_id_str,
                is_header,
                is_posting,
                &normal_balance_str,
                currency,
                &status_str,
                "0",
                &now_str,
                &now_str,
            ],
        )?;
        if inserted != 1 {
            return Err(super::bins::smuggle(stateset_core::CommerceError::DatabaseError(
                format!("Expected 1 gl_account row inserted, affected {inserted}"),
            )));
        }
        let account = tx.query_row(
            "SELECT id, account_number, name, description, account_type, account_sub_type,
                    parent_account_id, is_header, is_posting, normal_balance, currency,
                    status, current_balance, created_at, updated_at
             FROM gl_accounts WHERE id = ?1",
            params![&id_str],
            Self::map_account_row,
        )?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ledger.account_created.v1",
                aggregate_type: "gl_account",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "account_id": &id_str,
                    "account_number": &account.account_number,
                    "account_type": account.account_type.to_string(),
                    "normal_balance": account.normal_balance.to_string(),
                    "currency": account.currency.as_str(),
                    "status": account.status.to_string(),
                    "is_posting": account.is_posting,
                }),
            },
        )?;
        Ok(account)
    }

    pub(super) fn reopen_period_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<GlPeriod> {
        let id_str = id.to_string();
        let status = tx
            .query_row(
                "SELECT status FROM gl_periods WHERE id = ?1",
                rusqlite::params![&id_str],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .ok_or_else(|| super::bins::smuggle(stateset_core::CommerceError::NotFound))?;
        if status != "closed" {
            return Err(super::bins::smuggle(stateset_core::CommerceError::Conflict(format!(
                "Cannot reopen period in {status} state; expected closed"
            ))));
        }
        let updated = tx.execute(
            "UPDATE gl_periods SET status = 'open', updated_at = CURRENT_TIMESTAMP, closed_at = NULL, closed_by = NULL WHERE id = ?1",
            rusqlite::params![&id_str],
        )?;
        if updated != 1 {
            return Err(super::bins::smuggle(stateset_core::CommerceError::DatabaseError(
                format!("Expected 1 gl_period row reopened, affected {updated}"),
            )));
        }
        let period = tx.query_row(
            "SELECT id, period_name, fiscal_year, period_number, start_date, end_date, status, closed_at, closed_by, locked_at, locked_by, created_at, updated_at FROM gl_periods WHERE id = ?1",
            [&id_str],
            Self::map_period_row,
        )?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ledger.period_status_changed.v1",
                aggregate_type: "gl_period",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "period_id": &id_str,
                    "previous_status": &status,
                    "status": period.status.to_string(),
                    "fiscal_year": period.fiscal_year,
                    "period_number": period.period_number,
                }),
            },
        )?;
        Ok(period)
    }

    pub(super) fn lock_period_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        locked_by: &str,
    ) -> rusqlite::Result<GlPeriod> {
        let id_str = id.to_string();
        let status = tx
            .query_row(
                "SELECT status FROM gl_periods WHERE id = ?1",
                rusqlite::params![&id_str],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .ok_or_else(|| super::bins::smuggle(stateset_core::CommerceError::NotFound))?;
        if status != "closed" {
            return Err(super::bins::smuggle(stateset_core::CommerceError::Conflict(format!(
                "Cannot lock period in {status} state; expected closed"
            ))));
        }
        let now = chrono::Utc::now().to_rfc3339();
        let updated = tx.execute(
            "UPDATE gl_periods SET status = 'locked', updated_at = CURRENT_TIMESTAMP, locked_at = ?2, locked_by = ?3 WHERE id = ?1",
            rusqlite::params![&id_str, now, locked_by],
        )?;
        if updated != 1 {
            return Err(super::bins::smuggle(stateset_core::CommerceError::DatabaseError(
                format!("Expected 1 gl_period row locked, affected {updated}"),
            )));
        }
        let period = tx.query_row(
            "SELECT id, period_name, fiscal_year, period_number, start_date, end_date, status, closed_at, closed_by, locked_at, locked_by, created_at, updated_at FROM gl_periods WHERE id = ?1",
            [&id_str],
            Self::map_period_row,
        )?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ledger.period_status_changed.v1",
                aggregate_type: "gl_period",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "period_id": &id_str,
                    "previous_status": &status,
                    "status": period.status.to_string(),
                    "fiscal_year": period.fiscal_year,
                    "period_number": period.period_number,
                }),
            },
        )?;
        Ok(period)
    }

    pub(super) fn close_period_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        closed_by: &str,
    ) -> rusqlite::Result<GlPeriod> {
        let id_str = id.to_string();
        let status = tx
            .query_row(
                "SELECT status FROM gl_periods WHERE id = ?1",
                rusqlite::params![&id_str],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .ok_or_else(|| super::bins::smuggle(stateset_core::CommerceError::NotFound))?;
        if status != "open" {
            return Err(super::bins::smuggle(stateset_core::CommerceError::Conflict(format!(
                "Cannot close period in {status} state; expected open"
            ))));
        }
        let now = chrono::Utc::now().to_rfc3339();
        let updated = tx.execute(
            "UPDATE gl_periods SET status = 'closed', updated_at = CURRENT_TIMESTAMP, closed_at = ?2, closed_by = ?3 WHERE id = ?1",
            rusqlite::params![&id_str, now, closed_by],
        )?;
        if updated != 1 {
            return Err(super::bins::smuggle(stateset_core::CommerceError::DatabaseError(
                format!("Expected 1 gl_period row closed, affected {updated}"),
            )));
        }
        let period = tx.query_row(
            "SELECT id, period_name, fiscal_year, period_number, start_date, end_date, status, closed_at, closed_by, locked_at, locked_by, created_at, updated_at FROM gl_periods WHERE id = ?1",
            [&id_str],
            Self::map_period_row,
        )?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ledger.period_status_changed.v1",
                aggregate_type: "gl_period",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "period_id": &id_str,
                    "previous_status": &status,
                    "status": period.status.to_string(),
                    "fiscal_year": period.fiscal_year,
                    "period_number": period.period_number,
                }),
            },
        )?;
        Ok(period)
    }

    pub(super) fn open_period_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<GlPeriod> {
        let id_str = id.to_string();
        let status = tx
            .query_row(
                "SELECT status FROM gl_periods WHERE id = ?1",
                rusqlite::params![&id_str],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .ok_or_else(|| super::bins::smuggle(stateset_core::CommerceError::NotFound))?;
        if status != "future" {
            return Err(super::bins::smuggle(stateset_core::CommerceError::Conflict(format!(
                "Cannot open period in {status} state; expected future"
            ))));
        }
        let updated = tx.execute(
            "UPDATE gl_periods SET status = 'open', updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
            rusqlite::params![&id_str],
        )?;
        if updated != 1 {
            return Err(super::bins::smuggle(stateset_core::CommerceError::DatabaseError(
                format!("Expected 1 gl_period row opened, affected {updated}"),
            )));
        }
        let period = tx.query_row(
            "SELECT id, period_name, fiscal_year, period_number, start_date, end_date, status, closed_at, closed_by, locked_at, locked_by, created_at, updated_at FROM gl_periods WHERE id = ?1",
            [&id_str],
            Self::map_period_row,
        )?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ledger.period_status_changed.v1",
                aggregate_type: "gl_period",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "period_id": &id_str,
                    "previous_status": &status,
                    "status": period.status.to_string(),
                    "fiscal_year": period.fiscal_year,
                    "period_number": period.period_number,
                }),
            },
        )?;
        Ok(period)
    }

    pub(super) fn create_period_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreateGlPeriod,
    ) -> Result<GlPeriod> {
        if input.start_date > input.end_date {
            return Err(stateset_core::CommerceError::ValidationError(
                "Period end must not precede its start".into(),
            ));
        }
        let overlaps: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM gl_periods WHERE start_date <= ?1 AND end_date >= ?2)",
                params![input.end_date.to_string(), input.start_date.to_string()],
                |r| r.get(0),
            )
            .map_err(map_db_error)?;
        if overlaps {
            return Err(stateset_core::CommerceError::ValidationError(
                "GL periods must not overlap".into(),
            ));
        }
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let now = Utc::now();

        let inserted = tx
            .execute(
                "INSERT INTO gl_periods (id, period_name, fiscal_year, period_number,
                 start_date, end_date, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    &id_str,
                    input.period_name,
                    input.fiscal_year,
                    input.period_number,
                    input.start_date.to_string(),
                    input.end_date.to_string(),
                    PeriodStatus::Future.to_string(),
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            )
            .map_err(map_db_error)?;
        if inserted != 1 {
            return Err(stateset_core::CommerceError::DatabaseError(format!(
                "Expected 1 gl_period row inserted, affected {inserted}"
            )));
        }

        let period = tx
            .query_row(
                "SELECT id, period_name, fiscal_year, period_number, start_date, end_date,
                        status, closed_at, closed_by, locked_at, locked_by, created_at, updated_at
                 FROM gl_periods WHERE id = ?1",
                params![&id_str],
                Self::map_period_row,
            )
            .map_err(map_db_error)?;

        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ledger.period_created.v1",
                aggregate_type: "gl_period",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "period_id": &id_str,
                    "fiscal_year": period.fiscal_year,
                    "period_number": period.period_number,
                    "start_date": period.start_date.to_string(),
                    "end_date": period.end_date.to_string(),
                    "status": period.status.to_string(),
                }),
            },
        )
        .map_err(map_db_error)?;

        Ok(period)
    }

    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn map_account_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<GlAccount> {
        Ok(GlAccount {
            id: parse_required(row.get::<_, String>(0)?, 0)?,
            account_number: row.get(1)?,
            name: row.get(2)?,
            description: row.get(3)?,
            account_type: parse_required(row.get::<_, String>(4)?, 4)?,
            account_sub_type: parse_optional(row.get::<_, Option<String>>(5)?, 5)?,
            parent_account_id: parse_optional(row.get::<_, Option<String>>(6)?, 6)?,
            is_header: row.get::<_, i32>(7)? != 0,
            is_posting: row.get::<_, i32>(8)? != 0,
            normal_balance: parse_required(row.get::<_, String>(9)?, 9)?,
            currency: row.get(10)?,
            status: parse_required(row.get::<_, String>(11)?, 11)?,
            current_balance: parse_decimal_required(row.get::<_, String>(12)?, 12)?,
            created_at: parse_required(row.get::<_, String>(13)?, 13)?,
            updated_at: parse_required(row.get::<_, String>(14)?, 14)?,
        })
    }

    fn map_period_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<GlPeriod> {
        Ok(GlPeriod {
            id: parse_required(row.get::<_, String>(0)?, 0)?,
            period_name: row.get(1)?,
            fiscal_year: row.get(2)?,
            period_number: row.get(3)?,
            start_date: parse_required(row.get::<_, String>(4)?, 4)?,
            end_date: parse_required(row.get::<_, String>(5)?, 5)?,
            status: parse_required(row.get::<_, String>(6)?, 6)?,
            closed_at: parse_optional(row.get::<_, Option<String>>(7)?, 7)?,
            closed_by: row.get(8)?,
            locked_at: parse_optional(row.get::<_, Option<String>>(9)?, 9)?,
            locked_by: row.get(10)?,
            created_at: parse_required(row.get::<_, String>(11)?, 11)?,
            updated_at: parse_required(row.get::<_, String>(12)?, 12)?,
        })
    }

    fn map_journal_entry_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<JournalEntry> {
        Ok(JournalEntry {
            id: parse_required(row.get::<_, String>(0)?, 0)?,
            entry_number: row.get(1)?,
            entry_date: parse_required(row.get::<_, String>(2)?, 2)?,
            period_id: parse_required(row.get::<_, String>(3)?, 3)?,
            entry_type: parse_required(row.get::<_, String>(4)?, 4)?,
            source: parse_required(row.get::<_, String>(5)?, 5)?,
            source_document_type: row.get(6)?,
            source_document_id: parse_optional(row.get::<_, Option<String>>(7)?, 7)?,
            description: row.get(8)?,
            total_debits: parse_decimal_required(row.get::<_, String>(9)?, 9)?,
            total_credits: parse_decimal_required(row.get::<_, String>(10)?, 10)?,
            is_balanced: row.get::<_, i32>(11)? != 0,
            status: parse_required(row.get::<_, String>(12)?, 12)?,
            posted_at: parse_optional(row.get::<_, Option<String>>(13)?, 13)?,
            posted_by: row.get(14)?,
            reversed_entry_id: parse_optional(row.get::<_, Option<String>>(15)?, 15)?,
            reversing_entry_id: parse_optional(row.get::<_, Option<String>>(16)?, 16)?,
            lines: Vec::new(),
            created_at: parse_required(row.get::<_, String>(17)?, 17)?,
            updated_at: parse_required(row.get::<_, String>(18)?, 18)?,
        })
    }

    fn map_journal_entry_line_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<JournalEntryLine> {
        Ok(JournalEntryLine {
            id: parse_required(row.get::<_, String>(0)?, 0)?,
            journal_entry_id: parse_required(row.get::<_, String>(1)?, 1)?,
            line_number: row.get(2)?,
            account_id: parse_required(row.get::<_, String>(3)?, 3)?,
            account_number: row.get(4)?,
            account_name: row.get(5)?,
            description: row.get(6)?,
            debit_amount: parse_decimal_required(row.get::<_, String>(7)?, 7)?,
            credit_amount: parse_decimal_required(row.get::<_, String>(8)?, 8)?,
            currency: row.get(9)?,
            reference_type: row.get(10)?,
            reference_id: parse_optional(row.get::<_, Option<String>>(11)?, 11)?,
            created_at: parse_required(row.get::<_, String>(12)?, 12)?,

            transaction_currency: parse_optional(row.get::<_, Option<String>>(13)?, 13)?,
            transaction_debit_amount: row
                .get::<_, Option<String>>(14)?
                .map(|v| parse_decimal_required(v, 14))
                .transpose()?,
            transaction_credit_amount: row
                .get::<_, Option<String>>(15)?
                .map(|v| parse_decimal_required(v, 15))
                .transpose()?,
            exchange_rate: row
                .get::<_, Option<String>>(16)?
                .map(|v| parse_decimal_required(v, 16))
                .transpose()?,
        })
    }

    fn map_auto_posting_config_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AutoPostingConfig> {
        Ok(AutoPostingConfig {
            id: parse_required(row.get::<_, String>(0)?, 0)?,
            config_name: row.get(1)?,
            cash_account_id: parse_required(row.get::<_, String>(2)?, 2)?,
            accounts_receivable_account_id: parse_required(row.get::<_, String>(3)?, 3)?,
            inventory_account_id: parse_required(row.get::<_, String>(4)?, 4)?,
            accounts_payable_account_id: parse_required(row.get::<_, String>(5)?, 5)?,
            unearned_revenue_account_id: parse_optional(row.get::<_, Option<String>>(6)?, 6)?,
            sales_revenue_account_id: parse_required(row.get::<_, String>(7)?, 7)?,
            shipping_revenue_account_id: parse_optional(row.get::<_, Option<String>>(8)?, 8)?,
            sales_tax_payable_account_id: parse_optional(row.get::<_, Option<String>>(17)?, 17)?,
            goods_received_not_invoiced_account_id: parse_optional(
                row.get::<_, Option<String>>(18)?,
                18,
            )?,
            inventory_adjustment_account_id: parse_optional(row.get::<_, Option<String>>(19)?, 19)?,
            work_in_progress_account_id: parse_optional(row.get::<_, Option<String>>(20)?, 20)?,

            cogs_account_id: parse_required(row.get::<_, String>(9)?, 9)?,
            bad_debt_expense_account_id: parse_optional(row.get::<_, Option<String>>(10)?, 10)?,
            fx_gain_loss_account_id: parse_optional(row.get::<_, Option<String>>(11)?, 11)?,
            auto_post_depreciation: row.get::<_, i32>(12)? != 0,
            auto_post_revenue_recognition: row.get::<_, i32>(13)? != 0,
            is_active: row.get::<_, i32>(14)? != 0,
            created_at: parse_required(row.get::<_, String>(15)?, 15)?,
            updated_at: parse_required(row.get::<_, String>(16)?, 16)?,
        })
    }

    pub(crate) fn validate_posting_accounts(
        conn: &rusqlite::Connection,
        ids: Vec<Uuid>,
    ) -> Result<()> {
        for id in ids {
            let (status, posting, header): (String, bool, bool) = conn
                .query_row(
                    "SELECT status,is_posting,is_header FROM gl_accounts WHERE id = ?1",
                    [id.to_string()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .map_err(map_db_error)?;
            if status != "active" || !posting || header {
                return Err(stateset_core::CommerceError::ValidationError(format!(
                    "Account {id} must be active, posting and not a header"
                )));
            }
        }
        Ok(())
    }

    pub(crate) fn update_account_balance_with_conn(
        conn: &rusqlite::Connection,
        account_id: Uuid,
        debit: Decimal,
        credit: Decimal,
    ) -> Result<()> {
        Self::validate_posting_accounts(conn, vec![account_id])?;
        // Get account to determine normal balance
        let account: GlAccount = conn
            .query_row(
                "SELECT id, account_number, name, description, account_type, account_sub_type,
                    parent_account_id, is_header, is_posting, normal_balance, currency,
                    status, current_balance, created_at, updated_at
             FROM gl_accounts WHERE id = ?1",
                params![account_id.to_string()],
                Self::map_account_row,
            )
            .map_err(map_db_error)?;

        let balance_change = account.balance_effect(debit, credit);
        let new_balance = account.current_balance.checked_add(balance_change).ok_or_else(|| {
            stateset_core::CommerceError::ValidationError("Account balance overflow".into())
        })?;

        conn.execute(
            "UPDATE gl_accounts SET current_balance = ?1 WHERE id = ?2",
            params![new_balance.to_string(), account_id.to_string()],
        )
        .map_err(map_db_error)?;

        Ok(())
    }

    fn load_journal_entry_lines_with_conn(
        conn: &rusqlite::Connection,
        journal_entry_id: Uuid,
    ) -> rusqlite::Result<Vec<JournalEntryLine>> {
        let mut stmt = conn.prepare(
            "SELECT id, journal_entry_id, line_number, account_id, account_number,
                    account_name, description, debit_amount, credit_amount, currency,
                    reference_type, reference_id, created_at, transaction_currency, transaction_debit_amount, transaction_credit_amount, exchange_rate
             FROM gl_journal_entry_lines WHERE journal_entry_id = ?1 ORDER BY line_number",
        )?;
        let rows = stmt
            .query_map(params![journal_entry_id.to_string()], Self::map_journal_entry_line_row)?;
        rows.collect()
    }

    pub(crate) fn load_journal_entry_with_conn(
        conn: &rusqlite::Connection,
        id: Uuid,
    ) -> rusqlite::Result<JournalEntry> {
        let mut entry = conn.query_row(
            "SELECT id, entry_number, entry_date, period_id, entry_type, source,
                    source_document_type, source_document_id, description, total_debits,
                    total_credits, is_balanced, status, posted_at, posted_by,
                    reversed_entry_id, reversing_entry_id, created_at, updated_at
             FROM gl_journal_entries WHERE id = ?1",
            params![id.to_string()],
            Self::map_journal_entry_row,
        )?;
        entry.lines = Self::load_journal_entry_lines_with_conn(conn, id)?;
        Ok(entry)
    }

    /// The period an entry belongs to must be open for its balances to
    /// change — posting into (or voiding out of) a closed/locked period
    /// would silently diverge the period's reported financials from its
    /// closing entry.
    fn ensure_period_open_with_conn(
        conn: &rusqlite::Connection,
        period_id: Uuid,
        action: &str,
    ) -> rusqlite::Result<()> {
        let status: String = conn.query_row(
            "SELECT status FROM gl_periods WHERE id = ?1",
            params![period_id.to_string()],
            |row| row.get(0),
        )?;
        if status != "open" {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                stateset_core::CommerceError::ValidationError(format!(
                    "Cannot {action} journal entry: its period is {status}, not open"
                )),
            )));
        }
        Ok(())
    }

    /// Active auto-posting configuration, read on the caller's connection so
    /// subledger transactions can resolve accounts without leaving their
    /// transaction.
    pub(crate) fn get_auto_posting_config_with_conn(
        conn: &rusqlite::Connection,
    ) -> rusqlite::Result<Option<AutoPostingConfig>> {
        match conn.query_row(
            "SELECT id, config_name, cash_account_id, accounts_receivable_account_id,
                    inventory_account_id, accounts_payable_account_id, unearned_revenue_account_id,
                    sales_revenue_account_id, shipping_revenue_account_id, cogs_account_id,
                    bad_debt_expense_account_id, fx_gain_loss_account_id, auto_post_depreciation,
                    auto_post_revenue_recognition, is_active, created_at, updated_at, sales_tax_payable_account_id, goods_received_not_invoiced_account_id, inventory_adjustment_account_id, work_in_progress_account_id
             FROM gl_auto_posting_config WHERE is_active = 1 LIMIT 1",
            [],
            Self::map_auto_posting_config_row,
        ) {
            Ok(config) => Ok(Some(config)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Active auto-posting configuration or a typed "not configured" error,
    /// for the `auto_post_*` transaction bodies.
    fn require_auto_posting_config_with_conn(
        conn: &rusqlite::Connection,
    ) -> rusqlite::Result<AutoPostingConfig> {
        Self::get_auto_posting_config_with_conn(conn)?.ok_or_else(|| {
            rusqlite::Error::ToSqlConversionFailure(Box::new(
                stateset_core::CommerceError::ValidationError(
                    "Auto-posting not configured".to_string(),
                ),
            ))
        })
    }

    pub(super) fn posting_period(
        conn: &rusqlite::Connection,
        date: NaiveDate,
    ) -> rusqlite::Result<String> {
        let mut stmt = conn.prepare("SELECT id,status FROM gl_periods WHERE start_date <= ?1 AND end_date >= ?1 ORDER BY start_date,id LIMIT 2")?;
        let rows = stmt
            .query_map([date.to_string()], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if rows.len() != 1 {
            return Err(super::bins::smuggle(stateset_core::CommerceError::ValidationError(
                format!("Expected exactly one period for {date}; found {}", rows.len()),
            )));
        }
        if rows[0].1 != "open" {
            return Err(super::bins::smuggle(stateset_core::CommerceError::ValidationError(
                "Period is not open for posting".into(),
            )));
        }
        Ok(rows[0].0.clone())
    }

    /// Create AND post a balanced journal entry entirely on the caller's
    /// connection/transaction: validation, the entry and line inserts, the
    /// account-balance updates, and the outbox event commit (or roll back)
    /// together with whatever else the caller is doing. This is what lets a
    /// subledger mutation and its GL posting be a single atomic fact.
    pub(crate) fn create_posted_entry_with_conn(
        conn: &rusqlite::Connection,
        input: &CreateJournalEntry,
        posted_by: &str,
    ) -> rusqlite::Result<JournalEntry> {
        let to_rusqlite =
            |e: stateset_core::CommerceError| rusqlite::Error::ToSqlConversionFailure(Box::new(e));

        if conn.is_autocommit() {
            return Err(to_rusqlite(stateset_core::CommerceError::ValidationError(
                "Ledger posting requires the source document transaction".into(),
            )));
        }
        let id = Uuid::new_v4();
        let now = Utc::now();
        let entry_number = generate_journal_entry_number();

        if let Some((index, _)) = input.lines.iter().enumerate().find(|(_, l)| {
            !(input.source_document_type.as_deref() == Some("reversal")
                && l.debit_amount.is_zero()
                && l.credit_amount.is_zero())
                && !((l.debit_amount > Decimal::ZERO && l.credit_amount == Decimal::ZERO)
                    || (l.debit_amount == Decimal::ZERO && l.credit_amount > Decimal::ZERO))
        }) {
            return Err(to_rusqlite(stateset_core::CommerceError::JournalLineNotSingleSided {
                entry_id: id,
                line_number: i32::try_from(index + 1).unwrap_or(i32::MAX),
            }));
        }
        super::ledger_source::validate(
            conn,
            input.source_document_type.as_deref(),
            input.source_document_id,
        )?;
        let prepared = super::ledger_fx::prepare(conn, input)?;
        let input = &prepared.input;
        let total_debits: Decimal = input.lines.iter().map(|l| l.debit_amount).sum();
        let total_credits: Decimal = input.lines.iter().map(|l| l.credit_amount).sum();
        if !prepared.transaction_balanced || total_debits != total_credits {
            return Err(to_rusqlite(stateset_core::CommerceError::ValidationError(format!(
                "Journal entry must balance to post: debits {total_debits} != credits {total_credits}"
            ))));
        }

        let period_id = Self::posting_period(conn, input.entry_date)?;
        Self::validate_posting_accounts(
            conn,
            input.lines.iter().map(|line| line.account_id).collect(),
        )
        .map_err(to_rusqlite)?;
        conn.execute(
            "INSERT INTO gl_journal_entries (id, entry_number, entry_date, period_id,
             entry_type, source, source_document_type, source_document_id,
             source_document_key, description,
             total_debits, total_credits, is_balanced, status, posted_at, posted_by,
             created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, 'posted', ?13, ?14, ?15, ?15)",
            params![
                id.to_string(),
                entry_number,
                input.entry_date.to_string(),
                period_id,
                input.entry_type.unwrap_or(JournalEntryType::Standard).to_string(),
                JournalEntrySource::Manual.to_string(),
                input.source_document_type,
                input.source_document_id.map(|id| id.to_string()),
                source_document_key(
                    input.source_document_type.as_deref(),
                    input.source_document_id,
                ),
                input.description,
                total_debits.to_string(),
                total_credits.to_string(),
                now.to_rfc3339(),
                posted_by,
                now.to_rfc3339(),
            ],
        )?;

        for (line_num, line) in input.lines.iter().enumerate() {
            let account: GlAccount = conn.query_row(
                "SELECT id, account_number, name, description, account_type, account_sub_type,
                        parent_account_id, is_header, is_posting, normal_balance, currency,
                        status, current_balance, created_at, updated_at
                 FROM gl_accounts WHERE id = ?1",
                params![line.account_id.to_string()],
                Self::map_account_row,
            )?;
            conn.execute(
                "INSERT INTO gl_journal_entry_lines (id, journal_entry_id, line_number,
                 account_id, account_number, account_name, description, debit_amount,
                 credit_amount, currency, reference_type, reference_id, created_at, transaction_currency, transaction_debit_amount, transaction_credit_amount, exchange_rate)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    Uuid::new_v4().to_string(),
                    id.to_string(),
                    (line_num + 1) as i32,
                    line.account_id.to_string(),
                    account.account_number,
                    account.name,
                    line.description,
                    line.debit_amount.to_string(),
                    line.credit_amount.to_string(),
                    prepared.base_currency,
                    line.reference_type,
                    line.reference_id.map(|id| id.to_string()),
                    now.to_rfc3339(),
prepared.transaction_currencies[line_num],
prepared.amounts[line_num].transaction_debit.to_string(),
prepared.amounts[line_num].transaction_credit.to_string(),
prepared.rates[line_num].map(|v| v.to_string()),
                ],
            )?;
            Self::update_account_balance_with_conn(
                conn,
                line.account_id,
                line.debit_amount,
                line.credit_amount,
            )
            .map_err(to_rusqlite)?;
        }

        super::ledger_source::link(
            conn,
            input.source_document_type.as_deref(),
            input.source_document_id,
            id,
        )?;
        append_kernel_event_tx(
            conn,
            &KernelOutboxEvent::domain(
                "ledger.journal_entry_posted.v1",
                "journal_entry",
                id.to_string(),
                serde_json::json!({
                    "journal_entry_id": id.to_string(),
                    "entry_number": entry_number,
                    "source": JournalEntrySource::Manual.to_string(),
                    "total_debits": total_debits.to_string(),
                    "total_credits": total_credits.to_string(),
                    "line_count": input.lines.len(),
                    "posted_by": posted_by,
                    "status": JournalEntryStatus::Posted.to_string(),
                }),
                None,
            ),
        )?;

        Self::load_journal_entry_with_conn(conn, id)
    }

    /// Non-voided journal entry for a source document, read on the caller's
    /// connection: inside an IMMEDIATE transaction this is a race-free
    /// idempotency check (SQLite serializes writers).
    pub(crate) fn existing_entry_for_source_with_conn(
        conn: &rusqlite::Connection,
        source_document_type: &str,
        source_document_id: Uuid,
    ) -> rusqlite::Result<Option<JournalEntry>> {
        let id: String = match conn.query_row(
            "SELECT id FROM gl_journal_entries
             WHERE source_document_type = ?1 AND source_document_id = ?2
               AND status != 'voided'
             LIMIT 1",
            params![source_document_type, source_document_id.to_string()],
            |row| row.get(0),
        ) {
            Ok(id) => id,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
            Err(e) => return Err(e),
        };
        let id = parse_uuid(&id, "gl_journal_entry", "id")
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        Self::load_journal_entry_with_conn(conn, id).map(Some)
    }

    pub(super) fn auto_post_invoice_tx(
        tx: &rusqlite::Transaction<'_>,
        invoice_id: InvoiceId,
    ) -> rusqlite::Result<JournalEntry> {
        super::ledger_source::validate(tx, Some("invoice"), Some(invoice_id.into()))?;
        if let Some(existing) =
            Self::existing_entry_for_source_with_conn(tx, "invoice", invoice_id.into())?
        {
            return crate::rules::general_ledger::ensure_auto_post_reusable(existing)
                .map_err(super::bins::smuggle);
        }
        let config = Self::require_auto_posting_config_with_conn(tx)?;
        let (total, tax, shipping, invoice_date, invoice_type): (
            String,
            String,
            String,
            String,
            String,
        ) = tx.query_row(
            "SELECT total, tax_amount, shipping_amount, invoice_date, invoice_type FROM invoices WHERE id = ?1",
            params![invoice_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )?;
        let lines = crate::ledger_posting::invoice_lines(
            &config,
            parse_decimal_required(total, 0)?,
            parse_decimal_required(tax, 1)?,
            parse_decimal_required(shipping, 2)?,
            super::revenue_invoice::is_deferred(tx, invoice_id.into())?,
            invoice_type == "credit_memo",
        )
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        let entry_date = parse_rfc3339_date_with_conn(&invoice_date, "invoice_date")?;
        Self::create_posted_entry_with_conn(
            tx,
            &stateset_core::CreateJournalEntry {
                entry_date,
                entry_type: Some(JournalEntryType::Standard),
                description: format!("Invoice {invoice_id}"),
                lines,
                source_document_type: Some("invoice".to_string()),
                source_document_id: Some(invoice_id.into()),
                auto_post: Some(true),
                fx: None,
            },
            "system",
        )
    }

    pub(super) fn auto_post_invoice_direct_payment_tx(
        tx: &rusqlite::Transaction<'_>,
        invoice_id: InvoiceId,
        payment_id: Uuid,
        amount: Decimal,
        entry_date: NaiveDate,
    ) -> rusqlite::Result<JournalEntry> {
        super::ledger_source::validate(tx, Some("invoice_direct_payment"), Some(payment_id))?;
        if let Some(existing) =
            Self::existing_entry_for_source_with_conn(tx, "invoice_direct_payment", payment_id)?
        {
            return crate::rules::general_ledger::ensure_auto_post_reusable(existing)
                .map_err(super::bins::smuggle);
        }
        let config = Self::require_auto_posting_config_with_conn(tx)?;
        let entry = Self::create_posted_entry_with_conn(
            tx,
            &stateset_core::CreateJournalEntry {
                entry_date,
                entry_type: Some(JournalEntryType::Standard),
                description: format!(
                    "Direct invoice payment {payment_id} for invoice {invoice_id}"
                ),
                lines: vec![
                    stateset_core::CreateJournalEntryLine::debit(
                        config.cash_account_id,
                        amount,
                        Some("Cash".to_string()),
                    ),
                    stateset_core::CreateJournalEntryLine::credit(
                        config.accounts_receivable_account_id,
                        amount,
                        Some("Accounts Receivable".to_string()),
                    ),
                ],
                source_document_type: Some("invoice_direct_payment".to_string()),
                source_document_id: Some(payment_id),
                auto_post: Some(true),
                fx: None,
            },
            "system",
        )?;
        let (currency_str, invoice_date_str): (String, String) = tx.query_row(
            "SELECT currency, substr(CAST(invoice_date AS TEXT),1,10) FROM invoices WHERE id = ?1",
            params![invoice_id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let base = super::ledger_fx::base_currency(tx)?;
        let inv_currency: stateset_core::CurrencyCode = currency_str.parse().map_err(|_| {
            super::bins::smuggle(stateset_core::CommerceError::ValidationError(
                "Invalid invoice currency".into(),
            ))
        })?;
        if inv_currency != base {
            let base_precision: stateset_core::Currency = base.as_str().parse().map_err(|_| {
                super::bins::smuggle(stateset_core::CommerceError::ValidationError(
                    "Unsupported base currency precision".into(),
                ))
            })?;
            let places = u32::from(base_precision.decimal_places());
            let inv_rate = super::ledger_fx::frozen_or_as_of_rate(
                tx,
                "invoice",
                invoice_id.into(),
                inv_currency,
                base,
                &invoice_date_str,
            )?;
            let pay_date_str = entry_date.to_string();
            let pay_rate = super::ledger_fx::frozen_or_as_of_rate(
                tx,
                "invoice_direct_payment",
                payment_id,
                inv_currency,
                base,
                &pay_date_str,
            )?;
            let inv_base = (amount * inv_rate).round_dp(places);
            let pay_base = (amount * pay_rate).round_dp(places);
            let ar_delta_debit = pay_base - inv_base;
            super::ledger_fx::post_realized_fx(
                tx,
                "ar_fx_settlement",
                payment_id,
                entry_date,
                config.accounts_receivable_account_id,
                inv_currency,
                ar_delta_debit,
                format!("Realized FX on direct invoice payment {payment_id}"),
            )?;
        }
        Ok(entry)
    }

    pub(super) fn auto_post_bill_tx(
        tx: &rusqlite::Transaction<'_>,
        bill_id: Uuid,
    ) -> rusqlite::Result<JournalEntry> {
        super::ledger_source::validate(tx, Some("bill"), Some(bill_id))?;
        if let Some(existing) = Self::existing_entry_for_source_with_conn(tx, "bill", bill_id)? {
            return crate::rules::general_ledger::ensure_auto_post_reusable(existing)
                .map_err(super::bins::smuggle);
        }
        let config = Self::require_auto_posting_config_with_conn(tx)?;
        let (total, bill_date): (String, String) = tx.query_row(
            "SELECT total_amount, bill_date FROM ap_bills WHERE id = ?1",
            params![bill_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let amount = parse_decimal_required(total, 0)?;
        let entry_date = parse_rfc3339_date_with_conn(&bill_date, "bill_date")?;
        let items = {
            let mut stmt = tx.prepare("SELECT i.account_code, a.id, i.amount, i.tax_amount FROM ap_bill_items i LEFT JOIN gl_accounts a ON a.account_number = i.account_code WHERE i.bill_id = ?1 ORDER BY i.line_number")?;
            let rows = stmt.query_map(rusqlite::params![(bill_id).to_string()], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    super::parse_uuid_opt_row(r.get(1)?, "stock", "id")?,
                    super::parse_decimal_row(&r.get::<_, String>(2)?, "stock", "quantity")?,
                    super::parse_decimal_row(&r.get::<_, String>(3)?, "stock", "quantity")?,
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let lines = crate::ledger_posting::bill_lines(&config, amount, items)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        Self::create_posted_entry_with_conn(
            tx,
            &stateset_core::CreateJournalEntry {
                entry_date,
                entry_type: Some(JournalEntryType::Standard),
                description: format!("Bill {bill_id}"),
                lines,
                source_document_type: Some("bill".to_string()),
                source_document_id: Some(bill_id),
                auto_post: Some(true),
                fx: None,
            },
            "system",
        )
    }

    pub(super) fn auto_post_bill_payment_tx(
        tx: &rusqlite::Transaction<'_>,
        payment_id: Uuid,
    ) -> rusqlite::Result<JournalEntry> {
        super::ledger_source::validate(tx, Some("bill_payment"), Some(payment_id))?;
        if let Some(existing) =
            Self::existing_entry_for_source_with_conn(tx, "bill_payment", payment_id)?
        {
            return crate::rules::general_ledger::ensure_auto_post_reusable(existing)
                .map_err(super::bins::smuggle);
        }
        let config = Self::require_auto_posting_config_with_conn(tx)?;
        let (amount_str, payment_date, currency_str): (String, String, String) = tx.query_row(
            "SELECT amount, payment_date, currency FROM ap_payments WHERE id = ?1",
            params![payment_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        let amount = parse_decimal_required(amount_str, 0)?;
        let entry_date = parse_rfc3339_date_with_conn(&payment_date, "payment date")?;
        let entry = Self::create_posted_entry_with_conn(
            tx,
            &stateset_core::CreateJournalEntry {
                entry_date,
                entry_type: Some(JournalEntryType::Standard),
                description: format!("Bill Payment {payment_id}"),
                lines: vec![
                    stateset_core::CreateJournalEntryLine::debit(
                        config.accounts_payable_account_id,
                        amount,
                        Some("Accounts Payable".to_string()),
                    ),
                    stateset_core::CreateJournalEntryLine::credit(
                        config.cash_account_id,
                        amount,
                        Some("Cash".to_string()),
                    ),
                ],
                source_document_type: Some("bill_payment".to_string()),
                source_document_id: Some(payment_id),
                auto_post: Some(true),
                fx: None,
            },
            "system",
        )?;
        let base = super::ledger_fx::base_currency(tx)?;
        let pay_currency: stateset_core::CurrencyCode = currency_str.parse().map_err(|_| {
            super::bins::smuggle(stateset_core::CommerceError::ValidationError(
                "Invalid bill payment currency".into(),
            ))
        })?;
        if pay_currency != base {
            let base_precision: stateset_core::Currency = base.as_str().parse().map_err(|_| {
                super::bins::smuggle(stateset_core::CommerceError::ValidationError(
                    "Unsupported base currency precision".into(),
                ))
            })?;
            let places = u32::from(base_precision.decimal_places());
            let pay_date_str = entry_date.to_string();
            let pay_rate = super::ledger_fx::frozen_or_as_of_rate(
                tx,
                "bill_payment",
                payment_id,
                pay_currency,
                base,
                &pay_date_str,
            )?;
            let allocs = {
                let mut stmt = tx.prepare(
                    "SELECT a.bill_id, a.amount, substr(CAST(b.bill_date AS TEXT),1,10) FROM ap_payment_allocations a JOIN ap_bills b ON b.id = a.bill_id WHERE a.payment_id = ?1 ORDER BY a.id",
                )?;
                let rows = stmt.query_map(params![payment_id.to_string()], |r| {
                    Ok((
                        super::parse_uuid_row(&r.get::<_, String>(0)?, "ap_alloc", "bill_id")?,
                        super::parse_decimal_row(&r.get::<_, String>(1)?, "ap_alloc", "amount")?,
                        r.get::<_, String>(2)?,
                    ))
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let mut ap_booked_base = Decimal::ZERO;
            let mut ap_settled_base = Decimal::ZERO;
            for (bill_id, alloc_amt, bill_date_str) in allocs {
                let bill_rate = super::ledger_fx::frozen_or_as_of_rate(
                    tx,
                    "bill",
                    bill_id,
                    pay_currency,
                    base,
                    &bill_date_str,
                )?;
                ap_booked_base += (alloc_amt * bill_rate).round_dp(places);
                ap_settled_base += (alloc_amt * pay_rate).round_dp(places);
            }
            let ap_delta_debit = ap_booked_base - ap_settled_base;
            super::ledger_fx::post_realized_fx(
                tx,
                "ap_fx_settlement",
                payment_id,
                entry_date,
                config.accounts_payable_account_id,
                pay_currency,
                ap_delta_debit,
                format!("Realized FX on bill payment {payment_id}"),
            )?;
        }
        Ok(entry)
    }

    pub(super) fn auto_post_write_off_tx(
        tx: &rusqlite::Transaction<'_>,
        write_off_id: Uuid,
    ) -> rusqlite::Result<JournalEntry> {
        super::ledger_source::validate(tx, Some("write_off"), Some(write_off_id))?;
        if let Some(existing) =
            Self::existing_entry_for_source_with_conn(tx, "write_off", write_off_id)?
        {
            return crate::rules::general_ledger::ensure_auto_post_reusable(existing)
                .map_err(super::bins::smuggle);
        }
        let config = Self::require_auto_posting_config_with_conn(tx)?;
        let Some(bad_debt_account) = config.bad_debt_expense_account_id else {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                stateset_core::CommerceError::ValidationError(
                    "Bad debt expense account not configured".to_string(),
                ),
            )));
        };
        let (amount_str, write_off_date): (String, String) = tx.query_row(
            "SELECT amount, write_off_date FROM ar_write_offs WHERE id = ?1",
            params![write_off_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let amount = parse_decimal_required(amount_str, 0)?;
        let entry_date = parse_rfc3339_date_with_conn(&write_off_date, "write_off_date")?;
        Self::create_posted_entry_with_conn(
            tx,
            &stateset_core::CreateJournalEntry {
                entry_date,
                entry_type: Some(JournalEntryType::Standard),
                description: format!("Write-off {write_off_id}"),
                lines: vec![
                    stateset_core::CreateJournalEntryLine::debit(
                        bad_debt_account,
                        amount,
                        Some("Bad Debt Expense".to_string()),
                    ),
                    stateset_core::CreateJournalEntryLine::credit(
                        config.accounts_receivable_account_id,
                        amount,
                        Some("Accounts Receivable".to_string()),
                    ),
                ],
                source_document_type: Some("write_off".to_string()),
                source_document_id: Some(write_off_id),
                auto_post: Some(true),
                fx: None,
            },
            "system",
        )
    }
}

impl GeneralLedgerRepository for SqliteGeneralLedgerRepository {
    // ========================================================================
    // Chart of Accounts
    // ========================================================================

    fn create_account(&self, input: CreateGlAccount) -> Result<GlAccount> {
        with_immediate_transaction(&self.pool, |tx| Self::create_account_tx(tx, &input))
    }

    fn get_account(&self, id: Uuid) -> Result<Option<GlAccount>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        match conn.query_row(
            "SELECT id, account_number, name, description, account_type, account_sub_type,
                    parent_account_id, is_header, is_posting, normal_balance, currency,
                    status, current_balance, created_at, updated_at
             FROM gl_accounts WHERE id = ?1",
            params![id.to_string()],
            Self::map_account_row,
        ) {
            Ok(account) => Ok(Some(account)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn get_account_by_number(&self, account_number: &str) -> Result<Option<GlAccount>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        match conn.query_row(
            "SELECT id, account_number, name, description, account_type, account_sub_type,
                    parent_account_id, is_header, is_posting, normal_balance, currency,
                    status, current_balance, created_at, updated_at
             FROM gl_accounts WHERE account_number = ?1",
            params![account_number],
            Self::map_account_row,
        ) {
            Ok(account) => Ok(Some(account)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn update_account(&self, id: Uuid, input: UpdateGlAccount) -> Result<GlAccount> {
        let mut conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;
        let balance: String = tx
            .query_row(
                "SELECT current_balance FROM gl_accounts WHERE id = ?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .map_err(map_db_error)?;
        let balance = parse_decimal_required(balance, 0).map_err(map_db_error)?;
        if input.status.is_some_and(|status| status != AccountStatus::Active) {
            let foreign: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM gl_journal_entry_lines l JOIN gl_journal_entries e ON e.id=l.journal_entry_id WHERE l.account_id=?1 AND e.status IN ('posted','reversed') GROUP BY l.transaction_currency HAVING decimal_sum(l.transaction_debit_amount) != decimal_sum(l.transaction_credit_amount))",[id.to_string()],|r| r.get(0)).map_err(map_db_error)?;
            if !balance.is_zero() || foreign {
                return Err(stateset_core::CommerceError::ValidationError(
                    "Cannot deactivate an account with a balance".into(),
                ));
            }
        }

        let mut updates = Vec::new();
        let mut values: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(name) = input.name {
            updates.push("name = ?");
            values.push(Box::new(name));
        }
        if let Some(description) = input.description {
            updates.push("description = ?");
            values.push(Box::new(description));
        }
        if let Some(parent_id) = input.parent_account_id {
            updates.push("parent_account_id = ?");
            values.push(Box::new(parent_id.to_string()));
        }
        if let Some(status) = input.status {
            updates.push("status = ?");
            values.push(Box::new(status.to_string()));
        }

        let id_str = id.to_string();
        if !updates.is_empty() {
            values.push(Box::new(id_str.clone()));
            let sql = format!("UPDATE gl_accounts SET {} WHERE id = ?", updates.join(", "));
            let params: Vec<&dyn rusqlite::ToSql> =
                values.iter().map(std::convert::AsRef::as_ref).collect();
            let updated = tx.execute(&sql, params.as_slice()).map_err(map_db_error)?;
            if updated != 1 {
                return Err(stateset_core::CommerceError::DatabaseError(format!(
                    "Expected 1 gl_account row updated, affected {updated}"
                )));
            }
        }

        let account = tx
            .query_row(
                "SELECT id, account_number, name, description, account_type, account_sub_type,
                        parent_account_id, is_header, is_posting, normal_balance, currency,
                        status, current_balance, created_at, updated_at
                 FROM gl_accounts WHERE id = ?1",
                params![&id_str],
                Self::map_account_row,
            )
            .map_err(map_db_error)?;

        if !updates.is_empty() {
            super::kernel_outbox::record_outbox_fact(
                &tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "ledger.account_updated.v1",
                    aggregate_type: "gl_account",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "account_id": &id_str,
                        "account_number": &account.account_number,
                        "status": account.status.to_string(),
                        "is_posting": account.is_posting,
                    }),
                },
            )
            .map_err(map_db_error)?;
        }

        tx.commit().map_err(map_db_error)?;
        Ok(account)
    }

    fn list_accounts(&self, filter: GlAccountFilter) -> Result<Vec<GlAccount>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        let mut sql = String::from(
            "SELECT id, account_number, name, description, account_type, account_sub_type,
                    parent_account_id, is_header, is_posting, normal_balance, currency,
                    status, current_balance, created_at, updated_at
             FROM gl_accounts WHERE 1=1",
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(account_type) = filter.account_type {
            sql.push_str(" AND account_type = ?");
            params.push(Box::new(account_type.to_string()));
        }
        if let Some(sub_type) = filter.account_sub_type {
            sql.push_str(" AND account_sub_type = ?");
            params.push(Box::new(sub_type.to_string()));
        }
        if let Some(parent_id) = filter.parent_account_id {
            sql.push_str(" AND parent_account_id = ?");
            params.push(Box::new(parent_id.to_string()));
        }
        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params.push(Box::new(status.to_string()));
        }
        if let Some(is_posting) = filter.is_posting {
            sql.push_str(" AND is_posting = ?");
            params.push(Box::new(i32::from(is_posting)));
        }
        if let Some(is_header) = filter.is_header {
            sql.push_str(" AND is_header = ?");
            params.push(Box::new(i32::from(is_header)));
        }
        if let Some(search) = filter.search {
            sql.push_str(" AND (name LIKE ? OR account_number LIKE ?)");
            let search_term = format!("%{search}%");
            params.push(Box::new(search_term.clone()));
            params.push(Box::new(search_term));
        }

        sql.push_str(" ORDER BY account_number");

        crate::sqlite::append_limit_offset(&mut sql, filter.limit, filter.offset);

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params.iter().map(std::convert::AsRef::as_ref).collect();
        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let rows =
            stmt.query_map(params_refs.as_slice(), Self::map_account_row).map_err(map_db_error)?;

        let mut accounts = Vec::new();
        for row in rows {
            accounts.push(row.map_err(map_db_error)?);
        }
        Ok(accounts)
    }

    fn get_account_hierarchy(&self) -> Result<Vec<GlAccount>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, account_number, name, description, account_type, account_sub_type,
                        parent_account_id, is_header, is_posting, normal_balance, currency,
                        status, current_balance, created_at, updated_at
                 FROM gl_accounts
                 ORDER BY account_number",
            )
            .map_err(map_db_error)?;
        let rows = stmt.query_map([], Self::map_account_row).map_err(map_db_error)?;
        let mut accounts = Vec::new();
        for row in rows {
            accounts.push(row.map_err(map_db_error)?);
        }
        Ok(accounts)
    }

    fn delete_account(&self, id: Uuid) -> Result<()> {
        let id_str = id.to_string();
        with_immediate_transaction(&self.pool, |tx| {
            let existed: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM gl_accounts WHERE id = ?1)",
                params![&id_str],
                |row| row.get(0),
            )?;

            // Check if account has transactions
            let count: i32 = tx.query_row(
                "SELECT COUNT(*) FROM gl_journal_entry_lines WHERE account_id = ?1",
                params![&id_str],
                |row| row.get(0),
            )?;

            if count > 0 {
                return Err(super::bins::smuggle(stateset_core::CommerceError::ValidationError(
                    "Cannot delete account with existing transactions".to_string(),
                )));
            }

            let deleted = tx.execute("DELETE FROM gl_accounts WHERE id = ?1", params![&id_str])?;
            if existed && deleted != 1 {
                return Err(super::bins::smuggle(stateset_core::CommerceError::DatabaseError(
                    format!("Expected 1 gl_account row deleted, affected {deleted}"),
                )));
            }
            if deleted == 1 {
                super::kernel_outbox::record_outbox_fact(
                    tx,
                    crate::kernel_outbox::RecordedFact {
                        event_type: "ledger.account_deleted.v1",
                        aggregate_type: "gl_account",
                        aggregate_id: &id_str,
                        payload: serde_json::json!({
                            "account_id": &id_str,
                        }),
                    },
                )?;
            }

            Ok(())
        })
    }

    fn initialize_chart_of_accounts(&self) -> Result<Vec<GlAccount>> {
        with_immediate_transaction(&self.pool, Self::initialize_chart_tx)
    }

    // ========================================================================
    // GL Periods
    // ========================================================================

    fn create_period(&self, input: CreateGlPeriod) -> Result<GlPeriod> {
        let mut conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;
        let period = Self::create_period_tx(&tx, &input)?;
        tx.commit().map_err(map_db_error)?;
        Ok(period)
    }

    fn get_period(&self, id: Uuid) -> Result<Option<GlPeriod>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        match conn.query_row(
            "SELECT id, period_name, fiscal_year, period_number, start_date, end_date,
                    status, closed_at, closed_by, locked_at, locked_by, created_at, updated_at
             FROM gl_periods WHERE id = ?1",
            params![id.to_string()],
            Self::map_period_row,
        ) {
            Ok(period) => Ok(Some(period)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn get_current_period(&self) -> Result<Option<GlPeriod>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        match conn.query_row(
            "SELECT id, period_name, fiscal_year, period_number, start_date, end_date,
                    status, closed_at, closed_by, locked_at, locked_by, created_at, updated_at
             FROM gl_periods WHERE status = 'open' ORDER BY start_date DESC LIMIT 1",
            [],
            Self::map_period_row,
        ) {
            Ok(period) => Ok(Some(period)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn get_period_for_date(&self, date: NaiveDate) -> Result<Option<GlPeriod>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn.prepare("SELECT id,period_name,fiscal_year,period_number,start_date,end_date,status,closed_at,closed_by,locked_at,locked_by,created_at,updated_at FROM gl_periods WHERE start_date <= ?1 AND end_date >= ?1 ORDER BY start_date,id LIMIT 2").map_err(map_db_error)?;
        let rows = stmt
            .query_map([date.to_string()], Self::map_period_row)
            .map_err(map_db_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_db_error)?;
        if rows.len() > 1 {
            return Err(stateset_core::CommerceError::ValidationError(
                "Overlapping legacy periods require reconciliation".into(),
            ));
        }
        Ok(rows.into_iter().next())
    }

    fn list_periods(&self, filter: GlPeriodFilter) -> Result<Vec<GlPeriod>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        let mut sql = String::from(
            "SELECT id, period_name, fiscal_year, period_number, start_date, end_date,
                    status, closed_at, closed_by, locked_at, locked_by, created_at, updated_at
             FROM gl_periods WHERE 1=1",
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(year) = filter.fiscal_year {
            sql.push_str(" AND fiscal_year = ?");
            params.push(Box::new(year));
        }
        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params.push(Box::new(status.to_string()));
        }

        sql.push_str(" ORDER BY fiscal_year DESC, period_number DESC");

        crate::sqlite::append_limit_offset(&mut sql, filter.limit, filter.offset);

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params.iter().map(std::convert::AsRef::as_ref).collect();
        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let rows =
            stmt.query_map(params_refs.as_slice(), Self::map_period_row).map_err(map_db_error)?;

        let mut periods = Vec::new();
        for row in rows {
            periods.push(row.map_err(map_db_error)?);
        }
        Ok(periods)
    }

    fn open_period(&self, id: Uuid) -> Result<GlPeriod> {
        with_immediate_transaction(&self.pool, |tx| Self::open_period_tx(tx, id))
    }

    fn close_period(&self, id: Uuid, closed_by: &str) -> Result<GlPeriod> {
        with_immediate_transaction(&self.pool, |tx| Self::close_period_tx(tx, id, closed_by))
    }

    fn lock_period(&self, id: Uuid, locked_by: &str) -> Result<GlPeriod> {
        with_immediate_transaction(&self.pool, |tx| Self::lock_period_tx(tx, id, locked_by))
    }

    fn reopen_period(&self, id: Uuid) -> Result<GlPeriod> {
        with_immediate_transaction(&self.pool, |tx| Self::reopen_period_tx(tx, id))
    }

    // ========================================================================
    // Journal Entries
    // ========================================================================

    fn create_journal_entry(&self, input: CreateJournalEntry) -> Result<JournalEntry> {
        self.create_journal_entry_as(input, "system")
    }

    fn create_journal_entry_as(
        &self,
        input: CreateJournalEntry,
        actor: &str,
    ) -> Result<JournalEntry> {
        let mut conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;
        if input.auto_post.unwrap_or(false)
            && input.lines.iter().map(|l| l.debit_amount).sum::<Decimal>()
                == input.lines.iter().map(|l| l.credit_amount).sum::<Decimal>()
        {
            let entry =
                Self::create_posted_entry_with_conn(&tx, &input, actor).map_err(map_db_error)?;
            tx.commit().map_err(map_db_error)?;
            return Ok(entry);
        }

        let entry = Self::create_draft_tx(&tx, &input)?;
        tx.commit().map_err(map_db_error)?;
        if input.auto_post.unwrap_or(false) && entry.is_balanced {
            return self.post_journal_entry(entry.id, actor);
        }
        Ok(entry)
    }

    fn get_journal_entry(&self, id: Uuid) -> Result<Option<JournalEntry>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        let entry = match conn.query_row(
            "SELECT id, entry_number, entry_date, period_id, entry_type, source,
                    source_document_type, source_document_id, description, total_debits,
                    total_credits, is_balanced, status, posted_at, posted_by,
                    reversed_entry_id, reversing_entry_id, created_at, updated_at
             FROM gl_journal_entries WHERE id = ?1",
            params![id.to_string()],
            Self::map_journal_entry_row,
        ) {
            Ok(mut entry) => {
                entry.lines = self.get_journal_entry_lines(id)?;
                entry
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
            Err(e) => return Err(map_db_error(e)),
        };

        Ok(Some(entry))
    }

    fn get_journal_entry_by_number(&self, number: &str) -> Result<Option<JournalEntry>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        let id: String = match conn.query_row(
            "SELECT id FROM gl_journal_entries WHERE entry_number = ?1",
            params![number],
            |row| row.get(0),
        ) {
            Ok(id) => id,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
            Err(e) => return Err(map_db_error(e)),
        };

        let entry_id = parse_uuid(&id, "gl_journal_entry", "id")?;
        self.get_journal_entry(entry_id)
    }

    fn list_journal_entries(&self, filter: JournalEntryFilter) -> Result<Vec<JournalEntry>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        let mut sql = String::from(
            "SELECT id, entry_number, entry_date, period_id, entry_type, source,
                    source_document_type, source_document_id, description, total_debits,
                    total_credits, is_balanced, status, posted_at, posted_by,
                    reversed_entry_id, reversing_entry_id, created_at, updated_at
             FROM gl_journal_entries WHERE 1=1",
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(period_id) = filter.period_id {
            sql.push_str(" AND period_id = ?");
            params.push(Box::new(period_id.to_string()));
        }
        if let Some(entry_type) = filter.entry_type {
            sql.push_str(" AND entry_type = ?");
            params.push(Box::new(entry_type.to_string()));
        }
        if let Some(source) = filter.source {
            sql.push_str(" AND source = ?");
            params.push(Box::new(source.to_string()));
        }
        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params.push(Box::new(status.to_string()));
        }
        if let Some(from_date) = filter.from_date {
            sql.push_str(" AND entry_date >= ?");
            params.push(Box::new(from_date.to_string()));
        }
        if let Some(to_date) = filter.to_date {
            sql.push_str(" AND entry_date <= ?");
            params.push(Box::new(to_date.to_string()));
        }
        if let Some(doc_type) = filter.source_document_type {
            sql.push_str(" AND source_document_type = ?");
            params.push(Box::new(doc_type));
        }
        if let Some(doc_id) = filter.source_document_id {
            sql.push_str(" AND source_document_id = ?");
            params.push(Box::new(doc_id.to_string()));
        }
        // `account_id` selects entries with a line posting to that account. Postgres
        // joins `gl_journal_entry_lines` with `SELECT DISTINCT`; the `id IN (…)`
        // subquery is the equivalent here and cannot produce duplicate rows.
        if let Some(account_id) = filter.account_id {
            sql.push_str(
                " AND id IN (SELECT journal_entry_id FROM gl_journal_entry_lines \
                 WHERE account_id = ?)",
            );
            params.push(Box::new(account_id.to_string()));
        }
        // Free-text search over entry number / description (Postgres uses `ILIKE`;
        // SQLite `LIKE` is case-insensitive for ASCII).
        if let Some(search) = filter.search {
            sql.push_str(" AND (entry_number LIKE ? OR description LIKE ?)");
            let term = format!("%{search}%");
            params.push(Box::new(term.clone()));
            params.push(Box::new(term));
        }

        sql.push_str(" ORDER BY entry_date DESC, entry_number DESC");

        crate::sqlite::append_limit_offset(&mut sql, filter.limit, filter.offset);

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params.iter().map(std::convert::AsRef::as_ref).collect();
        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let rows = stmt
            .query_map(params_refs.as_slice(), Self::map_journal_entry_row)
            .map_err(map_db_error)?;

        let mut entries = Vec::new();
        for row in rows {
            let mut entry = row.map_err(map_db_error)?;
            entry.lines = self.get_journal_entry_lines(entry.id)?;
            entries.push(entry);
        }
        Ok(entries)
    }

    fn post_journal_entry(&self, id: Uuid, posted_by: &str) -> Result<JournalEntry> {
        let now = Utc::now();

        with_immediate_transaction(&self.pool, |tx| {
            // Re-read inside the write transaction so a concurrent poster
            // cannot pass validation against stale state.
            let entry = Self::load_journal_entry_with_conn(tx, id)?;

            // Reports which condition failed: `commerce.ledger.entry_unbalanced`
            // / `commerce.ledger.line_not_single_sided` are typed; "not a
            // draft" and "no lines" keep the historical untyped message.
            if let Err(e) = entry.ensure_postable() {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(e)));
            }

            crate::ledger_fx::validate_recorded_entry(&entry, super::ledger_fx::base_currency(tx)?)
                .map_err(super::bins::smuggle)?;
            super::ledger_source::validate(
                tx,
                entry.source_document_type.as_deref(),
                entry.source_document_id,
            )?;
            Self::ensure_period_open_with_conn(tx, entry.period_id, "post")?;

            for line in &entry.lines {
                Self::update_account_balance_with_conn(
                    tx,
                    line.account_id,
                    line.debit_amount,
                    line.credit_amount,
                )
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            }

            // Guard on status so the balance updates above can only commit
            // together with exactly one draft -> posted transition.
            let rows_affected = tx.execute(
                "UPDATE gl_journal_entries SET status = 'posted', posted_at = ?1, posted_by = ?2
                 WHERE id = ?3 AND status = 'draft'",
                params![now.to_rfc3339(), posted_by, id.to_string()],
            )?;
            if rows_affected == 0 {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    stateset_core::CommerceError::Conflict(
                        "Journal entry was modified concurrently".to_string(),
                    ),
                )));
            }

            super::ledger_source::link(
                tx,
                entry.source_document_type.as_deref(),
                entry.source_document_id,
                id,
            )?;
            append_kernel_event_tx(
                tx,
                &KernelOutboxEvent::domain(
                    "ledger.journal_entry_posted.v1",
                    "journal_entry",
                    id.to_string(),
                    serde_json::json!({
                        "journal_entry_id": id.to_string(),
                        "entry_number": entry.entry_number,
                        "source": entry.source.to_string(),
                        "total_debits": entry.total_debits.to_string(),
                        "total_credits": entry.total_credits.to_string(),
                        "line_count": entry.lines.len(),
                        "posted_by": posted_by,
                        "status": JournalEntryStatus::Posted.to_string(),
                    }),
                    None,
                ),
            )?;

            Ok(())
        })?;

        self.get_journal_entry(id)?.ok_or(stateset_core::CommerceError::NotFound)
    }

    fn void_journal_entry(&self, id: Uuid) -> Result<JournalEntry> {
        with_immediate_transaction(&self.pool, |tx| Self::void_entry_tx(tx, id))
    }

    fn reverse_journal_entry(&self, id: Uuid, reversal_date: NaiveDate) -> Result<JournalEntry> {
        with_immediate_transaction(&self.pool, |tx| {
            super::ledger_reversal::reverse(tx, id, reversal_date, "system", false)
        })
    }

    fn get_journal_entry_lines(&self, journal_entry_id: Uuid) -> Result<Vec<JournalEntryLine>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        let mut stmt = conn
            .prepare(
                "SELECT id, journal_entry_id, line_number, account_id, account_number,
                    account_name, description, debit_amount, credit_amount, currency,
                    reference_type, reference_id, created_at, transaction_currency, transaction_debit_amount, transaction_credit_amount, exchange_rate
             FROM gl_journal_entry_lines WHERE journal_entry_id = ?1 ORDER BY line_number",
            )
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map(params![journal_entry_id.to_string()], Self::map_journal_entry_line_row)
            .map_err(map_db_error)?;

        let mut lines = Vec::new();
        for row in rows {
            lines.push(row.map_err(map_db_error)?);
        }
        Ok(lines)
    }

    // ========================================================================
    // Auto-posting
    // ========================================================================

    fn get_auto_posting_config(&self) -> Result<Option<AutoPostingConfig>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        match conn.query_row(
            "SELECT id, config_name, cash_account_id, accounts_receivable_account_id,
                    inventory_account_id, accounts_payable_account_id, unearned_revenue_account_id,
                    sales_revenue_account_id, shipping_revenue_account_id, cogs_account_id,
                    bad_debt_expense_account_id, fx_gain_loss_account_id, auto_post_depreciation,
                    auto_post_revenue_recognition, is_active, created_at, updated_at, sales_tax_payable_account_id, goods_received_not_invoiced_account_id, inventory_adjustment_account_id, work_in_progress_account_id
             FROM gl_auto_posting_config WHERE is_active = 1 LIMIT 1",
            [],
            Self::map_auto_posting_config_row,
        ) {
            Ok(config) => Ok(Some(config)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn set_auto_posting_config(&self, input: CreateAutoPostingConfig) -> Result<AutoPostingConfig> {
        with_immediate_transaction(&self.pool, |tx| Self::set_auto_posting_config_tx(tx, &input))
    }

    fn auto_post_invoice(&self, invoice_id: InvoiceId) -> Result<JournalEntry> {
        with_immediate_transaction(&self.pool, |tx| Self::auto_post_invoice_tx(tx, invoice_id))
    }

    fn auto_post_payment_received(&self, payment_id: Uuid) -> Result<JournalEntry> {
        with_immediate_transaction(&self.pool, |tx| {
            super::ledger_source::validate(tx, Some("payment"), Some(payment_id))?;
            if let Some(existing) =
                Self::existing_entry_for_source_with_conn(tx, "payment", payment_id)?
            {
                return crate::rules::general_ledger::ensure_auto_post_reusable(existing)
                    .map_err(super::bins::smuggle);
            }
            let config = Self::require_auto_posting_config_with_conn(tx)?;
            // The payment date is `paid_at` (nullable) falling back to
            // `created_at`, stored as full RFC3339 timestamps.
            let (amount_str, payment_date): (String, String) = tx.query_row(
                "SELECT amount, COALESCE(paid_at, created_at) FROM payments WHERE id = ?1",
                params![payment_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let amount = parse_decimal_required(amount_str, 0)?;
            let entry_date = parse_rfc3339_date_with_conn(&payment_date, "payment date")?;
            Self::create_posted_entry_with_conn(
                tx,
                &stateset_core::CreateJournalEntry {
                    entry_date,
                    entry_type: Some(JournalEntryType::Standard),
                    description: format!("Payment {payment_id}"),
                    lines: vec![
                        stateset_core::CreateJournalEntryLine::debit(
                            config.cash_account_id,
                            amount,
                            Some("Cash".to_string()),
                        ),
                        stateset_core::CreateJournalEntryLine::credit(
                            config.accounts_receivable_account_id,
                            amount,
                            Some("Accounts Receivable".to_string()),
                        ),
                    ],
                    source_document_type: Some("payment".to_string()),
                    source_document_id: Some(payment_id),
                    auto_post: Some(true),
                    fx: None,
                },
                "system",
            )
        })
    }

    fn auto_post_bill(&self, bill_id: Uuid) -> Result<JournalEntry> {
        with_immediate_transaction(&self.pool, |tx| Self::auto_post_bill_tx(tx, bill_id))
    }

    fn auto_post_bill_payment(&self, payment_id: Uuid) -> Result<JournalEntry> {
        with_immediate_transaction(&self.pool, |tx| Self::auto_post_bill_payment_tx(tx, payment_id))
    }

    fn auto_post_inventory_cost(&self, cost_transaction_id: Uuid) -> Result<Option<JournalEntry>> {
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(existing) = Self::existing_entry_for_source_with_conn(
                tx,
                "cost_transaction",
                cost_transaction_id,
            )? {
                return crate::rules::general_ledger::ensure_auto_post_reusable(existing)
                    .map(Some)
                    .map_err(super::bins::smuggle);
            }
            let config = Self::require_auto_posting_config_with_conn(tx)?;
            // The date column is `created_at`, a full RFC3339 timestamp
            // reduced to its date.
            let (cost_str, created_at, transaction_type): (String, String, String) = tx.query_row(
                "SELECT total_cost, created_at, transaction_type FROM cost_transactions WHERE id = ?1",
                params![cost_transaction_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            let cost = parse_decimal_required(cost_str, 0)?;
            let entry_date = parse_rfc3339_date_with_conn(&created_at, "created_at")?;
            let event = tx.query_row("SELECT kind, carrying_cost, actual_cost FROM stock_cost_events WHERE movement_id = ?1", rusqlite::params![(cost_transaction_id).to_string()], |r| Ok((r.get::<_, String>(0)?, super::parse_decimal_row(&r.get::<_, String>(1)?, "stock", "quantity")?, super::parse_decimal_row(&r.get::<_, String>(2)?, "stock", "quantity")?))).optional()?;
            let lines = if let Some((kind, carrying, actual)) = event {
                crate::ledger_posting::stock_lines(&config, &kind, carrying, actual)
                    .map_err(super::bins::smuggle)?
            } else {
                crate::ledger_posting::inventory_lines(&config, &transaction_type, cost)
                    .map_err(super::bins::smuggle)?
                    .unwrap_or_default()
            };
            if lines.is_empty() {
                return Ok(None);
            }
            Self::create_posted_entry_with_conn(
                tx,
                &stateset_core::CreateJournalEntry {
                    entry_date,
                    entry_type: Some(JournalEntryType::Standard),
                    description: format!("Inventory Cost {cost_transaction_id}"),
                    lines,
                    source_document_type: Some("cost_transaction".to_string()),
                    source_document_id: Some(cost_transaction_id),
                    auto_post: Some(true),
                    fx: None,
                },
                "system",
            )
            .map(Some)
        })
    }

    fn auto_post_credit_memo(&self, id: Uuid) -> Result<JournalEntry> {
        with_immediate_transaction(&self.pool, |tx| super::ledger_credit::post(tx, id))
    }

    fn auto_post_write_off(&self, write_off_id: Uuid) -> Result<JournalEntry> {
        with_immediate_transaction(&self.pool, |tx| Self::auto_post_write_off_tx(tx, write_off_id))
    }

    // ========================================================================
    // Financial Reports
    // ========================================================================

    fn get_trial_balance(&self, as_of_date: NaiveDate) -> Result<TrialBalance> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;
        super::ledger_fx::require_reconciled(&conn, as_of_date).map_err(map_db_error)?;

        // Balances are derived from journal lines dated on or before the
        // requested date (posted and reversed entries carry balance effect;
        // draft and voided do not), so the report honors `as_of_date` instead
        // of echoing the live running balance.
        let mut stmt = conn
            .prepare(
                "SELECT a.id, a.account_number, a.name, a.account_type, a.normal_balance,
                    decimal_sum(t.debit_amount) AS debits,
                    decimal_sum(t.credit_amount) AS credits
             FROM gl_accounts a
             LEFT JOIN (
                 SELECT l.account_id, l.debit_amount, l.credit_amount
                 FROM gl_journal_entry_lines l
                 JOIN gl_journal_entries je ON l.journal_entry_id = je.id
                 WHERE je.status IN ('posted', 'reversed') AND je.entry_date <= ?1
             ) t ON t.account_id = a.id
             WHERE a.is_posting = 1
             GROUP BY a.id
             ORDER BY a.account_number",
            )
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map(params![as_of_date.to_string()], |row| {
                let debits = parse_decimal_required(row.get::<_, String>(5)?, 5)?;
                let credits = parse_decimal_required(row.get::<_, String>(6)?, 6)?;
                let normal_balance: BalanceSide = parse_required(row.get::<_, String>(4)?, 4)?;
                let balance = match normal_balance {
                    BalanceSide::Credit => credits - debits,
                    _ => debits - credits,
                };

                let (debit_balance, credit_balance) = match normal_balance {
                    BalanceSide::Debit => (balance, Decimal::ZERO),
                    BalanceSide::Credit => (Decimal::ZERO, balance),
                    _ => (balance, Decimal::ZERO),
                };

                Ok(TrialBalanceLine {
                    account_id: parse_required(row.get::<_, String>(0)?, 0)?,
                    account_number: row.get(1)?,
                    account_name: row.get(2)?,
                    account_type: parse_required(row.get::<_, String>(3)?, 3)?,
                    debit_balance,
                    credit_balance,
                })
            })
            .map_err(map_db_error)?;

        let mut lines = Vec::new();
        let mut total_debits = Decimal::ZERO;
        let mut total_credits = Decimal::ZERO;

        for row in rows {
            let line = row.map_err(map_db_error)?;
            total_debits += line.debit_balance;
            total_credits += line.credit_balance;
            lines.push(line);
        }

        Ok(TrialBalance {
            as_of_date,
            period_id: None,
            total_debits,
            total_credits,
            is_balanced: total_debits == total_credits,
            lines,
        })
    }

    fn get_balance_sheet(&self, as_of_date: NaiveDate) -> Result<BalanceSheet> {
        let mut conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;
        let tx = conn.transaction().map_err(map_db_error)?;
        let report = (|| -> rusqlite::Result<BalanceSheet> {
            super::ledger_fx::require_reconciled(&tx, as_of_date)?;
            let date = as_of_date.to_string();
            let year_start = tx.query_row("SELECT CAST(MIN(start_date) AS TEXT) FROM gl_periods WHERE fiscal_year IN (SELECT fiscal_year FROM gl_periods WHERE start_date <= ?1 AND end_date >= ?1)", rusqlite::params![&date], |r| r.get::<_, Option<String>>(0))?.unwrap_or_else(|| format!("{}-01-01", chrono::Datelike::year(&as_of_date)));
            let rows = {
                let mut stmt = tx.prepare("SELECT a.id, a.account_number, a.name, a.account_type, a.account_sub_type,\n decimal_sum(t.debit_amount), decimal_sum(t.credit_amount),\n decimal_sum(CASE WHEN t.entry_date >= ?2 THEN t.debit_amount ELSE '0' END),\n decimal_sum(CASE WHEN t.entry_date >= ?2 THEN t.credit_amount ELSE '0' END)\n FROM gl_accounts a LEFT JOIN (SELECT l.account_id, l.debit_amount, l.credit_amount, je.entry_date\n FROM gl_journal_entry_lines l JOIN gl_journal_entries je ON je.id=l.journal_entry_id\n WHERE je.status IN ('posted','reversed') AND je.entry_date <= ?1) t ON t.account_id=a.id\n WHERE a.is_posting = 1 GROUP BY a.id ORDER BY a.account_number")?;
                let rows = stmt.query_map(rusqlite::params![&date, &year_start], |r| {
                    Ok((
                        super::parse_uuid_row(&r.get::<_, String>(0)?, "stock", "id")?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        super::parse_decimal_row(&r.get::<_, String>(5)?, "stock", "quantity")?,
                        super::parse_decimal_row(&r.get::<_, String>(6)?, "stock", "quantity")?,
                        super::parse_decimal_row(&r.get::<_, String>(7)?, "stock", "quantity")?,
                        super::parse_decimal_row(&r.get::<_, String>(8)?, "stock", "quantity")?,
                    ))
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            crate::ledger_reports::balance_sheet(as_of_date, rows).map_err(super::bins::smuggle)
        })();
        let report = report.map_err(map_db_error)?;
        tx.commit().map_err(map_db_error)?;
        Ok(report)
    }

    fn get_income_statement(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<IncomeStatement> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;
        Self::income_statement_on(&conn, start_date, end_date)
    }

    fn get_account_balance(
        &self,
        account_id: Uuid,
        as_of_date: Option<NaiveDate>,
    ) -> Result<Option<Decimal>> {
        let Some(account) = self.get_account(account_id)? else {
            return Ok(None);
        };
        // Without a date the live running balance answers; with one, derive
        // from journal lines dated on or before it (posted and reversed
        // entries carry balance effect; draft and voided do not).
        let Some(as_of) = as_of_date else {
            return Ok(Some(account.current_balance));
        };
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;
        let (debits, credits): (String, String) = conn
            .query_row(
                "SELECT decimal_sum(l.debit_amount), decimal_sum(l.credit_amount)
                 FROM gl_journal_entry_lines l
                 JOIN gl_journal_entries je ON l.journal_entry_id = je.id
                 WHERE l.account_id = ?1
                   AND je.status IN ('posted', 'reversed') AND je.entry_date <= ?2",
                params![account_id.to_string(), as_of.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(map_db_error)?;
        let debits = parse_decimal_required(debits, 0).map_err(map_db_error)?;
        let credits = parse_decimal_required(credits, 1).map_err(map_db_error)?;
        let balance = match account.normal_balance {
            BalanceSide::Credit => credits - debits,
            _ => debits - credits,
        };
        Ok(Some(balance))
    }

    fn get_account_transactions(
        &self,
        account_id: Uuid,
        filter: JournalEntryFilter,
    ) -> Result<Vec<JournalEntryLine>> {
        let conn = self
            .pool
            .get()
            .map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))?;

        let mut sql = String::from(
            "SELECT l.id, l.journal_entry_id, l.line_number, l.account_id, l.account_number,
                    l.account_name, l.description, l.debit_amount, l.credit_amount, l.currency,
                    l.reference_type, l.reference_id, l.created_at, l.transaction_currency, l.transaction_debit_amount, l.transaction_credit_amount, l.exchange_rate
             FROM gl_journal_entry_lines l
             JOIN gl_journal_entries je ON l.journal_entry_id = je.id
             WHERE l.account_id = ?1",
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(account_id.to_string())];

        // The entry-level filters mean what they mean in `list_journal_entries`.
        // `filter.account_id` is not read: the account is this method's own
        // argument.
        if let Some(period_id) = filter.period_id {
            sql.push_str(" AND je.period_id = ?");
            params.push(Box::new(period_id.to_string()));
        }
        if let Some(entry_type) = filter.entry_type {
            sql.push_str(" AND je.entry_type = ?");
            params.push(Box::new(entry_type.to_string()));
        }
        if let Some(source) = filter.source {
            sql.push_str(" AND je.source = ?");
            params.push(Box::new(source.to_string()));
        }
        if let Some(status) = filter.status {
            sql.push_str(" AND je.status = ?");
            params.push(Box::new(status.to_string()));
        }
        if let Some(from_date) = filter.from_date {
            sql.push_str(" AND je.entry_date >= ?");
            params.push(Box::new(from_date.to_string()));
        }
        if let Some(to_date) = filter.to_date {
            sql.push_str(" AND je.entry_date <= ?");
            params.push(Box::new(to_date.to_string()));
        }
        if let Some(doc_type) = filter.source_document_type {
            sql.push_str(" AND je.source_document_type = ?");
            params.push(Box::new(doc_type));
        }
        if let Some(doc_id) = filter.source_document_id {
            sql.push_str(" AND je.source_document_id = ?");
            params.push(Box::new(doc_id.to_string()));
        }
        if let Some(search) = filter.search {
            sql.push_str(" AND (je.entry_number LIKE ? OR je.description LIKE ?)");
            let term = format!("%{search}%");
            params.push(Box::new(term.clone()));
            params.push(Box::new(term));
        }

        // Newest entry first, an entry's lines together and in line order, so
        // a page boundary never falls differently between two calls.
        sql.push_str(" ORDER BY je.entry_date DESC, je.entry_number DESC, l.line_number, l.id");
        crate::sqlite::append_uncapped_limit_offset(&mut sql, filter.limit, filter.offset);

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params.iter().map(std::convert::AsRef::as_ref).collect();
        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let rows = stmt
            .query_map(params_refs.as_slice(), Self::map_journal_entry_line_row)
            .map_err(map_db_error)?;

        let mut lines = Vec::new();
        for row in rows {
            lines.push(row.map_err(map_db_error)?);
        }
        Ok(lines)
    }

    fn run_period_close(&self, period_id: Uuid, closed_by: &str) -> Result<JournalEntry> {
        with_immediate_transaction(&self.pool, |tx| {
            super::ledger_close::close(tx, period_id, closed_by)
        })
    }

    fn reclose_period(&self, period_id: Uuid, closed_by: &str) -> Result<JournalEntry> {
        with_immediate_transaction(&self.pool, |tx| {
            super::ledger_close::reclose(tx, period_id, closed_by)
        })
    }

    fn close_month(
        &self,
        period_id: Uuid,
        options: stateset_core::CloseMonthOptions,
    ) -> Result<stateset_core::CloseMonthReport> {
        let actor = options.closed_by.as_deref().unwrap_or("system");
        let cmd = stateset_core::CloseAccountingMonth {
            period_id,
            dry_run: options.dry_run,
            skip_depreciation: options.skip_depreciation,
            skip_revenue_recognition: options.skip_revenue_recognition,
            skip_fx_revaluation: options.skip_fx_revaluation,
            skip_period_close: options.skip_period_close,
            fail_on_warnings: options.fail_on_warnings,
        };
        with_immediate_transaction(&self.pool, |tx| {
            super::month_close::run_tx(tx, &cmd, actor).map_err(super::bins::smuggle)
        })
    }

    // ========================================================================
    // FX Revaluation
    // ========================================================================

    fn preview_revaluation(
        &self,
        as_of_date: NaiveDate,
        base_currency: Option<Currency>,
    ) -> Result<RevaluationResult> {
        with_immediate_transaction(&self.pool, |tx| {
            super::ledger_fx::revalue(tx, as_of_date, base_currency, true)
        })
    }

    fn revalue(
        &self,
        as_of_date: NaiveDate,
        base_currency: Option<Currency>,
    ) -> Result<RevaluationResult> {
        with_immediate_transaction(&self.pool, |tx| {
            super::ledger_fx::revalue(tx, as_of_date, base_currency, false)
        })
    }

    // ========================================================================
    // Batch Operations
    // ========================================================================

    fn create_accounts_batch(
        &self,
        inputs: Vec<CreateGlAccount>,
    ) -> Result<BatchResult<GlAccount>> {
        let mut result = BatchResult::new();

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_account(input) {
                Ok(account) => result.record_success(account),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    fn get_accounts_batch(&self, ids: Vec<Uuid>) -> Result<Vec<GlAccount>> {
        let mut accounts = Vec::new();
        for id in ids {
            if let Some(account) = self.get_account(id)? {
                accounts.push(account);
            }
        }
        Ok(accounts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteDatabase;
    use chrono::NaiveDate;
    use rust_decimal_macros::dec;
    use stateset_core::{
        AccountType, CommerceError, CreateGlAccount, CreateGlPeriod, CreateJournalEntry,
        CreateJournalEntryLine, GeneralLedgerRepository, GlAccountFilter, GlPeriodFilter,
        JournalEntryFilter, JournalEntryStatus,
    };

    fn fresh_repo() -> SqliteGeneralLedgerRepository {
        SqliteDatabase::in_memory().expect("in-memory").general_ledger()
    }

    fn make_account(repo: &SqliteGeneralLedgerRepository, num: &str, ty: AccountType) -> GlAccount {
        repo.create_account(CreateGlAccount {
            account_number: num.into(),
            name: format!("Account {num}"),
            description: None,
            account_type: ty,
            account_sub_type: None,
            parent_account_id: None,
            is_header: Some(false),
            is_posting: Some(true),
            currency: None,
        })
        .expect("create account")
    }

    fn fy_period(repo: &SqliteGeneralLedgerRepository) -> GlPeriod {
        let p = repo
            .create_period(CreateGlPeriod {
                period_name: "FY2026-01".into(),
                fiscal_year: 2026,
                period_number: 1,
                start_date: NaiveDate::from_ymd_opt(2026, 1, 1).expect("date"),
                end_date: NaiveDate::from_ymd_opt(2026, 1, 31).expect("date"),
            })
            .expect("create period");
        repo.open_period(p.id).expect("open period")
    }

    #[test]
    fn rejects_overlapping_periods_and_preserves_closed_lookup() {
        let repo = fresh_repo();
        let first = fy_period(&repo);
        repo.close_period(first.id, "tester").unwrap();
        assert!(
            repo.create_period(CreateGlPeriod {
                period_name: "overlap".into(),
                fiscal_year: 2026,
                period_number: 99,
                start_date: first.start_date,
                end_date: first.end_date
            })
            .is_err()
        );
        assert_eq!(
            repo.get_period_for_date(first.start_date).unwrap().unwrap().status,
            PeriodStatus::Closed
        );
    }

    #[test]
    fn create_account_persists_and_round_trips() {
        let repo = fresh_repo();
        let acct = make_account(&repo, "1000", AccountType::Asset);
        assert_eq!(acct.account_number, "1000");
        let by_id = repo.get_account(acct.id).expect("ok").expect("found");
        assert_eq!(by_id.account_number, "1000");
        let by_num = repo.get_account_by_number("1000").expect("ok").expect("found");
        assert_eq!(by_num.id, acct.id);
        assert!(repo.get_account_by_number("missing").expect("ok").is_none());
    }

    #[test]
    fn list_accounts_filters_by_type() {
        let repo = fresh_repo();
        make_account(&repo, "1000", AccountType::Asset);
        make_account(&repo, "1100", AccountType::Asset);
        make_account(&repo, "2000", AccountType::Liability);

        let assets = repo
            .list_accounts(GlAccountFilter {
                account_type: Some(AccountType::Asset),
                ..Default::default()
            })
            .expect("list");
        assert_eq!(assets.len(), 2);
        assert!(assets.iter().all(|a| a.account_type == AccountType::Asset));
    }

    #[test]
    fn create_period_round_trips() {
        let repo = fresh_repo();
        let period = fy_period(&repo);
        let by_id = repo.get_period(period.id).expect("ok").expect("found");
        assert_eq!(by_id.period_name, "FY2026-01");

        let for_date = repo
            .get_period_for_date(NaiveDate::from_ymd_opt(2026, 1, 15).expect("date"))
            .expect("ok")
            .expect("found");
        assert_eq!(for_date.id, period.id);

        let listed = repo
            .list_periods(GlPeriodFilter { fiscal_year: Some(2026), ..Default::default() })
            .expect("list");
        assert_eq!(listed.len(), 1);
    }

    #[test]
    fn create_journal_entry_starts_in_draft() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);

        let entry = repo
            .create_journal_entry(CreateJournalEntry {
                entry_date: NaiveDate::from_ymd_opt(2026, 1, 10).expect("date"),
                entry_type: None,
                description: "Sale".into(),
                lines: vec![
                    CreateJournalEntryLine::debit(cash.id, dec!(100), None),
                    CreateJournalEntryLine::credit(revenue.id, dec!(100), None),
                ],
                source_document_type: None,
                source_document_id: None,
                auto_post: Some(false),
                fx: None,
            })
            .expect("create");

        assert_eq!(entry.status, JournalEntryStatus::Draft);
        assert!(entry.is_balanced);
        assert_eq!(entry.total_debits, dec!(100));
        assert_eq!(entry.total_credits, dec!(100));
    }

    #[test]
    fn create_journal_entry_rejects_mixed_debit_credit_line() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);

        let err = repo
            .create_journal_entry(CreateJournalEntry {
                entry_date: NaiveDate::from_ymd_opt(2026, 1, 10).expect("date"),
                entry_type: None,
                description: "Bad line".into(),
                lines: vec![CreateJournalEntryLine {
                    account_id: cash.id,
                    description: None,
                    debit_amount: dec!(50),
                    credit_amount: dec!(50),
                    reference_type: None,
                    reference_id: None,
                }],
                source_document_type: None,
                source_document_id: Some(revenue.id),
                auto_post: None,
                fx: None,
            })
            .expect_err("err");
        assert!(
            matches!(err, CommerceError::JournalLineNotSingleSided { line_number: 1, .. }),
            "got {err:?}"
        );
        assert_eq!(err.invariant_code(), Some("commerce.ledger.line_not_single_sided"));
    }

    #[test]
    fn post_journal_entry_rejects_unbalanced_entry_and_writes_nothing() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);

        // Single-sided lines, but debits != credits: allowed as a draft,
        // refused at posting time.
        let entry = repo
            .create_journal_entry(CreateJournalEntry {
                entry_date: NaiveDate::from_ymd_opt(2026, 1, 10).expect("date"),
                entry_type: None,
                description: "Unbalanced".into(),
                lines: vec![
                    CreateJournalEntryLine::debit(cash.id, dec!(100), None),
                    CreateJournalEntryLine::credit(revenue.id, dec!(50), None),
                ],
                source_document_type: None,
                source_document_id: None,
                auto_post: None,
                fx: None,
            })
            .expect("create draft");
        assert!(!entry.is_balanced);

        let err = repo.post_journal_entry(entry.id, "tester").expect_err("must not post");
        assert!(
            matches!(
                &err,
                CommerceError::JournalEntryUnbalanced { entry_id, total_debits, total_credits }
                    if *entry_id == entry.id && total_debits == "100" && total_credits == "50"
            ),
            "got {err:?}"
        );
        assert_eq!(err.invariant_code(), Some("commerce.ledger.entry_unbalanced"));

        // Nothing was written: the entry is still a draft and no account
        // balance moved.
        let reloaded = repo.get_journal_entry(entry.id).expect("ok").expect("found");
        assert_eq!(reloaded.status, JournalEntryStatus::Draft);
        assert!(reloaded.posted_at.is_none());
        assert_eq!(account_balance(&repo, cash.id), dec!(0));
        assert_eq!(account_balance(&repo, revenue.id), dec!(0));
    }

    #[test]
    fn create_journal_entry_without_period_returns_validation_error() {
        let repo = fresh_repo();
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);

        let err = repo
            .create_journal_entry(CreateJournalEntry {
                entry_date: NaiveDate::from_ymd_opt(2099, 1, 1).expect("date"),
                entry_type: None,
                description: "no period".into(),
                lines: vec![
                    CreateJournalEntryLine::debit(cash.id, dec!(1), None),
                    CreateJournalEntryLine::credit(revenue.id, dec!(1), None),
                ],
                source_document_type: None,
                source_document_id: None,
                auto_post: None,
                fx: None,
            })
            .expect_err("err");
        assert!(matches!(err, CommerceError::ValidationError(_)));
    }

    #[test]
    fn post_journal_entry_marks_posted() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);

        let entry = repo
            .create_journal_entry(CreateJournalEntry {
                entry_date: NaiveDate::from_ymd_opt(2026, 1, 10).expect("date"),
                entry_type: None,
                description: "Sale".into(),
                lines: vec![
                    CreateJournalEntryLine::debit(cash.id, dec!(50), None),
                    CreateJournalEntryLine::credit(revenue.id, dec!(50), None),
                ],
                source_document_type: None,
                source_document_id: None,
                auto_post: Some(false),
                fx: None,
            })
            .expect("create");

        let posted = repo.post_journal_entry(entry.id, "tester").expect("post");
        assert_eq!(posted.status, JournalEntryStatus::Posted);

        let conn = repo.pool.get().expect("connection");
        let payload: String = conn
            .query_row(
                "SELECT payload FROM kernel_outbox WHERE aggregate_id = ? AND event_type = ?",
                params![entry.id.to_string(), "ledger.journal_entry_posted.v1"],
                |row| row.get(0),
            )
            .expect("posting event");
        let payload: serde_json::Value = serde_json::from_str(&payload).expect("valid payload");
        assert_eq!(payload["total_debits"], "50");
        assert_eq!(payload["total_credits"], "50");
        assert_eq!(payload["posted_by"], "tester");
    }

    #[test]
    fn list_journal_entries_filters_by_status() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);

        let draft = repo
            .create_journal_entry(CreateJournalEntry {
                entry_date: NaiveDate::from_ymd_opt(2026, 1, 5).expect("date"),
                entry_type: None,
                description: "Draft entry".into(),
                lines: vec![
                    CreateJournalEntryLine::debit(cash.id, dec!(10), None),
                    CreateJournalEntryLine::credit(revenue.id, dec!(10), None),
                ],
                source_document_type: None,
                source_document_id: None,
                auto_post: Some(false),
                fx: None,
            })
            .expect("draft");

        let to_post = repo
            .create_journal_entry(CreateJournalEntry {
                entry_date: NaiveDate::from_ymd_opt(2026, 1, 6).expect("date"),
                entry_type: None,
                description: "Posted entry".into(),
                lines: vec![
                    CreateJournalEntryLine::debit(cash.id, dec!(20), None),
                    CreateJournalEntryLine::credit(revenue.id, dec!(20), None),
                ],
                source_document_type: None,
                source_document_id: None,
                auto_post: Some(false),
                fx: None,
            })
            .expect("post");
        repo.post_journal_entry(to_post.id, "tester").expect("post");

        let drafts = repo
            .list_journal_entries(JournalEntryFilter {
                status: Some(JournalEntryStatus::Draft),
                ..Default::default()
            })
            .expect("list");
        let posted = repo
            .list_journal_entries(JournalEntryFilter {
                status: Some(JournalEntryStatus::Posted),
                ..Default::default()
            })
            .expect("list");

        assert!(drafts.iter().any(|e| e.id == draft.id));
        assert!(posted.iter().any(|e| e.id == to_post.id));
    }

    #[test]
    fn close_period_changes_status() {
        let repo = fresh_repo();
        let period = fy_period(&repo); // already open
        assert_eq!(period.status, stateset_core::PeriodStatus::Open);
        let closed = repo.close_period(period.id, "tester").expect("close");
        assert_eq!(closed.status, stateset_core::PeriodStatus::Closed);
    }

    #[test]
    fn open_period_transitions_future_to_open() {
        let repo = fresh_repo();
        let raw = repo
            .create_period(CreateGlPeriod {
                period_name: "FY2026-02".into(),
                fiscal_year: 2026,
                period_number: 2,
                start_date: NaiveDate::from_ymd_opt(2026, 2, 1).expect("date"),
                end_date: NaiveDate::from_ymd_opt(2026, 2, 28).expect("date"),
            })
            .expect("create period");
        assert_eq!(raw.status, stateset_core::PeriodStatus::Future);
        let opened = repo.open_period(raw.id).expect("open");
        assert_eq!(opened.status, stateset_core::PeriodStatus::Open);
    }

    #[test]
    fn create_journal_entry_in_future_period_returns_error() {
        let repo = fresh_repo();
        repo.create_period(CreateGlPeriod {
            period_name: "FY2026-01".into(),
            fiscal_year: 2026,
            period_number: 1,
            start_date: NaiveDate::from_ymd_opt(2026, 1, 1).expect("date"),
            end_date: NaiveDate::from_ymd_opt(2026, 1, 31).expect("date"),
        })
        .expect("create period");
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);

        let err = repo
            .create_journal_entry(CreateJournalEntry {
                entry_date: NaiveDate::from_ymd_opt(2026, 1, 5).expect("date"),
                entry_type: None,
                description: "won't post".into(),
                lines: vec![
                    CreateJournalEntryLine::debit(cash.id, dec!(1), None),
                    CreateJournalEntryLine::credit(revenue.id, dec!(1), None),
                ],
                source_document_type: None,
                source_document_id: None,
                auto_post: None,
                fx: None,
            })
            .expect_err("err");
        assert!(matches!(err, CommerceError::ValidationError(_)));
    }

    fn make_balanced_entry(
        repo: &SqliteGeneralLedgerRepository,
        debit_account: &GlAccount,
        credit_account: &GlAccount,
        amount: rust_decimal::Decimal,
    ) -> JournalEntry {
        repo.create_journal_entry(CreateJournalEntry {
            entry_date: NaiveDate::from_ymd_opt(2026, 1, 10).expect("date"),
            entry_type: None,
            description: "Concurrency test entry".into(),
            lines: vec![
                CreateJournalEntryLine::debit(debit_account.id, amount, None),
                CreateJournalEntryLine::credit(credit_account.id, amount, None),
            ],
            source_document_type: None,
            source_document_id: None,
            auto_post: Some(false),
            fx: (debit_account.currency != stateset_core::CurrencyCode::USD).then_some(
                stateset_core::JournalEntryFx {
                    currency: debit_account.currency,
                    rate: Decimal::ONE,
                },
            ),
        })
        .expect("create entry")
    }

    /// A balanced entry tied to a source document, for the unique-key tests.
    fn make_sourced_entry(
        repo: &SqliteGeneralLedgerRepository,
        debit_account: &GlAccount,
        credit_account: &GlAccount,
        doc_type: &str,
        doc_id: Uuid,
        auto_post: bool,
    ) -> stateset_core::Result<JournalEntry> {
        repo.create_journal_entry(CreateJournalEntry {
            entry_date: NaiveDate::from_ymd_opt(2026, 1, 10).expect("date"),
            entry_type: None,
            description: format!("{doc_type} {doc_id}"),
            lines: vec![
                CreateJournalEntryLine::debit(debit_account.id, dec!(40), None),
                CreateJournalEntryLine::credit(credit_account.id, dec!(40), None),
            ],
            source_document_type: Some(doc_type.to_string()),
            source_document_id: Some(doc_id),
            auto_post: Some(auto_post),
            fx: None,
        })
    }

    #[test]
    fn source_document_key_backstop_rejects_duplicates_at_the_database() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);
        let doc = Uuid::new_v4();

        // First entry for a single-entry-family document succeeds; a second
        // one is rejected by the unique index even though this path has no
        // application-level idempotency check — the database is the backstop.
        let first =
            make_sourced_entry(&repo, &cash, &revenue, "merchant_event", doc, true).expect("first");
        let dup = make_sourced_entry(&repo, &cash, &revenue, "merchant_event", doc, false);
        assert!(dup.is_err(), "duplicate source document must be rejected: {dup:?}");

        // Voiding frees the document for a corrected re-post.
        repo.void_journal_entry(first.id).expect("void");
        make_sourced_entry(&repo, &cash, &revenue, "merchant_event", doc, false)
            .expect("re-post after void");

        // Other source families permit multiple journal entries.
        let ob = Uuid::new_v4();
        make_sourced_entry(&repo, &cash, &revenue, "scheduled_adjustment", ob, false)
            .expect("first recognition");
        make_sourced_entry(&repo, &cash, &revenue, "scheduled_adjustment", ob, false)
            .expect("second recognition for the same obligation");
    }

    fn account_balance(repo: &SqliteGeneralLedgerRepository, id: Uuid) -> rust_decimal::Decimal {
        repo.get_account(id).expect("ok").expect("found").current_balance
    }

    #[test]
    fn post_journal_entry_concurrent_posts_apply_balances_once() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        let db = Arc::new(SqliteDatabase::in_memory().expect("in-memory"));
        let repo = db.general_ledger();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);
        let entry = make_balanced_entry(&repo, &cash, &revenue, dec!(100));

        let thread_count = 10;
        let barrier = Arc::new(Barrier::new(thread_count));
        let mut handles = Vec::new();
        for _ in 0..thread_count {
            let db = Arc::clone(&db);
            let barrier = Arc::clone(&barrier);
            let entry_id = entry.id;
            handles.push(thread::spawn(move || {
                let repo = db.general_ledger();
                barrier.wait();
                repo.post_journal_entry(entry_id, "racer")
            }));
        }

        let results: Vec<_> = handles.into_iter().map(|h| h.join().expect("thread")).collect();
        let successes = results.iter().filter(|r| r.is_ok()).count();
        // Safety invariant: the entry can be posted AT MOST once, so its lines
        // are applied to the ledger at most once. Under extreme lock contention
        // the sole winner can fail transiently (retryable), so zero successes is
        // acceptable; two or more is the double-post bug this guards against.
        assert!(successes <= 1, "journal entry posted more than once: {results:?}");

        let mult = Decimal::from(successes as u64);
        assert_eq!(
            account_balance(&repo, cash.id),
            dec!(100) * mult,
            "cash must reflect exactly the successful post"
        );
        assert_eq!(
            account_balance(&repo, revenue.id),
            dec!(100) * mult,
            "revenue must reflect exactly the successful post"
        );

        let posted = repo.get_journal_entry(entry.id).expect("ok").expect("found");
        let expected_status =
            if successes == 1 { JournalEntryStatus::Posted } else { JournalEntryStatus::Draft };
        assert_eq!(posted.status, expected_status);
    }

    #[test]
    fn post_journal_entry_outbox_failure_rolls_back_balances_and_can_retry() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);
        let entry = make_balanced_entry(&repo, &cash, &revenue, dec!(0.30));
        repo.pool
            .get()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER fail_post_event BEFORE INSERT ON kernel_outbox
             WHEN NEW.event_type = 'ledger.journal_entry_posted.v1'
             BEGIN SELECT RAISE(ABORT, 'ledger outbox unavailable'); END;",
            )
            .unwrap();
        let error = repo.post_journal_entry(entry.id, "operator").unwrap_err();
        assert!(error.to_string().contains("ledger outbox unavailable"), "{error}");
        assert_eq!(
            repo.get_journal_entry(entry.id).unwrap().unwrap().status,
            JournalEntryStatus::Draft
        );
        assert_eq!(account_balance(&repo, cash.id), dec!(0));
        assert_eq!(account_balance(&repo, revenue.id), dec!(0));
        repo.pool.get().unwrap().execute_batch("DROP TRIGGER fail_post_event").unwrap();
        repo.post_journal_entry(entry.id, "operator").unwrap();
        assert!(repo.post_journal_entry(entry.id, "duplicate").is_err());
        assert_eq!(account_balance(&repo, cash.id), dec!(0.30));
        assert_eq!(account_balance(&repo, revenue.id), dec!(0.30));
        let events: i64 = repo.pool.get().unwrap().query_row(
            "SELECT COUNT(*) FROM kernel_outbox WHERE aggregate_id = ? AND event_type = 'ledger.journal_entry_posted.v1'",
            [entry.id.to_string()], |row| row.get(0)).unwrap();
        assert_eq!(events, 1);
    }

    #[test]
    fn post_journal_entry_rejects_already_posted_and_keeps_balances() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);
        let entry = make_balanced_entry(&repo, &cash, &revenue, dec!(40));

        repo.post_journal_entry(entry.id, "tester").expect("first post");
        assert_eq!(account_balance(&repo, cash.id), dec!(40));

        let err = repo.post_journal_entry(entry.id, "again").expect_err("second post must fail");
        assert!(
            matches!(err, CommerceError::ValidationError(_) | CommerceError::Conflict(_)),
            "got {err:?}"
        );

        assert_eq!(account_balance(&repo, cash.id), dec!(40));
        assert_eq!(account_balance(&repo, revenue.id), dec!(40));
    }

    #[test]
    fn void_journal_entry_rejects_already_voided_and_keeps_balances() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);
        let entry = make_balanced_entry(&repo, &cash, &revenue, dec!(25));

        repo.post_journal_entry(entry.id, "tester").expect("post");
        let voided = repo.void_journal_entry(entry.id).expect("first void");
        assert_eq!(voided.status, JournalEntryStatus::Voided);
        assert_eq!(account_balance(&repo, cash.id), dec!(0));
        let conn = repo.pool.get().expect("connection");
        let payload: String = conn
            .query_row(
                "SELECT payload FROM kernel_outbox WHERE aggregate_id = ? AND event_type = ?",
                params![entry.id.to_string(), "ledger.journal_entry_voided.v1"],
                |row| row.get(0),
            )
            .expect("void event");
        let payload: serde_json::Value = serde_json::from_str(&payload).expect("valid payload");
        assert_eq!(payload["total_debits"], "25");
        assert_eq!(payload["total_credits"], "25");

        let err = repo.void_journal_entry(entry.id).expect_err("second void must fail");
        assert!(
            matches!(err, CommerceError::ValidationError(_) | CommerceError::Conflict(_)),
            "got {err:?}"
        );

        assert_eq!(account_balance(&repo, cash.id), dec!(0));
        assert_eq!(account_balance(&repo, revenue.id), dec!(0));
    }

    #[test]
    fn reverse_journal_entry_resumes_a_stranded_claim() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);
        let entry = make_balanced_entry(&repo, &cash, &revenue, dec!(60));
        repo.post_journal_entry(entry.id, "tester").expect("post");

        // Simulate a crash between the reversal claim and the reversing
        // entry's creation: status flipped, balances applied, no reversal.
        let conn = repo.pool.get().expect("conn");
        conn.execute(
            "UPDATE gl_journal_entries SET status = 'reversed' WHERE id = ?1",
            params![entry.id.to_string()],
        )
        .expect("simulate stranded claim");
        drop(conn);
        assert_eq!(account_balance(&repo, cash.id), dec!(60));

        // The retry must resume: create the reversing entry and net out.
        let reversal = repo
            .reverse_journal_entry(entry.id, NaiveDate::from_ymd_opt(2026, 1, 16).expect("date"))
            .expect("resume stranded reversal");
        assert_eq!(account_balance(&repo, cash.id), dec!(0));
        assert_eq!(account_balance(&repo, revenue.id), dec!(0));
        let original = repo.get_journal_entry(entry.id).expect("get").expect("entry");
        assert_eq!(original.reversing_entry_id, Some(reversal.id));
        assert_eq!(reversal.reversed_entry_id, Some(entry.id));

        // A further reversal is still rejected.
        let err = repo
            .reverse_journal_entry(entry.id, NaiveDate::from_ymd_opt(2026, 1, 17).expect("date"))
            .expect_err("second reversal must fail");
        assert!(matches!(err, CommerceError::Conflict(_)), "got {err:?}");
    }

    #[test]
    fn reverse_journal_entry_rejects_second_reversal_and_keeps_balances() {
        let repo = fresh_repo();
        let _period = fy_period(&repo);
        let cash = make_account(&repo, "1000", AccountType::Asset);
        let revenue = make_account(&repo, "4000", AccountType::Revenue);
        let entry = make_balanced_entry(&repo, &cash, &revenue, dec!(60));

        repo.post_journal_entry(entry.id, "tester").expect("post");
        repo.reverse_journal_entry(entry.id, NaiveDate::from_ymd_opt(2026, 1, 15).expect("date"))
            .expect("first reversal");
        assert_eq!(account_balance(&repo, cash.id), dec!(0));

        let err = repo
            .reverse_journal_entry(entry.id, NaiveDate::from_ymd_opt(2026, 1, 16).expect("date"))
            .expect_err("second reversal must fail");
        assert!(
            matches!(err, CommerceError::ValidationError(_) | CommerceError::Conflict(_)),
            "got {err:?}"
        );

        assert_eq!(account_balance(&repo, cash.id), dec!(0));
        assert_eq!(account_balance(&repo, revenue.id), dec!(0));

        let reversals = repo
            .list_journal_entries(JournalEntryFilter {
                source_document_id: Some(entry.id),
                ..Default::default()
            })
            .expect("list");
        assert_eq!(reversals.len(), 1, "only one reversing entry may exist");
    }

    // ========================================================================
    // FX revaluation
    // ========================================================================

    fn make_currency_account(
        repo: &SqliteGeneralLedgerRepository,
        num: &str,
        ty: AccountType,
        currency: stateset_core::CurrencyCode,
        sub_type: Option<AccountSubType>,
    ) -> GlAccount {
        repo.create_account(CreateGlAccount {
            account_number: num.into(),
            name: format!("Account {num}"),
            description: None,
            account_type: ty,
            account_sub_type: sub_type,
            parent_account_id: None,
            is_header: Some(false),
            is_posting: Some(true),
            currency: Some(currency),
        })
        .expect("create account")
    }

    fn set_rate(db: &SqliteDatabase, from: Currency, to: Currency, rate: rust_decimal::Decimal) {
        let day = if rate == Decimal::ONE { "2026-01-01" } else { "2026-01-20" };
        db.pool().get().unwrap().execute("INSERT INTO exchange_rate_history (id,base_currency,quote_currency,rate,source,rate_at) VALUES (?1,?2,?3,?4,'test',?5)", rusqlite::params![Uuid::new_v4().to_string(),from.code(),to.code(),rate.to_string(),format!("{day}T00:00:00Z")]).unwrap();
    }

    #[test]
    fn revalue_posts_balanced_gain_entry_for_foreign_account() {
        let db = SqliteDatabase::in_memory().expect("in-memory");
        let repo = db.general_ledger();
        let _period = fy_period(&repo);
        let eur_cash = make_currency_account(
            &repo,
            "1015",
            AccountType::Asset,
            stateset_core::CurrencyCode::EUR,
            None,
        );
        let revenue = make_account(&repo, "4000", AccountType::Revenue);
        // Fallback FX gain/loss account (dedicated foreign_exchange_gain_loss sub-type, never OtherExpense/Bad Debt).
        let _bad_debt = make_currency_account(
            &repo,
            "5900",
            AccountType::Expense,
            stateset_core::CurrencyCode::USD,
            Some(AccountSubType::OtherExpense),
        );
        let fx = make_currency_account(
            &repo,
            "7900",
            AccountType::Expense,
            stateset_core::CurrencyCode::USD,
            Some(AccountSubType::ForeignExchangeGainLoss),
        );

        // Book 1000 EUR at parity, then move the rate to 1.10.
        set_rate(&db, Currency::EUR, Currency::USD, dec!(1));
        let entry = make_balanced_entry(&repo, &eur_cash, &revenue, dec!(1000));
        repo.post_journal_entry(entry.id, "tester").expect("post");
        set_rate(&db, Currency::EUR, Currency::USD, dec!(1.10));

        let result = repo
            .revalue(NaiveDate::from_ymd_opt(2026, 1, 31).expect("date"), None)
            .expect("revalue");

        assert_eq!(result.base_currency, stateset_core::CurrencyCode::USD);
        assert_eq!(result.total_unrealized_gain_loss, dec!(100.00));
        assert_eq!(result.lines.len(), 1);
        let line = &result.lines[0];
        assert_eq!(line.account_id, eur_cash.id);
        assert_eq!(line.foreign_balance, dec!(1000));
        assert_eq!(line.revalued_value, dec!(1100.00));
        assert_eq!(line.adjustment, dec!(100.00));

        let je = result.journal_entry.expect("journal entry");
        assert_eq!(je.status, JournalEntryStatus::Posted);
        assert!(je.is_balanced);
        assert_eq!(je.total_debits, dec!(100.00));
        assert_eq!(je.total_credits, dec!(100.00));
        assert!(
            je.lines.iter().any(|l| l.account_id == eur_cash.id && l.debit_amount == dec!(100.00))
        );
        assert!(je.lines.iter().any(|l| l.account_id == fx.id && l.credit_amount == dec!(100.00)));

        // Carrying value now reflects the as-of rate.
        assert_eq!(account_balance(&repo, eur_cash.id), dec!(1100.00));

        // Re-running at the same rate is a no-op (idempotent).
        let again = repo
            .revalue(NaiveDate::from_ymd_opt(2026, 1, 31).expect("date"), None)
            .expect("revalue again");
        assert_eq!(again.journal_entry.unwrap().id, je.id);
        assert_eq!(again.total_unrealized_gain_loss, dec!(100.00));
        assert_eq!(account_balance(&repo, eur_cash.id), dec!(1100.00));
    }

    #[test]
    fn revalue_posts_loss_entry_when_rate_drops() {
        let db = SqliteDatabase::in_memory().expect("in-memory");
        let repo = db.general_ledger();
        let _period = fy_period(&repo);
        let eur_cash = make_currency_account(
            &repo,
            "1015",
            AccountType::Asset,
            stateset_core::CurrencyCode::EUR,
            None,
        );
        let revenue = make_account(&repo, "4000", AccountType::Revenue);
        let fx = make_currency_account(
            &repo,
            "7900",
            AccountType::Expense,
            stateset_core::CurrencyCode::USD,
            Some(AccountSubType::ForeignExchangeGainLoss),
        );

        set_rate(&db, Currency::EUR, Currency::USD, dec!(1));
        let entry = make_balanced_entry(&repo, &eur_cash, &revenue, dec!(1000));
        repo.post_journal_entry(entry.id, "tester").expect("post");
        set_rate(&db, Currency::EUR, Currency::USD, dec!(0.85));

        let result = repo
            .revalue(NaiveDate::from_ymd_opt(2026, 1, 31).expect("date"), None)
            .expect("revalue");

        assert_eq!(result.total_unrealized_gain_loss, dec!(-150.00));
        let je = result.journal_entry.expect("journal entry");
        assert!(je.is_balanced);
        assert!(
            je.lines.iter().any(|l| l.account_id == eur_cash.id && l.credit_amount == dec!(150.00))
        );
        assert!(je.lines.iter().any(|l| l.account_id == fx.id && l.debit_amount == dec!(150.00)));
        assert_eq!(account_balance(&repo, eur_cash.id), dec!(850.00));
    }

    #[test]
    fn revalue_errors_without_fx_account_or_rate() {
        let db = SqliteDatabase::in_memory().expect("in-memory");
        let repo = db.general_ledger();
        let _period = fy_period(&repo);
        let eur_cash = make_currency_account(
            &repo,
            "1015",
            AccountType::Asset,
            stateset_core::CurrencyCode::EUR,
            None,
        );
        let revenue = make_account(&repo, "4000", AccountType::Revenue);
        let entry = make_balanced_entry(&repo, &eur_cash, &revenue, dec!(100));
        repo.post_journal_entry(entry.id, "tester").expect("post");

        // No exchange rate configured for EUR -> USD.
        let err = repo
            .revalue(NaiveDate::from_ymd_opt(2026, 1, 31).expect("date"), None)
            .expect_err("missing rate");
        assert!(matches!(err, CommerceError::ValidationError(_)));

        // Rate configured, but no FX gain/loss account resolvable (even if an
        // OtherExpense account such as Bad Debt Expense exists).
        let _bad_debt = make_currency_account(
            &repo,
            "5900",
            AccountType::Expense,
            stateset_core::CurrencyCode::USD,
            Some(AccountSubType::OtherExpense),
        );
        set_rate(&db, Currency::EUR, Currency::USD, dec!(1.10));
        let err = repo
            .revalue(NaiveDate::from_ymd_opt(2026, 1, 31).expect("date"), None)
            .expect_err("missing fx account must not fall back to Bad Debt / OtherExpense");
        assert!(matches!(err, CommerceError::ValidationError(_)));
    }

    #[test]
    fn auto_post_rejects_existing_draft_and_reversed_entries_and_guards_manual_void() {
        use stateset_core::{CustomerRepository, InvoiceRepository};
        let db = SqliteDatabase::in_memory().expect("in-memory");
        let gl = db.general_ledger();
        gl.initialize_chart_of_accounts().expect("init chart");
        let _period = fy_period(&gl);
        let feb = gl
            .create_period(CreateGlPeriod {
                period_name: "2026-02".into(),
                fiscal_year: 2026,
                period_number: 2,
                start_date: NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
                end_date: NaiveDate::from_ymd_opt(2026, 2, 28).unwrap(),
            })
            .expect("feb period");
        gl.open_period(feb.id).expect("open feb");
        let acct = |num: &str| gl.get_account_by_number(num).unwrap().unwrap().id;
        gl.set_auto_posting_config(CreateAutoPostingConfig {
            config_name: "default".into(),
            cash_account_id: acct("1010"),
            accounts_receivable_account_id: acct("1100"),
            inventory_account_id: acct("1200"),
            accounts_payable_account_id: acct("2010"),
            unearned_revenue_account_id: None,
            sales_revenue_account_id: acct("4010"),
            shipping_revenue_account_id: None,
            sales_tax_payable_account_id: None,
            goods_received_not_invoiced_account_id: None,
            inventory_adjustment_account_id: None,
            work_in_progress_account_id: None,
            cogs_account_id: acct("5010"),
            bad_debt_expense_account_id: Some(acct("5900")),
            fx_gain_loss_account_id: Some(acct("6900")),
            auto_post_depreciation: false,
            auto_post_revenue_recognition: false,
        })
        .expect("config");

        let customer = db
            .customers()
            .create(stateset_core::CreateCustomer {
                email: "draft-guard@example.com".into(),
                first_name: "Draft".into(),
                last_name: "Guard".into(),
                ..Default::default()
            })
            .expect("customer");
        let inv = db
            .invoices()
            .create(stateset_core::CreateInvoice {
                customer_id: customer.id,
                invoice_date: Some("2026-01-15T12:00:00Z".parse().unwrap()),
                items: vec![stateset_core::CreateInvoiceItem {
                    description: "Widget".into(),
                    quantity: dec!(1),
                    unit_price: dec!(100),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .expect("invoice");
        db.invoices().send(inv.id).expect("send");

        // Create an unposted DRAFT entry linked to this invoice.
        let draft = gl
            .create_journal_entry(CreateJournalEntry {
                entry_date: NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
                entry_type: Some(JournalEntryType::Standard),
                description: "Draft invoice entry".into(),
                lines: vec![
                    CreateJournalEntryLine::debit(acct("1100"), dec!(100), None),
                    CreateJournalEntryLine::credit(acct("4010"), dec!(100), None),
                ],
                source_document_type: Some("invoice".into()),
                source_document_id: Some(inv.id.into()),
                auto_post: Some(false),
                fx: None,
            })
            .expect("draft");
        assert_eq!(draft.status, JournalEntryStatus::Draft);

        // auto_post_invoice must refuse the unposted Draft rather than returning Ok(draft).
        let err = gl.auto_post_invoice(inv.id).expect_err("draft must fail auto_post");
        assert!(matches!(err, CommerceError::Conflict(_)));

        // Post the draft; now auto_post_invoice returns the posted entry idempotently,
        // and direct void/reverse on the subledger-linked entry are rejected.
        gl.post_journal_entry(draft.id, "tester").expect("post");
        let posted = gl.auto_post_invoice(inv.id).expect("idempotent posted");
        assert_eq!(posted.id, draft.id);
        assert!(matches!(gl.void_journal_entry(posted.id), Err(CommerceError::Conflict(_))));
        assert!(matches!(
            gl.reverse_journal_entry(posted.id, NaiveDate::from_ymd_opt(2026, 1, 20).unwrap()),
            Err(CommerceError::Conflict(_))
        ));
    }

    #[test]
    fn effective_dated_rates_and_realized_fx_clear_ar_and_ap_cleanly() {
        use stateset_core::{
            AccountsPayableRepository, CurrencyRepository, PurchaseOrderRepository,
        };
        let db = SqliteDatabase::in_memory().expect("in-memory");
        let gl = db.general_ledger();
        gl.initialize_chart_of_accounts().expect("init chart");
        let _period = fy_period(&gl);
        let feb = gl
            .create_period(CreateGlPeriod {
                period_name: "2026-02".into(),
                fiscal_year: 2026,
                period_number: 2,
                start_date: NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
                end_date: NaiveDate::from_ymd_opt(2026, 2, 28).unwrap(),
            })
            .expect("feb period");
        gl.open_period(feb.id).expect("open feb");
        let acct = |num: &str| gl.get_account_by_number(num).unwrap().unwrap().id;
        gl.set_auto_posting_config(CreateAutoPostingConfig {
            config_name: "FX".into(),
            cash_account_id: acct("1010"),
            accounts_receivable_account_id: acct("1100"),
            inventory_account_id: acct("1200"),
            accounts_payable_account_id: acct("2010"),
            unearned_revenue_account_id: None,
            sales_revenue_account_id: acct("4010"),
            shipping_revenue_account_id: None,
            sales_tax_payable_account_id: None,
            goods_received_not_invoiced_account_id: None,
            inventory_adjustment_account_id: None,
            work_in_progress_account_id: None,
            cogs_account_id: acct("5010"),
            bad_debt_expense_account_id: Some(acct("5900")),
            fx_gain_loss_account_id: Some(acct("6900")),
            auto_post_depreciation: false,
            auto_post_revenue_recognition: false,
        })
        .expect("config");

        // Set spot rate on Feb 15 (1.30), then backfill historical rate on Jan 15 (1.20)
        // without clobbering the newer spot quote!
        let cur = db.currency();
        assert!(
            cur.set_rate(stateset_core::SetExchangeRate {
                base_currency: Currency::EUR,
                quote_currency: Currency::USD,
                rate: dec!(0),
                source: Some("manual".into()),
            })
            .is_err(),
            "zero rate must be rejected"
        );
        cur.set_rate_at(
            stateset_core::SetExchangeRate {
                base_currency: Currency::EUR,
                quote_currency: Currency::USD,
                rate: dec!(1.30),
                source: Some("ecb".into()),
            },
            "2026-02-15T00:00:00Z".parse().unwrap(),
        )
        .expect("feb rate");
        cur.set_rate_at(
            stateset_core::SetExchangeRate {
                base_currency: Currency::EUR,
                quote_currency: Currency::USD,
                rate: dec!(1.20),
                source: Some("ecb".into()),
            },
            "2026-01-15T00:00:00Z".parse().unwrap(),
        )
        .expect("jan historical rate");
        // Live spot must still be 1.30 while as-of Jan 20 returns 1.20!
        assert_eq!(cur.get_rate(Currency::EUR, Currency::USD).unwrap().unwrap().rate, dec!(1.30));
        assert_eq!(
            cur.get_rate_as_of(
                Currency::EUR,
                Currency::USD,
                NaiveDate::from_ymd_opt(2026, 1, 20).unwrap()
            )
            .unwrap()
            .unwrap()
            .rate,
            dec!(1.20)
        );

        // 1) AP Realized FX Loss: EUR 1000 bill on Jan 15 @ 1.20 ($1200) paid on Feb 15 @ 1.30 ($1300)
        let supplier = db
            .purchase_orders()
            .create_supplier(stateset_core::CreateSupplier {
                name: "Euro Vendor".into(),
                ..Default::default()
            })
            .expect("supplier");
        let bill = db
            .accounts_payable()
            .create_bill(stateset_core::CreateBill {
                supplier_id: supplier.id,
                bill_date: Some("2026-01-15T12:00:00Z".parse().unwrap()),
                due_date: "2026-02-28T12:00:00Z".parse().unwrap(),
                currency: Some(stateset_core::CurrencyCode::EUR),
                items: vec![stateset_core::CreateBillItem {
                    description: "Parts".into(),
                    quantity: dec!(1),
                    unit_price: dec!(1000),
                    account_code: Some("5010".into()),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .expect("bill");
        db.accounts_payable().approve_bill(bill.id).expect("approve");
        gl.auto_post_bill(bill.id).expect("post bill");
        assert_eq!(account_balance(&gl, acct("2010")), dec!(1200.00));

        let ap_pay = db
            .accounts_payable()
            .create_payment(stateset_core::CreateBillPayment {
                supplier_id: supplier.id,
                payment_date: Some("2026-02-15T12:00:00Z".parse().unwrap()),
                amount: dec!(1000),
                currency: Some(stateset_core::CurrencyCode::EUR),
                payment_method: stateset_core::PaymentMethodAP::Wire,
                reference_number: None,
                bank_account: None,
                check_number: None,
                memo: None,
                allocations: vec![stateset_core::PaymentAllocationInput {
                    bill_id: bill.id,
                    amount: dec!(1000),
                }],
            })
            .expect("ap payment");
        db.accounts_payable().clear_payment(ap_pay.id).expect("clear");
        gl.auto_post_bill_payment(ap_pay.id).expect("post bill payment");

        // AP functional balance must clear to $0.00 and FX Gain/Loss holds +$100 loss!
        assert_eq!(account_balance(&gl, acct("2010")), dec!(0.00));
        assert_eq!(account_balance(&gl, acct("6900")), dec!(100.00));
        // Month-end revaluation on Feb 28 sees zero open AP balance (no phantom unrealized FX).
        let reval =
            gl.revalue(NaiveDate::from_ymd_opt(2026, 2, 28).unwrap(), None).expect("revalue");
        assert_eq!(reval.total_unrealized_gain_loss, dec!(0));
        assert!(reval.journal_entry.is_none());
    }
}
