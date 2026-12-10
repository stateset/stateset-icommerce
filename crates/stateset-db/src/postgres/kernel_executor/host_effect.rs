use super::*;
use crate::kernel::host_effect::{
    self as host, AGGREGATE, HostReceipt, IntentCommand, KernelHostEffects, ReconcileCommand,
};
use crate::kernel::{GuardRejection, verify_sealed_receipt};
use serde_json::json;
use stateset_core::{HostEffectBegin, HostEffectFinish};

async fn current_record(
    tx: &mut sqlx::PgConnection,
    key: &str,
) -> Result<Option<KernelReceiptRecord>> {
    let record = receipt_by_idempotency_key_tx(&mut *tx, key).await?;
    let latest: Option<String> = sqlx::query_scalar(
        "SELECT audit_hash FROM kernel_receipt_audit_log
             WHERE idempotency_key = $1 ORDER BY sequence DESC LIMIT 1",
    )
    .bind(key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(pg_err)?;
    host::check_head(key, record.as_ref(), latest.as_deref())?;
    if let Some(existing) = &record {
        let audit = sealed_audit_entry_tx(&mut *tx, existing).await?;
        verify_sealed_receipt(existing, audit.as_ref())?;
    }
    Ok(record)
}

impl PgKernelExecutor {
    pub async fn begin_kernel_host_effect_async(
        &self,
        command: &IntentCommand,
    ) -> Result<HostEffectBegin> {
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        let run = host::prepare(command, &self.policy)?;

        let existing = current_record(&mut tx, &command.idempotency_key).await?;
        let replay = if let Some(existing) = existing {
            let audit = sealed_audit_entry_tx(&mut tx, &existing).await?;
            match resolve_replay(command, &run.request_hash, existing, audit.as_ref(), AGGREGATE)? {
                Replay::Return(receipt) => Some(receipt),
                Replay::Promote => None,
            }
        } else {
            None
        };
        let result = if let Some(receipt) = replay {
            HostEffectBegin { receipt, claim_token: None }
        } else if let Some(mut receipt) = run.guard_receipt() {
            append_receipt(&mut tx, &run.request_hash, &mut receipt).await?;
            HostEffectBegin { receipt, claim_token: None }
        } else {
            let (mut claim, event) = host::start(&run);
            if let Some(event) = event {
                append_kernel_event_tx(&mut tx, &event).await?;
            }
            append_receipt(&mut tx, &run.request_hash, &mut claim.receipt).await?;
            claim
        };
        tx.commit().await.map_err(pg_err)?;
        Ok(result)
    }

    pub async fn finish_kernel_host_effect_async(
        &self,
        command: &IntentCommand,
        confirmation: &HostEffectFinish,
    ) -> Result<HostReceipt> {
        let run = host::prepare(command, &self.policy)?;
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;

        let original = current_record(&mut tx, &command.idempotency_key)
            .await?
            .ok_or(CommerceError::NotFound)?;
        let hash = original.request_hash.clone();
        if hash != run.request_hash {
            return Err(CommerceError::NotPermitted(
                "Host confirmation does not match its authorized intent".into(),
            ));
        }
        let prior: HostReceipt = serde_json::from_value(original.receipt)
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let result = if host::authorize_finish(command, &prior, confirmation)? {
            let event = run.event(
                "host_effect.observed.v1",
                AGGREGATE,
                command.command_id.to_string(),
                json!({"evidence":&confirmation.evidence}),
            );
            append_kernel_event_tx(&mut tx, &event).await?;
            let mut completed = host::complete(prior, &confirmation.evidence, event.id)?;
            append_receipt(&mut tx, &hash, &mut completed).await?;
            completed
        } else {
            prior
        };
        tx.commit().await.map_err(pg_err)?;
        Ok(result)
    }

    pub async fn reconcile_kernel_host_effect_async(
        &self,
        command: &ReconcileCommand,
    ) -> Result<ExecutionReceipt<Uuid>> {
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        let mut keys =
            [command.idempotency_key.as_str(), command.payload.original_idempotency_key.as_str()];
        keys.sort_unstable();
        for key in keys {
            lock_kernel_idempotency_pg(tx.as_mut(), key).await?;
        }
        let run = host::prepare_reconciliation(command, &self.policy)?;

        current_record(&mut tx, &command.idempotency_key).await?;
        let already =
            settled_receipt_tx(&mut tx, command, &run, &run.request_hash, AGGREGATE).await?;
        let result = if let Some(receipt) = already {
            receipt
        } else {
            let p = &command.payload;
            let original = current_record(&mut tx, &p.original_idempotency_key).await?;
            let original =
                original.filter(|r| stateset_core::is_kernel_host_command(&r.command_type));
            let prior = original
                .as_ref()
                .map(|r| serde_json::from_value::<HostReceipt>(r.receipt.clone()))
                .transpose()
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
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
                append_kernel_event_tx(&mut tx, &event).await?;
                let mut completed = host::complete(prior, &p.evidence, event.id)?;
                append_receipt(&mut tx, &original.request_hash, &mut completed).await?;
                run.succeeded(completed.receipt_id, Some(id), None, None, vec![event.id])
            } else {
                return Err(CommerceError::Internal("Missing verified host effect".into()));
            };
            append_receipt(&mut tx, &run.request_hash, &mut receipt).await?;
            receipt
        };
        tx.commit().await.map_err(pg_err)?;
        Ok(result)
    }
}

impl KernelHostEffects for PgKernelExecutor {
    fn begin(&self, command: &IntentCommand) -> Result<HostEffectBegin> {
        crate::postgres::block_on(self.begin_kernel_host_effect_async(command))
    }
    fn finish(
        &self,
        command: &IntentCommand,
        confirmation: &HostEffectFinish,
    ) -> Result<HostReceipt> {
        crate::postgres::block_on(self.finish_kernel_host_effect_async(command, confirmation))
    }
    fn reconcile(&self, command: &ReconcileCommand) -> Result<ExecutionReceipt<Uuid>> {
        crate::postgres::block_on(self.reconcile_kernel_host_effect_async(command))
    }
}
