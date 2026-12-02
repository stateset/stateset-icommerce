#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Invoice Types
// ============================================================================

/// Invoice data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Invoice {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) invoice_number: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) subtotal: f64,
    #[pyo3(get)]
    pub(crate) subtotal_exact: String,
    #[pyo3(get)]
    pub(crate) tax_amount: f64,
    #[pyo3(get)]
    pub(crate) tax_amount_exact: String,
    #[pyo3(get)]
    pub(crate) total: f64,
    #[pyo3(get)]
    pub(crate) total_exact: String,
    #[pyo3(get)]
    pub(crate) amount_paid: f64,
    #[pyo3(get)]
    pub(crate) amount_paid_exact: String,
    #[pyo3(get)]
    pub(crate) due_date: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

#[pymethods]
impl Invoice {
    fn __repr__(&self) -> String {
        format!(
            "Invoice(number='{}', status='{}', total={})",
            self.invoice_number, self.status, self.total
        )
    }

    #[getter]
    fn balance_due(&self) -> f64 {
        self.total - self.amount_paid
    }
}

impl TryFrom<stateset_core::Invoice> for Invoice {
    type Error = PyErr;

    fn try_from(inv: stateset_core::Invoice) -> PyResult<Self> {
        let subtotal_exact = inv.subtotal.to_string();
        let tax_amount_exact = inv.tax_amount.to_string();
        let total_exact = inv.total.to_string();
        let amount_paid_exact = inv.amount_paid.to_string();
        Ok(Self {
            id: inv.id.to_string(),
            invoice_number: inv.invoice_number,
            customer_id: inv.customer_id.to_string(),
            order_id: inv.order_id.map(|id| id.to_string()),
            status: format!("{}", inv.status),
            subtotal: to_f64_result(inv.subtotal, "invoice subtotal")?,
            subtotal_exact,
            tax_amount: to_f64_result(inv.tax_amount, "invoice tax amount")?,
            tax_amount_exact,
            total: to_f64_result(inv.total, "invoice total")?,
            total_exact,
            amount_paid: to_f64_result(inv.amount_paid, "invoice amount paid")?,
            amount_paid_exact,
            due_date: inv.due_date.to_rfc3339(),
            created_at: inv.created_at.to_rfc3339(),
        })
    }
}

/// Invoice line item. Money and quantity fields are exact base-10 decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InvoiceItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) invoice_id: String,
    #[pyo3(get)]
    pub(crate) order_item_id: Option<String>,
    #[pyo3(get)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get)]
    pub(crate) sku: Option<String>,
    #[pyo3(get)]
    pub(crate) description: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) unit_of_measure: Option<String>,
    #[pyo3(get)]
    pub(crate) unit_price: String,
    #[pyo3(get)]
    pub(crate) discount_amount: String,
    #[pyo3(get)]
    pub(crate) tax_amount: String,
    #[pyo3(get)]
    pub(crate) line_total: String,
    #[pyo3(get)]
    pub(crate) sort_order: i32,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl InvoiceItem {
    fn __repr__(&self) -> String {
        format!(
            "InvoiceItem(id='{}', description='{}', line_total='{}')",
            self.id, self.description, self.line_total
        )
    }
}

impl From<stateset_core::InvoiceItem> for InvoiceItem {
    fn from(i: stateset_core::InvoiceItem) -> Self {
        Self {
            id: i.id.to_string(),
            invoice_id: i.invoice_id.to_string(),
            order_item_id: i.order_item_id.map(|id| id.to_string()),
            product_id: i.product_id.map(|id| id.to_string()),
            sku: i.sku,
            description: i.description,
            quantity: i.quantity.to_string(),
            unit_of_measure: i.unit_of_measure,
            unit_price: i.unit_price.to_string(),
            discount_amount: i.discount_amount.to_string(),
            tax_amount: i.tax_amount.to_string(),
            line_total: i.line_total.to_string(),
            sort_order: i.sort_order,
            created_at: i.created_at.to_rfc3339(),
            updated_at: i.updated_at.to_rfc3339(),
        }
    }
}

// ============================================================================
// Invoices API
// ============================================================================

/// Invoice management operations.
#[pyclass]
pub struct Invoices {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Invoices {
    /// Create a new invoice.
    #[pyo3(signature = (customer_id, order_id=None, billing_email=None, items=None))]
    fn create(
        &self,
        customer_id: String,
        order_id: Option<String>,
        billing_email: Option<String>,
        items: Option<Vec<CreateInvoiceItemInput>>,
    ) -> PyResult<Invoice> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let cust_uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;

        let order_uuid = order_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid order UUID"))?;

        let invoice = commerce
            .invoices()
            .create(stateset_core::CreateInvoice {
                customer_id: cust_uuid,
                order_id: order_uuid,
                billing_email,
                items: items
                    .unwrap_or_default()
                    .into_iter()
                    .map(|i| {
                        Ok(stateset_core::CreateInvoiceItem {
                            product_id: parse_optional_uuid(i.product_id.as_deref(), "product id")?
                                .map(Into::into),
                            sku: i.sku,
                            description: i.description,
                            quantity: decimal_from_f64(i.quantity, "invoice item quantity")?,
                            unit_of_measure: i.unit_of_measure,
                            unit_price: decimal_from_f64(i.unit_price, "invoice item unit price")?,
                            discount_amount: i
                                .discount_amount
                                .map(|v| decimal_from_f64(v, "invoice item discount amount"))
                                .transpose()?,
                            tax_amount: i
                                .tax_amount
                                .map(|v| decimal_from_f64(v, "invoice item tax amount"))
                                .transpose()?,
                            ..Default::default()
                        })
                    })
                    .collect::<PyResult<Vec<_>>>()?,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create invoice: {}", e)))?;

        convert_output(invoice)
    }

    /// Get an invoice by ID.
    fn get(&self, id: String) -> PyResult<Option<Invoice>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let invoice = commerce
            .invoices()
            .get(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get invoice: {}", e)))?;

        convert_optional_output(invoice)
    }

    /// List all invoices.
    fn list(&self) -> PyResult<Vec<Invoice>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let invoices = commerce
            .invoices()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list invoices: {}", e)))?;

        convert_outputs(invoices)
    }

    /// Send an invoice.
    fn send(&self, id: String) -> PyResult<Invoice> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let invoice = commerce
            .invoices()
            .send(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to send invoice: {}", e)))?;

        convert_output(invoice)
    }

    /// Record a payment against an invoice.
    #[pyo3(signature = (id, amount, payment_method=None, reference=None))]
    fn record_payment(
        &self,
        id: String,
        amount: f64,
        payment_method: Option<String>,
        reference: Option<String>,
    ) -> PyResult<Invoice> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let invoice = commerce
            .invoices()
            .record_payment(
                uuid,
                stateset_core::RecordInvoicePayment {
                    amount: decimal_from_f64(amount, "amount")?,
                    payment_method,
                    reference,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to record payment: {}", e)))?;

        convert_output(invoice)
    }

    /// Void an invoice.
    fn void(&self, id: String) -> PyResult<Invoice> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let invoice = commerce
            .invoices()
            .void(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to void invoice: {}", e)))?;

        convert_output(invoice)
    }

    /// Get overdue invoices.
    fn get_overdue(&self) -> PyResult<Vec<Invoice>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let invoices = commerce.invoices().get_overdue().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get overdue invoices: {}", e))
        })?;

        convert_outputs(invoices)
    }

    /// Count invoices.
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .invoices()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count invoices: {}", e)))?;

        Ok(count as u32)
    }

    /// Get an invoice by invoice number.
    fn get_by_number(&self, invoice_number: String) -> PyResult<Option<Invoice>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let invoice = commerce.invoices().get_by_number(&invoice_number).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get invoice by number: {}", e))
        })?;
        convert_optional_output(invoice)
    }

    /// Update an invoice. Money/percentage fields accept exact base-10 decimal strings.
    #[pyo3(signature = (
        id,
        due_date=None,
        payment_terms=None,
        billing_name=None,
        billing_email=None,
        billing_address=None,
        billing_city=None,
        billing_state=None,
        billing_postal_code=None,
        billing_country=None,
        discount_amount=None,
        discount_percent=None,
        tax_amount=None,
        tax_rate=None,
        shipping_amount=None,
        po_number=None,
        notes=None,
        terms=None,
        footer=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn update(
        &self,
        id: String,
        due_date: Option<String>,
        payment_terms: Option<String>,
        billing_name: Option<String>,
        billing_email: Option<String>,
        billing_address: Option<String>,
        billing_city: Option<String>,
        billing_state: Option<String>,
        billing_postal_code: Option<String>,
        billing_country: Option<String>,
        discount_amount: Option<String>,
        discount_percent: Option<String>,
        tax_amount: Option<String>,
        tax_rate: Option<String>,
        shipping_amount: Option<String>,
        po_number: Option<String>,
        notes: Option<String>,
        terms: Option<String>,
        footer: Option<String>,
    ) -> PyResult<Invoice> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let invoice = commerce
            .invoices()
            .update(
                uuid,
                stateset_core::UpdateInvoice {
                    due_date: parse_optional_datetime(due_date.as_deref(), "due_date")?,
                    payment_terms,
                    billing_name,
                    billing_email,
                    billing_address,
                    billing_city,
                    billing_state,
                    billing_postal_code,
                    billing_country,
                    discount_amount: parse_decimal_arg(
                        discount_amount.as_deref(),
                        "discount_amount",
                    )?,
                    discount_percent: parse_decimal_arg(
                        discount_percent.as_deref(),
                        "discount_percent",
                    )?,
                    tax_amount: parse_decimal_arg(tax_amount.as_deref(), "tax_amount")?,
                    tax_rate: parse_decimal_arg(tax_rate.as_deref(), "tax_rate")?,
                    shipping_amount: parse_decimal_arg(
                        shipping_amount.as_deref(),
                        "shipping_amount",
                    )?,
                    po_number,
                    notes,
                    terms,
                    footer,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update invoice: {}", e)))?;
        convert_output(invoice)
    }

    /// List invoices for a customer UUID.
    fn for_customer(&self, customer_id: String) -> PyResult<Vec<Invoice>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let invoices = commerce.invoices().for_customer(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list customer invoices: {}", e))
        })?;
        convert_outputs(invoices)
    }

    /// List invoices for an order UUID.
    fn for_order(&self, order_id: String) -> PyResult<Vec<Invoice>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let invoices = commerce.invoices().for_order(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list order invoices: {}", e))
        })?;
        convert_outputs(invoices)
    }

    /// Mark an invoice as viewed by the customer.
    fn mark_viewed(&self, id: String) -> PyResult<Invoice> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let invoice = commerce.invoices().mark_viewed(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark invoice viewed: {}", e))
        })?;
        convert_output(invoice)
    }

    /// Write off an unpaid invoice as uncollectible.
    fn write_off(&self, id: String) -> PyResult<Invoice> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let invoice = commerce
            .invoices()
            .write_off(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to write off invoice: {}", e)))?;
        convert_output(invoice)
    }

    /// Mark an invoice as disputed.
    fn dispute(&self, id: String) -> PyResult<Invoice> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let invoice = commerce
            .invoices()
            .dispute(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to dispute invoice: {}", e)))?;
        convert_output(invoice)
    }

    /// Add a line item to an invoice.
    fn add_item(&self, invoice_id: String, item: CreateInvoiceItemInput) -> PyResult<InvoiceItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            invoice_id.parse().map_err(|_| PyValueError::new_err("Invalid invoice UUID"))?;
        let added = commerce
            .invoices()
            .add_item(
                uuid,
                stateset_core::CreateInvoiceItem {
                    product_id: parse_optional_uuid(item.product_id.as_deref(), "product id")?
                        .map(Into::into),
                    sku: item.sku,
                    description: item.description,
                    quantity: decimal_from_f64(item.quantity, "invoice item quantity")?,
                    unit_of_measure: item.unit_of_measure,
                    unit_price: decimal_from_f64(item.unit_price, "invoice item unit price")?,
                    discount_amount: item
                        .discount_amount
                        .map(|v| decimal_from_f64(v, "invoice item discount amount"))
                        .transpose()?,
                    tax_amount: item
                        .tax_amount
                        .map(|v| decimal_from_f64(v, "invoice item tax amount"))
                        .transpose()?,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add invoice item: {}", e)))?;
        Ok(added.into())
    }

    /// Update an existing invoice line item.
    fn update_item(&self, item_id: String, item: CreateInvoiceItemInput) -> PyResult<InvoiceItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid invoice item UUID"))?;
        let updated = commerce
            .invoices()
            .update_item(
                uuid,
                stateset_core::CreateInvoiceItem {
                    product_id: parse_optional_uuid(item.product_id.as_deref(), "product id")?
                        .map(Into::into),
                    sku: item.sku,
                    description: item.description,
                    quantity: decimal_from_f64(item.quantity, "invoice item quantity")?,
                    unit_of_measure: item.unit_of_measure,
                    unit_price: decimal_from_f64(item.unit_price, "invoice item unit price")?,
                    discount_amount: item
                        .discount_amount
                        .map(|v| decimal_from_f64(v, "invoice item discount amount"))
                        .transpose()?,
                    tax_amount: item
                        .tax_amount
                        .map(|v| decimal_from_f64(v, "invoice item tax amount"))
                        .transpose()?,
                    ..Default::default()
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update invoice item: {}", e))
            })?;
        Ok(updated.into())
    }

    /// Remove a line item from an invoice.
    fn remove_item(&self, item_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid invoice item UUID"))?;
        commerce
            .invoices()
            .remove_item(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to remove invoice item: {}", e)))
    }

    /// Get all line items belonging to an invoice.
    fn get_items(&self, invoice_id: String) -> PyResult<Vec<InvoiceItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            invoice_id.parse().map_err(|_| PyValueError::new_err("Invalid invoice UUID"))?;
        let items = commerce
            .invoices()
            .get_items(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get invoice items: {}", e)))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Recalculate subtotal, tax, total, and balance due for an invoice.
    fn recalculate(&self, id: String) -> PyResult<Invoice> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let invoice = commerce.invoices().recalculate(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to recalculate invoice: {}", e))
        })?;
        convert_output(invoice)
    }

    /// Compute total unpaid invoice balance for a customer as an exact base-10 decimal string.
    fn customer_balance(&self, customer_id: String) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let balance = commerce.invoices().customer_balance(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to compute customer balance: {}", e))
        })?;
        Ok(balance.to_string())
    }
}
