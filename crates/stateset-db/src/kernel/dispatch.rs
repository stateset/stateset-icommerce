//! Closed wire-command catalog shared by SQLite and PostgreSQL.
//! Each row binds one command to its typed payload and both native executors.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use stateset_core::{CommandEnvelope, CommerceError, KernelPolicy, Result};

fn decode<T: DeserializeOwned>(command: Value) -> Result<CommandEnvelope<T>> {
    serde_json::from_value(command).map_err(|e| {
        CommerceError::ValidationError(format!("invalid kernel command envelope: {e}"))
    })
}

fn receipt<T: Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|e| {
        CommerceError::Internal(format!("failed to serialize kernel execution receipt: {e}"))
    })
}

macro_rules! dispatch {
    ($command:ident, $run:ident) => {{
        let name = $command.get("command_type").and_then(Value::as_str).ok_or_else(|| {
            CommerceError::ValidationError("kernel command envelope is missing command_type".into())
        })?;
        match name {
            "wishlists.convert" => $run!(
                ConvertPricedWishlist,
                execute_convert_wishlist_to_cart,
                execute_convert_wishlist_to_cart_async
            ),
            "wishlists.convert_and_clear" => $run!(
                ConvertPricedWishlist,
                execute_convert_wishlist_to_cart_and_clear,
                execute_convert_wishlist_to_cart_and_clear_async
            ),
            "ledger.month.close" => {
                $run!(CloseAccountingMonth, execute_close_month, execute_close_month_async)
            }
            "print.station.pair" => $run!(pair_token),
            "promotions.create" => {
                $run!(CreatePromotion, execute_create_promotion, execute_create_promotion_async)
            }
            "promotions.update" => $run!(
                ChangePromotionDetails,
                execute_update_promotion,
                execute_update_promotion_async
            ),
            "promotions.update_status" => $run!(
                ChangePromotionDetails,
                execute_update_promotion_status,
                execute_update_promotion_status_async
            ),
            "promotions.activate" => {
                $run!(
                    GovernedPromotionTarget,
                    execute_activate_promotion,
                    execute_activate_promotion_async
                )
            }
            "promotions.deactivate" => $run!(
                GovernedPromotionTarget,
                execute_deactivate_promotion,
                execute_deactivate_promotion_async
            ),
            "promotions.delete" => {
                $run!(
                    GovernedPromotionTarget,
                    execute_delete_promotion,
                    execute_delete_promotion_async
                )
            }
            "promotions.condition.add" => $run!(
                AddPromotionCondition,
                execute_add_promotion_condition,
                execute_add_promotion_condition_async
            ),
            "promotions.coupon.create" => {
                $run!(CreateCouponCode, execute_create_coupon, execute_create_coupon_async)
            }
            "promotions.usage.record" => $run!(
                RecordPromotionUsage,
                execute_record_promotion_usage,
                execute_record_promotion_usage_async
            ),
            "promotions.cart.apply" => $run!(
                CartTarget,
                execute_apply_cart_promotions,
                execute_apply_cart_promotions_async
            ),
            "manufacturing.bom.create" => {
                $run!(CreateBom, execute_create_bom, execute_create_bom_async)
            }
            "manufacturing.bom.component.add" => {
                $run!(AddBomLine, execute_add_bom_component, execute_add_bom_component_async)
            }
            "manufacturing.bom.activate" => {
                $run!(ActivateBomRevision, execute_activate_bom, execute_activate_bom_async)
            }
            "manufacturing.bom.update" => {
                $run!(UpdateBomRevision, execute_update_bom, execute_update_bom_async)
            }
            "manufacturing.bom.component.update" => $run!(
                UpdateBomLine,
                execute_update_bom_component,
                execute_update_bom_component_async
            ),
            "manufacturing.bom.component.remove" => $run!(
                BomComponentTarget,
                execute_remove_bom_component,
                execute_remove_bom_component_async
            ),
            "manufacturing.work_order.create" => {
                $run!(CreateWorkOrder, execute_create_work_order, execute_create_work_order_async)
            }
            "manufacturing.work_order.route" => $run!(
                RouteManufacturingOrder,
                execute_configure_work_order_stock,
                execute_configure_work_order_stock_async
            ),
            "manufacturing.work_order.start" => $run!(
                ManufacturingOrderTarget,
                execute_start_work_order,
                execute_start_work_order_async
            ),
            "manufacturing.work_order.complete" => $run!(
                CompleteManufacturingOrder,
                execute_complete_work_order,
                execute_complete_work_order_async
            ),
            "manufacturing.work_order.cancel" => $run!(
                ManufacturingOrderTarget,
                execute_cancel_work_order,
                execute_cancel_work_order_async
            ),
            "manufacturing.work_order.hold" => $run!(
                ManufacturingOrderTarget,
                execute_hold_work_order,
                execute_hold_work_order_async
            ),
            "manufacturing.work_order.resume" => $run!(
                ManufacturingOrderTarget,
                execute_resume_work_order,
                execute_resume_work_order_async
            ),
            "manufacturing.work_order.task.add" => $run!(
                AddManufacturingTask,
                execute_add_work_order_task,
                execute_add_work_order_task_async
            ),
            "manufacturing.work_order.task.update" => $run!(
                UpdateManufacturingTask,
                execute_update_work_order_task,
                execute_update_work_order_task_async
            ),
            "manufacturing.work_order.task.remove" => $run!(
                ManufacturingTaskTarget,
                execute_remove_work_order_task,
                execute_remove_work_order_task_async
            ),
            "manufacturing.work_order.task.start" => $run!(
                ManufacturingTaskTarget,
                execute_start_work_order_task,
                execute_start_work_order_task_async
            ),
            "manufacturing.work_order.task.complete" => $run!(
                CompleteManufacturingTask,
                execute_complete_work_order_task,
                execute_complete_work_order_task_async
            ),
            "manufacturing.work_order.material.add" => $run!(
                AddManufacturingMaterial,
                execute_add_work_order_material,
                execute_add_work_order_material_async
            ),
            "manufacturing.work_order.material.consume" => $run!(
                ConsumeMaterial,
                execute_consume_work_order_material,
                execute_consume_work_order_material_async
            ),
            "warranties.create" => {
                $run!(CreateWarranty, execute_create_warranty, execute_create_warranty_async)
            }
            "warranties.update" => {
                $run!(UpdateWarrantyRecord, execute_update_warranty, execute_update_warranty_async)
            }
            "warranties.void" => {
                $run!(WarrantyTarget, execute_void_warranty, execute_void_warranty_async)
            }
            "warranties.expire" => {
                $run!(WarrantyTarget, execute_expire_warranty, execute_expire_warranty_async)
            }
            "warranties.transfer" => {
                $run!(TransferWarranty, execute_transfer_warranty, execute_transfer_warranty_async)
            }
            "warranties.claim.create" => $run!(
                CreateWarrantyClaim,
                execute_create_warranty_claim,
                execute_create_warranty_claim_async
            ),
            "warranties.claim.update" => $run!(
                UpdateWarrantyClaimRecord,
                execute_update_warranty_claim,
                execute_update_warranty_claim_async
            ),
            "warranties.claim.approve" => $run!(
                ApproveWarrantyClaim,
                execute_approve_warranty_claim,
                execute_approve_warranty_claim_async
            ),
            "warranties.claim.deny" => $run!(
                DenyWarrantyClaim,
                execute_deny_warranty_claim,
                execute_deny_warranty_claim_async
            ),
            "warranties.claim.complete" => $run!(
                CompleteWarrantyClaim,
                execute_complete_warranty_claim,
                execute_complete_warranty_claim_async
            ),
            "warranties.claim.cancel" => $run!(
                CancelWarrantyClaim,
                execute_cancel_warranty_claim,
                execute_cancel_warranty_claim_async
            ),
            "credit.account.create" => $run!(
                CreateCreditAccount,
                execute_create_credit_account,
                execute_create_credit_account_async
            ),
            "credit.account.adjust_limit" => $run!(
                AdjustCustomerCreditLimit,
                execute_adjust_credit_limit,
                execute_adjust_credit_limit_async
            ),
            "credit.account.suspend" => $run!(
                SuspendCustomerCredit,
                execute_suspend_credit_account,
                execute_suspend_credit_account_async
            ),
            "credit.account.reactivate" => $run!(
                ReactivateCustomerCredit,
                execute_reactivate_credit_account,
                execute_reactivate_credit_account_async
            ),
            "credit.account.update" => $run!(
                UpdateCustomerCreditAccount,
                execute_update_credit_account,
                execute_update_credit_account_async
            ),
            "credit.reservation.reserve" => {
                $run!(ReserveCustomerCredit, execute_reserve_credit, execute_reserve_credit_async)
            }
            "credit.reservation.release" => $run!(
                ReleaseCustomerCreditReservation,
                execute_release_credit_reservation,
                execute_release_credit_reservation_async
            ),
            "credit.charge" => {
                $run!(ChargeCustomerCredit, execute_charge_credit, execute_charge_credit_async)
            }
            "credit.payment.apply" => $run!(
                ApplyCustomerCreditPayment,
                execute_apply_credit_payment,
                execute_apply_credit_payment_async
            ),
            "credit.hold.place" => {
                $run!(PlaceCreditHold, execute_place_credit_hold, execute_place_credit_hold_async)
            }
            "credit.hold.release" => $run!(
                ReleaseCreditHold,
                execute_release_credit_hold,
                execute_release_credit_hold_async
            ),
            "credit.application.submit" => $run!(
                SubmitCreditApplication,
                execute_submit_credit_application,
                execute_submit_credit_application_async
            ),
            "credit.application.review" => $run!(
                ReviewCustomerCreditApplication,
                execute_review_credit_application,
                execute_review_credit_application_async
            ),
            "credit.application.withdraw" => $run!(
                CreditApplicationTarget,
                execute_withdraw_credit_application,
                execute_withdraw_credit_application_async
            ),
            "credit.transaction.record" => $run!(
                RecordCreditTransaction,
                execute_record_credit_transaction,
                execute_record_credit_transaction_async
            ),
            "costs.item.set" => {
                $run!(SetItemCost, execute_set_item_cost, execute_set_item_cost_async)
            }
            "costs.item.average" => $run!(
                UpdateAverageItemCost,
                execute_update_average_item_cost,
                execute_update_average_item_cost_async
            ),
            "costs.layer.create" => {
                $run!(CreateCostLayer, execute_create_cost_layer, execute_create_cost_layer_async)
            }
            "costs.variance.record" => $run!(
                RecordCostVariance,
                execute_record_cost_variance,
                execute_record_cost_variance_async
            ),
            "costs.adjustment.create" => $run!(
                CreateCostAdjustment,
                execute_create_cost_adjustment,
                execute_create_cost_adjustment_async
            ),
            "costs.adjustment.approve" => $run!(
                CostAdjustmentTarget,
                execute_approve_cost_adjustment,
                execute_approve_cost_adjustment_async
            ),
            "costs.adjustment.apply" => $run!(
                CostAdjustmentTarget,
                execute_apply_cost_adjustment,
                execute_apply_cost_adjustment_async
            ),
            "costs.adjustment.reject" => $run!(
                CostAdjustmentTarget,
                execute_reject_cost_adjustment,
                execute_reject_cost_adjustment_async
            ),
            "costs.rollup.calculate" => $run!(
                CalculateCostRollup,
                execute_calculate_cost_rollup,
                execute_calculate_cost_rollup_async
            ),
            "currency.rate.set" => {
                $run!(SetExchangeRate, execute_set_exchange_rate, execute_set_exchange_rate_async)
            }
            "currency.rate.set_many" => $run!(
                PublishExchangeRates,
                execute_set_exchange_rates,
                execute_set_exchange_rates_async
            ),
            "currency.rate.delete" => $run!(
                RemoveExchangeRate,
                execute_delete_exchange_rate,
                execute_delete_exchange_rate_async
            ),
            "currency.settings.update" => $run!(
                ChangeStoreCurrency,
                execute_update_currency_settings,
                execute_update_currency_settings_async
            ),
            "currency.settings.base" => $run!(
                ChangeBaseCurrency,
                execute_set_base_currency,
                execute_set_base_currency_async
            ),
            "currency.settings.enable" => $run!(
                EnableStoreCurrencies,
                execute_enable_currencies,
                execute_enable_currencies_async
            ),
            "tax.jurisdiction.create" => $run!(
                CreateTaxJurisdiction,
                execute_create_tax_jurisdiction,
                execute_create_tax_jurisdiction_async
            ),
            "tax.rate.create" => {
                $run!(RegisterTaxRate, execute_create_tax_rate, execute_create_tax_rate_async)
            }
            "tax.exemption.create" => $run!(
                IssueCustomerTaxExemption,
                execute_create_tax_exemption,
                execute_create_tax_exemption_async
            ),
            "tax.settings.update" => $run!(
                ChangeStoreTax,
                execute_update_tax_settings,
                execute_update_tax_settings_async
            ),
            "tax.settings.enable" => {
                $run!(EnableStoreTax, execute_set_tax_enabled, execute_set_tax_enabled_async)
            }
            "custom_objects.type.create" => $run!(
                CreateCustomObjectType,
                execute_create_custom_object_type,
                execute_create_custom_object_type_async
            ),
            "custom_objects.type.update" => $run!(
                ChangeCustomObjectType,
                execute_update_custom_object_type,
                execute_update_custom_object_type_async
            ),
            "custom_objects.type.delete" => $run!(
                CustomObjectTypeTarget,
                execute_delete_custom_object_type,
                execute_delete_custom_object_type_async
            ),
            "custom_objects.record.create" => $run!(
                CreateCustomObject,
                execute_create_custom_object,
                execute_create_custom_object_async
            ),
            "custom_objects.record.update" => $run!(
                ChangeCustomObject,
                execute_update_custom_object,
                execute_update_custom_object_async
            ),
            "custom_objects.record.delete" => $run!(
                CustomObjectTarget,
                execute_delete_custom_object,
                execute_delete_custom_object_async
            ),
            "print.station.revoke" => $run!(
                PrintStationTarget,
                execute_revoke_print_station,
                execute_revoke_print_station_async
            ),
            "print.job.enqueue" => {
                $run!(QueuePrintJob, execute_enqueue_print_job, execute_enqueue_print_job_async)
            }
            "print.job.pick_up" => $run!(
                PrintStationTarget,
                execute_pick_up_next_print_job,
                execute_pick_up_next_print_job_async
            ),
            "print.job.complete" => {
                $run!(ConfirmPrintJob, execute_complete_print_job, execute_complete_print_job_async)
            }
            "a2a.credit_terms.charge" => $run!(
                A2ACreditMovementCommand,
                execute_charge_a2a_credit_terms,
                execute_charge_a2a_credit_terms_async
            ),
            "a2a.credit_terms.create" => $run!(
                CreateA2ACreditTermsCommand,
                execute_create_a2a_credit_terms,
                execute_create_a2a_credit_terms_async
            ),
            "a2a.credit_terms.payment.record" => $run!(
                A2ACreditMovementCommand,
                execute_record_a2a_credit_terms_payment,
                execute_record_a2a_credit_terms_payment_async
            ),
            "a2a.dispute.evidence.submit" => $run!(
                SubmitA2ADisputeEvidence,
                execute_submit_a2a_dispute_evidence,
                execute_submit_a2a_dispute_evidence_async
            ),
            "a2a.dispute.file" => {
                $run!(FileA2ADispute, execute_file_a2a_dispute, execute_file_a2a_dispute_async)
            }
            "a2a.dispute.resolve" => $run!(
                ResolveA2ADispute,
                execute_resolve_a2a_dispute,
                execute_resolve_a2a_dispute_async
            ),
            "a2a.escrow.create" => {
                $run!(CreateA2AEscrow, execute_create_a2a_escrow, execute_create_a2a_escrow_async)
            }
            "a2a.escrow.dispute" => $run!(
                DisputeA2AEscrow,
                execute_dispute_a2a_escrow,
                execute_dispute_a2a_escrow_async
            ),
            "a2a.escrow.fund" => {
                $run!(FundA2AEscrow, execute_fund_a2a_escrow, execute_fund_a2a_escrow_async)
            }
            "a2a.escrow.refund" => {
                $run!(RefundA2AEscrow, execute_refund_a2a_escrow, execute_refund_a2a_escrow_async)
            }
            "a2a.escrow.release" => $run!(
                ReleaseA2AEscrow,
                execute_release_a2a_escrow,
                execute_release_a2a_escrow_async
            ),
            "a2a.purchase.confirm_delivery" => $run!(
                ConfirmA2ADeliveryCommand,
                execute_confirm_a2a_delivery,
                execute_confirm_a2a_delivery_async
            ),
            "a2a.purchase.status.update" => $run!(
                UpdateA2APurchaseStatusCommand,
                execute_update_a2a_purchase_status,
                execute_update_a2a_purchase_status_async
            ),
            "activity_logs.record" => {
                $run!(RecordSubjectActivity, execute_record_activity, execute_record_activity_async)
            }
            "agent_cards.reactivate" => $run!(
                AgentCardTarget,
                execute_reactivate_agent_card,
                execute_reactivate_agent_card_async
            ),
            "agent_cards.suspend" => $run!(
                SuspendAgentCard,
                execute_suspend_agent_card,
                execute_suspend_agent_card_async
            ),
            "agent_cards.update" => {
                $run!(ChangeAgentCard, execute_update_agent_card, execute_update_agent_card_async)
            }
            "ap.bill.approve" => {
                $run!(ApproveBill, execute_approve_bill, execute_approve_bill_async)
            }
            "ap.bill.cancel" => $run!(BillTarget, execute_cancel_bill, execute_cancel_bill_async),
            "ap.bill.create" => $run!(CreateBill, execute_create_bill, execute_create_bill_async),
            "ap.bill.dispute" => {
                $run!(BillTarget, execute_dispute_bill, execute_dispute_bill_async)
            }
            "ap.bill.dispute.resolve" => $run!(
                ResolveBillDispute,
                execute_resolve_bill_dispute,
                execute_resolve_bill_dispute_async
            ),
            "ap.bill.item.add" => {
                $run!(AddBillItemCommand, execute_add_bill_item, execute_add_bill_item_async)
            }
            "ap.bill.item.remove" => {
                $run!(BillItemTarget, execute_remove_bill_item, execute_remove_bill_item_async)
            }
            "ap.bill.update" => {
                $run!(UpdateBillCommand, execute_update_bill, execute_update_bill_async)
            }
            "ap.payment.clear" => $run!(
                BillPaymentTarget,
                execute_clear_bill_payment,
                execute_clear_bill_payment_async
            ),
            "ap.payment.create" => $run!(
                CreateBillPayment,
                execute_create_bill_payment,
                execute_create_bill_payment_async
            ),
            "ap.payment.void" => {
                $run!(BillPaymentTarget, execute_void_bill_payment, execute_void_bill_payment_async)
            }
            "ap.run.approve" => $run!(
                BillRunTarget,
                execute_approve_bill_payment_run,
                execute_approve_bill_payment_run_async
            ),
            "ap.run.cancel" => $run!(
                BillRunTarget,
                execute_cancel_bill_payment_run,
                execute_cancel_bill_payment_run_async
            ),
            "ap.run.create" => $run!(
                CreatePaymentRun,
                execute_create_bill_payment_run,
                execute_create_bill_payment_run_async
            ),
            "ap.run.process" => $run!(
                BillRunTarget,
                execute_process_bill_payment_run,
                execute_process_bill_payment_run_async
            ),
            "ar.collection.log" => $run!(
                CreateCollectionActivity,
                execute_log_collection_activity,
                execute_log_collection_activity_async
            ),
            "ar.collection.status.update" => $run!(
                UpdateCollectionStatusCommand,
                execute_update_collection_status,
                execute_update_collection_status_async
            ),
            "ar.credit_memo.apply" => {
                $run!(ApplyCreditMemo, execute_apply_credit_memo, execute_apply_credit_memo_async)
            }
            "ar.credit_memo.create" => $run!(
                CreateCreditMemo,
                execute_create_credit_memo,
                execute_create_credit_memo_async
            ),
            "ar.credit_memo.void" => {
                $run!(CreditMemoTarget, execute_void_credit_memo, execute_void_credit_memo_async)
            }
            "ar.dunning.send" => $run!(
                SendDunningLetterCommand,
                execute_send_dunning_letter,
                execute_send_dunning_letter_async
            ),
            "ar.payment.apply" => $run!(
                ApplyPaymentToInvoices,
                execute_apply_payment_to_invoices,
                execute_apply_payment_to_invoices_async
            ),
            "ar.payment.unapply" => $run!(
                UnapplyInvoicePayment,
                execute_unapply_invoice_payment,
                execute_unapply_invoice_payment_async
            ),
            "ar.write_off.create" => {
                $run!(CreateWriteOff, execute_create_write_off, execute_create_write_off_async)
            }
            "ar.write_off.reverse" => {
                $run!(WriteOffTarget, execute_reverse_write_off, execute_reverse_write_off_async)
            }
            "assets.create" => $run!(
                CreateFixedAsset,
                execute_create_fixed_asset,
                execute_create_fixed_asset_async
            ),
            "assets.depreciation.post" => $run!(
                PostAssetDepreciation,
                execute_post_depreciation,
                execute_post_depreciation_async
            ),
            "assets.dispose" => $run!(
                DisposeAssetCommand,
                execute_dispose_fixed_asset,
                execute_dispose_fixed_asset_async
            ),
            "assets.place_in_service" => $run!(
                PlaceAssetInService,
                execute_place_asset_in_service,
                execute_place_asset_in_service_async
            ),
            "assets.schedule.generate" => $run!(
                AssetTarget,
                execute_generate_depreciation_schedule,
                execute_generate_depreciation_schedule_async
            ),
            "assets.write_off" => $run!(
                WriteOffAsset,
                execute_write_off_fixed_asset,
                execute_write_off_fixed_asset_async
            ),
            "backorders.allocate" => $run!(
                AllocateBackorder,
                execute_allocate_backorder,
                execute_allocate_backorder_async
            ),
            "backorders.allocate_available" => $run!(
                BackorderSku,
                execute_auto_allocate_inventory,
                execute_auto_allocate_inventory_async
            ),
            "backorders.allocation.confirm" => $run!(
                BackorderAllocationTarget,
                execute_confirm_backorder_allocation,
                execute_confirm_backorder_allocation_async
            ),
            "backorders.allocation.expire" => $run!(
                ExpireBackorderAllocations,
                execute_expire_backorder_allocations,
                execute_expire_backorder_allocations_async
            ),
            "backorders.allocation.release" => $run!(
                BackorderAllocationTarget,
                execute_release_backorder_allocation,
                execute_release_backorder_allocation_async
            ),
            "backorders.cancel" => {
                $run!(BackorderTarget, execute_cancel_backorder, execute_cancel_backorder_async)
            }
            "backorders.create" => {
                $run!(CreateBackorder, execute_create_backorder, execute_create_backorder_async)
            }
            "backorders.fulfill" => {
                $run!(FulfillBackorder, execute_fulfill_backorder, execute_fulfill_backorder_async)
            }
            "backorders.update" => {
                $run!(ChangeBackorder, execute_update_backorder, execute_update_backorder_async)
            }
            "carts.abandon" => $run!(CartTarget, execute_abandon_cart, execute_abandon_cart_async),
            "carts.billing_address.set" => $run!(
                SetCartBillingAddress,
                execute_set_cart_billing_address,
                execute_set_cart_billing_address_async
            ),
            "carts.cancel" => $run!(CartTarget, execute_cancel_cart, execute_cancel_cart_async),
            "carts.checkout.begin" => {
                $run!(CartTarget, execute_begin_cart_checkout, execute_begin_cart_checkout_async)
            }
            "carts.coupon.apply" => {
                $run!(ApplyCartCoupon, execute_apply_cart_coupon, execute_apply_cart_coupon_async)
            }
            "carts.create" => $run!(CreateCart, execute_create_cart, execute_create_cart_async),
            "carts.delete" => $run!(CartTarget, execute_delete_cart, execute_delete_cart_async),
            "carts.discount.remove" => {
                $run!(CartTarget, execute_remove_cart_discount, execute_remove_cart_discount_async)
            }
            "carts.expire" => $run!(CartTarget, execute_expire_cart, execute_expire_cart_async),
            "carts.inventory.release" => $run!(
                CartTarget,
                execute_release_cart_inventory,
                execute_release_cart_inventory_async
            ),
            "carts.inventory.reserve" => $run!(
                CartTarget,
                execute_reserve_cart_inventory,
                execute_reserve_cart_inventory_async
            ),
            "carts.item.add" => {
                $run!(AddCartItemCommand, execute_add_cart_item, execute_add_cart_item_async)
            }
            "carts.item.remove" => {
                $run!(CartItemTarget, execute_remove_cart_item, execute_remove_cart_item_async)
            }
            "carts.item.update" => $run!(
                ChangeCartItemQuantity,
                execute_update_cart_item,
                execute_update_cart_item_async
            ),
            "carts.items.clear" => {
                $run!(CartTarget, execute_clear_cart_items, execute_clear_cart_items_async)
            }
            "carts.payment_method.set" => $run!(
                SetCartPaymentMethod,
                execute_set_cart_payment_method,
                execute_set_cart_payment_method_async
            ),
            "carts.ready_for_payment" => $run!(
                CartTarget,
                execute_mark_cart_ready_for_payment,
                execute_mark_cart_ready_for_payment_async
            ),
            "carts.recalculate" => {
                $run!(CartTarget, execute_recalculate_cart, execute_recalculate_cart_async)
            }
            "carts.shipping.set" => $run!(
                ChangeCartShipping,
                execute_set_cart_shipping,
                execute_set_cart_shipping_async
            ),
            "carts.shipping_address.set" => $run!(
                SetCartShippingAddress,
                execute_set_cart_shipping_address,
                execute_set_cart_shipping_address_async
            ),
            "carts.tax.calculate" => $run!(
                CalculateCartTax,
                execute_calculate_cart_tax,
                execute_calculate_cart_tax_async
            ),
            "carts.tax.set" => {
                $run!(SetExplicitCartTax, execute_set_cart_tax, execute_set_cart_tax_async)
            }
            "carts.update" => {
                $run!(ChangeCartDetails, execute_update_cart, execute_update_cart_async)
            }
            "carts.update_with_coupon" => $run!(
                ChangeCartDetails,
                execute_update_cart_with_coupon,
                execute_update_cart_with_coupon_async
            ),
            "channels.create" => {
                $run!(CreateChannel, execute_create_channel, execute_create_channel_async)
            }
            "channels.delete" => {
                $run!(ChannelTarget, execute_delete_channel, execute_delete_channel_async)
            }
            "channels.lock.set" => {
                $run!(SetChannelLock, execute_set_channel_lock, execute_set_channel_lock_async)
            }
            "channels.update" => {
                $run!(ChangeChannel, execute_update_channel, execute_update_channel_async)
            }
            "checkout.commit" => {
                $run!(CommitCheckout, execute_commit_checkout, execute_commit_checkout_async)
            }
            "companies.create" => {
                $run!(CreateCompany, execute_create_company, execute_create_company_async)
            }
            "companies.create_contact" => $run!(
                CreateContact,
                execute_create_company_contact,
                execute_create_company_contact_async
            ),
            "companies.delete" => {
                $run!(CompanyTarget, execute_delete_company, execute_delete_company_async)
            }
            "companies.update" => {
                $run!(ChangeCompany, execute_update_company, execute_update_company_async)
            }
            "customers.address.add" => $run!(
                CreateCustomerAddress,
                execute_add_customer_address,
                execute_add_customer_address_async
            ),
            "customers.address.delete" => $run!(
                CustomerAddressTarget,
                execute_delete_customer_address,
                execute_delete_customer_address_async
            ),
            "customers.address.set_default" => $run!(
                SetDefaultCustomerAddress,
                execute_set_default_customer_address,
                execute_set_default_customer_address_async
            ),
            "customers.address.update" => $run!(
                ChangeCustomerAddress,
                execute_update_customer_address,
                execute_update_customer_address_async
            ),
            "customers.create" => {
                $run!(CreateCustomer, execute_create_customer, execute_create_customer_async)
            }
            "customers.delete" => {
                $run!(CustomerTarget, execute_delete_customer, execute_delete_customer_async)
            }
            "customers.find_or_create" => $run!(
                CreateCustomer,
                execute_find_or_create_customer,
                execute_find_or_create_customer_async
            ),
            "customers.update" => {
                $run!(ChangeCustomerDetails, execute_update_customer, execute_update_customer_async)
            }
            "customers.update_status" => $run!(
                ChangeCustomerDetails,
                execute_update_customer_status,
                execute_update_customer_status_async
            ),
            "edi_documents.create" => $run!(
                CreateEdiDocument,
                execute_create_edi_document,
                execute_create_edi_document_async
            ),
            "edi_documents.set_status" => $run!(
                SetEdiStatus,
                execute_set_edi_document_status,
                execute_set_edi_document_status_async
            ),
            "fraud.create_assessment" => $run!(
                CreateFraudAssessment,
                execute_assess_order_fraud,
                execute_assess_order_fraud_async
            ),
            "fraud.create_rule" => {
                $run!(CreateFraudRule, execute_create_fraud_rule, execute_create_fraud_rule_async)
            }
            "fraud.review_assessment" => $run!(
                ReviewFlaggedOrder,
                execute_review_flagged_order,
                execute_review_flagged_order_async
            ),
            "fraud.update_rule" => {
                $run!(ChangeFraudRule, execute_update_fraud_rule, execute_update_fraud_rule_async)
            }
            "fulfillment.carton.add" => {
                $run!(AddCartonCommand, execute_add_pack_carton, execute_add_pack_carton_async)
            }
            "fulfillment.carton.item.add" => {
                $run!(AddCartonItemCommand, execute_add_carton_item, execute_add_carton_item_async)
            }
            "fulfillment.carton.mark_label_printed" => $run!(
                CartonTarget,
                execute_mark_carton_label_printed,
                execute_mark_carton_label_printed_async
            ),
            "fulfillment.pack.assign" => {
                $run!(
                    AssignPackTaskCommand,
                    execute_assign_pack_task,
                    execute_assign_pack_task_async
                )
            }
            "fulfillment.pack.cancel" => {
                $run!(PackTaskTarget, execute_cancel_pack_task, execute_cancel_pack_task_async)
            }
            "fulfillment.pack.complete" => {
                $run!(PackTaskTarget, execute_complete_pack_task, execute_complete_pack_task_async)
            }
            "fulfillment.pack.create" => {
                $run!(
                    CreatePackTaskCommand,
                    execute_create_pack_task,
                    execute_create_pack_task_async
                )
            }
            "fulfillment.pack.start" => {
                $run!(PackTaskTarget, execute_start_pack_task, execute_start_pack_task_async)
            }
            "fulfillment.pick.assign" => {
                $run!(AssignPickTask, execute_assign_pick_task, execute_assign_pick_task_async)
            }
            "fulfillment.pick.cancel" => {
                $run!(PickTarget, execute_cancel_pick_task, execute_cancel_pick_task_async)
            }
            "fulfillment.pick.complete" => $run!(
                CompletePickTaskCommand,
                execute_complete_pick_task,
                execute_complete_pick_task_async
            ),
            "fulfillment.pick.create" => {
                $run!(
                    CreatePickTaskCommand,
                    execute_create_pick_task,
                    execute_create_pick_task_async
                )
            }
            "fulfillment.pick.create_for_order" => $run!(
                CreateOrderPicksCommand,
                execute_create_picks_for_order,
                execute_create_picks_for_order_async
            ),
            "fulfillment.pick.report_short" => $run!(
                ReportPickShortCommand,
                execute_report_pick_short,
                execute_report_pick_short_async
            ),
            "fulfillment.pick.start" => {
                $run!(PickTarget, execute_start_pick_task, execute_start_pick_task_async)
            }
            "fulfillment.ship.assign" => {
                $run!(
                    AssignShipTaskCommand,
                    execute_assign_ship_task,
                    execute_assign_ship_task_async
                )
            }
            "fulfillment.ship.cancel" => {
                $run!(ShipTaskTarget, execute_cancel_ship_task, execute_cancel_ship_task_async)
            }
            "fulfillment.ship.complete" => $run!(
                CompleteShipTaskCommand,
                execute_complete_ship_task,
                execute_complete_ship_task_async
            ),
            "fulfillment.ship.create" => {
                $run!(
                    CreateShipTaskCommand,
                    execute_create_ship_task,
                    execute_create_ship_task_async
                )
            }
            "fulfillment.ship.print_label" => $run!(
                PrintShipLabelCommand,
                execute_print_ship_task_label,
                execute_print_ship_task_label_async
            ),
            "fulfillment.wave.cancel" => $run!(
                WaveTarget,
                execute_cancel_fulfillment_wave,
                execute_cancel_fulfillment_wave_async
            ),
            "fulfillment.wave.complete" => $run!(
                WaveTarget,
                execute_complete_fulfillment_wave,
                execute_complete_fulfillment_wave_async
            ),
            "fulfillment.wave.create" => $run!(
                CreateWave,
                execute_create_fulfillment_wave,
                execute_create_fulfillment_wave_async
            ),
            "fulfillment.wave.release" => $run!(
                WaveTarget,
                execute_release_fulfillment_wave,
                execute_release_fulfillment_wave_async
            ),
            "gift_cards.charge" => {
                $run!(GiftCardAmount, execute_charge_gift_card, execute_charge_gift_card_async)
            }
            "gift_cards.create" => {
                $run!(CreateGiftCard, execute_create_gift_card, execute_create_gift_card_async)
            }
            "gift_cards.disable" => {
                $run!(GiftCardTarget, execute_disable_gift_card, execute_disable_gift_card_async)
            }
            "gift_cards.refund" => $run!(
                GiftCardAmount,
                execute_refund_to_gift_card,
                execute_refund_to_gift_card_async
            ),
            "integration_field_mappings.bulk_create" => $run!(
                BulkIntegrationFieldMapping,
                execute_bulk_create_integration_field_mappings,
                execute_bulk_create_integration_field_mappings_async
            ),
            "integration_field_mappings.bulk_delete" => $run!(
                DeleteFieldMappings,
                execute_bulk_delete_integration_field_mappings,
                execute_bulk_delete_integration_field_mappings_async
            ),
            "integration_field_mappings.create" => $run!(
                CreateIntegrationFieldMapping,
                execute_create_integration_field_mapping,
                execute_create_integration_field_mapping_async
            ),
            "integration_field_mappings.delete" => $run!(
                IntegrationFieldMappingTarget,
                execute_delete_integration_field_mapping,
                execute_delete_integration_field_mapping_async
            ),
            "integration_field_mappings.update" => $run!(
                ChangeIntegrationFieldMapping,
                execute_update_integration_field_mapping,
                execute_update_integration_field_mapping_async
            ),
            "integration_mappings.bulk_upsert" => $run!(
                BulkIntegrationMapping,
                execute_bulk_upsert_integration_mappings,
                execute_bulk_upsert_integration_mappings_async
            ),
            "integration_mappings.create" => $run!(
                CreateIntegrationMapping,
                execute_create_integration_mapping,
                execute_create_integration_mapping_async
            ),
            "integration_mappings.delete" => $run!(
                IntegrationMappingTarget,
                execute_delete_integration_mapping,
                execute_delete_integration_mapping_async
            ),
            "integration_mappings.update" => $run!(
                ChangeIntegrationMapping,
                execute_update_integration_mapping,
                execute_update_integration_mapping_async
            ),
            "inventory.adjust" => {
                $run!(AdjustInventory, execute_adjust_inventory, execute_adjust_inventory_async)
            }
            "inventory.item.create" => $run!(
                CreateInventoryItem,
                execute_create_inventory_item,
                execute_create_inventory_item_async
            ),
            "inventory.order.fulfill" => $run!(
                OrderStockTarget,
                execute_fulfill_order_stock,
                execute_fulfill_order_stock_async
            ),
            "inventory.reservation.confirm" => $run!(
                ConfirmInventoryReservation,
                execute_confirm_inventory_reservation,
                execute_confirm_inventory_reservation_async
            ),
            "inventory.reservation.release" => $run!(
                ReleaseInventoryReservation,
                execute_release_inventory_reservation,
                execute_release_inventory_reservation_async
            ),
            "inventory.reserve" => {
                $run!(ReserveInventory, execute_reserve_inventory, execute_reserve_inventory_async)
            }
            "invoices.create" => {
                $run!(CreateInvoice, execute_create_invoice, execute_create_invoice_async)
            }
            "invoices.dispute" => {
                $run!(InvoiceTarget, execute_dispute_invoice, execute_dispute_invoice_async)
            }
            "invoices.item.add" => $run!(
                AddInvoiceItemCommand,
                execute_add_invoice_item,
                execute_add_invoice_item_async
            ),
            "invoices.item.remove" => $run!(
                InvoiceItemTarget,
                execute_remove_invoice_item,
                execute_remove_invoice_item_async
            ),
            "invoices.item.update" => $run!(
                UpdateInvoiceItemCommand,
                execute_update_invoice_item,
                execute_update_invoice_item_async
            ),
            "invoices.mark_viewed" => {
                $run!(InvoiceTarget, execute_mark_invoice_viewed, execute_mark_invoice_viewed_async)
            }
            "invoices.payment.record" => $run!(
                RecordInvoicePaymentCommand,
                execute_record_invoice_payment,
                execute_record_invoice_payment_async
            ),
            "invoices.recalculate" => {
                $run!(InvoiceTarget, execute_recalculate_invoice, execute_recalculate_invoice_async)
            }
            "invoices.send" => {
                $run!(InvoiceTarget, execute_send_invoice, execute_send_invoice_async)
            }
            "invoices.update" => {
                $run!(UpdateInvoiceCommand, execute_update_invoice, execute_update_invoice_async)
            }
            "invoices.void" => {
                $run!(InvoiceTarget, execute_void_invoice, execute_void_invoice_async)
            }
            "invoices.write_off" => {
                $run!(InvoiceTarget, execute_write_off_invoice, execute_write_off_invoice_async)
            }
            "ledger.account.create" => {
                $run!(CreateGlAccount, execute_create_gl_account, execute_create_gl_account_async)
            }
            "ledger.chart.initialize" => $run!(
                InitializeChartOfAccounts,
                execute_initialize_chart_of_accounts,
                execute_initialize_chart_of_accounts_async
            ),
            "ledger.journal.create_posted" => $run!(
                ManualJournal,
                execute_create_posted_journal,
                execute_create_posted_journal_async
            ),
            "ledger.journal.draft" => $run!(
                ManualJournal,
                execute_create_journal_draft,
                execute_create_journal_draft_async
            ),
            "ledger.period.close" => {
                $run!(GlPeriodTarget, execute_close_gl_period, execute_close_gl_period_async)
            }
            "ledger.period.create" => {
                $run!(CreateGlPeriod, execute_create_gl_period, execute_create_gl_period_async)
            }
            "ledger.period.lock" => {
                $run!(GlPeriodTarget, execute_lock_gl_period, execute_lock_gl_period_async)
            }
            "ledger.period.open" => {
                $run!(GlPeriodTarget, execute_open_gl_period, execute_open_gl_period_async)
            }
            "ledger.period.reclose" => {
                $run!(GlPeriodTarget, execute_reclose_gl_period, execute_reclose_gl_period_async)
            }
            "ledger.period.reopen" => {
                $run!(GlPeriodTarget, execute_reopen_gl_period, execute_reopen_gl_period_async)
            }
            "ledger.post" => $run!(
                PostJournalEntry,
                execute_post_journal_entry,
                execute_post_journal_entry_async
            ),
            "ledger.posting_config.set" => $run!(
                CreateAutoPostingConfig,
                execute_set_gl_posting_config,
                execute_set_gl_posting_config_async
            ),
            "ledger.revalue" => $run!(RevalueLedger, execute_revalue_gl, execute_revalue_gl_async),
            "ledger.reverse" => $run!(
                ReverseJournalEntry,
                execute_reverse_journal_entry,
                execute_reverse_journal_entry_async
            ),
            "ledger.void" => $run!(
                JournalEntryTarget,
                execute_void_journal_entry,
                execute_void_journal_entry_async
            ),
            "lots.adjust" => {
                $run!(AdjustLotCommand, execute_adjust_lot, execute_adjust_lot_async)
            }
            "lots.certificate.add" => $run!(
                AddLotCertificateCommand,
                execute_add_lot_certificate,
                execute_add_lot_certificate_async
            ),
            "lots.consume" => {
                $run!(ConsumeLotCommand, execute_consume_lot, execute_consume_lot_async)
            }
            "lots.create" => $run!(CreateLot, execute_create_lot, execute_create_lot_async),
            "lots.merge" => $run!(MergeLotsCommand, execute_merge_lots, execute_merge_lots_async),
            "lots.quarantine" => {
                $run!(QuarantineLot, execute_quarantine_lot, execute_quarantine_lot_async)
            }
            "lots.release_quarantine" => $run!(
                LotTarget,
                execute_release_lot_quarantine,
                execute_release_lot_quarantine_async
            ),
            "lots.reservation.confirm" => $run!(
                LotReservationTarget,
                execute_confirm_lot_reservation,
                execute_confirm_lot_reservation_async
            ),
            "lots.reservation.release" => $run!(
                LotReservationTarget,
                execute_release_lot_reservation,
                execute_release_lot_reservation_async
            ),
            "lots.reserve" => {
                $run!(ReserveLotCommand, execute_reserve_lot, execute_reserve_lot_async)
            }
            "lots.split" => $run!(SplitLotCommand, execute_split_lot, execute_split_lot_async),
            "lots.transfer" => {
                $run!(TransferLotCommand, execute_transfer_lot, execute_transfer_lot_async)
            }
            "lots.update" => $run!(ChangeLot, execute_update_lot, execute_update_lot_async),
            "loyalty.create" => $run!(
                CreateLoyaltyProgram,
                execute_create_loyalty_program,
                execute_create_loyalty_program_async
            ),
            "loyalty.enroll" => {
                $run!(EnrollCustomer, execute_enroll_customer, execute_enroll_customer_async)
            }
            "loyalty.points.earn" => {
                $run!(EarnMemberPoints, execute_earn_points, execute_earn_points_async)
            }
            "loyalty.points.redeem" => {
                $run!(RedeemMemberPoints, execute_redeem_points, execute_redeem_points_async)
            }
            "orders.create" => {
                $run!(CreateQuotedOrder, execute_create_order, execute_create_order_async)
            }
            "orders.ship" => $run!(ShipOrderCommand, execute_ship_order, execute_ship_order_async),
            "orders.ship_reserved" => $run!(
                ShipOrderCommand,
                execute_ship_reserved_order,
                execute_ship_reserved_order_async
            ),
            "orders.transition" => {
                $run!(TransitionOrder, execute_transition_order, execute_transition_order_async)
            }
            "payment_obligations.create" => $run!(
                CreatePaymentObligation,
                execute_create_payment_obligation,
                execute_create_payment_obligation_async
            ),
            "payment_obligations.link_bill" => $run!(
                LinkObligationBill,
                execute_link_payment_obligation_bill,
                execute_link_payment_obligation_bill_async
            ),
            "payment_obligations.record_payment" => $run!(
                PayObligation,
                execute_record_payment_obligation_payment,
                execute_record_payment_obligation_payment_async
            ),
            "payment_obligations.set_status" => $run!(
                SetObligationStatus,
                execute_set_payment_obligation_status,
                execute_set_payment_obligation_status_async
            ),
            "payments.cancel" => {
                $run!(CancelPaymentCommand, execute_cancel_payment, execute_cancel_payment_async)
            }
            "payments.complete" => {
                $run!(CompletePayment, execute_complete_payment, execute_complete_payment_async)
            }
            "payments.complete_refund" => {
                $run!(CompleteRefund, execute_complete_refund, execute_complete_refund_async)
            }
            "payments.create" => {
                $run!(CreatePayment, execute_create_payment, execute_create_payment_async)
            }
            "payments.create_refund" => {
                $run!(CreateRefund, execute_create_refund, execute_create_refund_async)
            }
            "payments.fail" => $run!(
                FailPaymentCommand,
                execute_mark_failed_payment,
                execute_mark_failed_payment_async
            ),
            "prepayments.apply" => $run!(
                ApplyPrepaymentAmount,
                execute_apply_prepayment,
                execute_apply_prepayment_async
            ),
            "prepayments.create" => {
                $run!(CreatePrepayment, execute_create_prepayment, execute_create_prepayment_async)
            }
            "prepayments.refund" => {
                $run!(PrepaymentTarget, execute_refund_prepayment, execute_refund_prepayment_async)
            }
            "prepayments.reverse_application" => $run!(
                ReversePrepaymentApplication,
                execute_reverse_prepayment_application,
                execute_reverse_prepayment_application_async
            ),
            "price_levels.create" => $run!(
                CreatePriceLevel,
                execute_create_price_level,
                execute_create_price_level_async
            ),
            "price_levels.delete" => $run!(
                PriceLevelTarget,
                execute_delete_price_level,
                execute_delete_price_level_async
            ),
            "price_levels.entry.delete" => $run!(
                DeletePriceLevelEntry,
                execute_delete_price_level_entry,
                execute_delete_price_level_entry_async
            ),
            "price_levels.entry.set" => $run!(
                SetPriceLevelEntry,
                execute_set_price_level_entry,
                execute_set_price_level_entry_async
            ),
            "price_levels.update" => $run!(
                ChangePriceLevel,
                execute_update_price_level,
                execute_update_price_level_async
            ),
            "price_schedules.create" => $run!(
                CreatePriceSchedule,
                execute_create_price_schedule,
                execute_create_price_schedule_async
            ),
            "price_schedules.delete" => $run!(
                PriceScheduleTarget,
                execute_delete_price_schedule,
                execute_delete_price_schedule_async
            ),
            "price_schedules.entry.delete" => $run!(
                DeletePriceScheduleEntry,
                execute_delete_price_schedule_entry,
                execute_delete_price_schedule_entry_async
            ),
            "price_schedules.entry.set" => $run!(
                SetPriceScheduleEntry,
                execute_set_price_schedule_entry,
                execute_set_price_schedule_entry_async
            ),
            "price_schedules.update" => $run!(
                ChangePriceSchedule,
                execute_update_price_schedule,
                execute_update_price_schedule_async
            ),
            "procurement.acknowledge" => $run!(
                AcknowledgePurchaseOrder,
                execute_acknowledge_purchase_order,
                execute_acknowledge_purchase_order_async
            ),
            "procurement.approve" => $run!(
                PurchaseOrderTarget,
                execute_approve_purchase_order,
                execute_approve_purchase_order_async
            ),
            "procurement.cancel" => $run!(
                PurchaseOrderTarget,
                execute_cancel_purchase_order,
                execute_cancel_purchase_order_async
            ),
            "procurement.complete" => $run!(
                PurchaseOrderTarget,
                execute_complete_purchase_order,
                execute_complete_purchase_order_async
            ),
            "procurement.create" => $run!(
                CreatePurchaseOrder,
                execute_create_purchase_order,
                execute_create_purchase_order_async
            ),
            "procurement.hold" => $run!(
                PurchaseOrderTarget,
                execute_hold_purchase_order,
                execute_hold_purchase_order_async
            ),
            "procurement.item.add" => $run!(
                AddPurchaseOrderItemCommand,
                execute_add_purchase_order_item,
                execute_add_purchase_order_item_async
            ),
            "procurement.item.remove" => $run!(
                PurchaseOrderItemTarget,
                execute_remove_purchase_order_item,
                execute_remove_purchase_order_item_async
            ),
            "procurement.item.update" => $run!(
                UpdatePurchaseOrderItemCommand,
                execute_update_purchase_order_item,
                execute_update_purchase_order_item_async
            ),
            "procurement.receive" => $run!(
                ReceiveProcurementOrder,
                execute_receive_purchase_order,
                execute_receive_purchase_order_async
            ),
            "procurement.send" => $run!(
                PurchaseOrderTarget,
                execute_send_purchase_order,
                execute_send_purchase_order_async
            ),
            "procurement.submit" => $run!(
                PurchaseOrderTarget,
                execute_submit_purchase_order,
                execute_submit_purchase_order_async
            ),
            "procurement.update" => $run!(
                ChangePurchaseOrder,
                execute_update_purchase_order,
                execute_update_purchase_order_async
            ),
            "production_batches.add_work_orders" => $run!(
                AddBatchWorkOrders,
                execute_add_production_batch_work_orders,
                execute_add_production_batch_work_orders_async
            ),
            "production_batches.create" => $run!(
                CreateProductionBatch,
                execute_create_production_batch,
                execute_create_production_batch_async
            ),
            "production_batches.delete" => $run!(
                ProductionBatchTarget,
                execute_delete_production_batch,
                execute_delete_production_batch_async
            ),
            "production_batches.remove_work_order" => $run!(
                RemoveBatchWorkOrder,
                execute_remove_production_batch_work_order,
                execute_remove_production_batch_work_order_async
            ),
            "production_batches.update" => $run!(
                ChangeProductionBatch,
                execute_update_production_batch,
                execute_update_production_batch_async
            ),
            "products.activate" => {
                $run!(ProductTarget, execute_activate_product, execute_activate_product_async)
            }
            "products.archive" => {
                $run!(ProductTarget, execute_archive_product, execute_archive_product_async)
            }
            "products.create" => {
                $run!(CreateProduct, execute_create_product, execute_create_product_async)
            }
            "products.delete" => {
                $run!(ProductTarget, execute_delete_product, execute_delete_product_async)
            }
            "products.update" => {
                $run!(ChangeProductDetails, execute_update_product, execute_update_product_async)
            }
            "products.update_status" => $run!(
                ChangeProductDetails,
                execute_update_product_status,
                execute_update_product_status_async
            ),
            "products.variant.add" => $run!(
                AddCatalogVariant,
                execute_add_product_variant,
                execute_add_product_variant_async
            ),
            "products.variant.delete" => $run!(
                VariantTarget,
                execute_delete_product_variant,
                execute_delete_product_variant_async
            ),
            "products.variant.update" => $run!(
                UpdateCatalogVariant,
                execute_update_product_variant,
                execute_update_product_variant_async
            ),
            "purgatory.delete" => $run!(
                PurgatoryOrderTarget,
                execute_delete_purgatory_order,
                execute_delete_purgatory_order_async
            ),
            "purgatory.ingest" => $run!(
                IngestOrder,
                execute_ingest_purgatory_order,
                execute_ingest_purgatory_order_async
            ),
            "purgatory.map_line" => $run!(
                MapIncomingOrderLine,
                execute_map_purgatory_line,
                execute_map_purgatory_line_async
            ),
            "purgatory.post" => $run!(
                PurgatoryOrderTarget,
                execute_post_purgatory_order,
                execute_post_purgatory_order_async
            ),
            "quality.defect_code.create" => $run!(
                CreateDefectCode,
                execute_create_defect_code,
                execute_create_defect_code_async
            ),
            "quality.defect_code.deactivate" => $run!(
                DefectCodeTarget,
                execute_deactivate_defect_code,
                execute_deactivate_defect_code_async
            ),
            "quality.hold.create" => $run!(
                PlaceQualityHold,
                execute_create_quality_hold,
                execute_create_quality_hold_async
            ),
            "quality.hold.release" => $run!(
                ReleaseHoldCommand,
                execute_release_quality_hold,
                execute_release_quality_hold_async
            ),
            "quality.inspection.complete" => $run!(
                InspectionTarget,
                execute_complete_inspection,
                execute_complete_inspection_async
            ),
            "quality.inspection.create" => {
                $run!(CreateInspection, execute_create_inspection, execute_create_inspection_async)
            }
            "quality.inspection.result.record" => $run!(
                RecordInspectionResult,
                execute_record_inspection_result,
                execute_record_inspection_result_async
            ),
            "quality.inspection.start" => {
                $run!(InspectionTarget, execute_start_inspection, execute_start_inspection_async)
            }
            "quality.inspection.update" => $run!(
                UpdateInspectionCommand,
                execute_update_inspection,
                execute_update_inspection_async
            ),
            "quality.ncr.cancel" => {
                $run!(NcrTarget, execute_cancel_ncr, execute_cancel_ncr_async)
            }
            "quality.ncr.close" => {
                $run!(CloseNonConformance, execute_close_ncr, execute_close_ncr_async)
            }
            "quality.ncr.create" => {
                $run!(CreateNonConformance, execute_create_ncr, execute_create_ncr_async)
            }
            "receiving.items.receive" => $run!(
                ReceiveItems,
                execute_receive_receipt_items,
                execute_receive_receipt_items_async
            ),
            "receiving.put_away.assign" => {
                $run!(AssignPutAway, execute_assign_put_away, execute_assign_put_away_async)
            }
            "receiving.put_away.cancel" => {
                $run!(PutAwayTarget, execute_cancel_put_away, execute_cancel_put_away_async)
            }
            "receiving.put_away.complete" => {
                $run!(CompletePutAway, execute_complete_put_away, execute_complete_put_away_async)
            }
            "receiving.put_away.create" => {
                $run!(CreatePutAway, execute_create_put_away, execute_create_put_away_async)
            }
            "receiving.put_away.start" => {
                $run!(PutAwayTarget, execute_start_put_away, execute_start_put_away_async)
            }
            "receiving.receipt.cancel" => {
                $run!(ReceiptTarget, execute_cancel_receipt, execute_cancel_receipt_async)
            }
            "receiving.receipt.complete" => $run!(
                CompleteReceiving,
                execute_complete_receiving,
                execute_complete_receiving_async
            ),
            "receiving.receipt.create" => {
                $run!(CreateReceipt, execute_create_receipt, execute_create_receipt_async)
            }
            "receiving.receipt.create_from_po" => $run!(
                CreatePurchaseOrderReceipt,
                execute_create_receipt_from_purchase_order,
                execute_create_receipt_from_purchase_order_async
            ),
            "receiving.receipt.start" => {
                $run!(ReceiptTarget, execute_start_receiving, execute_start_receiving_async)
            }
            "returns.create" => {
                $run!(CreateReturn, execute_create_return, execute_create_return_async)
            }
            "returns.tracking.add" => $run!(
                AddReturnTracking,
                execute_add_return_tracking,
                execute_add_return_tracking_async
            ),
            "returns.transition" => {
                $run!(TransitionReturn, execute_transition_return, execute_transition_return_async)
            }
            "revenue.contract.create" => $run!(
                CreateRevenueContract,
                execute_create_revenue_contract,
                execute_create_revenue_contract_async
            ),
            "revenue.recognize" => {
                $run!(RecognizeRevenue, execute_recognize_revenue, execute_recognize_revenue_async)
            }
            "revenue.schedule.generate" => $run!(
                ObligationTarget,
                execute_generate_revenue_schedule,
                execute_generate_revenue_schedule_async
            ),
            "reviews.approve" => {
                $run!(ApproveProductReview, execute_approve_review, execute_approve_review_async)
            }
            "reviews.create" => {
                $run!(SubmitProductReview, execute_create_review, execute_create_review_async)
            }
            "reviews.flag" => {
                $run!(FlagProductReview, execute_flag_review, execute_flag_review_async)
            }
            "reviews.reject" => {
                $run!(RejectProductReview, execute_reject_review, execute_reject_review_async)
            }
            "rewards.create" => {
                $run!(CreateReward, execute_create_reward, execute_create_reward_async)
            }
            "search_configs.create" => $run!(
                CreateSearchConfig,
                execute_create_search_config,
                execute_create_search_config_async
            ),
            "search_configs.delete" => $run!(
                SearchConfigTarget,
                execute_delete_search_config,
                execute_delete_search_config_async
            ),
            "search_configs.set_active" => $run!(
                SearchConfigTarget,
                execute_set_active_search_config,
                execute_set_active_search_config_async
            ),
            "search_configs.update" => $run!(
                ChangeSearchConfig,
                execute_update_search_config,
                execute_update_search_config_async
            ),
            "search_configs.update_activation" => $run!(
                ChangeSearchConfig,
                execute_update_search_activation,
                execute_update_search_activation_async
            ),
            "segments.create" => {
                $run!(CreateSegment, execute_create_segment, execute_create_segment_async)
            }
            "segments.update" => {
                $run!(ChangeSegment, execute_update_segment, execute_update_segment_async)
            }
            "serials.activate" => {
                $run!(SerialTarget, execute_activate_serial, execute_activate_serial_async)
            }
            "serials.create" => {
                $run!(CreateSerialNumber, execute_create_serial, execute_create_serial_async)
            }
            "serials.lot.quarantine" => $run!(
                QuarantineLot,
                execute_quarantine_serials_for_lot,
                execute_quarantine_serials_for_lot_async
            ),
            "serials.lot.release_quarantine" => $run!(
                LotTarget,
                execute_release_serials_quarantine_for_lot,
                execute_release_serials_quarantine_for_lot_async
            ),
            "serials.move" => {
                $run!(MoveSerialCommand, execute_move_serial, execute_move_serial_async)
            }
            "serials.ownership.transfer" => $run!(
                TransferSerialOwnershipCommand,
                execute_transfer_serial_ownership,
                execute_transfer_serial_ownership_async
            ),
            "serials.quarantine" => {
                $run!(QuarantineSerial, execute_quarantine_serial, execute_quarantine_serial_async)
            }
            "serials.release_quarantine" => $run!(
                SerialTarget,
                execute_release_serial_quarantine,
                execute_release_serial_quarantine_async
            ),
            "serials.reservation.confirm" => $run!(
                SerialReservationTarget,
                execute_confirm_serial_reservation,
                execute_confirm_serial_reservation_async
            ),
            "serials.reservation.release" => $run!(
                SerialReservationTarget,
                execute_release_serial_reservation,
                execute_release_serial_reservation_async
            ),
            "serials.reserve" => {
                $run!(ReserveSerialCommand, execute_reserve_serial, execute_reserve_serial_async)
            }
            "serials.return" => $run!(
                ReturnSerialCommand,
                execute_mark_serial_returned,
                execute_mark_serial_returned_async
            ),
            "serials.scrap" => {
                $run!(ScrapSerialCommand, execute_scrap_serial, execute_scrap_serial_async)
            }
            "serials.sell" => {
                $run!(SellSerial, execute_mark_serial_sold, execute_mark_serial_sold_async)
            }
            "serials.ship" => $run!(
                ShipSerialCommand,
                execute_mark_serial_shipped,
                execute_mark_serial_shipped_async
            ),
            "serials.status.change" => $run!(
                ChangeSerialStatusCommand,
                execute_change_serial_status,
                execute_change_serial_status_async
            ),
            "serials.update" => {
                $run!(ChangeSerial, execute_update_serial, execute_update_serial_async)
            }
            "shipments.cancel" => {
                $run!(ParcelTarget, execute_cancel_shipment, execute_cancel_shipment_async)
            }
            "shipments.create" => {
                $run!(CreateShipment, execute_create_shipment, execute_create_shipment_async)
            }
            "shipments.deliver" => {
                $run!(ParcelTarget, execute_deliver_shipment, execute_deliver_shipment_async)
            }
            "shipments.item.add" => {
                $run!(AddParcelItem, execute_add_shipment_item, execute_add_shipment_item_async)
            }
            "shipments.item.remove" => $run!(
                RemoveParcelItem,
                execute_remove_shipment_item,
                execute_remove_shipment_item_async
            ),
            "shipments.ship" => {
                $run!(ShipParcel, execute_ship_shipment, execute_ship_shipment_async)
            }
            "shipments.update" => {
                $run!(ChangeShipmentDetails, execute_update_shipment, execute_update_shipment_async)
            }
            "shipments.update_status" => $run!(
                ChangeShipmentDetails,
                execute_update_shipment_status,
                execute_update_shipment_status_async
            ),
            "shipping_zones.create" => $run!(
                CreateShippingZone,
                execute_create_shipping_zone,
                execute_create_shipping_zone_async
            ),
            "shipping_zones.update" => $run!(
                ChangeShippingZone,
                execute_update_shipping_zone,
                execute_update_shipping_zone_async
            ),
            "stock_snapshots.capture" => $run!(
                CaptureStockSnapshot,
                execute_capture_stock_snapshot,
                execute_capture_stock_snapshot_async
            ),
            "stock_snapshots.delete" => $run!(
                StockSnapshotTarget,
                execute_delete_stock_snapshot,
                execute_delete_stock_snapshot_async
            ),
            "store_credits.adjust" => $run!(
                AdjustCustomerCredit,
                execute_adjust_store_credit,
                execute_adjust_store_credit_async
            ),
            "store_credits.apply" => $run!(
                StoreCreditAmount,
                execute_apply_store_credit,
                execute_apply_store_credit_async
            ),
            "store_credits.create" => $run!(
                CreateStoreCredit,
                execute_create_store_credit,
                execute_create_store_credit_async
            ),
            "subscriptions.cancel" => $run!(
                CancelSubscriptionCommand,
                execute_cancel_subscription,
                execute_cancel_subscription_async
            ),
            "subscriptions.charge" => $run!(
                ChargeSubscription,
                execute_charge_subscription,
                execute_charge_subscription_async
            ),
            "subscriptions.cycle.mark_paid" => $run!(
                BillingCycleTarget,
                execute_mark_billing_cycle_paid,
                execute_mark_billing_cycle_paid_async
            ),
            "subscriptions.cycle.skip" => $run!(
                SkipSubscriptionCycle,
                execute_skip_billing_cycle,
                execute_skip_billing_cycle_async
            ),
            "subscriptions.enroll" => $run!(
                EnrollSubscription,
                execute_create_subscription,
                execute_create_subscription_async
            ),
            "subscriptions.membership.enroll" => $run!(
                EnrollPaidMembership,
                execute_enroll_paid_membership,
                execute_enroll_paid_membership_async
            ),
            "subscriptions.membership.renew" => $run!(
                PaidMembershipRenewal,
                execute_record_paid_renewal,
                execute_record_paid_renewal_async
            ),
            "subscriptions.pause" => $run!(
                PauseSubscriptionCommand,
                execute_pause_subscription,
                execute_pause_subscription_async
            ),
            "subscriptions.plan.activate" => $run!(
                SubscriptionPlanTarget,
                execute_activate_subscription_plan,
                execute_activate_subscription_plan_async
            ),
            "subscriptions.plan.archive" => $run!(
                SubscriptionPlanTarget,
                execute_archive_subscription_plan,
                execute_archive_subscription_plan_async
            ),
            "subscriptions.plan.create" => $run!(
                CreateSubscriptionPlan,
                execute_create_subscription_plan,
                execute_create_subscription_plan_async
            ),
            "subscriptions.plan.update" => $run!(
                ChangeSubscriptionPlanDetails,
                execute_update_subscription_plan,
                execute_update_subscription_plan_async
            ),
            "subscriptions.resume" => $run!(
                SubscriptionTarget,
                execute_resume_subscription,
                execute_resume_subscription_async
            ),
            "subscriptions.update" => $run!(
                ChangeSubscriptionTerms,
                execute_update_subscription,
                execute_update_subscription_async
            ),
            "subscriptions.update_status" => $run!(
                ChangeSubscriptionTerms,
                execute_update_subscription_status,
                execute_update_subscription_status_async
            ),
            "supplier_skus.bulk_upsert" => $run!(
                BulkSupplierSku,
                execute_bulk_upsert_supplier_skus,
                execute_bulk_upsert_supplier_skus_async
            ),
            "supplier_skus.create" => $run!(
                CreateSupplierSku,
                execute_create_supplier_sku,
                execute_create_supplier_sku_async
            ),
            "supplier_skus.delete" => $run!(
                SupplierSkuTarget,
                execute_delete_supplier_sku,
                execute_delete_supplier_sku_async
            ),
            "supplier_skus.update" => $run!(
                ChangeSupplierSku,
                execute_update_supplier_sku,
                execute_update_supplier_sku_async
            ),
            "suppliers.create" => {
                $run!(CreateSupplier, execute_create_supplier, execute_create_supplier_async)
            }
            "suppliers.update" => {
                $run!(ChangeSupplier, execute_update_supplier, execute_update_supplier_async)
            }
            "topology_snapshots.capture" => $run!(
                CaptureTopologyMetrics,
                execute_capture_topology_snapshot,
                execute_capture_topology_snapshot_async
            ),
            "topology_snapshots.delete" => $run!(
                TopologySnapshotTarget,
                execute_delete_topology_snapshot,
                execute_delete_topology_snapshot_async
            ),
            "transfers.cancel" => $run!(
                TransferOrderTarget,
                execute_cancel_transfer_order,
                execute_cancel_transfer_order_async
            ),
            "transfers.complete" => $run!(
                TransferOrderTarget,
                execute_complete_transfer_order_receiving,
                execute_complete_transfer_order_receiving_async
            ),
            "transfers.create" => $run!(
                CreateTransferOrder,
                execute_create_transfer_order,
                execute_create_transfer_order_async
            ),
            "transfers.receive_line" => $run!(
                ReceiveTransferLine,
                execute_receive_transfer_order_line,
                execute_receive_transfer_order_line_async
            ),
            "transfers.ship" => $run!(
                TransferOrderTarget,
                execute_ship_transfer_order,
                execute_ship_transfer_order_async
            ),
            "units.class.create" => {
                $run!(CreateUnitClass, execute_create_unit_class, execute_create_unit_class_async)
            }
            "units.class.delete" => {
                $run!(UnitClassTarget, execute_delete_unit_class, execute_delete_unit_class_async)
            }
            "units.rule.create" => $run!(
                CreateUnitConversionRule,
                execute_create_unit_conversion_rule,
                execute_create_unit_conversion_rule_async
            ),
            "units.rule.delete" => $run!(
                UnitConversionRuleTarget,
                execute_delete_unit_conversion_rule,
                execute_delete_unit_conversion_rule_async
            ),
            "units.unit.create" => $run!(
                CreateUnitOfMeasure,
                execute_create_unit_of_measure,
                execute_create_unit_of_measure_async
            ),
            "units.unit.delete" => $run!(
                UnitOfMeasureTarget,
                execute_delete_unit_of_measure,
                execute_delete_unit_of_measure_async
            ),
            "units.unit.set_base" => $run!(
                UnitOfMeasureTarget,
                execute_set_base_unit_of_measure,
                execute_set_base_unit_of_measure_async
            ),
            "vendor_credits.apply" => $run!(
                ApplyVendorCreditAmount,
                execute_apply_vendor_credit,
                execute_apply_vendor_credit_async
            ),
            "vendor_credits.cancel" => $run!(
                VendorCreditTarget,
                execute_cancel_vendor_credit,
                execute_cancel_vendor_credit_async
            ),
            "vendor_credits.create" => $run!(
                CreateVendorCredit,
                execute_create_vendor_credit,
                execute_create_vendor_credit_async
            ),
            "vendor_credits.reverse_application" => $run!(
                ReverseVendorCreditApplication,
                execute_reverse_vendor_credit_application,
                execute_reverse_vendor_credit_application_async
            ),
            "vendor_returns.cancel" => $run!(
                VendorReturnTarget,
                execute_cancel_vendor_return,
                execute_cancel_vendor_return_async
            ),
            "vendor_returns.create" => $run!(
                CreateVendorReturn,
                execute_create_vendor_return,
                execute_create_vendor_return_async
            ),
            "vendor_returns.process" => $run!(
                ProcessVendorReturn,
                execute_process_vendor_return,
                execute_process_vendor_return_async
            ),
            "vendor_returns.submit" => $run!(
                VendorReturnTarget,
                execute_submit_vendor_return,
                execute_submit_vendor_return_async
            ),
            "warehouse.bin.adjust_level" => $run!(
                AdjustBinLevelCommand,
                execute_adjust_bin_level,
                execute_adjust_bin_level_async
            ),
            "warehouse.bin.create" => $run!(
                CreateWarehouseBinCommand,
                execute_create_warehouse_bin,
                execute_create_warehouse_bin_async
            ),
            "warehouse.bin.move" => $run!(
                MoveBetweenBinsCommand,
                execute_move_between_bins,
                execute_move_between_bins_async
            ),
            "warehouse.bin.update" => $run!(
                ChangeWarehouseBin,
                execute_update_warehouse_bin,
                execute_update_warehouse_bin_async
            ),
            "warehouse.count.cancel" => $run!(
                CycleCountTarget,
                execute_cancel_cycle_count,
                execute_cancel_cycle_count_async
            ),
            "warehouse.count.complete" => $run!(
                CycleCountTarget,
                execute_complete_cycle_count,
                execute_complete_cycle_count_async
            ),
            "warehouse.count.create" => $run!(
                CreateCycleCount,
                execute_create_cycle_count,
                execute_create_cycle_count_async
            ),
            "warehouse.count.record" => $run!(
                RecordCycleCounts,
                execute_record_cycle_counts,
                execute_record_cycle_counts_async
            ),
            "warehouse.count.start" => {
                $run!(CycleCountTarget, execute_start_cycle_count, execute_start_cycle_count_async)
            }
            "warehouse.create" => {
                $run!(CreateWarehouse, execute_create_warehouse, execute_create_warehouse_async)
            }
            "warehouse.inbound.arrive" => $run!(
                InboundShipmentTarget,
                execute_mark_inbound_shipment_arrived,
                execute_mark_inbound_shipment_arrived_async
            ),
            "warehouse.inbound.cancel" => $run!(
                InboundShipmentTarget,
                execute_cancel_inbound_shipment,
                execute_cancel_inbound_shipment_async
            ),
            "warehouse.inbound.create" => $run!(
                CreateInboundShipment,
                execute_create_inbound_shipment,
                execute_create_inbound_shipment_async
            ),
            "warehouse.inbound.in_transit" => $run!(
                InboundShipmentTarget,
                execute_mark_inbound_shipment_in_transit,
                execute_mark_inbound_shipment_in_transit_async
            ),
            "warehouse.inbound.receive_line" => $run!(
                ReceiveInboundLine,
                execute_receive_inbound_shipment_line,
                execute_receive_inbound_shipment_line_async
            ),
            "warehouse.inventory.adjust" => $run!(
                AdjustLocationInventoryCommand,
                execute_adjust_location_inventory,
                execute_adjust_location_inventory_async
            ),
            "warehouse.inventory.move" => $run!(
                MoveLocationInventoryCommand,
                execute_move_location_inventory,
                execute_move_location_inventory_async
            ),
            "warehouse.location.create" => {
                $run!(CreateLocation, execute_create_location, execute_create_location_async)
            }
            "warehouse.location.update" => {
                $run!(ChangeLocation, execute_update_location, execute_update_location_async)
            }
            "warehouse.update" => {
                $run!(ChangeWarehouse, execute_update_warehouse, execute_update_warehouse_async)
            }
            "warehouse.zone.create" => $run!(
                CreateWarehouseZoneCommand,
                execute_create_warehouse_zone,
                execute_create_warehouse_zone_async
            ),
            "warehouse.zone.update" => $run!(
                ChangeWarehouseZone,
                execute_update_warehouse_zone,
                execute_update_warehouse_zone_async
            ),
            "wishlists.add_item" => {
                $run!(AddSavedProduct, execute_add_to_wishlist, execute_add_to_wishlist_async)
            }
            "wishlists.create" => {
                $run!(CreateWishlist, execute_create_wishlist, execute_create_wishlist_async)
            }
            "wishlists.remove_item" => $run!(
                RemoveSavedProduct,
                execute_remove_from_wishlist,
                execute_remove_from_wishlist_async
            ),
            "x402.intent.cancel" => $run!(
                X402IntentTarget,
                execute_cancel_x402_intent,
                execute_cancel_x402_intent_async
            ),
            "x402.settle" => $run!(
                SettleX402Intent,
                execute_settle_x402_intent,
                execute_settle_x402_intent_async
            ),
            "zone_shipping_methods.create" => $run!(
                CreateZoneShippingMethod,
                execute_create_shipping_method,
                execute_create_shipping_method_async
            ),
            _ => Err(CommerceError::ValidationError(format!(
                "unsupported governed kernel command type: {name}"
            ))),
        }
    }};
}

#[cfg(feature = "sqlite")]
#[inline(never)]
fn invoke_sqlite<C: DeserializeOwned, T: Serialize>(
    executor: &crate::sqlite::SqliteKernelExecutor,
    command: Value,
    execute: fn(
        &crate::sqlite::SqliteKernelExecutor,
        &CommandEnvelope<C>,
    ) -> Result<stateset_core::ExecutionReceipt<T>>,
) -> Result<Value> {
    // Keep decoded payloads and typed receipts in the selected operation's frame.
    // An unoptimized match with hundreds of inline decodes exhausts a normal worker stack.
    receipt(execute(executor, &decode(command)?)?)
}

#[cfg(feature = "sqlite")]
impl crate::SqliteDatabase {
    pub(crate) fn dispatch_kernel(&self, command: Value, policy: KernelPolicy) -> Result<Value> {
        let executor = self.kernel_executor(policy);
        macro_rules! run {
            (pair_token) => {{
                let envelope = decode::<stateset_core::CreatePrintStation>(command)?;
                let (stored, token) = executor.execute_pair_print_station_with_token(&envelope)?;
                let mut wire = receipt(stored)?;
                if let Some(token) = token {
                    wire["one_time_token"] = Value::String(token);
                }
                Ok(wire)
            }};

            ($payload:ident, $sqlite:ident, $pg:ident) => {{
                invoke_sqlite::<stateset_core::$payload, _>(
                    &executor,
                    command,
                    crate::sqlite::SqliteKernelExecutor::$sqlite,
                )
            }};
        }
        dispatch!(command, run)
    }
}

#[cfg(feature = "postgres")]
impl crate::PostgresDatabase {
    pub(crate) fn dispatch_kernel(&self, command: Value, policy: KernelPolicy) -> Result<Value> {
        crate::postgres::block_on(self.execute_kernel_command_async(command, policy))
    }

    /// Execute a typed wire command on the caller's PostgreSQL runtime.
    pub async fn execute_kernel_command_async(
        &self,
        command: Value,
        policy: KernelPolicy,
    ) -> Result<Value> {
        let executor = self.kernel_executor(policy);
        type Pending<'a> =
            std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value>> + Send + 'a>>;
        macro_rules! run {
            (pair_token) => {{
                let executor = &executor;
                Ok(Box::pin(async move {
                    let envelope = decode::<stateset_core::CreatePrintStation>(command)?;
                    let (stored, token) =
                        executor.execute_pair_print_station_with_token_async(&envelope).await?;
                    let mut wire = receipt(stored)?;
                    if let Some(token) = token {
                        wire["one_time_token"] = Value::String(token);
                    }
                    Ok(wire)
                }) as Pending<'_>)
            }};

            ($payload:ident, $sqlite:ident, $pg:ident) => {{
                #[inline(never)]
                fn invoke(
                    executor: &crate::postgres::PgKernelExecutor,
                    command: Value,
                ) -> Pending<'_> {
                    Box::pin(async move {
                        let envelope = decode::<stateset_core::$payload>(command)?;
                        receipt(executor.$pg(&envelope).await?)
                    })
                }
                Ok(invoke(&executor, command))
            }};
        }
        let operation: Pending<'_> = dispatch!(command, run)?;
        operation.await
    }
}
