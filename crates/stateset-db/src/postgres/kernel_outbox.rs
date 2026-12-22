use crate::kernel::SealedAuditEntry;
use crate::kernel_outbox::{
    AnchoredPqFinalityCheckpoint, KernelAuditBundle, KernelAuditBundleEntry, KernelAuditCheckpoint,
    KernelAuditVerification, KernelOutboxEvent, KernelOutboxHealth, KernelReceiptRecord,
    PqFinalityAnchorResult, audit_checkpoint_hash_is_valid, build_audit_bundle,
    build_audit_checkpoint, receipt_audit_hash, validate_pq_finality_anchor,
};
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use stateset_core::{CommerceError, Result};
use uuid::Uuid;

#[derive(Debug, FromRow)]
struct KernelOutboxRow {
    id: Uuid,
    event_type: String,
    aggregate_type: String,
    aggregate_id: String,
    payload: Value,
    command_id: Option<Uuid>,
    idempotency_key: Option<String>,
    principal_type: Option<String>,
    principal_id: Option<String>,
    correlation_id: Option<Uuid>,
    causation_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    published_at: Option<DateTime<Utc>>,
    attempts: i32,
    last_error: Option<String>,
    lease_owner: Option<String>,
    lease_expires_at: Option<DateTime<Utc>>,
    next_attempt_at: Option<DateTime<Utc>>,
    dead_lettered_at: Option<DateTime<Utc>>,
    tier: String,
}

#[derive(Debug, FromRow)]
struct KernelReceiptRow {
    command_id: Uuid,
    idempotency_key: String,
    command_type: String,
    contract_version: String,
    request_hash: String,
    status: String,
    receipt: Value,
    created_at: DateTime<Utc>,
    completed_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct KernelAuditRow {
    sequence: i64,
    request_hash: String,
    previous_audit_hash: Option<String>,
    audit_hash: String,
    receipt: Value,
}

#[derive(Debug, FromRow)]
struct MaterializedReceiptAuditRow {
    receipt: Value,
    request_hash: String,
    sequence: Option<i64>,
    audit_receipt: Option<Value>,
    audit_request_hash: Option<String>,
}

impl From<KernelReceiptRow> for KernelReceiptRecord {
    fn from(row: KernelReceiptRow) -> Self {
        Self {
            command_id: row.command_id,
            idempotency_key: row.idempotency_key,
            command_type: row.command_type,
            contract_version: row.contract_version,
            request_hash: row.request_hash,
            status: row.status,
            receipt: row.receipt,
            created_at: row.created_at,
            completed_at: row.completed_at,
        }
    }
}

pub(crate) async fn receipt_by_idempotency_key_tx(
    tx: &mut sqlx::PgConnection,
    key: &str,
) -> Result<Option<KernelReceiptRecord>> {
    sqlx::query_as::<_, KernelReceiptRow>(
        "SELECT command_id, idempotency_key, command_type, contract_version,
                request_hash, status, receipt, created_at, completed_at
         FROM kernel_receipts WHERE idempotency_key = $1 FOR UPDATE",
    )
    .bind(key)
    .fetch_optional(tx)
    .await
    .map(|row| row.map(Into::into))
    .map_err(|error| CommerceError::DatabaseError(error.to_string()))
}

/// Async consumer API for PostgreSQL's durable kernel outbox.
#[derive(Debug, Clone)]
pub struct PgKernelOutboxRepository {
    pool: PgPool,
}

impl PgKernelOutboxRepository {
    pub(crate) const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Return unpublished events in deterministic delivery order.
    pub async fn pending_async(&self, limit: u32) -> Result<Vec<KernelOutboxEvent>> {
        let rows = sqlx::query_as::<_, KernelOutboxRow>(
            "SELECT id, event_type, aggregate_type, aggregate_id, payload, command_id,
                    idempotency_key, principal_type, principal_id, correlation_id,
                    causation_id, created_at, published_at, attempts, last_error,
                    lease_owner, lease_expires_at, next_attempt_at, dead_lettered_at, tier
             FROM kernel_outbox WHERE published_at IS NULL AND dead_lettered_at IS NULL
               AND (next_attempt_at IS NULL OR next_attempt_at <= NOW())
               AND (lease_expires_at IS NULL OR lease_expires_at <= NOW())
             ORDER BY created_at, id LIMIT $1",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        rows.into_iter()
            .map(|row| {
                Ok(KernelOutboxEvent {
                    id: row.id,
                    event_type: row.event_type,
                    aggregate_type: row.aggregate_type,
                    aggregate_id: row.aggregate_id,
                    payload: row.payload,
                    command_id: row.command_id,
                    idempotency_key: row.idempotency_key,
                    principal_type: row.principal_type,
                    principal_id: row.principal_id,
                    correlation_id: row.correlation_id,
                    causation_id: row.causation_id,
                    created_at: row.created_at,
                    published_at: row.published_at,
                    attempts: u32::try_from(row.attempts).map_err(|error| {
                        CommerceError::DatabaseError(format!(
                            "invalid kernel outbox attempt count: {error}"
                        ))
                    })?,
                    last_error: row.last_error,
                    lease_owner: row.lease_owner,
                    lease_expires_at: row.lease_expires_at,
                    next_attempt_at: row.next_attempt_at,
                    dead_lettered_at: row.dead_lettered_at,
                    tier: row.tier,
                })
            })
            .collect()
    }

    /// Atomically lease deliverable events using `SKIP LOCKED`. Each batch returns
    /// a fresh opaque `lease_owner` token; use it, not the worker label, to settle.
    pub async fn claim_pending_async(
        &self,
        worker_id: &str,
        limit: u32,
        lease_seconds: u32,
    ) -> Result<Vec<KernelOutboxEvent>> {
        if worker_id.trim().is_empty()
            || worker_id.contains('\0')
            || lease_seconds == 0
            || lease_seconds > i32::MAX as u32
        {
            return Err(CommerceError::ValidationError(
                "worker_id and a positive lease duration are required".into(),
            ));
        }
        let lease_token = format!("{worker_id}:{}", Uuid::new_v4());
        let rows = sqlx::query_as::<_, KernelOutboxRow>(
            "WITH claimable AS (
                SELECT id FROM kernel_outbox
                WHERE published_at IS NULL AND dead_lettered_at IS NULL
                  AND (next_attempt_at IS NULL OR next_attempt_at <= NOW())
                  AND (lease_expires_at IS NULL OR lease_expires_at <= NOW())
                ORDER BY created_at, id
                FOR UPDATE SKIP LOCKED LIMIT $1
             )
             UPDATE kernel_outbox o
             SET lease_owner = $2,
                 lease_expires_at = NOW() + make_interval(secs => $3)
             FROM claimable c WHERE o.id = c.id
             RETURNING o.id, o.event_type, o.aggregate_type, o.aggregate_id, o.payload,
                 o.command_id, o.idempotency_key, o.principal_type, o.principal_id,
                 o.correlation_id, o.causation_id, o.created_at, o.published_at,
                 o.attempts, o.last_error, o.lease_owner, o.lease_expires_at,
                 o.next_attempt_at, o.dead_lettered_at, o.tier",
        )
        .bind(i64::from(limit))
        .bind(&lease_token)
        .bind(
            i32::try_from(lease_seconds)
                .map_err(|e| CommerceError::ValidationError(e.to_string()))?,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        rows.into_iter().map(row_to_event).collect()
    }

    /// Acknowledge a leased event only with the returned, unexpired `lease_owner` token.
    pub async fn mark_published_by_async(&self, id: Uuid, lease_token: &str) -> Result<bool> {
        let result = sqlx::query(
            "UPDATE kernel_outbox SET published_at = NOW(), last_error = NULL,
                    lease_owner = NULL, lease_expires_at = NULL
             WHERE id = $1 AND lease_owner = $2 AND published_at IS NULL
               AND dead_lettered_at IS NULL AND lease_expires_at > clock_timestamp()",
        )
        .bind(id)
        .bind(lease_token)
        .execute(&self.pool)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(result.rows_affected() == 1)
    }

    /// Release a failed lease, schedule retry, or dead-letter after `max_attempts`.
    pub async fn record_failure_by_async(
        &self,
        id: Uuid,
        lease_token: &str,
        error: &str,
        retry_after_seconds: u32,
        max_attempts: u32,
    ) -> Result<bool> {
        if max_attempts == 0 {
            return Err(CommerceError::ValidationError("max_attempts must be positive".into()));
        }
        let retry = i32::try_from(retry_after_seconds)
            .map_err(|e| CommerceError::ValidationError(e.to_string()))?;
        let max = i32::try_from(max_attempts)
            .map_err(|e| CommerceError::ValidationError(e.to_string()))?;
        let result = sqlx::query(
            "UPDATE kernel_outbox SET attempts = attempts + 1, last_error = $1,
                    lease_owner = NULL, lease_expires_at = NULL,
                    next_attempt_at = CASE WHEN attempts + 1 >= $2 THEN NULL
                                           ELSE NOW() + make_interval(secs => $3) END,
                    dead_lettered_at = CASE WHEN attempts + 1 >= $2 THEN NOW() ELSE NULL END
             WHERE id = $4 AND lease_owner = $5 AND published_at IS NULL
               AND dead_lettered_at IS NULL AND lease_expires_at > clock_timestamp()",
        )
        .bind(error)
        .bind(max)
        .bind(retry)
        .bind(id)
        .bind(lease_token)
        .execute(&self.pool)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(result.rows_affected() == 1)
    }

    /// Inspect dead-lettered events without making them deliverable.
    pub async fn dead_letters_async(&self, limit: u32) -> Result<Vec<KernelOutboxEvent>> {
        let rows = sqlx::query_as::<_, KernelOutboxRow>(
            "SELECT id, event_type, aggregate_type, aggregate_id, payload, command_id,
                    idempotency_key, principal_type, principal_id, correlation_id,
                    causation_id, created_at, published_at, attempts, last_error,
                    lease_owner, lease_expires_at, next_attempt_at, dead_lettered_at, tier
             FROM kernel_outbox WHERE dead_lettered_at IS NOT NULL
             ORDER BY dead_lettered_at, id LIMIT $1",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        rows.into_iter().map(row_to_event).collect()
    }

    /// Explicitly return a dead letter to the ready queue.
    pub async fn redrive_dead_letter_async(&self, id: Uuid, reset_attempts: bool) -> Result<bool> {
        let result = sqlx::query(
            "UPDATE kernel_outbox SET dead_lettered_at = NULL, next_attempt_at = NOW(),
                    attempts = CASE WHEN $1 THEN 0 ELSE attempts END, last_error = NULL
             WHERE id = $2 AND dead_lettered_at IS NOT NULL",
        )
        .bind(reset_attempts)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(result.rows_affected() == 1)
    }

    /// Count delivery states for health checks and metrics exporters.
    pub async fn delivery_health_async(&self) -> Result<KernelOutboxHealth> {
        let counts: (i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
                COUNT(*) FILTER (WHERE published_at IS NULL AND dead_lettered_at IS NULL
                    AND (next_attempt_at IS NULL OR next_attempt_at <= NOW())
                    AND (lease_expires_at IS NULL OR lease_expires_at <= NOW())),
                COUNT(*) FILTER (WHERE published_at IS NULL AND lease_expires_at > NOW()),
                COUNT(*) FILTER (WHERE published_at IS NULL AND dead_lettered_at IS NULL AND next_attempt_at > NOW()),
                COUNT(*) FILTER (WHERE dead_lettered_at IS NOT NULL),
                COUNT(*) FILTER (WHERE published_at IS NOT NULL)
             FROM kernel_outbox",
        ).fetch_one(&self.pool).await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(KernelOutboxHealth {
            ready: u64::try_from(counts.0)
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?,
            leased: u64::try_from(counts.1)
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?,
            delayed: u64::try_from(counts.2)
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?,
            dead_lettered: u64::try_from(counts.3)
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?,
            published: u64::try_from(counts.4)
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?,
        })
    }

    /// Acknowledge an unleased, never-scheduled event. Use the token API for claims.
    pub async fn mark_published_async(&self, id: Uuid) -> Result<()> {
        let result = sqlx::query(
            "UPDATE kernel_outbox SET published_at = NOW(), last_error = NULL WHERE id = $1 AND published_at IS NULL AND lease_owner IS NULL
             AND lease_expires_at IS NULL AND next_attempt_at IS NULL AND dead_lettered_at IS NULL",
        )
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        if result.rows_affected() != 1 {
            return Err(CommerceError::OptimisticLockFailure);
        }
        Ok(())
    }

    /// Record failure for an unleased, never-scheduled event. Use the token API for claims.
    pub async fn record_failure_async(&self, id: Uuid, error: &str) -> Result<()> {
        let result = sqlx::query(
            "UPDATE kernel_outbox SET attempts = attempts + 1, last_error = $1 WHERE id = $2 AND published_at IS NULL AND lease_owner IS NULL
             AND lease_expires_at IS NULL AND next_attempt_at IS NULL AND dead_lettered_at IS NULL",
        )
        .bind(error)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|db_error| CommerceError::DatabaseError(db_error.to_string()))?;
        if result.rows_affected() != 1 {
            return Err(CommerceError::OptimisticLockFailure);
        }
        Ok(())
    }

    /// Load the final receipt associated with a retry key.
    pub async fn receipt_by_idempotency_key_async(
        &self,
        key: &str,
    ) -> Result<Option<KernelReceiptRecord>> {
        sqlx::query_as::<_, KernelReceiptRow>(
            "SELECT command_id, idempotency_key, command_type, contract_version,
                    request_hash, status, receipt, created_at, completed_at
             FROM kernel_receipts WHERE idempotency_key = $1",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(Into::into))
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))
    }

    /// Recompute every receipt link and report the first broken chain position.
    pub async fn verify_audit_chain_async(&self) -> Result<KernelAuditVerification> {
        let rows = sqlx::query_as::<_, KernelAuditRow>(
            "SELECT sequence, request_hash, previous_audit_hash, audit_hash, receipt
             FROM kernel_receipt_audit_log ORDER BY sequence",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        let mut previous: Option<String> = None;
        let mut entries = 0_u64;
        for row in rows {
            entries += 1;
            let computed = receipt_audit_hash(previous.as_deref(), &row.request_hash, &row.receipt)
                .map_err(CommerceError::DatabaseError)?;
            if row.previous_audit_hash != previous || row.audit_hash != computed {
                return Ok(KernelAuditVerification {
                    valid: false,
                    entries,
                    head_hash: previous,
                    first_invalid_sequence: Some(row.sequence),
                });
            }
            previous = Some(row.audit_hash);
        }
        let materialized = sqlx::query_as::<_, MaterializedReceiptAuditRow>(
            "SELECT r.receipt, r.request_hash, a.sequence,
                    a.receipt AS audit_receipt, a.request_hash AS audit_request_hash
             FROM kernel_receipts r
             LEFT JOIN kernel_receipt_audit_log a
               ON a.audit_hash = r.receipt->>'audit_hash'",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        for row in materialized {
            let mut unsealed = row.receipt;
            if let Some(object) = unsealed.as_object_mut() {
                object.insert("audit_hash".into(), Value::Null);
            }
            if row.sequence.is_none()
                || row.audit_request_hash.as_deref() != Some(row.request_hash.as_str())
                || row.audit_receipt.as_ref() != Some(&unsealed)
            {
                return Ok(KernelAuditVerification {
                    valid: false,
                    entries,
                    head_hash: previous,
                    first_invalid_sequence: Some(row.sequence.unwrap_or(0)),
                });
            }
        }
        Ok(KernelAuditVerification {
            valid: true,
            entries,
            head_hash: previous,
            first_invalid_sequence: None,
        })
    }

    /// Export the full audit chain as a portable bundle that any party can
    /// verify offline with `verify_audit_bundle`. Read-only; refuses to
    /// export an invalid chain.
    pub async fn export_audit_bundle_async(&self) -> Result<KernelAuditBundle> {
        let verification = self.verify_audit_chain_async().await?;
        if !verification.valid {
            return Err(CommerceError::ValidationError(
                "cannot export an invalid kernel audit chain".into(),
            ));
        }
        let rows = sqlx::query_as::<_, KernelAuditRow>(
            "SELECT sequence, request_hash, previous_audit_hash, audit_hash, receipt
             FROM kernel_receipt_audit_log ORDER BY sequence",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        let entries = rows
            .into_iter()
            .map(|row| KernelAuditBundleEntry {
                sequence: row.sequence,
                request_hash: row.request_hash,
                previous_audit_hash: row.previous_audit_hash,
                audit_hash: row.audit_hash,
                receipt: row.receipt,
            })
            .collect();
        build_audit_bundle(entries, &verification).map_err(CommerceError::ValidationError)
    }

    /// Create a portable checkpoint for publication outside this database.
    pub async fn audit_checkpoint_async(&self) -> Result<KernelAuditCheckpoint> {
        build_audit_checkpoint(&self.verify_audit_chain_async().await?)
            .map_err(CommerceError::ValidationError)
    }

    /// Verify an externally retained checkpoint against the complete local
    /// chain. Checkpoints remain valid after newer receipts are appended.
    pub async fn verify_audit_checkpoint_async(
        &self,
        checkpoint: &KernelAuditCheckpoint,
    ) -> Result<bool> {
        if checkpoint.contract_version != "1.0"
            || checkpoint.algorithm != "sha256-jcs-v1"
            || !audit_checkpoint_hash_is_valid(checkpoint)
                .map_err(CommerceError::ValidationError)?
        {
            return Ok(false);
        }
        let verification = self.verify_audit_chain_async().await?;
        if !verification.valid || checkpoint.entries > verification.entries {
            return Ok(false);
        }
        if checkpoint.entries == 0 {
            return Ok(checkpoint.head_hash.is_none());
        }
        let expected_hash = checkpoint.head_hash.as_deref().ok_or_else(|| {
            CommerceError::ValidationError("non-empty checkpoint is missing head_hash".into())
        })?;
        // Address the entry by ordinal position, not by `sequence` value: a
        // rolled-back append still consumes a BIGSERIAL value, so the chain
        // may legitimately contain gaps.
        let Ok(offset) = i64::try_from(checkpoint.entries - 1) else {
            return Ok(false);
        };
        let local_hash = sqlx::query_scalar::<_, String>(
            "SELECT audit_hash FROM kernel_receipt_audit_log
             ORDER BY sequence OFFSET $1 LIMIT 1",
        )
        .bind(offset)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        Ok(local_hash.as_deref() == Some(expected_hash))
    }
}

fn row_to_event(row: KernelOutboxRow) -> Result<KernelOutboxEvent> {
    Ok(KernelOutboxEvent {
        id: row.id,
        event_type: row.event_type,
        aggregate_type: row.aggregate_type,
        aggregate_id: row.aggregate_id,
        payload: row.payload,
        command_id: row.command_id,
        idempotency_key: row.idempotency_key,
        principal_type: row.principal_type,
        principal_id: row.principal_id,
        correlation_id: row.correlation_id,
        causation_id: row.causation_id,
        created_at: row.created_at,
        published_at: row.published_at,
        attempts: u32::try_from(row.attempts).map_err(|e| {
            CommerceError::DatabaseError(format!("invalid kernel outbox attempt count: {e}"))
        })?,
        last_error: row.last_error,
        lease_owner: row.lease_owner,
        lease_expires_at: row.lease_expires_at,
        next_attempt_at: row.next_attempt_at,
        dead_lettered_at: row.dead_lettered_at,
        tier: row.tier,
    })
}

pub(crate) async fn append_kernel_event_tx(
    tx: &mut sqlx::PgConnection,
    event: &KernelOutboxEvent,
) -> Result<()> {
    let attempts = i32::try_from(event.attempts).map_err(|error| {
        CommerceError::DatabaseError(format!("kernel outbox attempt count overflow: {error}"))
    })?;
    let inserted = sqlx::query(
        "INSERT INTO kernel_outbox (
            id, event_type, aggregate_type, aggregate_id, payload, command_id,
            idempotency_key, principal_type, principal_id, correlation_id,
            causation_id, created_at, published_at, attempts, last_error, tier
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
    )
    .bind(event.id)
    .bind(&event.event_type)
    .bind(&event.aggregate_type)
    .bind(&event.aggregate_id)
    .bind(&event.payload)
    .bind(event.command_id)
    .bind(&event.idempotency_key)
    .bind(&event.principal_type)
    .bind(&event.principal_id)
    .bind(event.correlation_id)
    .bind(event.causation_id)
    .bind(event.created_at)
    .bind(event.published_at)
    .bind(attempts)
    .bind(&event.last_error)
    .bind(&event.tier)
    .execute(tx)
    .await
    .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
    if inserted.rows_affected() != 1 {
        return Err(CommerceError::DatabaseError(
            "required kernel outbox insert did not persist one row".into(),
        ));
    }
    Ok(())
}

/// Record an ordinary mutation's fact inside the caller's transaction.
///
/// This is the whole guarantee Phase B buys: the fact commits with the
/// mutation or not at all. Callers must already hold an active transaction.
pub(crate) async fn record_outbox_fact(
    tx: &mut sqlx::PgConnection,
    fact: crate::kernel_outbox::RecordedFact<'_>,
) -> Result<Uuid> {
    let event = KernelOutboxEvent {
        id: Uuid::new_v4(),
        event_type: fact.event_type.to_string(),
        aggregate_type: fact.aggregate_type.to_string(),
        aggregate_id: fact.aggregate_id.to_string(),
        payload: fact.payload,
        command_id: None,
        idempotency_key: None,
        principal_type: None,
        principal_id: None,
        correlation_id: None,
        causation_id: None,
        created_at: Utc::now(),
        published_at: None,
        attempts: 0,
        last_error: None,
        lease_owner: None,
        lease_expires_at: None,
        next_attempt_at: None,
        dead_lettered_at: None,
        tier: "recorded".to_string(),
    };
    append_kernel_event_tx(tx, &event).await?;
    Ok(event.id)
}

pub(crate) async fn append_kernel_receipt_tx(
    tx: &mut sqlx::PgConnection,
    record: &KernelReceiptRecord,
) -> Result<String> {
    // A single transaction-scoped lock prevents concurrent commands from
    // forking the global audit chain while retaining per-command concurrency.
    sqlx::query("SELECT pg_advisory_xact_lock(600451391847133116)")
        .execute(&mut *tx)
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
    let previous_audit_hash = sqlx::query_scalar::<_, String>(
        "SELECT audit_hash FROM kernel_receipt_audit_log ORDER BY sequence DESC LIMIT 1",
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
    let audit_hash =
        receipt_audit_hash(previous_audit_hash.as_deref(), &record.request_hash, &record.receipt)
            .map_err(CommerceError::DatabaseError)?;
    let receipt_id = record
        .receipt
        .get("receipt_id")
        .and_then(Value::as_str)
        .ok_or_else(|| CommerceError::DatabaseError("receipt_id missing from receipt".into()))?
        .parse::<Uuid>()
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
    let inserted = sqlx::query(
        "INSERT INTO kernel_receipt_audit_log (
            receipt_id, command_id, idempotency_key, request_hash,
            previous_audit_hash, audit_hash, receipt, created_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(receipt_id)
    .bind(record.command_id)
    .bind(&record.idempotency_key)
    .bind(&record.request_hash)
    .bind(&previous_audit_hash)
    .bind(&audit_hash)
    .bind(&record.receipt)
    .bind(record.completed_at)
    .execute(&mut *tx)
    .await
    .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
    if inserted.rows_affected() != 1 {
        return Err(CommerceError::DatabaseError(
            "required kernel audit insert did not persist one row".into(),
        ));
    }
    let mut sealed_receipt = record.receipt.clone();
    if let Some(object) = sealed_receipt.as_object_mut() {
        object.insert("audit_hash".into(), Value::String(audit_hash.clone()));
    }
    let inserted = sqlx::query(
        "INSERT INTO kernel_receipts (
            command_id, idempotency_key, command_type, contract_version,
            request_hash, status, receipt, created_at, completed_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT(idempotency_key) DO UPDATE SET
            command_id = EXCLUDED.command_id,
            command_type = EXCLUDED.command_type,
            contract_version = EXCLUDED.contract_version,
            request_hash = EXCLUDED.request_hash,
            status = EXCLUDED.status,
            receipt = EXCLUDED.receipt,
            completed_at = EXCLUDED.completed_at",
    )
    .bind(record.command_id)
    .bind(&record.idempotency_key)
    .bind(&record.command_type)
    .bind(&record.contract_version)
    .bind(&record.request_hash)
    .bind(&record.status)
    .bind(&sealed_receipt)
    .bind(record.created_at)
    .bind(record.completed_at)
    .execute(tx)
    .await
    .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
    if inserted.rows_affected() != 1 {
        return Err(CommerceError::DatabaseError(
            "required kernel receipt insert did not persist one row".into(),
        ));
    }
    Ok(audit_hash)
}

/// Load the sealed audit-log entry a materialized receipt claims through its
/// `audit_hash`, for replay verification.
pub(crate) async fn sealed_audit_entry_tx(
    tx: &mut sqlx::PgConnection,
    existing: &KernelReceiptRecord,
) -> Result<Option<SealedAuditEntry>> {
    let Some(audit_hash) = existing.receipt.get("audit_hash").and_then(Value::as_str) else {
        return Ok(None);
    };
    sqlx::query_as::<_, (Option<String>, String)>(
        "SELECT previous_audit_hash, request_hash FROM kernel_receipt_audit_log
         WHERE audit_hash = $1",
    )
    .bind(audit_hash)
    .fetch_optional(tx)
    .await
    .map(|row| {
        row.map(|(previous_audit_hash, request_hash)| SealedAuditEntry {
            previous_audit_hash,
            request_hash,
        })
    })
    .map_err(|error| CommerceError::DatabaseError(error.to_string()))
}

/// Drive one audit-chain future to completion for a synchronous caller.
///
/// [`super::block_on`] refuses to run inside *any* Tokio context, including the
/// blocking pool that an async caller correctly hands this work to
/// (`tokio::task::spawn_blocking` threads still carry a runtime handle). This
/// instead spawns onto the shared runtime and waits on a plain channel, which
/// is safe from a blocking-pool thread and from a thread with no runtime at
/// all. It must not be called from an async worker, whose thread it would
/// block — see the [`crate::kernel::KernelAuditChain`] impl below.
fn drive_audit<T: Send + 'static>(
    future: impl std::future::Future<Output = Result<T>> + Send + 'static,
) -> Result<T> {
    let runtime = super::shared_runtime()?;
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    runtime.spawn(async move {
        let _ = sender.send(future.await);
    });
    receiver.recv().map_err(|error| {
        CommerceError::DatabaseError(format!("kernel audit chain task failed: {error}"))
    })?
}

impl crate::kernel_outbox::KernelOutboxRepository for PgKernelOutboxRepository {
    fn pending(&self, limit: u32) -> Result<Vec<KernelOutboxEvent>> {
        let repository = self.clone();
        super::drive_blocking(async move { repository.pending_async(limit).await })
    }

    fn claim_pending(
        &self,
        worker_id: &str,
        limit: u32,
        lease_seconds: u32,
    ) -> Result<Vec<KernelOutboxEvent>> {
        let repository = self.clone();
        let worker_id = worker_id.to_owned();
        super::drive_blocking(async move {
            repository.claim_pending_async(&worker_id, limit, lease_seconds).await
        })
    }

    fn mark_published_by(&self, id: Uuid, lease_token: &str) -> Result<bool> {
        let repository = self.clone();
        let lease_token = lease_token.to_owned();
        super::drive_blocking(
            async move { repository.mark_published_by_async(id, &lease_token).await },
        )
    }

    fn record_failure_by(
        &self,
        id: Uuid,
        lease_token: &str,
        error: &str,
        retry_after_seconds: u32,
        max_attempts: u32,
    ) -> Result<bool> {
        let repository = self.clone();
        let lease_token = lease_token.to_owned();
        let error = error.to_owned();
        super::drive_blocking(async move {
            repository
                .record_failure_by_async(
                    id,
                    &lease_token,
                    &error,
                    retry_after_seconds,
                    max_attempts,
                )
                .await
        })
    }

    fn dead_letters(&self, limit: u32) -> Result<Vec<KernelOutboxEvent>> {
        let repository = self.clone();
        super::drive_blocking(async move { repository.dead_letters_async(limit).await })
    }

    fn redrive_dead_letter(&self, id: Uuid, reset_attempts: bool) -> Result<bool> {
        let repository = self.clone();
        super::drive_blocking(async move {
            repository.redrive_dead_letter_async(id, reset_attempts).await
        })
    }

    fn delivery_health(&self) -> Result<KernelOutboxHealth> {
        let repository = self.clone();
        super::drive_blocking(async move { repository.delivery_health_async().await })
    }

    fn mark_published(&self, id: Uuid) -> Result<()> {
        let repository = self.clone();
        super::drive_blocking(async move { repository.mark_published_async(id).await })
    }

    fn record_failure(&self, id: Uuid, error: &str) -> Result<()> {
        let repository = self.clone();
        let error = error.to_owned();
        super::drive_blocking(async move { repository.record_failure_async(id, &error).await })
    }
}

/// Synchronous audit-chain access for callers holding an erased
/// [`crate::Database`], so a Postgres-backed `Commerce` verifies and
/// checkpoints the same receipt chain a SQLite one does.
///
/// Each call drives the async implementation on the shared runtime, so it must
/// run on a blocking thread rather than an async worker; the HTTP handlers use
/// `AppState::run_blocking` for exactly that reason.
impl crate::kernel::KernelAuditChain for PgKernelOutboxRepository {
    fn verify_chain(&self) -> Result<KernelAuditVerification> {
        let repository = self.clone();
        drive_audit(async move { repository.verify_audit_chain_async().await })
    }

    fn checkpoint(&self) -> Result<KernelAuditCheckpoint> {
        let repository = self.clone();
        drive_audit(async move { repository.audit_checkpoint_async().await })
    }

    fn verify_checkpoint(&self, checkpoint: &KernelAuditCheckpoint) -> Result<bool> {
        let repository = self.clone();
        let checkpoint = checkpoint.clone();
        drive_audit(async move { repository.verify_audit_checkpoint_async(&checkpoint).await })
    }

    fn export_bundle(&self) -> Result<crate::kernel_outbox::KernelAuditBundle> {
        let repository = self.clone();
        drive_audit(async move { repository.export_audit_bundle_async().await })
    }

    fn anchor_pq_finality_checkpoint(
        &self,
        record: &AnchoredPqFinalityCheckpoint,
    ) -> Result<PqFinalityAnchorResult> {
        let repository = self.clone();
        let record = record.clone();
        drive_audit(async move { repository.anchor_pq_finality_checkpoint_async(&record).await })
    }

    fn list_pq_finality_checkpoints(
        &self,
        limit: Option<u32>,
    ) -> Result<Vec<AnchoredPqFinalityCheckpoint>> {
        let repository = self.clone();
        drive_audit(async move { repository.list_pq_finality_checkpoints_async(limit).await })
    }
}

#[derive(Debug, FromRow)]
struct PgPqFinalityCheckpointRow {
    epoch: i64,
    tenant_id: String,
    store_id: String,
    start_sequence: i64,
    end_sequence: i64,
    merkle_root_sha384: String,
    previous_checkpoint_sha384: Option<String>,
    checkpoint_sha384: String,
    quorum_threshold: i32,
    require_dual_family: bool,
    verified_witnesses_json: Value,
    verified_families_json: Value,
    checkpoint_json: Value,
    anchored_at: DateTime<Utc>,
}

impl PgPqFinalityCheckpointRow {
    fn into_model(self) -> Result<AnchoredPqFinalityCheckpoint> {
        let verified_witnesses: Vec<String> = serde_json::from_value(self.verified_witnesses_json)
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let verified_families: Vec<String> = serde_json::from_value(self.verified_families_json)
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(AnchoredPqFinalityCheckpoint {
            epoch: u64::try_from(self.epoch).unwrap_or(0),
            tenant_id: self.tenant_id,
            store_id: self.store_id,
            start_sequence: u64::try_from(self.start_sequence).unwrap_or(0),
            end_sequence: u64::try_from(self.end_sequence).unwrap_or(0),
            merkle_root_sha384: self.merkle_root_sha384,
            previous_checkpoint_sha384: self.previous_checkpoint_sha384,
            checkpoint_sha384: self.checkpoint_sha384,
            quorum_threshold: u32::try_from(self.quorum_threshold).unwrap_or(0),
            require_dual_family: self.require_dual_family,
            verified_witnesses,
            verified_families,
            checkpoint_json: self.checkpoint_json,
            anchored_at: self.anchored_at,
        })
    }
}

impl PgKernelOutboxRepository {
    /// Transactionally persist a verified dual-family PQ hard-finality checkpoint in PostgreSQL.
    pub async fn anchor_pq_finality_checkpoint_async(
        &self,
        record: &AnchoredPqFinalityCheckpoint,
    ) -> Result<PqFinalityAnchorResult> {
        let epoch_i64 = i64::try_from(record.epoch).map_err(|_| {
            CommerceError::ValidationError("PQ finality epoch exceeds i64 range".into())
        })?;
        let start_i64 = i64::try_from(record.start_sequence).map_err(|_| {
            CommerceError::ValidationError("PQ finality start_sequence exceeds i64 range".into())
        })?;
        let end_i64 = i64::try_from(record.end_sequence).map_err(|_| {
            CommerceError::ValidationError("PQ finality end_sequence exceeds i64 range".into())
        })?;
        let threshold_i32 = i32::try_from(record.quorum_threshold).map_err(|_| {
            CommerceError::ValidationError("PQ finality quorum_threshold exceeds i32 range".into())
        })?;
        let witnesses_json = serde_json::to_value(&record.verified_witnesses)
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let families_json = serde_json::to_value(&record.verified_families)
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        // Serialize concurrent writers with a transaction-scoped advisory lock.
        sqlx::query("SELECT pg_advisory_xact_lock(728391045123456789)")
            .execute(&mut *tx)
            .await
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let existing_same = sqlx::query_as::<_, PgPqFinalityCheckpointRow>(
            "SELECT epoch, tenant_id, store_id, start_sequence, end_sequence,
                    merkle_root_sha384, previous_checkpoint_sha384, checkpoint_sha384,
                    quorum_threshold, require_dual_family, verified_witnesses_json,
                    verified_families_json, checkpoint_json, anchored_at
             FROM kernel_pq_finality_checkpoints WHERE epoch = $1",
        )
        .bind(epoch_i64)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?
        .map(PgPqFinalityCheckpointRow::into_model)
        .transpose()?;

        let latest = sqlx::query_as::<_, PgPqFinalityCheckpointRow>(
            "SELECT epoch, tenant_id, store_id, start_sequence, end_sequence,
                    merkle_root_sha384, previous_checkpoint_sha384, checkpoint_sha384,
                    quorum_threshold, require_dual_family, verified_witnesses_json,
                    verified_families_json, checkpoint_json, anchored_at
             FROM kernel_pq_finality_checkpoints ORDER BY epoch DESC LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?
        .map(PgPqFinalityCheckpointRow::into_model)
        .transpose()?;

        if let Some(replayed) = validate_pq_finality_anchor(record, existing_same, latest.as_ref())?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(PqFinalityAnchorResult { record: replayed, idempotent_replay: true });
        }

        sqlx::query(
            "INSERT INTO kernel_pq_finality_checkpoints (
                epoch, tenant_id, store_id, start_sequence, end_sequence,
                merkle_root_sha384, previous_checkpoint_sha384, checkpoint_sha384,
                quorum_threshold, require_dual_family, verified_witnesses_json,
                verified_families_json, checkpoint_json, anchored_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(epoch_i64)
        .bind(&record.tenant_id)
        .bind(&record.store_id)
        .bind(start_i64)
        .bind(end_i64)
        .bind(&record.merkle_root_sha384)
        .bind(&record.previous_checkpoint_sha384)
        .bind(&record.checkpoint_sha384)
        .bind(threshold_i32)
        .bind(record.require_dual_family)
        .bind(witnesses_json)
        .bind(families_json)
        .bind(&record.checkpoint_json)
        .bind(record.anchored_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(PqFinalityAnchorResult { record: record.clone(), idempotent_replay: false })
    }

    /// List durably anchored dual-family PQ hard-finality checkpoints ordered by epoch ascending.
    pub async fn list_pq_finality_checkpoints_async(
        &self,
        limit: Option<u32>,
    ) -> Result<Vec<AnchoredPqFinalityCheckpoint>> {
        let capped = i64::from(limit.unwrap_or(200).clamp(1, 1000));
        let rows = sqlx::query_as::<_, PgPqFinalityCheckpointRow>(
            "SELECT epoch, tenant_id, store_id, start_sequence, end_sequence,
                    merkle_root_sha384, previous_checkpoint_sha384, checkpoint_sha384,
                    quorum_threshold, require_dual_family, verified_witnesses_json,
                    verified_families_json, checkpoint_json, anchored_at
             FROM kernel_pq_finality_checkpoints
             ORDER BY epoch ASC LIMIT $1",
        )
        .bind(capped)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        rows.into_iter().map(PgPqFinalityCheckpointRow::into_model).collect()
    }
}
