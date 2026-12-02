#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Purchase Order Types
// ============================================================================

/// Supplier data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Supplier {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) supplier_code: String,
    #[pyo3(get)]
    pub(crate) email: Option<String>,
    #[pyo3(get)]
    pub(crate) phone: Option<String>,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

#[pymethods]
impl Supplier {
    fn __repr__(&self) -> String {
        format!("Supplier(name='{}', code='{}')", self.name, self.supplier_code)
    }
}

impl From<stateset_core::Supplier> for Supplier {
    fn from(s: stateset_core::Supplier) -> Self {
        Self {
            id: s.id.to_string(),
            name: s.name,
            supplier_code: s.supplier_code,
            email: s.email,
            phone: s.phone,
            is_active: s.is_active,
            created_at: s.created_at.to_rfc3339(),
        }
    }
}

/// Purchase order data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PurchaseOrder {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) po_number: String,
    #[pyo3(get)]
    pub(crate) supplier_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) total_amount: f64,
    #[pyo3(get)]
    pub(crate) total_amount_exact: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl PurchaseOrder {
    fn __repr__(&self) -> String {
        format!(
            "PurchaseOrder(number='{}', status='{}', total={})",
            self.po_number, self.status, self.total_amount
        )
    }
}

impl TryFrom<stateset_core::PurchaseOrder> for PurchaseOrder {
    type Error = PyErr;

    fn try_from(po: stateset_core::PurchaseOrder) -> PyResult<Self> {
        let total_amount_exact = po.total.to_string();
        Ok(Self {
            id: po.id.to_string(),
            po_number: po.po_number,
            supplier_id: po.supplier_id.to_string(),
            status: format!("{}", po.status),
            total_amount: to_f64_result(po.total, "purchase order total")?,
            total_amount_exact,
            created_at: po.created_at.to_rfc3339(),
            updated_at: po.updated_at.to_rfc3339(),
        })
    }
}

/// Purchase order line item data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PurchaseOrderItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) purchase_order_id: String,
    #[pyo3(get)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) supplier_sku: Option<String>,
    #[pyo3(get)]
    pub(crate) quantity_ordered: f64,
    #[pyo3(get)]
    pub(crate) quantity_ordered_exact: String,
    #[pyo3(get)]
    pub(crate) quantity_received: f64,
    #[pyo3(get)]
    pub(crate) quantity_received_exact: String,
    #[pyo3(get)]
    pub(crate) unit_of_measure: Option<String>,
    #[pyo3(get)]
    pub(crate) unit_cost: f64,
    #[pyo3(get)]
    pub(crate) unit_cost_exact: String,
    #[pyo3(get)]
    pub(crate) line_total: f64,
    #[pyo3(get)]
    pub(crate) line_total_exact: String,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl PurchaseOrderItem {
    fn __repr__(&self) -> String {
        format!(
            "PurchaseOrderItem(sku='{}', ordered={}, received={})",
            self.sku, self.quantity_ordered, self.quantity_received
        )
    }
}

impl TryFrom<stateset_core::PurchaseOrderItem> for PurchaseOrderItem {
    type Error = PyErr;

    fn try_from(item: stateset_core::PurchaseOrderItem) -> PyResult<Self> {
        let quantity_ordered_exact = item.quantity_ordered.to_string();
        let quantity_received_exact = item.quantity_received.to_string();
        let unit_cost_exact = item.unit_cost.to_string();
        let line_total_exact = item.line_total.to_string();
        Ok(Self {
            id: item.id.to_string(),
            purchase_order_id: item.purchase_order_id.to_string(),
            product_id: item.product_id.map(|id| id.to_string()),
            sku: item.sku,
            name: item.name,
            supplier_sku: item.supplier_sku,
            quantity_ordered: to_f64_result(item.quantity_ordered, "quantity_ordered")?,
            quantity_ordered_exact,
            quantity_received: to_f64_result(item.quantity_received, "quantity_received")?,
            quantity_received_exact,
            unit_of_measure: item.unit_of_measure,
            unit_cost: to_f64_result(item.unit_cost, "unit_cost")?,
            unit_cost_exact,
            line_total: to_f64_result(item.line_total, "line_total")?,
            line_total_exact,
            notes: item.notes,
            created_at: item.created_at.to_rfc3339(),
            updated_at: item.updated_at.to_rfc3339(),
        })
    }
}

/// Input for receiving a purchase order line item.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct ReceivePurchaseOrderItemInput {
    #[pyo3(get, set)]
    pub(crate) item_id: String,
    #[pyo3(get, set)]
    pub(crate) quantity_received: f64,
    #[pyo3(get, set)]
    pub(crate) notes: Option<String>,
}

#[pymethods]
impl ReceivePurchaseOrderItemInput {
    #[new]
    #[pyo3(signature = (item_id, quantity_received, notes=None))]
    fn new(item_id: String, quantity_received: f64, notes: Option<String>) -> Self {
        Self { item_id, quantity_received, notes }
    }
}

// ============================================================================
// Purchase Orders API
// ============================================================================

/// Purchase order management operations.
#[pyclass]
pub struct PurchaseOrders {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl PurchaseOrders {
    /// Create a new supplier.
    #[pyo3(signature = (name, email=None, phone=None))]
    fn create_supplier(
        &self,
        name: String,
        email: Option<String>,
        phone: Option<String>,
    ) -> PyResult<Supplier> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let supplier = commerce
            .purchase_orders()
            .create_supplier(stateset_core::CreateSupplier {
                name,
                email,
                phone,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create supplier: {}", e)))?;

        Ok(supplier.into())
    }

    /// Get a supplier by ID.
    fn get_supplier(&self, id: String) -> PyResult<Option<Supplier>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let supplier = commerce
            .purchase_orders()
            .get_supplier(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get supplier: {}", e)))?;

        Ok(supplier.map(|s| s.into()))
    }

    /// List all suppliers.
    fn list_suppliers(&self) -> PyResult<Vec<Supplier>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let suppliers = commerce
            .purchase_orders()
            .list_suppliers(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list suppliers: {}", e)))?;

        Ok(suppliers.into_iter().map(|s| s.into()).collect())
    }

    /// Create a new purchase order.
    #[pyo3(signature = (supplier_id, items=None))]
    fn create(
        &self,
        supplier_id: String,
        items: Option<Vec<CreatePurchaseOrderItemInput>>,
    ) -> PyResult<PurchaseOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let supp_uuid =
            supplier_id.parse().map_err(|_| PyValueError::new_err("Invalid supplier UUID"))?;

        let po = commerce
            .purchase_orders()
            .create(stateset_core::CreatePurchaseOrder {
                supplier_id: supp_uuid,
                items: items
                    .unwrap_or_default()
                    .into_iter()
                    .map(|i| {
                        Ok(stateset_core::CreatePurchaseOrderItem {
                            product_id: parse_optional_uuid(i.product_id.as_deref(), "product id")?
                                .map(Into::into),
                            sku: i.sku,
                            name: i.name,
                            supplier_sku: i.supplier_sku,
                            quantity: decimal_from_f64(i.quantity, "purchase order item quantity")?,
                            unit_of_measure: i.unit_of_measure,
                            unit_cost: decimal_from_f64(
                                i.unit_cost,
                                "purchase order item unit cost",
                            )?,
                            ..Default::default()
                        })
                    })
                    .collect::<PyResult<Vec<_>>>()?,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create PO: {}", e)))?;

        convert_output(po)
    }

    /// Get a purchase order by ID.
    fn get(&self, id: String) -> PyResult<Option<PurchaseOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let po = commerce
            .purchase_orders()
            .get(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get PO: {}", e)))?;

        convert_optional_output(po)
    }

    /// List purchase orders with optional filtering and pagination.
    #[pyo3(signature = (
        supplier_id=None,
        status=None,
        from_date=None,
        to_date=None,
        min_total=None,
        max_total=None,
        limit=None,
        offset=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn list(
        &self,
        supplier_id: Option<String>,
        status: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        min_total: Option<String>,
        max_total: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<PurchaseOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let filter = stateset_core::PurchaseOrderFilter {
            supplier_id: parse_uuid_arg(supplier_id.as_deref(), "supplier_id")?,
            status: status
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::PurchaseOrderStatus>().map_err(|_| {
                        PyValueError::new_err(format!("Invalid purchase order status: {s}"))
                    })
                })
                .transpose()?,
            from_date: parse_rfc3339_arg(from_date.as_deref(), "from_date")?,
            to_date: parse_rfc3339_arg(to_date.as_deref(), "to_date")?,
            min_total: parse_decimal_arg(min_total.as_deref(), "min_total")?,
            max_total: parse_decimal_arg(max_total.as_deref(), "max_total")?,
            limit,
            offset,
            after_cursor: None,
        };

        let pos = commerce
            .purchase_orders()
            .list(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list POs: {}", e)))?;

        convert_outputs(pos)
    }

    /// Submit PO for approval.
    fn submit(&self, id: String) -> PyResult<PurchaseOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let po = commerce
            .purchase_orders()
            .submit(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to submit PO: {}", e)))?;

        convert_output(po)
    }

    /// Approve a purchase order.
    fn approve(&self, id: String, approved_by: String) -> PyResult<PurchaseOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let po = commerce
            .purchase_orders()
            .approve(uuid, &approved_by)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to approve PO: {}", e)))?;

        convert_output(po)
    }

    /// Send PO to supplier.
    fn send(&self, id: String) -> PyResult<PurchaseOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let po = commerce
            .purchase_orders()
            .send(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to send PO: {}", e)))?;

        convert_output(po)
    }

    /// Cancel a purchase order.
    fn cancel(&self, id: String) -> PyResult<PurchaseOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let po = commerce
            .purchase_orders()
            .cancel(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to cancel PO: {}", e)))?;

        convert_output(po)
    }

    /// Get line items for a purchase order.
    fn get_items(&self, po_id: String) -> PyResult<Vec<PurchaseOrderItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            po_id.parse().map_err(|_| PyValueError::new_err("Invalid purchase order UUID"))?;

        let items = commerce
            .purchase_orders()
            .get_items(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get PO items: {}", e)))?;

        convert_outputs(items)
    }

    /// Receive items against a purchase order into a warehouse location.
    #[pyo3(signature = (po_id, warehouse_id, receiving_location_id, items, notes=None))]
    fn receive(
        &self,
        po_id: String,
        warehouse_id: i32,
        receiving_location_id: i32,
        items: Vec<ReceivePurchaseOrderItemInput>,
        notes: Option<String>,
    ) -> PyResult<PurchaseOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            po_id.parse().map_err(|_| PyValueError::new_err("Invalid purchase order UUID"))?;

        let parsed_items = items
            .into_iter()
            .map(|item| {
                let item_id = item
                    .item_id
                    .parse()
                    .map_err(|_| PyValueError::new_err("Invalid purchase order item UUID"))?;
                Ok(stateset_core::ReceivePurchaseOrderItem {
                    item_id,
                    quantity_received: decimal_from_f64(
                        item.quantity_received,
                        "quantity_received",
                    )?,
                    notes: item.notes,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;

        let po = commerce
            .purchase_orders()
            .receive(
                uuid,
                stateset_core::ReceivePurchaseOrderItems {
                    warehouse_id,
                    receiving_location_id,
                    items: parsed_items,
                    notes,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to receive PO items: {}", e)))?;

        convert_output(po)
    }

    /// Count purchase orders.
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .purchase_orders()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count POs: {}", e)))?;

        Ok(count as u32)
    }

    /// Get a supplier by supplier code.
    fn get_supplier_by_code(&self, code: String) -> PyResult<Option<Supplier>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let supplier = commerce.purchase_orders().get_supplier_by_code(&code).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get supplier by code: {}", e))
        })?;
        Ok(supplier.map(Into::into))
    }

    /// Update an existing supplier.
    #[pyo3(signature = (
        id,
        name=None,
        contact_name=None,
        email=None,
        phone=None,
        website=None,
        address=None,
        city=None,
        state=None,
        postal_code=None,
        country=None,
        tax_id=None,
        payment_terms=None,
        currency=None,
        lead_time_days=None,
        minimum_order=None,
        is_active=None,
        notes=None
    ))]
    #[allow(clippy::too_many_arguments)]
    fn update_supplier(
        &self,
        id: String,
        name: Option<String>,
        contact_name: Option<String>,
        email: Option<String>,
        phone: Option<String>,
        website: Option<String>,
        address: Option<String>,
        city: Option<String>,
        state: Option<String>,
        postal_code: Option<String>,
        country: Option<String>,
        tax_id: Option<String>,
        payment_terms: Option<String>,
        currency: Option<String>,
        lead_time_days: Option<i32>,
        minimum_order: Option<String>,
        is_active: Option<bool>,
        notes: Option<String>,
    ) -> PyResult<Supplier> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid supplier UUID"))?;
        let parsed_terms = payment_terms
            .as_deref()
            .map(|t| {
                t.parse::<stateset_core::PaymentTerms>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid payment_terms: {t}")))
            })
            .transpose()?;
        let supplier = commerce
            .purchase_orders()
            .update_supplier(
                uuid,
                stateset_core::UpdateSupplier {
                    name,
                    contact_name,
                    email,
                    phone,
                    website,
                    address,
                    city,
                    state,
                    postal_code,
                    country,
                    tax_id,
                    payment_terms: parsed_terms,
                    currency: parse_optional_currency(currency.as_deref(), "currency")?,
                    lead_time_days,
                    minimum_order: parse_decimal_arg(minimum_order.as_deref(), "minimum_order")?,
                    is_active,
                    notes,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update supplier: {}", e)))?;
        Ok(supplier.into())
    }

    /// Delete a supplier by ID.
    fn delete_supplier(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid supplier UUID"))?;
        commerce
            .purchase_orders()
            .delete_supplier(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete supplier: {}", e)))
    }

    /// Count suppliers matching optional filters.
    #[pyo3(signature = (name=None, country=None, active_only=None))]
    fn count_suppliers(
        &self,
        name: Option<String>,
        country: Option<String>,
        active_only: Option<bool>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .purchase_orders()
            .count_suppliers(stateset_core::SupplierFilter {
                name,
                country,
                active_only,
                limit: None,
                offset: None,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count suppliers: {}", e)))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Get a purchase order by its PO number.
    fn get_by_number(&self, po_number: String) -> PyResult<Option<PurchaseOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let po = commerce
            .purchase_orders()
            .get_by_number(&po_number)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get PO by number: {}", e)))?;
        convert_optional_output(po)
    }

    /// Update purchase order shipping, terms, or monetary adjustments.
    #[pyo3(signature = (
        id,
        expected_date=None,
        ship_to_address=None,
        ship_to_city=None,
        ship_to_state=None,
        ship_to_postal_code=None,
        ship_to_country=None,
        payment_terms=None,
        tax_amount=None,
        shipping_cost=None,
        discount_amount=None,
        notes=None,
        supplier_notes=None,
        supplier_reference=None
    ))]
    #[allow(clippy::too_many_arguments)]
    fn update(
        &self,
        id: String,
        expected_date: Option<String>,
        ship_to_address: Option<String>,
        ship_to_city: Option<String>,
        ship_to_state: Option<String>,
        ship_to_postal_code: Option<String>,
        ship_to_country: Option<String>,
        payment_terms: Option<String>,
        tax_amount: Option<String>,
        shipping_cost: Option<String>,
        discount_amount: Option<String>,
        notes: Option<String>,
        supplier_notes: Option<String>,
        supplier_reference: Option<String>,
    ) -> PyResult<PurchaseOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid PO UUID"))?;
        let parsed_terms = payment_terms
            .as_deref()
            .map(|t| {
                t.parse::<stateset_core::PaymentTerms>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid payment_terms: {t}")))
            })
            .transpose()?;
        let po = commerce
            .purchase_orders()
            .update(
                uuid,
                stateset_core::UpdatePurchaseOrder {
                    expected_date: parse_optional_datetime(
                        expected_date.as_deref(),
                        "expected_date",
                    )?,
                    ship_to_address,
                    ship_to_city,
                    ship_to_state,
                    ship_to_postal_code,
                    ship_to_country,
                    payment_terms: parsed_terms,
                    tax_amount: parse_decimal_arg(tax_amount.as_deref(), "tax_amount")?,
                    shipping_cost: parse_decimal_arg(shipping_cost.as_deref(), "shipping_cost")?,
                    discount_amount: parse_decimal_arg(
                        discount_amount.as_deref(),
                        "discount_amount",
                    )?,
                    notes,
                    supplier_notes,
                    supplier_reference,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update PO: {}", e)))?;
        convert_output(po)
    }

    /// List all purchase orders for a supplier.
    fn for_supplier(&self, supplier_id: String) -> PyResult<Vec<PurchaseOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            supplier_id.parse().map_err(|_| PyValueError::new_err("Invalid supplier UUID"))?;
        let pos = commerce.purchase_orders().for_supplier(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list POs for supplier: {}", e))
        })?;
        convert_outputs(pos)
    }

    /// Mark a sent purchase order as acknowledged by the supplier.
    #[pyo3(signature = (id, supplier_reference=None))]
    fn acknowledge(
        &self,
        id: String,
        supplier_reference: Option<String>,
    ) -> PyResult<PurchaseOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid PO UUID"))?;
        let po = commerce
            .purchase_orders()
            .acknowledge(uuid, supplier_reference.as_deref())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to acknowledge PO: {}", e)))?;
        convert_output(po)
    }

    /// Put a purchase order on hold.
    fn hold(&self, id: String) -> PyResult<PurchaseOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid PO UUID"))?;
        let po = commerce
            .purchase_orders()
            .hold(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to hold PO: {}", e)))?;
        convert_output(po)
    }

    /// Mark a purchase order as completed.
    fn complete(&self, id: String) -> PyResult<PurchaseOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid PO UUID"))?;
        let po = commerce
            .purchase_orders()
            .complete(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to complete PO: {}", e)))?;
        convert_output(po)
    }

    /// Add a line item to an existing purchase order.
    fn add_item(
        &self,
        po_id: String,
        item: CreatePurchaseOrderItemInput,
    ) -> PyResult<PurchaseOrderItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            po_id.parse().map_err(|_| PyValueError::new_err("Invalid PO UUID"))?;
        let created = commerce
            .purchase_orders()
            .add_item(uuid, py_po_item_to_core(item)?)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add PO item: {}", e)))?;
        convert_output(created)
    }

    /// Update a line item on a purchase order.
    fn update_item(
        &self,
        item_id: String,
        item: CreatePurchaseOrderItemInput,
    ) -> PyResult<PurchaseOrderItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid PO item UUID"))?;
        let updated = commerce
            .purchase_orders()
            .update_item(uuid, py_po_item_to_core(item)?)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update PO item: {}", e)))?;
        convert_output(updated)
    }

    /// Remove a line item from a purchase order.
    fn remove_item(&self, item_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid PO item UUID"))?;
        commerce
            .purchase_orders()
            .remove_item(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to remove PO item: {}", e)))
    }
}

fn py_po_item_to_core(
    i: CreatePurchaseOrderItemInput,
) -> PyResult<stateset_core::CreatePurchaseOrderItem> {
    Ok(stateset_core::CreatePurchaseOrderItem {
        product_id: parse_optional_uuid(i.product_id.as_deref(), "product_id")?.map(Into::into),
        sku: i.sku,
        name: i.name,
        supplier_sku: i.supplier_sku,
        quantity: decimal_from_f64(i.quantity, "quantity")?,
        unit_of_measure: i.unit_of_measure,
        unit_cost: decimal_from_f64(i.unit_cost, "unit_cost")?,
        ..Default::default()
    })
}
