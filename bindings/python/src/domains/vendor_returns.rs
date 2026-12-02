#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Vendor Returns  (return-to-supplier / RTV)
// ============================================================================

fn parse_vendor_return_status_py(s: &str) -> PyResult<stateset_core::VendorReturnStatus> {
    s.parse::<stateset_core::VendorReturnStatus>()
        .map_err(|_| PyValueError::new_err(format!("Invalid vendor return status: {s}")))
}

fn parse_vendor_return_reason_py(s: &str) -> PyResult<stateset_core::VendorReturnReason> {
    s.parse::<stateset_core::VendorReturnReason>()
        .map_err(|_| PyValueError::new_err(format!("Invalid vendor return reason: {s}")))
}

/// A line on a create-vendor-return request. Quantities and money are exact
/// decimal strings; `reason` is one of defective, overage, wrong_item, other.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct VendorReturnItemInput {
    #[pyo3(get, set)]
    pub(crate) product_id: String,
    #[pyo3(get, set)]
    pub(crate) sku: String,
    #[pyo3(get, set)]
    pub(crate) source_location_id: i32,
    #[pyo3(get, set)]
    pub(crate) lot_id: Option<String>,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) quantity: String,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) unit_cost: String,
    /// Snake-case reason: defective, overage, wrong_item, other
    #[pyo3(get, set)]
    pub(crate) reason: Option<String>,
}

#[pymethods]
impl VendorReturnItemInput {
    #[new]
    #[pyo3(signature = (product_id, sku, source_location_id, quantity, unit_cost, reason=None, lot_id=None))]
    fn new(
        product_id: String,
        sku: String,
        source_location_id: i32,
        quantity: String,
        unit_cost: String,
        reason: Option<String>,
        lot_id: Option<String>,
    ) -> Self {
        Self { product_id, sku, source_location_id, lot_id, quantity, unit_cost, reason }
    }
}

/// A single line on a vendor return. Money values are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct VendorReturnItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) vendor_return_id: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) source_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) lot_id: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) quantity: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) unit_cost: String,
    /// Exact decimal string: quantity * unit_cost
    #[pyo3(get)]
    pub(crate) line_total: String,
    /// defective, overage, wrong_item, other
    #[pyo3(get)]
    pub(crate) reason: String,
}

impl From<stateset_core::VendorReturnItem> for VendorReturnItem {
    fn from(i: stateset_core::VendorReturnItem) -> Self {
        let line_total = i.line_total().to_string();
        Self {
            id: i.id.to_string(),
            vendor_return_id: i.vendor_return_id.to_string(),
            product_id: i.product_id.to_string(),
            sku: i.sku,
            source_location_id: i.source_location_id,
            lot_id: i.lot_id.map(|id| id.to_string()),
            quantity: i.quantity.to_string(),
            unit_cost: i.unit_cost.to_string(),
            line_total,
            reason: i.reason.to_string(),
        }
    }
}

/// A return of goods to a supplier. Money values are exact decimal strings,
/// timestamps RFC 3339 strings, enums snake_case strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct VendorReturn {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) number: String,
    #[pyo3(get)]
    pub(crate) supplier_id: String,
    #[pyo3(get)]
    pub(crate) warehouse_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) purchase_order_id: Option<String>,
    /// draft, pending, processed, cancelled
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) items: Vec<VendorReturnItem>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) total_credit: String,
    #[pyo3(get)]
    pub(crate) credit_generated: bool,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) processed_at: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::VendorReturn> for VendorReturn {
    fn from(r: stateset_core::VendorReturn) -> Self {
        let total_credit = r.total_credit().to_string();
        Self {
            id: r.id.to_string(),
            number: r.number,
            supplier_id: r.supplier_id.to_string(),
            warehouse_id: r.warehouse_id,
            purchase_order_id: r.purchase_order_id.map(|id| id.to_string()),
            status: r.status.to_string(),
            currency: r.currency.to_string(),
            items: r.items.into_iter().map(Into::into).collect(),
            total_credit,
            credit_generated: r.credit_generated,
            notes: r.notes,
            processed_at: r.processed_at.map(|d| d.to_rfc3339()),
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
        }
    }
}

/// Vendor return operations. Money and quantities are exchanged as exact
/// decimal strings, timestamps as RFC 3339 strings, enums as snake_case.
#[pyclass]
pub struct VendorReturns {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl VendorReturns {
    /// Whether the vendor-returns backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.vendor_returns().is_supported())
    }

    /// Create a vendor return (draft). At least one item is required.
    #[pyo3(signature = (supplier_id, items, warehouse_id, purchase_order_id=None, currency=None, notes=None))]
    fn create(
        &self,
        supplier_id: String,
        items: Vec<VendorReturnItemInput>,
        warehouse_id: i32,
        purchase_order_id: Option<String>,
        currency: Option<String>,
        notes: Option<String>,
    ) -> PyResult<VendorReturn> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let items = items
            .into_iter()
            .map(|i| -> PyResult<stateset_core::CreateVendorReturnItem> {
                Ok(stateset_core::CreateVendorReturnItem {
                    product_id: parse_uuid_str_py(&i.product_id, "product_id")?.into(),
                    sku: i.sku,
                    source_location_id: i.source_location_id,
                    lot_id: parse_optional_uuid_py(i.lot_id, "lot_id")?,
                    quantity: parse_decimal_py(&i.quantity, "quantity")?,
                    unit_cost: parse_decimal_py(&i.unit_cost, "unit_cost")?,
                    reason: i
                        .reason
                        .as_deref()
                        .map(parse_vendor_return_reason_py)
                        .transpose()?
                        .unwrap_or_default(),
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let vendor_return = commerce
            .vendor_returns()
            .create(stateset_core::CreateVendorReturn {
                supplier_id: parse_uuid_str_py(&supplier_id, "supplier_id")?,
                warehouse_id,
                purchase_order_id: parse_optional_uuid_py(purchase_order_id, "purchase_order_id")?,
                currency: parse_currency_opt_py(currency)?,
                items,
                notes,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create vendor return: {}", e))
            })?;
        Ok(vendor_return.into())
    }

    /// Get a vendor return by ID.
    fn get(&self, id: String) -> PyResult<Option<VendorReturn>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "vendor_return")?;
        let vendor_return = commerce
            .vendor_returns()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get vendor return: {}", e)))?;
        Ok(vendor_return.map(Into::into))
    }

    /// List vendor returns, optionally filtered.
    #[pyo3(signature = (supplier_id=None, status=None, limit=None, offset=None))]
    fn list(
        &self,
        supplier_id: Option<String>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<VendorReturn>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::VendorReturnFilter {
            supplier_id: parse_optional_uuid_py(supplier_id, "supplier_id")?,
            status: status.as_deref().map(parse_vendor_return_status_py).transpose()?,
            limit,
            offset,
        };
        let returns = commerce.vendor_returns().list(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list vendor returns: {}", e))
        })?;
        Ok(returns.into_iter().map(Into::into).collect())
    }

    /// Submit a draft vendor return to the supplier.
    fn submit(&self, id: String) -> PyResult<VendorReturn> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "vendor_return")?;
        let vendor_return = commerce.vendor_returns().submit(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to submit vendor return: {}", e))
        })?;
        Ok(vendor_return.into())
    }

    /// Process a vendor return, optionally generating a vendor credit.
    fn process(&self, id: String, generate_credit: bool) -> PyResult<VendorReturn> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "vendor_return")?;
        let vendor_return =
            commerce.vendor_returns().process(uuid.into(), generate_credit).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to process vendor return: {}", e))
            })?;
        Ok(vendor_return.into())
    }

    /// Cancel a vendor return.
    fn cancel(&self, id: String) -> PyResult<VendorReturn> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "vendor_return")?;
        let vendor_return = commerce.vendor_returns().cancel(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to cancel vendor return: {}", e))
        })?;
        Ok(vendor_return.into())
    }
}
