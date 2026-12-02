#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Inventory Types
// ============================================================================

/// Inventory item data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InventoryItem {
    #[pyo3(get)]
    pub(crate) id: i64,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) unit_of_measure: String,
    #[pyo3(get)]
    pub(crate) is_active: bool,
}

#[pymethods]
impl InventoryItem {
    fn __repr__(&self) -> String {
        format!("InventoryItem(sku='{}', name='{}')", self.sku, self.name)
    }
}

impl From<stateset_core::InventoryItem> for InventoryItem {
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

/// Stock level information.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct StockLevel {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) total_on_hand: f64,
    #[pyo3(get)]
    pub(crate) total_on_hand_exact: String,
    #[pyo3(get)]
    pub(crate) total_allocated: f64,
    #[pyo3(get)]
    pub(crate) total_allocated_exact: String,
    #[pyo3(get)]
    pub(crate) total_available: f64,
    #[pyo3(get)]
    pub(crate) total_available_exact: String,
}

#[pymethods]
impl StockLevel {
    fn __repr__(&self) -> String {
        format!("StockLevel(sku='{}', available={})", self.sku, self.total_available)
    }
}

impl TryFrom<stateset_core::StockLevel> for StockLevel {
    type Error = PyErr;

    fn try_from(s: stateset_core::StockLevel) -> PyResult<Self> {
        let total_on_hand_exact = s.total_on_hand.to_string();
        let total_allocated_exact = s.total_allocated.to_string();
        let total_available_exact = s.total_available.to_string();
        Ok(Self {
            sku: s.sku,
            name: s.name,
            total_on_hand: to_f64_result(s.total_on_hand, "stock level total on hand")?,
            total_on_hand_exact,
            total_allocated: to_f64_result(s.total_allocated, "stock level total allocated")?,
            total_allocated_exact,
            total_available: to_f64_result(s.total_available, "stock level total available")?,
            total_available_exact,
        })
    }
}

/// Inventory reservation.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Reservation {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) item_id: i64,
    #[pyo3(get)]
    pub(crate) quantity: f64,
    #[pyo3(get)]
    pub(crate) status: String,
}

#[pymethods]
impl Reservation {
    fn __repr__(&self) -> String {
        format!("Reservation(id='{}', qty={}, status='{}')", self.id, self.quantity, self.status)
    }
}

impl TryFrom<stateset_core::InventoryReservation> for Reservation {
    type Error = PyErr;

    fn try_from(r: stateset_core::InventoryReservation) -> PyResult<Self> {
        Ok(Self {
            id: r.id.to_string(),
            item_id: r.item_id,
            quantity: to_f64_result(r.quantity, "inventory reservation quantity")?,
            status: format!("{}", r.status),
        })
    }
}

/// Inventory transaction audit record. Quantity is an exact base-10 decimal string.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InventoryTransaction {
    #[pyo3(get)]
    pub(crate) id: i64,
    #[pyo3(get)]
    pub(crate) item_id: i64,
    #[pyo3(get)]
    pub(crate) location_id: i32,
    #[pyo3(get)]
    pub(crate) transaction_type: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) reference_type: Option<String>,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) reason: Option<String>,
    #[pyo3(get)]
    pub(crate) created_by: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

#[pymethods]
impl InventoryTransaction {
    fn __repr__(&self) -> String {
        format!(
            "InventoryTransaction(id={}, item_id={}, type='{}', qty='{}')",
            self.id, self.item_id, self.transaction_type, self.quantity
        )
    }
}

impl From<stateset_core::InventoryTransaction> for InventoryTransaction {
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

// ============================================================================
// Inventory API
// ============================================================================

/// Inventory management operations.
#[pyclass]
pub struct Inventory {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Inventory {
    /// Create a new inventory item.
    ///
    /// Args:
    ///     sku: Stock keeping unit
    ///     name: Item name
    ///     description: Item description (optional)
    ///     initial_quantity: Starting quantity (optional, default 0)
    ///     reorder_point: Reorder alert threshold (optional)
    ///
    /// Returns:
    ///     InventoryItem: The created item
    #[pyo3(signature = (sku, name, description=None, initial_quantity=None, reorder_point=None))]
    fn create_item(
        &self,
        sku: String,
        name: String,
        description: Option<String>,
        initial_quantity: Option<f64>,
        reorder_point: Option<f64>,
    ) -> PyResult<InventoryItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let item = commerce
            .inventory()
            .create_item(stateset_core::CreateInventoryItem {
                sku,
                name,
                description,
                initial_quantity: optional_decimal_from_f64(initial_quantity, "initial_quantity")?,
                reorder_point: optional_decimal_from_f64(reorder_point, "reorder_point")?,
                ..Default::default()
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create inventory item: {}", e))
            })?;

        Ok(item.into())
    }

    /// Get stock level for a SKU.
    ///
    /// Args:
    ///     sku: Stock keeping unit
    ///
    /// Returns:
    ///     StockLevel or None if not found
    fn get_stock(&self, sku: String) -> PyResult<Option<StockLevel>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let stock = commerce
            .inventory()
            .get_stock(&sku)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get stock: {}", e)))?;

        convert_optional_output(stock)
    }

    /// Adjust inventory quantity.
    ///
    /// Args:
    ///     sku: Stock keeping unit
    ///     quantity: Quantity to add (positive) or remove (negative)
    ///     reason: Reason for adjustment
    fn adjust(&self, sku: String, quantity: f64, reason: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let qty =
            Decimal::from_f64(quantity).ok_or_else(|| PyValueError::new_err("Invalid quantity"))?;

        commerce
            .inventory()
            .adjust(&sku, qty, &reason)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to adjust inventory: {}", e)))?;

        Ok(())
    }

    /// Reserve inventory for an order.
    ///
    /// Args:
    ///     sku: Stock keeping unit
    ///     quantity: Quantity to reserve
    ///     reference_type: Type of reference (e.g., "order")
    ///     reference_id: Reference identifier
    ///     expires_in_seconds: Reservation expiry time (optional)
    ///
    /// Returns:
    ///     Reservation: The created reservation
    #[pyo3(signature = (sku, quantity, reference_type, reference_id, expires_in_seconds=None))]
    fn reserve(
        &self,
        sku: String,
        quantity: f64,
        reference_type: String,
        reference_id: String,
        expires_in_seconds: Option<i64>,
    ) -> PyResult<Reservation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let qty =
            Decimal::from_f64(quantity).ok_or_else(|| PyValueError::new_err("Invalid quantity"))?;

        let reservation = commerce
            .inventory()
            .reserve(&sku, qty, &reference_type, &reference_id, expires_in_seconds)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to reserve inventory: {}", e)))?;

        convert_output(reservation)
    }

    /// Confirm a reservation (deducts from on-hand).
    ///
    /// Args:
    ///     reservation_id: Reservation UUID
    fn confirm_reservation(&self, reservation_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid = reservation_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        commerce.inventory().confirm_reservation(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to confirm reservation: {}", e))
        })?;

        Ok(())
    }

    /// Release a reservation (returns to available).
    ///
    /// Args:
    ///     reservation_id: Reservation UUID
    fn release_reservation(&self, reservation_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid = reservation_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        commerce.inventory().release_reservation(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to release reservation: {}", e))
        })?;

        Ok(())
    }

    /// Confirm all active inventory reservations belonging to an order.
    ///
    /// Args:
    ///     order_id: Order UUID
    fn fulfill_order_stock(&self, order_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid = order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;

        commerce.inventory().fulfill_order_stock(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to fulfill order stock: {}", e))
        })?;

        Ok(())
    }

    /// Get an inventory item by numeric ID.
    fn get_item(&self, id: i64) -> PyResult<Option<InventoryItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let item = commerce
            .inventory()
            .get_item(id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get inventory item: {}", e)))?;
        Ok(item.map(Into::into))
    }

    /// Get an inventory item by SKU.
    fn get_item_by_sku(&self, sku: String) -> PyResult<Option<InventoryItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let item = commerce.inventory().get_item_by_sku(&sku).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get inventory item by SKU: {}", e))
        })?;
        Ok(item.map(Into::into))
    }

    /// List inventory items with optional filtering.
    #[pyo3(signature = (sku=None, location_id=None, below_reorder_point=None, is_active=None, limit=None, offset=None))]
    fn list(
        &self,
        sku: Option<String>,
        location_id: Option<i32>,
        below_reorder_point: Option<bool>,
        is_active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<InventoryItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let items = commerce
            .inventory()
            .list(stateset_core::InventoryFilter {
                sku,
                location_id,
                below_reorder_point,
                is_active,
                limit,
                offset,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list inventory items: {}", e))
            })?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Adjust inventory quantity at a specific warehouse location using an exact decimal string.
    fn adjust_at_location(
        &self,
        sku: String,
        location_id: i32,
        quantity: String,
        reason: String,
    ) -> PyResult<InventoryTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let qty = parse_decimal_py(&quantity, "quantity")?;
        let tx = commerce.inventory().adjust_at_location(&sku, location_id, qty, &reason).map_err(
            |e| PyRuntimeError::new_err(format!("Failed to adjust inventory at location: {}", e)),
        )?;
        Ok(tx.into())
    }

    /// Get a reservation by UUID.
    fn get_reservation(&self, reservation_id: String) -> PyResult<Option<Reservation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = reservation_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let reservation = commerce
            .inventory()
            .get_reservation(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get reservation: {}", e)))?;
        convert_optional_output(reservation)
    }

    /// List reservations matching a reference type and reference ID.
    fn list_reservations_by_reference(
        &self,
        reference_type: String,
        reference_id: String,
    ) -> PyResult<Vec<Reservation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let reservations = commerce
            .inventory()
            .list_reservations_by_reference(&reference_type, &reference_id)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list reservations by reference: {}", e))
            })?;
        convert_outputs(reservations)
    }

    /// Expire pending reservations whose `expires_at` is at or before `now` (RFC 3339).
    #[pyo3(signature = (now=None, limit=None))]
    fn expire_reservations(&self, now: Option<String>, limit: Option<u32>) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cutoff =
            parse_optional_datetime(now.as_deref(), "now")?.unwrap_or_else(chrono::Utc::now);
        let expired =
            commerce.inventory().expire_reservations(cutoff, limit.unwrap_or(100)).map_err(
                |e| PyRuntimeError::new_err(format!("Failed to expire reservations: {}", e)),
            )?;
        Ok(u32::try_from(expired).unwrap_or(u32::MAX))
    }

    /// Get stock levels for items at or below their reorder point.
    fn get_reorder_needed(&self) -> PyResult<Vec<StockLevel>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let stocks = commerce.inventory().get_reorder_needed().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get items needing reorder: {}", e))
        })?;
        convert_outputs(stocks)
    }

    /// Get transaction history for an inventory item ID.
    #[pyo3(signature = (item_id, limit=None))]
    fn get_transactions(
        &self,
        item_id: i64,
        limit: Option<u32>,
    ) -> PyResult<Vec<InventoryTransaction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let txs =
            commerce.inventory().get_transactions(item_id, limit.unwrap_or(100)).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to get inventory transactions: {}", e))
            })?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    /// Check whether a SKU has at least `quantity` (exact decimal string) available.
    fn has_stock(&self, sku: String, quantity: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let qty = parse_decimal_py(&quantity, "quantity")?;
        commerce.inventory().has_stock(&sku, qty).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to check stock availability: {}", e))
        })
    }
}
