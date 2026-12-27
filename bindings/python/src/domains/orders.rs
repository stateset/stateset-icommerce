#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Order Types
// ============================================================================

/// Order line item.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct OrderItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) quantity: i32,
    #[pyo3(get)]
    pub(crate) shipped_quantity: i32,
    #[pyo3(get)]
    pub(crate) unit_price: f64,
    #[pyo3(get)]
    pub(crate) unit_price_exact: String,
    #[pyo3(get)]
    pub(crate) total: f64,
    #[pyo3(get)]
    pub(crate) total_exact: String,
}

#[pymethods]
impl OrderItem {
    fn __repr__(&self) -> String {
        format!(
            "OrderItem(sku='{}', qty={}, shipped={}, price={})",
            self.sku, self.quantity, self.shipped_quantity, self.unit_price
        )
    }
}

impl TryFrom<stateset_core::OrderItem> for OrderItem {
    type Error = PyErr;

    fn try_from(i: stateset_core::OrderItem) -> PyResult<Self> {
        let unit_price_exact = i.unit_price.to_string();
        let total_exact = i.total.to_string();
        Ok(Self {
            id: i.id.to_string(),
            sku: i.sku,
            name: i.name,
            quantity: i.quantity,
            shipped_quantity: i.shipped_quantity,
            unit_price: to_f64_result(i.unit_price, "order item unit price")?,
            unit_price_exact,
            total: to_f64_result(i.total, "order item total")?,
            total_exact,
        })
    }
}

/// Order data returned from operations.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Order {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) order_number: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) total_amount: f64,
    #[pyo3(get)]
    pub(crate) total_amount_exact: String,
    /// Order-level tax, already included in the total.
    #[pyo3(get)]
    pub(crate) tax_amount: f64,
    #[pyo3(get)]
    pub(crate) tax_amount_exact: String,
    /// Shipping charge, already included in the total.
    #[pyo3(get)]
    pub(crate) shipping_amount: f64,
    #[pyo3(get)]
    pub(crate) shipping_amount_exact: String,
    /// Order-level discount, already subtracted from the total.
    #[pyo3(get)]
    pub(crate) discount_amount: f64,
    #[pyo3(get)]
    pub(crate) discount_amount_exact: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) payment_status: String,
    #[pyo3(get)]
    pub(crate) fulfillment_status: String,
    #[pyo3(get)]
    pub(crate) tracking_number: Option<String>,
    #[pyo3(get)]
    pub(crate) items: Vec<OrderItem>,
    #[pyo3(get)]
    pub(crate) version: i32,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl Order {
    fn __repr__(&self) -> String {
        format!(
            "Order(number='{}', status='{}', total={} {})",
            self.order_number, self.status, self.total_amount, self.currency
        )
    }

    /// Get the number of items in the order.
    #[getter]
    fn item_count(&self) -> usize {
        self.items.len()
    }
}

impl TryFrom<stateset_core::Order> for Order {
    type Error = PyErr;

    fn try_from(o: stateset_core::Order) -> PyResult<Self> {
        let total_amount_exact = o.total_amount.to_string();
        Ok(Self {
            id: o.id.to_string(),
            order_number: o.order_number,
            customer_id: o.customer_id.to_string(),
            status: format!("{}", o.status),
            total_amount: to_f64_result(o.total_amount, "order total amount")?,
            total_amount_exact,
            tax_amount: to_f64_result(o.tax_amount, "order tax amount")?,
            tax_amount_exact: o.tax_amount.to_string(),
            shipping_amount: to_f64_result(o.shipping_amount, "order shipping amount")?,
            shipping_amount_exact: o.shipping_amount.to_string(),
            discount_amount: to_f64_result(o.discount_amount, "order discount amount")?,
            discount_amount_exact: o.discount_amount.to_string(),
            currency: o.currency.to_string(),
            payment_status: format!("{}", o.payment_status),
            fulfillment_status: format!("{}", o.fulfillment_status),
            tracking_number: o.tracking_number,
            items: o
                .items
                .into_iter()
                .map(|i| {
                    let unit_price_exact = i.unit_price.to_string();
                    let total_exact = i.total.to_string();
                    Ok(OrderItem {
                        id: i.id.to_string(),
                        sku: i.sku,
                        name: i.name,
                        quantity: i.quantity,
                        shipped_quantity: i.shipped_quantity,
                        unit_price: to_f64_result(i.unit_price, "order item unit price")?,
                        unit_price_exact,
                        total: to_f64_result(i.total, "order item total")?,
                        total_exact,
                    })
                })
                .collect::<PyResult<Vec<_>>>()?,
            version: o.version,
            created_at: o.created_at.to_rfc3339(),
            updated_at: o.updated_at.to_rfc3339(),
        })
    }
}

/// Input for an invoice line item.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateInvoiceItemInput {
    #[pyo3(get, set)]
    pub(crate) description: String,
    #[pyo3(get, set)]
    pub(crate) quantity: f64,
    #[pyo3(get, set)]
    pub(crate) unit_price: f64,
    #[pyo3(get, set)]
    pub(crate) sku: Option<String>,
    #[pyo3(get, set)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) unit_of_measure: Option<String>,
    #[pyo3(get, set)]
    pub(crate) discount_amount: Option<f64>,
    #[pyo3(get, set)]
    pub(crate) tax_amount: Option<f64>,
}

#[pymethods]
impl CreateInvoiceItemInput {
    #[new]
    #[pyo3(signature = (description, quantity, unit_price, sku=None, product_id=None, unit_of_measure=None, discount_amount=None, tax_amount=None))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        description: String,
        quantity: f64,
        unit_price: f64,
        sku: Option<String>,
        product_id: Option<String>,
        unit_of_measure: Option<String>,
        discount_amount: Option<f64>,
        tax_amount: Option<f64>,
    ) -> Self {
        Self {
            description,
            quantity,
            unit_price,
            sku,
            product_id,
            unit_of_measure,
            discount_amount,
            tax_amount,
        }
    }
}

/// Input for a line item that promotions are evaluated against.
///
/// Product, SKU and category scoping (and bundle, tiered and buy-X-get-Y
/// promotions) read these lines; without them only order-wide promotions can
/// apply.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct PromotionLineItemInput {
    #[pyo3(get, set)]
    pub(crate) id: String,
    #[pyo3(get, set)]
    pub(crate) quantity: i32,
    #[pyo3(get)]
    pub(crate) unit_price: f64,
    #[pyo3(get)]
    pub(crate) unit_price_exact: String,
    pub(crate) unit_price_decimal: Decimal,
    #[pyo3(get)]
    pub(crate) line_total: f64,
    #[pyo3(get)]
    pub(crate) line_total_exact: String,
    pub(crate) line_total_decimal: Decimal,
    #[pyo3(get, set)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) variant_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) sku: Option<String>,
    #[pyo3(get, set)]
    pub(crate) category_ids: Option<Vec<String>>,
}

#[pymethods]
impl PromotionLineItemInput {
    #[new]
    #[pyo3(signature = (id, quantity, unit_price, line_total, product_id=None, variant_id=None, sku=None, category_ids=None))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: String,
        quantity: i32,
        unit_price: &Bound<'_, PyAny>,
        line_total: &Bound<'_, PyAny>,
        product_id: Option<String>,
        variant_id: Option<String>,
        sku: Option<String>,
        category_ids: Option<Vec<String>>,
    ) -> PyResult<Self> {
        let unit_price_decimal = parse_decimal_any(unit_price, "unit_price")?;
        let line_total_decimal = parse_decimal_any(line_total, "line_total")?;
        Ok(Self {
            id,
            quantity,
            unit_price: to_f64_result(unit_price_decimal, "unit_price")?,
            unit_price_exact: unit_price_decimal.to_string(),
            unit_price_decimal,
            line_total: to_f64_result(line_total_decimal, "line_total")?,
            line_total_exact: line_total_decimal.to_string(),
            line_total_decimal,
            product_id,
            variant_id,
            sku,
            category_ids,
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
    fn set_line_total(&mut self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let dec = parse_decimal_any(value, "line_total")?;
        self.line_total = to_f64_result(dec, "line_total")?;
        self.line_total_exact = dec.to_string();
        self.line_total_decimal = dec;
        Ok(())
    }
}

impl PromotionLineItemInput {
    pub(crate) fn to_core(&self) -> PyResult<stateset_core::PromotionLineItem> {
        Ok(stateset_core::PromotionLineItem {
            id: self.id.clone(),
            product_id: parse_optional_uuid(self.product_id.as_deref(), "product_id")?
                .map(Into::into),
            variant_id: parse_optional_uuid(self.variant_id.as_deref(), "variant_id")?,
            sku: self.sku.clone(),
            category_ids: parse_id_list(
                self.category_ids.as_deref().unwrap_or_default(),
                "category_ids",
            )?,
            quantity: self.quantity,
            unit_price: self.unit_price_decimal,
            line_total: self.line_total_decimal,
        })
    }
}

/// Input for a purchase order line item.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreatePurchaseOrderItemInput {
    #[pyo3(get, set)]
    pub(crate) sku: String,
    #[pyo3(get, set)]
    pub(crate) name: String,
    #[pyo3(get, set)]
    pub(crate) quantity: f64,
    #[pyo3(get, set)]
    pub(crate) unit_cost: f64,
    #[pyo3(get, set)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) supplier_sku: Option<String>,
    #[pyo3(get, set)]
    pub(crate) unit_of_measure: Option<String>,
}

#[pymethods]
impl CreatePurchaseOrderItemInput {
    #[new]
    #[pyo3(signature = (sku, name, quantity, unit_cost, product_id=None, supplier_sku=None, unit_of_measure=None))]
    fn new(
        sku: String,
        name: String,
        quantity: f64,
        unit_cost: f64,
        product_id: Option<String>,
        supplier_sku: Option<String>,
        unit_of_measure: Option<String>,
    ) -> Self {
        Self { sku, name, quantity, unit_cost, product_id, supplier_sku, unit_of_measure }
    }
}

/// Input for creating an order item.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateOrderItemInput {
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
}

#[pymethods]
impl CreateOrderItemInput {
    #[new]
    #[pyo3(signature = (sku, name, quantity, unit_price, product_id=None, variant_id=None))]
    fn new(
        sku: String,
        name: String,
        quantity: i32,
        unit_price: &Bound<'_, PyAny>,
        product_id: Option<String>,
        variant_id: Option<String>,
    ) -> PyResult<Self> {
        let unit_price_decimal = parse_decimal_any(unit_price, "unit_price")?;
        Ok(Self {
            sku,
            name,
            quantity,
            unit_price: to_f64_result(unit_price_decimal, "unit_price")?,
            unit_price_exact: unit_price_decimal.to_string(),
            unit_price_decimal,
            product_id,
            variant_id,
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
}

/// Line item quantity for partial order shipment (`Orders.ship_lines`).
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct ShipmentLineInput {
    #[pyo3(get, set)]
    pub(crate) order_item_id: String,
    #[pyo3(get, set)]
    pub(crate) quantity: i32,
}

#[pymethods]
impl ShipmentLineInput {
    #[new]
    fn new(order_item_id: String, quantity: i32) -> Self {
        Self { order_item_id, quantity }
    }
}

// ============================================================================
// Orders API
// ============================================================================

/// Order management operations.
#[pyclass]
pub struct Orders {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Orders {
    /// Create a new order.
    ///
    /// Args:
    ///     customer_id: Customer UUID
    ///     items: List of CreateOrderItemInput
    ///     currency: Currency code (default "USD")
    ///     notes: Order notes (optional)
    ///
    /// Returns:
    ///     Order: The created order
    #[pyo3(signature = (customer_id, items, currency=None, notes=None))]
    fn create(
        &self,
        customer_id: String,
        items: Vec<CreateOrderItemInput>,
        currency: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Order> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let cust_uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;

        let order_items: Vec<stateset_core::CreateOrderItem> = items
            .into_iter()
            .map(|i| {
                let product_id = match parse_optional_uuid(i.product_id.as_deref(), "product_id")? {
                    Some(parsed) => parsed.into(),
                    None => Default::default(),
                };
                let variant_id = parse_optional_uuid(i.variant_id.as_deref(), "variant_id")?;

                Ok(stateset_core::CreateOrderItem {
                    product_id,
                    variant_id,
                    sku: i.sku,
                    name: i.name,
                    quantity: i.quantity,
                    unit_price: i.unit_price_decimal,
                    ..Default::default()
                })
            })
            .collect::<PyResult<Vec<_>>>()?;

        let order = commerce
            .orders()
            .create(stateset_core::CreateOrder {
                customer_id: cust_uuid,
                items: order_items,
                currency: parse_optional_currency(currency.as_deref(), "currency")?,
                notes,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create order: {}", e)))?;

        convert_output(order)
    }

    /// Create an order from a cart while redeeming a coupon atomically.
    #[pyo3(signature = (cart_id, customer_id, items, coupon_code, discount_amount, currency=None, notes=None))]
    #[allow(clippy::too_many_arguments)]
    fn create_from_cart_with_coupon(
        &self,
        cart_id: String,
        customer_id: String,
        items: Vec<CreateOrderItemInput>,
        coupon_code: String,
        discount_amount: String,
        currency: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Order> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let cart_uuid = cart_id.parse().map_err(|_| PyValueError::new_err("Invalid cart UUID"))?;
        let cust_uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let discount = parse_decimal_py(&discount_amount, "discount_amount")?;

        let order_items: Vec<stateset_core::CreateOrderItem> = items
            .into_iter()
            .map(|i| {
                let product_id = match parse_optional_uuid(i.product_id.as_deref(), "product_id")? {
                    Some(parsed) => parsed.into(),
                    None => Default::default(),
                };
                let variant_id = parse_optional_uuid(i.variant_id.as_deref(), "variant_id")?;

                Ok(stateset_core::CreateOrderItem {
                    product_id,
                    variant_id,
                    sku: i.sku,
                    name: i.name,
                    quantity: i.quantity,
                    unit_price: i.unit_price_decimal,
                    ..Default::default()
                })
            })
            .collect::<PyResult<Vec<_>>>()?;

        let order = commerce
            .orders()
            .create_from_cart_with_coupon(
                cart_uuid,
                stateset_core::CreateOrder {
                    customer_id: cust_uuid,
                    items: order_items,
                    currency: parse_optional_currency(currency.as_deref(), "currency")?,
                    discount_amount: Some(discount),
                    notes,
                    ..Default::default()
                },
                &coupon_code,
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create order: {}", e)))?;

        convert_output(order)
    }

    /// Get an order by ID.
    ///
    /// Args:
    ///     id: Order UUID
    ///
    /// Returns:
    ///     Order or None if not found
    fn get(&self, id: String) -> PyResult<Option<Order>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let order = commerce
            .orders()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get order: {}", e)))?;

        convert_optional_output(order)
    }

    /// Get an order by its human-readable order number. `None` when none matches.
    fn get_by_number(&self, order_number: String) -> PyResult<Option<Order>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let order = commerce.orders().get_by_number(&order_number).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get order by number: {}", e))
        })?;
        convert_optional_output(order)
    }

    /// List all orders.
    ///
    /// Returns:
    ///     List[Order]: All orders
    fn list(&self) -> PyResult<Vec<Order>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let orders = commerce
            .orders()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list orders: {}", e)))?;

        convert_outputs(orders)
    }

    /// Update order status.
    ///
    /// Args:
    ///     id: Order UUID
    ///     status: New status (pending, confirmed, processing, shipped, delivered, cancelled, refunded)
    ///
    /// Returns:
    ///     Order: The updated order
    fn update_status(&self, id: String, status: String) -> PyResult<Order> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let order_status = match status.to_lowercase().as_str() {
            "pending" => stateset_core::OrderStatus::Pending,
            "confirmed" => stateset_core::OrderStatus::Confirmed,
            "processing" => stateset_core::OrderStatus::Processing,
            "shipped" => stateset_core::OrderStatus::Shipped,
            "delivered" => stateset_core::OrderStatus::Delivered,
            "cancelled" => stateset_core::OrderStatus::Cancelled,
            "refunded" => stateset_core::OrderStatus::Refunded,
            _ => return Err(PyValueError::new_err(format!("Invalid status: {}", status))),
        };

        let order = commerce
            .orders()
            .update_status(uuid.into(), order_status)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update order: {}", e)))?;

        convert_output(order)
    }

    /// Ship an order.
    ///
    /// Args:
    ///     id: Order UUID
    ///     tracking_number: Tracking number (optional)
    ///
    /// Returns:
    ///     Order: The shipped order
    #[pyo3(signature = (id, tracking_number=None))]
    fn ship(&self, id: String, tracking_number: Option<String>) -> PyResult<Order> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let order = commerce
            .orders()
            .ship(uuid.into(), tracking_number.as_deref())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to ship order: {}", e)))?;

        convert_output(order)
    }

    /// Cancel an order.
    ///
    /// Args:
    ///     id: Order UUID
    ///
    /// Returns:
    ///     Order: The cancelled order
    fn cancel(&self, id: String) -> PyResult<Order> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let order = commerce
            .orders()
            .cancel(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to cancel order: {}", e)))?;

        convert_output(order)
    }

    /// Count orders.
    ///
    /// Returns:
    ///     int: Number of orders
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .orders()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count orders: {}", e)))?;

        Ok(count as u32)
    }

    /// Create an order directly from an existing cart.
    #[pyo3(signature = (cart_id, customer_id, items, currency=None, notes=None))]
    fn create_from_cart(
        &self,
        cart_id: String,
        customer_id: String,
        items: Vec<CreateOrderItemInput>,
        currency: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Order> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cart_uuid: uuid::Uuid =
            cart_id.parse().map_err(|_| PyValueError::new_err("Invalid cart UUID"))?;
        let cust_uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let order_items: Vec<stateset_core::CreateOrderItem> = items
            .into_iter()
            .map(|i| {
                let product_id = match parse_optional_uuid(i.product_id.as_deref(), "product_id")? {
                    Some(parsed) => parsed.into(),
                    None => Default::default(),
                };
                let variant_id = parse_optional_uuid(i.variant_id.as_deref(), "variant_id")?;
                Ok(stateset_core::CreateOrderItem {
                    product_id,
                    variant_id,
                    sku: i.sku,
                    name: i.name,
                    quantity: i.quantity,
                    unit_price: i.unit_price_decimal,
                    ..Default::default()
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let order = commerce
            .orders()
            .create_from_cart(
                cart_uuid.into(),
                stateset_core::CreateOrder {
                    customer_id: cust_uuid,
                    items: order_items,
                    currency: parse_optional_currency(currency.as_deref(), "currency")?,
                    notes,
                    ..Default::default()
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create order from cart: {}", e))
            })?;
        convert_output(order)
    }

    /// Update an order's status, fulfillment status, tracking number, or notes.
    #[pyo3(signature = (id, status=None, fulfillment_status=None, tracking_number=None, notes=None, void_payments=false))]
    #[allow(clippy::too_many_arguments)]
    fn update(
        &self,
        id: String,
        status: Option<String>,
        fulfillment_status: Option<String>,
        tracking_number: Option<String>,
        notes: Option<String>,
        void_payments: bool,
    ) -> PyResult<Order> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let parsed_status = status
            .map(|s| s.parse::<stateset_core::OrderStatus>())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid order status"))?;
        let parsed_fulfillment = fulfillment_status
            .map(|s| s.parse::<stateset_core::FulfillmentStatus>())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid fulfillment status"))?;
        let order = commerce
            .orders()
            .update(
                uuid.into(),
                stateset_core::UpdateOrder {
                    status: parsed_status,
                    payment_status: None,
                    fulfillment_status: parsed_fulfillment,
                    tracking_number,
                    notes,
                    shipping_address: None,
                    billing_address: None,
                    void_payments,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update order: {}", e)))?;
        convert_output(order)
    }

    /// List all orders placed by a specific customer.
    fn list_for_customer(&self, customer_id: String) -> PyResult<Vec<Order>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let orders = commerce.orders().list_for_customer(cust_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list orders for customer: {}", e))
        })?;
        convert_outputs(orders)
    }

    /// Delete an order by ID.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id = id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        commerce
            .orders()
            .delete(ord_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete order: {}", e)))
    }

    /// Add a line item to an existing order.
    fn add_item(&self, order_id: String, item: CreateOrderItemInput) -> PyResult<OrderItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id = order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let product_id = match parse_optional_uuid(item.product_id.as_deref(), "product_id")? {
            Some(parsed) => parsed.into(),
            None => Default::default(),
        };
        let variant_id = parse_optional_uuid(item.variant_id.as_deref(), "variant_id")?;
        let created = commerce
            .orders()
            .add_item(
                ord_id,
                stateset_core::CreateOrderItem {
                    product_id,
                    variant_id,
                    sku: item.sku,
                    name: item.name,
                    quantity: item.quantity,
                    unit_price: item.unit_price_decimal,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add order item: {}", e)))?;
        convert_output(created)
    }

    /// Remove a line item from an order.
    fn remove_item(&self, order_id: String, item_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id = order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let ord_item_id =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid order item UUID"))?;
        commerce
            .orders()
            .remove_item(ord_id, ord_item_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to remove order item: {}", e)))
    }

    /// Remove a line item from an order with explicit overpayment control.
    #[pyo3(signature = (order_id, item_id, allow_overpayment=false))]
    fn remove_item_with(
        &self,
        order_id: String,
        item_id: String,
        allow_overpayment: bool,
    ) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id = order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let ord_item_id =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid order item UUID"))?;
        commerce
            .orders()
            .remove_item_with(
                ord_id,
                ord_item_id,
                stateset_core::RemoveOrderItem { allow_overpayment },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to remove order item: {}", e)))
    }

    /// Cancel an order with options (e.g. `void_payments=True`).
    #[pyo3(signature = (id, void_payments=false))]
    fn cancel_with(&self, id: String, void_payments: bool) -> PyResult<Order> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id = id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let order = commerce
            .orders()
            .cancel_with(ord_id, stateset_core::CancelOrder { void_payments })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to cancel order: {}", e)))?;
        convert_output(order)
    }

    /// Ship specific line quantities (or all remaining lines when `lines` is `None`).
    #[pyo3(signature = (id, tracking_number=None, lines=None))]
    fn ship_lines(
        &self,
        id: String,
        tracking_number: Option<String>,
        lines: Option<Vec<ShipmentLineInput>>,
    ) -> PyResult<Order> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id = id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let parsed_lines = lines
            .map(|items| {
                items
                    .into_iter()
                    .map(|l| {
                        let order_item_id = l
                            .order_item_id
                            .parse()
                            .map_err(|_| PyValueError::new_err("Invalid order item UUID"))?;
                        Ok(stateset_core::ShipmentLineInput { order_item_id, quantity: l.quantity })
                    })
                    .collect::<PyResult<Vec<_>>>()
            })
            .transpose()?;
        let order = commerce
            .orders()
            .ship_lines(ord_id, tracking_number.as_deref(), parsed_lines)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to ship order lines: {}", e)))?;
        convert_output(order)
    }

    /// Mark an order as delivered.
    fn deliver(&self, id: String) -> PyResult<Order> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id = id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let order = commerce
            .orders()
            .deliver(ord_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to deliver order: {}", e)))?;
        convert_output(order)
    }
}
