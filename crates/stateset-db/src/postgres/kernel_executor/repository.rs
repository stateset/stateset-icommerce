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
    /// Execute `suppliers.create` under the configured kernel policy.
    pub async fn execute_create_supplier_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateSupplier>,
    ) -> Result<ExecutionReceipt<stateset_core::Supplier>> {
        self.repository_step(
            command,
            "suppliers.create",
            "supplier",
            "suppliers.create.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPurchaseOrderRepository::create_supplier_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.create` under the configured kernel policy.
    pub async fn execute_create_purchase_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePurchaseOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_money_step(
            command,
            "procurement.create",
            "purchase_order",
            "procurement.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPurchaseOrderRepository::create_tx(tx, p.clone()).await?;
                let (amount, currency) = (result.total, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `procurement.submit` under the configured kernel policy.
    pub async fn execute_submit_purchase_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.submit",
            "purchase_order",
            "procurement.submit.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPurchaseOrderRepository::update_status_tx(
                    tx,
                    p.purchase_order_id.into_uuid(),
                    stateset_core::PurchaseOrderStatus::PendingApproval,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.approve` under the configured kernel policy.
    pub async fn execute_approve_purchase_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.approve",
            "purchase_order",
            "procurement.approve.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPurchaseOrderRepository::approve_tx(
                    tx,
                    p.purchase_order_id.into_uuid(),
                    &command.principal.id,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.send` under the configured kernel policy.
    pub async fn execute_send_purchase_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.send",
            "purchase_order",
            "procurement.send.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPurchaseOrderRepository::send_tx(tx, p.purchase_order_id.into_uuid())
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.cancel` under the configured kernel policy.
    pub async fn execute_cancel_purchase_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.cancel",
            "purchase_order",
            "procurement.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPurchaseOrderRepository::update_status_tx(
                    tx,
                    p.purchase_order_id.into_uuid(),
                    stateset_core::PurchaseOrderStatus::Cancelled,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.receive` under the configured kernel policy.
    pub async fn execute_receive_purchase_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReceiveProcurementOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.receive",
            "purchase_order",
            "procurement.receive.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPurchaseOrderRepository::receive_tx(
                    tx,
                    p.purchase_order_id.into_uuid(),
                    p.receipt.clone(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `suppliers.update` under the configured kernel policy.
    pub async fn execute_update_supplier_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSupplier>,
    ) -> Result<ExecutionReceipt<stateset_core::Supplier>> {
        self.repository_step(
            command,
            "suppliers.update",
            "supplier",
            "suppliers.update.v1",
            async |tx| {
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
                let result = db::PgPurchaseOrderRepository::update_supplier_tx(
                    tx,
                    p.supplier_id,
                    p.changes.clone(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.update` under the configured kernel policy.
    pub async fn execute_update_purchase_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangePurchaseOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.update",
            "purchase_order",
            "procurement.update.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.tax_amount.is_some_and(|v| v < rust_decimal::Decimal::ZERO)
                    || p.changes.shipping_cost.is_some_and(|v| v < rust_decimal::Decimal::ZERO)
                    || p.changes.discount_amount.is_some_and(|v| v < rust_decimal::Decimal::ZERO)
                {
                    return Err(CommerceError::ValidationError(
                        "Purchase order amounts cannot be negative".into(),
                    ));
                }
                let result = db::PgPurchaseOrderRepository::update_tx(
                    tx,
                    p.purchase_order_id.into_uuid(),
                    p.changes.clone(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.acknowledge` under the configured kernel policy.
    pub async fn execute_acknowledge_purchase_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::AcknowledgePurchaseOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.acknowledge",
            "purchase_order",
            "procurement.acknowledge.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPurchaseOrderRepository::acknowledge_tx(
                    tx,
                    p.purchase_order_id.into_uuid(),
                    p.supplier_reference.as_deref(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.hold` under the configured kernel policy.
    pub async fn execute_hold_purchase_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.hold",
            "purchase_order",
            "procurement.hold.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPurchaseOrderRepository::update_status_tx(
                    tx,
                    p.purchase_order_id.into_uuid(),
                    stateset_core::PurchaseOrderStatus::OnHold,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.complete` under the configured kernel policy.
    pub async fn execute_complete_purchase_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrder>> {
        self.repository_step(
            command,
            "procurement.complete",
            "purchase_order",
            "procurement.complete.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPurchaseOrderRepository::update_status_tx(
                    tx,
                    p.purchase_order_id.into_uuid(),
                    stateset_core::PurchaseOrderStatus::Completed,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.item.add` under the configured kernel policy.
    pub async fn execute_add_purchase_order_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddPurchaseOrderItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrderItem>> {
        self.repository_step(
            command,
            "procurement.item.add",
            "purchase_order",
            "procurement.item.add.v1",
            async |tx| {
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
                let result = db::PgPurchaseOrderRepository::add_item_tx(
                    tx,
                    p.purchase_order_id.into_uuid(),
                    p.item.clone(),
                )
                .await?;
                Ok((result.purchase_order_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.item.update` under the configured kernel policy.
    pub async fn execute_update_purchase_order_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::UpdatePurchaseOrderItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::PurchaseOrderItem>> {
        self.repository_step(
            command,
            "procurement.item.update",
            "purchase_order",
            "procurement.item.update.v1",
            async |tx| {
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
                let result =
                    db::PgPurchaseOrderRepository::update_item_tx(tx, p.item_id, p.item.clone())
                        .await?;
                Ok((result.purchase_order_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `procurement.item.remove` under the configured kernel policy.
    pub async fn execute_remove_purchase_order_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::PurchaseOrderItemTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "procurement.item.remove",
            "purchase_order",
            "procurement.item.remove.v1",
            async |tx| {
                let p = &command.payload;
                let po_id = db::PgPurchaseOrderRepository::remove_item_tx(tx, p.item_id).await?;
                Ok((po_id.to_string(), p.item_id))
            },
        )
        .await
    }
    /// Execute `channels.create` under the configured kernel policy.
    pub async fn execute_create_channel_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateChannel>,
    ) -> Result<ExecutionReceipt<stateset_core::Channel>> {
        self.repository_step(
            command,
            "channels.create",
            "channel",
            "channels.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgChannelRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `channels.update` under the configured kernel policy.
    pub async fn execute_update_channel_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeChannel>,
    ) -> Result<ExecutionReceipt<stateset_core::Channel>> {
        self.repository_step(
            command,
            "channels.update",
            "channel",
            "channels.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgChannelRepository::update_tx(tx, p.id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `channels.delete` under the configured kernel policy.
    pub async fn execute_delete_channel_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChannelTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::ChannelId>> {
        self.repository_step(
            command,
            "channels.delete",
            "channel",
            "channels.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgChannelRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `channels.lock.set` under the configured kernel policy.
    pub async fn execute_set_channel_lock_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetChannelLock>,
    ) -> Result<ExecutionReceipt<stateset_core::Channel>> {
        self.repository_step(
            command,
            "channels.lock.set",
            "channel",
            "channels.lock.set.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgChannelRepository::set_lock_tx(tx, p.id, p.locked).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `price_levels.create` under the configured kernel policy.
    pub async fn execute_create_price_level_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePriceLevel>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceLevel>> {
        self.repository_step(
            command,
            "price_levels.create",
            "price_level",
            "price_levels.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPriceLevelRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `price_levels.update` under the configured kernel policy.
    pub async fn execute_update_price_level_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangePriceLevel>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceLevel>> {
        self.repository_step(
            command,
            "price_levels.update",
            "price_level",
            "price_levels.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPriceLevelRepository::update_tx(tx, p.id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `price_levels.delete` under the configured kernel policy.
    pub async fn execute_delete_price_level_async(
        &self,
        command: &CommandEnvelope<stateset_core::PriceLevelTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceLevelId>> {
        self.repository_step(
            command,
            "price_levels.delete",
            "price_level",
            "price_levels.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgPriceLevelRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `price_levels.entry.set` under the configured kernel policy.
    pub async fn execute_set_price_level_entry_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetPriceLevelEntry>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceLevelEntry>> {
        self.repository_step(
            command,
            "price_levels.entry.set",
            "price_level",
            "price_levels.entry.set.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPriceLevelRepository::set_entry_tx(tx, p.id, p.product_id, p.price)
                        .await?;
                Ok((format!("{}/{}", p.id, p.product_id), result))
            },
        )
        .await
    }

    /// Execute `price_levels.entry.delete` under the configured kernel policy.
    pub async fn execute_delete_price_level_entry_async(
        &self,
        command: &CommandEnvelope<stateset_core::DeletePriceLevelEntry>,
    ) -> Result<ExecutionReceipt<String>> {
        self.repository_step(
            command,
            "price_levels.entry.delete",
            "price_level",
            "price_levels.entry.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgPriceLevelRepository::delete_entry_tx(tx, p.id, p.product_id).await?;
                let result = format!("{}/{}", p.id, p.product_id);
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `price_schedules.create` under the configured kernel policy.
    pub async fn execute_create_price_schedule_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePriceSchedule>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceSchedule>> {
        self.repository_step(
            command,
            "price_schedules.create",
            "price_schedule",
            "price_schedules.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPriceScheduleRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `price_schedules.update` under the configured kernel policy.
    pub async fn execute_update_price_schedule_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangePriceSchedule>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceSchedule>> {
        self.repository_step(
            command,
            "price_schedules.update",
            "price_schedule",
            "price_schedules.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPriceScheduleRepository::update_tx(tx, p.id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `price_schedules.delete` under the configured kernel policy.
    pub async fn execute_delete_price_schedule_async(
        &self,
        command: &CommandEnvelope<stateset_core::PriceScheduleTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceScheduleId>> {
        self.repository_step(
            command,
            "price_schedules.delete",
            "price_schedule",
            "price_schedules.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgPriceScheduleRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `price_schedules.entry.set` under the configured kernel policy.
    pub async fn execute_set_price_schedule_entry_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetPriceScheduleEntry>,
    ) -> Result<ExecutionReceipt<stateset_core::PriceScheduleEntry>> {
        self.repository_step(
            command,
            "price_schedules.entry.set",
            "price_schedule",
            "price_schedules.entry.set.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPriceScheduleRepository::set_entry_tx(tx, p.id, p.product_id, p.price)
                        .await?;
                Ok((format!("{}/{}", p.id, p.product_id), result))
            },
        )
        .await
    }

    /// Execute `price_schedules.entry.delete` under the configured kernel policy.
    pub async fn execute_delete_price_schedule_entry_async(
        &self,
        command: &CommandEnvelope<stateset_core::DeletePriceScheduleEntry>,
    ) -> Result<ExecutionReceipt<String>> {
        self.repository_step(
            command,
            "price_schedules.entry.delete",
            "price_schedule",
            "price_schedules.entry.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgPriceScheduleRepository::delete_entry_tx(tx, p.id, p.product_id).await?;
                let result = format!("{}/{}", p.id, p.product_id);
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `integration_mappings.create` under the configured kernel policy.
    pub async fn execute_create_integration_mapping_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateIntegrationMapping>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationMapping>> {
        self.repository_step(
            command,
            "integration_mappings.create",
            "integration_mapping",
            "integration_mappings.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgIntegrationMappingRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `integration_mappings.update` under the configured kernel policy.
    pub async fn execute_update_integration_mapping_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeIntegrationMapping>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationMapping>> {
        self.repository_step(
            command,
            "integration_mappings.update",
            "integration_mapping",
            "integration_mappings.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgIntegrationMappingRepository::update_tx(tx, p.id, p.changes.clone())
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `integration_mappings.delete` under the configured kernel policy.
    pub async fn execute_delete_integration_mapping_async(
        &self,
        command: &CommandEnvelope<stateset_core::IntegrationMappingTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationMappingId>> {
        self.repository_step(
            command,
            "integration_mappings.delete",
            "integration_mapping",
            "integration_mappings.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgIntegrationMappingRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `integration_mappings.bulk_upsert` under the configured kernel policy.
    pub async fn execute_bulk_upsert_integration_mappings_async(
        &self,
        command: &CommandEnvelope<stateset_core::BulkIntegrationMapping>,
    ) -> Result<ExecutionReceipt<u64>> {
        self.repository_step(
            command,
            "integration_mappings.bulk_upsert",
            "integration_mapping",
            "integration_mappings.bulk_upsert.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgIntegrationMappingRepository::bulk_upsert_tx(tx, p.items.clone()).await?;
                Ok((command.command_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `integration_field_mappings.create` under the configured kernel policy.
    pub async fn execute_create_integration_field_mapping_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateIntegrationFieldMapping>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationFieldMapping>> {
        self.repository_step(
            command,
            "integration_field_mappings.create",
            "integration_field_mapping",
            "integration_field_mappings.create.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgIntegrationFieldMappingRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `integration_field_mappings.update` under the configured kernel policy.
    pub async fn execute_update_integration_field_mapping_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeIntegrationFieldMapping>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationFieldMapping>> {
        self.repository_step(
            command,
            "integration_field_mappings.update",
            "integration_field_mapping",
            "integration_field_mappings.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgIntegrationFieldMappingRepository::update_tx(tx, p.id, p.changes.clone())
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `integration_field_mappings.delete` under the configured kernel policy.
    pub async fn execute_delete_integration_field_mapping_async(
        &self,
        command: &CommandEnvelope<stateset_core::IntegrationFieldMappingTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::IntegrationFieldMappingId>> {
        self.repository_step(
            command,
            "integration_field_mappings.delete",
            "integration_field_mapping",
            "integration_field_mappings.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgIntegrationFieldMappingRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `integration_field_mappings.bulk_create` under the configured kernel policy.
    pub async fn execute_bulk_create_integration_field_mappings_async(
        &self,
        command: &CommandEnvelope<stateset_core::BulkIntegrationFieldMapping>,
    ) -> Result<ExecutionReceipt<u64>> {
        self.repository_step(
            command,
            "integration_field_mappings.bulk_create",
            "integration_field_mapping",
            "integration_field_mappings.bulk_create.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgIntegrationFieldMappingRepository::bulk_create_tx(tx, p.items.clone())
                        .await?;
                Ok((command.command_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `integration_field_mappings.bulk_delete` under the configured kernel policy.
    pub async fn execute_bulk_delete_integration_field_mappings_async(
        &self,
        command: &CommandEnvelope<stateset_core::DeleteFieldMappings>,
    ) -> Result<ExecutionReceipt<u64>> {
        self.repository_step(
            command,
            "integration_field_mappings.bulk_delete",
            "integration_field_mapping",
            "integration_field_mappings.bulk_delete.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgIntegrationFieldMappingRepository::bulk_delete_tx(tx, p.ids.clone())
                        .await?;
                Ok((command.command_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `supplier_skus.create` under the configured kernel policy.
    pub async fn execute_create_supplier_sku_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateSupplierSku>,
    ) -> Result<ExecutionReceipt<stateset_core::SupplierSku>> {
        self.repository_step(
            command,
            "supplier_skus.create",
            "supplier_sku",
            "supplier_skus.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgSupplierSkuRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `supplier_skus.update` under the configured kernel policy.
    pub async fn execute_update_supplier_sku_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSupplierSku>,
    ) -> Result<ExecutionReceipt<stateset_core::SupplierSku>> {
        self.repository_step(
            command,
            "supplier_skus.update",
            "supplier_sku",
            "supplier_skus.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgSupplierSkuRepository::update_tx(tx, p.id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `supplier_skus.delete` under the configured kernel policy.
    pub async fn execute_delete_supplier_sku_async(
        &self,
        command: &CommandEnvelope<stateset_core::SupplierSkuTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::SupplierSkuId>> {
        self.repository_step(
            command,
            "supplier_skus.delete",
            "supplier_sku",
            "supplier_skus.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgSupplierSkuRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `supplier_skus.bulk_upsert` under the configured kernel policy.
    pub async fn execute_bulk_upsert_supplier_skus_async(
        &self,
        command: &CommandEnvelope<stateset_core::BulkSupplierSku>,
    ) -> Result<ExecutionReceipt<u64>> {
        self.repository_step(
            command,
            "supplier_skus.bulk_upsert",
            "supplier_sku",
            "supplier_skus.bulk_upsert.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgSupplierSkuRepository::bulk_upsert_tx(tx, p.supplier_id, p.items.clone())
                        .await?;
                Ok((p.supplier_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `units.class.create` under the configured kernel policy.
    pub async fn execute_create_unit_class_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateUnitClass>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitClass>> {
        self.repository_step(
            command,
            "units.class.create",
            "units_of_measure",
            "units.class.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgUnitOfMeasureRepository::create_class_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `units.class.delete` under the configured kernel policy.
    pub async fn execute_delete_unit_class_async(
        &self,
        command: &CommandEnvelope<stateset_core::UnitClassTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitClassId>> {
        self.repository_step(
            command,
            "units.class.delete",
            "units_of_measure",
            "units.class.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgUnitOfMeasureRepository::delete_class_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `units.unit.create` under the configured kernel policy.
    pub async fn execute_create_unit_of_measure_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateUnitOfMeasure>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitOfMeasure>> {
        self.repository_step(
            command,
            "units.unit.create",
            "units_of_measure",
            "units.unit.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgUnitOfMeasureRepository::create_uom_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `units.unit.set_base` under the configured kernel policy.
    pub async fn execute_set_base_unit_of_measure_async(
        &self,
        command: &CommandEnvelope<stateset_core::UnitOfMeasureTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitOfMeasure>> {
        self.repository_step(
            command,
            "units.unit.set_base",
            "units_of_measure",
            "units.unit.set_base.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgUnitOfMeasureRepository::set_base_uom_tx(tx, p.id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `units.unit.delete` under the configured kernel policy.
    pub async fn execute_delete_unit_of_measure_async(
        &self,
        command: &CommandEnvelope<stateset_core::UnitOfMeasureTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitOfMeasureId>> {
        self.repository_step(
            command,
            "units.unit.delete",
            "units_of_measure",
            "units.unit.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgUnitOfMeasureRepository::delete_uom_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `units.rule.create` under the configured kernel policy.
    pub async fn execute_create_unit_conversion_rule_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateUnitConversionRule>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitConversionRule>> {
        self.repository_step(
            command,
            "units.rule.create",
            "units_of_measure",
            "units.rule.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgUnitOfMeasureRepository::create_rule_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `units.rule.delete` under the configured kernel policy.
    pub async fn execute_delete_unit_conversion_rule_async(
        &self,
        command: &CommandEnvelope<stateset_core::UnitConversionRuleTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::UnitConversionRuleId>> {
        self.repository_step(
            command,
            "units.rule.delete",
            "units_of_measure",
            "units.rule.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgUnitOfMeasureRepository::delete_rule_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }
    /// Execute `companies.create` under the configured kernel policy.
    pub async fn execute_create_company_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCompany>,
    ) -> Result<ExecutionReceipt<stateset_core::Company>> {
        self.repository_step(
            command,
            "companies.create",
            "company",
            "companies.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgCompanyRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `companies.update` under the configured kernel policy.
    pub async fn execute_update_company_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCompany>,
    ) -> Result<ExecutionReceipt<stateset_core::Company>> {
        self.repository_step(
            command,
            "companies.update",
            "company",
            "companies.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgCompanyRepository::update_tx(tx, p.id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `companies.delete` under the configured kernel policy.
    pub async fn execute_delete_company_async(
        &self,
        command: &CommandEnvelope<stateset_core::CompanyTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CompanyId>> {
        self.repository_step(
            command,
            "companies.delete",
            "company",
            "companies.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgCompanyRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `companies.create_contact` under the configured kernel policy.
    pub async fn execute_create_company_contact_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateContact>,
    ) -> Result<ExecutionReceipt<stateset_core::Contact>> {
        self.repository_step(
            command,
            "companies.create_contact",
            "company",
            "companies.create_contact.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgCompanyRepository::create_contact_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `production_batches.create` under the configured kernel policy.
    pub async fn execute_create_production_batch_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateProductionBatch>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductionBatch>> {
        self.repository_step(
            command,
            "production_batches.create",
            "production_batch",
            "production_batches.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgProductionBatchRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `production_batches.update` under the configured kernel policy.
    pub async fn execute_update_production_batch_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeProductionBatch>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductionBatch>> {
        self.repository_step(
            command,
            "production_batches.update",
            "production_batch",
            "production_batches.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgProductionBatchRepository::update_tx(tx, p.id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `production_batches.delete` under the configured kernel policy.
    pub async fn execute_delete_production_batch_async(
        &self,
        command: &CommandEnvelope<stateset_core::ProductionBatchTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductionBatchId>> {
        self.repository_step(
            command,
            "production_batches.delete",
            "production_batch",
            "production_batches.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgProductionBatchRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `production_batches.add_work_orders` under the configured kernel policy.
    pub async fn execute_add_production_batch_work_orders_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddBatchWorkOrders>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductionBatch>> {
        self.repository_step(
            command,
            "production_batches.add_work_orders",
            "production_batch",
            "production_batches.add_work_orders.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgProductionBatchRepository::add_work_orders_tx(
                    tx,
                    p.id,
                    p.work_order_ids.clone(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `production_batches.remove_work_order` under the configured kernel policy.
    pub async fn execute_remove_production_batch_work_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::RemoveBatchWorkOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductionBatch>> {
        self.repository_step(
            command,
            "production_batches.remove_work_order",
            "production_batch",
            "production_batches.remove_work_order.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgProductionBatchRepository::remove_work_order_tx(
                    tx,
                    p.id,
                    p.work_order_id,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipping_zones.create` under the configured kernel policy.
    pub async fn execute_create_shipping_zone_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateShippingZone>,
    ) -> Result<ExecutionReceipt<stateset_core::ShippingZone>> {
        self.repository_step(
            command,
            "shipping_zones.create",
            "shipping_zone",
            "shipping_zones.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgShippingZoneRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipping_zones.update` under the configured kernel policy.
    pub async fn execute_update_shipping_zone_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeShippingZone>,
    ) -> Result<ExecutionReceipt<stateset_core::ShippingZone>> {
        self.repository_step(
            command,
            "shipping_zones.update",
            "shipping_zone",
            "shipping_zones.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgShippingZoneRepository::update_tx(tx, p.id.into(), p.changes.clone())
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `zone_shipping_methods.create` under the configured kernel policy.
    pub async fn execute_create_shipping_method_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateZoneShippingMethod>,
    ) -> Result<ExecutionReceipt<stateset_core::ZoneShippingMethod>> {
        self.repository_step(
            command,
            "zone_shipping_methods.create",
            "zone_shipping_method",
            "zone_shipping_methods.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgZoneShippingMethodRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `gift_cards.create` under the configured kernel policy.
    pub async fn execute_create_gift_card_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateGiftCard>,
    ) -> Result<ExecutionReceipt<stateset_core::GiftCard>> {
        self.repository_money_step(
            command,
            "gift_cards.create",
            "gift_card",
            "gift_cards.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgGiftCardRepository::create_tx(tx, p.clone()).await?;
                let (amount, currency) = (result.initial_balance, result.currency);
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
        .await
    }

    /// Execute `gift_cards.charge` under the configured kernel policy.
    pub async fn execute_charge_gift_card_async(
        &self,
        command: &CommandEnvelope<stateset_core::GiftCardAmount>,
    ) -> Result<ExecutionReceipt<stateset_core::GiftCardTransaction>> {
        self.repository_money_step(
            command,
            "gift_cards.charge",
            "gift_card",
            "gift_cards.charge.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgGiftCardRepository::charge_tx(tx, p.id, p.amount, p.reference_id.clone())
                        .await?;
                let currency_str: String =
                    sqlx::query_scalar("SELECT currency FROM gift_cards WHERE id = $1")
                        .bind(uuid::Uuid::from(p.id))
                        .fetch_one(tx.as_mut())
                        .await
                        .map_err(pg_err)?;
                let currency: stateset_core::CurrencyCode = currency_str.parse().map_err(|_| {
                    CommerceError::DatabaseError(format!(
                        "invalid gift card currency: {currency_str}"
                    ))
                })?;
                Ok((result.id.to_string(), result, p.amount, currency, None))
            },
        )
        .await
    }

    /// Execute `gift_cards.refund` under the configured kernel policy.
    pub async fn execute_refund_to_gift_card_async(
        &self,
        command: &CommandEnvelope<stateset_core::GiftCardAmount>,
    ) -> Result<ExecutionReceipt<stateset_core::GiftCardTransaction>> {
        self.repository_step(
            command,
            "gift_cards.refund",
            "gift_card",
            "gift_cards.refund.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgGiftCardRepository::refund_tx(tx, p.id, p.amount, p.reference_id.clone())
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `store_credits.apply` under the configured kernel policy.
    pub async fn execute_apply_store_credit_async(
        &self,
        command: &CommandEnvelope<stateset_core::StoreCreditAmount>,
    ) -> Result<ExecutionReceipt<stateset_core::StoreCreditTransaction>> {
        self.repository_money_step(
            command,
            "store_credits.apply",
            "store_credit",
            "store_credits.apply.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgStoreCreditRepository::apply_tx(
                    tx,
                    p.id.into(),
                    p.amount,
                    p.reference_id.clone(),
                )
                .await?;
                let (currency_str, customer_id): (String, uuid::Uuid) =
                    sqlx::query_as("SELECT currency, customer_id FROM store_credits WHERE id = $1")
                        .bind(uuid::Uuid::from(p.id))
                        .fetch_one(tx.as_mut())
                        .await
                        .map_err(pg_err)?;
                let currency: stateset_core::CurrencyCode = currency_str.parse().map_err(|_| {
                    CommerceError::DatabaseError(format!(
                        "invalid store credit currency: {currency_str}"
                    ))
                })?;
                let counterparty = Some(format!("customer:{customer_id}"));
                Ok((result.id.to_string(), result, p.amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `gift_cards.disable` under the configured kernel policy.
    pub async fn execute_disable_gift_card_async(
        &self,
        command: &CommandEnvelope<stateset_core::GiftCardTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::GiftCard>> {
        self.repository_step(
            command,
            "gift_cards.disable",
            "gift_card",
            "gift_cards.disable.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgGiftCardRepository::disable_tx(tx, p.id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `store_credits.create` under the configured kernel policy.
    pub async fn execute_create_store_credit_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateStoreCredit>,
    ) -> Result<ExecutionReceipt<stateset_core::StoreCredit>> {
        self.repository_money_step(
            command,
            "store_credits.create",
            "store_credit",
            "store_credits.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgStoreCreditRepository::create_tx(tx, p.clone()).await?;
                let (amount, currency) = (result.original_balance, result.currency);
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `store_credits.adjust` under the configured kernel policy.
    pub async fn execute_adjust_store_credit_async(
        &self,
        command: &CommandEnvelope<stateset_core::AdjustCustomerCredit>,
    ) -> Result<ExecutionReceipt<stateset_core::StoreCredit>> {
        self.repository_step(
            command,
            "store_credits.adjust",
            "store_credit",
            "store_credits.adjust.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgStoreCreditRepository::adjust_tx(tx, p.id.into(), p.changes.clone())
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `stock_snapshots.capture` under the configured kernel policy.
    pub async fn execute_capture_stock_snapshot_async(
        &self,
        command: &CommandEnvelope<stateset_core::CaptureStockSnapshot>,
    ) -> Result<ExecutionReceipt<stateset_core::StockSnapshot>> {
        self.repository_step(
            command,
            "stock_snapshots.capture",
            "stock_snapshot",
            "stock_snapshots.capture.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgStockSnapshotRepository::capture_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `stock_snapshots.delete` under the configured kernel policy.
    pub async fn execute_delete_stock_snapshot_async(
        &self,
        command: &CommandEnvelope<stateset_core::StockSnapshotTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::StockSnapshotId>> {
        self.repository_step(
            command,
            "stock_snapshots.delete",
            "stock_snapshot",
            "stock_snapshots.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgStockSnapshotRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `topology_snapshots.delete` under the configured kernel policy.
    pub async fn execute_delete_topology_snapshot_async(
        &self,
        command: &CommandEnvelope<stateset_core::TopologySnapshotTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::TopologySnapshotId>> {
        self.repository_step(
            command,
            "topology_snapshots.delete",
            "topology_snapshot",
            "topology_snapshots.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgTopologySnapshotRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `search_configs.delete` under the configured kernel policy.
    pub async fn execute_delete_search_config_async(
        &self,
        command: &CommandEnvelope<stateset_core::SearchConfigTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::SearchConfigId>> {
        self.repository_step(
            command,
            "search_configs.delete",
            "search_config",
            "search_configs.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgSearchConfigRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `topology_snapshots.capture` under the configured kernel policy.
    pub async fn execute_capture_topology_snapshot_async(
        &self,
        command: &CommandEnvelope<stateset_core::CaptureTopologyMetrics>,
    ) -> Result<ExecutionReceipt<stateset_core::TopologySnapshot>> {
        self.repository_step(
            command,
            "topology_snapshots.capture",
            "topology_snapshot",
            "topology_snapshots.capture.v1",
            async |tx| {
                let p = &command.payload;
                let input = p.to_snapshot()?;
                let result = db::PgTopologySnapshotRepository::capture_tx(tx, input).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `activity_logs.record` under the configured kernel policy.
    pub async fn execute_record_activity_async(
        &self,
        command: &CommandEnvelope<stateset_core::RecordSubjectActivity>,
    ) -> Result<ExecutionReceipt<stateset_core::ActivityLogEntry>> {
        self.repository_step(
            command,
            "activity_logs.record",
            "activity_log",
            "activity_logs.record.v1",
            async |tx| {
                let p = &command.payload;
                let input = p.for_principal(&command.principal);
                let result = db::PgActivityLogRepository::record_tx(tx, input).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `segments.create` under the configured kernel policy.
    pub async fn execute_create_segment_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateSegment>,
    ) -> Result<ExecutionReceipt<stateset_core::Segment>> {
        self.repository_step(
            command,
            "segments.create",
            "segment",
            "segments.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgSegmentRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `segments.update` under the configured kernel policy.
    pub async fn execute_update_segment_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSegment>,
    ) -> Result<ExecutionReceipt<stateset_core::Segment>> {
        self.repository_step(
            command,
            "segments.update",
            "segment",
            "segments.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgSegmentRepository::update_tx(tx, p.id.into(), p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `search_configs.create` under the configured kernel policy.
    pub async fn execute_create_search_config_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateSearchConfig>,
    ) -> Result<ExecutionReceipt<stateset_core::SearchConfig>> {
        self.repository_step(
            command,
            "search_configs.create",
            "search_config",
            "search_configs.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgSearchConfigRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `search_configs.update` under the configured kernel policy.
    pub async fn execute_update_search_config_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSearchConfig>,
    ) -> Result<ExecutionReceipt<stateset_core::SearchConfig>> {
        self.repository_step(
            command,
            "search_configs.update",
            "search_config",
            "search_configs.update.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.is_active.is_some() {
                    return Err(CommerceError::ValidationError(
                        "Changing activation requires search_configs.update_activation".into(),
                    ));
                }
                let result =
                    db::PgSearchConfigRepository::update_tx(tx, p.id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `search_configs.update_activation` under the configured kernel policy.
    pub async fn execute_update_search_activation_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSearchConfig>,
    ) -> Result<ExecutionReceipt<stateset_core::SearchConfig>> {
        self.repository_step(
            command,
            "search_configs.update_activation",
            "search_config",
            "search_configs.update_activation.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.is_active.is_none() {
                    return Err(CommerceError::ValidationError(
                        "An activation change is required".into(),
                    ));
                }
                let result =
                    db::PgSearchConfigRepository::update_tx(tx, p.id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `search_configs.set_active` under the configured kernel policy.
    pub async fn execute_set_active_search_config_async(
        &self,
        command: &CommandEnvelope<stateset_core::SearchConfigTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::SearchConfig>> {
        self.repository_step(
            command,
            "search_configs.set_active",
            "search_config",
            "search_configs.set_active.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgSearchConfigRepository::set_active_tx(tx, p.id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
    /// Execute `prepayments.create` under the configured kernel policy.
    pub async fn execute_create_prepayment_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePrepayment>,
    ) -> Result<ExecutionReceipt<stateset_core::Prepayment>> {
        self.repository_money_step(
            command,
            "prepayments.create",
            "prepayment",
            "prepayments.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPrepaymentRepository::create_tx(tx, p.clone()).await?;
                let (amount, currency) = (result.amount, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `prepayments.apply` under the configured kernel policy.
    pub async fn execute_apply_prepayment_async(
        &self,
        command: &CommandEnvelope<stateset_core::ApplyPrepaymentAmount>,
    ) -> Result<ExecutionReceipt<stateset_core::Prepayment>> {
        self.repository_money_step(
            command,
            "prepayments.apply",
            "prepayment",
            "prepayments.apply.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPrepaymentRepository::apply_tx(tx, p.id, p.changes.clone()).await?;
                let (amount, currency) = (p.changes.amount, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `prepayments.reverse_application` under the configured kernel policy.
    pub async fn execute_reverse_prepayment_application_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReversePrepaymentApplication>,
    ) -> Result<ExecutionReceipt<stateset_core::Prepayment>> {
        self.repository_step(
            command,
            "prepayments.reverse_application",
            "prepayment",
            "prepayments.reverse_application.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPrepaymentRepository::reverse_application_tx(tx, p.id, p.application_id)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `prepayments.refund` under the configured kernel policy.
    pub async fn execute_refund_prepayment_async(
        &self,
        command: &CommandEnvelope<stateset_core::PrepaymentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Prepayment>> {
        self.repository_step(
            command,
            "prepayments.refund",
            "prepayment",
            "prepayments.refund.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPrepaymentRepository::refund_tx(tx, p.id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `vendor_credits.create` under the configured kernel policy.
    pub async fn execute_create_vendor_credit_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateVendorCredit>,
    ) -> Result<ExecutionReceipt<stateset_core::VendorCredit>> {
        self.repository_money_step(
            command,
            "vendor_credits.create",
            "vendor_credit",
            "vendor_credits.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgVendorCreditRepository::create_tx(tx, p.clone()).await?;
                let (amount, currency) = (result.amount, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `vendor_credits.apply` under the configured kernel policy.
    pub async fn execute_apply_vendor_credit_async(
        &self,
        command: &CommandEnvelope<stateset_core::ApplyVendorCreditAmount>,
    ) -> Result<ExecutionReceipt<stateset_core::VendorCredit>> {
        self.repository_money_step(
            command,
            "vendor_credits.apply",
            "vendor_credit",
            "vendor_credits.apply.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgVendorCreditRepository::apply_tx(tx, p.id, p.changes.clone()).await?;
                let (amount, currency) = (p.changes.amount, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `vendor_credits.reverse_application` under the configured kernel policy.
    pub async fn execute_reverse_vendor_credit_application_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReverseVendorCreditApplication>,
    ) -> Result<ExecutionReceipt<stateset_core::VendorCredit>> {
        self.repository_step(
            command,
            "vendor_credits.reverse_application",
            "vendor_credit",
            "vendor_credits.reverse_application.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgVendorCreditRepository::reverse_application_tx(
                    tx,
                    p.id,
                    p.application_id,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `vendor_credits.cancel` under the configured kernel policy.
    pub async fn execute_cancel_vendor_credit_async(
        &self,
        command: &CommandEnvelope<stateset_core::VendorCreditTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::VendorCredit>> {
        self.repository_step(
            command,
            "vendor_credits.cancel",
            "vendor_credit",
            "vendor_credits.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgVendorCreditRepository::cancel_tx(tx, p.id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `payment_obligations.create` under the configured kernel policy.
    pub async fn execute_create_payment_obligation_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePaymentObligation>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentObligation>> {
        self.repository_money_step(
            command,
            "payment_obligations.create",
            "payment_obligation",
            "payment_obligations.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPaymentObligationRepository::create_tx(tx, p.clone()).await?;
                let (amount, currency) = (result.amount, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `payment_obligations.record_payment` under the configured kernel policy.
    pub async fn execute_record_payment_obligation_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::PayObligation>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentObligation>> {
        self.repository_money_step(
            command,
            "payment_obligations.record_payment",
            "payment_obligation",
            "payment_obligations.record_payment.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPaymentObligationRepository::record_payment_tx(tx, p.id, p.amount)
                        .await?;
                let (amount, currency) = (p.amount, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `payment_obligations.set_status` under the configured kernel policy.
    pub async fn execute_set_payment_obligation_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetObligationStatus>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentObligation>> {
        self.repository_step(
            command,
            "payment_obligations.set_status",
            "payment_obligation",
            "payment_obligations.set_status.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPaymentObligationRepository::set_status_tx(tx, p.id, p.status).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `payment_obligations.link_bill` under the configured kernel policy.
    pub async fn execute_link_payment_obligation_bill_async(
        &self,
        command: &CommandEnvelope<stateset_core::LinkObligationBill>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentObligation>> {
        self.repository_step(
            command,
            "payment_obligations.link_bill",
            "payment_obligation",
            "payment_obligations.link_bill.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPaymentObligationRepository::link_bill_tx(tx, p.id, p.bill_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `edi_documents.create` under the configured kernel policy.
    pub async fn execute_create_edi_document_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateEdiDocument>,
    ) -> Result<ExecutionReceipt<stateset_core::EdiDocument>> {
        self.repository_step(
            command,
            "edi_documents.create",
            "edi_document",
            "edi_documents.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgEdiDocumentRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `edi_documents.set_status` under the configured kernel policy.
    pub async fn execute_set_edi_document_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetEdiStatus>,
    ) -> Result<ExecutionReceipt<stateset_core::EdiDocument>> {
        self.repository_step(
            command,
            "edi_documents.set_status",
            "edi_document",
            "edi_documents.set_status.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgEdiDocumentRepository::set_status_tx(
                    tx,
                    p.id,
                    p.status,
                    p.error_message.clone(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `vendor_returns.create` under the configured kernel policy.
    pub async fn execute_create_vendor_return_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateVendorReturn>,
    ) -> Result<ExecutionReceipt<stateset_core::VendorReturn>> {
        self.repository_step(
            command,
            "vendor_returns.create",
            "vendor_return",
            "vendor_returns.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgVendorReturnRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `vendor_returns.submit` under the configured kernel policy.
    pub async fn execute_submit_vendor_return_async(
        &self,
        command: &CommandEnvelope<stateset_core::VendorReturnTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::VendorReturn>> {
        self.repository_step(
            command,
            "vendor_returns.submit",
            "vendor_return",
            "vendor_returns.submit.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgVendorReturnRepository::submit_tx(tx, p.id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `vendor_returns.cancel` under the configured kernel policy.
    pub async fn execute_cancel_vendor_return_async(
        &self,
        command: &CommandEnvelope<stateset_core::VendorReturnTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::VendorReturn>> {
        self.repository_step(
            command,
            "vendor_returns.cancel",
            "vendor_return",
            "vendor_returns.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgVendorReturnRepository::cancel_tx(tx, p.id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `vendor_returns.process` under the configured kernel policy.
    pub async fn execute_process_vendor_return_async(
        &self,
        command: &CommandEnvelope<stateset_core::ProcessVendorReturn>,
    ) -> Result<ExecutionReceipt<stateset_core::VendorReturn>> {
        self.repository_step(
            command,
            "vendor_returns.process",
            "vendor_return",
            "vendor_returns.process.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgVendorReturnRepository::process_tx(tx, p.id, p.generate_credit).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `purgatory.ingest` under the configured kernel policy.
    pub async fn execute_ingest_purgatory_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::IngestOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::PurgatoryOrder>> {
        self.repository_step(
            command,
            "purgatory.ingest",
            "purgatory_order",
            "purgatory.ingest.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPurgatoryRepository::ingest_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `purgatory.map_line` under the configured kernel policy.
    pub async fn execute_map_purgatory_line_async(
        &self,
        command: &CommandEnvelope<stateset_core::MapIncomingOrderLine>,
    ) -> Result<ExecutionReceipt<stateset_core::PurgatoryOrder>> {
        self.repository_step(
            command,
            "purgatory.map_line",
            "purgatory_order",
            "purgatory.map_line.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgPurgatoryRepository::map_line_tx(tx, p.id, p.line_id, p.changes.clone())
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `purgatory.post` under the configured kernel policy.
    pub async fn execute_post_purgatory_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::PurgatoryOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurgatoryOrder>> {
        self.repository_step(
            command,
            "purgatory.post",
            "purgatory_order",
            "purgatory.post.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgPurgatoryRepository::post_tx(tx, p.id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `purgatory.delete` under the configured kernel policy.
    pub async fn execute_delete_purgatory_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::PurgatoryOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PurgatoryOrderId>> {
        self.repository_step(
            command,
            "purgatory.delete",
            "purgatory_order",
            "purgatory.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgPurgatoryRepository::delete_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fraud.create_rule` under the configured kernel policy.
    pub async fn execute_create_fraud_rule_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateFraudRule>,
    ) -> Result<ExecutionReceipt<stateset_core::FraudRule>> {
        self.repository_step(
            command,
            "fraud.create_rule",
            "fraud",
            "fraud.create_rule.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFraudRepository::create_rule_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fraud.update_rule` under the configured kernel policy.
    pub async fn execute_update_fraud_rule_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeFraudRule>,
    ) -> Result<ExecutionReceipt<stateset_core::FraudRule>> {
        self.repository_step(
            command,
            "fraud.update_rule",
            "fraud",
            "fraud.update_rule.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgFraudRepository::update_rule_tx(tx, p.id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fraud.create_assessment` under the configured kernel policy.
    pub async fn execute_assess_order_fraud_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateFraudAssessment>,
    ) -> Result<ExecutionReceipt<stateset_core::FraudAssessment>> {
        self.repository_step(
            command,
            "fraud.create_assessment",
            "fraud",
            "fraud.create_assessment.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFraudRepository::create_assessment_tx(tx, p.clone()).await?;
                Ok((result.order_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `fraud.review_assessment` under the configured kernel policy.
    pub async fn execute_review_flagged_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::ReviewFlaggedOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::FraudAssessment>> {
        self.repository_step(
            command,
            "fraud.review_assessment",
            "fraud",
            "fraud.review_assessment.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgFraudRepository::review_assessment_tx(
                    tx,
                    p.order_id,
                    p.decision,
                    command.principal.id.clone(),
                    p.notes.clone(),
                )
                .await?;
                Ok((result.order_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `wishlists.create` under the configured kernel policy.
    pub async fn execute_create_wishlist_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWishlist>,
    ) -> Result<ExecutionReceipt<stateset_core::Wishlist>> {
        self.repository_step(
            command,
            "wishlists.create",
            "wishlist",
            "wishlists.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgWishlistRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `wishlists.add_item` under the configured kernel policy.
    pub async fn execute_add_to_wishlist_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddSavedProduct>,
    ) -> Result<ExecutionReceipt<stateset_core::WishlistItem>> {
        self.repository_step(
            command,
            "wishlists.add_item",
            "wishlist",
            "wishlists.add_item.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgWishlistRepository::add_item_tx(tx, p.id.into_uuid(), p.changes.clone())
                        .await?;
                Ok((p.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `wishlists.remove_item` under the configured kernel policy.
    pub async fn execute_remove_from_wishlist_async(
        &self,
        command: &CommandEnvelope<stateset_core::RemoveSavedProduct>,
    ) -> Result<ExecutionReceipt<stateset_core::WishlistId>> {
        self.repository_step(
            command,
            "wishlists.remove_item",
            "wishlist",
            "wishlists.remove_item.v1",
            async |tx| {
                let p = &command.payload;
                db::PgWishlistRepository::remove_item_tx(
                    tx,
                    p.id.into_uuid(),
                    p.product_id.into_uuid(),
                )
                .await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `rewards.create` under the configured kernel policy.
    pub async fn execute_create_reward_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateReward>,
    ) -> Result<ExecutionReceipt<stateset_core::Reward>> {
        self.repository_step(command, "rewards.create", "reward", "rewards.create.v1", async |tx| {
            let p = &command.payload;
            let result = db::PgRewardRepository::create_tx(tx, p.clone()).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `loyalty.create` under the configured kernel policy.
    pub async fn execute_create_loyalty_program_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateLoyaltyProgram>,
    ) -> Result<ExecutionReceipt<stateset_core::LoyaltyProgram>> {
        self.repository_step(
            command,
            "loyalty.create",
            "loyalty_account",
            "loyalty.create.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgLoyaltyProgramRepository::create_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `loyalty.enroll` under the configured kernel policy.
    pub async fn execute_enroll_customer_async(
        &self,
        command: &CommandEnvelope<stateset_core::EnrollCustomer>,
    ) -> Result<ExecutionReceipt<stateset_core::LoyaltyAccount>> {
        self.repository_step(
            command,
            "loyalty.enroll",
            "loyalty_account",
            "loyalty.enroll.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgLoyaltyProgramRepository::enroll_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `loyalty.points.earn` under the configured kernel policy.
    pub async fn execute_earn_points_async(
        &self,
        command: &CommandEnvelope<stateset_core::EarnMemberPoints>,
    ) -> Result<ExecutionReceipt<stateset_core::LoyaltyTransaction>> {
        self.repository_step(command, "loyalty.points.earn", "loyalty_account", "loyalty.points.earn.v1", async |tx| {
            let p = &command.payload;
            if p.points <= 0 { return Err(CommerceError::ValidationError("Points must be positive".into())); }
            let account: uuid::Uuid = sqlx::query_scalar("SELECT id FROM loyalty_accounts WHERE customer_id = $1 AND program_id = $2 FOR UPDATE").bind(p.customer_id).bind(p.program_id).fetch_optional(tx.as_mut()).await.map_err(db::map_db_error)?.ok_or(CommerceError::NotFound)?;
            let input=stateset_core::AdjustPoints { account_id:account.into(), points:p.points, transaction_type:stateset_core::LoyaltyTransactionType::Earn,reference_id:p.reference_id.clone(),description:p.description.clone() };
            let result = db::PgLoyaltyProgramRepository::adjust_points_tx(tx, input).await?;
            Ok((result.id.to_string(), result))
        }).await
    }

    /// Execute `loyalty.points.redeem` under the configured kernel policy.
    pub async fn execute_redeem_points_async(
        &self,
        command: &CommandEnvelope<stateset_core::RedeemMemberPoints>,
    ) -> Result<ExecutionReceipt<stateset_core::LoyaltyTransaction>> {
        self.repository_step(command, "loyalty.points.redeem", "loyalty_account", "loyalty.points.redeem.v1", async |tx| {
            let p = &command.payload;
            if p.points <= 0 { return Err(CommerceError::ValidationError("Points must be positive".into())); }
            let account: uuid::Uuid = sqlx::query_scalar("SELECT id FROM loyalty_accounts WHERE customer_id = $1 AND program_id = $2 FOR UPDATE").bind(p.customer_id).bind(p.program_id).fetch_optional(tx.as_mut()).await.map_err(db::map_db_error)?.ok_or(CommerceError::NotFound)?;
            let mut description=p.description.clone();
            let mut reference_id=p.reference_id.clone();
            if let Some(id) = p.reward_id {
            let name:String = sqlx::query_scalar("SELECT name FROM rewards WHERE id = $1 AND program_id = $2 AND is_active AND points_cost = $3 FOR SHARE").bind(id).bind(p.program_id).bind(p.points).fetch_optional(tx.as_mut()).await.map_err(db::map_db_error)?.ok_or_else(|| CommerceError::ValidationError("Reward must be active in this program and match the redemption cost".into()))?;
            let reward = format!("reward {id} ({name})");
            description=Some(match description { Some(note)=>format!("{reward}: {note}"),None=>reward });
            reference_id.get_or_insert_with(|| id.to_string());
            }
            let input=stateset_core::AdjustPoints { account_id:account.into(), points:-p.points, transaction_type:stateset_core::LoyaltyTransactionType::Redeem,reference_id,description };
            let result = db::PgLoyaltyProgramRepository::adjust_points_tx(tx, input).await?;
            Ok((result.id.to_string(), result))
        }).await
    }

    /// Execute `reviews.create` under the configured kernel policy.
    pub async fn execute_create_review_async(
        &self,
        command: &CommandEnvelope<stateset_core::SubmitProductReview>,
    ) -> Result<ExecutionReceipt<stateset_core::Review>> {
        self.repository_step(command, "reviews.create", "review", "reviews.create.v1", async |tx| {
            let p = &command.payload;
            let verified_purchase = if let Some(id)=p.order_id {
                if !sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM orders o JOIN order_items i ON i.order_id=o.id WHERE o.id=$1 AND o.customer_id=$2 AND i.product_id=$3 AND o.payment_status IN ('paid','partially_refunded') AND o.status <> 'cancelled')").bind(id).bind(p.customer_id).bind(p.product_id).fetch_one(tx.as_mut()).await.map_err(db::map_db_error)? { return Err(CommerceError::ValidationError("The order does not establish a purchase by this customer".into())); } true
            } else { false };
            let input = stateset_core::CreateReview{ product_id:p.product_id, customer_id:p.customer_id, rating:p.rating, title:p.title.clone(),body:Some(p.body.clone()), verified_purchase };
            let result = db::PgReviewRepository::create_tx(tx, input).await?;
            Ok((result.id.to_string(), result))
        }).await
    }

    /// Execute `reviews.approve` under the configured kernel policy.
    pub async fn execute_approve_review_async(
        &self,
        command: &CommandEnvelope<stateset_core::ApproveProductReview>,
    ) -> Result<ExecutionReceipt<stateset_core::Review>> {
        self.repository_step(
            command,
            "reviews.approve",
            "review",
            "reviews.approve.v1",
            async |tx| {
                let p = &command.payload;
                let update = stateset_core::UpdateReview {
                    status: Some(stateset_core::ReviewStatus::Approved),
                    ..Default::default()
                };
                let result =
                    db::PgReviewRepository::update_tx(tx, p.id.into_uuid(), update).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `reviews.reject` under the configured kernel policy.
    pub async fn execute_reject_review_async(
        &self,
        command: &CommandEnvelope<stateset_core::RejectProductReview>,
    ) -> Result<ExecutionReceipt<stateset_core::Review>> {
        self.repository_step(command, "reviews.reject", "review", "reviews.reject.v1", async |tx| {
            let p = &command.payload;
            let update = stateset_core::UpdateReview {
                status: Some(stateset_core::ReviewStatus::Rejected),
                ..Default::default()
            };
            let result = db::PgReviewRepository::update_tx(tx, p.id.into_uuid(), update).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }

    /// Execute `reviews.flag` under the configured kernel policy.
    pub async fn execute_flag_review_async(
        &self,
        command: &CommandEnvelope<stateset_core::FlagProductReview>,
    ) -> Result<ExecutionReceipt<stateset_core::Review>> {
        self.repository_step(command, "reviews.flag", "review", "reviews.flag.v1", async |tx| {
            let p = &command.payload;
            let update = stateset_core::UpdateReview {
                status: Some(stateset_core::ReviewStatus::Flagged),
                ..Default::default()
            };
            db::PgReviewRepository::mark_reported_tx(tx, p.id.into_uuid()).await?;
            let result = db::PgReviewRepository::update_tx(tx, p.id.into_uuid(), update).await?;
            Ok((result.id.to_string(), result))
        })
        .await
    }
    /// Execute `carts.delete` under the configured kernel policy.
    pub async fn execute_delete_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CartId>> {
        self.repository_step(command, "carts.delete", "cart", "carts.delete.v1", async |tx| {
            let p = &command.payload;
            let repo = PgCartRepository::new(self.pool.clone());
            repo.delete_tx(tx, p.cart_id.into_uuid()).await?;
            let result = p.cart_id;
            Ok((p.cart_id.to_string(), result))
        })
        .await
    }

    /// Execute `carts.items.clear` under the configured kernel policy.
    pub async fn execute_clear_cart_items_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CartId>> {
        self.repository_step(
            command,
            "carts.items.clear",
            "cart",
            "carts.items.clear.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                repo.clear_items_tx(tx, p.cart_id.into_uuid()).await?;
                let result = p.cart_id;
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.discount.remove` under the configured kernel policy.
    pub async fn execute_remove_cart_discount_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.discount.remove",
            "cart",
            "carts.discount.remove.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.remove_discount_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.ready_for_payment` under the configured kernel policy.
    pub async fn execute_mark_cart_ready_for_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.ready_for_payment",
            "cart",
            "carts.ready_for_payment.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.mark_ready_for_payment_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.checkout.begin` under the configured kernel policy.
    pub async fn execute_begin_cart_checkout_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.checkout.begin",
            "cart",
            "carts.checkout.begin.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.begin_checkout_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.cancel` under the configured kernel policy.
    pub async fn execute_cancel_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.cancel", "cart", "carts.cancel.v1", async |tx| {
            let p = &command.payload;
            let repo = PgCartRepository::new(self.pool.clone());
            let result = repo.cancel_tx(tx, p.cart_id.into_uuid()).await?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
        .await
    }

    /// Execute `carts.abandon` under the configured kernel policy.
    pub async fn execute_abandon_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.abandon", "cart", "carts.abandon.v1", async |tx| {
            let p = &command.payload;
            let repo = PgCartRepository::new(self.pool.clone());
            let result = repo.abandon_tx(tx, p.cart_id.into_uuid()).await?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
        .await
    }

    /// Execute `carts.expire` under the configured kernel policy.
    pub async fn execute_expire_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.expire", "cart", "carts.expire.v1", async |tx| {
            let p = &command.payload;
            let repo = PgCartRepository::new(self.pool.clone());
            let result = repo.expire_tx(tx, p.cart_id.into_uuid()).await?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
        .await
    }

    /// Execute `carts.inventory.reserve` under the configured kernel policy.
    pub async fn execute_reserve_cart_inventory_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.inventory.reserve",
            "cart",
            "carts.inventory.reserve.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.reserve_inventory_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.inventory.release` under the configured kernel policy.
    pub async fn execute_release_cart_inventory_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.inventory.release",
            "cart",
            "carts.inventory.release.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.release_inventory_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.recalculate` under the configured kernel policy.
    pub async fn execute_recalculate_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.recalculate",
            "cart",
            "carts.recalculate.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.recalculate_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.item.update` under the configured kernel policy.
    pub async fn execute_update_cart_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartItemQuantity>,
    ) -> Result<ExecutionReceipt<stateset_core::CartItem>> {
        self.repository_quantity_step(
            command,
            "carts.item.update",
            "cart_item",
            "carts.item.update.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo
                    .update_item_tx(
                        tx,
                        p.item_id,
                        stateset_core::UpdateCartItem {
                            quantity: Some(p.quantity),
                            ..Default::default()
                        },
                    )
                    .await?;
                let observed_qty = Decimal::from(result.quantity);
                Ok((p.item_id.to_string(), result, observed_qty))
            },
        )
        .await
    }

    /// Execute `carts.item.remove` under the configured kernel policy.
    pub async fn execute_remove_cart_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartItemTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "carts.item.remove",
            "cart_item",
            "carts.item.remove.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                repo.remove_item_tx(tx, p.item_id).await?;
                let result = p.item_id;
                Ok((p.item_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.update` under the configured kernel policy.
    pub async fn execute_update_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.update", "cart", "carts.update.v1", async |tx| {
            let p = &command.payload;
            if p.coupon_code.is_some() {
                return Err(CommerceError::ValidationError(
                    "Coupon updates require carts.update_with_coupon".into(),
                ));
            }
            let repo = PgCartRepository::new(self.pool.clone());
            let result = repo.update_tx(tx, p.cart_id.into_uuid(), p.to_update()).await?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
        .await
    }

    /// Execute `carts.update_with_coupon` under the configured kernel policy.
    pub async fn execute_update_cart_with_coupon_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.update_with_coupon",
            "cart",
            "carts.update_with_coupon.v1",
            async |tx| {
                let p = &command.payload;
                let coupon = p.coupon_code.as_deref().ok_or_else(|| {
                    CommerceError::ValidationError("A coupon code is required".into())
                })?;
                let repo = PgCartRepository::new(self.pool.clone());
                repo.update_tx(tx, p.cart_id.into_uuid(), p.to_update()).await?;
                let result = repo.apply_discount_in_tx(tx, p.cart_id.into_uuid(), coupon).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.billing_address.set` under the configured kernel policy.
    pub async fn execute_set_cart_billing_address_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetCartBillingAddress>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.billing_address.set",
            "cart",
            "carts.billing_address.set.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo
                    .set_billing_address_tx(tx, p.cart_id.into_uuid(), p.address.clone())
                    .await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.shipping.set` under the configured kernel policy.
    pub async fn execute_set_cart_shipping_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartShipping>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.shipping.set",
            "cart",
            "carts.shipping.set.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result =
                    repo.set_shipping_tx(tx, p.cart_id.into_uuid(), p.shipping.clone()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.tax.set` under the configured kernel policy.
    pub async fn execute_set_cart_tax_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetExplicitCartTax>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_money_step(
            command,
            "carts.tax.set",
            "cart",
            "carts.tax.set.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.set_tax_tx(tx, p.cart_id.into_uuid(), p.amount).await?;
                let result = redact_payment_token(result);
                let amount = result.tax_amount;
                let currency = result.currency;
                let counterparty = result.customer_id.map(|cid| format!("customer:{cid}"));
                Ok((p.cart_id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }
    /// Execute `customers.update` under the configured kernel policy.
    pub async fn execute_update_customer_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomerDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Customer>> {
        self.repository_step(
            command,
            "customers.update",
            "customer",
            "customers.update.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.status.is_some() {
                    return Err(CommerceError::ValidationError(
                        "The status change must match its governed capability".into(),
                    ));
                }
                let result =
                    db::PgCustomerRepository::update_customer_tx(tx.as_mut(), p.id, &p.changes)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.update_status` under the configured kernel policy.
    pub async fn execute_update_customer_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomerDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Customer>> {
        self.repository_step(
            command,
            "customers.update_status",
            "customer",
            "customers.update_status.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.status.is_none() {
                    return Err(CommerceError::ValidationError(
                        "The status change must match its governed capability".into(),
                    ));
                }
                let result =
                    db::PgCustomerRepository::update_customer_tx(tx.as_mut(), p.id, &p.changes)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.delete` under the configured kernel policy.
    pub async fn execute_delete_customer_async(
        &self,
        command: &CommandEnvelope<stateset_core::CustomerTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomerId>> {
        self.repository_step(
            command,
            "customers.delete",
            "customer",
            "customers.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgCustomerRepository::delete_customer_tx(tx.as_mut(), p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.update` under the configured kernel policy.
    pub async fn execute_update_product_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeProductDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(
            command,
            "products.update",
            "product",
            "products.update.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.status.is_some() {
                    return Err(CommerceError::ValidationError(
                        "The status change must match its governed capability".into(),
                    ));
                }
                let result =
                    db::PgProductRepository::update_product_tx(tx.as_mut(), p.id, &p.changes)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.update_status` under the configured kernel policy.
    pub async fn execute_update_product_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeProductDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(
            command,
            "products.update_status",
            "product",
            "products.update_status.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.status.is_none() {
                    return Err(CommerceError::ValidationError(
                        "The status change must match its governed capability".into(),
                    ));
                }
                let result =
                    db::PgProductRepository::update_product_tx(tx.as_mut(), p.id, &p.changes)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.delete` under the configured kernel policy.
    pub async fn execute_delete_product_async(
        &self,
        command: &CommandEnvelope<stateset_core::ProductTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductId>> {
        self.repository_step(
            command,
            "products.delete",
            "product",
            "products.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgProductRepository::archive_product_tx(tx.as_mut(), p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.activate` under the configured kernel policy.
    pub async fn execute_activate_product_async(
        &self,
        command: &CommandEnvelope<stateset_core::ProductTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(
            command,
            "products.activate",
            "product",
            "products.activate.v1",
            async |tx| {
                let p = &command.payload;
                let change = stateset_core::UpdateProduct {
                    status: Some(stateset_core::ProductStatus::Active),
                    ..Default::default()
                };
                let result =
                    db::PgProductRepository::update_product_tx(tx.as_mut(), p.id, &change).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.archive` under the configured kernel policy.
    pub async fn execute_archive_product_async(
        &self,
        command: &CommandEnvelope<stateset_core::ProductTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(
            command,
            "products.archive",
            "product",
            "products.archive.v1",
            async |tx| {
                let p = &command.payload;
                let change = stateset_core::UpdateProduct {
                    status: Some(stateset_core::ProductStatus::Archived),
                    ..Default::default()
                };
                let result =
                    db::PgProductRepository::update_product_tx(tx.as_mut(), p.id, &change).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.find_or_create` under the configured kernel policy.
    pub async fn execute_find_or_create_customer_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCustomer>,
    ) -> Result<ExecutionReceipt<stateset_core::Customer>> {
        self.repository_step(
            command,
            "customers.find_or_create",
            "customer",
            "customers.find_or_create.v1",
            async |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(p)?;
                let result =
                    db::customers::get_or_create_customer_with_conn_pg(tx.as_mut(), p).await?.0;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.address.add` under the configured kernel policy.
    pub async fn execute_add_customer_address_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCustomerAddress>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomerAddress>> {
        self.repository_step(
            command,
            "customers.address.add",
            "customer",
            "customers.address.add.v1",
            async |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(p)?;
                let result = db::PgCustomerRepository::add_address_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.address.update` under the configured kernel policy.
    pub async fn execute_update_customer_address_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomerAddress>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomerAddress>> {
        self.repository_step(
            command,
            "customers.address.update",
            "customer",
            "customers.address.update.v1",
            async |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(&p.changes)?;
                let result = db::PgCustomerRepository::update_address_tx(
                    tx,
                    p.address_id,
                    p.changes.clone(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.address.delete` under the configured kernel policy.
    pub async fn execute_delete_customer_address_async(
        &self,
        command: &CommandEnvelope<stateset_core::CustomerAddressTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "customers.address.delete",
            "customer",
            "customers.address.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgCustomerRepository::delete_address_tx(tx, p.address_id).await?;
                let result = p.address_id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.address.set_default` under the configured kernel policy.
    pub async fn execute_set_default_customer_address_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetDefaultCustomerAddress>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "customers.address.set_default",
            "customer",
            "customers.address.set_default.v1",
            async |tx| {
                let p = &command.payload;
                db::PgCustomerRepository::set_default_address_tx(
                    tx,
                    p.customer_id,
                    p.address_id,
                    p.address_type,
                )
                .await?;
                let result = p.address_id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.variant.add` under the configured kernel policy.
    pub async fn execute_add_product_variant_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddCatalogVariant>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductVariant>> {
        self.repository_step(
            command,
            "products.variant.add",
            "product",
            "products.variant.add.v1",
            async |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(&p.variant)?;
                let result =
                    db::PgProductRepository::add_variant_tx(tx, p.id, p.variant.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.variant.update` under the configured kernel policy.
    pub async fn execute_update_product_variant_async(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateCatalogVariant>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductVariant>> {
        self.repository_step(
            command,
            "products.variant.update",
            "product",
            "products.variant.update.v1",
            async |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(&p.variant)?;
                let result =
                    db::PgProductRepository::update_variant_tx(tx, p.id, p.variant.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.variant.delete` under the configured kernel policy.
    pub async fn execute_delete_product_variant_async(
        &self,
        command: &CommandEnvelope<stateset_core::VariantTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "products.variant.delete",
            "product",
            "products.variant.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgProductRepository::delete_variant_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.update` under the configured kernel policy.
    pub async fn execute_update_shipment_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeShipmentDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.update",
            "shipment",
            "shipments.update.v1",
            async |tx| {
                let p = &command.payload;
                if p.status.is_some() || p.status == Some(stateset_core::ShipmentStatus::Cancelled)
                {
                    return Err(CommerceError::ValidationError(
                        "The shipment lifecycle operation must match its capability".into(),
                    ));
                }
                let result = db::PgShipmentRepository::update_tx(
                    tx.as_mut(),
                    p.id.into_uuid(),
                    p.to_update(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.update_status` under the configured kernel policy.
    pub async fn execute_update_shipment_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeShipmentDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.update_status",
            "shipment",
            "shipments.update_status.v1",
            async |tx| {
                let p = &command.payload;
                if p.status.is_none() || p.status == Some(stateset_core::ShipmentStatus::Cancelled)
                {
                    return Err(CommerceError::ValidationError(
                        "The shipment lifecycle operation must match its capability".into(),
                    ));
                }
                let result = db::PgShipmentRepository::update_tx(
                    tx.as_mut(),
                    p.id.into_uuid(),
                    p.to_update(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.ship` under the configured kernel policy.
    pub async fn execute_ship_shipment_async(
        &self,
        command: &CommandEnvelope<stateset_core::ShipParcel>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.ship",
            "shipment",
            "shipments.ship.v1",
            async |tx| {
                let p = &command.payload;
                let update = stateset_core::UpdateShipment {
                    status: Some(stateset_core::ShipmentStatus::Shipped),
                    expected_version: p.expected_version,
                    tracking_number: p.tracking_number.clone(),
                    ..Default::default()
                };
                let result =
                    db::PgShipmentRepository::update_tx(tx.as_mut(), p.id.into_uuid(), update)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.deliver` under the configured kernel policy.
    pub async fn execute_deliver_shipment_async(
        &self,
        command: &CommandEnvelope<stateset_core::ParcelTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.deliver",
            "shipment",
            "shipments.deliver.v1",
            async |tx| {
                let p = &command.payload;
                let update = stateset_core::UpdateShipment {
                    status: Some(stateset_core::ShipmentStatus::Delivered),
                    expected_version: p.expected_version,
                    ..Default::default()
                };
                let result =
                    db::PgShipmentRepository::update_tx(tx.as_mut(), p.id.into_uuid(), update)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.cancel` under the configured kernel policy.
    pub async fn execute_cancel_shipment_async(
        &self,
        command: &CommandEnvelope<stateset_core::ParcelTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.cancel",
            "shipment",
            "shipments.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let update = stateset_core::UpdateShipment {
                    status: Some(stateset_core::ShipmentStatus::Cancelled),
                    expected_version: p.expected_version,
                    ..Default::default()
                };
                let result =
                    db::PgShipmentRepository::update_tx(tx.as_mut(), p.id.into_uuid(), update)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.item.add` under the configured kernel policy.
    pub async fn execute_add_shipment_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddParcelItem>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipmentItem>> {
        self.repository_step(
            command,
            "shipments.item.add",
            "shipment",
            "shipments.item.add.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgShipmentRepository::add_item_with_version_tx(
                    tx,
                    p.id.into_uuid(),
                    p.item.clone(),
                    p.expected_version,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.item.remove` under the configured kernel policy.
    pub async fn execute_remove_shipment_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::RemoveParcelItem>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "shipments.item.remove",
            "shipment",
            "shipments.item.remove.v1",
            async |tx| {
                let p = &command.payload;
                db::PgShipmentRepository::remove_item_with_version_tx(
                    tx,
                    p.item_id,
                    p.expected_version,
                )
                .await?;
                let result = p.item_id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }
    /// Execute `orders.create` under the configured kernel policy.
    pub async fn execute_create_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateQuotedOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::Order>> {
        self.repository_money_step(
            command,
            "orders.create",
            "order",
            "orders.create.v1",
            async |tx| {
                let p = &command.payload;
                let mut input = p.order_input()?;
                for item in &mut input.items {
                    if let Some((product, variant)) = sqlx::query_as::<_, (Uuid, Uuid)>(
                        "SELECT product_id,id FROM product_variants WHERE sku=$1 FOR SHARE",
                    )
                    .bind(&item.sku)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(db::map_db_error)?
                    {
                        item.product_id = product.into();
                        item.variant_id = Some(variant);
                    }
                }
                db::PgOrderRepository::validate_order_input(&input)?;
                let repo = db::PgOrderRepository::new(self.pool.clone());
                let order = if let Some(cart) = p.cart_id {
                    let owner: Option<Uuid> =
                        sqlx::query_scalar("SELECT customer_id FROM carts WHERE id=$1 FOR UPDATE")
                            .bind(cart)
                            .fetch_optional(tx.as_mut())
                            .await
                            .map_err(db::map_db_error)?
                            .ok_or(CommerceError::NotFound)?;
                    if owner.is_some_and(|owner| owner != p.customer_id.into_uuid()) {
                        return Err(CommerceError::Conflict(
                            "Cart belongs to a different customer".into(),
                        ));
                    }
                    if let Some(coupon) = &p.coupon_code {
                        repo.create_order_with_coupon_tx(tx, cart.into_uuid(), input, coupon)
                            .await?
                    } else {
                        repo.create_from_cart_in_tx(tx, cart.into_uuid(), input).await?
                    }
                } else {
                    repo.create_in_tx(tx, None, false, input).await?
                };
                let result = p.confirm_order(order)?;
                let amount = result.total_amount;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `x402.intent.cancel` under the configured kernel policy.
    pub async fn execute_cancel_x402_intent_async(
        &self,
        command: &CommandEnvelope<stateset_core::X402IntentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::X402PaymentIntent>> {
        self.repository_step(
            command,
            "x402.intent.cancel",
            "x402_payment_intent",
            "x402.intent.cancel.v1",
            async |tx| {
                let result =
                    db::PgX402PaymentIntentRepository::cancel_tx(tx, command.payload.intent_id)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `a2a.credit_terms.create` under the configured kernel policy.
    pub async fn execute_create_a2a_credit_terms_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateA2ACreditTermsCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2ACreditTerms>> {
        self.repository_step(
            command,
            "a2a.credit_terms.create",
            "a2a_credit_terms",
            "a2a.credit_terms.create.v1",
            async |tx| {
                let tenant_id = command
                    .principal
                    .tenant_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| CommerceError::ValidationError("tenant_id is required".into()))?
                    .to_string();
                let p = &command.payload;
                let result = db::PgA2ACreditTermsRepository::create_terms_tx(
                    tx,
                    stateset_core::CreateA2ACreditTerms {
                        tenant_id,
                        creditor_agent_id: p.creditor_agent_id.clone(),
                        debtor_agent_id: p.debtor_agent_id.clone(),
                        credit_limit: p.credit_limit,
                        currency: p.currency.clone(),
                        payment_terms: p.payment_terms,
                        min_trust_tier: p.min_trust_tier.clone(),
                    },
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `a2a.credit_terms.charge` under the configured kernel policy.
    pub async fn execute_charge_a2a_credit_terms_async(
        &self,
        command: &CommandEnvelope<stateset_core::A2ACreditMovementCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2ACreditTermsMovementResult>> {
        self.repository_step(
            command,
            "a2a.credit_terms.charge",
            "a2a_credit_terms",
            "a2a.credit_terms.charge.v1",
            async |tx| {
                let tenant_id = command
                    .principal
                    .tenant_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| CommerceError::ValidationError("tenant_id is required".into()))?
                    .to_string();
                let p = &command.payload;
                let (terms, entry) = db::PgA2ACreditTermsRepository::apply_movement_tx(
                    tx,
                    stateset_core::A2ACreditMovement {
                        tenant_id,
                        terms_id: p.terms_id,
                        amount: p.amount,
                        reference_id: p.reference_id.clone(),
                        notes: p.notes.clone(),
                    },
                    stateset_core::A2ACreditEntryType::Charge,
                )
                .await?;
                Ok((
                    terms.id.to_string(),
                    stateset_core::A2ACreditTermsMovementResult { terms, entry },
                ))
            },
        )
        .await
    }

    /// Execute `a2a.credit_terms.payment.record` under the configured kernel policy.
    pub async fn execute_record_a2a_credit_terms_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::A2ACreditMovementCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2ACreditTermsMovementResult>> {
        self.repository_step(
            command,
            "a2a.credit_terms.payment.record",
            "a2a_credit_terms",
            "a2a.credit_terms.payment.record.v1",
            async |tx| {
                let tenant_id = command
                    .principal
                    .tenant_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| CommerceError::ValidationError("tenant_id is required".into()))?
                    .to_string();
                let p = &command.payload;
                let (terms, entry) = db::PgA2ACreditTermsRepository::apply_movement_tx(
                    tx,
                    stateset_core::A2ACreditMovement {
                        tenant_id,
                        terms_id: p.terms_id,
                        amount: p.amount,
                        reference_id: p.reference_id.clone(),
                        notes: p.notes.clone(),
                    },
                    stateset_core::A2ACreditEntryType::Payment,
                )
                .await?;
                Ok((
                    terms.id.to_string(),
                    stateset_core::A2ACreditTermsMovementResult { terms, entry },
                ))
            },
        )
        .await
    }

    /// Execute `agent_cards.update` under the configured kernel policy.
    pub async fn execute_update_agent_card_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeAgentCard>,
    ) -> Result<ExecutionReceipt<stateset_core::AgentCard>> {
        self.repository_step(
            command,
            "agent_cards.update",
            "agent_card",
            "agent_cards.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgAgentCardRepository::update_tx(tx, p.agent_id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `agent_cards.suspend` under the configured kernel policy.
    pub async fn execute_suspend_agent_card_async(
        &self,
        command: &CommandEnvelope<stateset_core::SuspendAgentCard>,
    ) -> Result<ExecutionReceipt<stateset_core::AgentCard>> {
        self.repository_step(
            command,
            "agent_cards.suspend",
            "agent_card",
            "agent_cards.suspend.v1",
            async |tx| {
                let p = &command.payload;
                if p.reason.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Suspension reason is required".into(),
                    ));
                }
                let result =
                    db::PgAgentCardRepository::suspend_tx(tx, p.agent_id, &p.reason).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `agent_cards.reactivate` under the configured kernel policy.
    pub async fn execute_reactivate_agent_card_async(
        &self,
        command: &CommandEnvelope<stateset_core::AgentCardTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::AgentCard>> {
        self.repository_step(
            command,
            "agent_cards.reactivate",
            "agent_card",
            "agent_cards.reactivate.v1",
            async |tx| {
                let result =
                    db::PgAgentCardRepository::reactivate_tx(tx, command.payload.agent_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `a2a.purchase.status.update` under the configured kernel policy.
    pub async fn execute_update_a2a_purchase_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateA2APurchaseStatusCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2APurchase>> {
        self.repository_step(
            command,
            "a2a.purchase.status.update",
            "a2a_purchase",
            "a2a.purchase.status.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgA2ARepository::update_purchase_status_tx(tx, p.purchase_id, p.status)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `a2a.purchase.confirm_delivery` under the configured kernel policy.
    pub async fn execute_confirm_a2a_delivery_async(
        &self,
        command: &CommandEnvelope<stateset_core::ConfirmA2ADeliveryCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2APurchase>> {
        self.repository_step(
            command,
            "a2a.purchase.confirm_delivery",
            "a2a_purchase",
            "a2a.purchase.confirm_delivery.v1",
            async |tx| {
                let p = &command.payload;
                if let Some(rating) = p.rating
                    && !(1..=5).contains(&rating)
                {
                    return Err(CommerceError::ValidationError(
                        "Delivery rating must be between 1 and 5".into(),
                    ));
                }
                let result = db::PgA2ARepository::confirm_delivery_tx(
                    tx,
                    p.purchase_id,
                    &p.signature,
                    p.rating,
                    p.feedback.as_deref(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
}
