//! PostgreSQL implementation of warranty repository

use super::kernel_outbox::record_outbox_fact;
use super::map_db_error;
use crate::kernel_outbox::RecordedFact;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::FromRow;
use sqlx::postgres::PgPool;
use stateset_core::{
    BatchResult, ClaimResolution, ClaimStatus, CommerceError, CreateWarranty, CreateWarrantyClaim,
    CustomerId, OrderId, OrderItemId, ProductId, Result, UpdateWarranty, UpdateWarrantyClaim,
    Warranty, WarrantyClaim, WarrantyClaimFilter, WarrantyFilter, WarrantyId, WarrantyRepository,
    WarrantyStatus, WarrantyType, generate_claim_number, generate_warranty_number,
    validate_batch_size,
};
use uuid::Uuid;

/// PostgreSQL warranty repository
#[derive(Debug, Clone)]
pub struct PgWarrantyRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct WarrantyRow {
    id: Uuid,
    warranty_number: String,
    customer_id: Uuid,
    order_id: Option<Uuid>,
    order_item_id: Option<Uuid>,
    product_id: Option<Uuid>,
    sku: Option<String>,
    serial_number: Option<String>,
    status: String,
    warranty_type: String,
    provider: Option<String>,
    coverage_description: Option<String>,
    purchase_date: DateTime<Utc>,
    start_date: DateTime<Utc>,
    end_date: Option<DateTime<Utc>>,
    duration_months: Option<i32>,
    max_coverage_amount: Option<Decimal>,
    deductible: Option<Decimal>,
    max_claims: Option<i32>,
    claims_used: i32,
    terms: Option<String>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ClaimRow {
    id: Uuid,
    claim_number: String,
    warranty_id: Uuid,
    customer_id: Uuid,
    status: String,
    resolution: String,
    issue_description: String,
    issue_category: Option<String>,
    issue_date: Option<DateTime<Utc>>,
    contact_phone: Option<String>,
    contact_email: Option<String>,
    shipping_address: Option<String>,
    repair_cost: Option<Decimal>,
    replacement_product_id: Option<Uuid>,
    refund_amount: Option<Decimal>,
    denial_reason: Option<String>,
    internal_notes: Option<String>,
    customer_notes: Option<String>,
    submitted_at: DateTime<Utc>,
    approved_at: Option<DateTime<Utc>>,
    resolved_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl PgWarrantyRepository {
    pub(super) async fn create_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateWarranty,
    ) -> Result<Warranty> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let warranty_number = generate_warranty_number();
        let purchase_date = input.purchase_date.unwrap_or(now);
        let start_date = input.start_date.unwrap_or(purchase_date);

        let end_date = input.end_date.or_else(|| {
            input
                .duration_months
                .map(|months| start_date + chrono::Duration::days(months as i64 * 30))
        });

        let warranty_type = input.warranty_type.unwrap_or_default();
        let customer_id =
            input.resolve_customer(order_customer(tx.as_mut(), input.order_id).await?)?;

        sqlx::query(
            "INSERT INTO warranties (id, warranty_number, customer_id, order_id, order_item_id,
             product_id, sku, serial_number, status, warranty_type, provider, coverage_description,
             purchase_date, start_date, end_date, duration_months, max_coverage_amount, deductible,
             max_claims, claims_used, terms, notes, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24)"
        )
        .bind(id)
        .bind(&warranty_number)
        .bind(customer_id.into_uuid())
        .bind(input.order_id.map(|oid| oid.into_uuid()))
        .bind(input.order_item_id.map(|oid| oid.into_uuid()))
        .bind(input.product_id.map(|pid| pid.into_uuid()))
        .bind(&input.sku)
        .bind(&input.serial_number)
        .bind(WarrantyStatus::Active.to_string())
        .bind(warranty_type.to_string())
        .bind(&input.provider)
        .bind(&input.coverage_description)
        .bind(purchase_date)
        .bind(start_date)
        .bind(end_date)
        .bind(input.duration_months)
        .bind(input.max_coverage_amount)
        .bind(input.deductible)
        .bind(input.max_claims)
        .bind(0i32)
        .bind(&input.terms)
        .bind(&input.notes)
        .bind(now)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
            RecordedFact {
                event_type: "warranty.created",
                aggregate_type: "warranty",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "warranty_id": id_str,
                    "warranty_number": warranty_number,
                    "customer_id": customer_id.to_string(),
                    "order_id": input.order_id.map(|oid| oid.to_string()),
                    "product_id": input.product_id.map(|pid| pid.to_string()),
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
        .await?;
        let created =
            Self::lock_warranty(tx, WarrantyId::from(id)).await?.ok_or(CommerceError::NotFound)?;
        Ok(created)
    }

    pub(super) async fn create_claim_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateWarrantyClaim,
    ) -> Result<WarrantyClaim> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let claim_number = generate_claim_number();

        let warranty =
            Self::lock_warranty(tx, input.warranty_id).await?.ok_or(CommerceError::NotFound)?;
        if !warranty.is_valid() {
            return Err(CommerceError::ValidationError(
                "Warranty is not valid for claims".to_string(),
            ));
        }

        // Status, expiry and max_claims are all re-asserted by the increment
        // itself, so nothing can slip between the locked read above and the
        // write below even if the lock is ever dropped.
        let rows = sqlx::query(
            "UPDATE warranties SET claims_used = claims_used + 1, updated_at = $1
             WHERE id = $2 AND status = $3
               AND (end_date IS NULL OR end_date > $1)
               AND (max_claims IS NULL OR claims_used < max_claims)",
        )
        .bind(now)
        .bind(input.warranty_id.into_uuid())
        .bind(WarrantyStatus::Active.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if rows == 0 {
            return Err(CommerceError::ValidationError("Warranty claim limit reached".to_string()));
        }

        sqlx::query(
            "INSERT INTO warranty_claims (id, claim_number, warranty_id, customer_id, status,
             resolution, issue_description, issue_category, issue_date, contact_phone, contact_email,
             shipping_address, customer_notes, submitted_at, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)"
        )
        .bind(id)
        .bind(&claim_number)
        .bind(input.warranty_id.into_uuid())
        .bind(warranty.customer_id.into_uuid())
        .bind(ClaimStatus::Submitted.to_string())
        .bind(ClaimResolution::None.to_string())
        .bind(&input.issue_description)
        .bind(&input.issue_category)
        .bind(input.issue_date)
        .bind(&input.contact_phone)
        .bind(&input.contact_email)
        .bind(&input.shipping_address)
        .bind(&input.customer_notes)
        .bind(now)
        .bind(now)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let claim_id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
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
        )
        .await?;

        Self::lock_claim(tx, id).await?.ok_or(CommerceError::NotFound)
    }

    pub(super) async fn approve_claim_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<WarrantyClaim> {
        let now = Utc::now();
        let existing = Self::lock_claim(tx, id).await?.ok_or(CommerceError::NotFound)?;
        Self::ensure_claim_can_approve(&existing)?;

        let updated = sqlx::query(
            "UPDATE warranty_claims SET status = $1, approved_at = $2, updated_at = $2
             WHERE id = $3 AND status IN ($4, $5, $6)",
        )
        .bind(ClaimStatus::Approved.to_string())
        .bind(now)
        .bind(id)
        .bind(ClaimStatus::Submitted.to_string())
        .bind(ClaimStatus::UnderReview.to_string())
        .bind(ClaimStatus::InfoRequested.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(format!(
                "Warranty claim {id} changed concurrently"
            )));
        }

        let claim_id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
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
        )
        .await?;
        let claim = Self::lock_claim(tx, id).await?.ok_or(CommerceError::NotFound)?;
        Ok(claim)
    }

    pub(super) async fn deny_claim_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        reason: &str,
    ) -> Result<WarrantyClaim> {
        if reason.trim().is_empty() {
            return Err(CommerceError::ValidationError("Denial reason is required".to_string()));
        }
        let now = Utc::now();
        let existing = Self::lock_claim(tx, id).await?.ok_or(CommerceError::NotFound)?;
        Self::ensure_claim_can_deny(&existing)?;

        let updated = sqlx::query(
            "UPDATE warranty_claims SET status = $1, resolution = $2, denial_reason = $3,
                 resolved_at = $4, updated_at = $4
             WHERE id = $5 AND status IN ($6, $7, $8)",
        )
        .bind(ClaimStatus::Denied.to_string())
        .bind(ClaimResolution::Denied.to_string())
        .bind(reason)
        .bind(now)
        .bind(id)
        .bind(ClaimStatus::Submitted.to_string())
        .bind(ClaimStatus::UnderReview.to_string())
        .bind(ClaimStatus::InfoRequested.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(format!(
                "Warranty claim {id} changed concurrently"
            )));
        }

        let claim_id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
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
        )
        .await?;
        let claim = Self::lock_claim(tx, id).await?.ok_or(CommerceError::NotFound)?;
        Ok(claim)
    }

    pub(super) async fn complete_claim_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        resolution: ClaimResolution,
    ) -> Result<WarrantyClaim> {
        Self::ensure_resolution_can_complete(resolution)?;
        let now = Utc::now();
        let existing = Self::lock_claim(tx, id).await?.ok_or(CommerceError::NotFound)?;
        Self::ensure_claim_can_complete(&existing)?;

        let updated = sqlx::query(
            "UPDATE warranty_claims SET status = $1, resolution = $2, resolved_at = $3,
                 updated_at = $3
             WHERE id = $4 AND status IN ($5, $6)",
        )
        .bind(ClaimStatus::Completed.to_string())
        .bind(resolution.to_string())
        .bind(now)
        .bind(id)
        .bind(ClaimStatus::Approved.to_string())
        .bind(ClaimStatus::InProgress.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(format!(
                "Warranty claim {id} changed concurrently"
            )));
        }

        let claim_id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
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
        )
        .await?;
        let claim = Self::lock_claim(tx, id).await?.ok_or(CommerceError::NotFound)?;
        Ok(claim)
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Column list for `warranty_claims`, shared by the pooled readers and the
    /// in-transaction `FOR UPDATE` reads.
    const CLAIM_COLUMNS: &'static str =
        "id, claim_number, warranty_id, customer_id, status, resolution, issue_description,
         issue_category, issue_date, contact_phone, contact_email, shipping_address, repair_cost,
         replacement_product_id, refund_amount, denial_reason, internal_notes, customer_notes,
         submitted_at, approved_at, resolved_at, created_at, updated_at";

    /// Read a warranty inside `tx`, locking the row the caller is about to
    /// write.
    async fn lock_warranty(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: WarrantyId,
    ) -> Result<Option<Warranty>> {
        let row = sqlx::query_as::<_, WarrantyRow>(
            "SELECT id, warranty_number, customer_id, order_id, order_item_id, product_id, sku,
                    serial_number, status, warranty_type, provider, coverage_description,
                    purchase_date, start_date, end_date, duration_months, max_coverage_amount,
                    deductible, max_claims, claims_used, terms, notes, created_at, updated_at
             FROM warranties WHERE id = $1 FOR UPDATE",
        )
        .bind(id.into_uuid())
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        row.map(Self::row_to_warranty).transpose()
    }

    /// Read a claim inside `tx`, locking the row the caller is about to write.
    async fn lock_claim(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Option<WarrantyClaim>> {
        let sql =
            format!("SELECT {} FROM warranty_claims WHERE id = $1 FOR UPDATE", Self::CLAIM_COLUMNS);
        let row = sqlx::query_as::<_, ClaimRow>(&sql)
            .bind(id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        row.map(Self::row_to_claim).transpose()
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
            _ => Err(CommerceError::ValidationError(
                "Warranty status does not allow void".to_string(),
            )),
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
            _ => Err(CommerceError::ValidationError(
                "Warranty status does not allow expire".to_string(),
            )),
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
            _ => {
                Err(CommerceError::Conflict("Warranty status does not allow transfer".to_string()))
            }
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
            _ => Err(CommerceError::Conflict("Claim status does not allow approval".to_string())),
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
            _ => Err(CommerceError::Conflict("Claim status does not allow denial".to_string())),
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
                return Err(CommerceError::Conflict(
                    "Claim status does not allow completion".to_string(),
                ));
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
            _ => {
                Err(CommerceError::Conflict("Claim status does not allow cancellation".to_string()))
            }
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
                "Invalid claim status transition from {} to {}",
                current, next
            )))
        }
    }

    fn row_to_warranty(row: WarrantyRow) -> Result<Warranty> {
        let WarrantyRow {
            id,
            warranty_number,
            customer_id,
            order_id,
            order_item_id,
            product_id,
            sku,
            serial_number,
            status,
            warranty_type,
            provider,
            coverage_description,
            purchase_date,
            start_date,
            end_date,
            duration_months,
            max_coverage_amount,
            deductible,
            max_claims,
            claims_used,
            terms,
            notes,
            created_at,
            updated_at,
        } = row;

        let status: WarrantyStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid warranty.status '{}': {}", status, e))
        })?;
        let warranty_type: WarrantyType = warranty_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid warranty.warranty_type '{}': {}",
                warranty_type, e
            ))
        })?;

        Ok(Warranty {
            id: WarrantyId::from(id),
            warranty_number,
            customer_id: CustomerId::from(customer_id),
            order_id: order_id.map(OrderId::from),
            order_item_id: order_item_id.map(OrderItemId::from),
            product_id: product_id.map(ProductId::from),
            sku,
            serial_number,
            status,
            warranty_type,
            provider,
            coverage_description,
            purchase_date,
            start_date,
            end_date,
            duration_months,
            max_coverage_amount,
            deductible,
            max_claims,
            claims_used,
            terms,
            notes,
            created_at,
            updated_at,
        })
    }

    fn row_to_claim(row: ClaimRow) -> Result<WarrantyClaim> {
        let ClaimRow {
            id,
            claim_number,
            warranty_id,
            customer_id,
            status,
            resolution,
            issue_description,
            issue_category,
            issue_date,
            contact_phone,
            contact_email,
            shipping_address,
            repair_cost,
            replacement_product_id,
            refund_amount,
            denial_reason,
            internal_notes,
            customer_notes,
            submitted_at,
            approved_at,
            resolved_at,
            created_at,
            updated_at,
        } = row;

        let status: ClaimStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid warranty_claim.status '{}': {}",
                status, e
            ))
        })?;
        let resolution: ClaimResolution = resolution.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid warranty_claim.resolution '{}': {}",
                resolution, e
            ))
        })?;

        Ok(WarrantyClaim {
            id,
            claim_number,
            warranty_id: WarrantyId::from(warranty_id),
            customer_id: CustomerId::from(customer_id),
            status,
            resolution,
            issue_description,
            issue_category,
            issue_date,
            contact_phone,
            contact_email,
            shipping_address,
            repair_cost,
            replacement_product_id: replacement_product_id.map(ProductId::from),
            refund_amount,
            denial_reason,
            internal_notes,
            customer_notes,
            submitted_at,
            approved_at,
            resolved_at,
            created_at,
            updated_at,
        })
    }

    /// Create warranty (async)
    pub async fn create_async(&self, input: CreateWarranty) -> Result<Warranty> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_in_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Get warranty by ID (async)
    pub async fn get_async(&self, id: WarrantyId) -> Result<Option<Warranty>> {
        let row = sqlx::query_as::<_, WarrantyRow>(
            "SELECT id, warranty_number, customer_id, order_id, order_item_id, product_id, sku,
             serial_number, status, warranty_type, provider, coverage_description, purchase_date,
             start_date, end_date, duration_months, max_coverage_amount, deductible, max_claims,
             claims_used, terms, notes, created_at, updated_at FROM warranties WHERE id = $1",
        )
        .bind(id.into_uuid())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_warranty).transpose()
    }

    /// Get warranty by number (async)
    pub async fn get_by_number_async(&self, warranty_number: &str) -> Result<Option<Warranty>> {
        let row = sqlx::query_as::<_, WarrantyRow>(
            "SELECT id, warranty_number, customer_id, order_id, order_item_id, product_id, sku,
             serial_number, status, warranty_type, provider, coverage_description, purchase_date,
             start_date, end_date, duration_months, max_coverage_amount, deductible, max_claims,
             claims_used, terms, notes, created_at, updated_at FROM warranties WHERE warranty_number = $1"
        )
        .bind(warranty_number)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_warranty).transpose()
    }

    /// Get warranty by serial number (async)
    pub async fn get_by_serial_async(&self, serial_number: &str) -> Result<Option<Warranty>> {
        let row = sqlx::query_as::<_, WarrantyRow>(
            "SELECT id, warranty_number, customer_id, order_id, order_item_id, product_id, sku,
             serial_number, status, warranty_type, provider, coverage_description, purchase_date,
             start_date, end_date, duration_months, max_coverage_amount, deductible, max_claims,
             claims_used, terms, notes, created_at, updated_at FROM warranties WHERE serial_number = $1"
        )
        .bind(serial_number)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_warranty).transpose()
    }

    /// Update warranty (async)
    pub async fn update_async(&self, id: WarrantyId, input: UpdateWarranty) -> Result<Warranty> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let warranty = Self::lock_warranty(&mut tx, id).await?.ok_or(CommerceError::NotFound)?;
        let now = Utc::now();
        let new_status = input.status.unwrap_or(warranty.status);

        sqlx::query(
            "UPDATE warranties SET status = $1, serial_number = $2, end_date = $3,
             coverage_description = $4, terms = $5, notes = $6, updated_at = $7 WHERE id = $8",
        )
        .bind(new_status.to_string())
        .bind(input.serial_number.or(warranty.serial_number))
        .bind(input.end_date.or(warranty.end_date))
        .bind(input.coverage_description.or(warranty.coverage_description))
        .bind(input.terms.or(warranty.terms))
        .bind(input.notes.or(warranty.notes))
        .bind(now)
        .bind(id.into_uuid())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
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
        )
        .await?;
        let updated = Self::lock_warranty(&mut tx, id).await?.ok_or(CommerceError::NotFound)?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(updated)
    }

    /// List warranties (async)
    pub async fn list_async(&self, filter: WarrantyFilter) -> Result<Vec<Warranty>> {
        let limit = super::effective_limit(filter.limit);
        let offset = filter.offset.unwrap_or(0) as i64;

        let mut query = String::from(
            "SELECT id, warranty_number, customer_id, order_id, order_item_id, product_id, sku,
             serial_number, status, warranty_type, provider, coverage_description, purchase_date,
             start_date, end_date, duration_months, max_coverage_amount, deductible, max_claims,
             claims_used, terms, notes, created_at, updated_at FROM warranties WHERE 1=1",
        );
        let mut param_idx = 1;

        if filter.customer_id.is_some() {
            query.push_str(&format!(" AND customer_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.order_id.is_some() {
            query.push_str(&format!(" AND order_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.product_id.is_some() {
            query.push_str(&format!(" AND product_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.sku.is_some() {
            query.push_str(&format!(" AND sku = ${}", param_idx));
            param_idx += 1;
        }
        if filter.serial_number.is_some() {
            query.push_str(&format!(" AND serial_number = ${}", param_idx));
            param_idx += 1;
        }
        if filter.warranty_type.is_some() {
            query.push_str(&format!(" AND warranty_type = ${}", param_idx));
            param_idx += 1;
        }
        if filter.status.is_some() {
            query.push_str(&format!(" AND status = ${}", param_idx));
            param_idx += 1;
        }
        if filter.active_only.unwrap_or(false) {
            query.push_str(" AND status = 'active' AND (end_date IS NULL OR end_date > NOW())");
        }

        query.push_str(&format!(
            " ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
            param_idx,
            param_idx + 1
        ));

        let mut q = sqlx::query_as::<_, WarrantyRow>(&query);

        if let Some(customer_id) = filter.customer_id {
            q = q.bind(customer_id.into_uuid());
        }
        if let Some(order_id) = filter.order_id {
            q = q.bind(order_id.into_uuid());
        }
        if let Some(product_id) = filter.product_id {
            q = q.bind(product_id.into_uuid());
        }
        if let Some(sku) = filter.sku {
            q = q.bind(sku);
        }
        if let Some(serial_number) = filter.serial_number {
            q = q.bind(serial_number);
        }
        if let Some(warranty_type) = filter.warranty_type {
            q = q.bind(warranty_type.to_string());
        }
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }

        q = q.bind(limit).bind(offset);

        let rows = q.fetch_all(&self.pool).await.map_err(map_db_error)?;
        let mut warranties = Vec::with_capacity(rows.len());
        for row in rows {
            warranties.push(Self::row_to_warranty(row)?);
        }
        Ok(warranties)
    }

    /// Get warranties for customer (async)
    pub async fn for_customer_async(&self, customer_id: CustomerId) -> Result<Vec<Warranty>> {
        self.list_async(WarrantyFilter { customer_id: Some(customer_id), ..Default::default() })
            .await
    }

    /// Get warranties for order (async)
    pub async fn for_order_async(&self, order_id: OrderId) -> Result<Vec<Warranty>> {
        self.list_async(WarrantyFilter { order_id: Some(order_id), ..Default::default() }).await
    }

    /// Void warranty (async).
    ///
    /// Everything `ensure_can_void` decides lives in the UPDATE's own `WHERE`,
    /// so concurrent `void` / `expire` / `transfer` calls serialize on the row
    /// rather than letting a stale snapshot overwrite a terminal status.
    pub async fn void_async(&self, id: WarrantyId) -> Result<Warranty> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let existing_row: WarrantyRow =
            sqlx::query_as("SELECT * FROM warranties WHERE id = $1 FOR UPDATE")
                .bind(id.into_uuid())
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let existing = Self::row_to_warranty(existing_row)?;
        Self::ensure_can_void(&existing)?;

        let updated_row: WarrantyRow = sqlx::query_as(
            "UPDATE warranties SET status = $1, updated_at = $2
             WHERE id = $3 AND status IN ($4, $5)
             RETURNING *",
        )
        .bind(WarrantyStatus::Voided.to_string())
        .bind(now)
        .bind(id.into_uuid())
        .bind(WarrantyStatus::Active.to_string())
        .bind(WarrantyStatus::Transferred.to_string())
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or_else(|| CommerceError::Conflict(format!("Warranty {id} changed concurrently")))?;

        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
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
        .await?;
        tx.commit().await.map_err(map_db_error)?;
        Self::row_to_warranty(updated_row)
    }

    /// Expire warranty (async).
    ///
    /// Locks the warranty row and records `warranty.expired` in the same transaction.
    pub async fn expire_async(&self, id: WarrantyId) -> Result<Warranty> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let existing_row: WarrantyRow =
            sqlx::query_as("SELECT * FROM warranties WHERE id = $1 FOR UPDATE")
                .bind(id.into_uuid())
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let existing = Self::row_to_warranty(existing_row)?;
        Self::ensure_can_expire(&existing)?;

        let updated_row: WarrantyRow = sqlx::query_as(
            "UPDATE warranties SET status = $1, updated_at = $2
             WHERE id = $3 AND status IN ($4, $5)
             RETURNING *",
        )
        .bind(WarrantyStatus::Expired.to_string())
        .bind(now)
        .bind(id.into_uuid())
        .bind(WarrantyStatus::Active.to_string())
        .bind(WarrantyStatus::Transferred.to_string())
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or_else(|| CommerceError::Conflict(format!("Warranty {id} changed concurrently")))?;

        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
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
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;
        Self::row_to_warranty(updated_row)
    }

    /// Transfer warranty to new customer (async).
    ///
    /// Everything `ensure_can_transfer` decides lives in the UPDATE's own
    /// `WHERE`, so the check and the write are one statement. Read on the pool
    /// and written unconditionally, the transfer could land on a warranty that
    /// had been voided or expired in the meantime, resurrecting it as
    /// `transferred`.
    pub async fn transfer_async(
        &self,
        id: WarrantyId,
        new_customer_id: CustomerId,
    ) -> Result<Warranty> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let existing = Self::lock_warranty(&mut tx, id).await?.ok_or(CommerceError::NotFound)?;
        Self::ensure_can_transfer(&existing, new_customer_id)?;

        let updated = sqlx::query(
            "UPDATE warranties SET customer_id = $1, status = $2, updated_at = $3
             WHERE id = $4 AND customer_id <> $1 AND status IN ($5, $6)",
        )
        .bind(new_customer_id.into_uuid())
        .bind(WarrantyStatus::Transferred.to_string())
        .bind(now)
        .bind(id.into_uuid())
        .bind(WarrantyStatus::Active.to_string())
        .bind(WarrantyStatus::Transferred.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(format!("Warranty {id} changed concurrently")));
        }

        let id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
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
        )
        .await?;
        let transferred = Self::lock_warranty(&mut tx, id).await?.ok_or(CommerceError::NotFound)?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(transferred)
    }

    /// Create warranty claim (async).
    ///
    /// The validity decision is taken on the row this transaction locks. Read
    /// on the pool first, the warranty could be voided or expired between the
    /// `is_valid()` check and the increment, and the claim was filed (and a
    /// claim slot burned) against a warranty that was already dead.
    pub async fn create_claim_async(&self, input: CreateWarrantyClaim) -> Result<WarrantyClaim> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_claim_in_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Get warranty claim by ID (async)
    pub async fn get_claim_async(&self, id: Uuid) -> Result<Option<WarrantyClaim>> {
        let row = sqlx::query_as::<_, ClaimRow>(
            "SELECT id, claim_number, warranty_id, customer_id, status, resolution, issue_description,
             issue_category, issue_date, contact_phone, contact_email, shipping_address, repair_cost,
             replacement_product_id, refund_amount, denial_reason, internal_notes, customer_notes,
             submitted_at, approved_at, resolved_at, created_at, updated_at
             FROM warranty_claims WHERE id = $1"
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_claim).transpose()
    }

    /// Get warranty claim by number (async)
    pub async fn get_claim_by_number_async(
        &self,
        claim_number: &str,
    ) -> Result<Option<WarrantyClaim>> {
        let row = sqlx::query_as::<_, ClaimRow>(
            "SELECT id, claim_number, warranty_id, customer_id, status, resolution, issue_description,
             issue_category, issue_date, contact_phone, contact_email, shipping_address, repair_cost,
             replacement_product_id, refund_amount, denial_reason, internal_notes, customer_notes,
             submitted_at, approved_at, resolved_at, created_at, updated_at
             FROM warranty_claims WHERE claim_number = $1"
        )
        .bind(claim_number)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_claim).transpose()
    }

    /// Update warranty claim (async).
    ///
    /// This is a read-merge-write over nullable columns — every field is
    /// rewritten from the snapshot the call read — so the read has to hold the
    /// row it is about to write. Split across two pooled statements, two
    /// operators filling in different fields each wrote the other's column back
    /// as the `None` they had read, and whichever committed last silently
    /// reverted its neighbour's edit.
    pub async fn update_claim_async(
        &self,
        id: Uuid,
        input: UpdateWarrantyClaim,
    ) -> Result<WarrantyClaim> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let claim = Self::lock_claim(&mut tx, id).await?.ok_or(CommerceError::NotFound)?;

        // Payout guards: amounts must be non-negative, and the combined
        // refund + repair payout must fit the warranty's coverage limit.
        if input.refund_amount.is_some() || input.repair_cost.is_some() {
            let new_refund = input.refund_amount.or(claim.refund_amount);
            let new_repair = input.repair_cost.or(claim.repair_cost);
            if new_refund.is_some_and(|a| a < Decimal::ZERO)
                || new_repair.is_some_and(|a| a < Decimal::ZERO)
            {
                return Err(CommerceError::ValidationError(
                    "Claim payout amounts must be non-negative".to_string(),
                ));
            }
            let warranty = Self::lock_warranty(&mut tx, claim.warranty_id)
                .await?
                .ok_or(CommerceError::NotFound)?;
            if let Some(max) = warranty.max_coverage_amount {
                let total = new_refund.unwrap_or_default() + new_repair.unwrap_or_default();
                if total > max {
                    return Err(CommerceError::ValidationError(format!(
                        "Claim payout {total} exceeds warranty coverage limit {max}"
                    )));
                }
            }
        }

        let status = input.status.unwrap_or(claim.status);
        if status != claim.status {
            Self::ensure_claim_transition(claim.status, status)?;
        }

        let mut resolution = input.resolution.unwrap_or(claim.resolution);
        let denial_reason = input.denial_reason.or(claim.denial_reason);
        let mut approved_at = claim.approved_at;
        let mut resolved_at = claim.resolved_at;

        match status {
            ClaimStatus::Approved => {
                if claim.status != ClaimStatus::Approved {
                    approved_at = Some(now);
                }
            }
            ClaimStatus::Denied => {
                if let Some(res) = input.resolution {
                    if res != ClaimResolution::Denied {
                        return Err(CommerceError::ValidationError(
                            "Denied claims must use denied resolution".to_string(),
                        ));
                    }
                }
                resolution = ClaimResolution::Denied;
                if denial_reason.as_deref().is_none_or(|value| value.trim().is_empty()) {
                    return Err(CommerceError::ValidationError(
                        "Denial reason is required".to_string(),
                    ));
                }
                if claim.status != ClaimStatus::Denied {
                    resolved_at = Some(now);
                }
            }
            ClaimStatus::Completed => {
                if matches!(resolution, ClaimResolution::None | ClaimResolution::Denied) {
                    return Err(CommerceError::ValidationError(
                        "Completed claims require a non-denied resolution".to_string(),
                    ));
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
            return Err(CommerceError::ValidationError(
                "Denied resolution is only valid for denied claims".to_string(),
            ));
        }

        let new_repair_cost = input.repair_cost.or(claim.repair_cost);
        let new_replacement_product_id =
            input.replacement_product_id.or(claim.replacement_product_id);
        let new_refund_amount = input.refund_amount.or(claim.refund_amount);
        sqlx::query(
            "UPDATE warranty_claims SET status = $1, resolution = $2, repair_cost = $3,
             replacement_product_id = $4, refund_amount = $5, denial_reason = $6,
             internal_notes = $7, customer_notes = $8, approved_at = $9, resolved_at = $10, updated_at = $11 WHERE id = $12"
        )
        .bind(status.to_string())
        .bind(resolution.to_string())
        .bind(new_repair_cost)
        .bind(new_replacement_product_id.map(|pid| pid.into_uuid()))
        .bind(new_refund_amount)
        .bind(denial_reason)
        .bind(input.internal_notes.or(claim.internal_notes))
        .bind(input.customer_notes.or(claim.customer_notes))
        .bind(approved_at)
        .bind(resolved_at)
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let claim_id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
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
        )
        .await?;
        let updated = Self::lock_claim(&mut tx, id).await?.ok_or(CommerceError::NotFound)?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(updated)
    }

    /// List warranty claims (async)
    pub async fn list_claims_async(
        &self,
        filter: WarrantyClaimFilter,
    ) -> Result<Vec<WarrantyClaim>> {
        let limit = super::effective_limit(filter.limit);
        let offset = filter.offset.unwrap_or(0) as i64;

        let mut query = String::from(
            "SELECT id, claim_number, warranty_id, customer_id, status, resolution, issue_description,
             issue_category, issue_date, contact_phone, contact_email, shipping_address, repair_cost,
             replacement_product_id, refund_amount, denial_reason, internal_notes, customer_notes,
             submitted_at, approved_at, resolved_at, created_at, updated_at
             FROM warranty_claims WHERE 1=1"
        );
        let mut param_idx = 1;

        if filter.warranty_id.is_some() {
            query.push_str(&format!(" AND warranty_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.customer_id.is_some() {
            query.push_str(&format!(" AND customer_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.status.is_some() {
            query.push_str(&format!(" AND status = ${}", param_idx));
            param_idx += 1;
        }

        query.push_str(&format!(
            " ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
            param_idx,
            param_idx + 1
        ));

        let mut q = sqlx::query_as::<_, ClaimRow>(&query);

        if let Some(warranty_id) = filter.warranty_id {
            q = q.bind(warranty_id.into_uuid());
        }
        if let Some(customer_id) = filter.customer_id {
            q = q.bind(customer_id.into_uuid());
        }
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }

        q = q.bind(limit).bind(offset);

        let rows = q.fetch_all(&self.pool).await.map_err(map_db_error)?;
        let mut claims = Vec::with_capacity(rows.len());
        for row in rows {
            claims.push(Self::row_to_claim(row)?);
        }
        Ok(claims)
    }

    /// Get claims for warranty (async)
    pub async fn get_claims_async(&self, warranty_id: WarrantyId) -> Result<Vec<WarrantyClaim>> {
        self.list_claims_async(WarrantyClaimFilter {
            warranty_id: Some(warranty_id),
            ..Default::default()
        })
        .await
    }

    /// Approve claim (async).
    ///
    /// The status set `ensure_claim_can_approve` allows is the UPDATE's own
    /// `WHERE`, so the check and the act are one statement. Read on the pool
    /// and written unconditionally, an approve that decided on a `submitted`
    /// snapshot could overwrite a deny or a cancel that had already committed,
    /// with both callers told they had won.
    pub async fn approve_claim_async(&self, id: Uuid) -> Result<WarrantyClaim> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::approve_claim_in_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Deny claim (async). Same guarded write as `approve_claim_async`; the
    /// reason is caller input and is rejected before the statement runs.
    pub async fn deny_claim_async(&self, id: Uuid, reason: &str) -> Result<WarrantyClaim> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::deny_claim_in_tx(&mut tx, id, reason).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Complete claim (async). The resolution is caller input and is validated
    /// up front; the status the claim must be in is the UPDATE's `WHERE`.
    pub async fn complete_claim_async(
        &self,
        id: Uuid,
        resolution: ClaimResolution,
    ) -> Result<WarrantyClaim> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::complete_claim_in_tx(&mut tx, id, resolution).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Cancel claim (async). Cancelling is legal from every live status, so the
    /// guard is the set of statuses that are not already terminal.
    pub async fn cancel_claim_async(&self, id: Uuid) -> Result<WarrantyClaim> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let existing = Self::lock_claim(&mut tx, id).await?.ok_or(CommerceError::NotFound)?;
        Self::ensure_claim_can_cancel(&existing)?;

        let updated = sqlx::query(
            "UPDATE warranty_claims SET status = $1, resolved_at = $2, updated_at = $2
             WHERE id = $3 AND status IN ($4, $5, $6, $7, $8)",
        )
        .bind(ClaimStatus::Cancelled.to_string())
        .bind(now)
        .bind(id)
        .bind(ClaimStatus::Submitted.to_string())
        .bind(ClaimStatus::UnderReview.to_string())
        .bind(ClaimStatus::InfoRequested.to_string())
        .bind(ClaimStatus::Approved.to_string())
        .bind(ClaimStatus::InProgress.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict(format!(
                "Warranty claim {id} changed concurrently"
            )));
        }

        let claim_id_str = id.to_string();
        record_outbox_fact(
            tx.as_mut(),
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
        )
        .await?;
        let claim = Self::lock_claim(&mut tx, id).await?.ok_or(CommerceError::NotFound)?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(claim)
    }

    /// Count warranties (async)
    pub async fn count_async(&self, filter: WarrantyFilter) -> Result<u64> {
        let mut query = String::from("SELECT COUNT(*) FROM warranties WHERE 1=1");
        let mut param_idx = 1;

        if filter.customer_id.is_some() {
            query.push_str(&format!(" AND customer_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.order_id.is_some() {
            query.push_str(&format!(" AND order_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.product_id.is_some() {
            query.push_str(&format!(" AND product_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.sku.is_some() {
            query.push_str(&format!(" AND sku = ${}", param_idx));
            param_idx += 1;
        }
        if filter.serial_number.is_some() {
            query.push_str(&format!(" AND serial_number = ${}", param_idx));
            param_idx += 1;
        }
        if filter.warranty_type.is_some() {
            query.push_str(&format!(" AND warranty_type = ${}", param_idx));
            param_idx += 1;
        }
        if filter.status.is_some() {
            query.push_str(&format!(" AND status = ${}", param_idx));
        }
        if filter.active_only.unwrap_or(false) {
            query.push_str(" AND status = 'active' AND (end_date IS NULL OR end_date > NOW())");
        }

        let mut q = sqlx::query_as::<_, (i64,)>(&query);

        if let Some(customer_id) = filter.customer_id {
            q = q.bind(customer_id.into_uuid());
        }
        if let Some(order_id) = filter.order_id {
            q = q.bind(order_id.into_uuid());
        }
        if let Some(product_id) = filter.product_id {
            q = q.bind(product_id.into_uuid());
        }
        if let Some(sku) = filter.sku {
            q = q.bind(sku);
        }
        if let Some(serial_number) = filter.serial_number {
            q = q.bind(serial_number);
        }
        if let Some(warranty_type) = filter.warranty_type {
            q = q.bind(warranty_type.to_string());
        }
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }

        let (count,) = q.fetch_one(&self.pool).await.map_err(map_db_error)?;
        Ok(count as u64)
    }

    /// Count claims (async)
    pub async fn count_claims_async(&self, filter: WarrantyClaimFilter) -> Result<u64> {
        let mut query = String::from("SELECT COUNT(*) FROM warranty_claims WHERE 1=1");
        let mut param_idx = 1;

        if filter.warranty_id.is_some() {
            query.push_str(&format!(" AND warranty_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.status.is_some() {
            query.push_str(&format!(" AND status = ${}", param_idx));
        }

        let mut q = sqlx::query_as::<_, (i64,)>(&query);

        if let Some(warranty_id) = filter.warranty_id {
            q = q.bind(warranty_id.into_uuid());
        }
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }

        let (count,) = q.fetch_one(&self.pool).await.map_err(map_db_error)?;
        Ok(count as u64)
    }

    // =========================================================================
    // Batch Operations
    // =========================================================================

    /// Create multiple warranties in a batch (async, partial success)
    pub async fn create_batch_async(
        &self,
        inputs: Vec<CreateWarranty>,
    ) -> Result<BatchResult<Warranty>> {
        validate_batch_size(&inputs)?;
        let mut result = BatchResult::with_capacity(inputs.len());

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_async(input).await {
                Ok(warranty) => result.record_success(warranty),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    /// Create multiple warranties atomically (async, all-or-nothing)
    pub async fn create_batch_atomic_async(
        &self,
        inputs: Vec<CreateWarranty>,
    ) -> Result<Vec<Warranty>> {
        validate_batch_size(&inputs)?;
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let mut warranties = Vec::with_capacity(inputs.len());

        for input in inputs {
            let id = Uuid::new_v4();
            let now = Utc::now();
            let warranty_number = generate_warranty_number();
            let purchase_date = input.purchase_date.unwrap_or(now);
            let start_date = input.start_date.unwrap_or(purchase_date);

            let end_date = input.end_date.or_else(|| {
                input
                    .duration_months
                    .map(|months| start_date + chrono::Duration::days(months as i64 * 30))
            });

            let status = WarrantyStatus::Active;
            let warranty_type = input.warranty_type.unwrap_or_default();
            let customer_id =
                input.resolve_customer(order_customer(tx.as_mut(), input.order_id).await?)?;

            sqlx::query(
                "INSERT INTO warranties (id, warranty_number, customer_id, order_id, order_item_id,
                 product_id, sku, serial_number, status, warranty_type, provider, coverage_description,
                 purchase_date, start_date, end_date, duration_months, max_coverage_amount, deductible,
                 max_claims, claims_used, terms, notes, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24)"
            )
            .bind(id)
            .bind(&warranty_number)
            .bind(customer_id.into_uuid())
            .bind(input.order_id.map(|oid| oid.into_uuid()))
            .bind(input.order_item_id.map(|oid| oid.into_uuid()))
            .bind(input.product_id.map(|pid| pid.into_uuid()))
            .bind(&input.sku)
            .bind(&input.serial_number)
            .bind(status.to_string())
            .bind(warranty_type.to_string())
            .bind(&input.provider)
            .bind(&input.coverage_description)
            .bind(purchase_date)
            .bind(start_date)
            .bind(end_date)
            .bind(input.duration_months)
            .bind(input.max_coverage_amount)
            .bind(input.deductible)
            .bind(input.max_claims)
            .bind(0i32)
            .bind(&input.terms)
            .bind(&input.notes)
            .bind(now)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let id_str = id.to_string();
            record_outbox_fact(
                tx.as_mut(),
                RecordedFact {
                    event_type: "warranty.created",
                    aggregate_type: "warranty",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "warranty_id": id_str,
                        "warranty_number": warranty_number,
                        "customer_id": customer_id.to_string(),
                        "order_id": input.order_id.map(|oid| oid.to_string()),
                        "product_id": input.product_id.map(|pid| pid.to_string()),
                        "sku": input.sku,
                        "warranty_type": warranty_type.to_string(),
                        "status": status.to_string(),
                        "duration_months": input.duration_months,
                        "max_claims": input.max_claims,
                        "max_coverage_amount": input.max_coverage_amount.map(|d| d.to_string()),
                        "deductible": input.deductible.map(|d| d.to_string()),
                    }),
                },
            )
            .await?;

            warranties.push(Warranty {
                id: WarrantyId::from(id),
                warranty_number,
                customer_id,
                order_id: input.order_id,
                order_item_id: input.order_item_id,
                product_id: input.product_id,
                sku: input.sku,
                serial_number: input.serial_number,
                status,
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

        tx.commit().await.map_err(map_db_error)?;
        Ok(warranties)
    }

    /// Update multiple warranties in a batch (async, partial success)
    pub async fn update_batch_async(
        &self,
        updates: Vec<(WarrantyId, UpdateWarranty)>,
    ) -> Result<BatchResult<Warranty>> {
        validate_batch_size(&updates)?;
        let mut result = BatchResult::with_capacity(updates.len());

        for (index, (id, input)) in updates.into_iter().enumerate() {
            match self.update_async(id, input).await {
                Ok(warranty) => result.record_success(warranty),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    /// Update multiple warranties atomically (async, all-or-nothing)
    pub async fn update_batch_atomic_async(
        &self,
        updates: Vec<(WarrantyId, UpdateWarranty)>,
    ) -> Result<Vec<Warranty>> {
        validate_batch_size(&updates)?;
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let mut warranties = Vec::with_capacity(updates.len());
        let now = Utc::now();

        for (id, input) in updates {
            let raw_id = id.into_uuid();
            // Get existing warranty
            let row = sqlx::query_as::<_, WarrantyRow>(
                "SELECT id, warranty_number, customer_id, order_id, order_item_id, product_id, sku,
                 serial_number, status, warranty_type, provider, coverage_description, purchase_date,
                 start_date, end_date, duration_months, max_coverage_amount, deductible, max_claims,
                 claims_used, terms, notes, created_at, updated_at FROM warranties WHERE id = $1 FOR UPDATE"
            )
            .bind(raw_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or(CommerceError::NotFound)?;

            let warranty = Self::row_to_warranty(row)?;

            sqlx::query(
                "UPDATE warranties SET status = $1, serial_number = $2, end_date = $3,
                 coverage_description = $4, terms = $5, notes = $6, updated_at = $7 WHERE id = $8",
            )
            .bind(input.status.unwrap_or(warranty.status).to_string())
            .bind(input.serial_number.or(warranty.serial_number.clone()))
            .bind(input.end_date.or(warranty.end_date))
            .bind(input.coverage_description.or(warranty.coverage_description.clone()))
            .bind(input.terms.or(warranty.terms.clone()))
            .bind(input.notes.or(warranty.notes.clone()))
            .bind(now)
            .bind(raw_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            // Fetch updated warranty
            let updated_row = sqlx::query_as::<_, WarrantyRow>(
                "SELECT id, warranty_number, customer_id, order_id, order_item_id, product_id, sku,
                 serial_number, status, warranty_type, provider, coverage_description, purchase_date,
                 start_date, end_date, duration_months, max_coverage_amount, deductible, max_claims,
                 claims_used, terms, notes, created_at, updated_at FROM warranties WHERE id = $1"
            )
            .bind(raw_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let updated = Self::row_to_warranty(updated_row)?;
            let id_str = id.to_string();
            record_outbox_fact(
                tx.as_mut(),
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
            .await?;
            warranties.push(updated);
        }

        tx.commit().await.map_err(map_db_error)?;
        Ok(warranties)
    }

    /// Delete multiple warranties in a batch (async, partial success)
    pub async fn delete_batch_async(&self, ids: Vec<WarrantyId>) -> Result<BatchResult<Uuid>> {
        validate_batch_size(&ids)?;
        let mut result = BatchResult::with_capacity(ids.len());

        for (index, id) in ids.into_iter().enumerate() {
            match self.void_async(id).await {
                Ok(_) => result.record_success(id.into_uuid()),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    /// Delete multiple warranties atomically (async, all-or-nothing)
    pub async fn delete_batch_atomic_async(&self, ids: Vec<WarrantyId>) -> Result<()> {
        validate_batch_size(&ids)?;
        if ids.is_empty() {
            return Ok(());
        }
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        for id in &ids {
            let Some(existing) = Self::lock_warranty(&mut tx, *id).await? else {
                continue;
            };
            if existing.status == WarrantyStatus::Voided {
                continue;
            }
            let res = sqlx::query(
                "UPDATE warranties SET status = $1, updated_at = $2 WHERE id = $3 AND status <> $1",
            )
            .bind(WarrantyStatus::Voided.to_string())
            .bind(now)
            .bind(id.into_uuid())
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            if res.rows_affected() > 0 {
                let id_str = id.to_string();
                record_outbox_fact(
                    tx.as_mut(),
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
                .await?;
            }
        }

        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    /// Get multiple warranties by IDs (async)
    pub async fn get_batch_async(&self, ids: Vec<WarrantyId>) -> Result<Vec<Warranty>> {
        validate_batch_size(&ids)?;
        let raw_ids: Vec<Uuid> = ids.iter().map(|id| id.into_uuid()).collect();

        let rows = sqlx::query_as::<_, WarrantyRow>(
            "SELECT id, warranty_number, customer_id, order_id, order_item_id, product_id, sku,
             serial_number, status, warranty_type, provider, coverage_description, purchase_date,
             start_date, end_date, duration_months, max_coverage_amount, deductible, max_claims,
             claims_used, terms, notes, created_at, updated_at FROM warranties WHERE id = ANY($1)",
        )
        .bind(&raw_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        let mut warranties = Vec::with_capacity(rows.len());
        for row in rows {
            warranties.push(Self::row_to_warranty(row)?);
        }
        Ok(warranties)
    }
}

/// The customer of `order_id` (`None` when no order is named or the store
/// holds no such order): a warranty
/// sold against an order belongs to that order's customer
/// ([`CreateWarranty::resolve_customer`]).
async fn order_customer<'e, E>(
    executor: E,
    order_id: Option<stateset_core::OrderId>,
) -> Result<Option<stateset_core::CustomerId>>
where
    E: sqlx::PgExecutor<'e>,
{
    let Some(order_id) = order_id else { return Ok(None) };
    let owner: Option<Uuid> = sqlx::query_scalar("SELECT customer_id FROM orders WHERE id = $1")
        .bind(order_id.into_uuid())
        .fetch_optional(executor)
        .await
        .map_err(map_db_error)?;
    Ok(owner.map(Into::into))
}

impl WarrantyRepository for PgWarrantyRepository {
    fn create(&self, input: CreateWarranty) -> Result<Warranty> {
        super::block_on(self.create_async(input))
    }

    fn get(&self, id: WarrantyId) -> Result<Option<Warranty>> {
        super::block_on(self.get_async(id))
    }

    fn get_by_number(&self, warranty_number: &str) -> Result<Option<Warranty>> {
        super::block_on(self.get_by_number_async(warranty_number))
    }

    fn get_by_serial(&self, serial_number: &str) -> Result<Option<Warranty>> {
        super::block_on(self.get_by_serial_async(serial_number))
    }

    fn update(&self, id: WarrantyId, input: UpdateWarranty) -> Result<Warranty> {
        super::block_on(self.update_async(id, input))
    }

    fn list(&self, filter: WarrantyFilter) -> Result<Vec<Warranty>> {
        super::block_on(self.list_async(filter))
    }

    fn for_customer(&self, customer_id: CustomerId) -> Result<Vec<Warranty>> {
        super::block_on(self.for_customer_async(customer_id))
    }

    fn for_order(&self, order_id: OrderId) -> Result<Vec<Warranty>> {
        super::block_on(self.for_order_async(order_id))
    }

    fn void(&self, id: WarrantyId) -> Result<Warranty> {
        super::block_on(self.void_async(id))
    }

    fn expire(&self, id: WarrantyId) -> Result<Warranty> {
        super::block_on(self.expire_async(id))
    }

    fn transfer(&self, id: WarrantyId, new_customer_id: CustomerId) -> Result<Warranty> {
        super::block_on(self.transfer_async(id, new_customer_id))
    }

    fn create_claim(&self, input: CreateWarrantyClaim) -> Result<WarrantyClaim> {
        super::block_on(self.create_claim_async(input))
    }

    fn get_claim(&self, id: Uuid) -> Result<Option<WarrantyClaim>> {
        super::block_on(self.get_claim_async(id))
    }

    fn get_claim_by_number(&self, claim_number: &str) -> Result<Option<WarrantyClaim>> {
        super::block_on(self.get_claim_by_number_async(claim_number))
    }

    fn update_claim(&self, id: Uuid, input: UpdateWarrantyClaim) -> Result<WarrantyClaim> {
        super::block_on(self.update_claim_async(id, input))
    }

    fn list_claims(&self, filter: WarrantyClaimFilter) -> Result<Vec<WarrantyClaim>> {
        super::block_on(self.list_claims_async(filter))
    }

    fn get_claims(&self, warranty_id: WarrantyId) -> Result<Vec<WarrantyClaim>> {
        super::block_on(self.get_claims_async(warranty_id))
    }

    fn approve_claim(&self, id: Uuid) -> Result<WarrantyClaim> {
        super::block_on(self.approve_claim_async(id))
    }

    fn deny_claim(&self, id: Uuid, reason: &str) -> Result<WarrantyClaim> {
        super::block_on(self.deny_claim_async(id, reason))
    }

    fn complete_claim(&self, id: Uuid, resolution: ClaimResolution) -> Result<WarrantyClaim> {
        super::block_on(self.complete_claim_async(id, resolution))
    }

    fn cancel_claim(&self, id: Uuid) -> Result<WarrantyClaim> {
        super::block_on(self.cancel_claim_async(id))
    }

    fn count(&self, filter: WarrantyFilter) -> Result<u64> {
        super::block_on(self.count_async(filter))
    }

    fn count_claims(&self, filter: WarrantyClaimFilter) -> Result<u64> {
        super::block_on(self.count_claims_async(filter))
    }

    // === Batch Operations ===

    fn create_batch(&self, inputs: Vec<CreateWarranty>) -> Result<BatchResult<Warranty>> {
        super::block_on(self.create_batch_async(inputs))
    }

    fn create_batch_atomic(&self, inputs: Vec<CreateWarranty>) -> Result<Vec<Warranty>> {
        super::block_on(self.create_batch_atomic_async(inputs))
    }

    fn update_batch(
        &self,
        updates: Vec<(WarrantyId, UpdateWarranty)>,
    ) -> Result<BatchResult<Warranty>> {
        super::block_on(self.update_batch_async(updates))
    }

    fn update_batch_atomic(
        &self,
        updates: Vec<(WarrantyId, UpdateWarranty)>,
    ) -> Result<Vec<Warranty>> {
        super::block_on(self.update_batch_atomic_async(updates))
    }

    fn delete_batch(&self, ids: Vec<WarrantyId>) -> Result<BatchResult<Uuid>> {
        super::block_on(self.delete_batch_async(ids))
    }

    fn delete_batch_atomic(&self, ids: Vec<WarrantyId>) -> Result<()> {
        super::block_on(self.delete_batch_atomic_async(ids))
    }

    fn get_batch(&self, ids: Vec<WarrantyId>) -> Result<Vec<Warranty>> {
        super::block_on(self.get_batch_async(ids))
    }
}
