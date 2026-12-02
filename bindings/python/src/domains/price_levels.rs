#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Price Levels  (B2B pricing tiers)
// ============================================================================

/// A named B2B pricing tier.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PriceLevel {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) code: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    /// none, percentage_discount, percentage_markup
    #[pyo3(get)]
    pub(crate) adjustment_type: String,
    /// Percentage as exact decimal string
    #[pyo3(get)]
    pub(crate) adjustment_value: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::PriceLevel> for PriceLevel {
    fn from(l: stateset_core::PriceLevel) -> Self {
        Self {
            id: l.id.to_string(),
            name: l.name,
            code: l.code,
            description: l.description,
            adjustment_type: format!("{}", l.adjustment_type),
            adjustment_value: l.adjustment_value.to_string(),
            currency: l.currency.to_string(),
            is_active: l.is_active,
            created_at: l.created_at.to_rfc3339(),
            updated_at: l.updated_at.to_rfc3339(),
        }
    }
}

/// An explicit fixed price for a product within a price level.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PriceLevelEntry {
    #[pyo3(get)]
    pub(crate) price_level_id: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) price: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::PriceLevelEntry> for PriceLevelEntry {
    fn from(e: stateset_core::PriceLevelEntry) -> Self {
        Self {
            price_level_id: e.price_level_id.to_string(),
            product_id: e.product_id.to_string(),
            price: e.price.to_string(),
            created_at: e.created_at.to_rfc3339(),
            updated_at: e.updated_at.to_rfc3339(),
        }
    }
}

/// Price level operations. Money is exchanged as exact decimal strings,
/// enums as snake_case strings.
#[pyclass]
pub struct PriceLevels {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl PriceLevels {
    /// Whether the price-levels backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.price_levels().is_supported())
    }

    /// Create a price level. `adjustment_type` is none, percentage_discount,
    /// or percentage_markup; `adjustment_value` is a percentage as an exact
    /// decimal string (e.g. "10" for 10%).
    #[pyo3(signature = (name, code, description=None, adjustment_type=None, adjustment_value=None, currency=None))]
    fn create(
        &self,
        name: String,
        code: String,
        description: Option<String>,
        adjustment_type: Option<String>,
        adjustment_value: Option<String>,
        currency: Option<String>,
    ) -> PyResult<PriceLevel> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let adjustment_type = adjustment_type
            .map(|s| {
                s.parse::<stateset_core::PriceAdjustmentType>()
                    .map_err(|_| PyValueError::new_err("Invalid price adjustment type"))
            })
            .transpose()?
            .unwrap_or_default();
        let adjustment_value = adjustment_value
            .as_deref()
            .map(|s| parse_decimal_py(s, "adjustment_value"))
            .transpose()?
            .unwrap_or(Decimal::ZERO);
        let level = commerce
            .price_levels()
            .create(stateset_core::CreatePriceLevel {
                name,
                code,
                description,
                adjustment_type,
                adjustment_value,
                currency: parse_currency_opt_py(currency)?,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create price level: {}", e)))?;
        Ok(level.into())
    }

    /// Get a price level by ID.
    fn get(&self, id: String) -> PyResult<Option<PriceLevel>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price level")?;
        let level = commerce
            .price_levels()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get price level: {}", e)))?;
        Ok(level.map(Into::into))
    }

    /// Update a price level (partial).
    #[pyo3(signature = (id, name=None, description=None, adjustment_type=None, adjustment_value=None, is_active=None))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        description: Option<String>,
        adjustment_type: Option<String>,
        adjustment_value: Option<String>,
        is_active: Option<bool>,
    ) -> PyResult<PriceLevel> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price level")?;
        let adjustment_type = adjustment_type
            .map(|s| {
                s.parse::<stateset_core::PriceAdjustmentType>()
                    .map_err(|_| PyValueError::new_err("Invalid price adjustment type"))
            })
            .transpose()?;
        let level = commerce
            .price_levels()
            .update(
                uuid.into(),
                stateset_core::UpdatePriceLevel {
                    name,
                    description,
                    adjustment_type,
                    adjustment_value: parse_optional_decimal_py(
                        adjustment_value,
                        "adjustment_value",
                    )?,
                    is_active,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update price level: {}", e)))?;
        Ok(level.into())
    }

    /// List price levels matching the filter.
    #[pyo3(signature = (is_active=None, limit=None, offset=None))]
    fn list(
        &self,
        is_active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<PriceLevel>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let levels = commerce
            .price_levels()
            .list(stateset_core::PriceLevelFilter { is_active, limit, offset })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list price levels: {}", e)))?;
        Ok(levels.into_iter().map(Into::into).collect())
    }

    /// Delete a price level and its entries.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price level")?;
        commerce
            .price_levels()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete price level: {}", e)))?;
        Ok(())
    }

    /// Upsert a per-product fixed price entry (exact decimal string).
    fn set_entry(
        &self,
        id: String,
        product_id: String,
        price: String,
    ) -> PyResult<PriceLevelEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price level")?;
        let product_uuid = parse_uuid_str_py(&product_id, "product")?;
        let entry = commerce
            .price_levels()
            .set_entry(uuid.into(), product_uuid.into(), parse_decimal_py(&price, "price")?)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to set price level entry: {}", e))
            })?;
        Ok(entry.into())
    }

    /// Remove a per-product entry.
    fn delete_entry(&self, id: String, product_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price level")?;
        let product_uuid = parse_uuid_str_py(&product_id, "product")?;
        commerce.price_levels().delete_entry(uuid.into(), product_uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete price level entry: {}", e))
        })?;
        Ok(())
    }

    /// List per-product entries for a level.
    fn list_entries(&self, id: String) -> PyResult<Vec<PriceLevelEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price level")?;
        let entries = commerce.price_levels().list_entries(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list price level entries: {}", e))
        })?;
        Ok(entries.into_iter().map(Into::into).collect())
    }
}
