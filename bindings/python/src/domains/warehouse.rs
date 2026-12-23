#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Warehouse Types
// ============================================================================

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Warehouse {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) code: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) address: Option<String>,
    #[pyo3(get)]
    pub(crate) is_active: bool,
}

impl From<stateset_core::Warehouse> for Warehouse {
    fn from(w: stateset_core::Warehouse) -> Self {
        // Convert WarehouseAddress to a simple string representation
        let addr_str = if w.address.street1.is_empty() && w.address.city.is_empty() {
            None
        } else {
            Some(format!("{}, {}, {}", w.address.street1, w.address.city, w.address.country))
        };
        Self {
            id: w.id.to_string(),
            code: w.code,
            name: w.name,
            address: addr_str,
            is_active: w.is_active,
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WarehouseLocation {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) warehouse_id: String,
    #[pyo3(get)]
    pub(crate) code: String,
    #[pyo3(get)]
    pub(crate) location_type: String,
}

impl From<stateset_core::Location> for WarehouseLocation {
    fn from(l: stateset_core::Location) -> Self {
        Self {
            id: l.id.to_string(),
            warehouse_id: l.warehouse_id.to_string(),
            code: l.code,
            location_type: format!("{:?}", l.location_type),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WarehouseZone {
    #[pyo3(get)]
    pub(crate) id: i32,
    #[pyo3(get)]
    pub(crate) warehouse_id: i32,
    #[pyo3(get)]
    pub(crate) code: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::Zone> for WarehouseZone {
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

#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateLocationInput {
    #[pyo3(get, set)]
    pub warehouse_id: i32,
    #[pyo3(get, set)]
    pub location_type: String,
    #[pyo3(get, set)]
    pub code: Option<String>,
    #[pyo3(get, set)]
    pub zone: Option<String>,
    #[pyo3(get, set)]
    pub aisle: Option<String>,
    #[pyo3(get, set)]
    pub rack: Option<String>,
    #[pyo3(get, set)]
    pub level: Option<String>,
    #[pyo3(get, set)]
    pub bin: Option<String>,
    #[pyo3(get, set)]
    pub max_weight_kg: Option<String>,
    #[pyo3(get, set)]
    pub max_volume_m3: Option<String>,
    #[pyo3(get, set)]
    pub is_pickable: Option<bool>,
    #[pyo3(get, set)]
    pub is_receivable: Option<bool>,
}

#[pymethods]
impl CreateLocationInput {
    #[new]
    #[pyo3(signature = (
        warehouse_id,
        location_type="bulk".to_string(),
        code=None,
        zone=None,
        aisle=None,
        rack=None,
        level=None,
        bin=None,
        max_weight_kg=None,
        max_volume_m3=None,
        is_pickable=None,
        is_receivable=None,
    ))]
    fn new(
        warehouse_id: i32,
        location_type: String,
        code: Option<String>,
        zone: Option<String>,
        aisle: Option<String>,
        rack: Option<String>,
        level: Option<String>,
        bin: Option<String>,
        max_weight_kg: Option<String>,
        max_volume_m3: Option<String>,
        is_pickable: Option<bool>,
        is_receivable: Option<bool>,
    ) -> Self {
        Self {
            warehouse_id,
            location_type,
            code,
            zone,
            aisle,
            rack,
            level,
            bin,
            max_weight_kg,
            max_volume_m3,
            is_pickable,
            is_receivable,
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LocationBatchError {
    #[pyo3(get)]
    pub(crate) index: u32,
    #[pyo3(get)]
    pub(crate) id: Option<String>,
    #[pyo3(get)]
    pub(crate) error: String,
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LocationBatchResult {
    #[pyo3(get)]
    pub(crate) succeeded: Vec<WarehouseLocation>,
    #[pyo3(get)]
    pub(crate) failed: Vec<LocationBatchError>,
    #[pyo3(get)]
    pub(crate) total_attempted: u32,
    #[pyo3(get)]
    pub(crate) success_count: u32,
    #[pyo3(get)]
    pub(crate) failure_count: u32,
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LocationInventory {
    #[pyo3(get)]
    pub(crate) location_id: i32,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) lot_id: Option<String>,
    #[pyo3(get)]
    pub(crate) quantity_on_hand: String,
    #[pyo3(get)]
    pub(crate) quantity_reserved: String,
    #[pyo3(get)]
    pub(crate) quantity_available: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::LocationInventory> for LocationInventory {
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

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LocationMovement {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) movement_type: String,
    #[pyo3(get)]
    pub(crate) from_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) to_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) lot_id: Option<String>,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) reference_type: Option<String>,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) reason: Option<String>,
    #[pyo3(get)]
    pub(crate) performed_by: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::LocationMovement> for LocationMovement {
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

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WarehouseBin {
    #[pyo3(get)]
    pub(crate) id: i32,
    #[pyo3(get)]
    pub(crate) warehouse_id: i32,
    #[pyo3(get)]
    pub(crate) code: String,
    #[pyo3(get)]
    pub(crate) zone: Option<String>,
    #[pyo3(get)]
    pub(crate) aisle: Option<String>,
    #[pyo3(get)]
    pub(crate) rack: Option<String>,
    #[pyo3(get)]
    pub(crate) shelf: Option<String>,
    #[pyo3(get)]
    pub(crate) position: Option<String>,
    #[pyo3(get)]
    pub(crate) bin_type: String,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    #[pyo3(get)]
    pub(crate) capacity: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::WarehouseBin> for WarehouseBin {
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

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BinLevel {
    #[pyo3(get)]
    pub(crate) bin_id: i32,
    #[pyo3(get)]
    pub(crate) warehouse_id: i32,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity_on_hand: String,
    #[pyo3(get)]
    pub(crate) quantity_allocated: String,
    #[pyo3(get)]
    pub(crate) quantity_available: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::BinLevel> for BinLevel {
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

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BinMovement {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) movement_type: String,
    #[pyo3(get)]
    pub(crate) from_bin_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) to_bin_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) reason: Option<String>,
    #[pyo3(get)]
    pub(crate) reference_type: Option<String>,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) performed_by: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::BinMovement> for BinMovement {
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

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BinReconciliation {
    #[pyo3(get)]
    pub(crate) warehouse_id: i32,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) bin_on_hand: String,
    #[pyo3(get)]
    pub(crate) warehouse_on_hand: String,
    #[pyo3(get)]
    pub(crate) variance: String,
    #[pyo3(get)]
    pub(crate) is_balanced: bool,
}

impl From<stateset_core::BinReconciliation> for BinReconciliation {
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

fn parse_warehouse_type_py(s: &str) -> PyResult<stateset_core::WarehouseType> {
    s.parse::<stateset_core::WarehouseType>().map_err(|_| {
        unknown_variant(
            "warehouse_type",
            s,
            &["distribution", "manufacturing", "retail", "third_party", "consignment", "returns"],
        )
    })
}

fn parse_location_type_py(s: &str) -> PyResult<stateset_core::LocationType> {
    match s.to_lowercase().as_str() {
        "pick" | "picking" => Ok(stateset_core::LocationType::Pick),
        "bulk" => Ok(stateset_core::LocationType::Bulk),
        "receiving" => Ok(stateset_core::LocationType::Receiving),
        "shipping" => Ok(stateset_core::LocationType::Shipping),
        "staging" => Ok(stateset_core::LocationType::Staging),
        "quarantine" => Ok(stateset_core::LocationType::Quarantine),
        "returns" => Ok(stateset_core::LocationType::Returns),
        "production" => Ok(stateset_core::LocationType::Production),
        "packing" => Ok(stateset_core::LocationType::Packing),
        "cross_dock" | "crossdock" => Ok(stateset_core::LocationType::CrossDock),
        other => Err(unknown_variant(
            "location_type",
            other,
            &[
                "pick",
                "picking",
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
        )),
    }
}

fn parse_bin_type_py(s: &str) -> PyResult<stateset_core::BinType> {
    s.parse::<stateset_core::BinType>().map_err(|_| {
        unknown_variant(
            "bin_type",
            s,
            &["pick", "bulk", "receiving", "staging", "quarantine", "returns"],
        )
    })
}

fn parse_movement_type_py(s: &str) -> PyResult<stateset_core::MovementType> {
    s.parse::<stateset_core::MovementType>().map_err(|_| {
        unknown_variant(
            "movement_type",
            s,
            &["receipt", "transfer", "pick", "adjustment", "shipment", "return", "cycle_count"],
        )
    })
}

// ============================================================================
// Warehouse API
// ============================================================================

#[pyclass]
pub struct WarehouseApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl WarehouseApi {
    #[pyo3(signature = (code, name, address=None))]
    fn create_warehouse(
        &self,
        code: String,
        name: String,
        address: Option<String>,
    ) -> PyResult<Warehouse> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_address = address
            .map(|raw| raw.trim().to_string())
            .filter(|raw| !raw.is_empty())
            .map(|raw| {
                if raw.starts_with('{') {
                    serde_json::from_str::<stateset_core::WarehouseAddress>(&raw).unwrap_or_else(
                        |_| stateset_core::WarehouseAddress { street1: raw, ..Default::default() },
                    )
                } else {
                    stateset_core::WarehouseAddress { street1: raw, ..Default::default() }
                }
            })
            .unwrap_or_default();
        let warehouse = commerce
            .warehouse()
            .create_warehouse(stateset_core::CreateWarehouse {
                code,
                name,
                address: parsed_address,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(warehouse.into())
    }

    /// Update a warehouse by ID.
    #[pyo3(signature = (
        id,
        name=None,
        warehouse_type=None,
        timezone=None,
        is_active=None,
        street1=None,
        street2=None,
        city=None,
        state=None,
        postal_code=None,
        country=None,
        phone=None,
    ))]
    fn update_warehouse(
        &self,
        id: i32,
        name: Option<String>,
        warehouse_type: Option<String>,
        timezone: Option<String>,
        is_active: Option<bool>,
        street1: Option<String>,
        street2: Option<String>,
        city: Option<String>,
        state: Option<String>,
        postal_code: Option<String>,
        country: Option<String>,
        phone: Option<String>,
    ) -> PyResult<Warehouse> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_type = warehouse_type.as_deref().map(parse_warehouse_type_py).transpose()?;
        let address = if street1.is_some()
            || street2.is_some()
            || city.is_some()
            || state.is_some()
            || postal_code.is_some()
            || country.is_some()
            || phone.is_some()
        {
            Some(stateset_core::WarehouseAddress {
                street1: street1.unwrap_or_default(),
                street2,
                city: city.unwrap_or_default(),
                state: state.unwrap_or_default(),
                postal_code: postal_code.unwrap_or_default(),
                country: country.unwrap_or_default(),
                phone,
            })
        } else {
            None
        };
        let warehouse = commerce
            .warehouse()
            .update_warehouse(
                id,
                stateset_core::UpdateWarehouse {
                    name,
                    warehouse_type: parsed_type,
                    address,
                    timezone,
                    is_active,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(warehouse.into())
    }

    /// Delete a warehouse by ID.
    fn delete_warehouse(&self, id: i32) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce
            .warehouse()
            .delete_warehouse(id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Create a zone inside a warehouse.
    #[pyo3(signature = (warehouse_id, code, name, description=None))]
    fn create_zone(
        &self,
        warehouse_id: i32,
        code: String,
        name: String,
        description: Option<String>,
    ) -> PyResult<WarehouseZone> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let zone = commerce
            .warehouse()
            .create_zone(stateset_core::CreateZone { warehouse_id, code, name, description })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(zone.into())
    }

    /// Get a zone by ID.
    fn get_zone(&self, id: i32) -> PyResult<Option<WarehouseZone>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let zone = commerce
            .warehouse()
            .get_zone(id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(zone.map(Into::into))
    }

    /// List zones for a warehouse.
    fn get_zones(&self, warehouse_id: i32) -> PyResult<Vec<WarehouseZone>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let zones = commerce
            .warehouse()
            .get_zones(warehouse_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(zones.into_iter().map(Into::into).collect())
    }

    /// Update a zone by ID.
    #[pyo3(signature = (id, name=None, description=None, is_active=None))]
    fn update_zone(
        &self,
        id: i32,
        name: Option<String>,
        description: Option<String>,
        is_active: Option<bool>,
    ) -> PyResult<WarehouseZone> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let zone = commerce
            .warehouse()
            .update_zone(id, stateset_core::UpdateZone { name, description, is_active })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(zone.into())
    }

    /// Delete a zone by ID.
    fn delete_zone(&self, id: i32) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce.warehouse().delete_zone(id).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Adjust an explicit stock location using an exact decimal quantity.
    #[pyo3(signature = (location_id, sku, quantity, reason, lot_id=None))]
    fn adjust_inventory(
        &self,
        location_id: i32,
        sku: String,
        quantity: String,
        reason: String,
        lot_id: Option<String>,
    ) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let result = commerce
            .warehouse()
            .adjust_inventory(stateset_core::AdjustLocationInventory {
                location_id,
                sku,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                reason,
                lot_id: lot_id.as_deref().map(|id| parse_uuid_str_py(id, "lot")).transpose()?,
                reference_type: None,
                reference_id: None,
                performed_by: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(result.quantity_on_hand.to_string())
    }

    fn get_warehouse(&self, id: String) -> PyResult<Option<Warehouse>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let wh_id: i32 = id.parse().map_err(|_| PyValueError::new_err("Invalid warehouse ID"))?;
        let warehouse = commerce
            .warehouse()
            .get_warehouse(wh_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(warehouse.map(|w| w.into()))
    }

    fn list_warehouses(&self) -> PyResult<Vec<Warehouse>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let warehouses = commerce
            .warehouse()
            .list_warehouses(Default::default())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(warehouses.into_iter().map(|w| w.into()).collect())
    }

    #[pyo3(signature = (warehouse_id, code, location_type=None))]
    fn create_location(
        &self,
        warehouse_id: String,
        code: String,
        location_type: Option<String>,
    ) -> PyResult<WarehouseLocation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let wh_id: i32 =
            warehouse_id.parse().map_err(|_| PyValueError::new_err("Invalid warehouse ID"))?;
        let loc_type = location_type
            .as_deref()
            .map(parse_location_type_py)
            .transpose()?
            .unwrap_or(stateset_core::LocationType::Bulk);
        let location = commerce
            .warehouse()
            .create_location(stateset_core::CreateLocation {
                warehouse_id: wh_id,
                code: Some(code),
                location_type: loc_type,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(location.into())
    }

    /// Get a location by warehouse ID and code.
    fn get_location_by_code(
        &self,
        warehouse_id: i32,
        code: String,
    ) -> PyResult<Option<WarehouseLocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let location = commerce
            .warehouse()
            .get_location_by_code(warehouse_id, &code)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(location.map(Into::into))
    }

    /// Update a warehouse location.
    #[pyo3(signature = (
        id,
        location_type=None,
        zone=None,
        aisle=None,
        rack=None,
        level=None,
        bin=None,
        max_weight_kg=None,
        max_volume_m3=None,
        is_pickable=None,
        is_receivable=None,
        is_active=None,
    ))]
    fn update_location(
        &self,
        id: i32,
        location_type: Option<String>,
        zone: Option<String>,
        aisle: Option<String>,
        rack: Option<String>,
        level: Option<String>,
        bin: Option<String>,
        max_weight_kg: Option<String>,
        max_volume_m3: Option<String>,
        is_pickable: Option<bool>,
        is_receivable: Option<bool>,
        is_active: Option<bool>,
    ) -> PyResult<WarehouseLocation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let location = commerce
            .warehouse()
            .update_location(
                id,
                stateset_core::UpdateLocation {
                    location_type: location_type
                        .as_deref()
                        .map(parse_location_type_py)
                        .transpose()?,
                    zone,
                    aisle,
                    rack,
                    level,
                    bin,
                    max_weight_kg: parse_optional_decimal_py(max_weight_kg, "max_weight_kg")?,
                    max_volume_m3: parse_optional_decimal_py(max_volume_m3, "max_volume_m3")?,
                    is_pickable,
                    is_receivable,
                    is_active,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(location.into())
    }

    /// Delete a warehouse location by ID.
    fn delete_location(&self, id: i32) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce.warehouse().delete_location(id).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    fn get_locations_for_warehouse(
        &self,
        warehouse_id: String,
    ) -> PyResult<Vec<WarehouseLocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let wh_id: i32 =
            warehouse_id.parse().map_err(|_| PyValueError::new_err("Invalid warehouse ID"))?;
        let locations = commerce
            .warehouse()
            .get_locations_for_warehouse(wh_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(locations.into_iter().map(|l| l.into()).collect())
    }

    /// Get receivable locations in a warehouse.
    fn get_receivable_locations(&self, warehouse_id: i32) -> PyResult<Vec<WarehouseLocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let locations = commerce
            .warehouse()
            .get_receivable_locations(warehouse_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(locations.into_iter().map(Into::into).collect())
    }

    /// Create multiple warehouse locations in a batch.
    fn create_locations_batch(
        &self,
        inputs: Vec<CreateLocationInput>,
    ) -> PyResult<LocationBatchResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let core_inputs = inputs
            .into_iter()
            .map(|inp| {
                Ok(stateset_core::CreateLocation {
                    warehouse_id: inp.warehouse_id,
                    code: inp.code,
                    location_type: parse_location_type_py(&inp.location_type)?,
                    zone: inp.zone,
                    aisle: inp.aisle,
                    rack: inp.rack,
                    level: inp.level,
                    bin: inp.bin,
                    max_weight_kg: parse_optional_decimal_py(inp.max_weight_kg, "max_weight_kg")?,
                    max_volume_m3: parse_optional_decimal_py(inp.max_volume_m3, "max_volume_m3")?,
                    is_pickable: inp.is_pickable,
                    is_receivable: inp.is_receivable,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let res = commerce
            .warehouse()
            .create_locations_batch(core_inputs)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(LocationBatchResult {
            succeeded: res.succeeded.into_iter().map(Into::into).collect(),
            failed: res
                .failed
                .into_iter()
                .map(|err| LocationBatchError {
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

    /// Get multiple warehouse locations by IDs.
    fn get_locations_batch(&self, ids: Vec<i32>) -> PyResult<Vec<WarehouseLocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let locations = commerce
            .warehouse()
            .get_locations_batch(ids)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(locations.into_iter().map(Into::into).collect())
    }

    /// Count locations matching optional filters.
    #[pyo3(signature = (
        warehouse_id=None,
        location_type=None,
        zone=None,
        aisle=None,
        is_pickable=None,
        is_receivable=None,
        is_active=None,
        has_capacity=None,
    ))]
    fn count_locations(
        &self,
        warehouse_id: Option<i32>,
        location_type: Option<String>,
        zone: Option<String>,
        aisle: Option<String>,
        is_pickable: Option<bool>,
        is_receivable: Option<bool>,
        is_active: Option<bool>,
        has_capacity: Option<bool>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .warehouse()
            .count_locations(stateset_core::LocationFilter {
                warehouse_id,
                location_type: location_type.as_deref().map(parse_location_type_py).transpose()?,
                zone,
                aisle,
                is_pickable,
                is_receivable,
                is_active,
                has_capacity,
                limit: None,
                offset: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Get a warehouse by its unique code.
    fn get_warehouse_by_code(&self, code: String) -> PyResult<Option<Warehouse>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let warehouse = commerce
            .warehouse()
            .get_warehouse_by_code(&code)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(warehouse.map(Into::into))
    }

    /// Count warehouses with optional active filter.
    #[pyo3(signature = (is_active=None))]
    fn count_warehouses(&self, is_active: Option<bool>) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .warehouse()
            .count_warehouses(stateset_core::WarehouseFilter { is_active, ..Default::default() })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(count as u32)
    }

    /// Get a warehouse location by ID.
    fn get_location(&self, id: i32) -> PyResult<Option<WarehouseLocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let location = commerce
            .warehouse()
            .get_location(id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(location.map(Into::into))
    }

    /// List locations with optional filtering.
    #[pyo3(signature = (warehouse_id=None, location_type=None, is_pickable=None, is_active=None, limit=None, offset=None))]
    fn list_locations(
        &self,
        warehouse_id: Option<i32>,
        location_type: Option<String>,
        is_pickable: Option<bool>,
        is_active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<WarehouseLocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let loc_type = location_type.as_deref().map(parse_location_type_py).transpose()?;
        let locations = commerce
            .warehouse()
            .list_locations(stateset_core::LocationFilter {
                warehouse_id,
                location_type: loc_type,
                is_pickable,
                is_active,
                limit,
                offset,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(locations.into_iter().map(Into::into).collect())
    }

    /// Get pickable locations holding stock of a SKU in a warehouse.
    fn get_pickable_locations(
        &self,
        warehouse_id: i32,
        sku: String,
    ) -> PyResult<Vec<WarehouseLocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let locations = commerce
            .warehouse()
            .get_pickable_locations(warehouse_id, &sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(locations.into_iter().map(Into::into).collect())
    }

    /// Get inventory records at a location.
    fn get_location_inventory(&self, location_id: i32) -> PyResult<Vec<LocationInventory>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let items = commerce
            .warehouse()
            .get_location_inventory(location_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Get inventory across locations for a SKU in a warehouse.
    fn get_inventory_for_sku(
        &self,
        warehouse_id: i32,
        sku: String,
    ) -> PyResult<Vec<LocationInventory>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let items = commerce
            .warehouse()
            .get_inventory_for_sku(warehouse_id, &sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Move inventory between two warehouse locations.
    #[pyo3(signature = (from_location_id, to_location_id, sku, quantity, lot_id=None, reason=None, performed_by=None))]
    fn move_inventory(
        &self,
        from_location_id: i32,
        to_location_id: i32,
        sku: String,
        quantity: String,
        lot_id: Option<String>,
        reason: Option<String>,
        performed_by: Option<String>,
    ) -> PyResult<LocationMovement> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let movement = commerce
            .warehouse()
            .move_inventory(stateset_core::MoveInventory {
                from_location_id,
                to_location_id,
                sku,
                lot_id: parse_optional_uuid_py(lot_id, "lot_id")?,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                reason,
                performed_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(movement.into())
    }

    /// List location inventory matching optional filters.
    #[pyo3(signature = (location_id=None, warehouse_id=None, sku=None, lot_id=None, has_quantity=None, limit=None, offset=None))]
    fn list_location_inventory(
        &self,
        location_id: Option<i32>,
        warehouse_id: Option<i32>,
        sku: Option<String>,
        lot_id: Option<String>,
        has_quantity: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<LocationInventory>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let items = commerce
            .warehouse()
            .list_location_inventory(stateset_core::LocationInventoryFilter {
                location_id,
                warehouse_id,
                sku,
                lot_id: parse_optional_uuid_py(lot_id, "lot_id")?,
                has_quantity,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Get total on-hand quantity (exact decimal string) for a SKU in a warehouse.
    fn get_total_on_hand(&self, warehouse_id: i32, sku: String) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let total = commerce
            .warehouse()
            .get_total_on_hand(warehouse_id, &sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(total.to_string())
    }

    /// Get total available quantity of a SKU across a warehouse.
    fn get_total_available(&self, warehouse_id: i32, sku: String) -> PyResult<f64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let total = commerce
            .warehouse()
            .get_total_available(warehouse_id, &sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        to_f64_result(total, "total available")
    }

    /// Get location movements matching optional filters.
    #[pyo3(signature = (
        warehouse_id=None,
        location_id=None,
        sku=None,
        lot_id=None,
        movement_type=None,
        from_date=None,
        to_date=None,
        limit=None,
        offset=None,
    ))]
    fn get_movements(
        &self,
        warehouse_id: Option<i32>,
        location_id: Option<i32>,
        sku: Option<String>,
        lot_id: Option<String>,
        movement_type: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<LocationMovement>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let movements = commerce
            .warehouse()
            .get_movements(stateset_core::MovementFilter {
                warehouse_id,
                location_id,
                sku,
                lot_id: parse_optional_uuid_py(lot_id, "lot_id")?,
                movement_type: movement_type.as_deref().map(parse_movement_type_py).transpose()?,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(movements.into_iter().map(Into::into).collect())
    }

    /// Count location movements matching optional filters.
    #[pyo3(signature = (
        warehouse_id=None,
        location_id=None,
        sku=None,
        lot_id=None,
        movement_type=None,
        from_date=None,
        to_date=None,
    ))]
    fn count_movements(
        &self,
        warehouse_id: Option<i32>,
        location_id: Option<i32>,
        sku: Option<String>,
        lot_id: Option<String>,
        movement_type: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .warehouse()
            .count_movements(stateset_core::MovementFilter {
                warehouse_id,
                location_id,
                sku,
                lot_id: parse_optional_uuid_py(lot_id, "lot_id")?,
                movement_type: movement_type.as_deref().map(parse_movement_type_py).transpose()?,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit: None,
                offset: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Create a warehouse bin.
    #[pyo3(signature = (
        warehouse_id,
        code,
        bin_type=None,
        zone=None,
        aisle=None,
        rack=None,
        shelf=None,
        position=None,
        capacity=None,
    ))]
    fn create_bin(
        &self,
        warehouse_id: i32,
        code: String,
        bin_type: Option<String>,
        zone: Option<String>,
        aisle: Option<String>,
        rack: Option<String>,
        shelf: Option<String>,
        position: Option<String>,
        capacity: Option<String>,
    ) -> PyResult<WarehouseBin> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bin = commerce
            .warehouse()
            .create_bin(stateset_core::CreateWarehouseBin {
                warehouse_id,
                code,
                zone,
                aisle,
                rack,
                shelf,
                position,
                bin_type: bin_type
                    .as_deref()
                    .map(parse_bin_type_py)
                    .transpose()?
                    .unwrap_or_default(),
                capacity: parse_optional_decimal_py(capacity, "capacity")?,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(bin.into())
    }

    /// Get a bin by ID.
    fn get_bin(&self, id: i32) -> PyResult<Option<WarehouseBin>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bin =
            commerce.warehouse().get_bin(id).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(bin.map(Into::into))
    }

    /// Get a bin by warehouse ID and code.
    fn get_bin_by_code(&self, warehouse_id: i32, code: String) -> PyResult<Option<WarehouseBin>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bin = commerce
            .warehouse()
            .get_bin_by_code(warehouse_id, &code)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(bin.map(Into::into))
    }

    /// Update a warehouse bin.
    #[pyo3(signature = (
        id,
        zone=None,
        aisle=None,
        rack=None,
        shelf=None,
        position=None,
        bin_type=None,
        is_active=None,
        capacity=None,
        clear_capacity=false,
    ))]
    fn update_bin(
        &self,
        id: i32,
        zone: Option<String>,
        aisle: Option<String>,
        rack: Option<String>,
        shelf: Option<String>,
        position: Option<String>,
        bin_type: Option<String>,
        is_active: Option<bool>,
        capacity: Option<String>,
        clear_capacity: bool,
    ) -> PyResult<WarehouseBin> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cap = if clear_capacity {
            Some(None)
        } else if let Some(c) = capacity {
            Some(Some(parse_decimal_py(&c, "capacity")?))
        } else {
            None
        };
        let bin = commerce
            .warehouse()
            .update_bin(
                id,
                stateset_core::UpdateWarehouseBin {
                    zone,
                    aisle,
                    rack,
                    shelf,
                    position,
                    bin_type: bin_type.as_deref().map(parse_bin_type_py).transpose()?,
                    is_active,
                    capacity: cap,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(bin.into())
    }

    /// List bins matching optional filters.
    #[pyo3(signature = (warehouse_id=None, bin_type=None, zone=None, is_active=None, limit=None, offset=None))]
    fn list_bins(
        &self,
        warehouse_id: Option<i32>,
        bin_type: Option<String>,
        zone: Option<String>,
        is_active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<WarehouseBin>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bins = commerce
            .warehouse()
            .list_bins(stateset_core::WarehouseBinFilter {
                warehouse_id,
                bin_type: bin_type.as_deref().map(parse_bin_type_py).transpose()?,
                zone,
                is_active,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(bins.into_iter().map(Into::into).collect())
    }

    /// Count bins matching optional filters.
    #[pyo3(signature = (warehouse_id=None, bin_type=None, zone=None, is_active=None))]
    fn count_bins(
        &self,
        warehouse_id: Option<i32>,
        bin_type: Option<String>,
        zone: Option<String>,
        is_active: Option<bool>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .warehouse()
            .count_bins(stateset_core::WarehouseBinFilter {
                warehouse_id,
                bin_type: bin_type.as_deref().map(parse_bin_type_py).transpose()?,
                zone,
                is_active,
                limit: None,
                offset: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Delete a warehouse bin by ID.
    fn delete_bin(&self, id: i32) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce.warehouse().delete_bin(id).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Get stock levels in a bin.
    fn get_bin_levels(&self, bin_id: i32) -> PyResult<Vec<BinLevel>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let levels = commerce
            .warehouse()
            .get_bin_levels(bin_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(levels.into_iter().map(Into::into).collect())
    }

    /// Get bin levels for a SKU in a warehouse.
    fn get_bin_levels_for_sku(&self, warehouse_id: i32, sku: String) -> PyResult<Vec<BinLevel>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let levels = commerce
            .warehouse()
            .get_bin_levels_for_sku(warehouse_id, &sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(levels.into_iter().map(Into::into).collect())
    }

    /// Adjust stock level in a bin.
    #[pyo3(signature = (bin_id, sku, quantity, reason, reference_type=None, reference_id=None, performed_by=None))]
    fn adjust_bin_level(
        &self,
        bin_id: i32,
        sku: String,
        quantity: String,
        reason: String,
        reference_type: Option<String>,
        reference_id: Option<String>,
        performed_by: Option<String>,
    ) -> PyResult<BinLevel> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let level = commerce
            .warehouse()
            .adjust_bin_level(stateset_core::AdjustBinLevel {
                bin_id,
                sku,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                reason,
                reference_type,
                reference_id,
                performed_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(level.into())
    }

    /// Move stock between bins.
    #[pyo3(signature = (from_bin_id, to_bin_id, sku, quantity, reason=None, performed_by=None))]
    fn move_between_bins(
        &self,
        from_bin_id: i32,
        to_bin_id: i32,
        sku: String,
        quantity: String,
        reason: Option<String>,
        performed_by: Option<String>,
    ) -> PyResult<BinMovement> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let movement = commerce
            .warehouse()
            .move_between_bins(stateset_core::MoveBetweenBins {
                from_bin_id,
                to_bin_id,
                sku,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                reason,
                performed_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(movement.into())
    }

    /// Reconcile bin stock against warehouse on-hand stock for a SKU.
    fn reconcile_bins(&self, warehouse_id: i32, sku: String) -> PyResult<BinReconciliation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rec = commerce
            .warehouse()
            .reconcile_bins(warehouse_id, &sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(rec.into())
    }
}
