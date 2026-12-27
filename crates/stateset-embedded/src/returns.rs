//! Return operations

use stateset_core::{
    CreateReturn, CustomerId, OrderId, Result, Return, ReturnFilter, ReturnId, ReturnStatus,
    UpdateReturn, Validate,
};
use stateset_db::Database;
use stateset_observability::Metrics;
use std::sync::Arc;

#[cfg(feature = "events")]
use crate::events::EventSystem;
#[cfg(feature = "events")]
use rust_decimal::Decimal;
#[cfg(feature = "events")]
use stateset_core::CommerceEvent;

/// Return operations interface.
pub struct Returns {
    db: Arc<dyn Database>,
    metrics: Metrics,
    #[cfg(feature = "events")]
    event_system: Arc<EventSystem>,
}

impl std::fmt::Debug for Returns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Returns").finish_non_exhaustive()
    }
}

impl Returns {
    #[cfg(feature = "events")]
    pub(crate) fn new(
        db: Arc<dyn Database>,
        event_system: Arc<EventSystem>,
        metrics: Metrics,
    ) -> Self {
        Self { db, metrics, event_system }
    }

    #[cfg(not(feature = "events"))]
    pub(crate) fn new(db: Arc<dyn Database>, metrics: Metrics) -> Self {
        Self { db, metrics }
    }

    #[cfg(feature = "events")]
    fn emit(&self, event: CommerceEvent) {
        self.event_system.emit(event);
    }

    #[cfg(feature = "events")]
    fn emit_status_change(&self, previous: &Return, updated: &Return) {
        if previous.status != updated.status {
            self.emit(CommerceEvent::ReturnStatusChanged {
                return_id: updated.id,
                from_status: previous.status,
                to_status: updated.status,
                timestamp: updated.updated_at,
            });
        }
    }

    /// Create a new return request.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// let ret = commerce.returns().create(CreateReturn {
    ///     order_id: uuid::Uuid::new_v4().into(),
    ///     reason: ReturnReason::Defective,
    ///     items: vec![CreateReturnItem {
    ///         order_item_id: uuid::Uuid::new_v4().into(),
    ///         quantity: 1,
    ///         ..Default::default()
    ///     }],
    ///     ..Default::default()
    /// })?;
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn create(&self, input: CreateReturn) -> Result<Return> {
        // Reject an empty/no-items return or a non-positive item quantity before
        // persisting.
        input.validate()?;
        let ret = self.db.returns().create(input)?;
        self.metrics.record_return_requested(&ret.id.to_string());
        #[cfg(feature = "events")]
        {
            self.emit(CommerceEvent::ReturnRequested {
                return_id: ret.id,
                order_id: ret.order_id,
                customer_id: ret.customer_id,
                reason: ret.reason,
                item_count: ret.items.len(),
                timestamp: ret.created_at,
            });
        }
        Ok(ret)
    }

    /// Get a return by ID.
    pub fn get(&self, id: ReturnId) -> Result<Option<Return>> {
        self.db.returns().get(id)
    }

    /// Update a return.
    pub fn update(&self, id: ReturnId, input: UpdateReturn) -> Result<Return> {
        #[cfg(feature = "events")]
        let previous = self.db.returns().get(id)?;

        let updated = self.db.returns().update(id, input)?;

        #[cfg(feature = "events")]
        if let Some(previous) = previous
            && previous.status != updated.status
        {
            self.emit_status_change(&previous, &updated);
            match updated.status {
                ReturnStatus::Approved => {
                    self.emit(CommerceEvent::ReturnApproved {
                        return_id: updated.id,
                        order_id: updated.order_id,
                        timestamp: updated.updated_at,
                    });
                }
                ReturnStatus::Rejected => {
                    self.emit(CommerceEvent::ReturnRejected {
                        return_id: updated.id,
                        order_id: updated.order_id,
                        reason: updated.notes.clone().unwrap_or_default(),
                        timestamp: updated.updated_at,
                    });
                }
                ReturnStatus::Completed => {
                    let refund_amount = updated.refund_amount.unwrap_or(Decimal::ZERO);
                    self.emit(CommerceEvent::ReturnCompleted {
                        return_id: updated.id,
                        order_id: updated.order_id,
                        refund_amount,
                        timestamp: updated.updated_at,
                    });
                    // Only emit RefundIssued when settlement completed immediately
                    // (e.g., store credit issued atomically). Payment-rail returns
                    // create pending refunds settled later via complete_refund /
                    // complete_with_provider.
                    if updated.store_credit_id.is_some()
                        && let Some(amount) = updated.refund_amount
                        && amount > Decimal::ZERO
                    {
                        self.emit(CommerceEvent::RefundIssued {
                            return_id: updated.id,
                            order_id: updated.order_id,
                            amount,
                            method: updated
                                .refund_method
                                .clone()
                                .unwrap_or_else(|| "store_credit".into()),
                            timestamp: updated.updated_at,
                        });
                    }
                }
                _ => {}
            }
        }

        Ok(updated)
    }

    /// List returns with optional filtering.
    pub fn list(&self, filter: ReturnFilter) -> Result<Vec<Return>> {
        self.db.returns().list(filter)
    }

    /// List returns for a specific order.
    pub fn list_for_order(&self, order_id: OrderId) -> Result<Vec<Return>> {
        self.db.returns().list(ReturnFilter { order_id: Some(order_id), ..Default::default() })
    }

    /// List returns for a specific customer.
    pub fn list_for_customer(&self, customer_id: CustomerId) -> Result<Vec<Return>> {
        self.db
            .returns()
            .list(ReturnFilter { customer_id: Some(customer_id), ..Default::default() })
    }

    /// Approve a return request.
    pub fn approve(&self, id: ReturnId) -> Result<Return> {
        #[cfg(feature = "events")]
        let previous = self.db.returns().get(id)?;

        let ret = self.db.returns().approve(id)?;

        #[cfg(feature = "events")]
        {
            if let Some(previous) = previous {
                self.emit_status_change(&previous, &ret);
            }
            self.emit(CommerceEvent::ReturnApproved {
                return_id: ret.id,
                order_id: ret.order_id,
                timestamp: ret.updated_at,
            });
        }

        Ok(ret)
    }

    /// Reject a return request.
    pub fn reject(&self, id: ReturnId, reason: &str) -> Result<Return> {
        #[cfg(feature = "events")]
        let previous = self.db.returns().get(id)?;

        let ret = self.db.returns().reject(id, reason)?;

        #[cfg(feature = "events")]
        {
            if let Some(previous) = previous {
                self.emit_status_change(&previous, &ret);
            }
            self.emit(CommerceEvent::ReturnRejected {
                return_id: ret.id,
                order_id: ret.order_id,
                reason: reason.to_string(),
                timestamp: ret.updated_at,
            });
        }

        Ok(ret)
    }

    /// Mark a return as received.
    pub fn mark_received(&self, id: ReturnId) -> Result<Return> {
        self.update(id, UpdateReturn { status: Some(ReturnStatus::Received), ..Default::default() })
    }

    /// Complete a return and settle its refund.
    ///
    /// Requires every item to be dispositioned (see
    /// [`Self::set_item_disposition`]); to write undispositioned units off
    /// instead, use [`Self::update`] with
    /// `UpdateReturn { status: Some(ReturnStatus::Completed), write_off_undispositioned: true, .. }`.
    /// When `refund_method` is `"store_credit"`, a live store credit is issued
    /// atomically in the same transaction and linked via `store_credit_id`.
    /// When `refund_method` is unset or `original_payment`, `pending` payment
    /// refunds are created against the order's captured payments in the same
    /// transaction; call [`Self::complete_with_provider`] to also dispatch and
    /// settle those refunds upstream.
    pub fn complete(&self, id: ReturnId) -> Result<Return> {
        #[cfg(feature = "events")]
        let previous = self.db.returns().get(id)?;

        let ret = self.db.returns().complete(id)?;

        #[cfg(feature = "events")]
        {
            if let Some(previous) = previous {
                self.emit_status_change(&previous, &ret);
            }
            let refund_amount = ret.refund_amount.unwrap_or(Decimal::ZERO);
            self.emit(CommerceEvent::ReturnCompleted {
                return_id: ret.id,
                order_id: ret.order_id,
                refund_amount,
                timestamp: ret.updated_at,
            });
            if ret.store_credit_id.is_some()
                && let Some(amount) = ret.refund_amount
                && amount > Decimal::ZERO
            {
                self.emit(CommerceEvent::RefundIssued {
                    return_id: ret.id,
                    order_id: ret.order_id,
                    amount,
                    method: ret.refund_method.clone().unwrap_or_else(|| "store_credit".into()),
                    timestamp: ret.updated_at,
                });
            }
        }

        Ok(ret)
    }

    /// Complete a return and settle any generated `pending` payment refunds
    /// through an upstream [`crate::payment_providers::PaymentProvider`].
    ///
    /// - For `"store_credit"` returns, store credit was already issued
    ///   atomically during `complete(id)` and no provider call is made.
    /// - For payment-rail returns (`None` or `"original_payment"`), every
    ///   pending refund created with idempotency key `return:{id}:{payment_id}`
    ///   against a payment that has an `external_id` is submitted to `provider`;
    ///   `Captured` completes the refund locally (emitting `RefundIssued`),
    ///   `Declined` marks the refund failed, and `Pending` leaves it pending
    ///   for webhook/reconciliation settlement.
    #[cfg(feature = "events")]
    pub fn complete_with_provider(
        &self,
        id: ReturnId,
        provider: &dyn crate::payment_providers::PaymentProvider,
    ) -> Result<Return> {
        use crate::payment_providers::ProviderDecision;
        use stateset_core::RefundStatus;

        let ret = self.complete(id)?;
        if !UpdateReturn::refund_method_uses_payments(ret.refund_method.as_deref()) {
            return Ok(ret);
        }

        let key_prefix = format!("return:{}:", ret.id);
        let payments = self.db.payments().for_order(ret.order_id)?;
        let mut settled_total = Decimal::ZERO;

        for payment in payments {
            let Some(reference) = payment.external_id.as_deref() else {
                continue;
            };
            let refunds = self.db.payments().get_refunds(payment.id)?;
            for refund in refunds {
                if refund.status != RefundStatus::Pending {
                    continue;
                }
                let Some(key) = refund.idempotency_key.as_deref() else {
                    continue;
                };
                if !key.starts_with(&key_prefix) {
                    continue;
                }
                match provider.refund(
                    reference,
                    Some(refund.amount),
                    &refund.currency.to_string(),
                    key,
                ) {
                    Ok(ProviderDecision::Captured { .. }) => {
                        self.db.payments().complete_refund(refund.id)?;
                        settled_total += refund.amount;
                    }
                    Ok(ProviderDecision::Declined { code, message }) => {
                        self.db.payments().fail_refund(refund.id, &format!("{code}: {message}"))?;
                    }
                    Ok(_) => {}
                    Err(e) => return Err(e),
                }
            }
        }

        if settled_total > Decimal::ZERO {
            self.emit(CommerceEvent::RefundIssued {
                return_id: ret.id,
                order_id: ret.order_id,
                amount: settled_total,
                method: ret.refund_method.clone().unwrap_or_else(|| "original_payment".into()),
                timestamp: chrono::Utc::now(),
            });
        }

        Ok(ret)
    }

    /// Cancel a return.
    pub fn cancel(&self, id: ReturnId) -> Result<Return> {
        #[cfg(feature = "events")]
        let previous = self.db.returns().get(id)?;

        let ret = self.db.returns().cancel(id)?;

        #[cfg(feature = "events")]
        if let Some(previous) = previous {
            self.emit_status_change(&previous, &ret);
        }

        Ok(ret)
    }

    /// Count returns matching a filter.
    pub fn count(&self, filter: ReturnFilter) -> Result<u64> {
        self.db.returns().count(filter)
    }

    /// Add tracking number to a return.
    pub fn add_tracking(&self, id: ReturnId, tracking_number: &str) -> Result<Return> {
        self.update(
            id,
            UpdateReturn {
                tracking_number: Some(tracking_number.to_string()),
                status: Some(ReturnStatus::InTransit),
                ..Default::default()
            },
        )
    }

    /// List pending returns (awaiting approval).
    pub fn list_pending(&self) -> Result<Vec<Return>> {
        self.db
            .returns()
            .list(ReturnFilter { status: Some(ReturnStatus::Requested), ..Default::default() })
    }
}

impl Returns {
    /// Record a received return item's warehouse disposition (restock,
    /// refurbish, scrap, return to vendor, quarantine) and apply its stock,
    /// serial and lot effects atomically. Allowed only while the return is
    /// `received` or `inspecting`; a second disposition on the same item is
    /// rejected with `Conflict`. Once units are restocked or quarantined the
    /// return can no longer be rejected or cancelled.
    pub fn set_item_disposition(
        &self,
        return_id: ReturnId,
        item_id: uuid::Uuid,
        input: stateset_core::SetReturnDisposition,
    ) -> Result<stateset_core::ReturnItem> {
        self.db.returns().set_item_disposition(return_id, item_id, input)
    }
}
