//! Typed lot, serial, quality, fixed-asset, and revenue-recognition mutations.
use super::*;
use crate::postgres as db;
use rust_decimal::Decimal;

impl PgKernelExecutor {
    /// Execute `lots.create` under the configured kernel policy.
    pub async fn execute_create_lot_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateLot>,
    ) -> Result<ExecutionReceipt<stateset_core::Lot>> {
        self.repository_quantity_step(command, "lots.create", "lot", "lots.create.v1", async |tx| {
            let p = &command.payload;
            let result = db::PgLotRepository::create_tx(tx, p.clone()).await?;
            let observed_qty = result.quantity_produced;
            Ok((result.id.to_string(), result, observed_qty))
        })
        .await
    }

    /// Execute `lots.quarantine` under the configured kernel policy.
    pub async fn execute_quarantine_lot_async(
        &self,
        command: &CommandEnvelope<stateset_core::QuarantineLot>,
    ) -> Result<ExecutionReceipt<stateset_core::Lot>> {
        self.repository_step(command, "lots.quarantine", "lot", "lots.quarantine.v1", async |tx| {
            let p = &command.payload;
            let result = db::PgLotRepository::quarantine_tx(tx, p.lot_id, &p.reason).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `lots.release_quarantine` under the configured kernel policy.
    pub async fn execute_release_lot_quarantine_async(
        &self,
        command: &CommandEnvelope<stateset_core::LotTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Lot>> {
        self.repository_step(
            command,
            "lots.release_quarantine",
            "lot",
            "lots.release_quarantine.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgLotRepository::release_quarantine_tx(tx, p.lot_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `lots.update` under the configured kernel policy.
    pub async fn execute_update_lot_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeLot>,
    ) -> Result<ExecutionReceipt<stateset_core::Lot>> {
        self.repository_step(command, "lots.update", "lot", "lots.update.v1", async |tx| {
            let p = &command.payload;
            if p.changes.cost_per_unit.is_some_and(|c| c < rust_decimal::Decimal::ZERO) {
                return Err(CommerceError::ValidationError(
                    "Lot cost per unit cannot be negative".into(),
                ));
            }
            let result = db::PgLotRepository::update_tx(tx, p.lot_id, p.changes.clone()).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `lots.adjust` under the configured kernel policy.
    pub async fn execute_adjust_lot_async(
        &self,
        command: &CommandEnvelope<stateset_core::AdjustLotCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::LotTransaction>> {
        self.repository_step(command, "lots.adjust", "lot", "lots.adjust.v1", async |tx| {
            let p = &command.payload;
            if p.quantity_change.is_zero() {
                return Err(CommerceError::ValidationError(
                    "Lot adjustment quantity change must be non-zero".into(),
                ));
            }
            if p.reason.trim().is_empty() {
                return Err(CommerceError::ValidationError(
                    "Lot adjustment reason is required".into(),
                ));
            }
            let result = db::PgLotRepository::adjust_tx(
                tx,
                stateset_core::AdjustLot {
                    lot_id: p.lot_id,
                    quantity_change: p.quantity_change,
                    reason: p.reason.clone(),
                    reference_type: p.reference_type.clone(),
                    reference_id: p.reference_id,
                    location_id: p.location_id,
                    performed_by: Some(command.principal.id.clone()),
                },
            )
            .await?;
            Ok((result.lot_id.to_string(), result))
        })
        .await
    }

    /// Execute `lots.consume` under the configured kernel policy.
    pub async fn execute_consume_lot_async(
        &self,
        command: &CommandEnvelope<stateset_core::ConsumeLotCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::LotTransaction>> {
        self.repository_step(command, "lots.consume", "lot", "lots.consume.v1", async |tx| {
            let p = &command.payload;
            if p.quantity <= rust_decimal::Decimal::ZERO {
                return Err(CommerceError::ValidationError(
                    "Consume quantity must be positive".into(),
                ));
            }
            if p.reference_type.trim().is_empty() {
                return Err(CommerceError::ValidationError("Reference type is required".into()));
            }
            let result = db::PgLotRepository::consume_tx(
                tx,
                stateset_core::ConsumeLot {
                    lot_id: p.lot_id,
                    quantity: p.quantity,
                    reference_type: p.reference_type.clone(),
                    reference_id: p.reference_id,
                    location_id: p.location_id,
                    performed_by: Some(command.principal.id.clone()),
                },
            )
            .await?;
            Ok((result.lot_id.to_string(), result))
        })
        .await
    }

    /// Execute `lots.reserve` under the configured kernel policy.
    pub async fn execute_reserve_lot_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReserveLotCommand>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(command, "lots.reserve", "lot", "lots.reserve.v1", async |tx| {
            let p = &command.payload;
            if p.quantity <= rust_decimal::Decimal::ZERO {
                return Err(CommerceError::ValidationError(
                    "Reserve quantity must be positive".into(),
                ));
            }
            if p.reference_type.trim().is_empty() {
                return Err(CommerceError::ValidationError("Reference type is required".into()));
            }
            let reservation_id = db::PgLotRepository::reserve_tx(
                tx,
                stateset_core::ReserveLot {
                    lot_id: p.lot_id,
                    quantity: p.quantity,
                    reference_type: p.reference_type.clone(),
                    reference_id: p.reference_id,
                    expires_in_seconds: p.expires_in_seconds,
                },
            )
            .await?;
            Ok((p.lot_id.to_string(), reservation_id))
        })
        .await
    }

    /// Execute `lots.reservation.release` under the configured kernel policy.
    pub async fn execute_release_lot_reservation_async(
        &self,
        command: &CommandEnvelope<stateset_core::LotReservationTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "lots.reservation.release",
            "lot_reservation",
            "lots.reservation.release.v1",
            async |tx| {
                let p = &command.payload;
                db::PgLotRepository::release_reservation_tx(tx, p.reservation_id).await?;
                Ok((p.reservation_id.to_string(), p.reservation_id))
            },
        )
        .await
    }

    /// Execute `lots.reservation.confirm` under the configured kernel policy.
    pub async fn execute_confirm_lot_reservation_async(
        &self,
        command: &CommandEnvelope<stateset_core::LotReservationTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::LotTransaction>> {
        self.repository_step(
            command,
            "lots.reservation.confirm",
            "lot_reservation",
            "lots.reservation.confirm.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgLotRepository::confirm_reservation_tx(tx, p.reservation_id).await?;
                Ok((p.reservation_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `lots.transfer` under the configured kernel policy.
    pub async fn execute_transfer_lot_async(
        &self,
        command: &CommandEnvelope<stateset_core::TransferLotCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::LotTransaction>> {
        self.repository_step(command, "lots.transfer", "lot", "lots.transfer.v1", async |tx| {
            let p = &command.payload;
            if p.quantity <= rust_decimal::Decimal::ZERO {
                return Err(CommerceError::ValidationError(
                    "Transfer quantity must be positive".into(),
                ));
            }
            if p.from_location_id == p.to_location_id {
                return Err(CommerceError::ValidationError(
                    "Source and destination locations must differ".into(),
                ));
            }
            let result = db::PgLotRepository::transfer_tx(
                tx,
                stateset_core::TransferLot {
                    lot_id: p.lot_id,
                    quantity: p.quantity,
                    from_location_id: p.from_location_id,
                    to_location_id: p.to_location_id,
                    reason: p.reason.clone(),
                    performed_by: Some(command.principal.id.clone()),
                },
            )
            .await?;
            Ok((result.lot_id.to_string(), result))
        })
        .await
    }

    /// Execute `lots.split` under the configured kernel policy.
    pub async fn execute_split_lot_async(
        &self,
        command: &CommandEnvelope<stateset_core::SplitLotCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Lot>> {
        self.repository_step(command, "lots.split", "lot", "lots.split.v1", async |tx| {
            let p = &command.payload;
            let result = db::PgLotRepository::split_tx(
                tx,
                stateset_core::SplitLot {
                    lot_id: p.lot_id,
                    quantity: p.quantity,
                    new_lot_number: p.new_lot_number.clone(),
                    reason: p.reason.clone(),
                },
            )
            .await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `lots.merge` under the configured kernel policy.
    pub async fn execute_merge_lots_async(
        &self,
        command: &CommandEnvelope<stateset_core::MergeLotsCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Lot>> {
        self.repository_step(command, "lots.merge", "lot", "lots.merge.v1", async |tx| {
            let p = &command.payload;
            let result = db::PgLotRepository::merge_tx(
                tx,
                stateset_core::MergeLots {
                    source_lot_ids: p.source_lot_ids.clone(),
                    target_lot_number: p.target_lot_number.clone(),
                    reason: p.reason.clone(),
                },
            )
            .await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `lots.certificate.add` under the configured kernel policy.
    pub async fn execute_add_lot_certificate_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddLotCertificateCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::LotCertificate>> {
        self.repository_step(
            command,
            "lots.certificate.add",
            "lot",
            "lots.certificate.add.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgLotRepository::add_certificate_tx(
                    tx,
                    stateset_core::AddLotCertificate {
                        lot_id: p.lot_id,
                        certificate_type: p.certificate_type,
                        certificate_number: p.certificate_number.clone(),
                        document_url: p.document_url.clone(),
                        issued_by: p.issued_by.clone(),
                        issued_at: p.issued_at,
                        expires_at: p.expires_at,
                        notes: p.notes.clone(),
                    },
                )
                .await?;
                Ok((result.lot_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `serials.create` under the configured kernel policy.
    pub async fn execute_create_serial_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateSerialNumber>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(command, "serials.create", "serial", "serials.create.v1", async |tx| {
            let p = &command.payload;
            let result = db::PgSerialRepository::create_tx(tx, p.clone()).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `serials.quarantine` under the configured kernel policy.
    pub async fn execute_quarantine_serial_async(
        &self,
        command: &CommandEnvelope<stateset_core::QuarantineSerial>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(
            command,
            "serials.quarantine",
            "serial",
            "serials.quarantine.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgSerialRepository::quarantine_tx(tx, p.serial_id, &p.reason).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `serials.sell` under the configured kernel policy.
    pub async fn execute_mark_serial_sold_async(
        &self,
        command: &CommandEnvelope<stateset_core::SellSerial>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(command, "serials.sell", "serial", "serials.sell.v1", async |tx| {
            let p = &command.payload;
            let result =
                db::PgSerialRepository::mark_sold_tx(tx, p.serial_id, p.customer_id, p.order_id)
                    .await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `serials.update` under the configured kernel policy.
    pub async fn execute_update_serial_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSerial>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(command, "serials.update", "serial", "serials.update.v1", async |tx| {
            let p = &command.payload;
            let result =
                db::PgSerialRepository::update_tx(tx, p.serial_id, p.changes.clone()).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `serials.status.change` under the configured kernel policy.
    pub async fn execute_change_serial_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSerialStatusCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(
            command,
            "serials.status.change",
            "serial",
            "serials.status.change.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgSerialRepository::change_status_tx(
                    tx,
                    stateset_core::ChangeSerialStatus {
                        serial_id: p.serial_id,
                        new_status: p.new_status,
                        reference_type: p.reference_type.clone(),
                        reference_id: p.reference_id,
                        location_id: p.location_id,
                        owner_id: p.owner_id,
                        owner_type: p.owner_type.clone(),
                        performed_by: Some(command.principal.id.clone()),
                        notes: p.notes.clone(),
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `serials.reserve` under the configured kernel policy.
    pub async fn execute_reserve_serial_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReserveSerialCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialReservation>> {
        self.repository_step(
            command,
            "serials.reserve",
            "serial",
            "serials.reserve.v1",
            async |tx| {
                let p = &command.payload;
                if p.reference_type.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Reference type is required".into(),
                    ));
                }
                let result = db::PgSerialRepository::reserve_tx(
                    tx,
                    stateset_core::ReserveSerialNumber {
                        serial_id: p.serial_id,
                        reference_type: p.reference_type.clone(),
                        reference_id: p.reference_id,
                        reserved_by: Some(command.principal.id.clone()),
                        expires_in_seconds: p.expires_in_seconds,
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `serials.reservation.release` under the configured kernel policy.
    pub async fn execute_release_serial_reservation_async(
        &self,
        command: &CommandEnvelope<stateset_core::SerialReservationTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "serials.reservation.release",
            "serial_reservation",
            "serials.reservation.release.v1",
            async |tx| {
                let p = &command.payload;
                db::PgSerialRepository::release_reservation_tx(tx, p.reservation_id).await?;
                Ok((p.reservation_id.to_string(), p.reservation_id))
            },
        )
        .await
    }

    /// Execute `serials.reservation.confirm` under the configured kernel policy.
    pub async fn execute_confirm_serial_reservation_async(
        &self,
        command: &CommandEnvelope<stateset_core::SerialReservationTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "serials.reservation.confirm",
            "serial_reservation",
            "serials.reservation.confirm.v1",
            async |tx| {
                let p = &command.payload;
                db::PgSerialRepository::confirm_reservation_tx(tx, p.reservation_id).await?;
                Ok((p.reservation_id.to_string(), p.reservation_id))
            },
        )
        .await
    }

    /// Execute `serials.move` under the configured kernel policy.
    pub async fn execute_move_serial_async(
        &self,
        command: &CommandEnvelope<stateset_core::MoveSerialCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(command, "serials.move", "serial", "serials.move.v1", async |tx| {
            let p = &command.payload;
            let result = db::PgSerialRepository::move_serial_tx(
                tx,
                stateset_core::MoveSerial {
                    serial_id: p.serial_id,
                    to_location_id: p.to_location_id,
                    performed_by: Some(command.principal.id.clone()),
                    notes: p.notes.clone(),
                },
            )
            .await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `serials.ownership.transfer` under the configured kernel policy.
    pub async fn execute_transfer_serial_ownership_async(
        &self,
        command: &CommandEnvelope<stateset_core::TransferSerialOwnershipCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(
            command,
            "serials.ownership.transfer",
            "serial",
            "serials.ownership.transfer.v1",
            async |tx| {
                let p = &command.payload;
                if p.new_owner_type.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "New owner type is required".into(),
                    ));
                }
                let result = db::PgSerialRepository::transfer_ownership_tx(
                    tx,
                    stateset_core::TransferSerialOwnership {
                        serial_id: p.serial_id,
                        new_owner_id: p.new_owner_id,
                        new_owner_type: p.new_owner_type.clone(),
                        reference_type: p.reference_type.clone(),
                        reference_id: p.reference_id,
                        notes: p.notes.clone(),
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `serials.ship` under the configured kernel policy.
    pub async fn execute_mark_serial_shipped_async(
        &self,
        command: &CommandEnvelope<stateset_core::ShipSerialCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(command, "serials.ship", "serial", "serials.ship.v1", async |tx| {
            let p = &command.payload;
            let result =
                db::PgSerialRepository::mark_shipped_tx(tx, p.serial_id, p.shipment_id).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `serials.return` under the configured kernel policy.
    pub async fn execute_mark_serial_returned_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReturnSerialCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(command, "serials.return", "serial", "serials.return.v1", async |tx| {
            let p = &command.payload;
            let result =
                db::PgSerialRepository::mark_returned_tx(tx, p.serial_id, p.return_id).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `serials.activate` under the configured kernel policy.
    pub async fn execute_activate_serial_async(
        &self,
        command: &CommandEnvelope<stateset_core::SerialTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(
            command,
            "serials.activate",
            "serial",
            "serials.activate.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgSerialRepository::activate_tx(tx, p.serial_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `serials.release_quarantine` under the configured kernel policy.
    pub async fn execute_release_serial_quarantine_async(
        &self,
        command: &CommandEnvelope<stateset_core::SerialTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(
            command,
            "serials.release_quarantine",
            "serial",
            "serials.release_quarantine.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgSerialRepository::release_quarantine_tx(tx, p.serial_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `serials.lot.quarantine` under the configured kernel policy.
    pub async fn execute_quarantine_serials_for_lot_async(
        &self,
        command: &CommandEnvelope<stateset_core::QuarantineLot>,
    ) -> Result<ExecutionReceipt<u64>> {
        self.repository_step(
            command,
            "serials.lot.quarantine",
            "lot",
            "serials.lot.quarantine.v1",
            async |tx| {
                let p = &command.payload;
                if p.reason.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Quarantine reason is required".into(),
                    ));
                }
                let count = db::PgSerialRepository::quarantine_for_lot_on(
                    tx,
                    p.lot_id,
                    &p.reason,
                    chrono::Utc::now(),
                )
                .await?;
                Ok((p.lot_id.to_string(), count))
            },
        )
        .await
    }

    /// Execute `serials.lot.release_quarantine` under the configured kernel policy.
    pub async fn execute_release_serials_quarantine_for_lot_async(
        &self,
        command: &CommandEnvelope<stateset_core::LotTarget>,
    ) -> Result<ExecutionReceipt<u64>> {
        self.repository_step(
            command,
            "serials.lot.release_quarantine",
            "lot",
            "serials.lot.release_quarantine.v1",
            async |tx| {
                let p = &command.payload;
                let count = db::PgSerialRepository::release_quarantine_for_lot_on(
                    tx,
                    p.lot_id,
                    chrono::Utc::now(),
                )
                .await?;
                Ok((p.lot_id.to_string(), count))
            },
        )
        .await
    }

    /// Execute `serials.scrap` under the configured kernel policy.
    pub async fn execute_scrap_serial_async(
        &self,
        command: &CommandEnvelope<stateset_core::ScrapSerialCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::SerialNumber>> {
        self.repository_step(command, "serials.scrap", "serial", "serials.scrap.v1", async |tx| {
            let p = &command.payload;
            if p.reason.trim().is_empty() {
                return Err(CommerceError::ValidationError("Scrap reason is required".into()));
            }
            let result = db::PgSerialRepository::scrap_tx(tx, p.serial_id, &p.reason).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }
    /// Execute `quality.inspection.create` under the configured kernel policy.
    pub async fn execute_create_inspection_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateInspection>,
    ) -> Result<ExecutionReceipt<stateset_core::Inspection>> {
        self.repository_step(
            command,
            "quality.inspection.create",
            "inspection",
            "quality.inspection.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgQualityRepository::create_inspection_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.inspection.start` under the configured kernel policy.
    pub async fn execute_start_inspection_async(
        &self,
        command: &CommandEnvelope<stateset_core::InspectionTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Inspection>> {
        self.repository_step(
            command,
            "quality.inspection.start",
            "inspection",
            "quality.inspection.start.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgQualityRepository::start_inspection_tx(tx, p.inspection_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.inspection.complete` under the configured kernel policy.
    pub async fn execute_complete_inspection_async(
        &self,
        command: &CommandEnvelope<stateset_core::InspectionTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Inspection>> {
        self.repository_step(
            command,
            "quality.inspection.complete",
            "inspection",
            "quality.inspection.complete.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgQualityRepository::complete_inspection_tx(tx, p.inspection_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.ncr.create` under the configured kernel policy.
    pub async fn execute_create_ncr_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateNonConformance>,
    ) -> Result<ExecutionReceipt<stateset_core::NonConformance>> {
        self.repository_step(
            command,
            "quality.ncr.create",
            "ncr",
            "quality.ncr.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgQualityRepository::create_ncr_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.ncr.close` under the configured kernel policy.
    pub async fn execute_close_ncr_async(
        &self,
        command: &CommandEnvelope<stateset_core::CloseNonConformance>,
    ) -> Result<ExecutionReceipt<stateset_core::NonConformance>> {
        self.repository_step(
            command,
            "quality.ncr.close",
            "ncr",
            "quality.ncr.close.v1",
            async |tx| {
                let p = &command.payload;
                if p.disposition_quantity.is_some() && p.disposition.is_none() {
                    return Err(CommerceError::ValidationError(
                        "A disposition quantity requires a disposition".into(),
                    ));
                }
                if p.disposition.is_some() {
                    let update = stateset_core::UpdateNonConformance {
                        disposition: p.disposition,
                        disposition_quantity: p.disposition_quantity,
                        ..Default::default()
                    };
                    db::PgQualityRepository::update_ncr_tx(tx, p.ncr_id, update).await?;
                }
                let result = db::PgQualityRepository::finish_ncr_tx(
                    tx,
                    p.ncr_id,
                    stateset_core::NcrStatus::Closed,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.hold.create` under the configured kernel policy.
    pub async fn execute_create_quality_hold_async(
        &self,
        command: &CommandEnvelope<stateset_core::PlaceQualityHold>,
    ) -> Result<ExecutionReceipt<stateset_core::QualityHold>> {
        self.repository_step(
            command,
            "quality.hold.create",
            "quality_hold",
            "quality.hold.create.v1",
            async |tx| {
                let p = &command.payload;
                let hold = stateset_core::CreateQualityHold {
                    sku: p.sku.clone(),
                    lot_number: p.lot_number.clone(),
                    location_id: p.location_id,
                    quantity: p.quantity,
                    reason: p.reason.clone(),
                    hold_type: p.hold_type,
                    placed_by: command.principal.id.clone(),
                    ..Default::default()
                };
                let result = db::PgQualityRepository::create_hold_tx(tx, hold).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.hold.release` under the configured kernel policy.
    pub async fn execute_release_quality_hold_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReleaseHoldCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::QualityHold>> {
        self.repository_step(
            command,
            "quality.hold.release",
            "quality_hold",
            "quality.hold.release.v1",
            async |tx| {
                let p = &command.payload;
                let release = stateset_core::ReleaseQualityHold {
                    released_by: command.principal.id.clone(),
                    release_notes: p.notes.clone(),
                };
                let result =
                    db::PgQualityRepository::release_hold_tx(tx, p.hold_id, release).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.inspection.update` under the configured kernel policy.
    pub async fn execute_update_inspection_async(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateInspectionCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Inspection>> {
        self.repository_step(
            command,
            "quality.inspection.update",
            "inspection",
            "quality.inspection.update.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgQualityRepository::update_inspection_tx(
                    tx,
                    p.inspection_id,
                    stateset_core::UpdateInspection {
                        status: p.status,
                        inspector_id: p.inspector_id.clone(),
                        scheduled_at: p.scheduled_at,
                        notes: p.notes.clone(),
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.inspection.result.record` under the configured kernel policy.
    pub async fn execute_record_inspection_result_async(
        &self,
        command: &CommandEnvelope<stateset_core::RecordInspectionResult>,
    ) -> Result<ExecutionReceipt<stateset_core::InspectionItem>> {
        self.repository_step(
            command,
            "quality.inspection.result.record",
            "inspection_item",
            "quality.inspection.result.record.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgQualityRepository::record_inspection_result_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.ncr.cancel` under the configured kernel policy.
    pub async fn execute_cancel_ncr_async(
        &self,
        command: &CommandEnvelope<stateset_core::NcrTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::NonConformance>> {
        self.repository_step(
            command,
            "quality.ncr.cancel",
            "ncr",
            "quality.ncr.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgQualityRepository::finish_ncr_tx(
                    tx,
                    p.ncr_id,
                    stateset_core::NcrStatus::Cancelled,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.defect_code.create` under the configured kernel policy.
    pub async fn execute_create_defect_code_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateDefectCode>,
    ) -> Result<ExecutionReceipt<stateset_core::DefectCode>> {
        self.repository_step(
            command,
            "quality.defect_code.create",
            "defect_code",
            "quality.defect_code.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgQualityRepository::create_defect_code_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `quality.defect_code.deactivate` under the configured kernel policy.
    pub async fn execute_deactivate_defect_code_async(
        &self,
        command: &CommandEnvelope<stateset_core::DefectCodeTarget>,
    ) -> Result<ExecutionReceipt<serde_json::Value>> {
        self.repository_step(
            command,
            "quality.defect_code.deactivate",
            "defect_code",
            "quality.defect_code.deactivate.v1",
            async |tx| {
                let p = &command.payload;
                db::PgQualityRepository::deactivate_defect_code_tx(tx, p.defect_code_id).await?;
                Ok((
                    p.defect_code_id.to_string(),
                    serde_json::json!({
                        "deactivated": true,
                        "defectCodeId": p.defect_code_id.to_string(),
                    }),
                ))
            },
        )
        .await
    }
    /// Execute `assets.create` under the configured kernel policy.
    pub async fn execute_create_fixed_asset_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateFixedAsset>,
    ) -> Result<ExecutionReceipt<stateset_core::FixedAsset>> {
        self.repository_step(
            command,
            "assets.create",
            "fixed_asset",
            "assets.create.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFixedAssetRepository::new(self.pool.clone()).create_tx(tx, p).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `assets.place_in_service` under the configured kernel policy.
    pub async fn execute_place_asset_in_service_async(
        &self,
        command: &CommandEnvelope<stateset_core::PlaceAssetInService>,
    ) -> Result<ExecutionReceipt<stateset_core::FixedAsset>> {
        self.repository_step(
            command,
            "assets.place_in_service",
            "fixed_asset",
            "assets.place_in_service.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFixedAssetRepository::new(self.pool.clone())
                    .transition_tx(
                        tx,
                        p.asset_id,
                        stateset_core::FixedAssetStatus::InService,
                        p.in_service_date.unwrap_or_else(|| Utc::now().date_naive()),
                        None,
                        None,
                    )
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `assets.dispose` under the configured kernel policy.
    pub async fn execute_dispose_fixed_asset_async(
        &self,
        command: &CommandEnvelope<stateset_core::DisposeAssetCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::FixedAsset>> {
        self.repository_step(
            command,
            "assets.dispose",
            "fixed_asset",
            "assets.dispose.v1",
            async |tx| {
                let p = &command.payload;
                if p.disposal_proceeds < Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "proceeds must be non-negative".into(),
                    ));
                }
                let result = db::PgFixedAssetRepository::new(self.pool.clone())
                    .transition_tx(
                        tx,
                        p.asset_id,
                        stateset_core::FixedAssetStatus::Disposed,
                        p.disposal_date.unwrap_or_else(|| Utc::now().date_naive()),
                        Some(p.disposal_proceeds),
                        p.notes.as_deref(),
                    )
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `assets.write_off` under the configured kernel policy.
    pub async fn execute_write_off_fixed_asset_async(
        &self,
        command: &CommandEnvelope<stateset_core::WriteOffAsset>,
    ) -> Result<ExecutionReceipt<stateset_core::FixedAsset>> {
        self.repository_step(
            command,
            "assets.write_off",
            "fixed_asset",
            "assets.write_off.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFixedAssetRepository::new(self.pool.clone())
                    .transition_tx(
                        tx,
                        p.asset_id,
                        stateset_core::FixedAssetStatus::WrittenOff,
                        Utc::now().date_naive(),
                        Some(Decimal::ZERO),
                        Some(&p.reason),
                    )
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `assets.schedule.generate` under the configured kernel policy.
    pub async fn execute_generate_depreciation_schedule_async(
        &self,
        command: &CommandEnvelope<stateset_core::AssetTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::DepreciationSchedule>> {
        self.repository_step(
            command,
            "assets.schedule.generate",
            "fixed_asset",
            "assets.schedule.generate.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFixedAssetRepository::generate_schedule_tx(tx, p.asset_id).await?;
                Ok((result.asset_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `assets.depreciation.post` under the configured kernel policy.
    pub async fn execute_post_depreciation_async(
        &self,
        command: &CommandEnvelope<stateset_core::PostAssetDepreciation>,
    ) -> Result<ExecutionReceipt<stateset_core::FixedAsset>> {
        self.repository_step(
            command,
            "assets.depreciation.post",
            "fixed_asset",
            "assets.depreciation.post.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFixedAssetRepository::new(self.pool.clone())
                    .post_depreciation_tx(tx, p.asset_id, p.periods)
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `revenue.contract.create` under the configured kernel policy.
    pub async fn execute_create_revenue_contract_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateRevenueContract>,
    ) -> Result<ExecutionReceipt<stateset_core::RevenueContract>> {
        self.repository_step(
            command,
            "revenue.contract.create",
            "revenue_contract",
            "revenue.contract.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgRevenueRecognitionRepository::create_contract_tx(tx, p).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `revenue.schedule.generate` under the configured kernel policy.
    pub async fn execute_generate_revenue_schedule_async(
        &self,
        command: &CommandEnvelope<stateset_core::ObligationTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::RevenueSchedule>> {
        self.repository_step(
            command,
            "revenue.schedule.generate",
            "performance_obligation",
            "revenue.schedule.generate.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgRevenueRecognitionRepository::generate_schedule_tx(tx, p.obligation_id)
                        .await?;
                Ok((result.obligation_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `revenue.recognize` under the configured kernel policy.
    pub async fn execute_recognize_revenue_async(
        &self,
        command: &CommandEnvelope<stateset_core::RecognizeRevenue>,
    ) -> Result<ExecutionReceipt<stateset_core::RevenueSchedule>> {
        self.repository_step(
            command,
            "revenue.recognize",
            "performance_obligation",
            "revenue.recognize.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgRevenueRecognitionRepository::new(self.pool.clone())
                    .recognize_period_tx(tx, p.obligation_id, p.through)
                    .await?;
                Ok((result.obligation_id.to_string(), result))
            },
        )
        .await
    }
}
