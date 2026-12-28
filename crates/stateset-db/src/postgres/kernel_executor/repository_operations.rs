//! Typed shipping, store-credit, snapshot, AP/EDI, fraud, wishlist, loyalty, and review mutations.
use super::*;
use crate::postgres as db;

impl PgKernelExecutor {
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
}
