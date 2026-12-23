//! SQLite implementation of the persistent kernel approval queue.

use chrono::{DateTime, Utc};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{OptionalExtension, params};
use stateset_core::{
    ApprovalDecisionInput, ApprovalFilter, ApprovalRequest, ApprovalRequestStatus, CommerceError,
    CreateApprovalRequest, CurrencyCode, MoneyWire, Result,
};
use uuid::Uuid;

use crate::kernel::approval::{KernelApprovalRepository, validate_approval_decision};
use crate::kernel_outbox::RecordedFact;

use super::{
    kernel_outbox::record_outbox_fact, map_db_error, parse_datetime_opt_row, parse_datetime_row,
    parse_uuid_row, with_immediate_transaction,
};

/// Durable SQLite repository for multi-agent kernel approval requests.
#[derive(Debug, Clone)]
pub struct SqliteKernelApprovalRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqliteKernelApprovalRepository {
    pub(crate) const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn decide(
        &self,
        id: Uuid,
        target_status: ApprovalRequestStatus,
        event_type: &str,
        decision: &ApprovalDecisionInput,
    ) -> Result<ApprovalRequest> {
        let now = Utc::now();
        with_immediate_transaction(&self.pool, |tx| {
            let existing = tx
                .query_row(
                    "SELECT id, command_type, idempotency_key, requested_by, tenant_id, store_id,
                            scope, reason, amount, currency, payload_summary, status,
                            decided_by, decision_note, decided_at, expires_at, created_at, updated_at
                     FROM kernel_approval_requests WHERE id = ?",
                    params![id.to_string()],
                    approval_from_row,
                )
                .optional()?
                .ok_or_else(|| {
                    rusqlite::Error::ToSqlConversionFailure(Box::new(CommerceError::NotFound))
                })?;

            if let Err(err) = validate_approval_decision(&existing, decision, now) {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(err)));
            }

            let decided_by = decision.decided_by.trim().to_string();
            let decision_note = decision
                .note
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(ToOwned::to_owned);
            let now_str = now.to_rfc3339();

            let changed = tx.execute(
                "UPDATE kernel_approval_requests
                 SET status = ?, decided_by = ?, decision_note = ?, decided_at = ?, updated_at = ?
                 WHERE id = ? AND status = 'pending'",
                params![
                    target_status.as_str(),
                    decided_by,
                    decision_note,
                    now_str,
                    now_str,
                    id.to_string(),
                ],
            )?;
            if changed != 1 {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict(format!(
                        "approval request {id} was decided concurrently"
                    )),
                )));
            }

            let mut updated = existing;
            updated.status = target_status;
            updated.decided_by = Some(decided_by);
            updated.decision_note = decision_note;
            updated.decided_at = Some(now);
            updated.updated_at = now;

            record_outbox_fact(
                tx,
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
            )?;

            Ok(updated)
        })
    }
}

impl KernelApprovalRepository for SqliteKernelApprovalRepository {
    fn create(&self, input: &CreateApprovalRequest) -> Result<ApprovalRequest> {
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
        let payload_summary_value = if input.payload_summary.is_null() {
            serde_json::json!({})
        } else {
            input.payload_summary.clone()
        };
        let payload_summary = serde_json::to_string(&payload_summary_value)
            .map_err(|err| CommerceError::DatabaseError(err.to_string()))?;
        let now_str = now.to_rfc3339();
        let expires_str = input.expires_at.map(|ts| ts.to_rfc3339());

        let record = ApprovalRequest {
            id,
            command_type: command_type.clone(),
            idempotency_key: idempotency_key.clone(),
            requested_by: requested_by.clone(),
            tenant_id: tenant_id.clone(),
            store_id: store_id.clone(),
            scope: scope.clone(),
            reason: reason.clone(),
            amount: input.amount.clone(),
            payload_summary: payload_summary_value,
            status: ApprovalRequestStatus::Pending,
            decided_by: None,
            decision_note: None,
            decided_at: None,
            expires_at: input.expires_at,
            created_at: now,
            updated_at: now,
        };

        with_immediate_transaction(&self.pool, |tx| {
            let exists: bool = tx
                .query_row(
                    "SELECT 1 FROM kernel_approval_requests WHERE idempotency_key = ?",
                    params![idempotency_key],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if exists {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict(format!(
                        "approval request already exists for idempotency_key '{idempotency_key}'"
                    )),
                )));
            }

            tx.execute(
                "INSERT INTO kernel_approval_requests (
                    id, command_type, idempotency_key, requested_by, tenant_id, store_id,
                    scope, reason, amount, currency, payload_summary, status,
                    expires_at, created_at, updated_at
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?, ?)",
                params![
                    id.to_string(),
                    command_type,
                    idempotency_key,
                    requested_by,
                    tenant_id,
                    store_id,
                    scope,
                    reason,
                    amount_str,
                    currency_str,
                    payload_summary,
                    expires_str,
                    now_str,
                    now_str,
                ],
            )?;

            record_outbox_fact(
                tx,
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
            )?;

            Ok(record.clone())
        })
    }

    fn get(&self, id: Uuid) -> Result<Option<ApprovalRequest>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        conn.query_row(
            "SELECT id, command_type, idempotency_key, requested_by, tenant_id, store_id,
                    scope, reason, amount, currency, payload_summary, status,
                    decided_by, decision_note, decided_at, expires_at, created_at, updated_at
             FROM kernel_approval_requests WHERE id = ?",
            params![id.to_string()],
            approval_from_row,
        )
        .optional()
        .map_err(map_db_error)
    }

    fn get_by_idempotency_key(&self, idempotency_key: &str) -> Result<Option<ApprovalRequest>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        conn.query_row(
            "SELECT id, command_type, idempotency_key, requested_by, tenant_id, store_id,
                    scope, reason, amount, currency, payload_summary, status,
                    decided_by, decision_note, decided_at, expires_at, created_at, updated_at
             FROM kernel_approval_requests WHERE idempotency_key = ?",
            params![idempotency_key.trim()],
            approval_from_row,
        )
        .optional()
        .map_err(map_db_error)
    }

    fn list(&self, filter: &ApprovalFilter) -> Result<Vec<ApprovalRequest>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut sql = String::from(
            "SELECT id, command_type, idempotency_key, requested_by, tenant_id, store_id,
                    scope, reason, amount, currency, payload_summary, status,
                    decided_by, decision_note, decided_at, expires_at, created_at, updated_at
             FROM kernel_approval_requests WHERE 1=1",
        );
        let mut bound: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            bound.push(Box::new(status.as_str().to_string()));
        }
        if let Some(requested_by) =
            filter.requested_by.as_deref().map(str::trim).filter(|v| !v.is_empty())
        {
            sql.push_str(" AND requested_by = ?");
            bound.push(Box::new(requested_by.to_string()));
        }
        if let Some(tenant_id) =
            filter.tenant_id.as_deref().map(str::trim).filter(|v| !v.is_empty())
        {
            sql.push_str(" AND tenant_id = ?");
            bound.push(Box::new(tenant_id.to_string()));
        }
        if let Some(store_id) = filter.store_id.as_deref().map(str::trim).filter(|v| !v.is_empty())
        {
            sql.push_str(" AND store_id = ?");
            bound.push(Box::new(store_id.to_string()));
        }
        if let Some(command_type) =
            filter.command_type.as_deref().map(str::trim).filter(|v| !v.is_empty())
        {
            sql.push_str(" AND command_type = ?");
            bound.push(Box::new(command_type.to_string()));
        }
        let limit = i64::from(filter.limit.unwrap_or(100).clamp(1, 1000));
        sql.push_str(" ORDER BY created_at DESC, id ASC LIMIT ?");
        bound.push(Box::new(limit));

        let refs: Vec<&dyn rusqlite::ToSql> = bound.iter().map(AsRef::as_ref).collect();
        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let rows = stmt.query_map(refs.as_slice(), approval_from_row).map_err(map_db_error)?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(map_db_error)
    }

    fn approve(&self, id: Uuid, decision: &ApprovalDecisionInput) -> Result<ApprovalRequest> {
        self.decide(id, ApprovalRequestStatus::Approved, "kernel.approval.approved", decision)
    }

    fn deny(&self, id: Uuid, decision: &ApprovalDecisionInput) -> Result<ApprovalRequest> {
        self.decide(id, ApprovalRequestStatus::Denied, "kernel.approval.denied", decision)
    }

    fn expire_stale(&self, now: DateTime<Utc>) -> Result<u64> {
        let now_str = now.to_rfc3339();
        with_immediate_transaction(&self.pool, |tx| {
            let expired_ids: Vec<String> = {
                let mut stmt = tx.prepare(
                    "SELECT id FROM kernel_approval_requests
                     WHERE status = 'pending'
                       AND expires_at IS NOT NULL
                       AND julianday(expires_at) <= julianday(?)",
                )?;
                let rows = stmt.query_map(params![now_str], |row| row.get::<_, String>(0))?;
                rows.collect::<std::result::Result<Vec<_>, _>>()?
            };
            if expired_ids.is_empty() {
                return Ok(0);
            }
            let updated = tx.execute(
                "UPDATE kernel_approval_requests
                 SET status = 'expired', updated_at = ?
                 WHERE status = 'pending'
                   AND expires_at IS NOT NULL
                   AND julianday(expires_at) <= julianday(?)",
                params![now_str, now_str],
            )?;
            for approval_id in &expired_ids {
                record_outbox_fact(
                    tx,
                    RecordedFact {
                        event_type: "kernel.approval.expired",
                        aggregate_type: "kernel_approval",
                        aggregate_id: approval_id,
                        payload: serde_json::json!({
                            "approval_id": approval_id,
                            "expired_at": now_str,
                        }),
                    },
                )?;
            }
            Ok(u64::try_from(updated).unwrap_or(0))
        })
    }
}

fn approval_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ApprovalRequest> {
    let id = parse_uuid_row(&row.get::<_, String>("id")?, "kernel_approval_requests", "id")?;
    let status_str: String = row.get("status")?;
    let status = status_str.parse::<ApprovalRequestStatus>().map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::other(err)),
        )
    })?;
    let amount_opt: Option<String> = row.get("amount")?;
    let currency_opt: Option<String> = row.get("currency")?;
    let amount = match (amount_opt, currency_opt) {
        (Some(amount), Some(currency)) => {
            let parsed_currency: CurrencyCode = currency.parse().map_err(|err| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(std::io::Error::other(format!(
                        "invalid currency '{currency}': {err}"
                    ))),
                )
            })?;
            Some(MoneyWire { amount, currency: parsed_currency })
        }
        _ => None,
    };
    let payload_str: String = row.get("payload_summary")?;
    let payload_summary: serde_json::Value = serde_json::from_str(&payload_str).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(err))
    })?;

    Ok(ApprovalRequest {
        id,
        command_type: row.get("command_type")?,
        idempotency_key: row.get("idempotency_key")?,
        requested_by: row.get("requested_by")?,
        tenant_id: row.get("tenant_id")?,
        store_id: row.get("store_id")?,
        scope: row.get("scope")?,
        reason: row.get("reason")?,
        amount,
        payload_summary,
        status,
        decided_by: row.get("decided_by")?,
        decision_note: row.get("decision_note")?,
        decided_at: parse_datetime_opt_row(
            row.get("decided_at")?,
            "kernel_approval_requests",
            "decided_at",
        )?,
        expires_at: parse_datetime_opt_row(
            row.get("expires_at")?,
            "kernel_approval_requests",
            "expires_at",
        )?,
        created_at: parse_datetime_row(
            &row.get::<_, String>("created_at")?,
            "kernel_approval_requests",
            "created_at",
        )?,
        updated_at: parse_datetime_row(
            &row.get::<_, String>("updated_at")?,
            "kernel_approval_requests",
            "updated_at",
        )?,
    })
}
