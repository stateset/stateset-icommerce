//! Inventory API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Inventory API
// ============================================================================

#[napi(object)]
pub struct CreateInventoryItemInput {
    pub sku: String,
    pub name: String,
    pub description: Option<String>,
    pub unit_of_measure: Option<String>,
    pub initial_quantity: Option<Either<String, f64>>,
    pub location_id: Option<i32>,
    pub reorder_point: Option<Either<String, f64>>,
    pub safety_stock: Option<Either<String, f64>>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct InventoryItemOutput {
    pub id: i64,
    pub sku: String,
    pub name: String,
    pub description: Option<String>,
    pub unit_of_measure: String,
    pub is_active: bool,
}

impl From<stateset_core::InventoryItem> for InventoryItemOutput {
    fn from(i: stateset_core::InventoryItem) -> Self {
        Self {
            id: i.id,
            sku: i.sku,
            name: i.name,
            description: i.description,
            unit_of_measure: i.unit_of_measure,
            is_active: i.is_active,
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct StockLevelOutput {
    pub sku: String,
    pub name: String,
    pub total_on_hand: String,
    pub total_allocated: String,
    pub total_available: String,
}

impl TryFrom<stateset_core::StockLevel> for StockLevelOutput {
    type Error = Error;

    fn try_from(s: stateset_core::StockLevel) -> Result<Self> {
        Ok(Self {
            sku: s.sku,
            name: s.name,
            total_on_hand: s.total_on_hand.to_string(),
            total_allocated: s.total_allocated.to_string(),
            total_available: s.total_available.to_string(),
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ReservationOutput {
    pub id: String,
    pub item_id: i64,
    pub quantity: String,
    #[napi(ts_type = "ReservationStatus")]
    pub status: String,
}

impl TryFrom<stateset_core::InventoryReservation> for ReservationOutput {
    type Error = Error;

    fn try_from(r: stateset_core::InventoryReservation) -> Result<Self> {
        Ok(Self {
            id: r.id.to_string(),
            item_id: r.item_id,
            quantity: r.quantity.to_string(),
            status: format!("{}", r.status),
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct InventoryTransactionOutput {
    pub id: i64,
    pub item_id: i64,
    pub location_id: i32,
    pub transaction_type: String,
    /// Exact base-10 quantity delta.
    pub quantity: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub reason: Option<String>,
    pub created_by: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::InventoryTransaction> for InventoryTransactionOutput {
    fn from(t: stateset_core::InventoryTransaction) -> Self {
        Self {
            id: t.id,
            item_id: t.item_id,
            location_id: t.location_id,
            transaction_type: format!("{}", t.transaction_type),
            quantity: t.quantity.to_string(),
            reference_type: t.reference_type,
            reference_id: t.reference_id,
            reason: t.reason,
            created_by: t.created_by,
            created_at: t.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct InventoryFilterInput {
    pub sku: Option<String>,
    pub location_id: Option<i32>,
    pub below_reorder_point: Option<bool>,
    pub is_active: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi]
pub struct Inventory {
    pub(crate) commerce: Handle,
}

#[napi]
impl Inventory {
    #[napi]
    pub async fn create_item(
        &self,
        input: CreateInventoryItemInput,
    ) -> Result<InventoryItemOutput> {
        let commerce = self.commerce.get()?;

        let item = commerce
            .inventory()
            .create_item(stateset_core::CreateInventoryItem {
                sku: input.sku,
                name: input.name,
                description: input.description,
                unit_of_measure: input.unit_of_measure,
                initial_quantity: optional_decimal_from_either(
                    input.initial_quantity,
                    "inventory initial quantity",
                )?,
                location_id: input.location_id,
                reorder_point: optional_decimal_from_either(
                    input.reorder_point,
                    "inventory reorder point",
                )?,
                safety_stock: optional_decimal_from_either(
                    input.safety_stock,
                    "inventory safety stock",
                )?,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create inventory item", e))?;

        Ok(item.into())
    }

    #[napi]
    pub async fn get_stock(&self, sku: String) -> Result<Option<StockLevelOutput>> {
        let commerce = self.commerce.get()?;
        let stock = commerce
            .inventory()
            .get_stock(&sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get stock", e))?;

        convert_optional_output(stock)
    }

    #[napi]
    pub async fn adjust(
        &self,
        sku: String,
        quantity: Either<String, f64>,
        reason: String,
    ) -> Result<()> {
        let commerce = self.commerce.get()?;
        let qty = decimal_from_either(quantity, "inventory adjustment quantity")?;

        commerce
            .inventory()
            .adjust(&sku, qty, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to adjust inventory", e))?;

        Ok(())
    }

    #[napi]
    pub async fn reserve(
        &self,
        sku: String,
        quantity: Either<String, f64>,
        reference_type: String,
        reference_id: String,
        expires_in_seconds: Option<i64>,
    ) -> Result<ReservationOutput> {
        let commerce = self.commerce.get()?;
        let qty = decimal_from_either(quantity, "inventory reservation quantity")?;

        let reservation = commerce
            .inventory()
            .reserve(&sku, qty, &reference_type, &reference_id, expires_in_seconds)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to reserve inventory", e))?;

        convert_output(reservation)
    }

    #[napi]
    pub async fn confirm_reservation(&self, reservation_id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid =
            reservation_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        commerce
            .inventory()
            .confirm_reservation(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to confirm reservation", e))?;

        Ok(())
    }

    /// Atomically consume confirmed holds after full shipment. Safe to retry;
    /// shipping status alone does not post the physical stock transaction.
    #[napi]
    pub async fn fulfill_order_stock(&self, order_id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let id = order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        commerce
            .inventory()
            .fulfill_order_stock(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to post order stock", e))
    }

    #[napi]
    pub async fn release_reservation(&self, reservation_id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid =
            reservation_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        commerce
            .inventory()
            .release_reservation(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release reservation", e))?;

        Ok(())
    }

    #[napi]
    pub async fn get_item(&self, id: i64) -> Result<Option<InventoryItemOutput>> {
        let commerce = self.commerce.get()?;
        let item = commerce
            .inventory()
            .get_item(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get inventory item", e))?;
        Ok(item.map(Into::into))
    }

    #[napi]
    pub async fn get_item_by_sku(&self, sku: String) -> Result<Option<InventoryItemOutput>> {
        let commerce = self.commerce.get()?;
        let item = commerce
            .inventory()
            .get_item_by_sku(&sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get inventory item by SKU", e))?;
        Ok(item.map(Into::into))
    }

    #[napi]
    pub async fn list(
        &self,
        filter: Option<InventoryFilterInput>,
    ) -> Result<Vec<InventoryItemOutput>> {
        let commerce = self.commerce.get()?;
        let f = filter.unwrap_or_default();
        let items = commerce
            .inventory()
            .list(stateset_core::InventoryFilter {
                sku: f.sku,
                location_id: f.location_id,
                below_reorder_point: f.below_reorder_point,
                is_active: f.is_active,
                limit: f.limit,
                offset: f.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list inventory items", e))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn adjust_at_location(
        &self,
        sku: String,
        location_id: i32,
        quantity: String,
        reason: String,
    ) -> Result<InventoryTransactionOutput> {
        let commerce = self.commerce.get()?;
        let qty = parse_decimal_str(&quantity, "inventory adjustment quantity")?;
        let tx = commerce
            .inventory()
            .adjust_at_location(&sku, location_id, qty, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to adjust inventory at location", e))?;
        Ok(tx.into())
    }

    #[napi]
    pub async fn get_reservation(
        &self,
        reservation_id: String,
    ) -> Result<Option<ReservationOutput>> {
        let commerce = self.commerce.get()?;
        let uuid =
            reservation_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let reservation = commerce
            .inventory()
            .get_reservation(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get reservation", e))?;
        convert_optional_output(reservation)
    }

    #[napi]
    pub async fn list_reservations_by_reference(
        &self,
        reference_type: String,
        reference_id: String,
    ) -> Result<Vec<ReservationOutput>> {
        let commerce = self.commerce.get()?;
        let reservations = commerce
            .inventory()
            .list_reservations_by_reference(&reference_type, &reference_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list reservations by reference", e))?;
        convert_outputs(reservations)
    }

    #[napi]
    pub async fn expire_reservations(
        &self,
        now: Option<String>,
        limit: Option<u32>,
    ) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let cutoff = parse_optional_datetime(now, "expire reservations timestamp")?
            .unwrap_or_else(chrono::Utc::now);
        let expired = commerce
            .inventory()
            .expire_reservations(cutoff, limit.unwrap_or(100))
            .map_err(|e| wrap(ErrCode::Internal, "Failed to expire reservations", e))?;
        Ok(u32::try_from(expired).unwrap_or(u32::MAX))
    }

    #[napi]
    pub async fn get_reorder_needed(&self) -> Result<Vec<StockLevelOutput>> {
        let commerce = self.commerce.get()?;
        let stocks = commerce
            .inventory()
            .get_reorder_needed()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get items needing reorder", e))?;
        convert_outputs(stocks)
    }

    #[napi]
    pub async fn get_transactions(
        &self,
        item_id: i64,
        limit: Option<u32>,
    ) -> Result<Vec<InventoryTransactionOutput>> {
        let commerce = self.commerce.get()?;
        let txs = commerce
            .inventory()
            .get_transactions(item_id, limit.unwrap_or(100))
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get inventory transactions", e))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn has_stock(&self, sku: String, quantity: String) -> Result<bool> {
        let commerce = self.commerce.get()?;
        let qty = parse_decimal_str(&quantity, "stock check quantity")?;
        commerce
            .inventory()
            .has_stock(&sku, qty)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to check stock availability", e))
    }
}
