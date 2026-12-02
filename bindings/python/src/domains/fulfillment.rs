#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Fulfillment Types
// ============================================================================

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Wave {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) wave_number: String,
    #[pyo3(get)]
    pub(crate) warehouse_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) order_count: i32,
    #[pyo3(get)]
    pub(crate) pick_count: i32,
}

impl From<stateset_core::Wave> for Wave {
    fn from(w: stateset_core::Wave) -> Self {
        Self {
            id: w.id.to_string(),
            wave_number: w.wave_number,
            warehouse_id: w.warehouse_id.to_string(),
            status: format!("{:?}", w.status),
            order_count: w.order_count,
            pick_count: w.pick_count,
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PickTask {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) order_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity_requested: f64,
    #[pyo3(get)]
    pub(crate) quantity_picked: f64,
    #[pyo3(get)]
    pub(crate) status: String,
}

impl TryFrom<stateset_core::PickTask> for PickTask {
    type Error = PyErr;

    fn try_from(t: stateset_core::PickTask) -> PyResult<Self> {
        Ok(Self {
            id: t.id.to_string(),
            order_id: t.order_id.to_string(),
            sku: t.sku,
            quantity_requested: to_f64_result(
                t.quantity_requested,
                "pick task quantity requested",
            )?,
            quantity_picked: to_f64_result(t.quantity_picked, "pick task quantity picked")?,
            status: format!("{:?}", t.status),
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PackTask {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) order_id: String,
    #[pyo3(get)]
    pub(crate) shipment_id: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) carton_count: i32,
    #[pyo3(get)]
    pub(crate) total_weight_kg: Option<String>,
    #[pyo3(get)]
    pub(crate) assigned_to: Option<String>,
    #[pyo3(get)]
    pub(crate) packing_station: Option<String>,
    #[pyo3(get)]
    pub(crate) started_at: Option<String>,
    #[pyo3(get)]
    pub(crate) completed_at: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::PackTask> for PackTask {
    fn from(p: stateset_core::PackTask) -> Self {
        Self {
            id: p.id.to_string(),
            order_id: p.order_id.to_string(),
            shipment_id: p.shipment_id.map(|id| id.to_string()),
            status: p.status.to_string(),
            carton_count: p.carton_count,
            total_weight_kg: p.total_weight_kg.map(|w| w.to_string()),
            assigned_to: p.assigned_to,
            packing_station: p.packing_station,
            started_at: p.started_at.map(|dt| dt.to_rfc3339()),
            completed_at: p.completed_at.map(|dt| dt.to_rfc3339()),
            notes: p.notes,
            created_at: p.created_at.to_rfc3339(),
            updated_at: p.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Carton {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) pack_task_id: String,
    #[pyo3(get)]
    pub(crate) carton_number: String,
    #[pyo3(get)]
    pub(crate) package_type: String,
    #[pyo3(get)]
    pub(crate) weight_kg: Option<String>,
    #[pyo3(get)]
    pub(crate) length_cm: Option<String>,
    #[pyo3(get)]
    pub(crate) width_cm: Option<String>,
    #[pyo3(get)]
    pub(crate) height_cm: Option<String>,
    #[pyo3(get)]
    pub(crate) tracking_number: Option<String>,
    #[pyo3(get)]
    pub(crate) label_printed: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::Carton> for Carton {
    fn from(c: stateset_core::Carton) -> Self {
        Self {
            id: c.id.to_string(),
            pack_task_id: c.pack_task_id.to_string(),
            carton_number: c.carton_number,
            package_type: c.package_type.to_string(),
            weight_kg: c.weight_kg.map(|w| w.to_string()),
            length_cm: c.length_cm.map(|l| l.to_string()),
            width_cm: c.width_cm.map(|w| w.to_string()),
            height_cm: c.height_cm.map(|h| h.to_string()),
            tracking_number: c.tracking_number,
            label_printed: c.label_printed,
            created_at: c.created_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CartonItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) carton_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) lot_id: Option<String>,
    #[pyo3(get)]
    pub(crate) serial_number: Option<String>,
}

impl From<stateset_core::CartonItem> for CartonItem {
    fn from(i: stateset_core::CartonItem) -> Self {
        Self {
            id: i.id.to_string(),
            carton_id: i.carton_id.to_string(),
            sku: i.sku,
            quantity: i.quantity.to_string(),
            lot_id: i.lot_id.map(|id| id.to_string()),
            serial_number: i.serial_number,
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ShipTask {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) order_id: String,
    #[pyo3(get)]
    pub(crate) shipment_id: String,
    #[pyo3(get)]
    pub(crate) pack_task_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) carrier: Option<String>,
    #[pyo3(get)]
    pub(crate) service_level: Option<String>,
    #[pyo3(get)]
    pub(crate) tracking_number: Option<String>,
    #[pyo3(get)]
    pub(crate) label_url: Option<String>,
    #[pyo3(get)]
    pub(crate) shipping_cost: Option<String>,
    #[pyo3(get)]
    pub(crate) assigned_to: Option<String>,
    #[pyo3(get)]
    pub(crate) shipped_at: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::ShipTask> for ShipTask {
    fn from(s: stateset_core::ShipTask) -> Self {
        Self {
            id: s.id.to_string(),
            order_id: s.order_id.to_string(),
            shipment_id: s.shipment_id.to_string(),
            pack_task_id: s.pack_task_id.to_string(),
            status: s.status.to_string(),
            carrier: s.carrier,
            service_level: s.service_level,
            tracking_number: s.tracking_number,
            label_url: s.label_url,
            shipping_cost: s.shipping_cost.map(|c| c.to_string()),
            assigned_to: s.assigned_to,
            shipped_at: s.shipped_at.map(|dt| dt.to_rfc3339()),
            notes: s.notes,
            created_at: s.created_at.to_rfc3339(),
            updated_at: s.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateWaveInput {
    #[pyo3(get, set)]
    pub warehouse_id: i32,
    #[pyo3(get, set)]
    pub order_ids: Vec<String>,
    #[pyo3(get, set)]
    pub priority: Option<i32>,
    #[pyo3(get, set)]
    pub notes: Option<String>,
    #[pyo3(get, set)]
    pub created_by: Option<String>,
}

#[pymethods]
impl CreateWaveInput {
    #[new]
    #[pyo3(signature = (warehouse_id, order_ids, priority=None, notes=None, created_by=None))]
    fn new(
        warehouse_id: i32,
        order_ids: Vec<String>,
        priority: Option<i32>,
        notes: Option<String>,
        created_by: Option<String>,
    ) -> Self {
        Self { warehouse_id, order_ids, priority, notes, created_by }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WaveBatchError {
    #[pyo3(get)]
    pub(crate) index: u32,
    #[pyo3(get)]
    pub(crate) id: Option<String>,
    #[pyo3(get)]
    pub(crate) error: String,
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WaveBatchResult {
    #[pyo3(get)]
    pub(crate) succeeded: Vec<Wave>,
    #[pyo3(get)]
    pub(crate) failed: Vec<WaveBatchError>,
    #[pyo3(get)]
    pub(crate) total_attempted: u32,
    #[pyo3(get)]
    pub(crate) success_count: u32,
    #[pyo3(get)]
    pub(crate) failure_count: u32,
}

fn parse_pick_status_py(s: &str) -> PyResult<stateset_core::PickStatus> {
    s.parse::<stateset_core::PickStatus>().map_err(|_| {
        unknown_variant(
            "pick_status",
            s,
            &["pending", "assigned", "in_progress", "completed", "short", "cancelled"],
        )
    })
}

fn parse_pack_status_py(s: &str) -> PyResult<stateset_core::PackStatus> {
    s.parse::<stateset_core::PackStatus>().map_err(|_| {
        unknown_variant(
            "pack_status",
            s,
            &["pending", "assigned", "ready_to_pack", "in_progress", "completed", "cancelled"],
        )
    })
}

fn parse_ship_status_py(s: &str) -> PyResult<stateset_core::ShipStatus> {
    s.parse::<stateset_core::ShipStatus>().map_err(|_| {
        unknown_variant(
            "ship_status",
            s,
            &["pending", "ready_to_ship", "label_printed", "shipped", "cancelled"],
        )
    })
}

fn parse_package_type_py(s: &str) -> PyResult<stateset_core::PackageType> {
    s.parse::<stateset_core::PackageType>().map_err(|_| {
        unknown_variant("package_type", s, &["box", "envelope", "tube", "pallet", "custom"])
    })
}

// ============================================================================
// Fulfillment API
// ============================================================================

#[pyclass]
pub struct FulfillmentApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl FulfillmentApi {
    fn create_wave(&self, warehouse_id: String, order_ids: Vec<String>) -> PyResult<Wave> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let wh_id: i32 =
            warehouse_id.parse().map_err(|_| PyValueError::new_err("Invalid warehouse ID"))?;
        let order_typed_ids: Vec<stateset_core::OrderId> =
            parse_id_list(&order_ids, "order_ids")?.into_iter().map(Into::into).collect();
        let wave = commerce
            .fulfillment()
            .create_wave(stateset_core::CreateWave {
                warehouse_id: wh_id,
                order_ids: order_typed_ids,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(wave.into())
    }

    fn get_wave(&self, id: String) -> PyResult<Option<Wave>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let wave = commerce
            .fulfillment()
            .get_wave(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(wave.map(|w| w.into()))
    }

    /// Get a fulfillment wave by wave number.
    fn get_wave_by_number(&self, number: String) -> PyResult<Option<Wave>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let wave = commerce
            .fulfillment()
            .get_wave_by_number(&number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(wave.map(Into::into))
    }

    /// Get order IDs belonging to a wave.
    fn get_wave_orders(&self, wave_id: String) -> PyResult<Vec<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&wave_id, "wave_id")?;
        let orders = commerce
            .fulfillment()
            .get_wave_orders(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(orders.into_iter().map(|id| id.to_string()).collect())
    }

    fn list_waves(&self) -> PyResult<Vec<Wave>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let waves = commerce
            .fulfillment()
            .list_waves(Default::default())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(waves.into_iter().map(|w| w.into()).collect())
    }

    fn release_wave(&self, id: String) -> PyResult<Wave> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let wave = commerce
            .fulfillment()
            .release_wave(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(wave.into())
    }

    /// Create multiple fulfillment waves in a batch.
    fn create_waves_batch(&self, inputs: Vec<CreateWaveInput>) -> PyResult<WaveBatchResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let core_inputs = inputs
            .into_iter()
            .map(|inp| {
                let order_ids: Vec<stateset_core::OrderId> =
                    parse_id_list(&inp.order_ids, "order_ids")?
                        .into_iter()
                        .map(Into::into)
                        .collect();
                Ok(stateset_core::CreateWave {
                    warehouse_id: inp.warehouse_id,
                    order_ids,
                    priority: inp.priority,
                    notes: inp.notes,
                    created_by: inp.created_by,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let res = commerce
            .fulfillment()
            .create_waves_batch(core_inputs)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(WaveBatchResult {
            succeeded: res.succeeded.into_iter().map(Into::into).collect(),
            failed: res
                .failed
                .into_iter()
                .map(|err| WaveBatchError {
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

    /// Create a pick task.
    #[pyo3(signature = (
        order_id,
        order_item_id,
        warehouse_id,
        sku,
        source_location_id,
        quantity_requested,
        wave_id=None,
        product_name=None,
        lot_id=None,
        serial_number=None,
        priority=None,
        notes=None,
    ))]
    fn create_pick(
        &self,
        order_id: String,
        order_item_id: String,
        warehouse_id: i32,
        sku: String,
        source_location_id: i32,
        quantity_requested: String,
        wave_id: Option<String>,
        product_name: Option<String>,
        lot_id: Option<String>,
        serial_number: Option<String>,
        priority: Option<i32>,
        notes: Option<String>,
    ) -> PyResult<PickTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let pick = commerce
            .fulfillment()
            .create_pick(stateset_core::CreatePickTask {
                wave_id: parse_optional_uuid_py(wave_id, "wave_id")?.map(Into::into),
                order_id: stateset_core::OrderId::from(parse_uuid_str(&order_id, "order_id")?),
                order_item_id: stateset_core::OrderItemId::from(parse_uuid_str(
                    &order_item_id,
                    "order_item_id",
                )?),
                warehouse_id,
                sku,
                product_name,
                source_location_id,
                quantity_requested: parse_decimal_py(&quantity_requested, "quantity_requested")?,
                lot_id: parse_optional_uuid_py(lot_id, "lot_id")?,
                serial_number,
                priority,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(pick)
    }

    /// Create pick tasks for all line items of an order.
    fn create_picks_for_order(
        &self,
        order_id: String,
        warehouse_id: i32,
    ) -> PyResult<Vec<PickTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let order_uuid = parse_uuid_str(&order_id, "order_id")?;
        let picks = commerce
            .fulfillment()
            .create_picks_for_order(stateset_core::OrderId::from(order_uuid), warehouse_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(picks)
    }

    fn list_picks(&self) -> PyResult<Vec<PickTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let picks = commerce
            .fulfillment()
            .list_picks(Default::default())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(picks)
    }

    /// Get multiple pick tasks by IDs.
    fn get_picks_batch(&self, ids: Vec<String>) -> PyResult<Vec<PickTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuids = parse_id_list(&ids, "ids")?;
        let picks = commerce
            .fulfillment()
            .get_picks_batch(uuids)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(picks)
    }

    /// Get pick tasks for an order.
    fn get_picks_for_order(&self, order_id: String) -> PyResult<Vec<PickTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let order_uuid = parse_uuid_str(&order_id, "order_id")?;
        let picks = commerce
            .fulfillment()
            .get_picks_for_order(stateset_core::OrderId::from(order_uuid))
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(picks)
    }

    /// Get pick tasks for a wave.
    fn get_picks_for_wave(&self, wave_id: String) -> PyResult<Vec<PickTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let wave_uuid = parse_uuid_str(&wave_id, "wave_id")?;
        let picks = commerce
            .fulfillment()
            .get_picks_for_wave(wave_uuid.into())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(picks)
    }

    /// Count pick tasks matching optional filters.
    #[pyo3(signature = (warehouse_id=None, wave_id=None, order_id=None, status=None, assigned_to=None))]
    fn count_picks(
        &self,
        warehouse_id: Option<i32>,
        wave_id: Option<String>,
        order_id: Option<String>,
        status: Option<String>,
        assigned_to: Option<String>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .fulfillment()
            .count_picks(stateset_core::PickTaskFilter {
                warehouse_id,
                wave_id: parse_optional_uuid_py(wave_id, "wave_id")?.map(Into::into),
                order_id: parse_optional_uuid_py(order_id, "order_id")?
                    .map(stateset_core::OrderId::from),
                status: status.as_deref().map(parse_pick_status_py).transpose()?,
                assigned_to,
                limit: None,
                offset: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    fn complete_pick(&self, id: String, quantity_picked: f64) -> PyResult<PickTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let task = commerce
            .fulfillment()
            .complete_pick(stateset_core::CompletePick {
                pick_id: uuid,
                quantity_picked: decimal_from_f64(quantity_picked, "quantity_picked")?,
                quantity_short: None,
                short_reason: None,
                lot_id: None,
                serial_number: None,
                completed_by: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(task)
    }

    /// Report a short pick.
    fn report_short(&self, id: String, short_qty: String, reason: String) -> PyResult<PickTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "pick_id")?;
        let qty = parse_decimal_py(&short_qty, "short_qty")?;
        let task = commerce
            .fulfillment()
            .report_short(uuid, qty, &reason)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(task)
    }

    /// Complete a fulfillment wave.
    fn complete_wave(&self, id: String) -> PyResult<Wave> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let wave = commerce
            .fulfillment()
            .complete_wave(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(wave.into())
    }

    /// Cancel a fulfillment wave.
    fn cancel_wave(&self, id: String) -> PyResult<Wave> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let wave = commerce
            .fulfillment()
            .cancel_wave(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(wave.into())
    }

    /// Count fulfillment waves matching optional filters.
    #[pyo3(signature = (warehouse_id=None, status=None))]
    fn count_waves(&self, warehouse_id: Option<i32>, status: Option<String>) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "draft" => Ok(stateset_core::WaveStatus::Draft),
                "released" => Ok(stateset_core::WaveStatus::Released),
                "in_progress" => Ok(stateset_core::WaveStatus::InProgress),
                "completed" => Ok(stateset_core::WaveStatus::Completed),
                "cancelled" | "canceled" => Ok(stateset_core::WaveStatus::Cancelled),
                other => Err(unknown_variant(
                    "status",
                    other,
                    &["draft", "released", "in_progress", "completed", "cancelled"],
                )),
            })
            .transpose()?;
        let count = commerce
            .fulfillment()
            .count_waves(stateset_core::WaveFilter {
                warehouse_id,
                status: parsed_status,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(count as u32)
    }

    /// Get a pick task by ID.
    fn get_pick(&self, id: String) -> PyResult<Option<PickTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let task = commerce
            .fulfillment()
            .get_pick(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(task)
    }

    /// Assign a pick task to a warehouse picker.
    fn assign_pick(&self, id: String, assigned_to: String) -> PyResult<PickTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let task = commerce
            .fulfillment()
            .assign_pick(uuid, &assigned_to)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(task)
    }

    /// Start a pick task.
    fn start_pick(&self, id: String) -> PyResult<PickTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let task = commerce
            .fulfillment()
            .start_pick(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(task)
    }

    /// Cancel a pick task.
    fn cancel_pick(&self, id: String) -> PyResult<PickTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let task = commerce
            .fulfillment()
            .cancel_pick(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(task)
    }

    /// Create a pack task.
    #[pyo3(signature = (order_id, notes=None))]
    fn create_pack(&self, order_id: String, notes: Option<String>) -> PyResult<PackTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let pack = commerce
            .fulfillment()
            .create_pack(stateset_core::CreatePackTask {
                order_id: stateset_core::OrderId::from(parse_uuid_str(&order_id, "order_id")?),
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(pack.into())
    }

    /// Get a pack task by ID.
    fn get_pack(&self, id: String) -> PyResult<Option<PackTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "pack_id")?;
        let pack = commerce
            .fulfillment()
            .get_pack(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(pack.map(Into::into))
    }

    /// List pack tasks matching optional filters.
    #[pyo3(signature = (order_id=None, status=None, assigned_to=None, limit=None, offset=None))]
    fn list_packs(
        &self,
        order_id: Option<String>,
        status: Option<String>,
        assigned_to: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<PackTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let packs = commerce
            .fulfillment()
            .list_packs(stateset_core::PackTaskFilter {
                order_id: parse_optional_uuid_py(order_id, "order_id")?
                    .map(stateset_core::OrderId::from),
                status: status.as_deref().map(parse_pack_status_py).transpose()?,
                assigned_to,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(packs.into_iter().map(Into::into).collect())
    }

    /// Assign a pack task.
    fn assign_pack(&self, id: String, assigned_to: String) -> PyResult<PackTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "pack_id")?;
        let pack = commerce
            .fulfillment()
            .assign_pack(uuid, &assigned_to)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(pack.into())
    }

    /// Start a pack task.
    fn start_pack(&self, id: String) -> PyResult<PackTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "pack_id")?;
        let pack = commerce
            .fulfillment()
            .start_pack(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(pack.into())
    }

    /// Complete a pack task.
    fn complete_pack(&self, id: String) -> PyResult<PackTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "pack_id")?;
        let pack = commerce
            .fulfillment()
            .complete_pack(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(pack.into())
    }

    /// Add a carton to a pack task.
    #[pyo3(signature = (pack_task_id, package_type=None, weight_kg=None, length_cm=None, width_cm=None, height_cm=None))]
    fn add_carton(
        &self,
        pack_task_id: String,
        package_type: Option<String>,
        weight_kg: Option<String>,
        length_cm: Option<String>,
        width_cm: Option<String>,
        height_cm: Option<String>,
    ) -> PyResult<Carton> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let carton = commerce
            .fulfillment()
            .add_carton(stateset_core::AddCarton {
                pack_task_id: parse_uuid_str(&pack_task_id, "pack_task_id")?,
                package_type: package_type
                    .as_deref()
                    .map(parse_package_type_py)
                    .transpose()?
                    .unwrap_or_default(),
                weight_kg: parse_optional_decimal_py(weight_kg, "weight_kg")?,
                length_cm: parse_optional_decimal_py(length_cm, "length_cm")?,
                width_cm: parse_optional_decimal_py(width_cm, "width_cm")?,
                height_cm: parse_optional_decimal_py(height_cm, "height_cm")?,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(carton.into())
    }

    /// Add an item to a carton.
    #[pyo3(signature = (carton_id, sku, quantity, lot_id=None, serial_number=None))]
    fn add_carton_item(
        &self,
        carton_id: String,
        sku: String,
        quantity: String,
        lot_id: Option<String>,
        serial_number: Option<String>,
    ) -> PyResult<CartonItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let item = commerce
            .fulfillment()
            .add_carton_item(stateset_core::AddCartonItem {
                carton_id: parse_uuid_str(&carton_id, "carton_id")?,
                sku,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                lot_id: parse_optional_uuid_py(lot_id, "lot_id")?,
                serial_number,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(item.into())
    }

    /// Get cartons for a pack task.
    fn get_cartons(&self, pack_task_id: String) -> PyResult<Vec<Carton>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&pack_task_id, "pack_task_id")?;
        let cartons = commerce
            .fulfillment()
            .get_cartons(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(cartons.into_iter().map(Into::into).collect())
    }

    /// Get items in a carton.
    fn get_carton_items(&self, carton_id: String) -> PyResult<Vec<CartonItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&carton_id, "carton_id")?;
        let items = commerce
            .fulfillment()
            .get_carton_items(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Mark a carton label as printed.
    fn mark_label_printed(&self, carton_id: String) -> PyResult<Carton> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&carton_id, "carton_id")?;
        let carton = commerce
            .fulfillment()
            .mark_label_printed(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(carton.into())
    }

    /// Cancel a pack task.
    fn cancel_pack(&self, id: String) -> PyResult<PackTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "pack_id")?;
        let pack = commerce
            .fulfillment()
            .cancel_pack(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(pack.into())
    }

    /// Count pack tasks matching optional filters.
    #[pyo3(signature = (order_id=None, status=None, assigned_to=None))]
    fn count_packs(
        &self,
        order_id: Option<String>,
        status: Option<String>,
        assigned_to: Option<String>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .fulfillment()
            .count_packs(stateset_core::PackTaskFilter {
                order_id: parse_optional_uuid_py(order_id, "order_id")?
                    .map(stateset_core::OrderId::from),
                status: status.as_deref().map(parse_pack_status_py).transpose()?,
                assigned_to,
                limit: None,
                offset: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Create a ship task.
    #[pyo3(signature = (order_id, shipment_id, pack_task_id, carrier=None, service_level=None, notes=None))]
    fn create_ship(
        &self,
        order_id: String,
        shipment_id: String,
        pack_task_id: String,
        carrier: Option<String>,
        service_level: Option<String>,
        notes: Option<String>,
    ) -> PyResult<ShipTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship = commerce
            .fulfillment()
            .create_ship(stateset_core::CreateShipTask {
                order_id: stateset_core::OrderId::from(parse_uuid_str(&order_id, "order_id")?),
                shipment_id: stateset_core::ShipmentId::from(parse_uuid_str(
                    &shipment_id,
                    "shipment_id",
                )?),
                pack_task_id: parse_uuid_str(&pack_task_id, "pack_task_id")?,
                carrier,
                service_level,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(ship.into())
    }

    /// Get a ship task by ID.
    fn get_ship(&self, id: String) -> PyResult<Option<ShipTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "ship_id")?;
        let ship = commerce
            .fulfillment()
            .get_ship(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(ship.map(Into::into))
    }

    /// List ship tasks matching optional filters.
    #[pyo3(signature = (order_id=None, status=None, carrier=None, limit=None, offset=None))]
    fn list_ships(
        &self,
        order_id: Option<String>,
        status: Option<String>,
        carrier: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<ShipTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ships = commerce
            .fulfillment()
            .list_ships(stateset_core::ShipTaskFilter {
                order_id: parse_optional_uuid_py(order_id, "order_id")?
                    .map(stateset_core::OrderId::from),
                status: status.as_deref().map(parse_ship_status_py).transpose()?,
                carrier,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(ships.into_iter().map(Into::into).collect())
    }

    /// Assign a ship task.
    fn assign_ship(&self, id: String, assigned_to: String) -> PyResult<ShipTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "ship_id")?;
        let ship = commerce
            .fulfillment()
            .assign_ship(uuid, &assigned_to)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(ship.into())
    }

    /// Print a shipping label on a ship task.
    fn print_label(&self, id: String, label_url: String) -> PyResult<ShipTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "ship_id")?;
        let ship = commerce
            .fulfillment()
            .print_label(uuid, &label_url)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(ship.into())
    }

    /// Complete a ship task.
    #[pyo3(signature = (ship_task_id, tracking_number, shipping_cost=None, shipped_by=None))]
    fn complete_ship(
        &self,
        ship_task_id: String,
        tracking_number: String,
        shipping_cost: Option<String>,
        shipped_by: Option<String>,
    ) -> PyResult<ShipTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship = commerce
            .fulfillment()
            .complete_ship(stateset_core::CompleteShip {
                ship_task_id: parse_uuid_str(&ship_task_id, "ship_task_id")?,
                tracking_number,
                shipping_cost: parse_optional_decimal_py(shipping_cost, "shipping_cost")?,
                shipped_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(ship.into())
    }

    /// Cancel a ship task.
    fn cancel_ship(&self, id: String) -> PyResult<ShipTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "ship_id")?;
        let ship = commerce
            .fulfillment()
            .cancel_ship(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(ship.into())
    }

    /// Count ship tasks matching optional filters.
    #[pyo3(signature = (order_id=None, status=None, carrier=None))]
    fn count_ships(
        &self,
        order_id: Option<String>,
        status: Option<String>,
        carrier: Option<String>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .fulfillment()
            .count_ships(stateset_core::ShipTaskFilter {
                order_id: parse_optional_uuid_py(order_id, "order_id")?
                    .map(stateset_core::OrderId::from),
                status: status.as_deref().map(parse_ship_status_py).transpose()?,
                carrier,
                limit: None,
                offset: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Check whether all picks for an order are complete and it is ready to pack.
    fn is_order_ready_to_pack(&self, order_id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        commerce
            .fulfillment()
            .is_order_ready_to_pack(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Check whether packing is complete for an order and it is ready to ship.
    fn is_order_ready_to_ship(&self, order_id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        commerce
            .fulfillment()
            .is_order_ready_to_ship(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }
}
