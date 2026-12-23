//! PostgreSQL implementation of the persistent kernel approval queue.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgPool, Postgres, QueryBuilder};
use stateset_core::{
    ApprovalDecisionInput, ApprovalFilter, ApprovalRequest, ApprovalRequestStatus, CommerceError,
    CreateApprovalRequest, CurrencyCode, MoneyWire, Result,
};
use uuid::Uuid;

use crate::kernel::approval::{KernelApprovalRepository, validate_approval_decision};
use crate::kernel_outbox::RecordedFact;

use super::kernel_outbox::record_outbox_fact;

#[derive(Debug, FromRow)]
struct PgApprovalRow {
    id: Uuid,
    command_type: String,
    idempotency_key: String,
    requested_by: String,
    tenant_id: Option<String>,
    store_id: Option<String>,
    scope: String,
    reason: Option<String>,
    amount: Option<String>,
    currency: Option<String>,
    payload_summary: Value,
    status: String,
    decided_by: Option<String>,
    decision_note: Option<String>,
    decided_at: Option<DateTime<Utc>>,
    expires_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl PgApprovalRow {
    fn into_model(self) -> Result<ApprovalRequest> {
        let status = self.status.parse::<ApprovalRequestStatus>().map_err(|err| {
            CommerceError::DatabaseError(format!("invalid approval request status: {err}"))
        })?;
        let amount = match (self.amount, self.currency) {
            (Some(amount), Some(currency)) => {
                let parsed_currency: CurrencyCode = currency.parse().map_err(|err| {
                    CommerceError::DatabaseError(format!("invalid currency '{currency}': {err}"))
                })?;
                Some(MoneyWire { amount, currency: parsed_currency })
            }
            _ => None,
        };
        Ok(ApprovalRequest {
            id: self.id,
            command_type: self.command_type,
            idempotency_key: self.idempotency_key,
            requested_by: self.requested_by,
            tenant_id: self.tenant_id,
            store_id: self.store_id,
            scope: self.scope,
            reason: self.reason,
            amount,
            payload_summary: self.payload_summary,
            status,
            decided_by: self.decided_by,
            decision_note: self.decision_note,
            decided_at: self.decided_at,
            expires_at: self.expires_at,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

/// Durable PostgreSQL repository for multi-agent kernel approval requests.
#[derive(Debug, Clone)]
pub struct PgKernelApprovalRepository {
    pool: PgPool,
}

impl PgKernelApprovalRepository {
    pub(crate) const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Persist a new pending approval request and record its outbox fact atomically.
    pub async fn create_async(&self, input: &CreateApprovalRequest) -> Result<ApprovalRequest> {
        let now = Utc::now();
        input.validate(now).map_err(|err| CommerceError::ValidationError(err.to_string()))?;

        let id = Uuid::new_v4();
        let command_type = input.command_type.trim().to_string();
        let idempotency_key = input.idempotency_key.trim().to_string();
        let requested_by = input.requested_by.trim().to_string();
        let tenant_id = input.tenant_id.as_deref().map(|v| v.trim().to_string());
        let store_id = input.store_id.as_deref().map(|v| v.trim().to_string());
        let scope = input.scope.trim().to_string();
        let reason =
            input.reason.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(ToOwned::to_owned);
        let amount_str = input.amount.as_ref().map(|m| m.amount.clone());
        let currency_str = input.amount.as_ref().map(|m| m.currency.to_string());
        let payload_summary = if input.payload_summary.is_null() {
            serde_json::json!({})
        } else {
            input.payload_summary.clone()
        };

        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let existing: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM kernel_approval_requests WHERE idempotency_key = $1 FOR UPDATE",
        )
        .bind(&idempotency_key)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if existing.is_some() {
            return Err(CommerceError::Conflict(format!(
                "approval request already exists for idempotency_key '{idempotency_key}'"
            )));
        }

        sqlx::query(
            "INSERT INTO kernel_approval_requests (
                id, command_type, idempotency_key, requested_by, tenant_id, store_id,
                scope, reason, amount, currency, payload_summary, status,
                expires_at, created_at, updated_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'pending', $12, $13, $14)",
        )
        .bind(id)
        .bind(&command_type)
        .bind(&idempotency_key)
        .bind(&requested_by)
        .bind(&tenant_id)
        .bind(&store_id)
        .bind(&scope)
        .bind(&reason)
        .bind(&amount_str)
        .bind(&currency_str)
        .bind(&payload_summary)
        .bind(input.expires_at)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let record = ApprovalRequest {
            id,
            command_type,
            idempotency_key,
            requested_by,
            tenant_id,
            store_id,
            scope,
            reason,
            amount: input.amount.clone(),
            payload_summary,
            status: ApprovalRequestStatus::Pending,
            decided_by: None,
            decision_note: None,
            decided_at: None,
            expires_at: input.expires_at,
            created_at: now,
            updated_at: now,
        };

        record_outbox_fact(
            &mut tx,
            RecordedFact {
                event_type: "kernel.approval.created",
                aggregate_type: "kernel_approval",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "approval_id": id.to_string(),
                    "command_type": record.command_type,
                    "idempotency_key": record.idempotency_key,
                    "requested_by": record.requested_by,
                    "scope": record.scope,
                    "tenant_id": record.tenant_id,
                    "store_id": record.store_id,
                    "amount": record.amount,
                }),
            },
        )
        .await?;

        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(record)
    }

    /// Fetch one approval request by identifier.
    pub async fn get_async(&self, id: Uuid) -> Result<Option<ApprovalRequest>> {
        let row = sqlx::query_as::<_, PgApprovalRow>(
            "SELECT id, command_type, idempotency_key, requested_by, tenant_id, store_id,
                    scope, reason, amount, currency, payload_summary, status,
                    decided_by, decision_note, decided_at, expires_at, created_at, updated_at
             FROM kernel_approval_requests WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        row.map(PgApprovalRow::into_model).transpose()
    }

    /// Fetch one approval request by idempotency key.
    pub async fn get_by_idempotency_key_async(
        &self,
        idempotency_key: &str,
    ) -> Result<Option<ApprovalRequest>> {
        let row = sqlx::query_as::<_, PgApprovalRow>(
            "SELECT id, command_type, idempotency_key, requested_by, tenant_id, store_id,
                    scope, reason, amount, currency, payload_summary, status,
                    decided_by, decision_note, decided_at, expires_at, created_at, updated_at
             FROM kernel_approval_requests WHERE idempotency_key = $1",
        )
        .bind(idempotency_key.trim())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        row.map(PgApprovalRow::into_model).transpose()
    }

    /// List approval requests matching optional filters.
    pub async fn list_async(&self, filter: &ApprovalFilter) -> Result<Vec<ApprovalRequest>> {
        let mut qb = QueryBuilder::<Postgres>::new(
            "SELECT id, command_type, idempotency_key, requested_by, tenant_id, store_id,
                    scope, reason, amount, currency, payload_summary, status,
                    decided_by, decision_note, decided_at, expires_at, created_at, updated_at
             FROM kernel_approval_requests WHERE 1=1",
        );
        if let Some(status) = filter.status {
            qb.push(" AND status = ").push_bind(status.as_str().to_string());
        }
        if let Some(requested_by) =
            filter.requested_by.as_deref().map(str::trim).filter(|v| !v.is_empty())
        {
            qb.push(" AND requested_by = ").push_bind(requested_by.to_string());
        }
        if let Some(tenant_id) =
            filter.tenant_id.as_deref().map(str::trim).filter(|v| !v.is_empty())
        {
            qb.push(" AND tenant_id = ").push_bind(tenant_id.to_string());
        }
        if let Some(store_id) = filter.store_id.as_deref().map(str::trim).filter(|v| !v.is_empty())
        {
            qb.push(" AND store_id = ").push_bind(store_id.to_string());
        }
        if let Some(command_type) =
            filter.command_type.as_deref().map(str::trim).filter(|v| !v.is_empty())
        {
            qb.push(" AND command_type = ").push_bind(command_type.to_string());
        }
        let limit = i64::from(filter.limit.unwrap_or(100).clamp(1, 1000));
        qb.push(" ORDER BY created_at DESC, id ASC LIMIT ").push_bind(limit);

        let rows = qb
            .build_query_as::<PgApprovalRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        rows.into_iter().map(PgApprovalRow::into_model).collect()
    }

    async fn decide_async(
        &self,
        id: Uuid,
        target_status: ApprovalRequestStatus,
        event_type: &str,
        decision: &ApprovalDecisionInput,
    ) -> Result<ApprovalRequest> {
        let now = Utc::now();
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let existing = sqlx::query_as::<_, PgApprovalRow>(
            "SELECT id, command_type, idempotency_key, requested_by, tenant_id, store_id,
                    scope, reason, amount, currency, payload_summary, status,
                    decided_by, decision_note, decided_at, expires_at, created_at, updated_at
             FROM kernel_approval_requests WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?
        .ok_or(CommerceError::NotFound)?
        .into_model()?;

        validate_approval_decision(&existing, decision, now)?;

        let decided_by = decision.decided_by.trim().to_string();
        let decision_note = decision
            .note
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(ToOwned::to_owned);

        let result = sqlx::query(
            "UPDATE kernel_approval_requests
             SET status = $1, decided_by = $2, decision_note = $3, decided_at = $4, updated_at = $5
             WHERE id = $6 AND status = 'pending'",
        )
        .bind(target_status.as_str())
        .bind(&decided_by)
        .bind(&decision_note)
        .bind(now)
        .bind(now)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if result.rows_affected() != 1 {
            return Err(CommerceError::Conflict(format!(
                "approval request {id} was decided concurrently"
            )));
        }

        let mut updated = existing;
        updated.status = target_status;
        updated.decided_by = Some(decided_by);
        updated.decision_note = decision_note;
        updated.decided_at = Some(now);
        updated.updated_at = now;

        record_outbox_fact(
            &mut tx,
            RecordedFact {
                event_type,
                aggregate_type: "kernel_approval",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "approval_id": id.to_string(),
                    "command_type": updated.command_type,
                    "idempotency_key": updated.idempotency_key,
                    "requested_by": updated.requested_by,
                    "decided_by": updated.decided_by,
                    "status": updated.status.as_str(),
                    "tenant_id": updated.tenant_id,
                    "store_id": updated.store_id,
                }),
            },
        )
        .await?;

        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(updated)
    }

    /// Approve a pending request.
    pub async fn approve_async(
        &self,
        id: Uuid,
        decision: &ApprovalDecisionInput,
    ) -> Result<ApprovalRequest> {
        self.decide_async(id, ApprovalRequestStatus::Approved, "kernel.approval.approved", decision)
            .await
    }

    /// Deny a pending request.
    pub async fn deny_async(
        &self,
        id: Uuid,
        decision: &ApprovalDecisionInput,
    ) -> Result<ApprovalRequest> {
        self.decide_async(id, ApprovalRequestStatus::Denied, "kernel.approval.denied", decision)
            .await
    }

    /// Expire all pending requests whose `expires_at <= now`.
    pub async fn expire_stale_async(&self, now: DateTime<Utc>) -> Result<u64> {
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let expired_ids: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE kernel_approval_requests
             SET status = 'expired', updated_at = $1
             WHERE status = 'pending' AND expires_at IS NOT NULL AND expires_at <= $2
             RETURNING id",
        )
        .bind(now)
        .bind(now)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let now_str = now.to_rfc3339();
        for approval_id in &expired_ids {
            let id_str = approval_id.to_string();
            record_outbox_fact(
                &mut tx,
                RecordedFact {
                    event_type: "kernel.approval.expired",
                    aggregate_type: "kernel_approval",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "approval_id": id_str,
                        "expired_at": now_str,
                    }),
                },
            )
            .await?;
        }
        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(u64::try_from(expired_ids.len()).unwrap_or(0))
    }
}

impl KernelApprovalRepository for PgKernelApprovalRepository {
    fn create(&self, input: &CreateApprovalRequest) -> Result<ApprovalRequest> {
        let repo = self.clone();
        let input = input.clone();
        super::drive_blocking(async move { repo.create_async(&input).await })
    }

    fn get(&self, id: Uuid) -> Result<Option<ApprovalRequest>> {
        let repo = self.clone();
        super::drive_blocking(async move { repo.get_async(id).await })
    }

    fn get_by_idempotency_key(&self, idempotency_key: &str) -> Result<Option<ApprovalRequest>> {
        let repo = self.clone();
        let key = idempotency_key.to_owned();
        super::drive_blocking(async move { repo.get_by_idempotency_key_async(&key).await })
    }

    fn list(&self, filter: &ApprovalFilter) -> Result<Vec<ApprovalRequest>> {
        let repo = self.clone();
        let filter = filter.clone();
        super::drive_blocking(async move { repo.list_async(&filter).await })
    }

    fn approve(&self, id: Uuid, decision: &ApprovalDecisionInput) -> Result<ApprovalRequest> {
        let repo = self.clone();
        let decision = decision.clone();
        super::drive_blocking(async move { repo.approve_async(id, &decision).await })
    }

    fn deny(&self, id: Uuid, decision: &ApprovalDecisionInput) -> Result<ApprovalRequest> {
        let repo = self.clone();
        let decision = decision.clone();
        super::drive_blocking(async move { repo.deny_async(id, &decision).await })
    }

    fn expire_stale(&self, now: DateTime<Utc>) -> Result<u64> {
        let repo = self.clone();
        super::drive_blocking(async move { repo.expire_stale_async(now).await })
    }
}
