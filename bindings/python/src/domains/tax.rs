#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Tax API
// ============================================================================

/// Tax jurisdiction data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TaxJurisdiction {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) parent_id: Option<String>,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) code: String,
    #[pyo3(get)]
    pub(crate) level: String,
    #[pyo3(get)]
    pub(crate) country_code: String,
    #[pyo3(get)]
    pub(crate) state_code: Option<String>,
    #[pyo3(get)]
    pub(crate) county: Option<String>,
    #[pyo3(get)]
    pub(crate) city: Option<String>,
    #[pyo3(get)]
    pub(crate) postal_codes: Vec<String>,
    #[pyo3(get)]
    pub(crate) active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::TaxJurisdiction> for TaxJurisdiction {
    fn from(j: stateset_core::TaxJurisdiction) -> Self {
        Self {
            id: j.id.to_string(),
            parent_id: j.parent_id.map(|u| u.to_string()),
            name: j.name,
            code: j.code,
            level: format!("{:?}", j.level).to_lowercase(),
            country_code: j.country_code,
            state_code: j.state_code,
            county: j.county,
            city: j.city,
            postal_codes: j.postal_codes,
            active: j.active,
            created_at: j.created_at.to_rfc3339(),
            updated_at: j.updated_at.to_rfc3339(),
        }
    }
}

/// Tax rate data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TaxRate {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) jurisdiction_id: String,
    #[pyo3(get)]
    pub(crate) tax_type: String,
    #[pyo3(get)]
    pub(crate) product_category: String,
    #[pyo3(get)]
    pub(crate) rate: f64,
    #[pyo3(get)]
    pub(crate) rate_exact: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) is_compound: bool,
    #[pyo3(get)]
    pub(crate) priority: i32,
    #[pyo3(get)]
    pub(crate) effective_from: String,
    #[pyo3(get)]
    pub(crate) effective_to: Option<String>,
    #[pyo3(get)]
    pub(crate) active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl TryFrom<stateset_core::TaxRate> for TaxRate {
    type Error = PyErr;

    fn try_from(r: stateset_core::TaxRate) -> PyResult<Self> {
        let rate_exact = r.rate.to_string();
        Ok(Self {
            id: r.id.to_string(),
            jurisdiction_id: r.jurisdiction_id.to_string(),
            tax_type: r.tax_type.as_str().to_string(),
            product_category: r.product_category.as_str().to_string(),
            rate: to_f64_result(r.rate, "tax rate")?,
            rate_exact,
            name: r.name,
            description: r.description,
            is_compound: r.is_compound,
            priority: r.priority,
            effective_from: r.effective_from.to_string(),
            effective_to: r.effective_to.map(|d| d.to_string()),
            active: r.active,
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
        })
    }
}

/// Tax exemption data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TaxExemption {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) exemption_type: String,
    #[pyo3(get)]
    pub(crate) certificate_number: Option<String>,
    #[pyo3(get)]
    pub(crate) issuing_authority: Option<String>,
    #[pyo3(get)]
    pub(crate) jurisdiction_ids: Vec<String>,
    #[pyo3(get)]
    pub(crate) exempt_categories: Vec<String>,
    #[pyo3(get)]
    pub(crate) effective_from: String,
    #[pyo3(get)]
    pub(crate) expires_at: Option<String>,
    #[pyo3(get)]
    pub(crate) verified: bool,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::TaxExemption> for TaxExemption {
    fn from(e: stateset_core::TaxExemption) -> Self {
        Self {
            id: e.id.to_string(),
            customer_id: e.customer_id.to_string(),
            exemption_type: format!("{:?}", e.exemption_type).to_lowercase(),
            certificate_number: e.certificate_number,
            issuing_authority: e.issuing_authority,
            jurisdiction_ids: e.jurisdiction_ids.iter().map(|u| u.to_string()).collect(),
            exempt_categories: e.exempt_categories.iter().map(|c| c.as_str().to_string()).collect(),
            effective_from: e.effective_from.to_string(),
            expires_at: e.expires_at.map(|d| d.to_string()),
            verified: e.verified,
            notes: e.notes,
            active: e.active,
            created_at: e.created_at.to_rfc3339(),
            updated_at: e.updated_at.to_rfc3339(),
        }
    }
}

/// Tax settings data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TaxSettings {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) enabled: bool,
    #[pyo3(get)]
    pub(crate) calculation_method: String,
    #[pyo3(get)]
    pub(crate) compound_method: String,
    #[pyo3(get)]
    pub(crate) tax_shipping: bool,
    #[pyo3(get)]
    pub(crate) tax_handling: bool,
    #[pyo3(get)]
    pub(crate) tax_gift_wrap: bool,
    #[pyo3(get)]
    pub(crate) default_product_category: String,
    #[pyo3(get)]
    pub(crate) rounding_mode: String,
    #[pyo3(get)]
    pub(crate) decimal_places: i32,
    #[pyo3(get)]
    pub(crate) validate_addresses: bool,
    #[pyo3(get)]
    pub(crate) tax_provider: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::TaxSettings> for TaxSettings {
    fn from(s: stateset_core::TaxSettings) -> Self {
        Self {
            id: s.id.to_string(),
            enabled: s.enabled,
            calculation_method: format!("{:?}", s.calculation_method).to_lowercase(),
            compound_method: format!("{:?}", s.compound_method).to_lowercase(),
            tax_shipping: s.tax_shipping,
            tax_handling: s.tax_handling,
            tax_gift_wrap: s.tax_gift_wrap,
            default_product_category: s.default_product_category.as_str().to_string(),
            rounding_mode: s.rounding_mode,
            decimal_places: s.decimal_places,
            validate_addresses: s.validate_addresses,
            tax_provider: s.tax_provider,
            created_at: s.created_at.to_rfc3339(),
            updated_at: s.updated_at.to_rfc3339(),
        }
    }
}

/// Tax calculation line item input.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct TaxLineItemInput {
    #[pyo3(get, set)]
    pub(crate) id: String,
    #[pyo3(get, set)]
    pub(crate) quantity: f64,
    #[pyo3(get, set)]
    pub(crate) unit_price: f64,
    #[pyo3(get, set)]
    pub(crate) discount_amount: f64,
    #[pyo3(get, set)]
    pub(crate) tax_category: Option<String>,
    #[pyo3(get, set)]
    pub(crate) sku: Option<String>,
    #[pyo3(get, set)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) tax_code: Option<String>,
    #[pyo3(get, set)]
    pub(crate) description: Option<String>,
}

#[pymethods]
impl TaxLineItemInput {
    #[new]
    #[pyo3(signature = (id, quantity, unit_price, discount_amount=0.0, tax_category=None, sku=None, product_id=None, tax_code=None, description=None))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: String,
        quantity: f64,
        unit_price: f64,
        discount_amount: f64,
        tax_category: Option<String>,
        sku: Option<String>,
        product_id: Option<String>,
        tax_code: Option<String>,
        description: Option<String>,
    ) -> Self {
        Self {
            id,
            quantity,
            unit_price,
            discount_amount,
            tax_category,
            sku,
            product_id,
            tax_code,
            description,
        }
    }
}

/// Tax calculation result.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TaxCalculationResult {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) total_tax: f64,
    #[pyo3(get)]
    pub(crate) total_tax_exact: String,
    #[pyo3(get)]
    pub(crate) subtotal: f64,
    #[pyo3(get)]
    pub(crate) subtotal_exact: String,
    #[pyo3(get)]
    pub(crate) total: f64,
    #[pyo3(get)]
    pub(crate) total_exact: String,
    #[pyo3(get)]
    pub(crate) shipping_tax: f64,
    #[pyo3(get)]
    pub(crate) shipping_tax_exact: String,
    #[pyo3(get)]
    pub(crate) exemptions_applied: bool,
    #[pyo3(get)]
    pub(crate) calculated_at: String,
    #[pyo3(get)]
    pub(crate) is_estimate: bool,
}

impl TryFrom<stateset_core::TaxCalculationResult> for TaxCalculationResult {
    type Error = PyErr;

    fn try_from(r: stateset_core::TaxCalculationResult) -> PyResult<Self> {
        let total_tax_exact = r.total_tax.to_string();
        let subtotal_exact = r.subtotal.to_string();
        let total_exact = r.total.to_string();
        let shipping_tax_exact = r.shipping_tax.to_string();
        Ok(Self {
            id: r.id.to_string(),
            total_tax: to_f64_result(r.total_tax, "tax calculation total tax")?,
            total_tax_exact,
            subtotal: to_f64_result(r.subtotal, "tax calculation subtotal")?,
            subtotal_exact,
            total: to_f64_result(r.total, "tax calculation total")?,
            total_exact,
            shipping_tax: to_f64_result(r.shipping_tax, "tax calculation shipping tax")?,
            shipping_tax_exact,
            exemptions_applied: r.exemptions_applied,
            calculated_at: r.calculated_at.to_rfc3339(),
            is_estimate: r.is_estimate,
        })
    }
}

/// US state tax info.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct UsStateTaxInfo {
    #[pyo3(get)]
    pub(crate) state_code: String,
    #[pyo3(get)]
    pub(crate) state_name: String,
    #[pyo3(get)]
    pub(crate) state_rate: f64,
    #[pyo3(get)]
    pub(crate) state_rate_exact: String,
    #[pyo3(get)]
    pub(crate) has_local_taxes: bool,
    #[pyo3(get)]
    pub(crate) origin_based: bool,
    #[pyo3(get)]
    pub(crate) tax_shipping: bool,
    #[pyo3(get)]
    pub(crate) tax_clothing: bool,
    #[pyo3(get)]
    pub(crate) tax_food: bool,
    #[pyo3(get)]
    pub(crate) tax_digital: bool,
}

impl TryFrom<stateset_core::UsStateTaxInfo> for UsStateTaxInfo {
    type Error = PyErr;

    fn try_from(i: stateset_core::UsStateTaxInfo) -> PyResult<Self> {
        let state_rate_exact = i.state_rate.to_string();
        Ok(Self {
            state_code: i.state_code,
            state_name: i.state_name,
            state_rate: to_f64_result(i.state_rate, "US state tax rate")?,
            state_rate_exact,
            has_local_taxes: i.has_local_taxes,
            origin_based: i.origin_based,
            tax_shipping: i.tax_shipping,
            tax_clothing: i.tax_clothing,
            tax_food: i.tax_food,
            tax_digital: i.tax_digital,
        })
    }
}

/// EU VAT info.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct EuVatInfo {
    #[pyo3(get)]
    pub(crate) country_code: String,
    #[pyo3(get)]
    pub(crate) country_name: String,
    #[pyo3(get)]
    pub(crate) standard_rate: f64,
    #[pyo3(get)]
    pub(crate) standard_rate_exact: String,
    #[pyo3(get)]
    pub(crate) reduced_rate: Option<f64>,
    #[pyo3(get)]
    pub(crate) reduced_rate_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) super_reduced_rate: Option<f64>,
    #[pyo3(get)]
    pub(crate) super_reduced_rate_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) parking_rate: Option<f64>,
    #[pyo3(get)]
    pub(crate) parking_rate_exact: Option<String>,
}

impl TryFrom<stateset_core::EuVatInfo> for EuVatInfo {
    type Error = PyErr;

    fn try_from(i: stateset_core::EuVatInfo) -> PyResult<Self> {
        let standard_rate_exact = i.standard_rate.to_string();
        let reduced_rate_exact = i.reduced_rate.map(|value| value.to_string());
        let super_reduced_rate_exact = i.super_reduced_rate.map(|value| value.to_string());
        let parking_rate_exact = i.parking_rate.map(|value| value.to_string());
        Ok(Self {
            country_code: i.country_code,
            country_name: i.country_name,
            standard_rate: to_f64_result(i.standard_rate, "EU VAT standard rate")?,
            standard_rate_exact,
            reduced_rate: optional_to_f64_result(i.reduced_rate, "EU VAT reduced rate")?,
            reduced_rate_exact,
            super_reduced_rate: optional_to_f64_result(
                i.super_reduced_rate,
                "EU VAT super reduced rate",
            )?,
            super_reduced_rate_exact,
            parking_rate: optional_to_f64_result(i.parking_rate, "EU VAT parking rate")?,
            parking_rate_exact,
        })
    }
}

/// Canadian tax info.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CanadianTaxInfo {
    #[pyo3(get)]
    pub(crate) province_code: String,
    #[pyo3(get)]
    pub(crate) province_name: String,
    #[pyo3(get)]
    pub(crate) gst_rate: f64,
    #[pyo3(get)]
    pub(crate) gst_rate_exact: String,
    #[pyo3(get)]
    pub(crate) pst_rate: Option<f64>,
    #[pyo3(get)]
    pub(crate) pst_rate_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) hst_rate: Option<f64>,
    #[pyo3(get)]
    pub(crate) hst_rate_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) qst_rate: Option<f64>,
    #[pyo3(get)]
    pub(crate) qst_rate_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) total_rate: f64,
    #[pyo3(get)]
    pub(crate) total_rate_exact: String,
}

impl TryFrom<stateset_core::CanadianTaxInfo> for CanadianTaxInfo {
    type Error = PyErr;

    fn try_from(i: stateset_core::CanadianTaxInfo) -> PyResult<Self> {
        let gst_rate_exact = i.gst_rate.to_string();
        let pst_rate_exact = i.pst_rate.map(|value| value.to_string());
        let hst_rate_exact = i.hst_rate.map(|value| value.to_string());
        let qst_rate_exact = i.qst_rate.map(|value| value.to_string());
        let total_rate_exact = i.total_rate.to_string();
        Ok(Self {
            province_code: i.province_code,
            province_name: i.province_name,
            gst_rate: to_f64_result(i.gst_rate, "Canadian tax GST rate")?,
            gst_rate_exact,
            pst_rate: optional_to_f64_result(i.pst_rate, "Canadian tax PST rate")?,
            pst_rate_exact,
            hst_rate: optional_to_f64_result(i.hst_rate, "Canadian tax HST rate")?,
            hst_rate_exact,
            qst_rate: optional_to_f64_result(i.qst_rate, "Canadian tax QST rate")?,
            qst_rate_exact,
            total_rate: to_f64_result(i.total_rate, "Canadian tax total rate")?,
            total_rate_exact,
        })
    }
}

// --- Helper Functions ---

fn parse_tax_type(s: &str) -> PyResult<stateset_core::TaxType> {
    match s.to_lowercase().as_str() {
        "sales_tax" => Ok(stateset_core::TaxType::SalesTax),
        "vat" => Ok(stateset_core::TaxType::Vat),
        "gst" => Ok(stateset_core::TaxType::Gst),
        "hst" => Ok(stateset_core::TaxType::Hst),
        "pst" => Ok(stateset_core::TaxType::Pst),
        "qst" => Ok(stateset_core::TaxType::Qst),
        "consumption_tax" => Ok(stateset_core::TaxType::ConsumptionTax),
        "custom" => Ok(stateset_core::TaxType::Custom),
        other => Err(unknown_variant(
            "tax_type",
            other,
            &["sales_tax", "vat", "gst", "hst", "pst", "qst", "consumption_tax", "custom"],
        )),
    }
}

fn parse_product_tax_category(s: &str) -> PyResult<stateset_core::ProductTaxCategory> {
    match s.to_lowercase().as_str() {
        "standard" => Ok(stateset_core::ProductTaxCategory::Standard),
        "reduced" => Ok(stateset_core::ProductTaxCategory::Reduced),
        "super_reduced" => Ok(stateset_core::ProductTaxCategory::SuperReduced),
        "zero_rated" => Ok(stateset_core::ProductTaxCategory::ZeroRated),
        "exempt" => Ok(stateset_core::ProductTaxCategory::Exempt),
        "digital" => Ok(stateset_core::ProductTaxCategory::Digital),
        "clothing" => Ok(stateset_core::ProductTaxCategory::Clothing),
        "food" => Ok(stateset_core::ProductTaxCategory::Food),
        "prepared_food" => Ok(stateset_core::ProductTaxCategory::PreparedFood),
        "medical" => Ok(stateset_core::ProductTaxCategory::Medical),
        "educational" => Ok(stateset_core::ProductTaxCategory::Educational),
        "luxury" => Ok(stateset_core::ProductTaxCategory::Luxury),
        other => Err(unknown_variant(
            "product_category",
            other,
            &[
                "standard",
                "reduced",
                "super_reduced",
                "zero_rated",
                "exempt",
                "digital",
                "clothing",
                "food",
                "prepared_food",
                "medical",
                "educational",
                "luxury",
            ],
        )),
    }
}

fn parse_jurisdiction_level(s: &str) -> PyResult<stateset_core::JurisdictionLevel> {
    match s.to_lowercase().as_str() {
        "country" => Ok(stateset_core::JurisdictionLevel::Country),
        "state" => Ok(stateset_core::JurisdictionLevel::State),
        "county" => Ok(stateset_core::JurisdictionLevel::County),
        "city" => Ok(stateset_core::JurisdictionLevel::City),
        "district" => Ok(stateset_core::JurisdictionLevel::District),
        "special" => Ok(stateset_core::JurisdictionLevel::Special),
        other => Err(unknown_variant(
            "level",
            other,
            &["country", "state", "county", "city", "district", "special"],
        )),
    }
}

fn parse_exemption_type(s: &str) -> PyResult<stateset_core::ExemptionType> {
    match s.to_lowercase().as_str() {
        "resale" => Ok(stateset_core::ExemptionType::Resale),
        "non_profit" | "nonprofit" => Ok(stateset_core::ExemptionType::NonProfit),
        "government" => Ok(stateset_core::ExemptionType::Government),
        "educational" => Ok(stateset_core::ExemptionType::Educational),
        "religious" => Ok(stateset_core::ExemptionType::Religious),
        "medical" => Ok(stateset_core::ExemptionType::Medical),
        "manufacturing" => Ok(stateset_core::ExemptionType::Manufacturing),
        "agricultural" => Ok(stateset_core::ExemptionType::Agricultural),
        "export" => Ok(stateset_core::ExemptionType::Export),
        "diplomatic" => Ok(stateset_core::ExemptionType::Diplomatic),
        "other" => Ok(stateset_core::ExemptionType::Other),
        other => Err(unknown_variant(
            "exemption_type",
            other,
            &[
                "resale",
                "non_profit",
                "nonprofit",
                "government",
                "educational",
                "religious",
                "medical",
                "manufacturing",
                "agricultural",
                "export",
                "diplomatic",
                "other",
            ],
        )),
    }
}

/// Tax operations API.
#[pyclass]
pub struct TaxApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl TaxApi {
    // ========================================================================
    // Jurisdiction Operations
    // ========================================================================

    /// Create a tax jurisdiction.
    #[pyo3(signature = (name, code, country_code, parent_id=None, level=None, state_code=None, county=None, city=None, postal_codes=None))]
    fn create_jurisdiction(
        &self,
        name: String,
        code: String,
        country_code: String,
        parent_id: Option<String>,
        level: Option<String>,
        state_code: Option<String>,
        county: Option<String>,
        city: Option<String>,
        postal_codes: Option<Vec<String>>,
    ) -> PyResult<TaxJurisdiction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let create = stateset_core::CreateTaxJurisdiction {
            parent_id: parse_optional_uuid(parent_id.as_deref(), "parent_id")?,
            name,
            code,
            level: level.as_deref().map(parse_jurisdiction_level).transpose()?.unwrap_or_default(),
            country_code,
            state_code,
            county,
            city,
            postal_codes: postal_codes.unwrap_or_default(),
        };

        let jurisdiction = commerce.tax().create_jurisdiction(create).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to create jurisdiction: {}", e))
        })?;

        Ok(jurisdiction.into())
    }

    /// Get a jurisdiction by ID.
    fn get_jurisdiction(&self, id: String) -> PyResult<Option<TaxJurisdiction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let jurisdiction = commerce
            .tax()
            .get_jurisdiction(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get jurisdiction: {}", e)))?;

        Ok(jurisdiction.map(|j| j.into()))
    }

    /// Get a jurisdiction by code.
    fn get_jurisdiction_by_code(&self, code: String) -> PyResult<Option<TaxJurisdiction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let jurisdiction = commerce
            .tax()
            .get_jurisdiction_by_code(&code)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get jurisdiction: {}", e)))?;

        Ok(jurisdiction.map(|j| j.into()))
    }

    /// List jurisdictions.
    #[pyo3(signature = (country_code=None, state_code=None, level=None, active_only=None))]
    fn list_jurisdictions(
        &self,
        country_code: Option<String>,
        state_code: Option<String>,
        level: Option<String>,
        active_only: Option<bool>,
    ) -> PyResult<Vec<TaxJurisdiction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let filter = stateset_core::TaxJurisdictionFilter {
            country_code,
            state_code,
            level: level.as_deref().map(parse_jurisdiction_level).transpose()?,
            active_only: active_only.unwrap_or(false),
            ..Default::default()
        };

        let jurisdictions = commerce
            .tax()
            .list_jurisdictions(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list jurisdictions: {}", e)))?;

        Ok(jurisdictions.into_iter().map(|j| j.into()).collect())
    }

    // ========================================================================
    // Tax Rate Operations
    // ========================================================================

    /// Create a tax rate.
    #[pyo3(signature = (jurisdiction_id, rate, name, effective_from, tax_type=None, product_category=None, description=None, is_compound=None, priority=None, effective_to=None))]
    fn create_rate(
        &self,
        jurisdiction_id: String,
        rate: f64,
        name: String,
        effective_from: String,
        tax_type: Option<String>,
        product_category: Option<String>,
        description: Option<String>,
        is_compound: Option<bool>,
        priority: Option<i32>,
        effective_to: Option<String>,
    ) -> PyResult<TaxRate> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let jid = jurisdiction_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid jurisdiction UUID"))?;

        let eff_from = chrono::NaiveDate::parse_from_str(&effective_from, "%Y-%m-%d")
            .map_err(|e| PyRuntimeError::new_err(format!("Invalid date format: {}", e)))?;

        let create = stateset_core::CreateTaxRate {
            jurisdiction_id: jid,
            tax_type: tax_type.as_deref().map(parse_tax_type).transpose()?.unwrap_or_default(),
            product_category: product_category
                .as_deref()
                .map(parse_product_tax_category)
                .transpose()?
                .unwrap_or_default(),
            rate: decimal_from_f64(rate, "rate")?,
            name,
            description,
            is_compound: is_compound.unwrap_or(false),
            priority: priority.unwrap_or(0),
            threshold_min: None,
            threshold_max: None,
            fixed_amount: None,
            effective_from: eff_from,
            effective_to: parse_optional_date(effective_to.as_deref(), "effective_to")?,
        };

        let rate_result = commerce
            .tax()
            .create_rate(create)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create rate: {}", e)))?;

        convert_output(rate_result)
    }

    /// Get a rate by ID.
    fn get_rate(&self, id: String) -> PyResult<Option<TaxRate>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let rate = commerce
            .tax()
            .get_rate(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get rate: {}", e)))?;

        convert_optional_output(rate)
    }

    /// List tax rates.
    #[pyo3(signature = (jurisdiction_id=None, tax_type=None, product_category=None, active_only=None))]
    fn list_rates(
        &self,
        jurisdiction_id: Option<String>,
        tax_type: Option<String>,
        product_category: Option<String>,
        active_only: Option<bool>,
    ) -> PyResult<Vec<TaxRate>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let filter = stateset_core::TaxRateFilter {
            jurisdiction_id: parse_optional_uuid(jurisdiction_id.as_deref(), "jurisdiction_id")?,
            tax_type: tax_type.as_deref().map(parse_tax_type).transpose()?,
            product_category: product_category
                .as_deref()
                .map(parse_product_tax_category)
                .transpose()?,
            active_only: active_only.unwrap_or(false),
            effective_date: None,
            ..Default::default()
        };

        let rates = commerce
            .tax()
            .list_rates(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list rates: {}", e)))?;

        convert_outputs(rates)
    }

    // ========================================================================
    // Exemption Operations
    // ========================================================================

    /// Create a tax exemption.
    #[pyo3(signature = (customer_id, exemption_type, effective_from, certificate_number=None, issuing_authority=None, jurisdiction_ids=None, exempt_categories=None, expires_at=None, notes=None))]
    fn create_exemption(
        &self,
        customer_id: String,
        exemption_type: String,
        effective_from: String,
        certificate_number: Option<String>,
        issuing_authority: Option<String>,
        jurisdiction_ids: Option<Vec<String>>,
        exempt_categories: Option<Vec<String>>,
        expires_at: Option<String>,
        notes: Option<String>,
    ) -> PyResult<TaxExemption> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let cid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;

        let eff_from = chrono::NaiveDate::parse_from_str(&effective_from, "%Y-%m-%d")
            .map_err(|e| PyRuntimeError::new_err(format!("Invalid date format: {}", e)))?;

        let create = stateset_core::CreateTaxExemption {
            customer_id: cid,
            exemption_type: parse_exemption_type(&exemption_type)?,
            certificate_number,
            issuing_authority,
            jurisdiction_ids: parse_id_list(
                &jurisdiction_ids.unwrap_or_default(),
                "jurisdiction_ids",
            )?,
            exempt_categories: exempt_categories
                .unwrap_or_default()
                .into_iter()
                .map(|s| parse_product_tax_category(&s))
                .collect::<PyResult<Vec<_>>>()?,
            effective_from: eff_from,
            expires_at: parse_optional_date(expires_at.as_deref(), "expires_at")?,
            notes,
        };

        let exemption = commerce
            .tax()
            .create_exemption(create)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create exemption: {}", e)))?;

        Ok(exemption.into())
    }

    /// Get an exemption by ID.
    fn get_exemption(&self, id: String) -> PyResult<Option<TaxExemption>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let exemption = commerce
            .tax()
            .get_exemption(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get exemption: {}", e)))?;

        Ok(exemption.map(|e| e.into()))
    }

    /// Get exemptions for a customer.
    fn get_customer_exemptions(&self, customer_id: String) -> PyResult<Vec<TaxExemption>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = customer_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let exemptions = commerce
            .tax()
            .get_customer_exemptions(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get exemptions: {}", e)))?;

        Ok(exemptions.into_iter().map(|e| e.into()).collect())
    }

    /// Check if a customer is tax exempt.
    fn customer_is_exempt(&self, customer_id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = customer_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let is_exempt = commerce
            .tax()
            .customer_is_exempt(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to check exemption: {}", e)))?;

        Ok(is_exempt)
    }

    // ========================================================================
    // Settings Operations
    // ========================================================================

    /// Get tax settings.
    fn get_settings(&self) -> PyResult<TaxSettings> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let settings = commerce
            .tax()
            .get_settings()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get settings: {}", e)))?;

        Ok(settings.into())
    }

    /// Enable or disable tax calculation.
    fn set_enabled(&self, enabled: bool) -> PyResult<TaxSettings> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let settings = commerce
            .tax()
            .set_enabled(enabled)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update settings: {}", e)))?;

        Ok(settings.into())
    }

    /// Check if tax calculation is enabled.
    fn is_enabled(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let enabled = commerce
            .tax()
            .is_enabled()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to check settings: {}", e)))?;

        Ok(enabled)
    }

    /// Update store-level tax settings.
    #[pyo3(signature = (
        enabled=None,
        calculation_method=None,
        compound_method=None,
        tax_shipping=None,
        tax_handling=None,
        tax_gift_wrap=None,
        default_product_category=None,
        rounding_mode=None,
        decimal_places=None,
        validate_addresses=None,
        tax_provider=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn update_settings(
        &self,
        enabled: Option<bool>,
        calculation_method: Option<String>,
        compound_method: Option<String>,
        tax_shipping: Option<bool>,
        tax_handling: Option<bool>,
        tax_gift_wrap: Option<bool>,
        default_product_category: Option<String>,
        rounding_mode: Option<String>,
        decimal_places: Option<i32>,
        validate_addresses: Option<bool>,
        tax_provider: Option<String>,
    ) -> PyResult<TaxSettings> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let mut settings = commerce
            .tax()
            .get_settings()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to load tax settings: {}", e)))?;

        if let Some(v) = enabled {
            settings.enabled = v;
        }
        if let Some(m) = calculation_method.as_deref() {
            settings.calculation_method = m
                .parse::<stateset_core::TaxCalculationMethod>()
                .map_err(|_| PyValueError::new_err(format!("Invalid calculation_method: {m}")))?;
        }
        if let Some(m) = compound_method.as_deref() {
            settings.compound_method = m
                .parse::<stateset_core::TaxCompoundMethod>()
                .map_err(|_| PyValueError::new_err(format!("Invalid compound_method: {m}")))?;
        }
        if let Some(v) = tax_shipping {
            settings.tax_shipping = v;
        }
        if let Some(v) = tax_handling {
            settings.tax_handling = v;
        }
        if let Some(v) = tax_gift_wrap {
            settings.tax_gift_wrap = v;
        }
        if let Some(cat) = default_product_category.as_deref() {
            settings.default_product_category = parse_product_tax_category(cat)?;
        }
        if let Some(v) = rounding_mode {
            settings.rounding_mode = v;
        }
        if let Some(v) = decimal_places {
            settings.decimal_places = v;
        }
        if let Some(v) = validate_addresses {
            settings.validate_addresses = v;
        }
        if let Some(v) = tax_provider {
            settings.tax_provider = Some(v);
        }

        let updated = commerce.tax().update_settings(settings).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to update tax settings: {}", e))
        })?;

        Ok(updated.into())
    }

    // ========================================================================
    // Calculation Operations
    // ========================================================================

    /// Calculate tax for a set of line items and a shipping address.
    #[pyo3(signature = (
        line_items,
        country,
        state=None,
        city=None,
        postal_code=None,
        line1=None,
        line2=None,
        customer_id=None,
        shipping_amount=None,
        currency=None,
        transaction_date=None,
        prices_include_tax=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn calculate(
        &self,
        line_items: Vec<TaxLineItemInput>,
        country: String,
        state: Option<String>,
        city: Option<String>,
        postal_code: Option<String>,
        line1: Option<String>,
        line2: Option<String>,
        customer_id: Option<String>,
        shipping_amount: Option<f64>,
        currency: Option<String>,
        transaction_date: Option<String>,
        prices_include_tax: Option<bool>,
    ) -> PyResult<TaxCalculationResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let parsed_items = line_items
            .into_iter()
            .map(|item| {
                Ok(stateset_core::TaxLineItem {
                    id: item.id,
                    sku: item.sku,
                    product_id: parse_optional_uuid(item.product_id.as_deref(), "product_id")?
                        .map(Into::into),
                    quantity: decimal_from_f64(item.quantity, "quantity")?,
                    unit_price: decimal_from_f64(item.unit_price, "unit_price")?,
                    discount_amount: decimal_from_f64(item.discount_amount, "discount_amount")?,
                    tax_category: item
                        .tax_category
                        .as_deref()
                        .map(parse_product_tax_category)
                        .transpose()?
                        .unwrap_or_default(),
                    tax_code: item.tax_code,
                    description: item.description,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;

        let request = stateset_core::TaxCalculationRequest {
            line_items: parsed_items,
            shipping_address: stateset_core::TaxAddress {
                line1,
                line2,
                city,
                state,
                postal_code,
                country,
            },
            billing_address: None,
            customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?,
            shipping_amount: optional_decimal_from_f64(shipping_amount, "shipping_amount")?,
            currency: parse_optional_currency(currency.as_deref(), "currency")?
                .unwrap_or(CurrencyCode::USD),
            transaction_date: parse_optional_date(transaction_date.as_deref(), "transaction_date")?,
            prices_include_tax: prices_include_tax.unwrap_or(false),
        };

        let result = commerce
            .tax()
            .calculate(request)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to calculate tax: {}", e)))?;

        convert_output(result)
    }

    /// Calculate tax amount for a single line item and destination address.
    #[pyo3(signature = (unit_price, quantity, country, category=None, state=None, city=None, postal_code=None))]
    #[allow(clippy::too_many_arguments)]
    fn calculate_for_item(
        &self,
        unit_price: f64,
        quantity: f64,
        country: String,
        category: Option<String>,
        state: Option<String>,
        city: Option<String>,
        postal_code: Option<String>,
    ) -> PyResult<f64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let address = stateset_core::TaxAddress {
            line1: None,
            line2: None,
            city,
            state,
            postal_code,
            country,
        };
        let tax_cat =
            category.as_deref().map(parse_product_tax_category).transpose()?.unwrap_or_default();

        let tax = commerce
            .tax()
            .calculate_for_item(
                decimal_from_f64(unit_price, "unit_price")?,
                decimal_from_f64(quantity, "quantity")?,
                tax_cat,
                &address,
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to calculate item tax: {}", e)))?;

        to_f64_result(tax, "item tax")
    }

    /// Get the effective combined tax rate for an address and product category.
    #[pyo3(signature = (country, state=None, city=None, postal_code=None, category=None))]
    fn get_effective_rate(
        &self,
        country: String,
        state: Option<String>,
        city: Option<String>,
        postal_code: Option<String>,
        category: Option<String>,
    ) -> PyResult<f64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let address = stateset_core::TaxAddress {
            line1: None,
            line2: None,
            city,
            state,
            postal_code,
            country,
        };
        let tax_cat =
            category.as_deref().map(parse_product_tax_category).transpose()?.unwrap_or_default();

        let rate = commerce.tax().get_effective_rate(&address, tax_cat).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get effective tax rate: {}", e))
        })?;

        to_f64_result(rate, "effective tax rate")
    }

    // ========================================================================
    // Helper Methods
    // ========================================================================

    /// Get US state tax information.
    #[staticmethod]
    fn get_us_state_info(state_code: String) -> PyResult<Option<UsStateTaxInfo>> {
        convert_optional_output(stateset_core::get_us_state_tax_info(&state_code))
    }

    /// Get EU VAT information.
    #[staticmethod]
    fn get_eu_vat_info(country_code: String) -> PyResult<Option<EuVatInfo>> {
        convert_optional_output(stateset_core::get_eu_vat_info(&country_code))
    }

    /// Get Canadian tax information.
    #[staticmethod]
    fn get_canadian_tax_info(province_code: String) -> PyResult<Option<CanadianTaxInfo>> {
        convert_optional_output(stateset_core::get_canadian_tax_info(&province_code))
    }

    /// Check if a country is in the EU.
    #[staticmethod]
    fn is_eu_country(country_code: String) -> bool {
        stateset_core::is_eu_member(&country_code)
    }

    /// Get applicable tax rates for an address, category, and optional ISO date (YYYY-MM-DD).
    #[pyo3(signature = (country, state=None, city=None, postal_code=None, line1=None, line2=None, category=None, date=None))]
    fn get_rates_for_address(
        &self,
        country: String,
        state: Option<String>,
        city: Option<String>,
        postal_code: Option<String>,
        line1: Option<String>,
        line2: Option<String>,
        category: Option<String>,
        date: Option<String>,
    ) -> PyResult<Vec<TaxRate>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let address = stateset_core::TaxAddress { line1, line2, city, state, postal_code, country };
        let cat = match category {
            Some(c) => parse_product_tax_category(&c)?,
            None => stateset_core::ProductTaxCategory::Standard,
        };
        let effective_date = parse_optional_date(date.as_deref(), "date")?
            .unwrap_or_else(|| chrono::Utc::now().date_naive());
        let rates =
            commerce.tax().get_rates_for_address(&address, cat, effective_date).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to get tax rates for address: {}", e))
            })?;
        convert_outputs(rates)
    }

    /// Mark a customer tax exemption certificate as verified or unverified.
    fn verify_exemption(&self, id: String, verified: bool) -> PyResult<TaxExemption> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid exemption UUID"))?;
        let exemption = commerce.tax().verify_exemption(uuid, verified).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to verify tax exemption: {}", e))
        })?;
        Ok(exemption.into())
    }

    /// Check whether a customer is tax-exempt on a specific ISO date (`YYYY-MM-DD`).
    fn customer_is_exempt_on(&self, customer_id: String, date: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let parsed_date = parse_date_str(&date, "date")?;
        commerce.tax().customer_is_exempt_on(uuid, parsed_date).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to check customer tax exemption: {}", e))
        })
    }
}
