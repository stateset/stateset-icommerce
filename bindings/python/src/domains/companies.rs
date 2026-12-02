#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Companies  (B2B accounts and contacts)
// ============================================================================

/// A B2B company / account. Metadata crosses as a JSON string.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Company {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) reference: Option<String>,
    #[pyo3(get)]
    pub(crate) email: Option<String>,
    #[pyo3(get)]
    pub(crate) phone: Option<String>,
    /// ISO 4217 currency code
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) payment_terms_days: Option<i32>,
    /// active, inactive
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) tags: Vec<String>,
    /// Metadata as a JSON string
    #[pyo3(get)]
    pub(crate) metadata: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::Company> for Company {
    fn from(c: stateset_core::Company) -> Self {
        Self {
            id: c.id.to_string(),
            name: c.name,
            reference: c.reference,
            email: c.email,
            phone: c.phone,
            currency: c.currency.to_string(),
            payment_terms_days: c.payment_terms_days,
            status: c.status.to_string(),
            tags: c.tags,
            metadata: json_value_to_string(&c.metadata),
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

/// A shipping address belonging to a company.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CompanyShippingAddress {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) company_id: String,
    #[pyo3(get)]
    pub(crate) label: Option<String>,
    #[pyo3(get)]
    pub(crate) name: Option<String>,
    #[pyo3(get)]
    pub(crate) line1: String,
    #[pyo3(get)]
    pub(crate) line2: Option<String>,
    #[pyo3(get)]
    pub(crate) city: String,
    #[pyo3(get)]
    pub(crate) region: Option<String>,
    #[pyo3(get)]
    pub(crate) postal_code: Option<String>,
    /// ISO 3166-1 alpha-2 country code
    #[pyo3(get)]
    pub(crate) country: String,
    #[pyo3(get)]
    pub(crate) is_default: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::CompanyShippingAddress> for CompanyShippingAddress {
    fn from(a: stateset_core::CompanyShippingAddress) -> Self {
        Self {
            id: a.id.to_string(),
            company_id: a.company_id.to_string(),
            label: a.label,
            name: a.name,
            line1: a.line1,
            line2: a.line2,
            city: a.city,
            region: a.region,
            postal_code: a.postal_code,
            country: a.country,
            is_default: a.is_default,
            created_at: a.created_at.to_rfc3339(),
            updated_at: a.updated_at.to_rfc3339(),
        }
    }
}

/// A company-specific product price override. Money is an exact decimal string.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CompanyPriceOverride {
    #[pyo3(get)]
    pub(crate) company_id: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) price: String,
    /// ISO 4217 currency code
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::CompanyPriceOverride> for CompanyPriceOverride {
    fn from(o: stateset_core::CompanyPriceOverride) -> Self {
        Self {
            company_id: o.company_id.to_string(),
            product_id: o.product_id.to_string(),
            price: o.price.to_string(),
            currency: o.currency.to_string(),
            created_at: o.created_at.to_rfc3339(),
            updated_at: o.updated_at.to_rfc3339(),
        }
    }
}

/// A contact associated with one or more companies.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Contact {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) first_name: String,
    #[pyo3(get)]
    pub(crate) last_name: Option<String>,
    #[pyo3(get)]
    pub(crate) email: Option<String>,
    #[pyo3(get)]
    pub(crate) phone: Option<String>,
    #[pyo3(get)]
    pub(crate) title: Option<String>,
    #[pyo3(get)]
    pub(crate) company_ids: Vec<String>,
    #[pyo3(get)]
    pub(crate) portal_enabled: bool,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::Contact> for Contact {
    fn from(c: stateset_core::Contact) -> Self {
        Self {
            id: c.id.to_string(),
            first_name: c.first_name,
            last_name: c.last_name,
            email: c.email,
            phone: c.phone,
            title: c.title,
            company_ids: c.company_ids.iter().map(ToString::to_string).collect(),
            portal_enabled: c.portal_enabled,
            is_active: c.is_active,
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

fn parse_company_status_py(s: &str) -> PyResult<stateset_core::CompanyStatus> {
    s.parse::<stateset_core::CompanyStatus>()
        .map_err(|_| PyValueError::new_err(format!("Invalid company status: {s}")))
}

fn parse_company_metadata_py(s: Option<String>) -> PyResult<serde_json::Value> {
    match s {
        Some(s) => parse_json_value(&s, "metadata"),
        None => Ok(serde_json::Value::Null),
    }
}

/// B2B company (account) operations. Money is exchanged as exact decimal
/// strings, timestamps as RFC 3339 strings, enums as snake_case strings.
#[pyclass]
pub struct Companies {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Companies {
    /// Whether the companies backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.companies().is_supported())
    }

    /// Create a company.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        name,
        reference=None,
        email=None,
        phone=None,
        currency=None,
        payment_terms_days=None,
        tags=None,
        metadata=None,
    ))]
    fn create(
        &self,
        name: String,
        reference: Option<String>,
        email: Option<String>,
        phone: Option<String>,
        currency: Option<String>,
        payment_terms_days: Option<i32>,
        tags: Option<Vec<String>>,
        metadata: Option<String>,
    ) -> PyResult<Company> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let company = commerce
            .companies()
            .create(stateset_core::CreateCompany {
                name,
                reference,
                email,
                phone,
                currency: parse_currency_opt_py(currency)?,
                payment_terms_days,
                tags: tags.unwrap_or_default(),
                metadata: parse_company_metadata_py(metadata)?,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create company: {}", e)))?;
        Ok(company.into())
    }

    /// Get a company by ID.
    fn get(&self, id: String) -> PyResult<Option<Company>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "company")?;
        let company = commerce
            .companies()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get company: {}", e)))?;
        Ok(company.map(Into::into))
    }

    /// Update a company (partial update; omitted fields are unchanged).
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        id,
        name=None,
        reference=None,
        email=None,
        phone=None,
        currency=None,
        payment_terms_days=None,
        status=None,
        tags=None,
        metadata=None,
    ))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        reference: Option<String>,
        email: Option<String>,
        phone: Option<String>,
        currency: Option<String>,
        payment_terms_days: Option<i32>,
        status: Option<String>,
        tags: Option<Vec<String>>,
        metadata: Option<String>,
    ) -> PyResult<Company> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "company")?;
        let metadata = metadata.as_deref().map(|s| parse_json_value(s, "metadata")).transpose()?;
        let company = commerce
            .companies()
            .update(
                uuid.into(),
                stateset_core::UpdateCompany {
                    name,
                    reference,
                    email,
                    phone,
                    currency: parse_currency_opt_py(currency)?,
                    payment_terms_days,
                    status: status.as_deref().map(parse_company_status_py).transpose()?,
                    tags,
                    metadata,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update company: {}", e)))?;
        Ok(company.into())
    }

    /// List companies matching the filter.
    #[pyo3(signature = (status=None, search=None, limit=None, offset=None))]
    fn list(
        &self,
        status: Option<String>,
        search: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<Company>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::CompanyFilter {
            status: status.as_deref().map(parse_company_status_py).transpose()?,
            search,
            limit,
            offset,
        };
        let companies = commerce
            .companies()
            .list(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list companies: {}", e)))?;
        Ok(companies.into_iter().map(Into::into).collect())
    }

    /// Delete a company.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "company")?;
        commerce
            .companies()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete company: {}", e)))
    }

    /// List a company's shipping addresses.
    fn list_addresses(&self, id: String) -> PyResult<Vec<CompanyShippingAddress>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "company")?;
        let addresses = commerce.companies().list_addresses(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list company addresses: {}", e))
        })?;
        Ok(addresses.into_iter().map(Into::into).collect())
    }

    /// List a company's product price overrides.
    fn list_price_overrides(&self, id: String) -> PyResult<Vec<CompanyPriceOverride>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "company")?;
        let overrides = commerce.companies().list_price_overrides(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list company price overrides: {}", e))
        })?;
        Ok(overrides.into_iter().map(Into::into).collect())
    }

    /// Create a contact linked to one or more companies.
    #[pyo3(signature = (
        first_name,
        last_name=None,
        email=None,
        phone=None,
        title=None,
        company_ids=None,
    ))]
    fn create_contact(
        &self,
        first_name: String,
        last_name: Option<String>,
        email: Option<String>,
        phone: Option<String>,
        title: Option<String>,
        company_ids: Option<Vec<String>>,
    ) -> PyResult<Contact> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let company_ids = company_ids
            .unwrap_or_default()
            .iter()
            .map(|id| Ok(parse_uuid_str(id, "company_id")?.into()))
            .collect::<PyResult<Vec<_>>>()?;
        let contact = commerce
            .companies()
            .create_contact(stateset_core::CreateContact {
                first_name,
                last_name,
                email,
                phone,
                title,
                company_ids,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create contact: {}", e)))?;
        Ok(contact.into())
    }

    /// Get a contact by ID.
    fn get_contact(&self, id: String) -> PyResult<Option<Contact>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "contact")?;
        let contact = commerce
            .companies()
            .get_contact(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get contact: {}", e)))?;
        Ok(contact.map(Into::into))
    }

    /// List contacts for a company.
    fn list_contacts(&self, company_id: String) -> PyResult<Vec<Contact>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&company_id, "company")?;
        let contacts = commerce
            .companies()
            .list_contacts(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list contacts: {}", e)))?;
        Ok(contacts.into_iter().map(Into::into).collect())
    }
}
