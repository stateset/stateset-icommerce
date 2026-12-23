#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Product Types
// ============================================================================

/// Product data returned from operations.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Product {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) slug: String,
    #[pyo3(get)]
    pub(crate) description: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl Product {
    fn __repr__(&self) -> String {
        format!("Product(name='{}', slug='{}', status='{}')", self.name, self.slug, self.status)
    }
}

impl From<stateset_core::Product> for Product {
    fn from(p: stateset_core::Product) -> Self {
        Self {
            id: p.id.to_string(),
            name: p.name,
            slug: p.slug,
            description: p.description,
            status: format!("{}", p.status),
            created_at: p.created_at.to_rfc3339(),
            updated_at: p.updated_at.to_rfc3339(),
        }
    }
}

/// Product variant data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ProductVariant {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) price: f64,
    #[pyo3(get)]
    pub(crate) price_exact: String,
    #[pyo3(get)]
    pub(crate) compare_at_price: Option<f64>,
    #[pyo3(get)]
    pub(crate) compare_at_price_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) is_default: bool,
}

#[pymethods]
impl ProductVariant {
    fn __repr__(&self) -> String {
        format!("ProductVariant(sku='{}', price={})", self.sku, self.price)
    }
}

impl TryFrom<stateset_core::ProductVariant> for ProductVariant {
    type Error = PyErr;

    fn try_from(v: stateset_core::ProductVariant) -> PyResult<Self> {
        let price_exact = v.price.to_string();
        let compare_at_price_exact = v.compare_at_price.map(|value| value.to_string());
        Ok(Self {
            id: v.id.to_string(),
            product_id: v.product_id.to_string(),
            sku: v.sku,
            name: v.name,
            price: to_f64_result(v.price, "product variant price")?,
            price_exact,
            compare_at_price: optional_to_f64_result(
                v.compare_at_price,
                "product variant compare at price",
            )?,
            compare_at_price_exact,
            is_default: v.is_default,
        })
    }
}

/// Input for creating a product variant.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateProductVariantInput {
    #[pyo3(get, set)]
    pub(crate) sku: String,
    #[pyo3(get, set)]
    pub(crate) name: Option<String>,
    #[pyo3(get)]
    pub(crate) price: f64,
    #[pyo3(get)]
    pub(crate) price_exact: String,
    pub(crate) price_decimal: Decimal,
    #[pyo3(get)]
    pub(crate) compare_at_price: Option<f64>,
    #[pyo3(get)]
    pub(crate) compare_at_price_exact: Option<String>,
    pub(crate) compare_at_price_decimal: Option<Decimal>,
}

#[pymethods]
impl CreateProductVariantInput {
    #[new]
    #[pyo3(signature = (sku, price, name=None, compare_at_price=None))]
    fn new(
        sku: String,
        price: &Bound<'_, PyAny>,
        name: Option<String>,
        compare_at_price: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let price_decimal = parse_decimal_any(price, "price")?;
        let compare_at_price_decimal =
            parse_optional_decimal_any(compare_at_price, "compare_at_price")?;
        Ok(Self {
            sku,
            name,
            price: to_f64_result(price_decimal, "price")?,
            price_exact: price_decimal.to_string(),
            price_decimal,
            compare_at_price: optional_to_f64_result(compare_at_price_decimal, "compare_at_price")?,
            compare_at_price_exact: compare_at_price_decimal.map(|d| d.to_string()),
            compare_at_price_decimal,
        })
    }

    #[setter]
    fn set_price(&mut self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let dec = parse_decimal_any(value, "price")?;
        self.price = to_f64_result(dec, "price")?;
        self.price_exact = dec.to_string();
        self.price_decimal = dec;
        Ok(())
    }

    #[setter]
    fn set_compare_at_price(&mut self, value: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        let dec = parse_optional_decimal_any(value, "compare_at_price")?;
        self.compare_at_price = optional_to_f64_result(dec, "compare_at_price")?;
        self.compare_at_price_exact = dec.map(|d| d.to_string());
        self.compare_at_price_decimal = dec;
        Ok(())
    }
}

// ============================================================================
// Products API
// ============================================================================

/// Product catalog operations.
#[pyclass]
pub struct Products {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Products {
    /// Create a new product.
    ///
    /// Args:
    ///     name: Product name
    ///     description: Product description (optional)
    ///     variants: List of CreateProductVariantInput (optional)
    ///
    /// Returns:
    ///     Product: The created product
    #[pyo3(signature = (name, description=None, variants=None))]
    fn create(
        &self,
        name: String,
        description: Option<String>,
        variants: Option<Vec<CreateProductVariantInput>>,
    ) -> PyResult<Product> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let variant_inputs = variants
            .map(|vs| {
                vs.into_iter()
                    .map(|v| {
                        Ok(stateset_core::CreateProductVariant {
                            sku: v.sku,
                            name: v.name,
                            price: v.price_decimal,
                            compare_at_price: v.compare_at_price_decimal,
                            ..Default::default()
                        })
                    })
                    .collect::<PyResult<Vec<_>>>()
            })
            .transpose()?;

        let product = commerce
            .products()
            .create(stateset_core::CreateProduct {
                name,
                description,
                variants: variant_inputs,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create product: {}", e)))?;

        Ok(product.into())
    }

    /// Update a product.
    ///
    /// Products are created as drafts, and only an `active` product may be
    /// sold, so publishing one is the usual reason to call this.
    ///
    /// Args:
    ///     id: Product UUID
    ///     name: New name (optional)
    ///     slug: New slug (optional)
    ///     description: New description (optional)
    ///     status: One of "draft", "active", "archived" (optional)
    ///
    /// Returns:
    ///     Product: The updated product
    #[pyo3(signature = (id, name=None, slug=None, description=None, status=None))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        slug: Option<String>,
        description: Option<String>,
        status: Option<String>,
    ) -> PyResult<Product> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid product UUID"))?;
        let status = status
            .map(|s| s.parse::<stateset_core::ProductStatus>())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid product status"))?;
        let product = commerce
            .products()
            .update(
                uuid.into(),
                stateset_core::UpdateProduct {
                    name,
                    slug,
                    description,
                    status,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update product: {}", e)))?;
        Ok(product.into())
    }

    /// Get a product by ID.
    ///
    /// Args:
    ///     id: Product UUID
    ///
    /// Returns:
    ///     Product or None if not found
    fn get(&self, id: String) -> PyResult<Option<Product>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let product = commerce
            .products()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get product: {}", e)))?;

        Ok(product.map(|p| p.into()))
    }

    /// Get a product variant by SKU.
    ///
    /// Args:
    ///     sku: Product variant SKU
    ///
    /// Returns:
    ///     ProductVariant or None if not found
    fn get_variant_by_sku(&self, sku: String) -> PyResult<Option<ProductVariant>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let variant = commerce
            .products()
            .get_variant_by_sku(&sku)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get variant: {}", e)))?;

        convert_optional_output(variant)
    }

    /// List all products.
    ///
    /// Returns:
    ///     List[Product]: All products
    fn list(&self) -> PyResult<Vec<Product>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let products = commerce
            .products()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list products: {}", e)))?;

        Ok(products.into_iter().map(|p| p.into()).collect())
    }

    /// Count products.
    ///
    /// Returns:
    ///     int: Number of products
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .products()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count products: {}", e)))?;

        Ok(count as u32)
    }

    /// Get a product by slug.
    fn get_by_slug(&self, slug: String) -> PyResult<Option<Product>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let product = commerce.products().get_by_slug(&slug).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get product by slug: {}", e))
        })?;
        Ok(product.map(Into::into))
    }

    /// Delete (archive/remove) a product by ID.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce
            .products()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete product: {}", e)))?;
        Ok(())
    }

    /// Activate (publish) a product so it becomes purchasable.
    fn activate(&self, id: String) -> PyResult<Product> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let product = commerce
            .products()
            .activate(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to activate product: {}", e)))?;
        Ok(product.into())
    }

    /// Archive a product so it is no longer purchasable.
    fn archive(&self, id: String) -> PyResult<Product> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let product = commerce
            .products()
            .archive(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to archive product: {}", e)))?;
        Ok(product.into())
    }

    /// Search products by query string.
    fn search(&self, query: String) -> PyResult<Vec<Product>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let products = commerce
            .products()
            .search(&query)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to search products: {}", e)))?;
        Ok(products.into_iter().map(Into::into).collect())
    }

    /// Get a product variant by ID.
    fn get_variant(&self, id: String) -> PyResult<Option<ProductVariant>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let variant = commerce
            .products()
            .get_variant(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get variant: {}", e)))?;
        convert_optional_output(variant)
    }

    /// List all variants belonging to a product.
    fn get_variants(&self, product_id: String) -> PyResult<Vec<ProductVariant>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            product_id.parse().map_err(|_| PyValueError::new_err("Invalid product UUID"))?;
        let variants = commerce
            .products()
            .get_variants(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get variants: {}", e)))?;
        variants.into_iter().map(convert_output).collect()
    }

    /// Add a variant to an existing product.
    #[pyo3(signature = (product_id, sku, price, name=None, compare_at_price=None, is_default=None))]
    #[allow(clippy::too_many_arguments)]
    fn add_variant(
        &self,
        product_id: String,
        sku: String,
        price: f64,
        name: Option<String>,
        compare_at_price: Option<f64>,
        is_default: Option<bool>,
    ) -> PyResult<ProductVariant> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            product_id.parse().map_err(|_| PyValueError::new_err("Invalid product UUID"))?;
        let variant = commerce
            .products()
            .add_variant(
                uuid.into(),
                stateset_core::CreateProductVariant {
                    sku,
                    name,
                    price: decimal_from_f64(price, "price")?,
                    compare_at_price: optional_decimal_from_f64(
                        compare_at_price,
                        "compare_at_price",
                    )?,
                    is_default,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add variant: {}", e)))?;
        convert_output(variant)
    }

    /// Update an existing product variant.
    #[pyo3(signature = (id, sku, price, name=None, compare_at_price=None, is_default=None))]
    #[allow(clippy::too_many_arguments)]
    fn update_variant(
        &self,
        id: String,
        sku: String,
        price: f64,
        name: Option<String>,
        compare_at_price: Option<f64>,
        is_default: Option<bool>,
    ) -> PyResult<ProductVariant> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let variant = commerce
            .products()
            .update_variant(
                uuid,
                stateset_core::CreateProductVariant {
                    sku,
                    name,
                    price: decimal_from_f64(price, "price")?,
                    compare_at_price: optional_decimal_from_f64(
                        compare_at_price,
                        "compare_at_price",
                    )?,
                    is_default,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update variant: {}", e)))?;
        convert_output(variant)
    }

    /// Delete a product variant by ID.
    fn delete_variant(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce
            .products()
            .delete_variant(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete variant: {}", e)))?;
        Ok(())
    }

    /// List only active products (suitable for public storefront catalogs).
    fn list_active(&self) -> PyResult<Vec<Product>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let products = commerce.products().list_active().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list active products: {}", e))
        })?;
        Ok(products.into_iter().map(Into::into).collect())
    }
}
