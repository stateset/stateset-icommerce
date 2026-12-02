//! Orders API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Orders API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateOrderItemInput {
    pub sku: String,
    pub name: String,
    pub quantity: i32,
    /// Float unit price. Optional: send `unit_price_exact` instead for exact money.
    pub unit_price: Option<f64>,
    /// Exact base-10 unit price. Takes precedence over `unit_price` when present.
    pub unit_price_exact: Option<String>,
    pub product_id: Option<String>,
    pub variant_id: Option<String>,
}

/// Exact-money order item input. Monetary values are base-10 strings.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateOrderItemExactInput {
    pub sku: String,
    pub name: String,
    pub quantity: i32,
    pub unit_price: String,
    pub tax_amount: Option<String>,
    pub product_id: Option<String>,
    pub variant_id: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct OrderAddressInput {
    pub line1: String,
    pub line2: Option<String>,
    pub city: String,
    pub state: Option<String>,
    pub postal_code: String,
    pub country: String,
}

pub(crate) fn input_to_order_address(input: OrderAddressInput) -> stateset_core::Address {
    stateset_core::Address {
        line1: input.line1,
        line2: input.line2,
        city: input.city,
        state: input.state,
        postal_code: input.postal_code,
        country: input.country,
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateOrderInput {
    pub customer_id: String,
    pub cart_id: Option<String>,
    pub items: Vec<CreateOrderItemInput>,
    pub currency: Option<String>,
    pub notes: Option<String>,
    /// Defaults to `allow_backorder`.
    #[napi(ts_type = "StockPolicy")]
    pub stock_policy: Option<String>,
    pub shipping_method: Option<String>,
    pub shipping_address: Option<OrderAddressInput>,
    pub billing_address: Option<OrderAddressInput>,
}

/// Exact-money order input. Prefer this for financial and agent integrations.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateOrderExactInput {
    pub customer_id: String,
    pub cart_id: Option<String>,
    pub items: Vec<CreateOrderItemExactInput>,
    pub currency: Option<String>,
    pub notes: Option<String>,
    /// Defaults to `allow_backorder`.
    #[napi(ts_type = "StockPolicy")]
    pub stock_policy: Option<String>,
    pub shipping_method: Option<String>,
    pub shipping_address: Option<OrderAddressInput>,
    pub billing_address: Option<OrderAddressInput>,
}

pub(crate) fn parse_stock_policy(value: Option<String>) -> Result<stateset_core::StockPolicy> {
    match value.as_deref().map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        None | Some("") | Some("allow_backorder") | Some("allow-backorder") => {
            Ok(stateset_core::StockPolicy::AllowBackorder)
        }
        Some("reject_if_insufficient") | Some("reject-if-insufficient") => {
            Ok(stateset_core::StockPolicy::RejectIfInsufficient)
        }
        Some(other) => Err(coded(
            ErrCode::Validation,
            format!(
                "Invalid stock policy '{other}'; expected allow_backorder or reject_if_insufficient"
            ),
        )),
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct OrderItemOutput {
    pub id: String,
    pub sku: String,
    pub name: String,
    pub quantity: i32,
    /// Units recorded as fulfilled by the order engine; shipment tracking is separate.
    pub shipped_quantity: i32,
    /// @deprecated Use the `unitPriceExact` twin; float money will be removed in 2.0.
    pub unit_price: f64,
    /// Exact base-10 unit price. Prefer this field for calculations.
    pub unit_price_exact: String,
    /// @deprecated Use the `totalExact` twin; float money will be removed in 2.0.
    pub total: f64,
    /// Exact base-10 line total. Prefer this field for calculations.
    pub total_exact: String,
}

impl TryFrom<stateset_core::OrderItem> for OrderItemOutput {
    type Error = Error;

    fn try_from(i: stateset_core::OrderItem) -> Result<Self> {
        let (unit_price, unit_price_exact) = money_pair(i.unit_price, "order item unit price")?;
        let (total, total_exact) = money_pair(i.total, "order item total")?;
        Ok(Self {
            id: i.id.to_string(),
            sku: i.sku,
            name: i.name,
            quantity: i.quantity,
            shipped_quantity: i.shipped_quantity,
            unit_price,
            unit_price_exact,
            total,
            total_exact,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct OrderAddressOutput {
    pub line1: String,
    pub line2: Option<String>,
    pub city: String,
    pub state: Option<String>,
    pub postal_code: String,
    pub country: String,
}

impl From<stateset_core::Address> for OrderAddressOutput {
    fn from(address: stateset_core::Address) -> Self {
        Self {
            line1: address.line1,
            line2: address.line2,
            city: address.city,
            state: address.state,
            postal_code: address.postal_code,
            country: address.country,
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct OrderOutput {
    pub id: String,
    pub order_number: String,
    pub customer_id: String,
    #[napi(ts_type = "OrderStatus")]
    pub status: String,
    /// @deprecated Use the `totalAmountExact` twin; float money will be removed in 2.0.
    pub total_amount: f64,
    /// Exact base-10 order total. Prefer this field for calculations.
    pub total_amount_exact: String,
    /// @deprecated Use the `taxAmountExact` twin; float money will be removed in 2.0.
    pub tax_amount: f64,
    /// Exact base-10 order-level tax, already included in the total.
    pub tax_amount_exact: String,
    /// @deprecated Use the `shippingAmountExact` twin; float money will be removed in 2.0.
    pub shipping_amount: f64,
    /// Exact base-10 shipping charge, already included in the total.
    pub shipping_amount_exact: String,
    /// @deprecated Use the `discountAmountExact` twin; float money will be removed in 2.0.
    pub discount_amount: f64,
    /// Exact base-10 order-level discount, already subtracted from the total.
    pub discount_amount_exact: String,
    pub currency: String,
    #[napi(ts_type = "PaymentStatus")]
    pub payment_status: String,
    #[napi(ts_type = "FulfillmentStatus")]
    pub fulfillment_status: String,
    pub tracking_number: Option<String>,
    pub shipping_method: Option<String>,
    pub notes: Option<String>,
    pub shipping_address: Option<OrderAddressOutput>,
    pub billing_address: Option<OrderAddressOutput>,
    pub items: Vec<OrderItemOutput>,
    pub version: i32,
    pub created_at: String,
    pub updated_at: String,
}

impl TryFrom<stateset_core::Order> for OrderOutput {
    type Error = Error;

    fn try_from(o: stateset_core::Order) -> Result<Self> {
        let (total_amount, total_amount_exact) = money_pair(o.total_amount, "order total amount")?;
        let (tax_amount, tax_amount_exact) = money_pair(o.tax_amount, "order tax amount")?;
        let (shipping_amount, shipping_amount_exact) =
            money_pair(o.shipping_amount, "order shipping amount")?;
        let (discount_amount, discount_amount_exact) =
            money_pair(o.discount_amount, "order discount amount")?;
        Ok(Self {
            id: o.id.to_string(),
            order_number: o.order_number,
            customer_id: o.customer_id.to_string(),
            status: format!("{}", o.status),
            total_amount,
            total_amount_exact,
            tax_amount,
            tax_amount_exact,
            shipping_amount,
            shipping_amount_exact,
            discount_amount,
            discount_amount_exact,
            currency: o.currency.to_string(),
            payment_status: format!("{}", o.payment_status),
            fulfillment_status: format!("{}", o.fulfillment_status),
            tracking_number: o.tracking_number,
            shipping_method: o.shipping_method,
            notes: o.notes,
            shipping_address: o.shipping_address.map(Into::into),
            billing_address: o.billing_address.map(Into::into),
            items: o
                .items
                .into_iter()
                .map(|i| {
                    let (unit_price, unit_price_exact) =
                        money_pair(i.unit_price, "order item unit price")?;
                    let (total, total_exact) = money_pair(i.total, "order item total")?;
                    Ok(OrderItemOutput {
                        id: i.id.to_string(),
                        sku: i.sku,
                        name: i.name,
                        quantity: i.quantity,
                        shipped_quantity: i.shipped_quantity,
                        unit_price,
                        unit_price_exact,
                        total,
                        total_exact,
                    })
                })
                .collect::<Result<Vec<_>>>()?,
            version: o.version,
            created_at: o.created_at.to_rfc3339(),
            updated_at: o.updated_at.to_rfc3339(),
        })
    }
}

/// Patch supported fields through the native engine validation and audit path.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct UpdateOrderInput {
    #[napi(ts_type = "OrderStatusUpdate")]
    pub status: Option<String>,
    #[napi(ts_type = "PaymentStatus")]
    pub payment_status: Option<String>,
    #[napi(ts_type = "FulfillmentStatus")]
    pub fulfillment_status: Option<String>,
    pub tracking_number: Option<String>,
    pub notes: Option<String>,
    pub shipping_address: Option<OrderAddressInput>,
    pub billing_address: Option<OrderAddressInput>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CancelOrderInput {
    pub void_payments: Option<bool>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct RemoveOrderItemInput {
    pub allow_overpayment: Option<bool>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ShipmentLineInput {
    pub order_item_id: String,
    pub quantity: i32,
}

#[napi]
pub struct Orders {
    pub(crate) commerce: Handle,
}

#[napi]
impl Orders {
    #[napi]
    pub async fn create(&self, input: CreateOrderInput) -> Result<OrderOutput> {
        let commerce = self.commerce.get()?;

        let customer_id = input
            .customer_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let stock_policy = parse_stock_policy(input.stock_policy)?;
        let shipping_address = input.shipping_address.map(input_to_order_address);
        let billing_address = input.billing_address.map(input_to_order_address);

        let items: Vec<stateset_core::CreateOrderItem> = input
            .items
            .into_iter()
            .map(|i| {
                let product_id = parse_optional_id(i.product_id, "product")?.unwrap_or_default();
                let variant_id = parse_optional_id(i.variant_id, "variant")?;

                Ok(stateset_core::CreateOrderItem {
                    product_id,
                    variant_id,
                    sku: i.sku,
                    name: i.name,
                    quantity: i.quantity,
                    unit_price: money_input(
                        i.unit_price_exact.as_deref(),
                        i.unit_price,
                        "order item unit price",
                    )?,
                    ..Default::default()
                })
            })
            .collect::<Result<Vec<_>>>()?;

        let create = stateset_core::CreateOrder {
            customer_id,
            items,
            currency: parse_optional_currency(input.currency)?,
            notes: input.notes,
            stock_policy,
            shipping_method: input.shipping_method,
            shipping_address,
            billing_address,
            ..Default::default()
        };
        let order = match input.cart_id {
            Some(cart_id) => commerce.orders().create_from_cart(
                cart_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid cart UUID"))?,
                create,
            ),
            None => commerce.orders().create(create),
        }
        .map_err(|e| wrap(ErrCode::Internal, "Failed to create order", e))?;

        convert_output(order)
    }

    /// Create an order without any floating-point conversion.
    #[napi]
    pub async fn create_exact(&self, input: CreateOrderExactInput) -> Result<OrderOutput> {
        self.create_exact_order(input, None)
    }

    /// Reserve inventory and redeem the cart's native coupon under the same transaction.
    #[napi]
    pub async fn create_with_coupon_exact(
        &self,
        input: CreateOrderExactInput,
        code: String,
        discount: String,
    ) -> Result<OrderOutput> {
        self.create_exact_order(input, Some((code, discount)))
    }

    fn create_exact_order(
        &self,
        input: CreateOrderExactInput,
        coupon: Option<(String, String)>,
    ) -> Result<OrderOutput> {
        let commerce = self.commerce.get()?;
        let customer_id = input
            .customer_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let stock_policy = parse_stock_policy(input.stock_policy)?;
        let shipping_address = input.shipping_address.map(input_to_order_address);
        let billing_address = input.billing_address.map(input_to_order_address);
        let items = input
            .items
            .into_iter()
            .map(|i| {
                let product_id = parse_optional_id(i.product_id, "product")?.unwrap_or_default();
                let variant_id = parse_optional_id(i.variant_id, "variant")?;
                Ok(stateset_core::CreateOrderItem {
                    product_id,
                    variant_id,
                    sku: i.sku,
                    name: i.name,
                    quantity: i.quantity,
                    unit_price: parse_decimal_str(&i.unit_price, "order item unit price")?,
                    tax_amount: i
                        .tax_amount
                        .as_deref()
                        .map(|value| parse_decimal_str(value, "order item tax amount"))
                        .transpose()?,
                    ..Default::default()
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let mut create = stateset_core::CreateOrder {
            customer_id,
            items,
            currency: parse_optional_currency(input.currency)?,
            notes: input.notes,
            stock_policy,
            shipping_method: input.shipping_method,
            shipping_address,
            billing_address,
            ..Default::default()
        };
        let cart = parse_optional_id(input.cart_id, "cart")?;
        let order = match (cart, coupon) {
            (Some(cart), Some((code, discount))) => {
                create.discount_amount = Some(parse_decimal_str(&discount, "coupon discount")?);
                commerce.orders().create_from_cart_with_coupon(cart, create, &code)
            }
            (None, Some(_)) => {
                return Err(coded(ErrCode::Validation, "A coupon order requires a cart"));
            }
            (Some(cart), None) => commerce.orders().create_from_cart(cart, create),
            (None, None) => commerce.orders().create(create),
        }
        .map_err(|e| wrap(ErrCode::Internal, "Failed to create order", e))?;
        convert_output(order)
    }

    /// Update fields without bypassing native state-transition or money guards.
    #[napi]
    pub async fn update(&self, id: String, input: UpdateOrderInput) -> Result<OrderOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let update = stateset_core::UpdateOrder {
            status: input
                .status
                .map(|value| {
                    value
                        .parse::<stateset_core::OrderStatus>()
                        .map_err(|e| wrap(ErrCode::Validation, "Invalid status", e))
                })
                .transpose()?,
            payment_status: input
                .payment_status
                .map(|value| {
                    value
                        .parse::<stateset_core::PaymentStatus>()
                        .map_err(|e| wrap(ErrCode::Validation, "Invalid payment_status", e))
                })
                .transpose()?,
            fulfillment_status: input
                .fulfillment_status
                .map(|value| {
                    value
                        .parse::<stateset_core::FulfillmentStatus>()
                        .map_err(|e| wrap(ErrCode::Validation, "Invalid fulfillment_status", e))
                })
                .transpose()?,
            tracking_number: input.tracking_number,
            notes: input.notes,
            shipping_address: input.shipping_address.map(input_to_order_address),
            billing_address: input.billing_address.map(input_to_order_address),
            ..Default::default()
        };
        let result = commerce
            .orders()
            .update(uuid.into(), update)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update order", e))?;
        convert_output(result)
    }

    #[napi]
    pub async fn get(&self, id: String) -> Result<Option<OrderOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let order = commerce
            .orders()
            .get(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get order", e))?;

        convert_optional_output(order)
    }

    /// Get an order by its human-readable order number. `null` when none matches.
    #[napi]
    pub async fn get_by_number(&self, order_number: String) -> Result<Option<OrderOutput>> {
        let commerce = self.commerce.get()?;
        let order = commerce
            .orders()
            .get_by_number(&order_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get order by number", e))?;
        convert_optional_output(order)
    }

    /// List orders, optionally filtered/paginated.
    ///
    /// Calling with no argument keeps the previous behaviour (every order).
    #[napi]
    pub async fn list(&self, filter: Option<OrderFilterInput>) -> Result<Vec<OrderOutput>> {
        let commerce = self.commerce.get()?;
        let filter = order_filter_from_input(filter)?;
        let orders = commerce
            .orders()
            .list(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list orders", e))?;

        convert_outputs(orders)
    }

    #[napi(ts_args_type = "id: string, status: OrderStatusUpdate")]
    pub async fn update_status(&self, id: String, status: String) -> Result<OrderOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let order_status = match status.to_lowercase().as_str() {
            "pending" => stateset_core::OrderStatus::Pending,
            "confirmed" => stateset_core::OrderStatus::Confirmed,
            "processing" => stateset_core::OrderStatus::Processing,
            "shipped" => stateset_core::OrderStatus::Shipped,
            "delivered" => stateset_core::OrderStatus::Delivered,
            "cancelled" => stateset_core::OrderStatus::Cancelled,
            "refunded" => stateset_core::OrderStatus::Refunded,
            _ => return Err(wrap(ErrCode::Validation, "Invalid status", status)),
        };

        let order = commerce
            .orders()
            .update_status(uuid.into(), order_status)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update order", e))?;

        convert_output(order)
    }

    #[napi]
    pub async fn ship(&self, id: String, tracking_number: Option<String>) -> Result<OrderOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let order = commerce
            .orders()
            .ship(uuid.into(), tracking_number.as_deref())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to ship order", e))?;

        convert_output(order)
    }

    #[napi]
    pub async fn cancel(&self, id: String) -> Result<OrderOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let order = commerce
            .orders()
            .cancel(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel order", e))?;

        convert_output(order)
    }

    #[napi]
    pub async fn count(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .orders()
            .count(Default::default())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count orders", e))?;

        Ok(count as u32)
    }

    #[napi]
    pub async fn list_for_customer(&self, customer_id: String) -> Result<Vec<OrderOutput>> {
        let commerce = self.commerce.get()?;
        let id =
            customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let orders = commerce
            .orders()
            .list_for_customer(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list orders for customer", e))?;
        convert_outputs(orders)
    }

    #[napi]
    pub async fn delete(&self, id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        commerce
            .orders()
            .delete(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete order", e))
    }

    #[napi]
    pub async fn add_item(
        &self,
        order_id: String,
        item: CreateOrderItemInput,
    ) -> Result<OrderItemOutput> {
        let commerce = self.commerce.get()?;
        let ord_id =
            order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let product_id = parse_optional_id(item.product_id, "product")?.unwrap_or_default();
        let variant_id = parse_optional_id(item.variant_id, "variant")?;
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
                    unit_price: money_input(
                        item.unit_price_exact.as_deref(),
                        item.unit_price,
                        "order item unit price",
                    )?,
                    ..Default::default()
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to add order item", e))?;
        convert_output(created)
    }

    #[napi]
    pub async fn remove_item(&self, order_id: String, item_id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let ord_id =
            order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let ord_item_id =
            item_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order item UUID"))?;
        commerce
            .orders()
            .remove_item(ord_id, ord_item_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to remove order item", e))
    }

    #[napi]
    pub async fn remove_item_with(
        &self,
        order_id: String,
        item_id: String,
        input: Option<RemoveOrderItemInput>,
    ) -> Result<()> {
        let commerce = self.commerce.get()?;
        let ord_id =
            order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let ord_item_id =
            item_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order item UUID"))?;
        let opts = input.unwrap_or_default();
        commerce
            .orders()
            .remove_item_with(
                ord_id,
                ord_item_id,
                stateset_core::RemoveOrderItem {
                    allow_overpayment: opts.allow_overpayment.unwrap_or(false),
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to remove order item", e))
    }

    #[napi]
    pub async fn cancel_with(
        &self,
        id: String,
        input: Option<CancelOrderInput>,
    ) -> Result<OrderOutput> {
        let commerce = self.commerce.get()?;
        let ord_id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let opts = input.unwrap_or_default();
        let order = commerce
            .orders()
            .cancel_with(
                ord_id,
                stateset_core::CancelOrder { void_payments: opts.void_payments.unwrap_or(false) },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel order", e))?;
        convert_output(order)
    }

    #[napi]
    pub async fn ship_lines(
        &self,
        id: String,
        tracking_number: Option<String>,
        lines: Option<Vec<ShipmentLineInput>>,
    ) -> Result<OrderOutput> {
        let commerce = self.commerce.get()?;
        let ord_id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let parsed_lines = lines
            .map(|items| {
                items
                    .into_iter()
                    .map(|l| {
                        let order_item_id = l
                            .order_item_id
                            .parse()
                            .map_err(|_| coded(ErrCode::Validation, "Invalid order item UUID"))?;
                        Ok(stateset_core::ShipmentLineInput { order_item_id, quantity: l.quantity })
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?;
        let order = commerce
            .orders()
            .ship_lines(ord_id, tracking_number.as_deref(), parsed_lines)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to ship order lines", e))?;
        convert_output(order)
    }

    #[napi]
    pub async fn deliver(&self, id: String) -> Result<OrderOutput> {
        let commerce = self.commerce.get()?;
        let ord_id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let order = commerce
            .orders()
            .deliver(ord_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to deliver order", e))?;
        convert_output(order)
    }
}
