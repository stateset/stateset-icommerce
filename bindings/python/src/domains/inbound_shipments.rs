#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Inbound Shipments  (advance ship notices)
// ============================================================================

/// A line on a create-inbound-shipment request. Quantities are exact decimal
/// strings.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct InboundShipmentItemInput {
    #[pyo3(get, set)]
    pub(crate) product_id: String,
    #[pyo3(get, set)]
    pub(crate) sku: String,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) quantity_expected: String,
}

#[pymethods]
impl InboundShipmentItemInput {
    #[new]
    fn new(product_id: String, sku: String, quantity_expected: String) -> Self {
        Self { product_id, sku, quantity_expected }
    }
}

/// A single expected line on an inbound shipment. Quantities are exact
/// decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InboundShipmentItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) inbound_shipment_id: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) quantity_expected: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) quantity_received: String,
}

impl From<stateset_core::InboundShipmentItem> for InboundShipmentItem {
    fn from(i: stateset_core::InboundShipmentItem) -> Self {
        Self {
            id: i.id.to_string(),
            inbound_shipment_id: i.inbound_shipment_id.to_string(),
            product_id: i.product_id.to_string(),
            sku: i.sku,
            quantity_expected: i.quantity_expected.to_string(),
            quantity_received: i.quantity_received.to_string(),
        }
    }
}

/// Goods in transit from a supplier to a warehouse.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InboundShipment {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) number: String,
    #[pyo3(get)]
    pub(crate) supplier_id: String,
    #[pyo3(get)]
    pub(crate) purchase_order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) warehouse_id: Option<String>,
    #[pyo3(get)]
    pub(crate) carrier: Option<String>,
    #[pyo3(get)]
    pub(crate) tracking_number: Option<String>,
    /// pending, in_transit, arrived, partially_received, received, cancelled
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) items: Vec<InboundShipmentItem>,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) expected_at: Option<String>,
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

impl From<stateset_core::InboundShipment> for InboundShipment {
    fn from(s: stateset_core::InboundShipment) -> Self {
        Self {
            id: s.id.to_string(),
            number: s.number,
            supplier_id: s.supplier_id.to_string(),
            purchase_order_id: s.purchase_order_id.map(|id| id.to_string()),
            warehouse_id: s.warehouse_id.map(|id| id.to_string()),
            carrier: s.carrier,
            tracking_number: s.tracking_number,
            status: format!("{}", s.status),
            items: s.items.into_iter().map(Into::into).collect(),
            expected_at: s.expected_at.map(|d| d.to_rfc3339()),
            received_at: s.received_at.map(|d| d.to_rfc3339()),
            notes: s.notes,
            created_at: s.created_at.to_rfc3339(),
            updated_at: s.updated_at.to_rfc3339(),
        }
    }
}

/// Inbound shipment (ASN) operations. Quantities are exact decimal strings,
/// timestamps RFC 3339 strings, enums snake_case strings.
#[pyclass]
pub struct InboundShipments {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl InboundShipments {
    /// Whether the inbound-shipments backend is available on this engine
    /// build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.inbound_shipments().is_supported())
    }

    /// Create an inbound shipment (advance ship notice).
    #[pyo3(signature = (supplier_id, items, purchase_order_id=None, warehouse_id=None, carrier=None, tracking_number=None, expected_at=None, notes=None))]
    fn create(
        &self,
        supplier_id: String,
        items: Vec<InboundShipmentItemInput>,
        purchase_order_id: Option<String>,
        warehouse_id: Option<String>,
        carrier: Option<String>,
        tracking_number: Option<String>,
        expected_at: Option<String>,
        notes: Option<String>,
    ) -> PyResult<InboundShipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let items = items
            .into_iter()
            .map(|i| -> PyResult<stateset_core::CreateInboundShipmentItem> {
                Ok(stateset_core::CreateInboundShipmentItem {
                    product_id: parse_uuid_str_py(&i.product_id, "product")?.into(),
                    sku: i.sku,
                    quantity_expected: parse_decimal_py(&i.quantity_expected, "quantity_expected")?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let shipment = commerce
            .inbound_shipments()
            .create(stateset_core::CreateInboundShipment {
                supplier_id: parse_uuid_str_py(&supplier_id, "supplier")?,
                purchase_order_id: parse_optional_uuid_py(purchase_order_id, "purchase_order_id")?,
                warehouse_id: parse_optional_uuid_py(warehouse_id, "warehouse_id")?.map(Into::into),
                carrier,
                tracking_number,
                expected_at: parse_rfc3339_opt_py(expected_at, "expected_at")?,
                items,
                notes,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create inbound shipment: {}", e))
            })?;
        Ok(shipment.into())
    }

    /// Get an inbound shipment by ID.
    fn get(&self, id: String) -> PyResult<Option<InboundShipment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "inbound shipment")?;
        let shipment = commerce.inbound_shipments().get(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get inbound shipment: {}", e))
        })?;
        Ok(shipment.map(Into::into))
    }

    /// List inbound shipments matching the filter.
    #[pyo3(signature = (supplier_id=None, warehouse_id=None, status=None, limit=None, offset=None))]
    fn list(
        &self,
        supplier_id: Option<String>,
        warehouse_id: Option<String>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<InboundShipment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::InboundShipmentFilter {
            supplier_id: parse_optional_uuid_py(supplier_id, "supplier_id")?,
            warehouse_id: parse_optional_uuid_py(warehouse_id, "warehouse_id")?.map(Into::into),
            status: status
                .map(|s| {
                    s.parse::<stateset_core::InboundShipmentStatus>()
                        .map_err(|_| PyValueError::new_err("Invalid inbound shipment status"))
                })
                .transpose()?,
            limit,
            offset,
        };
        let shipments = commerce.inbound_shipments().list(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list inbound shipments: {}", e))
        })?;
        Ok(shipments.into_iter().map(Into::into).collect())
    }

    /// Mark a shipment as in transit.
    fn mark_in_transit(&self, id: String) -> PyResult<InboundShipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "inbound shipment")?;
        let shipment = commerce.inbound_shipments().mark_in_transit(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark inbound shipment in transit: {}", e))
        })?;
        Ok(shipment.into())
    }

    /// Mark a shipment as arrived.
    fn mark_arrived(&self, id: String) -> PyResult<InboundShipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "inbound shipment")?;
        let shipment = commerce.inbound_shipments().mark_arrived(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark inbound shipment arrived: {}", e))
        })?;
        Ok(shipment.into())
    }

    /// Receive a quantity (exact decimal string) against a single line.
    fn receive_line(
        &self,
        id: String,
        item_id: String,
        quantity: String,
    ) -> PyResult<InboundShipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "inbound shipment")?;
        let item_uuid = parse_uuid_str_py(&item_id, "inbound shipment item")?;
        let shipment = commerce
            .inbound_shipments()
            .receive_line(uuid.into(), item_uuid.into(), parse_decimal_py(&quantity, "quantity")?)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to receive inbound shipment line: {}", e))
            })?;
        Ok(shipment.into())
    }

    /// Cancel an inbound shipment.
    fn cancel(&self, id: String) -> PyResult<InboundShipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "inbound shipment")?;
        let shipment = commerce.inbound_shipments().cancel(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to cancel inbound shipment: {}", e))
        })?;
        Ok(shipment.into())
    }
}
