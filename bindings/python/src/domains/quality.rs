#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Quality Control Types
// ============================================================================

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Inspection {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) inspection_number: String,
    #[pyo3(get)]
    pub(crate) inspection_type: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) reference_type: String,
    #[pyo3(get)]
    pub(crate) reference_id: String,
    #[pyo3(get)]
    pub(crate) inspector_id: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

#[pymethods]
impl Inspection {
    fn __repr__(&self) -> String {
        format!("Inspection(number='{}', status='{}')", self.inspection_number, self.status)
    }
}

impl From<stateset_core::Inspection> for Inspection {
    fn from(i: stateset_core::Inspection) -> Self {
        Self {
            id: i.id.to_string(),
            inspection_number: i.inspection_number,
            inspection_type: format!("{:?}", i.inspection_type),
            status: format!("{:?}", i.status),
            reference_type: i.reference_type,
            reference_id: i.reference_id.to_string(),
            inspector_id: i.inspector_id,
            notes: i.notes,
            created_at: i.created_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct NonConformance {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) ncr_number: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) description: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) source: String,
    #[pyo3(get)]
    pub(crate) severity: String,
    #[pyo3(get)]
    pub(crate) quantity_affected: f64,
    /// What was decided for the material (Rust `Debug` form, e.g. `Scrap`).
    /// Closing requires one.
    #[pyo3(get)]
    pub(crate) disposition: Option<String>,
    #[pyo3(get)]
    pub(crate) disposition_quantity: Option<f64>,
    /// Exact base-10 twin of `disposition_quantity`.
    #[pyo3(get)]
    pub(crate) disposition_quantity_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) root_cause: Option<String>,
    #[pyo3(get)]
    pub(crate) corrective_action: Option<String>,
    #[pyo3(get)]
    pub(crate) preventive_action: Option<String>,
    #[pyo3(get)]
    pub(crate) assigned_to: Option<String>,
    #[pyo3(get)]
    pub(crate) closed_at: Option<String>,
}

impl TryFrom<stateset_core::NonConformance> for NonConformance {
    type Error = PyErr;

    fn try_from(n: stateset_core::NonConformance) -> PyResult<Self> {
        Ok(Self {
            id: n.id.to_string(),
            ncr_number: n.ncr_number,
            sku: n.sku,
            description: n.description,
            status: format!("{:?}", n.status),
            source: format!("{:?}", n.source),
            severity: format!("{:?}", n.severity),
            quantity_affected: to_f64_result(
                n.quantity_affected,
                "non-conformance quantity affected",
            )?,
            disposition: n.disposition.map(|d| format!("{d:?}")),
            disposition_quantity: optional_to_f64_result(
                n.disposition_quantity,
                "non-conformance disposition quantity",
            )?,
            disposition_quantity_exact: n.disposition_quantity.map(|q| q.to_string()),
            root_cause: n.root_cause,
            corrective_action: n.corrective_action,
            preventive_action: n.preventive_action,
            assigned_to: n.assigned_to,
            closed_at: n.closed_at.map(|t| t.to_rfc3339()),
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct QualityHold {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) reason: String,
    #[pyo3(get)]
    pub(crate) quantity_held: f64,
    #[pyo3(get)]
    pub(crate) hold_type: String,
    #[pyo3(get)]
    pub(crate) placed_by: String,
}

impl TryFrom<stateset_core::QualityHold> for QualityHold {
    type Error = PyErr;

    fn try_from(h: stateset_core::QualityHold) -> PyResult<Self> {
        Ok(Self {
            id: h.id.to_string(),
            sku: h.sku,
            reason: h.reason,
            quantity_held: to_f64_result(h.quantity_held, "quality hold quantity held")?,
            hold_type: format!("{:?}", h.hold_type),
            placed_by: h.placed_by,
        })
    }
}

/// Lowercase with `_`, `-` and spaces removed, so `corrective_action`,
/// `CorrectiveAction` and `corrective-action` compare equal.
fn variant_key(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '_' | '-' | ' ')).flat_map(char::to_lowercase).collect()
}

fn parse_ncr_status(s: &str) -> PyResult<stateset_core::NcrStatus> {
    use stateset_core::NcrStatus;
    Ok(match variant_key(s).as_str() {
        "open" => NcrStatus::Open,
        "underreview" => NcrStatus::UnderReview,
        "pendingdisposition" => NcrStatus::PendingDisposition,
        "correctiveaction" => NcrStatus::CorrectiveAction,
        "preventiveaction" => NcrStatus::PreventiveAction,
        "verification" => NcrStatus::Verification,
        "closed" => NcrStatus::Closed,
        "cancelled" | "canceled" => NcrStatus::Cancelled,
        _ => {
            return Err(unknown_variant(
                "NCR status",
                s,
                &[
                    "open",
                    "under_review",
                    "pending_disposition",
                    "corrective_action",
                    "preventive_action",
                    "verification",
                    "closed",
                    "cancelled",
                ],
            ));
        }
    })
}

fn parse_ncr_disposition(s: &str) -> PyResult<stateset_core::Disposition> {
    use stateset_core::Disposition;
    Ok(match variant_key(s).as_str() {
        "useasis" => Disposition::UseAsIs,
        "rework" => Disposition::Rework,
        "repair" => Disposition::Repair,
        "scrap" => Disposition::Scrap,
        "returntovendor" => Disposition::ReturnToVendor,
        "downgrade" => Disposition::Downgrade,
        "sortandscreen" => Disposition::SortAndScreen,
        _ => {
            return Err(unknown_variant(
                "NCR disposition",
                s,
                &[
                    "use_as_is",
                    "rework",
                    "repair",
                    "scrap",
                    "return_to_vendor",
                    "downgrade",
                    "sort_and_screen",
                ],
            ));
        }
    })
}

fn parse_ncr_severity(s: &str) -> PyResult<stateset_core::Severity> {
    Ok(match s.to_lowercase().as_str() {
        "critical" => stateset_core::Severity::Critical,
        "major" => stateset_core::Severity::Major,
        "minor" => stateset_core::Severity::Minor,
        "observation" => stateset_core::Severity::Observation,
        other => {
            return Err(unknown_variant(
                "severity",
                other,
                &["critical", "major", "minor", "observation"],
            ));
        }
    })
}

/// An NCR write the engine refused on validation (e.g. closing one with no
/// disposition) is a bad argument (`ValueError`); anything else is a runtime
/// failure.
fn ncr_write_error(context: &str, error: stateset_core::CommerceError) -> PyErr {
    match error {
        stateset_core::CommerceError::ValidationError(message) => {
            PyValueError::new_err(format!("{context}: {message}"))
        }
        stateset_core::CommerceError::NotFound => {
            PyValueError::new_err(format!("{context}: NCR not found"))
        }
        other => PyRuntimeError::new_err(format!("{context}: {other}")),
    }
}

#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateInspectionItemInput {
    #[pyo3(get, set)]
    pub sku: String,
    #[pyo3(get, set)]
    pub quantity_to_inspect: String,
    #[pyo3(get, set)]
    pub lot_number: Option<String>,
    #[pyo3(get, set)]
    pub serial_number: Option<String>,
}

#[pymethods]
impl CreateInspectionItemInput {
    #[new]
    #[pyo3(signature = (sku, quantity_to_inspect, lot_number=None, serial_number=None))]
    fn new(
        sku: String,
        quantity_to_inspect: String,
        lot_number: Option<String>,
        serial_number: Option<String>,
    ) -> Self {
        Self { sku, quantity_to_inspect, lot_number, serial_number }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct DefectCode {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) code: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) category: String,
    #[pyo3(get)]
    pub(crate) severity: String,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::DefectCode> for DefectCode {
    fn from(d: stateset_core::DefectCode) -> Self {
        Self {
            id: d.id.to_string(),
            code: d.code,
            name: d.name,
            description: d.description,
            category: d.category,
            severity: d.severity.to_string(),
            is_active: d.is_active,
            created_at: d.created_at.to_rfc3339(),
        }
    }
}

// ============================================================================
// Quality Control API
// ============================================================================

#[pyclass]
pub struct QualityApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl QualityApi {
    #[pyo3(signature = (reference_type, reference_id, inspection_type, inspector_id=None, items=None))]
    fn create_inspection(
        &self,
        reference_type: String,
        reference_id: String,
        inspection_type: String,
        inspector_id: Option<String>,
        items: Option<Vec<CreateInspectionItemInput>>,
    ) -> PyResult<Inspection> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let itype = match inspection_type.to_lowercase().as_str() {
            "incoming" => stateset_core::InspectionType::Incoming,
            "receiving" => stateset_core::InspectionType::Receiving,
            "in_process" => stateset_core::InspectionType::InProcess,
            "final" => stateset_core::InspectionType::Final,
            "random" => stateset_core::InspectionType::Random,
            "return" => stateset_core::InspectionType::Return,
            other => {
                return Err(unknown_variant(
                    "inspection_type",
                    other,
                    &["incoming", "receiving", "in_process", "final", "random", "return"],
                ));
            }
        };
        let ref_uuid =
            reference_id.parse().map_err(|_| PyValueError::new_err("Invalid reference UUID"))?;
        let core_items = items
            .unwrap_or_default()
            .into_iter()
            .map(|item| {
                Ok(stateset_core::CreateInspectionItem {
                    sku: item.sku,
                    lot_number: item.lot_number,
                    serial_number: item.serial_number,
                    quantity_to_inspect: parse_decimal_py(
                        &item.quantity_to_inspect,
                        "quantity_to_inspect",
                    )?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let inspection = commerce
            .quality()
            .create_inspection(stateset_core::CreateInspection {
                inspection_type: itype,
                reference_type,
                reference_id: ref_uuid,
                inspector_id,
                items: core_items,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(inspection.into())
    }

    fn get_inspection(&self, id: String) -> PyResult<Option<Inspection>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let inspection = commerce
            .quality()
            .get_inspection(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(inspection.map(|i| i.into()))
    }

    /// Get an inspection by inspection number.
    fn get_inspection_by_number(&self, number: String) -> PyResult<Option<Inspection>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let inspection = commerce
            .quality()
            .get_inspection_by_number(&number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(inspection.map(Into::into))
    }

    /// Update an inspection.
    #[pyo3(signature = (id, status=None, inspector_id=None, scheduled_at=None, notes=None))]
    fn update_inspection(
        &self,
        id: String,
        status: Option<String>,
        inspector_id: Option<String>,
        scheduled_at: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Inspection> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "inspection_id")?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::InspectionStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid inspection status: {s}")))
            })
            .transpose()?;
        let inspection = commerce
            .quality()
            .update_inspection(
                uuid,
                stateset_core::UpdateInspection {
                    status: parsed_status,
                    inspector_id,
                    scheduled_at: parse_optional_datetime(scheduled_at.as_deref(), "scheduled_at")?,
                    notes,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(inspection.into())
    }

    /// Record the result of an inspection item.
    #[pyo3(signature = (item_id, quantity_passed, quantity_failed, result, defect_codes=None, measurements=None, notes=None))]
    fn record_inspection_result(
        &self,
        item_id: String,
        quantity_passed: String,
        quantity_failed: String,
        result: String,
        defect_codes: Option<Vec<String>>,
        measurements: Option<String>,
        notes: Option<String>,
    ) -> PyResult<InspectionItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_result = result
            .parse::<stateset_core::InspectionResult>()
            .map_err(|_| PyValueError::new_err(format!("Invalid inspection result: {result}")))?;
        let parsed_measurements =
            measurements.as_deref().map(|raw| parse_json_value(raw, "measurements")).transpose()?;
        let item = commerce
            .quality()
            .record_inspection_result(stateset_core::RecordInspectionResult {
                item_id: parse_uuid_str(&item_id, "item_id")?,
                quantity_passed: parse_decimal_py(&quantity_passed, "quantity_passed")?,
                quantity_failed: parse_decimal_py(&quantity_failed, "quantity_failed")?,
                result: parsed_result,
                defect_codes: defect_codes.unwrap_or_default(),
                measurements: parsed_measurements,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(item)
    }

    /// Delete an inspection by ID.
    fn delete_inspection(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "inspection_id")?;
        commerce
            .quality()
            .delete_inspection(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// List inspections with optional filtering and pagination.
    #[pyo3(signature = (
        inspection_type=None,
        status=None,
        reference_type=None,
        reference_id=None,
        inspector_id=None,
        from_date=None,
        to_date=None,
        limit=None,
        offset=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn list_inspections(
        &self,
        inspection_type: Option<String>,
        status: Option<String>,
        reference_type: Option<String>,
        reference_id: Option<String>,
        inspector_id: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<Inspection>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::InspectionFilter {
            inspection_type: inspection_type
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::InspectionType>()
                        .map_err(|_| PyValueError::new_err(format!("Invalid inspection type: {s}")))
                })
                .transpose()?,
            status: status
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::InspectionStatus>().map_err(|_| {
                        PyValueError::new_err(format!("Invalid inspection status: {s}"))
                    })
                })
                .transpose()?,
            reference_type,
            reference_id: parse_uuid_arg(reference_id.as_deref(), "reference_id")?,
            inspector_id,
            from_date: parse_rfc3339_arg(from_date.as_deref(), "from_date")?,
            to_date: parse_rfc3339_arg(to_date.as_deref(), "to_date")?,
            limit,
            offset,
            after_cursor: None,
        };
        let inspections = commerce
            .quality()
            .list_inspections(filter)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(inspections.into_iter().map(|i| i.into()).collect())
    }

    /// Count inspections matching optional filters.
    #[pyo3(signature = (
        inspection_type=None,
        status=None,
        reference_type=None,
        reference_id=None,
        inspector_id=None,
        from_date=None,
        to_date=None,
    ))]
    fn count_inspections(
        &self,
        inspection_type: Option<String>,
        status: Option<String>,
        reference_type: Option<String>,
        reference_id: Option<String>,
        inspector_id: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::InspectionFilter {
            inspection_type: inspection_type
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::InspectionType>()
                        .map_err(|_| PyValueError::new_err(format!("Invalid inspection type: {s}")))
                })
                .transpose()?,
            status: status
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::InspectionStatus>().map_err(|_| {
                        PyValueError::new_err(format!("Invalid inspection status: {s}"))
                    })
                })
                .transpose()?,
            reference_type,
            reference_id: parse_uuid_arg(reference_id.as_deref(), "reference_id")?,
            inspector_id,
            from_date: parse_rfc3339_arg(from_date.as_deref(), "from_date")?,
            to_date: parse_rfc3339_arg(to_date.as_deref(), "to_date")?,
            limit: None,
            offset: None,
            after_cursor: None,
        };
        let count = commerce
            .quality()
            .count_inspections(filter)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Get pending inspections.
    fn get_pending_inspections(&self) -> PyResult<Vec<Inspection>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let inspections = commerce
            .quality()
            .get_pending_inspections()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(inspections.into_iter().map(Into::into).collect())
    }

    fn complete_inspection(&self, id: String) -> PyResult<Inspection> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let inspection = commerce
            .quality()
            .complete_inspection(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(inspection.into())
    }

    fn create_ncr(
        &self,
        sku: String,
        description: String,
        quantity_affected: f64,
        source: String,
        severity: String,
    ) -> PyResult<NonConformance> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let src = match source.to_lowercase().as_str() {
            "inspection" => stateset_core::NonConformanceSource::Inspection,
            "production" | "production_defect" => {
                stateset_core::NonConformanceSource::ProductionDefect
            }
            "customer" | "customer_complaint" => {
                stateset_core::NonConformanceSource::CustomerComplaint
            }
            "supplier" | "supplier_issue" => stateset_core::NonConformanceSource::SupplierIssue,
            "internal_audit" => stateset_core::NonConformanceSource::InternalAudit,
            "shipping_damage" => stateset_core::NonConformanceSource::ShippingDamage,
            other => {
                return Err(unknown_variant(
                    "source",
                    other,
                    &[
                        "inspection",
                        "production",
                        "production_defect",
                        "customer",
                        "customer_complaint",
                        "supplier",
                        "supplier_issue",
                        "internal_audit",
                        "shipping_damage",
                    ],
                ));
            }
        };
        let sev = match severity.to_lowercase().as_str() {
            "critical" => stateset_core::Severity::Critical,
            "major" => stateset_core::Severity::Major,
            "minor" => stateset_core::Severity::Minor,
            "observation" => stateset_core::Severity::Observation,
            other => {
                return Err(unknown_variant(
                    "severity",
                    other,
                    &["critical", "major", "minor", "observation"],
                ));
            }
        };
        let ncr = commerce
            .quality()
            .create_ncr(stateset_core::CreateNonConformance {
                sku,
                description,
                quantity_affected: decimal_from_f64(quantity_affected, "quantity_affected")?,
                source: src,
                severity: sev,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(ncr)
    }

    /// List non-conformance reports with optional filtering and pagination.
    #[pyo3(signature = (
        source=None,
        severity=None,
        status=None,
        sku=None,
        lot_number=None,
        assigned_to=None,
        from_date=None,
        to_date=None,
        limit=None,
        offset=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn list_ncrs(
        &self,
        source: Option<String>,
        severity: Option<String>,
        status: Option<String>,
        sku: Option<String>,
        lot_number: Option<String>,
        assigned_to: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<NonConformance>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::NonConformanceFilter {
            source: source
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::NonConformanceSource>()
                        .map_err(|_| PyValueError::new_err(format!("Invalid NCR source: {s}")))
                })
                .transpose()?,
            severity: severity
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::Severity>()
                        .map_err(|_| PyValueError::new_err(format!("Invalid NCR severity: {s}")))
                })
                .transpose()?,
            status: status
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::NcrStatus>()
                        .map_err(|_| PyValueError::new_err(format!("Invalid NCR status: {s}")))
                })
                .transpose()?,
            sku,
            lot_number,
            assigned_to,
            from_date: parse_rfc3339_arg(from_date.as_deref(), "from_date")?,
            to_date: parse_rfc3339_arg(to_date.as_deref(), "to_date")?,
            limit,
            offset,
            after_cursor: None,
        };
        let ncrs = commerce
            .quality()
            .list_ncrs(filter)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(ncrs)
    }

    /// Count non-conformance reports matching optional filters.
    #[pyo3(signature = (
        source=None,
        severity=None,
        status=None,
        sku=None,
        lot_number=None,
        assigned_to=None,
        from_date=None,
        to_date=None,
    ))]
    fn count_ncrs(
        &self,
        source: Option<String>,
        severity: Option<String>,
        status: Option<String>,
        sku: Option<String>,
        lot_number: Option<String>,
        assigned_to: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::NonConformanceFilter {
            source: source
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::NonConformanceSource>()
                        .map_err(|_| PyValueError::new_err(format!("Invalid NCR source: {s}")))
                })
                .transpose()?,
            severity: severity
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::Severity>()
                        .map_err(|_| PyValueError::new_err(format!("Invalid NCR severity: {s}")))
                })
                .transpose()?,
            status: status
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::NcrStatus>()
                        .map_err(|_| PyValueError::new_err(format!("Invalid NCR status: {s}")))
                })
                .transpose()?,
            sku,
            lot_number,
            assigned_to,
            from_date: parse_rfc3339_arg(from_date.as_deref(), "from_date")?,
            to_date: parse_rfc3339_arg(to_date.as_deref(), "to_date")?,
            limit: None,
            offset: None,
            after_cursor: None,
        };
        let count = commerce
            .quality()
            .count_ncrs(filter)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Get an NCR by NCR number.
    fn get_ncr_by_number(&self, number: String) -> PyResult<Option<NonConformance>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ncr = commerce
            .quality()
            .get_ncr_by_number(&number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(ncr)
    }

    /// Get open non-conformance reports.
    fn get_open_ncrs(&self) -> PyResult<Vec<NonConformance>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ncrs = commerce
            .quality()
            .get_open_ncrs()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(ncrs)
    }

    /// Update an open NCR. Omitted arguments are left unchanged. Setting
    /// `status="closed"` requires a disposition, already recorded or set in
    /// the same call; the engine's refusal raises `ValueError`.
    #[pyo3(signature = (
        id,
        status=None,
        severity=None,
        root_cause=None,
        corrective_action=None,
        preventive_action=None,
        disposition=None,
        disposition_quantity=None,
        disposition_quantity_exact=None,
        assigned_to=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn update_ncr(
        &self,
        id: String,
        status: Option<String>,
        severity: Option<String>,
        root_cause: Option<String>,
        corrective_action: Option<String>,
        preventive_action: Option<String>,
        disposition: Option<String>,
        disposition_quantity: Option<f64>,
        disposition_quantity_exact: Option<String>,
        assigned_to: Option<String>,
    ) -> PyResult<NonConformance> {
        let uuid = parse_uuid_str(&id, "id")?;
        let disposition_quantity = match disposition_quantity_exact.as_deref() {
            Some(exact) => parse_decimal_arg(Some(exact), "disposition_quantity_exact")?,
            None => optional_decimal_from_f64(disposition_quantity, "disposition_quantity")?,
        };
        let update = stateset_core::UpdateNonConformance {
            status: status.as_deref().map(parse_ncr_status).transpose()?,
            severity: severity.as_deref().map(parse_ncr_severity).transpose()?,
            root_cause,
            corrective_action,
            preventive_action,
            disposition: disposition.as_deref().map(parse_ncr_disposition).transpose()?,
            disposition_quantity,
            assigned_to,
        };
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ncr = commerce
            .quality()
            .update_ncr(uuid, update)
            .map_err(|e| ncr_write_error("Failed to update NCR", e))?;
        convert_output(ncr)
    }

    /// Close an NCR. It must have a disposition (see `update_ncr`); one
    /// without raises `ValueError`. Re-closing a closed NCR is a no-op.
    fn close_ncr(&self, id: String) -> PyResult<NonConformance> {
        let uuid = parse_uuid_str(&id, "id")?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ncr = commerce
            .quality()
            .close_ncr(uuid)
            .map_err(|e| ncr_write_error("Failed to close NCR", e))?;
        convert_output(ncr)
    }

    /// Cancel an NCR.
    fn cancel_ncr(&self, id: String) -> PyResult<NonConformance> {
        let uuid = parse_uuid_str(&id, "id")?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ncr = commerce
            .quality()
            .cancel_ncr(uuid)
            .map_err(|e| ncr_write_error("Failed to cancel NCR", e))?;
        convert_output(ncr)
    }

    #[pyo3(signature = (sku, reason, quantity, lot_number=None))]
    fn create_hold(
        &self,
        sku: String,
        reason: String,
        quantity: f64,
        lot_number: Option<String>,
    ) -> PyResult<QualityHold> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let hold = commerce
            .quality()
            .create_hold(stateset_core::CreateQualityHold {
                sku,
                lot_number,
                reason,
                quantity: decimal_from_f64(quantity, "quantity")?,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(hold)
    }

    #[pyo3(signature = (id, released_by, release_notes=None))]
    fn release_hold(
        &self,
        id: String,
        released_by: String,
        release_notes: Option<String>,
    ) -> PyResult<QualityHold> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let hold = commerce
            .quality()
            .release_hold(uuid, stateset_core::ReleaseQualityHold { released_by, release_notes })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(hold)
    }

    /// Start an inspection (moves status to in_progress).
    fn start_inspection(&self, id: String) -> PyResult<Inspection> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let inspection = commerce
            .quality()
            .start_inspection(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(inspection.into())
    }

    /// Get line items for an inspection.
    fn get_inspection_items(&self, inspection_id: String) -> PyResult<Vec<InspectionItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            inspection_id.parse().map_err(|_| PyValueError::new_err("Invalid inspection UUID"))?;
        let items = commerce
            .quality()
            .get_inspection_items(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(items)
    }

    /// Get a non-conformance report by ID.
    fn get_ncr(&self, id: String) -> PyResult<Option<NonConformance>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let ncr =
            commerce.quality().get_ncr(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(ncr)
    }

    /// Get a quality hold by ID.
    fn get_hold(&self, id: String) -> PyResult<Option<QualityHold>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let hold = commerce
            .quality()
            .get_hold(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(hold)
    }

    /// List quality holds with optional filtering.
    #[pyo3(signature = (sku=None, lot_number=None, location_id=None, active_only=None, limit=None, offset=None))]
    fn list_holds(
        &self,
        sku: Option<String>,
        lot_number: Option<String>,
        location_id: Option<i32>,
        active_only: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<QualityHold>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let holds = commerce
            .quality()
            .list_holds(stateset_core::QualityHoldFilter {
                sku,
                lot_number,
                hold_type: None,
                location_id,
                active_only,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(holds)
    }

    /// Count active quality holds.
    fn count_active_holds(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .quality()
            .count_active_holds()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(count as u32)
    }

    /// List all active quality holds.
    fn get_active_holds(&self) -> PyResult<Vec<QualityHold>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let holds = commerce
            .quality()
            .get_active_holds()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(holds)
    }

    /// List active quality holds for a SKU.
    fn get_active_holds_for_sku(&self, sku: String) -> PyResult<Vec<QualityHold>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let holds = commerce
            .quality()
            .get_active_holds_for_sku(&sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(holds)
    }

    /// List active quality holds for a lot number.
    fn get_active_holds_for_lot(&self, lot_number: String) -> PyResult<Vec<QualityHold>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let holds = commerce
            .quality()
            .get_active_holds_for_lot(&lot_number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(holds)
    }

    /// Create a defect code.
    #[pyo3(signature = (code, name, category, severity, description=None))]
    fn create_defect_code(
        &self,
        code: String,
        name: String,
        category: String,
        severity: String,
        description: Option<String>,
    ) -> PyResult<DefectCode> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let defect = commerce
            .quality()
            .create_defect_code(stateset_core::CreateDefectCode {
                code,
                name,
                description,
                category,
                severity: parse_ncr_severity(&severity)?,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(defect.into())
    }

    /// Get a defect code by code string.
    fn get_defect_code(&self, code: String) -> PyResult<Option<DefectCode>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let defect = commerce
            .quality()
            .get_defect_code(&code)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(defect.map(Into::into))
    }

    /// List defect codes, optionally filtered by category.
    #[pyo3(signature = (category=None))]
    fn list_defect_codes(&self, category: Option<String>) -> PyResult<Vec<DefectCode>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let defects = commerce
            .quality()
            .list_defect_codes(category.as_deref())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(defects.into_iter().map(Into::into).collect())
    }

    /// Deactivate a defect code by ID.
    fn deactivate_defect_code(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "defect_code_id")?;
        commerce
            .quality()
            .deactivate_defect_code(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }
}

/// Line item within a quality inspection.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InspectionItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) inspection_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) lot_number: Option<String>,
    #[pyo3(get)]
    pub(crate) serial_number: Option<String>,
    #[pyo3(get)]
    pub(crate) quantity_inspected: f64,
    #[pyo3(get)]
    pub(crate) quantity_passed: f64,
    #[pyo3(get)]
    pub(crate) quantity_failed: f64,
    #[pyo3(get)]
    pub(crate) defect_codes: Vec<String>,
    #[pyo3(get)]
    pub(crate) result: String,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl TryFrom<stateset_core::InspectionItem> for InspectionItem {
    type Error = PyErr;

    fn try_from(item: stateset_core::InspectionItem) -> PyResult<Self> {
        Ok(Self {
            id: item.id.to_string(),
            inspection_id: item.inspection_id.to_string(),
            sku: item.sku,
            lot_number: item.lot_number,
            serial_number: item.serial_number,
            quantity_inspected: to_f64_result(item.quantity_inspected, "quantity_inspected")?,
            quantity_passed: to_f64_result(item.quantity_passed, "quantity_passed")?,
            quantity_failed: to_f64_result(item.quantity_failed, "quantity_failed")?,
            defect_codes: item.defect_codes,
            result: format!("{}", item.result),
            notes: item.notes,
            created_at: item.created_at.to_rfc3339(),
        })
    }
}
