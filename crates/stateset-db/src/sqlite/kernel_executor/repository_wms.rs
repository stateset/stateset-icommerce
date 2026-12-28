//! Typed WMS, fulfillment, transfer, backorder, and inbound-shipment mutations.
use super::*;
use crate::sqlite as db;
use db::SqliteReceivingRepository as ReceivingRepo;

impl SqliteKernelExecutor {
    /// Execute `warehouse.create` under the configured kernel policy.
    pub fn execute_create_warehouse(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWarehouse>,
    ) -> Result<ExecutionReceipt<stateset_core::Warehouse>> {
        self.repository_step(
            command,
            "warehouse.create",
            "warehouse",
            "warehouse.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarehouseRepository::create_warehouse_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.location.create` under the configured kernel policy.
    pub fn execute_create_location(
        &self,
        command: &CommandEnvelope<stateset_core::CreateLocation>,
    ) -> Result<ExecutionReceipt<stateset_core::Location>> {
        self.repository_step(
            command,
            "warehouse.location.create",
            "warehouse_location",
            "warehouse.location.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarehouseRepository::create_location_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.update` under the configured kernel policy.
    pub fn execute_update_warehouse(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeWarehouse>,
    ) -> Result<ExecutionReceipt<stateset_core::Warehouse>> {
        self.repository_step(
            command,
            "warehouse.update",
            "warehouse",
            "warehouse.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarehouseRepository::update_warehouse_tx(
                    tx,
                    p.warehouse_id,
                    &p.changes,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.location.update` under the configured kernel policy.
    pub fn execute_update_location(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeLocation>,
    ) -> Result<ExecutionReceipt<stateset_core::Location>> {
        self.repository_step(
            command,
            "warehouse.location.update",
            "warehouse_location",
            "warehouse.location.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarehouseRepository::update_location_tx(
                    tx,
                    p.location_id,
                    &p.changes,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.zone.create` under the configured kernel policy.
    pub fn execute_create_warehouse_zone(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWarehouseZoneCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Zone>> {
        self.repository_step(
            command,
            "warehouse.zone.create",
            "warehouse_zone",
            "warehouse.zone.create.v1",
            |tx| {
                let p = &command.payload;
                if p.code.trim().is_empty() || p.name.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Zone code and name are required".into(),
                    ));
                }
                let result = db::SqliteWarehouseRepository::create_zone_tx(
                    tx,
                    &stateset_core::CreateZone {
                        warehouse_id: p.warehouse_id,
                        code: p.code.clone(),
                        name: p.name.clone(),
                        description: p.description.clone(),
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.zone.update` under the configured kernel policy.
    pub fn execute_update_warehouse_zone(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeWarehouseZone>,
    ) -> Result<ExecutionReceipt<stateset_core::Zone>> {
        self.repository_step(
            command,
            "warehouse.zone.update",
            "warehouse_zone",
            "warehouse.zone.update.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteWarehouseRepository::update_zone_tx(tx, p.zone_id, &p.changes)
                        .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.bin.create` under the configured kernel policy.
    pub fn execute_create_warehouse_bin(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWarehouseBinCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::WarehouseBin>> {
        self.repository_step(
            command,
            "warehouse.bin.create",
            "warehouse_bin",
            "warehouse.bin.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBinRepository::create_bin_tx(
                    tx,
                    &stateset_core::CreateWarehouseBin {
                        warehouse_id: p.warehouse_id,
                        code: p.code.clone(),
                        zone: p.zone.clone(),
                        aisle: p.aisle.clone(),
                        rack: p.rack.clone(),
                        shelf: p.shelf.clone(),
                        position: p.position.clone(),
                        bin_type: p.bin_type.unwrap_or_default(),
                        capacity: p.capacity,
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.bin.update` under the configured kernel policy.
    pub fn execute_update_warehouse_bin(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeWarehouseBin>,
    ) -> Result<ExecutionReceipt<stateset_core::WarehouseBin>> {
        self.repository_step(
            command,
            "warehouse.bin.update",
            "warehouse_bin",
            "warehouse.bin.update.v1",
            |tx| {
                let p = &command.payload;
                let capacity = if p.clear_capacity.unwrap_or(false) {
                    Some(None)
                } else {
                    p.capacity.map(Some)
                };
                let result = db::SqliteBinRepository::update_bin_tx(
                    tx,
                    p.bin_id,
                    &stateset_core::UpdateWarehouseBin {
                        zone: p.zone.clone(),
                        aisle: p.aisle.clone(),
                        rack: p.rack.clone(),
                        shelf: p.shelf.clone(),
                        position: p.position.clone(),
                        bin_type: p.bin_type,
                        is_active: p.is_active,
                        capacity,
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.inventory.adjust` under the configured kernel policy.
    pub fn execute_adjust_location_inventory(
        &self,
        command: &CommandEnvelope<stateset_core::AdjustLocationInventoryCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::LocationInventory>> {
        self.repository_step(
            command,
            "warehouse.inventory.adjust",
            "warehouse_location",
            "warehouse.inventory.adjust.v1",
            |tx| {
                let p = &command.payload;
                if p.sku.trim().is_empty() || p.reason.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "SKU and adjustment reason are required".into(),
                    ));
                }
                if p.quantity.is_zero() {
                    return Err(CommerceError::ValidationError(
                        "Adjustment quantity must be non-zero".into(),
                    ));
                }
                let result = db::SqliteWarehouseRepository::adjust_inventory_tx(
                    tx,
                    &stateset_core::AdjustLocationInventory {
                        location_id: p.location_id,
                        sku: p.sku.clone(),
                        lot_id: p.lot_id,
                        quantity: p.quantity,
                        reason: p.reason.clone(),
                        reference_type: p.reference_type.clone(),
                        reference_id: p.reference_id,
                        performed_by: Some(command.principal.id.clone()),
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.location_id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.inventory.move` under the configured kernel policy.
    pub fn execute_move_location_inventory(
        &self,
        command: &CommandEnvelope<stateset_core::MoveLocationInventoryCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::LocationMovement>> {
        self.repository_step(
            command,
            "warehouse.inventory.move",
            "warehouse_movement",
            "warehouse.inventory.move.v1",
            |tx| {
                let p = &command.payload;
                if p.sku.trim().is_empty() {
                    return Err(CommerceError::ValidationError("SKU is required".into()));
                }
                if p.quantity <= rust_decimal::Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Move quantity must be positive".into(),
                    ));
                }
                if p.from_location_id == p.to_location_id {
                    return Err(CommerceError::ValidationError(
                        "Source and destination locations must differ".into(),
                    ));
                }
                let result = db::SqliteWarehouseRepository::move_inventory_tx(
                    tx,
                    &stateset_core::MoveInventory {
                        from_location_id: p.from_location_id,
                        to_location_id: p.to_location_id,
                        sku: p.sku.clone(),
                        lot_id: p.lot_id,
                        quantity: p.quantity,
                        reason: p.reason.clone(),
                        performed_by: Some(command.principal.id.clone()),
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.bin.adjust_level` under the configured kernel policy.
    pub fn execute_adjust_bin_level(
        &self,
        command: &CommandEnvelope<stateset_core::AdjustBinLevelCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::BinLevel>> {
        self.repository_step(
            command,
            "warehouse.bin.adjust_level",
            "warehouse_bin",
            "warehouse.bin.adjust_level.v1",
            |tx| {
                let p = &command.payload;
                if p.sku.trim().is_empty() || p.reason.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "SKU and adjustment reason are required".into(),
                    ));
                }
                if p.quantity.is_zero() {
                    return Err(CommerceError::ValidationError(
                        "Adjustment quantity must be non-zero".into(),
                    ));
                }
                let result = db::SqliteBinRepository::adjust_bin_level_tx(
                    tx,
                    &stateset_core::AdjustBinLevel {
                        bin_id: p.bin_id,
                        sku: p.sku.clone(),
                        quantity: p.quantity,
                        reason: p.reason.clone(),
                        reference_type: p.reference_type.clone(),
                        reference_id: p.reference_id.clone(),
                        performed_by: Some(command.principal.id.clone()),
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.bin_id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.bin.move` under the configured kernel policy.
    pub fn execute_move_between_bins(
        &self,
        command: &CommandEnvelope<stateset_core::MoveBetweenBinsCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::BinMovement>> {
        self.repository_step(
            command,
            "warehouse.bin.move",
            "warehouse_bin",
            "warehouse.bin.move.v1",
            |tx| {
                let p = &command.payload;
                if p.sku.trim().is_empty() {
                    return Err(CommerceError::ValidationError("SKU is required".into()));
                }
                if p.quantity <= rust_decimal::Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Move quantity must be positive".into(),
                    ));
                }
                if p.from_bin_id == p.to_bin_id {
                    return Err(CommerceError::ValidationError(
                        "Source and destination bins must differ".into(),
                    ));
                }
                let result = db::SqliteBinRepository::move_between_bins_tx(
                    tx,
                    &stateset_core::MoveBetweenBins {
                        from_bin_id: p.from_bin_id,
                        to_bin_id: p.to_bin_id,
                        sku: p.sku.clone(),
                        quantity: p.quantity,
                        reason: p.reason.clone(),
                        performed_by: Some(command.principal.id.clone()),
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.count.create` under the configured kernel policy.
    pub fn execute_create_cycle_count(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCycleCount>,
    ) -> Result<ExecutionReceipt<stateset_core::CycleCount>> {
        self.repository_step(
            command,
            "warehouse.count.create",
            "cycle_count",
            "warehouse.count.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarehouseRepository::create_cycle_count_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.count.record` under the configured kernel policy.
    pub fn execute_record_cycle_counts(
        &self,
        command: &CommandEnvelope<stateset_core::RecordCycleCounts>,
    ) -> Result<ExecutionReceipt<stateset_core::CycleCount>> {
        self.repository_step(
            command,
            "warehouse.count.record",
            "cycle_count",
            "warehouse.count.record.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarehouseRepository::record_cycle_counts_tx(
                    tx,
                    p.cycle_count_id,
                    &p.counts,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.count.start` under the configured kernel policy.
    pub fn execute_start_cycle_count(
        &self,
        command: &CommandEnvelope<stateset_core::CycleCountTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CycleCount>> {
        self.repository_step(
            command,
            "warehouse.count.start",
            "cycle_count",
            "warehouse.count.start.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarehouseRepository::transition_cycle_count_tx(
                    tx,
                    p.cycle_count_id,
                    stateset_core::CycleCountStatus::InProgress,
                    false,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.count.complete` under the configured kernel policy.
    pub fn execute_complete_cycle_count(
        &self,
        command: &CommandEnvelope<stateset_core::CycleCountTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CycleCount>> {
        self.repository_step(
            command,
            "warehouse.count.complete",
            "cycle_count",
            "warehouse.count.complete.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteWarehouseRepository::complete_cycle_count_tx(tx, p.cycle_count_id)
                        .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.count.cancel` under the configured kernel policy.
    pub fn execute_cancel_cycle_count(
        &self,
        command: &CommandEnvelope<stateset_core::CycleCountTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CycleCount>> {
        self.repository_step(
            command,
            "warehouse.count.cancel",
            "cycle_count",
            "warehouse.count.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarehouseRepository::transition_cycle_count_tx(
                    tx,
                    p.cycle_count_id,
                    stateset_core::CycleCountStatus::Cancelled,
                    false,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `receiving.put_away.cancel` under the configured kernel policy.
    pub fn execute_cancel_put_away(
        &self,
        command: &CommandEnvelope<stateset_core::PutAwayTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PutAway>> {
        self.repository_step(
            command,
            "receiving.put_away.cancel",
            "put_away",
            "receiving.put_away.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = ReceivingRepo::cancel_put_away_tx(tx, p.put_away_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }
    /// Execute `fulfillment.wave.create` under the configured kernel policy.
    pub fn execute_create_fulfillment_wave(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWave>,
    ) -> Result<ExecutionReceipt<stateset_core::Wave>> {
        self.repository_step(
            command,
            "fulfillment.wave.create",
            "wave",
            "fulfillment.wave.create.v1",
            |tx| {
                let p = &command.payload;
                let request = stateset_core::CreateWave {
                    created_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result = db::SqliteFulfillmentRepository::create_wave_tx(tx, &request)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.wave.release` under the configured kernel policy.
    pub fn execute_release_fulfillment_wave(
        &self,
        command: &CommandEnvelope<stateset_core::WaveTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Wave>> {
        self.repository_step(
            command,
            "fulfillment.wave.release",
            "wave",
            "fulfillment.wave.release.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::release_wave_tx(tx, p.wave_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.wave.complete` under the configured kernel policy.
    pub fn execute_complete_fulfillment_wave(
        &self,
        command: &CommandEnvelope<stateset_core::WaveTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Wave>> {
        self.repository_step(
            command,
            "fulfillment.wave.complete",
            "wave",
            "fulfillment.wave.complete.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::complete_wave_tx(tx, p.wave_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.wave.cancel` under the configured kernel policy.
    pub fn execute_cancel_fulfillment_wave(
        &self,
        command: &CommandEnvelope<stateset_core::WaveTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Wave>> {
        self.repository_step(
            command,
            "fulfillment.wave.cancel",
            "wave",
            "fulfillment.wave.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::cancel_wave_tx(tx, p.wave_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pick.assign` under the configured kernel policy.
    pub fn execute_assign_pick_task(
        &self,
        command: &CommandEnvelope<stateset_core::AssignPickTask>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.assign",
            "pick_task",
            "fulfillment.pick.assign.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteFulfillmentRepository::assign_pick_tx(tx, p.pick_id, &p.assigned_to)
                        .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pick.start` under the configured kernel policy.
    pub fn execute_start_pick_task(
        &self,
        command: &CommandEnvelope<stateset_core::PickTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.start",
            "pick_task",
            "fulfillment.pick.start.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::start_pick_tx(tx, p.pick_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pick.cancel` under the configured kernel policy.
    pub fn execute_cancel_pick_task(
        &self,
        command: &CommandEnvelope<stateset_core::PickTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.cancel",
            "pick_task",
            "fulfillment.pick.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::cancel_pick_tx(tx, p.pick_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pick.create` under the configured kernel policy.
    pub fn execute_create_pick_task(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePickTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.create",
            "pick_task",
            "fulfillment.pick.create.v1",
            |tx| {
                let p = &command.payload;
                if p.sku.trim().is_empty() {
                    return Err(CommerceError::ValidationError("SKU is required".into()));
                }
                if p.quantity_requested <= rust_decimal::Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Pick quantity requested must be positive".into(),
                    ));
                }
                let result = db::SqliteFulfillmentRepository::insert_pick_tx(
                    tx,
                    &stateset_core::CreatePickTask {
                        wave_id: p.wave_id,
                        order_id: p.order_id,
                        order_item_id: p.order_item_id,
                        warehouse_id: p.warehouse_id,
                        sku: p.sku.clone(),
                        product_name: p.product_name.clone(),
                        source_location_id: p.source_location_id,
                        quantity_requested: p.quantity_requested,
                        lot_id: p.lot_id,
                        serial_number: p.serial_number.clone(),
                        priority: p.priority,
                        notes: p.notes.clone(),
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pick.create_for_order` under the configured kernel policy.
    pub fn execute_create_picks_for_order(
        &self,
        command: &CommandEnvelope<stateset_core::CreateOrderPicksCommand>,
    ) -> Result<ExecutionReceipt<Vec<stateset_core::PickTask>>> {
        self.repository_step(
            command,
            "fulfillment.pick.create_for_order",
            "order",
            "fulfillment.pick.create_for_order.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::create_picks_for_order_tx(
                    tx,
                    p.order_id,
                    p.warehouse_id,
                )
                .map_err(db::map_db_error)?;
                Ok((p.order_id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pick.complete` under the configured kernel policy.
    pub fn execute_complete_pick_task(
        &self,
        command: &CommandEnvelope<stateset_core::CompletePickTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.complete",
            "pick_task",
            "fulfillment.pick.complete.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::complete_pick_tx(
                    tx,
                    &stateset_core::CompletePick {
                        pick_id: p.pick_id,
                        quantity_picked: p.quantity_picked,
                        quantity_short: p.quantity_short,
                        short_reason: p.short_reason.clone(),
                        lot_id: p.lot_id,
                        serial_number: p.serial_number.clone(),
                        completed_by: Some(command.principal.id.clone()),
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pick.report_short` under the configured kernel policy.
    pub fn execute_report_pick_short(
        &self,
        command: &CommandEnvelope<stateset_core::ReportPickShortCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.report_short",
            "pick_task",
            "fulfillment.pick.report_short.v1",
            |tx| {
                let p = &command.payload;
                if p.reason.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Shortage reason is required".into(),
                    ));
                }
                let result = db::SqliteFulfillmentRepository::report_short_tx(
                    tx,
                    p.pick_id,
                    p.short_quantity,
                    &p.reason,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pack.create` under the configured kernel policy.
    pub fn execute_create_pack_task(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePackTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PackTask>> {
        self.repository_step(
            command,
            "fulfillment.pack.create",
            "pack_task",
            "fulfillment.pack.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::create_pack_tx(
                    tx,
                    &stateset_core::CreatePackTask { order_id: p.order_id, notes: p.notes.clone() },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pack.assign` under the configured kernel policy.
    pub fn execute_assign_pack_task(
        &self,
        command: &CommandEnvelope<stateset_core::AssignPackTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PackTask>> {
        self.repository_step(
            command,
            "fulfillment.pack.assign",
            "pack_task",
            "fulfillment.pack.assign.v1",
            |tx| {
                let p = &command.payload;
                if p.assigned_to.trim().is_empty() {
                    return Err(CommerceError::ValidationError("Assignee is required".into()));
                }
                let result = db::SqliteFulfillmentRepository::assign_pack_tx(
                    tx,
                    p.pack_task_id,
                    &p.assigned_to,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pack.start` under the configured kernel policy.
    pub fn execute_start_pack_task(
        &self,
        command: &CommandEnvelope<stateset_core::PackTaskTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PackTask>> {
        self.repository_step(
            command,
            "fulfillment.pack.start",
            "pack_task",
            "fulfillment.pack.start.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::start_pack_tx(tx, p.pack_task_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pack.complete` under the configured kernel policy.
    pub fn execute_complete_pack_task(
        &self,
        command: &CommandEnvelope<stateset_core::PackTaskTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PackTask>> {
        self.repository_step(
            command,
            "fulfillment.pack.complete",
            "pack_task",
            "fulfillment.pack.complete.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::complete_pack_tx(tx, p.pack_task_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.pack.cancel` under the configured kernel policy.
    pub fn execute_cancel_pack_task(
        &self,
        command: &CommandEnvelope<stateset_core::PackTaskTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PackTask>> {
        self.repository_step(
            command,
            "fulfillment.pack.cancel",
            "pack_task",
            "fulfillment.pack.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::cancel_pack_tx(tx, p.pack_task_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.carton.add` under the configured kernel policy.
    pub fn execute_add_pack_carton(
        &self,
        command: &CommandEnvelope<stateset_core::AddCartonCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Carton>> {
        self.repository_step(
            command,
            "fulfillment.carton.add",
            "carton",
            "fulfillment.carton.add.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::add_carton_tx(
                    tx,
                    &stateset_core::AddCarton {
                        pack_task_id: p.pack_task_id,
                        package_type: p.package_type.unwrap_or_default(),
                        weight_kg: p.weight_kg,
                        length_cm: p.length_cm,
                        width_cm: p.width_cm,
                        height_cm: p.height_cm,
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.carton.item.add` under the configured kernel policy.
    pub fn execute_add_carton_item(
        &self,
        command: &CommandEnvelope<stateset_core::AddCartonItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::CartonItem>> {
        self.repository_step(
            command,
            "fulfillment.carton.item.add",
            "carton",
            "fulfillment.carton.item.add.v1",
            |tx| {
                let p = &command.payload;
                if p.sku.trim().is_empty() {
                    return Err(CommerceError::ValidationError("SKU is required".into()));
                }
                if p.quantity <= rust_decimal::Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Carton item quantity must be positive".into(),
                    ));
                }
                let result = db::SqliteFulfillmentRepository::add_carton_item_tx(
                    tx,
                    &stateset_core::AddCartonItem {
                        carton_id: p.carton_id,
                        sku: p.sku.clone(),
                        quantity: p.quantity,
                        lot_id: p.lot_id,
                        serial_number: p.serial_number.clone(),
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.carton_id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.carton.mark_label_printed` under the configured kernel policy.
    pub fn execute_mark_carton_label_printed(
        &self,
        command: &CommandEnvelope<stateset_core::CartonTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Carton>> {
        self.repository_step(
            command,
            "fulfillment.carton.mark_label_printed",
            "carton",
            "fulfillment.carton.mark_label_printed.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteFulfillmentRepository::mark_label_printed_tx(tx, p.carton_id)
                        .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.ship.create` under the configured kernel policy.
    pub fn execute_create_ship_task(
        &self,
        command: &CommandEnvelope<stateset_core::CreateShipTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipTask>> {
        self.repository_step(
            command,
            "fulfillment.ship.create",
            "ship_task",
            "fulfillment.ship.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::create_ship_tx(
                    tx,
                    &stateset_core::CreateShipTask {
                        order_id: p.order_id,
                        shipment_id: p.shipment_id,
                        pack_task_id: p.pack_task_id,
                        carrier: p.carrier.clone(),
                        service_level: p.service_level.clone(),
                        notes: p.notes.clone(),
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.ship.assign` under the configured kernel policy.
    pub fn execute_assign_ship_task(
        &self,
        command: &CommandEnvelope<stateset_core::AssignShipTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipTask>> {
        self.repository_step(
            command,
            "fulfillment.ship.assign",
            "ship_task",
            "fulfillment.ship.assign.v1",
            |tx| {
                let p = &command.payload;
                if p.assigned_to.trim().is_empty() {
                    return Err(CommerceError::ValidationError("Assignee is required".into()));
                }
                let result = db::SqliteFulfillmentRepository::assign_ship_tx(
                    tx,
                    p.ship_task_id,
                    &p.assigned_to,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.ship.print_label` under the configured kernel policy.
    pub fn execute_print_ship_task_label(
        &self,
        command: &CommandEnvelope<stateset_core::PrintShipLabelCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipTask>> {
        self.repository_step(
            command,
            "fulfillment.ship.print_label",
            "ship_task",
            "fulfillment.ship.print_label.v1",
            |tx| {
                let p = &command.payload;
                if p.label_url.trim().is_empty() {
                    return Err(CommerceError::ValidationError("Label URL is required".into()));
                }
                let result = db::SqliteFulfillmentRepository::print_label_tx(
                    tx,
                    p.ship_task_id,
                    &p.label_url,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.ship.complete` under the configured kernel policy.
    pub fn execute_complete_ship_task(
        &self,
        command: &CommandEnvelope<stateset_core::CompleteShipTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipTask>> {
        self.repository_step(
            command,
            "fulfillment.ship.complete",
            "ship_task",
            "fulfillment.ship.complete.v1",
            |tx| {
                let p = &command.payload;
                if p.tracking_number.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Tracking number is required".into(),
                    ));
                }
                if p.shipping_cost.is_some_and(|c| c < rust_decimal::Decimal::ZERO) {
                    return Err(CommerceError::ValidationError(
                        "Shipping cost cannot be negative".into(),
                    ));
                }
                let result = db::SqliteFulfillmentRepository::complete_ship_tx(
                    tx,
                    &stateset_core::CompleteShip {
                        ship_task_id: p.ship_task_id,
                        tracking_number: p.tracking_number.clone(),
                        shipping_cost: p.shipping_cost,
                        shipped_by: Some(command.principal.id.clone()),
                    },
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `fulfillment.ship.cancel` under the configured kernel policy.
    pub fn execute_cancel_ship_task(
        &self,
        command: &CommandEnvelope<stateset_core::ShipTaskTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipTask>> {
        self.repository_step(
            command,
            "fulfillment.ship.cancel",
            "ship_task",
            "fulfillment.ship.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteFulfillmentRepository::cancel_ship_tx(tx, p.ship_task_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `transfers.create` under the configured kernel policy.
    pub fn execute_create_transfer_order(
        &self,
        command: &CommandEnvelope<stateset_core::CreateTransferOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::TransferOrder>> {
        self.repository_quantity_step(
            command,
            "transfers.create",
            "transfer_order",
            "transfers.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteTransferOrderRepository::create_tx(tx, p)
                    .map_err(db::map_db_error)?;
                let observed_qty = result.total_quantity();
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
    }

    /// Execute `transfers.ship` under the configured kernel policy.
    pub fn execute_ship_transfer_order(
        &self,
        command: &CommandEnvelope<stateset_core::TransferOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::TransferOrder>> {
        self.repository_step(
            command,
            "transfers.ship",
            "transfer_order",
            "transfers.ship.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteTransferOrderRepository::ship_tx(tx, p.transfer_order_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `transfers.cancel` under the configured kernel policy.
    pub fn execute_cancel_transfer_order(
        &self,
        command: &CommandEnvelope<stateset_core::TransferOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::TransferOrder>> {
        self.repository_step(
            command,
            "transfers.cancel",
            "transfer_order",
            "transfers.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteTransferOrderRepository::cancel_tx(tx, p.transfer_order_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `transfers.complete` under the configured kernel policy.
    pub fn execute_complete_transfer_order_receiving(
        &self,
        command: &CommandEnvelope<stateset_core::TransferOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::TransferOrder>> {
        self.repository_step(
            command,
            "transfers.complete",
            "transfer_order",
            "transfers.complete.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteTransferOrderRepository::complete_receiving_tx(
                    tx,
                    p.transfer_order_id,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `transfers.receive_line` under the configured kernel policy.
    pub fn execute_receive_transfer_order_line(
        &self,
        command: &CommandEnvelope<stateset_core::ReceiveTransferLine>,
    ) -> Result<ExecutionReceipt<stateset_core::TransferOrder>> {
        self.repository_quantity_step(
            command,
            "transfers.receive_line",
            "transfer_order",
            "transfers.receive_line.v1",
            |tx| {
                let p = &command.payload;
                let observed_qty = p.quantity;
                let result = db::SqliteTransferOrderRepository::receive_line_tx(
                    tx,
                    p.transfer_order_id,
                    p.item_id,
                    p.quantity,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
    }
    /// Execute `ledger.posting_config.set` under the configured kernel policy.
    pub fn execute_set_gl_posting_config(
        &self,
        command: &CommandEnvelope<stateset_core::CreateAutoPostingConfig>,
    ) -> Result<ExecutionReceipt<stateset_core::AutoPostingConfig>> {
        self.repository_step(
            command,
            "ledger.posting_config.set",
            "gl_auto_posting_config",
            "ledger.posting_config.set.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteGeneralLedgerRepository::set_auto_posting_config_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ledger.period.reclose` under the configured kernel policy.
    pub fn execute_reclose_gl_period(
        &self,
        command: &CommandEnvelope<stateset_core::GlPeriodTarget>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        self.repository_step(
            command,
            "ledger.period.reclose",
            "gl_period",
            "ledger.period.reclose.v1",
            |tx| {
                let p = &command.payload;
                let result = db::ledger_close::reclose(tx, p.period_id, &command.principal.id)
                    .map_err(db::map_db_error)?;
                Ok((p.period_id.to_string(), result))
            },
        )
    }
    /// Execute `backorders.create` under the configured kernel policy.
    pub fn execute_create_backorder(
        &self,
        command: &CommandEnvelope<stateset_core::CreateBackorder>,
    ) -> Result<ExecutionReceipt<stateset_core::Backorder>> {
        self.repository_quantity_step(
            command,
            "backorders.create",
            "backorder",
            "backorders.create.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::backorder::create_backorder_in_tx(tx, p).map_err(db::map_db_error)?;
                let observed_qty = result.quantity_ordered;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
    }

    /// Execute `backorders.update` under the configured kernel policy.
    pub fn execute_update_backorder(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeBackorder>,
    ) -> Result<ExecutionReceipt<stateset_core::Backorder>> {
        self.repository_step(
            command,
            "backorders.update",
            "backorder",
            "backorders.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBackorderRepository::update_backorder_tx(
                    tx,
                    p.backorder_id,
                    &p.changes,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `backorders.cancel` under the configured kernel policy.
    pub fn execute_cancel_backorder(
        &self,
        command: &CommandEnvelope<stateset_core::BackorderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Backorder>> {
        self.repository_step(
            command,
            "backorders.cancel",
            "backorder",
            "backorders.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBackorderRepository::cancel_backorder_tx(tx, p.backorder_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `backorders.fulfill` under the configured kernel policy.
    pub fn execute_fulfill_backorder(
        &self,
        command: &CommandEnvelope<stateset_core::FulfillBackorder>,
    ) -> Result<ExecutionReceipt<stateset_core::Backorder>> {
        self.repository_quantity_step(
            command,
            "backorders.fulfill",
            "backorder",
            "backorders.fulfill.v1",
            |tx| {
                let p = &command.payload;
                let observed_qty = p.quantity;
                let request = stateset_core::FulfillBackorder {
                    fulfilled_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result = db::SqliteBackorderRepository::fulfill_backorder_tx(tx, &request)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
    }

    /// Execute `backorders.allocate` under the configured kernel policy.
    pub fn execute_allocate_backorder(
        &self,
        command: &CommandEnvelope<stateset_core::AllocateBackorder>,
    ) -> Result<ExecutionReceipt<stateset_core::BackorderAllocation>> {
        self.repository_quantity_step(
            command,
            "backorders.allocate",
            "backorder_allocation",
            "backorders.allocate.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBackorderRepository::allocate_backorder_tx(tx, p)
                    .map_err(db::map_db_error)?;
                let observed_qty = result.quantity;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
    }

    /// Execute `backorders.allocation.confirm` under the configured kernel policy.
    pub fn execute_confirm_backorder_allocation(
        &self,
        command: &CommandEnvelope<stateset_core::BackorderAllocationTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::BackorderAllocation>> {
        self.repository_step(
            command,
            "backorders.allocation.confirm",
            "backorder_allocation",
            "backorders.allocation.confirm.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBackorderRepository::new(self.pool.clone())
                    .confirm_allocation_tx(tx, p.allocation_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `backorders.allocation.release` under the configured kernel policy.
    pub fn execute_release_backorder_allocation(
        &self,
        command: &CommandEnvelope<stateset_core::BackorderAllocationTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::BackorderAllocation>> {
        self.repository_step(
            command,
            "backorders.allocation.release",
            "backorder_allocation",
            "backorders.allocation.release.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBackorderRepository::new(self.pool.clone())
                    .release_allocation_tx(tx, p.allocation_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `backorders.allocation.expire` under the configured kernel policy.
    pub fn execute_expire_backorder_allocations(
        &self,
        command: &CommandEnvelope<stateset_core::ExpireBackorderAllocations>,
    ) -> Result<ExecutionReceipt<u32>> {
        self.repository_step(
            command,
            "backorders.allocation.expire",
            "backorder_allocation",
            "backorders.allocation.expire.v1",
            |tx| {
                let result = db::SqliteBackorderRepository::expire_allocations_tx(tx)
                    .map_err(db::map_db_error)?;
                Ok((command.store_id.as_deref().unwrap_or_default().to_string(), result))
            },
        )
    }
    /// Execute `warehouse.inbound.create` under the configured kernel policy.
    pub fn execute_create_inbound_shipment(
        &self,
        command: &CommandEnvelope<stateset_core::CreateInboundShipment>,
    ) -> Result<ExecutionReceipt<stateset_core::InboundShipment>> {
        self.repository_step(
            command,
            "warehouse.inbound.create",
            "inbound_shipment",
            "warehouse.inbound.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteInboundShipmentRepository::create_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.inbound.in_transit` under the configured kernel policy.
    pub fn execute_mark_inbound_shipment_in_transit(
        &self,
        command: &CommandEnvelope<stateset_core::InboundShipmentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::InboundShipment>> {
        self.repository_step(
            command,
            "warehouse.inbound.in_transit",
            "inbound_shipment",
            "warehouse.inbound.in_transit.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteInboundShipmentRepository::advance_status_tx(
                    tx,
                    p.shipment_id,
                    stateset_core::InboundShipmentStatus::InTransit,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.inbound.arrive` under the configured kernel policy.
    pub fn execute_mark_inbound_shipment_arrived(
        &self,
        command: &CommandEnvelope<stateset_core::InboundShipmentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::InboundShipment>> {
        self.repository_step(
            command,
            "warehouse.inbound.arrive",
            "inbound_shipment",
            "warehouse.inbound.arrive.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteInboundShipmentRepository::advance_status_tx(
                    tx,
                    p.shipment_id,
                    stateset_core::InboundShipmentStatus::Arrived,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.inbound.receive_line` under the configured kernel policy.
    pub fn execute_receive_inbound_shipment_line(
        &self,
        command: &CommandEnvelope<stateset_core::ReceiveInboundLine>,
    ) -> Result<ExecutionReceipt<stateset_core::InboundShipment>> {
        self.repository_step(
            command,
            "warehouse.inbound.receive_line",
            "inbound_shipment",
            "warehouse.inbound.receive_line.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteInboundShipmentRepository::receive_line_tx(
                    tx,
                    p.shipment_id,
                    p.item_id,
                    p.quantity,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `warehouse.inbound.cancel` under the configured kernel policy.
    pub fn execute_cancel_inbound_shipment(
        &self,
        command: &CommandEnvelope<stateset_core::InboundShipmentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::InboundShipment>> {
        self.repository_step(
            command,
            "warehouse.inbound.cancel",
            "inbound_shipment",
            "warehouse.inbound.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteInboundShipmentRepository::cancel_tx(tx, p.shipment_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }
    /// Execute `inventory.order.fulfill` under the configured kernel policy.
    pub fn execute_fulfill_order_stock(
        &self,
        command: &CommandEnvelope<stateset_core::OrderStockTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "inventory.order.fulfill",
            "order",
            "inventory.order.fulfill.v1",
            |tx| {
                let p = &command.payload;
                SqliteInventoryRepository::fulfill_order_stock_tx(tx, p.order_id)
                    .map_err(db::map_db_error)?;
                let result = p.order_id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `payments.fail` under the configured kernel policy.
    pub fn execute_mark_failed_payment(
        &self,
        command: &CommandEnvelope<stateset_core::FailPaymentCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Payment>> {
        self.repository_step(command, "payments.fail", "payment", "payments.fail.v1", |tx| {
            let p = &command.payload;
            let result = db::SqlitePaymentRepository::mark_failed_tx(
                tx,
                p.payment_id,
                &p.reason,
                p.code.as_deref(),
            )
            .map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `payments.cancel` under the configured kernel policy.
    pub fn execute_cancel_payment(
        &self,
        command: &CommandEnvelope<stateset_core::CancelPaymentCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Payment>> {
        self.repository_step(command, "payments.cancel", "payment", "payments.cancel.v1", |tx| {
            let p = &command.payload;
            let changes = stateset_core::UpdatePayment {
                status: Some(stateset_core::PaymentTransactionStatus::Cancelled),
                ..Default::default()
            };
            let result = db::SqlitePaymentRepository::update_tx(tx, p.payment_id, &changes)
                .map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }
}
