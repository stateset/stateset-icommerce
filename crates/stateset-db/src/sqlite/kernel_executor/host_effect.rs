use super::*;
use crate::kernel::host_effect::{
    self as host, AGGREGATE, HostReceipt, IntentCommand, KernelHostEffects, ReconcileCommand,
};
use crate::kernel::{GuardRejection, verify_sealed_receipt};
use serde_json::json;
use stateset_core::{HostEffectBegin, HostEffectFinish};

fn current_record(
    tx: &rusqlite::Transaction<'_>,
    key: &str,
) -> rusqlite::Result<Option<KernelReceiptRecord>> {
    let record = receipt_by_idempotency_key_tx(tx, key)?;
    let latest: Option<String> = tx
        .query_row(
            "SELECT audit_hash FROM kernel_receipt_audit_log
             WHERE idempotency_key = ? ORDER BY sequence DESC LIMIT 1",
            [key],
            |row| row.get(0),
        )
        .optional()?;
    host::check_head(key, record.as_ref(), latest.as_deref()).map_err(to_sql_err)?;
    if let Some(existing) = &record {
        let audit = sealed_audit_entry_tx(tx, existing)?;
        verify_sealed_receipt(existing, audit.as_ref()).map_err(to_sql_err)?;
    }
    Ok(record)
}

impl SqliteKernelExecutor {
    pub fn begin_kernel_host_effect(&self, command: &IntentCommand) -> Result<HostEffectBegin> {
        with_immediate_transaction(&self.pool, |tx| {
            let run = host::prepare(command, &self.policy).map_err(to_sql_err)?;
            let existing = current_record(tx, &command.idempotency_key)?;
            let replay = if let Some(existing) = existing {
                let audit = sealed_audit_entry_tx(tx, &existing)?;
                match resolve_replay(
                    command,
                    &run.request_hash,
                    existing,
                    audit.as_ref(),
                    AGGREGATE,
                )
                .map_err(to_sql_err)?
                {
                    Replay::Return(receipt) => Some(receipt),
                    Replay::Promote => None,
                }
            } else {
                None
            };
            let result = if let Some(receipt) = replay {
                HostEffectBegin { receipt, claim_token: None }
            } else if let Some(mut receipt) = run.guard_receipt() {
                append_receipt(tx, &run.request_hash, &mut receipt)?;
                HostEffectBegin { receipt, claim_token: None }
            } else {
                let (mut claim, event) = host::start(&run);
                if let Some(event) = event {
                    append_kernel_event_tx(tx, &event)?;
                }
                append_receipt(tx, &run.request_hash, &mut claim.receipt)?;
                claim
            };
            Ok(result)
        })
    }

    pub fn finish_kernel_host_effect(
        &self,
        command: &IntentCommand,
        confirmation: &HostEffectFinish,
    ) -> Result<HostReceipt> {
        let run = host::prepare(command, &self.policy)?;
        with_immediate_transaction(&self.pool, |tx| {
            let original = current_record(tx, &command.idempotency_key)?
                .ok_or(CommerceError::NotFound)
                .map_err(to_sql_err)?;
            let hash = original.request_hash.clone();
            if hash != run.request_hash {
                return Err(to_sql_err(CommerceError::NotPermitted(
                    "Host confirmation does not match its authorized intent".into(),
                )));
            }
            let prior: HostReceipt = serde_json::from_value(original.receipt)
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))
                .map_err(to_sql_err)?;
            let result =
                if host::authorize_finish(command, &prior, confirmation).map_err(to_sql_err)? {
                    let event = run.event(
                        "host_effect.observed.v1",
                        AGGREGATE,
                        command.command_id.to_string(),
                        json!({"evidence":&confirmation.evidence}),
                    );
                    append_kernel_event_tx(tx, &event)?;
                    let mut completed = host::complete(prior, &confirmation.evidence, event.id)
                        .map_err(to_sql_err)?;
                    append_receipt(tx, &hash, &mut completed)?;
                    completed
                } else {
                    prior
                };
            Ok(result)
        })
    }

    pub fn reconcile_kernel_host_effect(
        &self,
        command: &ReconcileCommand,
    ) -> Result<ExecutionReceipt<Uuid>> {
        with_immediate_transaction(&self.pool, |tx| {
            let run = host::prepare_reconciliation(command, &self.policy).map_err(to_sql_err)?;
            current_record(tx, &command.idempotency_key)?;
            let already = settled_receipt_tx(tx, command, &run, &run.request_hash, AGGREGATE)?;
            let result = if let Some(receipt) = already {
                receipt
            } else {
                let p = &command.payload;
                let original = current_record(tx, &p.original_idempotency_key)?;
                let original =
                    original.filter(|r| stateset_core::is_kernel_host_command(&r.command_type));
                let prior = original
                    .as_ref()
                    .map(|r| serde_json::from_value::<HostReceipt>(r.receipt.clone()))
                    .transpose()
                    .map_err(|e| CommerceError::DatabaseError(e.to_string()))
                    .map_err(to_sql_err)?;
                let decision = prior.as_ref().map_or_else(
                    || {
                        Some(GuardRejection::never(
                            "kernel.host_effect_not_found",
                            "No host effect matches the operator scope",
                        ))
                    },
                    |r| host::reconciliation_error(&run, r),
                );
                let mut receipt = if let Some(error) = decision {
                    run.rejected_by(&error)
                } else if run.is_preview() {
                    run.previewed()
                } else if let (Some(prior), Some(original)) = (prior, original) {
                    let id = prior.command_id.to_string();
                    let event = run.event(
                        "host_effect.reconciled.v1",
                        AGGREGATE,
                        &id,
                        json!({"original_receipt_id": p.expected_receipt_id,"evidence":p.evidence}),
                    );
                    append_kernel_event_tx(tx, &event)?;
                    let mut completed =
                        host::complete(prior, &p.evidence, event.id).map_err(to_sql_err)?;
                    append_receipt(tx, &original.request_hash, &mut completed)?;
                    run.succeeded(completed.receipt_id, Some(id), None, None, vec![event.id])
                } else {
                    return Err(to_sql_err(CommerceError::Internal(
                        "Missing verified host effect".into(),
                    )));
                };
                append_receipt(tx, &run.request_hash, &mut receipt)?;
                receipt
            };
            Ok(result)
        })
    }
}

impl KernelHostEffects for SqliteKernelExecutor {
    fn begin(&self, command: &IntentCommand) -> Result<HostEffectBegin> {
        self.begin_kernel_host_effect(command)
    }
    fn finish(
        &self,
        command: &IntentCommand,
        confirmation: &HostEffectFinish,
    ) -> Result<HostReceipt> {
        self.finish_kernel_host_effect(command, confirmation)
    }
    fn reconcile(&self, command: &ReconcileCommand) -> Result<ExecutionReceipt<Uuid>> {
        self.reconcile_kernel_host_effect(command)
    }
}
