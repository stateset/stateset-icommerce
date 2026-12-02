#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Units of measure  (unit classes, UOMs, conversion rules)
// ============================================================================

/// A class of mutually-convertible units (e.g. Weight, Length).
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct UnitClass {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) base_uom_id: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::UnitClass> for UnitClass {
    fn from(c: stateset_core::UnitClass) -> Self {
        Self {
            id: c.id.to_string(),
            name: c.name,
            description: c.description,
            base_uom_id: c.base_uom_id.map(|id| id.to_string()),
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

/// A unit of measure within a unit class.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct UnitOfMeasure {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) unit_class_id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) abbreviation: String,
    /// Exact decimal string relative to the class base unit
    #[pyo3(get)]
    pub(crate) factor: String,
    #[pyo3(get)]
    pub(crate) is_base: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::UnitOfMeasure> for UnitOfMeasure {
    fn from(u: stateset_core::UnitOfMeasure) -> Self {
        Self {
            id: u.id.to_string(),
            unit_class_id: u.unit_class_id.to_string(),
            name: u.name,
            abbreviation: u.abbreviation,
            factor: u.factor.to_string(),
            is_base: u.is_base,
            created_at: u.created_at.to_rfc3339(),
            updated_at: u.updated_at.to_rfc3339(),
        }
    }
}

/// An explicit conversion rule between two units of measure.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct UnitConversionRule {
    #[pyo3(get)]
    pub(crate) id: String,
    /// SYSTEM or SKU
    #[pyo3(get)]
    pub(crate) rule_type: String,
    #[pyo3(get)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get)]
    pub(crate) from_uom_id: String,
    #[pyo3(get)]
    pub(crate) to_uom_id: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) factor: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::UnitConversionRule> for UnitConversionRule {
    fn from(r: stateset_core::UnitConversionRule) -> Self {
        Self {
            id: r.id.to_string(),
            rule_type: r.rule_type.to_string(),
            product_id: r.product_id.map(|id| id.to_string()),
            from_uom_id: r.from_uom_id.to_string(),
            to_uom_id: r.to_uom_id.to_string(),
            factor: r.factor.to_string(),
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
        }
    }
}

fn parse_conversion_rule_type_py(s: &str) -> PyResult<stateset_core::ConversionRuleType> {
    s.parse::<stateset_core::ConversionRuleType>()
        .map_err(|_| PyValueError::new_err(format!("Invalid conversion rule type: {s}")))
}

/// Units of measure operations: unit classes, units, and conversion rules.
/// Quantities and factors are exchanged as exact decimal strings.
#[pyclass]
pub struct UnitsOfMeasure {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl UnitsOfMeasure {
    /// Whether the units-of-measure backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.units_of_measure().is_supported())
    }

    /// Create a unit class.
    #[pyo3(signature = (name, description=None))]
    fn create_class(&self, name: String, description: Option<String>) -> PyResult<UnitClass> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let class = commerce
            .units_of_measure()
            .create_class(stateset_core::CreateUnitClass { name, description })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create unit class: {}", e)))?;
        Ok(class.into())
    }

    /// List all unit classes.
    fn list_classes(&self) -> PyResult<Vec<UnitClass>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let classes = commerce
            .units_of_measure()
            .list_classes()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list unit classes: {}", e)))?;
        Ok(classes.into_iter().map(Into::into).collect())
    }

    /// Delete a unit class.
    fn delete_class(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "unit_class")?;
        commerce
            .units_of_measure()
            .delete_class(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete unit class: {}", e)))
    }

    /// Create a unit of measure within a class.
    fn create_uom(
        &self,
        unit_class_id: String,
        name: String,
        abbreviation: String,
        factor: String,
    ) -> PyResult<UnitOfMeasure> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uom = commerce
            .units_of_measure()
            .create_uom(stateset_core::CreateUnitOfMeasure {
                unit_class_id: parse_uuid_str(&unit_class_id, "unit_class_id")?.into(),
                name,
                abbreviation,
                factor: parse_decimal_py(&factor, "factor")?,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create unit of measure: {}", e))
            })?;
        Ok(uom.into())
    }

    /// List units of measure, optionally filtered by class.
    #[pyo3(signature = (class_id=None, limit=None, offset=None))]
    fn list_uoms(
        &self,
        class_id: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<UnitOfMeasure>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::UnitOfMeasureFilter {
            class_id: parse_optional_uuid_py(class_id, "class_id")?.map(Into::into),
            limit,
            offset,
        };
        let uoms = commerce.units_of_measure().list_uoms(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list units of measure: {}", e))
        })?;
        Ok(uoms.into_iter().map(Into::into).collect())
    }

    /// Mark a UOM as the base unit for its class.
    fn set_base_uom(&self, id: String) -> PyResult<UnitOfMeasure> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "unit_of_measure")?;
        let uom = commerce.units_of_measure().set_base_uom(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to set base unit of measure: {}", e))
        })?;
        Ok(uom.into())
    }

    /// Delete a unit of measure.
    fn delete_uom(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "unit_of_measure")?;
        commerce.units_of_measure().delete_uom(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete unit of measure: {}", e))
        })
    }

    /// Create a conversion rule. `rule_type` is SYSTEM or SKU; SKU rules
    /// require `product_id` and SYSTEM rules must omit it.
    #[pyo3(signature = (rule_type, from_uom_id, to_uom_id, factor, product_id=None))]
    fn create_rule(
        &self,
        rule_type: String,
        from_uom_id: String,
        to_uom_id: String,
        factor: String,
        product_id: Option<String>,
    ) -> PyResult<UnitConversionRule> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rule = commerce
            .units_of_measure()
            .create_rule(stateset_core::CreateUnitConversionRule {
                rule_type: parse_conversion_rule_type_py(&rule_type)?,
                product_id: parse_optional_uuid_py(product_id, "product_id")?.map(Into::into),
                from_uom_id: parse_uuid_str(&from_uom_id, "from_uom_id")?.into(),
                to_uom_id: parse_uuid_str(&to_uom_id, "to_uom_id")?.into(),
                factor: parse_decimal_py(&factor, "factor")?,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create conversion rule: {}", e))
            })?;
        Ok(rule.into())
    }

    /// List all conversion rules.
    fn list_rules(&self) -> PyResult<Vec<UnitConversionRule>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rules = commerce.units_of_measure().list_rules().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list conversion rules: {}", e))
        })?;
        Ok(rules.into_iter().map(Into::into).collect())
    }

    /// Delete a conversion rule.
    fn delete_rule(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "unit_conversion_rule")?;
        commerce.units_of_measure().delete_rule(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete conversion rule: {}", e))
        })
    }
}
