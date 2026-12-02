#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Lot/Batch Tracking Types
// ============================================================================

fn parse_lot_status_py(s: &str) -> PyResult<stateset_core::LotStatus> {
    let normalized = s.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    match normalized.as_str() {
        "active" => Ok(stateset_core::LotStatus::Active),
        "quarantine" | "quarantined" => Ok(stateset_core::LotStatus::Quarantine),
        "expired" => Ok(stateset_core::LotStatus::Expired),
        "consumed" => Ok(stateset_core::LotStatus::Consumed),
        "on_hold" | "onhold" => Ok(stateset_core::LotStatus::OnHold),
        "recalled" => Ok(stateset_core::LotStatus::Recalled),
        "scrapped" => Ok(stateset_core::LotStatus::Scrapped),
        _ => Err(unknown_variant(
            "status",
            s,
            &["active", "quarantine", "expired", "consumed", "on_hold", "recalled", "scrapped"],
        )),
    }
}

fn parse_certificate_type_py(s: &str) -> PyResult<stateset_core::CertificateType> {
    let trimmed = s.trim();
    trimmed
        .parse::<stateset_core::CertificateType>()
        .or_else(|_| trimmed.to_ascii_lowercase().replace(['-', ' '], "_").parse())
        .map_err(|_| PyValueError::new_err(format!("Invalid certificate_type: '{s}'")))
}

fn parse_optional_lot_json_py(
    value: Option<&str>,
    field: &str,
) -> PyResult<Option<serde_json::Value>> {
    value.map(|raw| parse_json_value(raw, field)).transpose()
}

#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateLotInput {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) lot_number: Option<String>,
    #[pyo3(get)]
    pub(crate) production_date: Option<String>,
    #[pyo3(get)]
    pub(crate) expiration_date: Option<String>,
    #[pyo3(get)]
    pub(crate) best_before_date: Option<String>,
    #[pyo3(get)]
    pub(crate) supplier_lot: Option<String>,
    #[pyo3(get)]
    pub(crate) supplier_id: Option<String>,
    #[pyo3(get)]
    pub(crate) work_order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) purchase_order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) cost_per_unit: Option<String>,
    #[pyo3(get)]
    pub(crate) attributes: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) initial_location_id: Option<i32>,
}

#[pymethods]
impl CreateLotInput {
    #[new]
    #[pyo3(signature = (
        sku,
        quantity,
        lot_number=None,
        production_date=None,
        expiration_date=None,
        best_before_date=None,
        supplier_lot=None,
        supplier_id=None,
        work_order_id=None,
        purchase_order_id=None,
        cost_per_unit=None,
        attributes=None,
        notes=None,
        initial_location_id=None,
    ))]
    fn new(
        sku: String,
        quantity: String,
        lot_number: Option<String>,
        production_date: Option<String>,
        expiration_date: Option<String>,
        best_before_date: Option<String>,
        supplier_lot: Option<String>,
        supplier_id: Option<String>,
        work_order_id: Option<String>,
        purchase_order_id: Option<String>,
        cost_per_unit: Option<String>,
        attributes: Option<String>,
        notes: Option<String>,
        initial_location_id: Option<i32>,
    ) -> Self {
        Self {
            sku,
            quantity,
            lot_number,
            production_date,
            expiration_date,
            best_before_date,
            supplier_lot,
            supplier_id,
            work_order_id,
            purchase_order_id,
            cost_per_unit,
            attributes,
            notes,
            initial_location_id,
        }
    }
}

fn create_lot_from_py(input: &CreateLotInput) -> PyResult<stateset_core::CreateLot> {
    Ok(stateset_core::CreateLot {
        lot_number: input.lot_number.clone(),
        sku: input.sku.clone(),
        quantity: parse_decimal_py(&input.quantity, "quantity")?,
        production_date: parse_optional_datetime(
            input.production_date.as_deref(),
            "production_date",
        )?,
        expiration_date: parse_optional_datetime(
            input.expiration_date.as_deref(),
            "expiration_date",
        )?,
        best_before_date: parse_optional_datetime(
            input.best_before_date.as_deref(),
            "best_before_date",
        )?,
        supplier_lot: input.supplier_lot.clone(),
        supplier_id: parse_optional_uuid(input.supplier_id.as_deref(), "supplier_id")?,
        work_order_id: parse_optional_uuid(input.work_order_id.as_deref(), "work_order_id")?,
        purchase_order_id: parse_optional_uuid(
            input.purchase_order_id.as_deref(),
            "purchase_order_id",
        )?,
        cost_per_unit: parse_decimal_arg(input.cost_per_unit.as_deref(), "cost_per_unit")?,
        attributes: parse_optional_lot_json_py(input.attributes.as_deref(), "attributes")?,
        notes: input.notes.clone(),
        initial_location_id: input.initial_location_id,
    })
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Lot {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) lot_number: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity_produced: f64,
    #[pyo3(get)]
    pub(crate) quantity_remaining: f64,
    #[pyo3(get)]
    pub(crate) quantity_reserved: f64,
    #[pyo3(get)]
    pub(crate) quantity_available: f64,
    #[pyo3(get)]
    pub(crate) quantity_remaining_exact: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) expiration_date: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl TryFrom<stateset_core::Lot> for Lot {
    type Error = PyErr;

    fn try_from(l: stateset_core::Lot) -> PyResult<Self> {
        let qty_avail = l.quantity_available();
        let quantity_remaining_exact = l.quantity_remaining.to_string();
        Ok(Self {
            id: l.id.to_string(),
            lot_number: l.lot_number,
            sku: l.sku,
            quantity_produced: to_f64_result(l.quantity_produced, "lot quantity produced")?,
            quantity_remaining: to_f64_result(l.quantity_remaining, "lot quantity remaining")?,
            quantity_reserved: to_f64_result(l.quantity_reserved, "lot quantity reserved")?,
            quantity_available: to_f64_result(qty_avail, "lot quantity available")?,
            quantity_remaining_exact,
            status: format!("{:?}", l.status),
            expiration_date: l.expiration_date.map(|d| d.to_rfc3339()),
            notes: l.notes,
            created_at: l.created_at.to_rfc3339(),
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LotTransaction {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) lot_id: String,
    #[pyo3(get)]
    pub(crate) transaction_type: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) reference_type: String,
    #[pyo3(get)]
    pub(crate) reference_id: String,
    #[pyo3(get)]
    pub(crate) from_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) to_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) reason: Option<String>,
    #[pyo3(get)]
    pub(crate) performed_by: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::LotTransaction> for LotTransaction {
    fn from(tx: stateset_core::LotTransaction) -> Self {
        Self {
            id: tx.id.to_string(),
            lot_id: tx.lot_id.to_string(),
            transaction_type: tx.transaction_type.to_string(),
            quantity: tx.quantity.to_string(),
            reference_type: tx.reference_type,
            reference_id: tx.reference_id.to_string(),
            from_location_id: tx.from_location_id,
            to_location_id: tx.to_location_id,
            reason: tx.reason,
            performed_by: tx.performed_by,
            created_at: tx.created_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LotCertificate {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) lot_id: String,
    #[pyo3(get)]
    pub(crate) certificate_type: String,
    #[pyo3(get)]
    pub(crate) certificate_number: Option<String>,
    #[pyo3(get)]
    pub(crate) document_url: Option<String>,
    #[pyo3(get)]
    pub(crate) issued_by: Option<String>,
    #[pyo3(get)]
    pub(crate) issued_at: Option<String>,
    #[pyo3(get)]
    pub(crate) expires_at: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::LotCertificate> for LotCertificate {
    fn from(c: stateset_core::LotCertificate) -> Self {
        Self {
            id: c.id.to_string(),
            lot_id: c.lot_id.to_string(),
            certificate_type: c.certificate_type.to_string(),
            certificate_number: c.certificate_number,
            document_url: c.document_url,
            issued_by: c.issued_by,
            issued_at: c.issued_at.map(|dt| dt.to_rfc3339()),
            expires_at: c.expires_at.map(|dt| dt.to_rfc3339()),
            notes: c.notes,
            created_at: c.created_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LotLocation {
    #[pyo3(get)]
    pub(crate) lot_id: String,
    #[pyo3(get)]
    pub(crate) location_id: i32,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::LotLocation> for LotLocation {
    fn from(l: stateset_core::LotLocation) -> Self {
        Self {
            lot_id: l.lot_id.to_string(),
            location_id: l.location_id,
            quantity: l.quantity.to_string(),
            updated_at: l.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LotGenealogyLink {
    #[pyo3(get)]
    pub(crate) child_lot_id: String,
    #[pyo3(get)]
    pub(crate) parent_lot_id: String,
    #[pyo3(get)]
    pub(crate) parent_lot_number: String,
    #[pyo3(get)]
    pub(crate) child_lot_number: String,
    #[pyo3(get)]
    pub(crate) relationship: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::LotGenealogyLink> for LotGenealogyLink {
    fn from(g: stateset_core::LotGenealogyLink) -> Self {
        Self {
            child_lot_id: g.child_lot_id.to_string(),
            parent_lot_id: g.parent_lot_id.to_string(),
            parent_lot_number: g.parent_lot_number,
            child_lot_number: g.child_lot_number,
            relationship: g.relationship.to_string(),
            quantity: g.quantity.to_string(),
            created_at: g.created_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TraceNode {
    #[pyo3(get)]
    pub(crate) node_type: String,
    #[pyo3(get)]
    pub(crate) node_id: String,
    #[pyo3(get)]
    pub(crate) reference_number: Option<String>,
    #[pyo3(get)]
    pub(crate) lot_number: Option<String>,
    #[pyo3(get)]
    pub(crate) serial_number: Option<String>,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) timestamp: String,
    #[pyo3(get)]
    pub(crate) entity_name: Option<String>,
}

impl From<stateset_core::TraceNode> for TraceNode {
    fn from(n: stateset_core::TraceNode) -> Self {
        Self {
            node_type: n.node_type.to_string(),
            node_id: n.node_id.to_string(),
            reference_number: n.reference_number,
            lot_number: n.lot_number,
            serial_number: n.serial_number,
            quantity: n.quantity.to_string(),
            timestamp: n.timestamp.to_rfc3339(),
            entity_name: n.entity_name,
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TraceabilityResult {
    #[pyo3(get)]
    pub(crate) lot: Lot,
    #[pyo3(get)]
    pub(crate) upstream: Vec<TraceNode>,
    #[pyo3(get)]
    pub(crate) downstream: Vec<TraceNode>,
}

impl TryFrom<stateset_core::TraceabilityResult> for TraceabilityResult {
    type Error = PyErr;

    fn try_from(r: stateset_core::TraceabilityResult) -> PyResult<Self> {
        Ok(Self {
            lot: convert_output(r.lot)?,
            upstream: r.upstream.into_iter().map(Into::into).collect(),
            downstream: r.downstream.into_iter().map(Into::into).collect(),
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LotBatchError {
    #[pyo3(get)]
    pub(crate) index: u32,
    #[pyo3(get)]
    pub(crate) id: Option<String>,
    #[pyo3(get)]
    pub(crate) error: String,
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LotBatchResult {
    #[pyo3(get)]
    pub(crate) succeeded: Vec<Lot>,
    #[pyo3(get)]
    pub(crate) failed: Vec<LotBatchError>,
    #[pyo3(get)]
    pub(crate) total_attempted: u32,
    #[pyo3(get)]
    pub(crate) success_count: u32,
    #[pyo3(get)]
    pub(crate) failure_count: u32,
}

// ============================================================================
// Lots API
// ============================================================================

#[pyclass]
pub struct LotsApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl LotsApi {
    #[pyo3(signature = (sku, lot_number, quantity, expiration_date=None, initial_location_id=None))]
    fn create_lot(
        &self,
        sku: String,
        lot_number: String,
        quantity: f64,
        expiration_date: Option<String>,
        initial_location_id: Option<i32>,
    ) -> PyResult<Lot> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let exp = parse_optional_datetime(expiration_date.as_deref(), "expiration_date")?;
        let lot = commerce
            .lots()
            .create(stateset_core::CreateLot {
                sku,
                lot_number: Some(lot_number),
                quantity: decimal_from_f64(quantity, "quantity")?,
                expiration_date: exp,
                initial_location_id,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(lot)
    }

    fn get_lot(&self, id: String) -> PyResult<Option<Lot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let lot = commerce.lots().get(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(lot)
    }

    fn list_lots(&self) -> PyResult<Vec<Lot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let lots = commerce
            .lots()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(lots)
    }

    fn get_lots_by_sku(&self, sku: String) -> PyResult<Vec<Lot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let lots = commerce
            .lots()
            .get_available_lots_for_sku(&sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(lots)
    }

    fn quarantine_lot(&self, id: String, reason: String) -> PyResult<Lot> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let lot = commerce
            .lots()
            .quarantine(uuid, &reason)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(lot)
    }

    fn get_expiring_lots(&self, days_ahead: i32) -> PyResult<Vec<Lot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let lots = commerce
            .lots()
            .get_expiring_lots(days_ahead)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(lots)
    }

    /// Get a lot by its lot number.
    fn get_by_number(&self, lot_number: String) -> PyResult<Option<Lot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let lot = commerce
            .lots()
            .get_by_number(&lot_number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(lot)
    }

    /// Release a lot from quarantine.
    fn release_quarantine(&self, id: String) -> PyResult<Lot> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let lot = commerce
            .lots()
            .release_quarantine(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(lot)
    }

    /// List all expired lots.
    fn get_expired_lots(&self) -> PyResult<Vec<Lot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let lots = commerce
            .lots()
            .get_expired_lots()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(lots)
    }

    /// List active lots for a SKU.
    fn get_active_lots(&self, sku: String) -> PyResult<Vec<Lot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let lots = commerce
            .lots()
            .get_active_lots(&sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(lots)
    }

    /// List quarantined lots.
    fn get_quarantined(&self) -> PyResult<Vec<Lot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let lots = commerce
            .lots()
            .get_quarantined()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(lots)
    }

    /// Count lots matching optional filters.
    #[pyo3(signature = (sku=None, status=None))]
    fn count(&self, sku: Option<String>, status: Option<String>) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status.as_deref().map(parse_lot_status_py).transpose()?;
        let count = commerce
            .lots()
            .count(stateset_core::LotFilter { sku, status: parsed_status, ..Default::default() })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(count as u32)
    }

    /// Update a lot.
    #[pyo3(signature = (id, status=None, expiration_date=None, best_before_date=None, cost_per_unit=None, attributes=None, notes=None))]
    fn update(
        &self,
        id: String,
        status: Option<String>,
        expiration_date: Option<String>,
        best_before_date: Option<String>,
        cost_per_unit: Option<String>,
        attributes: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Lot> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "lot_id")?;
        let lot = commerce
            .lots()
            .update(
                uuid,
                stateset_core::UpdateLot {
                    status: status.as_deref().map(parse_lot_status_py).transpose()?,
                    expiration_date: parse_optional_datetime(
                        expiration_date.as_deref(),
                        "expiration_date",
                    )?,
                    best_before_date: parse_optional_datetime(
                        best_before_date.as_deref(),
                        "best_before_date",
                    )?,
                    cost_per_unit: parse_decimal_arg(cost_per_unit.as_deref(), "cost_per_unit")?,
                    attributes: parse_optional_lot_json_py(attributes.as_deref(), "attributes")?,
                    notes,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(lot)
    }

    /// Delete a lot.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "lot_id")?;
        commerce.lots().delete(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Adjust lot quantity by a signed exact decimal string.
    #[pyo3(signature = (lot_id, quantity_change, reason, reference_type=None, reference_id=None, location_id=None, performed_by=None))]
    fn adjust(
        &self,
        lot_id: String,
        quantity_change: String,
        reason: String,
        reference_type: Option<String>,
        reference_id: Option<String>,
        location_id: Option<i32>,
        performed_by: Option<String>,
    ) -> PyResult<LotTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let tx = commerce
            .lots()
            .adjust(stateset_core::AdjustLot {
                lot_id: parse_uuid_str(&lot_id, "lot_id")?,
                quantity_change: parse_decimal_py(&quantity_change, "quantity_change")?,
                reason,
                reference_type,
                reference_id: parse_optional_uuid(reference_id.as_deref(), "reference_id")?,
                location_id,
                performed_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(tx.into())
    }

    /// Consume quantity from a lot.
    #[pyo3(signature = (lot_id, quantity, reference_type, reference_id, location_id=None, performed_by=None))]
    fn consume(
        &self,
        lot_id: String,
        quantity: String,
        reference_type: String,
        reference_id: String,
        location_id: Option<i32>,
        performed_by: Option<String>,
    ) -> PyResult<LotTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let tx = commerce
            .lots()
            .consume(stateset_core::ConsumeLot {
                lot_id: parse_uuid_str(&lot_id, "lot_id")?,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                reference_type,
                reference_id: parse_uuid_str(&reference_id, "reference_id")?,
                location_id,
                performed_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(tx.into())
    }

    /// Reserve quantity from a lot; returns reservation UUID string.
    #[pyo3(signature = (lot_id, quantity, reference_type, reference_id, expires_in_seconds=None))]
    fn reserve(
        &self,
        lot_id: String,
        quantity: String,
        reference_type: String,
        reference_id: String,
        expires_in_seconds: Option<i64>,
    ) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let id = commerce
            .lots()
            .reserve(stateset_core::ReserveLot {
                lot_id: parse_uuid_str(&lot_id, "lot_id")?,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                reference_type,
                reference_id: parse_uuid_str(&reference_id, "reference_id")?,
                expires_in_seconds,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(id.to_string())
    }

    /// Release a lot reservation.
    fn release_reservation(&self, reservation_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&reservation_id, "reservation_id")?;
        commerce
            .lots()
            .release_reservation(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Confirm (consume) a lot reservation.
    fn confirm_reservation(&self, reservation_id: String) -> PyResult<LotTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&reservation_id, "reservation_id")?;
        let tx = commerce
            .lots()
            .confirm_reservation(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(tx.into())
    }

    /// Transfer lot quantity between warehouse locations.
    #[pyo3(signature = (lot_id, quantity, from_location_id, to_location_id, reason=None, performed_by=None))]
    fn transfer(
        &self,
        lot_id: String,
        quantity: String,
        from_location_id: i32,
        to_location_id: i32,
        reason: Option<String>,
        performed_by: Option<String>,
    ) -> PyResult<LotTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let tx = commerce
            .lots()
            .transfer(stateset_core::TransferLot {
                lot_id: parse_uuid_str(&lot_id, "lot_id")?,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                from_location_id,
                to_location_id,
                reason,
                performed_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(tx.into())
    }

    /// Split a lot into a new child lot.
    #[pyo3(signature = (lot_id, quantity, new_lot_number=None, reason=None))]
    fn split(
        &self,
        lot_id: String,
        quantity: String,
        new_lot_number: Option<String>,
        reason: Option<String>,
    ) -> PyResult<Lot> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let lot = commerce
            .lots()
            .split(stateset_core::SplitLot {
                lot_id: parse_uuid_str(&lot_id, "lot_id")?,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                new_lot_number,
                reason,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(lot)
    }

    /// Merge multiple source lots into a new target lot.
    #[pyo3(signature = (source_lot_ids, target_lot_number=None, reason=None))]
    fn merge(
        &self,
        source_lot_ids: Vec<String>,
        target_lot_number: Option<String>,
        reason: Option<String>,
    ) -> PyResult<Lot> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ids = parse_id_list(&source_lot_ids, "source_lot_ids")?;
        let lot = commerce
            .lots()
            .merge(stateset_core::MergeLots { source_lot_ids: ids, target_lot_number, reason })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(lot)
    }

    /// Add a certificate (COA, COC, MSDS, etc.) to a lot.
    #[pyo3(signature = (lot_id, certificate_type, certificate_number=None, document_url=None, issued_by=None, issued_at=None, expires_at=None, notes=None))]
    fn add_certificate(
        &self,
        lot_id: String,
        certificate_type: String,
        certificate_number: Option<String>,
        document_url: Option<String>,
        issued_by: Option<String>,
        issued_at: Option<String>,
        expires_at: Option<String>,
        notes: Option<String>,
    ) -> PyResult<LotCertificate> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cert = commerce
            .lots()
            .add_certificate(stateset_core::AddLotCertificate {
                lot_id: parse_uuid_str(&lot_id, "lot_id")?,
                certificate_type: parse_certificate_type_py(&certificate_type)?,
                certificate_number,
                document_url,
                issued_by,
                issued_at: parse_optional_datetime(issued_at.as_deref(), "issued_at")?,
                expires_at: parse_optional_datetime(expires_at.as_deref(), "expires_at")?,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(cert.into())
    }

    /// Get certificates for a lot.
    fn get_certificates(&self, lot_id: String) -> PyResult<Vec<LotCertificate>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let certs = commerce
            .lots()
            .get_certificates(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(certs.into_iter().map(Into::into).collect())
    }

    /// Delete a lot certificate.
    fn delete_certificate(&self, certificate_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&certificate_id, "certificate_id")?;
        commerce.lots().delete_certificate(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Get warehouse locations holding stock of a lot.
    fn get_locations(&self, lot_id: String) -> PyResult<Vec<LotLocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let locs = commerce
            .lots()
            .get_locations(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(locs.into_iter().map(Into::into).collect())
    }

    /// Get quantity of a lot at a specific warehouse location (exact decimal string).
    fn get_quantity_at_location(
        &self,
        lot_id: String,
        location_id: i32,
    ) -> PyResult<Option<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let qty = commerce
            .lots()
            .get_quantity_at_location(uuid, location_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(qty.map(|d| d.to_string()))
    }

    /// Get parent lots in genealogy.
    fn get_parents(&self, lot_id: String) -> PyResult<Vec<LotGenealogyLink>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let links = commerce
            .lots()
            .get_parents(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(links.into_iter().map(Into::into).collect())
    }

    /// Get child lots in genealogy.
    fn get_children(&self, lot_id: String) -> PyResult<Vec<LotGenealogyLink>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let links = commerce
            .lots()
            .get_children(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(links.into_iter().map(Into::into).collect())
    }

    /// Get transactions for a lot.
    #[pyo3(signature = (lot_id, limit=100))]
    fn get_transactions(&self, lot_id: String, limit: u32) -> PyResult<Vec<LotTransaction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let txs = commerce
            .lots()
            .get_transactions(uuid, limit)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    /// Trace full upstream and downstream genealogy of a lot.
    fn trace(&self, lot_id: String) -> PyResult<TraceabilityResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let res =
            commerce.lots().trace(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(res)
    }

    /// Expire all past-expiration lots; returns count expired.
    fn expire_lots(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count =
            commerce.lots().expire_lots().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Release expired lot reservations as of an optional RFC 3339 timestamp (defaults to now).
    #[pyo3(signature = (now=None))]
    fn release_expired_reservations(&self, now: Option<String>) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ts = parse_optional_datetime(now.as_deref(), "now")?.unwrap_or_else(chrono::Utc::now);
        let count = commerce
            .lots()
            .release_expired_reservations(ts)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Create multiple lots in a batch.
    fn create_batch(&self, inputs: Vec<CreateLotInput>) -> PyResult<LotBatchResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let core_inputs = inputs.iter().map(create_lot_from_py).collect::<PyResult<Vec<_>>>()?;
        let res = commerce
            .lots()
            .create_batch(core_inputs)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(LotBatchResult {
            succeeded: convert_outputs(res.succeeded)?,
            failed: res
                .failed
                .into_iter()
                .map(|err| LotBatchError {
                    index: u32::try_from(err.index).unwrap_or(u32::MAX),
                    id: err.id,
                    error: err.error,
                })
                .collect(),
            total_attempted: u32::try_from(res.total_attempted).unwrap_or(u32::MAX),
            success_count: u32::try_from(res.success_count).unwrap_or(u32::MAX),
            failure_count: u32::try_from(res.failure_count).unwrap_or(u32::MAX),
        })
    }

    /// Get multiple lots by IDs.
    fn get_batch(&self, ids: Vec<String>) -> PyResult<Vec<Lot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuids = parse_id_list(&ids, "ids")?;
        let lots =
            commerce.lots().get_batch(uuids).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(lots)
    }
}
