//! Operator API for the durable transactional `kernel_outbox` (`commerce.outbox`).
//!
//! Excluded from auto-generated agent tool catalogs (`OPERATOR_ONLY_MODULES`) so
//! outbox relay, settlement, and dead-letter redrive remain explicit operator operations.
#![allow(clippy::wildcard_imports)]
use super::*;

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct KernelOutboxEventOutput {
    pub id: String,
    pub event_type: String,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub payload_json: String,
    pub command_id: Option<String>,
    pub idempotency_key: Option<String>,
    pub principal_type: Option<String>,
    pub principal_id: Option<String>,
    pub correlation_id: Option<String>,
    pub causation_id: Option<String>,
    pub created_at: String,
    pub published_at: Option<String>,
    pub attempts: u32,
    pub last_error: Option<String>,
    pub lease_owner: Option<String>,
    pub lease_expires_at: Option<String>,
    pub next_attempt_at: Option<String>,
    pub dead_lettered_at: Option<String>,
    pub tier: String,
}

impl From<stateset_db::KernelOutboxEvent> for KernelOutboxEventOutput {
    fn from(event: stateset_db::KernelOutboxEvent) -> Self {
        Self {
            id: event.id.to_string(),
            event_type: event.event_type,
            aggregate_type: event.aggregate_type,
            aggregate_id: event.aggregate_id,
            payload_json: event.payload.to_string(),
            command_id: event.command_id.map(|id| id.to_string()),
            idempotency_key: event.idempotency_key,
            principal_type: event.principal_type,
            principal_id: event.principal_id,
            correlation_id: event.correlation_id.map(|id| id.to_string()),
            causation_id: event.causation_id.map(|id| id.to_string()),
            created_at: event.created_at.to_rfc3339(),
            published_at: event.published_at.map(|ts| ts.to_rfc3339()),
            attempts: event.attempts,
            last_error: event.last_error,
            lease_owner: event.lease_owner,
            lease_expires_at: event.lease_expires_at.map(|ts| ts.to_rfc3339()),
            next_attempt_at: event.next_attempt_at.map(|ts| ts.to_rfc3339()),
            dead_lettered_at: event.dead_lettered_at.map(|ts| ts.to_rfc3339()),
            tier: event.tier,
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct KernelOutboxHealthOutput {
    pub ready: i64,
    pub leased: i64,
    pub delayed: i64,
    pub dead_lettered: i64,
    pub published: i64,
    pub pending_total: i64,
}

impl From<stateset_db::KernelOutboxHealth> for KernelOutboxHealthOutput {
    fn from(health: stateset_db::KernelOutboxHealth) -> Self {
        let pending = health.ready.saturating_add(health.leased).saturating_add(health.delayed);
        Self {
            ready: i64::try_from(health.ready).unwrap_or(i64::MAX),
            leased: i64::try_from(health.leased).unwrap_or(i64::MAX),
            delayed: i64::try_from(health.delayed).unwrap_or(i64::MAX),
            dead_lettered: i64::try_from(health.dead_lettered).unwrap_or(i64::MAX),
            published: i64::try_from(health.published).unwrap_or(i64::MAX),
            pending_total: i64::try_from(pending).unwrap_or(i64::MAX),
        }
    }
}

#[napi]
pub struct Outbox {
    pub(crate) commerce: Handle,
}

#[napi]
impl Outbox {
    /// Return unpublished, deliverable outbox events in deterministic order.
    #[napi]
    pub async fn pending(&self, limit: Option<u32>) -> Result<Vec<KernelOutboxEventOutput>> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let events = commerce
                .outbox()
                .pending(limit.unwrap_or(50))
                .map_err(|e| from_cause(ErrCode::Internal, e))?;
            Ok(events.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// Atomically claim deliverable events with a lease owned by an opaque `leaseOwner` token.
    #[napi]
    pub async fn claim_pending(
        &self,
        worker_id: String,
        limit: Option<u32>,
        lease_seconds: Option<u32>,
    ) -> Result<Vec<KernelOutboxEventOutput>> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let events = commerce
                .outbox()
                .claim_pending(&worker_id, limit.unwrap_or(50), lease_seconds.unwrap_or(60))
                .map_err(|e| from_cause(ErrCode::Internal, e))?;
            Ok(events.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// Acknowledge a leased outbox event using its opaque `leaseOwner` token.
    #[napi]
    pub async fn mark_published_by(&self, id: String, lease_token: String) -> Result<bool> {
        guard_async(async move {
            let uuid = parse_uuid(&id, "outbox event id")?;
            let commerce = self.commerce.get()?;
            commerce
                .outbox()
                .mark_published_by(uuid, &lease_token)
                .map_err(|e| from_cause(ErrCode::Internal, e))
        })
        .await
    }

    /// Release a failed lease, schedule a backoff retry, or dead-letter after `maxAttempts`.
    #[napi]
    pub async fn record_failure_by(
        &self,
        id: String,
        lease_token: String,
        error: String,
        retry_after_seconds: u32,
        max_attempts: u32,
    ) -> Result<bool> {
        guard_async(async move {
            let uuid = parse_uuid(&id, "outbox event id")?;
            let commerce = self.commerce.get()?;
            commerce
                .outbox()
                .record_failure_by(uuid, &lease_token, &error, retry_after_seconds, max_attempts)
                .map_err(|e| from_cause(ErrCode::Internal, e))
        })
        .await
    }

    /// Inspect dead-lettered outbox events in deterministic order.
    #[napi]
    pub async fn dead_letters(&self, limit: Option<u32>) -> Result<Vec<KernelOutboxEventOutput>> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let events = commerce
                .outbox()
                .dead_letters(limit.unwrap_or(50))
                .map_err(|e| from_cause(ErrCode::Internal, e))?;
            Ok(events.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// Return a dead-lettered event to the ready queue.
    #[napi]
    pub async fn redrive_dead_letter(
        &self,
        id: String,
        reset_attempts: Option<bool>,
    ) -> Result<bool> {
        guard_async(async move {
            let uuid = parse_uuid(&id, "outbox event id")?;
            let commerce = self.commerce.get()?;
            commerce
                .outbox()
                .redrive_dead_letter(uuid, reset_attempts.unwrap_or(true))
                .map_err(|e| from_cause(ErrCode::Internal, e))
        })
        .await
    }

    /// Return live counts of ready, leased, delayed, dead-lettered, and published events.
    #[napi]
    pub async fn delivery_health(&self) -> Result<KernelOutboxHealthOutput> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let health = commerce
                .outbox()
                .delivery_health()
                .map_err(|e| from_cause(ErrCode::Internal, e))?;
            Ok(health.into())
        })
        .await
    }

    /// Acknowledge an unleased, never-scheduled event. Prefer `claimPending` + `markPublishedBy` in workers.
    #[napi]
    pub async fn mark_published(&self, id: String) -> Result<()> {
        guard_async(async move {
            let uuid = parse_uuid(&id, "outbox event id")?;
            let commerce = self.commerce.get()?;
            commerce.outbox().mark_published(uuid).map_err(|e| from_cause(ErrCode::Internal, e))
        })
        .await
    }

    /// Record a failure on an unleased, never-scheduled event.
    #[napi]
    pub async fn record_failure(&self, id: String, error: String) -> Result<()> {
        guard_async(async move {
            let uuid = parse_uuid(&id, "outbox event id")?;
            let commerce = self.commerce.get()?;
            commerce
                .outbox()
                .record_failure(uuid, &error)
                .map_err(|e| from_cause(ErrCode::Internal, e))
        })
        .await
    }
}
