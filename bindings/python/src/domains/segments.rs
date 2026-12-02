#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Customer segments
// ============================================================================

/// A segment rule (field/operator/value) passed to create/update.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct SegmentRuleInput {
    #[pyo3(get, set)]
    pub(crate) field: String,
    /// One of: eq, neq, gt, gte, lt, lte, contains, in, between, starts_with,
    /// ends_with
    #[pyo3(get, set)]
    pub(crate) operator: String,
    #[pyo3(get, set)]
    pub(crate) value: String,
}

#[pymethods]
impl SegmentRuleInput {
    #[new]
    fn new(field: String, operator: String, value: String) -> Self {
        Self { field, operator, value }
    }
}

// Output-only; Clone is needed for the nested `rules` getter on Segment.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SegmentRule {
    #[pyo3(get)]
    pub(crate) field: String,
    #[pyo3(get)]
    pub(crate) operator: String,
    #[pyo3(get)]
    pub(crate) value: String,
}

impl From<stateset_core::SegmentRule> for SegmentRule {
    fn from(r: stateset_core::SegmentRule) -> Self {
        Self { field: r.field, operator: format!("{}", r.operator), value: r.value }
    }
}

fn parse_segment_rules(rules: Vec<SegmentRuleInput>) -> PyResult<Vec<stateset_core::SegmentRule>> {
    rules
        .into_iter()
        .map(|r| {
            Ok(stateset_core::SegmentRule {
                field: r.field,
                operator: r.operator.parse::<stateset_core::SegmentOperator>().map_err(|_| {
                    PyValueError::new_err(format!("Invalid segment operator '{}'", r.operator))
                })?,
                value: r.value,
            })
        })
        .collect()
}

#[pyclass]
pub struct Segment {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) segment_type: String,
    #[pyo3(get)]
    pub(crate) rules: Vec<SegmentRule>,
    #[pyo3(get)]
    pub(crate) member_count: u64,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::Segment> for Segment {
    fn from(s: stateset_core::Segment) -> Self {
        Self {
            id: s.id.to_string(),
            name: s.name,
            description: s.description,
            segment_type: format!("{}", s.segment_type),
            rules: s.rules.into_iter().map(Into::into).collect(),
            member_count: s.member_count,
            created_at: s.created_at.to_rfc3339(),
            updated_at: s.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct SegmentMembership {
    #[pyo3(get)]
    pub(crate) segment_id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) joined_at: String,
}

impl From<stateset_core::SegmentMembership> for SegmentMembership {
    fn from(m: stateset_core::SegmentMembership) -> Self {
        Self {
            segment_id: m.segment_id.to_string(),
            customer_id: m.customer_id.to_string(),
            joined_at: m.joined_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct Segments {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Segments {
    /// Whether the segments backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.segments().is_supported())
    }

    /// Create a customer segment. `segment_type` is "static" (default) or
    /// "dynamic"; `rules` is a list of `SegmentRuleInput`.
    #[pyo3(signature = (name, description=None, segment_type=None, rules=Vec::new()))]
    fn create(
        &self,
        name: String,
        description: Option<String>,
        segment_type: Option<String>,
        rules: Vec<SegmentRuleInput>,
    ) -> PyResult<Segment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let segment_type = match segment_type.as_deref() {
            Some(s) => s.parse::<stateset_core::SegmentType>().map_err(|_| {
                PyValueError::new_err("Invalid segment_type (use static or dynamic)")
            })?,
            None => stateset_core::SegmentType::default(),
        };
        let rules = parse_segment_rules(rules)?;
        let segment = commerce
            .segments()
            .create(stateset_core::CreateSegment { name, description, segment_type, rules })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create segment: {}", e)))?;
        Ok(segment.into())
    }

    /// Get a segment by ID.
    fn get(&self, id: String) -> PyResult<Option<Segment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let segment = commerce
            .segments()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get segment: {}", e)))?;
        Ok(segment.map(Into::into))
    }

    /// Update a segment's name, description, and/or rules.
    #[pyo3(signature = (id, name=None, description=None, rules=None))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        description: Option<String>,
        rules: Option<Vec<SegmentRuleInput>>,
    ) -> PyResult<Segment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let rules = match rules {
            Some(r) => Some(parse_segment_rules(r)?),
            None => None,
        };
        let segment = commerce
            .segments()
            .update(
                uuid.into(),
                stateset_core::UpdateSegment { name, description: description.map(Some), rules },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update segment: {}", e)))?;
        Ok(segment.into())
    }

    /// List segments, optionally filtered by type or name.
    #[pyo3(signature = (segment_type=None, name=None, limit=None, offset=None))]
    fn list(
        &self,
        segment_type: Option<String>,
        name: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<Segment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let segment_type = match segment_type.as_deref() {
            Some(s) => Some(
                s.parse::<stateset_core::SegmentType>()
                    .map_err(|_| PyValueError::new_err("Invalid segment_type"))?,
            ),
            None => None,
        };
        let segments = commerce
            .segments()
            .list(stateset_core::SegmentFilter { segment_type, name, limit, offset })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list segments: {}", e)))?;
        Ok(segments.into_iter().map(Into::into).collect())
    }

    /// Delete a segment.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce
            .segments()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete segment: {}", e)))?;
        Ok(())
    }

    /// Add a customer to a (static) segment, returning the membership record.
    fn add_member(&self, segment_id: String, customer_id: String) -> PyResult<SegmentMembership> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let seg: uuid::Uuid =
            segment_id.parse().map_err(|_| PyValueError::new_err("Invalid segment UUID"))?;
        let cust: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let membership = commerce
            .segments()
            .add_member(seg.into(), cust.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add segment member: {}", e)))?;
        Ok(membership.into())
    }

    /// Remove a customer from a segment.
    fn remove_member(&self, segment_id: String, customer_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let seg: uuid::Uuid =
            segment_id.parse().map_err(|_| PyValueError::new_err("Invalid segment UUID"))?;
        let cust: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        commerce.segments().remove_member(seg.into(), cust.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to remove segment member: {}", e))
        })?;
        Ok(())
    }

    /// List a segment's members.
    #[pyo3(signature = (segment_id, limit=None, offset=None))]
    fn list_members(
        &self,
        segment_id: String,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<SegmentMembership>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let seg: uuid::Uuid =
            segment_id.parse().map_err(|_| PyValueError::new_err("Invalid segment UUID"))?;
        let members = commerce.segments().list_members(seg.into(), limit, offset).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list segment members: {}", e))
        })?;
        Ok(members.into_iter().map(Into::into).collect())
    }

    /// Whether a customer is a member of a segment.
    fn is_member(&self, segment_id: String, customer_id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let seg: uuid::Uuid =
            segment_id.parse().map_err(|_| PyValueError::new_err("Invalid segment UUID"))?;
        let cust: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        commerce.segments().is_member(seg.into(), cust.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to check segment membership: {}", e))
        })
    }

    /// Count members belonging to a segment.
    fn count_members(&self, segment_id: String) -> PyResult<u64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let seg: uuid::Uuid =
            segment_id.parse().map_err(|_| PyValueError::new_err("Invalid segment UUID"))?;
        commerce
            .segments()
            .count_members(seg.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count segment members: {}", e)))
    }
}
