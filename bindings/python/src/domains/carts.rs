#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Cart Types
// ============================================================================

/// Cart address data.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CartAddress {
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
    pub(crate) email: Option<String>,
}

#[pymethods]
impl CartAddress {
    #[new]
    #[pyo3(signature = (first_name, last_name, line1, city, postal_code, country, company=None, line2=None, state=None, phone=None, email=None))]
    fn new(
        first_name: String,
        last_name: String,
        line1: String,
        city: String,
        postal_code: String,
        country: String,
        company: Option<String>,
        line2: Option<String>,
        state: Option<String>,
        phone: Option<String>,
        email: Option<String>,
    ) -> Self {
        Self {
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
            email,
        }
    }

    fn __repr__(&self) -> String {
        format!("CartAddress(name='{} {}', city='{}')", self.first_name, self.last_name, self.city)
    }
}

impl From<stateset_core::CartAddress> for CartAddress {
    fn from(a: stateset_core::CartAddress) -> Self {
        Self {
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
            email: a.email,
        }
    }
}

impl From<&CartAddress> for stateset_core::CartAddress {
    fn from(a: &CartAddress) -> Self {
        Self {
            first_name: a.first_name.clone(),
            last_name: a.last_name.clone(),
            company: a.company.clone(),
            line1: a.line1.clone(),
            line2: a.line2.clone(),
            city: a.city.clone(),
            state: a.state.clone(),
            postal_code: a.postal_code.clone(),
            country: a.country.clone(),
            phone: a.phone.clone(),
            email: a.email.clone(),
        }
    }
}

/// Cart item data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CartItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) cart_id: String,
    #[pyo3(get)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get)]
    pub(crate) variant_id: Option<String>,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) image_url: Option<String>,
    #[pyo3(get)]
    pub(crate) quantity: i32,
    #[pyo3(get)]
    pub(crate) unit_price: f64,
    #[pyo3(get)]
    pub(crate) unit_price_exact: String,
    #[pyo3(get)]
    pub(crate) original_price: Option<f64>,
    #[pyo3(get)]
    pub(crate) original_price_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) discount_amount: f64,
    #[pyo3(get)]
    pub(crate) discount_amount_exact: String,
    #[pyo3(get)]
    pub(crate) tax_amount: f64,
    #[pyo3(get)]
    pub(crate) tax_amount_exact: String,
    #[pyo3(get)]
    pub(crate) total: f64,
    #[pyo3(get)]
    pub(crate) total_exact: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl CartItem {
    fn __repr__(&self) -> String {
        format!("CartItem(sku='{}', qty={}, total={})", self.sku, self.quantity, self.total)
    }
}

impl TryFrom<stateset_core::CartItem> for CartItem {
    type Error = PyErr;

    fn try_from(i: stateset_core::CartItem) -> PyResult<Self> {
        let unit_price_exact = i.unit_price.to_string();
        let original_price_exact = i.original_price.map(|value| value.to_string());
        let discount_amount_exact = i.discount_amount.to_string();
        let tax_amount_exact = i.tax_amount.to_string();
        let total_exact = i.total.to_string();
        Ok(Self {
            id: i.id.to_string(),
            cart_id: i.cart_id.to_string(),
            product_id: i.product_id.map(|id| id.to_string()),
            variant_id: i.variant_id.map(|id| id.to_string()),
            sku: i.sku,
            name: i.name,
            description: i.description,
            image_url: i.image_url,
            quantity: i.quantity,
            unit_price: to_f64_result(i.unit_price, "cart item unit price")?,
            unit_price_exact,
            original_price: optional_to_f64_result(i.original_price, "cart item original price")?,
            original_price_exact,
            discount_amount: to_f64_result(i.discount_amount, "cart item discount amount")?,
            discount_amount_exact,
            tax_amount: to_f64_result(i.tax_amount, "cart item tax amount")?,
            tax_amount_exact,
            total: to_f64_result(i.total, "cart item total")?,
            total_exact,
            created_at: i.created_at.to_rfc3339(),
            updated_at: i.updated_at.to_rfc3339(),
        })
    }
}

/// Shipping rate option.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ShippingRate {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) carrier: String,
    #[pyo3(get)]
    pub(crate) service: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) price: f64,
    #[pyo3(get)]
    pub(crate) price_exact: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) estimated_days: Option<i32>,
    #[pyo3(get)]
    pub(crate) estimated_delivery: Option<String>,
}

#[pymethods]
impl ShippingRate {
    fn __repr__(&self) -> String {
        format!(
            "ShippingRate(carrier='{}', service='{}', price={})",
            self.carrier, self.service, self.price
        )
    }
}

impl TryFrom<stateset_core::ShippingRate> for ShippingRate {
    type Error = PyErr;

    fn try_from(r: stateset_core::ShippingRate) -> PyResult<Self> {
        let price_exact = r.price.to_string();
        Ok(Self {
            id: r.id,
            carrier: r.carrier,
            service: r.service,
            description: r.description,
            price: to_f64_result(r.price, "shipping rate price")?,
            price_exact,
            currency: r.currency.to_string(),
            estimated_days: r.estimated_days,
            estimated_delivery: r.estimated_delivery.map(|d| d.to_rfc3339()),
        })
    }
}

/// Checkout result returned when completing a cart.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CheckoutResult {
    #[pyo3(get)]
    pub(crate) order_id: String,
    #[pyo3(get)]
    pub(crate) order_number: String,
    #[pyo3(get)]
    pub(crate) cart_id: String,
    #[pyo3(get)]
    pub(crate) payment_id: Option<String>,
    #[pyo3(get)]
    pub(crate) total_charged: f64,
    #[pyo3(get)]
    pub(crate) total_charged_exact: String,
    #[pyo3(get)]
    pub(crate) currency: String,
}

#[pymethods]
impl CheckoutResult {
    fn __repr__(&self) -> String {
        format!(
            "CheckoutResult(order='{}', total={} {})",
            self.order_number, self.total_charged, self.currency
        )
    }
}

impl TryFrom<stateset_core::CheckoutResult> for CheckoutResult {
    type Error = PyErr;

    fn try_from(r: stateset_core::CheckoutResult) -> PyResult<Self> {
        let total_charged_exact = r.total_charged.to_string();
        Ok(Self {
            order_id: r.order_id.to_string(),
            order_number: r.order_number,
            cart_id: r.cart_id.to_string(),
            payment_id: r.payment_id.map(|id| id.to_string()),
            total_charged: to_f64_result(r.total_charged, "checkout total charged")?,
            total_charged_exact,
            currency: r.currency.to_string(),
        })
    }
}

/// Cart data returned from operations.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Cart {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) cart_number: String,
    #[pyo3(get)]
    pub(crate) customer_id: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) subtotal: f64,
    #[pyo3(get)]
    pub(crate) subtotal_exact: String,
    #[pyo3(get)]
    pub(crate) tax_amount: f64,
    #[pyo3(get)]
    pub(crate) tax_amount_exact: String,
    #[pyo3(get)]
    pub(crate) shipping_amount: f64,
    #[pyo3(get)]
    pub(crate) shipping_amount_exact: String,
    #[pyo3(get)]
    pub(crate) discount_amount: f64,
    #[pyo3(get)]
    pub(crate) discount_amount_exact: String,
    #[pyo3(get)]
    pub(crate) grand_total: f64,
    #[pyo3(get)]
    pub(crate) grand_total_exact: String,
    #[pyo3(get)]
    pub(crate) customer_email: Option<String>,
    #[pyo3(get)]
    pub(crate) customer_name: Option<String>,
    #[pyo3(get)]
    pub(crate) payment_method: Option<String>,
    #[pyo3(get)]
    pub(crate) payment_status: String,
    #[pyo3(get)]
    pub(crate) fulfillment_type: String,
    #[pyo3(get)]
    pub(crate) shipping_method: Option<String>,
    #[pyo3(get)]
    pub(crate) coupon_code: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) item_count: i32,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
    #[pyo3(get)]
    pub(crate) expires_at: Option<String>,
    // Store items separately
    pub(crate) _items: Vec<CartItem>,
    pub(crate) _shipping_address: Option<CartAddress>,
    pub(crate) _billing_address: Option<CartAddress>,
}

#[pymethods]
impl Cart {
    fn __repr__(&self) -> String {
        format!(
            "Cart(number='{}', status='{}', total={} {})",
            self.cart_number, self.status, self.grand_total, self.currency
        )
    }

    /// Get cart items.
    #[getter]
    fn items(&self) -> Vec<CartItem> {
        self._items.clone()
    }

    /// Get the shipping address.
    #[getter]
    fn shipping_address(&self) -> Option<CartAddress> {
        self._shipping_address.clone()
    }

    /// Get the billing address.
    #[getter]
    fn billing_address(&self) -> Option<CartAddress> {
        self._billing_address.clone()
    }
}

impl TryFrom<stateset_core::Cart> for Cart {
    type Error = PyErr;

    fn try_from(c: stateset_core::Cart) -> PyResult<Self> {
        let item_count = c.items.len() as i32;
        let items = convert_outputs(c.items)?;
        let subtotal_exact = c.subtotal.to_string();
        let tax_amount_exact = c.tax_amount.to_string();
        let shipping_amount_exact = c.shipping_amount.to_string();
        let discount_amount_exact = c.discount_amount.to_string();
        let grand_total_exact = c.grand_total.to_string();
        Ok(Self {
            id: c.id.to_string(),
            cart_number: c.cart_number,
            customer_id: c.customer_id.map(|id| id.to_string()),
            status: format!("{}", c.status),
            currency: c.currency.to_string(),
            subtotal: to_f64_result(c.subtotal, "cart subtotal")?,
            subtotal_exact,
            tax_amount: to_f64_result(c.tax_amount, "cart tax amount")?,
            tax_amount_exact,
            shipping_amount: to_f64_result(c.shipping_amount, "cart shipping amount")?,
            shipping_amount_exact,
            discount_amount: to_f64_result(c.discount_amount, "cart discount amount")?,
            discount_amount_exact,
            grand_total: to_f64_result(c.grand_total, "cart grand total")?,
            grand_total_exact,
            customer_email: c.customer_email,
            customer_name: c.customer_name,
            payment_method: c.payment_method,
            payment_status: format!("{}", c.payment_status),
            fulfillment_type: c
                .fulfillment_type
                .map(|ft| format!("{}", ft))
                .unwrap_or_else(|| "Shipping".to_string()),
            shipping_method: c.shipping_method,
            coupon_code: c.coupon_code,
            notes: c.notes,
            item_count,
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
            expires_at: c.expires_at.map(|d| d.to_rfc3339()),
            _items: items,
            _shipping_address: c.shipping_address.map(|a| a.into()),
            _billing_address: c.billing_address.map(|a| a.into()),
        })
    }
}

/// Input for adding a cart item.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct AddCartItemInput {
    #[pyo3(get, set)]
    pub(crate) sku: String,
    #[pyo3(get, set)]
    pub(crate) name: String,
    #[pyo3(get, set)]
    pub(crate) quantity: i32,
    #[pyo3(get)]
    pub(crate) unit_price: f64,
    #[pyo3(get)]
    pub(crate) unit_price_exact: String,
    pub(crate) unit_price_decimal: Decimal,
    #[pyo3(get, set)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) variant_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) description: Option<String>,
    #[pyo3(get, set)]
    pub(crate) image_url: Option<String>,
    #[pyo3(get)]
    pub(crate) original_price: Option<f64>,
    #[pyo3(get)]
    pub(crate) original_price_exact: Option<String>,
    pub(crate) original_price_decimal: Option<Decimal>,
    #[pyo3(get)]
    pub(crate) weight: Option<f64>,
    #[pyo3(get)]
    pub(crate) weight_exact: Option<String>,
    pub(crate) weight_decimal: Option<Decimal>,
    #[pyo3(get, set)]
    pub(crate) requires_shipping: Option<bool>,
}

#[pymethods]
impl AddCartItemInput {
    #[new]
    #[pyo3(signature = (sku, name, quantity, unit_price, product_id=None, variant_id=None, description=None, image_url=None, original_price=None, weight=None, requires_shipping=None))]
    fn new(
        sku: String,
        name: String,
        quantity: i32,
        unit_price: &Bound<'_, PyAny>,
        product_id: Option<String>,
        variant_id: Option<String>,
        description: Option<String>,
        image_url: Option<String>,
        original_price: Option<&Bound<'_, PyAny>>,
        weight: Option<&Bound<'_, PyAny>>,
        requires_shipping: Option<bool>,
    ) -> PyResult<Self> {
        let unit_price_decimal = parse_decimal_any(unit_price, "unit_price")?;
        let original_price_decimal = parse_optional_decimal_any(original_price, "original_price")?;
        let weight_decimal = parse_optional_decimal_any(weight, "weight")?;
        Ok(Self {
            sku,
            name,
            quantity,
            unit_price: to_f64_result(unit_price_decimal, "unit_price")?,
            unit_price_exact: unit_price_decimal.to_string(),
            unit_price_decimal,
            product_id,
            variant_id,
            description,
            image_url,
            original_price: optional_to_f64_result(original_price_decimal, "original_price")?,
            original_price_exact: original_price_decimal.map(|d| d.to_string()),
            original_price_decimal,
            weight: optional_to_f64_result(weight_decimal, "weight")?,
            weight_exact: weight_decimal.map(|d| d.to_string()),
            weight_decimal,
            requires_shipping,
        })
    }

    #[setter]
    fn set_unit_price(&mut self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let dec = parse_decimal_any(value, "unit_price")?;
        self.unit_price = to_f64_result(dec, "unit_price")?;
        self.unit_price_exact = dec.to_string();
        self.unit_price_decimal = dec;
        Ok(())
    }

    #[setter]
    fn set_original_price(&mut self, value: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        let dec = parse_optional_decimal_any(value, "original_price")?;
        self.original_price = optional_to_f64_result(dec, "original_price")?;
        self.original_price_exact = dec.map(|d| d.to_string());
        self.original_price_decimal = dec;
        Ok(())
    }

    #[setter]
    fn set_weight(&mut self, value: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        let dec = parse_optional_decimal_any(value, "weight")?;
        self.weight = optional_to_f64_result(dec, "weight")?;
        self.weight_exact = dec.map(|d| d.to_string());
        self.weight_decimal = dec;
        Ok(())
    }
}

// ============================================================================
// Carts API
// ============================================================================

/// Cart and checkout management operations.
#[pyclass]
pub struct Carts {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Carts {
    /// Create a new cart.
    ///
    /// Args:
    ///     customer_id: Customer UUID (optional for guest checkout)
    ///     customer_email: Customer email (optional)
    ///     customer_name: Customer name (optional)
    ///     currency: Currency code (default "USD")
    ///     expires_in_minutes: Cart expiration time (optional)
    ///
    /// Returns:
    ///     Cart: The created cart
    #[pyo3(signature = (customer_id=None, customer_email=None, customer_name=None, currency=None, expires_in_minutes=None))]
    fn create(
        &self,
        customer_id: Option<String>,
        customer_email: Option<String>,
        customer_name: Option<String>,
        currency: Option<String>,
        expires_in_minutes: Option<i64>,
    ) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let cust_uuid = customer_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;

        let cart = commerce
            .carts()
            .create(stateset_core::CreateCart {
                customer_id: cust_uuid,
                customer_email,
                customer_name,
                currency: parse_optional_currency(currency.as_deref(), "currency")?,
                expires_in_minutes,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create cart: {}", e)))?;

        convert_output(cart)
    }

    /// Get a cart by ID.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     Cart or None if not found
    fn get(&self, id: String) -> PyResult<Option<Cart>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get cart: {}", e)))?;

        convert_optional_output(cart)
    }

    /// Get a cart by cart number.
    ///
    /// Args:
    ///     cart_number: Cart number string
    ///
    /// Returns:
    ///     Cart or None if not found
    fn get_by_number(&self, cart_number: String) -> PyResult<Option<Cart>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let cart = commerce
            .carts()
            .get_by_number(&cart_number)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get cart: {}", e)))?;

        convert_optional_output(cart)
    }

    /// Update a cart.
    ///
    /// Args:
    ///     id: Cart UUID
    ///     customer_email: Customer email (optional)
    ///     customer_phone: Customer phone (optional)
    ///     customer_name: Customer name (optional)
    ///     shipping_method: Shipping method string (optional)
    ///     coupon_code: Coupon code (optional)
    ///     notes: Notes (optional)
    ///
    /// Returns:
    ///     Cart: Updated cart
    #[pyo3(signature = (id, customer_email=None, customer_phone=None, customer_name=None, shipping_method=None, coupon_code=None, notes=None))]
    fn update(
        &self,
        id: String,
        customer_email: Option<String>,
        customer_phone: Option<String>,
        customer_name: Option<String>,
        shipping_method: Option<String>,
        coupon_code: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .update(
                uuid.into(),
                stateset_core::UpdateCart {
                    customer_email,
                    customer_phone,
                    customer_name,
                    shipping_method,
                    coupon_code,
                    notes,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update cart: {}", e)))?;

        convert_output(cart)
    }

    /// List all carts.
    ///
    /// Returns:
    ///     List[Cart]: All carts
    fn list(&self) -> PyResult<Vec<Cart>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let carts = commerce
            .carts()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list carts: {}", e)))?;

        convert_outputs(carts)
    }

    /// Get all carts for a customer.
    ///
    /// Args:
    ///     customer_id: Customer UUID
    ///
    /// Returns:
    ///     List[Cart]: Customer's carts
    fn for_customer(&self, customer_id: String) -> PyResult<Vec<Cart>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let carts = commerce
            .carts()
            .for_customer(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get customer carts: {}", e)))?;

        convert_outputs(carts)
    }

    /// Delete a cart.
    ///
    /// Args:
    ///     id: Cart UUID
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        commerce
            .carts()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete cart: {}", e)))?;

        Ok(())
    }

    // === Item Operations ===

    /// Add an item to the cart.
    ///
    /// Args:
    ///     cart_id: Cart UUID
    ///     item: AddCartItemInput
    ///
    /// Returns:
    ///     CartItem: The added item
    fn add_item(&self, cart_id: String, item: AddCartItemInput) -> PyResult<CartItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            cart_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let prod_uuid = item
            .product_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid product UUID"))?;

        let var_uuid = item
            .variant_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid variant UUID"))?;

        let cart_item = commerce
            .carts()
            .add_item(
                uuid.into(),
                stateset_core::AddCartItem {
                    product_id: prod_uuid,
                    variant_id: var_uuid,
                    sku: item.sku,
                    name: item.name,
                    description: item.description,
                    image_url: item.image_url,
                    quantity: item.quantity,
                    unit_price: item.unit_price_decimal,
                    original_price: item.original_price_decimal,
                    weight: item.weight_decimal,
                    requires_shipping: item.requires_shipping,
                    metadata: None,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add item: {}", e)))?;

        convert_output(cart_item)
    }

    /// Update a cart item.
    ///
    /// Args:
    ///     item_id: Cart item UUID
    ///     quantity: New quantity (optional)
    ///
    /// Returns:
    ///     CartItem: The updated item
    #[pyo3(signature = (item_id, quantity=None))]
    fn update_item(&self, item_id: String, quantity: Option<i32>) -> PyResult<CartItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart_item = commerce
            .carts()
            .update_item(uuid, stateset_core::UpdateCartItem { quantity, ..Default::default() })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update item: {}", e)))?;

        convert_output(cart_item)
    }

    /// Remove an item from the cart.
    ///
    /// Args:
    ///     item_id: Cart item UUID
    fn remove_item(&self, item_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        commerce
            .carts()
            .remove_item(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to remove item: {}", e)))?;

        Ok(())
    }

    /// Get all items in a cart.
    ///
    /// Args:
    ///     cart_id: Cart UUID
    ///
    /// Returns:
    ///     List[CartItem]: Cart items
    fn get_items(&self, cart_id: String) -> PyResult<Vec<CartItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            cart_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let items = commerce
            .carts()
            .get_items(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get items: {}", e)))?;

        convert_outputs(items)
    }

    /// Clear all items from a cart.
    ///
    /// Args:
    ///     cart_id: Cart UUID
    fn clear_items(&self, cart_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            cart_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        commerce
            .carts()
            .clear_items(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to clear items: {}", e)))?;

        Ok(())
    }

    // === Address Operations ===

    /// Set the shipping address.
    ///
    /// Args:
    ///     id: Cart UUID
    ///     address: CartAddress
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn set_shipping_address(&self, id: String, address: CartAddress) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart =
            commerce.carts().set_shipping_address(uuid.into(), (&address).into()).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to set shipping address: {}", e))
            })?;

        convert_output(cart)
    }

    /// Set the billing address.
    ///
    /// Args:
    ///     id: Cart UUID
    ///     address: CartAddress
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn set_billing_address(&self, id: String, address: CartAddress) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart =
            commerce.carts().set_billing_address(uuid.into(), (&address).into()).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to set billing address: {}", e))
            })?;

        convert_output(cart)
    }

    // === Shipping Operations ===

    /// Set shipping selection (address + method/carrier/amount).
    ///
    /// Args:
    ///     id: Cart UUID
    ///     address: CartAddress
    ///     shipping_method: Shipping method (optional)
    ///     shipping_carrier: Shipping carrier (optional)
    ///     shipping_amount: Shipping amount (optional)
    ///
    /// Returns:
    ///     Cart: Updated cart
    #[pyo3(signature = (id, address, shipping_method=None, shipping_carrier=None, shipping_amount=None))]
    fn set_shipping(
        &self,
        id: String,
        address: CartAddress,
        shipping_method: Option<String>,
        shipping_carrier: Option<String>,
        shipping_amount: Option<f64>,
    ) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let amount_dec = match shipping_amount {
            Some(v) => Some(
                Decimal::from_f64(v)
                    .ok_or_else(|| PyValueError::new_err("Invalid shipping amount"))?,
            ),
            None => None,
        };

        let cart = commerce
            .carts()
            .set_shipping(
                uuid.into(),
                stateset_core::SetCartShipping {
                    shipping_address: (&address).into(),
                    shipping_method,
                    shipping_carrier,
                    shipping_amount: amount_dec,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to set shipping: {}", e)))?;

        convert_output(cart)
    }

    /// Get available shipping rates for the cart.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     List[ShippingRate]: Available shipping options
    fn get_shipping_rates(&self, id: String) -> PyResult<Vec<ShippingRate>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let rates = commerce
            .carts()
            .get_shipping_rates(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get shipping rates: {}", e)))?;

        convert_outputs(rates)
    }

    // === Payment Operations ===

    /// Set the payment method.
    ///
    /// Args:
    ///     id: Cart UUID
    ///     payment_method: Payment method string (e.g., "credit_card")
    ///     payment_token: Payment token (optional)
    ///
    /// Returns:
    ///     Cart: Updated cart
    #[pyo3(signature = (id, payment_method, payment_token=None))]
    fn set_payment(
        &self,
        id: String,
        payment_method: String,
        payment_token: Option<String>,
    ) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .set_payment(
                uuid.into(),
                stateset_core::SetCartPayment {
                    payment_method,
                    payment_token,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to set payment: {}", e)))?;

        convert_output(cart)
    }

    // === Discount Operations ===

    /// Apply a coupon code to the cart.
    ///
    /// Args:
    ///     id: Cart UUID
    ///     coupon_code: Coupon/discount code
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn apply_discount(&self, id: String, coupon_code: String) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .apply_discount(uuid.into(), &coupon_code)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to apply discount: {}", e)))?;

        convert_output(cart)
    }

    /// Remove the discount from the cart.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn remove_discount(&self, id: String) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .remove_discount(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to remove discount: {}", e)))?;

        convert_output(cart)
    }

    // === Checkout Flow ===

    /// Mark the cart as ready for payment.
    ///
    /// Validates that all required info is present.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn mark_ready_for_payment(&self, id: String) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .mark_ready_for_payment(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to mark ready: {}", e)))?;

        convert_output(cart)
    }

    /// Begin the checkout process.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn begin_checkout(&self, id: String) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .begin_checkout(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to begin checkout: {}", e)))?;

        convert_output(cart)
    }

    /// Complete the checkout and create an order.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     CheckoutResult: Order creation result
    fn complete(&self, id: String) -> PyResult<CheckoutResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let result = commerce
            .carts()
            .complete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to complete checkout: {}", e)))?;

        convert_output(result)
    }

    /// Cancel the cart.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn cancel(&self, id: String) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .cancel(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to cancel cart: {}", e)))?;

        convert_output(cart)
    }

    /// Mark the cart as abandoned.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn abandon(&self, id: String) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .abandon(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to abandon cart: {}", e)))?;

        convert_output(cart)
    }

    /// Expire the cart.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn expire(&self, id: String) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .expire(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to expire cart: {}", e)))?;

        convert_output(cart)
    }

    // === Inventory Operations ===

    /// Reserve inventory for cart items.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn reserve_inventory(&self, id: String) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .reserve_inventory(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to reserve inventory: {}", e)))?;

        convert_output(cart)
    }

    /// Release inventory reservations.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn release_inventory(&self, id: String) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .release_inventory(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to release inventory: {}", e)))?;

        convert_output(cart)
    }

    /// Recalculate cart totals.
    ///
    /// Args:
    ///     id: Cart UUID
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn recalculate(&self, id: String) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .recalculate(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to recalculate: {}", e)))?;

        convert_output(cart)
    }

    /// Set the tax amount for the cart.
    ///
    /// Args:
    ///     id: Cart UUID
    ///     tax_amount: Tax amount
    ///
    /// Returns:
    ///     Cart: Updated cart
    fn set_tax(&self, id: String, tax_amount: &Bound<'_, PyAny>) -> PyResult<Cart> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cart = commerce
            .carts()
            .set_tax(uuid.into(), parse_decimal_any(tax_amount, "tax_amount")?)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to set tax: {}", e)))?;

        convert_output(cart)
    }

    // === Query Operations ===

    /// Get abandoned carts.
    ///
    /// Returns:
    ///     List[Cart]: Abandoned carts
    fn get_abandoned(&self) -> PyResult<Vec<Cart>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let carts = commerce.carts().get_abandoned().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get abandoned carts: {}", e))
        })?;

        convert_outputs(carts)
    }

    /// Get expired carts.
    ///
    /// Returns:
    ///     List[Cart]: Expired carts
    fn get_expired(&self) -> PyResult<Vec<Cart>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let carts = commerce
            .carts()
            .get_expired()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get expired carts: {}", e)))?;

        convert_outputs(carts)
    }

    /// Count carts.
    ///
    /// Returns:
    ///     int: Number of carts
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .carts()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count carts: {}", e)))?;

        Ok(count as u32)
    }

    /// Complete checkout for a cart whose payment was already settled on an external rail.
    fn complete_settled_externally(&self, id: String) -> PyResult<CheckoutResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid cart UUID"))?;
        let result = commerce.carts().complete_settled_externally(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to complete externally settled cart: {}", e))
        })?;
        convert_output(result)
    }
}
