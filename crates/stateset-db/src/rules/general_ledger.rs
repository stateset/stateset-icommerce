//! Backend-agnostic general ledger rules shared by the SQLite and Postgres repositories.

use stateset_core::{CommerceError, JournalEntry, JournalEntryStatus, Result};
use uuid::Uuid;

/// Families where one journal entry per source document is an invariant.
/// Recognition and depreciation post many entries per document and are
/// deliberately excluded. The returned key feeds the unique
/// `gl_journal_entries.source_document_key` backstop index.
pub(crate) fn source_document_key(
    source_document_type: Option<&str>,
    source_document_id: Option<Uuid>,
) -> Option<String> {
    const SINGLE_ENTRY_TYPES: &[&str] = &[
        "invoice",
        "payment",
        "invoice_direct_payment",
        "bill",
        "bill_payment",
        "cost_transaction",
        "write_off",
        "period_close",
        "reversal",
        "fx_revaluation",
        "ar_fx_settlement",
        "ap_fx_settlement",
        "credit_memo",
        "fixed_asset_acquisition",
        "fixed_asset_disposal",
        "fixed_asset_proceeds",
        "revenue_contract_cancellation",
        "refund",
        "merchant_event",
    ];
    match (source_document_type, source_document_id) {
        (Some(kind), Some(id)) if SINGLE_ENTRY_TYPES.contains(&kind) => {
            Some(format!("{kind}:{id}"))
        }
        _ => None,
    }
}

/// Source-document families owned by subledgers or automated ledger workflows.
///
/// Entries in these families may not be voided or reversed directly through
/// manual GL endpoints — doing so would desynchronize the GL from the live
/// subledger document. Instead, void/cancel/reverse the source document (or
/// call `reclose_period` for `period_close` entries).
pub(crate) fn is_subledger_owned_source(source_document_type: Option<&str>) -> bool {
    const SUBLEDGER_OWNED_TYPES: &[&str] = &[
        "invoice",
        "payment",
        "invoice_direct_payment",
        "refund",
        "bill",
        "bill_payment",
        "credit_memo",
        "write_off",
        "cost_transaction",
        "revenue_recognition",
        "revenue_contract_cancellation",
        "fixed_asset_acquisition",
        "fixed_asset_depreciation",
        "fixed_asset_disposal",
        "fixed_asset_proceeds",
        "fx_revaluation",
        "ar_fx_settlement",
        "ap_fx_settlement",
        "period_close",
        "reversal",
    ];
    source_document_type.is_some_and(|kind| SUBLEDGER_OWNED_TYPES.contains(&kind))
}

/// Guard direct manual voiding or reversal of a journal entry.
pub(crate) fn guard_manual_mutation(
    entry: &JournalEntry,
    action: &str,
    allow_sourced: bool,
) -> Result<()> {
    if !allow_sourced && is_subledger_owned_source(entry.source_document_type.as_deref()) {
        let kind = entry.source_document_type.as_deref().unwrap_or("source");
        return Err(CommerceError::Conflict(format!(
            "Cannot {action} a subledger-linked ({kind}) journal entry directly; void or reverse the source document instead"
        )));
    }
    Ok(())
}

/// Verify an existing source-linked journal entry can be returned by idempotent
/// `auto_post_*` calls. Only `Posted` entries represent an active posting;
/// `Draft` or `Reversed` entries fail closed with `Conflict` rather than
/// silently returning an unposted or netted-out entry as success.
pub(crate) fn ensure_auto_post_reusable(existing: JournalEntry) -> Result<JournalEntry> {
    match existing.status {
        JournalEntryStatus::Posted => Ok(existing),
        JournalEntryStatus::Draft => Err(CommerceError::Conflict(format!(
            "Source document has an unposted draft journal entry ({}); post or void it before auto-posting",
            existing.entry_number
        ))),
        JournalEntryStatus::Reversed => Err(CommerceError::Conflict(format!(
            "Source document journal entry ({}) was reversed and requires reconciliation before re-posting",
            existing.entry_number
        ))),
        JournalEntryStatus::Voided => Err(CommerceError::Conflict(format!(
            "Source document journal entry ({}) is voided",
            existing.entry_number
        ))),
        _ => Err(CommerceError::Conflict(format!(
            "Source document journal entry ({}) is in non-reusable status {}",
            existing.entry_number, existing.status
        ))),
    }
}
