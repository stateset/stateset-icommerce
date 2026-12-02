//! Fulfillment API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Fulfillment API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateWaveInput {
    pub warehouse_id: i32,
    pub order_ids: Vec<String>,
    pub priority: Option<i32>,
    pub notes: Option<String>,
    pub created_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WaveOutput {
    pub id: String,
    pub wave_number: String,
    pub warehouse_id: i32,
    pub order_count: i32,
    #[napi(ts_type = "WaveStatus")]
    pub status: String,
    pub created_at: String,
}

impl From<stateset_core::Wave> for WaveOutput {
    fn from(w: stateset_core::Wave) -> Self {
        Self {
            id: w.id.to_string(),
            wave_number: w.wave_number,
            warehouse_id: w.warehouse_id,
            order_count: w.order_count,
            status: format!("{:?}", w.status),
            created_at: w.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct PickTaskOutput {
    pub id: String,
    pub wave_id: Option<String>,
    pub order_id: String,
    pub sku: String,
    pub quantity_requested: f64,
    pub quantity_picked: f64,
    #[napi(ts_type = "PickTaskStatus")]
    pub status: String,
    pub source_location_id: i32,
}

impl TryFrom<stateset_core::PickTask> for PickTaskOutput {
    type Error = Error;

    fn try_from(p: stateset_core::PickTask) -> Result<Self> {
        Ok(Self {
            id: p.id.to_string(),
            wave_id: p.wave_id.map(|id| id.to_string()),
            order_id: p.order_id.to_string(),
            sku: p.sku,
            quantity_requested: to_f64_checked(p.quantity_requested, "pick quantity requested")?,
            quantity_picked: to_f64_checked(p.quantity_picked, "pick quantity picked")?,
            status: format!("{:?}", p.status),
            source_location_id: p.source_location_id,
        })
    }
}

/// Optional filters for `Fulfillment.listWaves`. No argument lists all.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct WaveFilterInput {
    pub warehouse_id: Option<i32>,
    /// The rendered form (`InProgress`) or the engine's snake_case (`in_progress`).
    #[napi(ts_type = "WaveStatusInput")]
    pub status: Option<String>,
    /// RFC 3339 timestamp.
    pub from_date: Option<String>,
    /// RFC 3339 timestamp.
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<WaveFilterInput> for stateset_core::WaveFilter {
    type Error = Error;

    fn try_from(f: WaveFilterInput) -> Result<Self> {
        Ok(Self {
            warehouse_id: f.warehouse_id,
            status: parse_optional_enum(f.status, "wave status")?,
            from_date: parse_optional_datetime(f.from_date, "from date")?,
            to_date: parse_optional_datetime(f.to_date, "to date")?,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

/// Optional filters for `Fulfillment.listPicks`. No argument lists all.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct PickTaskFilterInput {
    pub warehouse_id: Option<i32>,
    pub wave_id: Option<String>,
    pub order_id: Option<String>,
    /// The rendered form (`InProgress`) or the engine's snake_case (`in_progress`).
    #[napi(ts_type = "PickTaskStatusInput")]
    pub status: Option<String>,
    pub assigned_to: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<PickTaskFilterInput> for stateset_core::PickTaskFilter {
    type Error = Error;

    fn try_from(f: PickTaskFilterInput) -> Result<Self> {
        Ok(Self {
            warehouse_id: f.warehouse_id,
            wave_id: parse_optional_id::<uuid::Uuid>(f.wave_id, "wave")?.map(Into::into),
            order_id: parse_optional_id::<uuid::Uuid>(f.order_id, "order")?.map(OrderId::from),
            status: parse_optional_enum(f.status, "pick status")?,
            assigned_to: f.assigned_to,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreatePickTaskInput {
    pub wave_id: Option<String>,
    pub order_id: String,
    pub order_item_id: String,
    pub warehouse_id: i32,
    pub sku: String,
    pub product_name: Option<String>,
    pub source_location_id: i32,
    pub quantity_requested: String,
    pub lot_id: Option<String>,
    pub serial_number: Option<String>,
    pub priority: Option<i32>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CompletePickInput {
    pub pick_id: String,
    pub quantity_picked: String,
    pub quantity_short: Option<String>,
    pub short_reason: Option<String>,
    pub lot_id: Option<String>,
    pub serial_number: Option<String>,
    pub completed_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreatePackTaskInput {
    pub order_id: String,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct PackTaskOutput {
    pub id: String,
    pub order_id: String,
    pub shipment_id: Option<String>,
    pub status: String,
    pub carton_count: i32,
    pub total_weight_kg: Option<String>,
    pub assigned_to: Option<String>,
    pub packing_station: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::PackTask> for PackTaskOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct PackTaskFilterInput {
    pub order_id: Option<String>,
    pub status: Option<String>,
    pub assigned_to: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<PackTaskFilterInput> for stateset_core::PackTaskFilter {
    type Error = Error;

    fn try_from(f: PackTaskFilterInput) -> Result<Self> {
        Ok(Self {
            order_id: parse_optional_id::<uuid::Uuid>(f.order_id, "order")?.map(OrderId::from),
            status: parse_optional_enum(f.status, "pack status")?,
            assigned_to: f.assigned_to,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct AddCartonInput {
    pub pack_task_id: String,
    pub package_type: Option<String>,
    pub weight_kg: Option<String>,
    pub length_cm: Option<String>,
    pub width_cm: Option<String>,
    pub height_cm: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CartonOutput {
    pub id: String,
    pub pack_task_id: String,
    pub carton_number: String,
    pub package_type: String,
    pub weight_kg: Option<String>,
    pub length_cm: Option<String>,
    pub width_cm: Option<String>,
    pub height_cm: Option<String>,
    pub tracking_number: Option<String>,
    pub label_printed: bool,
    pub created_at: String,
}

impl From<stateset_core::Carton> for CartonOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct AddCartonItemInput {
    pub carton_id: String,
    pub sku: String,
    pub quantity: String,
    pub lot_id: Option<String>,
    pub serial_number: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CartonItemOutput {
    pub id: String,
    pub carton_id: String,
    pub sku: String,
    pub quantity: String,
    pub lot_id: Option<String>,
    pub serial_number: Option<String>,
}

impl From<stateset_core::CartonItem> for CartonItemOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateShipTaskInput {
    pub order_id: String,
    pub shipment_id: String,
    pub pack_task_id: String,
    pub carrier: Option<String>,
    pub service_level: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CompleteShipInput {
    pub ship_task_id: String,
    pub tracking_number: String,
    pub shipping_cost: Option<String>,
    pub shipped_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ShipTaskOutput {
    pub id: String,
    pub order_id: String,
    pub shipment_id: String,
    pub pack_task_id: String,
    pub status: String,
    pub carrier: Option<String>,
    pub service_level: Option<String>,
    pub tracking_number: Option<String>,
    pub label_url: Option<String>,
    pub shipping_cost: Option<String>,
    pub assigned_to: Option<String>,
    pub shipped_at: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::ShipTask> for ShipTaskOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ShipTaskFilterInput {
    pub order_id: Option<String>,
    pub status: Option<String>,
    pub carrier: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<ShipTaskFilterInput> for stateset_core::ShipTaskFilter {
    type Error = Error;

    fn try_from(f: ShipTaskFilterInput) -> Result<Self> {
        Ok(Self {
            order_id: parse_optional_id::<uuid::Uuid>(f.order_id, "order")?.map(OrderId::from),
            status: parse_optional_enum(f.status, "ship status")?,
            carrier: f.carrier,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WaveBatchErrorOutput {
    pub index: u32,
    pub id: Option<String>,
    pub error: String,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WaveBatchResultOutput {
    pub succeeded: Vec<WaveOutput>,
    pub failed: Vec<WaveBatchErrorOutput>,
    pub total_attempted: u32,
    pub success_count: u32,
    pub failure_count: u32,
}

fn create_wave_from_input(input: CreateWaveInput) -> Result<stateset_core::CreateWave> {
    let order_ids: Vec<OrderId> =
        parse_id_list::<OrderId>(Some(input.order_ids), "order")?.unwrap_or_default();
    Ok(stateset_core::CreateWave {
        warehouse_id: input.warehouse_id,
        order_ids,
        priority: input.priority,
        notes: input.notes,
        created_by: input.created_by,
    })
}

#[napi]
pub struct Fulfillment {
    pub(crate) commerce: Handle,
}

#[napi]
impl Fulfillment {
    /// Create a wave
    #[napi]
    pub async fn create_wave(&self, input: CreateWaveInput) -> Result<WaveOutput> {
        let commerce = self.commerce.get()?;
        let wave = commerce
            .fulfillment()
            .create_wave(create_wave_from_input(input)?)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create wave", e))?;
        Ok(wave.into())
    }

    /// Get a wave by ID
    #[napi]
    pub async fn get_wave(&self, id: String) -> Result<Option<WaveOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let wave = commerce
            .fulfillment()
            .get_wave(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get wave", e))?;
        Ok(wave.map(|w| w.into()))
    }

    /// Get a wave by wave number
    #[napi]
    pub async fn get_wave_by_number(&self, number: String) -> Result<Option<WaveOutput>> {
        let commerce = self.commerce.get()?;
        let wave = commerce
            .fulfillment()
            .get_wave_by_number(&number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get wave by number", e))?;
        Ok(wave.map(Into::into))
    }

    /// Get order IDs belonging to a wave
    #[napi]
    pub async fn get_wave_orders(&self, wave_id: String) -> Result<Vec<String>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&wave_id, "wave_id")?;
        let orders = commerce
            .fulfillment()
            .get_wave_orders(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get wave orders", e))?;
        Ok(orders.into_iter().map(|id| id.to_string()).collect())
    }

    /// List waves, optionally filtered and paginated. No argument lists all.
    #[napi]
    pub async fn list_waves(&self, filter: Option<WaveFilterInput>) -> Result<Vec<WaveOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::WaveFilter = filter.unwrap_or_default().try_into()?;
        let waves = commerce
            .fulfillment()
            .list_waves(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list waves", e))?;
        Ok(waves.into_iter().map(|w| w.into()).collect())
    }

    /// Release a wave for picking
    #[napi]
    pub async fn release_wave(&self, id: String) -> Result<WaveOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let wave = commerce
            .fulfillment()
            .release_wave(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release wave", e))?;
        Ok(wave.into())
    }

    /// Complete a wave
    #[napi]
    pub async fn complete_wave(&self, id: String) -> Result<WaveOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let wave = commerce
            .fulfillment()
            .complete_wave(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to complete wave", e))?;
        Ok(wave.into())
    }

    /// Cancel a wave
    #[napi]
    pub async fn cancel_wave(&self, id: String) -> Result<WaveOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let wave = commerce
            .fulfillment()
            .cancel_wave(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel wave", e))?;
        Ok(wave.into())
    }

    /// Create multiple waves in a batch
    #[napi]
    pub async fn create_waves_batch(
        &self,
        inputs: Vec<CreateWaveInput>,
    ) -> Result<WaveBatchResultOutput> {
        let commerce = self.commerce.get()?;
        let core_inputs =
            inputs.into_iter().map(create_wave_from_input).collect::<Result<Vec<_>>>()?;
        let res = commerce
            .fulfillment()
            .create_waves_batch(core_inputs)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create waves batch", e))?;
        Ok(WaveBatchResultOutput {
            succeeded: res.succeeded.into_iter().map(Into::into).collect(),
            failed: res
                .failed
                .into_iter()
                .map(|err| WaveBatchErrorOutput {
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

    /// Create a pick task
    #[napi]
    pub async fn create_pick(&self, input: CreatePickTaskInput) -> Result<PickTaskOutput> {
        let commerce = self.commerce.get()?;
        let pick = commerce
            .fulfillment()
            .create_pick(stateset_core::CreatePickTask {
                wave_id: parse_optional_id::<uuid::Uuid>(input.wave_id, "wave")?.map(Into::into),
                order_id: OrderId::from(parse_uuid_str(&input.order_id, "order_id")?),
                order_item_id: stateset_core::OrderItemId::from(parse_uuid_str(
                    &input.order_item_id,
                    "order_item_id",
                )?),
                warehouse_id: input.warehouse_id,
                sku: input.sku,
                product_name: input.product_name,
                source_location_id: input.source_location_id,
                quantity_requested: parse_decimal_str(
                    &input.quantity_requested,
                    "quantity_requested",
                )?,
                lot_id: parse_optional_id::<uuid::Uuid>(input.lot_id, "lot")?,
                serial_number: input.serial_number,
                priority: input.priority,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create pick", e))?;
        convert_output(pick)
    }

    /// Create pick tasks for all line items of an order
    #[napi]
    pub async fn create_picks_for_order(
        &self,
        order_id: String,
        warehouse_id: i32,
    ) -> Result<Vec<PickTaskOutput>> {
        let commerce = self.commerce.get()?;
        let order_uuid = parse_uuid_str(&order_id, "order_id")?;
        let picks = commerce
            .fulfillment()
            .create_picks_for_order(OrderId::from(order_uuid), warehouse_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create picks for order", e))?;
        convert_outputs(picks)
    }

    /// Get a pick task by ID
    #[napi]
    pub async fn get_pick(&self, id: String) -> Result<Option<PickTaskOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let pick = commerce
            .fulfillment()
            .get_pick(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get pick", e))?;
        convert_optional_output(pick)
    }

    /// Get multiple pick tasks by IDs
    #[napi]
    pub async fn get_picks_batch(&self, ids: Vec<String>) -> Result<Vec<PickTaskOutput>> {
        let commerce = self.commerce.get()?;
        let uuids = parse_id_list::<uuid::Uuid>(Some(ids), "pick")?.unwrap_or_default();
        let picks = commerce
            .fulfillment()
            .get_picks_batch(uuids)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get picks batch", e))?;
        convert_outputs(picks)
    }

    /// Get pick tasks for an order
    #[napi]
    pub async fn get_picks_for_order(&self, order_id: String) -> Result<Vec<PickTaskOutput>> {
        let commerce = self.commerce.get()?;
        let order_uuid = parse_uuid_str(&order_id, "order_id")?;
        let picks = commerce
            .fulfillment()
            .get_picks_for_order(OrderId::from(order_uuid))
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get picks for order", e))?;
        convert_outputs(picks)
    }

    /// Get pick tasks for a wave
    #[napi]
    pub async fn get_picks_for_wave(&self, wave_id: String) -> Result<Vec<PickTaskOutput>> {
        let commerce = self.commerce.get()?;
        let wave_uuid = parse_uuid_str(&wave_id, "wave_id")?;
        let picks = commerce
            .fulfillment()
            .get_picks_for_wave(wave_uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get picks for wave", e))?;
        convert_outputs(picks)
    }

    /// List pick tasks, optionally filtered and paginated. No argument lists all.
    #[napi]
    pub async fn list_picks(
        &self,
        filter: Option<PickTaskFilterInput>,
    ) -> Result<Vec<PickTaskOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::PickTaskFilter = filter.unwrap_or_default().try_into()?;
        let picks = commerce
            .fulfillment()
            .list_picks(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list picks", e))?;
        convert_outputs(picks)
    }

    /// Count pick tasks matching an optional filter
    #[napi]
    pub async fn count_picks(&self, filter: Option<PickTaskFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::PickTaskFilter = filter.unwrap_or_default().try_into()?;
        let count = commerce
            .fulfillment()
            .count_picks(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count picks", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Assign a pick task
    #[napi]
    pub async fn assign_pick(&self, id: String, assigned_to: String) -> Result<PickTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let pick = commerce
            .fulfillment()
            .assign_pick(uuid, &assigned_to)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to assign pick", e))?;
        convert_output(pick)
    }

    /// Start a pick task
    #[napi]
    pub async fn start_pick(&self, id: String) -> Result<PickTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let pick = commerce
            .fulfillment()
            .start_pick(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to start pick", e))?;
        convert_output(pick)
    }

    /// Complete a pick task
    #[napi]
    pub async fn complete_pick(&self, input: CompletePickInput) -> Result<PickTaskOutput> {
        let commerce = self.commerce.get()?;
        let pick = commerce
            .fulfillment()
            .complete_pick(stateset_core::CompletePick {
                pick_id: parse_uuid_str(&input.pick_id, "pick_id")?,
                quantity_picked: parse_decimal_str(&input.quantity_picked, "quantity_picked")?,
                quantity_short: parse_optional_decimal_str(input.quantity_short, "quantity_short")?,
                short_reason: input.short_reason,
                lot_id: parse_optional_id::<uuid::Uuid>(input.lot_id, "lot")?,
                serial_number: input.serial_number,
                completed_by: input.completed_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to complete pick", e))?;
        convert_output(pick)
    }

    /// Report a short pick
    #[napi]
    pub async fn report_short(
        &self,
        id: String,
        short_qty: String,
        reason: String,
    ) -> Result<PickTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "pick_id")?;
        let qty = parse_decimal_str(&short_qty, "short_qty")?;
        let pick = commerce
            .fulfillment()
            .report_short(uuid, qty, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to report short pick", e))?;
        convert_output(pick)
    }

    /// Cancel a pick task
    #[napi]
    pub async fn cancel_pick(&self, id: String) -> Result<PickTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let pick = commerce
            .fulfillment()
            .cancel_pick(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel pick", e))?;
        convert_output(pick)
    }

    /// Create a pack task
    #[napi]
    pub async fn create_pack(&self, input: CreatePackTaskInput) -> Result<PackTaskOutput> {
        let commerce = self.commerce.get()?;
        let pack = commerce
            .fulfillment()
            .create_pack(stateset_core::CreatePackTask {
                order_id: OrderId::from(parse_uuid_str(&input.order_id, "order_id")?),
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create pack task", e))?;
        Ok(pack.into())
    }

    /// Get a pack task by ID
    #[napi]
    pub async fn get_pack(&self, id: String) -> Result<Option<PackTaskOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "pack_id")?;
        let pack = commerce
            .fulfillment()
            .get_pack(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get pack task", e))?;
        Ok(pack.map(Into::into))
    }

    /// List pack tasks matching an optional filter
    #[napi]
    pub async fn list_packs(
        &self,
        filter: Option<PackTaskFilterInput>,
    ) -> Result<Vec<PackTaskOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::PackTaskFilter = filter.unwrap_or_default().try_into()?;
        let packs = commerce
            .fulfillment()
            .list_packs(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list pack tasks", e))?;
        Ok(packs.into_iter().map(Into::into).collect())
    }

    /// Assign a pack task
    #[napi]
    pub async fn assign_pack(&self, id: String, assigned_to: String) -> Result<PackTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "pack_id")?;
        let pack = commerce
            .fulfillment()
            .assign_pack(uuid, &assigned_to)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to assign pack task", e))?;
        Ok(pack.into())
    }

    /// Start a pack task
    #[napi]
    pub async fn start_pack(&self, id: String) -> Result<PackTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "pack_id")?;
        let pack = commerce
            .fulfillment()
            .start_pack(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to start pack task", e))?;
        Ok(pack.into())
    }

    /// Complete a pack task
    #[napi]
    pub async fn complete_pack(&self, id: String) -> Result<PackTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "pack_id")?;
        let pack = commerce
            .fulfillment()
            .complete_pack(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to complete pack task", e))?;
        Ok(pack.into())
    }

    /// Add a carton to a pack task
    #[napi]
    pub async fn add_carton(&self, input: AddCartonInput) -> Result<CartonOutput> {
        let commerce = self.commerce.get()?;
        let carton = commerce
            .fulfillment()
            .add_carton(stateset_core::AddCarton {
                pack_task_id: parse_uuid_str(&input.pack_task_id, "pack_task_id")?,
                package_type: parse_optional_enum(input.package_type, "package type")?
                    .unwrap_or_default(),
                weight_kg: parse_optional_decimal_str(input.weight_kg, "weight_kg")?,
                length_cm: parse_optional_decimal_str(input.length_cm, "length_cm")?,
                width_cm: parse_optional_decimal_str(input.width_cm, "width_cm")?,
                height_cm: parse_optional_decimal_str(input.height_cm, "height_cm")?,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to add carton", e))?;
        Ok(carton.into())
    }

    /// Add an item to a carton
    #[napi]
    pub async fn add_carton_item(&self, input: AddCartonItemInput) -> Result<CartonItemOutput> {
        let commerce = self.commerce.get()?;
        let item = commerce
            .fulfillment()
            .add_carton_item(stateset_core::AddCartonItem {
                carton_id: parse_uuid_str(&input.carton_id, "carton_id")?,
                sku: input.sku,
                quantity: parse_decimal_str(&input.quantity, "quantity")?,
                lot_id: parse_optional_id::<uuid::Uuid>(input.lot_id, "lot")?,
                serial_number: input.serial_number,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to add carton item", e))?;
        Ok(item.into())
    }

    /// Get cartons for a pack task
    #[napi]
    pub async fn get_cartons(&self, pack_task_id: String) -> Result<Vec<CartonOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&pack_task_id, "pack_task_id")?;
        let cartons = commerce
            .fulfillment()
            .get_cartons(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get cartons", e))?;
        Ok(cartons.into_iter().map(Into::into).collect())
    }

    /// Get items in a carton
    #[napi]
    pub async fn get_carton_items(&self, carton_id: String) -> Result<Vec<CartonItemOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&carton_id, "carton_id")?;
        let items = commerce
            .fulfillment()
            .get_carton_items(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get carton items", e))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Mark a carton shipping label as printed
    #[napi]
    pub async fn mark_label_printed(&self, carton_id: String) -> Result<CartonOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&carton_id, "carton_id")?;
        let carton = commerce
            .fulfillment()
            .mark_label_printed(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark label printed", e))?;
        Ok(carton.into())
    }

    /// Cancel a pack task
    #[napi]
    pub async fn cancel_pack(&self, id: String) -> Result<PackTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "pack_id")?;
        let pack = commerce
            .fulfillment()
            .cancel_pack(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel pack task", e))?;
        Ok(pack.into())
    }

    /// Count pack tasks matching an optional filter
    #[napi]
    pub async fn count_packs(&self, filter: Option<PackTaskFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::PackTaskFilter = filter.unwrap_or_default().try_into()?;
        let count = commerce
            .fulfillment()
            .count_packs(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count pack tasks", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Create a ship task
    #[napi]
    pub async fn create_ship(&self, input: CreateShipTaskInput) -> Result<ShipTaskOutput> {
        let commerce = self.commerce.get()?;
        let ship = commerce
            .fulfillment()
            .create_ship(stateset_core::CreateShipTask {
                order_id: OrderId::from(parse_uuid_str(&input.order_id, "order_id")?),
                shipment_id: stateset_core::ShipmentId::from(parse_uuid_str(
                    &input.shipment_id,
                    "shipment_id",
                )?),
                pack_task_id: parse_uuid_str(&input.pack_task_id, "pack_task_id")?,
                carrier: input.carrier,
                service_level: input.service_level,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create ship task", e))?;
        Ok(ship.into())
    }

    /// Get a ship task by ID
    #[napi]
    pub async fn get_ship(&self, id: String) -> Result<Option<ShipTaskOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "ship_id")?;
        let ship = commerce
            .fulfillment()
            .get_ship(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get ship task", e))?;
        Ok(ship.map(Into::into))
    }

    /// List ship tasks matching an optional filter
    #[napi]
    pub async fn list_ships(
        &self,
        filter: Option<ShipTaskFilterInput>,
    ) -> Result<Vec<ShipTaskOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::ShipTaskFilter = filter.unwrap_or_default().try_into()?;
        let ships = commerce
            .fulfillment()
            .list_ships(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list ship tasks", e))?;
        Ok(ships.into_iter().map(Into::into).collect())
    }

    /// Assign a ship task
    #[napi]
    pub async fn assign_ship(&self, id: String, assigned_to: String) -> Result<ShipTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "ship_id")?;
        let ship = commerce
            .fulfillment()
            .assign_ship(uuid, &assigned_to)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to assign ship task", e))?;
        Ok(ship.into())
    }

    /// Attach a printed label URL to a ship task
    #[napi]
    pub async fn print_label(&self, id: String, label_url: String) -> Result<ShipTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "ship_id")?;
        let ship = commerce
            .fulfillment()
            .print_label(uuid, &label_url)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to print ship label", e))?;
        Ok(ship.into())
    }

    /// Complete a ship task
    #[napi]
    pub async fn complete_ship(&self, input: CompleteShipInput) -> Result<ShipTaskOutput> {
        let commerce = self.commerce.get()?;
        let ship = commerce
            .fulfillment()
            .complete_ship(stateset_core::CompleteShip {
                ship_task_id: parse_uuid_str(&input.ship_task_id, "ship_task_id")?,
                tracking_number: input.tracking_number,
                shipping_cost: parse_optional_decimal_str(input.shipping_cost, "shipping_cost")?,
                shipped_by: input.shipped_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to complete ship task", e))?;
        Ok(ship.into())
    }

    /// Cancel a ship task
    #[napi]
    pub async fn cancel_ship(&self, id: String) -> Result<ShipTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "ship_id")?;
        let ship = commerce
            .fulfillment()
            .cancel_ship(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel ship task", e))?;
        Ok(ship.into())
    }

    /// Count ship tasks matching an optional filter
    #[napi]
    pub async fn count_ships(&self, filter: Option<ShipTaskFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::ShipTaskFilter = filter.unwrap_or_default().try_into()?;
        let count = commerce
            .fulfillment()
            .count_ships(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count ship tasks", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Check if an order is ready to pack
    #[napi]
    pub async fn is_order_ready_to_pack(&self, order_id: String) -> Result<bool> {
        let commerce = self.commerce.get()?;
        let uuid = order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let ready = commerce
            .fulfillment()
            .is_order_ready_to_pack(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to check", e))?;
        Ok(ready)
    }

    /// Check if an order is ready to ship
    #[napi]
    pub async fn is_order_ready_to_ship(&self, order_id: String) -> Result<bool> {
        let commerce = self.commerce.get()?;
        let uuid = order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let ready = commerce
            .fulfillment()
            .is_order_ready_to_ship(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to check", e))?;
        Ok(ready)
    }

    /// Count waves
    #[napi]
    pub async fn count_waves(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .fulfillment()
            .count_waves(Default::default())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count waves", e))?;
        Ok(count as u32)
    }
}
