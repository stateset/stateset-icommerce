#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Work Order Types
// ============================================================================

/// Work order data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WorkOrder {
    #[pyo3(get)]
    pub(crate) source_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) output_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) output_sku: Option<String>,
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) work_order_number: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) bom_id: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) priority: String,
    #[pyo3(get)]
    pub(crate) quantity_to_build: f64,
    #[pyo3(get)]
    pub(crate) quantity_completed: f64,
    #[pyo3(get)]
    pub(crate) version: i32,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl WorkOrder {
    fn __repr__(&self) -> String {
        format!(
            "WorkOrder(number='{}', status='{}', qty={}/{})",
            self.work_order_number, self.status, self.quantity_completed, self.quantity_to_build
        )
    }
}

impl TryFrom<stateset_core::WorkOrder> for WorkOrder {
    type Error = PyErr;

    fn try_from(wo: stateset_core::WorkOrder) -> PyResult<Self> {
        Ok(Self {
            source_location_id: wo.stock.as_ref().map(|v| v.source_location_id),
            output_location_id: wo.stock.as_ref().map(|v| v.output_location_id),
            output_sku: wo.stock.as_ref().map(|v| v.output_sku.clone()),
            id: wo.id.to_string(),
            work_order_number: wo.work_order_number,
            product_id: wo.product_id.to_string(),
            bom_id: wo.bom_id.map(|id| id.to_string()),
            status: format!("{}", wo.status),
            priority: format!("{}", wo.priority),
            quantity_to_build: to_f64_result(wo.quantity_to_build, "work order quantity to build")?,
            quantity_completed: to_f64_result(
                wo.quantity_completed,
                "work order quantity completed",
            )?,
            version: wo.version,
            created_at: wo.created_at.to_rfc3339(),
            updated_at: wo.updated_at.to_rfc3339(),
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WorkOrderTask {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) work_order_id: String,
    #[pyo3(get)]
    pub(crate) sequence: i32,
    #[pyo3(get)]
    pub(crate) task_name: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) estimated_hours: Option<String>,
    #[pyo3(get)]
    pub(crate) actual_hours: Option<String>,
    #[pyo3(get)]
    pub(crate) assigned_to: Option<String>,
    #[pyo3(get)]
    pub(crate) started_at: Option<String>,
    #[pyo3(get)]
    pub(crate) completed_at: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::WorkOrderTask> for WorkOrderTask {
    fn from(t: stateset_core::WorkOrderTask) -> Self {
        Self {
            id: t.id.to_string(),
            work_order_id: t.work_order_id.to_string(),
            sequence: t.sequence,
            task_name: t.task_name,
            status: t.status.to_string(),
            estimated_hours: t.estimated_hours.map(|h| h.to_string()),
            actual_hours: t.actual_hours.map(|h| h.to_string()),
            assigned_to: t.assigned_to.map(|id| id.to_string()),
            started_at: t.started_at.map(|dt| dt.to_rfc3339()),
            completed_at: t.completed_at.map(|dt| dt.to_rfc3339()),
            notes: t.notes,
            created_at: t.created_at.to_rfc3339(),
            updated_at: t.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WorkOrderMaterial {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) work_order_id: String,
    #[pyo3(get)]
    pub(crate) component_id: Option<String>,
    #[pyo3(get)]
    pub(crate) component_sku: String,
    #[pyo3(get)]
    pub(crate) component_name: String,
    #[pyo3(get)]
    pub(crate) reserved_quantity: String,
    #[pyo3(get)]
    pub(crate) consumed_quantity: String,
    #[pyo3(get)]
    pub(crate) inventory_reservation_id: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::WorkOrderMaterial> for WorkOrderMaterial {
    fn from(m: stateset_core::WorkOrderMaterial) -> Self {
        Self {
            id: m.id.to_string(),
            work_order_id: m.work_order_id.to_string(),
            component_id: m.component_id.map(|id| id.to_string()),
            component_sku: m.component_sku,
            component_name: m.component_name,
            reserved_quantity: m.reserved_quantity.to_string(),
            consumed_quantity: m.consumed_quantity.to_string(),
            inventory_reservation_id: m.inventory_reservation_id.map(|id| id.to_string()),
            created_at: m.created_at.to_rfc3339(),
            updated_at: m.updated_at.to_rfc3339(),
        }
    }
}

// ============================================================================
// Work Orders API
// ============================================================================

/// Work order management operations.
#[pyclass]
pub struct WorkOrders {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl WorkOrders {
    /// Create a new work order.
    #[pyo3(signature = (product_id, quantity_to_build, bom_id=None, priority=None, notes=None, source_location_id=None, output_location_id=None, output_sku=None))]
    fn create(
        &self,
        product_id: String,
        quantity_to_build: f64,
        bom_id: Option<String>,
        priority: Option<String>,
        notes: Option<String>,
        source_location_id: Option<i32>,
        output_location_id: Option<i32>,
        output_sku: Option<String>,
    ) -> PyResult<WorkOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let prod_uuid =
            product_id.parse().map_err(|_| PyValueError::new_err("Invalid product UUID"))?;

        let bom_uuid = bom_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid BOM UUID"))?;

        let prio = priority
            .as_deref()
            .map(|p| match p.to_lowercase().as_str() {
                "low" => Ok(stateset_core::WorkOrderPriority::Low),
                "normal" => Ok(stateset_core::WorkOrderPriority::Normal),
                "high" => Ok(stateset_core::WorkOrderPriority::High),
                "urgent" => Ok(stateset_core::WorkOrderPriority::Urgent),
                other => {
                    Err(unknown_variant("priority", other, &["low", "normal", "high", "urgent"]))
                }
            })
            .transpose()?;

        let wo = commerce
            .work_orders()
            .create(stateset_core::CreateWorkOrder {
                stock: match (source_location_id, output_location_id, output_sku) {
                    (None, None, None) => None,
                    (Some(source_location_id), Some(output_location_id), Some(output_sku)) => Some(stateset_core::WorkOrderStock { source_location_id, output_location_id, output_sku }),
                    _ => return Err(PyValueError::new_err("Provide source_location_id, output_location_id, and output_sku together")),
                },
                product_id: prod_uuid,
                bom_id: bom_uuid,
                quantity_to_build: decimal_from_f64(quantity_to_build, "quantity_to_build")?,
                priority: prio,
                notes,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create work order: {}", e)))?;

        convert_output(wo)
    }

    /// Get a work order by ID.
    fn get(&self, id: String) -> PyResult<Option<WorkOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let wo = commerce
            .work_orders()
            .get(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get work order: {}", e)))?;

        convert_optional_output(wo)
    }

    /// Get a work order by number.
    fn get_by_number(&self, work_order_number: String) -> PyResult<Option<WorkOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let wo = commerce
            .work_orders()
            .get_by_number(&work_order_number)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get work order: {}", e)))?;
        convert_optional_output(wo)
    }

    /// Delete a work order by ID.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "work_order_id")?;
        commerce
            .work_orders()
            .delete(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete work order: {}", e)))
    }

    /// List work orders with optional filtering and pagination.
    #[pyo3(signature = (
        product_id=None,
        bom_id=None,
        status=None,
        priority=None,
        assigned_to=None,
        work_center_id=None,
        overdue_only=None,
        limit=None,
        offset=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn list(
        &self,
        product_id: Option<String>,
        bom_id: Option<String>,
        status: Option<String>,
        priority: Option<String>,
        assigned_to: Option<String>,
        work_center_id: Option<String>,
        overdue_only: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<WorkOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let filter = stateset_core::WorkOrderFilter {
            product_id: parse_uuid_arg(product_id.as_deref(), "product_id")?
                .map(stateset_core::ProductId::from),
            bom_id: parse_uuid_arg(bom_id.as_deref(), "bom_id")?,
            status: status
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::WorkOrderStatus>().map_err(|_| {
                        PyValueError::new_err(format!("Invalid work order status: {s}"))
                    })
                })
                .transpose()?,
            priority: priority
                .as_deref()
                .map(|s| {
                    s.parse::<stateset_core::WorkOrderPriority>().map_err(|_| {
                        PyValueError::new_err(format!("Invalid work order priority: {s}"))
                    })
                })
                .transpose()?,
            assigned_to: parse_uuid_arg(assigned_to.as_deref(), "assigned_to")?,
            work_center_id,
            overdue_only,
            limit,
            offset,
            after_cursor: None,
        };

        let wos = commerce
            .work_orders()
            .list(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list work orders: {}", e)))?;

        convert_outputs(wos)
    }

    /// List work orders for a product.
    fn for_product(&self, product_id: String) -> PyResult<Vec<WorkOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let pid = stateset_core::ProductId::from(parse_uuid_str(&product_id, "product_id")?);
        let wos = commerce
            .work_orders()
            .for_product(pid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list work orders: {}", e)))?;
        convert_outputs(wos)
    }

    /// List work orders for a BOM.
    fn for_bom(&self, bom_id: String) -> PyResult<Vec<WorkOrder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&bom_id, "bom_id")?;
        let wos = commerce
            .work_orders()
            .for_bom(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list work orders: {}", e)))?;
        convert_outputs(wos)
    }

    /// Start a work order.
    fn start(&self, id: String) -> PyResult<WorkOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let wo = commerce
            .work_orders()
            .start(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to start work order: {}", e)))?;

        convert_output(wo)
    }

    /// Complete a work order.
    fn complete(&self, id: String, quantity_completed: f64) -> PyResult<WorkOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let wo = commerce
            .work_orders()
            .complete(uuid, decimal_from_f64(quantity_completed, "quantity_completed")?)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to complete work order: {}", e))
            })?;

        convert_output(wo)
    }

    /// Put a work order on hold.
    fn hold(&self, id: String) -> PyResult<WorkOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "work_order_id")?;
        let wo = commerce
            .work_orders()
            .hold(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to hold work order: {}", e)))?;
        convert_output(wo)
    }

    /// Resume a held work order.
    fn resume(&self, id: String) -> PyResult<WorkOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "work_order_id")?;
        let wo = commerce
            .work_orders()
            .resume(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to resume work order: {}", e)))?;
        convert_output(wo)
    }

    /// Cancel a work order.
    fn cancel(&self, id: String) -> PyResult<WorkOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let wo = commerce
            .work_orders()
            .cancel(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to cancel work order: {}", e)))?;

        convert_output(wo)
    }

    /// Add a task to a work order.
    #[pyo3(signature = (work_order_id, task_name, sequence=None, estimated_hours=None, assigned_to=None, notes=None))]
    fn add_task(
        &self,
        work_order_id: String,
        task_name: String,
        sequence: Option<i32>,
        estimated_hours: Option<String>,
        assigned_to: Option<String>,
        notes: Option<String>,
    ) -> PyResult<WorkOrderTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&work_order_id, "work_order_id")?;
        let task = commerce
            .work_orders()
            .add_task(
                uuid,
                stateset_core::CreateWorkOrderTask {
                    sequence,
                    task_name,
                    estimated_hours: parse_optional_decimal_py(estimated_hours, "estimated_hours")?,
                    assigned_to: parse_optional_uuid_py(assigned_to, "assigned_to")?,
                    notes,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to add work order task: {}", e))
            })?;
        Ok(task.into())
    }

    /// Update a work order task.
    #[pyo3(signature = (
        task_id,
        sequence=None,
        task_name=None,
        status=None,
        estimated_hours=None,
        actual_hours=None,
        assigned_to=None,
        started_at=None,
        completed_at=None,
        notes=None,
    ))]
    fn update_task(
        &self,
        task_id: String,
        sequence: Option<i32>,
        task_name: Option<String>,
        status: Option<String>,
        estimated_hours: Option<String>,
        actual_hours: Option<String>,
        assigned_to: Option<String>,
        started_at: Option<String>,
        completed_at: Option<String>,
        notes: Option<String>,
    ) -> PyResult<WorkOrderTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&task_id, "task_id")?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::TaskStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid task status: {s}")))
            })
            .transpose()?;
        let task = commerce
            .work_orders()
            .update_task(
                uuid,
                stateset_core::UpdateWorkOrderTask {
                    sequence,
                    task_name,
                    status: parsed_status,
                    estimated_hours: parse_optional_decimal_py(estimated_hours, "estimated_hours")?,
                    actual_hours: parse_optional_decimal_py(actual_hours, "actual_hours")?,
                    assigned_to: parse_optional_uuid_py(assigned_to, "assigned_to")?,
                    started_at: parse_optional_datetime(started_at.as_deref(), "started_at")?,
                    completed_at: parse_optional_datetime(completed_at.as_deref(), "completed_at")?,
                    notes,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update work order task: {}", e))
            })?;
        Ok(task.into())
    }

    /// Remove a task from a work order.
    fn remove_task(&self, task_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&task_id, "task_id")?;
        commerce.work_orders().remove_task(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to remove work order task: {}", e))
        })
    }

    /// Get tasks for a work order.
    fn get_tasks(&self, work_order_id: String) -> PyResult<Vec<WorkOrderTask>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&work_order_id, "work_order_id")?;
        let tasks = commerce
            .work_orders()
            .get_tasks(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get tasks: {}", e)))?;
        Ok(tasks.into_iter().map(Into::into).collect())
    }

    /// Start a work order task.
    fn start_task(&self, task_id: String) -> PyResult<WorkOrderTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&task_id, "task_id")?;
        let task = commerce
            .work_orders()
            .start_task(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to start task: {}", e)))?;
        Ok(task.into())
    }

    /// Complete a work order task.
    #[pyo3(signature = (task_id, actual_hours=None))]
    fn complete_task(
        &self,
        task_id: String,
        actual_hours: Option<String>,
    ) -> PyResult<WorkOrderTask> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&task_id, "task_id")?;
        let hours = parse_optional_decimal_py(actual_hours, "actual_hours")?;
        let task = commerce
            .work_orders()
            .complete_task(uuid, hours)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to complete task: {}", e)))?;
        Ok(task.into())
    }

    /// Add a material requirement to a work order.
    #[pyo3(signature = (work_order_id, component_sku, component_name, quantity, component_id=None))]
    fn add_material(
        &self,
        work_order_id: String,
        component_sku: String,
        component_name: String,
        quantity: String,
        component_id: Option<String>,
    ) -> PyResult<WorkOrderMaterial> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&work_order_id, "work_order_id")?;
        let material = commerce
            .work_orders()
            .add_material(
                uuid,
                stateset_core::AddWorkOrderMaterial {
                    component_id: parse_optional_uuid_py(component_id, "component_id")?,
                    component_sku,
                    component_name,
                    quantity: parse_decimal_py(&quantity, "quantity")?,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add material: {}", e)))?;
        Ok(material.into())
    }

    /// Consume material on a work order.
    fn consume_material(
        &self,
        material_id: String,
        quantity: String,
    ) -> PyResult<WorkOrderMaterial> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&material_id, "material_id")?;
        let qty = parse_decimal_py(&quantity, "quantity")?;
        let material = commerce
            .work_orders()
            .consume_material(uuid, qty)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to consume material: {}", e)))?;
        Ok(material.into())
    }

    /// Get materials for a work order.
    fn get_materials(&self, work_order_id: String) -> PyResult<Vec<WorkOrderMaterial>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&work_order_id, "work_order_id")?;
        let materials = commerce
            .work_orders()
            .get_materials(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get materials: {}", e)))?;
        Ok(materials.into_iter().map(Into::into).collect())
    }

    /// Count work orders.
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .work_orders()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count work orders: {}", e)))?;

        Ok(count as u32)
    }

    /// Update a work order.
    #[pyo3(signature = (
        id,
        work_center_id=None,
        assigned_to=None,
        status=None,
        priority=None,
        quantity_to_build=None,
        quantity_completed=None,
        scheduled_start=None,
        scheduled_end=None,
        actual_start=None,
        actual_end=None,
        notes=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn update(
        &self,
        id: String,
        work_center_id: Option<String>,
        assigned_to: Option<String>,
        status: Option<String>,
        priority: Option<String>,
        quantity_to_build: Option<f64>,
        quantity_completed: Option<f64>,
        scheduled_start: Option<String>,
        scheduled_end: Option<String>,
        actual_start: Option<String>,
        actual_end: Option<String>,
        notes: Option<String>,
    ) -> PyResult<WorkOrder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::WorkOrderStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid work order status: {s}")))
            })
            .transpose()?;
        let parsed_priority = priority
            .as_deref()
            .map(|p| {
                p.parse::<stateset_core::WorkOrderPriority>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid work order priority: {p}")))
            })
            .transpose()?;

        let wo = commerce
            .work_orders()
            .update(
                uuid,
                stateset_core::UpdateWorkOrder {
                    stock: None,
                    work_center_id,
                    assigned_to: parse_optional_uuid(assigned_to.as_deref(), "assigned_to")?,
                    status: parsed_status,
                    priority: parsed_priority,
                    quantity_to_build: optional_decimal_from_f64(
                        quantity_to_build,
                        "quantity_to_build",
                    )?,
                    quantity_completed: optional_decimal_from_f64(
                        quantity_completed,
                        "quantity_completed",
                    )?,
                    scheduled_start: parse_optional_datetime(
                        scheduled_start.as_deref(),
                        "scheduled_start",
                    )?,
                    scheduled_end: parse_optional_datetime(
                        scheduled_end.as_deref(),
                        "scheduled_end",
                    )?,
                    actual_start: parse_optional_datetime(actual_start.as_deref(), "actual_start")?,
                    actual_end: parse_optional_datetime(actual_end.as_deref(), "actual_end")?,
                    notes,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update work order: {}", e)))?;

        convert_output(wo)
    }
}
