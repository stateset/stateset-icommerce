//! Inventory, lot, serial-number, and stock-snapshot repositories.

use super::*;
use crate::CommerceError;

/// Inventory repository trait.
#[auto_impl::auto_impl(&, Box, Arc)]
pub trait InventoryRepository: Send + Sync {
    /// Create a new inventory item
    fn create_item(&self, input: CreateInventoryItem) -> Result<InventoryItem>;

    /// Get inventory item by ID
    fn get_item(&self, id: i64) -> Result<Option<InventoryItem>>;

    /// Get inventory item by SKU
    fn get_item_by_sku(&self, sku: &str) -> Result<Option<InventoryItem>>;

    /// Get stock level for SKU (aggregated across locations)
    fn get_stock(&self, sku: &str) -> Result<Option<StockLevel>>;

    /// Get balance at specific location
    fn get_balance(&self, item_id: i64, location_id: i32) -> Result<Option<InventoryBalance>>;

    /// Adjust inventory quantity
    fn adjust(&self, input: AdjustInventory) -> Result<InventoryTransaction>;

    /// Reserve inventory
    fn reserve(&self, input: ReserveInventory) -> Result<InventoryReservation>;

    /// Get a reservation by ID
    fn get_reservation(&self, reservation_id: Uuid) -> Result<Option<InventoryReservation>>;

    /// Release reservation
    fn release_reservation(&self, reservation_id: Uuid) -> Result<()>;

    /// Confirm reservation (convert to allocation)
    fn confirm_reservation(&self, reservation_id: Uuid) -> Result<()>;

    /// Consume confirmed order holds after the order is fully shipped or delivered.
    /// All stock postings commit atomically; already fulfilled holds are ignored.
    fn fulfill_order_stock(&self, _order_id: Uuid) -> Result<()> {
        Err(CommerceError::ValidationError(
            "Order stock fulfillment is not supported by this backend".into(),
        ))
    }

    /// List reservations by reference (e.g., order id)
    fn list_reservations_by_reference(
        &self,
        reference_type: &str,
        reference_id: &str,
    ) -> Result<Vec<InventoryReservation>>;

    /// Sweep up to `limit` open reservations whose `expires_at` is before
    /// `now`: flip each to `expired` and hand its units back to the balance
    /// (`quantity_allocated` down, `quantity_available` up), all in one
    /// transaction per call. Returns how many were expired; call again while
    /// the result equals `limit` to drain a large backlog.
    ///
    /// `reserve`, `release_reservation` and `confirm_reservation` also expire
    /// stale reservations lazily on the `(item, location)` they touch, so this
    /// sweeper only has to catch balances nobody is touching — without it
    /// `quantity_allocated` on an idle SKU would keep counting holds that
    /// timed out long ago. Idempotent; schedule it (e.g. via
    /// `stateset_jobs::ReservationSweepJob`).
    fn expire_reservations(&self, now: chrono::DateTime<chrono::Utc>, limit: u32) -> Result<u64>;

    /// List inventory items with filter
    fn list(&self, filter: InventoryFilter) -> Result<Vec<InventoryItem>>;

    /// Count inventory items matching `filter`, ignoring `limit` and `offset`.
    ///
    /// Applies exactly the filter set that [`list`](Self::list) applies, so a
    /// filtered count always agrees with the filtered pages. The default body
    /// loads every matching row; backends override it with a SQL `COUNT(*)`.
    fn count(&self, filter: InventoryFilter) -> Result<u64> {
        let filter = InventoryFilter { limit: None, offset: None, ..filter };
        Ok(self.list(filter)?.len() as u64)
    }

    /// Get items whose available quantity is below their reorder threshold
    /// (`reorder_point + safety_stock`) at any location. Balances without a
    /// `reorder_point` never need reordering; each SKU appears once.
    fn get_reorder_needed(&self) -> Result<Vec<StockLevel>>;

    /// Record transaction
    fn record_transaction(&self, transaction: InventoryTransaction)
    -> Result<InventoryTransaction>;

    /// Get transaction history
    fn get_transactions(&self, item_id: i64, limit: u32) -> Result<Vec<InventoryTransaction>>;

    // === Batch Operations ===

    /// Create multiple inventory items - partial success allowed
    fn create_item_batch(
        &self,
        inputs: Vec<CreateInventoryItem>,
    ) -> Result<BatchResult<InventoryItem>>;

    /// Create multiple inventory items - atomic (all-or-nothing)
    fn create_item_batch_atomic(
        &self,
        inputs: Vec<CreateInventoryItem>,
    ) -> Result<Vec<InventoryItem>>;

    /// Adjust multiple inventory quantities - partial success allowed
    fn adjust_batch(
        &self,
        adjustments: Vec<AdjustInventory>,
    ) -> Result<BatchResult<InventoryTransaction>>;

    /// Adjust multiple inventory quantities - atomic (all-or-nothing)
    fn adjust_batch_atomic(
        &self,
        adjustments: Vec<AdjustInventory>,
    ) -> Result<Vec<InventoryTransaction>>;

    /// Get multiple inventory items by ID
    fn get_item_batch(&self, ids: Vec<i64>) -> Result<Vec<InventoryItem>>;

    /// Get stock levels for multiple SKUs
    fn get_stock_batch(&self, skus: Vec<String>) -> Result<Vec<StockLevel>>;
}

// ============================================================================
// Lot Repository
// ============================================================================

/// Lot/Batch tracking repository trait
#[auto_impl::auto_impl(&, Box, Arc)]
pub trait LotRepository: Send + Sync {
    /// Create a new lot
    fn create(&self, input: CreateLot) -> Result<Lot>;

    /// Get lot by ID
    fn get(&self, id: Uuid) -> Result<Option<Lot>>;

    /// Get lot by lot number
    fn get_by_number(&self, lot_number: &str) -> Result<Option<Lot>>;

    /// Update a lot
    fn update(&self, id: Uuid, input: UpdateLot) -> Result<Lot>;

    /// List lots with filter
    fn list(&self, filter: LotFilter) -> Result<Vec<Lot>>;

    /// Delete a lot (only if no transactions)
    fn delete(&self, id: Uuid) -> Result<()>;

    /// Adjust lot quantity
    fn adjust(&self, input: AdjustLot) -> Result<LotTransaction>;

    /// Consume from a lot
    fn consume(&self, input: ConsumeLot) -> Result<LotTransaction>;

    /// Reserve quantity from a lot
    fn reserve(&self, input: ReserveLot) -> Result<Uuid>;

    /// Release a reservation
    fn release_reservation(&self, reservation_id: Uuid) -> Result<()>;

    /// Confirm a reservation (convert to consumption)
    fn confirm_reservation(&self, reservation_id: Uuid) -> Result<LotTransaction>;

    /// Transfer lot between locations
    fn transfer(&self, input: TransferLot) -> Result<LotTransaction>;

    /// Split `quantity` unreserved units off an `Active` lot into a new one.
    ///
    /// The placement rows move with the units, so both lots stay in step with
    /// `inventory_balances` (nothing enters or leaves the location, it is
    /// merely re-attributed) and the child is consumable like any other lot.
    /// A `split` edge is recorded in the genealogy, so the child traces back
    /// to the parent's receipt — see [`Self::get_lot_parents`].
    fn split(&self, input: SplitLot) -> Result<Lot>;

    /// Merge two or more unreserved, unquarantined `Active` lots of the same
    /// SKU into one; the sources become `Consumed`.
    ///
    /// The sources' placements move onto the target, so the lot/inventory
    /// invariant survives the merge and the merged lot is consumable.
    ///
    /// Provenance: the merged row keeps only the `supplier_lot` / `supplier_id`
    /// / `work_order_id` / `purchase_order_id` that *every* source agrees on —
    /// inheriting the first source's would fabricate an attribution for the
    /// rest. One `merge` genealogy edge per source records the full picture,
    /// and [`Self::trace`] walks it back to every original receipt.
    fn merge(&self, input: MergeLots) -> Result<Lot>;

    /// Quarantine a lot
    fn quarantine(&self, id: Uuid, reason: &str) -> Result<Lot>;

    /// Release from quarantine
    fn release_quarantine(&self, id: Uuid) -> Result<Lot>;

    /// Get lot transactions
    fn get_transactions(&self, lot_id: Uuid, limit: u32) -> Result<Vec<LotTransaction>>;

    /// Get lot quantity at a location (None if no location record exists)
    fn get_quantity_at_location(
        &self,
        lot_id: Uuid,
        location_id: i32,
    ) -> Result<Option<rust_decimal::Decimal>>;

    /// Get all locations for a lot
    fn get_lot_locations(&self, lot_id: Uuid) -> Result<Vec<LotLocation>>;

    // Genealogy operations
    /// The lots this lot was derived from: the parent of a `split`, or every
    /// source of a `merge`. Empty for a lot created by a receipt.
    ///
    /// A merged lot has many parents and a single `lots` row cannot carry
    /// their provenance, so the linkage is stored separately; `trace` walks it
    /// transitively to reach the original receipts.
    fn get_lot_parents(&self, lot_id: Uuid) -> Result<Vec<LotGenealogyLink>>;

    /// The lots derived from this lot: split children, and the merge target it
    /// was consumed into.
    fn get_lot_children(&self, lot_id: Uuid) -> Result<Vec<LotGenealogyLink>>;

    // Certificate operations
    /// Add certificate to lot
    fn add_certificate(&self, input: AddLotCertificate) -> Result<LotCertificate>;

    /// Get certificates for lot
    fn get_certificates(&self, lot_id: Uuid) -> Result<Vec<LotCertificate>>;

    /// Delete certificate
    fn delete_certificate(&self, certificate_id: Uuid) -> Result<()>;

    // Queries
    /// Get expiring lots
    fn get_expiring_lots(&self, days: i32) -> Result<Vec<Lot>>;

    /// Get expired lots
    fn get_expired_lots(&self) -> Result<Vec<Lot>>;

    /// Sweep `Active` lots whose `expiration_date` is before `now` into
    /// `Expired`, returning how many were flipped. Idempotent; each call is a
    /// single status-conditional UPDATE. Consumption paths refuse expired lots
    /// regardless of whether this sweeper has run.
    fn expire_lots(&self, now: chrono::DateTime<chrono::Utc>) -> Result<u64>;

    /// Sweep lot reservations that expired before `now` without being
    /// confirmed or released: close each one and hand its units back to the
    /// lot (and to the linked inventory balance). Returns the number of
    /// reservations released. Idempotent; `reserve` and `confirm_reservation`
    /// also expire stale reservations lazily on the lot they touch, so the
    /// sweeper only has to catch lots nobody is looking at.
    fn release_expired_reservations(&self, now: chrono::DateTime<chrono::Utc>) -> Result<u64>;

    /// Get lots with available quantity for SKU
    fn get_available_lots_for_sku(&self, sku: &str) -> Result<Vec<Lot>>;

    /// Trace a lot upstream and downstream.
    ///
    /// Upstream is the lot's own receipt documents *plus* every ancestor
    /// reached transitively through the genealogy graph and that ancestor's
    /// receipt documents, so a merged or repeatedly-split lot resolves to all
    /// of its origins. Downstream is the lot's consumption and shipment
    /// transactions.
    fn trace(&self, lot_id: Uuid) -> Result<TraceabilityResult>;

    /// Count lots
    fn count(&self, filter: LotFilter) -> Result<u64>;

    // Batch operations
    /// Create multiple lots
    fn create_batch(&self, inputs: Vec<CreateLot>) -> Result<BatchResult<Lot>>;

    /// Get multiple lots by ID
    fn get_batch(&self, ids: Vec<Uuid>) -> Result<Vec<Lot>>;
}

// ============================================================================
// Serial Number Repository
// ============================================================================

/// Serial number management repository trait
#[auto_impl::auto_impl(&, Box, Arc)]
pub trait SerialRepository: Send + Sync {
    /// Create a serial number
    fn create(&self, input: CreateSerialNumber) -> Result<SerialNumber>;

    /// Create multiple serial numbers in bulk
    fn create_bulk(&self, input: CreateSerialNumbersBulk) -> Result<Vec<SerialNumber>>;

    /// Get serial by ID
    fn get(&self, id: Uuid) -> Result<Option<SerialNumber>>;

    /// Get serial by serial number string
    fn get_by_serial(&self, serial: &str) -> Result<Option<SerialNumber>>;

    /// Update a serial number
    fn update(&self, id: Uuid, input: UpdateSerialNumber) -> Result<SerialNumber>;

    /// List serials with filter
    fn list(&self, filter: SerialFilter) -> Result<Vec<SerialNumber>>;

    /// Delete a serial (only if never used)
    fn delete(&self, id: Uuid) -> Result<()>;

    /// Change serial status with history tracking
    fn change_status(&self, input: ChangeSerialStatus) -> Result<SerialNumber>;

    /// Reserve a serial
    fn reserve(&self, input: ReserveSerialNumber) -> Result<SerialReservation>;

    /// Release a reservation, returning the serial to `Available`.
    ///
    /// Allowed while the reservation still holds the unit — i.e. the serial is
    /// `Reserved` — **including after `confirm_reservation`**: confirmation is
    /// a commitment on the row, not a movement of the unit, so an order
    /// cancelled after confirmation but before `mark_shipped` / `mark_sold`
    /// can still hand the serial back. Once the unit has shipped or sold the
    /// reservation is consumed and release is refused with `Conflict`.
    fn release_reservation(&self, reservation_id: Uuid) -> Result<()>;

    /// Confirm reservation
    fn confirm_reservation(&self, reservation_id: Uuid) -> Result<()>;

    /// Get a reservation by id
    fn get_reservation(&self, reservation_id: Uuid) -> Result<Option<SerialReservation>>;

    /// Sweep reservations that expired before `now` without being confirmed,
    /// released or consumed: close each one and return its serial to
    /// `Available`. Returns the number of serials returned to stock.
    fn release_expired_reservations(&self, now: chrono::DateTime<chrono::Utc>) -> Result<u64>;

    /// Move serial to new location
    fn move_serial(&self, input: MoveSerial) -> Result<SerialNumber>;

    /// Transfer ownership
    fn transfer_ownership(&self, input: TransferSerialOwnership) -> Result<SerialNumber>;

    /// Mark as sold
    fn mark_sold(
        &self,
        id: Uuid,
        customer_id: Uuid,
        order_id: Option<Uuid>,
    ) -> Result<SerialNumber>;

    /// Mark as shipped
    fn mark_shipped(&self, id: Uuid, shipment_id: Uuid) -> Result<SerialNumber>;

    /// Mark as returned
    fn mark_returned(&self, id: Uuid, return_id: Uuid) -> Result<SerialNumber>;

    /// Activate serial (e.g., for warranty)
    fn activate(&self, id: Uuid) -> Result<SerialNumber>;

    /// Quarantine serial
    fn quarantine(&self, id: Uuid, reason: &str) -> Result<SerialNumber>;

    /// Release from quarantine
    fn release_quarantine(&self, id: Uuid) -> Result<SerialNumber>;

    /// Quarantine every `Available`/`Reserved` serial in a lot (open
    /// reservations are closed). Serials in other statuses are left alone.
    /// Returns the number of serials quarantined.
    fn quarantine_for_lot(&self, lot_id: Uuid, reason: &str) -> Result<u64>;

    /// Return every `Quarantined` serial in a lot to `Available`. Returns the
    /// number of serials released.
    fn release_quarantine_for_lot(&self, lot_id: Uuid) -> Result<u64>;

    /// Scrap serial
    fn scrap(&self, id: Uuid, reason: &str) -> Result<SerialNumber>;

    // History operations
    /// Get serial history
    fn get_history(
        &self,
        serial_id: Uuid,
        filter: SerialHistoryFilter,
    ) -> Result<Vec<SerialHistory>>;

    /// Get full serial lookup with related data
    fn lookup(&self, serial: &str) -> Result<Option<SerialLookupResult>>;

    /// Validate serial number
    fn validate(&self, serial: &str) -> Result<SerialValidation>;

    // Queries
    /// Get available serials for SKU
    fn get_available_for_sku(&self, sku: &str, limit: u32) -> Result<Vec<SerialNumber>>;

    /// Get serials for lot
    fn get_for_lot(&self, lot_id: Uuid) -> Result<Vec<SerialNumber>>;

    /// Get serials for customer
    fn get_for_customer(&self, customer_id: Uuid) -> Result<Vec<SerialNumber>>;

    /// Count serials
    fn count(&self, filter: SerialFilter) -> Result<u64>;

    // Batch operations
    /// Create multiple serials
    fn create_batch(&self, inputs: Vec<CreateSerialNumber>) -> Result<BatchResult<SerialNumber>>;

    /// Get multiple serials by ID
    fn get_batch(&self, ids: Vec<Uuid>) -> Result<Vec<SerialNumber>>;

    /// Get multiple serials by serial string
    fn get_batch_by_serial(&self, serials: Vec<String>) -> Result<Vec<SerialNumber>>;
}

/// Stock snapshot repository trait.
#[auto_impl::auto_impl(&, Box, Arc)]
pub trait StockSnapshotRepository: Send + Sync {
    /// Age stored cost layers as of a date, reconciled to owned-stock movements.
    fn inventory_aging(&self, as_of: chrono::NaiveDate) -> Result<crate::InventoryAgingReport>;

    /// Capture a new stock snapshot from the stored inventory balances.
    fn capture(&self, input: CaptureStockSnapshot) -> Result<StockSnapshot>;

    /// Get a snapshot by ID (with lines).
    fn get(&self, id: StockSnapshotId) -> Result<Option<StockSnapshot>>;

    /// Get the most recent snapshot, if any.
    fn latest(&self) -> Result<Option<StockSnapshot>>;

    /// List snapshots (header-level, most recent first).
    fn list(&self, filter: StockSnapshotFilter) -> Result<Vec<StockSnapshot>>;

    /// Delete a snapshot.
    fn delete(&self, id: StockSnapshotId) -> Result<()>;
}
