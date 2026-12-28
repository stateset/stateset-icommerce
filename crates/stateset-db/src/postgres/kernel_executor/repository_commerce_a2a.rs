//! Typed storefront cart, customer, product, shipment, order, x402, and A2A mutations.
use super::*;
use crate::postgres as db;
use rust_decimal::Decimal;

impl PgKernelExecutor {
    /// Execute `carts.delete` under the configured kernel policy.
    pub async fn execute_delete_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CartId>> {
        self.repository_step(command, "carts.delete", "cart", "carts.delete.v1", async |tx| {
            let p = &command.payload;
            let repo = PgCartRepository::new(self.pool.clone());
            repo.delete_tx(tx, p.cart_id.into_uuid()).await?;
            let result = p.cart_id;
            Ok((p.cart_id.to_string(), result))
        })
        .await
    }

    /// Execute `carts.items.clear` under the configured kernel policy.
    pub async fn execute_clear_cart_items_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CartId>> {
        self.repository_step(
            command,
            "carts.items.clear",
            "cart",
            "carts.items.clear.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                repo.clear_items_tx(tx, p.cart_id.into_uuid()).await?;
                let result = p.cart_id;
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.discount.remove` under the configured kernel policy.
    pub async fn execute_remove_cart_discount_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.discount.remove",
            "cart",
            "carts.discount.remove.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.remove_discount_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.ready_for_payment` under the configured kernel policy.
    pub async fn execute_mark_cart_ready_for_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.ready_for_payment",
            "cart",
            "carts.ready_for_payment.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.mark_ready_for_payment_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.checkout.begin` under the configured kernel policy.
    pub async fn execute_begin_cart_checkout_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.checkout.begin",
            "cart",
            "carts.checkout.begin.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.begin_checkout_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.cancel` under the configured kernel policy.
    pub async fn execute_cancel_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.cancel", "cart", "carts.cancel.v1", async |tx| {
            let p = &command.payload;
            let repo = PgCartRepository::new(self.pool.clone());
            let result = repo.cancel_tx(tx, p.cart_id.into_uuid()).await?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
        .await
    }

    /// Execute `carts.abandon` under the configured kernel policy.
    pub async fn execute_abandon_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.abandon", "cart", "carts.abandon.v1", async |tx| {
            let p = &command.payload;
            let repo = PgCartRepository::new(self.pool.clone());
            let result = repo.abandon_tx(tx, p.cart_id.into_uuid()).await?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
        .await
    }

    /// Execute `carts.expire` under the configured kernel policy.
    pub async fn execute_expire_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.expire", "cart", "carts.expire.v1", async |tx| {
            let p = &command.payload;
            let repo = PgCartRepository::new(self.pool.clone());
            let result = repo.expire_tx(tx, p.cart_id.into_uuid()).await?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
        .await
    }

    /// Execute `carts.inventory.reserve` under the configured kernel policy.
    pub async fn execute_reserve_cart_inventory_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.inventory.reserve",
            "cart",
            "carts.inventory.reserve.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.reserve_inventory_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.inventory.release` under the configured kernel policy.
    pub async fn execute_release_cart_inventory_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.inventory.release",
            "cart",
            "carts.inventory.release.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.release_inventory_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.recalculate` under the configured kernel policy.
    pub async fn execute_recalculate_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.recalculate",
            "cart",
            "carts.recalculate.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.recalculate_tx(tx, p.cart_id.into_uuid()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.item.update` under the configured kernel policy.
    pub async fn execute_update_cart_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartItemQuantity>,
    ) -> Result<ExecutionReceipt<stateset_core::CartItem>> {
        self.repository_quantity_step(
            command,
            "carts.item.update",
            "cart_item",
            "carts.item.update.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo
                    .update_item_tx(
                        tx,
                        p.item_id,
                        stateset_core::UpdateCartItem {
                            quantity: Some(p.quantity),
                            ..Default::default()
                        },
                    )
                    .await?;
                let observed_qty = Decimal::from(result.quantity);
                Ok((p.item_id.to_string(), result, observed_qty))
            },
        )
        .await
    }

    /// Execute `carts.item.remove` under the configured kernel policy.
    pub async fn execute_remove_cart_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::CartItemTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "carts.item.remove",
            "cart_item",
            "carts.item.remove.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                repo.remove_item_tx(tx, p.item_id).await?;
                let result = p.item_id;
                Ok((p.item_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.update` under the configured kernel policy.
    pub async fn execute_update_cart_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(command, "carts.update", "cart", "carts.update.v1", async |tx| {
            let p = &command.payload;
            if p.coupon_code.is_some() {
                return Err(CommerceError::ValidationError(
                    "Coupon updates require carts.update_with_coupon".into(),
                ));
            }
            let repo = PgCartRepository::new(self.pool.clone());
            let result = repo.update_tx(tx, p.cart_id.into_uuid(), p.to_update()).await?;
            let result = redact_payment_token(result);
            Ok((p.cart_id.to_string(), result))
        })
        .await
    }

    /// Execute `carts.update_with_coupon` under the configured kernel policy.
    pub async fn execute_update_cart_with_coupon_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.update_with_coupon",
            "cart",
            "carts.update_with_coupon.v1",
            async |tx| {
                let p = &command.payload;
                let coupon = p.coupon_code.as_deref().ok_or_else(|| {
                    CommerceError::ValidationError("A coupon code is required".into())
                })?;
                let repo = PgCartRepository::new(self.pool.clone());
                repo.update_tx(tx, p.cart_id.into_uuid(), p.to_update()).await?;
                let result = repo.apply_discount_in_tx(tx, p.cart_id.into_uuid(), coupon).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.billing_address.set` under the configured kernel policy.
    pub async fn execute_set_cart_billing_address_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetCartBillingAddress>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.billing_address.set",
            "cart",
            "carts.billing_address.set.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo
                    .set_billing_address_tx(tx, p.cart_id.into_uuid(), p.address.clone())
                    .await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.shipping.set` under the configured kernel policy.
    pub async fn execute_set_cart_shipping_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCartShipping>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_step(
            command,
            "carts.shipping.set",
            "cart",
            "carts.shipping.set.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result =
                    repo.set_shipping_tx(tx, p.cart_id.into_uuid(), p.shipping.clone()).await?;
                let result = redact_payment_token(result);
                Ok((p.cart_id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `carts.tax.set` under the configured kernel policy.
    pub async fn execute_set_cart_tax_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetExplicitCartTax>,
    ) -> Result<ExecutionReceipt<stateset_core::Cart>> {
        self.repository_money_step(
            command,
            "carts.tax.set",
            "cart",
            "carts.tax.set.v1",
            async |tx| {
                let p = &command.payload;
                let repo = PgCartRepository::new(self.pool.clone());
                let result = repo.set_tax_tx(tx, p.cart_id.into_uuid(), p.amount).await?;
                let result = redact_payment_token(result);
                let amount = result.tax_amount;
                let currency = result.currency;
                let counterparty = result.customer_id.map(|cid| format!("customer:{cid}"));
                Ok((p.cart_id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }
    /// Execute `customers.update` under the configured kernel policy.
    pub async fn execute_update_customer_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomerDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Customer>> {
        self.repository_step(
            command,
            "customers.update",
            "customer",
            "customers.update.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.status.is_some() {
                    return Err(CommerceError::ValidationError(
                        "The status change must match its governed capability".into(),
                    ));
                }
                let result =
                    db::PgCustomerRepository::update_customer_tx(tx.as_mut(), p.id, &p.changes)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.update_status` under the configured kernel policy.
    pub async fn execute_update_customer_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomerDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Customer>> {
        self.repository_step(
            command,
            "customers.update_status",
            "customer",
            "customers.update_status.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.status.is_none() {
                    return Err(CommerceError::ValidationError(
                        "The status change must match its governed capability".into(),
                    ));
                }
                let result =
                    db::PgCustomerRepository::update_customer_tx(tx.as_mut(), p.id, &p.changes)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.delete` under the configured kernel policy.
    pub async fn execute_delete_customer_async(
        &self,
        command: &CommandEnvelope<stateset_core::CustomerTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomerId>> {
        self.repository_step(
            command,
            "customers.delete",
            "customer",
            "customers.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgCustomerRepository::delete_customer_tx(tx.as_mut(), p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.update` under the configured kernel policy.
    pub async fn execute_update_product_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeProductDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(
            command,
            "products.update",
            "product",
            "products.update.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.status.is_some() {
                    return Err(CommerceError::ValidationError(
                        "The status change must match its governed capability".into(),
                    ));
                }
                let result =
                    db::PgProductRepository::update_product_tx(tx.as_mut(), p.id, &p.changes)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.update_status` under the configured kernel policy.
    pub async fn execute_update_product_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeProductDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(
            command,
            "products.update_status",
            "product",
            "products.update_status.v1",
            async |tx| {
                let p = &command.payload;
                if p.changes.status.is_none() {
                    return Err(CommerceError::ValidationError(
                        "The status change must match its governed capability".into(),
                    ));
                }
                let result =
                    db::PgProductRepository::update_product_tx(tx.as_mut(), p.id, &p.changes)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.delete` under the configured kernel policy.
    pub async fn execute_delete_product_async(
        &self,
        command: &CommandEnvelope<stateset_core::ProductTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductId>> {
        self.repository_step(
            command,
            "products.delete",
            "product",
            "products.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgProductRepository::archive_product_tx(tx.as_mut(), p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.activate` under the configured kernel policy.
    pub async fn execute_activate_product_async(
        &self,
        command: &CommandEnvelope<stateset_core::ProductTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(
            command,
            "products.activate",
            "product",
            "products.activate.v1",
            async |tx| {
                let p = &command.payload;
                let change = stateset_core::UpdateProduct {
                    status: Some(stateset_core::ProductStatus::Active),
                    ..Default::default()
                };
                let result =
                    db::PgProductRepository::update_product_tx(tx.as_mut(), p.id, &change).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.archive` under the configured kernel policy.
    pub async fn execute_archive_product_async(
        &self,
        command: &CommandEnvelope<stateset_core::ProductTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Product>> {
        self.repository_step(
            command,
            "products.archive",
            "product",
            "products.archive.v1",
            async |tx| {
                let p = &command.payload;
                let change = stateset_core::UpdateProduct {
                    status: Some(stateset_core::ProductStatus::Archived),
                    ..Default::default()
                };
                let result =
                    db::PgProductRepository::update_product_tx(tx.as_mut(), p.id, &change).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.find_or_create` under the configured kernel policy.
    pub async fn execute_find_or_create_customer_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCustomer>,
    ) -> Result<ExecutionReceipt<stateset_core::Customer>> {
        self.repository_step(
            command,
            "customers.find_or_create",
            "customer",
            "customers.find_or_create.v1",
            async |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(p)?;
                let result =
                    db::customers::get_or_create_customer_with_conn_pg(tx.as_mut(), p).await?.0;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.address.add` under the configured kernel policy.
    pub async fn execute_add_customer_address_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateCustomerAddress>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomerAddress>> {
        self.repository_step(
            command,
            "customers.address.add",
            "customer",
            "customers.address.add.v1",
            async |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(p)?;
                let result = db::PgCustomerRepository::add_address_tx(tx, p.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.address.update` under the configured kernel policy.
    pub async fn execute_update_customer_address_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeCustomerAddress>,
    ) -> Result<ExecutionReceipt<stateset_core::CustomerAddress>> {
        self.repository_step(
            command,
            "customers.address.update",
            "customer",
            "customers.address.update.v1",
            async |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(&p.changes)?;
                let result = db::PgCustomerRepository::update_address_tx(
                    tx,
                    p.address_id,
                    p.changes.clone(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.address.delete` under the configured kernel policy.
    pub async fn execute_delete_customer_address_async(
        &self,
        command: &CommandEnvelope<stateset_core::CustomerAddressTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "customers.address.delete",
            "customer",
            "customers.address.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgCustomerRepository::delete_address_tx(tx, p.address_id).await?;
                let result = p.address_id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `customers.address.set_default` under the configured kernel policy.
    pub async fn execute_set_default_customer_address_async(
        &self,
        command: &CommandEnvelope<stateset_core::SetDefaultCustomerAddress>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "customers.address.set_default",
            "customer",
            "customers.address.set_default.v1",
            async |tx| {
                let p = &command.payload;
                db::PgCustomerRepository::set_default_address_tx(
                    tx,
                    p.customer_id,
                    p.address_id,
                    p.address_type,
                )
                .await?;
                let result = p.address_id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.variant.add` under the configured kernel policy.
    pub async fn execute_add_product_variant_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddCatalogVariant>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductVariant>> {
        self.repository_step(
            command,
            "products.variant.add",
            "product",
            "products.variant.add.v1",
            async |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(&p.variant)?;
                let result =
                    db::PgProductRepository::add_variant_tx(tx, p.id, p.variant.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.variant.update` under the configured kernel policy.
    pub async fn execute_update_product_variant_async(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateCatalogVariant>,
    ) -> Result<ExecutionReceipt<stateset_core::ProductVariant>> {
        self.repository_step(
            command,
            "products.variant.update",
            "product",
            "products.variant.update.v1",
            async |tx| {
                let p = &command.payload;
                stateset_core::Validate::validate(&p.variant)?;
                let result =
                    db::PgProductRepository::update_variant_tx(tx, p.id, p.variant.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `products.variant.delete` under the configured kernel policy.
    pub async fn execute_delete_product_variant_async(
        &self,
        command: &CommandEnvelope<stateset_core::VariantTarget>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "products.variant.delete",
            "product",
            "products.variant.delete.v1",
            async |tx| {
                let p = &command.payload;
                db::PgProductRepository::delete_variant_tx(tx, p.id).await?;
                let result = p.id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.update` under the configured kernel policy.
    pub async fn execute_update_shipment_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeShipmentDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.update",
            "shipment",
            "shipments.update.v1",
            async |tx| {
                let p = &command.payload;
                if p.status.is_some() || p.status == Some(stateset_core::ShipmentStatus::Cancelled)
                {
                    return Err(CommerceError::ValidationError(
                        "The shipment lifecycle operation must match its capability".into(),
                    ));
                }
                let result = db::PgShipmentRepository::update_tx(
                    tx.as_mut(),
                    p.id.into_uuid(),
                    p.to_update(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.update_status` under the configured kernel policy.
    pub async fn execute_update_shipment_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeShipmentDetails>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.update_status",
            "shipment",
            "shipments.update_status.v1",
            async |tx| {
                let p = &command.payload;
                if p.status.is_none() || p.status == Some(stateset_core::ShipmentStatus::Cancelled)
                {
                    return Err(CommerceError::ValidationError(
                        "The shipment lifecycle operation must match its capability".into(),
                    ));
                }
                let result = db::PgShipmentRepository::update_tx(
                    tx.as_mut(),
                    p.id.into_uuid(),
                    p.to_update(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.ship` under the configured kernel policy.
    pub async fn execute_ship_shipment_async(
        &self,
        command: &CommandEnvelope<stateset_core::ShipParcel>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.ship",
            "shipment",
            "shipments.ship.v1",
            async |tx| {
                let p = &command.payload;
                let update = stateset_core::UpdateShipment {
                    status: Some(stateset_core::ShipmentStatus::Shipped),
                    expected_version: p.expected_version,
                    tracking_number: p.tracking_number.clone(),
                    ..Default::default()
                };
                let result =
                    db::PgShipmentRepository::update_tx(tx.as_mut(), p.id.into_uuid(), update)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.deliver` under the configured kernel policy.
    pub async fn execute_deliver_shipment_async(
        &self,
        command: &CommandEnvelope<stateset_core::ParcelTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.deliver",
            "shipment",
            "shipments.deliver.v1",
            async |tx| {
                let p = &command.payload;
                let update = stateset_core::UpdateShipment {
                    status: Some(stateset_core::ShipmentStatus::Delivered),
                    expected_version: p.expected_version,
                    ..Default::default()
                };
                let result =
                    db::PgShipmentRepository::update_tx(tx.as_mut(), p.id.into_uuid(), update)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.cancel` under the configured kernel policy.
    pub async fn execute_cancel_shipment_async(
        &self,
        command: &CommandEnvelope<stateset_core::ParcelTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::Shipment>> {
        self.repository_step(
            command,
            "shipments.cancel",
            "shipment",
            "shipments.cancel.v1",
            async |tx| {
                let p = &command.payload;
                let update = stateset_core::UpdateShipment {
                    status: Some(stateset_core::ShipmentStatus::Cancelled),
                    expected_version: p.expected_version,
                    ..Default::default()
                };
                let result =
                    db::PgShipmentRepository::update_tx(tx.as_mut(), p.id.into_uuid(), update)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.item.add` under the configured kernel policy.
    pub async fn execute_add_shipment_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::AddParcelItem>,
    ) -> Result<ExecutionReceipt<stateset_core::ShipmentItem>> {
        self.repository_step(
            command,
            "shipments.item.add",
            "shipment",
            "shipments.item.add.v1",
            async |tx| {
                let p = &command.payload;
                let result = db::PgShipmentRepository::add_item_with_version_tx(
                    tx,
                    p.id.into_uuid(),
                    p.item.clone(),
                    p.expected_version,
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `shipments.item.remove` under the configured kernel policy.
    pub async fn execute_remove_shipment_item_async(
        &self,
        command: &CommandEnvelope<stateset_core::RemoveParcelItem>,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.repository_step(
            command,
            "shipments.item.remove",
            "shipment",
            "shipments.item.remove.v1",
            async |tx| {
                let p = &command.payload;
                db::PgShipmentRepository::remove_item_with_version_tx(
                    tx,
                    p.item_id,
                    p.expected_version,
                )
                .await?;
                let result = p.item_id;
                Ok((result.to_string(), result))
            },
        )
        .await
    }
    /// Execute `orders.create` under the configured kernel policy.
    pub async fn execute_create_order_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateQuotedOrder>,
    ) -> Result<ExecutionReceipt<stateset_core::Order>> {
        self.repository_money_step(
            command,
            "orders.create",
            "order",
            "orders.create.v1",
            async |tx| {
                let p = &command.payload;
                let mut input = p.order_input()?;
                for item in &mut input.items {
                    if let Some((product, variant)) = sqlx::query_as::<_, (Uuid, Uuid)>(
                        "SELECT product_id,id FROM product_variants WHERE sku=$1 FOR SHARE",
                    )
                    .bind(&item.sku)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(db::map_db_error)?
                    {
                        item.product_id = product.into();
                        item.variant_id = Some(variant);
                    }
                }
                db::PgOrderRepository::validate_order_input(&input)?;
                let repo = db::PgOrderRepository::new(self.pool.clone());
                let order = if let Some(cart) = p.cart_id {
                    let owner: Option<Uuid> =
                        sqlx::query_scalar("SELECT customer_id FROM carts WHERE id=$1 FOR UPDATE")
                            .bind(cart)
                            .fetch_optional(tx.as_mut())
                            .await
                            .map_err(db::map_db_error)?
                            .ok_or(CommerceError::NotFound)?;
                    if owner.is_some_and(|owner| owner != p.customer_id.into_uuid()) {
                        return Err(CommerceError::Conflict(
                            "Cart belongs to a different customer".into(),
                        ));
                    }
                    if let Some(coupon) = &p.coupon_code {
                        repo.create_order_with_coupon_tx(tx, cart.into_uuid(), input, coupon)
                            .await?
                    } else {
                        repo.create_from_cart_in_tx(tx, cart.into_uuid(), input).await?
                    }
                } else {
                    repo.create_in_tx(tx, None, false, input).await?
                };
                let result = p.confirm_order(order)?;
                let amount = result.total_amount;
                let currency = result.currency;
                let counterparty = Some(format!("customer:{}", result.customer_id));
                Ok((result.id.to_string(), result, amount, currency, counterparty))
            },
        )
        .await
    }

    /// Execute `x402.intent.cancel` under the configured kernel policy.
    pub async fn execute_cancel_x402_intent_async(
        &self,
        command: &CommandEnvelope<stateset_core::X402IntentTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::X402PaymentIntent>> {
        self.repository_step(
            command,
            "x402.intent.cancel",
            "x402_payment_intent",
            "x402.intent.cancel.v1",
            async |tx| {
                let result =
                    db::PgX402PaymentIntentRepository::cancel_tx(tx, command.payload.intent_id)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `a2a.credit_terms.create` under the configured kernel policy.
    pub async fn execute_create_a2a_credit_terms_async(
        &self,
        command: &CommandEnvelope<stateset_core::CreateA2ACreditTermsCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2ACreditTerms>> {
        self.repository_step(
            command,
            "a2a.credit_terms.create",
            "a2a_credit_terms",
            "a2a.credit_terms.create.v1",
            async |tx| {
                let tenant_id = command
                    .principal
                    .tenant_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| CommerceError::ValidationError("tenant_id is required".into()))?
                    .to_string();
                let p = &command.payload;
                let result = db::PgA2ACreditTermsRepository::create_terms_tx(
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
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `a2a.credit_terms.charge` under the configured kernel policy.
    pub async fn execute_charge_a2a_credit_terms_async(
        &self,
        command: &CommandEnvelope<stateset_core::A2ACreditMovementCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2ACreditTermsMovementResult>> {
        self.repository_step(
            command,
            "a2a.credit_terms.charge",
            "a2a_credit_terms",
            "a2a.credit_terms.charge.v1",
            async |tx| {
                let tenant_id = command
                    .principal
                    .tenant_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| CommerceError::ValidationError("tenant_id is required".into()))?
                    .to_string();
                let p = &command.payload;
                let (terms, entry) = db::PgA2ACreditTermsRepository::apply_movement_tx(
                    tx,
                    stateset_core::A2ACreditMovement {
                        tenant_id,
                        terms_id: p.terms_id,
                        amount: p.amount,
                        reference_id: p.reference_id.clone(),
                        notes: p.notes.clone(),
                    },
                    stateset_core::A2ACreditEntryType::Charge,
                )
                .await?;
                Ok((
                    terms.id.to_string(),
                    stateset_core::A2ACreditTermsMovementResult { terms, entry },
                ))
            },
        )
        .await
    }

    /// Execute `a2a.credit_terms.payment.record` under the configured kernel policy.
    pub async fn execute_record_a2a_credit_terms_payment_async(
        &self,
        command: &CommandEnvelope<stateset_core::A2ACreditMovementCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2ACreditTermsMovementResult>> {
        self.repository_step(
            command,
            "a2a.credit_terms.payment.record",
            "a2a_credit_terms",
            "a2a.credit_terms.payment.record.v1",
            async |tx| {
                let tenant_id = command
                    .principal
                    .tenant_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| CommerceError::ValidationError("tenant_id is required".into()))?
                    .to_string();
                let p = &command.payload;
                let (terms, entry) = db::PgA2ACreditTermsRepository::apply_movement_tx(
                    tx,
                    stateset_core::A2ACreditMovement {
                        tenant_id,
                        terms_id: p.terms_id,
                        amount: p.amount,
                        reference_id: p.reference_id.clone(),
                        notes: p.notes.clone(),
                    },
                    stateset_core::A2ACreditEntryType::Payment,
                )
                .await?;
                Ok((
                    terms.id.to_string(),
                    stateset_core::A2ACreditTermsMovementResult { terms, entry },
                ))
            },
        )
        .await
    }

    /// Execute `agent_cards.update` under the configured kernel policy.
    pub async fn execute_update_agent_card_async(
        &self,
        command: &CommandEnvelope<stateset_core::ChangeAgentCard>,
    ) -> Result<ExecutionReceipt<stateset_core::AgentCard>> {
        self.repository_step(
            command,
            "agent_cards.update",
            "agent_card",
            "agent_cards.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgAgentCardRepository::update_tx(tx, p.agent_id, p.changes.clone()).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `agent_cards.suspend` under the configured kernel policy.
    pub async fn execute_suspend_agent_card_async(
        &self,
        command: &CommandEnvelope<stateset_core::SuspendAgentCard>,
    ) -> Result<ExecutionReceipt<stateset_core::AgentCard>> {
        self.repository_step(
            command,
            "agent_cards.suspend",
            "agent_card",
            "agent_cards.suspend.v1",
            async |tx| {
                let p = &command.payload;
                if p.reason.trim().is_empty() {
                    return Err(CommerceError::ValidationError(
                        "Suspension reason is required".into(),
                    ));
                }
                let result =
                    db::PgAgentCardRepository::suspend_tx(tx, p.agent_id, &p.reason).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `agent_cards.reactivate` under the configured kernel policy.
    pub async fn execute_reactivate_agent_card_async(
        &self,
        command: &CommandEnvelope<stateset_core::AgentCardTarget>,
    ) -> Result<ExecutionReceipt<stateset_core::AgentCard>> {
        self.repository_step(
            command,
            "agent_cards.reactivate",
            "agent_card",
            "agent_cards.reactivate.v1",
            async |tx| {
                let result =
                    db::PgAgentCardRepository::reactivate_tx(tx, command.payload.agent_id).await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `a2a.purchase.status.update` under the configured kernel policy.
    pub async fn execute_update_a2a_purchase_status_async(
        &self,
        command: &CommandEnvelope<stateset_core::UpdateA2APurchaseStatusCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2APurchase>> {
        self.repository_step(
            command,
            "a2a.purchase.status.update",
            "a2a_purchase",
            "a2a.purchase.status.update.v1",
            async |tx| {
                let p = &command.payload;
                let result =
                    db::PgA2ARepository::update_purchase_status_tx(tx, p.purchase_id, p.status)
                        .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }

    /// Execute `a2a.purchase.confirm_delivery` under the configured kernel policy.
    pub async fn execute_confirm_a2a_delivery_async(
        &self,
        command: &CommandEnvelope<stateset_core::ConfirmA2ADeliveryCommand>,
    ) -> Result<ExecutionReceipt<stateset_core::A2APurchase>> {
        self.repository_step(
            command,
            "a2a.purchase.confirm_delivery",
            "a2a_purchase",
            "a2a.purchase.confirm_delivery.v1",
            async |tx| {
                let p = &command.payload;
                if let Some(rating) = p.rating
                    && !(1..=5).contains(&rating)
                {
                    return Err(CommerceError::ValidationError(
                        "Delivery rating must be between 1 and 5".into(),
                    ));
                }
                let result = db::PgA2ARepository::confirm_delivery_tx(
                    tx,
                    p.purchase_id,
                    &p.signature,
                    p.rating,
                    p.feedback.as_deref(),
                )
                .await?;
                Ok((result.id.to_string(), result))
            },
        )
        .await
    }
}
