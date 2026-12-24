//! Inputs for repository operations that also have a governed command.
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReverseJournalEntry {
    pub journal_entry_id: Uuid,
    pub reversal_date: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevalueLedger {
    pub as_of_date: NaiveDate,
    pub base_currency: Option<super::Currency>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnapplyInvoicePayment {
    pub application_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApproveBill {
    pub bill_id: Uuid,
    pub override_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveBillDispute {
    pub bill_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompleteReceiving {
    pub receipt_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePurchaseOrderReceipt {
    pub purchase_order_id: Uuid,
    pub warehouse_id: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptTarget {
    pub receipt_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PutAwayTarget {
    pub put_away_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignPutAway {
    pub put_away_id: Uuid,
    pub assigned_to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackorderSku {
    pub sku: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubscriptionPlanTarget {
    pub plan_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSubscriptionPlanDetails {
    pub plan_id: Uuid,
    pub updates: super::UpdateSubscriptionPlan,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlPeriodTarget {
    pub period_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitializeChartOfAccounts {}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalEntryTarget {
    pub journal_entry_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManualJournalLine {
    pub account_id: Uuid,
    pub description: Option<String>,
    pub debit_amount: rust_decimal::Decimal,
    pub credit_amount: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManualJournal {
    pub entry_date: NaiveDate,
    pub entry_type: Option<super::JournalEntryType>,
    pub description: String,
    pub lines: Vec<ManualJournalLine>,
    pub external_event_id: Option<Uuid>,
    pub fx: Option<super::JournalEntryFx>,
}

impl ManualJournal {
    /// Construct a manual entry without granting access to internal subledger source links.
    pub fn entry(&self) -> crate::Result<super::CreateJournalEntry> {
        if self.lines.len() < 2 || self.description.trim().is_empty() {
            return Err(crate::CommerceError::ValidationError(
                "A journal requires a description and at least two lines".into(),
            ));
        }
        Ok(super::CreateJournalEntry {
            entry_date: self.entry_date,
            entry_type: self.entry_type,
            description: self.description.clone(),
            lines: self
                .lines
                .iter()
                .map(|line| super::CreateJournalEntryLine {
                    account_id: line.account_id,
                    description: line.description.clone(),
                    debit_amount: line.debit_amount,
                    credit_amount: line.credit_amount,
                    reference_id: None,
                    reference_type: None,
                })
                .collect(),
            source_document_type: self.external_event_id.map(|_| "merchant_event".into()),
            source_document_id: self.external_event_id,
            auto_post: None,
            fx: self.fx.clone(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnrollSubscription {
    pub customer_id: crate::CustomerId,
    pub plan_id: Uuid,
    pub payment_method_id: Option<String>,
    pub skip_trial: Option<bool>,
    pub coupon_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubscriptionTarget {
    pub subscription_id: crate::SubscriptionId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSubscriptionTerms {
    pub subscription_id: crate::SubscriptionId,
    pub changes: super::UpdateSubscription,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PauseSubscriptionCommand {
    pub subscription_id: crate::SubscriptionId,
    pub changes: super::PauseSubscription,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CancelSubscriptionCommand {
    pub subscription_id: crate::SubscriptionId,
    pub changes: super::CancelSubscription,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkipSubscriptionCycle {
    pub subscription_id: crate::SubscriptionId,
    pub changes: super::SkipBillingCycle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillingCycleTarget {
    pub cycle_id: Uuid,
}

impl EnrollSubscription {
    pub fn enrollment(&self) -> super::CreateSubscription {
        super::CreateSubscription {
            customer_id: self.customer_id,
            plan_id: self.plan_id,
            payment_method_id: self.payment_method_id.clone(),
            skip_trial: self.skip_trial,
            coupon_code: self.coupon_code.clone(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnrollPaidMembership {
    pub payment_id: crate::PaymentId,
    pub plan_id: Uuid,
}

impl EnrollPaidMembership {
    pub fn enrollment(
        &self,
        order_id: crate::OrderId,
        customer_id: crate::CustomerId,
        start_date: chrono::DateTime<chrono::Utc>,
    ) -> super::CreateSubscription {
        super::CreateSubscription {
            customer_id,
            plan_id: self.plan_id,
            skip_trial: Some(true),
            start_date: Some(start_date),
            metadata: Some(
                serde_json::json!({"purchase_order": order_id, "purchase_payment": self.payment_id}),
            ),
            ..Default::default()
        }
    }
    pub fn existing(
        &self,
        input: &super::CreateSubscription,
        subscription: super::Subscription,
    ) -> crate::Result<super::Subscription> {
        if subscription.customer_id == input.customer_id
            && subscription.plan_id == self.plan_id
            && subscription.metadata == input.metadata
        {
            Ok(subscription)
        } else {
            Err(crate::CommerceError::Conflict(
                "Membership identity is bound to a different purchase".into(),
            ))
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillTarget {
    pub bill_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateBillCommand {
    pub bill_id: Uuid,
    pub update: super::UpdateBill,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddBillItemCommand {
    pub bill_id: Uuid,
    pub item: super::CreateBillItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillItemTarget {
    pub item_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillPaymentTarget {
    pub payment_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillRunTarget {
    pub run_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteOffTarget {
    pub write_off_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreditMemoTarget {
    pub credit_memo_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateCollectionStatusCommand {
    pub invoice_id: crate::InvoiceId,
    pub status: super::CollectionStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendDunningLetterCommand {
    pub invoice_id: crate::InvoiceId,
    pub letter_type: super::DunningLetterType,
    pub sent_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvoiceTarget {
    pub invoice_id: crate::InvoiceId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInvoiceCommand {
    pub invoice_id: crate::InvoiceId,
    pub update: super::UpdateInvoice,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddInvoiceItemCommand {
    pub invoice_id: crate::InvoiceId,
    pub item: super::CreateInvoiceItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInvoiceItemCommand {
    pub item_id: Uuid,
    pub item: super::CreateInvoiceItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvoiceItemTarget {
    pub item_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordInvoicePaymentCommand {
    pub invoice_id: crate::InvoiceId,
    pub payment: super::RecordInvoicePayment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CycleCountTarget {
    pub cycle_count_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordCycleCounts {
    pub cycle_count_id: Uuid,
    pub counts: Vec<super::RecordCycleCountLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaveTarget {
    pub wave_id: crate::FulfillmentId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickTarget {
    pub pick_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignPickTask {
    pub pick_id: Uuid,
    pub assigned_to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePickTaskCommand {
    pub wave_id: Option<crate::FulfillmentId>,
    pub order_id: crate::OrderId,
    pub order_item_id: crate::OrderItemId,
    pub warehouse_id: i32,
    pub sku: String,
    pub product_name: Option<String>,
    pub source_location_id: i32,
    pub quantity_requested: rust_decimal::Decimal,
    pub lot_id: Option<Uuid>,
    pub serial_number: Option<String>,
    pub priority: Option<i32>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateOrderPicksCommand {
    pub order_id: crate::OrderId,
    pub warehouse_id: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletePickTaskCommand {
    pub pick_id: Uuid,
    pub quantity_picked: rust_decimal::Decimal,
    pub quantity_short: Option<rust_decimal::Decimal>,
    pub short_reason: Option<String>,
    pub lot_id: Option<Uuid>,
    pub serial_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportPickShortCommand {
    pub pick_id: Uuid,
    pub short_quantity: rust_decimal::Decimal,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePackTaskCommand {
    pub order_id: crate::OrderId,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackTaskTarget {
    pub pack_task_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignPackTaskCommand {
    pub pack_task_id: Uuid,
    pub assigned_to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddCartonCommand {
    pub pack_task_id: Uuid,
    pub package_type: Option<super::PackageType>,
    pub weight_kg: Option<rust_decimal::Decimal>,
    pub length_cm: Option<rust_decimal::Decimal>,
    pub width_cm: Option<rust_decimal::Decimal>,
    pub height_cm: Option<rust_decimal::Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddCartonItemCommand {
    pub carton_id: Uuid,
    pub sku: String,
    pub quantity: rust_decimal::Decimal,
    pub lot_id: Option<Uuid>,
    pub serial_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CartonTarget {
    pub carton_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateShipTaskCommand {
    pub order_id: crate::OrderId,
    pub shipment_id: crate::ShipmentId,
    pub pack_task_id: Uuid,
    pub carrier: Option<String>,
    pub service_level: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipTaskTarget {
    pub ship_task_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignShipTaskCommand {
    pub ship_task_id: Uuid,
    pub assigned_to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintShipLabelCommand {
    pub ship_task_id: Uuid,
    pub label_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompleteShipTaskCommand {
    pub ship_task_id: Uuid,
    pub tracking_number: String,
    pub shipping_cost: Option<rust_decimal::Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferOrderTarget {
    pub transfer_order_id: crate::TransferOrderId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiveTransferLine {
    pub transfer_order_id: crate::TransferOrderId,
    pub item_id: crate::TransferOrderItemId,
    pub quantity: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackorderTarget {
    pub backorder_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackorderAllocationTarget {
    pub allocation_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeBackorder {
    pub backorder_id: Uuid,
    pub changes: super::UpdateBackorder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpireBackorderAllocations {}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InboundShipmentTarget {
    pub shipment_id: crate::InboundShipmentId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiveInboundLine {
    pub shipment_id: crate::InboundShipmentId,
    pub item_id: crate::InboundShipmentItemId,
    pub quantity: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderStockTarget {
    pub order_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CancelPaymentCommand {
    pub payment_id: crate::PaymentId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FailPaymentCommand {
    pub payment_id: crate::PaymentId,
    pub reason: String,
    pub code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LotTarget {
    pub lot_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuarantineLot {
    pub lot_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeLot {
    pub lot_id: Uuid,
    pub changes: super::UpdateLot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdjustLotCommand {
    pub lot_id: Uuid,
    pub quantity_change: rust_decimal::Decimal,
    pub reason: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<Uuid>,
    pub location_id: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumeLotCommand {
    pub lot_id: Uuid,
    pub quantity: rust_decimal::Decimal,
    pub reference_type: String,
    pub reference_id: Uuid,
    pub location_id: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveLotCommand {
    pub lot_id: Uuid,
    pub quantity: rust_decimal::Decimal,
    pub reference_type: String,
    pub reference_id: Uuid,
    pub expires_in_seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LotReservationTarget {
    pub reservation_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferLotCommand {
    pub lot_id: Uuid,
    pub quantity: rust_decimal::Decimal,
    pub from_location_id: i32,
    pub to_location_id: i32,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitLotCommand {
    pub lot_id: Uuid,
    pub quantity: rust_decimal::Decimal,
    pub new_lot_number: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MergeLotsCommand {
    pub source_lot_ids: Vec<Uuid>,
    pub target_lot_number: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddLotCertificateCommand {
    pub lot_id: Uuid,
    pub certificate_type: super::CertificateType,
    pub certificate_number: Option<String>,
    pub document_url: Option<String>,
    pub issued_by: Option<String>,
    pub issued_at: Option<chrono::DateTime<chrono::Utc>>,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeWarehouse {
    pub warehouse_id: i32,
    pub changes: super::UpdateWarehouse,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeLocation {
    pub location_id: i32,
    pub changes: super::UpdateLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateWarehouseZoneCommand {
    pub warehouse_id: i32,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeWarehouseZone {
    pub zone_id: i32,
    pub changes: super::UpdateZone,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateWarehouseBinCommand {
    pub warehouse_id: i32,
    pub code: String,
    pub zone: Option<String>,
    pub aisle: Option<String>,
    pub rack: Option<String>,
    pub shelf: Option<String>,
    pub position: Option<String>,
    pub bin_type: Option<super::BinType>,
    pub capacity: Option<rust_decimal::Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeWarehouseBin {
    pub bin_id: i32,
    pub zone: Option<String>,
    pub aisle: Option<String>,
    pub rack: Option<String>,
    pub shelf: Option<String>,
    pub position: Option<String>,
    pub bin_type: Option<super::BinType>,
    pub is_active: Option<bool>,
    pub capacity: Option<rust_decimal::Decimal>,
    pub clear_capacity: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdjustLocationInventoryCommand {
    pub location_id: i32,
    pub sku: String,
    pub lot_id: Option<Uuid>,
    pub quantity: rust_decimal::Decimal,
    pub reason: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveLocationInventoryCommand {
    pub from_location_id: i32,
    pub to_location_id: i32,
    pub sku: String,
    pub lot_id: Option<Uuid>,
    pub quantity: rust_decimal::Decimal,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdjustBinLevelCommand {
    pub bin_id: i32,
    pub sku: String,
    pub quantity: rust_decimal::Decimal,
    pub reason: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveBetweenBinsCommand {
    pub from_bin_id: i32,
    pub to_bin_id: i32,
    pub sku: String,
    pub quantity: rust_decimal::Decimal,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SellSerial {
    pub serial_id: Uuid,
    pub customer_id: Uuid,
    pub order_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuarantineSerial {
    pub serial_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SerialTarget {
    pub serial_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSerial {
    pub serial_id: Uuid,
    pub changes: super::UpdateSerialNumber,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSerialStatusCommand {
    pub serial_id: Uuid,
    pub new_status: super::SerialStatus,
    pub reference_type: Option<String>,
    pub reference_id: Option<Uuid>,
    pub location_id: Option<i32>,
    pub owner_id: Option<Uuid>,
    pub owner_type: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveSerialCommand {
    pub serial_id: Uuid,
    pub reference_type: String,
    pub reference_id: Uuid,
    pub expires_in_seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SerialReservationTarget {
    pub reservation_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveSerialCommand {
    pub serial_id: Uuid,
    pub to_location_id: i32,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferSerialOwnershipCommand {
    pub serial_id: Uuid,
    pub new_owner_id: Uuid,
    pub new_owner_type: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<Uuid>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipSerialCommand {
    pub serial_id: Uuid,
    pub shipment_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReturnSerialCommand {
    pub serial_id: Uuid,
    pub return_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScrapSerialCommand {
    pub serial_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectionTarget {
    pub inspection_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInspectionCommand {
    pub inspection_id: Uuid,
    pub status: Option<super::InspectionStatus>,
    pub inspector_id: Option<String>,
    pub scheduled_at: Option<chrono::DateTime<chrono::Utc>>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NcrTarget {
    pub ncr_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefectCodeTarget {
    pub defect_code_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloseNonConformance {
    pub ncr_id: Uuid,
    pub disposition: Option<super::Disposition>,
    pub disposition_quantity: Option<rust_decimal::Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceQualityHold {
    pub sku: String,
    pub lot_number: Option<String>,
    pub location_id: Option<i32>,
    pub quantity: rust_decimal::Decimal,
    pub reason: String,
    pub hold_type: super::HoldType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseHoldCommand {
    pub hold_id: Uuid,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetTarget {
    pub asset_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceAssetInService {
    pub asset_id: Uuid,
    pub in_service_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisposeAssetCommand {
    pub asset_id: Uuid,
    pub disposal_date: Option<NaiveDate>,
    pub disposal_proceeds: rust_decimal::Decimal,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteOffAsset {
    pub asset_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostAssetDepreciation {
    pub asset_id: Uuid,
    pub periods: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationTarget {
    pub obligation_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecognizeRevenue {
    pub obligation_id: Uuid,
    pub through: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PurchaseOrderTarget {
    pub purchase_order_id: crate::PurchaseOrderId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiveProcurementOrder {
    pub purchase_order_id: crate::PurchaseOrderId,
    pub receipt: super::ReceivePurchaseOrderItems,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSupplier {
    pub supplier_id: Uuid,
    pub changes: super::UpdateSupplier,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePurchaseOrder {
    pub purchase_order_id: crate::PurchaseOrderId,
    pub changes: super::UpdatePurchaseOrder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcknowledgePurchaseOrder {
    pub purchase_order_id: crate::PurchaseOrderId,
    pub supplier_reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddPurchaseOrderItemCommand {
    pub purchase_order_id: crate::PurchaseOrderId,
    pub item: super::CreatePurchaseOrderItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatePurchaseOrderItemCommand {
    pub item_id: Uuid,
    pub item: super::CreatePurchaseOrderItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PurchaseOrderItemTarget {
    pub item_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeChannel {
    pub id: crate::ChannelId,
    pub changes: super::UpdateChannel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelTarget {
    pub id: crate::ChannelId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetChannelLock {
    pub id: crate::ChannelId,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePriceLevel {
    pub id: crate::PriceLevelId,
    pub changes: super::UpdatePriceLevel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceLevelTarget {
    pub id: crate::PriceLevelId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetPriceLevelEntry {
    pub id: crate::PriceLevelId,
    pub product_id: crate::ProductId,
    pub price: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeletePriceLevelEntry {
    pub id: crate::PriceLevelId,
    pub product_id: crate::ProductId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePriceSchedule {
    pub id: crate::PriceScheduleId,
    pub changes: super::UpdatePriceSchedule,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceScheduleTarget {
    pub id: crate::PriceScheduleId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetPriceScheduleEntry {
    pub id: crate::PriceScheduleId,
    pub product_id: crate::ProductId,
    pub price: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeletePriceScheduleEntry {
    pub id: crate::PriceScheduleId,
    pub product_id: crate::ProductId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeIntegrationMapping {
    pub id: crate::IntegrationMappingId,
    pub changes: super::UpdateIntegrationMapping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntegrationMappingTarget {
    pub id: crate::IntegrationMappingId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BulkIntegrationMapping {
    pub items: Vec<super::CreateIntegrationMapping>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeIntegrationFieldMapping {
    pub id: crate::IntegrationFieldMappingId,
    pub changes: super::UpdateIntegrationFieldMapping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntegrationFieldMappingTarget {
    pub id: crate::IntegrationFieldMappingId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BulkIntegrationFieldMapping {
    pub items: Vec<super::CreateIntegrationFieldMapping>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteFieldMappings {
    pub ids: Vec<crate::IntegrationFieldMappingId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSupplierSku {
    pub id: crate::SupplierSkuId,
    pub changes: super::UpdateSupplierSku,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupplierSkuTarget {
    pub id: crate::SupplierSkuId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BulkSupplierSku {
    pub supplier_id: Uuid,
    pub items: Vec<super::BulkSupplierSkuItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitClassTarget {
    pub id: crate::UnitClassId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitOfMeasureTarget {
    pub id: crate::UnitOfMeasureId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitConversionRuleTarget {
    pub id: crate::UnitConversionRuleId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeCompany {
    pub id: crate::CompanyId,
    pub changes: super::UpdateCompany,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompanyTarget {
    pub id: crate::CompanyId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeProductionBatch {
    pub id: crate::ProductionBatchId,
    pub changes: super::UpdateProductionBatch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionBatchTarget {
    pub id: crate::ProductionBatchId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddBatchWorkOrders {
    pub id: crate::ProductionBatchId,
    pub work_order_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveBatchWorkOrder {
    pub id: crate::ProductionBatchId,
    pub work_order_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeShippingZone {
    pub id: crate::ShippingZoneId,
    pub changes: super::UpdateShippingZone,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GiftCardAmount {
    pub id: crate::GiftCardId,
    pub amount: rust_decimal::Decimal,
    pub reference_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoreCreditAmount {
    pub id: crate::StoreCreditId,
    pub amount: rust_decimal::Decimal,
    pub reference_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GiftCardTarget {
    pub id: crate::GiftCardId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdjustCustomerCredit {
    pub id: crate::StoreCreditId,
    pub changes: super::AdjustStoreCredit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StockSnapshotTarget {
    pub id: crate::StockSnapshotId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopologySnapshotTarget {
    pub id: crate::TopologySnapshotId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchConfigTarget {
    pub id: crate::SearchConfigId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureTopologyMetrics {
    pub channels_total: String,
    pub channels_active: String,
    pub warehouses_total: String,
    pub products_total: String,
    pub open_orders: String,
    pub signals: serde_json::Value,
}

impl CaptureTopologyMetrics {
    /// Counters arrive as decimal strings to retain precision across JSON clients.
    pub fn to_snapshot(&self) -> crate::Result<super::CaptureTopologySnapshot> {
        let parse = |field: &str, value: &str| {
            value.parse::<u64>().map_err(|_| {
                crate::CommerceError::ValidationError(format!("Invalid unsigned count for {field}"))
            })
        };
        Ok(super::CaptureTopologySnapshot {
            channels_total: parse("channels_total", &self.channels_total)?,
            channels_active: parse("channels_active", &self.channels_active)?,
            warehouses_total: parse("warehouses_total", &self.warehouses_total)?,
            products_total: parse("products_total", &self.products_total)?,
            open_orders: parse("open_orders", &self.open_orders)?,
            signals: self.signals.clone(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordSubjectActivity {
    pub subject_type: String,
    pub subject_id: Uuid,
    pub action: String,
    pub summary: String,
}

impl RecordSubjectActivity {
    /// Attribute the activity to the principal authenticated by the host.
    pub fn for_principal(&self, principal: &crate::KernelPrincipal) -> super::RecordActivity {
        use crate::PrincipalKind;
        let actor_kind = match principal.kind {
            PrincipalKind::Agent => super::ActorKind::Agent,
            PrincipalKind::Human => super::ActorKind::User,
            PrincipalKind::System => super::ActorKind::System,
            PrincipalKind::Integration => super::ActorKind::Integration,
        };
        super::RecordActivity {
            subject_type: self.subject_type.clone(),
            subject_id: self.subject_id,
            action: self.action.clone(),
            summary: self.summary.clone(),
            actor_kind,
            actor: Some(principal.id.clone()),
            metadata: serde_json::Value::Null,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSegment {
    pub id: crate::SegmentId,
    pub changes: super::UpdateSegment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSearchConfig {
    pub id: crate::SearchConfigId,
    pub changes: super::UpdateSearchConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyPrepaymentAmount {
    pub id: crate::PrepaymentId,
    pub changes: super::ApplyPrepayment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReversePrepaymentApplication {
    pub id: crate::PrepaymentId,
    pub application_id: crate::PrepaymentApplicationId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrepaymentTarget {
    pub id: crate::PrepaymentId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyVendorCreditAmount {
    pub id: crate::VendorCreditId,
    pub changes: super::ApplyVendorCredit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReverseVendorCreditApplication {
    pub id: crate::VendorCreditId,
    pub application_id: crate::VendorCreditApplicationId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VendorCreditTarget {
    pub id: crate::VendorCreditId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayObligation {
    pub id: crate::PaymentObligationId,
    pub amount: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetObligationStatus {
    pub id: crate::PaymentObligationId,
    pub status: super::PaymentObligationStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkObligationBill {
    pub id: crate::PaymentObligationId,
    pub bill_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetEdiStatus {
    pub id: crate::EdiDocumentId,
    pub status: super::EdiStatus,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VendorReturnTarget {
    pub id: crate::VendorReturnId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessVendorReturn {
    pub id: crate::VendorReturnId,
    pub generate_credit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapIncomingOrderLine {
    pub id: crate::PurgatoryOrderId,
    pub line_id: crate::PurgatoryLineItemId,
    pub changes: super::MapPurgatoryLine,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PurgatoryOrderTarget {
    pub id: crate::PurgatoryOrderId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeFraudRule {
    pub id: crate::FraudRuleId,
    pub changes: super::UpdateFraudRule,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewFlaggedOrder {
    pub order_id: crate::OrderId,
    pub decision: super::FraudDecision,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddSavedProduct {
    pub id: crate::WishlistId,
    pub changes: super::AddWishlistItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveSavedProduct {
    pub id: crate::WishlistId,
    pub product_id: crate::ProductId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarnMemberPoints {
    pub program_id: crate::LoyaltyProgramId,
    pub customer_id: crate::CustomerId,
    pub points: i64,
    pub reference_id: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedeemMemberPoints {
    pub program_id: crate::LoyaltyProgramId,
    pub customer_id: crate::CustomerId,
    pub points: i64,
    pub reference_id: Option<String>,
    pub description: Option<String>,
    pub reward_id: Option<crate::RewardId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubmitProductReview {
    pub order_id: Option<crate::OrderId>,
    pub product_id: crate::ProductId,
    pub customer_id: crate::CustomerId,
    pub rating: u8,
    pub title: Option<String>,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApproveProductReview {
    pub id: crate::ReviewId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RejectProductReview {
    pub id: crate::ReviewId,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlagProductReview {
    pub id: crate::ReviewId,
    pub reason: String,
    pub details: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CartTarget {
    pub cart_id: crate::CartId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeCartItemQuantity {
    pub item_id: Uuid,
    pub quantity: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CartItemTarget {
    pub item_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeCartDetails {
    pub cart_id: crate::CartId,
    pub customer_name: Option<String>,
    pub customer_email: Option<String>,
    pub customer_phone: Option<String>,
    pub shipping_method: Option<String>,
    pub notes: Option<String>,
    pub coupon_code: Option<String>,
}

impl ChangeCartDetails {
    /// Coupon redemption is separately validated against the updated cart.
    pub fn to_update(&self) -> super::UpdateCart {
        super::UpdateCart {
            customer_name: self.customer_name.clone(),
            customer_email: self.customer_email.clone(),
            customer_phone: self.customer_phone.clone(),
            shipping_method: self.shipping_method.clone(),
            notes: self.notes.clone(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetCartBillingAddress {
    pub cart_id: crate::CartId,
    pub address: super::CartAddress,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeCartShipping {
    pub cart_id: crate::CartId,
    pub shipping: super::SetCartShipping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetExplicitCartTax {
    pub cart_id: crate::CartId,
    pub amount: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeCustomerDetails {
    pub id: crate::CustomerId,
    pub changes: super::UpdateCustomer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomerTarget {
    pub id: crate::CustomerId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeProductDetails {
    pub id: crate::ProductId,
    pub changes: super::UpdateProduct,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductTarget {
    pub id: crate::ProductId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeCustomerAddress {
    pub address_id: Uuid,
    pub changes: super::CreateCustomerAddress,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomerAddressTarget {
    pub address_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetDefaultCustomerAddress {
    pub customer_id: crate::CustomerId,
    pub address_id: Uuid,
    pub address_type: super::AddressType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddCatalogVariant {
    pub id: crate::ProductId,
    pub variant: super::CreateProductVariant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateCatalogVariant {
    pub id: Uuid,
    pub variant: super::CreateProductVariant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariantTarget {
    pub id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeShipmentDetails {
    pub id: crate::ShipmentId,
    pub status: Option<super::ShipmentStatus>,
    pub carrier: Option<super::ShippingCarrier>,
    pub expected_version: Option<i32>,
    pub tracking_number: Option<String>,
    pub recipient_name: Option<String>,
    pub recipient_email: Option<String>,
    pub recipient_phone: Option<String>,
    pub shipping_address: Option<String>,
    pub notes: Option<String>,
}

impl ChangeShipmentDetails {
    pub fn to_update(&self) -> super::UpdateShipment {
        super::UpdateShipment {
            status: self.status,
            carrier: self.carrier,
            expected_version: self.expected_version,
            tracking_number: self.tracking_number.clone(),
            recipient_name: self.recipient_name.clone(),
            recipient_email: self.recipient_email.clone(),
            recipient_phone: self.recipient_phone.clone(),
            shipping_address: self.shipping_address.clone(),
            notes: self.notes.clone(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipParcel {
    pub id: crate::ShipmentId,
    pub expected_version: Option<i32>,
    pub tracking_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParcelTarget {
    pub id: crate::ShipmentId,
    pub expected_version: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddParcelItem {
    pub id: crate::ShipmentId,
    pub item: super::CreateShipmentItem,
    pub expected_version: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveParcelItem {
    pub item_id: Uuid,
    pub expected_version: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuotedOrderLine {
    pub sku: String,
    pub name: String,
    pub quantity: i32,
    pub unit_price: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateQuotedOrder {
    pub cart_id: Option<crate::CartId>,
    pub coupon_code: Option<String>,
    pub discount_amount: Option<rust_decimal::Decimal>,
    pub customer_id: crate::CustomerId,
    pub currency: crate::CurrencyCode,
    pub notes: Option<String>,
    pub items: Vec<QuotedOrderLine>,
}

impl CreateQuotedOrder {
    pub fn order_input(&self) -> crate::Result<super::CreateOrder> {
        if self.coupon_code.is_some() != self.discount_amount.is_some()
            || (self.coupon_code.is_some() && self.cart_id.is_none())
        {
            return Err(crate::CommerceError::ValidationError(
                "Coupon pricing requires a cart, coupon code and exact discount".into(),
            ));
        }
        let order = super::CreateOrder {
            customer_id: self.customer_id,
            currency: Some(self.currency),
            notes: self.notes.clone(),
            discount_amount: self.discount_amount,
            items: self
                .items
                .iter()
                .map(|line| super::CreateOrderItem {
                    sku: line.sku.clone(),
                    name: line.name.clone(),
                    quantity: line.quantity,
                    unit_price: line.unit_price,
                    product_id: crate::ProductId::new(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        crate::Validate::validate(&order)?;
        Ok(order)
    }

    /// A second idempotency key for a cart may recover only the same quoted purchase.
    pub fn confirm_order(&self, order: super::Order) -> crate::Result<super::Order> {
        let mut quoted: Vec<_> =
            self.items.iter().map(|i| (&i.sku, &i.name, i.quantity, i.unit_price)).collect();
        let mut stored: Vec<_> =
            order.items.iter().map(|i| (&i.sku, &i.name, i.quantity, i.unit_price)).collect();
        quoted.sort_unstable();
        stored.sort_unstable();
        if order.customer_id != self.customer_id
            || order.currency != self.currency
            || order.notes != self.notes
            || order.discount_amount != self.discount_amount.unwrap_or_default()
            || quoted != stored
        {
            return Err(crate::CommerceError::Conflict(
                "The cart is already bound to a different order".into(),
            ));
        }
        Ok(order)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct X402IntentTarget {
    pub intent_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateA2ACreditTermsCommand {
    pub creditor_agent_id: String,
    pub debtor_agent_id: String,
    pub credit_limit: rust_decimal::Decimal,
    pub currency: Option<String>,
    pub payment_terms: Option<super::A2ACreditPaymentTerms>,
    pub min_trust_tier: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct A2ACreditMovementCommand {
    pub terms_id: Uuid,
    pub amount: rust_decimal::Decimal,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A2ACreditTermsMovementResult {
    pub terms: super::A2ACreditTerms,
    pub entry: super::A2ACreditEntry,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeAgentCard {
    pub agent_id: Uuid,
    pub changes: super::UpdateAgentCard,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuspendAgentCard {
    pub agent_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentCardTarget {
    pub agent_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateA2APurchaseStatusCommand {
    pub purchase_id: Uuid,
    pub status: super::PurchaseStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmA2ADeliveryCommand {
    pub purchase_id: Uuid,
    pub signature: String,
    pub rating: Option<u8>,
    pub feedback: Option<String>,
}
