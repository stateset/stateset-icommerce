#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// BOM Types
// ============================================================================

/// Bill of Materials data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Bom {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) bom_number: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) revision: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

#[pymethods]
impl Bom {
    fn __repr__(&self) -> String {
        format!("Bom(number='{}', name='{}', status='{}')", self.bom_number, self.name, self.status)
    }
}

impl From<stateset_core::BillOfMaterials> for Bom {
    fn from(bom: stateset_core::BillOfMaterials) -> Self {
        Self {
            id: bom.id.to_string(),
            bom_number: bom.bom_number,
            name: bom.name,
            product_id: bom.product_id.to_string(),
            status: format!("{}", bom.status),
            revision: bom.revision,
            created_at: bom.created_at.to_rfc3339(),
        }
    }
}

/// BOM component data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BomComponent {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) bom_id: String,
    #[pyo3(get)]
    pub(crate) component_sku: Option<String>,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) quantity: f64,
    #[pyo3(get)]
    pub(crate) unit_of_measure: String,
}

#[pymethods]
impl BomComponent {
    fn __repr__(&self) -> String {
        format!("BomComponent(name='{}', qty={})", self.name, self.quantity)
    }
}

impl TryFrom<stateset_core::BomComponent> for BomComponent {
    type Error = PyErr;

    fn try_from(c: stateset_core::BomComponent) -> PyResult<Self> {
        Ok(Self {
            id: c.id.to_string(),
            bom_id: c.bom_id.to_string(),
            component_sku: c.component_sku,
            name: c.name,
            quantity: to_f64_result(c.quantity, "bom component quantity")?,
            unit_of_measure: c.unit_of_measure,
        })
    }
}

// ============================================================================
// BOM API
// ============================================================================

/// Bill of Materials management operations.
#[pyclass]
pub struct BomApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl BomApi {
    /// Create a new BOM.
    #[pyo3(signature = (name, product_id, description=None, revision=None))]
    fn create(
        &self,
        name: String,
        product_id: String,
        description: Option<String>,
        revision: Option<String>,
    ) -> PyResult<Bom> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let prod_uuid =
            product_id.parse().map_err(|_| PyValueError::new_err("Invalid product UUID"))?;

        let bom = commerce
            .bom()
            .create(stateset_core::CreateBom {
                name,
                product_id: prod_uuid,
                description,
                revision,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create BOM: {}", e)))?;

        Ok(bom.into())
    }

    /// Get a BOM by ID.
    fn get(&self, id: String) -> PyResult<Option<Bom>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let bom = commerce
            .bom()
            .get(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get BOM: {}", e)))?;

        Ok(bom.map(|b| b.into()))
    }

    /// List all BOMs.
    fn list(&self) -> PyResult<Vec<Bom>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let boms = commerce
            .bom()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list BOMs: {}", e)))?;

        Ok(boms.into_iter().map(|b| b.into()).collect())
    }

    /// Add a component to a BOM.
    #[pyo3(signature = (bom_id, name, quantity, component_sku=None, unit_of_measure=None))]
    fn add_component(
        &self,
        bom_id: String,
        name: String,
        quantity: f64,
        component_sku: Option<String>,
        unit_of_measure: Option<String>,
    ) -> PyResult<BomComponent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid = bom_id.parse().map_err(|_| PyValueError::new_err("Invalid BOM UUID"))?;

        let component = commerce
            .bom()
            .add_component(
                uuid,
                stateset_core::CreateBomComponent {
                    component_sku,
                    name,
                    quantity: decimal_from_f64(quantity, "quantity")?,
                    unit_of_measure,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add component: {}", e)))?;

        convert_output(component)
    }

    /// Get components for a BOM.
    fn get_components(&self, bom_id: String) -> PyResult<Vec<BomComponent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid = bom_id.parse().map_err(|_| PyValueError::new_err("Invalid BOM UUID"))?;

        let components = commerce
            .bom()
            .get_components(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get components: {}", e)))?;

        convert_outputs(components)
    }

    /// Activate a BOM.
    fn activate(&self, id: String) -> PyResult<Bom> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let bom = commerce
            .bom()
            .activate(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to activate BOM: {}", e)))?;

        Ok(bom.into())
    }

    /// Count BOMs.
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .bom()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count BOMs: {}", e)))?;

        Ok(count as u32)
    }

    /// Get a BOM by its BOM number.
    fn get_by_number(&self, bom_number: String) -> PyResult<Option<Bom>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bom = commerce
            .bom()
            .get_by_number(&bom_number)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get BOM by number: {}", e)))?;
        Ok(bom.map(Into::into))
    }

    /// Update a BOM's name, description, revision, or status.
    #[pyo3(signature = (id, name=None, description=None, revision=None, status=None, updated_by=None))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        description: Option<String>,
        revision: Option<String>,
        status: Option<String>,
        updated_by: Option<String>,
    ) -> PyResult<Bom> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid BOM UUID"))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::BomStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid BOM status: {s}")))
            })
            .transpose()?;
        let bom = commerce
            .bom()
            .update(
                uuid,
                stateset_core::UpdateBom {
                    name,
                    description,
                    revision,
                    status: parsed_status,
                    updated_by: parse_optional_uuid(updated_by.as_deref(), "updated_by")?,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update BOM: {}", e)))?;
        Ok(bom.into())
    }

    /// Delete a BOM by ID.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid BOM UUID"))?;
        commerce
            .bom()
            .delete(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete BOM: {}", e)))
    }

    /// Update an existing BOM component.
    #[pyo3(signature = (component_id, name, quantity, component_sku=None, unit_of_measure=None, position=None, notes=None))]
    fn update_component(
        &self,
        component_id: String,
        name: String,
        quantity: f64,
        component_sku: Option<String>,
        unit_of_measure: Option<String>,
        position: Option<String>,
        notes: Option<String>,
    ) -> PyResult<BomComponent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = component_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid BOM component UUID"))?;
        let component = commerce
            .bom()
            .update_component(
                uuid,
                stateset_core::CreateBomComponent {
                    component_sku,
                    name,
                    quantity: decimal_from_f64(quantity, "quantity")?,
                    unit_of_measure,
                    position,
                    notes,
                    ..Default::default()
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update BOM component: {}", e))
            })?;
        convert_output(component)
    }

    /// Remove a component from a BOM.
    fn remove_component(&self, component_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = component_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid BOM component UUID"))?;
        commerce
            .bom()
            .remove_component(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to remove BOM component: {}", e)))
    }

    /// List all BOMs belonging to a product.
    fn for_product(&self, product_id: String) -> PyResult<Vec<Bom>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let prod_id: stateset_core::ProductId =
            product_id.parse().map_err(|_| PyValueError::new_err("Invalid product UUID"))?;
        let boms = commerce.bom().for_product(prod_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list BOMs for product: {}", e))
        })?;
        Ok(boms.into_iter().map(Into::into).collect())
    }
}
