#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Shipment Types
// ============================================================================

/// Shipment data returned from operations.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Shipment {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) shipment_number: String,
    #[pyo3(get)]
    pub(crate) order_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) carrier: String,
    #[pyo3(get)]
    pub(crate) shipping_method: String,
    #[pyo3(get)]
    pub(crate) tracking_number: Option<String>,
    #[pyo3(get)]
    pub(crate) tracking_url: Option<String>,
    #[pyo3(get)]
    pub(crate) recipient_name: String,
    #[pyo3(get)]
    pub(crate) shipping_address: String,
    #[pyo3(get)]
    pub(crate) version: i32,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl Shipment {
    fn __repr__(&self) -> String {
        format!(
            "Shipment(number='{}', status='{}', carrier='{}')",
            self.shipment_number, self.status, self.carrier
        )
    }
}

impl From<stateset_core::Shipment> for Shipment {
    fn from(s: stateset_core::Shipment) -> Self {
        Self {
            id: s.id.to_string(),
            shipment_number: s.shipment_number,
            order_id: s.order_id.to_string(),
            status: format!("{}", s.status),
            carrier: format!("{}", s.carrier),
            shipping_method: format!("{}", s.shipping_method),
            tracking_number: s.tracking_number,
            tracking_url: s.tracking_url,
            recipient_name: s.recipient_name,
            shipping_address: s.shipping_address,
            version: s.version,
            created_at: s.created_at.to_rfc3339(),
            updated_at: s.updated_at.to_rfc3339(),
        }
    }
}

/// An item within a shipment.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ShipmentItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) shipment_id: String,
    #[pyo3(get)]
    pub(crate) order_item_id: Option<String>,
    #[pyo3(get)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) quantity: i32,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl ShipmentItem {
    fn __repr__(&self) -> String {
        format!("ShipmentItem(sku='{}', quantity={})", self.sku, self.quantity)
    }
}

impl From<stateset_core::ShipmentItem> for ShipmentItem {
    fn from(item: stateset_core::ShipmentItem) -> Self {
        Self {
            id: item.id.to_string(),
            shipment_id: item.shipment_id.to_string(),
            order_item_id: item.order_item_id.map(|id| id.to_string()),
            product_id: item.product_id.map(|id| id.to_string()),
            sku: item.sku,
            name: item.name,
            quantity: item.quantity,
            created_at: item.created_at.to_rfc3339(),
            updated_at: item.updated_at.to_rfc3339(),
        }
    }
}

/// A tracking event recorded on a shipment.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ShipmentEvent {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) shipment_id: String,
    #[pyo3(get)]
    pub(crate) event_type: String,
    #[pyo3(get)]
    pub(crate) location: Option<String>,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) event_time: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

#[pymethods]
impl ShipmentEvent {
    fn __repr__(&self) -> String {
        format!("ShipmentEvent(id='{}', event_type='{}')", self.id, self.event_type)
    }
}

impl From<stateset_core::ShipmentEvent> for ShipmentEvent {
    fn from(e: stateset_core::ShipmentEvent) -> Self {
        Self {
            id: e.id.to_string(),
            shipment_id: e.shipment_id.to_string(),
            event_type: e.event_type,
            location: e.location,
            description: e.description,
            event_time: e.event_time.to_rfc3339(),
            created_at: e.created_at.to_rfc3339(),
        }
    }
}

// ============================================================================
// Shipments API
// ============================================================================

/// Shipment management operations.
#[pyclass]
pub struct Shipments {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Shipments {
    /// Create a new shipment.
    #[pyo3(signature = (order_id, recipient_name, shipping_address, carrier=None, shipping_method=None, tracking_number=None))]
    fn create(
        &self,
        order_id: String,
        recipient_name: String,
        shipping_address: String,
        carrier: Option<String>,
        shipping_method: Option<String>,
        tracking_number: Option<String>,
    ) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let order_uuid =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;

        let carrier_type = carrier
            .as_deref()
            .map(|c| match c.to_lowercase().as_str() {
                "ups" => Ok(stateset_core::ShippingCarrier::Ups),
                "fedex" => Ok(stateset_core::ShippingCarrier::FedEx),
                "usps" => Ok(stateset_core::ShippingCarrier::Usps),
                "dhl" => Ok(stateset_core::ShippingCarrier::Dhl),
                "other" => Ok(stateset_core::ShippingCarrier::Other),
                other => Err(unknown_variant(
                    "carrier",
                    other,
                    &["ups", "fedex", "usps", "dhl", "other"],
                )),
            })
            .transpose()?;

        let method = shipping_method
            .as_deref()
            .map(|m| match m.to_lowercase().as_str() {
                "standard" => Ok(stateset_core::ShippingMethod::Standard),
                "express" => Ok(stateset_core::ShippingMethod::Express),
                "overnight" => Ok(stateset_core::ShippingMethod::Overnight),
                "ground" => Ok(stateset_core::ShippingMethod::Ground),
                other => Err(unknown_variant(
                    "shipping_method",
                    other,
                    &["standard", "express", "overnight", "ground"],
                )),
            })
            .transpose()?;

        let shipment = commerce
            .shipments()
            .create(stateset_core::CreateShipment {
                order_id: order_uuid,
                recipient_name,
                shipping_address,
                carrier: carrier_type,
                shipping_method: method,
                tracking_number,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create shipment: {}", e)))?;

        Ok(shipment.into())
    }

    /// Get a shipment by ID.
    fn get(&self, id: String) -> PyResult<Option<Shipment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let shipment = commerce
            .shipments()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get shipment: {}", e)))?;

        Ok(shipment.map(|s| s.into()))
    }

    /// List all shipments.
    fn list(&self) -> PyResult<Vec<Shipment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let shipments = commerce
            .shipments()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list shipments: {}", e)))?;

        Ok(shipments.into_iter().map(|s| s.into()).collect())
    }

    /// Ship a shipment with optional tracking number.
    #[pyo3(signature = (id, tracking_number=None))]
    fn ship(&self, id: String, tracking_number: Option<String>) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let shipment = commerce
            .shipments()
            .ship(uuid.into(), tracking_number)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to ship: {}", e)))?;

        Ok(shipment.into())
    }

    /// Mark shipment as delivered.
    fn mark_delivered(&self, id: String) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let shipment = commerce
            .shipments()
            .mark_delivered(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to deliver: {}", e)))?;

        Ok(shipment.into())
    }

    /// Cancel a shipment.
    fn cancel(&self, id: String) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let shipment = commerce
            .shipments()
            .cancel(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to cancel shipment: {}", e)))?;

        Ok(shipment.into())
    }

    /// Count shipments.
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .shipments()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count shipments: {}", e)))?;

        Ok(count as u32)
    }

    /// Update a shipment.
    #[pyo3(signature = (
        id,
        expected_version=None,
        status=None,
        carrier=None,
        tracking_number=None,
        recipient_name=None,
        recipient_email=None,
        recipient_phone=None,
        shipping_address=None,
        weight_kg=None,
        dimensions=None,
        shipping_cost=None,
        estimated_delivery=None,
        notes=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn update(
        &self,
        id: String,
        expected_version: Option<i32>,
        status: Option<String>,
        carrier: Option<String>,
        tracking_number: Option<String>,
        recipient_name: Option<String>,
        recipient_email: Option<String>,
        recipient_phone: Option<String>,
        shipping_address: Option<String>,
        weight_kg: Option<f64>,
        dimensions: Option<String>,
        shipping_cost: Option<f64>,
        estimated_delivery: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::ShipmentStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid shipment status: {s}")))
            })
            .transpose()?;
        let parsed_carrier = carrier
            .as_deref()
            .map(|c| {
                c.parse::<stateset_core::ShippingCarrier>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid carrier: {c}")))
            })
            .transpose()?;

        let shipment = commerce
            .shipments()
            .update(
                uuid.into(),
                stateset_core::UpdateShipment {
                    expected_version,
                    status: parsed_status,
                    carrier: parsed_carrier,
                    tracking_number,
                    recipient_name,
                    recipient_email,
                    recipient_phone,
                    shipping_address,
                    weight_kg: optional_decimal_from_f64(weight_kg, "weight_kg")?,
                    dimensions,
                    shipping_cost: optional_decimal_from_f64(shipping_cost, "shipping_cost")?,
                    estimated_delivery: parse_optional_datetime(
                        estimated_delivery.as_deref(),
                        "estimated_delivery",
                    )?,
                    notes,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update shipment: {}", e)))?;

        Ok(shipment.into())
    }

    /// Add an item to a shipment with an optional parent version precondition.
    #[pyo3(signature = (shipment_id, sku, name, quantity, order_item_id=None, product_id=None, expected_version=None))]
    fn add_item_with_version(
        &self,
        shipment_id: String,
        sku: String,
        name: String,
        quantity: i32,
        order_item_id: Option<String>,
        product_id: Option<String>,
        expected_version: Option<i32>,
    ) -> PyResult<ShipmentItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let ship_uuid: uuid::Uuid =
            shipment_id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;

        let item = commerce
            .shipments()
            .add_item_with_version(
                ship_uuid.into(),
                stateset_core::CreateShipmentItem {
                    order_item_id: parse_optional_uuid(order_item_id.as_deref(), "order_item_id")?,
                    product_id: parse_optional_uuid(product_id.as_deref(), "product_id")?
                        .map(Into::into),
                    sku,
                    name,
                    quantity,
                },
                expected_version,
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add shipment item: {}", e)))?;

        Ok(item.into())
    }

    /// Remove an item from a shipment with an optional parent version precondition.
    #[pyo3(signature = (item_id, expected_version=None))]
    fn remove_item_with_version(
        &self,
        item_id: String,
        expected_version: Option<i32>,
    ) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid shipment item UUID"))?;

        commerce.shipments().remove_item_with_version(uuid, expected_version).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to remove shipment item: {}", e))
        })?;

        Ok(())
    }

    /// Add an item to a shipment.
    #[pyo3(signature = (shipment_id, sku, name, quantity, order_item_id=None, product_id=None))]
    fn add_item(
        &self,
        shipment_id: String,
        sku: String,
        name: String,
        quantity: i32,
        order_item_id: Option<String>,
        product_id: Option<String>,
    ) -> PyResult<ShipmentItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship_id =
            shipment_id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;
        let item = commerce
            .shipments()
            .add_item(
                ship_id,
                stateset_core::CreateShipmentItem {
                    order_item_id: parse_optional_uuid(order_item_id.as_deref(), "order_item_id")?,
                    product_id: parse_optional_uuid(product_id.as_deref(), "product_id")?
                        .map(Into::into),
                    sku,
                    name,
                    quantity,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add shipment item: {}", e)))?;
        Ok(item.into())
    }

    /// Remove an item from a shipment.
    fn remove_item(&self, item_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            item_id.parse().map_err(|_| PyValueError::new_err("Invalid shipment item UUID"))?;
        commerce
            .shipments()
            .remove_item(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to remove shipment item: {}", e)))
    }

    /// Get a shipment by its shipment number.
    fn get_by_number(&self, shipment_number: String) -> PyResult<Option<Shipment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let shipment = commerce.shipments().get_by_number(&shipment_number).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get shipment by number: {}", e))
        })?;
        Ok(shipment.map(Into::into))
    }

    /// Get a shipment by its tracking number.
    fn get_by_tracking(&self, tracking_number: String) -> PyResult<Option<Shipment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let shipment = commerce.shipments().get_by_tracking(&tracking_number).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get shipment by tracking number: {}", e))
        })?;
        Ok(shipment.map(Into::into))
    }

    /// List all shipments belonging to an order.
    fn for_order(&self, order_id: String) -> PyResult<Vec<Shipment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id = order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let shipments = commerce.shipments().for_order(ord_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list shipments for order: {}", e))
        })?;
        Ok(shipments.into_iter().map(Into::into).collect())
    }

    /// List all line items on a shipment.
    fn get_items(&self, shipment_id: String) -> PyResult<Vec<ShipmentItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship_id =
            shipment_id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;
        let items = commerce
            .shipments()
            .get_items(ship_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get shipment items: {}", e)))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    /// Record a carrier tracking event against a shipment.
    #[pyo3(signature = (shipment_id, event_type, location=None, description=None, event_time=None))]
    fn add_event(
        &self,
        shipment_id: String,
        event_type: String,
        location: Option<String>,
        description: Option<String>,
        event_time: Option<String>,
    ) -> PyResult<ShipmentEvent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship_id =
            shipment_id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;
        let event = commerce
            .shipments()
            .add_event(
                ship_id,
                stateset_core::AddShipmentEvent {
                    event_type,
                    location,
                    description,
                    event_time: parse_optional_datetime(event_time.as_deref(), "event_time")?,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add shipment event: {}", e)))?;
        Ok(event.into())
    }

    /// List tracking events recorded on a shipment.
    fn get_events(&self, shipment_id: String) -> PyResult<Vec<ShipmentEvent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship_id =
            shipment_id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;
        let events = commerce.shipments().get_events(ship_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get shipment events: {}", e))
        })?;
        Ok(events.into_iter().map(Into::into).collect())
    }

    /// Mark a shipment as processing.
    fn mark_processing(&self, id: String) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship_id = id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;
        let shipment = commerce.shipments().mark_processing(ship_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark shipment processing: {}", e))
        })?;
        Ok(shipment.into())
    }

    /// Mark a shipment as ready to ship.
    fn mark_ready(&self, id: String) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship_id = id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;
        let shipment = commerce.shipments().mark_ready(ship_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark shipment ready: {}", e))
        })?;
        Ok(shipment.into())
    }

    /// Mark a shipment as in transit.
    fn mark_in_transit(&self, id: String) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship_id = id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;
        let shipment = commerce.shipments().mark_in_transit(ship_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark shipment in transit: {}", e))
        })?;
        Ok(shipment.into())
    }

    /// Mark a shipment as out for delivery.
    fn mark_out_for_delivery(&self, id: String) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship_id = id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;
        let shipment = commerce.shipments().mark_out_for_delivery(ship_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark shipment out for delivery: {}", e))
        })?;
        Ok(shipment.into())
    }

    /// Mark a shipment as failed delivery.
    fn mark_failed(&self, id: String) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship_id = id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;
        let shipment = commerce.shipments().mark_failed(ship_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark shipment failed: {}", e))
        })?;
        Ok(shipment.into())
    }

    /// Place a shipment on hold.
    fn hold(&self, id: String) -> PyResult<Shipment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ship_id = id.parse().map_err(|_| PyValueError::new_err("Invalid shipment UUID"))?;
        let shipment = commerce
            .shipments()
            .hold(ship_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to hold shipment: {}", e)))?;
        Ok(shipment.into())
    }
}
