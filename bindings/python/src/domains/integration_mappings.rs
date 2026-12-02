#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Integration Mappings
// ============================================================================

/// Input for creating an integration mapping (used with `bulk_upsert`).
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateIntegrationMappingInput {
    #[pyo3(get, set)]
    pub(crate) integration: String,
    #[pyo3(get, set)]
    pub(crate) mapping_group: String,
    #[pyo3(get, set)]
    pub(crate) field_name: String,
    #[pyo3(get, set)]
    pub(crate) external_value: String,
    #[pyo3(get, set)]
    pub(crate) internal_value: String,
}

#[pymethods]
impl CreateIntegrationMappingInput {
    #[new]
    fn new(
        integration: String,
        mapping_group: String,
        field_name: String,
        external_value: String,
        internal_value: String,
    ) -> Self {
        Self { integration, mapping_group, field_name, external_value, internal_value }
    }
}

impl From<CreateIntegrationMappingInput> for stateset_core::CreateIntegrationMapping {
    fn from(i: CreateIntegrationMappingInput) -> Self {
        Self {
            integration: i.integration,
            mapping_group: i.mapping_group,
            field_name: i.field_name,
            external_value: i.external_value,
            internal_value: i.internal_value,
        }
    }
}

/// A single external -> internal value mapping for an integration.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct IntegrationMapping {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) integration: String,
    #[pyo3(get)]
    pub(crate) mapping_group: String,
    #[pyo3(get)]
    pub(crate) field_name: String,
    #[pyo3(get)]
    pub(crate) external_value: String,
    #[pyo3(get)]
    pub(crate) internal_value: String,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) created_at: String,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::IntegrationMapping> for IntegrationMapping {
    fn from(m: stateset_core::IntegrationMapping) -> Self {
        Self {
            id: m.id.to_string(),
            integration: m.integration,
            mapping_group: m.mapping_group,
            field_name: m.field_name,
            external_value: m.external_value,
            internal_value: m.internal_value,
            is_active: m.is_active,
            created_at: m.created_at.to_rfc3339(),
            updated_at: m.updated_at.to_rfc3339(),
        }
    }
}

/// Integration mapping operations: translate external system values into
/// canonical internal values for a given integration and mapping group.
#[pyclass]
pub struct IntegrationMappings {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl IntegrationMappings {
    /// Whether the integration-mappings backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.integration_mappings().is_supported())
    }

    /// Create an integration mapping.
    fn create(
        &self,
        integration: String,
        mapping_group: String,
        field_name: String,
        external_value: String,
        internal_value: String,
    ) -> PyResult<IntegrationMapping> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mapping = commerce
            .integration_mappings()
            .create(stateset_core::CreateIntegrationMapping {
                integration,
                mapping_group,
                field_name,
                external_value,
                internal_value,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create integration mapping: {}", e))
            })?;
        Ok(mapping.into())
    }

    /// Get an integration mapping by ID.
    fn get(&self, id: String) -> PyResult<Option<IntegrationMapping>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let mapping = commerce.integration_mappings().get(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get integration mapping: {}", e))
        })?;
        Ok(mapping.map(Into::into))
    }

    /// Update an integration mapping (partial).
    #[pyo3(signature = (id, internal_value=None, is_active=None))]
    fn update(
        &self,
        id: String,
        internal_value: Option<String>,
        is_active: Option<bool>,
    ) -> PyResult<IntegrationMapping> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let mapping = commerce
            .integration_mappings()
            .update(
                uuid.into(),
                stateset_core::UpdateIntegrationMapping { internal_value, is_active },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update integration mapping: {}", e))
            })?;
        Ok(mapping.into())
    }

    /// List integration mappings matching the filter.
    #[pyo3(signature = (
        integration=None,
        mapping_group=None,
        field_name=None,
        is_active=None,
        limit=None,
        offset=None,
    ))]
    fn list(
        &self,
        integration: Option<String>,
        mapping_group: Option<String>,
        field_name: Option<String>,
        is_active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<IntegrationMapping>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mappings = commerce
            .integration_mappings()
            .list(stateset_core::IntegrationMappingFilter {
                integration,
                mapping_group,
                field_name,
                is_active,
                limit,
                offset,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list integration mappings: {}", e))
            })?;
        Ok(mappings.into_iter().map(Into::into).collect())
    }

    /// Delete an integration mapping.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce.integration_mappings().delete(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete integration mapping: {}", e))
        })
    }

    /// Bulk upsert mappings; returns the number of rows affected as a string.
    fn bulk_upsert(&self, items: Vec<CreateIntegrationMappingInput>) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let affected = commerce
            .integration_mappings()
            .bulk_upsert(items.into_iter().map(Into::into).collect())
            .map_err(|e| {
                PyRuntimeError::new_err(format!(
                    "Failed to bulk upsert integration mappings: {}",
                    e
                ))
            })?;
        Ok(affected.to_string())
    }

    /// Resolve the internal value for an external value.
    fn resolve(
        &self,
        integration: String,
        mapping_group: String,
        field_name: String,
        external_value: String,
    ) -> PyResult<Option<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce
            .integration_mappings()
            .resolve(&stateset_core::MappingLookup {
                integration,
                mapping_group,
                field_name,
                external_value,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to resolve integration mapping: {}", e))
            })
    }
}
