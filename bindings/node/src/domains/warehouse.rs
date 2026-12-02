//! Warehouse API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Warehouse API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateWarehouseInput {
    pub code: String,
    pub name: String,
    #[napi(ts_type = "WarehouseTypeInput")]
    pub warehouse_type: Option<String>,
    pub timezone: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WarehouseOutput {
    pub id: i32,
    pub code: String,
    pub name: String,
    #[napi(ts_type = "WarehouseType")]
    pub warehouse_type: String,
    pub is_active: bool,
    pub timezone: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::Warehouse> for WarehouseOutput {
    fn from(w: stateset_core::Warehouse) -> Self {
        Self {
            id: w.id,
            code: w.code,
            name: w.name,
            warehouse_type: format!("{:?}", w.warehouse_type),
            is_active: w.is_active,
            timezone: w.timezone,
            created_at: w.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateLocationInput {
    pub warehouse_id: i32,
    pub code: Option<String>,
    #[napi(ts_type = "WarehouseLocationTypeInput")]
    pub location_type: String,
    pub zone: Option<String>,
    pub aisle: Option<String>,
    pub rack: Option<String>,
    pub level: Option<String>,
    pub bin: Option<String>,
    pub max_weight_kg: Option<String>,
    pub max_volume_m3: Option<String>,
    pub is_pickable: Option<bool>,
    pub is_receivable: Option<bool>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LocationOutput {
    pub id: i32,
    pub warehouse_id: i32,
    pub code: String,
    #[napi(ts_type = "WarehouseLocationType")]
    pub location_type: String,
    pub zone: Option<String>,
    pub aisle: Option<String>,
    pub rack: Option<String>,
    pub bin: Option<String>,
    pub is_active: bool,
    pub is_pickable: bool,
    pub is_receivable: bool,
}

impl From<stateset_core::Location> for LocationOutput {
    fn from(l: stateset_core::Location) -> Self {
        Self {
            id: l.id,
            warehouse_id: l.warehouse_id,
            code: l.code,
            location_type: format!("{:?}", l.location_type),
            zone: l.zone,
            aisle: l.aisle,
            rack: l.rack,
            bin: l.bin,
            is_active: l.is_active,
            is_pickable: l.is_pickable,
            is_receivable: l.is_receivable,
        }
    }
}

pub(crate) fn parse_warehouse_type(s: &str) -> Result<stateset_core::WarehouseType> {
    Ok(match s.to_lowercase().as_str() {
        "distribution" => stateset_core::WarehouseType::Distribution,
        "manufacturing" => stateset_core::WarehouseType::Manufacturing,
        "retail" => stateset_core::WarehouseType::Retail,
        "thirdparty" | "third_party" => stateset_core::WarehouseType::ThirdParty,
        "consignment" => stateset_core::WarehouseType::Consignment,
        "returns" => stateset_core::WarehouseType::Returns,
        _ => {
            return Err(unknown_variant(
                "warehouse type",
                s,
                &[
                    "distribution",
                    "manufacturing",
                    "retail",
                    "third_party",
                    "consignment",
                    "returns",
                ],
            ));
        }
    })
}

pub(crate) fn parse_location_type(s: &str) -> Result<stateset_core::LocationType> {
    Ok(match s.to_lowercase().as_str() {
        "pick" => stateset_core::LocationType::Pick,
        "bulk" => stateset_core::LocationType::Bulk,
        "receiving" => stateset_core::LocationType::Receiving,
        "shipping" => stateset_core::LocationType::Shipping,
        "staging" => stateset_core::LocationType::Staging,
        "quarantine" => stateset_core::LocationType::Quarantine,
        "returns" => stateset_core::LocationType::Returns,
        "production" => stateset_core::LocationType::Production,
        "packing" => stateset_core::LocationType::Packing,
        "cross_dock" | "crossdock" => stateset_core::LocationType::CrossDock,
        _ => {
            return Err(unknown_variant(
                "location type",
                s,
                &[
                    "pick",
                    "bulk",
                    "receiving",
                    "shipping",
                    "staging",
                    "quarantine",
                    "returns",
                    "production",
                    "packing",
                    "cross_dock",
                ],
            ));
        }
    })
}

/// Optional filters for `Warehouse.listWarehouses`. No argument lists all.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct WarehouseFilterInput {
    /// The rendered form (`ThirdParty`) or the engine's snake_case (`third_party`).
    #[napi(ts_type = "WarehouseTypeFilter")]
    pub warehouse_type: Option<String>,
    pub is_active: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<WarehouseFilterInput> for stateset_core::WarehouseFilter {
    type Error = Error;

    fn try_from(f: WarehouseFilterInput) -> Result<Self> {
        Ok(Self {
            warehouse_type: parse_optional_enum(f.warehouse_type, "warehouse type")?,
            is_active: f.is_active,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WarehouseAddressInput {
    pub street1: String,
    pub street2: Option<String>,
    pub city: String,
    pub state: String,
    pub postal_code: String,
    pub country: String,
    pub phone: Option<String>,
}

impl From<WarehouseAddressInput> for stateset_core::WarehouseAddress {
    fn from(a: WarehouseAddressInput) -> Self {
        Self {
            street1: a.street1,
            street2: a.street2,
            city: a.city,
            state: a.state,
            postal_code: a.postal_code,
            country: a.country,
            phone: a.phone,
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateWarehouseInput {
    pub name: Option<String>,
    #[napi(ts_type = "WarehouseTypeInput")]
    pub warehouse_type: Option<String>,
    pub address: Option<WarehouseAddressInput>,
    pub timezone: Option<String>,
    pub is_active: Option<bool>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ZoneOutput {
    pub id: i32,
    pub warehouse_id: i32,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub created_at: String,
}

impl From<stateset_core::Zone> for ZoneOutput {
    fn from(z: stateset_core::Zone) -> Self {
        Self {
            id: z.id,
            warehouse_id: z.warehouse_id,
            code: z.code,
            name: z.name,
            description: z.description,
            is_active: z.is_active,
            created_at: z.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateZoneInput {
    pub warehouse_id: i32,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateZoneInput {
    pub name: Option<String>,
    pub description: Option<String>,
    pub is_active: Option<bool>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateLocationInput {
    #[napi(ts_type = "WarehouseLocationTypeInput")]
    pub location_type: Option<String>,
    pub zone: Option<String>,
    pub aisle: Option<String>,
    pub rack: Option<String>,
    pub level: Option<String>,
    pub bin: Option<String>,
    pub max_weight_kg: Option<String>,
    pub max_volume_m3: Option<String>,
    pub is_pickable: Option<bool>,
    pub is_receivable: Option<bool>,
    pub is_active: Option<bool>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct LocationFilterInput {
    pub warehouse_id: Option<i32>,
    pub location_type: Option<String>,
    pub zone: Option<String>,
    pub aisle: Option<String>,
    pub is_pickable: Option<bool>,
    pub is_receivable: Option<bool>,
    pub is_active: Option<bool>,
    pub has_capacity: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<LocationFilterInput> for stateset_core::LocationFilter {
    type Error = Error;

    fn try_from(f: LocationFilterInput) -> Result<Self> {
        Ok(Self {
            warehouse_id: f.warehouse_id,
            location_type: parse_optional_enum(f.location_type, "location type")?,
            zone: f.zone,
            aisle: f.aisle,
            is_pickable: f.is_pickable,
            is_receivable: f.is_receivable,
            is_active: f.is_active,
            has_capacity: f.has_capacity,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LocationBatchErrorOutput {
    pub index: u32,
    pub id: Option<String>,
    pub error: String,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LocationBatchResultOutput {
    pub succeeded: Vec<LocationOutput>,
    pub failed: Vec<LocationBatchErrorOutput>,
    pub total_attempted: u32,
    pub success_count: u32,
    pub failure_count: u32,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LocationInventoryOutput {
    pub location_id: i32,
    pub sku: String,
    pub lot_id: Option<String>,
    pub quantity_on_hand: String,
    pub quantity_reserved: String,
    pub quantity_available: String,
    pub updated_at: String,
}

impl From<stateset_core::LocationInventory> for LocationInventoryOutput {
    fn from(inv: stateset_core::LocationInventory) -> Self {
        Self {
            location_id: inv.location_id,
            sku: inv.sku,
            lot_id: inv.lot_id.map(|id| id.to_string()),
            quantity_on_hand: inv.quantity_on_hand.to_string(),
            quantity_reserved: inv.quantity_reserved.to_string(),
            quantity_available: inv.quantity_available.to_string(),
            updated_at: inv.updated_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct AdjustLocationInventoryInput {
    pub location_id: i32,
    pub sku: String,
    pub lot_id: Option<String>,
    pub quantity: String,
    pub reason: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub performed_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct MoveInventoryInput {
    pub from_location_id: i32,
    pub to_location_id: i32,
    pub sku: String,
    pub lot_id: Option<String>,
    pub quantity: String,
    pub reason: Option<String>,
    pub performed_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct LocationInventoryFilterInput {
    pub location_id: Option<i32>,
    pub warehouse_id: Option<i32>,
    pub sku: Option<String>,
    pub lot_id: Option<String>,
    pub has_quantity: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<LocationInventoryFilterInput> for stateset_core::LocationInventoryFilter {
    type Error = Error;

    fn try_from(f: LocationInventoryFilterInput) -> Result<Self> {
        Ok(Self {
            location_id: f.location_id,
            warehouse_id: f.warehouse_id,
            sku: f.sku,
            lot_id: parse_optional_id::<uuid::Uuid>(f.lot_id, "lot")?,
            has_quantity: f.has_quantity,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct LocationMovementOutput {
    pub id: String,
    pub movement_type: String,
    pub from_location_id: Option<i32>,
    pub to_location_id: Option<i32>,
    pub sku: String,
    pub lot_id: Option<String>,
    pub quantity: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub reason: Option<String>,
    pub performed_by: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::LocationMovement> for LocationMovementOutput {
    fn from(m: stateset_core::LocationMovement) -> Self {
        Self {
            id: m.id.to_string(),
            movement_type: m.movement_type.to_string(),
            from_location_id: m.from_location_id,
            to_location_id: m.to_location_id,
            sku: m.sku,
            lot_id: m.lot_id.map(|id| id.to_string()),
            quantity: m.quantity.to_string(),
            reference_type: m.reference_type,
            reference_id: m.reference_id.map(|id| id.to_string()),
            reason: m.reason,
            performed_by: m.performed_by,
            created_at: m.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct MovementFilterInput {
    pub warehouse_id: Option<i32>,
    pub location_id: Option<i32>,
    pub sku: Option<String>,
    pub lot_id: Option<String>,
    pub movement_type: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<MovementFilterInput> for stateset_core::MovementFilter {
    type Error = Error;

    fn try_from(f: MovementFilterInput) -> Result<Self> {
        Ok(Self {
            warehouse_id: f.warehouse_id,
            location_id: f.location_id,
            sku: f.sku,
            lot_id: parse_optional_id::<uuid::Uuid>(f.lot_id, "lot")?,
            movement_type: parse_optional_enum(f.movement_type, "movement type")?,
            from_date: parse_optional_datetime(f.from_date, "from date")?,
            to_date: parse_optional_datetime(f.to_date, "to date")?,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WarehouseBinOutput {
    pub id: i32,
    pub warehouse_id: i32,
    pub code: String,
    pub zone: Option<String>,
    pub aisle: Option<String>,
    pub rack: Option<String>,
    pub shelf: Option<String>,
    pub position: Option<String>,
    pub bin_type: String,
    pub is_active: bool,
    pub capacity: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::WarehouseBin> for WarehouseBinOutput {
    fn from(b: stateset_core::WarehouseBin) -> Self {
        Self {
            id: b.id,
            warehouse_id: b.warehouse_id,
            code: b.code,
            zone: b.zone,
            aisle: b.aisle,
            rack: b.rack,
            shelf: b.shelf,
            position: b.position,
            bin_type: b.bin_type.to_string(),
            is_active: b.is_active,
            capacity: b.capacity.map(|c| c.to_string()),
            created_at: b.created_at.to_rfc3339(),
            updated_at: b.updated_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateWarehouseBinInput {
    pub warehouse_id: i32,
    pub code: String,
    pub zone: Option<String>,
    pub aisle: Option<String>,
    pub rack: Option<String>,
    pub shelf: Option<String>,
    pub position: Option<String>,
    pub bin_type: Option<String>,
    pub capacity: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateWarehouseBinInput {
    pub zone: Option<String>,
    pub aisle: Option<String>,
    pub rack: Option<String>,
    pub shelf: Option<String>,
    pub position: Option<String>,
    pub bin_type: Option<String>,
    pub is_active: Option<bool>,
    pub capacity: Option<String>,
    pub clear_capacity: Option<bool>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct WarehouseBinFilterInput {
    pub warehouse_id: Option<i32>,
    pub bin_type: Option<String>,
    pub zone: Option<String>,
    pub is_active: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<WarehouseBinFilterInput> for stateset_core::WarehouseBinFilter {
    type Error = Error;

    fn try_from(f: WarehouseBinFilterInput) -> Result<Self> {
        Ok(Self {
            warehouse_id: f.warehouse_id,
            bin_type: parse_optional_enum(f.bin_type, "bin type")?,
            zone: f.zone,
            is_active: f.is_active,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct BinLevelOutput {
    pub bin_id: i32,
    pub warehouse_id: i32,
    pub sku: String,
    pub quantity_on_hand: String,
    pub quantity_allocated: String,
    pub quantity_available: String,
    pub updated_at: String,
}

impl From<stateset_core::BinLevel> for BinLevelOutput {
    fn from(l: stateset_core::BinLevel) -> Self {
        Self {
            bin_id: l.bin_id,
            warehouse_id: l.warehouse_id,
            sku: l.sku,
            quantity_on_hand: l.quantity_on_hand.to_string(),
            quantity_allocated: l.quantity_allocated.to_string(),
            quantity_available: l.quantity_available.to_string(),
            updated_at: l.updated_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct AdjustBinLevelInput {
    pub bin_id: i32,
    pub sku: String,
    pub quantity: String,
    pub reason: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub performed_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct MoveBetweenBinsInput {
    pub from_bin_id: i32,
    pub to_bin_id: i32,
    pub sku: String,
    pub quantity: String,
    pub reason: Option<String>,
    pub performed_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct BinMovementOutput {
    pub id: String,
    pub movement_type: String,
    pub from_bin_id: Option<i32>,
    pub to_bin_id: Option<i32>,
    pub sku: String,
    pub quantity: String,
    pub reason: Option<String>,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub performed_by: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::BinMovement> for BinMovementOutput {
    fn from(m: stateset_core::BinMovement) -> Self {
        Self {
            id: m.id.to_string(),
            movement_type: m.movement_type.to_string(),
            from_bin_id: m.from_bin_id,
            to_bin_id: m.to_bin_id,
            sku: m.sku,
            quantity: m.quantity.to_string(),
            reason: m.reason,
            reference_type: m.reference_type,
            reference_id: m.reference_id,
            performed_by: m.performed_by,
            created_at: m.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct BinReconciliationOutput {
    pub warehouse_id: i32,
    pub sku: String,
    pub bin_on_hand: String,
    pub warehouse_on_hand: String,
    pub variance: String,
    pub is_balanced: bool,
}

impl From<stateset_core::BinReconciliation> for BinReconciliationOutput {
    fn from(r: stateset_core::BinReconciliation) -> Self {
        let is_balanced = r.is_balanced();
        Self {
            warehouse_id: r.warehouse_id,
            sku: r.sku,
            bin_on_hand: r.bin_on_hand.to_string(),
            warehouse_on_hand: r.warehouse_on_hand.to_string(),
            variance: r.variance.to_string(),
            is_balanced,
        }
    }
}

fn create_location_from_input(input: CreateLocationInput) -> Result<stateset_core::CreateLocation> {
    Ok(stateset_core::CreateLocation {
        warehouse_id: input.warehouse_id,
        code: input.code,
        location_type: parse_location_type(&input.location_type)?,
        zone: input.zone,
        aisle: input.aisle,
        rack: input.rack,
        level: input.level,
        bin: input.bin,
        max_weight_kg: parse_optional_decimal_str(input.max_weight_kg, "max_weight_kg")?,
        max_volume_m3: parse_optional_decimal_str(input.max_volume_m3, "max_volume_m3")?,
        is_pickable: input.is_pickable,
        is_receivable: input.is_receivable,
    })
}

#[napi]
pub struct Warehouse {
    pub(crate) commerce: Handle,
}

#[napi]
impl Warehouse {
    /// Create a new warehouse
    #[napi]
    pub async fn create_warehouse(&self, input: CreateWarehouseInput) -> Result<WarehouseOutput> {
        let commerce = self.commerce.get()?;
        let warehouse = commerce
            .warehouse()
            .create_warehouse(stateset_core::CreateWarehouse {
                code: input.code,
                name: input.name,
                warehouse_type: input
                    .warehouse_type
                    .map(|s| parse_warehouse_type(&s))
                    .transpose()?
                    .unwrap_or(stateset_core::WarehouseType::Distribution),
                timezone: input.timezone,
                ..Default::default()
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create warehouse", e))?;
        Ok(warehouse.into())
    }

    /// Get a warehouse by ID
    #[napi]
    pub async fn get_warehouse(&self, id: i32) -> Result<Option<WarehouseOutput>> {
        let commerce = self.commerce.get()?;
        let warehouse = commerce
            .warehouse()
            .get_warehouse(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get warehouse", e))?;
        Ok(warehouse.map(|w| w.into()))
    }

    /// Get a warehouse by code
    #[napi]
    pub async fn get_warehouse_by_code(&self, code: String) -> Result<Option<WarehouseOutput>> {
        let commerce = self.commerce.get()?;
        let warehouse = commerce
            .warehouse()
            .get_warehouse_by_code(&code)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get warehouse", e))?;
        Ok(warehouse.map(|w| w.into()))
    }

    /// List warehouses, optionally filtered and paginated. No argument lists all.
    #[napi]
    pub async fn list_warehouses(
        &self,
        filter: Option<WarehouseFilterInput>,
    ) -> Result<Vec<WarehouseOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::WarehouseFilter = filter.unwrap_or_default().try_into()?;
        let warehouses = commerce
            .warehouse()
            .list_warehouses(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list warehouses", e))?;
        Ok(warehouses.into_iter().map(|w| w.into()).collect())
    }

    /// Update a warehouse
    #[napi]
    pub async fn update_warehouse(
        &self,
        id: i32,
        input: UpdateWarehouseInput,
    ) -> Result<WarehouseOutput> {
        let commerce = self.commerce.get()?;
        let warehouse = commerce
            .warehouse()
            .update_warehouse(
                id,
                stateset_core::UpdateWarehouse {
                    name: input.name,
                    warehouse_type: input
                        .warehouse_type
                        .map(|s| parse_warehouse_type(&s))
                        .transpose()?,
                    address: input.address.map(Into::into),
                    timezone: input.timezone,
                    is_active: input.is_active,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update warehouse", e))?;
        Ok(warehouse.into())
    }

    /// Delete a warehouse
    #[napi]
    pub async fn delete_warehouse(&self, id: i32) -> Result<()> {
        let commerce = self.commerce.get()?;
        commerce
            .warehouse()
            .delete_warehouse(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete warehouse", e))
    }

    /// Create a zone in a warehouse
    #[napi]
    pub async fn create_zone(&self, input: CreateZoneInput) -> Result<ZoneOutput> {
        let commerce = self.commerce.get()?;
        let zone = commerce
            .warehouse()
            .create_zone(stateset_core::CreateZone {
                warehouse_id: input.warehouse_id,
                code: input.code,
                name: input.name,
                description: input.description,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create zone", e))?;
        Ok(zone.into())
    }

    /// Get a zone by ID
    #[napi]
    pub async fn get_zone(&self, id: i32) -> Result<Option<ZoneOutput>> {
        let commerce = self.commerce.get()?;
        let zone = commerce
            .warehouse()
            .get_zone(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get zone", e))?;
        Ok(zone.map(Into::into))
    }

    /// List zones for a warehouse
    #[napi]
    pub async fn get_zones(&self, warehouse_id: i32) -> Result<Vec<ZoneOutput>> {
        let commerce = self.commerce.get()?;
        let zones = commerce
            .warehouse()
            .get_zones(warehouse_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get zones", e))?;
        Ok(zones.into_iter().map(Into::into).collect())
    }

    /// Update a zone
    #[napi]
    pub async fn update_zone(&self, id: i32, input: UpdateZoneInput) -> Result<ZoneOutput> {
        let commerce = self.commerce.get()?;
        let zone = commerce
            .warehouse()
            .update_zone(
                id,
                stateset_core::UpdateZone {
                    name: input.name,
                    description: input.description,
                    is_active: input.is_active,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update zone", e))?;
        Ok(zone.into())
    }

    /// Delete a zone
    #[napi]
    pub async fn delete_zone(&self, id: i32) -> Result<()> {
        let commerce = self.commerce.get()?;
        commerce
            .warehouse()
            .delete_zone(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete zone", e))
    }

    /// Create a new location
    #[napi]
    pub async fn create_location(&self, input: CreateLocationInput) -> Result<LocationOutput> {
        let commerce = self.commerce.get()?;
        let location = commerce
            .warehouse()
            .create_location(create_location_from_input(input)?)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create location", e))?;
        Ok(location.into())
    }

    /// Get a location by ID
    #[napi]
    pub async fn get_location(&self, id: i32) -> Result<Option<LocationOutput>> {
        let commerce = self.commerce.get()?;
        let location = commerce
            .warehouse()
            .get_location(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get location", e))?;
        Ok(location.map(|l| l.into()))
    }

    /// Get a location by warehouse ID and code
    #[napi]
    pub async fn get_location_by_code(
        &self,
        warehouse_id: i32,
        code: String,
    ) -> Result<Option<LocationOutput>> {
        let commerce = self.commerce.get()?;
        let location = commerce
            .warehouse()
            .get_location_by_code(warehouse_id, &code)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get location by code", e))?;
        Ok(location.map(Into::into))
    }

    /// Update a location
    #[napi]
    pub async fn update_location(
        &self,
        id: i32,
        input: UpdateLocationInput,
    ) -> Result<LocationOutput> {
        let commerce = self.commerce.get()?;
        let location = commerce
            .warehouse()
            .update_location(
                id,
                stateset_core::UpdateLocation {
                    location_type: input
                        .location_type
                        .map(|s| parse_location_type(&s))
                        .transpose()?,
                    zone: input.zone,
                    aisle: input.aisle,
                    rack: input.rack,
                    level: input.level,
                    bin: input.bin,
                    max_weight_kg: parse_optional_decimal_str(
                        input.max_weight_kg,
                        "max_weight_kg",
                    )?,
                    max_volume_m3: parse_optional_decimal_str(
                        input.max_volume_m3,
                        "max_volume_m3",
                    )?,
                    is_pickable: input.is_pickable,
                    is_receivable: input.is_receivable,
                    is_active: input.is_active,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update location", e))?;
        Ok(location.into())
    }

    /// Delete a location
    #[napi]
    pub async fn delete_location(&self, id: i32) -> Result<()> {
        let commerce = self.commerce.get()?;
        commerce
            .warehouse()
            .delete_location(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete location", e))
    }

    /// List locations in a warehouse
    #[napi]
    pub async fn list_locations(&self, warehouse_id: Option<i32>) -> Result<Vec<LocationOutput>> {
        let commerce = self.commerce.get()?;
        let filter = stateset_core::LocationFilter { warehouse_id, ..Default::default() };
        let locations = commerce
            .warehouse()
            .list_locations(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list locations", e))?;
        Ok(locations.into_iter().map(|l| l.into()).collect())
    }

    /// Count locations matching an optional filter
    #[napi]
    pub async fn count_locations(&self, filter: Option<LocationFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::LocationFilter = filter.unwrap_or_default().try_into()?;
        let count = commerce
            .warehouse()
            .count_locations(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count locations", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Get all locations for a warehouse
    #[napi]
    pub async fn get_locations_for_warehouse(
        &self,
        warehouse_id: i32,
    ) -> Result<Vec<LocationOutput>> {
        let commerce = self.commerce.get()?;
        let locations = commerce
            .warehouse()
            .get_locations_for_warehouse(warehouse_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get locations for warehouse", e))?;
        Ok(locations.into_iter().map(Into::into).collect())
    }

    /// Get pickable locations for a SKU
    #[napi]
    pub async fn get_pickable_locations(
        &self,
        warehouse_id: i32,
        sku: String,
    ) -> Result<Vec<LocationOutput>> {
        let commerce = self.commerce.get()?;
        let locations = commerce
            .warehouse()
            .get_pickable_locations(warehouse_id, &sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get pickable locations", e))?;
        Ok(locations.into_iter().map(|l| l.into()).collect())
    }

    /// Get receivable locations in a warehouse
    #[napi]
    pub async fn get_receivable_locations(&self, warehouse_id: i32) -> Result<Vec<LocationOutput>> {
        let commerce = self.commerce.get()?;
        let locations = commerce
            .warehouse()
            .get_receivable_locations(warehouse_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get receivable locations", e))?;
        Ok(locations.into_iter().map(Into::into).collect())
    }

    /// Create multiple locations in a batch
    #[napi]
    pub async fn create_locations_batch(
        &self,
        inputs: Vec<CreateLocationInput>,
    ) -> Result<LocationBatchResultOutput> {
        let commerce = self.commerce.get()?;
        let core_inputs =
            inputs.into_iter().map(create_location_from_input).collect::<Result<Vec<_>>>()?;
        let res = commerce
            .warehouse()
            .create_locations_batch(core_inputs)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create locations batch", e))?;
        Ok(LocationBatchResultOutput {
            succeeded: res.succeeded.into_iter().map(Into::into).collect(),
            failed: res
                .failed
                .into_iter()
                .map(|err| LocationBatchErrorOutput {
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

    /// Get multiple locations by IDs
    #[napi]
    pub async fn get_locations_batch(&self, ids: Vec<i32>) -> Result<Vec<LocationOutput>> {
        let commerce = self.commerce.get()?;
        let locations = commerce
            .warehouse()
            .get_locations_batch(ids)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get locations batch", e))?;
        Ok(locations.into_iter().map(Into::into).collect())
    }

    /// Get inventory at a location
    #[napi]
    pub async fn get_location_inventory(
        &self,
        location_id: i32,
    ) -> Result<Vec<LocationInventoryOutput>> {
        let commerce = self.commerce.get()?;
        let items = commerce
            .warehouse()
            .get_location_inventory(location_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get location inventory", e))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Get inventory across locations for a SKU in a warehouse
    #[napi]
    pub async fn get_inventory_for_sku(
        &self,
        warehouse_id: i32,
        sku: String,
    ) -> Result<Vec<LocationInventoryOutput>> {
        let commerce = self.commerce.get()?;
        let items = commerce
            .warehouse()
            .get_inventory_for_sku(warehouse_id, &sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get inventory for SKU", e))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Adjust inventory at a location
    #[napi]
    pub async fn adjust_inventory(
        &self,
        input: AdjustLocationInventoryInput,
    ) -> Result<LocationInventoryOutput> {
        let commerce = self.commerce.get()?;
        let inv = commerce
            .warehouse()
            .adjust_inventory(stateset_core::AdjustLocationInventory {
                location_id: input.location_id,
                sku: input.sku,
                lot_id: parse_optional_id::<uuid::Uuid>(input.lot_id, "lot")?,
                quantity: parse_decimal_str(&input.quantity, "quantity")?,
                reason: input.reason,
                reference_type: input.reference_type,
                reference_id: parse_optional_id::<uuid::Uuid>(input.reference_id, "reference")?,
                performed_by: input.performed_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to adjust location inventory", e))?;
        Ok(inv.into())
    }

    /// Move inventory between locations
    #[napi]
    pub async fn move_inventory(
        &self,
        input: MoveInventoryInput,
    ) -> Result<LocationMovementOutput> {
        let commerce = self.commerce.get()?;
        let movement = commerce
            .warehouse()
            .move_inventory(stateset_core::MoveInventory {
                from_location_id: input.from_location_id,
                to_location_id: input.to_location_id,
                sku: input.sku,
                lot_id: parse_optional_id::<uuid::Uuid>(input.lot_id, "lot")?,
                quantity: parse_decimal_str(&input.quantity, "quantity")?,
                reason: input.reason,
                performed_by: input.performed_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to move inventory", e))?;
        Ok(movement.into())
    }

    /// List location inventory matching an optional filter
    #[napi]
    pub async fn list_location_inventory(
        &self,
        filter: Option<LocationInventoryFilterInput>,
    ) -> Result<Vec<LocationInventoryOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::LocationInventoryFilter =
            filter.unwrap_or_default().try_into()?;
        let items = commerce
            .warehouse()
            .list_location_inventory(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list location inventory", e))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Get total on-hand quantity (exact decimal string) for a SKU in a warehouse
    #[napi]
    pub async fn get_total_on_hand(&self, warehouse_id: i32, sku: String) -> Result<String> {
        let commerce = self.commerce.get()?;
        let total = commerce
            .warehouse()
            .get_total_on_hand(warehouse_id, &sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get total on hand", e))?;
        Ok(total.to_string())
    }

    /// Get total available quantity for a SKU in a warehouse
    #[napi]
    pub async fn get_total_available(&self, warehouse_id: i32, sku: String) -> Result<f64> {
        let commerce = self.commerce.get()?;
        let total = commerce
            .warehouse()
            .get_total_available(warehouse_id, &sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get total", e))?;
        to_f64_checked(total, "warehouse total available")
    }

    /// Get location movements matching an optional filter
    #[napi]
    pub async fn get_movements(
        &self,
        filter: Option<MovementFilterInput>,
    ) -> Result<Vec<LocationMovementOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::MovementFilter = filter.unwrap_or_default().try_into()?;
        let movements = commerce
            .warehouse()
            .get_movements(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get movements", e))?;
        Ok(movements.into_iter().map(Into::into).collect())
    }

    /// Count location movements matching an optional filter
    #[napi]
    pub async fn count_movements(&self, filter: Option<MovementFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::MovementFilter = filter.unwrap_or_default().try_into()?;
        let count = commerce
            .warehouse()
            .count_movements(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count movements", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Create a warehouse bin
    #[napi]
    pub async fn create_bin(&self, input: CreateWarehouseBinInput) -> Result<WarehouseBinOutput> {
        let commerce = self.commerce.get()?;
        let bin = commerce
            .warehouse()
            .create_bin(stateset_core::CreateWarehouseBin {
                warehouse_id: input.warehouse_id,
                code: input.code,
                zone: input.zone,
                aisle: input.aisle,
                rack: input.rack,
                shelf: input.shelf,
                position: input.position,
                bin_type: parse_optional_enum(input.bin_type, "bin type")?.unwrap_or_default(),
                capacity: parse_optional_decimal_str(input.capacity, "capacity")?,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create bin", e))?;
        Ok(bin.into())
    }

    /// Get a bin by ID
    #[napi]
    pub async fn get_bin(&self, id: i32) -> Result<Option<WarehouseBinOutput>> {
        let commerce = self.commerce.get()?;
        let bin = commerce
            .warehouse()
            .get_bin(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get bin", e))?;
        Ok(bin.map(Into::into))
    }

    /// Get a bin by warehouse ID and code
    #[napi]
    pub async fn get_bin_by_code(
        &self,
        warehouse_id: i32,
        code: String,
    ) -> Result<Option<WarehouseBinOutput>> {
        let commerce = self.commerce.get()?;
        let bin = commerce
            .warehouse()
            .get_bin_by_code(warehouse_id, &code)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get bin by code", e))?;
        Ok(bin.map(Into::into))
    }

    /// Update a warehouse bin
    #[napi]
    pub async fn update_bin(
        &self,
        id: i32,
        input: UpdateWarehouseBinInput,
    ) -> Result<WarehouseBinOutput> {
        let commerce = self.commerce.get()?;
        let capacity = if input.clear_capacity == Some(true) {
            Some(None)
        } else if let Some(cap) = input.capacity {
            Some(Some(parse_decimal_str(&cap, "capacity")?))
        } else {
            None
        };
        let bin = commerce
            .warehouse()
            .update_bin(
                id,
                stateset_core::UpdateWarehouseBin {
                    zone: input.zone,
                    aisle: input.aisle,
                    rack: input.rack,
                    shelf: input.shelf,
                    position: input.position,
                    bin_type: parse_optional_enum(input.bin_type, "bin type")?,
                    is_active: input.is_active,
                    capacity,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update bin", e))?;
        Ok(bin.into())
    }

    /// List bins matching an optional filter
    #[napi]
    pub async fn list_bins(
        &self,
        filter: Option<WarehouseBinFilterInput>,
    ) -> Result<Vec<WarehouseBinOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::WarehouseBinFilter = filter.unwrap_or_default().try_into()?;
        let bins = commerce
            .warehouse()
            .list_bins(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list bins", e))?;
        Ok(bins.into_iter().map(Into::into).collect())
    }

    /// Count bins matching an optional filter
    #[napi]
    pub async fn count_bins(&self, filter: Option<WarehouseBinFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::WarehouseBinFilter = filter.unwrap_or_default().try_into()?;
        let count = commerce
            .warehouse()
            .count_bins(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count bins", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Delete a warehouse bin
    #[napi]
    pub async fn delete_bin(&self, id: i32) -> Result<()> {
        let commerce = self.commerce.get()?;
        commerce
            .warehouse()
            .delete_bin(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete bin", e))
    }

    /// Get stock levels for a bin
    #[napi]
    pub async fn get_bin_levels(&self, bin_id: i32) -> Result<Vec<BinLevelOutput>> {
        let commerce = self.commerce.get()?;
        let levels = commerce
            .warehouse()
            .get_bin_levels(bin_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get bin levels", e))?;
        Ok(levels.into_iter().map(Into::into).collect())
    }

    /// Get bin levels for a SKU in a warehouse
    #[napi]
    pub async fn get_bin_levels_for_sku(
        &self,
        warehouse_id: i32,
        sku: String,
    ) -> Result<Vec<BinLevelOutput>> {
        let commerce = self.commerce.get()?;
        let levels = commerce
            .warehouse()
            .get_bin_levels_for_sku(warehouse_id, &sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get bin levels for SKU", e))?;
        Ok(levels.into_iter().map(Into::into).collect())
    }

    /// Adjust stock level in a bin
    #[napi]
    pub async fn adjust_bin_level(&self, input: AdjustBinLevelInput) -> Result<BinLevelOutput> {
        let commerce = self.commerce.get()?;
        let level = commerce
            .warehouse()
            .adjust_bin_level(stateset_core::AdjustBinLevel {
                bin_id: input.bin_id,
                sku: input.sku,
                quantity: parse_decimal_str(&input.quantity, "quantity")?,
                reason: input.reason,
                reference_type: input.reference_type,
                reference_id: input.reference_id,
                performed_by: input.performed_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to adjust bin level", e))?;
        Ok(level.into())
    }

    /// Move stock between bins
    #[napi]
    pub async fn move_between_bins(
        &self,
        input: MoveBetweenBinsInput,
    ) -> Result<BinMovementOutput> {
        let commerce = self.commerce.get()?;
        let movement = commerce
            .warehouse()
            .move_between_bins(stateset_core::MoveBetweenBins {
                from_bin_id: input.from_bin_id,
                to_bin_id: input.to_bin_id,
                sku: input.sku,
                quantity: parse_decimal_str(&input.quantity, "quantity")?,
                reason: input.reason,
                performed_by: input.performed_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to move between bins", e))?;
        Ok(movement.into())
    }

    /// Reconcile bin levels against warehouse on-hand stock for a SKU
    #[napi]
    pub async fn reconcile_bins(
        &self,
        warehouse_id: i32,
        sku: String,
    ) -> Result<BinReconciliationOutput> {
        let commerce = self.commerce.get()?;
        let rec = commerce
            .warehouse()
            .reconcile_bins(warehouse_id, &sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to reconcile bins", e))?;
        Ok(rec.into())
    }

    /// Count warehouses
    #[napi]
    pub async fn count_warehouses(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .warehouse()
            .count_warehouses(Default::default())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count warehouses", e))?;
        Ok(count as u32)
    }
}
