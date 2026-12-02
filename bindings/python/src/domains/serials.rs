#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Serial Number Types
// ============================================================================

fn parse_serial_status_py(s: &str) -> PyResult<stateset_core::SerialStatus> {
    let normalized = s.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    match normalized.as_str() {
        "in_production" | "inproduction" => Ok(stateset_core::SerialStatus::InProduction),
        "available" => Ok(stateset_core::SerialStatus::Available),
        "reserved" => Ok(stateset_core::SerialStatus::Reserved),
        "shipped" => Ok(stateset_core::SerialStatus::Shipped),
        "sold" => Ok(stateset_core::SerialStatus::Sold),
        "returned" => Ok(stateset_core::SerialStatus::Returned),
        "in_service" | "inservice" => Ok(stateset_core::SerialStatus::InService),
        "in_warranty" | "inwarranty" => Ok(stateset_core::SerialStatus::InWarranty),
        "quarantine" | "quarantined" => Ok(stateset_core::SerialStatus::Quarantined),
        "scrapped" => Ok(stateset_core::SerialStatus::Scrapped),
        "recalled" => Ok(stateset_core::SerialStatus::Recalled),
        "lost" => Ok(stateset_core::SerialStatus::Lost),
        "transferred" => Ok(stateset_core::SerialStatus::Transferred),
        _ => Err(unknown_variant(
            "status",
            s,
            &[
                "in_production",
                "available",
                "reserved",
                "shipped",
                "sold",
                "returned",
                "in_service",
                "in_warranty",
                "quarantine",
                "quarantined",
                "scrapped",
                "recalled",
                "lost",
                "transferred",
            ],
        )),
    }
}

fn parse_serial_event_type_py(s: &str) -> PyResult<stateset_core::SerialEventType> {
    let trimmed = s.trim();
    trimmed
        .parse::<stateset_core::SerialEventType>()
        .or_else(|_| trimmed.to_ascii_lowercase().replace(['-', ' '], "_").parse())
        .map_err(|_| PyValueError::new_err(format!("Invalid serial event_type: '{s}'")))
}

fn parse_optional_serial_json_py(
    value: Option<&str>,
    field: &str,
) -> PyResult<Option<serde_json::Value>> {
    value.map(|raw| parse_json_value(raw, field)).transpose()
}

#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateSerialInput {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) serial: Option<String>,
    #[pyo3(get)]
    pub(crate) lot_id: Option<String>,
    #[pyo3(get)]
    pub(crate) lot_number: Option<String>,
    #[pyo3(get)]
    pub(crate) location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) manufactured_at: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) attributes: Option<String>,
}

#[pymethods]
impl CreateSerialInput {
    #[new]
    #[pyo3(signature = (sku, serial=None, lot_id=None, lot_number=None, location_id=None, manufactured_at=None, notes=None, attributes=None))]
    fn new(
        sku: String,
        serial: Option<String>,
        lot_id: Option<String>,
        lot_number: Option<String>,
        location_id: Option<i32>,
        manufactured_at: Option<String>,
        notes: Option<String>,
        attributes: Option<String>,
    ) -> Self {
        Self { sku, serial, lot_id, lot_number, location_id, manufactured_at, notes, attributes }
    }
}

fn create_serial_from_py(input: &CreateSerialInput) -> PyResult<stateset_core::CreateSerialNumber> {
    Ok(stateset_core::CreateSerialNumber {
        serial: input.serial.clone(),
        sku: input.sku.clone(),
        lot_id: parse_optional_uuid(input.lot_id.as_deref(), "lot_id")?,
        lot_number: input.lot_number.clone(),
        location_id: input.location_id,
        manufactured_at: parse_optional_datetime(
            input.manufactured_at.as_deref(),
            "manufactured_at",
        )?,
        notes: input.notes.clone(),
        attributes: parse_optional_serial_json_py(input.attributes.as_deref(), "attributes")?,
    })
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SerialNumber {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) serial: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) lot_id: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) owner_id: Option<String>,
    #[pyo3(get)]
    pub(crate) location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) warranty_id: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::SerialNumber> for SerialNumber {
    fn from(s: stateset_core::SerialNumber) -> Self {
        Self {
            id: s.id.to_string(),
            serial: s.serial,
            sku: s.sku,
            lot_id: s.lot_id.map(|id| id.to_string()),
            status: format!("{:?}", s.status),
            owner_id: s.current_owner_id.map(|id| id.to_string()),
            location_id: s.current_location_id,
            warranty_id: s.warranty_id.map(|id| id.to_string()),
            notes: s.notes,
            created_at: s.created_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SerialHistory {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) serial_id: String,
    #[pyo3(get)]
    pub(crate) event_type: String,
    #[pyo3(get)]
    pub(crate) reference_type: Option<String>,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) from_status: String,
    #[pyo3(get)]
    pub(crate) to_status: String,
    #[pyo3(get)]
    pub(crate) from_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) to_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) from_owner_id: Option<String>,
    #[pyo3(get)]
    pub(crate) to_owner_id: Option<String>,
    #[pyo3(get)]
    pub(crate) performed_by: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::SerialHistory> for SerialHistory {
    fn from(h: stateset_core::SerialHistory) -> Self {
        Self {
            id: h.id.to_string(),
            serial_id: h.serial_id.to_string(),
            event_type: h.event_type.to_string(),
            reference_type: h.reference_type,
            reference_id: h.reference_id.map(|id| id.to_string()),
            from_status: format!("{:?}", h.from_status),
            to_status: format!("{:?}", h.to_status),
            from_location_id: h.from_location_id,
            to_location_id: h.to_location_id,
            from_owner_id: h.from_owner_id.map(|id| id.to_string()),
            to_owner_id: h.to_owner_id.map(|id| id.to_string()),
            performed_by: h.performed_by,
            notes: h.notes,
            created_at: h.created_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SerialReservation {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) serial_id: String,
    #[pyo3(get)]
    pub(crate) reference_type: String,
    #[pyo3(get)]
    pub(crate) reference_id: String,
    #[pyo3(get)]
    pub(crate) reserved_by: Option<String>,
    #[pyo3(get)]
    pub(crate) reserved_at: String,
    #[pyo3(get)]
    pub(crate) expires_at: Option<String>,
    #[pyo3(get)]
    pub(crate) confirmed_at: Option<String>,
    #[pyo3(get)]
    pub(crate) released_at: Option<String>,
}

impl From<stateset_core::SerialReservation> for SerialReservation {
    fn from(r: stateset_core::SerialReservation) -> Self {
        Self {
            id: r.id.to_string(),
            serial_id: r.serial_id.to_string(),
            reference_type: r.reference_type,
            reference_id: r.reference_id.to_string(),
            reserved_by: r.reserved_by,
            reserved_at: r.reserved_at.to_rfc3339(),
            expires_at: r.expires_at.map(|dt| dt.to_rfc3339()),
            confirmed_at: r.confirmed_at.map(|dt| dt.to_rfc3339()),
            released_at: r.released_at.map(|dt| dt.to_rfc3339()),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WarrantyLookupStatus {
    #[pyo3(get)]
    pub(crate) warranty_id: String,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    #[pyo3(get)]
    pub(crate) expires_at: Option<String>,
    #[pyo3(get)]
    pub(crate) coverage_type: Option<String>,
}

impl From<stateset_core::WarrantyLookupStatus> for WarrantyLookupStatus {
    fn from(w: stateset_core::WarrantyLookupStatus) -> Self {
        Self {
            warranty_id: w.warranty_id.to_string(),
            is_active: w.is_active,
            expires_at: w.expires_at.map(|dt| dt.to_rfc3339()),
            coverage_type: w.coverage_type,
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SerialLookupResult {
    #[pyo3(get)]
    pub(crate) serial: SerialNumber,
    #[pyo3(get)]
    pub(crate) product_name: Option<String>,
    #[pyo3(get)]
    pub(crate) lot: Option<Lot>,
    #[pyo3(get)]
    pub(crate) warranty_status: Option<WarrantyLookupStatus>,
    #[pyo3(get)]
    pub(crate) recent_history: Vec<SerialHistory>,
}

impl TryFrom<stateset_core::SerialLookupResult> for SerialLookupResult {
    type Error = PyErr;

    fn try_from(r: stateset_core::SerialLookupResult) -> PyResult<Self> {
        Ok(Self {
            serial: r.serial.into(),
            product_name: r.product_name,
            lot: convert_optional_output(r.lot)?,
            warranty_status: r.warranty_status.map(Into::into),
            recent_history: r.recent_history.into_iter().map(Into::into).collect(),
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SerialValidation {
    #[pyo3(get)]
    pub(crate) is_valid: bool,
    #[pyo3(get)]
    pub(crate) serial_id: Option<String>,
    #[pyo3(get)]
    pub(crate) status: Option<String>,
    #[pyo3(get)]
    pub(crate) sku: Option<String>,
    #[pyo3(get)]
    pub(crate) error_message: Option<String>,
}

impl From<stateset_core::SerialValidation> for SerialValidation {
    fn from(v: stateset_core::SerialValidation) -> Self {
        Self {
            is_valid: v.is_valid,
            serial_id: v.serial_id.map(|id| id.to_string()),
            status: v.status.map(|s| format!("{:?}", s)),
            sku: v.sku,
            error_message: v.error_message,
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SerialBatchError {
    #[pyo3(get)]
    pub(crate) index: u32,
    #[pyo3(get)]
    pub(crate) id: Option<String>,
    #[pyo3(get)]
    pub(crate) error: String,
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SerialBatchResult {
    #[pyo3(get)]
    pub(crate) succeeded: Vec<SerialNumber>,
    #[pyo3(get)]
    pub(crate) failed: Vec<SerialBatchError>,
    #[pyo3(get)]
    pub(crate) total_attempted: u32,
    #[pyo3(get)]
    pub(crate) success_count: u32,
    #[pyo3(get)]
    pub(crate) failure_count: u32,
}

// ============================================================================
// Serials API
// ============================================================================

#[pyclass]
pub struct SerialsApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl SerialsApi {
    #[pyo3(signature = (sku, serial=None, lot_id=None, lot_number=None, location_id=None, manufactured_at=None, notes=None, attributes=None))]
    fn create(
        &self,
        sku: String,
        serial: Option<String>,
        lot_id: Option<String>,
        lot_number: Option<String>,
        location_id: Option<i32>,
        manufactured_at: Option<String>,
        notes: Option<String>,
        attributes: Option<String>,
    ) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let s = commerce
            .serials()
            .create(stateset_core::CreateSerialNumber {
                sku,
                serial,
                lot_id: parse_optional_uuid(lot_id.as_deref(), "lot_id")?,
                lot_number,
                location_id,
                manufactured_at: parse_optional_datetime(
                    manufactured_at.as_deref(),
                    "manufactured_at",
                )?,
                notes,
                attributes: parse_optional_serial_json_py(attributes.as_deref(), "attributes")?,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(s.into())
    }

    /// Create serial numbers in bulk for a SKU.
    #[pyo3(signature = (sku, quantity, prefix=None, lot_id=None, lot_number=None, location_id=None, manufactured_at=None))]
    fn create_bulk(
        &self,
        sku: String,
        quantity: i32,
        prefix: Option<String>,
        lot_id: Option<String>,
        lot_number: Option<String>,
        location_id: Option<i32>,
        manufactured_at: Option<String>,
    ) -> PyResult<Vec<SerialNumber>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let serials = commerce
            .serials()
            .create_bulk(stateset_core::CreateSerialNumbersBulk {
                sku,
                quantity,
                prefix,
                lot_id: parse_optional_uuid(lot_id.as_deref(), "lot_id")?,
                lot_number,
                location_id,
                manufactured_at: parse_optional_datetime(
                    manufactured_at.as_deref(),
                    "manufactured_at",
                )?,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serials.into_iter().map(Into::into).collect())
    }

    fn get_by_serial(&self, serial: String) -> PyResult<Option<SerialNumber>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let s = commerce
            .serials()
            .get_by_serial(&serial)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(s.map(|s| s.into()))
    }

    fn list(&self) -> PyResult<Vec<SerialNumber>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let serials = commerce
            .serials()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serials.into_iter().map(|s| s.into()).collect())
    }

    /// Update a serial number.
    #[pyo3(signature = (id, status=None, location_id=None, lot_id=None, warranty_id=None, notes=None, attributes=None))]
    fn update(
        &self,
        id: String,
        status: Option<String>,
        location_id: Option<i32>,
        lot_id: Option<String>,
        warranty_id: Option<String>,
        notes: Option<String>,
        attributes: Option<String>,
    ) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let serial = commerce
            .serials()
            .update(
                uuid,
                stateset_core::UpdateSerialNumber {
                    status: status.as_deref().map(parse_serial_status_py).transpose()?,
                    location_id,
                    lot_id: parse_optional_uuid(lot_id.as_deref(), "lot_id")?,
                    warranty_id: parse_optional_uuid(warranty_id.as_deref(), "warranty_id")?,
                    notes,
                    attributes: parse_optional_serial_json_py(attributes.as_deref(), "attributes")?,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Delete a serial number.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        commerce.serials().delete(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    #[pyo3(signature = (id, status, reference_type=None, reference_id=None, location_id=None, owner_id=None, owner_type=None, performed_by=None, notes=None))]
    fn change_status(
        &self,
        id: String,
        status: String,
        reference_type: Option<String>,
        reference_id: Option<String>,
        location_id: Option<i32>,
        owner_id: Option<String>,
        owner_type: Option<String>,
        performed_by: Option<String>,
        notes: Option<String>,
    ) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let serial_status = parse_serial_status_py(&status)?;
        let serial = commerce
            .serials()
            .change_status(stateset_core::ChangeSerialStatus {
                serial_id: uuid,
                new_status: serial_status,
                reference_type,
                reference_id: parse_optional_uuid(reference_id.as_deref(), "reference_id")?,
                location_id,
                owner_id: parse_optional_uuid(owner_id.as_deref(), "owner_id")?,
                owner_type,
                performed_by,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Get a serial number by ID.
    fn get(&self, id: String) -> PyResult<Option<SerialNumber>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let serial =
            commerce.serials().get(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.map(Into::into))
    }

    /// Mark a serial number as sold to a customer.
    #[pyo3(signature = (id, customer_id, order_id=None))]
    fn mark_sold(
        &self,
        id: String,
        customer_id: String,
        order_id: Option<String>,
    ) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let cust_uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let ord_uuid = parse_optional_uuid(order_id.as_deref(), "order_id")?;
        let serial = commerce
            .serials()
            .mark_sold(uuid, cust_uuid, ord_uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Mark a serial number as shipped.
    fn mark_shipped(&self, id: String, shipment_id: String) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let ship_uuid = parse_uuid_str(&shipment_id, "shipment_id")?;
        let serial = commerce
            .serials()
            .mark_shipped(uuid, ship_uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Mark a serial number as returned.
    fn mark_returned(&self, id: String, return_id: String) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let ret_uuid = parse_uuid_str(&return_id, "return_id")?;
        let serial = commerce
            .serials()
            .mark_returned(uuid, ret_uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Activate a serial number.
    fn activate(&self, id: String) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let serial = commerce
            .serials()
            .activate(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Quarantine a serial number with a reason.
    fn quarantine(&self, id: String, reason: String) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let serial = commerce
            .serials()
            .quarantine(uuid, &reason)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Release a serial number from quarantine.
    fn release_quarantine(&self, id: String) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let serial = commerce
            .serials()
            .release_quarantine(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Quarantine all serials belonging to a lot; returns count quarantined.
    fn quarantine_for_lot(&self, lot_id: String, reason: String) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let count = commerce
            .serials()
            .quarantine_for_lot(uuid, &reason)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Release quarantine on all serials belonging to a lot; returns count released.
    fn release_quarantine_for_lot(&self, lot_id: String) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let count = commerce
            .serials()
            .release_quarantine_for_lot(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Scrap a serial number with a reason.
    fn scrap(&self, id: String, reason: String) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let serial = commerce
            .serials()
            .scrap(uuid, &reason)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Reserve a serial number.
    #[pyo3(signature = (serial_id, reference_type, reference_id, reserved_by=None, expires_in_seconds=None))]
    fn reserve(
        &self,
        serial_id: String,
        reference_type: String,
        reference_id: String,
        reserved_by: Option<String>,
        expires_in_seconds: Option<i64>,
    ) -> PyResult<SerialReservation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let res = commerce
            .serials()
            .reserve(stateset_core::ReserveSerialNumber {
                serial_id: parse_uuid_str(&serial_id, "serial_id")?,
                reference_type,
                reference_id: parse_uuid_str(&reference_id, "reference_id")?,
                reserved_by,
                expires_in_seconds,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(res.into())
    }

    /// Release a serial reservation.
    fn release_reservation(&self, reservation_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&reservation_id, "reservation_id")?;
        commerce
            .serials()
            .release_reservation(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Confirm a serial reservation.
    fn confirm_reservation(&self, reservation_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&reservation_id, "reservation_id")?;
        commerce
            .serials()
            .confirm_reservation(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Get a serial reservation by ID.
    fn get_reservation(&self, reservation_id: String) -> PyResult<Option<SerialReservation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&reservation_id, "reservation_id")?;
        let res = commerce
            .serials()
            .get_reservation(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(res.map(Into::into))
    }

    /// Release expired serial reservations as of an optional RFC 3339 timestamp (defaults to now).
    #[pyo3(signature = (now=None))]
    fn release_expired_reservations(&self, now: Option<String>) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ts = parse_optional_datetime(now.as_deref(), "now")?.unwrap_or_else(chrono::Utc::now);
        let count = commerce
            .serials()
            .release_expired_reservations(ts)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Move a serial number to another warehouse location.
    #[pyo3(signature = (serial_id, to_location_id, performed_by=None, notes=None))]
    fn move_serial(
        &self,
        serial_id: String,
        to_location_id: i32,
        performed_by: Option<String>,
        notes: Option<String>,
    ) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let serial = commerce
            .serials()
            .move_serial(stateset_core::MoveSerial {
                serial_id: parse_uuid_str(&serial_id, "serial_id")?,
                to_location_id,
                performed_by,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Transfer ownership of a serial number.
    #[pyo3(signature = (serial_id, new_owner_id, new_owner_type, reference_type=None, reference_id=None, notes=None))]
    fn transfer_ownership(
        &self,
        serial_id: String,
        new_owner_id: String,
        new_owner_type: String,
        reference_type: Option<String>,
        reference_id: Option<String>,
        notes: Option<String>,
    ) -> PyResult<SerialNumber> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let serial = commerce
            .serials()
            .transfer_ownership(stateset_core::TransferSerialOwnership {
                serial_id: parse_uuid_str(&serial_id, "serial_id")?,
                new_owner_id: parse_uuid_str(&new_owner_id, "new_owner_id")?,
                new_owner_type,
                reference_type,
                reference_id: parse_optional_uuid(reference_id.as_deref(), "reference_id")?,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serial.into())
    }

    /// Get lifecycle history for a serial number.
    #[pyo3(signature = (serial_id, event_type=None, reference_type=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn get_history(
        &self,
        serial_id: String,
        event_type: Option<String>,
        reference_type: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<SerialHistory>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&serial_id, "serial_id")?;
        let filter = stateset_core::SerialHistoryFilter {
            serial_id: Some(uuid),
            event_type: event_type.as_deref().map(parse_serial_event_type_py).transpose()?,
            reference_type,
            from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
            to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
            limit,
            offset,
        };
        let history = commerce
            .serials()
            .get_history(uuid, filter)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(history.into_iter().map(Into::into).collect())
    }

    /// Look up rich details (serial, lot, warranty, history) by serial string.
    fn lookup(&self, serial: String) -> PyResult<Option<SerialLookupResult>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let res = commerce
            .serials()
            .lookup(&serial)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(res)
    }

    /// Validate a serial number string.
    fn validate(&self, serial: String) -> PyResult<SerialValidation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let res = commerce
            .serials()
            .validate(&serial)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(res.into())
    }

    /// List serials belonging to a lot.
    fn get_for_lot(&self, lot_id: String) -> PyResult<Vec<SerialNumber>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let serials = commerce
            .serials()
            .get_for_lot(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serials.into_iter().map(Into::into).collect())
    }

    /// List serials owned by a customer.
    fn get_for_customer(&self, customer_id: String) -> PyResult<Vec<SerialNumber>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&customer_id, "customer_id")?;
        let serials = commerce
            .serials()
            .get_for_customer(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serials.into_iter().map(Into::into).collect())
    }

    /// Create multiple serials in a batch.
    fn create_batch(&self, inputs: Vec<CreateSerialInput>) -> PyResult<SerialBatchResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let core_inputs = inputs.iter().map(create_serial_from_py).collect::<PyResult<Vec<_>>>()?;
        let res = commerce
            .serials()
            .create_batch(core_inputs)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(SerialBatchResult {
            succeeded: res.succeeded.into_iter().map(Into::into).collect(),
            failed: res
                .failed
                .into_iter()
                .map(|err| SerialBatchError {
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

    /// Get multiple serials by IDs.
    fn get_batch(&self, ids: Vec<String>) -> PyResult<Vec<SerialNumber>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuids = parse_id_list(&ids, "ids")?;
        let serials = commerce
            .serials()
            .get_batch(uuids)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serials.into_iter().map(Into::into).collect())
    }

    /// Get multiple serials by serial number strings.
    fn get_batch_by_serial(&self, serials: Vec<String>) -> PyResult<Vec<SerialNumber>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let found = commerce
            .serials()
            .get_batch_by_serial(serials)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(found.into_iter().map(Into::into).collect())
    }

    /// Get available serial numbers for a SKU.
    #[pyo3(signature = (sku, limit=100))]
    fn get_available(&self, sku: String, limit: u32) -> PyResult<Vec<SerialNumber>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let serials = commerce
            .serials()
            .get_available(&sku, limit)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(serials.into_iter().map(Into::into).collect())
    }

    /// Check whether a serial string is available.
    fn is_available(&self, serial: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce.serials().is_available(&serial).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Check whether a serial string can be shipped.
    fn can_ship(&self, serial: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce.serials().can_ship(&serial).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Count serial numbers matching optional filters.
    #[pyo3(signature = (sku=None, status=None))]
    fn count(&self, sku: Option<String>, status: Option<String>) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status.as_deref().map(parse_serial_status_py).transpose()?;
        let count = commerce
            .serials()
            .count(stateset_core::SerialFilter { sku, status: parsed_status, ..Default::default() })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(count as u32)
    }
}
