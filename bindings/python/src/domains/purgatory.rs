#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Purgatory (order ingestion staging)
// ============================================================================

/// Input for one ingested order line.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct IngestLineItemInput {
    /// SKU as received from the external channel.
    #[pyo3(get, set)]
    pub(crate) external_sku: String,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) quantity: String,
    /// Optional pre-resolved product mapping (UUID).
    #[pyo3(get, set)]
    pub(crate) product_id: Option<String>,
}

#[pymethods]
impl IngestLineItemInput {
    #[new]
    #[pyo3(signature = (external_sku, quantity, product_id=None))]
    fn new(external_sku: String, quantity: String, product_id: Option<String>) -> Self {
        Self { external_sku, quantity, product_id }
    }
}

/// A single ingested order line awaiting resolution.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PurgatoryLineItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) purgatory_order_id: String,
    #[pyo3(get)]
    pub(crate) external_sku: String,
    #[pyo3(get)]
    pub(crate) product_id: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) ignore_item: bool,
    #[pyo3(get)]
    pub(crate) non_physical: bool,
    /// True when mapped to a product, ignored, or non-physical.
    #[pyo3(get)]
    pub(crate) is_resolved: bool,
}

impl From<stateset_core::PurgatoryLineItem> for PurgatoryLineItem {
    fn from(l: stateset_core::PurgatoryLineItem) -> Self {
        let is_resolved = l.is_resolved();
        Self {
            id: l.id.to_string(),
            purgatory_order_id: l.purgatory_order_id.to_string(),
            external_sku: l.external_sku,
            product_id: l.product_id.map(|id| id.to_string()),
            quantity: l.quantity.to_string(),
            ignore_item: l.ignore_item,
            non_physical: l.non_physical,
            is_resolved,
        }
    }
}

/// An ingested-but-not-yet-posted order in the staging area.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PurgatoryOrder {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) channel_id: Option<String>,
    #[pyo3(get)]
    pub(crate) external_order_id: String,
    #[pyo3(get)]
    pub(crate) external_status: Option<String>,
    #[pyo3(get)]
    pub(crate) is_posted: bool,
    #[pyo3(get)]
    pub(crate) hold_reason: Option<String>,
    /// JSON string
    #[pyo3(get)]
    pub(crate) metadata: String,
    #[pyo3(get)]
    pub(crate) items: Vec<PurgatoryLineItem>,
    /// True when every line is resolved, so the order can be posted.
    #[pyo3(get)]
    pub(crate) is_ready_to_post: bool,
    /// Count of unresolved lines, as a string.
    #[pyo3(get)]
    pub(crate) unresolved_count: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::PurgatoryOrder> for PurgatoryOrder {
    fn from(o: stateset_core::PurgatoryOrder) -> Self {
        let is_ready_to_post = o.is_ready_to_post();
        let unresolved_count = o.unresolved_count().to_string();
        Self {
            id: o.id.to_string(),
            channel_id: o.channel_id.map(|id| id.to_string()),
            external_order_id: o.external_order_id,
            external_status: o.external_status,
            is_posted: o.is_posted,
            hold_reason: o.hold_reason,
            metadata: json_value_to_string(&o.metadata),
            items: o.items.into_iter().map(Into::into).collect(),
            is_ready_to_post,
            unresolved_count,
            created_at: o.created_at.to_rfc3339(),
            updated_at: o.updated_at.to_rfc3339(),
        }
    }
}

/// Purgatory (order ingestion staging) operations. Quantities are exchanged as
/// exact decimal strings, metadata as JSON strings, timestamps as RFC3339.
#[pyclass]
pub struct Purgatory {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Purgatory {
    /// Whether the purgatory backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.purgatory().is_supported())
    }

    /// Ingest an external order into purgatory.
    #[pyo3(signature = (
        external_order_id,
        items,
        channel_id=None,
        external_status=None,
        metadata=None,
    ))]
    fn ingest(
        &self,
        external_order_id: String,
        items: Vec<IngestLineItemInput>,
        channel_id: Option<String>,
        external_status: Option<String>,
        metadata: Option<String>,
    ) -> PyResult<PurgatoryOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let metadata = match metadata {
            Some(s) => parse_json_value(&s, "metadata")?,
            None => serde_json::Value::Null,
        };
        let items = items
            .into_iter()
            .map(|i| -> PyResult<stateset_core::IngestLineItem> {
                Ok(stateset_core::IngestLineItem {
                    external_sku: i.external_sku,
                    quantity: parse_decimal_py(&i.quantity, "quantity")?,
                    product_id: parse_optional_uuid_py(i.product_id, "product_id")?.map(Into::into),
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let order = commerce
            .purgatory()
            .ingest(stateset_core::IngestOrder {
                channel_id: parse_optional_uuid_py(channel_id, "channel_id")?.map(Into::into),
                external_order_id,
                external_status,
                metadata,
                items,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to ingest purgatory order: {}", e))
            })?;
        Ok(order.into())
    }

    /// Get a purgatory order by ID.
    fn get(&self, id: String) -> PyResult<Option<PurgatoryOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "purgatory_order")?;
        let order = commerce.purgatory().get(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get purgatory order: {}", e))
        })?;
        Ok(order.map(Into::into))
    }

    /// List purgatory orders.
    #[pyo3(signature = (channel_id=None, is_posted=None, limit=None, offset=None))]
    fn list(
        &self,
        channel_id: Option<String>,
        is_posted: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<PurgatoryOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::PurgatoryFilter {
            channel_id: parse_optional_uuid_py(channel_id, "channel_id")?.map(Into::into),
            is_posted,
            limit,
            offset,
        };
        let orders = commerce.purgatory().list(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list purgatory orders: {}", e))
        })?;
        Ok(orders.into_iter().map(Into::into).collect())
    }

    /// Map a staged line to a product and/or toggle its flags.
    #[pyo3(signature = (id, line_id, product_id=None, ignore_item=None, non_physical=None))]
    fn map_line(
        &self,
        id: String,
        line_id: String,
        product_id: Option<String>,
        ignore_item: Option<bool>,
        non_physical: Option<bool>,
    ) -> PyResult<PurgatoryOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "purgatory_order")?;
        let line_uuid = parse_uuid_str(&line_id, "purgatory_line_item")?;
        let order = commerce
            .purgatory()
            .map_line(
                uuid.into(),
                line_uuid.into(),
                stateset_core::MapPurgatoryLine {
                    product_id: parse_optional_uuid_py(product_id, "product_id")?.map(Into::into),
                    ignore_item,
                    non_physical,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to map purgatory line: {}", e)))?;
        Ok(order.into())
    }

    /// Post the order out of purgatory.
    fn post(&self, id: String) -> PyResult<PurgatoryOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "purgatory_order")?;
        let order = commerce.purgatory().post(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to post purgatory order: {}", e))
        })?;
        Ok(order.into())
    }

    /// Delete a purgatory order.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "purgatory_order")?;
        commerce.purgatory().delete(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete purgatory order: {}", e))
        })
    }
}
