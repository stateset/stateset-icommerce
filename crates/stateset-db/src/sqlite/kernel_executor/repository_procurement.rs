//! Typed procurement, channel, pricing, integration, UOM, B2B, and batch mutations.
use super::*;
use crate::sqlite as db;

impl SqliteKernelExecutor {
    /// Execute `suppliers.create` under the configured kernel policy.
    pub fn execute_create_supplier(
        &self,
        command: &CommandEnvelope<stateset_core::CreateSupplier>,
    ) -> Result<ExecutionReceipt<stateset_core::Supplier>> {
        self.repository_step(command, "suppliers.create", "supplier", "suppliers.create.v1", |tx| {
            let p = &command.payload;
            let result = db::SqlitePurchaseOrderRepository::create_supplier_tx(tx, p.clone())?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `procurement.create` under the configured kernel policy.
    pub fn execute_create_purchase_order(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePurchaseOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_money_step(
            command,
            "procurement.create",
            "purchase_order",
            "procurement.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePurchaseOrderRepository::create_tx(tx, p.clone())?;
                let (amount, currency) = (result.total, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Execute `procurement.submit` under the configured kernel policy.
    pub fn execute_submit_purchase_order(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.submit",
            "purchase_order",
            "procurement.submit.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePurchaseOrderRepository::submit_for_approval_tx(
                    tx,
                    p.purchase_order_id,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `procurement.approve` under the configured kernel policy.
    pub fn execute_approve_purchase_order(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.approve",
            "purchase_order",
            "procurement.approve.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePurchaseOrderRepository::approve_tx(
                    tx,
                    p.purchase_order_id,
                    &command.principal.id,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `procurement.send` under the configured kernel policy.
    pub fn execute_send_purchase_order(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.send",
            "purchase_order",
            "procurement.send.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePurchaseOrderRepository::send_tx(tx, p.purchase_order_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `procurement.cancel` under the configured kernel policy.
    pub fn execute_cancel_purchase_order(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.cancel",
            "purchase_order",
            "procurement.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePurchaseOrderRepository::cancel_tx(tx, p.purchase_order_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `procurement.receive` under the configured kernel policy.
    pub fn execute_receive_purchase_order(
        &self,
        command: &CommandEnvelope<stateset_core::ReceiveProcurementOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.receive",
            "purchase_order",
            "procurement.receive.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePurchaseOrderRepository::receive_tx(
                    tx,
                    p.purchase_order_id,
                    &p.receipt,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `suppliers.update` under the configured kernel policy.
    pub fn execute_update_supplier(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSupplier>,
    ) -> Result<ExecutionReceipt<stateset_core::Supplier>> {
        self.repository_step(command, "suppliers.update", "supplier", "suppliers.update.v1", |tx| {
            let p = &command.payload;
            if p.changes.minimum_order.is_some_and(|v| v < rust_decimal::Decimal::ZERO) {
                return Err(CommerceError::ValidationError(
                    "Minimum order cannot be negative".into(),
                ));
            }
            if p.changes.lead_time_days.is_some_and(|d| d < 0) {
                return Err(CommerceError::ValidationError(
                    "Lead time days cannot be negative".into(),
                ));
            }
            let result = db::SqlitePurchaseOrderRepository::update_supplier_tx(
                tx,
                p.supplier_id,
                p.changes.clone(),
            )?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `procurement.update` under the configured kernel policy.
    pub fn execute_update_purchase_order(
        &self,
        command: &CommandEnvelope<stateset_core::ChangePurchaseOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.update",
            "purchase_order",
            "procurement.update.v1",
            |tx| {
                let p = &command.payload;
                if p.changes.tax_amount.is_some_and(|v| v < rust_decimal::Decimal::ZERO)
                    || p.changes.shipping_cost.is_some_and(|v| v < rust_decimal::Decimal::ZERO)
                    || p.changes.discount_amount.is_some_and(|v| v < rust_decimal::Decimal::ZERO)
                {
                    return Err(CommerceError::ValidationError(
                        "Purchase order amounts cannot be negative".into(),
                    ));
                }
                let result = db::SqlitePurchaseOrderRepository::update_tx(
                    tx,
                    p.purchase_order_id,
                    p.changes.clone(),
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `procurement.acknowledge` under the configured kernel policy.
    pub fn execute_acknowledge_purchase_order(
        &self,
        command: &CommandEnvelope<stateset_core::AcknowledgePurchaseOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.acknowledge",
            "purchase_order",
            "procurement.acknowledge.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePurchaseOrderRepository::acknowledge_tx(
                    tx,
                    p.purchase_order_id,
                    p.supplier_reference.as_deref(),
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `procurement.hold` under the configured kernel policy.
    pub fn execute_hold_purchase_order(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.hold",
            "purchase_order",
            "procurement.hold.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePurchaseOrderRepository::hold_tx(tx, p.purchase_order_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `procurement.complete` under the configured kernel policy.
    pub fn execute_complete_purchase_order(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.complete",
            "purchase_order",
            "procurement.complete.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqlitePurchaseOrderRepository::complete_tx(tx, p.purchase_order_id)
                        .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `procurement.item.add` under the configured kernel policy.
    pub fn execute_add_purchase_order_item(
        &self,
        command: &CommandEnvelope<stateset_core::AddPurchaseOrderItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrderItem>> {
        self.repository_step(
            command,
            "procurement.item.add",
            "purchase_order",
            "procurement.item.add.v1",
            |tx| {
                let p = &command.payload;
                if p.item.sku.trim().is_empty() || p.item.name.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Purchase order item SKU and name are required".into(),
                    ));
                }
                if p.item.quantity <= rust_decimal::Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Purchase order item quantity must be positive".into(),
                    ));
                }
                if p.item.unit_cost < rust_decimal::Decimal::ZERO
                    || p.item.tax_amount.is_some_and(|v| v < rust_decimal::Decimal::ZERO)
                    || p.item.discount_amount.is_some_and(|v| v < rust_decimal::Decimal::ZERO)
                {
                    return Err(CommerceError::ValidationError(
                        "Purchase order item amounts cannot be negative".into(),
                    ));
                }
                let result = db::SqlitePurchaseOrderRepository::add_item_tx(
                    tx,
                    p.purchase_order_id,
                    p.item.clone(),
                )?;
                Ok((result.purchase_order_id.to_string(), result))
            },
        )
    }

    /// Execute `procurement.item.update` under the configured kernel policy.
    pub fn execute_update_purchase_order_item(
        &self,
        command: &CommandEnvelope<stateset_core::UpdatePurchaseOrderItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrderItem>> {
        self.repository_step(
            command,
            "procurement.item.update",
            "purchase_order",
            "procurement.item.update.v1",
            |tx| {
                let p = &command.payload;
                if p.item.sku.trim().is_empty() || p.item.name.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Purchase order item SKU and name are required".into(),
                    ));
                }
                if p.item.quantity <= rust_decimal::Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Purchase order item quantity must be positive".into(),
                    ));
                }
                if p.item.unit_cost < rust_decimal::Decimal::ZERO
                    || p.item.tax_amount.is_some_and(|v| v < rust_decimal::Decimal::ZERO)
                    || p.item.discount_amount.is_some_and(|v| v < rust_decimal::Decimal::ZERO)
                {
                    return Err(CommerceError::ValidationError(
                        "Purchase order item amounts cannot be negative".into(),
                    ));
                }
                let result = db::SqlitePurchaseOrderRepository::update_item_tx(
                    tx,
                    p.item_id,
                    p.item.clone(),
                )?;
                Ok((result.purchase_order_id.to_string(), result))
            },
        )
    }

    /// Execute `procurement.item.remove` under the configured kernel policy.
    pub fn execute_remove_purchase_order_item(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderItemTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "procurement.item.remove",
            "purchase_order",
            "procurement.item.remove.v1",
            |tx| {
                let p = &command.payload;
                let po_id = db::SqlitePurchaseOrderRepository::remove_item_tx(tx, p.item_id)?;
                Ok((po_id.to_string(), p.item_id))
            },
        )
    }
    /// Execute `channels.create` under the configured kernel policy.
    pub fn execute_create_channel(
        &self,
        command: &CommandEnvelope<stateset_core::CreateChannel>,
    ) -> Result<ExecutionReceipt<stateset_core::Channel>> {
        self.repository_step(command, "channels.create", "channel", "channels.create.v1", |tx| {
            let p = &command.payload;
            let result = db::SqliteChannelRepository::create_tx(tx, p).map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `channels.update` under the configured kernel policy.
    pub fn execute_update_channel(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeChannel>,
    ) -> Result<ExecutionReceipt<stateset_core::Channel>> {
        self.repository_step(command, "channels.update", "channel", "channels.update.v1", |tx| {
            let p = &command.payload;
            let result = db::SqliteChannelRepository::update_tx(tx, p.id, &p.changes)
                .map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `channels.delete` under the configured kernel policy.
    pub fn execute_delete_channel(
        &self,
        command: &CommandEnvelope<stateset_core::ChannelTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::ChannelId>> {
        self.repository_step(command, "channels.delete", "channel", "channels.delete.v1", |tx| {
            let p = &command.payload;
            db::SqliteChannelRepository::delete_tx(tx, p.id).map_err(db::map_db_error)?;
            let result = p.id;
            Ok((result.to_string(), result))
        })
    }

    /// Execute `channels.lock.set` under the configured kernel policy.
    pub fn execute_set_channel_lock(
        &self,
        command: &CommandEnvelope<stateset_core::SetChannelLock>,
    ) -> Result<ExecutionReceipt<stateset_core::Channel>> {
        self.repository_step(
            command,
            "channels.lock.set",
            "channel",
            "channels.lock.set.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteChannelRepository::set_lock_tx(tx, p.id, p.locked)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `price_levels.create` under the configured kernel policy.
    pub fn execute_create_price_level(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePriceLevel>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceLevel>> {
        self.repository_step(
            command,
            "price_levels.create",
            "price_level",
            "price_levels.create.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqlitePriceLevelRepository::create_tx(tx, p).map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `price_levels.update` under the configured kernel policy.
    pub fn execute_update_price_level(
        &self,
        command: &CommandEnvelope<stateset_core::ChangePriceLevel>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceLevel>> {
        self.repository_step(
            command,
            "price_levels.update",
            "price_level",
            "price_levels.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePriceLevelRepository::update_tx(tx, p.id, &p.changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `price_levels.delete` under the configured kernel policy.
    pub fn execute_delete_price_level(
        &self,
        command: &CommandEnvelope<stateset_core::PriceLevelTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceLevelId>> {
        self.repository_step(
            command,
            "price_levels.delete",
            "price_level",
            "price_levels.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqlitePriceLevelRepository::delete_tx(tx, p.id).map_err(db::map_db_error)?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `price_levels.entry.set` under the configured kernel policy.
    pub fn execute_set_price_level_entry(
        &self,
        command: &CommandEnvelope<stateset_core::SetPriceLevelEntry>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceLevelEntry>> {
        self.repository_step(
            command,
            "price_levels.entry.set",
            "price_level",
            "price_levels.entry.set.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqlitePriceLevelRepository::set_entry_tx(tx, p.id, p.product_id, p.price)
                        .map_err(db::map_db_error)?;
                Ok((format!("{}/{}", p.id, p.product_id), result))
            },
        )
    }

    /// Execute `price_levels.entry.delete` under the configured kernel policy.
    pub fn execute_delete_price_level_entry(
        &self,
        command: &CommandEnvelope<stateset_core::DeletePriceLevelEntry>,
    ) -> Result<ExecutionReceipt<String>> {
        self.repository_step(
            command,
            "price_levels.entry.delete",
            "price_level",
            "price_levels.entry.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqlitePriceLevelRepository::delete_entry_tx(tx, p.id, p.product_id)
                    .map_err(db::map_db_error)?;
                let result = format!("{}/{}", p.id, p.product_id);
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `price_schedules.create` under the configured kernel policy.
    pub fn execute_create_price_schedule(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePriceSchedule>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceSchedule>> {
        self.repository_step(
            command,
            "price_schedules.create",
            "price_schedule",
            "price_schedules.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePriceScheduleRepository::create_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `price_schedules.update` under the configured kernel policy.
    pub fn execute_update_price_schedule(
        &self,
        command: &CommandEnvelope<stateset_core::ChangePriceSchedule>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceSchedule>> {
        self.repository_step(
            command,
            "price_schedules.update",
            "price_schedule",
            "price_schedules.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePriceScheduleRepository::update_tx(tx, p.id, &p.changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `price_schedules.delete` under the configured kernel policy.
    pub fn execute_delete_price_schedule(
        &self,
        command: &CommandEnvelope<stateset_core::PriceScheduleTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceScheduleId>> {
        self.repository_step(
            command,
            "price_schedules.delete",
            "price_schedule",
            "price_schedules.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqlitePriceScheduleRepository::delete_tx(tx, p.id).map_err(db::map_db_error)?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `price_schedules.entry.set` under the configured kernel policy.
    pub fn execute_set_price_schedule_entry(
        &self,
        command: &CommandEnvelope<stateset_core::SetPriceScheduleEntry>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceScheduleEntry>> {
        self.repository_step(
            command,
            "price_schedules.entry.set",
            "price_schedule",
            "price_schedules.entry.set.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePriceScheduleRepository::set_entry_tx(
                    tx,
                    p.id,
                    p.product_id,
                    p.price,
                )
                .map_err(db::map_db_error)?;
                Ok((format!("{}/{}", p.id, p.product_id), result))
            },
        )
    }

    /// Execute `price_schedules.entry.delete` under the configured kernel policy.
    pub fn execute_delete_price_schedule_entry(
        &self,
        command: &CommandEnvelope<stateset_core::DeletePriceScheduleEntry>,
    ) -> Result<ExecutionReceipt<String>> {
        self.repository_step(
            command,
            "price_schedules.entry.delete",
            "price_schedule",
            "price_schedules.entry.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqlitePriceScheduleRepository::delete_entry_tx(tx, p.id, p.product_id)
                    .map_err(db::map_db_error)?;
                let result = format!("{}/{}", p.id, p.product_id);
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `integration_mappings.create` under the configured kernel policy.
    pub fn execute_create_integration_mapping(
        &self,
        command: &CommandEnvelope<stateset_core::CreateIntegrationMapping>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationMapping>> {
        self.repository_step(
            command,
            "integration_mappings.create",
            "integration_mapping",
            "integration_mappings.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteIntegrationMappingRepository::create_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `integration_mappings.update` under the configured kernel policy.
    pub fn execute_update_integration_mapping(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeIntegrationMapping>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationMapping>> {
        self.repository_step(
            command,
            "integration_mappings.update",
            "integration_mapping",
            "integration_mappings.update.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteIntegrationMappingRepository::update_tx(tx, p.id, &p.changes)
                        .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `integration_mappings.delete` under the configured kernel policy.
    pub fn execute_delete_integration_mapping(
        &self,
        command: &CommandEnvelope<stateset_core::IntegrationMappingTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationMappingId>> {
        self.repository_step(
            command,
            "integration_mappings.delete",
            "integration_mapping",
            "integration_mappings.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteIntegrationMappingRepository::delete_tx(tx, p.id)
                    .map_err(db::map_db_error)?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `integration_mappings.bulk_upsert` under the configured kernel policy.
    pub fn execute_bulk_upsert_integration_mappings(
        &self,
        command: &CommandEnvelope<stateset_core::BulkIntegrationMapping>,
    ) -> Result<ExecutionReceipt<u64>> {
        self.repository_step(
            command,
            "integration_mappings.bulk_upsert",
            "integration_mapping",
            "integration_mappings.bulk_upsert.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteIntegrationMappingRepository::bulk_upsert_tx(tx, &p.items)
                    .map_err(db::map_db_error)?;
                Ok((command.command_id.to_string(), result))
            },
        )
    }

    /// Execute `integration_field_mappings.create` under the configured kernel policy.
    pub fn execute_create_integration_field_mapping(
        &self,
        command: &CommandEnvelope<stateset_core::CreateIntegrationFieldMapping>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationFieldMapping>> {
        self.repository_step(
            command,
            "integration_field_mappings.create",
            "integration_field_mapping",
            "integration_field_mappings.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteIntegrationFieldMappingRepository::create_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `integration_field_mappings.update` under the configured kernel policy.
    pub fn execute_update_integration_field_mapping(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeIntegrationFieldMapping>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationFieldMapping>> {
        self.repository_step(
            command,
            "integration_field_mappings.update",
            "integration_field_mapping",
            "integration_field_mappings.update.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteIntegrationFieldMappingRepository::update_tx(tx, p.id, &p.changes)
                        .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `integration_field_mappings.delete` under the configured kernel policy.
    pub fn execute_delete_integration_field_mapping(
        &self,
        command: &CommandEnvelope<stateset_core::IntegrationFieldMappingTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationFieldMappingId>> {
        self.repository_step(
            command,
            "integration_field_mappings.delete",
            "integration_field_mapping",
            "integration_field_mappings.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteIntegrationFieldMappingRepository::delete_tx(tx, p.id)
                    .map_err(db::map_db_error)?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `integration_field_mappings.bulk_create` under the configured kernel policy.
    pub fn execute_bulk_create_integration_field_mappings(
        &self,
        command: &CommandEnvelope<stateset_core::BulkIntegrationFieldMapping>,
    ) -> Result<ExecutionReceipt<u64>> {
        self.repository_step(
            command,
            "integration_field_mappings.bulk_create",
            "integration_field_mapping",
            "integration_field_mappings.bulk_create.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteIntegrationFieldMappingRepository::bulk_create_tx(tx, &p.items)
                        .map_err(db::map_db_error)?;
                Ok((command.command_id.to_string(), result))
            },
        )
    }

    /// Execute `integration_field_mappings.bulk_delete` under the configured kernel policy.
    pub fn execute_bulk_delete_integration_field_mappings(
        &self,
        command: &CommandEnvelope<stateset_core::DeleteFieldMappings>,
    ) -> Result<ExecutionReceipt<u64>> {
        self.repository_step(
            command,
            "integration_field_mappings.bulk_delete",
            "integration_field_mapping",
            "integration_field_mappings.bulk_delete.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteIntegrationFieldMappingRepository::bulk_delete_tx(tx, &p.ids)
                        .map_err(db::map_db_error)?;
                Ok((command.command_id.to_string(), result))
            },
        )
    }

    /// Execute `supplier_skus.create` under the configured kernel policy.
    pub fn execute_create_supplier_sku(
        &self,
        command: &CommandEnvelope<stateset_core::CreateSupplierSku>,
    ) -> Result<ExecutionReceipt<stateset_core::SupplierSku>> {
        self.repository_step(
            command,
            "supplier_skus.create",
            "supplier_sku",
            "supplier_skus.create.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteSupplierSkuRepository::create_tx(tx, p).map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `supplier_skus.update` under the configured kernel policy.
    pub fn execute_update_supplier_sku(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSupplierSku>,
    ) -> Result<ExecutionReceipt<stateset_core::SupplierSku>> {
        self.repository_step(
            command,
            "supplier_skus.update",
            "supplier_sku",
            "supplier_skus.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteSupplierSkuRepository::update_tx(tx, p.id, &p.changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `supplier_skus.delete` under the configured kernel policy.
    pub fn execute_delete_supplier_sku(
        &self,
        command: &CommandEnvelope<stateset_core::SupplierSkuTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::SupplierSkuId>> {
        self.repository_step(
            command,
            "supplier_skus.delete",
            "supplier_sku",
            "supplier_skus.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteSupplierSkuRepository::delete_tx(tx, p.id).map_err(db::map_db_error)?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `supplier_skus.bulk_upsert` under the configured kernel policy.
    pub fn execute_bulk_upsert_supplier_skus(
        &self,
        command: &CommandEnvelope<stateset_core::BulkSupplierSku>,
    ) -> Result<ExecutionReceipt<u64>> {
        self.repository_step(
            command,
            "supplier_skus.bulk_upsert",
            "supplier_sku",
            "supplier_skus.bulk_upsert.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteSupplierSkuRepository::bulk_upsert_tx(tx, p.supplier_id, &p.items)
                        .map_err(db::map_db_error)?;
                Ok((p.supplier_id.to_string(), result))
            },
        )
    }

    /// Execute `units.class.create` under the configured kernel policy.
    pub fn execute_create_unit_class(
        &self,
        command: &CommandEnvelope<stateset_core::CreateUnitClass>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitClass>> {
        self.repository_step(
            command,
            "units.class.create",
            "units_of_measure",
            "units.class.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteUnitOfMeasureRepository::create_class_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `units.class.delete` under the configured kernel policy.
    pub fn execute_delete_unit_class(
        &self,
        command: &CommandEnvelope<stateset_core::UnitClassTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitClassId>> {
        self.repository_step(
            command,
            "units.class.delete",
            "units_of_measure",
            "units.class.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteUnitOfMeasureRepository::delete_class_tx(tx, p.id)
                    .map_err(db::map_db_error)?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `units.unit.create` under the configured kernel policy.
    pub fn execute_create_unit_of_measure(
        &self,
        command: &CommandEnvelope<stateset_core::CreateUnitOfMeasure>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitOfMeasure>> {
        self.repository_step(
            command,
            "units.unit.create",
            "units_of_measure",
            "units.unit.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteUnitOfMeasureRepository::create_uom_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `units.unit.set_base` under the configured kernel policy.
    pub fn execute_set_base_unit_of_measure(
        &self,
        command: &CommandEnvelope<stateset_core::UnitOfMeasureTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitOfMeasure>> {
        self.repository_step(
            command,
            "units.unit.set_base",
            "units_of_measure",
            "units.unit.set_base.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteUnitOfMeasureRepository::set_base_uom_tx(tx, p.id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `units.unit.delete` under the configured kernel policy.
    pub fn execute_delete_unit_of_measure(
        &self,
        command: &CommandEnvelope<stateset_core::UnitOfMeasureTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitOfMeasureId>> {
        self.repository_step(
            command,
            "units.unit.delete",
            "units_of_measure",
            "units.unit.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteUnitOfMeasureRepository::delete_uom_tx(tx, p.id)
                    .map_err(db::map_db_error)?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `units.rule.create` under the configured kernel policy.
    pub fn execute_create_unit_conversion_rule(
        &self,
        command: &CommandEnvelope<stateset_core::CreateUnitConversionRule>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitConversionRule>> {
        self.repository_step(
            command,
            "units.rule.create",
            "units_of_measure",
            "units.rule.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteUnitOfMeasureRepository::create_rule_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `units.rule.delete` under the configured kernel policy.
    pub fn execute_delete_unit_conversion_rule(
        &self,
        command: &CommandEnvelope<stateset_core::UnitConversionRuleTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitConversionRuleId>> {
        self.repository_step(
            command,
            "units.rule.delete",
            "units_of_measure",
            "units.rule.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteUnitOfMeasureRepository::delete_rule_tx(tx, p.id)
                    .map_err(db::map_db_error)?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
    }
    /// Execute `companies.create` under the configured kernel policy.
    pub fn execute_create_company(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCompany>,
    ) -> Result<ExecutionReceipt<stateset_core::Company>> {
        self.repository_step(command, "companies.create", "company", "companies.create.v1", |tx| {
            let p = &command.payload;
            let result = db::SqliteCompanyRepository::create_tx(tx, p).map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `companies.update` under the configured kernel policy.
    pub fn execute_update_company(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCompany>,
    ) -> Result<ExecutionReceipt<stateset_core::Company>> {
        self.repository_step(command, "companies.update", "company", "companies.update.v1", |tx| {
            let p = &command.payload;
            let result = db::SqliteCompanyRepository::update_tx(tx, p.id, &p.changes)
                .map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `companies.delete` under the configured kernel policy.
    pub fn execute_delete_company(
        &self,
        command: &CommandEnvelope<stateset_core::CompanyTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CompanyId>> {
        self.repository_step(command, "companies.delete", "company", "companies.delete.v1", |tx| {
            let p = &command.payload;
            db::SqliteCompanyRepository::delete_tx(tx, p.id).map_err(db::map_db_error)?;
            let result = p.id;
            Ok((result.to_string(), result))
        })
    }

    /// Execute `companies.create_contact` under the configured kernel policy.
    pub fn execute_create_company_contact(
        &self,
        command: &CommandEnvelope<stateset_core::CreateContact>,
    ) -> Result<ExecutionReceipt<stateset_core::Contact>> {
        self.repository_step(
            command,
            "companies.create_contact",
            "company",
            "companies.create_contact.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCompanyRepository::create_contact_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `production_batches.create` under the configured kernel policy.
    pub fn execute_create_production_batch(
        &self,
        command: &CommandEnvelope<stateset_core::CreateProductionBatch>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductionBatch>> {
        self.repository_step(
            command,
            "production_batches.create",
            "production_batch",
            "production_batches.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteProductionBatchRepository::create_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `production_batches.update` under the configured kernel policy.
    pub fn execute_update_production_batch(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeProductionBatch>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductionBatch>> {
        self.repository_step(
            command,
            "production_batches.update",
            "production_batch",
            "production_batches.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteProductionBatchRepository::update_tx(tx, p.id, &p.changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `production_batches.delete` under the configured kernel policy.
    pub fn execute_delete_production_batch(
        &self,
        command: &CommandEnvelope<stateset_core::ProductionBatchTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductionBatchId>> {
        self.repository_step(
            command,
            "production_batches.delete",
            "production_batch",
            "production_batches.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteProductionBatchRepository::delete_tx(tx, p.id)
                    .map_err(db::map_db_error)?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `production_batches.add_work_orders` under the configured kernel policy.
    pub fn execute_add_production_batch_work_orders(
        &self,
        command: &CommandEnvelope<stateset_core::AddBatchWorkOrders>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductionBatch>> {
        self.repository_step(
            command,
            "production_batches.add_work_orders",
            "production_batch",
            "production_batches.add_work_orders.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteProductionBatchRepository::add_work_orders_tx(
                    tx,
                    p.id,
                    &p.work_order_ids,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `production_batches.remove_work_order` under the configured kernel policy.
    pub fn execute_remove_production_batch_work_order(
        &self,
        command: &CommandEnvelope<stateset_core::RemoveBatchWorkOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductionBatch>> {
        self.repository_step(
            command,
            "production_batches.remove_work_order",
            "production_batch",
            "production_batches.remove_work_order.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteProductionBatchRepository::remove_work_order_tx(
                    tx,
                    p.id,
                    p.work_order_id,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }
}
