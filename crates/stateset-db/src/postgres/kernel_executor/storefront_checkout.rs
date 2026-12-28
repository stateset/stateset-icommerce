//! Governed subscription charge, checkout commit, ledger post, x402 settlement, and storefront operations.
use super::*;

impl PgKernelExecutor {
    /// Preview or atomically begin collecting a subscription billing cycle.
    pub async fn execute_charge_subscription_async(
        &self,
        command: &CommandEnvelope<ChargeSubscription>,
    ) -> Result<ExecutionReceipt<SubscriptionCharge>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(CHARGE_SUBSCRIPTION_COMMAND, BILLING_CYCLE_UNVERSIONED),
            "billing_cycle",
        )?
        .then_guard(|_| charge_subscription_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;

        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "billing_cycle").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let row = sqlx::query_as::<_, BillingCycleRow>(
            "SELECT id, subscription_id, cycle_number, status, period_start, period_end, billed_at,
                    subtotal, discount, tax, total, currency, payment_id, order_id, invoice_id,
                    failure_reason, retry_count, next_retry_at, created_at, updated_at
             FROM billing_cycles WHERE id = $1 FOR UPDATE",
        )
        .bind(command.payload.billing_cycle_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let Some(row) = row else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.subscription.billing_cycle_not_found",
                "billing cycle does not exist",
                RetryDisposition::Never,
                "billing_cycle",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        };
        let cycle = PgSubscriptionRepository::row_to_billing_cycle(row)?;
        let (subscription_status_raw, customer_id): (String, Uuid) =
            sqlx::query_as("SELECT status, customer_id FROM subscriptions WHERE id = $1")
                .bind(cycle.subscription_id.into_uuid())
                .fetch_one(tx.as_mut())
                .await
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let subscription_status: SubscriptionStatus =
            subscription_status_raw.parse().map_err(|error| {
                CommerceError::DatabaseError(format!("invalid subscription status: {error}"))
            })?;
        let status_allowed =
            matches!(cycle.status, BillingCycleStatus::Scheduled | BillingCycleStatus::Failed);
        let subscription_allowed =
            matches!(subscription_status, SubscriptionStatus::Active | SubscriptionStatus::PastDue);
        let retry_due = cycle.next_retry_at.is_none_or(|next_retry_at| next_retry_at <= started_at);
        if !status_allowed || !subscription_allowed || !retry_due {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.subscription.billing_cycle_not_chargeable",
                &format!(
                    "billing cycle in {} for {} subscription is not chargeable now",
                    cycle.status, subscription_status
                ),
                RetryDisposition::Never,
                "billing_cycle",
            );
            receipt.aggregate_id = Some(cycle.id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if cycle.total <= rust_decimal::Decimal::ZERO {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.subscription.non_positive_charge",
                "billing cycle total must be positive before collection",
                RetryDisposition::Never,
                "billing_cycle",
            );
            receipt.aggregate_id = Some(cycle.id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if let Some(rejection) =
            economic_money_guard(command.commitment.as_ref(), cycle.total, cycle.currency)
        {
            let mut receipt = run.rejected_by(&rejection);
            receipt.aggregate_id = Some(cycle.id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let counterparty = format!("customer:{customer_id}");
        if let Some(rejection) =
            economic_counterparty_guard(command.commitment.as_ref(), Some(&counterparty))
        {
            let mut receipt = run.rejected_by(&rejection);
            receipt.aggregate_id = Some(cycle.id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let payment_input = CreatePayment {
            customer_id: Some(customer_id.into()),
            payment_method: command.payload.payment_method,
            amount: cycle.total,
            currency: Some(cycle.currency),
            idempotency_key: Some(command.idempotency_key.clone()),
            processor: command.payload.processor.clone(),
            description: Some(format!(
                "Subscription {} billing cycle {}",
                cycle.subscription_id, cycle.cycle_number
            )),
            metadata: Some(
                serde_json::json!({
                    "subscription_id": cycle.subscription_id.to_string(),
                    "billing_cycle_id": cycle.id.to_string(),
                })
                .to_string(),
            ),
            ..Default::default()
        };
        if let Err(error) = payment_input.validate() {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                error.invariant_code().unwrap_or("commerce.subscription.charge_validation_failed"),
                &error.to_string(),
                RetryDisposition::Never,
                "billing_cycle",
            );
            receipt.aggregate_id = Some(cycle.id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if let Some(rejection) =
            enforce_budget_pg(tx.as_mut(), command, cycle.total, cycle.currency, !run.is_preview())
                .await?
        {
            let mut receipt = run.rejected_by(&rejection);
            receipt.aggregate_id = Some(cycle.id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        if command.mode == ExecutionMode::Preview {
            let mut receipt = preview_receipt(command, policy, "billing_cycle");
            receipt.aggregate_id = Some(cycle.id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }

        let payment_id = Uuid::new_v4();
        let payment_number = stateset_core::generate_payment_number();
        sqlx::query(
            "INSERT INTO payments (id, payment_number, order_id, invoice_id, customer_id, status,
             payment_method, amount, currency, amount_refunded, external_id, idempotency_key,
             processor, card_brand, card_last4, card_exp_month, card_exp_year, billing_email,
             billing_name, billing_address, description, metadata, created_at, updated_at)
             VALUES ($1, $2, NULL, NULL, $3, 'pending', $4, $5, $6, 0, NULL, $7, $8, NULL,
                     NULL, NULL, NULL, NULL, NULL, NULL, $9, $10, $11, $11)",
        )
        .bind(payment_id)
        .bind(&payment_number)
        .bind(customer_id)
        .bind(command.payload.payment_method.to_string())
        .bind(cycle.total)
        .bind(cycle.currency)
        .bind(&command.idempotency_key)
        .bind(&command.payload.processor)
        .bind(&payment_input.description)
        .bind(&payment_input.metadata)
        .bind(started_at)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let updated = sqlx::query(
            "UPDATE billing_cycles SET status = 'processing', payment_id = $1,
             failure_reason = NULL, updated_at = $2
             WHERE id = $3 AND status IN ('scheduled', 'failed')",
        )
        .bind(payment_id)
        .bind(started_at)
        .bind(cycle.id)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict("billing cycle was modified concurrently".into()));
        }
        let payment_row = sqlx::query_as::<_, PaymentRow>(
            "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
                    amount, currency, amount_refunded, external_id, idempotency_key, processor,
                    card_brand, card_last4, card_exp_month, card_exp_year, billing_email, billing_name,
                    billing_address, description, failure_reason, failure_code, metadata, paid_at,
                    version, created_at, updated_at FROM payments WHERE id = $1",
        )
        .bind(payment_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let payment = PgPaymentRepository::row_to_payment(payment_row)?;
        let cycle_row = sqlx::query_as::<_, BillingCycleRow>(
            "SELECT id, subscription_id, cycle_number, status, period_start, period_end, billed_at,
                    subtotal, discount, tax, total, currency, payment_id, order_id, invoice_id,
                    failure_reason, retry_count, next_retry_at, created_at, updated_at
             FROM billing_cycles WHERE id = $1",
        )
        .bind(cycle.id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let result = SubscriptionCharge {
            billing_cycle: PgSubscriptionRepository::row_to_billing_cycle(cycle_row)?,
            payment,
        };
        let mut event = KernelOutboxEvent::domain(
            "subscriptions.charge_requested.v1",
            "billing_cycle",
            cycle.id.to_string(),
            serde_json::json!({"billing_cycle_id": cycle.id.to_string(),
                "subscription_id": cycle.subscription_id.to_string(), "payment_id": payment_id.to_string(),
                "amount": cycle.total.to_string(), "currency": cycle.currency.as_str(),
                "payment_method": command.payload.payment_method.to_string(),
                "processor": command.payload.processor, "status": "processing"}),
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
            result: Some(result),
            error_code: None,
            error_message: None,
            retry: RetryDisposition::SameKey,
            aggregate_type: Some("billing_cycle".into()),
            aggregate_id: Some(cycle.id.to_string()),
            version_before: None,
            version_after: None,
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

    /// Preview or atomically commit a checkout-ready cart to an order.
    pub async fn execute_commit_checkout_async(
        &self,
        command: &CommandEnvelope<CommitCheckout>,
    ) -> Result<ExecutionReceipt<CheckoutResult>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(COMMIT_CHECKOUT_COMMAND, CART_UNVERSIONED),
            "checkout",
        )?
        .then_guard(|_| commit_checkout_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;

        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "checkout").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }

        if command.mode == ExecutionMode::Preview {
            let cart_repo = PgCartRepository::new(self.pool.clone());
            let (amount, currency) = match cart_repo
                .checkout_money_with_policy_in_tx(
                    &mut tx,
                    command.payload.cart_id.into_uuid(),
                    command.payload.stock_policy.unwrap_or_default(),
                    command.payload.expected_cart_fingerprint.as_deref(),
                )
                .await
            {
                Ok(money) => money,
                Err(error) => {
                    if matches!(error, CommerceError::DatabaseError(_)) {
                        return Err(error);
                    }
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        checkout_error_code(&error),
                        &error.to_string(),
                        RetryDisposition::Never,
                        "checkout",
                    );
                    receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                    append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                    tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
                    return Ok(receipt);
                }
            };
            // The SUM is the observation, so only pay for it when a quantity
            // was actually declared: without one the guard returns `None`
            // regardless.
            if declares_quantity(command.commitment.as_ref())
                && let Some(rejection) = economic_quantity_guard(
                    command.commitment.as_ref(),
                    cart_units_pg(tx.as_mut(), command.payload.cart_id.into_uuid()).await?,
                )
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                tx.commit().await.map_err(pg_err)?;
                return Ok(receipt);
            }
            if let Some(rejection) =
                economic_money_guard(command.commitment.as_ref(), amount, currency)
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                tx.commit().await.map_err(pg_err)?;
                return Ok(receipt);
            }
            if let Some(rejection) =
                enforce_budget_pg(tx.as_mut(), command, amount, currency, false).await?
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                tx.commit().await.map_err(pg_err)?;
                return Ok(receipt);
            }
            let mut receipt = preview_receipt(command, policy, "checkout");
            receipt.aggregate_id = Some(command.payload.cart_id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }

        let cart_repo = PgCartRepository::new(self.pool.clone());
        if let Err(error) = cart_repo
            .checkout_money_with_policy_in_tx(
                &mut tx,
                command.payload.cart_id.into_uuid(),
                command.payload.stock_policy.unwrap_or_default(),
                command.payload.expected_cart_fingerprint.as_deref(),
            )
            .await
        {
            if matches!(error, CommerceError::DatabaseError(_)) {
                return Err(error);
            }
            let mut receipt = rejected_receipt(
                command,
                Some(policy.clone()),
                checkout_error_code(&error),
                &error.to_string(),
                RetryDisposition::Never,
                "checkout",
            );
            receipt.aggregate_id = Some(command.payload.cart_id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        // Bind the declared units to the cart the order will be cut from,
        // before anything is applied. Preview refuses wherever apply does.
        if declares_quantity(command.commitment.as_ref())
            && let Some(rejection) = economic_quantity_guard(
                command.commitment.as_ref(),
                cart_units_pg(tx.as_mut(), command.payload.cart_id.into_uuid()).await?,
            )
        {
            let mut receipt = run.rejected_by(&rejection);
            receipt.aggregate_id = Some(command.payload.cart_id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }

        sqlx::query("SAVEPOINT kernel_checkout_apply")
            .execute(tx.as_mut())
            .await
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let attempted = cart_repo
            .complete_checkout_with_policy_in_tx(
                &mut tx,
                command.payload.cart_id.into_uuid(),
                false,
                false,
                command.payload.stock_policy.unwrap_or_default(),
            )
            .await;
        let checkout = match attempted {
            Ok(checkout) => checkout,
            Err(error) => {
                sqlx::query("ROLLBACK TO SAVEPOINT kernel_checkout_apply")
                    .execute(tx.as_mut())
                    .await
                    .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
                sqlx::query("RELEASE SAVEPOINT kernel_checkout_apply")
                    .execute(tx.as_mut())
                    .await
                    .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
                if matches!(error, CommerceError::DatabaseError(_)) {
                    return Err(error);
                }
                let code = checkout_error_code(&error);
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    code,
                    &error.to_string(),
                    RetryDisposition::Never,
                    "checkout",
                );
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
                return Ok(receipt);
            }
        };

        if let Some(rejection) = economic_money_guard(
            command.commitment.as_ref(),
            checkout.total_charged,
            checkout.currency,
        ) {
            sqlx::query("ROLLBACK TO SAVEPOINT kernel_checkout_apply")
                .execute(tx.as_mut())
                .await
                .map_err(pg_err)?;
            sqlx::query("RELEASE SAVEPOINT kernel_checkout_apply")
                .execute(tx.as_mut())
                .await
                .map_err(pg_err)?;
            let mut receipt = run.rejected_by(&rejection);
            receipt.aggregate_id = Some(command.payload.cart_id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        if let Some(rejection) =
            enforce_budget_pg(tx.as_mut(), command, checkout.total_charged, checkout.currency, true)
                .await?
        {
            sqlx::query("ROLLBACK TO SAVEPOINT kernel_checkout_apply")
                .execute(tx.as_mut())
                .await
                .map_err(pg_err)?;
            sqlx::query("RELEASE SAVEPOINT kernel_checkout_apply")
                .execute(tx.as_mut())
                .await
                .map_err(pg_err)?;
            let mut receipt = run.rejected_by(&rejection);
            receipt.aggregate_id = Some(command.payload.cart_id.to_string());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }

        sqlx::query("RELEASE SAVEPOINT kernel_checkout_apply")
            .execute(tx.as_mut())
            .await
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        let mut event = KernelOutboxEvent::domain(
            "checkout.committed.v1",
            "checkout",
            command.payload.cart_id.to_string(),
            serde_json::json!({"cart_id": checkout.cart_id.to_string(),
                "order_id": checkout.order_id.to_string(), "order_number": checkout.order_number,
                "total": checkout.total_charged.to_string(), "currency": checkout.currency.as_str(),
                "payment_status": "pending"}),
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
            result: Some(checkout.clone()),
            error_code: None,
            error_message: None,
            retry: RetryDisposition::SameKey,
            aggregate_type: Some("checkout".into()),
            aggregate_id: Some(command.payload.cart_id.to_string()),
            version_before: None,
            version_after: None,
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

    pub async fn execute_post_journal_entry_async(
        &self,
        command: &CommandEnvelope<PostJournalEntry>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(POST_LEDGER_COMMAND, JOURNAL_ENTRY_UNVERSIONED),
            "journal_entry",
        )?
        .then_guard(|_| post_journal_entry_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "journal_entry").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let source: Option<(Uuid,Option<String>,Option<Uuid>)> = sqlx::query_as("SELECT period_id,source_document_type,source_document_id FROM gl_journal_entries WHERE id = $1").bind(command.payload.journal_entry_id).fetch_optional(tx.as_mut()).await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        // Validate (and lock) the source before the period and the entry: every
        // posting path takes source, then period, then entry. The refusal is
        // reported after the entry checks, in the same order as SQLite.
        let mut source_error = None;
        if let Some((period_id, kind, source_id)) = source {
            source_error =
                super::super::ledger_source::validate(&mut tx, kind.as_deref(), source_id)
                    .await
                    .err();
            sqlx::query("SELECT id FROM gl_periods WHERE id = $1 FOR SHARE")
                .bind(period_id)
                .execute(tx.as_mut())
                .await
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        }
        let row = sqlx::query_as::<_, JournalEntryRow>(
            "SELECT * FROM gl_journal_entries WHERE id = $1 FOR UPDATE",
        )
        .bind(command.payload.journal_entry_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let Some(row) = row else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.ledger.entry_not_found",
                "journal entry does not exist",
                RetryDisposition::Never,
                "journal_entry",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        };
        let lines = sqlx::query_as::<_, JournalEntryLineRow>(
            "SELECT * FROM gl_journal_entry_lines WHERE journal_entry_id = $1 ORDER BY line_number",
        )
        .bind(command.payload.journal_entry_id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?
        .into_iter()
        .map(PgGeneralLedgerRepository::row_to_journal_entry_line)
        .collect();
        let mut entry = PgGeneralLedgerRepository::row_to_journal_entry(row)?;
        entry.lines = lines;
        let base = super::super::ledger_fx::base_currency(&mut tx).await?;
        if let Err(error) = entry
            .ensure_postable()
            .and_then(|_| crate::ledger_fx::validate_recorded_entry(&entry, base))
        {
            let code = error.invariant_code().unwrap_or("commerce.ledger.entry_not_postable");
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                code,
                &error.to_string(),
                RetryDisposition::Never,
                "journal_entry",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if let Some(error) = source_error {
            let mut receipt = rejected_receipt(
                command,
                Some(policy.clone()),
                "commerce.ledger.source_not_postable",
                &error.to_string(),
                RetryDisposition::Never,
                "journal_entry",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        // Same guard as `post_journal_entry_async`: the entry's period must be
        // open, or posting would mutate a closed/locked period's balances.
        let period_status: String =
            sqlx::query_scalar("SELECT status FROM gl_periods WHERE id = $1")
                .bind(entry.period_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if period_status != "open" {
            let mut receipt = rejected_receipt(
                command,
                Some(policy.clone()),
                "commerce.ledger.period_not_open",
                &format!("cannot post journal entry: its period is {period_status}, not open"),
                RetryDisposition::Never,
                "journal_entry",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if let Err(error) = PgGeneralLedgerRepository::validate_posting_accounts(
            &mut tx,
            entry.lines.iter().map(|line| line.account_id).collect(),
        )
        .await
        {
            let mut receipt = rejected_receipt(
                command,
                Some(policy.clone()),
                "commerce.ledger.account_not_postable",
                &error.to_string(),
                RetryDisposition::Never,
                "journal_entry",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if command.mode == ExecutionMode::Preview {
            entry.status = JournalEntryStatus::Posted;
            entry.posted_at = Some(started_at);
            entry.posted_by = Some(command.payload.posted_by.clone());
            entry.updated_at = started_at;
            let mut receipt = preview_receipt(command, policy, "journal_entry");
            receipt.result = Some(entry);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let updated = sqlx::query("UPDATE gl_journal_entries SET status = 'posted', posted_at = $1, posted_by = $2 WHERE id = $3 AND status = 'draft'")
            .bind(started_at).bind(&command.payload.posted_by).bind(command.payload.journal_entry_id)
            .execute(tx.as_mut()).await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict("Journal entry was modified concurrently".into()));
        }
        let ledger = PgGeneralLedgerRepository::new(self.pool.clone());
        for line in &entry.lines {
            ledger
                .update_account_balance_tx(
                    &mut tx,
                    line.account_id,
                    line.debit_amount,
                    line.credit_amount,
                )
                .await?;
        }
        super::super::ledger_source::link(
            &mut tx,
            entry.source_document_type.as_deref(),
            entry.source_document_id,
            entry.id,
        )
        .await?;
        let mut event = KernelOutboxEvent::domain(
            "ledger.journal_entry_posted.v1",
            "journal_entry",
            command.payload.journal_entry_id.to_string(),
            serde_json::json!({"journal_entry_id": command.payload.journal_entry_id.to_string(), "entry_number": entry.entry_number,
                "source": entry.source.to_string(), "total_debits": entry.total_debits.to_string(), "total_credits": entry.total_credits.to_string(),
                "line_count": entry.lines.len(), "posted_by": command.payload.posted_by, "status": JournalEntryStatus::Posted.to_string()}),
            Some(command.idempotency_key.clone()),
        );
        attach_command_context(&mut event, command);
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        entry.status = JournalEntryStatus::Posted;
        entry.posted_at = Some(started_at);
        entry.posted_by = Some(command.payload.posted_by.clone());
        entry.updated_at = started_at;
        let mut receipt = ExecutionReceipt {
            contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
            receipt_id: Uuid::new_v4(),
            command_id: command.command_id,
            idempotency_key: command.idempotency_key.clone(),
            command_type: command.command_type.clone(),
            status: ExecutionStatus::Succeeded,
            result: Some(entry.clone()),
            error_code: None,
            error_message: None,
            retry: RetryDisposition::SameKey,
            aggregate_type: Some("journal_entry".into()),
            aggregate_id: Some(entry.id.to_string()),
            version_before: None,
            version_after: None,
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

    /// Preview or atomically record confirmed x402 settlement.
    pub async fn execute_settle_x402_intent_async(
        &self,
        command: &CommandEnvelope<SettleX402Intent>,
    ) -> Result<ExecutionReceipt<X402PaymentIntent>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(SETTLE_X402_COMMAND, X402_INTENT_UNVERSIONED),
            "x402_payment_intent",
        )?
        .then_guard(|_| settle_x402_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "x402_payment_intent")
                .await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let row = sqlx::query_as::<_, IntentRow>(
            "SELECT * FROM x402_payment_intents WHERE id = $1 FOR UPDATE",
        )
        .bind(command.payload.intent_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut intent = match row {
            Some(row) => PgX402PaymentIntentRepository::row_to_intent(row)?,
            None => {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy),
                    "commerce.x402.intent_not_found",
                    "x402 payment intent does not exist",
                    RetryDisposition::Never,
                    "x402_payment_intent",
                );
                append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
                return Ok(receipt);
            }
        };
        if intent.status != X402IntentStatus::Sequenced {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.x402.intent_not_sequenced",
                &format!("cannot settle intent in {} status", intent.status),
                RetryDisposition::Never,
                "x402_payment_intent",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let settled_at = Utc::now();
        intent.status = X402IntentStatus::Settled;
        intent.tx_hash = Some(command.payload.tx_hash.clone());
        intent.block_number = Some(command.payload.block_number);
        intent.settled_at = Some(settled_at);
        intent.updated_at = settled_at;
        if command.mode == ExecutionMode::Preview {
            let mut receipt = preview_receipt(command, policy, "x402_payment_intent");
            receipt.aggregate_id = Some(intent.id.to_string());
            receipt.result = Some(intent);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let block_number = i64::try_from(command.payload.block_number)
            .map_err(|e| CommerceError::ValidationError(e.to_string()))?;
        let updated = sqlx::query(
            "UPDATE x402_payment_intents SET status = $1, tx_hash = $2, block_number = $3,
             settled_at = $4, updated_at = $4 WHERE id = $5 AND status = $6",
        )
        .bind(X402IntentStatus::Settled.to_string())
        .bind(&command.payload.tx_hash)
        .bind(block_number)
        .bind(settled_at)
        .bind(command.payload.intent_id)
        .bind(X402IntentStatus::Sequenced.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict("x402 intent was modified concurrently".into()));
        }
        let mut event = KernelOutboxEvent::domain(
            "x402.intent_settled.v1",
            "x402_payment_intent",
            intent.id.to_string(),
            serde_json::json!({"intent_id": intent.id.to_string(), "tx_hash": command.payload.tx_hash,
                "block_number": command.payload.block_number, "amount": intent.amount.to_string(),
                "amount_decimal": intent.amount_decimal.to_string(), "asset": intent.asset.to_string(),
                "network": intent.network.to_string()}),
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
            result: Some(intent.clone()),
            error_code: None,
            error_message: None,
            retry: RetryDisposition::SameKey,
            aggregate_type: Some("x402_payment_intent".into()),
            aggregate_id: Some(intent.id.to_string()),
            version_before: None,
            version_after: None,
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

    /// Preview or atomically create a customer (`customers.create`).
    pub async fn execute_create_customer_async(
        &self,
        command: &CommandEnvelope<CreateCustomer>,
    ) -> Result<ExecutionReceipt<Customer>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::create(CREATE_CUSTOMER_COMMAND),
            "customer",
        )?
        .then_guard(|_| create_customer_guard(input));
        let request_hash = run.request_hash.clone();
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "customer").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            PgCustomerRepository::validate_customer_input(input)?;
            let customer = PgCustomerRepository::insert_customer_tx(step.as_mut(), input).await?;
            let payload = serde_json::json!({
                "customer_id": customer.id.to_string(),
                "email": &customer.email,
            });
            outcome(customer.clone(), customer.id.to_string(), "customers.created.v1", payload)
        }
        .await;
        let mut receipt =
            finish_storefront_step_pg(step, &run, StorefrontAggregate::Customer, None, attempted)
                .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically create a cart and any initial lines (`carts.create`).
    pub async fn execute_create_cart_async(
        &self,
        command: &CommandEnvelope<CreateCart>,
    ) -> Result<ExecutionReceipt<Cart>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::create(CREATE_CART_COMMAND),
            "cart",
        )?
        .then_guard(|_| create_cart_guard(input));
        let request_hash = run.request_hash.clone();
        let carts = PgCartRepository::new(self.pool.clone());
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "cart").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let cart = carts.create_in_tx(&mut step, input.clone()).await?;
            let payload = serde_json::json!({
                "cart_id": cart.id.to_string(),
                "cart_number": &cart.cart_number,
                "customer_id": cart.customer_id.map(|id| id.to_string()),
                "currency": cart.currency.as_str(),
                "grand_total": cart.grand_total.to_string(),
            });
            outcome(cart.clone(), cart.id.to_string(), "carts.created.v1", payload)
        }
        .await;
        let mut receipt =
            finish_storefront_step_pg(step, &run, StorefrontAggregate::Cart, None, attempted)
                .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically add a line to an active cart (`carts.item.add`).
    pub async fn execute_add_cart_item_async(
        &self,
        command: &CommandEnvelope<AddCartItemCommand>,
    ) -> Result<ExecutionReceipt<Cart>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(ADD_CART_ITEM_COMMAND, CART_UNVERSIONED),
            "cart",
        )?
        .then_guard(|_| add_cart_item_guard(input));
        let request_hash = run.request_hash.clone();
        let carts = PgCartRepository::new(self.pool.clone());
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "cart").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let cart_id = input.cart_id.into_uuid();
            let item = carts.add_item_in_tx(&mut step, cart_id, input.item.clone()).await?;
            let cart = PgCartRepository::load_cart_in_tx(&mut step, cart_id).await?;
            let payload = serde_json::json!({
                "cart_id": cart.id.to_string(),
                "item_id": item.id.to_string(),
                "sku": &item.sku,
                "quantity": item.quantity,
                "unit_price": item.unit_price.to_string(),
                "subtotal": cart.subtotal.to_string(),
                "grand_total": cart.grand_total.to_string(),
            });
            outcome(
                redact_payment_token(cart),
                input.cart_id.to_string(),
                "carts.item_added.v1",
                payload,
            )
        }
        .await;
        let mut receipt = finish_storefront_step_pg(
            step,
            &run,
            StorefrontAggregate::Cart,
            Some(input.cart_id.to_string()),
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically set a cart's shipping address
    /// (`carts.shipping_address.set`).
    pub async fn execute_set_cart_shipping_address_async(
        &self,
        command: &CommandEnvelope<SetCartShippingAddress>,
    ) -> Result<ExecutionReceipt<Cart>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(SET_CART_SHIPPING_ADDRESS_COMMAND, CART_UNVERSIONED),
            "cart",
        )?
        .then_guard(|_| set_cart_shipping_address_guard(input));
        let request_hash = run.request_hash.clone();
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "cart").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let cart = PgCartRepository::set_shipping_address_in_tx(
                &mut step,
                input.cart_id.into_uuid(),
                &input.address,
            )
            .await?;
            let payload = serde_json::json!({
                "cart_id": cart.id.to_string(),
                "country": &input.address.country,
                "postal_code": &input.address.postal_code,
            });
            outcome(
                redact_payment_token(cart),
                input.cart_id.to_string(),
                "carts.shipping_address_set.v1",
                payload,
            )
        }
        .await;
        let mut receipt = finish_storefront_step_pg(
            step,
            &run,
            StorefrontAggregate::Cart,
            Some(input.cart_id.to_string()),
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically record a cart's payment method
    /// (`carts.payment_method.set`). The token is redacted on the receipt.
    pub async fn execute_set_cart_payment_method_async(
        &self,
        command: &CommandEnvelope<SetCartPaymentMethod>,
    ) -> Result<ExecutionReceipt<Cart>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(SET_CART_PAYMENT_METHOD_COMMAND, CART_UNVERSIONED),
            "cart",
        )?
        .then_guard(|_| set_cart_payment_method_guard(input));
        let request_hash = run.request_hash.clone();
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "cart").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let cart = PgCartRepository::set_payment_in_tx(
                &mut step,
                input.cart_id.into_uuid(),
                &input.payment,
            )
            .await?;
            let payload = serde_json::json!({
                "cart_id": cart.id.to_string(),
                "payment_method": &input.payment.payment_method,
            });
            outcome(
                redact_payment_token(cart),
                input.cart_id.to_string(),
                "carts.payment_method_set.v1",
                payload,
            )
        }
        .await;
        let mut receipt = finish_storefront_step_pg(
            step,
            &run,
            StorefrontAggregate::Cart,
            Some(input.cart_id.to_string()),
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically redeem a coupon on a cart (`carts.coupon.apply`).
    pub async fn execute_apply_cart_coupon_async(
        &self,
        command: &CommandEnvelope<ApplyCartCoupon>,
    ) -> Result<ExecutionReceipt<Cart>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(APPLY_CART_COUPON_COMMAND, CART_UNVERSIONED),
            "cart",
        )?
        .then_guard(|_| apply_cart_coupon_guard(input));
        let request_hash = run.request_hash.clone();
        let carts = PgCartRepository::new(self.pool.clone());
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "cart").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let cart = carts
                .apply_discount_in_tx(&mut step, input.cart_id.into_uuid(), &input.coupon_code)
                .await?;
            let payload = serde_json::json!({
                "cart_id": cart.id.to_string(),
                "coupon_code": &cart.coupon_code,
                "discount_amount": cart.discount_amount.to_string(),
                "grand_total": cart.grand_total.to_string(),
            });
            outcome(
                redact_payment_token(cart),
                input.cart_id.to_string(),
                "carts.coupon_applied.v1",
                payload,
            )
        }
        .await;
        let mut receipt = finish_storefront_step_pg(
            step,
            &run,
            StorefrontAggregate::Cart,
            Some(input.cart_id.to_string()),
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically price a cart's tax and write it onto the cart
    /// (`carts.tax.calculate`).
    ///
    /// The tax is priced from reference data (settings, rates, exemptions)
    /// before the row lock is taken; under the lock the cart is re-read and
    /// its tax request must equal the one that was priced, or the command is
    /// refused (`commerce.conflict`, retry after conflict) instead of writing
    /// a tax computed on a cart that has since changed.
    pub async fn execute_calculate_cart_tax_async(
        &self,
        command: &CommandEnvelope<CalculateCartTax>,
    ) -> Result<ExecutionReceipt<CartTaxCalculated>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(CALCULATE_CART_TAX_COMMAND, CART_UNVERSIONED),
            "cart",
        )?
        .then_guard(|_| calculate_cart_tax_guard(input));
        let carts = PgCartRepository::new(self.pool.clone());
        // Price before the row lock; a business refusal (no cart, no shipping
        // address) is sealed as the command's rejection, an infrastructure
        // failure aborts without a receipt.
        let attempt = if run.guard.is_none() {
            Some(
                async {
                    let cart = carts
                        .get_async(input.cart_id.into_uuid())
                        .await?
                        .ok_or(CommerceError::NotFound)?;
                    let request = cart_tax_request(&cart)?;
                    let calculation = PgTaxRepository::new(self.pool.clone())
                        .calculate_tax_async(request.clone())
                        .await?;
                    Ok::<_, CommerceError>((tax_basis(&request)?, calculation))
                }
                .await,
            )
        } else {
            None
        };
        let mut priced = None;
        let mut infrastructure = None;
        let run = run.then_guard(|_| match attempt {
            Some(Ok(value)) => {
                priced = Some(value);
                None
            }
            Some(Err(error)) => domain_rejection(StorefrontAggregate::Cart, &error).or_else(|| {
                infrastructure = Some(error);
                None
            }),
            None => None,
        });
        if let Some(error) = infrastructure {
            return Err(error);
        }
        let request_hash = run.request_hash.clone();
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "cart").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let (basis, calculation) = priced.ok_or_else(|| {
                CommerceError::Internal("cart tax was not priced before the row lock".into())
            })?;
            let cart_id = input.cart_id.into_uuid();
            let current = PgCartRepository::load_cart_in_tx(&mut step, cart_id).await?;
            if tax_basis(&cart_tax_request(&current)?)? != basis {
                return Err(tax_basis_changed());
            }
            let cart = carts.set_tax_in_tx(&mut step, cart_id, calculation.total_tax).await?;
            let payload = serde_json::json!({
                "cart_id": cart.id.to_string(),
                "total_tax": calculation.total_tax.to_string(),
                "tax_amount": cart.tax_amount.to_string(),
                "grand_total": cart.grand_total.to_string(),
            });
            outcome(
                CartTaxCalculated { cart, calculation },
                input.cart_id.to_string(),
                "carts.tax_calculated.v1",
                payload,
            )
        }
        .await;
        let mut receipt = finish_storefront_step_pg(
            step,
            &run,
            StorefrontAggregate::Cart,
            Some(input.cart_id.to_string()),
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Record a refund settlement with balances, journals, outbox and receipt.
    pub async fn execute_complete_refund_async(
        &self,
        command: &CommandEnvelope<CompleteRefund>,
    ) -> Result<ExecutionReceipt<Refund>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(COMPLETE_REFUND_COMMAND, REFUND_UNVERSIONED),
            "refund",
        )?
        .then_guard(|_| complete_refund_guard(input));
        let request_hash = run.request_hash.clone();
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "refund").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let (refund, previous) =
                super::super::payments::complete_refund_pg(&mut step, input.refund_id, Utc::now())
                    .await?;
            let previous = previous
                .ok_or_else(|| CommerceError::NotPermitted("refund is already completed".into()))?;
            let payload = serde_json::json!({
                "refund_id": refund.id, "payment_id": refund.payment_id,
                "amount": refund.amount.to_string(), "currency": refund.currency,
                "previous_status": previous, "status": refund.status,
            });
            outcome(refund, input.refund_id.to_string(), "payments.refund_completed.v1", payload)
        }
        .await;
        let mut receipt = finish_storefront_step_pg(
            step,
            &run,
            StorefrontAggregate::Refund,
            Some(input.refund_id.to_string()),
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically capture a pending payment (`payments.complete`).
    pub async fn execute_complete_payment_async(
        &self,
        command: &CommandEnvelope<CompletePayment>,
    ) -> Result<ExecutionReceipt<Payment>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(COMPLETE_PAYMENT_COMMAND, PAYMENT_UNVERSIONED),
            "payment",
        )?
        .then_guard(|_| complete_payment_guard(input));
        let request_hash = run.request_hash.clone();
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "payment").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let payment_id = input.payment_id.into_uuid();
            let status: String =
                sqlx::query_scalar("SELECT status FROM payments WHERE id = $1 FOR UPDATE")
                    .bind(payment_id)
                    .fetch_optional(step.as_mut())
                    .await
                    .map_err(pg_err)?
                    .ok_or(CommerceError::NotFound)?;
            refuse_recapture(&status)?;
            mark_completed_pg(&mut step, payment_id, Utc::now()).await?;
            let row = sqlx::query_as::<_, PaymentRow>(
                "SELECT id, payment_number, order_id, invoice_id, customer_id, status, payment_method,
                        amount, currency, amount_refunded, external_id, idempotency_key, processor,
                        card_brand, card_last4, card_exp_month, card_exp_year, billing_email, billing_name,
                        billing_address, description, failure_reason, failure_code, metadata, paid_at,
                        version, created_at, updated_at
                 FROM payments WHERE id = $1",
            )
            .bind(payment_id)
            .fetch_one(step.as_mut())
            .await
            .map_err(pg_err)?;
            let payment = PgPaymentRepository::row_to_payment(row)?;
            let payload = serde_json::json!({
                "payment_id": payment.id.to_string(),
                "order_id": payment.order_id.map(|value| value.to_string()),
                "amount": payment.amount.to_string(),
                "currency": payment.currency.as_str(),
                "status": payment.status.to_string(),
            });
            outcome(payment, input.payment_id.to_string(), "payments.completed.v1", payload)
        }
        .await;
        let mut receipt = finish_storefront_step_pg(
            step,
            &run,
            StorefrontAggregate::Payment,
            Some(input.payment_id.to_string()),
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically create a shipment for an order (`shipments.create`).
    pub async fn execute_create_shipment_async(
        &self,
        command: &CommandEnvelope<CreateShipment>,
    ) -> Result<ExecutionReceipt<Shipment>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::create(CREATE_SHIPMENT_COMMAND),
            "shipment",
        )?
        .then_guard(|_| create_shipment_guard(input));
        let request_hash = run.request_hash.clone();
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "shipment").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let order_id = input.order_id.into_uuid();
            let status: String =
                sqlx::query_scalar("SELECT status FROM orders WHERE id = $1 FOR SHARE")
                    .bind(order_id)
                    .fetch_optional(step.as_mut())
                    .await
                    .map_err(pg_err)?
                    .ok_or(CommerceError::OrderNotFound(order_id))?;
            if order_status_refuses_shipment(&status) {
                return Err(CommerceError::ValidationError(format!(
                    "cannot create a shipment for a {status} order"
                )));
            }
            let shipment = create_shipment_pg(step.as_mut(), input.clone()).await?;
            let payload = serde_json::json!({
                "shipment_id": shipment.id.to_string(),
                "shipment_number": &shipment.shipment_number,
                "order_id": shipment.order_id.to_string(),
                "carrier": shipment.carrier.to_string(),
                "tracking_number": &shipment.tracking_number,
            });
            outcome(shipment.clone(), shipment.id.to_string(), "shipments.created.v1", payload)
        }
        .await;
        let mut receipt =
            finish_storefront_step_pg(step, &run, StorefrontAggregate::Shipment, None, attempted)
                .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically open a return request (`returns.create`).
    pub async fn execute_create_return_async(
        &self,
        command: &CommandEnvelope<CreateReturn>,
    ) -> Result<ExecutionReceipt<Return>> {
        let mut input = command.payload.clone();
        if input.idempotency_key.is_none() {
            input.idempotency_key = Some(command.idempotency_key.clone());
        }
        let run = CommandRun::prepare(
            command,
            &input,
            &self.policy,
            EnvelopeGuard::create(CREATE_RETURN_COMMAND)
                .with_payload_key(input.idempotency_key.as_deref()),
            "return",
        )?
        .then_guard(|_| create_return_guard(&input));
        let request_hash = run.request_hash.clone();
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "return").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let returned = insert_return_pg(step.as_mut(), &input, Utc::now()).await?;
            let payload = serde_json::json!({
                "return_id": returned.id.to_string(),
                "order_id": returned.order_id.to_string(),
                "status": returned.status.to_string(),
                "refund_amount": returned.refund_amount.map(|amount| amount.to_string()),
            });
            let mut done = outcome(
                returned.clone(),
                returned.id.to_string(),
                "returns.requested.v1",
                payload,
            )?;
            done.version_after = Some(returned.version);
            Ok(done)
        }
        .await;
        let mut receipt =
            finish_storefront_step_pg(step, &run, StorefrontAggregate::Return, None, attempted)
                .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically record a return's shipment tracking and move it
    /// to `in_transit` (`returns.tracking.add`).
    pub async fn execute_add_return_tracking_async(
        &self,
        command: &CommandEnvelope<AddReturnTracking>,
    ) -> Result<ExecutionReceipt<Return>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(ADD_RETURN_TRACKING_COMMAND, RETURN_TRACKING_UNVERSIONED),
            "return",
        )?
        .then_guard(|_| add_return_tracking_guard(input));
        let request_hash = run.request_hash.clone();
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "return").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut step = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = async {
            let update = UpdateReturn {
                tracking_number: Some(input.tracking_number.clone()),
                status: Some(stateset_core::ReturnStatus::InTransit),
                ..Default::default()
            };
            let returned =
                apply_update_pg(step.as_mut(), input.return_id.into_uuid(), &update, Utc::now())
                    .await?;
            let payload = serde_json::json!({
                "return_id": returned.id.to_string(),
                "tracking_number": &input.tracking_number,
                "status": returned.status.to_string(),
            });
            let mut done = outcome(
                returned.clone(),
                returned.id.to_string(),
                "returns.tracking_added.v1",
                payload,
            )?;
            done.version_before = Some(returned.version - 1);
            done.version_after = Some(returned.version);
            Ok(done)
        }
        .await;
        let mut receipt = finish_storefront_step_pg(
            step,
            &run,
            StorefrontAggregate::Return,
            Some(input.return_id.to_string()),
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }
}
