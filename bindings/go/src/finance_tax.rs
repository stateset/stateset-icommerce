//! Finance (General Ledger), Tax Engine, and Loyalty & Rewards C FFI bindings for Go.
//!
//! All monetary amounts and tax rates cross the FFI boundary as exact base-10
//! decimal strings (never floating-point).

use super::*;
use crate::kernel::{clear_last_error, json_result, set_last_error};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use stateset_core::{
    AccountStatus, AccountSubType, AccountType, AdjustPoints, CreateGlAccount, CreateGlPeriod,
    CreateJournalEntry, CreateJournalEntryLine, CreateLoyaltyProgram, CreateReward,
    CreateTaxExemption, CreateTaxJurisdiction, CreateTaxRate, CurrencyCode, EnrollCustomer,
    ExemptionType, GlAccountFilter, GlPeriodFilter, JournalEntryFilter, JournalEntryType,
    JurisdictionLevel, LoyaltyAccountFilter, LoyaltyTier, LoyaltyTransactionType,
    ProductTaxCategory, RewardFilter, RewardType, TaxAddress, TaxCalculationMethod,
    TaxCalculationRequest, TaxCompoundMethod, TaxJurisdictionFilter, TaxLineItem, TaxRateFilter,
    TaxType, UpdateGlAccount,
};
use std::str::FromStr;

pub(crate) fn parse_uuid(raw: *const c_char, label: &str) -> Result<uuid::Uuid, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    uuid::Uuid::parse_str(text.trim()).map_err(|e| format!("Invalid {label} UUID '{text}': {e}"))
}

fn parse_opt_uuid(raw: Option<&str>, label: &str) -> Result<Option<uuid::Uuid>, String> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(text) => uuid::Uuid::parse_str(text)
            .map(Some)
            .map_err(|e| format!("Invalid {label} UUID '{text}': {e}")),
    }
}

pub(crate) fn parse_decimal_str(raw: &str, label: &str) -> Result<Decimal, String> {
    Decimal::from_str(raw.trim()).map_err(|e| format!("Invalid exact decimal {label} '{raw}': {e}"))
}

fn parse_opt_decimal_str(raw: Option<&str>, label: &str) -> Result<Option<Decimal>, String> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(text) => parse_decimal_str(text, label).map(Some),
    }
}

pub(crate) fn parse_date_cstr(raw: *const c_char, label: &str) -> Result<NaiveDate, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    parse_date_str(&text, label)
}

fn parse_date_str(raw: &str, label: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
        .map_err(|e| format!("Invalid {label} date '{raw}' (expected YYYY-MM-DD): {e}"))
}

fn parse_opt_date_str(raw: Option<&str>, label: &str) -> Result<Option<NaiveDate>, String> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(text) => parse_date_str(text, label).map(Some),
    }
}

pub(crate) fn parse_json<T: DeserializeOwned>(
    raw: *const c_char,
    label: &str,
) -> Result<T, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label} JSON"))?;
    serde_json::from_str(&text).map_err(|e| format!("Invalid {label} JSON: {e}"))
}

pub(crate) fn parse_json_or_default<T: DeserializeOwned + Default>(
    raw: *const c_char,
    label: &str,
) -> Result<T, String> {
    match cstr_to_opt_string(raw) {
        None => Ok(T::default()),
        Some(text) if text.trim().is_empty() || text.trim() == "{}" => Ok(T::default()),
        Some(text) => serde_json::from_str(&text).map_err(|e| format!("Invalid {label} JSON: {e}")),
    }
}

pub(crate) fn optional_json_result<T: Serialize>(result: Result<Option<T>, String>) -> *mut c_char {
    match result {
        Ok(Some(value)) => json_result(Ok(value)),
        Ok(None) => {
            clear_last_error();
            ptr::null_mut()
        }
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

pub(crate) fn unit_result(result: Result<(), String>) -> c_int {
    match result {
        Ok(()) => {
            clear_last_error();
            0
        }
        Err(error) => {
            set_last_error(error);
            -1
        }
    }
}

pub(crate) fn bool_result(result: Result<bool, String>) -> c_int {
    match result {
        Ok(true) => {
            clear_last_error();
            1
        }
        Ok(false) => {
            clear_last_error();
            0
        }
        Err(error) => {
            set_last_error(error);
            -1
        }
    }
}

// =============================================================================
// General Ledger API (Exact-Decimal Double-Entry Accounting)
// =============================================================================

/// Initialize the standard chart of accounts.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_initialize_chart_of_accounts(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.general_ledger().initialize_chart_of_accounts().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[derive(Deserialize)]
struct CreateGlAccountFfiInput {
    account_number: String,
    name: String,
    description: Option<String>,
    account_type: String,
    account_sub_type: Option<String>,
    parent_account_id: Option<String>,
    is_header: Option<bool>,
    is_posting: Option<bool>,
    currency: Option<String>,
}

/// Create a general ledger account.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_create_account(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateGlAccountFfiInput = parse_json(input_json, "create GL account")?;
        let account_type = AccountType::from_str(raw.account_type.trim())
            .map_err(|e| format!("Invalid account_type '{}': {e}", raw.account_type))?;
        let account_sub_type =
            match raw.account_sub_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                None => None,
                Some(s) => Some(
                    AccountSubType::from_str(s)
                        .map_err(|e| format!("Invalid account_sub_type '{s}': {e}"))?,
                ),
            };
        let parent_account_id =
            parse_opt_uuid(raw.parent_account_id.as_deref(), "parent_account_id")?;
        let currency = match raw.currency.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => None,
            Some(s) => Some(
                CurrencyCode::from_str(s).map_err(|e| format!("Invalid currency '{s}': {e}"))?,
            ),
        };
        let input = CreateGlAccount {
            account_number: raw.account_number,
            name: raw.name,
            description: raw.description,
            account_type,
            account_sub_type,
            parent_account_id,
            is_header: raw.is_header,
            is_posting: raw.is_posting,
            currency,
        };
        use_handle(handle, |commerce| {
            commerce.general_ledger().create_account(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a general ledger account by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_account(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "account_id")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().get_account(uuid).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// Get a general ledger account by account number.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_account_by_number(
    handle: *mut CommerceHandle,
    account_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number =
            cstr_to_string(account_number).ok_or_else(|| "Missing account_number".to_string())?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().get_account_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[derive(Deserialize)]
struct UpdateGlAccountFfiInput {
    name: Option<String>,
    description: Option<String>,
    parent_account_id: Option<String>,
    status: Option<String>,
}

/// Update a general ledger account.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_update_account(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "account_id")?;
        let raw: UpdateGlAccountFfiInput = parse_json(input_json, "update GL account")?;
        let parent_account_id =
            parse_opt_uuid(raw.parent_account_id.as_deref(), "parent_account_id")?;
        let status = match raw.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => None,
            Some(s) => {
                Some(AccountStatus::from_str(s).map_err(|e| format!("Invalid status '{s}': {e}"))?)
            }
        };
        let input = UpdateGlAccount {
            name: raw.name,
            description: raw.description,
            parent_account_id,
            status,
        };
        use_handle(handle, |commerce| {
            commerce.general_ledger().update_account(uuid, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// List general ledger accounts matching an optional filter JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_list_accounts(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: GlAccountFilter = parse_json_or_default(filter_json, "GL account filter")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().list_accounts(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get the full chart of accounts hierarchy.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_account_hierarchy(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.general_ledger().get_account_hierarchy().map_err(|e| e.to_string())
    });
    json_result(result)
}

/// Delete a GL account (only allowed if it has no posted transactions). Returns 0 on success, -1 on error.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_delete_account(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let uuid = parse_uuid(id, "account_id")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().delete_account(uuid).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

/// Get an account balance as an exact base-10 decimal string (JSON string), or null if not found.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_account_balance(
    handle: *mut CommerceHandle,
    account_id: *const c_char,
    as_of_date: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(account_id, "account_id")?;
        let date = parse_opt_date_str(cstr_to_opt_string(as_of_date).as_deref(), "as_of_date")?;
        use_handle(handle, |commerce| {
            commerce
                .general_ledger()
                .get_account_balance(uuid, date)
                .map(|opt| opt.map(|d| d.to_string()))
                .map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[derive(Deserialize)]
struct CreateGlPeriodFfiInput {
    period_name: String,
    fiscal_year: i32,
    period_number: i32,
    start_date: String,
    end_date: String,
}

/// Create an accounting period.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_create_period(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateGlPeriodFfiInput = parse_json(input_json, "create GL period")?;
        let start_date = parse_date_str(&raw.start_date, "start_date")?;
        let end_date = parse_date_str(&raw.end_date, "end_date")?;
        let input = CreateGlPeriod {
            period_name: raw.period_name,
            fiscal_year: raw.fiscal_year,
            period_number: raw.period_number,
            start_date,
            end_date,
        };
        use_handle(handle, |commerce| {
            commerce.general_ledger().create_period(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a GL period by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_period(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "period_id")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().get_period(uuid).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// Get the current open GL period.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_current_period(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.general_ledger().get_current_period().map_err(|e| e.to_string())
    });
    optional_json_result(result)
}

/// Get the GL period covering a YYYY-MM-DD date.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_period_for_date(
    handle: *mut CommerceHandle,
    date: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let parsed = parse_date_cstr(date, "date")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().get_period_for_date(parsed).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List GL periods matching an optional filter JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_list_periods(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: GlPeriodFilter = parse_json_or_default(filter_json, "GL period filter")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().list_periods(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Open a future GL period.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_open_period(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "period_id")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().open_period(uuid).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Close an open GL period.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_close_period(
    handle: *mut CommerceHandle,
    id: *const c_char,
    closed_by: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "period_id")?;
        let actor = cstr_to_opt_string(closed_by).unwrap_or_else(|| "operator".into());
        use_handle(handle, |commerce| {
            commerce.general_ledger().close_period(uuid, &actor).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Permanently lock a closed GL period.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_lock_period(
    handle: *mut CommerceHandle,
    id: *const c_char,
    locked_by: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "period_id")?;
        let actor = cstr_to_opt_string(locked_by).unwrap_or_else(|| "operator".into());
        use_handle(handle, |commerce| {
            commerce.general_ledger().lock_period(uuid, &actor).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Reopen a closed (unlocked) GL period.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_reopen_period(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "period_id")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().reopen_period(uuid).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[derive(Deserialize)]
struct CreateJournalEntryLineFfiInput {
    account_id: String,
    description: Option<String>,
    debit_amount: Option<String>,
    credit_amount: Option<String>,
    reference_type: Option<String>,
    reference_id: Option<String>,
}

#[derive(Deserialize)]
struct CreateJournalEntryFfiInput {
    entry_date: String,
    entry_type: Option<String>,
    description: String,
    lines: Vec<CreateJournalEntryLineFfiInput>,
    source_document_type: Option<String>,
    source_document_id: Option<String>,
    auto_post: Option<bool>,
}

/// Create a balanced double-entry journal entry with exact-decimal line amounts.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_create_journal_entry(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateJournalEntryFfiInput = parse_json(input_json, "create journal entry")?;
        let entry_date = parse_date_str(&raw.entry_date, "entry_date")?;
        let entry_type = match raw.entry_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => None,
            Some(s) => Some(
                JournalEntryType::from_str(s)
                    .map_err(|e| format!("Invalid entry_type '{s}': {e}"))?,
            ),
        };
        let source_document_id =
            parse_opt_uuid(raw.source_document_id.as_deref(), "source_document_id")?;
        let mut lines = Vec::with_capacity(raw.lines.len());
        for line in raw.lines {
            let account_id = uuid::Uuid::parse_str(line.account_id.trim())
                .map_err(|e| format!("Invalid line account_id '{}': {e}", line.account_id))?;
            let debit_amount = parse_opt_decimal_str(line.debit_amount.as_deref(), "debit_amount")?
                .unwrap_or(Decimal::ZERO);
            let credit_amount =
                parse_opt_decimal_str(line.credit_amount.as_deref(), "credit_amount")?
                    .unwrap_or(Decimal::ZERO);
            let reference_id = parse_opt_uuid(line.reference_id.as_deref(), "reference_id")?;
            lines.push(CreateJournalEntryLine {
                account_id,
                description: line.description,
                debit_amount,
                credit_amount,
                reference_type: line.reference_type,
                reference_id,
            });
        }
        let input = CreateJournalEntry {
            entry_date,
            entry_type,
            description: raw.description,
            lines,
            source_document_type: raw.source_document_type,
            source_document_id,
            auto_post: raw.auto_post,
            fx: None,
        };
        use_handle(handle, |commerce| {
            commerce.general_ledger().create_journal_entry(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a journal entry by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_journal_entry(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "journal_entry_id")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().get_journal_entry(uuid).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// Get a journal entry by entry number.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_journal_entry_by_number(
    handle: *mut CommerceHandle,
    number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let num = cstr_to_string(number).ok_or_else(|| "Missing entry number".to_string())?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().get_journal_entry_by_number(&num).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List journal entries matching an optional filter JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_list_journal_entries(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: JournalEntryFilter =
            parse_json_or_default(filter_json, "journal entry filter")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().list_journal_entries(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Post a draft journal entry to the general ledger.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_post_journal_entry(
    handle: *mut CommerceHandle,
    id: *const c_char,
    posted_by: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "journal_entry_id")?;
        let actor = cstr_to_opt_string(posted_by).unwrap_or_else(|| "operator".into());
        use_handle(handle, |commerce| {
            commerce.general_ledger().post_journal_entry(uuid, &actor).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Void a journal entry.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_void_journal_entry(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "journal_entry_id")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().void_journal_entry(uuid).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Reverse a posted journal entry on a YYYY-MM-DD reversal date.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_reverse_journal_entry(
    handle: *mut CommerceHandle,
    id: *const c_char,
    reversal_date: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "journal_entry_id")?;
        let date = parse_date_cstr(reversal_date, "reversal_date")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().reverse_journal_entry(uuid, date).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get all lines for a journal entry.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_journal_entry_lines(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "journal_entry_id")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().get_journal_entry_lines(uuid).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Generate a Trial Balance report as of a YYYY-MM-DD date.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_trial_balance(
    handle: *mut CommerceHandle,
    as_of_date: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let date = parse_date_cstr(as_of_date, "as_of_date")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().get_trial_balance(date).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Generate a Balance Sheet report as of a YYYY-MM-DD date.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_balance_sheet(
    handle: *mut CommerceHandle,
    as_of_date: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let date = parse_date_cstr(as_of_date, "as_of_date")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().get_balance_sheet(date).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Generate an Income Statement report for a YYYY-MM-DD date range.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_get_income_statement(
    handle: *mut CommerceHandle,
    start_date: *const c_char,
    end_date: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let start = parse_date_cstr(start_date, "start_date")?;
        let end = parse_date_cstr(end_date, "end_date")?;
        use_handle(handle, |commerce| {
            commerce.general_ledger().get_income_statement(start, end).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Tax Engine API (Exact-Decimal Jurisdictions, Rates, Exemptions & Calculation)
// =============================================================================

#[derive(Deserialize)]
struct TaxLineItemFfiInput {
    id: String,
    sku: Option<String>,
    product_id: Option<String>,
    quantity: String,
    unit_price: String,
    discount_amount: Option<String>,
    tax_category: Option<String>,
    tax_code: Option<String>,
    description: Option<String>,
}

#[derive(Deserialize)]
struct TaxCalculationFfiInput {
    line_items: Vec<TaxLineItemFfiInput>,
    shipping_address: TaxAddress,
    billing_address: Option<TaxAddress>,
    customer_id: Option<String>,
    shipping_amount: Option<String>,
    currency: Option<String>,
    transaction_date: Option<String>,
    prices_include_tax: Option<bool>,
}

/// Calculate exact-decimal taxes for a basket of line items and shipping address.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_calculate(
    handle: *mut CommerceHandle,
    request_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: TaxCalculationFfiInput = parse_json(request_json, "tax calculation request")?;
        let mut line_items = Vec::with_capacity(raw.line_items.len());
        for item in raw.line_items {
            let quantity = parse_decimal_str(&item.quantity, "quantity")?;
            let unit_price = parse_decimal_str(&item.unit_price, "unit_price")?;
            let discount_amount =
                parse_opt_decimal_str(item.discount_amount.as_deref(), "discount_amount")?
                    .unwrap_or(Decimal::ZERO);
            let tax_category =
                match item.tax_category.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    None => ProductTaxCategory::Standard,
                    Some(s) => ProductTaxCategory::from_str(s)
                        .map_err(|e| format!("Invalid tax_category '{s}': {e}"))?,
                };
            let product_id =
                parse_opt_uuid(item.product_id.as_deref(), "product_id")?.map(Into::into);
            line_items.push(TaxLineItem {
                id: item.id,
                sku: item.sku,
                product_id,
                quantity,
                unit_price,
                discount_amount,
                tax_category,
                tax_code: item.tax_code,
                description: item.description,
            });
        }
        let customer_id = parse_opt_uuid(raw.customer_id.as_deref(), "customer_id")?;
        let shipping_amount =
            parse_opt_decimal_str(raw.shipping_amount.as_deref(), "shipping_amount")?;
        let currency = match raw.currency.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => CurrencyCode::USD,
            Some(s) => {
                CurrencyCode::from_str(s).map_err(|e| format!("Invalid currency '{s}': {e}"))?
            }
        };
        let transaction_date =
            parse_opt_date_str(raw.transaction_date.as_deref(), "transaction_date")?;
        let request = TaxCalculationRequest {
            line_items,
            shipping_address: raw.shipping_address,
            billing_address: raw.billing_address,
            customer_id,
            shipping_amount,
            currency,
            transaction_date,
            prices_include_tax: raw.prices_include_tax.unwrap_or(false),
        };
        use_handle(handle, |commerce| commerce.tax().calculate(request).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

/// Calculate exact-decimal tax for a single item. Returns JSON string of decimal amount.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_calculate_for_item(
    handle: *mut CommerceHandle,
    unit_price: *const c_char,
    quantity: *const c_char,
    category: *const c_char,
    address_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let price_raw =
            cstr_to_string(unit_price).ok_or_else(|| "Missing unit_price".to_string())?;
        let qty_raw = cstr_to_string(quantity).ok_or_else(|| "Missing quantity".to_string())?;
        let price = parse_decimal_str(&price_raw, "unit_price")?;
        let qty = parse_decimal_str(&qty_raw, "quantity")?;
        let cat = match cstr_to_opt_string(category) {
            None => ProductTaxCategory::Standard,
            Some(s) => ProductTaxCategory::from_str(s.trim())
                .map_err(|e| format!("Invalid tax_category '{s}': {e}"))?,
        };
        let address: TaxAddress = parse_json(address_json, "shipping_address")?;
        use_handle(handle, |commerce| {
            commerce
                .tax()
                .calculate_for_item(price, qty, cat, &address)
                .map(|d| d.to_string())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get the effective combined tax rate for an address and product category as an exact decimal JSON string.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_get_effective_rate(
    handle: *mut CommerceHandle,
    address_json: *const c_char,
    category: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let address: TaxAddress = parse_json(address_json, "address")?;
        let cat = match cstr_to_opt_string(category) {
            None => ProductTaxCategory::Standard,
            Some(s) => ProductTaxCategory::from_str(s.trim())
                .map_err(|e| format!("Invalid tax_category '{s}': {e}"))?,
        };
        use_handle(handle, |commerce| {
            commerce
                .tax()
                .get_effective_rate(&address, cat)
                .map(|d| d.to_string())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[derive(Deserialize)]
struct CreateTaxJurisdictionFfiInput {
    parent_id: Option<String>,
    name: String,
    code: String,
    level: String,
    country_code: String,
    state_code: Option<String>,
    county: Option<String>,
    city: Option<String>,
    #[serde(default)]
    postal_codes: Vec<String>,
}

/// Create a tax jurisdiction.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_create_jurisdiction(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateTaxJurisdictionFfiInput = parse_json(input_json, "create tax jurisdiction")?;
        let parent_id = parse_opt_uuid(raw.parent_id.as_deref(), "parent_id")?;
        let level = JurisdictionLevel::from_str(raw.level.trim())
            .map_err(|e| format!("Invalid level '{}': {e}", raw.level))?;
        let input = CreateTaxJurisdiction {
            parent_id,
            name: raw.name,
            code: raw.code,
            level,
            country_code: raw.country_code,
            state_code: raw.state_code,
            county: raw.county,
            city: raw.city,
            postal_codes: raw.postal_codes,
        };
        use_handle(handle, |commerce| {
            commerce.tax().create_jurisdiction(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a tax jurisdiction by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_get_jurisdiction(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "jurisdiction_id")?;
        use_handle(handle, |commerce| {
            commerce.tax().get_jurisdiction(uuid).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// Get a tax jurisdiction by code (e.g., "US-CA").
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_get_jurisdiction_by_code(
    handle: *mut CommerceHandle,
    code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let code_str = cstr_to_string(code).ok_or_else(|| "Missing code".to_string())?;
        use_handle(handle, |commerce| {
            commerce.tax().get_jurisdiction_by_code(&code_str).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List tax jurisdictions matching an optional filter JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_list_jurisdictions(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: TaxJurisdictionFilter =
            parse_json_or_default(filter_json, "tax jurisdiction filter")?;
        use_handle(handle, |commerce| {
            commerce.tax().list_jurisdictions(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[derive(Deserialize)]
struct CreateTaxRateFfiInput {
    jurisdiction_id: String,
    tax_type: Option<String>,
    product_category: Option<String>,
    rate: String,
    name: String,
    description: Option<String>,
    is_compound: Option<bool>,
    priority: Option<i32>,
    threshold_min: Option<String>,
    threshold_max: Option<String>,
    fixed_amount: Option<String>,
    effective_from: String,
    effective_to: Option<String>,
}

/// Create an exact-decimal tax rate for a jurisdiction.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_create_rate(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateTaxRateFfiInput = parse_json(input_json, "create tax rate")?;
        let jurisdiction_id = uuid::Uuid::parse_str(raw.jurisdiction_id.trim())
            .map_err(|e| format!("Invalid jurisdiction_id '{}': {e}", raw.jurisdiction_id))?;
        let tax_type = match raw.tax_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => TaxType::SalesTax,
            Some(s) => TaxType::from_str(s).map_err(|e| format!("Invalid tax_type '{s}': {e}"))?,
        };
        let product_category =
            match raw.product_category.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                None => ProductTaxCategory::Standard,
                Some(s) => ProductTaxCategory::from_str(s)
                    .map_err(|e| format!("Invalid product_category '{s}': {e}"))?,
            };
        let rate = parse_decimal_str(&raw.rate, "rate")?;
        let threshold_min = parse_opt_decimal_str(raw.threshold_min.as_deref(), "threshold_min")?;
        let threshold_max = parse_opt_decimal_str(raw.threshold_max.as_deref(), "threshold_max")?;
        let fixed_amount = parse_opt_decimal_str(raw.fixed_amount.as_deref(), "fixed_amount")?;
        let effective_from = parse_date_str(&raw.effective_from, "effective_from")?;
        let effective_to = parse_opt_date_str(raw.effective_to.as_deref(), "effective_to")?;
        let input = CreateTaxRate {
            jurisdiction_id,
            tax_type,
            product_category,
            rate,
            name: raw.name,
            description: raw.description,
            is_compound: raw.is_compound.unwrap_or(false),
            priority: raw.priority.unwrap_or(0),
            threshold_min,
            threshold_max,
            fixed_amount,
            effective_from,
            effective_to,
        };
        use_handle(handle, |commerce| commerce.tax().create_rate(input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

/// Get a tax rate by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_get_rate(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "rate_id")?;
        use_handle(handle, |commerce| commerce.tax().get_rate(uuid).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

/// List tax rates matching an optional filter JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_list_rates(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: TaxRateFilter = parse_json_or_default(filter_json, "tax rate filter")?;
        use_handle(handle, |commerce| commerce.tax().list_rates(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[derive(Deserialize)]
struct CreateTaxExemptionFfiInput {
    customer_id: String,
    exemption_type: String,
    certificate_number: Option<String>,
    issuing_authority: Option<String>,
    #[serde(default)]
    jurisdiction_ids: Vec<String>,
    #[serde(default)]
    exempt_categories: Vec<String>,
    effective_from: String,
    expires_at: Option<String>,
    notes: Option<String>,
}

/// Create a customer tax exemption certificate (initially unverified).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_create_exemption(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateTaxExemptionFfiInput = parse_json(input_json, "create tax exemption")?;
        let customer_id = uuid::Uuid::parse_str(raw.customer_id.trim())
            .map_err(|e| format!("Invalid customer_id '{}': {e}", raw.customer_id))?;
        let exemption_type = ExemptionType::from_str(raw.exemption_type.trim())
            .map_err(|e| format!("Invalid exemption_type '{}': {e}", raw.exemption_type))?;
        let jurisdiction_ids = raw
            .jurisdiction_ids
            .iter()
            .map(|s| {
                uuid::Uuid::parse_str(s.trim())
                    .map_err(|e| format!("Invalid jurisdiction_id '{s}': {e}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let exempt_categories = raw
            .exempt_categories
            .iter()
            .map(|s| {
                ProductTaxCategory::from_str(s.trim())
                    .map_err(|e| format!("Invalid exempt_category '{s}': {e}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let effective_from = parse_date_str(&raw.effective_from, "effective_from")?;
        let expires_at = parse_opt_date_str(raw.expires_at.as_deref(), "expires_at")?;
        let input = CreateTaxExemption {
            customer_id,
            exemption_type,
            certificate_number: raw.certificate_number,
            issuing_authority: raw.issuing_authority,
            jurisdiction_ids,
            exempt_categories,
            effective_from,
            expires_at,
            notes: raw.notes,
        };
        use_handle(handle, |commerce| {
            commerce.tax().create_exemption(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a tax exemption by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_get_exemption(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "exemption_id")?;
        use_handle(handle, |commerce| commerce.tax().get_exemption(uuid).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

/// Get all active tax exemptions for a customer.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_get_customer_exemptions(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(customer_id, "customer_id")?;
        use_handle(handle, |commerce| {
            commerce.tax().get_customer_exemptions(uuid).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Mark a tax exemption certificate as verified (`verified != 0`) or unverified (`0`).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_verify_exemption(
    handle: *mut CommerceHandle,
    id: *const c_char,
    verified: c_int,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "exemption_id")?;
        use_handle(handle, |commerce| {
            commerce.tax().verify_exemption(uuid, verified != 0).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Check whether a customer has a currently effective verified tax exemption.
/// Returns 1 (true), 0 (false), or -1 (error).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_customer_is_exempt(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> c_int {
    let result = (|| {
        let uuid = parse_uuid(customer_id, "customer_id")?;
        use_handle(handle, |commerce| {
            commerce.tax().customer_is_exempt(uuid).map_err(|e| e.to_string())
        })
    })();
    bool_result(result)
}

/// Check whether a customer has a verified tax exemption effective on `date` (YYYY-MM-DD).
/// Returns 1 (true), 0 (false), or -1 (error).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_customer_is_exempt_on(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    date: *const c_char,
) -> c_int {
    let result = (|| {
        let uuid = parse_uuid(customer_id, "customer_id")?;
        let on_date = parse_date_cstr(date, "date")?;
        use_handle(handle, |commerce| {
            commerce.tax().customer_is_exempt_on(uuid, on_date).map_err(|e| e.to_string())
        })
    })();
    bool_result(result)
}

/// Get all applicable tax rates for an address, product category, and effective date (YYYY-MM-DD).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_get_rates_for_address(
    handle: *mut CommerceHandle,
    address_json: *const c_char,
    category: *const c_char,
    date: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let address: TaxAddress = parse_json(address_json, "tax address")?;
        let cat_str = cstr_to_string(category).unwrap_or_else(|| "standard".to_string());
        let prod_cat = ProductTaxCategory::from_str(cat_str.trim())
            .map_err(|e| format!("Invalid product tax category '{cat_str}': {e}"))?;
        let on_date = match cstr_to_opt_string(date)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            Some(raw) => parse_date_str(&raw, "date")?,
            None => chrono::Utc::now().date_naive(),
        };
        use_handle(handle, |commerce| {
            commerce
                .tax()
                .get_rates_for_address(&address, prod_cat, on_date)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get current store tax settings.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_get_settings(handle: *mut CommerceHandle) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| commerce.tax().get_settings().map_err(|e| e.to_string()));
    json_result(result)
}

#[derive(Deserialize)]
struct UpdateTaxSettingsFfiInput {
    enabled: Option<bool>,
    calculation_method: Option<String>,
    compound_method: Option<String>,
    tax_shipping: Option<bool>,
    tax_handling: Option<bool>,
    tax_gift_wrap: Option<bool>,
    origin_address: Option<TaxAddress>,
    default_product_category: Option<String>,
    rounding_mode: Option<String>,
    decimal_places: Option<i32>,
    validate_addresses: Option<bool>,
    tax_provider: Option<String>,
}

/// Update store tax settings (merges supplied fields onto current settings).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_update_settings(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: UpdateTaxSettingsFfiInput = parse_json(input_json, "update tax settings")?;
        let calc_method =
            match raw.calculation_method.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                None => None,
                Some(s) => Some(
                    TaxCalculationMethod::from_str(s)
                        .map_err(|e| format!("Invalid calculation_method '{s}': {e}"))?,
                ),
            };
        let compound_method =
            match raw.compound_method.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                None => None,
                Some(s) => Some(
                    TaxCompoundMethod::from_str(s)
                        .map_err(|e| format!("Invalid compound_method '{s}': {e}"))?,
                ),
            };
        let default_cat = match raw
            .default_product_category
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(s) => Some(
                ProductTaxCategory::from_str(s)
                    .map_err(|e| format!("Invalid default_product_category '{s}': {e}"))?,
            ),
        };
        use_handle(handle, |commerce| {
            let mut settings = commerce.tax().get_settings().map_err(|e| e.to_string())?;
            if let Some(enabled) = raw.enabled {
                settings.enabled = enabled;
            }
            if let Some(method) = calc_method {
                settings.calculation_method = method;
            }
            if let Some(method) = compound_method {
                settings.compound_method = method;
            }
            if let Some(tax_shipping) = raw.tax_shipping {
                settings.tax_shipping = tax_shipping;
            }
            if let Some(tax_handling) = raw.tax_handling {
                settings.tax_handling = tax_handling;
            }
            if let Some(tax_gift_wrap) = raw.tax_gift_wrap {
                settings.tax_gift_wrap = tax_gift_wrap;
            }
            if let Some(origin) = raw.origin_address {
                settings.origin_address = Some(origin);
            }
            if let Some(cat) = default_cat {
                settings.default_product_category = cat;
            }
            if let Some(rounding_mode) = raw.rounding_mode {
                settings.rounding_mode = rounding_mode;
            }
            if let Some(decimal_places) = raw.decimal_places {
                settings.decimal_places = decimal_places;
            }
            if let Some(validate_addresses) = raw.validate_addresses {
                settings.validate_addresses = validate_addresses;
            }
            if let Some(provider) = raw.tax_provider {
                settings.tax_provider = Some(provider);
            }
            commerce.tax().update_settings(settings).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Enable (`enabled != 0`) or disable (`0`) tax calculation.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_set_enabled(
    handle: *mut CommerceHandle,
    enabled: c_int,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.tax().set_enabled(enabled != 0).map_err(|e| e.to_string())
    });
    json_result(result)
}

/// Return whether tax calculation is enabled: 1 (true), 0 (false), or -1 (error).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_tax_is_enabled(handle: *mut CommerceHandle) -> c_int {
    let result =
        use_handle(handle, |commerce| commerce.tax().is_enabled().map_err(|e| e.to_string()));
    bool_result(result)
}

// =============================================================================
// Loyalty & Rewards API (Programs, Accounts, Points & Exact-Decimal Rewards)
// =============================================================================

#[derive(Deserialize)]
struct CreateLoyaltyProgramFfiInput {
    name: String,
    description: Option<String>,
    points_per_dollar: u32,
    #[serde(default)]
    tiers: Vec<LoyaltyTier>,
}

/// Create a loyalty program.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_create_program(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateLoyaltyProgramFfiInput = parse_json(input_json, "create loyalty program")?;
        let input = CreateLoyaltyProgram {
            name: raw.name,
            description: raw.description,
            points_per_dollar: raw.points_per_dollar,
            tiers: raw.tiers,
        };
        use_handle(handle, |commerce| {
            commerce.loyalty().create_program(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a loyalty program by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_get_program(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "program_id")?;
        use_handle(handle, |commerce| {
            commerce.loyalty().get_program(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List all loyalty programs.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_list_programs(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.loyalty().list_programs().map_err(|e| e.to_string())
    });
    json_result(result)
}

/// Enroll a customer in a loyalty program.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_enroll(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    program_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let cust_uuid = parse_uuid(customer_id, "customer_id")?;
        let prog_uuid = parse_uuid(program_id, "program_id")?;
        let input = EnrollCustomer { customer_id: cust_uuid.into(), program_id: prog_uuid.into() };
        use_handle(handle, |commerce| commerce.loyalty().enroll(input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

/// Get a loyalty account by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_get_account(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "account_id")?;
        use_handle(handle, |commerce| {
            commerce.loyalty().get_account(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// Get a loyalty account by customer ID and program ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_get_account_by_customer(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    program_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let cust_uuid = parse_uuid(customer_id, "customer_id")?;
        let prog_uuid = parse_uuid(program_id, "program_id")?;
        use_handle(handle, |commerce| {
            commerce
                .loyalty()
                .get_account_by_customer(cust_uuid.into(), prog_uuid.into())
                .map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List loyalty accounts matching an optional filter JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_list_accounts(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: LoyaltyAccountFilter =
            parse_json_or_default(filter_json, "loyalty account filter")?;
        use_handle(handle, |commerce| {
            commerce.loyalty().list_accounts(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[derive(Deserialize)]
struct AdjustPointsFfiInput {
    account_id: String,
    points: i64,
    transaction_type: String,
    reference_id: Option<String>,
    description: Option<String>,
}

/// Earn, redeem, or adjust points on a loyalty account.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_adjust_points(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: AdjustPointsFfiInput = parse_json(input_json, "adjust loyalty points")?;
        let account_uuid = uuid::Uuid::parse_str(raw.account_id.trim())
            .map_err(|e| format!("Invalid account_id '{}': {e}", raw.account_id))?;
        let transaction_type = LoyaltyTransactionType::from_str(raw.transaction_type.trim())
            .map_err(|e| format!("Invalid transaction_type '{}': {e}", raw.transaction_type))?;
        let input = AdjustPoints {
            account_id: account_uuid.into(),
            points: raw.points,
            transaction_type,
            reference_id: raw.reference_id,
            description: raw.description,
        };
        use_handle(handle, |commerce| {
            commerce.loyalty().adjust_points(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get points transaction history for a loyalty account (`limit <= 0` uses default limit).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_get_transactions(
    handle: *mut CommerceHandle,
    account_id: *const c_char,
    limit: c_int,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(account_id, "account_id")?;
        let lim = u32::try_from(limit).ok().filter(|&n| n > 0);
        use_handle(handle, |commerce| {
            commerce.loyalty().get_transactions(uuid.into(), lim).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[derive(Deserialize)]
struct CreateRewardFfiInput {
    program_id: String,
    name: String,
    description: Option<String>,
    points_cost: u64,
    reward_type: String,
    value: Option<String>,
}

/// Create a catalog reward with an optional exact-decimal monetary `value`.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_create_reward(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateRewardFfiInput = parse_json(input_json, "create reward")?;
        let program_uuid = uuid::Uuid::parse_str(raw.program_id.trim())
            .map_err(|e| format!("Invalid program_id '{}': {e}", raw.program_id))?;
        let reward_type = RewardType::from_str(raw.reward_type.trim())
            .map_err(|e| format!("Invalid reward_type '{}': {e}", raw.reward_type))?;
        let value = parse_opt_decimal_str(raw.value.as_deref(), "value")?;
        let input = CreateReward {
            program_id: program_uuid.into(),
            name: raw.name,
            description: raw.description,
            points_cost: raw.points_cost,
            reward_type,
            value,
        };
        use_handle(handle, |commerce| {
            commerce.loyalty().create_reward(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a reward by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_get_reward(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "reward_id")?;
        use_handle(handle, |commerce| {
            commerce.loyalty().get_reward(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List rewards matching an optional filter JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_list_rewards(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: RewardFilter = parse_json_or_default(filter_json, "reward filter")?;
        use_handle(handle, |commerce| {
            commerce.loyalty().list_rewards(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Delete a reward by ID. Returns 0 on success, -1 on error.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_delete_reward(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let uuid = parse_uuid(id, "reward_id")?;
        use_handle(handle, |commerce| {
            commerce.loyalty().delete_reward(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}
