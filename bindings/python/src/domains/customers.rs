#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Customer Types
// ============================================================================

/// Customer data returned from operations.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Customer {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) email: String,
    #[pyo3(get)]
    pub(crate) first_name: String,
    #[pyo3(get)]
    pub(crate) last_name: String,
    #[pyo3(get)]
    pub(crate) phone: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) accepts_marketing: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl Customer {
    fn __repr__(&self) -> String {
        format!(
            "Customer(id='{}', email='{}', name='{} {}')",
            self.id, self.email, self.first_name, self.last_name
        )
    }

    /// Get the full name.
    #[getter]
    fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }
}

impl From<stateset_core::Customer> for Customer {
    fn from(c: stateset_core::Customer) -> Self {
        Self {
            id: c.id.to_string(),
            email: c.email,
            first_name: c.first_name,
            last_name: c.last_name,
            phone: c.phone,
            status: format!("{}", c.status),
            accepts_marketing: c.accepts_marketing,
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

// ============================================================================
// Customers API
// ============================================================================

/// Customer management operations.
#[pyclass]
pub struct Customers {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

/// Customer address data returned from operations.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CustomerAddress {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) address_type: String,
    #[pyo3(get)]
    pub(crate) first_name: String,
    #[pyo3(get)]
    pub(crate) last_name: String,
    #[pyo3(get)]
    pub(crate) company: Option<String>,
    #[pyo3(get)]
    pub(crate) line1: String,
    #[pyo3(get)]
    pub(crate) line2: Option<String>,
    #[pyo3(get)]
    pub(crate) city: String,
    #[pyo3(get)]
    pub(crate) state: Option<String>,
    #[pyo3(get)]
    pub(crate) postal_code: String,
    #[pyo3(get)]
    pub(crate) country: String,
    #[pyo3(get)]
    pub(crate) phone: Option<String>,
    #[pyo3(get)]
    pub(crate) is_default: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl CustomerAddress {
    fn __repr__(&self) -> String {
        format!(
            "CustomerAddress(id='{}', city='{}', country='{}')",
            self.id, self.city, self.country
        )
    }
}

impl From<stateset_core::CustomerAddress> for CustomerAddress {
    fn from(a: stateset_core::CustomerAddress) -> Self {
        Self {
            id: a.id.to_string(),
            customer_id: a.customer_id.to_string(),
            address_type: a.address_type.to_string(),
            first_name: a.first_name,
            last_name: a.last_name,
            company: a.company,
            line1: a.line1,
            line2: a.line2,
            city: a.city,
            state: a.state,
            postal_code: a.postal_code,
            country: a.country,
            phone: a.phone,
            is_default: a.is_default,
            created_at: a.created_at.to_rfc3339(),
            updated_at: a.updated_at.to_rfc3339(),
        }
    }
}

#[pymethods]
impl Customers {
    /// Create a new customer.
    ///
    /// Args:
    ///     email: Customer email address (required)
    ///     first_name: First name (required)
    ///     last_name: Last name (required)
    ///     phone: Phone number (optional)
    ///     accepts_marketing: Marketing opt-in (optional, default False)
    ///
    /// Returns:
    ///     Customer: The created customer
    #[pyo3(signature = (email, first_name, last_name, phone=None, accepts_marketing=None))]
    fn create(
        &self,
        email: String,
        first_name: String,
        last_name: String,
        phone: Option<String>,
        accepts_marketing: Option<bool>,
    ) -> PyResult<Customer> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let customer = commerce
            .customers()
            .create(stateset_core::CreateCustomer {
                email,
                first_name,
                last_name,
                phone,
                accepts_marketing,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create customer: {}", e)))?;

        Ok(customer.into())
    }

    /// Get a customer by ID.
    ///
    /// Args:
    ///     id: Customer UUID
    ///
    /// Returns:
    ///     Customer or None if not found
    fn get(&self, id: String) -> PyResult<Option<Customer>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let customer = commerce
            .customers()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get customer: {}", e)))?;

        Ok(customer.map(|c| c.into()))
    }

    /// Get a customer by email.
    ///
    /// Args:
    ///     email: Customer email address
    ///
    /// Returns:
    ///     Customer or None if not found
    fn get_by_email(&self, email: String) -> PyResult<Option<Customer>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let customer = commerce
            .customers()
            .get_by_email(&email)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get customer: {}", e)))?;

        Ok(customer.map(|c| c.into()))
    }

    /// List all customers.
    ///
    /// Returns:
    ///     List[Customer]: All customers
    fn list(&self) -> PyResult<Vec<Customer>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let customers = commerce
            .customers()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list customers: {}", e)))?;

        Ok(customers.into_iter().map(|c| c.into()).collect())
    }

    /// Count customers.
    ///
    /// Returns:
    ///     int: Number of customers
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .customers()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count customers: {}", e)))?;

        Ok(count as u32)
    }

    /// Update a customer's profile or status.
    #[pyo3(signature = (id, email=None, first_name=None, last_name=None, phone=None, status=None, accepts_marketing=None))]
    #[allow(clippy::too_many_arguments)]
    fn update(
        &self,
        id: String,
        email: Option<String>,
        first_name: Option<String>,
        last_name: Option<String>,
        phone: Option<String>,
        status: Option<String>,
        accepts_marketing: Option<bool>,
    ) -> PyResult<Customer> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let parsed_status = status
            .map(|s| s.parse::<stateset_core::CustomerStatus>())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid customer status"))?;
        let customer = commerce
            .customers()
            .update(
                uuid.into(),
                stateset_core::UpdateCustomer {
                    email,
                    first_name,
                    last_name,
                    phone,
                    status: parsed_status,
                    accepts_marketing,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update customer: {}", e)))?;
        Ok(customer.into())
    }

    /// Delete (soft-delete) a customer by ID.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce
            .customers()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete customer: {}", e)))?;
        Ok(())
    }

    /// Find an existing customer by email or create a new one atomically.
    #[pyo3(signature = (email, first_name, last_name, phone=None, accepts_marketing=None))]
    fn find_or_create(
        &self,
        email: String,
        first_name: String,
        last_name: String,
        phone: Option<String>,
        accepts_marketing: Option<bool>,
    ) -> PyResult<Customer> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let customer = commerce
            .customers()
            .find_or_create(stateset_core::CreateCustomer {
                email,
                first_name,
                last_name,
                phone,
                accepts_marketing,
                ..Default::default()
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to find or create customer: {}", e))
            })?;
        Ok(customer.into())
    }

    /// Add an address for a customer.
    #[pyo3(signature = (customer_id, first_name, last_name, line1, city, postal_code, country, address_type=None, company=None, line2=None, state=None, phone=None, is_default=None))]
    #[allow(clippy::too_many_arguments)]
    fn add_address(
        &self,
        customer_id: String,
        first_name: String,
        last_name: String,
        line1: String,
        city: String,
        postal_code: String,
        country: String,
        address_type: Option<String>,
        company: Option<String>,
        line2: Option<String>,
        state: Option<String>,
        phone: Option<String>,
        is_default: Option<bool>,
    ) -> PyResult<CustomerAddress> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let parsed_type = address_type
            .map(|s| s.parse::<stateset_core::AddressType>())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid address type"))?;
        let addr = commerce
            .customers()
            .add_address(stateset_core::CreateCustomerAddress {
                customer_id: cust_uuid.into(),
                address_type: parsed_type,
                first_name,
                last_name,
                company,
                line1,
                line2,
                city,
                state,
                postal_code,
                country,
                phone,
                is_default,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add address: {}", e)))?;
        Ok(addr.into())
    }

    /// List all addresses for a customer.
    fn get_addresses(&self, customer_id: String) -> PyResult<Vec<CustomerAddress>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let addrs = commerce
            .customers()
            .get_addresses(cust_uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get addresses: {}", e)))?;
        Ok(addrs.into_iter().map(Into::into).collect())
    }

    /// Update an existing customer address.
    #[pyo3(signature = (address_id, customer_id, first_name, last_name, line1, city, postal_code, country, address_type=None, company=None, line2=None, state=None, phone=None, is_default=None))]
    #[allow(clippy::too_many_arguments)]
    fn update_address(
        &self,
        address_id: String,
        customer_id: String,
        first_name: String,
        last_name: String,
        line1: String,
        city: String,
        postal_code: String,
        country: String,
        address_type: Option<String>,
        company: Option<String>,
        line2: Option<String>,
        state: Option<String>,
        phone: Option<String>,
        is_default: Option<bool>,
    ) -> PyResult<CustomerAddress> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let addr_uuid: uuid::Uuid =
            address_id.parse().map_err(|_| PyValueError::new_err("Invalid address UUID"))?;
        let cust_uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let parsed_type = address_type
            .map(|s| s.parse::<stateset_core::AddressType>())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid address type"))?;
        let addr = commerce
            .customers()
            .update_address(
                addr_uuid,
                stateset_core::CreateCustomerAddress {
                    customer_id: cust_uuid.into(),
                    address_type: parsed_type,
                    first_name,
                    last_name,
                    company,
                    line1,
                    line2,
                    city,
                    state,
                    postal_code,
                    country,
                    phone,
                    is_default,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update address: {}", e)))?;
        Ok(addr.into())
    }

    /// Delete a customer address by ID.
    fn delete_address(&self, address_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let addr_uuid: uuid::Uuid =
            address_id.parse().map_err(|_| PyValueError::new_err("Invalid address UUID"))?;
        commerce
            .customers()
            .delete_address(addr_uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete address: {}", e)))?;
        Ok(())
    }

    /// Set a customer's default shipping, billing, or both address.
    #[pyo3(signature = (customer_id, address_id, address_type="both".to_string()))]
    fn set_default_address(
        &self,
        customer_id: String,
        address_id: String,
        address_type: String,
    ) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let addr_uuid: uuid::Uuid =
            address_id.parse().map_err(|_| PyValueError::new_err("Invalid address UUID"))?;
        let parsed_type: stateset_core::AddressType =
            address_type.parse().map_err(|_| PyValueError::new_err("Invalid address type"))?;
        commerce
            .customers()
            .set_default_address(cust_uuid.into(), addr_uuid, parsed_type)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to set default address: {}", e))
            })?;
        Ok(())
    }

    /// Anonymize personally identifiable customer fields (GDPR right to erasure).
    fn anonymize(&self, id: String) -> PyResult<Customer> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let customer = commerce
            .customers()
            .anonymize(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to anonymize customer: {}", e)))?;
        Ok(customer.into())
    }
}
