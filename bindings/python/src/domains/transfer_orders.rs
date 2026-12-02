#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Transfer Orders  (inter-warehouse stock movement)
// ============================================================================

/// A line on a create-transfer-order request. Quantities are exact decimal
/// strings.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct TransferOrderItemInput {
    #[pyo3(get, set)]
    pub(crate) sku: String,
    #[pyo3(get, set)]
    pub(crate) lot_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) product_id: String,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) quantity: String,
}

#[pymethods]
impl TransferOrderItemInput {
    #[new]
    #[pyo3(signature = (product_id, sku, quantity, lot_id=None))]
    fn new(product_id: String, sku: String, quantity: String, lot_id: Option<String>) -> Self {
        Self { product_id, sku, quantity, lot_id }
    }
}

/// A single line on a transfer order. Quantities are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TransferOrderItem {
    #[pyo3(get)]
    pub(crate) lot_id: Option<String>,
    #[pyo3(get)]
    pub(crate) quantity_variance: String,
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) transfer_order_id: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) quantity: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) quantity_shipped: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) quantity_received: String,
}

impl From<stateset_core::TransferOrderItem> for TransferOrderItem {
    fn from(i: stateset_core::TransferOrderItem) -> Self {
        Self {
            lot_id: i.lot_id.map(|id| id.to_string()),
            quantity_variance: i.quantity_variance.to_string(),
            id: i.id.to_string(),
            transfer_order_id: i.transfer_order_id.to_string(),
            product_id: i.product_id.to_string(),
            sku: i.sku,
            quantity: i.quantity.to_string(),
            quantity_shipped: i.quantity_shipped.to_string(),
            quantity_received: i.quantity_received.to_string(),
        }
    }
}

/// A transfer order moving stock between two warehouses.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TransferOrder {
    #[pyo3(get)]
    pub(crate) source_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) destination_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) number: String,
    #[pyo3(get)]
    pub(crate) source_warehouse_id: String,
    #[pyo3(get)]
    pub(crate) destination_warehouse_id: String,
    /// draft, pending, in_transit, partially_received, received, cancelled
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) items: Vec<TransferOrderItem>,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) expected_at: Option<String>,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) shipped_at: Option<String>,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) received_at: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::TransferOrder> for TransferOrder {
    fn from(o: stateset_core::TransferOrder) -> Self {
        Self {
            source_location_id: o.source_location_id,
            destination_location_id: o.destination_location_id,
            id: o.id.to_string(),
            number: o.number,
            source_warehouse_id: o.source_warehouse_id.to_string(),
            destination_warehouse_id: o.destination_warehouse_id.to_string(),
            status: format!("{}", o.status),
            items: o.items.into_iter().map(Into::into).collect(),
            expected_at: o.expected_at.map(|d| d.to_rfc3339()),
            shipped_at: o.shipped_at.map(|d| d.to_rfc3339()),
            received_at: o.received_at.map(|d| d.to_rfc3339()),
            notes: o.notes,
            created_at: o.created_at.to_rfc3339(),
            updated_at: o.updated_at.to_rfc3339(),
        }
    }
}

/// Transfer order operations. Quantities are exact decimal strings,
/// timestamps RFC 3339 strings, enums snake_case strings.
#[pyclass]
pub struct TransferOrders {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl TransferOrders {
    /// Whether the transfer-orders backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.transfer_orders().is_supported())
    }

    /// Create a transfer order. Source and destination warehouses must differ.
    #[pyo3(signature = (source_warehouse_id, destination_warehouse_id, items, source_location_id, destination_location_id, expected_at=None, notes=None))]
    fn create(
        &self,
        source_warehouse_id: String,
        destination_warehouse_id: String,
        items: Vec<TransferOrderItemInput>,
        source_location_id: i32,
        destination_location_id: i32,
        expected_at: Option<String>,
        notes: Option<String>,
    ) -> PyResult<TransferOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let items = items
            .into_iter()
            .map(|i| -> PyResult<stateset_core::CreateTransferOrderItem> {
                Ok(stateset_core::CreateTransferOrderItem {
                    sku: i.sku,
                    lot_id: i
                        .lot_id
                        .as_deref()
                        .map(|id| parse_uuid_str_py(id, "lot"))
                        .transpose()?,
                    product_id: parse_uuid_str_py(&i.product_id, "product")?.into(),
                    quantity: parse_decimal_py(&i.quantity, "quantity")?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let order = commerce
            .transfer_orders()
            .create(stateset_core::CreateTransferOrder {
                source_location_id,
                destination_location_id,
                source_warehouse_id: parse_uuid_str_py(
                    &source_warehouse_id,
                    "source_warehouse_id",
                )?
                .into(),
                destination_warehouse_id: parse_uuid_str_py(
                    &destination_warehouse_id,
                    "destination_warehouse_id",
                )?
                .into(),
                items,
                expected_at: parse_rfc3339_opt_py(expected_at, "expected_at")?,
                notes,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create transfer order: {}", e))
            })?;
        Ok(order.into())
    }

    /// Get a transfer order by ID.
    fn get(&self, id: String) -> PyResult<Option<TransferOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "transfer order")?;
        let order = commerce
            .transfer_orders()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get transfer order: {}", e)))?;
        Ok(order.map(Into::into))
    }

    /// List transfer orders matching the filter.
    #[pyo3(signature = (status=None, source_warehouse_id=None, destination_warehouse_id=None, limit=None, offset=None))]
    fn list(
        &self,
        status: Option<String>,
        source_warehouse_id: Option<String>,
        destination_warehouse_id: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<TransferOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::TransferOrderFilter {
            status: status
                .map(|s| {
                    s.parse::<stateset_core::TransferOrderStatus>()
                        .map_err(|_| PyValueError::new_err("Invalid transfer order status"))
                })
                .transpose()?,
            source_warehouse_id: parse_optional_uuid_py(
                source_warehouse_id,
                "source_warehouse_id",
            )?
            .map(Into::into),
            destination_warehouse_id: parse_optional_uuid_py(
                destination_warehouse_id,
                "destination_warehouse_id",
            )?
            .map(Into::into),
            limit,
            offset,
        };
        let orders = commerce.transfer_orders().list(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list transfer orders: {}", e))
        })?;
        Ok(orders.into_iter().map(Into::into).collect())
    }

    /// Mark a transfer order as shipped from the source.
    fn ship(&self, id: String) -> PyResult<TransferOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "transfer order")?;
        let order = commerce.transfer_orders().ship(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to ship transfer order: {}", e))
        })?;
        Ok(order.into())
    }

    /// Receive a quantity (exact decimal string) against a single line at the
    /// destination.
    fn receive_line(
        &self,
        id: String,
        item_id: String,
        quantity: String,
    ) -> PyResult<TransferOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "transfer order")?;
        let item_uuid = parse_uuid_str_py(&item_id, "transfer order item")?;
        let order = commerce
            .transfer_orders()
            .receive_line(uuid.into(), item_uuid.into(), parse_decimal_py(&quantity, "quantity")?)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to receive transfer order line: {}", e))
            })?;
        Ok(order.into())
    }

    /// Cancel a transfer order.
    fn cancel(&self, id: String) -> PyResult<TransferOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "transfer order")?;
        let order = commerce.transfer_orders().cancel(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to cancel transfer order: {}", e))
        })?;
        Ok(order.into())
    }
    /// Close receiving and record the remaining transit quantity as shortage.
    fn complete_receiving(&self, id: String) -> PyResult<TransferOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let id = parse_uuid_str_py(&id, "transfer order")?;
        let order = commerce.transfer_orders().complete_receiving(id.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to close transfer receiving: {e}"))
        })?;
        Ok(order.into())
    }
}
