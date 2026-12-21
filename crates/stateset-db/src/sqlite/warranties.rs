//! SQLite implementation of warranty repository

use super::kernel_outbox::record_outbox_fact;
use super::{
    build_in_clause, map_db_error, params_refs, parse_datetime_opt_row, parse_datetime_row,
    parse_decimal_opt_row, parse_enum_row, parse_uuid_opt_row, parse_uuid_row, uuid_params,
    with_immediate_transaction,
};
use crate::kernel_outbox::RecordedFact;
use crate::rules::warranties::{ExpiryWindow, expiry_window};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{OptionalExtension, Row, params};
use stateset_core::{
    BatchResult, ClaimResolution, ClaimStatus, CommerceError, CreateWarranty, CreateWarrantyClaim,
    CustomerId, OrderId, OrderItemId, ProductId, Result, UpdateWarranty, UpdateWarrantyClaim,
    Warranty, WarrantyClaim, WarrantyClaimFilter, WarrantyFilter, WarrantyId, WarrantyRepository,
    WarrantyStatus, generate_claim_number, generate_warranty_number, validate_batch_size,
};
use uuid::Uuid;

#[derive(Debug)]
pub struct SqliteWarrantyRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqliteWarrantyRepository {
    pub(super) fn create_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        input: CreateWarranty,
    ) -> rusqlite::Result<Warranty> {
        let id = WarrantyId::new();
        let now = chrono::Utc::now();
        let warranty_number = generate_warranty_number();
        let purchase_date = input.purchase_date.unwrap_or(now);
        let start_date = input.start_date.unwrap_or(purchase_date);

        // Calculate end date from duration if not provided
        let end_date = input.end_date.or_else(|| {
            input
                .duration_months
                .map(|months| start_date + chrono::Duration::days(i64::from(months) * 30))
        });

        let warranty_type = input.warranty_type.unwrap_or_default();
        let customer_id = input
            .resolve_customer(order_customer(tx, input.order_id).map_err(Self::smuggle)?)
            .map_err(Self::smuggle)?;
        let id_str = id.to_string();
        tx.execute(
            "INSERT INTO warranties (id, warranty_number, customer_id, order_id, order_item_id,
             product_id, sku, serial_number, status, warranty_type, provider, coverage_description,
             purchase_date, start_date, end_date, duration_months, max_coverage_amount, deductible,
             max_claims, claims_used, terms, notes, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                &id_str,
                &warranty_number,
                customer_id.to_string(),
                input.order_id.map(|id| id.to_string()),
                input.order_item_id.map(|id| id.to_string()),
                input.product_id.map(|id| id.to_string()),
                &input.sku,
                &input.serial_number,
                WarrantyStatus::Active.to_string(),
                warranty_type.to_string(),
                &input.provider,
                &input.coverage_description,
                purchase_date.to_rfc3339(),
                start_date.to_rfc3339(),
                end_date.map(|d| d.to_rfc3339()),
                input.duration_months,
                input.max_coverage_amount.map(|d| d.to_string()),
                input.deductible.map(|d| d.to_string()),
                input.max_claims,
                0,
                &input.terms,
                &input.notes,
                now.to_rfc3339(),
                now.to_rfc3339(),
            ],
        )?;
        record_outbox_fact(
            tx,
            RecordedFact {
                event_type: "warranty.created",
                aggregate_type: "warranty",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "warranty_id": id_str,
                    "warranty_number": warranty_number,
                    "customer_id": customer_id.to_string(),
                    "order_id": input.order_id.map(|id| id.to_string()),
                    "product_id": input.product_id.map(|id| id.to_string()),
                    "sku": input.sku,
                    "warranty_type": warranty_type.to_string(),
                    "status": WarrantyStatus::Active.to_string(),
                    "duration_months": input.duration_months,
                    "max_claims": input.max_claims,
                    "max_coverage_amount": input.max_coverage_amount.map(|d| d.to_string()),
                    "deductible": input.deductible.map(|d| d.to_string()),
                }),
            },
        )?;
        Self::load_warranty_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))
    }

    pub(super) fn create_claim_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        input: CreateWarrantyClaim,
    ) -> Result<WarrantyClaim> {
        let id = Uuid::new_v4();
        let now = chrono::Utc::now();
        let claim_number = generate_claim_number();

        // One IMMEDIATE transaction so concurrent claims serialize (with
        // retry) instead of failing with SQLITE_BUSY — and so the validity
        // decision is taken on the row this transaction owns. Read on the pool
        // first, the warranty could be voided or expired between the
        // `is_valid()` check and the increment, and the claim was filed (and a
        // claim slot burned) against a warranty that was already dead.
        (|| -> rusqlite::Result<_> {
            let warranty = Self::load_warranty_tx(tx, input.warranty_id)?
                .ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;
            if !warranty.is_valid() {
                return Err(Self::smuggle(CommerceError::ValidationError(
                    "Warranty is not valid for claims".to_string(),
                )));
            }

            // Status, expiry and max_claims are all re-asserted by the
            // increment itself, so nothing can slip between the read above and
            // the write below even if the transaction is ever relaxed.
            let rows = tx.execute(
                "UPDATE warranties SET claims_used = claims_used + 1, updated_at = ?1
                     WHERE id = ?2 AND status = ?3
                       AND (end_date IS NULL OR end_date > ?1)
                       AND (max_claims IS NULL OR claims_used < max_claims)",
                params![
                    now.to_rfc3339(),
                    input.warranty_id.to_string(),
                    WarrantyStatus::Active.to_string(),
                ],
            )?;
            if rows == 0 {
                return Err(Self::smuggle(CommerceError::ValidationError(
                    "Warranty claim limit reached".to_string(),
                )));
            }

            let claim_id_str = id.to_string();
            tx.execute(
                "INSERT INTO warranty_claims (id, claim_number, warranty_id, customer_id, status,
                 resolution, issue_description, issue_category, issue_date, contact_phone, contact_email,
                 shipping_address, customer_notes, submitted_at, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    &claim_id_str,
                    &claim_number,
                    input.warranty_id.to_string(),
                    warranty.customer_id.to_string(),
                    ClaimStatus::Submitted.to_string(),
                    ClaimResolution::None.to_string(),
                    &input.issue_description,
                    &input.issue_category,
                    input.issue_date.map(|d| d.to_rfc3339()),
                    &input.contact_phone,
                    &input.contact_email,
                    &input.shipping_address,
                    &input.customer_notes,
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            )?;

            record_outbox_fact(
                tx,
                RecordedFact {
                    event_type: "warranty_claim.created",
                    aggregate_type: "warranty_claim",
                    aggregate_id: &claim_id_str,
                    payload: serde_json::json!({
                        "claim_id": claim_id_str,
                        "claim_number": claim_number,
                        "warranty_id": input.warranty_id.to_string(),
                        "customer_id": warranty.customer_id.to_string(),
                        "status": ClaimStatus::Submitted.to_string(),
                        "issue_category": input.issue_category,
                        "claims_used": warranty.claims_used + 1,
                    }),
                },
            )?;

            Ok(())
        })().map_err(map_db_error)?;

        Self::load_claim_tx(tx, id).map_err(map_db_error)?.ok_or(CommerceError::NotFound)
    }

    pub(super) fn approve_claim_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<WarrantyClaim> {
        let now = chrono::Utc::now();
        let claim_id_str = id.to_string();
        let existing =
            Self::load_claim_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;
        Self::ensure_claim_can_approve(&existing).map_err(Self::smuggle)?;
        let rows = tx.execute(
            "UPDATE warranty_claims SET status = ?1, approved_at = ?2, updated_at = ?2
             WHERE id = ?3 AND status IN (?4, ?5, ?6)",
            params![
                ClaimStatus::Approved.to_string(),
                now.to_rfc3339(),
                &claim_id_str,
                ClaimStatus::Submitted.to_string(),
                ClaimStatus::UnderReview.to_string(),
                ClaimStatus::InfoRequested.to_string(),
            ],
        )?;
        if rows == 0 {
            return Err(Self::smuggle(CommerceError::Conflict(format!(
                "Warranty claim {id} changed concurrently"
            ))));
        }
        record_outbox_fact(
            tx,
            RecordedFact {
                event_type: "warranty_claim.approved",
                aggregate_type: "warranty_claim",
                aggregate_id: &claim_id_str,
                payload: serde_json::json!({
                    "claim_id": claim_id_str,
                    "claim_number": existing.claim_number,
                    "warranty_id": existing.warranty_id.to_string(),
                    "customer_id": existing.customer_id.to_string(),
                    "previous_status": existing.status.to_string(),
                    "status": ClaimStatus::Approved.to_string(),
                }),
            },
        )?;
        Self::load_claim_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))
    }

    pub(super) fn deny_claim_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        reason: &str,
    ) -> rusqlite::Result<WarrantyClaim> {
        if reason.trim().is_empty() {
            return Err(Self::smuggle(CommerceError::ValidationError(
                "Denial reason is required".to_string(),
            )));
        }
        let now = chrono::Utc::now();
        let claim_id_str = id.to_string();
        let existing =
            Self::load_claim_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;
        Self::ensure_claim_can_deny(&existing).map_err(Self::smuggle)?;
        let rows = tx.execute(
            "UPDATE warranty_claims SET status = ?1, resolution = ?2, denial_reason = ?3,
                 resolved_at = ?4, updated_at = ?4
             WHERE id = ?5 AND status IN (?6, ?7, ?8)",
            params![
                ClaimStatus::Denied.to_string(),
                ClaimResolution::Denied.to_string(),
                reason,
                now.to_rfc3339(),
                &claim_id_str,
                ClaimStatus::Submitted.to_string(),
                ClaimStatus::UnderReview.to_string(),
                ClaimStatus::InfoRequested.to_string(),
            ],
        )?;
        if rows == 0 {
            return Err(Self::smuggle(CommerceError::Conflict(format!(
                "Warranty claim {id} changed concurrently"
            ))));
        }
        record_outbox_fact(
            tx,
            RecordedFact {
                event_type: "warranty_claim.denied",
                aggregate_type: "warranty_claim",
                aggregate_id: &claim_id_str,
                payload: serde_json::json!({
                    "claim_id": claim_id_str,
                    "claim_number": existing.claim_number,
                    "warranty_id": existing.warranty_id.to_string(),
                    "customer_id": existing.customer_id.to_string(),
                    "previous_status": existing.status.to_string(),
                    "status": ClaimStatus::Denied.to_string(),
                    "resolution": ClaimResolution::Denied.to_string(),
                }),
            },
        )?;
        Self::load_claim_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))
    }

    pub(super) fn complete_claim_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        resolution: ClaimResolution,
    ) -> rusqlite::Result<WarrantyClaim> {
        Self::ensure_resolution_can_complete(resolution).map_err(Self::smuggle)?;
        let now = chrono::Utc::now();
        let claim_id_str = id.to_string();
        let existing =
            Self::load_claim_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;
        Self::ensure_claim_can_complete(&existing).map_err(Self::smuggle)?;
        let rows = tx.execute(
            "UPDATE warranty_claims SET status = ?1, resolution = ?2, resolved_at = ?3,
                 updated_at = ?3
             WHERE id = ?4 AND status IN (?5, ?6)",
            params![
                ClaimStatus::Completed.to_string(),
                resolution.to_string(),
                now.to_rfc3339(),
                &claim_id_str,
                ClaimStatus::Approved.to_string(),
                ClaimStatus::InProgress.to_string(),
            ],
        )?;
        if rows == 0 {
            return Err(Self::smuggle(CommerceError::Conflict(format!(
                "Warranty claim {id} changed concurrently"
            ))));
        }
        record_outbox_fact(
            tx,
            RecordedFact {
                event_type: "warranty_claim.completed",
                aggregate_type: "warranty_claim",
                aggregate_id: &claim_id_str,
                payload: serde_json::json!({
                    "claim_id": claim_id_str,
                    "claim_number": existing.claim_number,
                    "warranty_id": existing.warranty_id.to_string(),
                    "customer_id": existing.customer_id.to_string(),
                    "previous_status": existing.status.to_string(),
                    "status": ClaimStatus::Completed.to_string(),
                    "resolution": resolution.to_string(),
                }),
            },
        )?;
        Self::load_claim_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))
    }

    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    /// Wrap a domain error so it survives the `rusqlite` closure boundary of
    /// [`with_immediate_transaction`]; `map_db_error` unwraps it again.
    fn smuggle(err: CommerceError) -> rusqlite::Error {
        rusqlite::Error::ToSqlConversionFailure(Box::new(err))
    }

    /// Read a warranty through the transaction that is about to write it.
    fn load_warranty_tx(
        tx: &rusqlite::Transaction<'_>,
        id: WarrantyId,
    ) -> rusqlite::Result<Option<Warranty>> {
        let mut stmt = tx.prepare("SELECT * FROM warranties WHERE id = ?")?;
        match stmt.query_row([id.to_string()], Self::row_to_warranty) {
            Ok(warranty) => Ok(Some(warranty)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Read a claim through the transaction that is about to write it.
    fn load_claim_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<Option<WarrantyClaim>> {
        let mut stmt = tx.prepare("SELECT * FROM warranty_claims WHERE id = ?")?;
        match stmt.query_row([id.to_string()], Self::row_to_claim) {
            Ok(claim) => Ok(Some(claim)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn ensure_can_void(warranty: &Warranty) -> Result<()> {
        match warranty.status {
            WarrantyStatus::Active | WarrantyStatus::Transferred => Ok(()),
            WarrantyStatus::Expired => {
                Err(CommerceError::ValidationError("Cannot void an expired warranty".to_string()))
            }
            WarrantyStatus::Voided => {
                Err(CommerceError::ValidationError("Warranty is already voided".to_string()))
            }
            _ => Err(CommerceError::ValidationError(format!(
                "Cannot void warranty in status: {:?}",
                warranty.status
            ))),
        }
    }

    fn ensure_can_expire(warranty: &Warranty) -> Result<()> {
        match warranty.status {
            WarrantyStatus::Active | WarrantyStatus::Transferred => Ok(()),
            WarrantyStatus::Expired => {
                Err(CommerceError::ValidationError("Warranty is already expired".to_string()))
            }
            WarrantyStatus::Voided => {
                Err(CommerceError::ValidationError("Cannot expire a voided warranty".to_string()))
            }
            _ => Err(CommerceError::ValidationError(format!(
                "Cannot expire warranty in status: {:?}",
                warranty.status
            ))),
        }
    }

    fn ensure_can_transfer(warranty: &Warranty, new_customer_id: CustomerId) -> Result<()> {
        match warranty.status {
            WarrantyStatus::Active | WarrantyStatus::Transferred => {
                if warranty.customer_id == new_customer_id {
                    return Err(CommerceError::ValidationError(
                        "Warranty already belongs to this customer".to_string(),
                    ));
                }
                Ok(())
            }
            WarrantyStatus::Expired => {
                Err(CommerceError::Conflict("Cannot transfer an expired warranty".to_string()))
            }
            WarrantyStatus::Voided => {
                Err(CommerceError::Conflict("Cannot transfer a voided warranty".to_string()))
            }
            _ => Err(CommerceError::Conflict(format!(
                "Cannot transfer warranty in status: {:?}",
                warranty.status
            ))),
        }
    }

    fn ensure_claim_can_approve(claim: &WarrantyClaim) -> Result<()> {
        match claim.status {
            ClaimStatus::Submitted | ClaimStatus::UnderReview | ClaimStatus::InfoRequested => {
                Ok(())
            }
            ClaimStatus::Approved => {
                Err(CommerceError::Conflict("Claim is already approved".to_string()))
            }
            ClaimStatus::Denied => {
                Err(CommerceError::Conflict("Cannot approve a denied claim".to_string()))
            }
            ClaimStatus::Completed => {
                Err(CommerceError::Conflict("Cannot approve a completed claim".to_string()))
            }
            ClaimStatus::Cancelled => {
                Err(CommerceError::Conflict("Cannot approve a cancelled claim".to_string()))
            }
            ClaimStatus::InProgress => Err(CommerceError::Conflict(
                "Cannot approve a claim already in progress".to_string(),
            )),
            _ => Err(CommerceError::Conflict(format!(
                "Cannot approve claim in status: {:?}",
                claim.status
            ))),
        }
    }

    fn ensure_claim_can_deny(claim: &WarrantyClaim) -> Result<()> {
        match claim.status {
            ClaimStatus::Submitted | ClaimStatus::UnderReview | ClaimStatus::InfoRequested => {
                Ok(())
            }
            ClaimStatus::Approved => {
                Err(CommerceError::Conflict("Cannot deny an approved claim".to_string()))
            }
            ClaimStatus::Denied => {
                Err(CommerceError::Conflict("Claim is already denied".to_string()))
            }
            ClaimStatus::Completed => {
                Err(CommerceError::Conflict("Cannot deny a completed claim".to_string()))
            }
            ClaimStatus::Cancelled => {
                Err(CommerceError::Conflict("Cannot deny a cancelled claim".to_string()))
            }
            ClaimStatus::InProgress => {
                Err(CommerceError::Conflict("Cannot deny a claim in progress".to_string()))
            }
            _ => Err(CommerceError::Conflict(format!(
                "Cannot deny claim in status: {:?}",
                claim.status
            ))),
        }
    }

    fn ensure_claim_can_complete(claim: &WarrantyClaim) -> Result<()> {
        match claim.status {
            ClaimStatus::Approved | ClaimStatus::InProgress => {}
            ClaimStatus::Submitted | ClaimStatus::UnderReview | ClaimStatus::InfoRequested => {
                return Err(CommerceError::Conflict(
                    "Claim must be approved before completion".to_string(),
                ));
            }
            ClaimStatus::Denied => {
                return Err(CommerceError::Conflict("Cannot complete a denied claim".to_string()));
            }
            ClaimStatus::Completed => {
                return Err(CommerceError::Conflict("Claim is already completed".to_string()));
            }
            ClaimStatus::Cancelled => {
                return Err(CommerceError::Conflict(
                    "Cannot complete a cancelled claim".to_string(),
                ));
            }
            _ => {
                return Err(CommerceError::Conflict(format!(
                    "Cannot complete claim in status: {:?}",
                    claim.status
                )));
            }
        }

        Ok(())
    }

    /// The resolution a completion carries is caller input, not repository
    /// state: it is rejected before the guarded UPDATE runs, and stays a
    /// validation error rather than a conflict.
    fn ensure_resolution_can_complete(resolution: ClaimResolution) -> Result<()> {
        match resolution {
            ClaimResolution::None => Err(CommerceError::ValidationError(
                "Claim resolution is required for completion".to_string(),
            )),
            ClaimResolution::Denied => Err(CommerceError::ValidationError(
                "Use deny_claim for denied resolutions".to_string(),
            )),
            _ => Ok(()),
        }
    }

    fn ensure_claim_can_cancel(claim: &WarrantyClaim) -> Result<()> {
        match claim.status {
            ClaimStatus::Submitted
            | ClaimStatus::UnderReview
            | ClaimStatus::InfoRequested
            | ClaimStatus::Approved
            | ClaimStatus::InProgress => Ok(()),
            ClaimStatus::Denied => {
                Err(CommerceError::Conflict("Cannot cancel a denied claim".to_string()))
            }
            ClaimStatus::Completed => {
                Err(CommerceError::Conflict("Cannot cancel a completed claim".to_string()))
            }
            ClaimStatus::Cancelled => {
                Err(CommerceError::Conflict("Claim is already cancelled".to_string()))
            }
            _ => Err(CommerceError::Conflict(format!(
                "Cannot cancel claim in status: {:?}",
                claim.status
            ))),
        }
    }

    fn ensure_claim_transition(current: ClaimStatus, next: ClaimStatus) -> Result<()> {
        if current == next {
            return Ok(());
        }

        let allowed = match current {
            ClaimStatus::Submitted => matches!(
                next,
                ClaimStatus::UnderReview
                    | ClaimStatus::InfoRequested
                    | ClaimStatus::Approved
                    | ClaimStatus::Denied
                    | ClaimStatus::Cancelled
            ),
            ClaimStatus::UnderReview => matches!(
                next,
                ClaimStatus::InfoRequested
                    | ClaimStatus::Approved
                    | ClaimStatus::Denied
                    | ClaimStatus::InProgress
                    | ClaimStatus::Cancelled
            ),
            ClaimStatus::InfoRequested => matches!(
                next,
                ClaimStatus::UnderReview
                    | ClaimStatus::Approved
                    | ClaimStatus::Denied
                    | ClaimStatus::Cancelled
            ),
            ClaimStatus::Approved => matches!(
                next,
                ClaimStatus::InProgress | ClaimStatus::Completed | ClaimStatus::Cancelled
            ),
            ClaimStatus::InProgress => {
                matches!(next, ClaimStatus::Completed | ClaimStatus::Cancelled)
            }
            ClaimStatus::Denied | ClaimStatus::Completed | ClaimStatus::Cancelled => false,
            _ => false,
        };

        if allowed {
            Ok(())
        } else {
            Err(CommerceError::ValidationError(format!(
                "Invalid claim status transition from {current} to {next}"
            )))
        }
    }

    fn row_to_warranty(row: &Row<'_>) -> rusqlite::Result<Warranty> {
        Ok(Warranty {
            id: WarrantyId::from(parse_uuid_row(&row.get::<_, String>("id")?, "warranty", "id")?),
            warranty_number: row.get("warranty_number")?,
            customer_id: CustomerId::from(parse_uuid_row(
                &row.get::<_, String>("customer_id")?,
                "warranty",
                "customer_id",
            )?),
            order_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("order_id")?,
                "warranty",
                "order_id",
            )?
            .map(OrderId::from),
            order_item_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("order_item_id")?,
                "warranty",
                "order_item_id",
            )?
            .map(OrderItemId::from),
            product_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("product_id")?,
                "warranty",
                "product_id",
            )?
            .map(ProductId::from),
            sku: row.get("sku")?,
            serial_number: row.get("serial_number")?,
            status: parse_enum_row(&row.get::<_, String>("status")?, "warranty", "status")?,
            warranty_type: parse_enum_row(
                &row.get::<_, String>("warranty_type")?,
                "warranty",
                "warranty_type",
            )?,
            provider: row.get("provider")?,
            coverage_description: row.get("coverage_description")?,
            purchase_date: parse_datetime_row(
                &row.get::<_, String>("purchase_date")?,
                "warranty",
                "purchase_date",
            )?,
            start_date: parse_datetime_row(
                &row.get::<_, String>("start_date")?,
                "warranty",
                "start_date",
            )?,
            end_date: parse_datetime_opt_row(
                row.get::<_, Option<String>>("end_date")?,
                "warranty",
                "end_date",
            )?,
            duration_months: row.get("duration_months")?,
            max_coverage_amount: parse_decimal_opt_row(
                row.get::<_, Option<String>>("max_coverage_amount")?,
                "warranty",
                "max_coverage_amount",
            )?,
            deductible: parse_decimal_opt_row(
                row.get::<_, Option<String>>("deductible")?,
                "warranty",
                "deductible",
            )?,
            max_claims: row.get("max_claims")?,
            claims_used: row.get("claims_used")?,
            terms: row.get("terms")?,
            notes: row.get("notes")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "warranty",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "warranty",
                "updated_at",
            )?,
        })
    }

    fn row_to_claim(row: &Row<'_>) -> rusqlite::Result<WarrantyClaim> {
        Ok(WarrantyClaim {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "warranty_claim", "id")?,
            claim_number: row.get("claim_number")?,
            warranty_id: WarrantyId::from(parse_uuid_row(
                &row.get::<_, String>("warranty_id")?,
                "warranty_claim",
                "warranty_id",
            )?),
            customer_id: CustomerId::from(parse_uuid_row(
                &row.get::<_, String>("customer_id")?,
                "warranty_claim",
                "customer_id",
            )?),
            status: parse_enum_row(&row.get::<_, String>("status")?, "warranty_claim", "status")?,
            resolution: parse_enum_row(
                &row.get::<_, String>("resolution")?,
                "warranty_claim",
                "resolution",
            )?,
            issue_description: row.get("issue_description")?,
            issue_category: row.get("issue_category")?,
            issue_date: parse_datetime_opt_row(
                row.get::<_, Option<String>>("issue_date")?,
                "warranty_claim",
                "issue_date",
            )?,
            contact_phone: row.get("contact_phone")?,
            contact_email: row.get("contact_email")?,
            shipping_address: row.get("shipping_address")?,
            repair_cost: parse_decimal_opt_row(
                row.get::<_, Option<String>>("repair_cost")?,
                "warranty_claim",
                "repair_cost",
            )?,
            replacement_product_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("replacement_product_id")?,
                "warranty_claim",
                "replacement_product_id",
            )?
            .map(ProductId::from),
            refund_amount: parse_decimal_opt_row(
                row.get::<_, Option<String>>("refund_amount")?,
                "warranty_claim",
                "refund_amount",
            )?,
            denial_reason: row.get("denial_reason")?,
            internal_notes: row.get("internal_notes")?,
            customer_notes: row.get("customer_notes")?,
            submitted_at: parse_datetime_row(
                &row.get::<_, String>("submitted_at")?,
                "warranty_claim",
                "submitted_at",
            )?,
            approved_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("approved_at")?,
                "warranty_claim",
                "approved_at",
            )?,
            resolved_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("resolved_at")?,
                "warranty_claim",
                "resolved_at",
            )?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "warranty_claim",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "warranty_claim",
                "updated_at",
            )?,
        })
    }
}

/// The customer of `order_id` (`None` when no order is named or the store
/// holds no such order): a warranty
/// sold against an order belongs to that order's customer
/// ([`CreateWarranty::resolve_customer`]).
fn order_customer(
    conn: &rusqlite::Connection,
    order_id: Option<stateset_core::OrderId>,
) -> Result<Option<stateset_core::CustomerId>> {
    let Some(order_id) = order_id else { return Ok(None) };
    let raw: Option<String> = conn
        .query_row("SELECT customer_id FROM orders WHERE id = ?", [order_id.to_string()], |row| {
            row.get(0)
        })
        .optional()
        .map_err(map_db_error)?;
    raw.map(|raw| {
        raw.parse()
            .map_err(|e| CommerceError::DatabaseError(format!("order {order_id} customer_id: {e}")))
    })
    .transpose()
}

/// Append the predicates of a [`WarrantyFilter`]. `list` and `count` both
/// build their query from this, so a filtered count always describes the
/// filtered list.
fn push_warranty_filters(
    sql: &mut String,
    params: &mut Vec<Box<dyn rusqlite::ToSql>>,
    filter: &WarrantyFilter,
) {
    if let Some(customer_id) = &filter.customer_id {
        sql.push_str(" AND customer_id = ?");
        params.push(Box::new(customer_id.to_string()));
    }
    if let Some(order_id) = &filter.order_id {
        sql.push_str(" AND order_id = ?");
        params.push(Box::new(order_id.to_string()));
    }
    if let Some(product_id) = &filter.product_id {
        sql.push_str(" AND product_id = ?");
        params.push(Box::new(product_id.to_string()));
    }
    if let Some(sku) = &filter.sku {
        sql.push_str(" AND sku = ?");
        params.push(Box::new(sku.clone()));
    }
    if let Some(serial_number) = &filter.serial_number {
        sql.push_str(" AND serial_number = ?");
        params.push(Box::new(serial_number.clone()));
    }
    if let Some(warranty_type) = &filter.warranty_type {
        sql.push_str(" AND warranty_type = ?");
        params.push(Box::new(warranty_type.to_string()));
    }
    if let Some(status) = &filter.status {
        sql.push_str(" AND status = ?");
        params.push(Box::new(status.to_string()));
    }
    if filter.active_only.unwrap_or(false) {
        sql.push_str(" AND status = 'active' AND (end_date IS NULL OR end_date > datetime('now'))");
    }
    // Coverage that ends after now and no later than `days` from now. A
    // warranty with no end date never expires, so it never matches.
    // `end_date` is written with `to_rfc3339()` in UTC, so comparing the
    // strings compares the instants.
    if let Some(days) = filter.expiring_within_days {
        let now = chrono::Utc::now();
        match expiry_window(now, days) {
            ExpiryWindow::Empty => sql.push_str(" AND 0"),
            ExpiryWindow::Until(until) => {
                sql.push_str(" AND end_date IS NOT NULL AND end_date > ? AND end_date <= ?");
                params.push(Box::new(now.to_rfc3339()));
                params.push(Box::new(until.to_rfc3339()));
            }
            ExpiryWindow::Unbounded => {
                sql.push_str(" AND end_date IS NOT NULL AND end_date > ?");
                params.push(Box::new(now.to_rfc3339()));
            }
        }
    }
}

/// Append the predicates of a [`WarrantyClaimFilter`], shared by
/// `list_claims` and `count_claims`. The date range is on `submitted_at`,
/// the moment the claim was filed.
fn push_claim_filters(
    sql: &mut String,
    params: &mut Vec<Box<dyn rusqlite::ToSql>>,
    filter: &WarrantyClaimFilter,
) {
    if let Some(warranty_id) = &filter.warranty_id {
        sql.push_str(" AND warranty_id = ?");
        params.push(Box::new(warranty_id.to_string()));
    }
    if let Some(customer_id) = &filter.customer_id {
        sql.push_str(" AND customer_id = ?");
        params.push(Box::new(customer_id.to_string()));
    }
    if let Some(status) = &filter.status {
        sql.push_str(" AND status = ?");
        params.push(Box::new(status.to_string()));
    }
    if let Some(resolution) = &filter.resolution {
        sql.push_str(" AND resolution = ?");
        params.push(Box::new(resolution.to_string()));
    }
    if let Some(from_date) = &filter.from_date {
        sql.push_str(" AND submitted_at >= ?");
        params.push(Box::new(from_date.to_rfc3339()));
    }
    if let Some(to_date) = &filter.to_date {
        sql.push_str(" AND submitted_at <= ?");
        params.push(Box::new(to_date.to_rfc3339()));
    }
}

impl WarrantyRepository for SqliteWarrantyRepository {
    fn create(&self, input: CreateWarranty) -> Result<Warranty> {
        with_immediate_transaction(&self.pool, |tx| self.create_in_tx(tx, input.clone()))
    }

    fn get(&self, id: WarrantyId) -> Result<Option<Warranty>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt =
            conn.prepare("SELECT * FROM warranties WHERE id = ?").map_err(map_db_error)?;
        let result = stmt.query_row([id.to_string()], Self::row_to_warranty);
        match result {
            Ok(warranty) => Ok(Some(warranty)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn get_by_number(&self, warranty_number: &str) -> Result<Option<Warranty>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT * FROM warranties WHERE warranty_number = ?")
            .map_err(map_db_error)?;
        let result = stmt.query_row([warranty_number], Self::row_to_warranty);
        match result {
            Ok(warranty) => Ok(Some(warranty)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn get_by_serial(&self, serial_number: &str) -> Result<Option<Warranty>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT * FROM warranties WHERE serial_number = ?")
            .map_err(map_db_error)?;
        let result = stmt.query_row([serial_number], Self::row_to_warranty);
        match result {
            Ok(warranty) => Ok(Some(warranty)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn update(&self, id: WarrantyId, input: UpdateWarranty) -> Result<Warranty> {
        let now = chrono::Utc::now();
        with_immediate_transaction(&self.pool, |tx| {
            let warranty = Self::load_warranty_tx(tx, id)?
                .ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;
            let new_status = input.status.unwrap_or(warranty.status);
            let id_str = id.to_string();
            tx.execute(
                "UPDATE warranties SET status = ?, serial_number = ?, end_date = ?,
                 coverage_description = ?, terms = ?, notes = ?, updated_at = ? WHERE id = ?",
                params![
                    new_status.to_string(),
                    input.serial_number.clone().or(warranty.serial_number),
                    input
                        .end_date
                        .map(|d| d.to_rfc3339())
                        .or(warranty.end_date.map(|d| d.to_rfc3339())),
                    input.coverage_description.clone().or(warranty.coverage_description),
                    input.terms.clone().or(warranty.terms),
                    input.notes.clone().or(warranty.notes),
                    now.to_rfc3339(),
                    &id_str,
                ],
            )?;
            record_outbox_fact(
                tx,
                RecordedFact {
                    event_type: "warranty.updated",
                    aggregate_type: "warranty",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "warranty_id": id_str,
                        "warranty_number": warranty.warranty_number,
                        "customer_id": warranty.customer_id.to_string(),
                        "previous_status": warranty.status.to_string(),
                        "status": new_status.to_string(),
                    }),
                },
            )?;
            Self::load_warranty_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))
        })
    }

    fn list(&self, filter: WarrantyFilter) -> Result<Vec<Warranty>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut sql = "SELECT * FROM warranties WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        push_warranty_filters(&mut sql, &mut params_vec, &filter);

        sql.push_str(" ORDER BY created_at DESC");

        crate::sqlite::append_limit_offset(&mut sql, filter.limit, filter.offset);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let rows =
            stmt.query_map(params_refs.as_slice(), Self::row_to_warranty).map_err(map_db_error)?;

        let mut warranties = Vec::new();
        for row in rows {
            warranties.push(row.map_err(map_db_error)?);
        }
        Ok(warranties)
    }

    fn for_customer(&self, customer_id: CustomerId) -> Result<Vec<Warranty>> {
        self.list(WarrantyFilter { customer_id: Some(customer_id), ..Default::default() })
    }

    fn for_order(&self, order_id: OrderId) -> Result<Vec<Warranty>> {
        self.list(WarrantyFilter { order_id: Some(order_id), ..Default::default() })
    }

    fn void(&self, id: WarrantyId) -> Result<Warranty> {
        let now = chrono::Utc::now();
        with_immediate_transaction(&self.pool, |tx| {
            let existing = Self::load_warranty_tx(tx, id)?
                .ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;
            Self::ensure_can_void(&existing).map_err(Self::smuggle)?;
            let id_str = id.to_string();
            let rows = tx.execute(
                "UPDATE warranties SET status = ?1, updated_at = ?2
                 WHERE id = ?3 AND status IN (?4, ?5)",
                params![
                    WarrantyStatus::Voided.to_string(),
                    now.to_rfc3339(),
                    &id_str,
                    WarrantyStatus::Active.to_string(),
                    WarrantyStatus::Transferred.to_string(),
                ],
            )?;
            if rows != 1 {
                return Err(Self::smuggle(CommerceError::Conflict(format!(
                    "Warranty {id} changed concurrently"
                ))));
            }
            record_outbox_fact(
                tx,
                RecordedFact {
                    event_type: "warranty.voided",
                    aggregate_type: "warranty",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "warranty_id": id_str,
                        "customer_id": existing.customer_id.to_string(),
                        "previous_status": existing.status.to_string(),
                        "status": WarrantyStatus::Voided.to_string(),
                    }),
                },
            )?;
            Self::load_warranty_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))
        })
    }

    fn expire(&self, id: WarrantyId) -> Result<Warranty> {
        let now = chrono::Utc::now();
        with_immediate_transaction(&self.pool, |tx| {
            let existing = Self::load_warranty_tx(tx, id)?
                .ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;
            Self::ensure_can_expire(&existing).map_err(Self::smuggle)?;
            let id_str = id.to_string();
            let rows = tx.execute(
                "UPDATE warranties SET status = ?1, updated_at = ?2
                 WHERE id = ?3 AND status IN (?4, ?5)",
                params![
                    WarrantyStatus::Expired.to_string(),
                    now.to_rfc3339(),
                    &id_str,
                    WarrantyStatus::Active.to_string(),
                    WarrantyStatus::Transferred.to_string(),
                ],
            )?;
            if rows != 1 {
                return Err(Self::smuggle(CommerceError::Conflict(format!(
                    "Warranty {id} changed concurrently"
                ))));
            }
            record_outbox_fact(
                tx,
                RecordedFact {
                    event_type: "warranty.expired",
                    aggregate_type: "warranty",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "warranty_id": id_str,
                        "customer_id": existing.customer_id.to_string(),
                        "previous_status": existing.status.to_string(),
                        "status": WarrantyStatus::Expired.to_string(),
                    }),
                },
            )?;
            Self::load_warranty_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))
        })
    }

    /// Transfer a warranty to a new owner.
    ///
    /// Everything `ensure_can_transfer` decides lives in the UPDATE's own
    /// `WHERE`, so the check and the write are one statement. Read on the pool
    /// and written unconditionally, the transfer could land on a warranty that
    /// had been voided or expired in the meantime, resurrecting it as
    /// `transferred`.
    fn transfer(&self, id: WarrantyId, new_customer_id: CustomerId) -> Result<Warranty> {
        let now = chrono::Utc::now();

        with_immediate_transaction(&self.pool, |tx| {
            let existing = Self::load_warranty_tx(tx, id)?
                .ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;
            Self::ensure_can_transfer(&existing, new_customer_id).map_err(Self::smuggle)?;
            let id_str = id.to_string();
            let rows = tx.execute(
                "UPDATE warranties SET customer_id = ?1, status = ?2, updated_at = ?3
                 WHERE id = ?4 AND customer_id <> ?1 AND status IN (?5, ?6)",
                params![
                    new_customer_id.to_string(),
                    WarrantyStatus::Transferred.to_string(),
                    now.to_rfc3339(),
                    &id_str,
                    WarrantyStatus::Active.to_string(),
                    WarrantyStatus::Transferred.to_string(),
                ],
            )?;
            if rows == 0 {
                return Err(Self::smuggle(CommerceError::Conflict(format!(
                    "Warranty {id} changed concurrently"
                ))));
            }
            record_outbox_fact(
                tx,
                RecordedFact {
                    event_type: "warranty.transferred",
                    aggregate_type: "warranty",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "warranty_id": id_str,
                        "previous_customer_id": existing.customer_id.to_string(),
                        "customer_id": new_customer_id.to_string(),
                        "previous_status": existing.status.to_string(),
                        "status": WarrantyStatus::Transferred.to_string(),
                    }),
                },
            )?;
            Self::load_warranty_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))
        })
    }

    fn create_claim(&self, input: CreateWarrantyClaim) -> Result<WarrantyClaim> {
        with_immediate_transaction(&self.pool, |tx| {
            self.create_claim_in_tx(tx, input.clone()).map_err(super::bins::smuggle)
        })
    }

    fn get_claim(&self, id: Uuid) -> Result<Option<WarrantyClaim>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt =
            conn.prepare("SELECT * FROM warranty_claims WHERE id = ?").map_err(map_db_error)?;
        let result = stmt.query_row([id.to_string()], Self::row_to_claim);
        match result {
            Ok(claim) => Ok(Some(claim)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn get_claim_by_number(&self, claim_number: &str) -> Result<Option<WarrantyClaim>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT * FROM warranty_claims WHERE claim_number = ?")
            .map_err(map_db_error)?;
        let result = stmt.query_row([claim_number], Self::row_to_claim);
        match result {
            Ok(claim) => Ok(Some(claim)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    /// Update a warranty claim.
    ///
    /// This is a read-merge-write over nullable columns — every field is
    /// rewritten from the snapshot the call read — so the read and the write
    /// have to share one write-locked connection. Split across two pooled
    /// statements, two operators filling in different fields each wrote the
    /// other's column back as the `None` they had read, and whichever
    /// committed last silently reverted its neighbour's edit.
    fn update_claim(&self, id: Uuid, input: UpdateWarrantyClaim) -> Result<WarrantyClaim> {
        let now = chrono::Utc::now();

        with_immediate_transaction(&self.pool, |tx| {
            let claim = Self::load_claim_tx(tx, id)?
                .ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;

            // Payout guards: amounts must be non-negative, and the combined
            // refund + repair payout must fit the warranty's coverage limit.
            if input.refund_amount.is_some() || input.repair_cost.is_some() {
                let new_refund = input.refund_amount.or(claim.refund_amount);
                let new_repair = input.repair_cost.or(claim.repair_cost);
                if new_refund.is_some_and(|a| a < rust_decimal::Decimal::ZERO)
                    || new_repair.is_some_and(|a| a < rust_decimal::Decimal::ZERO)
                {
                    return Err(Self::smuggle(CommerceError::ValidationError(
                        "Claim payout amounts must be non-negative".to_string(),
                    )));
                }
                let warranty = Self::load_warranty_tx(tx, claim.warranty_id)?
                    .ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;
                if let Some(max) = warranty.max_coverage_amount {
                    let total = new_refund.unwrap_or_default() + new_repair.unwrap_or_default();
                    if total > max {
                        return Err(Self::smuggle(CommerceError::ValidationError(format!(
                            "Claim payout {total} exceeds warranty coverage limit {max}"
                        ))));
                    }
                }
            }

            let status = input.status.unwrap_or(claim.status);
            if status != claim.status {
                Self::ensure_claim_transition(claim.status, status).map_err(Self::smuggle)?;
            }

            let mut resolution = input.resolution.unwrap_or(claim.resolution);
            let denial_reason = input.denial_reason.clone().or(claim.denial_reason);
            let mut approved_at = claim.approved_at;
            let mut resolved_at = claim.resolved_at;

            match status {
                ClaimStatus::Approved => {
                    if claim.status != ClaimStatus::Approved {
                        approved_at = Some(now);
                    }
                }
                ClaimStatus::Denied => {
                    if let Some(res) = input.resolution
                        && res != ClaimResolution::Denied
                    {
                        return Err(Self::smuggle(CommerceError::ValidationError(
                            "Denied claims must use denied resolution".to_string(),
                        )));
                    }
                    resolution = ClaimResolution::Denied;
                    if denial_reason.as_deref().is_none_or(|value| value.trim().is_empty()) {
                        return Err(Self::smuggle(CommerceError::ValidationError(
                            "Denial reason is required".to_string(),
                        )));
                    }
                    if claim.status != ClaimStatus::Denied {
                        resolved_at = Some(now);
                    }
                }
                ClaimStatus::Completed => {
                    if matches!(resolution, ClaimResolution::None | ClaimResolution::Denied) {
                        return Err(Self::smuggle(CommerceError::ValidationError(
                            "Completed claims require a non-denied resolution".to_string(),
                        )));
                    }
                    if claim.status != ClaimStatus::Completed {
                        resolved_at = Some(now);
                    }
                }
                ClaimStatus::Cancelled => {
                    if claim.status != ClaimStatus::Cancelled {
                        resolved_at = Some(now);
                    }
                }
                _ => {}
            }

            if status != ClaimStatus::Denied && resolution == ClaimResolution::Denied {
                return Err(Self::smuggle(CommerceError::ValidationError(
                    "Denied resolution is only valid for denied claims".to_string(),
                )));
            }

            let new_repair_cost = input.repair_cost.or(claim.repair_cost);
            let new_replacement_product_id =
                input.replacement_product_id.or(claim.replacement_product_id);
            let new_refund_amount = input.refund_amount.or(claim.refund_amount);
            let claim_id_str = id.to_string();
            tx.execute(
                "UPDATE warranty_claims SET status = ?, resolution = ?, repair_cost = ?,
                 replacement_product_id = ?, refund_amount = ?, denial_reason = ?,
                 internal_notes = ?, customer_notes = ?, approved_at = ?, resolved_at = ?, updated_at = ? WHERE id = ?",
                params![
                    status.to_string(),
                    resolution.to_string(),
                    new_repair_cost.map(|d| d.to_string()),
                    new_replacement_product_id.map(|pid| pid.to_string()),
                    new_refund_amount.map(|d| d.to_string()),
                    denial_reason,
                    input.internal_notes.clone().or(claim.internal_notes),
                    input.customer_notes.clone().or(claim.customer_notes),
                    approved_at.map(|d| d.to_rfc3339()),
                    resolved_at.map(|d| d.to_rfc3339()),
                    now.to_rfc3339(),
                    &claim_id_str,
                ],
            )?;

            record_outbox_fact(
                tx,
                RecordedFact {
                    event_type: "warranty_claim.updated",
                    aggregate_type: "warranty_claim",
                    aggregate_id: &claim_id_str,
                    payload: serde_json::json!({
                        "claim_id": claim_id_str,
                        "claim_number": claim.claim_number,
                        "warranty_id": claim.warranty_id.to_string(),
                        "customer_id": claim.customer_id.to_string(),
                        "previous_status": claim.status.to_string(),
                        "status": status.to_string(),
                        "resolution": resolution.to_string(),
                        "repair_cost": new_repair_cost.map(|d| d.to_string()),
                        "refund_amount": new_refund_amount.map(|d| d.to_string()),
                        "replacement_product_id": new_replacement_product_id.map(|pid| pid.to_string()),
                    }),
                },
            )?;

            Ok(())
        })?;

        self.get_claim(id)?.ok_or(CommerceError::NotFound)
    }

    fn list_claims(&self, filter: WarrantyClaimFilter) -> Result<Vec<WarrantyClaim>> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut sql = "SELECT * FROM warranty_claims WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        push_claim_filters(&mut sql, &mut params_vec, &filter);

        sql.push_str(" ORDER BY created_at DESC");

        crate::sqlite::append_limit_offset(&mut sql, filter.limit, filter.offset);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let rows =
            stmt.query_map(params_refs.as_slice(), Self::row_to_claim).map_err(map_db_error)?;

        let mut claims = Vec::new();
        for row in rows {
            claims.push(row.map_err(map_db_error)?);
        }
        Ok(claims)
    }

    fn get_claims(&self, warranty_id: WarrantyId) -> Result<Vec<WarrantyClaim>> {
        self.list_claims(WarrantyClaimFilter {
            warranty_id: Some(warranty_id),
            ..Default::default()
        })
    }

    /// Approve a claim.
    ///
    /// The status set `ensure_claim_can_approve` allows is the UPDATE's own
    /// `WHERE`, so the check and the act are one statement. Read on the pool
    /// and written unconditionally, an approve that decided on a `submitted`
    /// snapshot could overwrite a deny or a cancel that had already committed,
    /// with both callers told they had won.
    fn approve_claim(&self, id: Uuid) -> Result<WarrantyClaim> {
        with_immediate_transaction(&self.pool, |tx| self.approve_claim_in_tx(tx, id))
    }

    /// Deny a claim. Same guarded write as `approve_claim`; the reason is
    /// caller input and is rejected before the statement runs.
    fn deny_claim(&self, id: Uuid, reason: &str) -> Result<WarrantyClaim> {
        with_immediate_transaction(&self.pool, |tx| self.deny_claim_in_tx(tx, id, reason))
    }

    /// Complete a claim. The resolution is caller input and is validated up
    /// front; the status the claim must be in is the UPDATE's `WHERE`.
    fn complete_claim(&self, id: Uuid, resolution: ClaimResolution) -> Result<WarrantyClaim> {
        with_immediate_transaction(&self.pool, |tx| self.complete_claim_in_tx(tx, id, resolution))
    }

    /// Cancel a claim. Cancelling is legal from every live status, so the
    /// guard is the set of statuses that are not already terminal.
    fn cancel_claim(&self, id: Uuid) -> Result<WarrantyClaim> {
        let now = chrono::Utc::now();

        with_immediate_transaction(&self.pool, |tx| {
            let claim_id_str = id.to_string();
            let existing = Self::load_claim_tx(tx, id)?
                .ok_or_else(|| Self::smuggle(CommerceError::NotFound))?;
            Self::ensure_claim_can_cancel(&existing).map_err(Self::smuggle)?;
            let rows = tx.execute(
                "UPDATE warranty_claims SET status = ?1, resolved_at = ?2, updated_at = ?2
                 WHERE id = ?3 AND status IN (?4, ?5, ?6, ?7, ?8)",
                params![
                    ClaimStatus::Cancelled.to_string(),
                    now.to_rfc3339(),
                    &claim_id_str,
                    ClaimStatus::Submitted.to_string(),
                    ClaimStatus::UnderReview.to_string(),
                    ClaimStatus::InfoRequested.to_string(),
                    ClaimStatus::Approved.to_string(),
                    ClaimStatus::InProgress.to_string(),
                ],
            )?;
            if rows == 0 {
                return Err(Self::smuggle(CommerceError::Conflict(format!(
                    "Warranty claim {id} changed concurrently"
                ))));
            }
            record_outbox_fact(
                tx,
                RecordedFact {
                    event_type: "warranty_claim.cancelled",
                    aggregate_type: "warranty_claim",
                    aggregate_id: &claim_id_str,
                    payload: serde_json::json!({
                        "claim_id": claim_id_str,
                        "claim_number": existing.claim_number,
                        "warranty_id": existing.warranty_id.to_string(),
                        "customer_id": existing.customer_id.to_string(),
                        "previous_status": existing.status.to_string(),
                        "status": ClaimStatus::Cancelled.to_string(),
                    }),
                },
            )?;
            Self::load_claim_tx(tx, id)?.ok_or_else(|| Self::smuggle(CommerceError::NotFound))
        })
    }

    fn count(&self, filter: WarrantyFilter) -> Result<u64> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut sql = "SELECT COUNT(*) FROM warranties WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        push_warranty_filters(&mut sql, &mut params_vec, &filter);

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let count: i64 =
            conn.query_row(&sql, params_refs.as_slice(), |row| row.get(0)).map_err(map_db_error)?;
        Ok(count as u64)
    }

    fn count_claims(&self, filter: WarrantyClaimFilter) -> Result<u64> {
        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut sql = "SELECT COUNT(*) FROM warranty_claims WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        push_claim_filters(&mut sql, &mut params_vec, &filter);

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let count: i64 =
            conn.query_row(&sql, params_refs.as_slice(), |row| row.get(0)).map_err(map_db_error)?;
        Ok(count as u64)
    }

    // === Batch Operations ===

    fn create_batch(&self, inputs: Vec<CreateWarranty>) -> Result<BatchResult<Warranty>> {
        validate_batch_size(&inputs)?;
        let mut result = BatchResult::with_capacity(inputs.len());

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create(input) {
                Ok(warranty) => result.record_success(warranty),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    fn create_batch_atomic(&self, inputs: Vec<CreateWarranty>) -> Result<Vec<Warranty>> {
        validate_batch_size(&inputs)?;
        if inputs.is_empty() {
            return Ok(vec![]);
        }

        let mut conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;
        let mut results = Vec::with_capacity(inputs.len());

        for input in inputs {
            let id = WarrantyId::new();
            let now = chrono::Utc::now();
            let warranty_number = generate_warranty_number();
            let purchase_date = input.purchase_date.unwrap_or(now);
            let start_date = input.start_date.unwrap_or(purchase_date);

            let end_date = input.end_date.or_else(|| {
                input
                    .duration_months
                    .map(|months| start_date + chrono::Duration::days(i64::from(months) * 30))
            });

            let customer_id = input.resolve_customer(order_customer(&tx, input.order_id)?)?;
            tx.execute(
                "INSERT INTO warranties (id, warranty_number, customer_id, order_id, order_item_id,
                 product_id, sku, serial_number, status, warranty_type, provider, coverage_description,
                 purchase_date, start_date, end_date, duration_months, max_coverage_amount, deductible,
                 max_claims, claims_used, terms, notes, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id.to_string(),
                    warranty_number.clone(),
                    customer_id.to_string(),
                    input.order_id.map(|id| id.to_string()),
                    input.order_item_id.map(|id| id.to_string()),
                    input.product_id.map(|id| id.to_string()),
                    input.sku.clone(),
                    input.serial_number.clone(),
                    WarrantyStatus::Active.to_string(),
                    input.warranty_type.unwrap_or_default().to_string(),
                    input.provider.clone(),
                    input.coverage_description.clone(),
                    purchase_date.to_rfc3339(),
                    start_date.to_rfc3339(),
                    end_date.map(|d| d.to_rfc3339()),
                    input.duration_months,
                    input.max_coverage_amount.map(|d| d.to_string()),
                    input.deductible.map(|d| d.to_string()),
                    input.max_claims,
                    0,
                    input.terms.clone(),
                    input.notes.clone(),
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            ).map_err(map_db_error)?;

            let id_str = id.to_string();
            let warranty_type = input.warranty_type.unwrap_or_default();
            record_outbox_fact(
                &tx,
                RecordedFact {
                    event_type: "warranty.created",
                    aggregate_type: "warranty",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "warranty_id": id_str,
                        "warranty_number": warranty_number,
                        "customer_id": customer_id.to_string(),
                        "order_id": input.order_id.map(|id| id.to_string()),
                        "product_id": input.product_id.map(|id| id.to_string()),
                        "sku": input.sku,
                        "warranty_type": warranty_type.to_string(),
                        "status": WarrantyStatus::Active.to_string(),
                        "duration_months": input.duration_months,
                        "max_claims": input.max_claims,
                        "max_coverage_amount": input.max_coverage_amount.map(|d| d.to_string()),
                        "deductible": input.deductible.map(|d| d.to_string()),
                    }),
                },
            )
            .map_err(map_db_error)?;

            results.push(Warranty {
                id,
                warranty_number,
                customer_id,
                order_id: input.order_id,
                order_item_id: input.order_item_id,
                product_id: input.product_id,
                sku: input.sku,
                serial_number: input.serial_number,
                status: WarrantyStatus::Active,
                warranty_type,
                provider: input.provider,
                coverage_description: input.coverage_description,
                purchase_date,
                start_date,
                end_date,
                duration_months: input.duration_months,
                max_coverage_amount: input.max_coverage_amount,
                deductible: input.deductible,
                max_claims: input.max_claims,
                claims_used: 0,
                terms: input.terms,
                notes: input.notes,
                created_at: now,
                updated_at: now,
            });
        }

        tx.commit().map_err(map_db_error)?;
        Ok(results)
    }

    fn update_batch(
        &self,
        updates: Vec<(WarrantyId, UpdateWarranty)>,
    ) -> Result<BatchResult<Warranty>> {
        validate_batch_size(&updates)?;
        let mut result = BatchResult::with_capacity(updates.len());

        for (index, (id, input)) in updates.into_iter().enumerate() {
            match self.update(id, input) {
                Ok(warranty) => result.record_success(warranty),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    fn update_batch_atomic(
        &self,
        updates: Vec<(WarrantyId, UpdateWarranty)>,
    ) -> Result<Vec<Warranty>> {
        validate_batch_size(&updates)?;
        if updates.is_empty() {
            return Ok(vec![]);
        }

        let mut conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;
        let mut results = Vec::with_capacity(updates.len());

        for (id, input) in updates {
            let now = chrono::Utc::now();

            // Get current warranty
            let warranty: Warranty = tx
                .query_row(
                    "SELECT * FROM warranties WHERE id = ?",
                    [id.to_string()],
                    Self::row_to_warranty,
                )
                .map_err(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => CommerceError::NotFound,
                    e => map_db_error(e),
                })?;

            tx.execute(
                "UPDATE warranties SET status = ?, serial_number = ?, end_date = ?,
                 coverage_description = ?, terms = ?, notes = ?, updated_at = ? WHERE id = ?",
                params![
                    input.status.unwrap_or(warranty.status).to_string(),
                    input.serial_number.or(warranty.serial_number),
                    input
                        .end_date
                        .map(|d| d.to_rfc3339())
                        .or(warranty.end_date.map(|d| d.to_rfc3339())),
                    input.coverage_description.or(warranty.coverage_description),
                    input.terms.or(warranty.terms),
                    input.notes.or(warranty.notes),
                    now.to_rfc3339(),
                    id.to_string(),
                ],
            )
            .map_err(map_db_error)?;

            // Fetch updated warranty
            let updated: Warranty = tx
                .query_row(
                    "SELECT * FROM warranties WHERE id = ?",
                    [id.to_string()],
                    Self::row_to_warranty,
                )
                .map_err(map_db_error)?;

            let id_str = id.to_string();
            record_outbox_fact(
                &tx,
                RecordedFact {
                    event_type: "warranty.updated",
                    aggregate_type: "warranty",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "warranty_id": id_str,
                        "warranty_number": updated.warranty_number,
                        "customer_id": updated.customer_id.to_string(),
                        "previous_status": warranty.status.to_string(),
                        "status": updated.status.to_string(),
                    }),
                },
            )
            .map_err(map_db_error)?;

            results.push(updated);
        }

        tx.commit().map_err(map_db_error)?;
        Ok(results)
    }

    fn delete_batch(&self, ids: Vec<WarrantyId>) -> Result<BatchResult<Uuid>> {
        validate_batch_size(&ids)?;
        let mut result = BatchResult::with_capacity(ids.len());

        for (index, id) in ids.into_iter().enumerate() {
            match self.void(id) {
                Ok(_) => result.record_success(id.into_uuid()),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    fn delete_batch_atomic(&self, ids: Vec<WarrantyId>) -> Result<()> {
        validate_batch_size(&ids)?;
        if ids.is_empty() {
            return Ok(());
        }

        let mut conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let tx = super::begin_immediate(&mut conn).map_err(map_db_error)?;

        let now = chrono::Utc::now();

        for id in &ids {
            let id_str = id.to_string();
            let existing = Self::load_warranty_tx(&tx, *id).map_err(map_db_error)?;
            let Some(existing) = existing else {
                continue;
            };
            if existing.status == WarrantyStatus::Voided {
                continue;
            }
            let rows = tx
                .execute(
                    "UPDATE warranties SET status = ?1, updated_at = ?2 WHERE id = ?3 AND status <> ?1",
                    params![WarrantyStatus::Voided.to_string(), now.to_rfc3339(), &id_str],
                )
                .map_err(map_db_error)?;
            if rows > 0 {
                record_outbox_fact(
                    &tx,
                    RecordedFact {
                        event_type: "warranty.voided",
                        aggregate_type: "warranty",
                        aggregate_id: &id_str,
                        payload: serde_json::json!({
                            "warranty_id": id_str,
                            "customer_id": existing.customer_id.to_string(),
                            "previous_status": existing.status.to_string(),
                            "status": WarrantyStatus::Voided.to_string(),
                        }),
                    },
                )
                .map_err(map_db_error)?;
            }
        }
        tx.commit().map_err(map_db_error)?;

        Ok(())
    }

    fn get_batch(&self, ids: Vec<WarrantyId>) -> Result<Vec<Warranty>> {
        validate_batch_size(&ids)?;
        if ids.is_empty() {
            return Ok(vec![]);
        }

        let conn = self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let placeholders = build_in_clause(ids.len());
        let sql = format!("SELECT * FROM warranties WHERE id IN ({placeholders})");

        let raw_ids: Vec<Uuid> = ids.iter().map(|id| id.into_uuid()).collect();
        let params = uuid_params(&raw_ids);
        let params_refs = params_refs(&params);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let warranties = stmt
            .query_map(params_refs.as_slice(), Self::row_to_warranty)
            .map_err(map_db_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_db_error)?;

        Ok(warranties)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteDatabase;
    use rust_decimal_macros::dec;
    use stateset_core::{
        CreateWarranty, CreateWarrantyClaim, CustomerId, OrderId, ProductId, WarrantyClaimFilter,
        WarrantyFilter, WarrantyRepository, WarrantyStatus, WarrantyType,
    };

    fn fresh_repo() -> SqliteWarrantyRepository {
        SqliteDatabase::in_memory().expect("in-memory").warranties()
    }

    fn make_warranty(repo: &SqliteWarrantyRepository, customer: CustomerId) -> Warranty {
        repo.create(CreateWarranty {
            customer_id: customer,
            order_id: None,
            order_item_id: None,
            product_id: None,
            sku: Some("WIDGET-1".into()),
            serial_number: Some("SN-1".into()),
            warranty_type: Some(WarrantyType::Standard),
            provider: Some("ACME".into()),
            coverage_description: Some("Standard 12-month warranty".into()),
            purchase_date: None,
            start_date: None,
            end_date: None,
            duration_months: Some(12),
            max_coverage_amount: None,
            deductible: None,
            max_claims: Some(2),
            terms: None,
            notes: None,
        })
        .expect("create warranty")
    }

    fn claim_input(warranty_id: stateset_core::WarrantyId) -> CreateWarrantyClaim {
        CreateWarrantyClaim {
            warranty_id,
            issue_description: "It broke".into(),
            issue_category: None,
            issue_date: None,
            contact_phone: None,
            contact_email: None,
            shipping_address: None,
            customer_notes: None,
        }
    }

    #[test]
    fn update_claim_enforces_coverage_cap_and_nonnegative_amounts() {
        let repo = fresh_repo();
        let w = repo
            .create(CreateWarranty {
                customer_id: CustomerId::new(),
                order_id: None,
                order_item_id: None,
                product_id: None,
                sku: Some("CAPPED-1".into()),
                serial_number: None,
                warranty_type: Some(WarrantyType::Standard),
                provider: None,
                coverage_description: None,
                purchase_date: None,
                start_date: None,
                end_date: None,
                duration_months: Some(12),
                max_coverage_amount: Some(dec!(100.00)),
                deductible: None,
                max_claims: None,
                terms: None,
                notes: None,
            })
            .expect("create warranty");
        let claim = repo.create_claim(claim_input(w.id)).expect("claim");

        // Negative payouts rejected.
        let err = repo
            .update_claim(
                claim.id,
                UpdateWarrantyClaim { refund_amount: Some(dec!(-5.00)), ..Default::default() },
            )
            .expect_err("negative refund rejected");
        assert!(matches!(err, CommerceError::ValidationError(_)), "got {err:?}");

        // A payout beyond the coverage cap is rejected.
        let err = repo
            .update_claim(
                claim.id,
                UpdateWarrantyClaim { refund_amount: Some(dec!(150.00)), ..Default::default() },
            )
            .expect_err("over-coverage refund rejected");
        assert!(matches!(err, CommerceError::ValidationError(_)), "got {err:?}");

        // Combined refund + repair must respect the cap.
        repo.update_claim(
            claim.id,
            UpdateWarrantyClaim { refund_amount: Some(dec!(60.00)), ..Default::default() },
        )
        .expect("refund within cap");
        let err = repo
            .update_claim(
                claim.id,
                UpdateWarrantyClaim { repair_cost: Some(dec!(50.00)), ..Default::default() },
            )
            .expect_err("refund 60 + repair 50 exceeds 100 cap");
        assert!(matches!(err, CommerceError::ValidationError(_)), "got {err:?}");

        // The exact remaining headroom is fine.
        repo.update_claim(
            claim.id,
            UpdateWarrantyClaim { repair_cost: Some(dec!(40.00)), ..Default::default() },
        )
        .expect("repair within cap");
    }

    #[test]
    fn create_claim_enforces_max_claims_at_record_time() {
        let repo = fresh_repo();
        let w = make_warranty(&repo, CustomerId::new());
        assert_eq!(w.max_claims, Some(2));

        repo.create_claim(claim_input(w.id)).expect("claim 1");
        repo.create_claim(claim_input(w.id)).expect("claim 2");

        // The limit must hold at the DB increment, not just in the pre-check —
        // otherwise concurrent claims race past max_claims.
        let err = repo.create_claim(claim_input(w.id)).expect_err("third claim rejected");
        assert!(matches!(err, CommerceError::ValidationError(_)), "got {err:?}");

        let fetched = repo.get(w.id).expect("ok").expect("found");
        assert_eq!(fetched.claims_used, 2);
    }

    #[test]
    fn create_warranty_starts_active() {
        let repo = fresh_repo();
        let cust = CustomerId::new();
        let w = make_warranty(&repo, cust);
        assert_eq!(w.customer_id, cust);
        assert_eq!(w.status, WarrantyStatus::Active);
        assert!(!w.warranty_number.is_empty());
        assert_eq!(w.serial_number.as_deref(), Some("SN-1"));
    }

    #[test]
    fn get_and_get_by_number_round_trips() {
        let repo = fresh_repo();
        let w = make_warranty(&repo, CustomerId::new());
        let by_id = repo.get(w.id).expect("ok").expect("found");
        assert_eq!(by_id.id, w.id);
        let by_num = repo.get_by_number(&w.warranty_number).expect("ok").expect("found");
        assert_eq!(by_num.id, w.id);
        assert!(repo.get_by_number("missing").expect("ok").is_none());
    }

    #[test]
    fn get_by_serial_finds_warranty() {
        let repo = fresh_repo();
        let w = make_warranty(&repo, CustomerId::new());
        let by_serial = repo.get_by_serial("SN-1").expect("ok").expect("found");
        assert_eq!(by_serial.id, w.id);
        assert!(repo.get_by_serial("missing").expect("ok").is_none());
    }

    #[test]
    fn list_filters_by_customer() {
        let repo = fresh_repo();
        let cust_a = CustomerId::new();
        let cust_b = CustomerId::new();
        make_warranty(&repo, cust_a);
        make_warranty(&repo, cust_a);
        make_warranty(&repo, cust_b);

        let for_a = repo
            .list(WarrantyFilter { customer_id: Some(cust_a), ..Default::default() })
            .expect("list");
        assert_eq!(for_a.len(), 2);
        assert!(for_a.iter().all(|w| w.customer_id == cust_a));
    }

    #[test]
    fn list_filters_by_status() {
        let repo = fresh_repo();
        let cust = CustomerId::new();
        let active = make_warranty(&repo, cust);
        let to_expire = make_warranty(&repo, cust);
        repo.expire(to_expire.id).expect("expire");

        let actives = repo
            .list(WarrantyFilter { status: Some(WarrantyStatus::Active), ..Default::default() })
            .expect("active");
        let expireds = repo
            .list(WarrantyFilter { status: Some(WarrantyStatus::Expired), ..Default::default() })
            .expect("expired");
        assert!(actives.iter().any(|w| w.id == active.id));
        assert!(expireds.iter().any(|w| w.id == to_expire.id));
    }

    #[test]
    fn list_filters_by_line_item_fields() {
        let repo = fresh_repo();
        let cust = CustomerId::new();
        let order_a = OrderId::new();
        let prod_a = ProductId::new();

        let target = repo
            .create(CreateWarranty {
                customer_id: cust,
                order_id: Some(order_a),
                order_item_id: None,
                product_id: Some(prod_a),
                sku: Some("SKU-A".into()),
                serial_number: Some("SN-A".into()),
                warranty_type: Some(WarrantyType::Extended),
                provider: None,
                coverage_description: None,
                purchase_date: None,
                start_date: None,
                end_date: None,
                duration_months: Some(12),
                max_coverage_amount: None,
                deductible: None,
                max_claims: Some(2),
                terms: None,
                notes: None,
            })
            .expect("create target");

        // A second warranty with entirely different line-item attributes.
        repo.create(CreateWarranty {
            customer_id: cust,
            order_id: Some(OrderId::new()),
            order_item_id: None,
            product_id: Some(ProductId::new()),
            sku: Some("SKU-B".into()),
            serial_number: Some("SN-B".into()),
            warranty_type: Some(WarrantyType::Standard),
            provider: None,
            coverage_description: None,
            purchase_date: None,
            start_date: None,
            end_date: None,
            duration_months: Some(12),
            max_coverage_amount: None,
            deductible: None,
            max_claims: Some(2),
            terms: None,
            notes: None,
        })
        .expect("create other");

        let only_target = |filter: WarrantyFilter, label: &str| {
            let rows = repo.list(filter.clone()).expect("list");
            assert_eq!(rows.len(), 1, "filter {label} must return exactly one row");
            assert_eq!(rows[0].id, target.id, "filter {label} returned the wrong warranty");
            assert_eq!(
                repo.count(filter).expect("count"),
                1,
                "filter {label}: count must match the filtered list"
            );
        };

        only_target(WarrantyFilter { order_id: Some(order_a), ..Default::default() }, "order_id");
        only_target(
            WarrantyFilter { product_id: Some(prod_a), ..Default::default() },
            "product_id",
        );
        only_target(WarrantyFilter { sku: Some("SKU-A".into()), ..Default::default() }, "sku");
        only_target(
            WarrantyFilter { serial_number: Some("SN-A".into()), ..Default::default() },
            "serial_number",
        );
        only_target(
            WarrantyFilter { warranty_type: Some(WarrantyType::Extended), ..Default::default() },
            "warranty_type",
        );
    }

    #[test]
    fn expire_transitions_status() {
        let repo = fresh_repo();
        let w = make_warranty(&repo, CustomerId::new());
        let expired = repo.expire(w.id).expect("expire");
        assert_eq!(expired.status, WarrantyStatus::Expired);
    }

    #[test]
    fn create_claim_round_trips_and_lists_for_warranty() {
        let repo = fresh_repo();
        let w = make_warranty(&repo, CustomerId::new());
        let claim = repo
            .create_claim(CreateWarrantyClaim {
                warranty_id: w.id,
                issue_description: "Won't power on".into(),
                issue_category: Some("electrical".into()),
                issue_date: None,
                contact_phone: None,
                contact_email: Some("user@example.com".into()),
                shipping_address: None,
                customer_notes: Some("First claim".into()),
            })
            .expect("create claim");
        assert_eq!(claim.warranty_id, w.id);
        assert!(!claim.claim_number.is_empty());

        let by_id = repo.get_claim(claim.id).expect("ok").expect("found");
        assert_eq!(by_id.id, claim.id);

        let by_num = repo.get_claim_by_number(&claim.claim_number).expect("ok").expect("found");
        assert_eq!(by_num.id, claim.id);

        let claims_for_w = repo.get_claims(w.id).expect("ok");
        assert_eq!(claims_for_w.len(), 1);
        assert_eq!(claims_for_w[0].id, claim.id);
    }

    #[test]
    fn list_claims_filters_by_warranty() {
        let repo = fresh_repo();
        let w_a = make_warranty(&repo, CustomerId::new());
        let w_b = make_warranty(&repo, CustomerId::new());
        for desc in ["Issue 1", "Issue 2"] {
            repo.create_claim(CreateWarrantyClaim {
                warranty_id: w_a.id,
                issue_description: desc.into(),
                issue_category: None,
                issue_date: None,
                contact_phone: None,
                contact_email: None,
                shipping_address: None,
                customer_notes: None,
            })
            .expect("c");
        }
        repo.create_claim(CreateWarrantyClaim {
            warranty_id: w_b.id,
            issue_description: "B issue".into(),
            issue_category: None,
            issue_date: None,
            contact_phone: None,
            contact_email: None,
            shipping_address: None,
            customer_notes: None,
        })
        .expect("c");

        let for_a = repo
            .list_claims(WarrantyClaimFilter { warranty_id: Some(w_a.id), ..Default::default() })
            .expect("list");
        assert_eq!(for_a.len(), 2);
    }

    #[test]
    fn create_batch_returns_per_input_results() {
        let repo = fresh_repo();
        let cust = CustomerId::new();
        let result = repo
            .create_batch(vec![
                CreateWarranty {
                    customer_id: cust,
                    sku: Some("A".into()),
                    duration_months: Some(12),
                    ..Default::default()
                },
                CreateWarranty {
                    customer_id: cust,
                    sku: Some("B".into()),
                    duration_months: Some(24),
                    ..Default::default()
                },
            ])
            .expect("batch");
        assert_eq!(result.success_count, 2);
        assert_eq!(result.failure_count, 0);
    }

    #[test]
    fn get_unknown_id_returns_none() {
        let repo = fresh_repo();
        assert!(repo.get(stateset_core::WarrantyId::new()).expect("ok").is_none());
    }

    #[test]
    fn get_unknown_claim_returns_none() {
        let repo = fresh_repo();
        assert!(repo.get_claim(Uuid::new_v4()).expect("ok").is_none());
    }
}
