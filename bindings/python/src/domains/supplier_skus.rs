#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Supplier SKUs  (per-supplier SKU / unit-cost overrides)
// ============================================================================

/// A single item in a bulk supplier-SKU upsert, keyed by internal product.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct SupplierSkuBulkItemInput {
    #[pyo3(get, set)]
    pub(crate) product_id: String,
    #[pyo3(get, set)]
    pub(crate) sku: String,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) unit_cost: Option<String>,
}

#[pymethods]
impl SupplierSkuBulkItemInput {
    #[new]
    #[pyo3(signature = (product_id, sku, unit_cost=None))]
    fn new(product_id: String, sku: String, unit_cost: Option<String>) -> Self {
        Self { product_id, sku, unit_cost }
    }
}

/// A supplier-specific SKU and optional unit-cost override for a product.
/// Money values are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SupplierSku {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) supplier_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) unit_cost: Option<String>,
    #[pyo3(get)]
    pub(crate) currency: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) min_order_qty: Option<String>,
    #[pyo3(get)]
    pub(crate) lead_time_days: Option<i32>,
    #[pyo3(get)]
    pub(crate) is_preferred: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::SupplierSku> for SupplierSku {
    fn from(s: stateset_core::SupplierSku) -> Self {
        Self {
            id: s.id.to_string(),
            product_id: s.product_id.to_string(),
            supplier_id: s.supplier_id.to_string(),
            sku: s.sku,
            unit_cost: s.unit_cost.map(|c| c.to_string()),
            currency: s.currency.to_string(),
            min_order_qty: s.min_order_qty.map(|q| q.to_string()),
            lead_time_days: s.lead_time_days,
            is_preferred: s.is_preferred,
            created_at: s.created_at.to_rfc3339(),
            updated_at: s.updated_at.to_rfc3339(),
        }
    }
}

/// Supplier SKU operations. Money is exchanged as exact decimal strings.
#[pyclass]
pub struct SupplierSkus {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl SupplierSkus {
    /// Whether the supplier-SKUs backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.supplier_skus().is_supported())
    }

    /// Create a supplier SKU.
    #[pyo3(signature = (product_id, supplier_id, sku, unit_cost=None, currency=None, min_order_qty=None, lead_time_days=None))]
    fn create(
        &self,
        product_id: String,
        supplier_id: String,
        sku: String,
        unit_cost: Option<String>,
        currency: Option<String>,
        min_order_qty: Option<String>,
        lead_time_days: Option<i32>,
    ) -> PyResult<SupplierSku> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let record = commerce
            .supplier_skus()
            .create(stateset_core::CreateSupplierSku {
                product_id: parse_uuid_str_py(&product_id, "product")?.into(),
                supplier_id: parse_uuid_str_py(&supplier_id, "supplier")?,
                sku,
                unit_cost: parse_optional_decimal_py(unit_cost, "unit_cost")?,
                currency: parse_currency_opt_py(currency)?,
                min_order_qty: parse_optional_decimal_py(min_order_qty, "min_order_qty")?,
                lead_time_days,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create supplier SKU: {}", e))
            })?;
        Ok(record.into())
    }

    /// Get a supplier SKU by ID.
    fn get(&self, id: String) -> PyResult<Option<SupplierSku>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "supplier SKU")?;
        let record = commerce
            .supplier_skus()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get supplier SKU: {}", e)))?;
        Ok(record.map(Into::into))
    }

    /// Update a supplier SKU (partial).
    #[pyo3(signature = (id, sku=None, unit_cost=None, currency=None, min_order_qty=None, lead_time_days=None, is_preferred=None))]
    fn update(
        &self,
        id: String,
        sku: Option<String>,
        unit_cost: Option<String>,
        currency: Option<String>,
        min_order_qty: Option<String>,
        lead_time_days: Option<i32>,
        is_preferred: Option<bool>,
    ) -> PyResult<SupplierSku> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "supplier SKU")?;
        let record = commerce
            .supplier_skus()
            .update(
                uuid.into(),
                stateset_core::UpdateSupplierSku {
                    sku,
                    unit_cost: parse_optional_decimal_py(unit_cost, "unit_cost")?,
                    currency: parse_currency_opt_py(currency)?,
                    min_order_qty: parse_optional_decimal_py(min_order_qty, "min_order_qty")?,
                    lead_time_days,
                    is_preferred,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update supplier SKU: {}", e))
            })?;
        Ok(record.into())
    }

    /// List supplier SKUs matching the filter.
    #[pyo3(signature = (supplier_id=None, product_id=None, limit=None, offset=None))]
    fn list(
        &self,
        supplier_id: Option<String>,
        product_id: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<SupplierSku>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::SupplierSkuFilter {
            supplier_id: parse_optional_uuid_py(supplier_id, "supplier_id")?,
            product_id: parse_optional_uuid_py(product_id, "product_id")?.map(Into::into),
            limit,
            offset,
        };
        let records = commerce
            .supplier_skus()
            .list(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list supplier SKUs: {}", e)))?;
        Ok(records.into_iter().map(Into::into).collect())
    }

    /// Delete a supplier SKU.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "supplier SKU")?;
        commerce.supplier_skus().delete(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete supplier SKU: {}", e))
        })?;
        Ok(())
    }

    /// Bulk upsert supplier SKUs for a supplier, keyed by internal product.
    /// Returns the number of records upserted.
    fn bulk_upsert(
        &self,
        supplier_id: String,
        items: Vec<SupplierSkuBulkItemInput>,
    ) -> PyResult<u64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let supplier_uuid = parse_uuid_str_py(&supplier_id, "supplier")?;
        let items = items
            .into_iter()
            .map(|i| -> PyResult<stateset_core::BulkSupplierSkuItem> {
                Ok(stateset_core::BulkSupplierSkuItem {
                    product_id: parse_uuid_str_py(&i.product_id, "product")?.into(),
                    sku: i.sku,
                    unit_cost: parse_optional_decimal_py(i.unit_cost, "unit_cost")?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        commerce.supplier_skus().bulk_upsert(supplier_uuid, items).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to bulk upsert supplier SKUs: {}", e))
        })
    }
}
