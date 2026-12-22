//! Backend-neutral durable outbox consumer and relay API (`Commerce::outbox()`).

use std::sync::Arc;

use stateset_core::{CommerceError, Result};
use stateset_db::{
    Database, KernelOutboxEvent, KernelOutboxHealth, KernelOutboxRepository, OutboxRelayOutcome,
    exponential_backoff_seconds,
};
use uuid::Uuid;

/// Backend-neutral interface to the durable transactional `kernel_outbox`.
///
/// Works identically against SQLite and PostgreSQL backends. Every domain
/// mutation commits its outbox fact inside the same transaction as the state
/// change; downstream consumers relay those events reliably with lease tokens,
/// exponential backoff, and dead-letter inspection/redrive.
pub struct Outbox {
    db: Arc<dyn Database>,
}

impl std::fmt::Debug for Outbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Outbox").field("backend", &self.db.backend_name()).finish()
    }
}

impl Outbox {
    pub(crate) const fn new(db: Arc<dyn Database>) -> Self {
        Self { db }
    }

    fn repo(&self) -> Result<Box<dyn KernelOutboxRepository>> {
        self.db.kernel_outbox_repo().ok_or_else(|| {
            CommerceError::NotPermitted(format!(
                "{} backend does not expose a durable kernel outbox",
                self.db.backend_name()
            ))
        })
    }

    /// Return unpublished, deliverable outbox events in deterministic order.
    pub fn pending(&self, limit: u32) -> Result<Vec<KernelOutboxEvent>> {
        self.repo()?.pending(limit)
    }

    /// Atomically claim deliverable events with a lease owned by an opaque
    /// `lease_owner` token. Pass `event.lease_owner` to [`Self::mark_published_by`]
    /// or [`Self::record_failure_by`].
    pub fn claim_pending(
        &self,
        worker_id: &str,
        limit: u32,
        lease_seconds: u32,
    ) -> Result<Vec<KernelOutboxEvent>> {
        self.repo()?.claim_pending(worker_id, limit, lease_seconds)
    }

    /// Acknowledge a leased event using its returned opaque `lease_owner` token.
    pub fn mark_published_by(&self, id: Uuid, lease_token: &str) -> Result<bool> {
        self.repo()?.mark_published_by(id, lease_token)
    }

    /// Release a failed lease, schedule a retry after `retry_after_seconds`, or
    /// dead-letter the event once `attempts + 1 >= max_attempts`.
    pub fn record_failure_by(
        &self,
        id: Uuid,
        lease_token: &str,
        error: &str,
        retry_after_seconds: u32,
        max_attempts: u32,
    ) -> Result<bool> {
        self.repo()?.record_failure_by(id, lease_token, error, retry_after_seconds, max_attempts)
    }

    /// Inspect dead-lettered events in deterministic order.
    pub fn dead_letters(&self, limit: u32) -> Result<Vec<KernelOutboxEvent>> {
        self.repo()?.dead_letters(limit)
    }

    /// Return a dead-lettered event to the ready queue, optionally resetting
    /// its attempt counter to zero.
    pub fn redrive_dead_letter(&self, id: Uuid, reset_attempts: bool) -> Result<bool> {
        self.repo()?.redrive_dead_letter(id, reset_attempts)
    }

    /// Return live counts of ready, leased, delayed, dead-lettered, and
    /// published events for health checks and Prometheus lag gauges.
    pub fn delivery_health(&self) -> Result<KernelOutboxHealth> {
        self.repo()?.delivery_health()
    }

    /// Acknowledge an unleased, never-scheduled event. Prefer [`Self::claim_pending`]
    /// + [`Self::mark_published_by`] in production workers.
    pub fn mark_published(&self, id: Uuid) -> Result<()> {
        self.repo()?.mark_published(id)
    }

    /// Record a failure on an unleased, never-scheduled event.
    pub fn record_failure(&self, id: Uuid, error: &str) -> Result<()> {
        self.repo()?.record_failure(id, error)
    }

    /// Claim up to `limit` pending events and deliver each through `deliver`,
    /// automatically settling successes and scheduling bounded exponential
    /// backoff (`base_retry_seconds * 2^attempts`, capped at `max_retry_seconds`)
    /// or dead-lettering after `max_attempts`.
    #[allow(clippy::too_many_arguments)]
    pub fn deliver_batch_with_backoff<F>(
        &self,
        worker_id: &str,
        limit: u32,
        lease_seconds: u32,
        base_retry_seconds: u32,
        max_retry_seconds: u32,
        max_attempts: u32,
        mut deliver: F,
    ) -> Result<OutboxRelayOutcome>
    where
        F: FnMut(&KernelOutboxEvent) -> std::result::Result<(), String>,
    {
        if max_attempts == 0 {
            return Err(CommerceError::ValidationError(
                "max_attempts must be greater than zero".into(),
            ));
        }
        let repo = self.repo()?;
        let events = repo.claim_pending(worker_id, limit, lease_seconds)?;
        let mut outcome = OutboxRelayOutcome { claimed: events.len(), ..Default::default() };

        for event in &events {
            let Some(lease_token) = event.lease_owner.as_deref() else {
                continue;
            };
            match deliver(event) {
                Ok(()) => {
                    if repo.mark_published_by(event.id, lease_token)? {
                        outcome.published += 1;
                    }
                }
                Err(error_message) => {
                    let delay = exponential_backoff_seconds(
                        event.attempts,
                        base_retry_seconds,
                        max_retry_seconds,
                    );
                    if repo.record_failure_by(
                        event.id,
                        lease_token,
                        &error_message,
                        delay,
                        max_attempts,
                    )? {
                        if event.attempts.saturating_add(1) >= max_attempts {
                            outcome.dead_lettered += 1;
                        } else {
                            outcome.retried += 1;
                        }
                    }
                }
            }
        }

        Ok(outcome)
    }
}

#[cfg(all(test, feature = "sqlite"))]
mod tests {
    use super::*;
    use crate::{Commerce, CreateCustomer};

    #[test]
    fn outbox_relay_handles_backoff_dead_letter_and_redrive() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        commerce
            .customers()
            .create(CreateCustomer {
                email: "outbox-relay@example.com".into(),
                first_name: "Ada".into(),
                last_name: "Relay".into(),
                ..Default::default()
            })
            .expect("create customer");

        let health = commerce.outbox().delivery_health().expect("health");
        assert!(health.ready >= 1);
        assert_eq!(health.dead_lettered, 0);

        // Fail once with 0s backoff so we can immediately test retry -> dead-letter
        let first = commerce
            .outbox()
            .deliver_batch_with_backoff("worker-a", 10, 30, 0, 60, 2, |_| {
                Err("downstream 503".into())
            })
            .expect("first relay");
        assert_eq!(first.claimed, 1);
        assert_eq!(first.retried, 1);
        assert_eq!(first.dead_lettered, 0);

        // Second failure reaches max_attempts=2 -> dead-lettered
        let second = commerce
            .outbox()
            .deliver_batch_with_backoff("worker-a", 10, 30, 0, 60, 2, |_| {
                Err("downstream still down".into())
            })
            .expect("second relay");
        assert_eq!(second.claimed, 1);
        assert_eq!(second.dead_lettered, 1);

        let dead = commerce.outbox().dead_letters(10).expect("dead letters");
        assert_eq!(dead.len(), 1);
        assert_eq!(dead[0].last_error.as_deref(), Some("downstream still down"));

        // Redrive with reset_attempts = true and deliver cleanly
        assert!(commerce.outbox().redrive_dead_letter(dead[0].id, true).expect("redrive"));
        let third = commerce
            .outbox()
            .deliver_batch_with_backoff("worker-b", 10, 30, 5, 300, 3, |_| Ok(()))
            .expect("third relay");
        assert_eq!(third.published, 1);

        let after = commerce.outbox().delivery_health().expect("after health");
        assert_eq!(after.ready, 0);
        assert_eq!(after.dead_lettered, 0);
        assert!(after.published >= 1);
    }

    #[test]
    fn exponential_backoff_bounds_cleanly() {
        assert_eq!(exponential_backoff_seconds(0, 5, 300), 5);
        assert_eq!(exponential_backoff_seconds(1, 5, 300), 10);
        assert_eq!(exponential_backoff_seconds(2, 5, 300), 20);
        assert_eq!(exponential_backoff_seconds(10, 5, 300), 300);
        assert_eq!(exponential_backoff_seconds(40, 5, 300), 300);
        assert_eq!(exponential_backoff_seconds(0, 0, 300), 0);
    }
}
