//! Typed repository mutations. Each domain step runs on the receipt transaction.
use super::*;
use crate::postgres as db;
use db::{PgAccountsPayableRepository as ApRepo, PgReceivingRepository as ReceivingRepo};
use stateset_core::{
    ApplyPaymentToInvoices, ApproveBill, ArPaymentApplication, Bill, CompletePutAway,
    CompleteReceiving, CreatePurchaseOrderReceipt, CreatePutAway, CreateReceipt, PutAway, Receipt,
    ReceiveItems, ResolveBillDispute, RevaluationResult, RevalueLedger, ReverseJournalEntry,
    UnapplyInvoicePayment,
};
use stateset_core::{
    BackorderAllocation, PlanStatus, StockLevel, SubscriptionPlan, UpdateSubscriptionPlan,
};

impl PgKernelExecutor {
    pub(super) async fn repository_step<C: Serialize, T: Serialize + DeserializeOwned>(
        &self,
        command: &CommandEnvelope<C>,
        name: &'static str,
        aggregate: &'static str,
        event_type: &'static str,
        step: impl AsyncFnOnce(&mut sqlx::Transaction<'_, sqlx::Postgres>) -> Result<(String, T)>,
    ) -> Result<ExecutionReceipt<T>> {
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(name, "this operation does not accept an expected version"),
            aggregate,
        )?
        .require_tenant_scope();
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &run.request_hash, aggregate).await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut savepoint = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let attempted = step(&mut savepoint).await.and_then(|(id, result)| {
            outcome(result, &id, event_type, serde_json::json!({"id": &id}))
        });
        let mut receipt = finish_storefront_step_pg(
            savepoint,
            &run,
            StorefrontAggregate::Repository(aggregate),
            None,
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &run.request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    pub(super) async fn repository_money_step<C: Serialize, T: Serialize + DeserializeOwned>(
        &self,
        command: &CommandEnvelope<C>,
        name: &'static str,
        aggregate: &'static str,
        event_type: &'static str,
        step: impl AsyncFnOnce(
            &mut sqlx::Transaction<'_, sqlx::Postgres>,
        ) -> Result<(
            String,
            T,
            rust_decimal::Decimal,
            stateset_core::CurrencyCode,
            Option<String>,
        )>,
    ) -> Result<ExecutionReceipt<T>> {
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(name, "this operation does not accept an expected version"),
            aggregate,
        )?
        .require_tenant_scope();
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &run.request_hash, aggregate).await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut savepoint = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let (id, result, observed_amount, observed_currency, observed_counterparty) =
            match step(&mut savepoint).await {
                Ok(values) => values,
                Err(error) => {
                    let mut receipt = finish_storefront_step_pg::<C, T>(
                        savepoint,
                        &run,
                        StorefrontAggregate::Repository(aggregate),
                        None,
                        Err(error),
                    )
                    .await?;
                    append_receipt(tx.as_mut(), &run.request_hash, &mut receipt).await?;
                    tx.commit().await.map_err(pg_err)?;
                    return Ok(receipt);
                }
            };
        if let Some(rejection) =
            economic_money_guard(command.commitment.as_ref(), observed_amount, observed_currency)
        {
            savepoint.rollback().await.map_err(pg_err)?;
            let mut receipt = run.rejected_by(&rejection);
            append_receipt(tx.as_mut(), &run.request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        if let Some(rejection) = economic_counterparty_guard(
            command.commitment.as_ref(),
            observed_counterparty.as_deref(),
        ) {
            savepoint.rollback().await.map_err(pg_err)?;
            let mut receipt = run.rejected_by(&rejection);
            append_receipt(tx.as_mut(), &run.request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        if let Some(rejection) = enforce_budget_pg(
            savepoint.as_mut(),
            command,
            observed_amount,
            observed_currency,
            !run.is_preview(),
        )
        .await?
        {
            savepoint.rollback().await.map_err(pg_err)?;
            let mut receipt = run.rejected_by(&rejection);
            append_receipt(tx.as_mut(), &run.request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let attempted = outcome(result, &id, event_type, serde_json::json!({"id": &id}));
        let mut receipt = finish_storefront_step_pg(
            savepoint,
            &run,
            StorefrontAggregate::Repository(aggregate),
            None,
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &run.request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    pub(super) async fn repository_quantity_step<C: Serialize, T: Serialize + DeserializeOwned>(
        &self,
        command: &CommandEnvelope<C>,
        name: &'static str,
        aggregate: &'static str,
        event_type: &'static str,
        step: impl AsyncFnOnce(
            &mut sqlx::Transaction<'_, sqlx::Postgres>,
        ) -> Result<(String, T, rust_decimal::Decimal)>,
    ) -> Result<ExecutionReceipt<T>> {
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(name, "this operation does not accept an expected version"),
            aggregate,
        )?
        .require_tenant_scope();
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &run.request_hash, aggregate).await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let mut savepoint = sqlx::Acquire::begin(&mut tx).await.map_err(pg_err)?;
        let (id, result, observed_quantity) = match step(&mut savepoint).await {
            Ok(values) => values,
            Err(error) => {
                let mut receipt = finish_storefront_step_pg::<C, T>(
                    savepoint,
                    &run,
                    StorefrontAggregate::Repository(aggregate),
                    None,
                    Err(error),
                )
                .await?;
                append_receipt(tx.as_mut(), &run.request_hash, &mut receipt).await?;
                tx.commit().await.map_err(pg_err)?;
                return Ok(receipt);
            }
        };
        if let Some(rejection) = crate::kernel::plans::inventory::economic_quantity_guard(
            command.commitment.as_ref(),
            observed_quantity,
        ) {
            savepoint.rollback().await.map_err(pg_err)?;
            let mut receipt = run.rejected_by(&rejection);
            append_receipt(tx.as_mut(), &run.request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let attempted = outcome(result, &id, event_type, serde_json::json!({"id": &id}));
        let mut receipt = finish_storefront_step_pg(
            savepoint,
            &run,
            StorefrontAggregate::Repository(aggregate),
            None,
            attempted,
        )
        .await?;
        append_receipt(tx.as_mut(), &run.request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Execute `ledger.reverse` under the configured kernel policy.
    pub async fn execute_reverse_journal_entry_async(
        &self,
        command: &CommandEnvelope<ReverseJournalEntry>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        self.repository_step(
            command,
            "ledger.reverse",
            "journal_entry",
            "ledger.reverse.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::ledger_reversal::reverse(
                    tx,
                    &PgGeneralLedgerRepository::new(self.pool.clone()),
                    p.journal_entry_id,
                    p.reversal_date,
                    &command.principal.id,
                    false,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ledger.revalue` under the configured kernel policy.
    pub async fn execute_revalue_gl_async(
        &self,
        command: &CommandEnvelope<RevalueLedger>,
    ) -> Result<ExecutionReceipt<RevaluationResult>> {
        self.repository_step(
            command,
            "ledger.revalue",
            "general_ledger",
            "ledger.revalue.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::ledger_fx::revalue(
                    tx,
                    &PgGeneralLedgerRepository::new(self.pool.clone()),
                    p.as_of_date,
                    p.base_currency,
                    false,
                )
                .await?;
                Ok((p.as_of_date.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ap.bill.approve` under the configured kernel policy.
    pub async fn execute_approve_bill_async(
        &self,
        command: &CommandEnvelope<ApproveBill>,
    ) -> Result<ExecutionReceipt<Bill>> {
        self.repository_money_step(
            command,
            "ap.bill.approve",
            "bill",
            "ap.bill.approve.v1",
            async |tx| {
                let p = &command.payload;
                let result = ApRepo::approve_bill_tx(
                    tx,
                    &self.pool,
                    p.bill_id,
                    p.override_reason.as_deref(),
                    Some(&command.principal.id),
                )
                .await?;
                let amount = result.total_amount;
                let currency = result.currency;
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `ap.bill.dispute.resolve` under the configured kernel policy.
    pub async fn execute_resolve_bill_dispute_async(
        &self,
        command: &CommandEnvelope<ResolveBillDispute>,
    ) -> Result<ExecutionReceipt<Bill>> {
        self.repository_step(
            command,
            "ap.bill.dispute.resolve",
            "bill",
            "ap.bill.dispute.resolve.v1",
            async |tx| {
                let p = &command.payload;
                let result = ApRepo::resolve_dispute_tx(tx, p.bill_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ar.payment.apply` under the configured kernel policy.
    pub async fn execute_apply_payment_to_invoices_async(
        &self,
        command: &CommandEnvelope<ApplyPaymentToInvoices>,
    ) -> Result<ExecutionReceipt<Vec<ArPaymentApplication>>> {
        self.repository_money_step(
            command,
            "ar.payment.apply",
            "payment",
            "ar.payment.apply.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::ar_settlement::apply_payment(tx, &self.pool, p).await?;
                let (customer_id, currency_str): (Option<Uuid>, String) =
                    sqlx::query_as("SELECT customer_id, currency FROM payments WHERE id = $1")
                        .bind(p.payment_id)
                        .fetch_one(tx.as_mut())
                        .await
                        .map_err(pg_err)?;
                let currency: stateset_core::CurrencyCode = currency_str.parse().map_err(|_| {
                    CommerceError::DatabaseError(format!(
                        "invalid payment currency: {currency_str}"
                    ))
                })?;
                let amount = result.iter().fold(Decimal::ZERO, |acc, app| acc + app.applied_amount);
                let counterparty = customer_id.map(|cid| format!("customer:{cid}"));
                Ok((p.payment_id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `ar.payment.unapply` under the configured kernel policy.
    pub async fn execute_unapply_invoice_payment_async(
        &self,
        command: &CommandEnvelope<UnapplyInvoicePayment>,
    ) -> Result<ExecutionReceipt<()>> {
        self.repository_step(
            command,
            "ar.payment.unapply",
            "ar_payment_application",
            "ar.payment.unapply.v1",
            async |tx| {
                let p = &command.payload;
                db::ar_settlement::unapply_payment(tx, &self.pool, p.application_id).await?;
                Ok((p.application_id.to_string(), ()))
            },
        )
        .await
    }

    /// Execute `receiving.receipt.create` under the configured kernel policy.
    pub async fn execute_create_receipt_async(
        &self,
        command: &CommandEnvelope<CreateReceipt>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_step(
            command,
            "receiving.receipt.create",
            "warehouse_receipt",
            "receiving.receipt.create.v1",
            async |tx| {
                let p = &command.payload;
                let mut input = p.clone();
                input.created_by = Some(command.principal.id.clone());
                let result = ReceivingRepo::create_receipt_tx(tx, input).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `receiving.receipt.create_from_po` under the configured kernel policy.
    pub async fn execute_create_receipt_from_purchase_order_async(
        &self,
        command: &CommandEnvelope<CreatePurchaseOrderReceipt>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_step(
            command,
            "receiving.receipt.create_from_po",
            "warehouse_receipt",
            "receiving.receipt.create_from_po.v1",
            async |tx| {
                let p = &command.payload;
                let mut input =
                    ReceivingRepo::po_receipt_tx(tx, p.purchase_order_id, p.warehouse_id).await?;
                input.created_by = Some(command.principal.id.clone());
                let result = ReceivingRepo::create_receipt_tx(tx, input).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `receiving.items.receive` under the configured kernel policy.
    pub async fn execute_receive_receipt_items_async(
        &self,
        command: &CommandEnvelope<ReceiveItems>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_quantity_step(
            command,
            "receiving.items.receive",
            "warehouse_receipt",
            "receiving.items.receive.v1",
            async |tx| {
                let p = &command.payload;
                let mut input = p.clone();
                input.received_by = Some(command.principal.id.clone());
                let observed_qty: rust_decimal::Decimal =
                    input.items.iter().map(|line| line.quantity_received).sum();
                let result = ReceivingRepo::receive_items_tx(tx, input).await?;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
        .await
    }

    /// Execute `receiving.receipt.complete` under the configured kernel policy.
    pub async fn execute_complete_receiving_async(
        &self,
        command: &CommandEnvelope<CompleteReceiving>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_step(
            command,
            "receiving.receipt.complete",
            "warehouse_receipt",
            "receiving.receipt.complete.v1",
            async |tx| {
                let p = &command.payload;
                let result = ReceivingRepo::complete_receiving_tx(tx, p.receipt_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `receiving.put_away.create` under the configured kernel policy.
    pub async fn execute_create_put_away_async(
        &self,
        command: &CommandEnvelope<CreatePutAway>,
    ) -> Result<ExecutionReceipt<PutAway>> {
        self.repository_quantity_step(
            command,
            "receiving.put_away.create",
            "put_away",
            "receiving.put_away.create.v1",
            async |tx| {
                let p = &command.payload;
                let observed_qty = p.quantity;
                let result = ReceivingRepo::create_put_away_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
        .await
    }

    /// Execute `receiving.put_away.complete` under the configured kernel policy.
    pub async fn execute_complete_put_away_async(
        &self,
        command: &CommandEnvelope<CompletePutAway>,
    ) -> Result<ExecutionReceipt<PutAway>> {
        self.repository_step(
            command,
            "receiving.put_away.complete",
            "put_away",
            "receiving.put_away.complete.v1",
            async |tx| {
                let p = &command.payload;
                let mut input = p.clone();
                input.completed_by = Some(command.principal.id.clone());
                let result = ReceivingRepo::complete_put_away_tx(tx, input).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `receiving.receipt.start` under the configured kernel policy.
    pub async fn execute_start_receiving_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReceiptTarget>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_step(
            command,
            "receiving.receipt.start",
            "warehouse_receipt",
            "receiving.receipt.start.v1",
            async |tx| {
                let p = &command.payload;
                let result = ReceivingRepo::start_receiving_tx(tx, p.receipt_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `receiving.receipt.cancel` under the configured kernel policy.
    pub async fn execute_cancel_receipt_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReceiptTarget>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_step(
            command,
            "receiving.receipt.cancel",
            "warehouse_receipt",
            "receiving.receipt.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = ReceivingRepo::cancel_receipt_tx(tx, p.receipt_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `receiving.put_away.start` under the configured kernel policy.
    pub async fn execute_start_put_away_async(
        &self,
        command: &CommandEnvelope<stateset_core::PutAwayTarget>,
    ) -> Result<ExecutionReceipt<PutAway>> {
        self.repository_step(
            command,
            "receiving.put_away.start",
            "put_away",
            "receiving.put_away.start.v1",
            async |tx| {
                let p = &command.payload;
                let result = ReceivingRepo::start_put_away_tx(tx, p.put_away_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `receiving.put_away.assign` under the configured kernel policy.
    pub async fn execute_assign_put_away_async(
        &self,
        command: &CommandEnvelope<stateset_core::AssignPutAway>,
    ) -> Result<ExecutionReceipt<PutAway>> {
        self.repository_step(
            command,
            "receiving.put_away.assign",
            "put_away",
            "receiving.put_away.assign.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    ReceivingRepo::assign_put_away_tx(tx, p.put_away_id, &p.assigned_to).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `backorders.allocate_available` under the configured kernel policy.
    pub async fn execute_auto_allocate_inventory_async(
        &self,
        command: &CommandEnvelope<stateset_core::BackorderSku>,
    ) -> Result<ExecutionReceipt<Vec<BackorderAllocation>>> {
        self.repository_step(
            command,
            "backorders.allocate_available",
            "inventory_item",
            "backorders.allocate_available.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgBackorderRepository::new(self.pool.clone())
                    .auto_allocate_inventory_tx(tx, &p.sku)
                    .await?;
                Ok((p.sku.to_string(), result))
            },
        )
        .await
    }

    /// Execute `inventory.adjust` under the configured kernel policy.
    pub async fn execute_adjust_inventory_async(
        &self,
        command: &CommandEnvelope<stateset_core::AdjustInventory>,
    ) -> Result<ExecutionReceipt<StockLevel>> {
        self.repository_quantity_step(
            command,
            "inventory.adjust",
            "inventory_item",
            "inventory.adjust.v1",
            async |tx| {
                let p = &command.payload;
                let adjustment = PgInventoryRepository::adjust_in_tx(tx, p, Utc::now()).await?;
                if p.quantity > Decimal::ZERO {
                    db::PgBackorderRepository::new(self.pool.clone())
                        .auto_allocate_inventory_tx(tx, &p.sku)
                        .await?;
                }
                let stock = PgInventoryRepository::get_stock_with_conn(tx.as_mut(), &p.sku)
                    .await?
                    .ok_or(CommerceError::NotFound)?;
                let observed_qty = adjustment.quantity.abs();
                Ok((adjustment.item_id.to_string(), stock, observed_qty))
            },
        )
        .await
    }

    /// Execute `subscriptions.plan.create` under the configured kernel policy.
    pub async fn execute_create_subscription_plan_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateSubscriptionPlan>,
    ) -> Result<ExecutionReceipt<SubscriptionPlan>> {
        self.repository_step(
            command,
            "subscriptions.plan.create",
            "subscription_plan",
            "subscriptions.plan.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgSubscriptionRepository::create_plan_tx(tx, p).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `subscriptions.plan.activate` under the configured kernel policy.
    pub async fn execute_activate_subscription_plan_async(
        &self,
        command: &CommandEnvelope<stateset_core::SubscriptionPlanTarget>,
    ) -> Result<ExecutionReceipt<SubscriptionPlan>> {
        self.repository_step(
            command,
            "subscriptions.plan.activate",
            "subscription_plan",
            "subscriptions.plan.activate.v1",
            async |tx| {
                let p = &command.payload;
                let changes = UpdateSubscriptionPlan {
                    status: Some(PlanStatus::Active),
                    ..Default::default()
                };
                let result =
                    PgSubscriptionRepository::update_plan_tx(tx, p.plan_id, &changes).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `subscriptions.plan.archive` under the configured kernel policy.
    pub async fn execute_archive_subscription_plan_async(
        &self,
        command: &CommandEnvelope<stateset_core::SubscriptionPlanTarget>,
    ) -> Result<ExecutionReceipt<SubscriptionPlan>> {
        self.repository_step(
            command,
            "subscriptions.plan.archive",
            "subscription_plan",
            "subscriptions.plan.archive.v1",
            async |tx| {
                let p = &command.payload;
                let changes = UpdateSubscriptionPlan {
                    status: Some(PlanStatus::Archived),
                    ..Default::default()
                };
                let result =
                    PgSubscriptionRepository::update_plan_tx(tx, p.plan_id, &changes).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `subscriptions.plan.update` under the configured kernel policy.
    pub async fn execute_update_subscription_plan_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSubscriptionPlanDetails>,
    ) -> Result<ExecutionReceipt<SubscriptionPlan>> {
        self.repository_step(
            command,
            "subscriptions.plan.update",
            "subscription_plan",
            "subscriptions.plan.update.v1",
            async |tx| {
                let p = &command.payload;
                if p.updates.status.is_some() {
                    return Err(CommerceError::ValidationError(
                        "Use a plan lifecycle command to change status".into(),
                    ));
                }
                let result =
                    PgSubscriptionRepository::update_plan_tx(tx, p.plan_id, &p.updates).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `ledger.period.create` under the configured kernel policy.
    pub async fn execute_create_gl_period_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateGlPeriod>,
    ) -> Result<ExecutionReceipt<stateset_core::GlPeriod>> {
        self.repository_step(
            command,
            "ledger.period.create",
            "gl_period",
            "ledger.period.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgGeneralLedgerRepository::create_period_tx(tx, p).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ledger.period.open` under the configured kernel policy.
    pub async fn execute_open_gl_period_async(
        &self,
        command: &CommandEnvelope<stateset_core::GlPeriodTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::GlPeriod>> {
        self.repository_step(
            command,
            "ledger.period.open",
            "gl_period",
            "ledger.period.open.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgGeneralLedgerRepository::open_period_tx(tx, p.period_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ledger.period.close` under the configured kernel policy.
    pub async fn execute_close_gl_period_async(
        &self,
        command: &CommandEnvelope<stateset_core::GlPeriodTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::GlPeriod>> {
        self.repository_step(
            command,
            "ledger.period.close",
            "gl_period",
            "ledger.period.close.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgGeneralLedgerRepository::close_period_tx(
                    tx,
                    p.period_id,
                    &command.principal.id,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ledger.period.lock` under the configured kernel policy.
    pub async fn execute_lock_gl_period_async(
        &self,
        command: &CommandEnvelope<stateset_core::GlPeriodTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::GlPeriod>> {
        self.repository_step(
            command,
            "ledger.period.lock",
            "gl_period",
            "ledger.period.lock.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgGeneralLedgerRepository::lock_period_tx(
                    tx,
                    p.period_id,
                    &command.principal.id,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ledger.period.reopen` under the configured kernel policy.
    pub async fn execute_reopen_gl_period_async(
        &self,
        command: &CommandEnvelope<stateset_core::GlPeriodTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::GlPeriod>> {
        self.repository_step(
            command,
            "ledger.period.reopen",
            "gl_period",
            "ledger.period.reopen.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgGeneralLedgerRepository::reopen_period_tx(tx, p.period_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `ledger.account.create` under the configured kernel policy.
    pub async fn execute_create_gl_account_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateGlAccount>,
    ) -> Result<ExecutionReceipt<stateset_core::GlAccount>> {
        self.repository_step(
            command,
            "ledger.account.create",
            "gl_account",
            "ledger.account.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgGeneralLedgerRepository::create_account_tx(tx, p).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ledger.chart.initialize` under the configured kernel policy.
    pub async fn execute_initialize_chart_of_accounts_async(
        &self,
        command: &CommandEnvelope<stateset_core::InitializeChartOfAccounts>,
    ) -> Result<ExecutionReceipt<Vec<stateset_core::GlAccount>>> {
        self.repository_step(
            command,
            "ledger.chart.initialize",
            "chart_of_accounts",
            "ledger.chart.initialize.v1",
            async |tx| {
                let result = PgGeneralLedgerRepository::initialize_chart_tx(tx).await?;
                Ok(("default".to_string(), result))
            },
        )
        .await
    }

    /// Execute `ledger.void` under the configured kernel policy.
    pub async fn execute_void_journal_entry_async(
        &self,
        command: &CommandEnvelope<stateset_core::JournalEntryTarget>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        self.repository_step(
            command,
            "ledger.void",
            "journal_entry",
            "ledger.void.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgGeneralLedgerRepository::new(self.pool.clone())
                    .void_entry_tx(tx, p.journal_entry_id)
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `ledger.journal.draft` under the configured kernel policy.
    pub async fn execute_create_journal_draft_async(
        &self,
        command: &CommandEnvelope<stateset_core::ManualJournal>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        self.repository_step(
            command,
            "ledger.journal.draft",
            "journal_entry",
            "ledger.journal.draft.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgGeneralLedgerRepository::create_draft_tx(tx, &p.entry()?).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ledger.journal.create_posted` under the configured kernel policy.
    pub async fn execute_create_posted_journal_async(
        &self,
        command: &CommandEnvelope<stateset_core::ManualJournal>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        self.repository_step(
            command,
            "ledger.journal.create_posted",
            "journal_entry",
            "ledger.journal.create_posted.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgGeneralLedgerRepository::create_posted_entry_with_conn(
                    tx,
                    &p.entry()?,
                    &command.principal.id,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `subscriptions.enroll` under the configured kernel policy.
    pub async fn execute_create_subscription_async(
        &self,
        command: &CommandEnvelope<stateset_core::EnrollSubscription>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_money_step(
            command,
            "subscriptions.enroll",
            "subscription",
            "subscriptions.enroll.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgSubscriptionRepository::new(self.pool.clone())
                    .insert_subscription_tx(tx, &p.enrollment(), None)
                    .await?;
                let amount = result.price;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `subscriptions.pause` under the configured kernel policy.
    pub async fn execute_pause_subscription_async(
        &self,
        command: &CommandEnvelope<stateset_core::PauseSubscriptionCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.pause",
            "subscription",
            "subscriptions.pause.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgSubscriptionRepository::new(self.pool.clone())
                    .pause_subscription_tx(tx, p.subscription_id, p.changes.clone())
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `subscriptions.resume` under the configured kernel policy.
    pub async fn execute_resume_subscription_async(
        &self,
        command: &CommandEnvelope<stateset_core::SubscriptionTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.resume",
            "subscription",
            "subscriptions.resume.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgSubscriptionRepository::new(self.pool.clone())
                    .resume_subscription_tx(tx, p.subscription_id)
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `subscriptions.cancel` under the configured kernel policy.
    pub async fn execute_cancel_subscription_async(
        &self,
        command: &CommandEnvelope<stateset_core::CancelSubscriptionCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.cancel",
            "subscription",
            "subscriptions.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgSubscriptionRepository::new(self.pool.clone())
                    .cancel_subscription_tx(tx, p.subscription_id, p.changes.clone())
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `subscriptions.cycle.skip` under the configured kernel policy.
    pub async fn execute_skip_billing_cycle_async(
        &self,
        command: &CommandEnvelope<stateset_core::SkipSubscriptionCycle>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.cycle.skip",
            "subscription",
            "subscriptions.cycle.skip.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgSubscriptionRepository::new(self.pool.clone())
                    .skip_billing_cycle_tx(tx, p.subscription_id, p.changes.clone())
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `subscriptions.update` under the configured kernel policy.
    pub async fn execute_update_subscription_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSubscriptionTerms>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.update",
            "subscription",
            "subscriptions.update.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.metadata.is_some() {
                    return Err(CommerceError::ValidationError(
                        "Purchase evidence cannot be changed through a subscription update".into(),
                    ));
                }
                if p.changes.status.is_some() {
                    return Err(CommerceError::ValidationError(
                        "Use subscriptions.update_status to change status".into(),
                    ));
                }
                let result = PgSubscriptionRepository::new(self.pool.clone())
                    .update_subscription_tx(tx, p.subscription_id, p.changes.clone())
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `subscriptions.update_status` under the configured kernel policy.
    pub async fn execute_update_subscription_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSubscriptionTerms>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.update_status",
            "subscription",
            "subscriptions.update_status.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.metadata.is_some() {
                    return Err(CommerceError::ValidationError(
                        "Purchase evidence cannot be changed through a subscription update".into(),
                    ));
                }
                let result = PgSubscriptionRepository::new(self.pool.clone())
                    .update_subscription_tx(tx, p.subscription_id, p.changes.clone())
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `subscriptions.cycle.mark_paid` under the configured kernel policy.
    pub async fn execute_mark_billing_cycle_paid_async(
        &self,
        command: &CommandEnvelope<stateset_core::BillingCycleTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::BillingCycle>> {
        self.repository_step(
            command,
            "subscriptions.cycle.mark_paid",
            "billing_cycle",
            "subscriptions.cycle.mark_paid.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgSubscriptionRepository::new(self.pool.clone())
                    .apply_billing_cycle_status_with_tx(
                        tx,
                        p.cycle_id,
                        stateset_core::BillingCycleStatus::Paid,
                        None,
                        None,
                    )
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `subscriptions.membership.renew` under the configured kernel policy.
    pub async fn execute_record_paid_renewal_async(
        &self,
        command: &CommandEnvelope<stateset_core::PaidMembershipRenewal>,
    ) -> Result<ExecutionReceipt<stateset_core::BillingCycle>> {
        self.repository_money_step(
            command,
            "subscriptions.membership.renew",
            "billing_cycle",
            "subscriptions.membership.renew.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgSubscriptionRepository::new(self.pool.clone())
                    .renew_membership_tx(tx, p)
                    .await?;
                let customer_id: Uuid =
                    sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id = $1")
                        .bind(result.subscription_id.into_uuid())
                        .fetch_one(tx.as_mut())
                        .await
                        .map_err(pg_err)?;
                let amount = result.total;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{customer_id}"));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `subscriptions.membership.enroll` under the configured kernel policy.
    pub async fn execute_enroll_paid_membership_async(
        &self,
        command: &CommandEnvelope<stateset_core::EnrollPaidMembership>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_money_step(
            command,
            "subscriptions.membership.enroll",
            "subscription",
            "subscriptions.membership.enroll.v1",
            async |tx| {
                let p = &command.payload;
                let result = PgSubscriptionRepository::new(self.pool.clone())
                    .enroll_paid_membership_tx(tx, p)
                    .await?;
                let amount = result.price;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }
    /// Execute `ap.bill.create` under the configured kernel policy.
    pub async fn execute_create_bill_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateBill>,
    ) -> Result<ExecutionReceipt<stateset_core::Bill>> {
        self.repository_money_step(
            command,
            "ap.bill.create",
            "bill",
            "ap.bill.create.v1",
            async |tx| {
                let p = &command.payload;
                let request = stateset_core::CreateBill {
                    created_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result = ApRepo::create_bill_tx(tx, request).await?;
                let (amount, currency) = (result.total_amount, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `ap.bill.cancel` under the configured kernel policy.
    pub async fn execute_cancel_bill_async(
        &self,
        command: &CommandEnvelope<stateset_core::BillTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Bill>> {
        self.repository_step(command, "ap.bill.cancel", "bill", "ap.bill.cancel.v1", async |tx| {
            let p = &command.payload;
            let result = ApRepo::new(self.pool.clone()).cancel_bill_tx(tx, p.bill_id).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `ap.bill.dispute` under the configured kernel policy.
    pub async fn execute_dispute_bill_async(
        &self,
        command: &CommandEnvelope<stateset_core::BillTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Bill>> {
        self.repository_step(command, "ap.bill.dispute", "bill", "ap.bill.dispute.v1", async |tx| {
            let p = &command.payload;
            let result = ApRepo::dispute_bill_tx(tx, p.bill_id).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `ap.payment.create` under the configured kernel policy.
    pub async fn execute_create_bill_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateBillPayment>,
    ) -> Result<ExecutionReceipt<stateset_core::BillPayment>> {
        self.repository_money_step(
            command,
            "ap.payment.create",
            "ap_payment",
            "ap.payment.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = ApRepo::create_payment_tx(tx, p.clone()).await?;
                let (amount, currency) = (result.amount, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `ap.payment.void` under the configured kernel policy.
    pub async fn execute_void_bill_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::BillPaymentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::BillPayment>> {
        self.repository_step(
            command,
            "ap.payment.void",
            "ap_payment",
            "ap.payment.void.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    ApRepo::new(self.pool.clone()).void_payment_tx(tx, p.payment_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ap.bill.update` under the configured kernel policy.
    pub async fn execute_update_bill_async(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateBillCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Bill>> {
        self.repository_step(command, "ap.bill.update", "bill", "ap.bill.update.v1", async |tx| {
            let p = &command.payload;
            let result = ApRepo::update_bill_tx(tx, p.bill_id, p.update.clone()).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `ap.bill.item.add` under the configured kernel policy.
    pub async fn execute_add_bill_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddBillItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::BillItem>> {
        self.repository_step(
            command,
            "ap.bill.item.add",
            "bill",
            "ap.bill.item.add.v1",
            async |tx| {
                let p = &command.payload;
                let result = ApRepo::add_bill_item_tx(tx, p.bill_id, p.item.clone()).await?;
                Ok((result.bill_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ap.bill.item.remove` under the configured kernel policy.
    pub async fn execute_remove_bill_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::BillItemTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "ap.bill.item.remove",
            "bill",
            "ap.bill.item.remove.v1",
            async |tx| {
                let p = &command.payload;
                let bill_id = ApRepo::remove_bill_item_tx(tx, p.item_id).await?;
                Ok((bill_id.to_string(), p.item_id))
            },
        )
        .await
    }

    /// Execute `ap.payment.clear` under the configured kernel policy.
    pub async fn execute_clear_bill_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::BillPaymentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::BillPayment>> {
        self.repository_step(
            command,
            "ap.payment.clear",
            "ap_payment",
            "ap.payment.clear.v1",
            async |tx| {
                let p = &command.payload;
                let result = ApRepo::clear_payment_tx(tx, &self.pool, p.payment_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ap.run.create` under the configured kernel policy.
    pub async fn execute_create_bill_payment_run_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePaymentRun>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentRun>> {
        self.repository_money_step(
            command,
            "ap.run.create",
            "ap_payment_run",
            "ap.run.create.v1",
            async |tx| {
                let p = &command.payload;
                let request = stateset_core::CreatePaymentRun {
                    created_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result = ApRepo::create_payment_run_tx(tx, request).await?;
                let amount = result.total_amount;
                let currency = result.currency.unwrap_or(stateset_core::CurrencyCode::USD);
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
        .await
    }

    /// Execute `ap.run.approve` under the configured kernel policy.
    pub async fn execute_approve_bill_payment_run_async(
        &self,
        command: &CommandEnvelope<stateset_core::BillRunTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentRun>> {
        self.repository_money_step(
            command,
            "ap.run.approve",
            "ap_payment_run",
            "ap.run.approve.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    ApRepo::approve_payment_run_tx(tx, p.run_id, &command.principal.id).await?;
                let amount = result.total_amount;
                let currency = result.currency.unwrap_or(stateset_core::CurrencyCode::USD);
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
        .await
    }

    /// Execute `ap.run.process` under the configured kernel policy.
    pub async fn execute_process_bill_payment_run_async(
        &self,
        command: &CommandEnvelope<stateset_core::BillRunTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentRun>> {
        self.repository_money_step(
            command,
            "ap.run.process",
            "ap_payment_run",
            "ap.run.process.v1",
            async |tx| {
                let p = &command.payload;
                let result = ApRepo::process_payment_run_tx(tx, &self.pool, p.run_id).await?;
                let amount = result.total_amount;
                let currency = result.currency.unwrap_or(stateset_core::CurrencyCode::USD);
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
        .await
    }

    /// Execute `ap.run.cancel` under the configured kernel policy.
    pub async fn execute_cancel_bill_payment_run_async(
        &self,
        command: &CommandEnvelope<stateset_core::BillRunTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentRun>> {
        self.repository_step(
            command,
            "ap.run.cancel",
            "ap_payment_run",
            "ap.run.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = ApRepo::cancel_payment_run_tx(tx, p.run_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `ar.write_off.create` under the configured kernel policy.
    pub async fn execute_create_write_off_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWriteOff>,
    ) -> Result<ExecutionReceipt<stateset_core::WriteOff>> {
        self.repository_money_step(
            command,
            "ar.write_off.create",
            "ar_write_off",
            "ar.write_off.create.v1",
            async |tx| {
                let p = &command.payload;
                let request = stateset_core::CreateWriteOff {
                    approved_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result = db::PgAccountsReceivableRepository::create_write_off_tx(
                    tx, &self.pool, request,
                )
                .await?;
                let currency_str: String =
                    sqlx::query_scalar("SELECT currency FROM invoices WHERE id = $1")
                        .bind(result.invoice_id)
                        .fetch_one(tx.as_mut())
                        .await
                        .map_err(pg_err)?;
                let currency: stateset_core::CurrencyCode = currency_str.parse().map_err(|_| {
                    CommerceError::DatabaseError(format!(
                        "invalid invoice currency: {currency_str}"
                    ))
                })?;
                let amount = result.amount;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `ar.write_off.reverse` under the configured kernel policy.
    pub async fn execute_reverse_write_off_async(
        &self,
        command: &CommandEnvelope<stateset_core::WriteOffTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::WriteOff>> {
        self.repository_step(
            command,
            "ar.write_off.reverse",
            "ar_write_off",
            "ar.write_off.reverse.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgAccountsReceivableRepository::new(self.pool.clone())
                    .reverse_write_off_tx(tx, p.write_off_id)
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ar.credit_memo.create` under the configured kernel policy.
    pub async fn execute_create_credit_memo_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCreditMemo>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditMemo>> {
        self.repository_money_step(
            command,
            "ar.credit_memo.create",
            "ar_credit_memo",
            "ar.credit_memo.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgAccountsReceivableRepository::new(self.pool.clone())
                    .create_credit_memo_tx(tx, p.clone())
                    .await?;
                let currency = if let Some(invoice_id) = result.original_invoice_id {
                    let currency_str: String =
                        sqlx::query_scalar("SELECT currency FROM invoices WHERE id = $1")
                            .bind(invoice_id)
                            .fetch_one(tx.as_mut())
                            .await
                            .map_err(pg_err)?;
                    currency_str.parse().map_err(|_| {
                        CommerceError::DatabaseError(format!(
                            "invalid invoice currency: {currency_str}"
                        ))
                    })?
                } else {
                    stateset_core::CurrencyCode::USD
                };
                let amount = result.amount;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `ar.credit_memo.apply` under the configured kernel policy.
    pub async fn execute_apply_credit_memo_async(
        &self,
        command: &CommandEnvelope<stateset_core::ApplyCreditMemo>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditMemo>> {
        self.repository_money_step(
            command,
            "ar.credit_memo.apply",
            "ar_credit_memo",
            "ar.credit_memo.apply.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgAccountsReceivableRepository::apply_credit_memo_tx(tx, p.clone()).await?;
                let currency_str: String =
                    sqlx::query_scalar("SELECT currency FROM invoices WHERE id = $1")
                        .bind(p.invoice_id)
                        .fetch_one(tx.as_mut())
                        .await
                        .map_err(pg_err)?;
                let currency: stateset_core::CurrencyCode = currency_str.parse().map_err(|_| {
                    CommerceError::DatabaseError(format!(
                        "invalid invoice currency: {currency_str}"
                    ))
                })?;
                let amount = p.amount;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `ar.credit_memo.void` under the configured kernel policy.
    pub async fn execute_void_credit_memo_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreditMemoTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditMemo>> {
        self.repository_step(
            command,
            "ar.credit_memo.void",
            "ar_credit_memo",
            "ar.credit_memo.void.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgAccountsReceivableRepository::new(self.pool.clone())
                    .void_credit_memo_tx(tx, p.credit_memo_id)
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ar.collection.log` under the configured kernel policy.
    pub async fn execute_log_collection_activity_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCollectionActivity>,
    ) -> Result<ExecutionReceipt<stateset_core::CollectionActivity>> {
        self.repository_step(
            command,
            "ar.collection.log",
            "ar_collection_activity",
            "ar.collection.log.v1",
            async |tx| {
                let p = &command.payload;
                let request = stateset_core::CreateCollectionActivity {
                    performed_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result =
                    db::PgAccountsReceivableRepository::log_collection_activity_tx(tx, request)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `ar.collection.status.update` under the configured kernel policy.
    pub async fn execute_update_collection_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateCollectionStatusCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::CollectionStatus>> {
        self.repository_step(
            command,
            "ar.collection.status.update",
            "invoice",
            "ar.collection.status.update.v1",
            async |tx| {
                let p = &command.payload;
                db::PgAccountsReceivableRepository::update_collection_status_tx(
                    tx,
                    p.invoice_id.into(),
                    p.status,
                )
                .await?;
                Ok((p.invoice_id.to_string(), p.status))
            },
        )
        .await
    }

    /// Execute `ar.dunning.send` under the configured kernel policy.
    pub async fn execute_send_dunning_letter_async(
        &self,
        command: &CommandEnvelope<stateset_core::SendDunningLetterCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::CollectionActivity>> {
        self.repository_step(
            command,
            "ar.dunning.send",
            "ar_collection_activity",
            "ar.dunning.send.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgAccountsReceivableRepository::send_dunning_letter_tx(
                    tx,
                    p.invoice_id.into(),
                    p.letter_type,
                    Some(command.principal.id.as_str()),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `invoices.create` under the configured kernel policy.
    pub async fn execute_create_invoice_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateInvoice>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_money_step(
            command,
            "invoices.create",
            "invoice",
            "invoices.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgInvoiceRepository::create_tx(tx, p.clone()).await?;
                let (amount, currency) = (result.total, result.currency);
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `invoices.send` under the configured kernel policy.
    pub async fn execute_send_invoice_async(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(command, "invoices.send", "invoice", "invoices.send.v1", async |tx| {
            let p = &command.payload;
            let result = db::PgInvoiceRepository::new(self.pool.clone())
                .send_tx(tx, p.invoice_id.into())
                .await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `invoices.void` under the configured kernel policy.
    pub async fn execute_void_invoice_async(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(command, "invoices.void", "invoice", "invoices.void.v1", async |tx| {
            let p = &command.payload;
            let result = db::PgInvoiceRepository::new(self.pool.clone())
                .void_tx(tx, p.invoice_id.into())
                .await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `invoices.payment.record` under the configured kernel policy.
    pub async fn execute_record_invoice_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::RecordInvoicePaymentCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_money_step(
            command,
            "invoices.payment.record",
            "invoice",
            "invoices.payment.record.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgInvoiceRepository::record_payment_tx(
                    tx,
                    &self.pool,
                    p.invoice_id.into(),
                    p.payment.clone(),
                )
                .await?;
                let (amount, currency) = (p.payment.amount, result.currency);
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `invoices.update` under the configured kernel policy.
    pub async fn execute_update_invoice_async(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateInvoiceCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(
            command,
            "invoices.update",
            "invoice",
            "invoices.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgInvoiceRepository::update_tx(tx, p.invoice_id.into(), p.update.clone())
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `invoices.mark_viewed` under the configured kernel policy.
    pub async fn execute_mark_invoice_viewed_async(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(
            command,
            "invoices.mark_viewed",
            "invoice",
            "invoices.mark_viewed.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgInvoiceRepository::mark_viewed_tx(tx, p.invoice_id.into()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `invoices.dispute` under the configured kernel policy.
    pub async fn execute_dispute_invoice_async(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(
            command,
            "invoices.dispute",
            "invoice",
            "invoices.dispute.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgInvoiceRepository::new(self.pool.clone())
                    .dispute_tx(tx, p.invoice_id.into())
                    .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `invoices.write_off` under the configured kernel policy.
    pub async fn execute_write_off_invoice_async(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_money_step(
            command,
            "invoices.write_off",
            "invoice",
            "invoices.write_off.v1",
            async |tx| {
                let p = &command.payload;
                let (result, amount) =
                    db::PgInvoiceRepository::write_off_tx(tx, &self.pool, p.invoice_id.into())
                        .await?;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `invoices.item.add` under the configured kernel policy.
    pub async fn execute_add_invoice_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddInvoiceItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::InvoiceItem>> {
        self.repository_step(
            command,
            "invoices.item.add",
            "invoice",
            "invoices.item.add.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgInvoiceRepository::add_item_tx(tx, p.invoice_id.into(), p.item.clone())
                        .await?;
                Ok((result.invoice_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `invoices.item.update` under the configured kernel policy.
    pub async fn execute_update_invoice_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateInvoiceItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::InvoiceItem>> {
        self.repository_step(
            command,
            "invoices.item.update",
            "invoice",
            "invoices.item.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgInvoiceRepository::update_item_tx(tx, p.item_id, p.item.clone()).await?;
                Ok((result.invoice_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `invoices.item.remove` under the configured kernel policy.
    pub async fn execute_remove_invoice_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceItemTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "invoices.item.remove",
            "invoice",
            "invoices.item.remove.v1",
            async |tx| {
                let p = &command.payload;
                let invoice_id = db::PgInvoiceRepository::remove_item_tx(tx, p.item_id).await?;
                Ok((invoice_id.to_string(), p.item_id))
            },
        )
        .await
    }

    /// Execute `invoices.recalculate` under the configured kernel policy.
    pub async fn execute_recalculate_invoice_async(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(
            command,
            "invoices.recalculate",
            "invoice",
            "invoices.recalculate.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgInvoiceRepository::recalculate_invoice_tx(tx, p.invoice_id.into())
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
}
