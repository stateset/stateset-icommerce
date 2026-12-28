//! Governed subscription charge, checkout commit, ledger post, x402 settlement, and storefront operations.
use super::*;

impl SqliteKernelExecutor {
    /// Preview or atomically begin collecting a subscription billing cycle.
    pub fn execute_charge_subscription(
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
        let subscription_repo = SqliteSubscriptionRepository::new(self.pool.clone());

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "billing_cycle")?
            {
                return Ok(receipt);
            }
            let cycle = match tx.query_row(
                "SELECT * FROM billing_cycles WHERE id = ?",
                [command.payload.billing_cycle_id.to_string()],
                |row| subscription_repo.row_to_billing_cycle(row),
            ) {
                Ok(cycle) => cycle,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.subscription.billing_cycle_not_found",
                        "billing cycle does not exist",
                        RetryDisposition::Never,
                        "billing_cycle",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            let (subscription_status, customer_id): (
                SubscriptionStatus,
                stateset_core::CustomerId,
            ) = tx.query_row(
                "SELECT status, customer_id FROM subscriptions WHERE id = ?",
                [cycle.subscription_id.to_string()],
                |row| {
                    Ok((
                        super::super::parse_enum_row(
                            &row.get::<_, String>(0)?,
                            "subscription",
                            "status",
                        )?,
                        stateset_core::CustomerId::from(parse_uuid_row(
                            &row.get::<_, String>(1)?,
                            "subscription",
                            "customer_id",
                        )?),
                    ))
                },
            )?;
            let status_allowed =
                matches!(cycle.status, BillingCycleStatus::Scheduled | BillingCycleStatus::Failed);
            let subscription_allowed = matches!(
                subscription_status,
                SubscriptionStatus::Active | SubscriptionStatus::PastDue
            );
            let retry_due =
                cycle.next_retry_at.is_none_or(|next_retry_at| next_retry_at <= started_at);
            if !status_allowed || !subscription_allowed || !retry_due {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.subscription.billing_cycle_not_chargeable",
                    &format!(
                        "billing cycle in {} for {} subscription is not chargeable now",
                        cycle.status, subscription_status
                    ),
                    RetryDisposition::Never,
                    "billing_cycle",
                );
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if cycle.total <= rust_decimal::Decimal::ZERO {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.subscription.non_positive_charge",
                    "billing cycle total must be positive before collection",
                    RetryDisposition::Never,
                    "billing_cycle",
                );
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Some(rejection) =
                economic_money_guard(command.commitment.as_ref(), cycle.total, cycle.currency)
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let counterparty = format!("customer:{customer_id}");
            if let Some(rejection) =
                economic_counterparty_guard(command.commitment.as_ref(), Some(&counterparty))
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let payment_input = CreatePayment {
                customer_id: Some(customer_id),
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
                    Some(policy.clone()),
                    error
                        .invariant_code()
                        .unwrap_or("commerce.subscription.charge_validation_failed"),
                    &error.to_string(),
                    RetryDisposition::Never,
                    "billing_cycle",
                );
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Some(rejection) =
                enforce_budget_tx(tx, command, cycle.total, cycle.currency, !run.is_preview())?
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "billing_cycle");
                receipt.aggregate_id = Some(cycle.id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let payment_id = Uuid::new_v4();
            let payment_number = stateset_core::generate_payment_number();
            tx.execute(
                "INSERT INTO payments (id, payment_number, order_id, invoice_id, customer_id, status,
                 payment_method, amount, currency, amount_refunded, external_id, idempotency_key,
                 processor, card_brand, card_last4, card_exp_month, card_exp_year, billing_email,
                 billing_name, billing_address, description, metadata, created_at, updated_at)
                 VALUES (?, ?, NULL, NULL, ?, 'pending', ?, ?, ?, '0', NULL, ?, ?, NULL, NULL,
                         NULL, NULL, NULL, NULL, NULL, ?, ?, ?, ?)",
                params![
                    payment_id.to_string(),
                    payment_number,
                    customer_id.to_string(),
                    command.payload.payment_method.to_string(),
                    cycle.total.to_string(),
                    cycle.currency,
                    &command.idempotency_key,
                    &command.payload.processor,
                    &payment_input.description,
                    &payment_input.metadata,
                    started_at.to_rfc3339(),
                    started_at.to_rfc3339(),
                ],
            )?;
            if tx.execute(
                "UPDATE billing_cycles SET status = 'processing', payment_id = ?,
                 failure_reason = NULL, updated_at = ? WHERE id = ? AND status IN ('scheduled', 'failed')",
                params![
                    payment_id.to_string(),
                    started_at.to_rfc3339(),
                    cycle.id.to_string()
                ],
            )? == 0
            {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("billing cycle was modified concurrently".into()),
                )));
            }
            let payment = tx.query_row(
                "SELECT * FROM payments WHERE id = ?",
                [payment_id.to_string()],
                SqlitePaymentRepository::row_to_payment,
            )?;
            let billing_cycle = tx.query_row(
                "SELECT * FROM billing_cycles WHERE id = ?",
                [cycle.id.to_string()],
                |row| subscription_repo.row_to_billing_cycle(row),
            )?;
            let result = SubscriptionCharge { billing_cycle, payment };
            let mut event = KernelOutboxEvent::domain(
                "subscriptions.charge_requested.v1",
                "billing_cycle",
                cycle.id.to_string(),
                serde_json::json!({
                    "billing_cycle_id": cycle.id.to_string(),
                    "subscription_id": cycle.subscription_id.to_string(),
                    "payment_id": payment_id.to_string(),
                    "amount": cycle.total.to_string(),
                    "currency": cycle.currency.as_str(),
                    "payment_method": command.payload.payment_method.to_string(),
                    "processor": command.payload.processor,
                    "status": "processing",
                }),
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
                result: Some(result),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("billing_cycle".into()),
                aggregate_id: Some(cycle.id.to_string()),
                version_before: None,
                version_after: None,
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

    /// Preview or atomically commit a checkout-ready cart to an order.
    pub fn execute_commit_checkout(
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
        let cart_repo = SqliteCartRepository::new(self.pool.clone());

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "checkout")?
            {
                return Ok(receipt);
            }

            if command.mode == ExecutionMode::Preview {
                let (amount, currency) = match cart_repo.checkout_money_with_policy_in_tx(
                    tx,
                    command.payload.cart_id,
                    command.payload.stock_policy.unwrap_or_default(),
                    command.payload.expected_cart_fingerprint.as_deref(),
                ) {
                    Ok(money) => money,
                    Err(error) => {
                        if let Some(commerce_error) = sqlite_commerce_error(&error) {
                            let mut receipt = rejected_receipt(
                                command,
                                Some(policy.clone()),
                                checkout_error_code(commerce_error),
                                &commerce_error.to_string(),
                                RetryDisposition::Never,
                                "checkout",
                            );
                            receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                            append_receipt(tx, &request_hash, &mut receipt)?;
                            return Ok(receipt);
                        }
                        return Err(error);
                    }
                };
                // The SUM is the observation, so only pay for it when a
                // quantity was actually declared: without one the guard
                // returns `None` regardless.
                if declares_quantity(command.commitment.as_ref())
                    && let Some(rejection) = economic_quantity_guard(
                        command.commitment.as_ref(),
                        cart_units_tx(tx, command.payload.cart_id)?,
                    )
                {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                if let Some(rejection) =
                    economic_money_guard(command.commitment.as_ref(), amount, currency)
                {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                if let Some(rejection) = enforce_budget_tx(tx, command, amount, currency, false)? {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                let mut receipt = preview_receipt(command, policy.clone(), "checkout");
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            if let Err(error) = cart_repo.checkout_money_with_policy_in_tx(
                tx,
                command.payload.cart_id,
                command.payload.stock_policy.unwrap_or_default(),
                command.payload.expected_cart_fingerprint.as_deref(),
            ) {
                if let Some(commerce_error) = sqlite_commerce_error(&error) {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        checkout_error_code(commerce_error),
                        &commerce_error.to_string(),
                        RetryDisposition::Never,
                        "checkout",
                    );
                    receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                return Err(error);
            }
            // Bind the declared units to the cart the order will be cut from,
            // before anything is applied. Preview refuses wherever apply does.
            if declares_quantity(command.commitment.as_ref())
                && let Some(rejection) = economic_quantity_guard(
                    command.commitment.as_ref(),
                    cart_units_tx(tx, command.payload.cart_id)?,
                )
            {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            // A savepoint lets expected business rejections become durable
            // receipts without retaining a partially-created order or stock
            // reservation.
            tx.execute_batch("SAVEPOINT kernel_checkout_apply")?;
            let attempted = cart_repo.complete_checkout_with_policy_in_tx(
                tx,
                command.payload.cart_id,
                false,
                false,
                command.payload.stock_policy.unwrap_or_default(),
            );

            let checkout = match attempted {
                Ok(checkout) => checkout,
                Err(error) => {
                    tx.execute_batch(
                        "ROLLBACK TO SAVEPOINT kernel_checkout_apply; RELEASE SAVEPOINT kernel_checkout_apply",
                    )?;
                    if let Some(commerce_error) = sqlite_commerce_error(&error) {
                        let code = checkout_error_code(commerce_error);
                        let mut receipt = rejected_receipt(
                            command,
                            Some(policy.clone()),
                            code,
                            &commerce_error.to_string(),
                            RetryDisposition::Never,
                            "checkout",
                        );
                        receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                        append_receipt(tx, &request_hash, &mut receipt)?;
                        return Ok(receipt);
                    }
                    return Err(error);
                }
            };

            if let Some(rejection) = economic_money_guard(
                command.commitment.as_ref(),
                checkout.total_charged,
                checkout.currency,
            ) {
                tx.execute_batch(
                    "ROLLBACK TO SAVEPOINT kernel_checkout_apply; RELEASE SAVEPOINT kernel_checkout_apply",
                )?;
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Some(rejection) =
                enforce_budget_tx(tx, command, checkout.total_charged, checkout.currency, true)?
            {
                tx.execute_batch(
                    "ROLLBACK TO SAVEPOINT kernel_checkout_apply; RELEASE SAVEPOINT kernel_checkout_apply",
                )?;
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(command.payload.cart_id.to_string());
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            tx.execute_batch("RELEASE SAVEPOINT kernel_checkout_apply")?;

            let mut event = KernelOutboxEvent::domain(
                "checkout.committed.v1",
                "checkout",
                command.payload.cart_id.to_string(),
                serde_json::json!({
                    "cart_id": checkout.cart_id.to_string(),
                    "order_id": checkout.order_id.to_string(),
                    "order_number": checkout.order_number,
                    "total": checkout.total_charged.to_string(),
                    "currency": checkout.currency.as_str(),
                    "payment_status": "pending",
                }),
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
                result: Some(checkout),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("checkout".into()),
                aggregate_id: Some(command.payload.cart_id.to_string()),
                version_before: None,
                version_after: None,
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

    /// Preview or atomically post a balanced draft journal entry.
    pub fn execute_post_journal_entry(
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
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "journal_entry")?
            {
                return Ok(receipt);
            }
            let mut entry = match SqliteGeneralLedgerRepository::load_journal_entry_with_conn(
                tx,
                command.payload.journal_entry_id,
            ) {
                Ok(entry) => entry,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.ledger.entry_not_found",
                        "journal entry does not exist",
                        RetryDisposition::Never,
                        "journal_entry",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(e) => return Err(e),
            };
            let base = super::super::ledger_fx::base_currency(tx)?;
            if let Err(error) = entry
                .ensure_postable()
                .and_then(|_| crate::ledger_fx::validate_recorded_entry(&entry, base))
            {
                let code = error.invariant_code().unwrap_or("commerce.ledger.entry_not_postable");
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    code,
                    &error.to_string(),
                    RetryDisposition::Never,
                    "journal_entry",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Err(error) = super::super::ledger_source::validate(
                tx,
                entry.source_document_type.as_deref(),
                entry.source_document_id,
            ) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.ledger.source_not_postable",
                    &error.to_string(),
                    RetryDisposition::Never,
                    "journal_entry",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            // Same guard as `post_journal_entry`: the entry's period must be
            // open, or posting would mutate a closed/locked period's balances.
            let period_status: String = tx.query_row(
                "SELECT status FROM gl_periods WHERE id = ?1",
                params![entry.period_id.to_string()],
                |row| row.get(0),
            )?;
            if period_status != "open" {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.ledger.period_not_open",
                    &format!("cannot post journal entry: its period is {period_status}, not open"),
                    RetryDisposition::Never,
                    "journal_entry",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Err(error) = SqliteGeneralLedgerRepository::validate_posting_accounts(
                tx,
                entry.lines.iter().map(|line| line.account_id).collect(),
            ) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.ledger.account_not_postable",
                    &error.to_string(),
                    RetryDisposition::Never,
                    "journal_entry",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if command.mode == ExecutionMode::Preview {
                entry.status = JournalEntryStatus::Posted;
                entry.posted_at = Some(started_at);
                entry.posted_by = Some(command.payload.posted_by.clone());
                entry.updated_at = started_at;
                let mut receipt = preview_receipt(command, policy.clone(), "journal_entry");
                receipt.result = Some(entry);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            for line in &entry.lines {
                SqliteGeneralLedgerRepository::update_account_balance_with_conn(
                    tx,
                    line.account_id,
                    line.debit_amount,
                    line.credit_amount,
                )
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            }
            if tx.execute(
                "UPDATE gl_journal_entries SET status = 'posted', posted_at = ?, posted_by = ? WHERE id = ? AND status = 'draft'",
                params![started_at.to_rfc3339(), command.payload.posted_by, command.payload.journal_entry_id.to_string()],
            )? == 0 {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(CommerceError::Conflict("Journal entry was modified concurrently".into()))));
            }
            super::super::ledger_source::link(
                tx,
                entry.source_document_type.as_deref(),
                entry.source_document_id,
                entry.id,
            )?;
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
            append_kernel_event_tx(tx, &event)?;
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

    /// Preview or atomically record confirmed x402 settlement.
    pub fn execute_settle_x402_intent(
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
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "x402_payment_intent")?
            {
                return Ok(receipt);
            }
            let mut intent = match tx.query_row(
                "SELECT * FROM x402_payment_intents WHERE id = ?",
                [command.payload.intent_id.to_string()],
                SqliteX402PaymentIntentRepository::row_to_intent,
            ) {
                Ok(intent) => intent,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.x402.intent_not_found",
                        "x402 payment intent does not exist",
                        RetryDisposition::Never,
                        "x402_payment_intent",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if intent.status != X402IntentStatus::Sequenced {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.x402.intent_not_sequenced",
                    &format!("cannot settle intent in {} status", intent.status),
                    RetryDisposition::Never,
                    "x402_payment_intent",
                );
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let settled_at = Utc::now();
            intent.status = X402IntentStatus::Settled;
            intent.tx_hash = Some(command.payload.tx_hash.clone());
            intent.block_number = Some(command.payload.block_number);
            intent.settled_at = Some(settled_at);
            intent.updated_at = settled_at;
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "x402_payment_intent");
                receipt.aggregate_id = Some(intent.id.to_string());
                receipt.result = Some(intent);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if tx.execute(
                "UPDATE x402_payment_intents SET status = ?, tx_hash = ?, block_number = ?, settled_at = ?, updated_at = ? WHERE id = ? AND status = ?",
                params![X402IntentStatus::Settled.to_string(), command.payload.tx_hash,
                    i64::try_from(command.payload.block_number).map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?,
                    settled_at.to_rfc3339(), settled_at.to_rfc3339(), command.payload.intent_id.to_string(),
                    X402IntentStatus::Sequenced.to_string()],
            )? == 0 {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("x402 intent was modified concurrently".into()),
                )));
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
            append_kernel_event_tx(tx, &event)?;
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

    /// Preview or atomically create a customer (`customers.create`).
    pub fn execute_create_customer(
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
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "customer")?
            {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Customer,
                None,
                |tx| {
                    SqliteCustomerRepository::validate_create(input)?;
                    let customer = SqliteCustomerRepository::insert_customer_tx(tx, input)
                        .map_err(map_db_error)?;
                    let payload = serde_json::json!({
                        "customer_id": customer.id.to_string(),
                        "email": &customer.email,
                    });
                    outcome(
                        customer.clone(),
                        customer.id.to_string(),
                        "customers.created.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Preview or atomically create a cart and any initial lines (`carts.create`).
    pub fn execute_create_cart(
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
        let carts = SqliteCartRepository::new(self.pool.clone());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(tx, &run, &request_hash, StorefrontAggregate::Cart, None, |tx| {
                let cart = carts.create_in_tx(tx, input.clone())?;
                let payload = serde_json::json!({
                    "cart_id": cart.id.to_string(),
                    "cart_number": &cart.cart_number,
                    "customer_id": cart.customer_id.map(|id| id.to_string()),
                    "currency": cart.currency.as_str(),
                    "grand_total": cart.grand_total.to_string(),
                });
                outcome(cart.clone(), cart.id.to_string(), "carts.created.v1", payload)
            })
        })
    }

    /// Preview or atomically add a line to an active cart (`carts.item.add`).
    pub fn execute_add_cart_item(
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
        let carts = SqliteCartRepository::new(self.pool.clone());
        let target = Some(input.cart_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Cart,
                target.clone(),
                |tx| {
                    let item = carts.add_item_in_tx(tx, input.cart_id, input.item.clone())?;
                    let cart = SqliteCartRepository::load_cart_in_tx(tx, input.cart_id)?;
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
                },
            )
        })
    }

    /// Preview or atomically set a cart's shipping address
    /// (`carts.shipping_address.set`).
    pub fn execute_set_cart_shipping_address(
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
        let target = Some(input.cart_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Cart,
                target.clone(),
                |tx| {
                    let cart = SqliteCartRepository::set_shipping_address_in_tx(
                        tx,
                        input.cart_id,
                        &input.address,
                    )?;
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
                },
            )
        })
    }

    /// Preview or atomically record a cart's payment method
    /// (`carts.payment_method.set`). The token is redacted on the receipt.
    pub fn execute_set_cart_payment_method(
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
        let target = Some(input.cart_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Cart,
                target.clone(),
                |tx| {
                    let cart =
                        SqliteCartRepository::set_payment_in_tx(tx, input.cart_id, &input.payment)?;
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
                },
            )
        })
    }

    /// Preview or atomically redeem a coupon on a cart (`carts.coupon.apply`).
    pub fn execute_apply_cart_coupon(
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
        let carts = SqliteCartRepository::new(self.pool.clone());
        let target = Some(input.cart_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Cart,
                target.clone(),
                |tx| {
                    let cart = carts.apply_discount_in_tx(tx, input.cart_id, &input.coupon_code)?;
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
                },
            )
        })
    }

    /// Preview or atomically price a cart's tax and write it onto the cart
    /// (`carts.tax.calculate`).
    ///
    /// The tax is priced from reference data (settings, rates, exemptions)
    /// before the write lock is taken; under the lock the cart is re-read and
    /// its tax request must equal the one that was priced, or the command is
    /// refused (`commerce.conflict`, retry after conflict) instead of writing
    /// a tax computed on a cart that has since changed.
    pub fn execute_calculate_cart_tax(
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
        let carts = SqliteCartRepository::new(self.pool.clone());
        // Price before the write lock; a business refusal (no cart, no
        // shipping address) is sealed as the command's rejection, an
        // infrastructure failure aborts without a receipt.
        let mut priced = None;
        let mut infrastructure = None;
        let run = run.then_guard(|_| {
            let attempt = carts.get(input.cart_id).and_then(|cart| {
                let request = cart_tax_request(&cart.ok_or(CommerceError::NotFound)?)?;
                let calculation =
                    SqliteTaxRepository::new(self.pool.clone()).calculate_tax(request.clone())?;
                Ok((tax_basis(&request)?, calculation))
            });
            match attempt {
                Ok(value) => {
                    priced = Some(value);
                    None
                }
                Err(error) => domain_rejection(StorefrontAggregate::Cart, &error).or_else(|| {
                    infrastructure = Some(error);
                    None
                }),
            }
        });
        if let Some(error) = infrastructure {
            return Err(error);
        }
        let request_hash = run.request_hash.clone();
        let target = Some(input.cart_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "cart")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Cart,
                target.clone(),
                |tx| {
                    let (basis, calculation) = priced.clone().ok_or_else(|| {
                        CommerceError::Internal(
                            "cart tax was not priced before the write lock".into(),
                        )
                    })?;
                    let current = SqliteCartRepository::load_cart_in_tx(tx, input.cart_id)?;
                    if tax_basis(&cart_tax_request(&current)?)? != basis {
                        return Err(tax_basis_changed());
                    }
                    let cart = carts.set_tax_in_tx(tx, input.cart_id, calculation.total_tax)?;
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
                },
            )
        })
    }

    /// Record a refund settlement with balances, journals, outbox and receipt.
    pub fn execute_complete_refund(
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
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "refund")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Refund,
                Some(input.refund_id.to_string()),
                |tx| {
                    let (refund, previous) =
                        super::super::payments::complete_refund_tx(tx, input.refund_id, Utc::now())
                            .map_err(super::super::payments::map_refund_completion_error)?;
                    let previous = previous.ok_or_else(|| {
                        CommerceError::NotPermitted("refund is already completed".into())
                    })?;
                    let payload = serde_json::json!({
                        "refund_id": refund.id, "payment_id": refund.payment_id,
                        "amount": refund.amount.to_string(), "currency": refund.currency,
                        "previous_status": previous, "status": refund.status,
                    });
                    outcome(
                        refund,
                        input.refund_id.to_string(),
                        "payments.refund_completed.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Preview or atomically capture a pending payment (`payments.complete`).
    pub fn execute_complete_payment(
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
        let target = Some(input.payment_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "payment")?
            {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Payment,
                target.clone(),
                |tx| {
                    let status: String = tx
                        .query_row(
                            "SELECT status FROM payments WHERE id = ?",
                            [input.payment_id.to_string()],
                            |row| row.get(0),
                        )
                        .optional()
                        .map_err(map_db_error)?
                        .ok_or(CommerceError::NotFound)?;
                    refuse_recapture(&status)?;
                    mark_completed_tx(tx, input.payment_id, Utc::now()).map_err(map_db_error)?;
                    let payment = tx
                        .query_row(
                            "SELECT * FROM payments WHERE id = ?",
                            [input.payment_id.to_string()],
                            SqlitePaymentRepository::row_to_payment,
                        )
                        .map_err(map_db_error)?;
                    let payload = serde_json::json!({
                        "payment_id": payment.id.to_string(),
                        "order_id": payment.order_id.map(|value| value.to_string()),
                        "amount": payment.amount.to_string(),
                        "currency": payment.currency.as_str(),
                        "status": payment.status.to_string(),
                    });
                    outcome(payment, input.payment_id.to_string(), "payments.completed.v1", payload)
                },
            )
        })
    }

    /// Preview or atomically create a shipment for an order (`shipments.create`).
    pub fn execute_create_shipment(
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
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "shipment")?
            {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Shipment,
                None,
                |tx| {
                    let status: String = tx
                        .query_row(
                            "SELECT status FROM orders WHERE id = ?",
                            [input.order_id.to_string()],
                            |row| row.get(0),
                        )
                        .optional()
                        .map_err(map_db_error)?
                        .ok_or(CommerceError::OrderNotFound(input.order_id.into_uuid()))?;
                    if order_status_refuses_shipment(&status) {
                        return Err(CommerceError::ValidationError(format!(
                            "cannot create a shipment for a {status} order"
                        )));
                    }
                    let shipment = create_shipment_tx(tx, input.clone())?;
                    let payload = serde_json::json!({
                        "shipment_id": shipment.id.to_string(),
                        "shipment_number": &shipment.shipment_number,
                        "order_id": shipment.order_id.to_string(),
                        "carrier": shipment.carrier.to_string(),
                        "tracking_number": &shipment.tracking_number,
                    });
                    outcome(
                        shipment.clone(),
                        shipment.id.to_string(),
                        "shipments.created.v1",
                        payload,
                    )
                },
            )
        })
    }

    /// Preview or atomically open a return request (`returns.create`).
    pub fn execute_create_return(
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
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "return")? {
                return Ok(receipt);
            }
            seal_storefront_step(tx, &run, &request_hash, StorefrontAggregate::Return, None, |tx| {
                let returned = insert_return_tx(tx, &input, Utc::now()).map_err(map_db_error)?;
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
            })
        })
    }

    /// Preview or atomically record a return's shipment tracking and move it
    /// to `in_transit` (`returns.tracking.add`).
    pub fn execute_add_return_tracking(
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
        let target = Some(input.return_id.to_string());
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) = settled_receipt_tx(tx, command, &run, &request_hash, "return")? {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &request_hash,
                StorefrontAggregate::Return,
                target.clone(),
                |tx| {
                    let update = UpdateReturn {
                        tracking_number: Some(input.tracking_number.clone()),
                        status: Some(stateset_core::ReturnStatus::InTransit),
                        ..Default::default()
                    };
                    let returned = apply_update_tx(tx, input.return_id, &update, Utc::now())
                        .map_err(map_db_error)?;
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
                },
            )
        })
    }
}
