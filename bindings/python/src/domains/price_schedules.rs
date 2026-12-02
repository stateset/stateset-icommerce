#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Price Schedules  (time-bounded pricing)
// ============================================================================

/// A time-bounded set of product price overrides.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PriceSchedule {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) code: Option<String>,
    #[pyo3(get)]
    pub(crate) currency: String,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) starts_at: Option<String>,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) ends_at: Option<String>,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    #[pyo3(get)]
    pub(crate) priority: i32,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::PriceSchedule> for PriceSchedule {
    fn from(s: stateset_core::PriceSchedule) -> Self {
        Self {
            id: s.id.to_string(),
            name: s.name,
            code: s.code,
            currency: s.currency.to_string(),
            starts_at: s.starts_at.map(|d| d.to_rfc3339()),
            ends_at: s.ends_at.map(|d| d.to_rfc3339()),
            is_active: s.is_active,
            priority: s.priority,
            created_at: s.created_at.to_rfc3339(),
            updated_at: s.updated_at.to_rfc3339(),
        }
    }
}

/// A per-product fixed price within a schedule.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PriceScheduleEntry {
    #[pyo3(get)]
    pub(crate) price_schedule_id: String,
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

impl From<stateset_core::PriceScheduleEntry> for PriceScheduleEntry {
    fn from(e: stateset_core::PriceScheduleEntry) -> Self {
        Self {
            price_schedule_id: e.price_schedule_id.to_string(),
            product_id: e.product_id.to_string(),
            price: e.price.to_string(),
            created_at: e.created_at.to_rfc3339(),
            updated_at: e.updated_at.to_rfc3339(),
        }
    }
}

/// Price schedule operations. Money is exchanged as exact decimal strings,
/// timestamps as RFC 3339 strings.
#[pyclass]
pub struct PriceSchedules {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl PriceSchedules {
    /// Whether the price-schedules backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.price_schedules().is_supported())
    }

    /// Create a price schedule.
    #[pyo3(signature = (name, code=None, currency=None, starts_at=None, ends_at=None, priority=0))]
    fn create(
        &self,
        name: String,
        code: Option<String>,
        currency: Option<String>,
        starts_at: Option<String>,
        ends_at: Option<String>,
        priority: i32,
    ) -> PyResult<PriceSchedule> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let schedule = commerce
            .price_schedules()
            .create(stateset_core::CreatePriceSchedule {
                name,
                code,
                currency: parse_currency_opt_py(currency)?,
                starts_at: parse_rfc3339_opt_py(starts_at, "starts_at")?,
                ends_at: parse_rfc3339_opt_py(ends_at, "ends_at")?,
                priority,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create price schedule: {}", e))
            })?;
        Ok(schedule.into())
    }

    /// Get a price schedule by ID.
    fn get(&self, id: String) -> PyResult<Option<PriceSchedule>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price schedule")?;
        let schedule = commerce
            .price_schedules()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get price schedule: {}", e)))?;
        Ok(schedule.map(Into::into))
    }

    /// Update a price schedule (partial).
    #[pyo3(signature = (id, name=None, code=None, starts_at=None, ends_at=None, is_active=None, priority=None))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        code: Option<String>,
        starts_at: Option<String>,
        ends_at: Option<String>,
        is_active: Option<bool>,
        priority: Option<i32>,
    ) -> PyResult<PriceSchedule> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price schedule")?;
        let schedule = commerce
            .price_schedules()
            .update(
                uuid.into(),
                stateset_core::UpdatePriceSchedule {
                    name,
                    code,
                    starts_at: parse_rfc3339_opt_py(starts_at, "starts_at")?,
                    ends_at: parse_rfc3339_opt_py(ends_at, "ends_at")?,
                    is_active,
                    priority,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update price schedule: {}", e))
            })?;
        Ok(schedule.into())
    }

    /// List price schedules matching the filter.
    #[pyo3(signature = (is_active=None, limit=None, offset=None))]
    fn list(
        &self,
        is_active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<PriceSchedule>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let schedules = commerce
            .price_schedules()
            .list(stateset_core::PriceScheduleFilter { is_active, limit, offset })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list price schedules: {}", e))
            })?;
        Ok(schedules.into_iter().map(Into::into).collect())
    }

    /// Delete a price schedule and its entries.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price schedule")?;
        commerce.price_schedules().delete(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete price schedule: {}", e))
        })?;
        Ok(())
    }

    /// Upsert a per-product scheduled price (exact decimal string).
    fn set_entry(
        &self,
        id: String,
        product_id: String,
        price: String,
    ) -> PyResult<PriceScheduleEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price schedule")?;
        let product_uuid = parse_uuid_str_py(&product_id, "product")?;
        let entry = commerce
            .price_schedules()
            .set_entry(uuid.into(), product_uuid.into(), parse_decimal_py(&price, "price")?)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to set price schedule entry: {}", e))
            })?;
        Ok(entry.into())
    }

    /// Remove a per-product entry.
    fn delete_entry(&self, id: String, product_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price schedule")?;
        let product_uuid = parse_uuid_str_py(&product_id, "product")?;
        commerce.price_schedules().delete_entry(uuid.into(), product_uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete price schedule entry: {}", e))
        })?;
        Ok(())
    }

    /// List per-product entries for a schedule.
    fn list_entries(&self, id: String) -> PyResult<Vec<PriceScheduleEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "price schedule")?;
        let entries = commerce.price_schedules().list_entries(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list price schedule entries: {}", e))
        })?;
        Ok(entries.into_iter().map(Into::into).collect())
    }

    /// Resolve the effective scheduled price for a product at an instant
    /// (`at` is an RFC 3339 timestamp; defaults to now). Returns an exact
    /// decimal string, or None when no schedule applies.
    #[pyo3(signature = (product_id, at=None))]
    fn resolve_price(&self, product_id: String, at: Option<String>) -> PyResult<Option<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let product_uuid = parse_uuid_str_py(&product_id, "product")?;
        let at = parse_rfc3339_opt_py(at, "at")?.unwrap_or_else(chrono::Utc::now);
        let price =
            commerce.price_schedules().resolve_price(product_uuid.into(), at).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to resolve scheduled price: {}", e))
            })?;
        Ok(price.map(|p| p.to_string()))
    }
}
