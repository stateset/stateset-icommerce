//! Typed storefront cart, customer, product, shipment, order, x402, and A2A mutations.
use super::*;
use crate::sqlite as db;
use rust_decimal::Decimal;

impl SqliteKernelExecutor {
    /// Execute `carts.delete` under the configured kernel policy.
    pub fn execute_delete_cart(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CartId>> {
        self.repository_step(command, "carts.delete", "cart", "carts.delete.v1", |tx| {
            let p = &command.payload;
            let repo = SqliteCartRepository::new(self.pool.clone());
            repo.delete_tx(tx, p.cart_id)?;
            let result = p.cart_id;
            Ok((p.cart_id.to_string(), result))
        })
    }

    /// Execute `carts.items.clear` under the configured kernel policy.
    pub fn execute_clear_cart_items(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CartId>> {
        self.repository_step(command, "carts.items.clear", "cart", "carts.items.clear.v1", |tx| {
            let p = &command.payload;
            let repo = SqliteCartRepository::new(self.pool.clone());
            repo.clear_items_tx(tx, p.cart_id)?;
            let result = p.cart_id;
            Ok((p.cart_id.to_string(), result))
        })
    }

    /// Execute `carts.discount.remove` under the configured kernel policy.
    pub fn execute_remove_cart_discount(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.discount.remove",
            "cart",
            "carts.discount.remove.v1",
            |tx| {
                let p = &command.payload;
                let repo = SqliteCartRepository::new(self.pool.clone());
                let result = repo.remove_discount_tx(tx, p.cart_id).map_err(db::map_db_error)?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
    }

    /// Execute `carts.ready_for_payment` under the configured kernel policy.
    pub fn execute_mark_cart_ready_for_payment(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.ready_for_payment",
            "cart",
            "carts.ready_for_payment.v1",
            |tx| {
                let p = &command.payload;
                let repo = SqliteCartRepository::new(self.pool.clone());
                let result =
                    repo.mark_ready_for_payment_tx(tx, p.cart_id).map_err(db::map_db_error)?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
    }

    /// Execute `carts.checkout.begin` under the configured kernel policy.
    pub fn execute_begin_cart_checkout(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.checkout.begin",
            "cart",
            "carts.checkout.begin.v1",
            |tx| {
                let p = &command.payload;
                let repo = SqliteCartRepository::new(self.pool.clone());
                let result = repo.begin_checkout_tx(tx, p.cart_id).map_err(db::map_db_error)?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
    }

    /// Execute `carts.cancel` under the configured kernel policy.
    pub fn execute_cancel_cart(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.cancel", "cart", "carts.cancel.v1", |tx| {
            let p = &command.payload;
            let repo = SqliteCartRepository::new(self.pool.clone());
            let result = repo.cancel_tx(tx, p.cart_id).map_err(db::map_db_error)?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
    }

    /// Execute `carts.abandon` under the configured kernel policy.
    pub fn execute_abandon_cart(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.abandon", "cart", "carts.abandon.v1", |tx| {
            let p = &command.payload;
            let repo = SqliteCartRepository::new(self.pool.clone());
            let result = repo.abandon_tx(tx, p.cart_id).map_err(db::map_db_error)?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
    }

    /// Execute `carts.expire` under the configured kernel policy.
    pub fn execute_expire_cart(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.expire", "cart", "carts.expire.v1", |tx| {
            let p = &command.payload;
            let repo = SqliteCartRepository::new(self.pool.clone());
            let result = repo.expire_tx(tx, p.cart_id).map_err(db::map_db_error)?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
    }

    /// Execute `carts.inventory.reserve` under the configured kernel policy.
    pub fn execute_reserve_cart_inventory(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.inventory.reserve",
            "cart",
            "carts.inventory.reserve.v1",
            |tx| {
                let p = &command.payload;
                let repo = SqliteCartRepository::new(self.pool.clone());
                let result = repo.reserve_inventory_tx(tx, p.cart_id).map_err(db::map_db_error)?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
    }

    /// Execute `carts.inventory.release` under the configured kernel policy.
    pub fn execute_release_cart_inventory(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.inventory.release",
            "cart",
            "carts.inventory.release.v1",
            |tx| {
                let p = &command.payload;
                let repo = SqliteCartRepository::new(self.pool.clone());
                let result = repo.release_inventory_tx(tx, p.cart_id).map_err(db::map_db_error)?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
    }

    /// Execute `carts.recalculate` under the configured kernel policy.
    pub fn execute_recalculate_cart(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.recalculate", "cart", "carts.recalculate.v1", |tx| {
            let p = &command.payload;
            let repo = SqliteCartRepository::new(self.pool.clone());
            let result = repo.recalculate_tx(tx, p.cart_id).map_err(db::map_db_error)?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
    }

    /// Execute `carts.item.update` under the configured kernel policy.
    pub fn execute_update_cart_item(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartItemQuantity>,
    ) -> Result<ExecutionReceipt<stateset_core::CartItem>> {
        self.repository_quantity_step(
            command,
            "carts.item.update",
            "cart_item",
            "carts.item.update.v1",
            |tx| {
                let p = &command.payload;
                let repo = SqliteCartRepository::new(self.pool.clone());
                let result = repo.update_item_tx(
                    tx,
                    p.item_id,
                    stateset_core::UpdateCartItem {
                        quantity: Some(p.quantity),
                        ..Default::default()
                    },
                )?;
                let observed_qty = Decimal::from(result.quantity);
                Ok((p.item_id.to_string(), result, observed_qty))
            },
        )
    }

    /// Execute `carts.item.remove` under the configured kernel policy.
    pub fn execute_remove_cart_item(
        &self,
        command: &CommandEnvelope<stateset_core::CartItemTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "carts.item.remove",
            "cart_item",
            "carts.item.remove.v1",
            |tx| {
                let p = &command.payload;
                let repo = SqliteCartRepository::new(self.pool.clone());
                repo.remove_item_tx(tx, p.item_id)?;
                let result = p.item_id;
                Ok((p.item_id.to_string(), result))
            },
        )
    }

    /// Execute `carts.update` under the configured kernel policy.
    pub fn execute_update_cart(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.update", "cart", "carts.update.v1", |tx| {
            let p = &command.payload;
            if p.coupon_code.is_some() {
                return Err(CommerceError::ValidationError(
                    "Coupon updates require carts.update_with_coupon".into(),
                ));
            }
            let repo = SqliteCartRepository::new(self.pool.clone());
            let result = repo.update_tx(tx, p.cart_id, p.to_update())?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
    }

    /// Execute `carts.update_with_coupon` under the configured kernel policy.
    pub fn execute_update_cart_with_coupon(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.update_with_coupon",
            "cart",
            "carts.update_with_coupon.v1",
            |tx| {
                let p = &command.payload;
                let coupon = p.coupon_code.as_deref().ok_or_else(|| {
                    CommerceError::ValidationError("A coupon code is required".into())
                })?;
                let repo = SqliteCartRepository::new(self.pool.clone());
                repo.update_tx(tx, p.cart_id, p.to_update())?;
                let result = repo.apply_discount_in_tx(tx, p.cart_id, coupon)?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
    }

    /// Execute `carts.billing_address.set` under the configured kernel policy.
    pub fn execute_set_cart_billing_address(
        &self,
        command: &CommandEnvelope<stateset_core::SetCartBillingAddress>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.billing_address.set",
            "cart",
            "carts.billing_address.set.v1",
            |tx| {
                let p = &command.payload;
                let repo = SqliteCartRepository::new(self.pool.clone());
                let result = repo
                    .set_billing_address_tx(tx, p.cart_id, &p.address)
                    .map_err(db::map_db_error)?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
    }

    /// Execute `carts.shipping.set` under the configured kernel policy.
    pub fn execute_set_cart_shipping(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartShipping>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.shipping.set", "cart", "carts.shipping.set.v1", |tx| {
            let p = &command.payload;
            let repo = SqliteCartRepository::new(self.pool.clone());
            let result = repo.set_shipping_tx(tx, p.cart_id, p.shipping.clone())?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
    }

    /// Execute `carts.tax.set` under the configured kernel policy.
    pub fn execute_set_cart_tax(
        &self,
        command: &CommandEnvelope<stateset_core::SetExplicitCartTax>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_money_step(command, "carts.tax.set", "cart", "carts.tax.set.v1", |tx| {
            let p = &command.payload;
            let repo = SqliteCartRepository::new(self.pool.clone());
            let result = repo.set_tax_tx(tx, p.cart_id, p.amount)?;
            let result = redact_payment_token(result);
            let amount = result.tax_amount;
            let currency = result.currency;
            let counterparty = result.customer_id.map(|cid| format!("customer:{cid}"));
            Ok((p.cart_id.to_string(), result, amount, currency, counterparty))
        })
    }
    /// Execute `customers.update` under the configured kernel policy.
    pub fn execute_update_customer(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomerDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Customer>> {
        self.repository_step(command, "customers.update", "customer", "customers.update.v1", |tx| {
            let p = &command.payload;
            if p.changes.status.is_some() {
                return Err(CommerceError::ValidationError(
                    "The status change must match its governed capability".into(),
                ));
            }
            let result = db::SqliteCustomerRepository::update_customer_tx(tx, p.id, &p.changes)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `customers.update_status` under the configured kernel policy.
    pub fn execute_update_customer_status(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomerDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Customer>> {
        self.repository_step(
            command,
            "customers.update_status",
            "customer",
            "customers.update_status.v1",
            |tx| {
                let p = &command.payload;
                if p.changes.status.is_none() {
                    return Err(CommerceError::ValidationError(
                        "The status change must match its governed capability".into(),
                    ));
                }
                let result =
                    db::SqliteCustomerRepository::update_customer_tx(tx, p.id, &p.changes)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `customers.delete` under the configured kernel policy.
    pub fn execute_delete_customer(
        &self,
        command: &CommandEnvelope<stateset_core::CustomerTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomerId>> {
        self.repository_step(command, "customers.delete", "customer", "customers.delete.v1", |tx| {
            let p = &command.payload;
            db::SqliteCustomerRepository::delete_customer_tx(tx, p.id)?;
            let result = p.id;
            Ok((result.to_string(), result))
        })
    }

    /// Execute `products.update` under the configured kernel policy.
    pub fn execute_update_product(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeProductDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(command, "products.update", "product", "products.update.v1", |tx| {
            let p = &command.payload;
            if p.changes.status.is_some() {
                return Err(CommerceError::ValidationError(
                    "The status change must match its governed capability".into(),
                ));
            }
            let result = db::SqliteProductRepository::update_product_tx(tx, p.id, &p.changes)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `products.update_status` under the configured kernel policy.
    pub fn execute_update_product_status(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeProductDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(
            command,
            "products.update_status",
            "product",
            "products.update_status.v1",
            |tx| {
                let p = &command.payload;
                if p.changes.status.is_none() {
                    return Err(CommerceError::ValidationError(
                        "The status change must match its governed capability".into(),
                    ));
                }
                let result = db::SqliteProductRepository::update_product_tx(tx, p.id, &p.changes)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `products.delete` under the configured kernel policy.
    pub fn execute_delete_product(
        &self,
        command: &CommandEnvelope<stateset_core::ProductTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductId>> {
        self.repository_step(command, "products.delete", "product", "products.delete.v1", |tx| {
            let p = &command.payload;
            db::SqliteProductRepository::archive_product_tx(tx, p.id)?;
            let result = p.id;
            Ok((result.to_string(), result))
        })
    }

    /// Execute `products.activate` under the configured kernel policy.
    pub fn execute_activate_product(
        &self,
        command: &CommandEnvelope<stateset_core::ProductTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(
            command,
            "products.activate",
            "product",
            "products.activate.v1",
            |tx| {
                let p = &command.payload;
                let change = stateset_core::UpdateProduct {
                    status: Some(stateset_core::ProductStatus::Active),
                    ..Default::default()
                };
                let result = db::SqliteProductRepository::update_product_tx(tx, p.id, &change)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `products.archive` under the configured kernel policy.
    pub fn execute_archive_product(
        &self,
        command: &CommandEnvelope<stateset_core::ProductTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(command, "products.archive", "product", "products.archive.v1", |tx| {
            let p = &command.payload;
            let change = stateset_core::UpdateProduct {
                status: Some(stateset_core::ProductStatus::Archived),
                ..Default::default()
            };
            let result = db::SqliteProductRepository::update_product_tx(tx, p.id, &change)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `customers.find_or_create` under the configured kernel policy.
    pub fn execute_find_or_create_customer(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCustomer>,
    ) -> Result<ExecutionReceipt<stateset_core::Customer>> {
        self.repository_step(
            command,
            "customers.find_or_create",
            "customer",
            "customers.find_or_create.v1",
            |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(p)?;
                let result = db::customers::get_or_create_customer_with_conn(tx, p)?.0;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `customers.address.add` under the configured kernel policy.
    pub fn execute_add_customer_address(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCustomerAddress>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomerAddress>> {
        self.repository_step(
            command,
            "customers.address.add",
            "customer",
            "customers.address.add.v1",
            |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(p)?;
                let result = db::SqliteCustomerRepository::add_address_tx(tx, p.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `customers.address.update` under the configured kernel policy.
    pub fn execute_update_customer_address(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomerAddress>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomerAddress>> {
        self.repository_step(
            command,
            "customers.address.update",
            "customer",
            "customers.address.update.v1",
            |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(&p.changes)?;
                let result = db::SqliteCustomerRepository::update_address_tx(
                    tx,
                    p.address_id,
                    p.changes.clone(),
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `customers.address.delete` under the configured kernel policy.
    pub fn execute_delete_customer_address(
        &self,
        command: &CommandEnvelope<stateset_core::CustomerAddressTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "customers.address.delete",
            "customer",
            "customers.address.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteCustomerRepository::delete_address_tx(tx, p.address_id)?;
                let result = p.address_id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `customers.address.set_default` under the configured kernel policy.
    pub fn execute_set_default_customer_address(
        &self,
        command: &CommandEnvelope<stateset_core::SetDefaultCustomerAddress>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "customers.address.set_default",
            "customer",
            "customers.address.set_default.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteCustomerRepository::set_default_address_tx(
                    tx,
                    p.customer_id,
                    p.address_id,
                    p.address_type,
                )?;
                let result = p.address_id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `products.variant.add` under the configured kernel policy.
    pub fn execute_add_product_variant(
        &self,
        command: &CommandEnvelope<stateset_core::AddCatalogVariant>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductVariant>> {
        self.repository_step(
            command,
            "products.variant.add",
            "product",
            "products.variant.add.v1",
            |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(&p.variant)?;
                let result =
                    db::SqliteProductRepository::add_variant_tx(tx, p.id, p.variant.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `products.variant.update` under the configured kernel policy.
    pub fn execute_update_product_variant(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateCatalogVariant>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductVariant>> {
        self.repository_step(
            command,
            "products.variant.update",
            "product",
            "products.variant.update.v1",
            |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(&p.variant)?;
                let result =
                    db::SqliteProductRepository::update_variant_tx(tx, p.id, p.variant.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `products.variant.delete` under the configured kernel policy.
    pub fn execute_delete_product_variant(
        &self,
        command: &CommandEnvelope<stateset_core::VariantTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "products.variant.delete",
            "product",
            "products.variant.delete.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteProductRepository::delete_variant_tx(tx, p.id)?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
    }

    /// Execute `shipments.update` under the configured kernel policy.
    pub fn execute_update_shipment(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeShipmentDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(command, "shipments.update", "shipment", "shipments.update.v1", |tx| {
            let p = &command.payload;
            if p.status.is_some() || p.status == Some(stateset_core::ShipmentStatus::Cancelled) {
                return Err(CommerceError::ValidationError(
                    "The shipment lifecycle operation must match its capability".into(),
                ));
            }
            let result = db::SqliteShipmentRepository::update_tx(tx, p.id, p.to_update())?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `shipments.update_status` under the configured kernel policy.
    pub fn execute_update_shipment_status(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeShipmentDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.update_status",
            "shipment",
            "shipments.update_status.v1",
            |tx| {
                let p = &command.payload;
                if p.status.is_none() || p.status == Some(stateset_core::ShipmentStatus::Cancelled)
                {
                    return Err(CommerceError::ValidationError(
                        "The shipment lifecycle operation must match its capability".into(),
                    ));
                }
                let result = db::SqliteShipmentRepository::update_tx(tx, p.id, p.to_update())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `shipments.ship` under the configured kernel policy.
    pub fn execute_ship_shipment(
        &self,
        command: &CommandEnvelope<stateset_core::ShipParcel>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(command, "shipments.ship", "shipment", "shipments.ship.v1", |tx| {
            let p = &command.payload;
            let update = stateset_core::UpdateShipment {
                status: Some(stateset_core::ShipmentStatus::Shipped),
                expected_version: p.expected_version,
                tracking_number: p.tracking_number.clone(),
                ..Default::default()
            };
            let result = db::SqliteShipmentRepository::update_tx(tx, p.id, update)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `shipments.deliver` under the configured kernel policy.
    pub fn execute_deliver_shipment(
        &self,
        command: &CommandEnvelope<stateset_core::ParcelTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.deliver",
            "shipment",
            "shipments.deliver.v1",
            |tx| {
                let p = &command.payload;
                let update = stateset_core::UpdateShipment {
                    status: Some(stateset_core::ShipmentStatus::Delivered),
                    expected_version: p.expected_version,
                    ..Default::default()
                };
                let result = db::SqliteShipmentRepository::update_tx(tx, p.id, update)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `shipments.cancel` under the configured kernel policy.
    pub fn execute_cancel_shipment(
        &self,
        command: &CommandEnvelope<stateset_core::ParcelTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(command, "shipments.cancel", "shipment", "shipments.cancel.v1", |tx| {
            let p = &command.payload;
            let update = stateset_core::UpdateShipment {
                status: Some(stateset_core::ShipmentStatus::Cancelled),
                expected_version: p.expected_version,
                ..Default::default()
            };
            let result = db::SqliteShipmentRepository::update_tx(tx, p.id, update)?;
            Ok((result.id.to_string(), result))
        })
    }

    /// Execute `shipments.item.add` under the configured kernel policy.
    pub fn execute_add_shipment_item(
        &self,
        command: &CommandEnvelope<stateset_core::AddParcelItem>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipmentItem>> {
        self.repository_step(
            command,
            "shipments.item.add",
            "shipment",
            "shipments.item.add.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteShipmentRepository::add_item_with_version_tx(
                    tx,
                    p.id,
                    p.item.clone(),
                    p.expected_version,
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `shipments.item.remove` under the configured kernel policy.
    pub fn execute_remove_shipment_item(
        &self,
        command: &CommandEnvelope<stateset_core::RemoveParcelItem>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "shipments.item.remove",
            "shipment",
            "shipments.item.remove.v1",
            |tx| {
                let p = &command.payload;
                db::SqliteShipmentRepository::remove_item_with_version_tx(
                    tx,
                    p.item_id,
                    p.expected_version,
                )?;
                let result = p.item_id;
                Ok((result.to_string(), result))
            },
        )
    }
    /// Execute `orders.create` under the configured kernel policy.
    pub fn execute_create_order(
        &self,
        command: &CommandEnvelope<stateset_core::CreateQuotedOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::Order>> {
        self.repository_money_step(command, "orders.create", "order", "orders.create.v1", |tx| {
            let p = &command.payload;
            let mut input = p.order_input()?;
            for item in &mut input.items {
                if let Some((product, variant)) = tx
                    .query_row(
                        "SELECT product_id,id FROM product_variants WHERE sku=?",
                        [&item.sku],
                        |r| {
                            Ok((
                                db::parse_uuid_row(
                                    &r.get::<_, String>(0)?,
                                    "variant",
                                    "product_id",
                                )?,
                                db::parse_uuid_row(&r.get::<_, String>(1)?, "variant", "id")?,
                            ))
                        },
                    )
                    .optional()
                    .map_err(db::map_db_error)?
                {
                    item.product_id = product.into();
                    item.variant_id = Some(variant);
                }
            }
            db::SqliteOrderRepository::validate_order_input(&input)?;
            let order = if let Some(cart) = p.cart_id {
                let owner: Option<String> = tx
                    .query_row(
                        "SELECT customer_id FROM carts WHERE id=?",
                        [cart.to_string()],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(db::map_db_error)?
                    .ok_or(CommerceError::NotFound)?;
                if owner.is_some_and(|owner| owner != p.customer_id.to_string()) {
                    return Err(CommerceError::Conflict(
                        "Cart belongs to a different customer".into(),
                    ));
                }
                if let Some(coupon) = &p.coupon_code {
                    db::SqliteOrderRepository::new(self.pool.clone())
                        .create_order_with_coupon_tx(tx, cart, &input, coupon)
                        .map_err(db::map_db_error)?
                } else {
                    db::SqliteOrderRepository::create_from_cart_in_tx(tx, cart.into_uuid(), &input)
                        .map_err(db::map_db_error)?
                }
            } else {
                db::SqliteOrderRepository::create_internal_in_tx(tx, None, false, &input)
                    .map_err(db::map_db_error)?
            };
            let result = p.confirm_order(order)?;
            let amount = result.total_amount;
            let currency = result.currency;
            let counterparty = Some(format!("customer:{}", result.customer_id));
            Ok((result.id.to_string(), result, amount, currency, counterparty))
        })
    }

    /// Execute `x402.intent.cancel` under the configured kernel policy.
    pub fn execute_cancel_x402_intent(
        &self,
        command: &CommandEnvelope<stateset_core::X402IntentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::X402PaymentIntent>> {
        self.repository_step(
            command,
            "x402.intent.cancel",
            "x402_payment_intent",
            "x402.intent.cancel.v1",
            |tx| {
                let result = db::SqliteX402PaymentIntentRepository::cancel_tx(
                    tx,
                    command.payload.intent_id,
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `a2a.credit_terms.create` under the configured kernel policy.
    pub fn execute_create_a2a_credit_terms(
        &self,
        command: &CommandEnvelope<stateset_core::CreateA2ACreditTermsCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2ACreditTerms>> {
        self.repository_step(
            command,
            "a2a.credit_terms.create",
            "a2a_credit_terms",
            "a2a.credit_terms.create.v1",
            |tx| {
                let tenant_id = command
                    .principal
                    .tenant_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| CommerceError::ValidationError("tenant_id is required".into()))?
                    .to_string();
                let p = &command.payload;
                let result = db::SqliteA2ACreditTermsRepository::create_terms_tx(
                    tx,
                    stateset_core::CreateA2ACreditTerms {
                        tenant_id,
                        creditor_agent_id: p.creditor_agent_id.clone(),
                        debtor_agent_id: p.debtor_agent_id.clone(),
                        credit_limit: p.credit_limit,
                        currency: p.currency.clone(),
                        payment_terms: p.payment_terms,
                        min_trust_tier: p.min_trust_tier.clone(),
                    },
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `a2a.credit_terms.charge` under the configured kernel policy.
    pub fn execute_charge_a2a_credit_terms(
        &self,
        command: &CommandEnvelope<stateset_core::A2ACreditMovementCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2ACreditTermsMovementResult>> {
        self.repository_step(
            command,
            "a2a.credit_terms.charge",
            "a2a_credit_terms",
            "a2a.credit_terms.charge.v1",
            |tx| {
                let tenant_id = command
                    .principal
                    .tenant_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| CommerceError::ValidationError("tenant_id is required".into()))?
                    .to_string();
                let p = &command.payload;
                let (terms, entry) = db::SqliteA2ACreditTermsRepository::apply_movement_tx(
                    tx,
                    stateset_core::A2ACreditMovement {
                        tenant_id,
                        terms_id: p.terms_id,
                        amount: p.amount,
                        reference_id: p.reference_id.clone(),
                        notes: p.notes.clone(),
                    },
                    stateset_core::A2ACreditEntryType::Charge,
                )?;
                Ok((
                    terms.id.to_string(),
                    stateset_core::A2ACreditTermsMovementResult { terms, entry },
                ))
            },
        )
    }

    /// Execute `a2a.credit_terms.payment.record` under the configured kernel policy.
    pub fn execute_record_a2a_credit_terms_payment(
        &self,
        command: &CommandEnvelope<stateset_core::A2ACreditMovementCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2ACreditTermsMovementResult>> {
        self.repository_step(
            command,
            "a2a.credit_terms.payment.record",
            "a2a_credit_terms",
            "a2a.credit_terms.payment.record.v1",
            |tx| {
                let tenant_id = command
                    .principal
                    .tenant_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| CommerceError::ValidationError("tenant_id is required".into()))?
                    .to_string();
                let p = &command.payload;
                let (terms, entry) = db::SqliteA2ACreditTermsRepository::apply_movement_tx(
                    tx,
                    stateset_core::A2ACreditMovement {
                        tenant_id,
                        terms_id: p.terms_id,
                        amount: p.amount,
                        reference_id: p.reference_id.clone(),
                        notes: p.notes.clone(),
                    },
                    stateset_core::A2ACreditEntryType::Payment,
                )?;
                Ok((
                    terms.id.to_string(),
                    stateset_core::A2ACreditTermsMovementResult { terms, entry },
                ))
            },
        )
    }

    /// Execute `agent_cards.update` under the configured kernel policy.
    pub fn execute_update_agent_card(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeAgentCard>,
    ) -> Result<ExecutionReceipt<stateset_core::AgentCard>> {
        self.repository_step(
            command,
            "agent_cards.update",
            "agent_card",
            "agent_cards.update.v1",
            |tx| {
                let p = &command.payload;
                let result =
                    db::SqliteAgentCardRepository::update_tx(tx, p.agent_id, p.changes.clone())?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `agent_cards.suspend` under the configured kernel policy.
    pub fn execute_suspend_agent_card(
        &self,
        command: &CommandEnvelope<stateset_core::SuspendAgentCard>,
    ) -> Result<ExecutionReceipt<stateset_core::AgentCard>> {
        self.repository_step(
            command,
            "agent_cards.suspend",
            "agent_card",
            "agent_cards.suspend.v1",
            |tx| {
                let p = &command.payload;
                if p.reason.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Suspension reason is required".into(),
                    ));
                }
                let result = db::SqliteAgentCardRepository::suspend_tx(tx, p.agent_id, &p.reason)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `agent_cards.reactivate` under the configured kernel policy.
    pub fn execute_reactivate_agent_card(
        &self,
        command: &CommandEnvelope<stateset_core::AgentCardTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::AgentCard>> {
        self.repository_step(
            command,
            "agent_cards.reactivate",
            "agent_card",
            "agent_cards.reactivate.v1",
            |tx| {
                let result =
                    db::SqliteAgentCardRepository::reactivate_tx(tx, command.payload.agent_id)?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `a2a.purchase.status.update` under the configured kernel policy.
    pub fn execute_update_a2a_purchase_status(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateA2APurchaseStatusCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2APurchase>> {
        self.repository_step(
            command,
            "a2a.purchase.status.update",
            "a2a_purchase",
            "a2a.purchase.status.update.v1",
            |tx| {
                let p = &command.payload;
                let result = db::SqliteA2ARepository::update_purchase_status_tx(
                    tx,
                    p.purchase_id,
                    p.status,
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }

    /// Execute `a2a.purchase.confirm_delivery` under the configured kernel policy.
    pub fn execute_confirm_a2a_delivery(
        &self,
        command: &CommandEnvelope<stateset_core::ConfirmA2ADeliveryCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2APurchase>> {
        self.repository_step(
            command,
            "a2a.purchase.confirm_delivery",
            "a2a_purchase",
            "a2a.purchase.confirm_delivery.v1",
            |tx| {
                let p = &command.payload;
                if let Some(rating) = p.rating
                    && !(1..=5).contains(&rating)
                {
                    return Err(CommerceError::ValidationError(
                        "Delivery rating must be between 1 and 5".into(),
                    ));
                }
                let result = db::SqliteA2ARepository::confirm_delivery_tx(
                    tx,
                    p.purchase_id,
                    &p.signature,
                    p.rating,
                    p.feedback.as_deref(),
                )?;
                Ok((result.id.to_string(), result))
            },
        )
    }
}
