#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Warranty Types
// ============================================================================

/// Warranty data returned from operations.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Warranty {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) warranty_number: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get)]
    pub(crate) order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) warranty_type: String,
    #[pyo3(get)]
    pub(crate) start_date: String,
    #[pyo3(get)]
    pub(crate) end_date: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

#[pymethods]
impl Warranty {
    fn __repr__(&self) -> String {
        format!(
            "Warranty(number='{}', status='{}', type='{}')",
            self.warranty_number, self.status, self.warranty_type
        )
    }
}

impl From<stateset_core::Warranty> for Warranty {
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

/// Warranty claim data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WarrantyClaim {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) claim_number: String,
    #[pyo3(get)]
    pub(crate) warranty_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) issue_description: String,
    #[pyo3(get)]
    pub(crate) resolution: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

#[pymethods]
impl WarrantyClaim {
    fn __repr__(&self) -> String {
        format!("WarrantyClaim(number='{}', status='{}')", self.claim_number, self.status)
    }
}

impl From<stateset_core::WarrantyClaim> for WarrantyClaim {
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

// ============================================================================
// Warranties API
// ============================================================================

/// Warranty management operations.
#[pyclass]
pub struct Warranties {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Warranties {
    /// Register a new warranty.
    #[pyo3(signature = (customer_id, product_id=None, order_id=None, duration_months=None, serial_number=None))]
    fn create(
        &self,
        customer_id: String,
        product_id: Option<String>,
        order_id: Option<String>,
        duration_months: Option<i32>,
        serial_number: Option<String>,
    ) -> PyResult<Warranty> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let cust_uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;

        let prod_uuid = product_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid product UUID"))?;

        let order_uuid = order_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid order UUID"))?;

        let warranty = commerce
            .warranties()
            .create(stateset_core::CreateWarranty {
                customer_id: cust_uuid,
                product_id: prod_uuid,
                order_id: order_uuid,
                duration_months,
                serial_number,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create warranty: {}", e)))?;

        Ok(warranty.into())
    }

    /// Get a warranty by ID.
    fn get(&self, id: String) -> PyResult<Option<Warranty>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let warranty = commerce
            .warranties()
            .get(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get warranty: {}", e)))?;

        Ok(warranty.map(|w| w.into()))
    }

    /// Get a warranty by warranty number.
    fn get_by_number(&self, warranty_number: String) -> PyResult<Option<Warranty>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let warranty = commerce
            .warranties()
            .get_by_number(&warranty_number)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get warranty: {}", e)))?;
        Ok(warranty.map(Into::into))
    }

    /// Get a warranty by serial number.
    fn get_by_serial(&self, serial_number: String) -> PyResult<Option<Warranty>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let warranty = commerce
            .warranties()
            .get_by_serial(&serial_number)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get warranty: {}", e)))?;
        Ok(warranty.map(Into::into))
    }

    /// Update a warranty.
    #[pyo3(signature = (id, status=None, serial_number=None, end_date=None, coverage_description=None, terms=None, notes=None))]
    fn update(
        &self,
        id: String,
        status: Option<String>,
        serial_number: Option<String>,
        end_date: Option<String>,
        coverage_description: Option<String>,
        terms: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Warranty> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "warranty_id")?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::WarrantyStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid warranty status: {s}")))
            })
            .transpose()?;
        let warranty = commerce
            .warranties()
            .update(
                uuid,
                stateset_core::UpdateWarranty {
                    status: parsed_status,
                    serial_number,
                    end_date: parse_optional_datetime(end_date.as_deref(), "end_date")?,
                    coverage_description,
                    terms,
                    notes,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update warranty: {}", e)))?;
        Ok(warranty.into())
    }

    /// List all warranties.
    fn list(&self) -> PyResult<Vec<Warranty>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let warranties = commerce
            .warranties()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list warranties: {}", e)))?;

        Ok(warranties.into_iter().map(|w| w.into()).collect())
    }

    /// List warranties for a customer.
    fn for_customer(&self, customer_id: String) -> PyResult<Vec<Warranty>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&customer_id, "customer_id")?;
        let warranties = commerce
            .warranties()
            .for_customer(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list warranties: {}", e)))?;
        Ok(warranties.into_iter().map(Into::into).collect())
    }

    /// List warranties for an order.
    fn for_order(&self, order_id: String) -> PyResult<Vec<Warranty>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&order_id, "order_id")?;
        let warranties = commerce
            .warranties()
            .for_order(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list warranties: {}", e)))?;
        Ok(warranties.into_iter().map(Into::into).collect())
    }

    /// Mark a warranty as expired.
    fn expire(&self, id: String) -> PyResult<Warranty> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "warranty_id")?;
        let warranty = commerce
            .warranties()
            .expire(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to expire warranty: {}", e)))?;
        Ok(warranty.into())
    }

    /// Void a warranty.
    fn void(&self, id: String) -> PyResult<Warranty> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "warranty_id")?;
        let warranty = commerce
            .warranties()
            .void(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to void warranty: {}", e)))?;
        Ok(warranty.into())
    }

    /// Transfer a warranty to a new customer.
    fn transfer(&self, id: String, new_customer_id: String) -> PyResult<Warranty> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "warranty_id")?;
        let customer_uuid = parse_uuid_str(&new_customer_id, "new_customer_id")?;
        let warranty = commerce
            .warranties()
            .transfer(uuid, customer_uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to transfer warranty: {}", e)))?;
        Ok(warranty.into())
    }

    /// Check whether a warranty is currently valid.
    fn is_valid(&self, id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "warranty_id")?;
        commerce
            .warranties()
            .is_valid(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to check validity: {}", e)))
    }

    /// File a warranty claim.
    #[pyo3(signature = (warranty_id, issue_description, contact_email=None))]
    fn create_claim(
        &self,
        warranty_id: String,
        issue_description: String,
        contact_email: Option<String>,
    ) -> PyResult<WarrantyClaim> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let warranty_uuid =
            warranty_id.parse().map_err(|_| PyValueError::new_err("Invalid warranty UUID"))?;

        let claim = commerce
            .warranties()
            .create_claim(stateset_core::CreateWarrantyClaim {
                warranty_id: warranty_uuid,
                issue_description,
                contact_email,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create claim: {}", e)))?;

        Ok(claim.into())
    }

    /// Get a warranty claim by ID.
    fn get_claim(&self, id: String) -> PyResult<Option<WarrantyClaim>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "claim_id")?;
        let claim = commerce
            .warranties()
            .get_claim(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get claim: {}", e)))?;
        Ok(claim.map(Into::into))
    }

    /// Get a warranty claim by claim number.
    fn get_claim_by_number(&self, claim_number: String) -> PyResult<Option<WarrantyClaim>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let claim = commerce
            .warranties()
            .get_claim_by_number(&claim_number)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get claim: {}", e)))?;
        Ok(claim.map(Into::into))
    }

    /// Update a warranty claim.
    #[pyo3(signature = (
        id,
        status=None,
        resolution=None,
        repair_cost=None,
        replacement_product_id=None,
        refund_amount=None,
        denial_reason=None,
        internal_notes=None,
        customer_notes=None,
    ))]
    fn update_claim(
        &self,
        id: String,
        status: Option<String>,
        resolution: Option<String>,
        repair_cost: Option<String>,
        replacement_product_id: Option<String>,
        refund_amount: Option<String>,
        denial_reason: Option<String>,
        internal_notes: Option<String>,
        customer_notes: Option<String>,
    ) -> PyResult<WarrantyClaim> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "claim_id")?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::ClaimStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid claim status: {s}")))
            })
            .transpose()?;
        let parsed_resolution = resolution
            .as_deref()
            .map(|r| {
                r.parse::<stateset_core::ClaimResolution>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid claim resolution: {r}")))
            })
            .transpose()?;
        let claim = commerce
            .warranties()
            .update_claim(
                uuid,
                stateset_core::UpdateWarrantyClaim {
                    status: parsed_status,
                    resolution: parsed_resolution,
                    repair_cost: parse_optional_decimal_py(repair_cost, "repair_cost")?,
                    replacement_product_id: parse_optional_uuid_py(
                        replacement_product_id,
                        "replacement_product_id",
                    )?
                    .map(stateset_core::ProductId::from),
                    refund_amount: parse_optional_decimal_py(refund_amount, "refund_amount")?,
                    denial_reason,
                    internal_notes,
                    customer_notes,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update claim: {}", e)))?;
        Ok(claim.into())
    }

    /// Get all claims for a warranty.
    fn get_claims(&self, warranty_id: String) -> PyResult<Vec<WarrantyClaim>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&warranty_id, "warranty_id")?;
        let claims = commerce
            .warranties()
            .get_claims(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get claims: {}", e)))?;
        Ok(claims.into_iter().map(Into::into).collect())
    }

    /// List warranty claims matching optional filters.
    #[pyo3(signature = (
        warranty_id=None,
        customer_id=None,
        status=None,
        resolution=None,
        from_date=None,
        to_date=None,
        limit=None,
        offset=None,
    ))]
    fn list_claims(
        &self,
        warranty_id: Option<String>,
        customer_id: Option<String>,
        status: Option<String>,
        resolution: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<WarrantyClaim>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let claims = commerce
            .warranties()
            .list_claims(stateset_core::WarrantyClaimFilter {
                warranty_id: parse_optional_uuid_py(warranty_id, "warranty_id")?
                    .map(stateset_core::WarrantyId::from),
                customer_id: parse_optional_uuid_py(customer_id, "customer_id")?
                    .map(stateset_core::CustomerId::from),
                status: status
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::ClaimStatus>().map_err(|_| {
                            PyValueError::new_err(format!("Invalid claim status: {s}"))
                        })
                    })
                    .transpose()?,
                resolution: resolution
                    .as_deref()
                    .map(|r| {
                        r.parse::<stateset_core::ClaimResolution>().map_err(|_| {
                            PyValueError::new_err(format!("Invalid claim resolution: {r}"))
                        })
                    })
                    .transpose()?,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list claims: {}", e)))?;
        Ok(claims.into_iter().map(Into::into).collect())
    }

    /// Cancel a warranty claim.
    fn cancel_claim(&self, id: String) -> PyResult<WarrantyClaim> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "claim_id")?;
        let claim = commerce
            .warranties()
            .cancel_claim(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to cancel claim: {}", e)))?;
        Ok(claim.into())
    }

    /// Count warranty claims matching optional filters.
    #[pyo3(signature = (
        warranty_id=None,
        customer_id=None,
        status=None,
        resolution=None,
        from_date=None,
        to_date=None,
    ))]
    fn count_claims(
        &self,
        warranty_id: Option<String>,
        customer_id: Option<String>,
        status: Option<String>,
        resolution: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .warranties()
            .count_claims(stateset_core::WarrantyClaimFilter {
                warranty_id: parse_optional_uuid_py(warranty_id, "warranty_id")?
                    .map(stateset_core::WarrantyId::from),
                customer_id: parse_optional_uuid_py(customer_id, "customer_id")?
                    .map(stateset_core::CustomerId::from),
                status: status
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::ClaimStatus>().map_err(|_| {
                            PyValueError::new_err(format!("Invalid claim status: {s}"))
                        })
                    })
                    .transpose()?,
                resolution: resolution
                    .as_deref()
                    .map(|r| {
                        r.parse::<stateset_core::ClaimResolution>().map_err(|_| {
                            PyValueError::new_err(format!("Invalid claim resolution: {r}"))
                        })
                    })
                    .transpose()?,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit: None,
                offset: None,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count claims: {}", e)))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Approve a warranty claim.
    fn approve_claim(&self, id: String) -> PyResult<WarrantyClaim> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let claim = commerce
            .warranties()
            .approve_claim(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to approve claim: {}", e)))?;

        Ok(claim.into())
    }

    /// Deny a warranty claim.
    fn deny_claim(&self, id: String, reason: String) -> PyResult<WarrantyClaim> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let claim = commerce
            .warranties()
            .deny_claim(uuid, &reason)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to deny claim: {}", e)))?;

        Ok(claim.into())
    }

    /// Complete a warranty claim with resolution.
    fn complete_claim(&self, id: String, resolution: String) -> PyResult<WarrantyClaim> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let res = match resolution.to_lowercase().as_str() {
            "repair" => stateset_core::ClaimResolution::Repair,
            "replacement" => stateset_core::ClaimResolution::Replacement,
            "refund" => stateset_core::ClaimResolution::Refund,
            "store_credit" => stateset_core::ClaimResolution::StoreCredit,
            "denied" => stateset_core::ClaimResolution::Denied,
            "none" => stateset_core::ClaimResolution::None,
            other => {
                return Err(unknown_variant(
                    "resolution",
                    other,
                    &["repair", "replacement", "refund", "store_credit", "denied", "none"],
                ));
            }
        };

        let claim = commerce
            .warranties()
            .complete_claim(uuid, res)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to complete claim: {}", e)))?;

        Ok(claim.into())
    }

    /// Count warranties.
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .warranties()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count warranties: {}", e)))?;

        Ok(count as u32)
    }
}
