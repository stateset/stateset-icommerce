//! Typed repository mutations. Each domain step runs on the receipt transaction.
use super::*;
use crate::sqlite as db;
use db::{SqliteAccountsPayableRepository as ApRepo, SqliteReceivingRepository as ReceivingRepo};
use rust_decimal::Decimal;
use stateset_core::{
    ApplyPaymentToInvoices, ApproveBill, ArPaymentApplication, Bill, CompletePutAway,
    CompleteReceiving, CreatePurchaseOrderReceipt, CreatePutAway, CreateReceipt, PutAway, Receipt,
    ReceiveItems, ResolveBillDispute, RevaluationResult, RevalueLedger, ReverseJournalEntry,
    UnapplyInvoicePayment,
};
use stateset_core::{
    BackorderAllocation, PlanStatus, StockLevel, SubscriptionPlan, UpdateSubscriptionPlan,
};

impl SqliteKernelExecutor {
    pub(super) fn repository_step<C: Serialize, T: Serialize + DeserializeOwned>(
        &self,
        command: &CommandEnvelope<C>,
        name: &'static str,
        aggregate: &'static str,
        event_type: &'static str,
        step: impl Fn(&rusqlite::Transaction<'_>) -> Result<(String, T)>,
    ) -> Result<ExecutionReceipt<T>> {
        with_immediate_transaction(&self.pool, |tx| {
            let run = CommandRun::prepare(
                command,
                &command.payload,
                &self.policy,
                EnvelopeGuard::unversioned(
                    name,
                    "this operation does not accept an expected version",
                ),
                aggregate,
            )
            .map_err(to_sql_err)?
            .require_tenant_scope();
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &run.request_hash, aggregate)?
            {
                return Ok(receipt);
            }
            seal_storefront_step(
                tx,
                &run,
                &run.request_hash,
                StorefrontAggregate::Repository(aggregate),
                None,
                |tx| {
                    let (id, result) = step(tx)?;
                    outcome(result, &id, event_type, serde_json::json!({"id": &id}))
                },
            )
        })
    }

    pub(super) fn repository_money_step<C: Serialize, T: Serialize + DeserializeOwned>(
        &self,
        command: &CommandEnvelope<C>,
        name: &'static str,
        aggregate: &'static str,
        event_type: &'static str,
        step: impl Fn(
            &rusqlite::Transaction<'_>,
        )
            -> Result<(String, T, Decimal, stateset_core::CurrencyCode, Option<String>)>,
    ) -> Result<ExecutionReceipt<T>> {
        with_immediate_transaction(&self.pool, |tx| {
            let run = CommandRun::prepare(
                command,
                &command.payload,
                &self.policy,
                EnvelopeGuard::unversioned(
                    name,
                    "this operation does not accept an expected version",
                ),
                aggregate,
            )
            .map_err(to_sql_err)?
            .require_tenant_scope();
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &run.request_hash, aggregate)?
            {
                return Ok(receipt);
            }
            tx.execute_batch("SAVEPOINT kernel_storefront_step")?;
            let (id, result, observed_amount, observed_currency, observed_counterparty) = match step(
                tx,
            ) {
                Ok(values) => values,
                Err(error) => {
                    tx.execute_batch(
                            "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
                        )?;
                    let decision = seal_decision::<T>(
                        StorefrontAggregate::Repository(aggregate),
                        Err(error),
                        run.is_preview(),
                    )
                    .map_err(to_sql_err)?;
                    let mut receipt = match decision {
                        SealDecision::Reject(rejection) => run.rejected_by(&rejection),
                        SealDecision::Preview(_) | SealDecision::Apply(_) => {
                            unreachable!("Err always maps to Reject")
                        }
                    };
                    append_receipt(tx, &run.request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
            };
            if let Some(rejection) = economic_money_guard(
                command.commitment.as_ref(),
                observed_amount,
                observed_currency,
            ) {
                tx.execute_batch(
                    "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
                )?;
                let mut receipt = run.rejected_by(&rejection);
                append_receipt(tx, &run.request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Some(rejection) = economic_counterparty_guard(
                command.commitment.as_ref(),
                observed_counterparty.as_deref(),
            ) {
                tx.execute_batch(
                    "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
                )?;
                let mut receipt = run.rejected_by(&rejection);
                append_receipt(tx, &run.request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if let Some(rejection) = enforce_budget_tx(
                tx,
                command,
                observed_amount,
                observed_currency,
                !run.is_preview(),
            )? {
                tx.execute_batch(
                    "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
                )?;
                let mut receipt = run.rejected_by(&rejection);
                append_receipt(tx, &run.request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if run.is_preview() {
                tx.execute_batch(
                    "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
                )?;
                let mut receipt = run.previewed();
                append_receipt(tx, &run.request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            tx.execute_batch("RELEASE SAVEPOINT kernel_storefront_step")?;
            let event = run.event(
                event_type,
                StorefrontAggregate::Repository(aggregate).label(),
                id.clone(),
                serde_json::json!({"id": &id}),
            );
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = run.succeeded(result, Some(id), None, None, vec![event.id]);
            append_receipt(tx, &run.request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    pub(super) fn repository_quantity_step<C: Serialize, T: Serialize + DeserializeOwned>(
        &self,
        command: &CommandEnvelope<C>,
        name: &'static str,
        aggregate: &'static str,
        event_type: &'static str,
        step: impl Fn(&rusqlite::Transaction<'_>) -> Result<(String, T, Decimal)>,
    ) -> Result<ExecutionReceipt<T>> {
        with_immediate_transaction(&self.pool, |tx| {
            let run = CommandRun::prepare(
                command,
                &command.payload,
                &self.policy,
                EnvelopeGuard::unversioned(
                    name,
                    "this operation does not accept an expected version",
                ),
                aggregate,
            )
            .map_err(to_sql_err)?
            .require_tenant_scope();
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &run.request_hash, aggregate)?
            {
                return Ok(receipt);
            }
            tx.execute_batch("SAVEPOINT kernel_storefront_step")?;
            let (id, result, observed_quantity) = match step(tx) {
                Ok(values) => values,
                Err(error) => {
                    tx.execute_batch(
                        "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
                    )?;
                    let decision = seal_decision::<T>(
                        StorefrontAggregate::Repository(aggregate),
                        Err(error),
                        run.is_preview(),
                    )
                    .map_err(to_sql_err)?;
                    let mut receipt = match decision {
                        SealDecision::Reject(rejection) => run.rejected_by(&rejection),
                        SealDecision::Preview(_) | SealDecision::Apply(_) => {
                            unreachable!("Err always maps to Reject")
                        }
                    };
                    append_receipt(tx, &run.request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
            };
            if let Some(rejection) = crate::kernel::plans::inventory::economic_quantity_guard(
                command.commitment.as_ref(),
                observed_quantity,
            ) {
                tx.execute_batch(
                    "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
                )?;
                let mut receipt = run.rejected_by(&rejection);
                append_receipt(tx, &run.request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if run.is_preview() {
                tx.execute_batch(
                    "ROLLBACK TO SAVEPOINT kernel_storefront_step; RELEASE SAVEPOINT kernel_storefront_step",
                )?;
                let mut receipt = run.previewed();
                append_receipt(tx, &run.request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            tx.execute_batch("RELEASE SAVEPOINT kernel_storefront_step")?;
            let event = run.event(
                event_type,
                StorefrontAggregate::Repository(aggregate).label(),
                id.clone(),
                serde_json::json!({"id": &id}),
            );
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = run.succeeded(result, Some(id), None, None, vec![event.id]);
            append_receipt(tx, &run.request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Execute `ledger.reverse` under the configured kernel policy.
    pub fn execute_reverse_journal_entry(
        &self,
        command: &CommandEnvelope<ReverseJournalEntry>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        self.repository_step(
            command,
            "ledger.reverse",
            "journal_entry",
            "ledger.reverse.v1",
            |tx| {
                let p = &command.payload;
                let result = db::ledger_reversal::reverse(
                    tx,
                    p.journal_entry_id,
                    p.reversal_date,
                    &command.principal.id,
                    false,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ledger.revalue` under the configured kernel policy.
    pub fn execute_revalue_gl(
        &self,
        command: &CommandEnvelope<RevalueLedger>,
    ) -> Result<ExecutionReceipt<RevaluationResult>> {
        self.repository_step(
            command,
            "ledger.revalue",
            "general_ledger",
            "ledger.revalue.v1",
            |tx| {
                let p = &command.payload;
                let result = db::ledger_fx::revalue(tx, p.as_of_date, p.base_currency, false)
                    .map_err(db::map_db_error)?;
                Ok((p.as_of_date.to_string(), result))
            },
        )
    }

    /// Execute `ap.bill.approve` under the configured kernel policy.
    pub fn execute_approve_bill(
        &self,
        command: &CommandEnvelope<ApproveBill>,
    ) -> Result<ExecutionReceipt<Bill>> {
        self.repository_money_step(command, "ap.bill.approve", "bill", "ap.bill.approve.v1", |tx| {
            let p = &command.payload;
            let result = ApRepo::approve_bill_tx(
                tx,
                p.bill_id,
                p.override_reason.as_deref(),
                Some(&command.principal.id),
            )
            .map_err(db::map_db_error)?;
            let amount = result.total_amount;
            let currency = result.currency;
            let counterparty = Some(format!("supplier:{}", result.supplier_id));
            Ok((result.id.to_string(), result, amount, currency, counterparty))
        })
    }

    /// Execute `ap.bill.dispute.resolve` under the configured kernel policy.
    pub fn execute_resolve_bill_dispute(
        &self,
        command: &CommandEnvelope<ResolveBillDispute>,
    ) -> Result<ExecutionReceipt<Bill>> {
        self.repository_step(
            command,
            "ap.bill.dispute.resolve",
            "bill",
            "ap.bill.dispute.resolve.v1",
            |tx| {
                let p = &command.payload;
                let result = ApRepo::resolve_dispute_tx(tx, p.bill_id).map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ar.payment.apply` under the configured kernel policy.
    pub fn execute_apply_payment_to_invoices(
        &self,
        command: &CommandEnvelope<ApplyPaymentToInvoices>,
    ) -> Result<ExecutionReceipt<Vec<ArPaymentApplication>>> {
        self.repository_money_step(
            command,
            "ar.payment.apply",
            "payment",
            "ar.payment.apply.v1",
            |tx| {
                let p = &command.payload;
                let result = db::ar_settlement::apply_payment(tx, p).map_err(db::map_db_error)?;
                let (customer_id, currency_str): (Option<String>, String) = tx
                    .query_row(
                        "SELECT customer_id, currency FROM payments WHERE id = ?1",
                        rusqlite::params![p.payment_id.to_string()],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .map_err(db::map_db_error)?;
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
    }

    /// Execute `ar.payment.unapply` under the configured kernel policy.
    pub fn execute_unapply_invoice_payment(
        &self,
        command: &CommandEnvelope<UnapplyInvoicePayment>,
    ) -> Result<ExecutionReceipt<()>> {
        self.repository_step(
            command,
            "ar.payment.unapply",
            "ar_payment_application",
            "ar.payment.unapply.v1",
            |tx| {
                let p = &command.payload;
                db::ar_settlement::unapply_payment(tx, p.application_id)
                    .map_err(db::map_db_error)?;
                Ok((p.application_id.to_string(), ()))
            },
        )
    }

    /// Execute `receiving.receipt.create` under the configured kernel policy.
    pub fn execute_create_receipt(
        &self,
        command: &CommandEnvelope<CreateReceipt>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_step(
            command,
            "receiving.receipt.create",
            "warehouse_receipt",
            "receiving.receipt.create.v1",
            |tx| {
                let p = &command.payload;
                let mut input = p.clone();
                input.created_by = Some(command.principal.id.clone());
                let result =
                    ReceivingRepo::create_receipt_tx(tx, input).map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `receiving.receipt.create_from_po` under the configured kernel policy.
    pub fn execute_create_receipt_from_purchase_order(
        &self,
        command: &CommandEnvelope<CreatePurchaseOrderReceipt>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_step(
            command,
            "receiving.receipt.create_from_po",
            "warehouse_receipt",
            "receiving.receipt.create_from_po.v1",
            |tx| {
                let p = &command.payload;
                let mut input =
                    ReceivingRepo::po_receipt_tx(tx, p.purchase_order_id, p.warehouse_id)
                        .map_err(db::map_db_error)?;
                input.created_by = Some(command.principal.id.clone());
                let result =
                    ReceivingRepo::create_receipt_tx(tx, input).map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `receiving.items.receive` under the configured kernel policy.
    pub fn execute_receive_receipt_items(
        &self,
        command: &CommandEnvelope<ReceiveItems>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_quantity_step(
            command,
            "receiving.items.receive",
            "warehouse_receipt",
            "receiving.items.receive.v1",
            |tx| {
                let p = &command.payload;
                let mut input = p.clone();
                input.received_by = Some(command.principal.id.clone());
                let observed_qty: Decimal =
                    input.items.iter().map(|line| line.quantity_received).sum();
                let result =
                    ReceivingRepo::receive_items_tx(tx, input).map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
    }

    /// Execute `receiving.receipt.complete` under the configured kernel policy.
    pub fn execute_complete_receiving(
        &self,
        command: &CommandEnvelope<CompleteReceiving>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_step(
            command,
            "receiving.receipt.complete",
            "warehouse_receipt",
            "receiving.receipt.complete.v1",
            |tx| {
                let p = &command.payload;
                let result = ReceivingRepo::complete_receiving_tx(tx, p.receipt_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `receiving.put_away.create` under the configured kernel policy.
    pub fn execute_create_put_away(
        &self,
        command: &CommandEnvelope<CreatePutAway>,
    ) -> Result<ExecutionReceipt<PutAway>> {
        self.repository_quantity_step(
            command,
            "receiving.put_away.create",
            "put_away",
            "receiving.put_away.create.v1",
            |tx| {
                let p = &command.payload;
                let observed_qty = p.quantity;
                let result =
                    ReceivingRepo::create_put_away_tx(tx, p.clone()).map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result, observed_qty))
            },
        )
    }

    /// Execute `receiving.put_away.complete` under the configured kernel policy.
    pub fn execute_complete_put_away(
        &self,
        command: &CommandEnvelope<CompletePutAway>,
    ) -> Result<ExecutionReceipt<PutAway>> {
        self.repository_step(
            command,
            "receiving.put_away.complete",
            "put_away",
            "receiving.put_away.complete.v1",
            |tx| {
                let p = &command.payload;
                let mut input = p.clone();
                input.completed_by = Some(command.principal.id.clone());
                let result =
                    ReceivingRepo::complete_put_away_tx(tx, input).map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }
    /// Execute `receiving.receipt.start` under the configured kernel policy.
    pub fn execute_start_receiving(
        &self,
        command: &CommandEnvelope<stateset_core::ReceiptTarget>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_step(
            command,
            "receiving.receipt.start",
            "warehouse_receipt",
            "receiving.receipt.start.v1",
            |tx| {
                let p = &command.payload;
                let result = ReceivingRepo::start_receiving_tx(tx, p.receipt_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `receiving.receipt.cancel` under the configured kernel policy.
    pub fn execute_cancel_receipt(
        &self,
        command: &CommandEnvelope<stateset_core::ReceiptTarget>,
    ) -> Result<ExecutionReceipt<Receipt>> {
        self.repository_step(
            command,
            "receiving.receipt.cancel",
            "warehouse_receipt",
            "receiving.receipt.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    ReceivingRepo::cancel_receipt_tx(tx, p.receipt_id).map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `receiving.put_away.start` under the configured kernel policy.
    pub fn execute_start_put_away(
        &self,
        command: &CommandEnvelope<stateset_core::PutAwayTarget>,
    ) -> Result<ExecutionReceipt<PutAway>> {
        self.repository_step(
            command,
            "receiving.put_away.start",
            "put_away",
            "receiving.put_away.start.v1",
            |tx| {
                let p = &command.payload;
                let result = ReceivingRepo::start_put_away_tx(tx, p.put_away_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `receiving.put_away.assign` under the configured kernel policy.
    pub fn execute_assign_put_away(
        &self,
        command: &CommandEnvelope<stateset_core::AssignPutAway>,
    ) -> Result<ExecutionReceipt<PutAway>> {
        self.repository_step(
            command,
            "receiving.put_away.assign",
            "put_away",
            "receiving.put_away.assign.v1",
            |tx| {
                let p = &command.payload;
                let result = ReceivingRepo::assign_put_away_tx(tx, p.put_away_id, &p.assigned_to)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `backorders.allocate_available` under the configured kernel policy.
    pub fn execute_auto_allocate_inventory(
        &self,
        command: &CommandEnvelope<stateset_core::BackorderSku>,
    ) -> Result<ExecutionReceipt<Vec<BackorderAllocation>>> {
        self.repository_step(
            command,
            "backorders.allocate_available",
            "inventory_item",
            "backorders.allocate_available.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBackorderRepository::auto_allocate_inventory_tx(tx, &p.sku)
                    .map_err(db::map_db_error)?;
                Ok((p.sku.to_string(), result))
            },
        )
    }

    /// Execute `inventory.adjust` under the configured kernel policy.
    pub fn execute_adjust_inventory(
        &self,
        command: &CommandEnvelope<stateset_core::AdjustInventory>,
    ) -> Result<ExecutionReceipt<StockLevel>> {
        self.repository_quantity_step(
            command,
            "inventory.adjust",
            "inventory_item",
            "inventory.adjust.v1",
            |tx| {
                let p = &command.payload;
                let adjustment =
                    SqliteInventoryRepository::adjust_in_tx(tx, p).map_err(db::map_db_error)?;
                if p.quantity > Decimal::ZERO {
                    db::SqliteBackorderRepository::auto_allocate_inventory_tx(tx, &p.sku)
                        .map_err(db::map_db_error)?;
                }
                let stock = SqliteInventoryRepository::get_stock_with_conn(tx, &p.sku)
                    .map_err(db::map_db_error)?
                    .ok_or(CommerceError::NotFound)?;
                let observed_qty = adjustment.quantity.abs();
                Ok((adjustment.item_id.to_string(), stock, observed_qty))
            },
        )
    }

    /// Execute `subscriptions.plan.create` under the configured kernel policy.
    pub fn execute_create_subscription_plan(
        &self,
        command: &CommandEnvelope<stateset_core::CreateSubscriptionPlan>,
    ) -> Result<ExecutionReceipt<SubscriptionPlan>> {
        self.repository_step(
            command,
            "subscriptions.plan.create",
            "subscription_plan",
            "subscriptions.plan.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .create_plan_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `subscriptions.plan.activate` under the configured kernel policy.
    pub fn execute_activate_subscription_plan(
        &self,
        command: &CommandEnvelope<stateset_core::SubscriptionPlanTarget>,
    ) -> Result<ExecutionReceipt<SubscriptionPlan>> {
        self.repository_step(
            command,
            "subscriptions.plan.activate",
            "subscription_plan",
            "subscriptions.plan.activate.v1",
            |tx| {
                let p = &command.payload;
                let changes = UpdateSubscriptionPlan {
                    status: Some(PlanStatus::Active),
                    ..Default::default()
                };
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .update_plan_tx(tx, p.plan_id, &changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `subscriptions.plan.archive` under the configured kernel policy.
    pub fn execute_archive_subscription_plan(
        &self,
        command: &CommandEnvelope<stateset_core::SubscriptionPlanTarget>,
    ) -> Result<ExecutionReceipt<SubscriptionPlan>> {
        self.repository_step(
            command,
            "subscriptions.plan.archive",
            "subscription_plan",
            "subscriptions.plan.archive.v1",
            |tx| {
                let p = &command.payload;
                let changes = UpdateSubscriptionPlan {
                    status: Some(PlanStatus::Archived),
                    ..Default::default()
                };
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .update_plan_tx(tx, p.plan_id, &changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `subscriptions.plan.update` under the configured kernel policy.
    pub fn execute_update_subscription_plan(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSubscriptionPlanDetails>,
    ) -> Result<ExecutionReceipt<SubscriptionPlan>> {
        self.repository_step(
            command,
            "subscriptions.plan.update",
            "subscription_plan",
            "subscriptions.plan.update.v1",
            |tx| {
                let p = &command.payload;
                if p.updates.status.is_some() {
                    return Err(CommerceError::ValidationError(
                        "Use a plan lifecycle command to change status".into(),
                    ));
                }
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .update_plan_tx(tx, p.plan_id, &p.updates)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }
    /// Execute `ledger.period.create` under the configured kernel policy.
    pub fn execute_create_gl_period(
        &self,
        command: &CommandEnvelope<stateset_core::CreateGlPeriod>,
    ) -> Result<ExecutionReceipt<stateset_core::GlPeriod>> {
        self.repository_step(
            command,
            "ledger.period.create",
            "gl_period",
            "ledger.period.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteGeneralLedgerRepository::create_period_tx(tx, p)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ledger.period.open` under the configured kernel policy.
    pub fn execute_open_gl_period(
        &self,
        command: &CommandEnvelope<stateset_core::GlPeriodTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::GlPeriod>> {
        self.repository_step(
            command,
            "ledger.period.open",
            "gl_period",
            "ledger.period.open.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteGeneralLedgerRepository::open_period_tx(tx, p.period_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ledger.period.close` under the configured kernel policy.
    pub fn execute_close_gl_period(
        &self,
        command: &CommandEnvelope<stateset_core::GlPeriodTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::GlPeriod>> {
        self.repository_step(
            command,
            "ledger.period.close",
            "gl_period",
            "ledger.period.close.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteGeneralLedgerRepository::close_period_tx(
                    tx,
                    p.period_id,
                    &command.principal.id,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ledger.period.lock` under the configured kernel policy.
    pub fn execute_lock_gl_period(
        &self,
        command: &CommandEnvelope<stateset_core::GlPeriodTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::GlPeriod>> {
        self.repository_step(
            command,
            "ledger.period.lock",
            "gl_period",
            "ledger.period.lock.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteGeneralLedgerRepository::lock_period_tx(
                    tx,
                    p.period_id,
                    &command.principal.id,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ledger.period.reopen` under the configured kernel policy.
    pub fn execute_reopen_gl_period(
        &self,
        command: &CommandEnvelope<stateset_core::GlPeriodTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::GlPeriod>> {
        self.repository_step(
            command,
            "ledger.period.reopen",
            "gl_period",
            "ledger.period.reopen.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteGeneralLedgerRepository::reopen_period_tx(tx, p.period_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }
    /// Execute `ledger.account.create` under the configured kernel policy.
    pub fn execute_create_gl_account(
        &self,
        command: &CommandEnvelope<stateset_core::CreateGlAccount>,
    ) -> Result<ExecutionReceipt<stateset_core::GlAccount>> {
        self.repository_step(
            command,
            "ledger.account.create",
            "gl_account",
            "ledger.account.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteGeneralLedgerRepository::create_account_tx(tx, p)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ledger.chart.initialize` under the configured kernel policy.
    pub fn execute_initialize_chart_of_accounts(
        &self,
        command: &CommandEnvelope<stateset_core::InitializeChartOfAccounts>,
    ) -> Result<ExecutionReceipt<Vec<stateset_core::GlAccount>>> {
        self.repository_step(
            command,
            "ledger.chart.initialize",
            "chart_of_accounts",
            "ledger.chart.initialize.v1",
            |tx| {
                let result = db::SqliteGeneralLedgerRepository::initialize_chart_tx(tx)
                    .map_err(db::map_db_error)?;
                Ok(("default".to_string(), result))
            },
        )
    }

    /// Execute `ledger.void` under the configured kernel policy.
    pub fn execute_void_journal_entry(
        &self,
        command: &CommandEnvelope<stateset_core::JournalEntryTarget>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        self.repository_step(command, "ledger.void", "journal_entry", "ledger.void.v1", |tx| {
            let p = &command.payload;
            let result = db::SqliteGeneralLedgerRepository::void_entry_tx(tx, p.journal_entry_id)
                .map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }
    /// Execute `ledger.journal.draft` under the configured kernel policy.
    pub fn execute_create_journal_draft(
        &self,
        command: &CommandEnvelope<stateset_core::ManualJournal>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        self.repository_step(
            command,
            "ledger.journal.draft",
            "journal_entry",
            "ledger.journal.draft.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteGeneralLedgerRepository::create_draft_tx(tx, &p.entry()?)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ledger.journal.create_posted` under the configured kernel policy.
    pub fn execute_create_posted_journal(
        &self,
        command: &CommandEnvelope<stateset_core::ManualJournal>,
    ) -> Result<ExecutionReceipt<JournalEntry>> {
        self.repository_step(
            command,
            "ledger.journal.create_posted",
            "journal_entry",
            "ledger.journal.create_posted.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteGeneralLedgerRepository::create_posted_entry_with_conn(
                    tx,
                    &p.entry()?,
                    &command.principal.id,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }
    /// Execute `subscriptions.enroll` under the configured kernel policy.
    pub fn execute_create_subscription(
        &self,
        command: &CommandEnvelope<stateset_core::EnrollSubscription>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_money_step(
            command,
            "subscriptions.enroll",
            "subscription",
            "subscriptions.enroll.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .insert_subscription_tx(tx, &p.enrollment(), None)?;
                let amount = result.price;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Execute `subscriptions.pause` under the configured kernel policy.
    pub fn execute_pause_subscription(
        &self,
        command: &CommandEnvelope<stateset_core::PauseSubscriptionCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.pause",
            "subscription",
            "subscriptions.pause.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .pause_subscription_tx(tx, p.subscription_id, &p.changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `subscriptions.resume` under the configured kernel policy.
    pub fn execute_resume_subscription(
        &self,
        command: &CommandEnvelope<stateset_core::SubscriptionTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.resume",
            "subscription",
            "subscriptions.resume.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .resume_subscription_tx(tx, p.subscription_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `subscriptions.cancel` under the configured kernel policy.
    pub fn execute_cancel_subscription(
        &self,
        command: &CommandEnvelope<stateset_core::CancelSubscriptionCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.cancel",
            "subscription",
            "subscriptions.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .cancel_subscription_tx(tx, p.subscription_id, &p.changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `subscriptions.cycle.skip` under the configured kernel policy.
    pub fn execute_skip_billing_cycle(
        &self,
        command: &CommandEnvelope<stateset_core::SkipSubscriptionCycle>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.cycle.skip",
            "subscription",
            "subscriptions.cycle.skip.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .skip_billing_cycle_tx(tx, p.subscription_id, &p.changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `subscriptions.update` under the configured kernel policy.
    pub fn execute_update_subscription(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSubscriptionTerms>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.update",
            "subscription",
            "subscriptions.update.v1",
            |tx| {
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
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .update_subscription_tx(tx, p.subscription_id, &p.changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `subscriptions.update_status` under the configured kernel policy.
    pub fn execute_update_subscription_status(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeSubscriptionTerms>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_step(
            command,
            "subscriptions.update_status",
            "subscription",
            "subscriptions.update_status.v1",
            |tx| {
                let p = &command.payload;
                if p.changes.metadata.is_some() {
                    return Err(CommerceError::ValidationError(
                        "Purchase evidence cannot be changed through a subscription update".into(),
                    ));
                }
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .update_subscription_tx(tx, p.subscription_id, &p.changes)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `subscriptions.cycle.mark_paid` under the configured kernel policy.
    pub fn execute_mark_billing_cycle_paid(
        &self,
        command: &CommandEnvelope<stateset_core::BillingCycleTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::BillingCycle>> {
        self.repository_step(
            command,
            "subscriptions.cycle.mark_paid",
            "billing_cycle",
            "subscriptions.cycle.mark_paid.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .apply_billing_cycle_status_with_tx(
                        tx,
                        p.cycle_id,
                        stateset_core::BillingCycleStatus::Paid,
                        None,
                        None,
                    )?;
                Ok((result.id.to_string(), result))
            },
        )
    }
    /// Execute `subscriptions.membership.renew` under the configured kernel policy.
    pub fn execute_record_paid_renewal(
        &self,
        command: &CommandEnvelope<stateset_core::PaidMembershipRenewal>,
    ) -> Result<ExecutionReceipt<stateset_core::BillingCycle>> {
        self.repository_money_step(
            command,
            "subscriptions.membership.renew",
            "billing_cycle",
            "subscriptions.membership.renew.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .renew_membership_tx(tx, p)
                    .map_err(db::map_db_error)?;
                let customer_id: String = tx
                    .query_row(
                        "SELECT customer_id FROM subscriptions WHERE id = ?1",
                        rusqlite::params![result.subscription_id.to_string()],
                        |row| row.get(0),
                    )
                    .map_err(db::map_db_error)?;
                let amount = result.total;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{customer_id}"));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Execute `subscriptions.membership.enroll` under the configured kernel policy.
    pub fn execute_enroll_paid_membership(
        &self,
        command: &CommandEnvelope<stateset_core::EnrollPaidMembership>,
    ) -> Result<ExecutionReceipt<stateset_core::Subscription>> {
        self.repository_money_step(
            command,
            "subscriptions.membership.enroll",
            "subscription",
            "subscriptions.membership.enroll.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteSubscriptionRepository::new(self.pool.clone())
                    .enroll_paid_membership_tx(tx, p)?;
                let amount = result.price;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }
    /// Execute `ap.bill.create` under the configured kernel policy.
    pub fn execute_create_bill(
        &self,
        command: &CommandEnvelope<stateset_core::CreateBill>,
    ) -> Result<ExecutionReceipt<stateset_core::Bill>> {
        self.repository_money_step(command, "ap.bill.create", "bill", "ap.bill.create.v1", |tx| {
            let p = &command.payload;
            let request = stateset_core::CreateBill {
                created_by: Some(command.principal.id.clone()),
                ..p.clone()
            };
            let result = ApRepo::create_bill_tx(tx, &request).map_err(db::map_db_error)?;
            let (amount, currency) = (result.total_amount, result.currency);
            let counterparty = Some(format!("supplier:{}", result.supplier_id));
            Ok((result.id.to_string(), result, amount, currency, counterparty))
        })
    }

    /// Execute `ap.bill.cancel` under the configured kernel policy.
    pub fn execute_cancel_bill(
        &self,
        command: &CommandEnvelope<stateset_core::BillTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Bill>> {
        self.repository_step(command, "ap.bill.cancel", "bill", "ap.bill.cancel.v1", |tx| {
            let p = &command.payload;
            let result = ApRepo::cancel_bill_tx(tx, p.bill_id).map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `ap.bill.dispute` under the configured kernel policy.
    pub fn execute_dispute_bill(
        &self,
        command: &CommandEnvelope<stateset_core::BillTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Bill>> {
        self.repository_step(command, "ap.bill.dispute", "bill", "ap.bill.dispute.v1", |tx| {
            let p = &command.payload;
            let result = ApRepo::dispute_bill_tx(tx, p.bill_id).map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `ap.payment.create` under the configured kernel policy.
    pub fn execute_create_bill_payment(
        &self,
        command: &CommandEnvelope<stateset_core::CreateBillPayment>,
    ) -> Result<ExecutionReceipt<stateset_core::BillPayment>> {
        self.repository_money_step(
            command,
            "ap.payment.create",
            "ap_payment",
            "ap.payment.create.v1",
            |tx| {
                let p = &command.payload;
                let result = ApRepo::create_payment_tx(tx, p).map_err(db::map_db_error)?;
                let (amount, currency) = (result.amount, result.currency);
                let counterparty = Some(format!("supplier:{}", result.supplier_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Execute `ap.payment.void` under the configured kernel policy.
    pub fn execute_void_bill_payment(
        &self,
        command: &CommandEnvelope<stateset_core::BillPaymentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::BillPayment>> {
        self.repository_step(command, "ap.payment.void", "ap_payment", "ap.payment.void.v1", |tx| {
            let p = &command.payload;
            let result = ApRepo::void_payment_tx(tx, p.payment_id).map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `ap.bill.update` under the configured kernel policy.
    pub fn execute_update_bill(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateBillCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Bill>> {
        self.repository_step(command, "ap.bill.update", "bill", "ap.bill.update.v1", |tx| {
            let p = &command.payload;
            let result =
                ApRepo::update_bill_tx(tx, p.bill_id, &p.update).map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `ap.bill.item.add` under the configured kernel policy.
    pub fn execute_add_bill_item(
        &self,
        command: &CommandEnvelope<stateset_core::AddBillItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::BillItem>> {
        self.repository_step(command, "ap.bill.item.add", "bill", "ap.bill.item.add.v1", |tx| {
            let p = &command.payload;
            let result =
                ApRepo::add_bill_item_tx(tx, p.bill_id, &p.item).map_err(db::map_db_error)?;
            Ok((result.bill_id.to_string(), result))
        })
    }

    /// Execute `ap.bill.item.remove` under the configured kernel policy.
    pub fn execute_remove_bill_item(
        &self,
        command: &CommandEnvelope<stateset_core::BillItemTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "ap.bill.item.remove",
            "bill",
            "ap.bill.item.remove.v1",
            |tx| {
                let p = &command.payload;
                let bill_id =
                    ApRepo::remove_bill_item_tx(tx, p.item_id).map_err(db::map_db_error)?;
                Ok((bill_id.to_string(), p.item_id))
            },
        )
    }

    /// Execute `ap.payment.clear` under the configured kernel policy.
    pub fn execute_clear_bill_payment(
        &self,
        command: &CommandEnvelope<stateset_core::BillPaymentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::BillPayment>> {
        self.repository_step(
            command,
            "ap.payment.clear",
            "ap_payment",
            "ap.payment.clear.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    ApRepo::clear_payment_tx(tx, p.payment_id).map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ap.run.create` under the configured kernel policy.
    pub fn execute_create_bill_payment_run(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePaymentRun>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentRun>> {
        self.repository_money_step(
            command,
            "ap.run.create",
            "ap_payment_run",
            "ap.run.create.v1",
            |tx| {
                let p = &command.payload;
                let request = stateset_core::CreatePaymentRun {
                    created_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result =
                    ApRepo::create_payment_run_tx(tx, &request).map_err(db::map_db_error)?;
                let amount = result.total_amount;
                let currency = result.currency.unwrap_or(stateset_core::CurrencyCode::USD);
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Execute `ap.run.approve` under the configured kernel policy.
    pub fn execute_approve_bill_payment_run(
        &self,
        command: &CommandEnvelope<stateset_core::BillRunTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentRun>> {
        self.repository_money_step(
            command,
            "ap.run.approve",
            "ap_payment_run",
            "ap.run.approve.v1",
            |tx| {
                let p = &command.payload;
                let result = ApRepo::approve_payment_run_tx(tx, p.run_id, &command.principal.id)
                    .map_err(db::map_db_error)?;
                let amount = result.total_amount;
                let currency = result.currency.unwrap_or(stateset_core::CurrencyCode::USD);
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Execute `ap.run.process` under the configured kernel policy.
    pub fn execute_process_bill_payment_run(
        &self,
        command: &CommandEnvelope<stateset_core::BillRunTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentRun>> {
        self.repository_money_step(
            command,
            "ap.run.process",
            "ap_payment_run",
            "ap.run.process.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    ApRepo::process_payment_run_tx(tx, p.run_id).map_err(db::map_db_error)?;
                let amount = result.total_amount;
                let currency = result.currency.unwrap_or(stateset_core::CurrencyCode::USD);
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Execute `ap.run.cancel` under the configured kernel policy.
    pub fn execute_cancel_bill_payment_run(
        &self,
        command: &CommandEnvelope<stateset_core::BillRunTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PaymentRun>> {
        self.repository_step(command, "ap.run.cancel", "ap_payment_run", "ap.run.cancel.v1", |tx| {
            let p = &command.payload;
            let result = ApRepo::cancel_payment_run_tx(tx, p.run_id).map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }
    /// Execute `ar.write_off.create` under the configured kernel policy.
    pub fn execute_create_write_off(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWriteOff>,
    ) -> Result<ExecutionReceipt<stateset_core::WriteOff>> {
        self.repository_money_step(
            command,
            "ar.write_off.create",
            "ar_write_off",
            "ar.write_off.create.v1",
            |tx| {
                let p = &command.payload;
                let request = stateset_core::CreateWriteOff {
                    approved_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result =
                    db::SqliteAccountsReceivableRepository::create_write_off_tx(tx, &request)
                        .map_err(db::map_db_error)?;
                let currency_str: String = tx
                    .query_row(
                        "SELECT currency FROM invoices WHERE id = ?1",
                        rusqlite::params![result.invoice_id.to_string()],
                        |row| row.get(0),
                    )
                    .map_err(db::map_db_error)?;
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
    }

    /// Execute `ar.write_off.reverse` under the configured kernel policy.
    pub fn execute_reverse_write_off(
        &self,
        command: &CommandEnvelope<stateset_core::WriteOffTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::WriteOff>> {
        self.repository_step(
            command,
            "ar.write_off.reverse",
            "ar_write_off",
            "ar.write_off.reverse.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteAccountsReceivableRepository::reverse_write_off_tx(
                    tx,
                    p.write_off_id,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ar.credit_memo.create` under the configured kernel policy.
    pub fn execute_create_credit_memo(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCreditMemo>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditMemo>> {
        self.repository_money_step(
            command,
            "ar.credit_memo.create",
            "ar_credit_memo",
            "ar.credit_memo.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteAccountsReceivableRepository::create_credit_memo_tx(tx, p)?;
                let currency = if let Some(invoice_id) = result.original_invoice_id {
                    let currency_str: String = tx
                        .query_row(
                            "SELECT currency FROM invoices WHERE id = ?1",
                            rusqlite::params![invoice_id.to_string()],
                            |row| row.get(0),
                        )
                        .map_err(db::map_db_error)?;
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
    }

    /// Execute `ar.credit_memo.apply` under the configured kernel policy.
    pub fn execute_apply_credit_memo(
        &self,
        command: &CommandEnvelope<stateset_core::ApplyCreditMemo>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditMemo>> {
        self.repository_money_step(
            command,
            "ar.credit_memo.apply",
            "ar_credit_memo",
            "ar.credit_memo.apply.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteAccountsReceivableRepository::apply_credit_memo_tx(tx, p)
                    .map_err(db::map_db_error)?;
                let currency_str: String = tx
                    .query_row(
                        "SELECT currency FROM invoices WHERE id = ?1",
                        rusqlite::params![p.invoice_id.to_string()],
                        |row| row.get(0),
                    )
                    .map_err(db::map_db_error)?;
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
    }

    /// Execute `ar.credit_memo.void` under the configured kernel policy.
    pub fn execute_void_credit_memo(
        &self,
        command: &CommandEnvelope<stateset_core::CreditMemoTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditMemo>> {
        self.repository_step(
            command,
            "ar.credit_memo.void",
            "ar_credit_memo",
            "ar.credit_memo.void.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteAccountsReceivableRepository::void_credit_memo_tx(
                    tx,
                    p.credit_memo_id,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ar.collection.log` under the configured kernel policy.
    pub fn execute_log_collection_activity(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCollectionActivity>,
    ) -> Result<ExecutionReceipt<stateset_core::CollectionActivity>> {
        self.repository_step(
            command,
            "ar.collection.log",
            "ar_collection_activity",
            "ar.collection.log.v1",
            |tx| {
                let p = &command.payload;
                let request = stateset_core::CreateCollectionActivity {
                    performed_by: Some(command.principal.id.clone()),
                    ..p.clone()
                };
                let result = db::SqliteAccountsReceivableRepository::log_collection_activity_tx(
                    tx, &request,
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `ar.collection.status.update` under the configured kernel policy.
    pub fn execute_update_collection_status(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateCollectionStatusCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::CollectionStatus>> {
        self.repository_step(
            command,
            "ar.collection.status.update",
            "invoice",
            "ar.collection.status.update.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteAccountsReceivableRepository::update_collection_status_tx(
                    tx,
                    p.invoice_id,
                    p.status,
                )
                .map_err(db::map_db_error)?;
                Ok((p.invoice_id.to_string(), p.status))
            },
        )
    }

    /// Execute `ar.dunning.send` under the configured kernel policy.
    pub fn execute_send_dunning_letter(
        &self,
        command: &CommandEnvelope<stateset_core::SendDunningLetterCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::CollectionActivity>> {
        self.repository_step(
            command,
            "ar.dunning.send",
            "ar_collection_activity",
            "ar.dunning.send.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteAccountsReceivableRepository::send_dunning_letter_tx(
                    tx,
                    p.invoice_id,
                    p.letter_type,
                    Some(command.principal.id.as_str()),
                )
                .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }
    /// Execute `invoices.create` under the configured kernel policy.
    pub fn execute_create_invoice(
        &self,
        command: &CommandEnvelope<stateset_core::CreateInvoice>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_money_step(
            command,
            "invoices.create",
            "invoice",
            "invoices.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteInvoiceRepository::create_tx(tx, p)?;
                let (amount, currency) = (result.total, result.currency);
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Execute `invoices.send` under the configured kernel policy.
    pub fn execute_send_invoice(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(command, "invoices.send", "invoice", "invoices.send.v1", |tx| {
            let p = &command.payload;
            let result =
                db::SqliteInvoiceRepository::send_tx(tx, p.invoice_id).map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `invoices.void` under the configured kernel policy.
    pub fn execute_void_invoice(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(command, "invoices.void", "invoice", "invoices.void.v1", |tx| {
            let p = &command.payload;
            let result =
                db::SqliteInvoiceRepository::void_tx(tx, p.invoice_id).map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `invoices.payment.record` under the configured kernel policy.
    pub fn execute_record_invoice_payment(
        &self,
        command: &CommandEnvelope<stateset_core::RecordInvoicePaymentCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_money_step(
            command,
            "invoices.payment.record",
            "invoice",
            "invoices.payment.record.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteInvoiceRepository::record_payment_tx(tx, p.invoice_id, &p.payment)
                        .map_err(db::map_db_error)?;
                let (amount, currency) = (p.payment.amount, result.currency);
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Execute `invoices.update` under the configured kernel policy.
    pub fn execute_update_invoice(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateInvoiceCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(command, "invoices.update", "invoice", "invoices.update.v1", |tx| {
            let p = &command.payload;
            let result = db::SqliteInvoiceRepository::update_tx(tx, p.invoice_id, &p.update)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `invoices.mark_viewed` under the configured kernel policy.
    pub fn execute_mark_invoice_viewed(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(
            command,
            "invoices.mark_viewed",
            "invoice",
            "invoices.mark_viewed.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteInvoiceRepository::mark_viewed_tx(tx, p.invoice_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `invoices.dispute` under the configured kernel policy.
    pub fn execute_dispute_invoice(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(command, "invoices.dispute", "invoice", "invoices.dispute.v1", |tx| {
            let p = &command.payload;
            let result = db::SqliteInvoiceRepository::dispute_tx(tx, p.invoice_id)
                .map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `invoices.write_off` under the configured kernel policy.
    pub fn execute_write_off_invoice(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_money_step(
            command,
            "invoices.write_off",
            "invoice",
            "invoices.write_off.v1",
            |tx| {
                let p = &command.payload;
                let (result, amount) = db::SqliteInvoiceRepository::write_off_tx(tx, p.invoice_id)?;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Execute `invoices.item.add` under the configured kernel policy.
    pub fn execute_add_invoice_item(
        &self,
        command: &CommandEnvelope<stateset_core::AddInvoiceItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::InvoiceItem>> {
        self.repository_step(
            command,
            "invoices.item.add",
            "invoice",
            "invoices.item.add.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteInvoiceRepository::add_item_tx(tx, p.invoice_id, &p.item)?;
                Ok((result.invoice_id.to_string(), result))
            },
        )
    }

    /// Execute `invoices.item.update` under the configured kernel policy.
    pub fn execute_update_invoice_item(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateInvoiceItemCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::InvoiceItem>> {
        self.repository_step(
            command,
            "invoices.item.update",
            "invoice",
            "invoices.item.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteInvoiceRepository::update_item_tx(tx, p.item_id, &p.item)?;
                Ok((result.invoice_id.to_string(), result))
            },
        )
    }

    /// Execute `invoices.item.remove` under the configured kernel policy.
    pub fn execute_remove_invoice_item(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceItemTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "invoices.item.remove",
            "invoice",
            "invoices.item.remove.v1",
            |tx| {
                let p = &command.payload;
                let invoice_id = db::SqliteInvoiceRepository::remove_item_tx(tx, p.item_id)?;
                Ok((invoice_id.to_string(), p.item_id))
            },
        )
    }

    /// Execute `invoices.recalculate` under the configured kernel policy.
    pub fn execute_recalculate_invoice(
        &self,
        command: &CommandEnvelope<stateset_core::InvoiceTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Invoice>> {
        self.repository_step(
            command,
            "invoices.recalculate",
            "invoice",
            "invoices.recalculate.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteInvoiceRepository::recalculate_tx(tx, p.invoice_id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }
}
