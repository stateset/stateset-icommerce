//! Governed inventory reservation, order transition/shipping, and return transition execution.
use super::*;

impl PgKernelExecutor {
    /// Preview or atomically apply `inventory.reserve`.
    pub async fn execute_reserve_inventory_async(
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

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "inventory_reservation")
                .await?
        {
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }

        let item_id: Option<i64> =
            sqlx::query_scalar("SELECT id FROM inventory_items WHERE sku = $1")
                .bind(&input.sku)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        let Some(item_id) = item_id else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.inventory_item_not_found",
                "inventory item does not exist",
                RetryDisposition::Never,
                "inventory_reservation",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        };
        let location_id = input.location_id.unwrap_or(1);
        let balance: Option<(rust_decimal::Decimal, i32)> = sqlx::query_as(
            "SELECT quantity_available, version FROM inventory_balances
             WHERE item_id = $1 AND location_id = $2 FOR UPDATE",
        )
        .bind(item_id)
        .bind(location_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        let Some((mut effective_available, version_before)) = balance else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.inventory_balance_not_found",
                "inventory balance does not exist at the requested location",
                RetryDisposition::Never,
                "inventory_reservation",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        };
        let (expired_quantity, expired_count): (rust_decimal::Decimal, i64) = sqlx::query_as(
            "SELECT COALESCE(SUM(quantity), 0), COUNT(*) FROM inventory_reservations
             WHERE item_id = $1 AND location_id = $2
               AND status IN ('pending', 'confirmed', 'allocated')
               AND expires_at IS NOT NULL AND expires_at < $3",
        )
        .bind(item_id)
        .bind(location_id)
        .bind(started_at)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        effective_available += expired_quantity;

        if command.expected_version.is_some_and(|expected| expected != version_before) {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "kernel.version_conflict",
                "inventory balance version does not match expected_version",
                RetryDisposition::AfterConflict,
                "inventory_reservation",
            );
            receipt.version_before = Some(version_before);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }
        if effective_available < input.quantity {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.insufficient_stock",
                &format!("requested {}, available {}", input.quantity, effective_available),
                RetryDisposition::Never,
                "inventory_reservation",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }
        if command.mode == ExecutionMode::Preview {
            let mut receipt = preview_receipt(command, policy, "inventory_reservation");
            receipt.version_before = Some(version_before);
            let expired_count = i32::try_from(expired_count).map_err(|error| {
                CommerceError::DatabaseError(format!("expired reservation count overflow: {error}"))
            })?;
            receipt.version_after = Some(version_before + expired_count + 1);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }

        let inventory = PgInventoryRepository::new(self.pool.clone());
        let (reservation, event_id) = inventory.reserve_in_tx(&mut tx, input).await?;
        sqlx::query(
            "UPDATE kernel_outbox SET command_id = $1, idempotency_key = $2,
                    principal_type = $3, principal_id = $4, correlation_id = $5, causation_id = $6
             WHERE id = $7",
        )
        .bind(command.command_id)
        .bind(&command.idempotency_key)
        .bind(principal_kind_name(command))
        .bind(&command.principal.id)
        .bind(command.correlation_id)
        .bind(command.causation_id)
        .bind(event_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        let version_after: i32 = sqlx::query_scalar(
            "SELECT version FROM inventory_balances WHERE item_id = $1 AND location_id = $2",
        )
        .bind(item_id)
        .bind(location_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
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
            policy: Some(policy),
            economic_context: Some(stateset_core::EconomicReceiptContext::from_command(command)),
            audit_hash: None,
            started_at,
            completed_at: Utc::now(),
        };
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        Ok(receipt)
    }

    /// Preview or atomically confirm all or part of a reservation.
    pub async fn execute_confirm_inventory_reservation_async(
        &self,
        command: &CommandEnvelope<ConfirmInventoryReservation>,
    ) -> Result<ExecutionReceipt<InventoryReservation>> {
        self.execute_inventory_lifecycle_async(
            command,
            command.payload.reservation_id,
            CONFIRM_RESERVATION_COMMAND,
            InventoryLifecycleAction::Confirm(command.payload.quantity),
        )
        .await
    }

    /// Preview or atomically release a reservation.
    pub async fn execute_release_inventory_reservation_async(
        &self,
        command: &CommandEnvelope<ReleaseInventoryReservation>,
    ) -> Result<ExecutionReceipt<InventoryReservation>> {
        self.execute_inventory_lifecycle_async(
            command,
            command.payload.reservation_id,
            RELEASE_RESERVATION_COMMAND,
            InventoryLifecycleAction::Release,
        )
        .await
    }

    async fn execute_inventory_lifecycle_async<C: Serialize>(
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

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "inventory_reservation")
                .await?
        {
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }

        let row = sqlx::query_as::<_, ReservationRow>(
            "SELECT * FROM inventory_reservations WHERE id = $1 FOR UPDATE",
        )
        .bind(reservation_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        let Some(row) = row else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.reservation_not_found",
                "inventory reservation does not exist",
                RetryDisposition::Never,
                "inventory_reservation",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        };
        let reservation = PgInventoryRepository::row_to_reservation(row)?;
        let version_before: i32 = sqlx::query_scalar(
            "SELECT version FROM inventory_balances
             WHERE item_id = $1 AND location_id = $2 FOR UPDATE",
        )
        .bind(reservation.item_id)
        .bind(reservation.location_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        if command.expected_version.is_some_and(|expected| expected != version_before) {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "kernel.version_conflict",
                "inventory balance version does not match expected_version",
                RetryDisposition::AfterConflict,
                "inventory_reservation",
            );
            receipt.version_before = Some(version_before);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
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
                Some(policy),
                "commerce.reservation_not_confirmable",
                "released or cancelled reservations cannot be confirmed",
                RetryDisposition::Never,
                "inventory_reservation",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }
        if matches!(action, InventoryLifecycleAction::Confirm(Some(_)))
            && reservation.status == ReservationStatus::Confirmed
        {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.reservation_not_confirmable",
                "an already-confirmed reservation cannot be partially confirmed",
                RetryDisposition::Never,
                "inventory_reservation",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }
        // A confirmation moves the held units into allocated stock, so the
        // declared quantity must bind to what is confirmed. The repository
        // clamps an over-request to the reservation (`quantity >= reserved`
        // confirms in full), so the figure the domain acts on is the minimum
        // of the two — binding to the raw payload amount would let a
        // commitment declare 1000 for a movement of 10.
        if let InventoryLifecycleAction::Confirm(quantity) = action
            && let Some(rejection) = economic_quantity_guard(
                command.commitment.as_ref(),
                quantity
                    .map_or(reservation.quantity, |declared| declared.min(reservation.quantity)),
            )
        {
            let mut receipt = run.rejected_by(&rejection);
            receipt.aggregate_id = Some(reservation_id.to_string());
            receipt.version_before = Some(version_before);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }

        let changes_balance = reservation_changes_balance(
            reservation.status,
            matches!(action, InventoryLifecycleAction::Release),
            reservation.expires_at.is_some_and(|expiry| expiry < started_at),
        );
        if command.mode == ExecutionMode::Preview {
            let mut receipt = preview_receipt(command, policy, "inventory_reservation");
            receipt.result = Some(reservation);
            receipt.version_before = Some(version_before);
            receipt.version_after = Some(version_before + i32::from(changes_balance));
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
            return Ok(receipt);
        }

        let inventory = PgInventoryRepository::new(self.pool.clone());
        match action {
            InventoryLifecycleAction::Confirm(Some(quantity)) => {
                inventory
                    .confirm_reservation_quantity_in_tx_with_now(
                        &mut tx,
                        reservation_id,
                        quantity,
                        started_at,
                    )
                    .await?;
            }
            InventoryLifecycleAction::Confirm(None) => {
                inventory
                    .confirm_reservation_in_tx_with_now(&mut tx, reservation_id, started_at)
                    .await?;
            }
            InventoryLifecycleAction::Release => {
                inventory.release_reservation_in_tx(&mut tx, reservation_id).await?;
            }
        }

        let event_types: Vec<&str> = match action {
            InventoryLifecycleAction::Confirm(_) => {
                vec!["inventory.reservation_confirmed.v1", "inventory.reservation_expired.v1"]
            }
            InventoryLifecycleAction::Release => {
                vec!["inventory.reservation_released.v1", "inventory.reservation_expired.v1"]
            }
        };
        let event: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, aggregate_id FROM kernel_outbox
             WHERE created_at >= $1 AND event_type = ANY($2)
               AND (aggregate_id = $3 OR payload->>'source_reservation_id' = $3)
             ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .bind(started_at)
        .bind(&event_types)
        .bind(reservation_id.to_string())
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        if let Some((event_id, _)) = &event {
            sqlx::query(
                "UPDATE kernel_outbox SET command_id = $1, idempotency_key = $2,
                        principal_type = $3, principal_id = $4, correlation_id = $5, causation_id = $6
                 WHERE id = $7",
            )
            .bind(command.command_id)
            .bind(&command.idempotency_key)
            .bind(principal_kind_name(command))
            .bind(&command.principal.id)
            .bind(command.correlation_id)
            .bind(command.causation_id)
            .bind(event_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        }
        let result_id = event
            .as_ref()
            .and_then(|(_, aggregate_id)| Uuid::parse_str(aggregate_id).ok())
            .unwrap_or(reservation_id);
        let result_row = sqlx::query_as::<_, ReservationRow>(
            "SELECT * FROM inventory_reservations WHERE id = $1",
        )
        .bind(result_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        let result = PgInventoryRepository::row_to_reservation(result_row)?;
        let version_after: i32 = sqlx::query_scalar(
            "SELECT version FROM inventory_balances WHERE item_id = $1 AND location_id = $2",
        )
        .bind(reservation.item_id)
        .bind(reservation.location_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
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
            event_ids: event.as_ref().map(|(id, _)| *id).into_iter().collect(),
            policy: Some(policy),
            economic_context: Some(stateset_core::EconomicReceiptContext::from_command(command)),
            audit_hash: None,
            started_at,
            completed_at: Utc::now(),
        };
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
        Ok(receipt)
    }

    /// Preview or atomically apply an order state-machine transition.
    ///
    /// Cancellations honour the same money rule as
    /// `OrderRepository::update`: captured money must be refunded (or
    /// `void_payments` set to void in-flight payments) before the order can
    /// be cancelled, and every inventory hold is released atomically.
    pub async fn execute_transition_order_async(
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
        let order_uuid = command.payload.order_id.into_uuid();
        let order_id = order_uuid.to_string();

        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "order").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }

        let row = sqlx::query_as::<_, OrderRow>("SELECT * FROM orders WHERE id = $1 FOR UPDATE")
            .bind(order_uuid)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(pg_err)?;
        let snapshot = match row {
            Some(row) => {
                let order = load_pg_order(tx.as_mut(), order_uuid, row).await?;
                let open_captures = if command.payload.status == OrderStatus::Cancelled {
                    open_captures_for_order_pg(tx.as_mut(), order_uuid).await?
                } else {
                    Vec::new()
                };
                Some(OrderTransitionSnapshot { order, open_captures })
            }
            None => None,
        };
        let effects = match plan_order_transition(command, snapshot.as_ref()) {
            PlanOutcome::Reject { rejection, version_before, aggregate_id } => {
                let mut receipt = run.rejected_by(&rejection);
                receipt.version_before = version_before;
                receipt.aggregate_id = aggregate_id;
                append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                tx.commit().await.map_err(pg_err)?;
                return Ok(receipt);
            }
            PlanOutcome::Proceed(effects) => effects,
        };
        let Some(OrderTransitionSnapshot { order, .. }) = snapshot else {
            return Err(CommerceError::Internal(
                "order transition planned without a loaded order".into(),
            ));
        };
        let version_before = effects.version_before;
        if run.is_preview() {
            let mut receipt = run.previewed();
            receipt.aggregate_id = Some(order_id.clone());
            receipt.result = Some(order);
            receipt.version_before = Some(version_before);
            receipt.version_after = Some(version_before + 1);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }

        // Void first: the voids change the payment ledger the order's money
        // status is derived from, and the derived value belongs in the same
        // UPDATE (one version bump). A command never declares a payment status
        // (`transition_order_guard` refuses one). Mirrors the SQLite executor.
        let mut voided_payment_ids = Vec::new();
        if effects.void_in_flight_payments {
            voided_payment_ids =
                void_in_flight_payments_for_order_pg(tx.as_mut(), order_uuid, started_at).await?;
        }
        let next_payment_status = if voided_payment_ids.is_empty() {
            effects.next_payment_status
        } else {
            derive_order_payment_status_pg(
                tx.as_mut(),
                order_uuid,
                order.total_amount,
                effects.next_payment_status,
            )
            .await?
        };
        let next_fulfillment_status = FulfillmentStatus::for_order_status(effects.next_status)
            .unwrap_or(order.fulfillment_status);
        let updated = sqlx::query("UPDATE orders SET status = $1, payment_status = $2, fulfillment_status = $3, updated_at = $4, version = version + 1 WHERE id = $5 AND version = $6")
            .bind(effects.next_status.to_string()).bind(next_payment_status.to_string())
            .bind(next_fulfillment_status.to_string()).bind(started_at)
            .bind(order_uuid).bind(version_before)
            .execute(tx.as_mut()).await.map_err(pg_err)?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::VersionConflict {
                entity: "order".into(),
                id: order_id,
                expected_version: version_before,
            });
        }
        let mut related_event_ids = Vec::new();
        if effects.release_holds {
            let inventory = PgInventoryRepository::new(self.pool.clone());
            let reservations = inventory
                .list_reservation_ids_by_reference_in_tx(&mut tx, "order", &order_id)
                .await?;
            for reservation_id in reservations {
                inventory.release_reservation_in_tx(&mut tx, reservation_id).await?;
                let event_id: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM kernel_outbox
                     WHERE event_type = 'inventory.reservation_released.v1'
                       AND aggregate_id = $1 AND created_at >= $2
                     ORDER BY created_at DESC, id DESC LIMIT 1",
                )
                .bind(reservation_id.to_string())
                .bind(started_at)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(pg_err)?;
                if let Some(event_id) = event_id {
                    sqlx::query(
                        "UPDATE kernel_outbox SET command_id = $1, idempotency_key = $2,
                                principal_type = $3, principal_id = $4, correlation_id = $5, causation_id = $6
                         WHERE id = $7",
                    )
                    .bind(command.command_id)
                    .bind(&command.idempotency_key)
                    .bind(principal_kind_name(command))
                    .bind(&command.principal.id)
                    .bind(command.correlation_id)
                    .bind(command.causation_id)
                    .bind(event_id)
                    .execute(tx.as_mut())
                    .await
                    .map_err(pg_err)?;
                    related_event_ids.push(event_id);
                }
            }
            PgBackorderRepository::new(self.pool.clone())
                .cancel_backorders_for_order_in_tx(&mut tx, order_uuid)
                .await?;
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
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        related_event_ids.push(event.id);
        let result_row = sqlx::query_as::<_, OrderRow>("SELECT * FROM orders WHERE id = $1")
            .bind(order_uuid)
            .fetch_one(tx.as_mut())
            .await
            .map_err(pg_err)?;
        let result = load_pg_order(tx.as_mut(), order_uuid, result_row).await?;
        let version_after = result.version;
        let mut receipt = run.succeeded(
            result,
            Some(order_id),
            Some(version_before),
            Some(version_after),
            related_event_ids,
        );
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically ship all or selected order-line quantities.
    ///
    /// A reservation that expires while it is being confirmed rolls the
    /// shipment back to its savepoint and seals a
    /// `commerce.reservation_expired` rejection instead of failing the call.
    pub async fn execute_ship_order_async(
        &self,
        command: &CommandEnvelope<ShipOrderCommand>,
    ) -> Result<ExecutionReceipt<Order>> {
        self.execute_ship_order_inventory_async(command, false).await
    }

    /// Atomically ship all or selected units of a paid order and consume its reserved stock.
    pub async fn execute_ship_reserved_order_async(
        &self,
        command: &CommandEnvelope<ShipOrderCommand>,
    ) -> Result<ExecutionReceipt<Order>> {
        self.execute_ship_order_inventory_async(command, true).await
    }

    async fn execute_ship_order_inventory_async(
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
        let order_uuid = command.payload.order_id.into_uuid();
        let order_id = order_uuid.to_string();

        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "order").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let lines = command.payload.lines.as_deref().unwrap_or_default();
        let mode = if lines.is_empty() { ShipMode::All } else { ShipMode::Lines(lines) };
        let row = sqlx::query_as::<_, OrderRow>("SELECT * FROM orders WHERE id = $1 FOR UPDATE")
            .bind(order_uuid)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(pg_err)?;
        let snapshot = match row {
            Some(row) => {
                let order = load_pg_order(tx.as_mut(), order_uuid, row).await?;
                let shipment = PgOrderRepository::plan_shipment_in_tx(&mut tx, order_uuid, mode)
                    .await
                    .map_err(|error| error.to_string());
                let expired: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM inventory_reservations WHERE reference_type = 'order' AND reference_id = $1
                       AND status IN ('pending', 'confirmed', 'allocated') AND expires_at IS NOT NULL AND expires_at < $2 LIMIT 1")
                    .bind(&order_id).bind(started_at).fetch_optional(tx.as_mut()).await
                    .map_err(pg_err)?;
                Some(ShipOrderSnapshot { order, shipment, expired_reservation: expired.is_some() })
            }
            None => None,
        };
        let effects = match plan_ship_order(command, snapshot.as_ref()) {
            PlanOutcome::Reject { rejection, version_before, aggregate_id } => {
                let mut receipt = run.rejected_by(&rejection);
                receipt.version_before = version_before;
                receipt.aggregate_id = aggregate_id;
                append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                tx.commit().await.map_err(pg_err)?;
                return Ok(receipt);
            }
            PlanOutcome::Proceed(effects) => effects,
        };
        let Some(ShipOrderSnapshot { order, .. }) = snapshot else {
            return Err(CommerceError::Internal("shipment planned without a loaded order".into()));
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
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let stock = if consume_stock {
            let mut tracked = Vec::new();
            for item in &order.items {
                let exists: bool =
                    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM inventory_items WHERE sku=$1)")
                        .bind(&item.sku)
                        .fetch_one(tx.as_mut())
                        .await
                        .map_err(pg_err)?;
                if exists {
                    tracked.push(item.sku.clone());
                }
            }
            type ReservationStockRow = (
                Uuid,
                String,
                rust_decimal::Decimal,
                i64,
                i32,
                rust_decimal::Decimal,
                rust_decimal::Decimal,
                Option<chrono::DateTime<chrono::Utc>>,
                rust_decimal::Decimal,
                Option<String>,
            );
            let rows: Vec<ReservationStockRow> = sqlx::query_as(
                "SELECT r.id, i.sku, r.quantity, r.item_id, r.location_id,
                        b.quantity_on_hand, b.quantity_allocated, r.expires_at, b.quantity_available, r.order_item_id::text
                 FROM inventory_reservations r JOIN inventory_items i ON i.id=r.item_id
                 JOIN inventory_balances b ON b.item_id=r.item_id AND b.location_id=r.location_id
                 WHERE r.reference_type='order' AND r.reference_id=$1
                   AND r.status IN ('pending','confirmed','allocated')
                 ORDER BY r.item_id, r.location_id, r.id FOR UPDATE OF r",
            )
            .bind(&order_id)
            .fetch_all(tx.as_mut())
            .await
            .map_err(pg_err)?;
            let mut rows: Vec<ReservedShipmentStock> = rows
                .into_iter()
                .map(
                    |(
                        id,
                        sku,
                        quantity,
                        item_id,
                        location_id,
                        on_hand,
                        allocated,
                        expires_at,
                        available,
                        order_item_id,
                    )| {
                        ReservedShipmentStock {
                            id,
                            order_item_id,
                            sku,
                            quantity,
                            item_id,
                            location_id,
                            on_hand,
                            allocated,
                            expires_at,
                            available,
                        }
                    },
                )
                .collect();
            // Acquire every reservation before any balance. Locking both
            // sides of the join interleaves r1, balance, r2: a release/expiry
            // holding r2 and waiting for that balance would then deadlock.
            // The join's balance values were read without locks, so reload
            // them after locking, once per (item, location) in the row order.
            let mut locked_balances = std::collections::BTreeMap::new();
            for row in &mut rows {
                let key = (row.item_id, row.location_id);
                let balance = if let Some(balance) = locked_balances.get(&key) {
                    *balance
                } else {
                    let balance: (
                        rust_decimal::Decimal,
                        rust_decimal::Decimal,
                        rust_decimal::Decimal,
                    ) = sqlx::query_as(
                        "SELECT quantity_on_hand, quantity_allocated, quantity_available
                         FROM inventory_balances WHERE item_id = $1 AND location_id = $2
                         FOR UPDATE",
                    )
                    .bind(row.item_id)
                    .bind(row.location_id)
                    .fetch_one(tx.as_mut())
                    .await
                    .map_err(pg_err)?;
                    locked_balances.insert(key, balance);
                    balance
                };
                (row.on_hand, row.allocated, row.available) = balance;
            }
            let previous = if order.items.iter().any(|item| item.shipped_quantity > 0) {
                let raw: Option<serde_json::Value> = sqlx::query_scalar(
                    "SELECT receipt->'result' FROM kernel_receipts
                     WHERE command_type='orders.ship_reserved' AND status='succeeded'
                       AND receipt->'result'->>'id'=$1
                     ORDER BY (receipt->>'version_after')::integer DESC LIMIT 1",
                )
                .bind(&order_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(pg_err)?;
                raw.map(serde_json::from_value::<Order>)
                    .transpose()
                    .map_err(|error| CommerceError::DatabaseError(error.to_string()))?
            } else {
                None
            };
            let deltas: Vec<_> = effects
                .deltas
                .iter()
                .map(|delta| (delta.item_id.to_string(), delta.delta))
                .collect();
            match plan_reserved_stock(&order, &tracked, &rows, &deltas, previous.as_ref()) {
                Ok(stock) => stock,
                Err(rejection) => {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.aggregate_id = Some(order_id.clone());
                    receipt.version_before = Some(version_before);
                    append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                    tx.commit().await.map_err(pg_err)?;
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
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }

        let inventory = PgInventoryRepository::new(self.pool.clone());
        let reservation_ids =
            inventory.list_reservation_ids_by_reference_in_tx(&mut tx, "order", &order_id).await?;
        sqlx::query("SAVEPOINT kernel_ship").execute(tx.as_mut()).await.map_err(pg_err)?;
        let mut expired_during_shipment = false;
        let mut stock_event_ids = Vec::new();
        if consume_stock {
            for row in &stock {
                let event_id = PgInventoryRepository::fulfil_reservation_in_tx(
                    &mut tx,
                    row.id,
                    row.quantity,
                    "governed reserved order shipment",
                    started_at,
                )
                .await?;
                stock_event_ids.push(event_id);
            }
        } else if lines.is_empty() {
            for reservation_id in &reservation_ids {
                if inventory
                    .confirm_reservation_in_tx_with_now(&mut tx, *reservation_id, started_at)
                    .await?
                    == ReservationConfirmOutcome::Expired
                {
                    expired_during_shipment = true;
                    break;
                }
            }
        } else {
            'deltas: for delta in effects.deltas.iter().filter(|d| d.delta > 0) {
                let mut remaining = rust_decimal::Decimal::from(delta.delta);
                let open = inventory
                    .list_open_reservations_for_sku_in_tx(&mut tx, "order", &order_id, &delta.sku)
                    .await?;
                for (reservation_id, reserved) in open {
                    if remaining <= rust_decimal::Decimal::ZERO {
                        continue 'deltas;
                    }
                    let take = remaining.min(reserved);
                    if inventory
                        .confirm_reservation_quantity_in_tx_with_now(
                            &mut tx,
                            reservation_id,
                            take,
                            started_at,
                        )
                        .await?
                        == ReservationConfirmOutcome::Expired
                    {
                        expired_during_shipment = true;
                        break 'deltas;
                    }
                    remaining -= take;
                }
            }
        }
        if expired_during_shipment {
            sqlx::query("ROLLBACK TO SAVEPOINT kernel_ship")
                .execute(tx.as_mut())
                .await
                .map_err(pg_err)?;
            sqlx::query("RELEASE SAVEPOINT kernel_ship")
                .execute(tx.as_mut())
                .await
                .map_err(pg_err)?;
            let mut receipt = run.rejected_by(&reservation_expired_during_shipment());
            receipt.aggregate_id = Some(order_id.clone());
            receipt.version_before = Some(version_before);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        sqlx::query("RELEASE SAVEPOINT kernel_ship").execute(tx.as_mut()).await.map_err(pg_err)?;
        for delta in effects.deltas.iter().filter(|d| d.delta > 0) {
            sqlx::query(
                "UPDATE order_items SET shipped_quantity = shipped_quantity + $1 WHERE id = $2",
            )
            .bind(delta.delta)
            .bind(delta.item_id)
            .execute(tx.as_mut())
            .await
            .map_err(pg_err)?;
        }
        let next_fulfillment_status = FulfillmentStatus::for_order_status(effects.resolved_status)
            .unwrap_or(order.fulfillment_status);
        let updated = sqlx::query("UPDATE orders SET status = $1, fulfillment_status = $2, tracking_number = COALESCE($3, tracking_number), updated_at = $4, version = version + 1 WHERE id = $5 AND version = $6")
            .bind(effects.resolved_status.to_string()).bind(next_fulfillment_status.to_string())
            .bind(&command.payload.tracking_number).bind(started_at)
            .bind(order_uuid).bind(version_before).execute(tx.as_mut()).await
            .map_err(pg_err)?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::VersionConflict {
                entity: "order".into(),
                id: order_id,
                expected_version: version_before,
            });
        }
        let mut event_ids = stock_event_ids;
        // Only legacy confirmation discovers events by time. Consumption links
        // the exact newly inserted IDs, even after waiting behind another ship.
        if !consume_stock {
            for reservation_id in reservation_ids {
                let ids: Vec<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM kernel_outbox WHERE created_at >= $1
                       AND event_type = 'inventory.reservation_confirmed.v1'
                       AND (aggregate_id = $2 OR payload->>'source_reservation_id' = $2) ORDER BY created_at, id")
                    .bind(started_at).bind(reservation_id.to_string()).fetch_all(tx.as_mut()).await
                    .map_err(pg_err)?;
                for event_id in ids {
                    if !event_ids.contains(&event_id) {
                        event_ids.push(event_id);
                    }
                }
            }
        }
        for event_id in &event_ids {
            sqlx::query("UPDATE kernel_outbox SET command_id = $1, idempotency_key = $2, principal_type = $3, principal_id = $4, correlation_id = $5, causation_id = $6 WHERE id = $7")
                .bind(command.command_id).bind(&command.idempotency_key).bind(principal_kind_name(command)).bind(&command.principal.id)
                .bind(command.correlation_id).bind(command.causation_id).bind(event_id).execute(tx.as_mut()).await
                .map_err(pg_err)?;
        }
        // Same rule as `OrderRepository::ship`: a full shipment carries the
        // order's open shipment records to `shipped`, and their facts carry
        // this command's context like the reservation facts above.
        if effects.resolved_status == OrderStatus::Shipped
            && effects.status_before != OrderStatus::Shipped
        {
            let tracking =
                command.payload.tracking_number.as_deref().or(order.tracking_number.as_deref());
            let shipment_events = super::super::shipments::ship_open_shipments_for_order_in_tx(
                tx.as_mut(),
                order_uuid,
                tracking,
                started_at,
            )
            .await?;
            for event_id in shipment_events {
                sqlx::query("UPDATE kernel_outbox SET command_id = $1, idempotency_key = $2, principal_type = $3, principal_id = $4, correlation_id = $5, causation_id = $6 WHERE id = $7")
                    .bind(command.command_id).bind(&command.idempotency_key).bind(principal_kind_name(command)).bind(&command.principal.id)
                    .bind(command.correlation_id).bind(command.causation_id).bind(event_id).execute(tx.as_mut()).await
                    .map_err(pg_err)?;
                event_ids.push(event_id);
            }
        }
        let event = run.event(
            "orders.updated.v1",
            "order",
            order_id.clone(),
            serde_json::json!({"order_id": order_id, "status_before": effects.status_before.to_string(),
                "status_after": effects.resolved_status.to_string(), "payment_status_before": order.payment_status.to_string(),
                "payment_status_after": order.payment_status.to_string(), "fulfillment_status_after": next_fulfillment_status.to_string(),
                "version_before": version_before, "version_after": version_before + 1, "total_amount": order.total_amount.to_string()}),
        );
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        event_ids.push(event.id);
        let result_row = sqlx::query_as::<_, OrderRow>("SELECT * FROM orders WHERE id = $1")
            .bind(order_uuid)
            .fetch_one(tx.as_mut())
            .await
            .map_err(pg_err)?;
        let result = load_pg_order(tx.as_mut(), order_uuid, result_row).await?;
        let version_after = result.version;
        let mut receipt = run.succeeded(
            result,
            Some(order_id),
            Some(version_before),
            Some(version_after),
            event_ids,
        );
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically apply a return state-machine transition.
    pub async fn execute_transition_return_async(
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
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "return").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let row = sqlx::query_as::<_, ReturnRow>("SELECT * FROM returns WHERE id = $1 FOR UPDATE")
            .bind(command.payload.return_id.into_uuid())
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let Some(row) = row else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.return_not_found",
                "return does not exist",
                RetryDisposition::Never,
                "return",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        };
        let items = sqlx::query_as::<_, ReturnItemRow>(
            "SELECT * FROM return_items WHERE return_id = $1 ORDER BY id",
        )
        .bind(command.payload.return_id.into_uuid())
        .fetch_all(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?
        .into_iter()
        .map(PgReturnRepository::row_to_item)
        .collect::<Result<Vec<_>>>()?;
        let returned = PgReturnRepository::row_to_return(row, items)?;
        let version_before = returned.version;
        if command.expected_version.is_some_and(|v| v != version_before) {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "kernel.version_conflict",
                "return version does not match expected_version",
                RetryDisposition::AfterConflict,
                "return",
            );
            receipt.version_before = Some(version_before);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if returned.status.is_terminal() {
            let message = format!(
                "return {} is {}; terminal returns are immutable",
                returned.id, returned.status
            );
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.invalid_return_status_transition",
                &message,
                RetryDisposition::Never,
                "return",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if !returned.status.can_transition_to(command.payload.status) {
            let message = format!(
                "return cannot transition from {} to {}",
                returned.status, command.payload.status
            );
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.invalid_return_status_transition",
                &message,
                RetryDisposition::Never,
                "return",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if let Err(err) = returned.check_transition(command.payload.status, false) {
            let error_code = if command.payload.status == stateset_core::ReturnStatus::Completed {
                "commerce.return_disposition_required"
            } else {
                "commerce.return_already_dispositioned"
            };
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                error_code,
                &err.to_string(),
                RetryDisposition::Never,
                "return",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if command.mode == ExecutionMode::Preview {
            let mut receipt = preview_receipt(command, policy, "return");
            receipt.result = Some(returned);
            receipt.version_before = Some(version_before);
            receipt.version_after = Some(version_before + 1);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let (result, payload) = super::super::returns::apply_update_inner_pg(
            tx.as_mut(),
            command.payload.return_id.into_uuid(),
            &stateset_core::UpdateReturn {
                status: Some(command.payload.status),
                ..Default::default()
            },
            started_at,
        )
        .await?;
        let mut event = KernelOutboxEvent::domain(
            "returns.updated.v1",
            "return",
            command.payload.return_id.to_string(),
            payload,
            Some(command.idempotency_key.clone()),
        );
        attach_command_context(&mut event, command);
        append_kernel_event_tx(tx.as_mut(), &event).await?;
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
            aggregate_type: Some("return".into()),
            aggregate_id: Some(result.id.to_string()),
            version_before: Some(version_before),
            version_after: Some(result.version),
            event_ids: vec![event.id],
            policy: Some(policy),
            economic_context: Some(stateset_core::EconomicReceiptContext::from_command(command)),
            audit_hash: None,
            started_at,
            completed_at: Utc::now(),
        };
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(receipt)
    }
}
