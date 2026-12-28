//! Typed WMS, fulfillment, transfer, backorder, and inbound-shipment mutations.
use super::*;
use crate::postgres as db;
use db::PgReceivingRepository as ReceivingRepo;

impl PgKernelExecutor {
    /// Execute `warehouse.create` under the configured kernel policy.
    pub async fn execute_create_warehouse_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWarehouse>,
    ) -> Result<ExecutionReceipt<stateset_core::Warehouse>> {
        self.repository_step(
            command,
            "warehouse.create",
            "warehouse",
            "warehouse.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgWarehouseRepository::create_warehouse_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.location.create` under the configured kernel policy.
    pub async fn execute_create_location_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateLocation>,
    ) -> Result<ExecutionReceipt<stateset_core::Location>> {
        self.repository_step(
            command,
            "warehouse.location.create",
            "warehouse_location",
            "warehouse.location.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgWarehouseRepository::create_location_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.update` under the configured kernel policy.
    pub async fn execute_update_warehouse_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeWarehouse>,
    ) -> Result<ExecutionReceipt<stateset_core::Warehouse>> {
        self.repository_step(
            command,
            "warehouse.update",
            "warehouse",
            "warehouse.update.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgWarehouseRepository::update_warehouse_tx(
                    tx,
                    p.warehouse_id,
                    p.changes.clone(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.location.update` under the configured kernel policy.
    pub async fn execute_update_location_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeLocation>,
    ) -> Result<ExecutionReceipt<stateset_core::Location>> {
        self.repository_step(
            command,
            "warehouse.location.update",
            "warehouse_location",
            "warehouse.location.update.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgWarehouseRepository::update_location_tx(
                    tx,
                    p.location_id,
                    p.changes.clone(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.zone.create` under the configured kernel policy.
    pub async fn execute_create_warehouse_zone_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWarehouseZoneCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Zone>> {
        self.repository_step(
            command,
            "warehouse.zone.create",
            "warehouse_zone",
            "warehouse.zone.create.v1",
            async |tx| {
                let p = &command.payload;
                if p.code.trim().is_empty() || p.name.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Zone code and name are required".into(),
                    ));
                }
                let result = db::PgWarehouseRepository::create_zone_tx(
                    tx,
                    stateset_core::CreateZone {
                        warehouse_id: p.warehouse_id,
                        code: p.code.clone(),
                        name: p.name.clone(),
                        description: p.description.clone(),
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.zone.update` under the configured kernel policy.
    pub async fn execute_update_warehouse_zone_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeWarehouseZone>,
    ) -> Result<ExecutionReceipt<stateset_core::Zone>> {
        self.repository_step(
            command,
            "warehouse.zone.update",
            "warehouse_zone",
            "warehouse.zone.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgWarehouseRepository::update_zone_tx(tx, p.zone_id, p.changes.clone())
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.bin.create` under the configured kernel policy.
    pub async fn execute_create_warehouse_bin_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWarehouseBinCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::WarehouseBin>> {
        self.repository_step(
            command,
            "warehouse.bin.create",
            "warehouse_bin",
            "warehouse.bin.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgBinRepository::create_bin_tx(
                    tx,
                    stateset_core::CreateWarehouseBin {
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
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.bin.update` under the configured kernel policy.
    pub async fn execute_update_warehouse_bin_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeWarehouseBin>,
    ) -> Result<ExecutionReceipt<stateset_core::WarehouseBin>> {
        self.repository_step(
            command,
            "warehouse.bin.update",
            "warehouse_bin",
            "warehouse.bin.update.v1",
            async |tx| {
                let p = &command.payload;
                let capacity = if p.clear_capacity.unwrap_or(false) {
                    Some(None)
                } else {
                    p.capacity.map(Some)
                };
                let result = db::PgBinRepository::update_bin_tx(
                    tx,
                    p.bin_id,
                    stateset_core::UpdateWarehouseBin {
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
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.inventory.adjust` under the configured kernel policy.
    pub async fn execute_adjust_location_inventory_async(
        &self,
        command: &CommandEnvelope<stateset_core::AdjustLocationInventoryCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::LocationInventory>> {
        self.repository_step(
            command,
            "warehouse.inventory.adjust",
            "warehouse_location",
            "warehouse.inventory.adjust.v1",
            async |tx| {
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
                let result = db::PgWarehouseRepository::adjust_inventory_tx(
                    tx,
                    stateset_core::AdjustLocationInventory {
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
                .await?;
                Ok((result.location_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.inventory.move` under the configured kernel policy.
    pub async fn execute_move_location_inventory_async(
        &self,
        command: &CommandEnvelope<stateset_core::MoveLocationInventoryCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::LocationMovement>> {
        self.repository_step(
            command,
            "warehouse.inventory.move",
            "warehouse_movement",
            "warehouse.inventory.move.v1",
            async |tx| {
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
                let result = db::PgWarehouseRepository::move_inventory_tx(
                    tx,
                    stateset_core::MoveInventory {
                        from_location_id: p.from_location_id,
                        to_location_id: p.to_location_id,
                        sku: p.sku.clone(),
                        lot_id: p.lot_id,
                        quantity: p.quantity,
                        reason: p.reason.clone(),
                        performed_by: Some(command.principal.id.clone()),
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.bin.adjust_level` under the configured kernel policy.
    pub async fn execute_adjust_bin_level_async(
        &self,
        command: &CommandEnvelope<stateset_core::AdjustBinLevelCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::BinLevel>> {
        self.repository_step(
            command,
            "warehouse.bin.adjust_level",
            "warehouse_bin",
            "warehouse.bin.adjust_level.v1",
            async |tx| {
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
                let result = db::PgBinRepository::adjust_bin_level_tx(
                    tx,
                    stateset_core::AdjustBinLevel {
                        bin_id: p.bin_id,
                        sku: p.sku.clone(),
                        quantity: p.quantity,
                        reason: p.reason.clone(),
                        reference_type: p.reference_type.clone(),
                        reference_id: p.reference_id.clone(),
                        performed_by: Some(command.principal.id.clone()),
                    },
                )
                .await?;
                Ok((result.bin_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.bin.move` under the configured kernel policy.
    pub async fn execute_move_between_bins_async(
        &self,
        command: &CommandEnvelope<stateset_core::MoveBetweenBinsCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::BinMovement>> {
        self.repository_step(
            command,
            "warehouse.bin.move",
            "warehouse_bin",
            "warehouse.bin.move.v1",
            async |tx| {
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
                let result = db::PgBinRepository::move_between_bins_tx(
                    tx,
                    stateset_core::MoveBetweenBins {
                        from_bin_id: p.from_bin_id,
                        to_bin_id: p.to_bin_id,
                        sku: p.sku.clone(),
                        quantity: p.quantity,
                        reason: p.reason.clone(),
                        performed_by: Some(command.principal.id.clone()),
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.count.create` under the configured kernel policy.
    pub async fn execute_create_cycle_count_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCycleCount>,
    ) -> Result<ExecutionReceipt<stateset_core::CycleCount>> {
        self.repository_step(
            command,
            "warehouse.count.create",
            "cycle_count",
            "warehouse.count.create.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgWarehouseRepository::create_cycle_count_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.count.record` under the configured kernel policy.
    pub async fn execute_record_cycle_counts_async(
        &self,
        command: &CommandEnvelope<stateset_core::RecordCycleCounts>,
    ) -> Result<ExecutionReceipt<stateset_core::CycleCount>> {
        self.repository_step(
            command,
            "warehouse.count.record",
            "cycle_count",
            "warehouse.count.record.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgWarehouseRepository::record_cycle_counts_tx(
                    tx,
                    p.cycle_count_id,
                    &p.counts,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.count.start` under the configured kernel policy.
    pub async fn execute_start_cycle_count_async(
        &self,
        command: &CommandEnvelope<stateset_core::CycleCountTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CycleCount>> {
        self.repository_step(
            command,
            "warehouse.count.start",
            "cycle_count",
            "warehouse.count.start.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgWarehouseRepository::transition_cycle_count_tx(
                    tx,
                    p.cycle_count_id,
                    stateset_core::CycleCountStatus::InProgress,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.count.complete` under the configured kernel policy.
    pub async fn execute_complete_cycle_count_async(
        &self,
        command: &CommandEnvelope<stateset_core::CycleCountTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CycleCount>> {
        self.repository_step(
            command,
            "warehouse.count.complete",
            "cycle_count",
            "warehouse.count.complete.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgWarehouseRepository::complete_cycle_count_tx(tx, p.cycle_count_id)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.count.cancel` under the configured kernel policy.
    pub async fn execute_cancel_cycle_count_async(
        &self,
        command: &CommandEnvelope<stateset_core::CycleCountTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CycleCount>> {
        self.repository_step(
            command,
            "warehouse.count.cancel",
            "cycle_count",
            "warehouse.count.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgWarehouseRepository::transition_cycle_count_tx(
                    tx,
                    p.cycle_count_id,
                    stateset_core::CycleCountStatus::Cancelled,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `receiving.put_away.cancel` under the configured kernel policy.
    pub async fn execute_cancel_put_away_async(
        &self,
        command: &CommandEnvelope<stateset_core::PutAwayTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PutAway>> {
        self.repository_step(
            command,
            "receiving.put_away.cancel",
            "put_away",
            "receiving.put_away.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = ReceivingRepo::cancel_put_away_tx(tx, p.put_away_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `fulfillment.wave.create` under the configured kernel policy.
    pub async fn execute_create_fulfillment_wave_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWave>,
    ) -> Result<ExecutionReceipt<stateset_core::Wave>> {
        self.repository_step(
            command,
            "fulfillment.wave.create",
            "wave",
            "fulfillment.wave.create.v1",
            async |tx| {
                let p = &command.payload;
                let request = stateset_core::CreateWave {
                    created_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result = db::PgFulfillmentRepository::create_wave_tx(tx, request).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.wave.release` under the configured kernel policy.
    pub async fn execute_release_fulfillment_wave_async(
        &self,
        command: &CommandEnvelope<stateset_core::WaveTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Wave>> {
        self.repository_step(
            command,
            "fulfillment.wave.release",
            "wave",
            "fulfillment.wave.release.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFulfillmentRepository::release_wave_tx(tx, p.wave_id.into()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.wave.complete` under the configured kernel policy.
    pub async fn execute_complete_fulfillment_wave_async(
        &self,
        command: &CommandEnvelope<stateset_core::WaveTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Wave>> {
        self.repository_step(
            command,
            "fulfillment.wave.complete",
            "wave",
            "fulfillment.wave.complete.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFulfillmentRepository::complete_wave_tx(tx, p.wave_id.into()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.wave.cancel` under the configured kernel policy.
    pub async fn execute_cancel_fulfillment_wave_async(
        &self,
        command: &CommandEnvelope<stateset_core::WaveTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Wave>> {
        self.repository_step(
            command,
            "fulfillment.wave.cancel",
            "wave",
            "fulfillment.wave.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFulfillmentRepository::cancel_wave_tx(tx, p.wave_id.into()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pick.assign` under the configured kernel policy.
    pub async fn execute_assign_pick_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::AssignPickTask>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.assign",
            "pick_task",
            "fulfillment.pick.assign.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFulfillmentRepository::assign_pick_tx(tx, p.pick_id, &p.assigned_to)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pick.start` under the configured kernel policy.
    pub async fn execute_start_pick_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::PickTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.start",
            "pick_task",
            "fulfillment.pick.start.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFulfillmentRepository::start_pick_tx(tx, p.pick_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pick.cancel` under the configured kernel policy.
    pub async fn execute_cancel_pick_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::PickTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.cancel",
            "pick_task",
            "fulfillment.pick.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFulfillmentRepository::cancel_pick_tx(tx, p.pick_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pick.create` under the configured kernel policy.
    pub async fn execute_create_pick_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePickTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.create",
            "pick_task",
            "fulfillment.pick.create.v1",
            async |tx| {
                let p = &command.payload;
                if p.sku.trim().is_empty() {
                    return Err(CommerceError::ValidationError("SKU is required".into()));
                }
                if p.quantity_requested <= rust_decimal::Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Pick quantity requested must be positive".into(),
                    ));
                }
                let result = db::PgFulfillmentRepository::create_pick_tx(
                    tx,
                    stateset_core::CreatePickTask {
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
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pick.create_for_order` under the configured kernel policy.
    pub async fn execute_create_picks_for_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateOrderPicksCommand>,
    ) -> Result<ExecutionReceipt<Vec<stateset_core::PickTask>>> {
        self.repository_step(
            command,
            "fulfillment.pick.create_for_order",
            "order",
            "fulfillment.pick.create_for_order.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFulfillmentRepository::create_picks_for_order_tx(
                    tx,
                    p.order_id.into(),
                    p.warehouse_id,
                )
                .await?;
                Ok((p.order_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pick.complete` under the configured kernel policy.
    pub async fn execute_complete_pick_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::CompletePickTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.complete",
            "pick_task",
            "fulfillment.pick.complete.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFulfillmentRepository::complete_pick_tx(
                    tx,
                    stateset_core::CompletePick {
                        pick_id: p.pick_id,
                        quantity_picked: p.quantity_picked,
                        quantity_short: p.quantity_short,
                        short_reason: p.short_reason.clone(),
                        lot_id: p.lot_id,
                        serial_number: p.serial_number.clone(),
                        completed_by: Some(command.principal.id.clone()),
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pick.report_short` under the configured kernel policy.
    pub async fn execute_report_pick_short_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReportPickShortCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PickTask>> {
        self.repository_step(
            command,
            "fulfillment.pick.report_short",
            "pick_task",
            "fulfillment.pick.report_short.v1",
            async |tx| {
                let p = &command.payload;
                if p.reason.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Shortage reason is required".into(),
                    ));
                }
                let result = db::PgFulfillmentRepository::report_short_tx(
                    tx,
                    p.pick_id,
                    p.short_quantity,
                    &p.reason,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pack.create` under the configured kernel policy.
    pub async fn execute_create_pack_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePackTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PackTask>> {
        self.repository_step(
            command,
            "fulfillment.pack.create",
            "pack_task",
            "fulfillment.pack.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFulfillmentRepository::create_pack_tx(
                    tx,
                    stateset_core::CreatePackTask { order_id: p.order_id, notes: p.notes.clone() },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pack.assign` under the configured kernel policy.
    pub async fn execute_assign_pack_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::AssignPackTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PackTask>> {
        self.repository_step(
            command,
            "fulfillment.pack.assign",
            "pack_task",
            "fulfillment.pack.assign.v1",
            async |tx| {
                let p = &command.payload;
                if p.assigned_to.trim().is_empty() {
                    return Err(CommerceError::ValidationError("Assignee is required".into()));
                }
                let result =
                    db::PgFulfillmentRepository::assign_pack_tx(tx, p.pack_task_id, &p.assigned_to)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pack.start` under the configured kernel policy.
    pub async fn execute_start_pack_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::PackTaskTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PackTask>> {
        self.repository_step(
            command,
            "fulfillment.pack.start",
            "pack_task",
            "fulfillment.pack.start.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFulfillmentRepository::start_pack_tx(tx, p.pack_task_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pack.complete` under the configured kernel policy.
    pub async fn execute_complete_pack_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::PackTaskTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PackTask>> {
        self.repository_step(
            command,
            "fulfillment.pack.complete",
            "pack_task",
            "fulfillment.pack.complete.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFulfillmentRepository::complete_pack_tx(tx, p.pack_task_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.pack.cancel` under the configured kernel policy.
    pub async fn execute_cancel_pack_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::PackTaskTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PackTask>> {
        self.repository_step(
            command,
            "fulfillment.pack.cancel",
            "pack_task",
            "fulfillment.pack.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFulfillmentRepository::cancel_pack_tx(tx, p.pack_task_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.carton.add` under the configured kernel policy.
    pub async fn execute_add_pack_carton_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddCartonCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Carton>> {
        self.repository_step(
            command,
            "fulfillment.carton.add",
            "carton",
            "fulfillment.carton.add.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFulfillmentRepository::add_carton_tx(
                    tx,
                    stateset_core::AddCarton {
                        pack_task_id: p.pack_task_id,
                        package_type: p.package_type.unwrap_or_default(),
                        weight_kg: p.weight_kg,
                        length_cm: p.length_cm,
                        width_cm: p.width_cm,
                        height_cm: p.height_cm,
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.carton.item.add` under the configured kernel policy.
    pub async fn execute_add_carton_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddCartonItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::CartonItem>> {
        self.repository_step(
            command,
            "fulfillment.carton.item.add",
            "carton",
            "fulfillment.carton.item.add.v1",
            async |tx| {
                let p = &command.payload;
                if p.sku.trim().is_empty() {
                    return Err(CommerceError::ValidationError("SKU is required".into()));
                }
                if p.quantity <= rust_decimal::Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Carton item quantity must be positive".into(),
                    ));
                }
                let result = db::PgFulfillmentRepository::add_carton_item_tx(
                    tx,
                    stateset_core::AddCartonItem {
                        carton_id: p.carton_id,
                        sku: p.sku.clone(),
                        quantity: p.quantity,
                        lot_id: p.lot_id,
                        serial_number: p.serial_number.clone(),
                    },
                )
                .await?;
                Ok((result.carton_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.carton.mark_label_printed` under the configured kernel policy.
    pub async fn execute_mark_carton_label_printed_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartonTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Carton>> {
        self.repository_step(
            command,
            "fulfillment.carton.mark_label_printed",
            "carton",
            "fulfillment.carton.mark_label_printed.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFulfillmentRepository::mark_label_printed_tx(tx, p.carton_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.ship.create` under the configured kernel policy.
    pub async fn execute_create_ship_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateShipTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipTask>> {
        self.repository_step(
            command,
            "fulfillment.ship.create",
            "ship_task",
            "fulfillment.ship.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFulfillmentRepository::create_ship_tx(
                    tx,
                    stateset_core::CreateShipTask {
                        order_id: p.order_id,
                        shipment_id: p.shipment_id,
                        pack_task_id: p.pack_task_id,
                        carrier: p.carrier.clone(),
                        service_level: p.service_level.clone(),
                        notes: p.notes.clone(),
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.ship.assign` under the configured kernel policy.
    pub async fn execute_assign_ship_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::AssignShipTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipTask>> {
        self.repository_step(
            command,
            "fulfillment.ship.assign",
            "ship_task",
            "fulfillment.ship.assign.v1",
            async |tx| {
                let p = &command.payload;
                if p.assigned_to.trim().is_empty() {
                    return Err(CommerceError::ValidationError("Assignee is required".into()));
                }
                let result =
                    db::PgFulfillmentRepository::assign_ship_tx(tx, p.ship_task_id, &p.assigned_to)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.ship.print_label` under the configured kernel policy.
    pub async fn execute_print_ship_task_label_async(
        &self,
        command: &CommandEnvelope<stateset_core::PrintShipLabelCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipTask>> {
        self.repository_step(
            command,
            "fulfillment.ship.print_label",
            "ship_task",
            "fulfillment.ship.print_label.v1",
            async |tx| {
                let p = &command.payload;
                if p.label_url.trim().is_empty() {
                    return Err(CommerceError::ValidationError("Label URL is required".into()));
                }
                let result =
                    db::PgFulfillmentRepository::print_label_tx(tx, p.ship_task_id, &p.label_url)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.ship.complete` under the configured kernel policy.
    pub async fn execute_complete_ship_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::CompleteShipTaskCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipTask>> {
        self.repository_step(
            command,
            "fulfillment.ship.complete",
            "ship_task",
            "fulfillment.ship.complete.v1",
            async |tx| {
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
                let result = db::PgFulfillmentRepository::complete_ship_tx(
                    tx,
                    stateset_core::CompleteShip {
                        ship_task_id: p.ship_task_id,
                        tracking_number: p.tracking_number.clone(),
                        shipping_cost: p.shipping_cost,
                        shipped_by: Some(command.principal.id.clone()),
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fulfillment.ship.cancel` under the configured kernel policy.
    pub async fn execute_cancel_ship_task_async(
        &self,
        command: &CommandEnvelope<stateset_core::ShipTaskTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipTask>> {
        self.repository_step(
            command,
            "fulfillment.ship.cancel",
            "ship_task",
            "fulfillment.ship.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFulfillmentRepository::cancel_ship_tx(tx, p.ship_task_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `transfers.create` under the configured kernel policy.
    pub async fn execute_create_transfer_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateTransferOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::TransferOrder>> {
        self.repository_quantity_step(
            command,
            "transfers.create",
            "transfer_order",
            "transfers.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgTransferOrderRepository::create_tx(tx, p.clone()).await?;
                let observed_qty = result.total_quantity();
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
        .await
    }

    /// Execute `transfers.ship` under the configured kernel policy.
    pub async fn execute_ship_transfer_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::TransferOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::TransferOrder>> {
        self.repository_step(
            command,
            "transfers.ship",
            "transfer_order",
            "transfers.ship.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgTransferOrderRepository::ship_tx(tx, p.transfer_order_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `transfers.cancel` under the configured kernel policy.
    pub async fn execute_cancel_transfer_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::TransferOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::TransferOrder>> {
        self.repository_step(
            command,
            "transfers.cancel",
            "transfer_order",
            "transfers.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgTransferOrderRepository::cancel_tx(tx, p.transfer_order_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `transfers.complete` under the configured kernel policy.
    pub async fn execute_complete_transfer_order_receiving_async(
        &self,
        command: &CommandEnvelope<stateset_core::TransferOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::TransferOrder>> {
        self.repository_step(
            command,
            "transfers.complete",
            "transfer_order",
            "transfers.complete.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgTransferOrderRepository::complete_receiving_tx(tx, p.transfer_order_id)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `transfers.receive_line` under the configured kernel policy.
    pub async fn execute_receive_transfer_order_line_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReceiveTransferLine>,
    ) -> Result<ExecutionReceipt<stateset_core::TransferOrder>> {
        self.repository_quantity_step(
            command,
            "transfers.receive_line",
            "transfer_order",
            "transfers.receive_line.v1",
            async |tx| {
                let p = &command.payload;
                let observed_qty = p.quantity;
                let result = db::PgTransferOrderRepository::receive_line_tx(
                    tx,
                    p.transfer_order_id,
                    p.item_id,
                    p.quantity,
                )
                .await?;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
        .await
    }
    /// Execute `ledger.posting_config.set` under the configured kernel policy.
    pub async fn execute_set_gl_posting_config_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateAutoPostingConfig>,
    ) -> Result<ExecutionReceipt<stateset_core::AutoPostingConfig>> {
        self.repository_step(
            command,
            "ledger.posting_config.set",
            "gl_auto_posting_config",
            "ledger.posting_config.set.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgGeneralLedgerRepository::set_auto_posting_config_tx(tx, p).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ledger.period.reclose` under the configured kernel policy.
    pub async fn execute_reclose_gl_period_async(
        &self,
        command: &CommandEnvelope<stateset_core::GlPeriodTarget>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        self.repository_step(
            command,
            "ledger.period.reclose",
            "gl_period",
            "ledger.period.reclose.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::ledger_close::reclose(
                    tx,
                    &db::PgGeneralLedgerRepository::new(self.pool.clone()),
                    p.period_id,
                    &command.principal.id,
                )
                .await?;
                Ok((p.period_id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `backorders.create` under the configured kernel policy.
    pub async fn execute_create_backorder_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateBackorder>,
    ) -> Result<ExecutionReceipt<stateset_core::Backorder>> {
        self.repository_quantity_step(
            command,
            "backorders.create",
            "backorder",
            "backorders.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgBackorderRepository::new(self.pool.clone())
                    .create_backorder_in_tx(tx, p)
                    .await?;
                let observed_qty = result.quantity_ordered;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
        .await
    }

    /// Execute `backorders.update` under the configured kernel policy.
    pub async fn execute_update_backorder_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeBackorder>,
    ) -> Result<ExecutionReceipt<stateset_core::Backorder>> {
        self.repository_step(
            command,
            "backorders.update",
            "backorder",
            "backorders.update.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgBackorderRepository::update_backorder_tx(
                    tx,
                    p.backorder_id,
                    p.changes.clone(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `backorders.cancel` under the configured kernel policy.
    pub async fn execute_cancel_backorder_async(
        &self,
        command: &CommandEnvelope<stateset_core::BackorderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Backorder>> {
        self.repository_step(
            command,
            "backorders.cancel",
            "backorder",
            "backorders.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgBackorderRepository::new(self.pool.clone())
                    .cancel_backorder_tx(tx, p.backorder_id)
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `backorders.fulfill` under the configured kernel policy.
    pub async fn execute_fulfill_backorder_async(
        &self,
        command: &CommandEnvelope<stateset_core::FulfillBackorder>,
    ) -> Result<ExecutionReceipt<stateset_core::Backorder>> {
        self.repository_quantity_step(
            command,
            "backorders.fulfill",
            "backorder",
            "backorders.fulfill.v1",
            async |tx| {
                let p = &command.payload;
                let observed_qty = p.quantity;
                let request = stateset_core::FulfillBackorder {
                    fulfilled_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result = db::PgBackorderRepository::new(self.pool.clone())
                    .fulfill_backorder_tx(tx, request)
                    .await?;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
        .await
    }

    /// Execute `backorders.allocate` under the configured kernel policy.
    pub async fn execute_allocate_backorder_async(
        &self,
        command: &CommandEnvelope<stateset_core::AllocateBackorder>,
    ) -> Result<ExecutionReceipt<stateset_core::BackorderAllocation>> {
        self.repository_quantity_step(
            command,
            "backorders.allocate",
            "backorder_allocation",
            "backorders.allocate.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgBackorderRepository::new(self.pool.clone())
                    .allocate_backorder_tx(tx, p.clone())
                    .await?;
                let observed_qty = result.quantity;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
        .await
    }

    /// Execute `backorders.allocation.confirm` under the configured kernel policy.
    pub async fn execute_confirm_backorder_allocation_async(
        &self,
        command: &CommandEnvelope<stateset_core::BackorderAllocationTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::BackorderAllocation>> {
        self.repository_step(
            command,
            "backorders.allocation.confirm",
            "backorder_allocation",
            "backorders.allocation.confirm.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgBackorderRepository::new(self.pool.clone())
                    .confirm_allocation_tx(tx, p.allocation_id)
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `backorders.allocation.release` under the configured kernel policy.
    pub async fn execute_release_backorder_allocation_async(
        &self,
        command: &CommandEnvelope<stateset_core::BackorderAllocationTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::BackorderAllocation>> {
        self.repository_step(
            command,
            "backorders.allocation.release",
            "backorder_allocation",
            "backorders.allocation.release.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgBackorderRepository::new(self.pool.clone())
                    .release_allocation_tx(tx, p.allocation_id)
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `backorders.allocation.expire` under the configured kernel policy.
    pub async fn execute_expire_backorder_allocations_async(
        &self,
        command: &CommandEnvelope<stateset_core::ExpireBackorderAllocations>,
    ) -> Result<ExecutionReceipt<u32>> {
        self.repository_step(
            command,
            "backorders.allocation.expire",
            "backorder_allocation",
            "backorders.allocation.expire.v1",
            async |tx| {
                let result = db::PgBackorderRepository::new(self.pool.clone())
                    .expire_allocations_tx(tx)
                    .await?;
                Ok((command.store_id.as_deref().unwrap_or_default().to_string(), result))
            },
        )
        .await
    }
    /// Execute `warehouse.inbound.create` under the configured kernel policy.
    pub async fn execute_create_inbound_shipment_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateInboundShipment>,
    ) -> Result<ExecutionReceipt<stateset_core::InboundShipment>> {
        self.repository_step(
            command,
            "warehouse.inbound.create",
            "inbound_shipment",
            "warehouse.inbound.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgInboundShipmentRepository::create_tx(tx, p).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.inbound.in_transit` under the configured kernel policy.
    pub async fn execute_mark_inbound_shipment_in_transit_async(
        &self,
        command: &CommandEnvelope<stateset_core::InboundShipmentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::InboundShipment>> {
        self.repository_step(
            command,
            "warehouse.inbound.in_transit",
            "inbound_shipment",
            "warehouse.inbound.in_transit.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgInboundShipmentRepository::advance_status_tx(
                    tx,
                    p.shipment_id,
                    stateset_core::InboundShipmentStatus::InTransit,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.inbound.arrive` under the configured kernel policy.
    pub async fn execute_mark_inbound_shipment_arrived_async(
        &self,
        command: &CommandEnvelope<stateset_core::InboundShipmentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::InboundShipment>> {
        self.repository_step(
            command,
            "warehouse.inbound.arrive",
            "inbound_shipment",
            "warehouse.inbound.arrive.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgInboundShipmentRepository::advance_status_tx(
                    tx,
                    p.shipment_id,
                    stateset_core::InboundShipmentStatus::Arrived,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.inbound.receive_line` under the configured kernel policy.
    pub async fn execute_receive_inbound_shipment_line_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReceiveInboundLine>,
    ) -> Result<ExecutionReceipt<stateset_core::InboundShipment>> {
        self.repository_step(
            command,
            "warehouse.inbound.receive_line",
            "inbound_shipment",
            "warehouse.inbound.receive_line.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgInboundShipmentRepository::receive_line_tx(
                    tx,
                    p.shipment_id,
                    p.item_id,
                    p.quantity,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `warehouse.inbound.cancel` under the configured kernel policy.
    pub async fn execute_cancel_inbound_shipment_async(
        &self,
        command: &CommandEnvelope<stateset_core::InboundShipmentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::InboundShipment>> {
        self.repository_step(
            command,
            "warehouse.inbound.cancel",
            "inbound_shipment",
            "warehouse.inbound.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgInboundShipmentRepository::cancel_tx(tx, p.shipment_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `inventory.order.fulfill` under the configured kernel policy.
    pub async fn execute_fulfill_order_stock_async(
        &self,
        command: &CommandEnvelope<stateset_core::OrderStockTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "inventory.order.fulfill",
            "order",
            "inventory.order.fulfill.v1",
            async |tx| {
                let p = &command.payload;
                PgInventoryRepository::fulfill_order_stock_tx(tx, p.order_id).await?;
                let result = p.order_id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `payments.fail` under the configured kernel policy.
    pub async fn execute_mark_failed_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::FailPaymentCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Payment>> {
        self.repository_step(command, "payments.fail", "payment", "payments.fail.v1", async |tx| {
            let p = &command.payload;
            let result = db::PgPaymentRepository::mark_failed_tx(
                tx,
                p.payment_id.into_uuid(),
                &p.reason,
                p.code.as_deref(),
            )
            .await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `payments.cancel` under the configured kernel policy.
    pub async fn execute_cancel_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::CancelPaymentCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Payment>> {
        self.repository_step(
            command,
            "payments.cancel",
            "payment",
            "payments.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let changes = stateset_core::UpdatePayment {
                    status: Some(stateset_core::PaymentTransactionStatus::Cancelled),
                    ..Default::default()
                };
                let result = db::PgPaymentRepository::new(self.pool.clone())
                    .update_tx(tx, p.payment_id.into_uuid(), changes)
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
}
