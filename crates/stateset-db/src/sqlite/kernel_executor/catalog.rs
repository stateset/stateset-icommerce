//! Governed warranty, catalog, tax and operational mutations.
use super::*;
use crate::sqlite as db;
use rust_decimal::Decimal;

fn validate_rate(rate: &stateset_core::SetExchangeRate) -> Result<()> {
    if rate.rate <= Decimal::ZERO
        || rate.rate.scale() > 10
        || rate.rate >= Decimal::from(10_000_000_000u64)
    {
        return Err(CommerceError::ValidationError(
            "Exchange rate must be positive and fit NUMERIC(20,10)".into(),
        ));
    }
    Ok(())
}

impl SqliteKernelExecutor {
    /// Apply `warranties.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_warranty(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWarranty>,
    ) -> Result<ExecutionReceipt<stateset_core::Warranty>> {
        self.repository_step(
            command,
            "warranties.create",
            "warranty",
            "warranties.create.v1",
            |tx| {
                let p = &command.payload;
                if p.duration_months.is_some_and(|months| {
                    months <= 0
                        || (p.end_date.is_none()
                            && chrono::Duration::try_days(i64::from(months) * 30)
                                .and_then(|duration| {
                                    p.start_date
                                        .or(p.purchase_date)
                                        .unwrap_or_else(chrono::Utc::now)
                                        .checked_add_signed(duration)
                                })
                                .is_none())
                }) {
                    return Err(CommerceError::ValidationError(
                        "Warranty duration is out of range".into(),
                    ));
                }
                let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                    .create_in_tx(tx, p.clone())
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `warranties.claim.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_warranty_claim(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWarrantyClaim>,
    ) -> Result<ExecutionReceipt<stateset_core::WarrantyClaim>> {
        self.repository_step(
            command,
            "warranties.claim.create",
            "warranty_claim",
            "warranties.claim.create.v1",
            |tx| {
                let p = &command.payload;
                if p.issue_description.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Issue description is required".into(),
                    ));
                }
                let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                    .create_claim_in_tx(tx, p.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `warranties.claim.approve` with the caller's kernel policy and receipt transaction.
    pub fn execute_approve_warranty_claim(
        &self,
        command: &CommandEnvelope<stateset_core::ApproveWarrantyClaim>,
    ) -> Result<ExecutionReceipt<stateset_core::WarrantyClaim>> {
        self.repository_step(
            command,
            "warranties.claim.approve",
            "warranty_claim",
            "warranties.claim.approve.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                    .approve_claim_in_tx(tx, p.claim_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `warranties.claim.deny` with the caller's kernel policy and receipt transaction.
    pub fn execute_deny_warranty_claim(
        &self,
        command: &CommandEnvelope<stateset_core::DenyWarrantyClaim>,
    ) -> Result<ExecutionReceipt<stateset_core::WarrantyClaim>> {
        self.repository_step(
            command,
            "warranties.claim.deny",
            "warranty_claim",
            "warranties.claim.deny.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                    .deny_claim_in_tx(tx, p.claim_id, &p.reason)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `warranties.claim.complete` with the caller's kernel policy and receipt transaction.
    pub fn execute_complete_warranty_claim(
        &self,
        command: &CommandEnvelope<stateset_core::CompleteWarrantyClaim>,
    ) -> Result<ExecutionReceipt<stateset_core::WarrantyClaim>> {
        self.repository_step(
            command,
            "warranties.claim.complete",
            "warranty_claim",
            "warranties.claim.complete.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                    .complete_claim_in_tx(tx, p.claim_id, p.resolution)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `warranties.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_warranty(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateWarrantyRecord>,
    ) -> Result<ExecutionReceipt<stateset_core::Warranty>> {
        self.repository_step(
            command,
            "warranties.update",
            "warranty",
            "warranties.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                    .update_in_tx(
                        tx,
                        p.warranty_id,
                        stateset_core::UpdateWarranty {
                            status: p.status,
                            serial_number: p.serial_number.clone(),
                            end_date: p.end_date,
                            coverage_description: p.coverage_description.clone(),
                            terms: p.terms.clone(),
                            notes: p.notes.clone(),
                        },
                    )
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `warranties.void` with the caller's kernel policy and receipt transaction.
    pub fn execute_void_warranty(
        &self,
        command: &CommandEnvelope<stateset_core::WarrantyTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Warranty>> {
        self.repository_step(command, "warranties.void", "warranty", "warranties.void.v1", |tx| {
            let p = &command.payload;
            let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                .void_in_tx(tx, p.warranty_id)
                .map_err(db::map_db_error)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Apply `warranties.expire` with the caller's kernel policy and receipt transaction.
    pub fn execute_expire_warranty(
        &self,
        command: &CommandEnvelope<stateset_core::WarrantyTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Warranty>> {
        self.repository_step(
            command,
            "warranties.expire",
            "warranty",
            "warranties.expire.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                    .expire_in_tx(tx, p.warranty_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `warranties.transfer` with the caller's kernel policy and receipt transaction.
    pub fn execute_transfer_warranty(
        &self,
        command: &CommandEnvelope<stateset_core::TransferWarranty>,
    ) -> Result<ExecutionReceipt<stateset_core::Warranty>> {
        self.repository_step(
            command,
            "warranties.transfer",
            "warranty",
            "warranties.transfer.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                    .transfer_in_tx(tx, p.warranty_id, p.new_customer_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `warranties.claim.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_warranty_claim(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateWarrantyClaimRecord>,
    ) -> Result<ExecutionReceipt<stateset_core::WarrantyClaim>> {
        self.repository_step(
            command,
            "warranties.claim.update",
            "warranty_claim",
            "warranties.claim.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                    .update_claim_in_tx(
                        tx,
                        p.claim_id,
                        stateset_core::UpdateWarrantyClaim {
                            status: p.status,
                            resolution: p.resolution,
                            repair_cost: p.repair_cost,
                            replacement_product_id: p.replacement_product_id,
                            refund_amount: p.refund_amount,
                            denial_reason: p.denial_reason.clone(),
                            internal_notes: p.internal_notes.clone(),
                            customer_notes: p.customer_notes.clone(),
                        },
                    )
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `warranties.claim.cancel` with the caller's kernel policy and receipt transaction.
    pub fn execute_cancel_warranty_claim(
        &self,
        command: &CommandEnvelope<stateset_core::CancelWarrantyClaim>,
    ) -> Result<ExecutionReceipt<stateset_core::WarrantyClaim>> {
        self.repository_step(
            command,
            "warranties.claim.cancel",
            "warranty_claim",
            "warranties.claim.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWarrantyRepository::new(self.pool.clone())
                    .cancel_claim_in_tx(tx, p.claim_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `credit.account.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_credit_account(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCreditAccount>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditAccount>> {
        self.repository_money_step(
            command,
            "credit.account.create",
            "credit_account",
            "credit.account.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .create_credit_account_in_tx(tx, p.clone())?;
                let amount = result.credit_limit;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Apply `credit.account.adjust_limit` with the caller's kernel policy and receipt transaction.
    pub fn execute_adjust_credit_limit(
        &self,
        command: &CommandEnvelope<stateset_core::AdjustCustomerCreditLimit>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditAccount>> {
        self.repository_money_step(
            command,
            "credit.account.adjust_limit",
            "credit_account",
            "credit.account.adjust_limit.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .adjust_credit_limit_in_tx(tx, p.customer_id, p.new_limit, &p.reason)?;
                let amount = result.credit_limit;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Apply `credit.account.suspend` with the caller's kernel policy and receipt transaction.
    pub fn execute_suspend_credit_account(
        &self,
        command: &CommandEnvelope<stateset_core::SuspendCustomerCredit>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditAccount>> {
        self.repository_step(
            command,
            "credit.account.suspend",
            "credit_account",
            "credit.account.suspend.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .suspend_credit_account_in_tx(tx, p.customer_id, &p.reason)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `credit.account.reactivate` with the caller's kernel policy and receipt transaction.
    pub fn execute_reactivate_credit_account(
        &self,
        command: &CommandEnvelope<stateset_core::ReactivateCustomerCredit>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditAccount>> {
        self.repository_step(
            command,
            "credit.account.reactivate",
            "credit_account",
            "credit.account.reactivate.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .reactivate_credit_account_in_tx(tx, p.customer_id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `credit.account.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_credit_account(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateCustomerCreditAccount>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditAccount>> {
        self.repository_money_step(
            command,
            "credit.account.update",
            "credit_account",
            "credit.account.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .update_credit_account_in_tx(
                        tx,
                        p.credit_account_id,
                        stateset_core::UpdateCreditAccount {
                            credit_limit: p.credit_limit,
                            status: p.status,
                            payment_terms: p.payment_terms.clone(),
                            risk_rating: p.risk_rating,
                            notes: p.notes.clone(),
                        },
                    )?;
                let amount = result.credit_limit;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Apply `credit.reservation.reserve` with the caller's kernel policy and receipt transaction.
    pub fn execute_reserve_credit(
        &self,
        command: &CommandEnvelope<stateset_core::ReserveCustomerCredit>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditAccount>> {
        self.repository_money_step(
            command,
            "credit.reservation.reserve",
            "credit_account",
            "credit.reservation.reserve.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .reserve_credit_in_tx(tx, p.customer_id, p.order_id, p.amount)?;
                let amount = p.amount;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Apply `credit.reservation.release` with the caller's kernel policy and receipt transaction.
    pub fn execute_release_credit_reservation(
        &self,
        command: &CommandEnvelope<stateset_core::ReleaseCustomerCreditReservation>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditAccount>> {
        self.repository_step(
            command,
            "credit.reservation.release",
            "credit_account",
            "credit.reservation.release.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .release_credit_reservation_in_tx(tx, p.customer_id, p.order_id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `credit.charge` with the caller's kernel policy and receipt transaction.
    pub fn execute_charge_credit(
        &self,
        command: &CommandEnvelope<stateset_core::ChargeCustomerCredit>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditAccount>> {
        self.repository_money_step(
            command,
            "credit.charge",
            "credit_account",
            "credit.charge.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .charge_credit_in_tx(tx, p.customer_id, p.order_id, p.amount)?;
                let amount = p.amount;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Apply `credit.payment.apply` with the caller's kernel policy and receipt transaction.
    pub fn execute_apply_credit_payment(
        &self,
        command: &CommandEnvelope<stateset_core::ApplyCustomerCreditPayment>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditAccount>> {
        self.repository_money_step(
            command,
            "credit.payment.apply",
            "credit_account",
            "credit.payment.apply.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .apply_payment_in_tx(tx, p.customer_id, p.amount, p.reference_id)?;
                let amount = p.amount;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Apply `credit.hold.place` with the caller's kernel policy and receipt transaction.
    pub fn execute_place_credit_hold(
        &self,
        command: &CommandEnvelope<stateset_core::PlaceCreditHold>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditHold>> {
        self.repository_money_step(
            command,
            "credit.hold.place",
            "credit_hold",
            "credit.hold.place.v1",
            |tx| {
                let p = &command.payload;
                if p.hold_amount < Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Credit hold amount must be non-negative".into(),
                    ));
                }
                let repo = db::SqliteCreditRepository::new(self.pool.clone());
                let currency = repo
                    .get_credit_account_by_customer_on(tx, p.customer_id)?
                    .map(|account| account.currency)
                    .unwrap_or(stateset_core::CurrencyCode::USD);
                let result = repo.place_hold_in_tx(
                    tx,
                    stateset_core::PlaceCreditHold {
                        placed_by: Some(command.principal.id.clone()),
                        ..p.clone()
                    },
                )?;
                let amount = result.hold_amount;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Apply `credit.hold.release` with the caller's kernel policy and receipt transaction.
    pub fn execute_release_credit_hold(
        &self,
        command: &CommandEnvelope<stateset_core::ReleaseCreditHold>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditHold>> {
        self.repository_step(
            command,
            "credit.hold.release",
            "credit_hold",
            "credit.hold.release.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .release_hold_in_tx(
                        tx,
                        stateset_core::ReleaseCreditHold {
                            released_by: Some(command.principal.id.clone()),
                            ..p.clone()
                        },
                    )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `credit.application.submit` with the caller's kernel policy and receipt transaction.
    pub fn execute_submit_credit_application(
        &self,
        command: &CommandEnvelope<stateset_core::SubmitCreditApplication>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditApplication>> {
        self.repository_money_step(
            command,
            "credit.application.submit",
            "credit_application",
            "credit.application.submit.v1",
            |tx| {
                let p = &command.payload;
                if p.requested_limit <= Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Requested credit limit must be positive".into(),
                    ));
                }
                let repo = db::SqliteCreditRepository::new(self.pool.clone());
                let currency = repo
                    .get_credit_account_by_customer_on(tx, p.customer_id)?
                    .map(|account| account.currency)
                    .unwrap_or(stateset_core::CurrencyCode::USD);
                let result = repo.submit_application_in_tx(tx, p.clone())?;
                let amount = result.requested_limit;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Apply `credit.application.review` with the caller's kernel policy and receipt transaction.
    pub fn execute_review_credit_application(
        &self,
        command: &CommandEnvelope<stateset_core::ReviewCustomerCreditApplication>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditApplication>> {
        self.repository_money_step(
            command,
            "credit.application.review",
            "credit_application",
            "credit.application.review.v1",
            |tx| {
                let p = &command.payload;
                if let Some(limit) = p.approved_limit
                    && limit < Decimal::ZERO
                {
                    return Err(CommerceError::ValidationError(
                        "Approved credit limit must be non-negative".into(),
                    ));
                }
                let repo = db::SqliteCreditRepository::new(self.pool.clone());
                let result = repo.review_application_in_tx(
                    tx,
                    stateset_core::ReviewCreditApplication {
                        application_id: p.application_id,
                        approved_limit: p.approved_limit,
                        status: p.status,
                        reviewed_by: command.principal.id.clone(),
                        decision_notes: p.decision_notes.clone(),
                    },
                )?;
                let currency = repo
                    .get_credit_account_by_customer_on(tx, result.customer_id)?
                    .map(|account| account.currency)
                    .unwrap_or(stateset_core::CurrencyCode::USD);
                let amount = result.approved_limit.unwrap_or(Decimal::ZERO);
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Apply `credit.application.withdraw` with the caller's kernel policy and receipt transaction.
    pub fn execute_withdraw_credit_application(
        &self,
        command: &CommandEnvelope<stateset_core::CreditApplicationTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditApplication>> {
        self.repository_step(
            command,
            "credit.application.withdraw",
            "credit_application",
            "credit.application.withdraw.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCreditRepository::new(self.pool.clone())
                    .withdraw_application_in_tx(tx, p.application_id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `credit.transaction.record` with the caller's kernel policy and receipt transaction.
    pub fn execute_record_credit_transaction(
        &self,
        command: &CommandEnvelope<stateset_core::RecordCreditTransaction>,
    ) -> Result<ExecutionReceipt<stateset_core::CreditTransaction>> {
        self.repository_money_step(
            command,
            "credit.transaction.record",
            "credit_transaction",
            "credit.transaction.record.v1",
            |tx| {
                let p = &command.payload;
                let repo = db::SqliteCreditRepository::new(self.pool.clone());
                let account = repo
                    .get_credit_account_by_customer_on(tx, p.customer_id)?
                    .ok_or(CommerceError::NotFound)?;
                let result = repo.record_transaction_in_tx(tx, p.clone())?;
                let amount = result.amount.abs();
                let currency = account.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
    }

    /// Apply `costs.item.set` with the caller's kernel policy and receipt transaction.
    pub fn execute_set_item_cost(
        &self,
        command: &CommandEnvelope<stateset_core::SetItemCost>,
    ) -> Result<ExecutionReceipt<stateset_core::ItemCost>> {
        self.repository_money_step(
            command,
            "costs.item.set",
            "item_cost",
            "costs.item.set.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCostAccountingRepository::new(self.pool.clone())
                    .set_item_cost_in_tx(tx, p.clone())?;
                let amount = result.standard_cost;
                let currency = result.currency;
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Apply `costs.item.average` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_average_item_cost(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateAverageItemCost>,
    ) -> Result<ExecutionReceipt<stateset_core::ItemCost>> {
        self.repository_money_step(
            command,
            "costs.item.average",
            "item_cost",
            "costs.item.average.v1",
            |tx| {
                let p = &command.payload;
                if p.quantity <= Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Receipt quantity must be positive".into(),
                    ));
                }
                let result = db::SqliteCostAccountingRepository::new(self.pool.clone())
                    .update_average_cost_in_tx(tx, &p.sku, p.quantity, p.unit_cost)?;
                let amount = result.average_cost;
                let currency = result.currency;
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Apply `costs.layer.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_cost_layer(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCostLayer>,
    ) -> Result<ExecutionReceipt<stateset_core::CostLayer>> {
        self.repository_money_step(
            command,
            "costs.layer.create",
            "cost_layer",
            "costs.layer.create.v1",
            |tx| {
                let p = &command.payload;
                if p.quantity <= Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Cost layer quantity must be positive".into(),
                    ));
                }
                if p.unit_cost < Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Cost layer unit cost must be non-negative".into(),
                    ));
                }
                let repo = db::SqliteCostAccountingRepository::new(self.pool.clone());
                let currency = repo
                    .get_item_cost_on(tx, &p.sku)?
                    .map(|cost| cost.currency)
                    .unwrap_or(stateset_core::CurrencyCode::USD);
                let result = repo.create_cost_layer_in_tx(tx, p.clone())?;
                let amount = result.total_cost;
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Apply `costs.variance.record` with the caller's kernel policy and receipt transaction.
    pub fn execute_record_cost_variance(
        &self,
        command: &CommandEnvelope<stateset_core::RecordCostVariance>,
    ) -> Result<ExecutionReceipt<stateset_core::CostVariance>> {
        self.repository_money_step(
            command,
            "costs.variance.record",
            "cost_variance",
            "costs.variance.record.v1",
            |tx| {
                let p = &command.payload;
                if p.quantity <= Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Cost variance quantity must be positive".into(),
                    ));
                }
                if p.standard_cost < Decimal::ZERO || p.actual_cost < Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Cost variance unit costs must be non-negative".into(),
                    ));
                }
                let repo = db::SqliteCostAccountingRepository::new(self.pool.clone());
                let currency = repo
                    .get_item_cost_on(tx, &p.sku)?
                    .map(|cost| cost.currency)
                    .unwrap_or(stateset_core::CurrencyCode::USD);
                let result = repo.record_variance_in_tx(tx, p.clone())?;
                let amount = result.total_variance.abs();
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Apply `costs.adjustment.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_cost_adjustment(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCostAdjustment>,
    ) -> Result<ExecutionReceipt<stateset_core::CostAdjustment>> {
        self.repository_money_step(
            command,
            "costs.adjustment.create",
            "cost_adjustment",
            "costs.adjustment.create.v1",
            |tx| {
                let p = &command.payload;
                let repo = db::SqliteCostAccountingRepository::new(self.pool.clone());
                let currency = repo
                    .get_item_cost_on(tx, &p.sku)?
                    .map(|cost| cost.currency)
                    .unwrap_or(stateset_core::CurrencyCode::USD);
                let result = repo.create_adjustment_in_tx(
                    tx,
                    stateset_core::CreateCostAdjustment {
                        created_by: Some(command.principal.id.clone()),
                        ..p.clone()
                    },
                )?;
                let amount = result.new_cost;
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Apply `costs.adjustment.approve` with the caller's kernel policy and receipt transaction.
    pub fn execute_approve_cost_adjustment(
        &self,
        command: &CommandEnvelope<stateset_core::CostAdjustmentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CostAdjustment>> {
        self.repository_money_step(
            command,
            "costs.adjustment.approve",
            "cost_adjustment",
            "costs.adjustment.approve.v1",
            |tx| {
                let p = &command.payload;
                let repo = db::SqliteCostAccountingRepository::new(self.pool.clone());
                if let Some(existing) = repo.get_adjustment_on(tx, p.adjustment_id)?
                    && existing.created_by.as_deref() == Some(command.principal.id.as_str())
                {
                    return Err(CommerceError::Conflict(
                        "Maker cannot approve their own cost adjustment".into(),
                    ));
                }
                let result =
                    repo.approve_adjustment_in_tx(tx, p.adjustment_id, &command.principal.id)?;
                let currency = repo
                    .get_item_cost_on(tx, &result.sku)?
                    .map(|cost| cost.currency)
                    .unwrap_or(stateset_core::CurrencyCode::USD);
                let amount = result.new_cost;
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Apply `costs.adjustment.apply` with the caller's kernel policy and receipt transaction.
    pub fn execute_apply_cost_adjustment(
        &self,
        command: &CommandEnvelope<stateset_core::CostAdjustmentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CostAdjustment>> {
        self.repository_money_step(
            command,
            "costs.adjustment.apply",
            "cost_adjustment",
            "costs.adjustment.apply.v1",
            |tx| {
                let p = &command.payload;
                let repo = db::SqliteCostAccountingRepository::new(self.pool.clone());
                let result = repo.apply_adjustment_in_tx(tx, p.adjustment_id)?;
                let currency = repo
                    .get_item_cost_on(tx, &result.sku)?
                    .map(|cost| cost.currency)
                    .unwrap_or(stateset_core::CurrencyCode::USD);
                let amount = result.new_cost;
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Apply `costs.adjustment.reject` with the caller's kernel policy and receipt transaction.
    pub fn execute_reject_cost_adjustment(
        &self,
        command: &CommandEnvelope<stateset_core::CostAdjustmentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CostAdjustment>> {
        self.repository_step(
            command,
            "costs.adjustment.reject",
            "cost_adjustment",
            "costs.adjustment.reject.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCostAccountingRepository::new(self.pool.clone())
                    .reject_adjustment_in_tx(tx, p.adjustment_id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `costs.rollup.calculate` with the caller's kernel policy and receipt transaction.
    pub fn execute_calculate_cost_rollup(
        &self,
        command: &CommandEnvelope<stateset_core::CalculateCostRollup>,
    ) -> Result<ExecutionReceipt<stateset_core::CostRollup>> {
        self.repository_money_step(
            command,
            "costs.rollup.calculate",
            "cost_rollup",
            "costs.rollup.calculate.v1",
            |tx| {
                let p = &command.payload;
                let repo = db::SqliteCostAccountingRepository::new(self.pool.clone());
                let result = repo.calculate_rollup_in_tx(tx, &p.sku, p.bom_id)?;
                let currency = repo
                    .get_item_cost_on(tx, &result.sku)?
                    .map(|cost| cost.currency)
                    .unwrap_or(stateset_core::CurrencyCode::USD);
                let amount = result.total_cost;
                Ok((result.id.to_string(), result, amount, currency, None))
            },
        )
    }

    /// Apply `currency.rate.set` with the caller's kernel policy and receipt transaction.
    pub fn execute_set_exchange_rate(
        &self,
        command: &CommandEnvelope<stateset_core::SetExchangeRate>,
    ) -> Result<ExecutionReceipt<stateset_core::ExchangeRate>> {
        self.repository_step(
            command,
            "currency.rate.set",
            "exchange_rate",
            "currency.rate.set.v1",
            |tx| {
                let p = &command.payload;
                validate_rate(p)?;
                let result = db::SqliteCurrencyRepository::new(self.pool.clone())
                    .set_rate_in_tx(tx, p.clone())
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `currency.rate.set_many` with the caller's kernel policy and receipt transaction.
    pub fn execute_set_exchange_rates(
        &self,
        command: &CommandEnvelope<stateset_core::PublishExchangeRates>,
    ) -> Result<ExecutionReceipt<Vec<stateset_core::ExchangeRate>>> {
        self.repository_step(
            command,
            "currency.rate.set_many",
            "exchange_rate",
            "currency.rate.set_many.v1",
            |tx| {
                let p = &command.payload;
                if p.rates.is_empty() || p.rates.len() > 1000 {
                    return Err(CommerceError::ValidationError(
                        "Expected between 1 and 1000 exchange rates".into(),
                    ));
                }
                let mut result = Vec::with_capacity(p.rates.len());
                for rate in &p.rates {
                    validate_rate(rate)?;
                    result.push(
                        db::SqliteCurrencyRepository::new(self.pool.clone())
                            .set_rate_in_tx(tx, rate.clone())
                            .map_err(db::map_db_error)?,
                    );
                }
                Ok((command.command_id.to_string(), result))
            },
        )
    }

    /// Apply `currency.rate.delete` with the caller's kernel policy and receipt transaction.
    pub fn execute_delete_exchange_rate(
        &self,
        command: &CommandEnvelope<stateset_core::RemoveExchangeRate>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "currency.rate.delete",
            "exchange_rate",
            "currency.rate.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteCurrencyRepository::new(self.pool.clone())
                    .delete_rate_in_tx(tx, p.rate_id)
                    .map_err(db::map_db_error)?;
                let result = p.rate_id;
                Ok((p.rate_id.to_string(), result))
            },
        )
    }

    /// Apply `currency.settings.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_currency_settings(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeStoreCurrency>,
    ) -> Result<ExecutionReceipt<stateset_core::StoreCurrencySettings>> {
        self.repository_step(
            command,
            "currency.settings.update",
            "currency_settings",
            "currency.settings.update.v1",
            |tx| {
                let p = &command.payload;
                let repo = db::SqliteCurrencyRepository::new(self.pool.clone());
                let mut settings = repo.get_settings_on(tx)?;
                if let Some(value) = &p.base_currency {
                    settings.base_currency = *value;
                }
                if let Some(value) = &p.enabled_currencies {
                    settings.enabled_currencies = value.clone();
                }
                if let Some(value) = &p.auto_convert {
                    settings.auto_convert = *value;
                }
                if let Some(value) = &p.rounding_mode {
                    settings.rounding_mode = *value;
                }
                let result = db::SqliteCurrencyRepository::new(self.pool.clone())
                    .update_settings_in_tx(tx, settings)?;
                Ok(("default".to_string(), result))
            },
        )
    }

    /// Apply `currency.settings.base` with the caller's kernel policy and receipt transaction.
    pub fn execute_set_base_currency(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeBaseCurrency>,
    ) -> Result<ExecutionReceipt<stateset_core::StoreCurrencySettings>> {
        self.repository_step(
            command,
            "currency.settings.base",
            "currency_settings",
            "currency.settings.base.v1",
            |tx| {
                let p = &command.payload;
                let repo = db::SqliteCurrencyRepository::new(self.pool.clone());
                let mut settings = repo.get_settings_on(tx)?;
                settings.base_currency = p.currency;
                let result = db::SqliteCurrencyRepository::new(self.pool.clone())
                    .update_settings_in_tx(tx, settings)?;
                Ok(("default".to_string(), result))
            },
        )
    }

    /// Apply `currency.settings.enable` with the caller's kernel policy and receipt transaction.
    pub fn execute_enable_currencies(
        &self,
        command: &CommandEnvelope<stateset_core::EnableStoreCurrencies>,
    ) -> Result<ExecutionReceipt<stateset_core::StoreCurrencySettings>> {
        self.repository_step(
            command,
            "currency.settings.enable",
            "currency_settings",
            "currency.settings.enable.v1",
            |tx| {
                let p = &command.payload;
                let repo = db::SqliteCurrencyRepository::new(self.pool.clone());
                let mut settings = repo.get_settings_on(tx)?;
                settings.enabled_currencies = p.currencies.clone();
                let result = db::SqliteCurrencyRepository::new(self.pool.clone())
                    .update_settings_in_tx(tx, settings)?;
                Ok(("default".to_string(), result))
            },
        )
    }

    /// Apply `tax.jurisdiction.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_tax_jurisdiction(
        &self,
        command: &CommandEnvelope<stateset_core::CreateTaxJurisdiction>,
    ) -> Result<ExecutionReceipt<stateset_core::TaxJurisdiction>> {
        self.repository_step(
            command,
            "tax.jurisdiction.create",
            "tax_jurisdiction",
            "tax.jurisdiction.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteTaxRepository::new(self.pool.clone())
                    .create_jurisdiction_in_tx(tx, p.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `tax.rate.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_tax_rate(
        &self,
        command: &CommandEnvelope<stateset_core::RegisterTaxRate>,
    ) -> Result<ExecutionReceipt<stateset_core::TaxRate>> {
        self.repository_step(command, "tax.rate.create", "tax_rate", "tax.rate.create.v1", |tx| {
            let p = &command.payload;
            if p.rate < Decimal::ZERO {
                return Err(CommerceError::ValidationError("Tax rate must be nonnegative".into()));
            }
            let input = stateset_core::CreateTaxRate {
                jurisdiction_id: p.jurisdiction_id,
                tax_type: p.tax_type,
                product_category: p.product_category.unwrap_or_default(),
                rate: p.rate,
                name: p.name.clone(),
                is_compound: p.is_compound.unwrap_or_default(),
                effective_from: p.effective_from.unwrap_or_else(|| chrono::Utc::now().date_naive()),
                effective_to: p.effective_to,
                ..Default::default()
            };
            let result =
                db::SqliteTaxRepository::new(self.pool.clone()).create_rate_in_tx(tx, input)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Apply `tax.exemption.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_tax_exemption(
        &self,
        command: &CommandEnvelope<stateset_core::IssueCustomerTaxExemption>,
    ) -> Result<ExecutionReceipt<stateset_core::TaxExemption>> {
        self.repository_step(
            command,
            "tax.exemption.create",
            "tax_exemption",
            "tax.exemption.create.v1",
            |tx| {
                let p = &command.payload;
                let input = stateset_core::CreateTaxExemption {
                    customer_id: p.customer_id,
                    exemption_type: p.exemption_type,
                    certificate_number: p.certificate_number.clone(),
                    issuing_authority: p.issuing_authority.clone(),
                    jurisdiction_ids: vec![],
                    exempt_categories: vec![],
                    effective_from: chrono::Utc::now().date_naive(),
                    expires_at: p.expires_at,
                    notes: None,
                };
                let result = db::SqliteTaxRepository::new(self.pool.clone())
                    .create_exemption_in_tx(tx, input)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `tax.settings.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_tax_settings(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeStoreTax>,
    ) -> Result<ExecutionReceipt<stateset_core::TaxSettings>> {
        self.repository_step(
            command,
            "tax.settings.update",
            "tax_settings",
            "tax.settings.update.v1",
            |tx| {
                let p = &command.payload;
                let repo = db::SqliteTaxRepository::new(self.pool.clone());
                let mut settings = repo.get_settings_on(tx)?;
                if let Some(value) = &p.enabled {
                    settings.enabled = *value;
                }
                if let Some(value) = &p.calculation_method {
                    settings.calculation_method = *value;
                }
                if let Some(value) = &p.compound_method {
                    settings.compound_method = *value;
                }
                if let Some(value) = &p.tax_shipping {
                    settings.tax_shipping = *value;
                }
                if let Some(value) = &p.tax_handling {
                    settings.tax_handling = *value;
                }
                if let Some(value) = &p.default_product_category {
                    settings.default_product_category = *value;
                }
                if let Some(value) = &p.rounding_mode {
                    settings.rounding_mode = value.clone();
                }
                if let Some(value) = &p.decimal_places {
                    settings.decimal_places = *value;
                }
                if let Some(value) = &p.tax_provider {
                    settings.tax_provider = Some(value.clone());
                }
                let result = db::SqliteTaxRepository::new(self.pool.clone())
                    .update_settings_in_tx(tx, settings)?;

                let mut result = result;
                result.provider_credentials = None;
                Ok(("default".to_string(), result))
            },
        )
    }

    /// Apply `tax.settings.enable` with the caller's kernel policy and receipt transaction.
    pub fn execute_set_tax_enabled(
        &self,
        command: &CommandEnvelope<stateset_core::EnableStoreTax>,
    ) -> Result<ExecutionReceipt<stateset_core::TaxSettings>> {
        self.repository_step(
            command,
            "tax.settings.enable",
            "tax_settings",
            "tax.settings.enable.v1",
            |tx| {
                let p = &command.payload;
                let repo = db::SqliteTaxRepository::new(self.pool.clone());
                let mut settings = repo.get_settings_on(tx)?;
                settings.enabled = p.enabled;
                let result = db::SqliteTaxRepository::new(self.pool.clone())
                    .update_settings_in_tx(tx, settings)?;

                let mut result = result;
                result.provider_credentials = None;
                Ok(("default".to_string(), result))
            },
        )
    }

    /// Apply `custom_objects.type.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_custom_object_type(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCustomObjectType>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomObjectType>> {
        self.repository_step(
            command,
            "custom_objects.type.create",
            "type",
            "custom_objects.type.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCustomObjectRepository::new(self.pool.clone())
                    .create_type_in_tx(tx, p.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `custom_objects.type.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_custom_object_type(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomObjectType>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomObjectType>> {
        self.repository_step(
            command,
            "custom_objects.type.update",
            "type",
            "custom_objects.type.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCustomObjectRepository::new(self.pool.clone())
                    .update_type_in_tx(tx, p.id, p.changes.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `custom_objects.type.delete` with the caller's kernel policy and receipt transaction.
    pub fn execute_delete_custom_object_type(
        &self,
        command: &CommandEnvelope<stateset_core::CustomObjectTypeTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "custom_objects.type.delete",
            "type",
            "custom_objects.type.delete.v1",
            |tx| {
                let p = &command.payload;
                let has_records: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM custom_object_records WHERE type_id = ?)",
                        [p.id.to_string()],
                        |row| row.get(0),
                    )
                    .map_err(db::map_db_error)?;
                if has_records {
                    return Err(CommerceError::Conflict(
                        "Delete the records of this type first".into(),
                    ));
                }
                db::SqliteCustomObjectRepository::new(self.pool.clone())
                    .delete_type_in_tx(tx, p.id)
                    .map_err(db::map_db_error)?;
                let result = p.id;
                Ok((p.id.to_string(), result))
            },
        )
    }

    /// Apply `custom_objects.record.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_custom_object(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCustomObject>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomObject>> {
        self.repository_step(
            command,
            "custom_objects.record.create",
            "object",
            "custom_objects.record.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCustomObjectRepository::new(self.pool.clone())
                    .create_object_in_tx(tx, p.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `custom_objects.record.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_custom_object(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomObject>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomObject>> {
        self.repository_step(
            command,
            "custom_objects.record.update",
            "object",
            "custom_objects.record.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteCustomObjectRepository::new(self.pool.clone())
                    .update_object_in_tx(tx, p.id, p.changes.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `custom_objects.record.delete` with the caller's kernel policy and receipt transaction.
    pub fn execute_delete_custom_object(
        &self,
        command: &CommandEnvelope<stateset_core::CustomObjectTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "custom_objects.record.delete",
            "object",
            "custom_objects.record.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteCustomObjectRepository::new(self.pool.clone())
                    .delete_object_in_tx(tx, p.id)
                    .map_err(db::map_db_error)?;
                let result = p.id;
                Ok((p.id.to_string(), result))
            },
        )
    }

    /// Apply `print.station.revoke` with the caller's kernel policy and receipt transaction.
    pub fn execute_revoke_print_station(
        &self,
        command: &CommandEnvelope<stateset_core::PrintStationTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PrintStation>> {
        self.repository_step(
            command,
            "print.station.revoke",
            "print_station",
            "print.station.revoke.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePrintStationRepository::new(self.pool.clone())
                    .revoke_station_in_tx(tx, p.station_id)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `print.job.enqueue` with the caller's kernel policy and receipt transaction.
    pub fn execute_enqueue_print_job(
        &self,
        command: &CommandEnvelope<stateset_core::QueuePrintJob>,
    ) -> Result<ExecutionReceipt<stateset_core::PrintJob>> {
        self.repository_step(
            command,
            "print.job.enqueue",
            "print_job",
            "print.job.enqueue.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePrintStationRepository::new(self.pool.clone())
                    .enqueue_job_in_tx(tx, p.station_id, p.job.clone())
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `print.job.pick_up` with the caller's kernel policy and receipt transaction.
    pub fn execute_pick_up_next_print_job(
        &self,
        command: &CommandEnvelope<stateset_core::PrintStationTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PrintJob>> {
        self.repository_step(
            command,
            "print.job.pick_up",
            "print_job",
            "print.job.pick_up.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePrintStationRepository::new(self.pool.clone())
                    .next_job_in_tx(tx, p.station_id)
                    .map_err(db::map_db_error)?
                    .ok_or_else(|| {
                        CommerceError::Conflict("No queued job for this station".into())
                    })?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `print.job.complete` with the caller's kernel policy and receipt transaction.
    pub fn execute_complete_print_job(
        &self,
        command: &CommandEnvelope<stateset_core::ConfirmPrintJob>,
    ) -> Result<ExecutionReceipt<stateset_core::PrintJob>> {
        self.repository_step(
            command,
            "print.job.complete",
            "print_job",
            "print.job.complete.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePrintStationRepository::new(self.pool.clone())
                    .complete_job_in_tx(tx, p.job_id, p.success)
                    .map_err(db::map_db_error)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.bom.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_bom(
        &self,
        command: &CommandEnvelope<stateset_core::CreateBom>,
    ) -> Result<ExecutionReceipt<stateset_core::BillOfMaterials>> {
        self.repository_step(
            command,
            "manufacturing.bom.create",
            "bom",
            "manufacturing.bom.create.v1",
            |tx| {
                let p = &command.payload;
                if p.created_by.is_some() {
                    return Err(CommerceError::ValidationError(
                        "The command principal identifies the BOM creator".into(),
                    ));
                }
                let result = db::SqliteBomRepository::new(self.pool.clone())
                    .create_batch_atomic_in_tx(tx, vec![p.clone()])?
                    .into_iter()
                    .next()
                    .ok_or(CommerceError::NotFound)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.bom.component.add` with the caller's kernel policy and receipt transaction.
    pub fn execute_add_bom_component(
        &self,
        command: &CommandEnvelope<stateset_core::AddBomLine>,
    ) -> Result<ExecutionReceipt<stateset_core::BomComponent>> {
        self.repository_step(
            command,
            "manufacturing.bom.component.add",
            "bom_component",
            "manufacturing.bom.component.add.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBomRepository::new(self.pool.clone()).add_component_in_tx(
                    tx,
                    p.bom_id,
                    p.component.clone(),
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.bom.activate` with the caller's kernel policy and receipt transaction.
    pub fn execute_activate_bom(
        &self,
        command: &CommandEnvelope<stateset_core::ActivateBomRevision>,
    ) -> Result<ExecutionReceipt<stateset_core::BillOfMaterials>> {
        self.repository_step(
            command,
            "manufacturing.bom.activate",
            "bom",
            "manufacturing.bom.activate.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBomRepository::new(self.pool.clone())
                    .update_batch_atomic_in_tx(
                        tx,
                        vec![(
                            p.bom_id,
                            stateset_core::UpdateBom {
                                status: Some(stateset_core::BomStatus::Active),
                                ..Default::default()
                            },
                        )],
                    )?
                    .into_iter()
                    .next()
                    .ok_or(CommerceError::NotFound)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.bom.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_bom(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateBomRevision>,
    ) -> Result<ExecutionReceipt<stateset_core::BillOfMaterials>> {
        self.repository_step(
            command,
            "manufacturing.bom.update",
            "bom",
            "manufacturing.bom.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBomRepository::new(self.pool.clone())
                    .update_batch_atomic_in_tx(
                        tx,
                        vec![(
                            p.bom_id,
                            stateset_core::UpdateBom {
                                name: p.name.clone(),
                                description: p.description.clone(),
                                revision: p.revision.clone(),
                                status: p.status,
                                updated_by: None,
                            },
                        )],
                    )?
                    .into_iter()
                    .next()
                    .ok_or(CommerceError::NotFound)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.bom.component.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_bom_component(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateBomLine>,
    ) -> Result<ExecutionReceipt<stateset_core::BomComponent>> {
        self.repository_step(
            command,
            "manufacturing.bom.component.update",
            "bom_component",
            "manufacturing.bom.component.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteBomRepository::new(self.pool.clone())
                    .update_component_in_tx(tx, p.component_id, p.component.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.bom.component.remove` with the caller's kernel policy and receipt transaction.
    pub fn execute_remove_bom_component(
        &self,
        command: &CommandEnvelope<stateset_core::BomComponentTarget>,
    ) -> Result<ExecutionReceipt<serde_json::Value>> {
        self.repository_step(
            command,
            "manufacturing.bom.component.remove",
            "bom_component",
            "manufacturing.bom.component.remove.v1",
            |tx| {
                let p = &command.payload;
                let bom_id = db::SqliteBomRepository::new(self.pool.clone())
                    .remove_component_in_tx(tx, p.component_id)?;
                Ok((
                    p.component_id.to_string(),
                    serde_json::json!({
                        "removed": true,
                        "componentId": p.component_id.to_string(),
                        "bomId": bom_id.to_string(),
                    }),
                ))
            },
        )
    }

    /// Apply `manufacturing.work_order.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_work_order(
        &self,
        command: &CommandEnvelope<stateset_core::CreateWorkOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrder>> {
        self.repository_step(
            command,
            "manufacturing.work_order.create",
            "work_order",
            "manufacturing.work_order.create.v1",
            |tx| {
                let p = &command.payload;
                if p.stock.is_none() {
                    return Err(CommerceError::ValidationError(
                        "Work order stock routing is required".into(),
                    ));
                }
                let result = db::SqliteWorkOrderRepository::new(self.pool.clone())
                    .create_in_tx(tx, p.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.route` with the caller's kernel policy and receipt transaction.
    pub fn execute_configure_work_order_stock(
        &self,
        command: &CommandEnvelope<stateset_core::RouteManufacturingOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrder>> {
        self.repository_step(
            command,
            "manufacturing.work_order.route",
            "work_order",
            "manufacturing.work_order.route.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWorkOrderRepository::new(self.pool.clone()).update_in_tx(
                    tx,
                    p.id,
                    stateset_core::UpdateWorkOrder {
                        stock: Some(p.stock.clone()),
                        ..Default::default()
                    },
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.start` with the caller's kernel policy and receipt transaction.
    pub fn execute_start_work_order(
        &self,
        command: &CommandEnvelope<stateset_core::ManufacturingOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrder>> {
        self.repository_step(
            command,
            "manufacturing.work_order.start",
            "work_order",
            "manufacturing.work_order.start.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteWorkOrderRepository::new(self.pool.clone()).start_in_tx(tx, p.id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.complete` with the caller's kernel policy and receipt transaction.
    pub fn execute_complete_work_order(
        &self,
        command: &CommandEnvelope<stateset_core::CompleteManufacturingOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrder>> {
        self.repository_step(
            command,
            "manufacturing.work_order.complete",
            "work_order",
            "manufacturing.work_order.complete.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWorkOrderRepository::new(self.pool.clone())
                    .complete_in_tx(tx, p.id, p.quantity)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.cancel` with the caller's kernel policy and receipt transaction.
    pub fn execute_cancel_work_order(
        &self,
        command: &CommandEnvelope<stateset_core::ManufacturingOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrder>> {
        self.repository_step(
            command,
            "manufacturing.work_order.cancel",
            "work_order",
            "manufacturing.work_order.cancel.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteWorkOrderRepository::new(self.pool.clone()).cancel_in_tx(tx, p.id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.hold` with the caller's kernel policy and receipt transaction.
    pub fn execute_hold_work_order(
        &self,
        command: &CommandEnvelope<stateset_core::ManufacturingOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrder>> {
        self.repository_step(
            command,
            "manufacturing.work_order.hold",
            "work_order",
            "manufacturing.work_order.hold.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteWorkOrderRepository::new(self.pool.clone()).hold_in_tx(tx, p.id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.resume` with the caller's kernel policy and receipt transaction.
    pub fn execute_resume_work_order(
        &self,
        command: &CommandEnvelope<stateset_core::ManufacturingOrderTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrder>> {
        self.repository_step(
            command,
            "manufacturing.work_order.resume",
            "work_order",
            "manufacturing.work_order.resume.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteWorkOrderRepository::new(self.pool.clone()).resume_in_tx(tx, p.id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.task.add` with the caller's kernel policy and receipt transaction.
    pub fn execute_add_work_order_task(
        &self,
        command: &CommandEnvelope<stateset_core::AddManufacturingTask>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrderTask>> {
        self.repository_step(
            command,
            "manufacturing.work_order.task.add",
            "work_order_task",
            "manufacturing.work_order.task.add.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWorkOrderRepository::new(self.pool.clone()).add_task_in_tx(
                    tx,
                    p.work_order_id,
                    p.task.clone(),
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.task.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_work_order_task(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateManufacturingTask>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrderTask>> {
        self.repository_step(
            command,
            "manufacturing.work_order.task.update",
            "work_order_task",
            "manufacturing.work_order.task.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWorkOrderRepository::new(self.pool.clone())
                    .update_task_in_tx(tx, p.task_id, p.changes.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.task.remove` with the caller's kernel policy and receipt transaction.
    pub fn execute_remove_work_order_task(
        &self,
        command: &CommandEnvelope<stateset_core::ManufacturingTaskTarget>,
    ) -> Result<ExecutionReceipt<serde_json::Value>> {
        self.repository_step(
            command,
            "manufacturing.work_order.task.remove",
            "work_order_task",
            "manufacturing.work_order.task.remove.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteWorkOrderRepository::new(self.pool.clone())
                    .remove_task_in_tx(tx, p.task_id)?;
                Ok((
                    p.task_id.to_string(),
                    serde_json::json!({ "removed": true, "taskId": p.task_id.to_string() }),
                ))
            },
        )
    }

    /// Apply `manufacturing.work_order.task.start` with the caller's kernel policy and receipt transaction.
    pub fn execute_start_work_order_task(
        &self,
        command: &CommandEnvelope<stateset_core::ManufacturingTaskTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrderTask>> {
        self.repository_step(
            command,
            "manufacturing.work_order.task.start",
            "work_order_task",
            "manufacturing.work_order.task.start.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteWorkOrderRepository::new(self.pool.clone())
                    .start_task_in_tx(tx, p.task_id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.task.complete` with the caller's kernel policy and receipt transaction.
    pub fn execute_complete_work_order_task(
        &self,
        command: &CommandEnvelope<stateset_core::CompleteManufacturingTask>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrderTask>> {
        self.repository_step(
            command,
            "manufacturing.work_order.task.complete",
            "work_order_task",
            "manufacturing.work_order.task.complete.v1",
            |tx| {
                let p = &command.payload;
                if let Some(hours) = p.actual_hours
                    && hours < Decimal::ZERO
                {
                    return Err(CommerceError::ValidationError(
                        "Actual hours must be non-negative".into(),
                    ));
                }
                let result = db::SqliteWorkOrderRepository::new(self.pool.clone())
                    .complete_task_in_tx(tx, p.task_id, p.actual_hours)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.material.add` with the caller's kernel policy and receipt transaction.
    pub fn execute_add_work_order_material(
        &self,
        command: &CommandEnvelope<stateset_core::AddManufacturingMaterial>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrderMaterial>> {
        self.repository_step(
            command,
            "manufacturing.work_order.material.add",
            "work_order_material",
            "manufacturing.work_order.material.add.v1",
            |tx| {
                let p = &command.payload;
                if p.material.quantity <= Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Work order material quantity must be positive".into(),
                    ));
                }
                let result = db::SqliteWorkOrderRepository::new(self.pool.clone())
                    .add_material_in_tx(tx, p.work_order_id, p.material.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `manufacturing.work_order.material.consume` with the caller's kernel policy and receipt transaction.
    pub fn execute_consume_work_order_material(
        &self,
        command: &CommandEnvelope<stateset_core::ConsumeMaterial>,
    ) -> Result<ExecutionReceipt<stateset_core::WorkOrderMaterial>> {
        self.repository_step(
            command,
            "manufacturing.work_order.material.consume",
            "work_order_material",
            "manufacturing.work_order.material.consume.v1",
            |tx| {
                let p = &command.payload;
                if p.quantity <= Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Consumed material quantity must be positive".into(),
                    ));
                }
                let result = db::SqliteWorkOrderRepository::new(self.pool.clone())
                    .consume_material_in_tx(tx, p.material_id, p.quantity)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `promotions.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_promotion(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePromotion>,
    ) -> Result<ExecutionReceipt<stateset_core::Promotion>> {
        self.repository_step(
            command,
            "promotions.create",
            "promotion",
            "promotions.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePromotionRepository::new(self.pool.clone())
                    .create_in_tx(tx, p.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `promotions.update` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_promotion(
        &self,
        command: &CommandEnvelope<stateset_core::ChangePromotionDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Promotion>> {
        self.repository_step(
            command,
            "promotions.update",
            "promotion",
            "promotions.update.v1",
            |tx| {
                let p = &command.payload;
                if p.changes.status.is_some() {
                    return Err(CommerceError::ValidationError(
                        "Promotion status requires its own grant".into(),
                    ));
                }
                let result = db::SqlitePromotionRepository::new(self.pool.clone()).update_in_tx(
                    tx,
                    p.promotion_id,
                    p.changes.clone(),
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `promotions.update_status` with the caller's kernel policy and receipt transaction.
    pub fn execute_update_promotion_status(
        &self,
        command: &CommandEnvelope<stateset_core::ChangePromotionDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Promotion>> {
        self.repository_step(
            command,
            "promotions.update_status",
            "promotion",
            "promotions.update_status.v1",
            |tx| {
                let p = &command.payload;
                if p.changes.status.is_none() {
                    return Err(CommerceError::ValidationError(
                        "Promotion status requires its own grant".into(),
                    ));
                }
                let result = db::SqlitePromotionRepository::new(self.pool.clone()).update_in_tx(
                    tx,
                    p.promotion_id,
                    p.changes.clone(),
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `promotions.activate` with the caller's kernel policy and receipt transaction.
    pub fn execute_activate_promotion(
        &self,
        command: &CommandEnvelope<stateset_core::GovernedPromotionTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Promotion>> {
        self.repository_step(
            command,
            "promotions.activate",
            "promotion",
            "promotions.activate.v1",
            |tx| {
                let p = &command.payload;
                let change = stateset_core::UpdatePromotion {
                    status: Some(stateset_core::PromotionStatus::Active),
                    ..Default::default()
                };
                let result = db::SqlitePromotionRepository::new(self.pool.clone()).update_in_tx(
                    tx,
                    p.promotion_id,
                    change,
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `promotions.deactivate` with the caller's kernel policy and receipt transaction.
    pub fn execute_deactivate_promotion(
        &self,
        command: &CommandEnvelope<stateset_core::GovernedPromotionTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Promotion>> {
        self.repository_step(
            command,
            "promotions.deactivate",
            "promotion",
            "promotions.deactivate.v1",
            |tx| {
                let p = &command.payload;
                let change = stateset_core::UpdatePromotion {
                    status: Some(stateset_core::PromotionStatus::Paused),
                    ..Default::default()
                };
                let result = db::SqlitePromotionRepository::new(self.pool.clone()).update_in_tx(
                    tx,
                    p.promotion_id,
                    change,
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `promotions.delete` with the caller's kernel policy and receipt transaction.
    pub fn execute_delete_promotion(
        &self,
        command: &CommandEnvelope<stateset_core::GovernedPromotionTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::PromotionId>> {
        self.repository_step(
            command,
            "promotions.delete",
            "promotion",
            "promotions.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqlitePromotionRepository::new(self.pool.clone())
                    .delete_in_tx(tx, p.promotion_id)?;
                let result = p.promotion_id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Apply `promotions.condition.add` with the caller's kernel policy and receipt transaction.
    pub fn execute_add_promotion_condition(
        &self,
        command: &CommandEnvelope<stateset_core::AddPromotionCondition>,
    ) -> Result<ExecutionReceipt<stateset_core::Promotion>> {
        self.repository_step(
            command,
            "promotions.condition.add",
            "promotion",
            "promotions.condition.add.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePromotionRepository::new(self.pool.clone())
                    .add_condition_in_tx(tx, p.promotion_id, p.condition.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `promotions.coupon.create` with the caller's kernel policy and receipt transaction.
    pub fn execute_create_coupon(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCouponCode>,
    ) -> Result<ExecutionReceipt<stateset_core::CouponCode>> {
        self.repository_step(
            command,
            "promotions.coupon.create",
            "coupon",
            "promotions.coupon.create.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqlitePromotionRepository::new(self.pool.clone())
                    .create_coupon_in_tx(tx, p.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `promotions.usage.record` with the caller's kernel policy and receipt transaction.
    pub fn execute_record_promotion_usage(
        &self,
        command: &CommandEnvelope<stateset_core::RecordPromotionUsage>,
    ) -> Result<ExecutionReceipt<stateset_core::PromotionUsage>> {
        self.repository_step(
            command,
            "promotions.usage.record",
            "promotion_usage",
            "promotions.usage.record.v1",
            |tx| {
                let p = &command.payload;
                if p.discount_amount < Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "Discount cannot be negative".into(),
                    ));
                }
                let result = db::SqlitePromotionRepository::new(self.pool.clone())
                    .record_promotion_usage_in_tx(
                        tx,
                        p.promotion_id,
                        p.coupon_id,
                        p.customer_id,
                        p.order_id,
                        p.cart_id,
                        p.discount_amount,
                        p.currency.as_str(),
                    )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Apply `promotions.cart.apply` with the caller's kernel policy and receipt transaction.
    pub fn execute_apply_cart_promotions(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::ApplyPromotionsResult>> {
        self.repository_step(
            command,
            "promotions.cart.apply",
            "cart",
            "promotions.cart.apply.v1",
            |tx| {
                let p = &command.payload;
                let carts = db::SqliteCartRepository::new(self.pool.clone());
                let cart = db::SqliteCartRepository::load_cart_in_tx(tx, p.cart_id)?;
                if !cart.can_modify() {
                    return Err(CommerceError::Conflict(
                        "Only active carts can be repriced".into(),
                    ));
                }
                let mut request = stateset_core::ApplyPromotionsRequest::from_cart(
                    &cart,
                    cart.coupon_code.as_deref().unwrap_or_default(),
                );
                request.coupon_codes = cart.coupon_code.into_iter().collect();
                let result = db::SqlitePromotionRepository::evaluate_on(tx, request)?;
                // Cart subtotals already include line discounts. Persist the quoted total
                // once at order level so repricing the same cart is stable.
                let description = result
                    .applied_promotions
                    .iter()
                    .map(|a| a.promotion_name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                carts.update_tx(
                    tx,
                    p.cart_id,
                    stateset_core::UpdateCart {
                        discount_amount: Some(result.total_discount + result.shipping_discount),
                        discount_description: Some(description),
                        ..Default::default()
                    },
                )?;
                Ok((p.cart_id.to_string(), result))
            },
        )
    }

    /// Seal station metadata. The bearer token is never part of the durable receipt.
    pub fn execute_pair_print_station(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePrintStation>,
    ) -> Result<ExecutionReceipt<stateset_core::PrintStation>> {
        self.execute_pair_print_station_with_token(command).map(|(receipt, _)| receipt)
    }
    /// Return the token once to the authenticated caller of a newly committed pairing.
    pub fn execute_pair_print_station_with_token(
        &self,
        command: &CommandEnvelope<stateset_core::CreatePrintStation>,
    ) -> Result<(ExecutionReceipt<stateset_core::PrintStation>, Option<String>)> {
        let token = std::sync::Mutex::new(None);
        let receipt = self.repository_step(
            command,
            "print.station.pair",
            "print_station",
            "print.station.pair.v1",
            |tx| {
                let paired = db::SqlitePrintStationRepository::new(self.pool.clone())
                    .pair_in_tx(tx, command.payload.clone())?;
                *token.lock().unwrap_or_else(|err| err.into_inner()) =
                    Some((paired.station.id, paired.token));
                Ok((paired.station.id.to_string(), paired.station))
            },
        )?;
        let token =
            token.into_inner().unwrap_or_else(|err| err.into_inner()).and_then(|(id, token)| {
                (receipt.status == ExecutionStatus::Succeeded
                    && receipt.result.as_ref().is_some_and(|station| station.id == id))
                .then_some(token)
            });
        Ok((receipt, token))
    }

    /// Apply `wishlists.convert` with the caller's kernel policy and receipt transaction.
    pub fn execute_convert_wishlist_to_cart(
        &self,
        command: &CommandEnvelope<stateset_core::ConvertPricedWishlist>,
    ) -> Result<ExecutionReceipt<stateset_core::ConvertedWishlist>> {
        self.repository_step(
            command,
            "wishlists.convert",
            "wishlist",
            "wishlists.convert.v1",
            |tx| {
                let p = &command.payload;
                if p.clear_wishlist {
                    return Err(CommerceError::ValidationError(
                        "Wishlist clearing requires its own grant".into(),
                    ));
                }
                let result = self.convert_wishlist(tx, p)?;
                Ok((p.wishlist_id.to_string(), result))
            },
        )
    }

    /// Apply `wishlists.convert_and_clear` with the caller's kernel policy and receipt transaction.
    pub fn execute_convert_wishlist_to_cart_and_clear(
        &self,
        command: &CommandEnvelope<stateset_core::ConvertPricedWishlist>,
    ) -> Result<ExecutionReceipt<stateset_core::ConvertedWishlist>> {
        self.repository_step(
            command,
            "wishlists.convert_and_clear",
            "wishlist",
            "wishlists.convert_and_clear.v1",
            |tx| {
                let p = &command.payload;
                if !p.clear_wishlist {
                    return Err(CommerceError::ValidationError(
                        "Wishlist clearing requires its own grant".into(),
                    ));
                }
                let result = self.convert_wishlist(tx, p)?;
                Ok((p.wishlist_id.to_string(), result))
            },
        )
    }

    /// Apply `ledger.month.close` with the caller's kernel policy and receipt transaction.
    pub fn execute_close_month(
        &self,
        command: &CommandEnvelope<stateset_core::CloseAccountingMonth>,
    ) -> Result<ExecutionReceipt<stateset_core::CloseMonthReport>> {
        self.repository_step(
            command,
            "ledger.month.close",
            "gl_period",
            "ledger.month.close.v1",
            |tx| {
                let p = &command.payload;
                let result = self.close_month(tx, p, &command.principal.id)?;
                Ok((p.period_id.to_string(), result))
            },
        )
    }
}
