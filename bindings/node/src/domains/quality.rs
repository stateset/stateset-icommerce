//! Quality Control API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Quality Control API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateInspectionInput {
    #[napi(ts_type = "InspectionTypeInput")]
    pub inspection_type: String,
    pub reference_type: String,
    pub reference_id: String,
    pub warehouse_id: Option<i32>,
    pub assigned_to: Option<String>,
    pub notes: Option<String>,
    /// Lines to inspect. Optional: omitted (or empty) creates an inspection
    /// with no lines, as before.
    pub items: Option<Vec<CreateInspectionItemInput>>,
}

/// A line to inspect.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateInspectionItemInput {
    pub sku: String,
    pub lot_number: Option<String>,
    pub serial_number: Option<String>,
    /// Float quantity. Optional: send `quantity_to_inspect_exact` instead.
    pub quantity_to_inspect: Option<f64>,
    /// Exact base-10 quantity. Takes precedence over `quantity_to_inspect`.
    pub quantity_to_inspect_exact: Option<String>,
}

impl TryFrom<CreateInspectionItemInput> for stateset_core::CreateInspectionItem {
    type Error = Error;

    fn try_from(i: CreateInspectionItemInput) -> Result<Self> {
        Ok(Self {
            sku: i.sku,
            lot_number: i.lot_number,
            serial_number: i.serial_number,
            quantity_to_inspect: money_input(
                i.quantity_to_inspect_exact.as_deref(),
                i.quantity_to_inspect,
                "inspection item quantity",
            )?,
        })
    }
}

/// An inspection line as stored. Quantities are exact base-10 strings.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct InspectionItemOutput {
    pub id: String,
    pub inspection_id: String,
    pub sku: String,
    pub lot_number: Option<String>,
    pub serial_number: Option<String>,
    pub quantity_inspected_exact: String,
    pub quantity_passed_exact: String,
    pub quantity_failed_exact: String,
    pub defect_codes: Vec<String>,
    /// `pending`, `pass`, `fail`, ... (the engine's snake_case result).
    pub result: String,
    pub notes: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::InspectionItem> for InspectionItemOutput {
    fn from(i: stateset_core::InspectionItem) -> Self {
        Self {
            id: i.id.to_string(),
            inspection_id: i.inspection_id.to_string(),
            sku: i.sku,
            lot_number: i.lot_number,
            serial_number: i.serial_number,
            quantity_inspected_exact: i.quantity_inspected.to_string(),
            quantity_passed_exact: i.quantity_passed.to_string(),
            quantity_failed_exact: i.quantity_failed.to_string(),
            defect_codes: i.defect_codes,
            result: i.result.to_string(),
            notes: i.notes,
            created_at: i.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct InspectionOutput {
    pub id: String,
    pub inspection_number: String,
    #[napi(ts_type = "InspectionType")]
    pub inspection_type: String,
    pub reference_type: String,
    pub reference_id: String,
    #[napi(ts_type = "InspectionStatus")]
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::Inspection> for InspectionOutput {
    fn from(i: stateset_core::Inspection) -> Self {
        Self {
            id: i.id.to_string(),
            inspection_number: i.inspection_number,
            inspection_type: format!("{:?}", i.inspection_type),
            reference_type: i.reference_type,
            reference_id: i.reference_id.to_string(),
            status: format!("{:?}", i.status),
            created_at: i.created_at.to_rfc3339(),
            updated_at: i.updated_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateNcrInput {
    #[napi(ts_type = "NcrSourceInput")]
    pub source: String,
    #[napi(ts_type = "NcrSeverityInput")]
    pub severity: String,
    pub sku: String,
    pub quantity_affected: Option<f64>,
    /// Exact decimal quantity, preferred when present.
    pub quantity_affected_exact: Option<String>,
    pub description: String,
    pub lot_number: Option<String>,
    pub location_id: Option<i32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct NcrOutput {
    pub id: String,
    pub ncr_number: String,
    #[napi(ts_type = "NcrSource")]
    pub source: String,
    #[napi(ts_type = "NcrSeverity")]
    pub severity: String,
    pub sku: String,
    pub quantity_affected: f64,
    #[napi(ts_type = "NcrStatus")]
    pub status: String,
    pub description: String,
    /// What was decided for the non-conforming material. Closing requires one.
    #[napi(ts_type = "NcrDisposition")]
    pub disposition: Option<String>,
    /// @deprecated Use the `dispositionQuantityExact` twin; float quantities will be removed in 2.0.
    pub disposition_quantity: Option<f64>,
    /// Exact base-10 quantity the disposition covers.
    pub disposition_quantity_exact: Option<String>,
    pub root_cause: Option<String>,
    pub corrective_action: Option<String>,
    pub preventive_action: Option<String>,
    pub assigned_to: Option<String>,
    pub created_at: String,
    pub closed_at: Option<String>,
}

/// Fields for `Quality.updateNcr`. Every field is optional; omitted fields are
/// left unchanged. Closing (`status: 'closed'`) requires a disposition, already
/// recorded or set in the same call.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateNcrInput {
    #[napi(ts_type = "NcrStatusInput")]
    pub status: Option<String>,
    #[napi(ts_type = "NcrSeverityInput")]
    pub severity: Option<String>,
    pub root_cause: Option<String>,
    pub corrective_action: Option<String>,
    pub preventive_action: Option<String>,
    #[napi(ts_type = "NcrDispositionInput")]
    pub disposition: Option<String>,
    /// @deprecated Use the `dispositionQuantityExact` twin; float quantities will be removed in 2.0.
    pub disposition_quantity: Option<f64>,
    /// Exact base-10 quantity the disposition covers. Wins over the float.
    pub disposition_quantity_exact: Option<String>,
    pub assigned_to: Option<String>,
}

impl TryFrom<stateset_core::NonConformance> for NcrOutput {
    type Error = Error;

    fn try_from(n: stateset_core::NonConformance) -> Result<Self> {
        let (disposition_quantity, disposition_quantity_exact) =
            optional_money_pair(n.disposition_quantity, "ncr disposition quantity")?;
        Ok(Self {
            id: n.id.to_string(),
            ncr_number: n.ncr_number,
            source: format!("{:?}", n.source),
            severity: format!("{:?}", n.severity),
            sku: n.sku,
            quantity_affected: to_f64_checked(n.quantity_affected, "ncr quantity affected")?,
            status: format!("{:?}", n.status),
            description: n.description,
            disposition: n.disposition.map(|d| format!("{d:?}")),
            disposition_quantity,
            disposition_quantity_exact,
            root_cause: n.root_cause,
            corrective_action: n.corrective_action,
            preventive_action: n.preventive_action,
            assigned_to: n.assigned_to,
            created_at: n.created_at.to_rfc3339(),
            closed_at: n.closed_at.map(|t| t.to_rfc3339()),
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateQualityHoldInput {
    pub sku: String,
    pub lot_number: Option<String>,
    pub quantity_held: Option<f64>,
    /// Exact decimal quantity, preferred when present.
    pub quantity_held_exact: Option<String>,
    pub reason: String,
    #[napi(ts_type = "QualityHoldTypeInput")]
    pub hold_type: String,
    pub placed_by: Option<String>,
    pub location_id: Option<i32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct QualityHoldOutput {
    pub id: String,
    pub sku: String,
    pub lot_number: Option<String>,
    pub quantity_held: f64,
    pub reason: String,
    #[napi(ts_type = "QualityHoldType")]
    pub hold_type: String,
    #[napi(ts_type = "QualityHoldStatus")]
    pub status: String,
    pub placed_at: String,
}

impl TryFrom<stateset_core::QualityHold> for QualityHoldOutput {
    type Error = Error;

    fn try_from(h: stateset_core::QualityHold) -> Result<Self> {
        Ok(Self {
            id: h.id.to_string(),
            sku: h.sku,
            lot_number: h.lot_number,
            quantity_held: to_f64_checked(h.quantity_held, "quality hold quantity held")?,
            reason: h.reason,
            hold_type: format!("{:?}", h.hold_type),
            status: if h.released_at.is_some() {
                "released".to_string()
            } else {
                "held".to_string()
            },
            placed_at: h.placed_at.to_rfc3339(),
        })
    }
}

pub(crate) fn parse_inspection_type(s: &str) -> Result<stateset_core::InspectionType> {
    Ok(match s.to_lowercase().as_str() {
        "incoming" => stateset_core::InspectionType::Incoming,
        "receiving" => stateset_core::InspectionType::Receiving,
        "in_process" | "inprocess" => stateset_core::InspectionType::InProcess,
        "final" => stateset_core::InspectionType::Final,
        "random" => stateset_core::InspectionType::Random,
        "return" => stateset_core::InspectionType::Return,
        _ => {
            return Err(unknown_variant(
                "inspection type",
                s,
                &["incoming", "receiving", "in_process", "final", "random", "return"],
            ));
        }
    })
}

pub(crate) fn parse_ncr_source(s: &str) -> Result<stateset_core::NonConformanceSource> {
    Ok(match s.to_lowercase().as_str() {
        "inspection" => stateset_core::NonConformanceSource::Inspection,
        "production" | "production_defect" => stateset_core::NonConformanceSource::ProductionDefect,
        "customer" | "customer_complaint" => stateset_core::NonConformanceSource::CustomerComplaint,
        "supplier" | "supplier_issue" => stateset_core::NonConformanceSource::SupplierIssue,
        "internal_audit" => stateset_core::NonConformanceSource::InternalAudit,
        "shipping_damage" => stateset_core::NonConformanceSource::ShippingDamage,
        _ => {
            return Err(unknown_variant(
                "non-conformance source",
                s,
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
    })
}

/// Lowercase with `_`, `-` and spaces removed, so `corrective_action`,
/// `CorrectiveAction` and `corrective-action` compare equal.
fn variant_key(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '_' | '-' | ' ')).flat_map(char::to_lowercase).collect()
}

pub(crate) fn parse_ncr_status(s: &str) -> Result<stateset_core::NcrStatus> {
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

pub(crate) fn parse_disposition(s: &str) -> Result<stateset_core::Disposition> {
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

pub(crate) fn parse_severity(s: &str) -> Result<stateset_core::Severity> {
    Ok(match s.to_lowercase().as_str() {
        "critical" => stateset_core::Severity::Critical,
        "major" => stateset_core::Severity::Major,
        "minor" => stateset_core::Severity::Minor,
        "observation" => stateset_core::Severity::Observation,
        _ => {
            return Err(unknown_variant(
                "severity",
                s,
                &["critical", "major", "minor", "observation"],
            ));
        }
    })
}

pub(crate) fn parse_hold_type(s: &str) -> Result<stateset_core::HoldType> {
    Ok(match s.to_lowercase().as_str() {
        "quality_inspection" | "qualityinspection" => stateset_core::HoldType::QualityInspection,
        "damage" | "damaged" => stateset_core::HoldType::Damaged,
        "regulatory" | "regulatory_hold" => stateset_core::HoldType::RegulatoryHold,
        "customer_return" | "customerreturn" => stateset_core::HoldType::CustomerReturn,
        "recall" => stateset_core::HoldType::Recall,
        "expired" => stateset_core::HoldType::Expired,
        "quarantine" => stateset_core::HoldType::Quarantine,
        "investigation" | "investigation_hold" => stateset_core::HoldType::InvestigationHold,
        _ => {
            return Err(unknown_variant(
                "hold type",
                s,
                &[
                    "quality_inspection",
                    "damaged",
                    "damage",
                    "regulatory_hold",
                    "regulatory",
                    "customer_return",
                    "recall",
                    "expired",
                    "quarantine",
                    "investigation_hold",
                    "investigation",
                ],
            ));
        }
    })
}

/// Optional filters for `Quality.listHolds`. No argument lists every hold.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct QualityHoldFilterInput {
    pub sku: Option<String>,
    pub lot_number: Option<String>,
    /// The rendered form (`RegulatoryHold`) or the engine's snake_case (`regulatory_hold`).
    #[napi(ts_type = "QualityHoldTypeFilter")]
    pub hold_type: Option<String>,
    pub location_id: Option<i32>,
    /// Only holds that have not been released.
    pub active_only: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<QualityHoldFilterInput> for stateset_core::QualityHoldFilter {
    type Error = Error;

    fn try_from(f: QualityHoldFilterInput) -> Result<Self> {
        Ok(Self {
            sku: f.sku,
            lot_number: f.lot_number,
            hold_type: parse_optional_enum(f.hold_type, "hold type")?,
            location_id: f.location_id,
            active_only: f.active_only,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateInspectionInput {
    pub status: Option<String>,
    pub inspector_id: Option<String>,
    /// RFC 3339 timestamp.
    pub scheduled_at: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct RecordInspectionResultInput {
    pub item_id: String,
    pub quantity_passed: String,
    pub quantity_failed: String,
    pub result: String,
    pub defect_codes: Option<Vec<String>>,
    /// Optional JSON-encoded measurements object.
    pub measurements: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateDefectCodeInput {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub category: String,
    pub severity: String,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct DefectCodeOutput {
    pub id: String,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub category: String,
    pub severity: String,
    pub is_active: bool,
    pub created_at: String,
}

impl From<stateset_core::DefectCode> for DefectCodeOutput {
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

#[napi]
pub struct Quality {
    pub(crate) commerce: Handle,
}

#[napi]
impl Quality {
    /// Create a new inspection
    #[napi]
    pub async fn create_inspection(
        &self,
        input: CreateInspectionInput,
    ) -> Result<InspectionOutput> {
        let commerce = self.commerce.get()?;
        let reference_id = input
            .reference_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid reference UUID"))?;

        let notes = match (input.notes, input.warehouse_id) {
            (Some(existing), Some(wh)) => Some(format!("{existing}\n[warehouse_id={wh}]")),
            (None, Some(wh)) => Some(format!("[warehouse_id={wh}]")),
            (existing, None) => existing,
        };

        let inspection = commerce
            .quality()
            .create_inspection(stateset_core::CreateInspection {
                inspection_type: parse_inspection_type(&input.inspection_type)?,
                reference_type: input.reference_type,
                reference_id,
                inspector_id: input.assigned_to,
                scheduled_at: None,
                notes,
                items: input
                    .items
                    .unwrap_or_default()
                    .into_iter()
                    .map(TryInto::try_into)
                    .collect::<Result<Vec<_>>>()?,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create inspection", e))?;

        Ok(inspection.into())
    }

    /// The lines of an inspection.
    #[napi]
    pub async fn get_inspection_items(
        &self,
        inspection_id: String,
    ) -> Result<Vec<InspectionItemOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid = inspection_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid inspection UUID"))?;
        let items = commerce
            .quality()
            .get_inspection_items(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get inspection items", e))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Get an inspection by ID
    #[napi]
    pub async fn get_inspection(&self, id: String) -> Result<Option<InspectionOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let inspection = commerce
            .quality()
            .get_inspection(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get inspection", e))?;
        Ok(inspection.map(|i| i.into()))
    }

    /// Get an inspection by inspection number
    #[napi]
    pub async fn get_inspection_by_number(
        &self,
        number: String,
    ) -> Result<Option<InspectionOutput>> {
        let commerce = self.commerce.get()?;
        let inspection = commerce
            .quality()
            .get_inspection_by_number(&number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get inspection by number", e))?;
        Ok(inspection.map(Into::into))
    }

    /// Update an inspection
    #[napi]
    pub async fn update_inspection(
        &self,
        id: String,
        input: UpdateInspectionInput,
    ) -> Result<InspectionOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "inspection_id")?;
        let inspection = commerce
            .quality()
            .update_inspection(
                uuid,
                stateset_core::UpdateInspection {
                    status: parse_optional_enum(input.status, "inspection status")?,
                    inspector_id: input.inspector_id,
                    scheduled_at: parse_optional_datetime(input.scheduled_at, "scheduled_at")?,
                    notes: input.notes,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update inspection", e))?;
        Ok(inspection.into())
    }

    /// Record the result of an inspection item
    #[napi]
    pub async fn record_inspection_result(
        &self,
        input: RecordInspectionResultInput,
    ) -> Result<InspectionItemOutput> {
        let commerce = self.commerce.get()?;
        let result = parse_optional_enum::<stateset_core::InspectionResult>(
            Some(input.result),
            "inspection result",
        )?
        .ok_or_else(|| coded(ErrCode::Validation, "Inspection result is required"))?;
        let measurements = input
            .measurements
            .map(|raw| {
                serde_json::from_str::<serde_json::Value>(&raw).map_err(|e| {
                    coded(ErrCode::Validation, format!("Invalid measurements JSON: {e}"))
                })
            })
            .transpose()?;
        let item = commerce
            .quality()
            .record_inspection_result(stateset_core::RecordInspectionResult {
                item_id: parse_uuid_str(&input.item_id, "item_id")?,
                quantity_passed: parse_decimal_str(&input.quantity_passed, "quantity_passed")?,
                quantity_failed: parse_decimal_str(&input.quantity_failed, "quantity_failed")?,
                result,
                defect_codes: input.defect_codes.unwrap_or_default(),
                measurements,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to record inspection result", e))?;
        Ok(item.into())
    }

    /// Delete an inspection
    #[napi]
    pub async fn delete_inspection(&self, id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "inspection_id")?;
        commerce
            .quality()
            .delete_inspection(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete inspection", e))
    }

    /// List inspections, optionally filtered/paginated.
    ///
    /// Calling with no argument keeps the previous behaviour (server default page size).
    #[napi]
    pub async fn list_inspections(
        &self,
        filter: Option<InspectionFilterInput>,
    ) -> Result<Vec<InspectionOutput>> {
        let commerce = self.commerce.get()?;
        let filter = inspection_filter_from_input(filter)?;
        let inspections = commerce
            .quality()
            .list_inspections(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list inspections", e))?;
        Ok(inspections.into_iter().map(|i| i.into()).collect())
    }

    /// Count inspections matching an optional filter
    #[napi]
    pub async fn count_inspections(&self, filter: Option<InspectionFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter = inspection_filter_from_input(filter)?;
        let count = commerce
            .quality()
            .count_inspections(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count inspections", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Get pending inspections
    #[napi]
    pub async fn get_pending_inspections(&self) -> Result<Vec<InspectionOutput>> {
        let commerce = self.commerce.get()?;
        let inspections = commerce
            .quality()
            .get_pending_inspections()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get pending inspections", e))?;
        Ok(inspections.into_iter().map(Into::into).collect())
    }

    /// Start an inspection
    #[napi]
    pub async fn start_inspection(&self, id: String) -> Result<InspectionOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let inspection = commerce
            .quality()
            .start_inspection(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to start inspection", e))?;
        Ok(inspection.into())
    }

    /// Complete an inspection
    #[napi]
    pub async fn complete_inspection(&self, id: String) -> Result<InspectionOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let inspection = commerce
            .quality()
            .complete_inspection(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to complete inspection", e))?;
        Ok(inspection.into())
    }

    /// Create a non-conformance report
    #[napi]
    pub async fn create_ncr(&self, input: CreateNcrInput) -> Result<NcrOutput> {
        let commerce = self.commerce.get()?;
        let ncr = commerce
            .quality()
            .create_ncr(stateset_core::CreateNonConformance {
                inspection_id: None,
                source: parse_ncr_source(&input.source)?,
                severity: parse_severity(&input.severity)?,
                sku: input.sku,
                lot_number: input.lot_number,
                serial_number: None,
                quantity_affected: money_input(
                    input.quantity_affected_exact.as_deref(),
                    input.quantity_affected,
                    "ncr quantity affected",
                )?,
                description: input.description,
                assigned_to: None,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create NCR", e))?;
        convert_output(ncr)
    }

    /// Get an NCR by ID
    #[napi]
    pub async fn get_ncr(&self, id: String) -> Result<Option<NcrOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let ncr = commerce
            .quality()
            .get_ncr(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get NCR", e))?;
        convert_optional_output(ncr)
    }

    /// Get an NCR by NCR number
    #[napi]
    pub async fn get_ncr_by_number(&self, number: String) -> Result<Option<NcrOutput>> {
        let commerce = self.commerce.get()?;
        let ncr = commerce
            .quality()
            .get_ncr_by_number(&number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get NCR by number", e))?;
        convert_optional_output(ncr)
    }

    /// List NCRs, optionally filtered/paginated.
    ///
    /// Calling with no argument keeps the previous behaviour (server default page size).
    #[napi]
    pub async fn list_ncrs(&self, filter: Option<NcrFilterInput>) -> Result<Vec<NcrOutput>> {
        let commerce = self.commerce.get()?;
        let filter = ncr_filter_from_input(filter)?;
        let ncrs = commerce
            .quality()
            .list_ncrs(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list NCRs", e))?;
        convert_outputs(ncrs)
    }

    /// Count NCRs matching an optional filter
    #[napi]
    pub async fn count_ncrs(&self, filter: Option<NcrFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter = ncr_filter_from_input(filter)?;
        let count = commerce
            .quality()
            .count_ncrs(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count NCRs", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Get open NCRs
    #[napi]
    pub async fn get_open_ncrs(&self) -> Result<Vec<NcrOutput>> {
        let commerce = self.commerce.get()?;
        let ncrs = commerce
            .quality()
            .get_open_ncrs()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get open NCRs", e))?;
        convert_outputs(ncrs)
    }

    /// Update an open NCR: root cause, actions, disposition, status and so on.
    /// Omitted fields are left unchanged. Setting `status: 'closed'` requires
    /// a disposition, already recorded or set in the same call.
    #[napi]
    pub async fn update_ncr(&self, id: String, input: UpdateNcrInput) -> Result<NcrOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let update = stateset_core::UpdateNonConformance {
            status: input.status.as_deref().map(parse_ncr_status).transpose()?,
            severity: input.severity.as_deref().map(parse_severity).transpose()?,
            root_cause: input.root_cause,
            corrective_action: input.corrective_action,
            preventive_action: input.preventive_action,
            disposition: input.disposition.as_deref().map(parse_disposition).transpose()?,
            disposition_quantity: optional_money_input(
                input.disposition_quantity_exact.as_deref(),
                input.disposition_quantity,
                "ncr disposition quantity",
            )?,
            assigned_to: input.assigned_to,
        };
        let ncr = commerce
            .quality()
            .update_ncr(uuid, update)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update NCR", e))?;
        convert_output(ncr)
    }

    /// Close an NCR. It must have a disposition (see `updateNcr`); an NCR
    /// without one is refused with a validation error. Re-closing a closed
    /// NCR is a no-op.
    #[napi]
    pub async fn close_ncr(&self, id: String) -> Result<NcrOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let ncr = commerce
            .quality()
            .close_ncr(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to close NCR", e))?;
        convert_output(ncr)
    }

    /// Cancel an NCR
    #[napi]
    pub async fn cancel_ncr(&self, id: String) -> Result<NcrOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "ncr_id")?;
        let ncr = commerce
            .quality()
            .cancel_ncr(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel NCR", e))?;
        convert_output(ncr)
    }

    /// Create a quality hold
    #[napi]
    pub async fn create_hold(&self, input: CreateQualityHoldInput) -> Result<QualityHoldOutput> {
        let commerce = self.commerce.get()?;
        let hold = commerce
            .quality()
            .create_hold(stateset_core::CreateQualityHold {
                sku: input.sku,
                lot_number: input.lot_number,
                serial_number: None,
                location_id: input.location_id,
                quantity: money_input(
                    input.quantity_held_exact.as_deref(),
                    input.quantity_held,
                    "quality hold quantity",
                )?,
                reason: input.reason,
                hold_type: parse_hold_type(&input.hold_type)?,
                ncr_id: None,
                inspection_id: None,
                placed_by: input.placed_by.unwrap_or_default(),
                expires_at: None,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create hold", e))?;
        convert_output(hold)
    }

    /// Get a quality hold by ID
    #[napi]
    pub async fn get_hold(&self, id: String) -> Result<Option<QualityHoldOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let hold = commerce
            .quality()
            .get_hold(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get hold", e))?;
        convert_optional_output(hold)
    }

    /// List quality holds, optionally filtered and paginated. No argument lists all.
    #[napi]
    pub async fn list_holds(
        &self,
        filter: Option<QualityHoldFilterInput>,
    ) -> Result<Vec<QualityHoldOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::QualityHoldFilter = filter.unwrap_or_default().try_into()?;
        let holds = commerce
            .quality()
            .list_holds(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list holds", e))?;
        convert_outputs(holds)
    }

    /// Release a quality hold
    #[napi]
    pub async fn release_hold(
        &self,
        id: String,
        released_by: String,
        notes: Option<String>,
    ) -> Result<QualityHoldOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let hold = commerce
            .quality()
            .release_hold(
                uuid,
                stateset_core::ReleaseQualityHold { released_by, release_notes: notes },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release hold", e))?;
        convert_output(hold)
    }

    /// Get all active holds
    #[napi]
    pub async fn get_active_holds(&self) -> Result<Vec<QualityHoldOutput>> {
        let commerce = self.commerce.get()?;
        let holds = commerce
            .quality()
            .get_active_holds()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get active holds", e))?;
        convert_outputs(holds)
    }

    /// Get active quality holds for a SKU
    #[napi]
    pub async fn get_active_holds_for_sku(&self, sku: String) -> Result<Vec<QualityHoldOutput>> {
        let commerce = self.commerce.get()?;
        let holds = commerce
            .quality()
            .get_active_holds_for_sku(&sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get active holds for SKU", e))?;
        convert_outputs(holds)
    }

    /// Get active quality holds for a lot number
    #[napi]
    pub async fn get_active_holds_for_lot(
        &self,
        lot_number: String,
    ) -> Result<Vec<QualityHoldOutput>> {
        let commerce = self.commerce.get()?;
        let holds = commerce
            .quality()
            .get_active_holds_for_lot(&lot_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get active holds for lot", e))?;
        convert_outputs(holds)
    }

    /// Count active holds
    #[napi]
    pub async fn count_active_holds(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .quality()
            .count_active_holds()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count holds", e))?;
        Ok(count as u32)
    }

    /// Create a defect code
    #[napi]
    pub async fn create_defect_code(
        &self,
        input: CreateDefectCodeInput,
    ) -> Result<DefectCodeOutput> {
        let commerce = self.commerce.get()?;
        let code = commerce
            .quality()
            .create_defect_code(stateset_core::CreateDefectCode {
                code: input.code,
                name: input.name,
                description: input.description,
                category: input.category,
                severity: parse_severity(&input.severity)?,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create defect code", e))?;
        Ok(code.into())
    }

    /// Get a defect code by code string
    #[napi]
    pub async fn get_defect_code(&self, code: String) -> Result<Option<DefectCodeOutput>> {
        let commerce = self.commerce.get()?;
        let defect = commerce
            .quality()
            .get_defect_code(&code)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get defect code", e))?;
        Ok(defect.map(Into::into))
    }

    /// List defect codes, optionally filtered by category
    #[napi]
    pub async fn list_defect_codes(
        &self,
        category: Option<String>,
    ) -> Result<Vec<DefectCodeOutput>> {
        let commerce = self.commerce.get()?;
        let defects = commerce
            .quality()
            .list_defect_codes(category.as_deref())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list defect codes", e))?;
        Ok(defects.into_iter().map(Into::into).collect())
    }

    /// Deactivate a defect code by ID
    #[napi]
    pub async fn deactivate_defect_code(&self, id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "defect_code_id")?;
        commerce
            .quality()
            .deactivate_defect_code(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to deactivate defect code", e))
    }
}
