#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Shipping zones  (geographic zones + zone shipping methods and rates)
// ============================================================================

/// A geographic shipping zone.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ShippingZone {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) countries: Vec<String>,
    #[pyo3(get)]
    pub(crate) regions: Vec<String>,
    #[pyo3(get)]
    pub(crate) postal_codes: Vec<String>,
    #[pyo3(get)]
    pub(crate) priority: i32,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) created_at: String,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::ShippingZone> for ShippingZone {
    fn from(z: stateset_core::ShippingZone) -> Self {
        Self {
            id: z.id.to_string(),
            name: z.name,
            countries: z.countries,
            regions: z.regions,
            postal_codes: z.postal_codes,
            priority: z.priority,
            is_active: z.is_active,
            created_at: z.created_at.to_rfc3339(),
            updated_at: z.updated_at.to_rfc3339(),
        }
    }
}

/// A conditional rate tier on a zone shipping method. Money and weight values
/// are exact decimal strings.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct ShippingCondition {
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) min_weight: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) max_weight: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) min_price: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) max_price: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) rate: String,
}

#[pymethods]
impl ShippingCondition {
    #[new]
    #[pyo3(signature = (rate, min_weight=None, max_weight=None, min_price=None, max_price=None))]
    fn new(
        rate: String,
        min_weight: Option<String>,
        max_weight: Option<String>,
        min_price: Option<String>,
        max_price: Option<String>,
    ) -> Self {
        Self { min_weight, max_weight, min_price, max_price, rate }
    }
}

impl From<stateset_core::ShippingCondition> for ShippingCondition {
    fn from(c: stateset_core::ShippingCondition) -> Self {
        Self {
            min_weight: c.min_weight.map(|d| d.to_string()),
            max_weight: c.max_weight.map(|d| d.to_string()),
            min_price: c.min_price.map(|d| d.to_string()),
            max_price: c.max_price.map(|d| d.to_string()),
            rate: c.rate.to_string(),
        }
    }
}

/// A shipping method configured within a zone. Money values are exact decimal
/// strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ZoneShippingMethod {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) zone_id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) carrier: Option<String>,
    /// flat, weight_based, price_based, calculated, free
    #[pyo3(get)]
    pub(crate) method_type: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) base_rate: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) min_delivery_days: Option<i32>,
    #[pyo3(get)]
    pub(crate) max_delivery_days: Option<i32>,
    #[pyo3(get)]
    pub(crate) conditions: Vec<ShippingCondition>,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) created_at: String,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::ZoneShippingMethod> for ZoneShippingMethod {
    fn from(m: stateset_core::ZoneShippingMethod) -> Self {
        Self {
            id: m.id.to_string(),
            zone_id: m.zone_id.to_string(),
            name: m.name,
            carrier: m.carrier,
            method_type: format!("{}", m.method_type),
            base_rate: m.base_rate.to_string(),
            currency: m.currency.to_string(),
            min_delivery_days: m.min_delivery_days,
            max_delivery_days: m.max_delivery_days,
            conditions: m.conditions.into_iter().map(Into::into).collect(),
            is_active: m.is_active,
            created_at: m.created_at.to_rfc3339(),
            updated_at: m.updated_at.to_rfc3339(),
        }
    }
}

/// A calculated shipping rate for a destination. Money values are exact
/// decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ZoneShippingRate {
    #[pyo3(get)]
    pub(crate) method_id: String,
    #[pyo3(get)]
    pub(crate) method_name: String,
    #[pyo3(get)]
    pub(crate) carrier: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) rate: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) min_delivery_days: Option<i32>,
    #[pyo3(get)]
    pub(crate) max_delivery_days: Option<i32>,
}

impl From<stateset_core::ZoneShippingRate> for ZoneShippingRate {
    fn from(r: stateset_core::ZoneShippingRate) -> Self {
        Self {
            method_id: r.method_id.to_string(),
            method_name: r.method_name,
            carrier: r.carrier,
            rate: r.rate.to_string(),
            currency: r.currency.to_string(),
            min_delivery_days: r.min_delivery_days,
            max_delivery_days: r.max_delivery_days,
        }
    }
}

fn parse_shipping_method_type_py(s: &str) -> PyResult<stateset_core::ShippingMethodType> {
    s.parse::<stateset_core::ShippingMethodType>()
        .map_err(|_| PyValueError::new_err(format!("Invalid shipping method type: {s}")))
}

fn parse_currency_required_py(s: &str) -> PyResult<CurrencyCode> {
    s.parse::<CurrencyCode>().map_err(|_| PyValueError::new_err("Invalid currency code"))
}

fn build_shipping_conditions_py(
    conditions: Option<Vec<ShippingCondition>>,
) -> PyResult<Vec<stateset_core::ShippingCondition>> {
    conditions
        .unwrap_or_default()
        .into_iter()
        .map(|c| -> PyResult<stateset_core::ShippingCondition> {
            Ok(stateset_core::ShippingCondition {
                min_weight: parse_optional_decimal_py(c.min_weight, "min_weight")?,
                max_weight: parse_optional_decimal_py(c.max_weight, "max_weight")?,
                min_price: parse_optional_decimal_py(c.min_price, "min_price")?,
                max_price: parse_optional_decimal_py(c.max_price, "max_price")?,
                rate: parse_decimal_py(&c.rate, "rate")?,
            })
        })
        .collect()
}

/// Shipping zone and zone-method operations.
#[pyclass]
pub struct ShippingZones {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl ShippingZones {
    /// Whether the shipping-zones backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.shipping_zones().is_supported())
    }

    /// Create a shipping zone.
    #[pyo3(signature = (name, countries=None, regions=None, postal_codes=None, priority=None))]
    fn create(
        &self,
        name: String,
        countries: Option<Vec<String>>,
        regions: Option<Vec<String>>,
        postal_codes: Option<Vec<String>>,
        priority: Option<i32>,
    ) -> PyResult<ShippingZone> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let zone = commerce
            .shipping_zones()
            .create(stateset_core::CreateShippingZone {
                name,
                countries: countries.unwrap_or_default(),
                regions: regions.unwrap_or_default(),
                postal_codes: postal_codes.unwrap_or_default(),
                priority,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create shipping zone: {}", e))
            })?;
        Ok(zone.into())
    }

    /// Get a shipping zone by ID.
    fn get(&self, id: String) -> PyResult<Option<ShippingZone>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "shipping_zone")?;
        let zone = commerce
            .shipping_zones()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get shipping zone: {}", e)))?;
        Ok(zone.map(Into::into))
    }

    /// Update a shipping zone.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        id,
        name=None,
        countries=None,
        regions=None,
        postal_codes=None,
        priority=None,
        is_active=None,
    ))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        countries: Option<Vec<String>>,
        regions: Option<Vec<String>>,
        postal_codes: Option<Vec<String>>,
        priority: Option<i32>,
        is_active: Option<bool>,
    ) -> PyResult<ShippingZone> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "shipping_zone")?;
        let zone = commerce
            .shipping_zones()
            .update(
                uuid.into(),
                stateset_core::UpdateShippingZone {
                    name,
                    countries,
                    regions,
                    postal_codes,
                    priority,
                    is_active,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update shipping zone: {}", e))
            })?;
        Ok(zone.into())
    }

    /// List shipping zones matching the filter.
    #[pyo3(signature = (country=None, is_active=None, limit=None, offset=None))]
    fn list(
        &self,
        country: Option<String>,
        is_active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<ShippingZone>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let zones = commerce
            .shipping_zones()
            .list(stateset_core::ShippingZoneFilter { country, is_active, limit, offset })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list shipping zones: {}", e))
            })?;
        Ok(zones.into_iter().map(Into::into).collect())
    }

    /// Delete a shipping zone.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "shipping_zone")?;
        commerce
            .shipping_zones()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete shipping zone: {}", e)))
    }

    /// Find zones whose geographic criteria match a destination.
    #[pyo3(signature = (country, region=None, postal_code=None))]
    fn find_matching_zones(
        &self,
        country: String,
        region: Option<String>,
        postal_code: Option<String>,
    ) -> PyResult<Vec<ShippingZone>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let zones = commerce
            .shipping_zones()
            .find_matching_zones(&country, region.as_deref(), postal_code.as_deref())
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to find matching zones: {}", e))
            })?;
        Ok(zones.into_iter().map(Into::into).collect())
    }

    /// Create a shipping method within a zone.
    ///
    /// `method_type` is one of flat, weight_based, price_based, calculated, free.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        zone_id,
        name,
        method_type,
        base_rate,
        currency,
        carrier=None,
        min_delivery_days=None,
        max_delivery_days=None,
        conditions=None,
    ))]
    fn create_method(
        &self,
        zone_id: String,
        name: String,
        method_type: String,
        base_rate: String,
        currency: String,
        carrier: Option<String>,
        min_delivery_days: Option<i32>,
        max_delivery_days: Option<i32>,
        conditions: Option<Vec<ShippingCondition>>,
    ) -> PyResult<ZoneShippingMethod> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let method = commerce
            .shipping_zones()
            .create_method(stateset_core::CreateZoneShippingMethod {
                zone_id: parse_uuid_str(&zone_id, "zone_id")?.into(),
                name,
                carrier,
                method_type: parse_shipping_method_type_py(&method_type)?,
                base_rate: parse_decimal_py(&base_rate, "base_rate")?,
                currency: parse_currency_required_py(&currency)?,
                min_delivery_days,
                max_delivery_days,
                conditions: build_shipping_conditions_py(conditions)?,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create shipping method: {}", e))
            })?;
        Ok(method.into())
    }

    /// Get a shipping method by ID.
    fn get_method(&self, id: String) -> PyResult<Option<ZoneShippingMethod>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "shipping_method")?;
        let method = commerce.shipping_zones().get_method(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get shipping method: {}", e))
        })?;
        Ok(method.map(Into::into))
    }

    /// List shipping methods matching the filter.
    #[pyo3(signature = (
        zone_id=None,
        carrier=None,
        method_type=None,
        is_active=None,
        limit=None,
        offset=None,
    ))]
    fn list_methods(
        &self,
        zone_id: Option<String>,
        carrier: Option<String>,
        method_type: Option<String>,
        is_active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<ZoneShippingMethod>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::ZoneShippingMethodFilter {
            zone_id: parse_optional_uuid_py(zone_id, "zone_id")?.map(Into::into),
            carrier,
            method_type: method_type.as_deref().map(parse_shipping_method_type_py).transpose()?,
            is_active,
            limit,
            offset,
        };
        let methods = commerce.shipping_zones().list_methods(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list shipping methods: {}", e))
        })?;
        Ok(methods.into_iter().map(Into::into).collect())
    }

    /// Delete a shipping method.
    fn delete_method(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "shipping_method")?;
        commerce.shipping_zones().delete_method(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete shipping method: {}", e))
        })
    }

    /// Calculate available shipping rates for a destination.
    #[pyo3(signature = (country, currency, region=None, postal_code=None, weight=None, order_total=None))]
    fn calculate_rates(
        &self,
        country: String,
        currency: String,
        region: Option<String>,
        postal_code: Option<String>,
        weight: Option<String>,
        order_total: Option<String>,
    ) -> PyResult<Vec<ZoneShippingRate>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rates = commerce
            .shipping_zones()
            .calculate_rates(stateset_core::ZoneShippingRateRequest {
                country,
                region,
                postal_code,
                weight: parse_optional_decimal_py(weight, "weight")?,
                order_total: parse_optional_decimal_py(order_total, "order_total")?,
                currency: parse_currency_required_py(&currency)?,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to calculate shipping rates: {}", e))
            })?;
        Ok(rates.into_iter().map(Into::into).collect())
    }
}
