#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Channels  (sales / fulfillment channels)
// ============================================================================

/// A sales / fulfillment channel.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Channel {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    /// sales_channel, fulfillment_channel, end_to_end_channel
    #[pyo3(get)]
    pub(crate) channel_type: String,
    #[pyo3(get)]
    pub(crate) integration: Option<String>,
    /// active, paused, deleted
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) api_locked: bool,
    #[pyo3(get)]
    pub(crate) default_warehouse_id: Option<String>,
    #[pyo3(get)]
    pub(crate) tags: Vec<String>,
    /// Metadata as a JSON string
    #[pyo3(get)]
    pub(crate) metadata: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::Channel> for Channel {
    fn from(c: stateset_core::Channel) -> Self {
        Self {
            id: c.id.to_string(),
            name: c.name,
            channel_type: c.channel_type.to_string(),
            integration: c.integration,
            status: c.status.to_string(),
            api_locked: c.api_locked,
            default_warehouse_id: c.default_warehouse_id.map(|w| w.to_string()),
            tags: c.tags,
            metadata: json_value_to_string(&c.metadata),
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

/// A mapping between a channel-specific SKU and an internal product SKU.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ChannelProductMapping {
    #[pyo3(get)]
    pub(crate) channel_id: String,
    #[pyo3(get)]
    pub(crate) channel_sku: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) internal_sku: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::ChannelProductMapping> for ChannelProductMapping {
    fn from(m: stateset_core::ChannelProductMapping) -> Self {
        Self {
            channel_id: m.channel_id.to_string(),
            channel_sku: m.channel_sku,
            product_id: m.product_id.to_string(),
            internal_sku: m.internal_sku,
            created_at: m.created_at.to_rfc3339(),
            updated_at: m.updated_at.to_rfc3339(),
        }
    }
}

/// One item in a bulk channel product sync request.
///
/// Set `delete=True` to remove the mapping for `channel_sku` instead of
/// upserting it.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct ChannelProductSyncItem {
    #[pyo3(get, set)]
    pub(crate) channel_sku: String,
    #[pyo3(get, set)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) internal_sku: Option<String>,
    #[pyo3(get, set)]
    pub(crate) delete: bool,
}

#[pymethods]
impl ChannelProductSyncItem {
    #[new]
    #[pyo3(signature = (channel_sku, product_id=None, internal_sku=None, delete=false))]
    fn new(
        channel_sku: String,
        product_id: Option<String>,
        internal_sku: Option<String>,
        delete: bool,
    ) -> Self {
        Self { channel_sku, product_id, internal_sku, delete }
    }
}

fn parse_channel_type_py(s: &str) -> PyResult<stateset_core::ChannelType> {
    s.parse::<stateset_core::ChannelType>()
        .map_err(|_| PyValueError::new_err(format!("Invalid channel type: {s}")))
}

fn parse_channel_status_py(s: &str) -> PyResult<stateset_core::ChannelStatus> {
    s.parse::<stateset_core::ChannelStatus>()
        .map_err(|_| PyValueError::new_err(format!("Invalid channel status: {s}")))
}

/// Sales / fulfillment channel operations. Enums cross as snake_case strings,
/// metadata as JSON strings, timestamps as RFC3339 strings.
#[pyclass]
pub struct Channels {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Channels {
    /// Whether the channels backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.channels().is_supported())
    }

    /// Create a channel.
    ///
    /// `channel_type` is one of sales_channel, fulfillment_channel,
    /// end_to_end_channel and cannot be changed afterwards.
    #[pyo3(signature = (
        name,
        channel_type,
        integration=None,
        default_warehouse_id=None,
        tags=None,
        metadata=None,
    ))]
    fn create(
        &self,
        name: String,
        channel_type: String,
        integration: Option<String>,
        default_warehouse_id: Option<String>,
        tags: Option<Vec<String>>,
        metadata: Option<String>,
    ) -> PyResult<Channel> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let channel_type = parse_channel_type_py(&channel_type)?;
        let default_warehouse_id =
            parse_optional_uuid_py(default_warehouse_id, "default_warehouse_id")?.map(Into::into);
        let metadata = metadata
            .map(|m| parse_json_value(&m, "metadata"))
            .transpose()?
            .unwrap_or(serde_json::Value::Null);
        let channel = commerce
            .channels()
            .create(stateset_core::CreateChannel {
                name,
                channel_type,
                integration,
                default_warehouse_id,
                tags: tags.unwrap_or_default(),
                metadata,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create channel: {}", e)))?;
        Ok(channel.into())
    }

    /// Get a channel by ID, or `None` when it does not exist.
    fn get(&self, id: &str) -> PyResult<Option<Channel>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(id, "channel")?;
        let channel = commerce
            .channels()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get channel: {}", e)))?;
        Ok(channel.map(Into::into))
    }

    /// Update a channel (PATCH semantics; omitted fields are preserved).
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        id,
        name=None,
        integration=None,
        status=None,
        default_warehouse_id=None,
        tags=None,
        metadata=None,
    ))]
    fn update(
        &self,
        id: &str,
        name: Option<String>,
        integration: Option<String>,
        status: Option<String>,
        default_warehouse_id: Option<String>,
        tags: Option<Vec<String>>,
        metadata: Option<String>,
    ) -> PyResult<Channel> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(id, "channel")?;
        let status = status.as_deref().map(parse_channel_status_py).transpose()?;
        let default_warehouse_id =
            parse_optional_uuid_py(default_warehouse_id, "default_warehouse_id")?.map(Into::into);
        let metadata = metadata.map(|m| parse_json_value(&m, "metadata")).transpose()?;
        let channel = commerce
            .channels()
            .update(
                uuid.into(),
                stateset_core::UpdateChannel {
                    name,
                    integration,
                    status,
                    default_warehouse_id,
                    tags,
                    metadata,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update channel: {}", e)))?;
        Ok(channel.into())
    }

    /// List channels matching the given filters.
    #[pyo3(signature = (
        channel_type=None,
        status=None,
        integration=None,
        api_locked=None,
        limit=None,
        offset=None,
    ))]
    fn list(
        &self,
        channel_type: Option<String>,
        status: Option<String>,
        integration: Option<String>,
        api_locked: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<Channel>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::ChannelFilter {
            channel_type: channel_type.as_deref().map(parse_channel_type_py).transpose()?,
            status: status.as_deref().map(parse_channel_status_py).transpose()?,
            integration,
            api_locked,
            limit,
            offset,
        };
        let channels = commerce
            .channels()
            .list(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list channels: {}", e)))?;
        Ok(channels.into_iter().map(Into::into).collect())
    }

    /// Soft-delete a channel.
    fn delete(&self, id: &str) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(id, "channel")?;
        commerce
            .channels()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete channel: {}", e)))
    }

    /// Lock or unlock a channel against external mutations.
    fn set_lock(&self, id: &str, locked: bool) -> PyResult<Channel> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(id, "channel")?;
        let channel = commerce
            .channels()
            .set_lock(uuid.into(), locked)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to set channel lock: {}", e)))?;
        Ok(channel.into())
    }

    /// Bulk upsert/delete channel SKU mappings. Returns the affected count.
    fn sync_products(&self, id: &str, items: Vec<ChannelProductSyncItem>) -> PyResult<u64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(id, "channel")?;
        let items = items
            .into_iter()
            .map(|i| -> PyResult<stateset_core::ChannelProductSyncItem> {
                Ok(stateset_core::ChannelProductSyncItem {
                    channel_sku: i.channel_sku,
                    product_id: parse_optional_uuid_py(i.product_id, "product_id")?.map(Into::into),
                    internal_sku: i.internal_sku,
                    delete: i.delete,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        commerce
            .channels()
            .sync_products(uuid.into(), items)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to sync channel products: {}", e)))
    }

    /// List a channel's SKU mappings.
    fn list_product_mappings(&self, id: &str) -> PyResult<Vec<ChannelProductMapping>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(id, "channel")?;
        let mappings = commerce.channels().list_product_mappings(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list channel product mappings: {}", e))
        })?;
        Ok(mappings.into_iter().map(Into::into).collect())
    }
}
