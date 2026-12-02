#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Wishlists
// ============================================================================

// Output-only; Clone is needed for the nested `items` getter on Wishlist, but
// this type is never extracted from Python.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WishlistItem {
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) variant_id: Option<String>,
    #[pyo3(get)]
    pub(crate) added_at: String,
    #[pyo3(get)]
    pub(crate) note: Option<String>,
    #[pyo3(get)]
    pub(crate) quantity: u32,
    #[pyo3(get)]
    pub(crate) priority: Option<i32>,
}

impl From<stateset_core::WishlistItem> for WishlistItem {
    fn from(i: stateset_core::WishlistItem) -> Self {
        Self {
            product_id: i.product_id.to_string(),
            variant_id: i.variant_id,
            added_at: i.added_at.to_rfc3339(),
            note: i.note,
            quantity: i.quantity,
            priority: i.priority,
        }
    }
}

#[pyclass]
pub struct Wishlist {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) is_public: bool,
    #[pyo3(get)]
    pub(crate) items: Vec<WishlistItem>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::Wishlist> for Wishlist {
    fn from(w: stateset_core::Wishlist) -> Self {
        Self {
            id: w.id.to_string(),
            customer_id: w.customer_id.to_string(),
            name: w.name,
            is_public: w.is_public,
            items: w.items.into_iter().map(Into::into).collect(),
            created_at: w.created_at.to_rfc3339(),
            updated_at: w.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct Wishlists {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Wishlists {
    /// Whether the wishlists backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.wishlists().is_supported())
    }

    /// Create a wishlist for a customer.
    #[pyo3(signature = (customer_id, name, is_public=false))]
    fn create(&self, customer_id: String, name: String, is_public: bool) -> PyResult<Wishlist> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let customer_uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let wishlist = commerce
            .wishlists()
            .create(stateset_core::CreateWishlist {
                customer_id: customer_uuid.into(),
                name,
                is_public,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create wishlist: {}", e)))?;
        Ok(wishlist.into())
    }

    /// Get a wishlist by ID.
    fn get(&self, id: String) -> PyResult<Option<Wishlist>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let wishlist = commerce
            .wishlists()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get wishlist: {}", e)))?;
        Ok(wishlist.map(Into::into))
    }

    /// Rename a wishlist and/or change its visibility.
    #[pyo3(signature = (id, name=None, is_public=None))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        is_public: Option<bool>,
    ) -> PyResult<Wishlist> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let wishlist = commerce
            .wishlists()
            .update(uuid.into(), stateset_core::UpdateWishlist { name, is_public })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update wishlist: {}", e)))?;
        Ok(wishlist.into())
    }

    /// List wishlists, optionally filtered by customer or visibility.
    #[pyo3(signature = (customer_id=None, is_public=None, limit=None, offset=None))]
    fn list(
        &self,
        customer_id: Option<String>,
        is_public: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<Wishlist>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let customer_id = match customer_id.as_deref() {
            Some(s) => Some(
                s.parse::<uuid::Uuid>()
                    .map_err(|_| PyValueError::new_err("Invalid customer UUID"))?
                    .into(),
            ),
            None => None,
        };
        let wishlists = commerce
            .wishlists()
            .list(stateset_core::WishlistFilter { customer_id, is_public, limit, offset })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list wishlists: {}", e)))?;
        Ok(wishlists.into_iter().map(Into::into).collect())
    }

    /// Delete a wishlist.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce
            .wishlists()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete wishlist: {}", e)))?;
        Ok(())
    }

    /// Add a product to a wishlist, returning the added item.
    #[pyo3(signature = (wishlist_id, product_id, variant_id=None, note=None, quantity=None, priority=None))]
    #[allow(clippy::too_many_arguments)]
    fn add_item(
        &self,
        wishlist_id: String,
        product_id: String,
        variant_id: Option<String>,
        note: Option<String>,
        quantity: Option<u32>,
        priority: Option<i32>,
    ) -> PyResult<WishlistItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let wishlist_uuid: uuid::Uuid =
            wishlist_id.parse().map_err(|_| PyValueError::new_err("Invalid wishlist UUID"))?;
        let product_uuid: uuid::Uuid =
            product_id.parse().map_err(|_| PyValueError::new_err("Invalid product UUID"))?;
        let added = commerce
            .wishlists()
            .add_item(
                wishlist_uuid.into(),
                stateset_core::AddWishlistItem {
                    product_id: product_uuid.into(),
                    variant_id,
                    note,
                    quantity,
                    priority,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add wishlist item: {}", e)))?;
        Ok(added.into())
    }

    /// Remove a product from a wishlist.
    fn remove_item(&self, wishlist_id: String, product_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let wishlist_uuid: uuid::Uuid =
            wishlist_id.parse().map_err(|_| PyValueError::new_err("Invalid wishlist UUID"))?;
        let product_uuid: uuid::Uuid =
            product_id.parse().map_err(|_| PyValueError::new_err("Invalid product UUID"))?;
        commerce.wishlists().remove_item(wishlist_uuid.into(), product_uuid.into()).map_err(
            |e| PyRuntimeError::new_err(format!("Failed to remove wishlist item: {}", e)),
        )?;
        Ok(())
    }
}
