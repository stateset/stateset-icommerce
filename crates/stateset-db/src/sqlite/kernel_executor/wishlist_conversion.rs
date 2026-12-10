//! Convert a wishlist at current catalog prices on the receipt transaction.
use super::*;
use crate::kernel::wishlists::price_line;
use crate::sqlite as db;
use rusqlite::OptionalExtension;
use stateset_core::{
    ConvertPricedWishlist, ConvertedWishlist, CreateCart, ProductId, UnpricedWishlistLine,
};

const WISHLIST_ITEMS: &str = "
    SELECT product_id, variant_id, quantity
    FROM wishlist_items
    WHERE wishlist_id=?1
    ORDER BY product_id";

const ACTIVE_VARIANTS: &str = "
    SELECT id, name, sku, price, is_default
    FROM product_variants
    WHERE product_id=?1
      AND is_active=1
    ORDER BY id";

impl SqliteKernelExecutor {
    pub(super) fn convert_wishlist(
        &self,
        tx: &rusqlite::Transaction<'_>,
        input: &ConvertPricedWishlist,
    ) -> Result<ConvertedWishlist> {
        let id = input.wishlist_id.to_string();
        let customer = tx
            .query_row("SELECT customer_id FROM wishlists WHERE id=?1", [&id], |row| {
                db::parse_uuid_row(&row.get::<_, String>(0)?, "wishlist", "customer_id")
            })
            .optional()
            .map_err(db::map_db_error)?
            .ok_or(CommerceError::NotFound)?;
        let items = {
            let mut stmt = tx.prepare(WISHLIST_ITEMS).map_err(db::map_db_error)?;
            stmt.query_map([&id], |row| {
                Ok((
                    db::parse_uuid_row(&row.get::<_, String>(0)?, "wishlist_item", "product_id")?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, i32>(2)?,
                ))
            })
            .map_err(db::map_db_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db::map_db_error)?
        };
        let currency = db::resolve_currency_with_conn(None, tx)?;
        let mut unavailable = Vec::new();
        let mut lines = Vec::new();
        for (product, variant_id, quantity) in items {
            let product_info = tx
                .query_row(
                    "SELECT name,status FROM products WHERE id=?1",
                    [product.to_string()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(db::map_db_error)?;
            let variants = {
                let mut stmt = tx.prepare(ACTIVE_VARIANTS).map_err(db::map_db_error)?;
                stmt.query_map([product.to_string()], |r| {
                    Ok((
                        db::parse_uuid_row(&r.get::<_, String>(0)?, "product_variant", "id")?,
                        r.get(1)?,
                        r.get(2)?,
                        db::parse_decimal_row(&r.get::<_, String>(3)?, "product_variant", "price")?,
                        r.get(4)?,
                    ))
                })
                .map_err(db::map_db_error)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(db::map_db_error)?
            };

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
        let cart = db::SqliteCartRepository::new(self.pool.clone()).create_in_tx(
            tx,
            CreateCart {
                customer_id: Some(customer.into()),
                currency: Some(currency),
                items: Some(lines),
                ..Default::default()
            },
        )?;
        let mut removed_from_wishlist = Vec::new();
        if input.clear_wishlist {
            for product in products {
                db::SqliteWishlistRepository::remove_item_tx(tx, input.wishlist_id, product)
                    .map_err(db::map_db_error)?;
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
