#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Search configuration
// ============================================================================

/// A searchable field passed to create/update.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct SearchFieldInput {
    #[pyo3(get, set)]
    pub(crate) field_name: String,
    #[pyo3(get, set)]
    pub(crate) weight: f64,
    /// One of: standard, ngram, edge, keyword
    #[pyo3(get, set)]
    pub(crate) tokenizer: Option<String>,
    #[pyo3(get, set)]
    pub(crate) enabled: Option<bool>,
}

#[pymethods]
impl SearchFieldInput {
    #[new]
    #[pyo3(signature = (field_name, weight, tokenizer=None, enabled=None))]
    fn new(
        field_name: String,
        weight: f64,
        tokenizer: Option<String>,
        enabled: Option<bool>,
    ) -> Self {
        Self { field_name, weight, tokenizer, enabled }
    }
}

/// A facet configuration passed to create/update.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct FacetConfigInput {
    #[pyo3(get, set)]
    pub(crate) field_name: String,
    #[pyo3(get, set)]
    pub(crate) display_name: String,
    /// One of: value, range, hierarchical
    #[pyo3(get, set)]
    pub(crate) facet_type: Option<String>,
    #[pyo3(get, set)]
    pub(crate) sort_order: Option<i32>,
    #[pyo3(get, set)]
    pub(crate) max_values: Option<u32>,
}

#[pymethods]
impl FacetConfigInput {
    #[new]
    #[pyo3(signature = (field_name, display_name, facet_type=None, sort_order=None, max_values=None))]
    fn new(
        field_name: String,
        display_name: String,
        facet_type: Option<String>,
        sort_order: Option<i32>,
        max_values: Option<u32>,
    ) -> Self {
        Self { field_name, display_name, facet_type, sort_order, max_values }
    }
}

/// A synonym group passed to create/update.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct SynonymGroupInput {
    #[pyo3(get, set)]
    pub(crate) canonical: String,
    #[pyo3(get, set)]
    pub(crate) synonyms: Vec<String>,
}

#[pymethods]
impl SynonymGroupInput {
    #[new]
    fn new(canonical: String, synonyms: Vec<String>) -> Self {
        Self { canonical, synonyms }
    }
}

/// A relevance boost rule passed to create/update.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct BoostRuleInput {
    #[pyo3(get, set)]
    pub(crate) field: String,
    #[pyo3(get, set)]
    pub(crate) value_match: String,
    #[pyo3(get, set)]
    pub(crate) boost_factor: f64,
}

#[pymethods]
impl BoostRuleInput {
    #[new]
    fn new(field: String, value_match: String, boost_factor: f64) -> Self {
        Self { field, value_match, boost_factor }
    }
}

/// A searchable field on a search configuration.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SearchField {
    #[pyo3(get)]
    pub(crate) field_name: String,
    #[pyo3(get)]
    pub(crate) weight: f64,
    /// standard, ngram, edge, keyword
    #[pyo3(get)]
    pub(crate) tokenizer: String,
    #[pyo3(get)]
    pub(crate) enabled: bool,
}

impl From<stateset_core::SearchField> for SearchField {
    fn from(f: stateset_core::SearchField) -> Self {
        Self {
            field_name: f.field_name,
            weight: f.weight,
            tokenizer: f.tokenizer.to_string(),
            enabled: f.enabled,
        }
    }
}

/// A facet on a search configuration.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct FacetConfig {
    #[pyo3(get)]
    pub(crate) field_name: String,
    /// value, range, hierarchical
    #[pyo3(get)]
    pub(crate) facet_type: String,
    #[pyo3(get)]
    pub(crate) display_name: String,
    #[pyo3(get)]
    pub(crate) sort_order: i32,
    #[pyo3(get)]
    pub(crate) max_values: Option<u32>,
}

impl From<stateset_core::FacetConfig> for FacetConfig {
    fn from(f: stateset_core::FacetConfig) -> Self {
        Self {
            field_name: f.field_name,
            facet_type: f.facet_type.to_string(),
            display_name: f.display_name,
            sort_order: f.sort_order,
            max_values: f.max_values,
        }
    }
}

/// A synonym group on a search configuration.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SynonymGroup {
    #[pyo3(get)]
    pub(crate) canonical: String,
    #[pyo3(get)]
    pub(crate) synonyms: Vec<String>,
}

impl From<stateset_core::SynonymGroup> for SynonymGroup {
    fn from(g: stateset_core::SynonymGroup) -> Self {
        Self { canonical: g.canonical, synonyms: g.synonyms }
    }
}

/// A relevance boost rule on a search configuration.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BoostRule {
    #[pyo3(get)]
    pub(crate) field: String,
    #[pyo3(get)]
    pub(crate) value_match: String,
    #[pyo3(get)]
    pub(crate) boost_factor: f64,
}

impl From<stateset_core::BoostRule> for BoostRule {
    fn from(b: stateset_core::BoostRule) -> Self {
        Self { field: b.field, value_match: b.value_match, boost_factor: b.boost_factor }
    }
}

/// A search configuration. Timestamps are RFC3339 strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SearchConfig {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) searchable_fields: Vec<SearchField>,
    #[pyo3(get)]
    pub(crate) facets: Vec<FacetConfig>,
    #[pyo3(get)]
    pub(crate) synonyms: Vec<SynonymGroup>,
    #[pyo3(get)]
    pub(crate) boost_rules: Vec<BoostRule>,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::SearchConfig> for SearchConfig {
    fn from(c: stateset_core::SearchConfig) -> Self {
        Self {
            id: c.id.to_string(),
            name: c.name,
            description: c.description,
            searchable_fields: c.searchable_fields.into_iter().map(Into::into).collect(),
            facets: c.facets.into_iter().map(Into::into).collect(),
            synonyms: c.synonyms.into_iter().map(Into::into).collect(),
            boost_rules: c.boost_rules.into_iter().map(Into::into).collect(),
            is_active: c.is_active,
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

fn parse_search_fields_py(
    fields: Vec<SearchFieldInput>,
) -> PyResult<Vec<stateset_core::SearchField>> {
    fields
        .into_iter()
        .map(|f| {
            Ok(stateset_core::SearchField {
                field_name: f.field_name,
                weight: f.weight,
                tokenizer: f
                    .tokenizer
                    .as_deref()
                    .map(|t| {
                        t.parse::<stateset_core::Tokenizer>().map_err(|_| {
                            PyValueError::new_err(format!("Invalid tokenizer '{}'", t))
                        })
                    })
                    .transpose()?
                    .unwrap_or_default(),
                enabled: f.enabled.unwrap_or(true),
            })
        })
        .collect()
}

fn parse_facet_configs_py(
    facets: Vec<FacetConfigInput>,
) -> PyResult<Vec<stateset_core::FacetConfig>> {
    facets
        .into_iter()
        .map(|f| {
            Ok(stateset_core::FacetConfig {
                field_name: f.field_name,
                facet_type: f
                    .facet_type
                    .as_deref()
                    .map(|t| {
                        t.parse::<stateset_core::FacetType>().map_err(|_| {
                            PyValueError::new_err(format!("Invalid facet type '{}'", t))
                        })
                    })
                    .transpose()?
                    .unwrap_or_default(),
                display_name: f.display_name,
                sort_order: f.sort_order.unwrap_or(0),
                max_values: f.max_values,
            })
        })
        .collect()
}

fn convert_synonym_groups_py(groups: Vec<SynonymGroupInput>) -> Vec<stateset_core::SynonymGroup> {
    groups
        .into_iter()
        .map(|g| stateset_core::SynonymGroup { canonical: g.canonical, synonyms: g.synonyms })
        .collect()
}

fn convert_boost_rules_py(rules: Vec<BoostRuleInput>) -> Vec<stateset_core::BoostRule> {
    rules
        .into_iter()
        .map(|b| stateset_core::BoostRule {
            field: b.field,
            value_match: b.value_match,
            boost_factor: b.boost_factor,
        })
        .collect()
}

/// Search configuration operations. Enums cross as snake_case strings and
/// timestamps as RFC3339 strings.
#[pyclass]
pub struct SearchConfigs {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl SearchConfigs {
    /// Whether the search-configuration backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.search_config().is_supported())
    }

    /// Create a search configuration.
    #[pyo3(signature = (
        name,
        description=None,
        searchable_fields=None,
        facets=None,
        synonyms=None,
        boost_rules=None,
    ))]
    fn create(
        &self,
        name: String,
        description: Option<String>,
        searchable_fields: Option<Vec<SearchFieldInput>>,
        facets: Option<Vec<FacetConfigInput>>,
        synonyms: Option<Vec<SynonymGroupInput>>,
        boost_rules: Option<Vec<BoostRuleInput>>,
    ) -> PyResult<SearchConfig> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let config = commerce
            .search_config()
            .create(stateset_core::CreateSearchConfig {
                name,
                description,
                searchable_fields: parse_search_fields_py(searchable_fields.unwrap_or_default())?,
                facets: parse_facet_configs_py(facets.unwrap_or_default())?,
                synonyms: convert_synonym_groups_py(synonyms.unwrap_or_default()),
                boost_rules: convert_boost_rules_py(boost_rules.unwrap_or_default()),
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create search config: {}", e))
            })?;
        Ok(config.into())
    }

    /// Get a search configuration by ID.
    fn get(&self, id: String) -> PyResult<Option<SearchConfig>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "search_config")?;
        let config = commerce
            .search_config()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get search config: {}", e)))?;
        Ok(config.map(Into::into))
    }

    /// Update a search configuration.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        id,
        name=None,
        description=None,
        searchable_fields=None,
        facets=None,
        synonyms=None,
        boost_rules=None,
        is_active=None,
    ))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        description: Option<String>,
        searchable_fields: Option<Vec<SearchFieldInput>>,
        facets: Option<Vec<FacetConfigInput>>,
        synonyms: Option<Vec<SynonymGroupInput>>,
        boost_rules: Option<Vec<BoostRuleInput>>,
        is_active: Option<bool>,
    ) -> PyResult<SearchConfig> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "search_config")?;
        let config = commerce
            .search_config()
            .update(
                uuid.into(),
                stateset_core::UpdateSearchConfig {
                    name,
                    description: description.map(Some),
                    searchable_fields: searchable_fields.map(parse_search_fields_py).transpose()?,
                    facets: facets.map(parse_facet_configs_py).transpose()?,
                    synonyms: synonyms.map(convert_synonym_groups_py),
                    boost_rules: boost_rules.map(convert_boost_rules_py),
                    is_active,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update search config: {}", e))
            })?;
        Ok(config.into())
    }

    /// List search configurations matching the filter.
    #[pyo3(signature = (is_active=None, name=None, limit=None, offset=None))]
    fn list(
        &self,
        is_active: Option<bool>,
        name: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<SearchConfig>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::SearchConfigFilter { is_active, name, limit, offset };
        let configs = commerce.search_config().list(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list search configs: {}", e))
        })?;
        Ok(configs.into_iter().map(Into::into).collect())
    }

    /// Delete a search configuration.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "search_config")?;
        commerce
            .search_config()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete search config: {}", e)))
    }

    /// The currently active search configuration, if any.
    fn get_active(&self) -> PyResult<Option<SearchConfig>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let config = commerce.search_config().get_active().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get active search config: {}", e))
        })?;
        Ok(config.map(Into::into))
    }

    /// Make a configuration active, deactivating the current one.
    fn set_active(&self, id: String) -> PyResult<SearchConfig> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "search_config")?;
        let config = commerce.search_config().set_active(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to set active search config: {}", e))
        })?;
        Ok(config.into())
    }
}
