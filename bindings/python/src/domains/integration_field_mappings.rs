#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Integration Field Mappings
// ============================================================================

fn parse_field_transform_py(value: &str) -> PyResult<stateset_core::FieldTransform> {
    value
        .parse::<stateset_core::FieldTransform>()
        .map_err(|_| PyValueError::new_err(format!("Invalid field transform: {value}")))
}

/// A field-path mapping for an integration account.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct IntegrationFieldMapping {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) integration_account: String,
    #[pyo3(get)]
    pub(crate) mapping_group: String,
    #[pyo3(get)]
    pub(crate) source_field: String,
    #[pyo3(get)]
    pub(crate) destination_field: String,
    #[pyo3(get)]
    pub(crate) template: Option<String>,
    /// Snake-case transform: none, uppercase, lowercase, trim
    #[pyo3(get)]
    pub(crate) transform: String,
    #[pyo3(get)]
    pub(crate) fallback: Option<String>,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) created_at: String,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::IntegrationFieldMapping> for IntegrationFieldMapping {
    fn from(m: stateset_core::IntegrationFieldMapping) -> Self {
        Self {
            id: m.id.to_string(),
            integration_account: m.integration_account,
            mapping_group: m.mapping_group,
            source_field: m.source_field,
            destination_field: m.destination_field,
            template: m.template,
            transform: m.transform.to_string(),
            fallback: m.fallback,
            is_active: m.is_active,
            created_at: m.created_at.to_rfc3339(),
            updated_at: m.updated_at.to_rfc3339(),
        }
    }
}

/// A field mapping to create, used for bulk creation.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct NewIntegrationFieldMapping {
    #[pyo3(get, set)]
    pub(crate) integration_account: String,
    #[pyo3(get, set)]
    pub(crate) mapping_group: String,
    #[pyo3(get, set)]
    pub(crate) source_field: String,
    #[pyo3(get, set)]
    pub(crate) destination_field: String,
    #[pyo3(get, set)]
    pub(crate) template: Option<String>,
    /// Snake-case transform: none, uppercase, lowercase, trim
    #[pyo3(get, set)]
    pub(crate) transform: Option<String>,
    #[pyo3(get, set)]
    pub(crate) fallback: Option<String>,
}

#[pymethods]
impl NewIntegrationFieldMapping {
    #[new]
    #[pyo3(signature = (
        integration_account,
        mapping_group,
        source_field,
        destination_field,
        template=None,
        transform=None,
        fallback=None,
    ))]
    const fn new(
        integration_account: String,
        mapping_group: String,
        source_field: String,
        destination_field: String,
        template: Option<String>,
        transform: Option<String>,
        fallback: Option<String>,
    ) -> Self {
        Self {
            integration_account,
            mapping_group,
            source_field,
            destination_field,
            template,
            transform,
            fallback,
        }
    }
}

impl TryFrom<NewIntegrationFieldMapping> for stateset_core::CreateIntegrationFieldMapping {
    type Error = PyErr;

    fn try_from(item: NewIntegrationFieldMapping) -> PyResult<Self> {
        Ok(Self {
            integration_account: item.integration_account,
            mapping_group: item.mapping_group,
            source_field: item.source_field,
            destination_field: item.destination_field,
            template: item.template,
            transform: item
                .transform
                .as_deref()
                .map(parse_field_transform_py)
                .transpose()?
                .unwrap_or_default(),
            fallback: item.fallback,
        })
    }
}

/// Integration field-mapping operations. Enums cross as snake_case strings,
/// timestamps as RFC3339 strings.
#[pyclass]
pub struct IntegrationFieldMappings {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl IntegrationFieldMappings {
    /// Whether the integration field-mappings backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.integration_field_mappings().is_supported())
    }

    /// Create a field mapping.
    ///
    /// `transform` is one of none, uppercase, lowercase, trim (defaults to none).
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        integration_account,
        mapping_group,
        source_field,
        destination_field,
        template=None,
        transform=None,
        fallback=None,
    ))]
    fn create(
        &self,
        integration_account: String,
        mapping_group: String,
        source_field: String,
        destination_field: String,
        template: Option<String>,
        transform: Option<String>,
        fallback: Option<String>,
    ) -> PyResult<IntegrationFieldMapping> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let transform =
            transform.as_deref().map(parse_field_transform_py).transpose()?.unwrap_or_default();
        let mapping = commerce
            .integration_field_mappings()
            .create(stateset_core::CreateIntegrationFieldMapping {
                integration_account,
                mapping_group,
                source_field,
                destination_field,
                template,
                transform,
                fallback,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!(
                    "Failed to create integration field mapping: {}",
                    e
                ))
            })?;
        Ok(mapping.into())
    }

    /// Get a field mapping by ID.
    fn get(&self, id: String) -> PyResult<Option<IntegrationFieldMapping>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "integration_field_mapping")?;
        let mapping = commerce.integration_field_mappings().get(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get integration field mapping: {}", e))
        })?;
        Ok(mapping.map(Into::into))
    }

    /// Update a field mapping (partial).
    #[pyo3(signature = (
        id,
        destination_field=None,
        template=None,
        transform=None,
        fallback=None,
        is_active=None,
    ))]
    fn update(
        &self,
        id: String,
        destination_field: Option<String>,
        template: Option<String>,
        transform: Option<String>,
        fallback: Option<String>,
        is_active: Option<bool>,
    ) -> PyResult<IntegrationFieldMapping> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "integration_field_mapping")?;
        let transform = transform.as_deref().map(parse_field_transform_py).transpose()?;
        let mapping = commerce
            .integration_field_mappings()
            .update(
                uuid.into(),
                stateset_core::UpdateIntegrationFieldMapping {
                    destination_field,
                    template,
                    transform,
                    fallback,
                    is_active,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!(
                    "Failed to update integration field mapping: {}",
                    e
                ))
            })?;
        Ok(mapping.into())
    }

    /// List field mappings matching the filter.
    #[pyo3(signature = (
        integration_account=None,
        mapping_group=None,
        source_field=None,
        is_active=None,
        limit=None,
        offset=None,
    ))]
    fn list(
        &self,
        integration_account: Option<String>,
        mapping_group: Option<String>,
        source_field: Option<String>,
        is_active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<IntegrationFieldMapping>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mappings = commerce
            .integration_field_mappings()
            .list(stateset_core::IntegrationFieldMappingFilter {
                integration_account,
                mapping_group,
                source_field,
                is_active,
                limit,
                offset,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list integration field mappings: {}", e))
            })?;
        Ok(mappings.into_iter().map(Into::into).collect())
    }

    /// Delete a field mapping.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "integration_field_mapping")?;
        commerce.integration_field_mappings().delete(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete integration field mapping: {}", e))
        })
    }

    /// Bulk create field mappings; returns the number of rows affected.
    fn bulk_create(&self, items: Vec<NewIntegrationFieldMapping>) -> PyResult<u64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let items = items
            .into_iter()
            .map(TryInto::try_into)
            .collect::<PyResult<Vec<stateset_core::CreateIntegrationFieldMapping>>>()?;
        commerce.integration_field_mappings().bulk_create(items).map_err(|e| {
            PyRuntimeError::new_err(format!(
                "Failed to bulk create integration field mappings: {}",
                e
            ))
        })
    }

    /// Bulk delete field mappings by ID; returns the number of rows affected.
    fn bulk_delete(&self, ids: Vec<String>) -> PyResult<u64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ids = ids
            .iter()
            .map(|id| {
                parse_uuid_str(id, "integration_field_mapping")
                    .map(stateset_core::IntegrationFieldMappingId::from)
            })
            .collect::<PyResult<Vec<_>>>()?;
        commerce.integration_field_mappings().bulk_delete(ids).map_err(|e| {
            PyRuntimeError::new_err(format!(
                "Failed to bulk delete integration field mappings: {}",
                e
            ))
        })
    }

    /// Distinct mapping groups for an integration account.
    fn distinct_groups(&self, integration_account: String) -> PyResult<Vec<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce
            .integration_field_mappings()
            .distinct_groups(&integration_account)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list mapping groups: {}", e)))
    }
}
