//! Catalog selection rules shared by the transactional wishlist executors.
use rust_decimal::Decimal;
use stateset_core::{AddCartItem, CurrencyCode, ProductId};
use uuid::Uuid;

pub(crate) fn price_line(
    currency: CurrencyCode,
    product_id: ProductId,
    variant_id: Option<&str>,
    quantity: i32,
    product: Option<(String, String)>,
    variants: Vec<(Uuid, String, String, Decimal, bool)>,
) -> Result<AddCartItem, String> {
    let (product_name, status) = product.ok_or("product not found")?;
    if status != "active" {
        return Err(format!("product is {status}"));
    }
    let variant = if let Some(id) = variant_id {
        let requested = id.parse::<Uuid>().ok();
        variants
            .into_iter()
            .find(|v| Some(v.0) == requested)
            .ok_or("variant not found for product")?
    } else {
        match variants.len() {
            0 => return Err("product has no priced variant".into()),
            1 => variants.into_iter().next().ok_or("product has no priced variant")?,
            _ => variants
                .into_iter()
                .find(|v| v.4)
                .ok_or("product has several variants and none is default")?,
        }
    };
    let (id, variant_name, sku, unit_price, _) = variant;
    if quantity <= 0 || unit_price < Decimal::ZERO {
        return Err("invalid catalog price or quantity".into());
    }
    let name = if variant_name.is_empty() {
        product_name
    } else {
        format!("{product_name} - {variant_name}")
    };
    let line = AddCartItem {
        product_id: Some(product_id),
        variant_id: Some(id),
        name,
        sku,
        unit_price,
        quantity,
        ..Default::default()
    };
    crate::cart_rules::validate_add_item_money(currency, &line).map_err(|err| err.to_string())?;
    Ok(line)
}
