//! Lots/Batch Tracking API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Lots/Batch Tracking API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateLotInput {
    pub lot_number: Option<String>,
    pub sku: String,
    pub quantity_produced: Option<f64>,
    /// Exact decimal quantity, preferred when present.
    pub quantity_produced_exact: Option<String>,
    pub production_date: Option<String>,
    pub expiration_date: Option<String>,
    pub best_before_date: Option<String>,
    pub supplier_lot_number: Option<String>,
    pub supplier_id: Option<String>,
    pub work_order_id: Option<String>,
    pub purchase_order_id: Option<String>,
    pub cost_per_unit: Option<String>,
    /// Optional JSON-encoded attributes object.
    pub attributes: Option<String>,
    pub notes: Option<String>,
    /// Warehouse receiving the initial stock into its unassigned location.
    pub initial_location_id: Option<i32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LotOutput {
    pub id: String,
    pub lot_number: String,
    pub sku: String,
    pub quantity_produced: f64,
    pub quantity_available: f64,
    pub quantity_reserved: f64,
    #[napi(ts_type = "LotStatus")]
    pub status: String,
    pub production_date: Option<String>,
    pub expiration_date: Option<String>,
    pub created_at: String,
}

impl TryFrom<stateset_core::Lot> for LotOutput {
    type Error = Error;

    fn try_from(l: stateset_core::Lot) -> Result<Self> {
        let qty_available = l.quantity_available();
        Ok(Self {
            id: l.id.to_string(),
            lot_number: l.lot_number,
            sku: l.sku,
            quantity_produced: to_f64_checked(l.quantity_produced, "lot quantity produced")?,
            quantity_available: to_f64_checked(qty_available, "lot quantity available")?,
            quantity_reserved: to_f64_checked(l.quantity_reserved, "lot quantity reserved")?,
            status: format!("{:?}", l.status),
            production_date: Some(l.production_date.to_rfc3339()),
            expiration_date: l.expiration_date.map(|d| d.to_rfc3339()),
            created_at: l.created_at.to_rfc3339(),
        })
    }
}

/// Optional filters for `Lots.list`. Every field is optional; an empty object
/// (or no argument) lists everything, unpaginated, as before.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct LotFilterInput {
    pub sku: Option<String>,
    pub lot_number: Option<String>,
    /// The rendered form (`OnHold`) or the engine's snake_case (`on_hold`).
    #[napi(ts_type = "LotStatusInput")]
    pub status: Option<String>,
    pub supplier_id: Option<String>,
    pub work_order_id: Option<String>,
    pub purchase_order_id: Option<String>,
    /// RFC 3339 timestamp.
    pub expiring_before: Option<String>,
    /// RFC 3339 timestamp.
    pub expiring_after: Option<String>,
    pub has_quantity: Option<bool>,
    pub location_id: Option<i32>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<LotFilterInput> for stateset_core::LotFilter {
    type Error = Error;

    fn try_from(f: LotFilterInput) -> Result<Self> {
        Ok(Self {
            sku: f.sku,
            lot_number: f.lot_number,
            status: parse_optional_serde_enum(f.status, "lot status")?,
            supplier_id: parse_optional_id(f.supplier_id, "supplier")?,
            work_order_id: parse_optional_id(f.work_order_id, "work order")?,
            purchase_order_id: parse_optional_id(f.purchase_order_id, "purchase order")?,
            expiring_before: parse_optional_datetime(f.expiring_before, "expiring before")?,
            expiring_after: parse_optional_datetime(f.expiring_after, "expiring after")?,
            has_quantity: f.has_quantity,
            location_id: f.location_id,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

/// `OnHold` -> `on_hold`, `on-hold` -> `on_hold`, `ON_HOLD` -> `on_hold`.
///
/// Most outputs in these domains render the Rust `Debug` form of an enum
/// (`PartiallyFulfilled`), while the engine parses snake_case
/// (`partially_fulfilled`). A caller who filters by a value it just read
/// back should not have to re-spell it, so filter inputs accept both.
pub(crate) fn snake_case_token(s: &str) -> String {
    let s = s.trim();
    let mut out = String::with_capacity(s.len() + 4);
    let mut prev_lower_or_digit = false;
    for ch in s.chars() {
        if ch == '-' || ch == ' ' {
            out.push('_');
            prev_lower_or_digit = false;
        } else if ch.is_ascii_uppercase() {
            if prev_lower_or_digit {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower_or_digit = false;
        } else {
            out.push(ch);
            prev_lower_or_digit = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        }
    }
    out
}

/// The `VALIDATION` error for a hand-written enum parser whose input matched
/// no accepted spelling. The message lists every spelling so the caller can
/// correct the call; nothing is ever mapped onto a default variant.
pub(crate) fn unknown_variant(what: &str, value: &str, expected: &[&str]) -> napi::Error {
    coded(
        ErrCode::Validation,
        format!("Invalid {what} '{value}'; expected one of: {}", expected.join(", ")),
    )
}

/// Parse an optional enumeration filter through the engine's `FromStr`,
/// accepting the rendered form as well (see [`snake_case_token`]). A value
/// that matches neither is refused with `VALIDATION`; nothing is dropped.
pub(crate) fn parse_optional_enum<T: FromStr>(
    value: Option<String>,
    what: &str,
) -> Result<Option<T>> {
    value
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            s.trim()
                .parse::<T>()
                .or_else(|_| snake_case_token(&s).parse::<T>())
                .map_err(|_| coded(ErrCode::Validation, format!("Invalid {what} '{s}'")))
        })
        .transpose()
}

/// [`parse_optional_enum`] for engine enums that only deserialise through
/// serde (`snake_case`), such as `LotStatus` and `SerialStatus`.
pub(crate) fn parse_optional_serde_enum<T: serde::de::DeserializeOwned>(
    value: Option<String>,
    what: &str,
) -> Result<Option<T>> {
    value
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            serde_json::from_value::<T>(serde_json::Value::String(snake_case_token(&s)))
                .map_err(|_| coded(ErrCode::Validation, format!("Invalid {what} '{s}'")))
        })
        .transpose()
}

fn parse_optional_lot_json(
    value: Option<String>,
    field: &str,
) -> Result<Option<serde_json::Value>> {
    value
        .map(|raw| {
            serde_json::from_str::<serde_json::Value>(&raw)
                .map_err(|e| coded(ErrCode::Validation, format!("Invalid {field} JSON: {e}")))
        })
        .transpose()
}

fn create_lot_from_input(input: CreateLotInput) -> Result<stateset_core::CreateLot> {
    Ok(stateset_core::CreateLot {
        lot_number: input.lot_number,
        sku: input.sku,
        quantity: money_input(
            input.quantity_produced_exact.as_deref(),
            input.quantity_produced,
            "lot quantity produced",
        )?,
        production_date: parse_optional_datetime(input.production_date, "production date")?,
        expiration_date: parse_optional_datetime(input.expiration_date, "expiration date")?,
        best_before_date: parse_optional_datetime(input.best_before_date, "best before date")?,
        supplier_lot: input.supplier_lot_number,
        supplier_id: parse_optional_id::<uuid::Uuid>(input.supplier_id, "supplier")?,
        work_order_id: parse_optional_id::<uuid::Uuid>(input.work_order_id, "work order")?,
        purchase_order_id: parse_optional_id::<uuid::Uuid>(
            input.purchase_order_id,
            "purchase order",
        )?,
        cost_per_unit: parse_optional_decimal_str(input.cost_per_unit, "cost_per_unit")?,
        attributes: parse_optional_lot_json(input.attributes, "attributes")?,
        notes: input.notes,
        initial_location_id: input.initial_location_id,
    })
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateLotInput {
    #[napi(ts_type = "LotStatusInput")]
    pub status: Option<String>,
    pub expiration_date: Option<String>,
    pub best_before_date: Option<String>,
    pub cost_per_unit: Option<String>,
    /// Optional JSON-encoded attributes object.
    pub attributes: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct AdjustLotInput {
    pub lot_id: String,
    pub quantity_change: String,
    pub reason: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub location_id: Option<i32>,
    pub performed_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ConsumeLotInput {
    pub lot_id: String,
    pub quantity: String,
    pub reference_type: String,
    pub reference_id: String,
    pub location_id: Option<i32>,
    pub performed_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ReserveLotInput {
    pub lot_id: String,
    pub quantity: String,
    pub reference_type: String,
    pub reference_id: String,
    pub expires_in_seconds: Option<i64>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct TransferLotInput {
    pub lot_id: String,
    pub quantity: String,
    pub from_location_id: i32,
    pub to_location_id: i32,
    pub reason: Option<String>,
    pub performed_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SplitLotInput {
    pub lot_id: String,
    pub quantity: String,
    pub new_lot_number: Option<String>,
    pub reason: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct MergeLotsInput {
    pub source_lot_ids: Vec<String>,
    pub target_lot_number: Option<String>,
    pub reason: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct AddLotCertificateInput {
    pub lot_id: String,
    pub certificate_type: String,
    pub certificate_number: Option<String>,
    pub document_url: Option<String>,
    pub issued_by: Option<String>,
    pub issued_at: Option<String>,
    pub expires_at: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LotTransactionOutput {
    pub id: String,
    pub lot_id: String,
    pub transaction_type: String,
    pub quantity: String,
    pub reference_type: String,
    pub reference_id: String,
    pub from_location_id: Option<i32>,
    pub to_location_id: Option<i32>,
    pub reason: Option<String>,
    pub performed_by: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::LotTransaction> for LotTransactionOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LotCertificateOutput {
    pub id: String,
    pub lot_id: String,
    pub certificate_type: String,
    pub certificate_number: Option<String>,
    pub document_url: Option<String>,
    pub issued_by: Option<String>,
    pub issued_at: Option<String>,
    pub expires_at: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::LotCertificate> for LotCertificateOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LotLocationOutput {
    pub lot_id: String,
    pub location_id: i32,
    pub quantity: String,
    pub updated_at: String,
}

impl From<stateset_core::LotLocation> for LotLocationOutput {
    fn from(l: stateset_core::LotLocation) -> Self {
        Self {
            lot_id: l.lot_id.to_string(),
            location_id: l.location_id,
            quantity: l.quantity.to_string(),
            updated_at: l.updated_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LotGenealogyLinkOutput {
    pub child_lot_id: String,
    pub parent_lot_id: String,
    pub parent_lot_number: String,
    pub child_lot_number: String,
    pub relationship: String,
    pub quantity: String,
    pub created_at: String,
}

impl From<stateset_core::LotGenealogyLink> for LotGenealogyLinkOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct TraceNodeOutput {
    pub node_type: String,
    pub node_id: String,
    pub reference_number: Option<String>,
    pub lot_number: Option<String>,
    pub serial_number: Option<String>,
    pub quantity: String,
    pub timestamp: String,
    pub entity_name: Option<String>,
}

impl From<stateset_core::TraceNode> for TraceNodeOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct TraceabilityResultOutput {
    pub lot: LotOutput,
    pub upstream: Vec<TraceNodeOutput>,
    pub downstream: Vec<TraceNodeOutput>,
}

impl TryFrom<stateset_core::TraceabilityResult> for TraceabilityResultOutput {
    type Error = Error;

    fn try_from(r: stateset_core::TraceabilityResult) -> Result<Self> {
        Ok(Self {
            lot: convert_output(r.lot)?,
            upstream: r.upstream.into_iter().map(Into::into).collect(),
            downstream: r.downstream.into_iter().map(Into::into).collect(),
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LotBatchErrorOutput {
    pub index: u32,
    pub id: Option<String>,
    pub error: String,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LotBatchResultOutput {
    pub succeeded: Vec<LotOutput>,
    pub failed: Vec<LotBatchErrorOutput>,
    pub total_attempted: u32,
    pub success_count: u32,
    pub failure_count: u32,
}

#[napi]
pub struct Lots {
    pub(crate) commerce: Handle,
}

#[napi]
impl Lots {
    /// Create a new lot
    #[napi]
    pub async fn create(&self, input: CreateLotInput) -> Result<LotOutput> {
        let commerce = self.commerce.get()?;
        let lot = commerce
            .lots()
            .create(create_lot_from_input(input)?)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create lot", e))?;
        convert_output(lot)
    }

    /// Get a lot by ID
    #[napi]
    pub async fn get(&self, id: String) -> Result<Option<LotOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let lot = commerce
            .lots()
            .get(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get lot", e))?;
        convert_optional_output(lot)
    }

    /// Get a lot by lot number
    #[napi]
    pub async fn get_by_number(&self, lot_number: String) -> Result<Option<LotOutput>> {
        let commerce = self.commerce.get()?;
        let lot = commerce
            .lots()
            .get_by_number(&lot_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get lot", e))?;
        convert_optional_output(lot)
    }

    /// Update a lot
    #[napi]
    pub async fn update(&self, id: String, input: UpdateLotInput) -> Result<LotOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "lot_id")?;
        let lot = commerce
            .lots()
            .update(
                uuid,
                stateset_core::UpdateLot {
                    status: parse_optional_serde_enum(input.status, "lot status")?,
                    expiration_date: parse_optional_datetime(
                        input.expiration_date,
                        "expiration date",
                    )?,
                    best_before_date: parse_optional_datetime(
                        input.best_before_date,
                        "best before date",
                    )?,
                    cost_per_unit: parse_optional_decimal_str(
                        input.cost_per_unit,
                        "cost_per_unit",
                    )?,
                    attributes: parse_optional_lot_json(input.attributes, "attributes")?,
                    notes: input.notes,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update lot", e))?;
        convert_output(lot)
    }

    /// Delete a lot
    #[napi]
    pub async fn delete(&self, id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "lot_id")?;
        commerce.lots().delete(uuid).map_err(|e| wrap(ErrCode::Internal, "Failed to delete lot", e))
    }

    /// List lots, optionally filtered and paginated. No argument lists all.
    #[napi]
    pub async fn list(&self, filter: Option<LotFilterInput>) -> Result<Vec<LotOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::LotFilter = filter.unwrap_or_default().try_into()?;
        let lots = commerce
            .lots()
            .list(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list lots", e))?;
        convert_outputs(lots)
    }

    /// Adjust lot quantity (signed decimal change)
    #[napi]
    pub async fn adjust(&self, input: AdjustLotInput) -> Result<LotTransactionOutput> {
        let commerce = self.commerce.get()?;
        let tx = commerce
            .lots()
            .adjust(stateset_core::AdjustLot {
                lot_id: parse_uuid_str(&input.lot_id, "lot_id")?,
                quantity_change: parse_decimal_str(&input.quantity_change, "quantity_change")?,
                reason: input.reason,
                reference_type: input.reference_type,
                reference_id: parse_optional_id::<uuid::Uuid>(input.reference_id, "reference")?,
                location_id: input.location_id,
                performed_by: input.performed_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to adjust lot", e))?;
        Ok(tx.into())
    }

    /// Consume quantity from a lot
    #[napi]
    pub async fn consume(&self, input: ConsumeLotInput) -> Result<LotTransactionOutput> {
        let commerce = self.commerce.get()?;
        let tx = commerce
            .lots()
            .consume(stateset_core::ConsumeLot {
                lot_id: parse_uuid_str(&input.lot_id, "lot_id")?,
                quantity: parse_decimal_str(&input.quantity, "quantity")?,
                reference_type: input.reference_type,
                reference_id: parse_uuid_str(&input.reference_id, "reference_id")?,
                location_id: input.location_id,
                performed_by: input.performed_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to consume lot", e))?;
        Ok(tx.into())
    }

    /// Reserve quantity from a lot; returns reservation UUID
    #[napi]
    pub async fn reserve(&self, input: ReserveLotInput) -> Result<String> {
        let commerce = self.commerce.get()?;
        let res_id = commerce
            .lots()
            .reserve(stateset_core::ReserveLot {
                lot_id: parse_uuid_str(&input.lot_id, "lot_id")?,
                quantity: parse_decimal_str(&input.quantity, "quantity")?,
                reference_type: input.reference_type,
                reference_id: parse_uuid_str(&input.reference_id, "reference_id")?,
                expires_in_seconds: input.expires_in_seconds,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to reserve lot", e))?;
        Ok(res_id.to_string())
    }

    /// Release a lot reservation
    #[napi]
    pub async fn release_reservation(&self, reservation_id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&reservation_id, "reservation_id")?;
        commerce
            .lots()
            .release_reservation(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release lot reservation", e))
    }

    /// Confirm (consume) a lot reservation
    #[napi]
    pub async fn confirm_reservation(
        &self,
        reservation_id: String,
    ) -> Result<LotTransactionOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&reservation_id, "reservation_id")?;
        let tx = commerce
            .lots()
            .confirm_reservation(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to confirm lot reservation", e))?;
        Ok(tx.into())
    }

    /// Transfer lot quantity between warehouse locations
    #[napi]
    pub async fn transfer(&self, input: TransferLotInput) -> Result<LotTransactionOutput> {
        let commerce = self.commerce.get()?;
        let tx = commerce
            .lots()
            .transfer(stateset_core::TransferLot {
                lot_id: parse_uuid_str(&input.lot_id, "lot_id")?,
                quantity: parse_decimal_str(&input.quantity, "quantity")?,
                from_location_id: input.from_location_id,
                to_location_id: input.to_location_id,
                reason: input.reason,
                performed_by: input.performed_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to transfer lot", e))?;
        Ok(tx.into())
    }

    /// Split a lot into a new child lot
    #[napi]
    pub async fn split(&self, input: SplitLotInput) -> Result<LotOutput> {
        let commerce = self.commerce.get()?;
        let lot = commerce
            .lots()
            .split(stateset_core::SplitLot {
                lot_id: parse_uuid_str(&input.lot_id, "lot_id")?,
                quantity: parse_decimal_str(&input.quantity, "quantity")?,
                new_lot_number: input.new_lot_number,
                reason: input.reason,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to split lot", e))?;
        convert_output(lot)
    }

    /// Merge multiple source lots into a new target lot
    #[napi]
    pub async fn merge(&self, input: MergeLotsInput) -> Result<LotOutput> {
        let commerce = self.commerce.get()?;
        let source_lot_ids =
            parse_id_list::<uuid::Uuid>(Some(input.source_lot_ids), "source_lot_ids")?
                .unwrap_or_default();
        let lot = commerce
            .lots()
            .merge(stateset_core::MergeLots {
                source_lot_ids,
                target_lot_number: input.target_lot_number,
                reason: input.reason,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to merge lots", e))?;
        convert_output(lot)
    }

    /// Add a certificate (COA, COC, MSDS, etc.) to a lot
    #[napi]
    pub async fn add_certificate(
        &self,
        input: AddLotCertificateInput,
    ) -> Result<LotCertificateOutput> {
        let commerce = self.commerce.get()?;
        let certificate_type = parse_optional_enum::<stateset_core::CertificateType>(
            Some(input.certificate_type),
            "certificate type",
        )?
        .ok_or_else(|| coded(ErrCode::Validation, "Certificate type is required"))?;
        let cert = commerce
            .lots()
            .add_certificate(stateset_core::AddLotCertificate {
                lot_id: parse_uuid_str(&input.lot_id, "lot_id")?,
                certificate_type,
                certificate_number: input.certificate_number,
                document_url: input.document_url,
                issued_by: input.issued_by,
                issued_at: parse_optional_datetime(input.issued_at, "issued at")?,
                expires_at: parse_optional_datetime(input.expires_at, "expires at")?,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to add lot certificate", e))?;
        Ok(cert.into())
    }

    /// Get certificates for a lot
    #[napi]
    pub async fn get_certificates(&self, lot_id: String) -> Result<Vec<LotCertificateOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let certs = commerce
            .lots()
            .get_certificates(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get lot certificates", e))?;
        Ok(certs.into_iter().map(Into::into).collect())
    }

    /// Delete a lot certificate
    #[napi]
    pub async fn delete_certificate(&self, certificate_id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&certificate_id, "certificate_id")?;
        commerce
            .lots()
            .delete_certificate(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete lot certificate", e))
    }

    /// Get warehouse locations holding stock of a lot
    #[napi]
    pub async fn get_locations(&self, lot_id: String) -> Result<Vec<LotLocationOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let locs = commerce
            .lots()
            .get_locations(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get lot locations", e))?;
        Ok(locs.into_iter().map(Into::into).collect())
    }

    /// Get quantity of a lot at a specific location (exact decimal string)
    #[napi]
    pub async fn get_quantity_at_location(
        &self,
        lot_id: String,
        location_id: i32,
    ) -> Result<Option<String>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let qty = commerce
            .lots()
            .get_quantity_at_location(uuid, location_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get lot quantity at location", e))?;
        Ok(qty.map(|d| d.to_string()))
    }

    /// Get parent lots in genealogy
    #[napi]
    pub async fn get_parents(&self, lot_id: String) -> Result<Vec<LotGenealogyLinkOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let links = commerce
            .lots()
            .get_parents(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get lot parents", e))?;
        Ok(links.into_iter().map(Into::into).collect())
    }

    /// Get child lots in genealogy
    #[napi]
    pub async fn get_children(&self, lot_id: String) -> Result<Vec<LotGenealogyLinkOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let links = commerce
            .lots()
            .get_children(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get lot children", e))?;
        Ok(links.into_iter().map(Into::into).collect())
    }

    /// Get transactions for a lot
    #[napi]
    pub async fn get_transactions(
        &self,
        lot_id: String,
        limit: Option<u32>,
    ) -> Result<Vec<LotTransactionOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let txs = commerce
            .lots()
            .get_transactions(uuid, limit.unwrap_or(100))
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get lot transactions", e))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    /// Trace full upstream and downstream genealogy of a lot
    #[napi]
    pub async fn trace(&self, lot_id: String) -> Result<TraceabilityResultOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let result = commerce
            .lots()
            .trace(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to trace lot", e))?;
        convert_output(result)
    }

    /// Expire all past-expiration lots; returns count expired
    #[napi]
    pub async fn expire_lots(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .lots()
            .expire_lots()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to expire lots", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Release expired lot reservations as of an optional RFC 3339 timestamp (defaults to now)
    #[napi]
    pub async fn release_expired_reservations(&self, now: Option<String>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let ts = parse_optional_datetime(now, "now")?.unwrap_or_else(chrono::Utc::now);
        let count = commerce
            .lots()
            .release_expired_reservations(ts)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release expired reservations", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Create multiple lots in a batch
    #[napi]
    pub async fn create_batch(&self, inputs: Vec<CreateLotInput>) -> Result<LotBatchResultOutput> {
        let commerce = self.commerce.get()?;
        let core_inputs =
            inputs.into_iter().map(create_lot_from_input).collect::<Result<Vec<_>>>()?;
        let res = commerce
            .lots()
            .create_batch(core_inputs)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create lots batch", e))?;
        Ok(LotBatchResultOutput {
            succeeded: convert_outputs(res.succeeded)?,
            failed: res
                .failed
                .into_iter()
                .map(|err| LotBatchErrorOutput {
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

    /// Get multiple lots by IDs
    #[napi]
    pub async fn get_batch(&self, ids: Vec<String>) -> Result<Vec<LotOutput>> {
        let commerce = self.commerce.get()?;
        let uuids = parse_id_list::<uuid::Uuid>(Some(ids), "lot")?.unwrap_or_default();
        let lots = commerce
            .lots()
            .get_batch(uuids)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get lots batch", e))?;
        convert_outputs(lots)
    }

    /// Get active lots for a SKU
    #[napi]
    pub async fn get_active_lots(&self, sku: String) -> Result<Vec<LotOutput>> {
        let commerce = self.commerce.get()?;
        let lots = commerce
            .lots()
            .get_active_lots(&sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get active lots", e))?;
        convert_outputs(lots)
    }

    /// Get available lots for a SKU (FIFO order)
    #[napi]
    pub async fn get_available_lots_for_sku(&self, sku: String) -> Result<Vec<LotOutput>> {
        let commerce = self.commerce.get()?;
        let lots = commerce
            .lots()
            .get_available_lots_for_sku(&sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get available lots", e))?;
        convert_outputs(lots)
    }

    /// Quarantine a lot
    #[napi]
    pub async fn quarantine(&self, id: String, reason: String) -> Result<LotOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let lot = commerce
            .lots()
            .quarantine(uuid, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to quarantine lot", e))?;
        convert_output(lot)
    }

    /// Release a lot from quarantine
    #[napi]
    pub async fn release_quarantine(&self, id: String) -> Result<LotOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let lot = commerce
            .lots()
            .release_quarantine(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release lot", e))?;
        convert_output(lot)
    }

    /// Get expiring lots within days
    #[napi]
    pub async fn get_expiring_lots(&self, days: i32) -> Result<Vec<LotOutput>> {
        let commerce = self.commerce.get()?;
        let lots = commerce
            .lots()
            .get_expiring_lots(days)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get expiring lots", e))?;
        convert_outputs(lots)
    }

    /// Get expired lots
    #[napi]
    pub async fn get_expired_lots(&self) -> Result<Vec<LotOutput>> {
        let commerce = self.commerce.get()?;
        let lots = commerce
            .lots()
            .get_expired_lots()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get expired lots", e))?;
        convert_outputs(lots)
    }

    /// Get quarantined lots
    #[napi]
    pub async fn get_quarantined(&self) -> Result<Vec<LotOutput>> {
        let commerce = self.commerce.get()?;
        let lots = commerce
            .lots()
            .get_quarantined()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get quarantined lots", e))?;
        convert_outputs(lots)
    }

    /// Count lots
    #[napi]
    pub async fn count(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .lots()
            .count(Default::default())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count lots", e))?;
        Ok(count as u32)
    }
}
