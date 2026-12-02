#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Return Types
// ============================================================================

/// Return request data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Return {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) order_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) reason: String,
    #[pyo3(get)]
    pub(crate) tracking_number: Option<String>,
    #[pyo3(get)]
    pub(crate) refund_amount: Option<String>,
    #[pyo3(get)]
    pub(crate) refund_method: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) items: Vec<ReturnItem>,
    #[pyo3(get)]
    pub(crate) idempotency_key: Option<String>,
    #[pyo3(get)]
    pub(crate) version: i32,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

#[pymethods]
impl Return {
    fn __repr__(&self) -> String {
        format!("Return(id='{}', status='{}', reason='{}')", self.id, self.status, self.reason)
    }
}

impl From<stateset_core::Return> for Return {
    fn from(r: stateset_core::Return) -> Self {
        Self {
            id: r.id.to_string(),
            order_id: r.order_id.to_string(),
            status: format!("{}", r.status),
            reason: format!("{}", r.reason),
            tracking_number: r.tracking_number,
            refund_amount: r.refund_amount.map(|d| d.to_string()),
            refund_method: r.refund_method,
            notes: r.notes,
            items: r.items.into_iter().map(Into::into).collect(),
            idempotency_key: r.idempotency_key,
            version: r.version,
            created_at: r.created_at.to_rfc3339(),
        }
    }
}

/// Input for creating a return item.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateReturnItemInput {
    #[pyo3(get, set)]
    pub(crate) order_item_id: String,
    #[pyo3(get, set)]
    pub(crate) quantity: i32,
}

#[pymethods]
impl CreateReturnItemInput {
    #[new]
    fn new(order_item_id: String, quantity: i32) -> Self {
        Self { order_item_id, quantity }
    }
}

/// Return line item with disposition details. Refund amount is an exact decimal string.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ReturnItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) return_id: String,
    #[pyo3(get)]
    pub(crate) order_item_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) quantity: i32,
    #[pyo3(get)]
    pub(crate) condition: String,
    #[pyo3(get)]
    pub(crate) refund_amount: String,
    #[pyo3(get)]
    pub(crate) disposition: Option<String>,
    #[pyo3(get)]
    pub(crate) disposition_at: Option<String>,
    #[pyo3(get)]
    pub(crate) disposition_by: Option<String>,
    #[pyo3(get)]
    pub(crate) lot_id: Option<String>,
    #[pyo3(get)]
    pub(crate) serial_ids: Vec<String>,
}

#[pymethods]
impl ReturnItem {
    fn __repr__(&self) -> String {
        format!("ReturnItem(id='{}', sku='{}', qty={})", self.id, self.sku, self.quantity)
    }
}

impl From<stateset_core::ReturnItem> for ReturnItem {
    fn from(i: stateset_core::ReturnItem) -> Self {
        Self {
            id: i.id.to_string(),
            return_id: i.return_id.to_string(),
            order_item_id: i.order_item_id.to_string(),
            sku: i.sku,
            name: i.name,
            quantity: i.quantity,
            condition: i.condition.to_string(),
            refund_amount: i.refund_amount.to_string(),
            disposition: i.disposition.map(|d| d.to_string()),
            disposition_at: i.disposition_at.map(|t| t.to_rfc3339()),
            disposition_by: i.disposition_by,
            lot_id: i.lot_id.map(|id| id.to_string()),
            serial_ids: i.serial_ids.into_iter().map(|id| id.to_string()).collect(),
        }
    }
}

// ============================================================================
// Returns API
// ============================================================================

/// Return processing operations.
#[pyclass]
pub struct Returns {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Returns {
    /// Create a new return request.
    ///
    /// Args:
    ///     order_id: Order UUID
    ///     reason: Return reason (defective, not_as_described, wrong_item, etc.)
    ///     items: List of CreateReturnItemInput
    ///     reason_details: Additional details (optional)
    ///
    /// Returns:
    ///     Return: The created return
    #[pyo3(signature = (order_id, reason, items, reason_details=None, idempotency_key=None))]
    fn create(
        &self,
        order_id: String,
        reason: String,
        items: Vec<CreateReturnItemInput>,
        reason_details: Option<String>,
        idempotency_key: Option<String>,
    ) -> PyResult<Return> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let ord_uuid = order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;

        let return_reason = match reason.to_lowercase().as_str() {
            "defective" => stateset_core::ReturnReason::Defective,
            "not_as_described" => stateset_core::ReturnReason::NotAsDescribed,
            "wrong_item" => stateset_core::ReturnReason::WrongItem,
            "no_longer_needed" => stateset_core::ReturnReason::NoLongerNeeded,
            "changed_mind" => stateset_core::ReturnReason::ChangedMind,
            "better_price_found" => stateset_core::ReturnReason::BetterPriceFound,
            "damaged" => stateset_core::ReturnReason::Damaged,
            "other" => stateset_core::ReturnReason::Other,
            other => {
                return Err(unknown_variant(
                    "return reason",
                    other,
                    &[
                        "defective",
                        "not_as_described",
                        "wrong_item",
                        "no_longer_needed",
                        "changed_mind",
                        "better_price_found",
                        "damaged",
                        "other",
                    ],
                ));
            }
        };

        let return_items: Vec<stateset_core::CreateReturnItem> = items
            .into_iter()
            .map(|i| {
                let order_item_id = parse_uuid_str(&i.order_item_id, "order_item_id")?.into();
                Ok(stateset_core::CreateReturnItem {
                    order_item_id,
                    quantity: i.quantity,
                    ..Default::default()
                })
            })
            .collect::<PyResult<Vec<_>>>()?;

        let ret = commerce
            .returns()
            .create(stateset_core::CreateReturn {
                order_id: ord_uuid,
                reason: return_reason,
                reason_details,
                idempotency_key,
                items: return_items,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create return: {}", e)))?;

        Ok(ret.into())
    }

    /// Get a return by ID.
    ///
    /// Args:
    ///     id: Return UUID
    ///
    /// Returns:
    ///     Return or None if not found
    fn get(&self, id: String) -> PyResult<Option<Return>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let ret = commerce
            .returns()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get return: {}", e)))?;

        Ok(ret.map(|r| r.into()))
    }

    /// Approve a return request.
    ///
    /// Args:
    ///     id: Return UUID
    ///
    /// Returns:
    ///     Return: The approved return
    fn approve(&self, id: String) -> PyResult<Return> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let ret = commerce
            .returns()
            .approve(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to approve return: {}", e)))?;

        Ok(ret.into())
    }

    /// Reject a return request.
    ///
    /// Args:
    ///     id: Return UUID
    ///     reason: Rejection reason
    ///
    /// Returns:
    ///     Return: The rejected return
    fn reject(&self, id: String, reason: String) -> PyResult<Return> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let ret = commerce
            .returns()
            .reject(uuid.into(), &reason)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to reject return: {}", e)))?;

        Ok(ret.into())
    }

    /// List all returns.
    ///
    /// Returns:
    ///     List[Return]: All returns
    fn list(&self) -> PyResult<Vec<Return>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let returns = commerce
            .returns()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list returns: {}", e)))?;

        Ok(returns.into_iter().map(|r| r.into()).collect())
    }

    /// Count returns.
    ///
    /// Returns:
    ///     int: Number of returns
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .returns()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count returns: {}", e)))?;

        Ok(count as u32)
    }

    /// Mark an approved return as received.
    fn mark_received(&self, id: String) -> PyResult<Return> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let ret = commerce.returns().mark_received(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark return received: {}", e))
        })?;
        Ok(ret.into())
    }

    /// Complete a received return.
    fn complete(&self, id: String) -> PyResult<Return> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let ret = commerce
            .returns()
            .complete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to complete return: {}", e)))?;
        Ok(ret.into())
    }

    /// Cancel a return request.
    fn cancel(&self, id: String) -> PyResult<Return> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let ret = commerce
            .returns()
            .cancel(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to cancel return: {}", e)))?;
        Ok(ret.into())
    }

    /// Attach a carrier tracking number to a return.
    fn add_tracking(&self, id: String, tracking_number: String) -> PyResult<Return> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let ret = commerce.returns().add_tracking(uuid.into(), &tracking_number).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to add return tracking: {}", e))
        })?;
        Ok(ret.into())
    }

    /// List all returns associated with an order.
    fn list_for_order(&self, order_id: String) -> PyResult<Vec<Return>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let returns = commerce.returns().list_for_order(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list returns for order: {}", e))
        })?;
        Ok(returns.into_iter().map(Into::into).collect())
    }

    /// List all returns associated with a customer.
    fn list_for_customer(&self, customer_id: String) -> PyResult<Vec<Return>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let returns = commerce.returns().list_for_customer(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list returns for customer: {}", e))
        })?;
        Ok(returns.into_iter().map(Into::into).collect())
    }

    /// List all pending return requests awaiting approval.
    fn list_pending(&self) -> PyResult<Vec<Return>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let returns = commerce.returns().list_pending().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list pending returns: {}", e))
        })?;
        Ok(returns.into_iter().map(Into::into).collect())
    }

    /// Update a return request. `refund_amount` accepts an exact base-10 decimal string.
    #[pyo3(signature = (id, status=None, tracking_number=None, refund_amount=None, refund_method=None, notes=None, write_off_undispositioned=false))]
    fn update(
        &self,
        id: String,
        status: Option<String>,
        tracking_number: Option<String>,
        refund_amount: Option<String>,
        refund_method: Option<String>,
        notes: Option<String>,
        write_off_undispositioned: bool,
    ) -> PyResult<Return> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid return UUID"))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::ReturnStatus>().map_err(|_| {
                    unknown_variant(
                        "status",
                        s,
                        &[
                            "requested",
                            "approved",
                            "rejected",
                            "in_transit",
                            "received",
                            "inspecting",
                            "completed",
                            "cancelled",
                        ],
                    )
                })
            })
            .transpose()?;
        let ret = commerce
            .returns()
            .update(
                uuid.into(),
                stateset_core::UpdateReturn {
                    status: parsed_status,
                    tracking_number,
                    refund_amount: parse_decimal_arg(refund_amount.as_deref(), "refund_amount")?,
                    refund_method,
                    notes,
                    write_off_undispositioned,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update return: {}", e)))?;
        Ok(ret.into())
    }

    /// Set the physical disposition (restock, refurbish, scrap, return_to_vendor, quarantine) for a return item.
    #[pyo3(signature = (return_id, item_id, disposition, warehouse_id=None, bin_id=None, disposition_by=None, lot_id=None, serial_ids=None))]
    fn set_item_disposition(
        &self,
        return_id: String,
        item_id: String,
        disposition: String,
        warehouse_id: Option<i32>,
        bin_id: Option<i32>,
        disposition_by: Option<String>,
        lot_id: Option<String>,
        serial_ids: Option<Vec<String>>,
    ) -> PyResult<ReturnItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ret_uuid: uuid::Uuid =
            return_id.parse().map_err(|_| PyValueError::new_err("Invalid return UUID"))?;
        let item_uuid: uuid::Uuid =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid return item UUID"))?;
        let parsed_disp =
            disposition.parse::<stateset_core::ReturnDisposition>().map_err(|_| {
                unknown_variant(
                    "disposition",
                    &disposition,
                    &["restock", "refurbish", "scrap", "return_to_vendor", "quarantine"],
                )
            })?;
        let parsed_serials = match serial_ids {
            Some(ids) => parse_id_list(&ids, "serial_ids")?,
            None => Vec::new(),
        };
        let item = commerce
            .returns()
            .set_item_disposition(
                ret_uuid.into(),
                item_uuid,
                stateset_core::SetReturnDisposition {
                    disposition: parsed_disp,
                    warehouse_id,
                    bin_id,
                    disposition_by,
                    lot_id: parse_optional_uuid(lot_id.as_deref(), "lot_id")?,
                    serial_ids: parsed_serials,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to set return item disposition: {}", e))
            })?;
        Ok(item.into())
    }
}
