//! Governed inventory reservation, order transition/shipping, and return transition execution.
use super::*;

impl SqliteKernelExecutor {
    /// Preview or atomically apply `inventory.reserve`.
    pub fn execute_reserve_inventory(
        &self,
        command: &CommandEnvelope<ReserveInventory>,
    ) -> Result<ExecutionReceipt<InventoryReservation>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::aggregate(RESERVE_INVENTORY_COMMAND),
            "inventory_reservation",
        )?
        .then_guard(|_| reserve_inventory_guard(input))
        .then_guard(|_| economic_quantity_guard(command.commitment.as_ref(), input.quantity));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "inventory_reservation")?
            {
                return Ok(receipt);
            }

            let item_id = match tx.query_row(
                "SELECT id FROM inventory_items WHERE sku = ?",
                [&input.sku],
                |row| row.get::<_, i64>(0),
            ) {
                Ok(item_id) => item_id,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.inventory_item_not_found",
                        "inventory item does not exist",
                        RetryDisposition::Never,
                        "inventory_reservation",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            let location_id = input.location_id.unwrap_or(1);
            let balance = tx.query_row(
                "SELECT quantity_available, version FROM inventory_balances
                 WHERE item_id = ? AND location_id = ?",
                params![item_id, location_id],
                |row| {
                    let available: String = row.get(0)?;
                    Ok((
                        parse_decimal_row(&available, "inventory_balance", "quantity_available")?,
                        row.get::<_, i32>(1)?,
                    ))
                },
            );
            let (mut effective_available, version_before) = match balance {
                Ok(balance) => balance,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.inventory_balance_not_found",
                        "inventory balance does not exist at the requested location",
                        RetryDisposition::Never,
                        "inventory_reservation",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };

            let mut expired_count = 0_i32;
            let mut statement = tx.prepare(
                "SELECT quantity FROM inventory_reservations
                 WHERE item_id = ? AND location_id = ?
                   AND status IN ('pending', 'confirmed', 'allocated')
                   AND expires_at IS NOT NULL AND expires_at < ?",
            )?;
            let expired = statement.query_map(
                params![item_id, location_id, started_at.to_rfc3339()],
                |row| {
                    let quantity: String = row.get(0)?;
                    parse_decimal_row(&quantity, "inventory_reservation", "quantity")
                },
            )?;
            for quantity in expired {
                effective_available += quantity?;
                expired_count += 1;
            }
            drop(statement);

            if command.expected_version.is_some_and(|expected| expected != version_before) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "kernel.version_conflict",
                    "inventory balance version does not match expected_version",
                    RetryDisposition::AfterConflict,
                    "inventory_reservation",
                );
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if effective_available < input.quantity {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.insufficient_stock",
                    &format!("requested {}, available {}", input.quantity, effective_available),
                    RetryDisposition::Never,
                    "inventory_reservation",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "inventory_reservation");
                receipt.version_before = Some(version_before);
                receipt.version_after = Some(version_before + expired_count + 1);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let (reservation, event_id) = SqliteInventoryRepository::reserve_in_tx(tx, input)?;
            tx.execute(
                "UPDATE kernel_outbox SET command_id = ?, idempotency_key = ?,
                    principal_type = ?, principal_id = ?, correlation_id = ?, causation_id = ?
                 WHERE id = ?",
                params![
                    command.command_id.to_string(),
                    command.idempotency_key,
                    principal_kind_name(command),
                    command.principal.id,
                    command.correlation_id.map(|id| id.to_string()),
                    command.causation_id.map(|id| id.to_string()),
                    event_id.to_string(),
                ],
            )?;
            let version_after: i32 = tx.query_row(
                "SELECT version FROM inventory_balances WHERE item_id = ? AND location_id = ?",
                params![item_id, location_id],
                |row| row.get(0),
            )?;
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(reservation.clone()),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("inventory_reservation".into()),
                aggregate_id: Some(reservation.id.to_string()),
                version_before: Some(version_before),
                version_after: Some(version_after),
                event_ids: vec![event_id],
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically confirm all or part of a reservation.
    pub fn execute_confirm_inventory_reservation(
        &self,
        command: &CommandEnvelope<ConfirmInventoryReservation>,
    ) -> Result<ExecutionReceipt<InventoryReservation>> {
        self.execute_inventory_lifecycle(
            command,
            command.payload.reservation_id,
            CONFIRM_RESERVATION_COMMAND,
            InventoryLifecycleAction::Confirm(command.payload.quantity),
        )
    }

    /// Preview or atomically release a reservation.
    pub fn execute_release_inventory_reservation(
        &self,
        command: &CommandEnvelope<ReleaseInventoryReservation>,
    ) -> Result<ExecutionReceipt<InventoryReservation>> {
        self.execute_inventory_lifecycle(
            command,
            command.payload.reservation_id,
            RELEASE_RESERVATION_COMMAND,
            InventoryLifecycleAction::Release,
        )
    }

    fn execute_inventory_lifecycle<C: Serialize>(
        &self,
        command: &CommandEnvelope<C>,
        reservation_id: Uuid,
        expected_command_type: &str,
        action: InventoryLifecycleAction,
    ) -> Result<ExecutionReceipt<InventoryReservation>> {
        let confirm_quantity = match action {
            InventoryLifecycleAction::Confirm(quantity) => quantity,
            InventoryLifecycleAction::Release => None,
        };
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::aggregate(expected_command_type),
            "inventory_reservation",
        )?
        .then_guard(|_| reservation_lifecycle_guard(reservation_id, confirm_quantity));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "inventory_reservation")?
            {
                return Ok(receipt);
            }

            let reservation = match load_inventory_reservation_tx(tx, reservation_id)? {
                Some(reservation) => reservation,
                None => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.reservation_not_found",
                        "inventory reservation does not exist",
                        RetryDisposition::Never,
                        "inventory_reservation",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
            };
            let version_before: i32 = tx.query_row(
                "SELECT version FROM inventory_balances WHERE item_id = ? AND location_id = ?",
                params![reservation.item_id, reservation.location_id],
                |row| row.get(0),
            )?;
            if command.expected_version.is_some_and(|expected| expected != version_before) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "kernel.version_conflict",
                    "inventory balance version does not match expected_version",
                    RetryDisposition::AfterConflict,
                    "inventory_reservation",
                );
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if matches!(action, InventoryLifecycleAction::Confirm(_))
                && matches!(
                    reservation.status,
                    ReservationStatus::Released | ReservationStatus::Cancelled
                )
            {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.reservation_not_confirmable",
                    "released or cancelled reservations cannot be confirmed",
                    RetryDisposition::Never,
                    "inventory_reservation",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if matches!(action, InventoryLifecycleAction::Confirm(Some(_)))
                && reservation.status == ReservationStatus::Confirmed
            {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.reservation_not_confirmable",
                    "an already-confirmed reservation cannot be partially confirmed",
                    RetryDisposition::Never,
                    "inventory_reservation",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            // A confirmation moves the held units into allocated stock, so the
            // declared quantity must bind to what is confirmed. The repository
            // clamps an over-request to the reservation (`quantity >= reserved`
            // confirms in full), so the figure the domain acts on is the
            // minimum of the two — binding to the raw payload amount would let
            // a commitment declare 1000 for a movement of 10.
            if let InventoryLifecycleAction::Confirm(quantity) = action
                && let Some(rejection) = economic_quantity_guard(
                    command.commitment.as_ref(),
                    quantity.map_or(reservation.quantity, |declared| {
                        declared.min(reservation.quantity)
                    }),
                )
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(reservation_id.to_string());
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let changes_balance = reservation_changes_balance(
                reservation.status,
                matches!(action, InventoryLifecycleAction::Release),
                reservation.expires_at.is_some_and(|expiry| expiry < started_at),
            );
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "inventory_reservation");
                receipt.result = Some(reservation);
                receipt.version_before = Some(version_before);
                receipt.version_after = Some(version_before + i32::from(changes_balance));
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            match action {
                InventoryLifecycleAction::Confirm(Some(quantity)) => {
                    SqliteInventoryRepository::confirm_reservation_quantity_in_tx_with_now(
                        tx,
                        reservation_id,
                        quantity,
                        started_at,
                    )?;
                }
                InventoryLifecycleAction::Confirm(None) => {
                    SqliteInventoryRepository::confirm_reservation_in_tx_with_now(
                        tx,
                        reservation_id,
                        started_at,
                    )?;
                }
                InventoryLifecycleAction::Release => {
                    SqliteInventoryRepository::release_reservation_in_tx(tx, reservation_id)?;
                }
            }

            let event_id =
                find_inventory_lifecycle_event_tx(tx, reservation_id, started_at, action)?;
            if let Some(event_id) = event_id {
                tx.execute(
                    "UPDATE kernel_outbox SET command_id = ?, idempotency_key = ?,
                        principal_type = ?, principal_id = ?, correlation_id = ?, causation_id = ?
                     WHERE id = ?",
                    params![
                        command.command_id.to_string(),
                        command.idempotency_key,
                        principal_kind_name(command),
                        command.principal.id,
                        command.correlation_id.map(|id| id.to_string()),
                        command.causation_id.map(|id| id.to_string()),
                        event_id.to_string(),
                    ],
                )?;
            }
            let result_id = event_id
                .and_then(|event_id| {
                    tx.query_row(
                        "SELECT aggregate_id FROM kernel_outbox WHERE id = ?",
                        [event_id.to_string()],
                        |row| row.get::<_, String>(0),
                    )
                    .ok()
                })
                .and_then(|id| Uuid::parse_str(&id).ok())
                .unwrap_or(reservation_id);
            let result = load_inventory_reservation_tx(tx, result_id)?.ok_or_else(|| {
                rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::ReservationNotFound(result_id),
                ))
            })?;
            let version_after: i32 = tx.query_row(
                "SELECT version FROM inventory_balances WHERE item_id = ? AND location_id = ?",
                params![reservation.item_id, reservation.location_id],
                |row| row.get(0),
            )?;
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(result.clone()),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("inventory_reservation".into()),
                aggregate_id: Some(result.id.to_string()),
                version_before: Some(version_before),
                version_after: Some(version_after),
                event_ids: event_id.into_iter().collect(),
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically apply an order state-machine transition.
    ///
    /// Cancellations honour the same money rule as
    /// `OrderRepository::update`: captured money must be refunded (or
    /// `void_payments` set to void in-flight payments) before the order can
    /// be cancelled, and every inventory hold is released atomically.
    pub fn execute_transition_order(
        &self,
        command: &CommandEnvelope<TransitionOrder>,
    ) -> Result<ExecutionReceipt<Order>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::aggregate(TRANSITION_ORDER_COMMAND),
            "order",
        )?
        .then_guard(|_| transition_order_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let started_at = run.started_at;
        let order_id = command.payload.order_id.to_string();

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "order")? {
                return Ok(receipt);
            }

            let snapshot = tx
                .query_row(
                    "SELECT * FROM orders WHERE id = ?",
                    [&order_id],
                    SqliteOrderRepository::row_to_order,
                )
                .optional()?
                .map(|mut order| {
                    order.items = SqliteOrderRepository::load_order_items_with_conn(tx, order.id)
                        .map_err(to_sql_err)?;
                    let open_captures = if command.payload.status == OrderStatus::Cancelled {
                        open_captures_for_order_conn(tx, &order_id)?
                    } else {
                        Vec::new()
                    };
                    Ok::<_, rusqlite::Error>(OrderTransitionSnapshot { order, open_captures })
                })
                .transpose()?;
            let effects = match plan_order_transition(command, snapshot.as_ref()) {
                PlanOutcome::Reject { rejection, version_before, aggregate_id } => {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.version_before = version_before;
                    receipt.aggregate_id = aggregate_id;
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                PlanOutcome::Proceed(effects) => effects,
            };
            let Some(OrderTransitionSnapshot { order, .. }) = snapshot else {
                return Err(to_sql_err(CommerceError::Internal(
                    "order transition planned without a loaded order".into(),
                )));
            };
            let version_before = effects.version_before;
            if run.is_preview() {
                let mut receipt = run.previewed();
                receipt.aggregate_id = Some(order_id.clone());
                receipt.result = Some(order);
                receipt.version_before = Some(version_before);
                receipt.version_after = Some(version_before + 1);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            // Void first: the voids change the payment ledger the order's
            // money status is derived from, and the derived value belongs in
            // the same UPDATE (one version bump). A command never declares a
            // payment status (`transition_order_guard` refuses one).
            let mut voided_payment_ids = Vec::new();
            if effects.void_in_flight_payments {
                voided_payment_ids =
                    void_in_flight_payments_for_order_conn(tx, &order_id, started_at)?;
            }
            let next_payment_status = if voided_payment_ids.is_empty() {
                effects.next_payment_status
            } else {
                derive_order_payment_status_conn(
                    tx,
                    &order_id,
                    order.total_amount,
                    effects.next_payment_status,
                )?
            };
            let next_fulfillment_status = FulfillmentStatus::for_order_status(effects.next_status)
                .unwrap_or(order.fulfillment_status);
            let rows = tx.execute(
                "UPDATE orders SET status = ?, payment_status = ?, fulfillment_status = ?,
                        updated_at = ?, version = version + 1 WHERE id = ? AND version = ?",
                params![
                    effects.next_status.to_string(),
                    next_payment_status.to_string(),
                    next_fulfillment_status.to_string(),
                    started_at.to_rfc3339(),
                    order_id,
                    version_before,
                ],
            )?;
            if rows == 0 {
                return Err(to_sql_err(CommerceError::VersionConflict {
                    entity: "order".into(),
                    id: order_id.clone(),
                    expected_version: version_before,
                }));
            }
            let mut related_event_ids = Vec::new();
            if effects.release_holds {
                let reservation_ids =
                    SqliteInventoryRepository::list_reservation_ids_by_reference_in_tx(
                        tx, "order", &order_id,
                    )?;
                for reservation_id in reservation_ids {
                    SqliteInventoryRepository::release_reservation_in_tx(tx, reservation_id)?;
                    let event_id = tx.query_row(
                        "SELECT id FROM kernel_outbox
                         WHERE event_type = 'inventory.reservation_released.v1'
                           AND aggregate_id = ? AND created_at >= ?
                         ORDER BY rowid DESC LIMIT 1",
                        params![reservation_id.to_string(), started_at.to_rfc3339()],
                        |row| parse_uuid_row(&row.get::<_, String>(0)?, "kernel_outbox", "id"),
                    );
                    if let Ok(event_id) = event_id {
                        tx.execute(
                            "UPDATE kernel_outbox SET command_id = ?, idempotency_key = ?,
                                principal_type = ?, principal_id = ?, correlation_id = ?, causation_id = ?
                             WHERE id = ?",
                            params![
                                command.command_id.to_string(), command.idempotency_key,
                                principal_kind_name(command), command.principal.id,
                                command.correlation_id.map(|id| id.to_string()),
                                command.causation_id.map(|id| id.to_string()), event_id.to_string(),
                            ],
                        )?;
                        related_event_ids.push(event_id);
                    }
                }
                cancel_backorders_for_order_in_tx(tx, command.payload.order_id.into_uuid())?;
            }
            let outstanding_payment_ids: Vec<String> = effects
                .outstanding_capture_ids
                .iter()
                .filter(|id| !voided_payment_ids.contains(id))
                .map(ToString::to_string)
                .collect();

            let event = run.event(
                "orders.updated.v1",
                "order",
                order_id.clone(),
                serde_json::json!({
                    "order_id": order_id,
                    "status_before": effects.status_before.to_string(),
                    "status_after": effects.next_status.to_string(),
                    "payment_status_before": effects.payment_status_before.to_string(),
                    "payment_status_after": next_payment_status.to_string(),
                    "fulfillment_status_after": next_fulfillment_status.to_string(),
                    "version_before": version_before,
                    "version_after": version_before + 1,
                    "total_amount": order.total_amount.to_string(),
                    "void_payments": command.payload.void_payments,
                    "voided_payment_ids": voided_payment_ids.iter().map(ToString::to_string).collect::<Vec<_>>(),
                    "outstanding_payment_ids": outstanding_payment_ids,
                }),
            );
            append_kernel_event_tx(tx, &event)?;
            related_event_ids.push(event.id);

            let mut order = tx.query_row(
                "SELECT * FROM orders WHERE id = ?",
                [&order_id],
                SqliteOrderRepository::row_to_order,
            )?;
            order.items = SqliteOrderRepository::load_order_items_with_conn(tx, order.id)
                .map_err(to_sql_err)?;
            let version_after = order.version;
            let mut receipt = run.succeeded(
                order,
                Some(order_id.clone()),
                Some(version_before),
                Some(version_after),
                related_event_ids,
            );
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically ship all or selected order-line quantities.
    ///
    /// A reservation that expires while it is being confirmed rolls the
    /// shipment back to its savepoint and seals a
    /// `commerce.reservation_expired` rejection instead of failing the call.
    pub fn execute_ship_order(
        &self,
        command: &CommandEnvelope<ShipOrderCommand>,
    ) -> Result<ExecutionReceipt<Order>> {
        self.execute_ship_order_inventory(command, false)
    }

    /// Atomically ship all or selected units of a paid order and consume its reserved stock.
    pub fn execute_ship_reserved_order(
        &self,
        command: &CommandEnvelope<ShipOrderCommand>,
    ) -> Result<ExecutionReceipt<Order>> {
        self.execute_ship_order_inventory(command, true)
    }

    fn execute_ship_order_inventory(
        &self,
        command: &CommandEnvelope<ShipOrderCommand>,
        consume_stock: bool,
    ) -> Result<ExecutionReceipt<Order>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::aggregate(if consume_stock {
                "orders.ship_reserved"
            } else {
                SHIP_ORDER_COMMAND
            }),
            "order",
        )?
        .then_guard(|_| ship_order_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let started_at = run.started_at;
        let order_id = command.payload.order_id.to_string();

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "order")? {
                return Ok(receipt);
            }
            let lines = command.payload.lines.as_deref().unwrap_or_default();
            let mode = if lines.is_empty() { ShipMode::All } else { ShipMode::Lines(lines) };
            let snapshot = tx
                .query_row(
                    "SELECT * FROM orders WHERE id = ?",
                    [&order_id],
                    SqliteOrderRepository::row_to_order,
                )
                .optional()?
                .map(|mut order| {
                    order.items = SqliteOrderRepository::load_order_items_with_conn(tx, order.id)
                        .map_err(to_sql_err)?;
                    let shipment = SqliteOrderRepository::plan_shipment_in_tx(
                        tx,
                        command.payload.order_id,
                        &mode,
                    )
                    .map_err(|error| error.to_string());
                    let expired_reservation = tx
                        .query_row(
                            "SELECT id FROM inventory_reservations
                             WHERE reference_type = 'order' AND reference_id = ?
                               AND status IN ('pending', 'confirmed', 'allocated')
                               AND expires_at IS NOT NULL AND expires_at < ? LIMIT 1",
                            params![order_id, started_at.to_rfc3339()],
                            |row| row.get::<_, String>(0),
                        )
                        .optional()?
                        .is_some();
                    Ok::<_, rusqlite::Error>(ShipOrderSnapshot {
                        order,
                        shipment,
                        expired_reservation,
                    })
                })
                .transpose()?;
            let effects = match plan_ship_order(command, snapshot.as_ref()) {
                PlanOutcome::Reject { rejection, version_before, aggregate_id } => {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.version_before = version_before;
                    receipt.aggregate_id = aggregate_id;
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                PlanOutcome::Proceed(effects) => effects,
            };
            let Some(ShipOrderSnapshot { order, .. }) = snapshot else {
                return Err(to_sql_err(CommerceError::Internal(
                    "shipment planned without a loaded order".into(),
                )));
            };
            let version_before = effects.version_before;
            // The units this shipment will actually move, whether the command
            // named lines or asked to ship the remainder of the order.
            if let Some(rejection) = economic_quantity_guard(
                command.commitment.as_ref(),
                shipped_units(effects.deltas.iter().map(|delta| delta.delta)),
            ) {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(order_id.clone());
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let stock = if consume_stock {
                let mut tracked = Vec::new();
                for item in &order.items {
                    if tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM inventory_items WHERE sku=?)",
                        [&item.sku],
                        |row| row.get::<_, bool>(0),
                    )? {
                        tracked.push(item.sku.clone());
                    }
                }
                let mut stmt = tx.prepare(
                    "SELECT r.id, i.sku, r.quantity, r.item_id, r.location_id,
                            b.quantity_on_hand, b.quantity_allocated, r.expires_at, b.quantity_available, r.order_item_id
                     FROM inventory_reservations r JOIN inventory_items i ON i.id=r.item_id
                     JOIN inventory_balances b ON b.item_id=r.item_id AND b.location_id=r.location_id
                     WHERE r.reference_type='order' AND r.reference_id=?
                       AND r.status IN ('pending','confirmed','allocated')
                     ORDER BY r.item_id, r.location_id, r.id")?;
                let rows = stmt
                    .query_map([&order_id], |row| {
                        Ok(ReservedShipmentStock {
                            id: parse_uuid_row(
                                &row.get::<_, String>(0)?,
                                "inventory_reservations",
                                "id",
                            )?,
                            order_item_id: row.get(9)?,
                            sku: row.get(1)?,
                            quantity: parse_decimal_row(
                                &row.get::<_, String>(2)?,
                                "inventory_reservations",
                                "quantity",
                            )?,
                            item_id: row.get(3)?,
                            location_id: row.get(4)?,
                            on_hand: parse_decimal_row(
                                &row.get::<_, String>(5)?,
                                "inventory_balances",
                                "quantity_on_hand",
                            )?,
                            allocated: parse_decimal_row(
                                &row.get::<_, String>(6)?,
                                "inventory_balances",
                                "quantity_allocated",
                            )?,
                            expires_at: parse_datetime_opt_row(
                                row.get(7)?,
                                "inventory_reservations",
                                "expires_at",
                            )?,
                            available: parse_decimal_row(
                                &row.get::<_, String>(8)?,
                                "inventory_balances",
                                "quantity_available",
                            )?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                let previous = if order.items.iter().any(|item| item.shipped_quantity > 0) {
                    let raw: Option<String> = tx.query_row(
                        "SELECT json_extract(receipt, '$.result') FROM kernel_receipts
                         WHERE command_type='orders.ship_reserved' AND status='succeeded'
                           AND json_extract(receipt, '$.result.id')=?
                         ORDER BY CAST(json_extract(receipt, '$.version_after') AS INTEGER) DESC LIMIT 1",
                        [&order_id], |row| row.get(0),
                    ).optional()?;
                    raw.map(|raw| serde_json::from_str::<Order>(&raw)).transpose().map_err(
                        |error| {
                            rusqlite::Error::FromSqlConversionFailure(
                                0,
                                rusqlite::types::Type::Text,
                                Box::new(error),
                            )
                        },
                    )?
                } else {
                    None
                };
                let deltas: Vec<_> = effects
                    .deltas
                    .iter()
                    .map(|delta| (delta.item_id.clone(), delta.delta))
                    .collect();
                match plan_reserved_stock(&order, &tracked, &rows, &deltas, previous.as_ref()) {
                    Ok(stock) => stock,
                    Err(rejection) => {
                        let mut receipt = run.rejected_by(&rejection);
                        receipt.aggregate_id = Some(order_id.clone());
                        receipt.version_before = Some(version_before);
                        append_receipt(tx, &request_hash, &mut receipt)?;
                        return Ok(receipt);
                    }
                }
            } else {
                Vec::new()
            };
            if run.is_preview() {
                let mut receipt = run.previewed();
                receipt.aggregate_id = Some(order_id.clone());
                receipt.result = Some(order);
                receipt.version_before = Some(version_before);
                receipt.version_after = Some(version_before + 1);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let reservation_ids =
                SqliteInventoryRepository::list_reservation_ids_by_reference_in_tx(
                    tx, "order", &order_id,
                )?;
            tx.execute_batch("SAVEPOINT kernel_ship")?;
            let mut stock_event_ids = Vec::new();
            if consume_stock {
                for row in &stock {
                    let event_id = SqliteInventoryRepository::fulfil_reservation_in_tx(
                        tx,
                        row.id,
                        row.quantity,
                        "governed reserved order shipment",
                        started_at,
                    )
                    .map_err(to_sql_err)?;
                    stock_event_ids.push(event_id);
                }
            } else if SqliteOrderRepository::confirm_shipped_reservations_in_tx(
                tx,
                command.payload.order_id,
                &mode,
                &effects.deltas,
                started_at,
            )?
            .is_some()
            {
                tx.execute_batch("ROLLBACK TO kernel_ship; RELEASE kernel_ship")?;
                let mut receipt = run.rejected_by(&reservation_expired_during_shipment());
                receipt.aggregate_id = Some(order_id.clone());
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            tx.execute_batch("RELEASE kernel_ship")?;
            for delta in effects.deltas.iter().filter(|d| d.delta > 0) {
                tx.execute(
                    "UPDATE order_items SET shipped_quantity = shipped_quantity + ? WHERE id = ?",
                    params![delta.delta, delta.item_id],
                )?;
            }
            let next_fulfillment_status =
                FulfillmentStatus::for_order_status(effects.resolved_status)
                    .unwrap_or(order.fulfillment_status);
            let rows = tx.execute(
                "UPDATE orders SET status = ?, fulfillment_status = ?,
                        tracking_number = COALESCE(?, tracking_number),
                        updated_at = ?, version = version + 1 WHERE id = ? AND version = ?",
                params![
                    effects.resolved_status.to_string(),
                    next_fulfillment_status.to_string(),
                    command.payload.tracking_number,
                    started_at.to_rfc3339(),
                    order_id,
                    version_before
                ],
            )?;
            if rows == 0 {
                return Err(to_sql_err(CommerceError::VersionConflict {
                    entity: "order".into(),
                    id: order_id.clone(),
                    expected_version: version_before,
                }));
            }
            let mut event_ids = stock_event_ids;
            // Stock consumption returns its exact event IDs. A timestamp range
            // can include a previous dispatch that committed while this caller
            // waited for the order lock, and must never relink that history.
            if !consume_stock {
                for reservation_id in reservation_ids {
                    let mut stmt = tx.prepare(
                        "SELECT id FROM kernel_outbox WHERE created_at >= ?
                           AND event_type = 'inventory.reservation_confirmed.v1'
                           AND (aggregate_id = ? OR json_extract(payload, '$.source_reservation_id') = ?)
                         ORDER BY rowid",
                    )?;
                    let ids = stmt.query_map(
                        params![
                            started_at.to_rfc3339(),
                            reservation_id.to_string(),
                            reservation_id.to_string()
                        ],
                        |row| parse_uuid_row(&row.get::<_, String>(0)?, "kernel_outbox", "id"),
                    )?;
                    for event_id in ids {
                        let event_id = event_id?;
                        if !event_ids.contains(&event_id) {
                            event_ids.push(event_id);
                        }
                    }
                }
            }
            for event_id in &event_ids {
                tx.execute("UPDATE kernel_outbox SET command_id = ?, idempotency_key = ?, principal_type = ?, principal_id = ?, correlation_id = ?, causation_id = ? WHERE id = ?",
                    params![command.command_id.to_string(), command.idempotency_key, principal_kind_name(command), command.principal.id,
                        command.correlation_id.map(|id| id.to_string()), command.causation_id.map(|id| id.to_string()), event_id.to_string()])?;
            }
            // Same rule as `OrderRepository::ship`: a full shipment carries
            // the order's open shipment records to `shipped`, and their facts
            // carry this command's context like the reservation facts above.
            if effects.resolved_status == OrderStatus::Shipped
                && effects.status_before != OrderStatus::Shipped
            {
                let tracking =
                    command.payload.tracking_number.as_deref().or(order.tracking_number.as_deref());
                for event_id in super::super::shipments::ship_open_shipments_for_order_in_tx(
                    tx, &order_id, tracking, started_at,
                )? {
                    tx.execute("UPDATE kernel_outbox SET command_id = ?, idempotency_key = ?, principal_type = ?, principal_id = ?, correlation_id = ?, causation_id = ? WHERE id = ?",
                        params![command.command_id.to_string(), command.idempotency_key, principal_kind_name(command), command.principal.id,
                            command.correlation_id.map(|id| id.to_string()), command.causation_id.map(|id| id.to_string()), event_id.to_string()])?;
                    event_ids.push(event_id);
                }
            }
            let event = run.event(
                "orders.updated.v1",
                "order",
                order_id.clone(),
                serde_json::json!({
                    "order_id": order_id, "status_before": effects.status_before.to_string(),
                    "status_after": effects.resolved_status.to_string(), "payment_status_before": order.payment_status.to_string(),
                    "payment_status_after": order.payment_status.to_string(), "fulfillment_status_after": next_fulfillment_status.to_string(),
                    "version_before": version_before, "version_after": version_before + 1, "total_amount": order.total_amount.to_string(),
                }),
            );
            append_kernel_event_tx(tx, &event)?;
            event_ids.push(event.id);
            let mut order = tx.query_row(
                "SELECT * FROM orders WHERE id = ?",
                [&order_id],
                SqliteOrderRepository::row_to_order,
            )?;
            order.items = SqliteOrderRepository::load_order_items_with_conn(tx, order.id)
                .map_err(to_sql_err)?;
            let version_after = order.version;
            let mut receipt = run.succeeded(
                order,
                Some(order_id.clone()),
                Some(version_before),
                Some(version_after),
                event_ids,
            );
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically apply a return state-machine transition.
    pub fn execute_transition_return(
        &self,
        command: &CommandEnvelope<TransitionReturn>,
    ) -> Result<ExecutionReceipt<Return>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::aggregate(TRANSITION_RETURN_COMMAND),
            "return",
        )?
        .then_guard(|_| transition_return_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "return")? {
                return Ok(receipt);
            }
            let mut returned = match tx.query_row(
                "SELECT * FROM returns WHERE id = ?",
                [command.payload.return_id.to_string()],
                SqliteReturnRepository::row_to_return,
            ) {
                Ok(value) => value,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.return_not_found",
                        "return does not exist",
                        RetryDisposition::Never,
                        "return",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(e) => return Err(e),
            };
            let mut stmt = tx.prepare(
                "SELECT id, return_id, order_item_id, sku, name, quantity, condition,
                        refund_amount, disposition, disposition_at, disposition_by,
                        lot_id, serial_ids
                 FROM return_items WHERE return_id = ? ORDER BY rowid",
            )?;
            returned.items = stmt
                .query_map([command.payload.return_id.to_string()], row_to_return_item)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            drop(stmt);
            let version_before = returned.version;
            if command.expected_version.is_some_and(|v| v != version_before) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "kernel.version_conflict",
                    "return version does not match expected_version",
                    RetryDisposition::AfterConflict,
                    "return",
                );
                receipt.version_before = Some(version_before);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if returned.status.is_terminal() {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.invalid_return_status_transition",
                    &format!(
                        "return {} is {}; terminal returns are immutable",
                        returned.id, returned.status
                    ),
                    RetryDisposition::Never,
                    "return",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if !returned.status.can_transition_to(command.payload.status) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.invalid_return_status_transition",
                    &format!(
                        "return cannot transition from {} to {}",
                        returned.status, command.payload.status
                    ),
                    RetryDisposition::Never,
                    "return",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Err(err) = returned.check_transition(command.payload.status, false) {
                let error_code = if command.payload.status == stateset_core::ReturnStatus::Completed
                {
                    "commerce.return_disposition_required"
                } else {
                    "commerce.return_already_dispositioned"
                };
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    error_code,
                    &err.to_string(),
                    RetryDisposition::Never,
                    "return",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "return");
                receipt.result = Some(returned);
                receipt.version_before = Some(version_before);
                receipt.version_after = Some(version_before + 1);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let (returned, payload) = super::super::returns::apply_update_inner_tx(
                tx,
                command.payload.return_id,
                &stateset_core::UpdateReturn {
                    status: Some(command.payload.status),
                    ..Default::default()
                },
                started_at,
            )?;
            let mut event = KernelOutboxEvent::domain(
                "returns.updated.v1",
                "return",
                command.payload.return_id.to_string(),
                payload,
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(returned.clone()),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("return".into()),
                aggregate_id: Some(returned.id.to_string()),
                version_before: Some(version_before),
                version_after: Some(returned.version),
                event_ids: vec![event.id],
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }
}

fn load_inventory_reservation_tx(
    tx: &rusqlite::Transaction<'_>,
    reservation_id: Uuid,
) -> rusqlite::Result<Option<InventoryReservation>> {
    let result = tx.query_row(
        "SELECT id, item_id, location_id, quantity, status, reference_type, reference_id,
                expires_at, created_at
         FROM inventory_reservations WHERE id = ?",
        [reservation_id.to_string()],
        |row| {
            let status: String = row.get("status")?;
            Ok(InventoryReservation {
                id: parse_uuid_row(&row.get::<_, String>("id")?, "inventory_reservation", "id")?,
                item_id: row.get("item_id")?,
                location_id: row.get("location_id")?,
                quantity: parse_decimal_row(
                    &row.get::<_, String>("quantity")?,
                    "inventory_reservation",
                    "quantity",
                )?,
                status: status.parse().map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        0,
                        rusqlite::types::Type::Text,
                        Box::new(CommerceError::DatabaseError(format!(
                            "invalid inventory reservation status '{status}': {error}"
                        ))),
                    )
                })?,
                reference_type: row.get("reference_type")?,
                reference_id: row.get("reference_id")?,
                expires_at: parse_datetime_opt_row(
                    row.get("expires_at")?,
                    "inventory_reservation",
                    "expires_at",
                )?,
                created_at: parse_datetime_row(
                    &row.get::<_, String>("created_at")?,
                    "inventory_reservation",
                    "created_at",
                )?,
            })
        },
    );
    match result {
        Ok(reservation) => Ok(Some(reservation)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) => Err(error),
    }
}

fn find_inventory_lifecycle_event_tx(
    tx: &rusqlite::Transaction<'_>,
    reservation_id: Uuid,
    started_at: chrono::DateTime<Utc>,
    action: InventoryLifecycleAction,
) -> rusqlite::Result<Option<Uuid>> {
    let event_types = match action {
        InventoryLifecycleAction::Confirm(_) => {
            "('inventory.reservation_confirmed.v1', 'inventory.reservation_expired.v1')"
        }
        InventoryLifecycleAction::Release => {
            "('inventory.reservation_released.v1', 'inventory.reservation_expired.v1')"
        }
    };
    let sql = format!(
        "SELECT id FROM kernel_outbox
         WHERE created_at >= ? AND event_type IN {event_types}
           AND (aggregate_id = ? OR json_extract(payload, '$.source_reservation_id') = ?)
         ORDER BY rowid DESC LIMIT 1"
    );
    let result = tx.query_row(
        &sql,
        params![started_at.to_rfc3339(), reservation_id.to_string(), reservation_id.to_string()],
        |row| parse_uuid_row(&row.get::<_, String>(0)?, "kernel_outbox", "id"),
    );
    match result {
        Ok(event_id) => Ok(Some(event_id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) => Err(error),
    }
}
