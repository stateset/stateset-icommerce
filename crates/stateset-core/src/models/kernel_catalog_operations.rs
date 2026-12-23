//! Typed arguments for governed catalog and operational settings.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApproveWarrantyClaim {
    pub claim_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DenyWarrantyClaim {
    pub claim_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompleteWarrantyClaim {
    pub claim_id: Uuid,
    pub resolution: super::ClaimResolution,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WarrantyTarget {
    pub warranty_id: crate::WarrantyId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateWarrantyRecord {
    pub warranty_id: crate::WarrantyId,
    pub status: Option<super::WarrantyStatus>,
    pub serial_number: Option<String>,
    pub end_date: Option<chrono::DateTime<chrono::Utc>>,
    pub coverage_description: Option<String>,
    pub terms: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferWarranty {
    pub warranty_id: crate::WarrantyId,
    pub new_customer_id: crate::CustomerId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateWarrantyClaimRecord {
    pub claim_id: Uuid,
    pub status: Option<super::ClaimStatus>,
    pub resolution: Option<super::ClaimResolution>,
    pub repair_cost: Option<rust_decimal::Decimal>,
    pub replacement_product_id: Option<crate::ProductId>,
    pub refund_amount: Option<rust_decimal::Decimal>,
    pub denial_reason: Option<String>,
    pub internal_notes: Option<String>,
    pub customer_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CancelWarrantyClaim {
    pub claim_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdjustCustomerCreditLimit {
    pub customer_id: crate::CustomerId,
    pub new_limit: rust_decimal::Decimal,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuspendCustomerCredit {
    pub customer_id: crate::CustomerId,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReactivateCustomerCredit {
    pub customer_id: crate::CustomerId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateCustomerCreditAccount {
    pub credit_account_id: crate::CreditId,
    pub credit_limit: Option<rust_decimal::Decimal>,
    pub status: Option<super::CreditAccountStatus>,
    pub payment_terms: Option<String>,
    pub risk_rating: Option<super::RiskRating>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveCustomerCredit {
    pub customer_id: crate::CustomerId,
    pub order_id: crate::OrderId,
    pub amount: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseCustomerCreditReservation {
    pub customer_id: crate::CustomerId,
    pub order_id: crate::OrderId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChargeCustomerCredit {
    pub customer_id: crate::CustomerId,
    pub order_id: crate::OrderId,
    pub amount: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyCustomerCreditPayment {
    pub customer_id: crate::CustomerId,
    pub amount: rust_decimal::Decimal,
    pub reference_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewCustomerCreditApplication {
    pub application_id: Uuid,
    pub approved_limit: Option<rust_decimal::Decimal>,
    pub status: super::CreditApplicationStatus,
    pub decision_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreditApplicationTarget {
    pub application_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateAverageItemCost {
    pub sku: String,
    pub quantity: rust_decimal::Decimal,
    pub unit_cost: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostAdjustmentTarget {
    pub adjustment_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalculateCostRollup {
    pub sku: String,
    pub bom_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishExchangeRates {
    pub rates: Vec<super::SetExchangeRate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveExchangeRate {
    pub rate_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeStoreCurrency {
    pub base_currency: Option<super::Currency>,
    pub enabled_currencies: Option<Vec<super::Currency>>,
    pub auto_convert: Option<bool>,
    pub rounding_mode: Option<super::RoundingMode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeBaseCurrency {
    pub currency: super::Currency,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnableStoreCurrencies {
    pub currencies: Vec<super::Currency>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterTaxRate {
    pub jurisdiction_id: Uuid,
    pub tax_type: super::TaxType,
    pub product_category: Option<super::ProductTaxCategory>,
    pub rate: rust_decimal::Decimal,
    pub name: String,
    pub is_compound: Option<bool>,
    pub effective_from: Option<chrono::NaiveDate>,
    pub effective_to: Option<chrono::NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueCustomerTaxExemption {
    pub customer_id: Uuid,
    pub exemption_type: super::ExemptionType,
    pub certificate_number: Option<String>,
    pub issuing_authority: Option<String>,
    pub expires_at: Option<chrono::NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeStoreTax {
    pub enabled: Option<bool>,
    pub calculation_method: Option<super::TaxCalculationMethod>,
    pub compound_method: Option<super::TaxCompoundMethod>,
    pub tax_shipping: Option<bool>,
    pub tax_handling: Option<bool>,
    pub default_product_category: Option<super::ProductTaxCategory>,
    pub rounding_mode: Option<String>,
    pub decimal_places: Option<i32>,
    pub tax_provider: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnableStoreTax {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeCustomObjectType {
    pub id: Uuid,
    pub changes: super::UpdateCustomObjectType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomObjectTypeTarget {
    pub id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeCustomObject {
    pub id: Uuid,
    pub changes: super::UpdateCustomObject,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomObjectTarget {
    pub id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintStationTarget {
    pub station_id: crate::PrintStationId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueuePrintJob {
    pub station_id: crate::PrintStationId,
    pub job: super::EnqueuePrintJob,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmPrintJob {
    pub job_id: crate::PrintJobId,
    pub success: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddBomLine {
    pub bom_id: Uuid,
    pub component: super::CreateBomComponent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateBomRevision {
    pub bom_id: Uuid,
    pub name: Option<String>,
    pub description: Option<String>,
    pub revision: Option<String>,
    pub status: Option<super::BomStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateBomLine {
    pub component_id: Uuid,
    pub component: super::CreateBomComponent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BomComponentTarget {
    pub component_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivateBomRevision {
    pub bom_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteManufacturingOrder {
    pub id: Uuid,
    pub stock: super::WorkOrderStock,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManufacturingOrderTarget {
    pub id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompleteManufacturingOrder {
    pub id: Uuid,
    pub quantity: rust_decimal::Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddManufacturingTask {
    pub work_order_id: Uuid,
    pub task: super::CreateWorkOrderTask,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateManufacturingTask {
    pub task_id: Uuid,
    pub changes: super::UpdateWorkOrderTask,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManufacturingTaskTarget {
    pub task_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompleteManufacturingTask {
    pub task_id: Uuid,
    pub actual_hours: Option<rust_decimal::Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddManufacturingMaterial {
    pub work_order_id: Uuid,
    pub material: super::AddWorkOrderMaterial,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePromotionDetails {
    pub promotion_id: crate::PromotionId,
    pub changes: super::UpdatePromotion,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GovernedPromotionTarget {
    pub promotion_id: crate::PromotionId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddPromotionCondition {
    pub promotion_id: crate::PromotionId,
    pub condition: super::CreatePromotionCondition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordPromotionUsage {
    pub promotion_id: crate::PromotionId,
    pub coupon_id: Option<Uuid>,
    pub customer_id: Option<crate::CustomerId>,
    pub order_id: Option<crate::OrderId>,
    pub cart_id: Option<crate::CartId>,
    pub discount_amount: rust_decimal::Decimal,
    pub currency: crate::CurrencyCode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConvertPricedWishlist {
    pub wishlist_id: crate::WishlistId,
    pub clear_wishlist: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnpricedWishlistLine {
    pub product_id: crate::ProductId,
    pub variant_id: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConvertedWishlist {
    pub cart_id: crate::CartId,
    pub items_added: usize,
    pub items_unavailable: Vec<UnpricedWishlistLine>,
    pub removed_from_wishlist: Vec<crate::ProductId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloseAccountingMonth {
    pub period_id: Uuid,
    pub dry_run: bool,
    pub skip_depreciation: bool,
    pub skip_revenue_recognition: bool,
    pub skip_fx_revaluation: bool,
    pub skip_period_close: bool,
    pub fail_on_warnings: bool,
}
