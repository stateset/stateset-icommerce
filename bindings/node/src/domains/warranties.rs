//! Warranties API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Warranties API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateWarrantyInput {
    pub customer_id: String,
    pub product_id: Option<String>,
    pub order_id: Option<String>,
    /// Anything other than a recognised tier uses the engine default (`standard`).
    #[napi(ts_type = "WarrantyTypeInput")]
    pub warranty_type: Option<String>,
    pub duration_months: Option<i32>,
    pub serial_number: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WarrantyOutput {
    pub id: String,
    pub warranty_number: String,
    pub customer_id: String,
    pub product_id: Option<String>,
    pub order_id: Option<String>,
    #[napi(ts_type = "WarrantyStatus")]
    pub status: String,
    #[napi(ts_type = "WarrantyType")]
    pub warranty_type: String,
    pub start_date: String,
    pub end_date: String,
    pub created_at: String,
}

impl From<stateset_core::Warranty> for WarrantyOutput {
    fn from(w: stateset_core::Warranty) -> Self {
        Self {
            id: w.id.to_string(),
            warranty_number: w.warranty_number,
            customer_id: w.customer_id.to_string(),
            product_id: w.product_id.map(|id| id.to_string()),
            order_id: w.order_id.map(|id| id.to_string()),
            status: format!("{}", w.status),
            warranty_type: format!("{}", w.warranty_type),
            start_date: w.start_date.to_rfc3339(),
            end_date: w.end_date.map(|d| d.to_rfc3339()).unwrap_or_default(),
            created_at: w.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateWarrantyClaimInput {
    pub warranty_id: String,
    pub issue_description: String,
    pub contact_email: Option<String>,
    pub contact_phone: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WarrantyClaimOutput {
    pub id: String,
    pub claim_number: String,
    pub warranty_id: String,
    #[napi(ts_type = "WarrantyClaimStatus")]
    pub status: String,
    pub issue_description: String,
    #[napi(ts_type = "WarrantyClaimResolution")]
    pub resolution: String,
    pub created_at: String,
}

impl From<stateset_core::WarrantyClaim> for WarrantyClaimOutput {
    fn from(c: stateset_core::WarrantyClaim) -> Self {
        Self {
            id: c.id.to_string(),
            claim_number: c.claim_number,
            warranty_id: c.warranty_id.to_string(),
            status: format!("{}", c.status),
            issue_description: c.issue_description,
            resolution: format!("{}", c.resolution),
            created_at: c.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateWarrantyInput {
    pub status: Option<String>,
    pub serial_number: Option<String>,
    /// RFC 3339 timestamp.
    pub end_date: Option<String>,
    pub coverage_description: Option<String>,
    pub terms: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateWarrantyClaimInput {
    pub status: Option<String>,
    pub resolution: Option<String>,
    pub repair_cost: Option<String>,
    pub replacement_product_id: Option<String>,
    pub refund_amount: Option<String>,
    pub denial_reason: Option<String>,
    pub internal_notes: Option<String>,
    pub customer_notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct WarrantyClaimFilterInput {
    pub warranty_id: Option<String>,
    pub customer_id: Option<String>,
    pub status: Option<String>,
    pub resolution: Option<String>,
    /// RFC 3339 timestamp.
    pub from_date: Option<String>,
    /// RFC 3339 timestamp.
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<WarrantyClaimFilterInput> for stateset_core::WarrantyClaimFilter {
    type Error = Error;

    fn try_from(f: WarrantyClaimFilterInput) -> Result<Self> {
        Ok(Self {
            warranty_id: parse_optional_id::<uuid::Uuid>(f.warranty_id, "warranty")?
                .map(stateset_core::WarrantyId::from),
            customer_id: parse_optional_id::<uuid::Uuid>(f.customer_id, "customer")?
                .map(CustomerId::from),
            status: parse_optional_enum(f.status, "warranty claim status")?,
            resolution: parse_optional_enum(f.resolution, "warranty claim resolution")?,
            from_date: parse_optional_datetime(f.from_date, "from date")?,
            to_date: parse_optional_datetime(f.to_date, "to date")?,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi]
pub struct Warranties {
    pub(crate) commerce: Handle,
}

#[napi]
impl Warranties {
    #[napi]
    pub async fn create(&self, input: CreateWarrantyInput) -> Result<WarrantyOutput> {
        let commerce = self.commerce.get()?;

        let customer_id = input
            .customer_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;

        let product_id = input
            .product_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| coded(ErrCode::Validation, "Invalid product UUID"))?;

        let order_id = input
            .order_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;

        let warranty_type = input
            .warranty_type
            .map(|t| match t.to_lowercase().as_str() {
                "standard" => Ok(stateset_core::WarrantyType::Standard),
                "extended" => Ok(stateset_core::WarrantyType::Extended),
                "limited" => Ok(stateset_core::WarrantyType::Limited),
                "lifetime" => Ok(stateset_core::WarrantyType::Lifetime),
                _ => Err(unknown_variant(
                    "warranty type",
                    &t,
                    &["standard", "extended", "limited", "lifetime"],
                )),
            })
            .transpose()?;

        let warranty = commerce
            .warranties()
            .create(stateset_core::CreateWarranty {
                customer_id,
                product_id,
                order_id,
                warranty_type,
                duration_months: input.duration_months,
                serial_number: input.serial_number,
                ..Default::default()
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create warranty", e))?;

        Ok(warranty.into())
    }

    #[napi]
    pub async fn get(&self, id: String) -> Result<Option<WarrantyOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let warranty = commerce
            .warranties()
            .get(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get warranty", e))?;

        Ok(warranty.map(|w| w.into()))
    }

    /// Get a warranty by warranty number
    #[napi]
    pub async fn get_by_number(&self, warranty_number: String) -> Result<Option<WarrantyOutput>> {
        let commerce = self.commerce.get()?;
        let warranty = commerce
            .warranties()
            .get_by_number(&warranty_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get warranty by number", e))?;
        Ok(warranty.map(Into::into))
    }

    /// Get a warranty by serial number
    #[napi]
    pub async fn get_by_serial(&self, serial_number: String) -> Result<Option<WarrantyOutput>> {
        let commerce = self.commerce.get()?;
        let warranty = commerce
            .warranties()
            .get_by_serial(&serial_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get warranty by serial", e))?;
        Ok(warranty.map(Into::into))
    }

    /// Update a warranty
    #[napi]
    pub async fn update(&self, id: String, input: UpdateWarrantyInput) -> Result<WarrantyOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "warranty_id")?;
        let warranty = commerce
            .warranties()
            .update(
                uuid,
                stateset_core::UpdateWarranty {
                    status: parse_optional_enum(input.status, "warranty status")?,
                    serial_number: input.serial_number,
                    end_date: parse_optional_datetime(input.end_date, "end_date")?,
                    coverage_description: input.coverage_description,
                    terms: input.terms,
                    notes: input.notes,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update warranty", e))?;
        Ok(warranty.into())
    }

    /// List warranties, optionally filtered/paginated.
    ///
    /// Calling with no argument keeps the previous behaviour (every warranty).
    #[napi]
    pub async fn list(&self, filter: Option<WarrantyFilterInput>) -> Result<Vec<WarrantyOutput>> {
        let commerce = self.commerce.get()?;
        let filter = warranty_filter_from_input(filter)?;
        let warranties = commerce
            .warranties()
            .list(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list warranties", e))?;

        Ok(warranties.into_iter().map(|w| w.into()).collect())
    }

    /// List warranties for a customer
    #[napi]
    pub async fn for_customer(&self, customer_id: String) -> Result<Vec<WarrantyOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&customer_id, "customer_id")?;
        let warranties = commerce
            .warranties()
            .for_customer(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list warranties for customer", e))?;
        Ok(warranties.into_iter().map(Into::into).collect())
    }

    /// List warranties for an order
    #[napi]
    pub async fn for_order(&self, order_id: String) -> Result<Vec<WarrantyOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&order_id, "order_id")?;
        let warranties = commerce
            .warranties()
            .for_order(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list warranties for order", e))?;
        Ok(warranties.into_iter().map(Into::into).collect())
    }

    /// Mark a warranty as expired
    #[napi]
    pub async fn expire(&self, id: String) -> Result<WarrantyOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "warranty_id")?;
        let warranty = commerce
            .warranties()
            .expire(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to expire warranty", e))?;
        Ok(warranty.into())
    }

    /// Void a warranty
    #[napi]
    pub async fn void(&self, id: String) -> Result<WarrantyOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "warranty_id")?;
        let warranty = commerce
            .warranties()
            .void(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to void warranty", e))?;
        Ok(warranty.into())
    }

    /// Transfer a warranty to a new customer
    #[napi]
    pub async fn transfer(&self, id: String, new_customer_id: String) -> Result<WarrantyOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "warranty_id")?;
        let customer_uuid = parse_uuid_str(&new_customer_id, "new_customer_id")?;
        let warranty = commerce
            .warranties()
            .transfer(uuid, customer_uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to transfer warranty", e))?;
        Ok(warranty.into())
    }

    /// Check whether a warranty is currently valid
    #[napi]
    pub async fn is_valid(&self, id: String) -> Result<bool> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "warranty_id")?;
        commerce
            .warranties()
            .is_valid(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to check warranty validity", e))
    }

    #[napi]
    pub async fn create_claim(
        &self,
        input: CreateWarrantyClaimInput,
    ) -> Result<WarrantyClaimOutput> {
        let commerce = self.commerce.get()?;
        let warranty_id = input
            .warranty_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid warranty UUID"))?;

        let claim = commerce
            .warranties()
            .create_claim(stateset_core::CreateWarrantyClaim {
                warranty_id,
                issue_description: input.issue_description,
                contact_email: input.contact_email,
                contact_phone: input.contact_phone,
                ..Default::default()
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create claim", e))?;

        Ok(claim.into())
    }

    /// Get a warranty claim by ID
    #[napi]
    pub async fn get_claim(&self, id: String) -> Result<Option<WarrantyClaimOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "claim_id")?;
        let claim = commerce
            .warranties()
            .get_claim(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get warranty claim", e))?;
        Ok(claim.map(Into::into))
    }

    /// Get a warranty claim by claim number
    #[napi]
    pub async fn get_claim_by_number(
        &self,
        claim_number: String,
    ) -> Result<Option<WarrantyClaimOutput>> {
        let commerce = self.commerce.get()?;
        let claim = commerce
            .warranties()
            .get_claim_by_number(&claim_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get warranty claim by number", e))?;
        Ok(claim.map(Into::into))
    }

    /// Update a warranty claim
    #[napi]
    pub async fn update_claim(
        &self,
        id: String,
        input: UpdateWarrantyClaimInput,
    ) -> Result<WarrantyClaimOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "claim_id")?;
        let claim = commerce
            .warranties()
            .update_claim(
                uuid,
                stateset_core::UpdateWarrantyClaim {
                    status: parse_optional_enum(input.status, "warranty claim status")?,
                    resolution: parse_optional_enum(input.resolution, "warranty claim resolution")?,
                    repair_cost: parse_optional_decimal_str(input.repair_cost, "repair_cost")?,
                    replacement_product_id: parse_optional_id::<uuid::Uuid>(
                        input.replacement_product_id,
                        "replacement_product_id",
                    )?
                    .map(stateset_core::ProductId::from),
                    refund_amount: parse_optional_decimal_str(
                        input.refund_amount,
                        "refund_amount",
                    )?,
                    denial_reason: input.denial_reason,
                    internal_notes: input.internal_notes,
                    customer_notes: input.customer_notes,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update warranty claim", e))?;
        Ok(claim.into())
    }

    /// Get all claims for a warranty
    #[napi]
    pub async fn get_claims(&self, warranty_id: String) -> Result<Vec<WarrantyClaimOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&warranty_id, "warranty_id")?;
        let claims = commerce
            .warranties()
            .get_claims(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get warranty claims", e))?;
        Ok(claims.into_iter().map(Into::into).collect())
    }

    /// List warranty claims matching an optional filter
    #[napi]
    pub async fn list_claims(
        &self,
        filter: Option<WarrantyClaimFilterInput>,
    ) -> Result<Vec<WarrantyClaimOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::WarrantyClaimFilter = filter.unwrap_or_default().try_into()?;
        let claims = commerce
            .warranties()
            .list_claims(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list warranty claims", e))?;
        Ok(claims.into_iter().map(Into::into).collect())
    }

    /// Cancel a warranty claim
    #[napi]
    pub async fn cancel_claim(&self, id: String) -> Result<WarrantyClaimOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "claim_id")?;
        let claim = commerce
            .warranties()
            .cancel_claim(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel warranty claim", e))?;
        Ok(claim.into())
    }

    /// Count warranty claims matching an optional filter
    #[napi]
    pub async fn count_claims(&self, filter: Option<WarrantyClaimFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::WarrantyClaimFilter = filter.unwrap_or_default().try_into()?;
        let count = commerce
            .warranties()
            .count_claims(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count warranty claims", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    #[napi]
    pub async fn approve_claim(&self, id: String) -> Result<WarrantyClaimOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let claim = commerce
            .warranties()
            .approve_claim(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to approve claim", e))?;

        Ok(claim.into())
    }

    #[napi]
    pub async fn deny_claim(&self, id: String, reason: String) -> Result<WarrantyClaimOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let claim = commerce
            .warranties()
            .deny_claim(uuid, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to deny claim", e))?;

        Ok(claim.into())
    }

    /// An unrecognised resolution is refused with `VALIDATION`.
    #[napi(ts_args_type = "id: string, resolution: WarrantyClaimResolutionInput")]
    pub async fn complete_claim(
        &self,
        id: String,
        resolution: String,
    ) -> Result<WarrantyClaimOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let res = match resolution.to_lowercase().as_str() {
            "none" => stateset_core::ClaimResolution::None,
            "repair" => stateset_core::ClaimResolution::Repair,
            "replacement" => stateset_core::ClaimResolution::Replacement,
            "refund" => stateset_core::ClaimResolution::Refund,
            "store_credit" | "storecredit" => stateset_core::ClaimResolution::StoreCredit,
            "denied" => stateset_core::ClaimResolution::Denied,
            _ => {
                return Err(unknown_variant(
                    "warranty claim resolution",
                    &resolution,
                    &["none", "repair", "replacement", "refund", "store_credit", "denied"],
                ));
            }
        };

        let claim = commerce
            .warranties()
            .complete_claim(uuid, res)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to complete claim", e))?;

        Ok(claim.into())
    }

    #[napi]
    pub async fn count(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .warranties()
            .count(Default::default())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count warranties", e))?;

        Ok(count as u32)
    }
}
