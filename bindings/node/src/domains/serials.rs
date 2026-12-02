//! Serial Numbers API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Serial Numbers API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateSerialInput {
    pub serial: Option<String>,
    pub sku: String,
    pub lot_id: Option<String>,
    pub lot_number: Option<String>,
    pub location_id: Option<i32>,
    pub manufactured_at: Option<String>,
    pub notes: Option<String>,
    /// Optional JSON-encoded attributes object.
    pub attributes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SerialOutput {
    pub id: String,
    pub serial: String,
    pub sku: String,
    pub lot_id: Option<String>,
    #[napi(ts_type = "SerialStatus")]
    pub status: String,
    pub owner_id: Option<String>,
    pub location_id: Option<i32>,
    pub created_at: String,
}

impl From<stateset_core::SerialNumber> for SerialOutput {
    fn from(s: stateset_core::SerialNumber) -> Self {
        Self {
            id: s.id.to_string(),
            serial: s.serial,
            sku: s.sku,
            lot_id: s.lot_id.map(|id| id.to_string()),
            status: format!("{:?}", s.status),
            owner_id: s.current_owner_id.map(|id| id.to_string()),
            location_id: s.current_location_id,
            created_at: s.created_at.to_rfc3339(),
        }
    }
}

/// Optional filters for `Serials.list`. Every field is optional; an empty
/// object (or no argument) lists everything, unpaginated, as before.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct SerialFilterInput {
    pub serial: Option<String>,
    pub serial_prefix: Option<String>,
    pub sku: Option<String>,
    /// The rendered form (`InService`) or the engine's snake_case (`in_service`).
    #[napi(ts_type = "SerialStatusInput")]
    pub status: Option<String>,
    pub lot_id: Option<String>,
    pub lot_number: Option<String>,
    pub location_id: Option<i32>,
    pub owner_id: Option<String>,
    pub has_warranty: Option<bool>,
    /// RFC 3339 timestamp.
    pub manufactured_after: Option<String>,
    /// RFC 3339 timestamp.
    pub manufactured_before: Option<String>,
    /// RFC 3339 timestamp.
    pub sold_after: Option<String>,
    /// RFC 3339 timestamp.
    pub sold_before: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<SerialFilterInput> for stateset_core::SerialFilter {
    type Error = Error;

    fn try_from(f: SerialFilterInput) -> Result<Self> {
        Ok(Self {
            serial: f.serial,
            serial_prefix: f.serial_prefix,
            sku: f.sku,
            status: parse_optional_serde_enum(f.status, "serial status")?,
            lot_id: parse_optional_id(f.lot_id, "lot")?,
            lot_number: f.lot_number,
            location_id: f.location_id,
            owner_id: parse_optional_id(f.owner_id, "owner")?,
            has_warranty: f.has_warranty,
            manufactured_after: parse_optional_datetime(
                f.manufactured_after,
                "manufactured after",
            )?,
            manufactured_before: parse_optional_datetime(
                f.manufactured_before,
                "manufactured before",
            )?,
            sold_after: parse_optional_datetime(f.sold_after, "sold after")?,
            sold_before: parse_optional_datetime(f.sold_before, "sold before")?,
            limit: f.limit,
            offset: f.offset,
            ..Default::default()
        })
    }
}

fn parse_optional_serial_json(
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

fn create_serial_from_input(input: CreateSerialInput) -> Result<stateset_core::CreateSerialNumber> {
    Ok(stateset_core::CreateSerialNumber {
        serial: input.serial,
        sku: input.sku,
        lot_id: parse_optional_id::<uuid::Uuid>(input.lot_id, "lot")?,
        lot_number: input.lot_number,
        location_id: input.location_id,
        manufactured_at: parse_optional_datetime(input.manufactured_at, "manufactured at")?,
        notes: input.notes,
        attributes: parse_optional_serial_json(input.attributes, "attributes")?,
    })
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateSerialNumbersBulkInput {
    pub sku: String,
    pub quantity: i32,
    pub prefix: Option<String>,
    pub lot_id: Option<String>,
    pub lot_number: Option<String>,
    pub location_id: Option<i32>,
    pub manufactured_at: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateSerialInput {
    #[napi(ts_type = "SerialStatusInput")]
    pub status: Option<String>,
    pub location_id: Option<i32>,
    pub lot_id: Option<String>,
    pub warranty_id: Option<String>,
    pub notes: Option<String>,
    /// Optional JSON-encoded attributes object.
    pub attributes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ChangeSerialStatusInput {
    pub serial_id: String,
    #[napi(ts_type = "SerialStatusInput")]
    pub new_status: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub location_id: Option<i32>,
    pub owner_id: Option<String>,
    pub owner_type: Option<String>,
    pub performed_by: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ReserveSerialInput {
    pub serial_id: String,
    pub reference_type: String,
    pub reference_id: String,
    pub reserved_by: Option<String>,
    pub expires_in_seconds: Option<i64>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct MoveSerialInput {
    pub serial_id: String,
    pub to_location_id: i32,
    pub performed_by: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct TransferSerialOwnershipInput {
    pub serial_id: String,
    pub new_owner_id: String,
    pub new_owner_type: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct SerialHistoryFilterInput {
    pub serial_id: Option<String>,
    pub event_type: Option<String>,
    pub reference_type: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<SerialHistoryFilterInput> for stateset_core::SerialHistoryFilter {
    type Error = Error;

    fn try_from(f: SerialHistoryFilterInput) -> Result<Self> {
        Ok(Self {
            serial_id: parse_optional_id::<uuid::Uuid>(f.serial_id, "serial")?,
            event_type: parse_optional_enum(f.event_type, "serial event type")?,
            reference_type: f.reference_type,
            from_date: parse_optional_datetime(f.from_date, "from date")?,
            to_date: parse_optional_datetime(f.to_date, "to date")?,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SerialHistoryOutput {
    pub id: String,
    pub serial_id: String,
    pub event_type: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    #[napi(ts_type = "SerialStatus")]
    pub from_status: String,
    #[napi(ts_type = "SerialStatus")]
    pub to_status: String,
    pub from_location_id: Option<i32>,
    pub to_location_id: Option<i32>,
    pub from_owner_id: Option<String>,
    pub to_owner_id: Option<String>,
    pub performed_by: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::SerialHistory> for SerialHistoryOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SerialReservationOutput {
    pub id: String,
    pub serial_id: String,
    pub reference_type: String,
    pub reference_id: String,
    pub reserved_by: Option<String>,
    pub reserved_at: String,
    pub expires_at: Option<String>,
    pub confirmed_at: Option<String>,
    pub released_at: Option<String>,
}

impl From<stateset_core::SerialReservation> for SerialReservationOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WarrantyLookupStatusOutput {
    pub warranty_id: String,
    pub is_active: bool,
    pub expires_at: Option<String>,
    pub coverage_type: Option<String>,
}

impl From<stateset_core::WarrantyLookupStatus> for WarrantyLookupStatusOutput {
    fn from(w: stateset_core::WarrantyLookupStatus) -> Self {
        Self {
            warranty_id: w.warranty_id.to_string(),
            is_active: w.is_active,
            expires_at: w.expires_at.map(|dt| dt.to_rfc3339()),
            coverage_type: w.coverage_type,
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SerialLookupResultOutput {
    pub serial: SerialOutput,
    pub product_name: Option<String>,
    pub lot: Option<LotOutput>,
    pub warranty_status: Option<WarrantyLookupStatusOutput>,
    pub recent_history: Vec<SerialHistoryOutput>,
}

impl TryFrom<stateset_core::SerialLookupResult> for SerialLookupResultOutput {
    type Error = Error;

    fn try_from(r: stateset_core::SerialLookupResult) -> Result<Self> {
        Ok(Self {
            serial: r.serial.into(),
            product_name: r.product_name,
            lot: convert_optional_output(r.lot)?,
            warranty_status: r.warranty_status.map(Into::into),
            recent_history: r.recent_history.into_iter().map(Into::into).collect(),
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SerialValidationOutput {
    pub is_valid: bool,
    pub serial_id: Option<String>,
    #[napi(ts_type = "SerialStatus")]
    pub status: Option<String>,
    pub sku: Option<String>,
    pub error_message: Option<String>,
}

impl From<stateset_core::SerialValidation> for SerialValidationOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SerialBatchErrorOutput {
    pub index: u32,
    pub id: Option<String>,
    pub error: String,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SerialBatchResultOutput {
    pub succeeded: Vec<SerialOutput>,
    pub failed: Vec<SerialBatchErrorOutput>,
    pub total_attempted: u32,
    pub success_count: u32,
    pub failure_count: u32,
}

#[napi]
pub struct Serials {
    pub(crate) commerce: Handle,
}

#[napi]
impl Serials {
    /// Create a serial number
    #[napi]
    pub async fn create(&self, input: CreateSerialInput) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let serial = commerce
            .serials()
            .create(create_serial_from_input(input)?)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create serial", e))?;
        Ok(serial.into())
    }

    /// Create serial numbers in bulk for a SKU
    #[napi]
    pub async fn create_bulk(
        &self,
        input: CreateSerialNumbersBulkInput,
    ) -> Result<Vec<SerialOutput>> {
        let commerce = self.commerce.get()?;
        let serials = commerce
            .serials()
            .create_bulk(stateset_core::CreateSerialNumbersBulk {
                sku: input.sku,
                quantity: input.quantity,
                prefix: input.prefix,
                lot_id: parse_optional_id::<uuid::Uuid>(input.lot_id, "lot")?,
                lot_number: input.lot_number,
                location_id: input.location_id,
                manufactured_at: parse_optional_datetime(input.manufactured_at, "manufactured at")?,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to bulk create serials", e))?;
        Ok(serials.into_iter().map(Into::into).collect())
    }

    /// Get a serial by ID
    #[napi]
    pub async fn get(&self, id: String) -> Result<Option<SerialOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let serial = commerce
            .serials()
            .get(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get serial", e))?;
        Ok(serial.map(|s| s.into()))
    }

    /// Get a serial by serial number string
    #[napi]
    pub async fn get_by_serial(&self, serial: String) -> Result<Option<SerialOutput>> {
        let commerce = self.commerce.get()?;
        let s = commerce
            .serials()
            .get_by_serial(&serial)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get serial", e))?;
        Ok(s.map(|s| s.into()))
    }

    /// Update a serial number
    #[napi]
    pub async fn update(&self, id: String, input: UpdateSerialInput) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let serial = commerce
            .serials()
            .update(
                uuid,
                stateset_core::UpdateSerialNumber {
                    status: parse_optional_serde_enum(input.status, "serial status")?,
                    location_id: input.location_id,
                    lot_id: parse_optional_id::<uuid::Uuid>(input.lot_id, "lot")?,
                    warranty_id: parse_optional_id::<uuid::Uuid>(input.warranty_id, "warranty")?,
                    notes: input.notes,
                    attributes: parse_optional_serial_json(input.attributes, "attributes")?,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update serial", e))?;
        Ok(serial.into())
    }

    /// Delete a serial number
    #[napi]
    pub async fn delete(&self, id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        commerce
            .serials()
            .delete(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete serial", e))
    }

    /// List serials, optionally filtered and paginated. No argument lists all.
    #[napi]
    pub async fn list(&self, filter: Option<SerialFilterInput>) -> Result<Vec<SerialOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::SerialFilter = filter.unwrap_or_default().try_into()?;
        let serials = commerce
            .serials()
            .list(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list serials", e))?;
        Ok(serials.into_iter().map(|s| s.into()).collect())
    }

    /// Get available serials for a SKU
    #[napi]
    pub async fn get_available(&self, sku: String, limit: u32) -> Result<Vec<SerialOutput>> {
        let commerce = self.commerce.get()?;
        let serials = commerce
            .serials()
            .get_available(&sku, limit)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get available serials", e))?;
        Ok(serials.into_iter().map(|s| s.into()).collect())
    }

    /// Change the status of a serial number with optional context
    #[napi]
    pub async fn change_status(&self, input: ChangeSerialStatusInput) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let new_status: stateset_core::SerialStatus =
            parse_optional_serde_enum(Some(input.new_status), "serial status")?
                .ok_or_else(|| coded(ErrCode::Validation, "Serial status is required"))?;
        let serial = commerce
            .serials()
            .change_status(stateset_core::ChangeSerialStatus {
                serial_id: parse_uuid_str(&input.serial_id, "serial_id")?,
                new_status,
                reference_type: input.reference_type,
                reference_id: parse_optional_id::<uuid::Uuid>(input.reference_id, "reference")?,
                location_id: input.location_id,
                owner_id: parse_optional_id::<uuid::Uuid>(input.owner_id, "owner")?,
                owner_type: input.owner_type,
                performed_by: input.performed_by,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to change serial status", e))?;
        Ok(serial.into())
    }

    /// Mark a serial as sold
    #[napi]
    pub async fn mark_sold(
        &self,
        id: String,
        customer_id: String,
        order_id: Option<String>,
    ) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let uuid = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid serial UUID"))?;
        let cust_uuid =
            customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let order_uuid = parse_optional_id(order_id, "order")?;
        let serial = commerce
            .serials()
            .mark_sold(uuid, cust_uuid, order_uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark sold", e))?;
        Ok(serial.into())
    }

    /// Mark a serial as shipped
    #[napi]
    pub async fn mark_shipped(&self, id: String, shipment_id: String) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let ship_uuid = parse_uuid_str(&shipment_id, "shipment_id")?;
        let serial = commerce
            .serials()
            .mark_shipped(uuid, ship_uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark serial shipped", e))?;
        Ok(serial.into())
    }

    /// Mark a serial as returned
    #[napi]
    pub async fn mark_returned(&self, id: String, return_id: String) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let ret_uuid = parse_uuid_str(&return_id, "return_id")?;
        let serial = commerce
            .serials()
            .mark_returned(uuid, ret_uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark serial returned", e))?;
        Ok(serial.into())
    }

    /// Activate a serial number
    #[napi]
    pub async fn activate(&self, id: String) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let serial = commerce
            .serials()
            .activate(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to activate serial", e))?;
        Ok(serial.into())
    }

    /// Quarantine a serial
    #[napi]
    pub async fn quarantine(&self, id: String, reason: String) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let serial = commerce
            .serials()
            .quarantine(uuid, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to quarantine serial", e))?;
        Ok(serial.into())
    }

    /// Release a serial from quarantine
    #[napi]
    pub async fn release_quarantine(&self, id: String) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let serial = commerce
            .serials()
            .release_quarantine(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release serial quarantine", e))?;
        Ok(serial.into())
    }

    /// Quarantine all serials belonging to a lot; returns count quarantined
    #[napi]
    pub async fn quarantine_for_lot(&self, lot_id: String, reason: String) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let count = commerce
            .serials()
            .quarantine_for_lot(uuid, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to quarantine serials for lot", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Release quarantine on all serials belonging to a lot; returns count released
    #[napi]
    pub async fn release_quarantine_for_lot(&self, lot_id: String) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let count = commerce
            .serials()
            .release_quarantine_for_lot(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release lot serial quarantine", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Scrap a serial number
    #[napi]
    pub async fn scrap(&self, id: String, reason: String) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "serial_id")?;
        let serial = commerce
            .serials()
            .scrap(uuid, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to scrap serial", e))?;
        Ok(serial.into())
    }

    /// Reserve a serial number
    #[napi]
    pub async fn reserve(&self, input: ReserveSerialInput) -> Result<SerialReservationOutput> {
        let commerce = self.commerce.get()?;
        let res = commerce
            .serials()
            .reserve(stateset_core::ReserveSerialNumber {
                serial_id: parse_uuid_str(&input.serial_id, "serial_id")?,
                reference_type: input.reference_type,
                reference_id: parse_uuid_str(&input.reference_id, "reference_id")?,
                reserved_by: input.reserved_by,
                expires_in_seconds: input.expires_in_seconds,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to reserve serial", e))?;
        Ok(res.into())
    }

    /// Release a serial reservation
    #[napi]
    pub async fn release_reservation(&self, reservation_id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&reservation_id, "reservation_id")?;
        commerce
            .serials()
            .release_reservation(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release serial reservation", e))
    }

    /// Confirm a serial reservation
    #[napi]
    pub async fn confirm_reservation(&self, reservation_id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&reservation_id, "reservation_id")?;
        commerce
            .serials()
            .confirm_reservation(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to confirm serial reservation", e))
    }

    /// Get a serial reservation by ID
    #[napi]
    pub async fn get_reservation(
        &self,
        reservation_id: String,
    ) -> Result<Option<SerialReservationOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&reservation_id, "reservation_id")?;
        let res = commerce
            .serials()
            .get_reservation(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get serial reservation", e))?;
        Ok(res.map(Into::into))
    }

    /// Release expired serial reservations as of an optional RFC 3339 timestamp (defaults to now)
    #[napi]
    pub async fn release_expired_reservations(&self, now: Option<String>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let ts = parse_optional_datetime(now, "now")?.unwrap_or_else(chrono::Utc::now);
        let count = commerce
            .serials()
            .release_expired_reservations(ts)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release expired reservations", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Move a serial number to another warehouse location
    #[napi]
    pub async fn move_serial(&self, input: MoveSerialInput) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let serial = commerce
            .serials()
            .move_serial(stateset_core::MoveSerial {
                serial_id: parse_uuid_str(&input.serial_id, "serial_id")?,
                to_location_id: input.to_location_id,
                performed_by: input.performed_by,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to move serial", e))?;
        Ok(serial.into())
    }

    /// Transfer ownership of a serial number
    #[napi]
    pub async fn transfer_ownership(
        &self,
        input: TransferSerialOwnershipInput,
    ) -> Result<SerialOutput> {
        let commerce = self.commerce.get()?;
        let serial = commerce
            .serials()
            .transfer_ownership(stateset_core::TransferSerialOwnership {
                serial_id: parse_uuid_str(&input.serial_id, "serial_id")?,
                new_owner_id: parse_uuid_str(&input.new_owner_id, "new_owner_id")?,
                new_owner_type: input.new_owner_type,
                reference_type: input.reference_type,
                reference_id: parse_optional_id::<uuid::Uuid>(input.reference_id, "reference")?,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to transfer serial ownership", e))?;
        Ok(serial.into())
    }

    /// Get lifecycle history for a serial number
    #[napi]
    pub async fn get_history(
        &self,
        serial_id: String,
        filter: Option<SerialHistoryFilterInput>,
    ) -> Result<Vec<SerialHistoryOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&serial_id, "serial_id")?;
        let filter: stateset_core::SerialHistoryFilter = filter.unwrap_or_default().try_into()?;
        let history = commerce
            .serials()
            .get_history(uuid, filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get serial history", e))?;
        Ok(history.into_iter().map(Into::into).collect())
    }

    /// Look up rich details (serial, lot, warranty, history) by serial string
    #[napi]
    pub async fn lookup(&self, serial: String) -> Result<Option<SerialLookupResultOutput>> {
        let commerce = self.commerce.get()?;
        let res = commerce
            .serials()
            .lookup(&serial)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to lookup serial", e))?;
        convert_optional_output(res)
    }

    /// Validate a serial number string
    #[napi]
    pub async fn validate(&self, serial: String) -> Result<SerialValidationOutput> {
        let commerce = self.commerce.get()?;
        let res = commerce
            .serials()
            .validate(&serial)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to validate serial", e))?;
        Ok(res.into())
    }

    /// List serials belonging to a lot
    #[napi]
    pub async fn get_for_lot(&self, lot_id: String) -> Result<Vec<SerialOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&lot_id, "lot_id")?;
        let serials = commerce
            .serials()
            .get_for_lot(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get serials for lot", e))?;
        Ok(serials.into_iter().map(Into::into).collect())
    }

    /// List serials owned by a customer
    #[napi]
    pub async fn get_for_customer(&self, customer_id: String) -> Result<Vec<SerialOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&customer_id, "customer_id")?;
        let serials = commerce
            .serials()
            .get_for_customer(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get serials for customer", e))?;
        Ok(serials.into_iter().map(Into::into).collect())
    }

    /// Create multiple serials in a batch
    #[napi]
    pub async fn create_batch(
        &self,
        inputs: Vec<CreateSerialInput>,
    ) -> Result<SerialBatchResultOutput> {
        let commerce = self.commerce.get()?;
        let core_inputs =
            inputs.into_iter().map(create_serial_from_input).collect::<Result<Vec<_>>>()?;
        let res = commerce
            .serials()
            .create_batch(core_inputs)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create serials batch", e))?;
        Ok(SerialBatchResultOutput {
            succeeded: res.succeeded.into_iter().map(Into::into).collect(),
            failed: res
                .failed
                .into_iter()
                .map(|err| SerialBatchErrorOutput {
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

    /// Get multiple serials by IDs
    #[napi]
    pub async fn get_batch(&self, ids: Vec<String>) -> Result<Vec<SerialOutput>> {
        let commerce = self.commerce.get()?;
        let uuids = parse_id_list::<uuid::Uuid>(Some(ids), "serial")?.unwrap_or_default();
        let serials = commerce
            .serials()
            .get_batch(uuids)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get serials batch", e))?;
        Ok(serials.into_iter().map(Into::into).collect())
    }

    /// Get multiple serials by serial number strings
    #[napi]
    pub async fn get_batch_by_serial(&self, serials: Vec<String>) -> Result<Vec<SerialOutput>> {
        let commerce = self.commerce.get()?;
        let found = commerce
            .serials()
            .get_batch_by_serial(serials)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get serials by number batch", e))?;
        Ok(found.into_iter().map(Into::into).collect())
    }

    /// Check if a serial is available
    #[napi]
    pub async fn is_available(&self, serial: String) -> Result<bool> {
        let commerce = self.commerce.get()?;
        let available = commerce
            .serials()
            .is_available(&serial)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to check availability", e))?;
        Ok(available)
    }

    /// Check if a serial can be shipped
    #[napi]
    pub async fn can_ship(&self, serial: String) -> Result<bool> {
        let commerce = self.commerce.get()?;
        commerce
            .serials()
            .can_ship(&serial)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to check if serial can ship", e))
    }

    /// Count serials
    #[napi]
    pub async fn count(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .serials()
            .count(Default::default())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count serials", e))?;
        Ok(count as u32)
    }
}
