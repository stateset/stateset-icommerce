//! Convert a wishlist at current catalog prices on the receipt transaction.
use super::*;
use crate::kernel::wishlists::price_line;
use crate::postgres as db;
use stateset_core::{
    ConvertPricedWishlist, ConvertedWishlist, CreateCart, ProductId, UnpricedWishlistLine,
};

const WISHLIST_ITEMS: &str = "
    SELECT product_id, variant_id, quantity
    FROM wishlist_items
    WHERE wishlist_id=$1
    ORDER BY product_id
    FOR UPDATE";

const ACTIVE_VARIANTS: &str = "
    SELECT id, name, sku, price, is_default
    FROM product_variants
    WHERE product_id=$1
      AND is_active
    ORDER BY id
    FOR SHARE";

impl PgKernelExecutor {
    pub(super) async fn convert_wishlist(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: &ConvertPricedWishlist,
    ) -> Result<ConvertedWishlist> {
        let id = input.wishlist_id.into_uuid();
        let customer = sqlx::query_scalar::<_, Uuid>(
            "SELECT customer_id FROM wishlists WHERE id=$1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(db::map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        let items = sqlx::query_as::<_, (Uuid, Option<String>, i32)>(WISHLIST_ITEMS)
            .bind(id)
            .fetch_all(tx.as_mut())
            .await
            .map_err(db::map_db_error)?;
        let currency = db::resolve_currency_with_executor(None, tx.as_mut()).await?;
        let mut unavailable = Vec::new();
        let mut lines = Vec::new();
        for (product, variant_id, quantity) in items {
            let product_info = sqlx::query_as::<_, (String, String)>(
                "SELECT name,status FROM products WHERE id=$1 FOR SHARE",
            )
            .bind(product)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(db::map_db_error)?;
            let variants =
                sqlx::query_as::<_, (Uuid, String, String, rust_decimal::Decimal, bool)>(
                    ACTIVE_VARIANTS,
                )
                .bind(product)
                .fetch_all(tx.as_mut())
                .await
                .map_err(db::map_db_error)?;

            match price_line(
                currency,
                product.into(),
                variant_id.as_deref(),
                quantity,
                product_info,
                variants,
            ) {
                Ok(line) => lines.push(line),
                Err(reason) => unavailable.push(UnpricedWishlistLine {
                    product_id: product.into(),
                    variant_id,
                    reason,
                }),
            }
        }
        if lines.is_empty() {
            return Err(CommerceError::ValidationError(format!(
                "No wishlist items could be priced: {}",
                unavailable.first().map_or("wishlist is empty", |line| line.reason.as_str())
            )));
        }
        let items_added = lines.len();
        let products: Vec<ProductId> = lines.iter().filter_map(|line| line.product_id).collect();
        let cart = db::PgCartRepository::new(self.pool.clone())
            .create_in_tx(
                tx,
                CreateCart {
                    customer_id: Some(customer.into()),
                    currency: Some(currency),
                    items: Some(lines),
                    ..Default::default()
                },
            )
            .await?;
        let mut removed_from_wishlist = Vec::new();
        if input.clear_wishlist {
            for product in products {
                db::PgWishlistRepository::remove_item_tx(tx, id, product.into_uuid()).await?;
                removed_from_wishlist.push(product);
            }
        }
        Ok(ConvertedWishlist {
            cart_id: cart.id,
            items_added,
            items_unavailable: unavailable,
            removed_from_wishlist,
        })
    }
}
