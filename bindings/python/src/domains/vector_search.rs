#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Vector Search Types
// ============================================================================

/// Vector search API for semantic similarity search.
///
/// Uses OpenAI text-embedding-3-small for generating embeddings.
#[pyclass]
pub struct VectorSearch {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
    pub(crate) api_key: String,
}

/// Product search result with similarity score.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ProductSearchResult {
    #[pyo3(get)]
    pub id: String,
    #[pyo3(get)]
    pub name: String,
    #[pyo3(get)]
    pub description: String,
    #[pyo3(get)]
    pub distance: f64,
    #[pyo3(get)]
    pub score: f64,
}

/// Customer search result with similarity score.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CustomerSearchResult {
    #[pyo3(get)]
    pub id: String,
    #[pyo3(get)]
    pub name: String,
    #[pyo3(get)]
    pub email: String,
    #[pyo3(get)]
    pub distance: f64,
    #[pyo3(get)]
    pub score: f64,
}

/// Order search result with similarity score.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct OrderSearchResult {
    #[pyo3(get)]
    pub id: String,
    #[pyo3(get)]
    pub order_number: String,
    #[pyo3(get)]
    pub status: String,
    #[pyo3(get)]
    pub total_amount: f64,
    #[pyo3(get)]
    pub total_amount_exact: String,
    #[pyo3(get)]
    pub distance: f64,
    #[pyo3(get)]
    pub score: f64,
}

/// Inventory item search result with similarity score.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InventorySearchResult {
    #[pyo3(get)]
    pub id: i64,
    #[pyo3(get)]
    pub sku: String,
    #[pyo3(get)]
    pub name: String,
    #[pyo3(get)]
    pub distance: f64,
    #[pyo3(get)]
    pub score: f64,
}

/// Embedding statistics.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct EmbeddingStats {
    #[pyo3(get)]
    pub product_count: u64,
    #[pyo3(get)]
    pub customer_count: u64,
    #[pyo3(get)]
    pub order_count: u64,
    #[pyo3(get)]
    pub inventory_count: u64,
    #[pyo3(get)]
    pub total_count: u64,
    #[pyo3(get)]
    pub model: String,
    #[pyo3(get)]
    pub dimensions: u32,
}

#[pymethods]
impl VectorSearch {
    /// Search products using natural language query.
    ///
    /// Args:
    ///     query: Natural language search query (e.g., "wireless bluetooth headphones")
    ///     limit: Maximum number of results to return (default: 10)
    ///
    /// Returns:
    ///     List of ProductSearchResult sorted by relevance
    #[pyo3(signature = (query, limit=None))]
    fn search_products(
        &self,
        query: String,
        limit: Option<usize>,
    ) -> PyResult<Vec<ProductSearchResult>> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        let results = vector
            .search_products(&query, limit.unwrap_or(10))
            .map_err(|e| PyRuntimeError::new_err(format!("Search failed: {}", e)))?;

        Ok(results
            .into_iter()
            .map(|r| ProductSearchResult {
                id: r.entity.id.to_string(),
                name: r.entity.name.clone(),
                description: r.entity.description.clone(),
                distance: r.distance as f64,
                score: r.score as f64,
            })
            .collect())
    }

    /// Search customers using natural language query.
    ///
    /// Args:
    ///     query: Natural language search query (e.g., "enterprise customers in tech")
    ///     limit: Maximum number of results to return (default: 10)
    ///
    /// Returns:
    ///     List of CustomerSearchResult sorted by relevance
    #[pyo3(signature = (query, limit=None))]
    fn search_customers(
        &self,
        query: String,
        limit: Option<usize>,
    ) -> PyResult<Vec<CustomerSearchResult>> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        let results = vector
            .search_customers(&query, limit.unwrap_or(10))
            .map_err(|e| PyRuntimeError::new_err(format!("Search failed: {}", e)))?;

        Ok(results
            .into_iter()
            .map(|r| CustomerSearchResult {
                id: r.entity.id.to_string(),
                name: format!("{} {}", r.entity.first_name, r.entity.last_name),
                email: r.entity.email.clone(),
                distance: r.distance as f64,
                score: r.score as f64,
            })
            .collect())
    }

    /// Index a product for vector search.
    ///
    /// Args:
    ///     product_id: UUID of the product to index
    fn index_product(&self, product_id: String) -> PyResult<()> {
        let uuid: uuid::Uuid =
            product_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let (product, vector) = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

            let product = commerce
                .products()
                .get(uuid.into())
                .map_err(|e| PyRuntimeError::new_err(format!("Failed to get product: {}", e)))?
                .ok_or_else(|| PyValueError::new_err("Product not found"))?;

            let vector = commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?;

            (product, vector)
        };
        vector
            .index_product(&product)
            .map_err(|e| PyRuntimeError::new_err(format!("Indexing failed: {}", e)))?;

        Ok(())
    }

    /// Index a customer for vector search.
    ///
    /// Args:
    ///     customer_id: UUID of the customer to index
    fn index_customer(&self, customer_id: String) -> PyResult<()> {
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let (customer, vector) = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

            let customer = commerce
                .customers()
                .get(uuid.into())
                .map_err(|e| PyRuntimeError::new_err(format!("Failed to get customer: {}", e)))?
                .ok_or_else(|| PyValueError::new_err("Customer not found"))?;

            let vector = commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?;

            (customer, vector)
        };
        vector
            .index_customer(&customer)
            .map_err(|e| PyRuntimeError::new_err(format!("Indexing failed: {}", e)))?;

        Ok(())
    }

    /// Index all products for vector search.
    ///
    /// Returns:
    ///     Number of products indexed
    fn index_all_products(&self) -> PyResult<u64> {
        let (products, vector) = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

            let products = commerce
                .products()
                .list(Default::default())
                .map_err(|e| PyRuntimeError::new_err(format!("Failed to list products: {}", e)))?;

            let vector = commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?;

            (products, vector)
        };
        let count = vector
            .index_products(&products)
            .map_err(|e| PyRuntimeError::new_err(format!("Indexing failed: {}", e)))?;

        Ok(count as u64)
    }

    /// Index all customers for vector search.
    ///
    /// Returns:
    ///     Number of customers indexed
    fn index_all_customers(&self) -> PyResult<u64> {
        let (customers, vector) = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

            let customers = commerce
                .customers()
                .list(Default::default())
                .map_err(|e| PyRuntimeError::new_err(format!("Failed to list customers: {}", e)))?;

            let vector = commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?;

            (customers, vector)
        };
        let count = vector
            .index_customers(&customers)
            .map_err(|e| PyRuntimeError::new_err(format!("Indexing failed: {}", e)))?;

        Ok(count as u64)
    }

    /// Search orders using natural language query.
    #[pyo3(signature = (query, limit=None))]
    fn search_orders(
        &self,
        query: String,
        limit: Option<usize>,
    ) -> PyResult<Vec<OrderSearchResult>> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        let results = vector
            .search_orders(&query, limit.unwrap_or(10))
            .map_err(|e| PyRuntimeError::new_err(format!("Search failed: {}", e)))?;
        results
            .into_iter()
            .map(|r| {
                let total_amount_exact = r.entity.total_amount.to_string();
                Ok(OrderSearchResult {
                    id: r.entity.id.to_string(),
                    order_number: r.entity.order_number,
                    status: format!("{}", r.entity.status),
                    total_amount: to_f64_result(r.entity.total_amount, "order total_amount")?,
                    total_amount_exact,
                    distance: r.distance as f64,
                    score: r.score as f64,
                })
            })
            .collect()
    }

    /// Search inventory items using natural language query.
    #[pyo3(signature = (query, limit=None))]
    fn search_inventory(
        &self,
        query: String,
        limit: Option<usize>,
    ) -> PyResult<Vec<InventorySearchResult>> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        let results = vector
            .search_inventory(&query, limit.unwrap_or(10))
            .map_err(|e| PyRuntimeError::new_err(format!("Search failed: {}", e)))?;
        Ok(results
            .into_iter()
            .map(|r| InventorySearchResult {
                id: r.entity.id,
                sku: r.entity.sku,
                name: r.entity.name,
                distance: r.distance as f64,
                score: r.score as f64,
            })
            .collect())
    }

    /// Index an order for vector search.
    fn index_order(&self, order_id: String) -> PyResult<()> {
        let uuid: uuid::Uuid =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let (order, vector) = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            let order = commerce
                .orders()
                .get(uuid.into())
                .map_err(|e| PyRuntimeError::new_err(format!("Failed to get order: {}", e)))?
                .ok_or_else(|| PyValueError::new_err("Order not found"))?;
            let vector = commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?;
            (order, vector)
        };
        vector
            .index_order(&order)
            .map_err(|e| PyRuntimeError::new_err(format!("Indexing failed: {}", e)))?;
        Ok(())
    }

    /// Index an inventory item by SKU for vector search.
    fn index_inventory_item(&self, sku: String) -> PyResult<()> {
        let (item, vector) = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            let item = commerce
                .inventory()
                .get_item_by_sku(&sku)
                .map_err(|e| {
                    PyRuntimeError::new_err(format!("Failed to get inventory item: {}", e))
                })?
                .ok_or_else(|| PyValueError::new_err("Inventory item not found"))?;
            let vector = commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?;
            (item, vector)
        };
        vector
            .index_inventory_item(&item)
            .map_err(|e| PyRuntimeError::new_err(format!("Indexing failed: {}", e)))?;
        Ok(())
    }

    /// Index all orders for vector search.
    fn index_all_orders(&self) -> PyResult<u64> {
        let (orders, vector) = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            let orders = commerce
                .orders()
                .list(Default::default())
                .map_err(|e| PyRuntimeError::new_err(format!("Failed to list orders: {}", e)))?;
            let vector = commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?;
            (orders, vector)
        };
        let count = vector
            .index_orders(&orders)
            .map_err(|e| PyRuntimeError::new_err(format!("Indexing failed: {}", e)))?;
        Ok(count as u64)
    }

    /// Index all inventory items for vector search.
    fn index_all_inventory(&self) -> PyResult<u64> {
        let (items, vector) = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            let items = commerce.inventory().list(Default::default()).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list inventory items: {}", e))
            })?;
            let vector = commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?;
            (items, vector)
        };
        let count = vector
            .index_inventory_items(&items)
            .map_err(|e| PyRuntimeError::new_err(format!("Indexing failed: {}", e)))?;
        Ok(count as u64)
    }

    /// Get embedding statistics.
    ///
    /// Returns:
    ///     EmbeddingStats with counts by entity type
    fn stats(&self) -> PyResult<EmbeddingStats> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        let stats =
            vector.stats().map_err(|e| PyRuntimeError::new_err(format!("Stats failed: {}", e)))?;

        let product_count = *stats.counts.get(&stateset_core::EntityType::Product).unwrap_or(&0);
        let customer_count = *stats.counts.get(&stateset_core::EntityType::Customer).unwrap_or(&0);
        let order_count = *stats.counts.get(&stateset_core::EntityType::Order).unwrap_or(&0);
        let inventory_count =
            *stats.counts.get(&stateset_core::EntityType::InventoryItem).unwrap_or(&0);

        Ok(EmbeddingStats {
            product_count,
            customer_count,
            order_count,
            inventory_count,
            total_count: product_count + customer_count + order_count + inventory_count,
            model: stats.model,
            dimensions: stats.dimensions as u32,
        })
    }

    /// Clear all embeddings for a specific entity type.
    ///
    /// Args:
    ///     entity_type: One of "products", "customers", "orders", "inventory"
    ///
    /// Returns:
    ///     Number of embeddings cleared
    fn clear(&self, entity_type: String) -> PyResult<u64> {
        let et: stateset_core::EntityType =
            entity_type.parse().map_err(|e: String| PyValueError::new_err(e))?;

        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        let count = vector
            .clear(et)
            .map_err(|e| PyRuntimeError::new_err(format!("Clear failed: {}", e)))?;

        Ok(count)
    }

    /// Search products by a precomputed embedding vector.
    #[pyo3(signature = (embedding, limit=None))]
    fn search_products_by_embedding(
        &self,
        embedding: Vec<f32>,
        limit: Option<usize>,
    ) -> PyResult<Vec<ProductSearchResult>> {
        if embedding.iter().any(|v| !v.is_finite()) {
            return Err(PyValueError::new_err("Embedding vector contains non-finite value"));
        }
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        let results = vector
            .search_products_by_embedding(&embedding, limit.unwrap_or(10))
            .map_err(|e| PyRuntimeError::new_err(format!("Search failed: {}", e)))?;
        Ok(results
            .into_iter()
            .map(|r| ProductSearchResult {
                id: r.entity.id.to_string(),
                name: r.entity.name.clone(),
                description: r.entity.description.clone(),
                distance: r.distance as f64,
                score: r.score as f64,
            })
            .collect())
    }

    /// Generate an embedding vector for arbitrary text.
    fn embed(&self, text: String) -> PyResult<Vec<f32>> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        vector.embed(&text).map_err(|e| PyRuntimeError::new_err(format!("Embed failed: {}", e)))
    }

    /// Check whether an entity is indexed for vector search.
    fn is_indexed(&self, entity_type: String, entity_id: String) -> PyResult<bool> {
        let et: stateset_core::EntityType =
            entity_type.parse().map_err(|e: String| PyValueError::new_err(e))?;
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        vector
            .is_indexed(et, &entity_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Index check failed: {}", e)))
    }

    /// Remove a product from the vector search index.
    fn unindex_product(&self, product_id: String) -> PyResult<()> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        vector
            .unindex_product(&product_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Unindex failed: {}", e)))
    }

    /// Remove a customer from the vector search index.
    fn unindex_customer(&self, customer_id: String) -> PyResult<()> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        vector
            .unindex_customer(&customer_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Unindex failed: {}", e)))
    }

    /// Remove an order from the vector search index.
    fn unindex_order(&self, order_id: String) -> PyResult<()> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        vector
            .unindex_order(&order_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Unindex failed: {}", e)))
    }

    /// Remove an inventory item from the vector search index.
    fn unindex_inventory_item(&self, item_id: String) -> PyResult<()> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        vector
            .unindex_inventory_item(&item_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Unindex failed: {}", e)))
    }

    /// Clear all embeddings.
    ///
    /// Returns:
    ///     Total number of embeddings cleared
    fn clear_all(&self) -> PyResult<u64> {
        let vector = {
            let commerce = self
                .commerce
                .lock()
                .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

            commerce
                .vector(self.api_key.clone())
                .map_err(|e| PyRuntimeError::new_err(format!("Vector init failed: {}", e)))?
        };
        let count = vector
            .clear_all()
            .map_err(|e| PyRuntimeError::new_err(format!("Clear failed: {}", e)))?;

        Ok(count)
    }
}
