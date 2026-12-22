//! Shipments API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Shipments API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateShipmentInput {
    pub order_id: String,
    pub recipient_name: String,
    pub shipping_address: String,
    /// An unrecognised carrier is refused with `VALIDATION`; send `other` explicitly.
    #[napi(ts_type = "ShippingCarrierInput")]
    pub carrier: Option<String>,
    /// An unrecognised method is refused with `VALIDATION`.
    #[napi(ts_type = "ShipmentMethodInput")]
    pub shipping_method: Option<String>,
    pub tracking_number: Option<String>,
    pub recipient_email: Option<String>,
    pub recipient_phone: Option<String>,
    /// When the shipment is expected to arrive, as an RFC 3339 timestamp.
    /// On-time delivery is measured against it.
    pub estimated_delivery: Option<String>,
    /// Order-linked manifest items, validated atomically with shipment creation.
    pub items: Option<Vec<CreateShipmentItemInput>>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateShipmentItemInput {
    pub order_item_id: Option<String>,
    pub product_id: Option<String>,
    pub sku: String,
    pub name: String,
    /// Positive integer, at most 2147483647; fractional values are refused.
    pub quantity: Option<f64>,
    /// Exact integer quantity string; takes precedence over `quantity`.
    pub quantity_exact: Option<String>,
}

impl TryFrom<CreateShipmentItemInput> for stateset_core::CreateShipmentItem {
    type Error = napi::Error;

    fn try_from(input: CreateShipmentItemInput) -> Result<Self> {
        let quantity: i32 = if let Some(exact) = input.quantity_exact.as_deref() {
            let trimmed = exact.trim();
            let parsed = trimmed.parse::<i32>().map_err(|_| {
                coded(
                    ErrCode::Validation,
                    "Shipment quantity must be a positive integer at most 2147483647",
                )
            })?;
            if parsed < 1 {
                return Err(coded(
                    ErrCode::Validation,
                    "Shipment quantity must be a positive integer at most 2147483647",
                ));
            }
            parsed
        } else if let Some(q) = input.quantity {
            if !q.is_finite() || q.fract() != 0.0 || q < 1.0 || q > f64::from(i32::MAX) {
                return Err(coded(
                    ErrCode::Validation,
                    "Shipment quantity must be a positive integer at most 2147483647",
                ));
            }
            q as i32
        } else {
            return Err(coded(
                ErrCode::Validation,
                "Shipment quantity must be a positive integer at most 2147483647",
            ));
        };
        Ok(Self {
            order_item_id: input
                .order_item_id
                .map(|id| {
                    id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order item UUID"))
                })
                .transpose()?,
            product_id: input
                .product_id
                .map(|id| {
                    id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid product UUID"))
                })
                .transpose()?,
            sku: input.sku,
            name: input.name,
            quantity,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ShipmentItemOutput {
    pub id: String,
    pub shipment_id: String,
    pub order_item_id: Option<String>,
    pub product_id: Option<String>,
    pub sku: String,
    pub name: String,
    pub quantity: i32,
}

impl From<stateset_core::ShipmentItem> for ShipmentItemOutput {
    fn from(item: stateset_core::ShipmentItem) -> Self {
        Self {
            id: item.id.to_string(),
            shipment_id: item.shipment_id.to_string(),
            order_item_id: item.order_item_id.map(|id| id.to_string()),
            product_id: item.product_id.map(|id| id.to_string()),
            sku: item.sku,
            name: item.name,
            quantity: item.quantity,
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ShipmentOutput {
    pub id: String,
    pub shipment_number: String,
    pub order_id: String,
    #[napi(ts_type = "ShipmentStatus")]
    pub status: String,
    #[napi(ts_type = "ShippingCarrier")]
    pub carrier: String,
    #[napi(ts_type = "ShipmentMethod")]
    pub shipping_method: String,
    pub tracking_number: Option<String>,
    pub tracking_url: Option<String>,
    pub recipient_name: String,
    pub recipient_email: Option<String>,
    pub recipient_phone: Option<String>,
    pub shipping_address: String,
    pub notes: Option<String>,
    /// When the shipment was handed to the carrier, as an RFC 3339 timestamp.
    pub shipped_at: Option<String>,
    /// When the shipment is expected to arrive, as an RFC 3339 timestamp.
    pub estimated_delivery: Option<String>,
    /// When the shipment was delivered, as an RFC 3339 timestamp.
    pub delivered_at: Option<String>,
    /// Persisted tracking contents; does not reserve inventory or fulfill order lines.
    pub items: Vec<ShipmentItemOutput>,
    pub version: i32,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::Shipment> for ShipmentOutput {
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
            recipient_email: s.recipient_email,
            recipient_phone: s.recipient_phone,
            shipping_address: s.shipping_address,
            notes: s.notes,
            shipped_at: s.shipped_at.map(|at| at.to_rfc3339()),
            estimated_delivery: s.estimated_delivery.map(|at| at.to_rfc3339()),
            delivered_at: s.delivered_at.map(|at| at.to_rfc3339()),
            items: s.items.into_iter().map(Into::into).collect(),
            version: s.version,
            created_at: s.created_at.to_rfc3339(),
            updated_at: s.updated_at.to_rfc3339(),
        }
    }
}

/// Patch supported shipment fields through the native repository.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct UpdateShipmentInput {
    /// Positive integer, at most 2147483647; stale versions are refused atomically.
    pub expected_version: Option<f64>,
    #[napi(ts_type = "ShipmentStatus")]
    pub status: Option<String>,
    #[napi(ts_type = "ShippingCarrier")]
    pub carrier: Option<String>,
    pub tracking_number: Option<String>,
    pub recipient_name: Option<String>,
    pub recipient_email: Option<String>,
    pub recipient_phone: Option<String>,
    pub shipping_address: Option<String>,
    /// When the shipment is expected to arrive, as an RFC 3339 timestamp.
    pub estimated_delivery: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct AddShipmentEventInput {
    pub event_type: String,
    pub location: Option<String>,
    pub description: Option<String>,
    /// Optional RFC 3339 timestamp; defaults to now.
    pub event_time: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ShipmentEventOutput {
    pub id: String,
    pub shipment_id: String,
    pub event_type: String,
    pub location: Option<String>,
    pub description: Option<String>,
    pub event_time: String,
    pub created_at: String,
}

impl From<stateset_core::ShipmentEvent> for ShipmentEventOutput {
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

// N-API converts i32 directly with JavaScript ToInt32 semantics, which can
// truncate fractions or wrap large values into a valid current version. Keep
// the original number until it has passed these checks.
fn shipment_version(input: Option<f64>) -> Result<Option<i32>> {
    input
        .map(|version| {
            if !version.is_finite()
                || version.fract() != 0.0
                || version < 1.0
                || version > f64::from(i32::MAX)
            {
                return Err(coded(
                    ErrCode::Validation,
                    "Shipment expectedVersion must be a positive integer at most 2147483647",
                ));
            }
            Ok(version as i32)
        })
        .transpose()
}

#[napi]
pub struct Shipments {
    pub(crate) commerce: Handle,
}

#[napi]
impl Shipments {
    #[napi]
    pub async fn create(&self, input: CreateShipmentInput) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;

        let order_id =
            input.order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;

        let carrier = input
            .carrier
            .map(|c| match c.to_lowercase().as_str() {
                "ups" => Ok(stateset_core::ShippingCarrier::Ups),
                "fedex" => Ok(stateset_core::ShippingCarrier::FedEx),
                "usps" => Ok(stateset_core::ShippingCarrier::Usps),
                "dhl" => Ok(stateset_core::ShippingCarrier::Dhl),
                "other" => Ok(stateset_core::ShippingCarrier::Other),
                _ => Err(unknown_variant(
                    "shipping carrier",
                    &c,
                    &["ups", "fedex", "usps", "dhl", "other"],
                )),
            })
            .transpose()?;

        let shipping_method = input
            .shipping_method
            .map(|m| match m.to_lowercase().as_str() {
                "standard" => Ok(stateset_core::ShippingMethod::Standard),
                "express" => Ok(stateset_core::ShippingMethod::Express),
                "overnight" => Ok(stateset_core::ShippingMethod::Overnight),
                "ground" => Ok(stateset_core::ShippingMethod::Ground),
                "twoday" | "two_day" => Ok(stateset_core::ShippingMethod::TwoDay),
                "sameday" | "same_day" => Ok(stateset_core::ShippingMethod::SameDay),
                "international" => Ok(stateset_core::ShippingMethod::International),
                "freight" => Ok(stateset_core::ShippingMethod::Freight),
                _ => Err(unknown_variant(
                    "shipping method",
                    &m,
                    &[
                        "standard",
                        "express",
                        "overnight",
                        "ground",
                        "two_day",
                        "same_day",
                        "international",
                        "freight",
                    ],
                )),
            })
            .transpose()?;

        let estimated_delivery = parse_rfc3339_opt(input.estimated_delivery, "estimatedDelivery")?;

        let shipment = commerce
            .shipments()
            .create(stateset_core::CreateShipment {
                order_id,
                carrier,
                shipping_method,
                tracking_number: input.tracking_number,
                recipient_name: input.recipient_name,
                recipient_email: input.recipient_email,
                recipient_phone: input.recipient_phone,
                shipping_address: input.shipping_address,
                estimated_delivery,
                items: input
                    .items
                    .map(|items| {
                        items.into_iter().map(TryInto::try_into).collect::<Result<Vec<_>>>()
                    })
                    .transpose()?,
                ..Default::default()
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create shipment", e))?;

        Ok(shipment.into())
    }

    /// Add an order-linked manifest item while packing. Does not fulfill the order or reserve stock.
    /// Optional expectedVersion is a positive integer at most 2147483647, checked atomically.
    #[napi]
    pub async fn add_item(
        &self,
        shipment_id: String,
        input: CreateShipmentItemInput,
        expected_version: Option<f64>,
    ) -> Result<ShipmentItemOutput> {
        let commerce = self.commerce.get()?;
        let id =
            shipment_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid shipment UUID"))?;
        let item_input = input.try_into()?;
        let item = match shipment_version(expected_version)? {
            Some(version) => {
                commerce.shipments().add_item_with_version(id, item_input, Some(version))
            }
            None => commerce.shipments().add_item(id, item_input),
        }
        .map_err(|e| wrap(ErrCode::Internal, "Failed to add shipment item", e))?;
        Ok(item.into())
    }

    /// Remove a manifest item while packing, advancing the shipment version atomically.
    /// Optional expectedVersion is a positive integer at most 2147483647, checked atomically.
    #[napi]
    pub async fn remove_item(&self, item_id: String, expected_version: Option<f64>) -> Result<()> {
        let commerce = self.commerce.get()?;
        let id = item_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid shipment item UUID"))?;
        match shipment_version(expected_version)? {
            Some(version) => commerce.shipments().remove_item_with_version(id, Some(version)),
            None => commerce.shipments().remove_item(id),
        }
        .map_err(|e| wrap(ErrCode::Internal, "Failed to remove shipment item", e))
    }

    /// Update shipment metadata and status through the native repository.
    #[napi]
    pub async fn update(&self, id: String, input: UpdateShipmentInput) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let update = stateset_core::UpdateShipment {
            expected_version: shipment_version(input.expected_version)?,
            status: input
                .status
                .map(|value| {
                    value
                        .parse::<stateset_core::ShipmentStatus>()
                        .map_err(|e| wrap(ErrCode::Validation, "Invalid status", e))
                })
                .transpose()?,
            carrier: input
                .carrier
                .map(|value| {
                    value
                        .parse::<stateset_core::ShippingCarrier>()
                        .map_err(|e| wrap(ErrCode::Validation, "Invalid carrier", e))
                })
                .transpose()?,
            tracking_number: input.tracking_number,
            recipient_name: input.recipient_name,
            recipient_email: input.recipient_email,
            recipient_phone: input.recipient_phone,
            shipping_address: input.shipping_address,
            estimated_delivery: parse_rfc3339_opt(input.estimated_delivery, "estimatedDelivery")?,
            notes: input.notes,
            ..Default::default()
        };
        let result = commerce
            .shipments()
            .update(uuid.into(), update)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update shipment", e))?;
        Ok(result.into())
    }

    #[napi]
    pub async fn get(&self, id: String) -> Result<Option<ShipmentOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let shipment = commerce
            .shipments()
            .get(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get shipment", e))?;

        Ok(shipment.map(|s| s.into()))
    }

    /// List shipments, optionally filtered/paginated.
    ///
    /// Calling with no argument keeps the previous behaviour (every shipment).
    #[napi]
    pub async fn list(&self, filter: Option<ShipmentFilterInput>) -> Result<Vec<ShipmentOutput>> {
        let commerce = self.commerce.get()?;
        let filter = shipment_filter_from_input(filter)?;
        let shipments = commerce
            .shipments()
            .list(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list shipments", e))?;

        Ok(shipments.into_iter().map(|s| s.into()).collect())
    }

    /// Ship a shipment; optional expectedVersion must be an integer from 1 to 2147483647.
    #[napi]
    pub async fn ship(
        &self,
        id: String,
        tracking_number: Option<String>,
        expected_version: Option<f64>,
    ) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let shipment = if let Some(expected_version) = expected_version {
            commerce
                .shipments()
                .update(
                    uuid.into(),
                    stateset_core::UpdateShipment {
                        status: Some(stateset_core::ShipmentStatus::Shipped),
                        tracking_number,
                        expected_version: shipment_version(Some(expected_version))?,
                        ..Default::default()
                    },
                )
                .map_err(|e| wrap(ErrCode::Internal, "Failed to ship", e))?
        } else {
            commerce
                .shipments()
                .ship(uuid.into(), tracking_number)
                .map_err(|e| wrap(ErrCode::Internal, "Failed to ship", e))?
        };

        Ok(shipment.into())
    }

    /// Deliver a shipment; optional expectedVersion must be an integer from 1 to 2147483647.
    #[napi]
    pub async fn deliver(
        &self,
        id: String,
        expected_version: Option<f64>,
    ) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let shipment = if let Some(expected_version) = expected_version {
            commerce
                .shipments()
                .update(
                    uuid.into(),
                    stateset_core::UpdateShipment {
                        status: Some(stateset_core::ShipmentStatus::Delivered),
                        expected_version: shipment_version(Some(expected_version))?,
                        ..Default::default()
                    },
                )
                .map_err(|e| wrap(ErrCode::Internal, "Failed to deliver", e))?
        } else {
            commerce
                .shipments()
                .mark_delivered(uuid.into())
                .map_err(|e| wrap(ErrCode::Internal, "Failed to deliver", e))?
        };

        Ok(shipment.into())
    }

    /// Alias for `deliver` matching the canonical `spec.yaml` method name (`mark_delivered`).
    #[napi]
    pub async fn mark_delivered(
        &self,
        id: String,
        expected_version: Option<f64>,
    ) -> Result<ShipmentOutput> {
        self.deliver(id, expected_version).await
    }

    /// Cancel a shipment; optional expectedVersion must be an integer from 1 to 2147483647.
    #[napi]
    pub async fn cancel(
        &self,
        id: String,
        expected_version: Option<f64>,
    ) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let shipment = if let Some(expected_version) = expected_version {
            commerce
                .shipments()
                .update(
                    uuid.into(),
                    stateset_core::UpdateShipment {
                        status: Some(stateset_core::ShipmentStatus::Cancelled),
                        expected_version: shipment_version(Some(expected_version))?,
                        ..Default::default()
                    },
                )
                .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel shipment", e))?
        } else {
            commerce
                .shipments()
                .cancel(uuid.into())
                .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel shipment", e))?
        };

        Ok(shipment.into())
    }

    #[napi]
    pub async fn count(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .shipments()
            .count(Default::default())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count shipments", e))?;

        Ok(count as u32)
    }

    #[napi]
    pub async fn get_by_number(&self, shipment_number: String) -> Result<Option<ShipmentOutput>> {
        let commerce = self.commerce.get()?;
        let shipment = commerce
            .shipments()
            .get_by_number(&shipment_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get shipment by number", e))?;
        Ok(shipment.map(Into::into))
    }

    #[napi]
    pub async fn get_by_tracking(&self, tracking_number: String) -> Result<Option<ShipmentOutput>> {
        let commerce = self.commerce.get()?;
        let shipment = commerce
            .shipments()
            .get_by_tracking(&tracking_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get shipment by tracking number", e))?;
        Ok(shipment.map(Into::into))
    }

    #[napi]
    pub async fn for_order(&self, order_id: String) -> Result<Vec<ShipmentOutput>> {
        let commerce = self.commerce.get()?;
        let id = order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let shipments = commerce
            .shipments()
            .for_order(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list shipments for order", e))?;
        Ok(shipments.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn get_items(&self, shipment_id: String) -> Result<Vec<ShipmentItemOutput>> {
        let commerce = self.commerce.get()?;
        let id =
            shipment_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid shipment UUID"))?;
        let items = commerce
            .shipments()
            .get_items(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get shipment items", e))?;
        Ok(items.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn add_event(
        &self,
        shipment_id: String,
        input: AddShipmentEventInput,
    ) -> Result<ShipmentEventOutput> {
        let commerce = self.commerce.get()?;
        let id =
            shipment_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid shipment UUID"))?;
        let event = commerce
            .shipments()
            .add_event(
                id,
                stateset_core::AddShipmentEvent {
                    event_type: input.event_type,
                    location: input.location,
                    description: input.description,
                    event_time: parse_optional_datetime(input.event_time, "shipment event time")?,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to add shipment event", e))?;
        Ok(event.into())
    }

    #[napi]
    pub async fn get_events(&self, shipment_id: String) -> Result<Vec<ShipmentEventOutput>> {
        let commerce = self.commerce.get()?;
        let id =
            shipment_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid shipment UUID"))?;
        let events = commerce
            .shipments()
            .get_events(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get shipment events", e))?;
        Ok(events.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn mark_processing(&self, id: String) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;
        let id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid shipment UUID"))?;
        let shipment = commerce
            .shipments()
            .mark_processing(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark shipment processing", e))?;
        Ok(shipment.into())
    }

    #[napi]
    pub async fn mark_ready(&self, id: String) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;
        let id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid shipment UUID"))?;
        let shipment = commerce
            .shipments()
            .mark_ready(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark shipment ready", e))?;
        Ok(shipment.into())
    }

    #[napi]
    pub async fn mark_in_transit(&self, id: String) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;
        let id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid shipment UUID"))?;
        let shipment = commerce
            .shipments()
            .mark_in_transit(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark shipment in transit", e))?;
        Ok(shipment.into())
    }

    #[napi]
    pub async fn mark_out_for_delivery(&self, id: String) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;
        let id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid shipment UUID"))?;
        let shipment = commerce
            .shipments()
            .mark_out_for_delivery(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark shipment out for delivery", e))?;
        Ok(shipment.into())
    }

    #[napi]
    pub async fn mark_failed(&self, id: String) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;
        let id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid shipment UUID"))?;
        let shipment = commerce
            .shipments()
            .mark_failed(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark shipment failed", e))?;
        Ok(shipment.into())
    }

    #[napi]
    pub async fn hold(&self, id: String) -> Result<ShipmentOutput> {
        let commerce = self.commerce.get()?;
        let id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid shipment UUID"))?;
        let shipment = commerce
            .shipments()
            .hold(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to hold shipment", e))?;
        Ok(shipment.into())
    }
}
