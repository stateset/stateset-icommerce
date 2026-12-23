//! Work Orders API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Work Orders API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WorkOrderStockInput {
    pub source_location_id: i32,
    pub output_location_id: i32,
    pub output_sku: String,
}
impl From<WorkOrderStockInput> for stateset_core::WorkOrderStock {
    fn from(value: WorkOrderStockInput) -> Self {
        Self {
            source_location_id: value.source_location_id,
            output_location_id: value.output_location_id,
            output_sku: value.output_sku,
        }
    }
}
impl From<stateset_core::WorkOrderStock> for WorkOrderStockInput {
    fn from(value: stateset_core::WorkOrderStock) -> Self {
        Self {
            source_location_id: value.source_location_id,
            output_location_id: value.output_location_id,
            output_sku: value.output_sku,
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateWorkOrderInput {
    pub stock: Option<WorkOrderStockInput>,
    pub quantity_to_build_exact: Option<String>,
    pub product_id: String,
    pub bom_id: Option<String>,
    pub quantity_to_build: Option<f64>,
    /// Anything other than a recognised priority uses the engine default (`normal`).
    #[napi(ts_type = "WorkOrderPriority")]
    pub priority: Option<String>,
    /// Planned start, as an RFC 3339 timestamp.
    pub scheduled_start: Option<String>,
    /// Planned end, as an RFC 3339 timestamp.
    pub scheduled_end: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WorkOrderOutput {
    pub stock: Option<WorkOrderStockInput>,
    pub quantity_to_build_exact: String,
    pub quantity_completed_exact: String,
    pub id: String,
    pub work_order_number: String,
    pub product_id: String,
    pub bom_id: Option<String>,
    #[napi(ts_type = "WorkOrderStatus")]
    pub status: String,
    #[napi(ts_type = "WorkOrderPriority")]
    pub priority: String,
    pub quantity_to_build: f64,
    pub quantity_completed: f64,
    /// Planned start, as an RFC 3339 timestamp.
    pub scheduled_start: Option<String>,
    /// Planned end, as an RFC 3339 timestamp.
    pub scheduled_end: Option<String>,
    pub version: i32,
    pub created_at: String,
    pub updated_at: String,
}

impl TryFrom<stateset_core::WorkOrder> for WorkOrderOutput {
    type Error = Error;

    fn try_from(wo: stateset_core::WorkOrder) -> Result<Self> {
        Ok(Self {
            stock: wo.stock.map(Into::into),
            quantity_to_build_exact: wo.quantity_to_build.to_string(),
            quantity_completed_exact: wo.quantity_completed.to_string(),
            id: wo.id.to_string(),
            work_order_number: wo.work_order_number,
            product_id: wo.product_id.to_string(),
            bom_id: wo.bom_id.map(|id| id.to_string()),
            status: format!("{}", wo.status),
            priority: format!("{}", wo.priority),
            quantity_to_build: to_f64_checked(
                wo.quantity_to_build,
                "work order quantity to build",
            )?,
            quantity_completed: to_f64_checked(
                wo.quantity_completed,
                "work order quantity completed",
            )?,
            scheduled_start: wo.scheduled_start.map(|at| at.to_rfc3339()),
            scheduled_end: wo.scheduled_end.map(|at| at.to_rfc3339()),
            version: wo.version,
            created_at: wo.created_at.to_rfc3339(),
            updated_at: wo.updated_at.to_rfc3339(),
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateWorkOrderTaskInput {
    pub sequence: Option<i32>,
    pub task_name: String,
    pub estimated_hours: Option<String>,
    pub assigned_to: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateWorkOrderTaskInput {
    pub sequence: Option<i32>,
    pub task_name: Option<String>,
    pub status: Option<String>,
    pub estimated_hours: Option<String>,
    pub actual_hours: Option<String>,
    pub assigned_to: Option<String>,
    /// RFC 3339 timestamp.
    pub started_at: Option<String>,
    /// RFC 3339 timestamp.
    pub completed_at: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WorkOrderTaskOutput {
    pub id: String,
    pub work_order_id: String,
    pub sequence: i32,
    pub task_name: String,
    pub status: String,
    pub estimated_hours: Option<String>,
    pub actual_hours: Option<String>,
    pub assigned_to: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::WorkOrderTask> for WorkOrderTaskOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct AddWorkOrderMaterialInput {
    pub component_id: Option<String>,
    pub component_sku: String,
    pub component_name: String,
    pub quantity: String,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct WorkOrderMaterialOutput {
    pub id: String,
    pub work_order_id: String,
    pub component_id: Option<String>,
    pub component_sku: String,
    pub component_name: String,
    pub reserved_quantity: String,
    pub consumed_quantity: String,
    pub inventory_reservation_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::WorkOrderMaterial> for WorkOrderMaterialOutput {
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

#[napi]
pub struct WorkOrders {
    pub(crate) commerce: Handle,
}

#[napi]
impl WorkOrders {
    #[napi]
    pub async fn create(&self, input: CreateWorkOrderInput) -> Result<WorkOrderOutput> {
        let commerce = self.commerce.get()?;

        let product_id = input
            .product_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid product UUID"))?;

        let bom_id = input
            .bom_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| coded(ErrCode::Validation, "Invalid BOM UUID"))?;

        let priority = input
            .priority
            .map(|p| match p.to_lowercase().as_str() {
                "low" => Ok(stateset_core::WorkOrderPriority::Low),
                "normal" => Ok(stateset_core::WorkOrderPriority::Normal),
                "high" => Ok(stateset_core::WorkOrderPriority::High),
                "urgent" => Ok(stateset_core::WorkOrderPriority::Urgent),
                _ => Err(unknown_variant(
                    "work order priority",
                    &p,
                    &["low", "normal", "high", "urgent"],
                )),
            })
            .transpose()?;

        let scheduled_start = parse_rfc3339_opt(input.scheduled_start, "scheduledStart")?;
        let scheduled_end = parse_rfc3339_opt(input.scheduled_end, "scheduledEnd")?;

        let wo = commerce
            .work_orders()
            .create(stateset_core::CreateWorkOrder {
                stock: input.stock.map(Into::into),
                product_id,
                bom_id,
                quantity_to_build: match input.quantity_to_build_exact {
                    Some(value) => value
                        .parse::<Decimal>()
                        .map_err(|_| coded(ErrCode::Validation, "Invalid exact build quantity"))?,
                    None => decimal_from_f64(
                        input.quantity_to_build.ok_or_else(|| {
                            coded(ErrCode::Validation, "Build quantity is required")
                        })?,
                        "work order quantity to build",
                    )?,
                },
                priority,
                scheduled_start,
                scheduled_end,
                notes: input.notes,
                ..Default::default()
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create work order", e))?;

        convert_output(wo)
    }

    /// Configure explicit stock routing for a planned work order.
    #[napi]
    pub async fn configure_stock(
        &self,
        id: String,
        stock: WorkOrderStockInput,
    ) -> Result<WorkOrderOutput> {
        let commerce = self.commerce.get()?;
        let id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid work order UUID"))?;
        convert_output(
            commerce
                .work_orders()
                .update(
                    id,
                    stateset_core::UpdateWorkOrder {
                        stock: Some(stock.into()),
                        ..Default::default()
                    },
                )
                .map_err(|e| wrap(ErrCode::Internal, "Failed to configure work order", e))?,
        )
    }

    /// Complete an exact decimal quantity without a floating-point conversion.
    #[napi]
    pub async fn complete_exact(
        &self,
        id: String,
        quantity_completed: String,
    ) -> Result<WorkOrderOutput> {
        let commerce = self.commerce.get()?;
        let id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid work order UUID"))?;
        let quantity = quantity_completed
            .parse::<Decimal>()
            .map_err(|_| coded(ErrCode::Validation, "Invalid completed quantity"))?;
        convert_output(
            commerce
                .work_orders()
                .complete(id, quantity)
                .map_err(|e| wrap(ErrCode::Internal, "Failed to complete work order", e))?,
        )
    }

    #[napi]
    pub async fn get(&self, id: String) -> Result<Option<WorkOrderOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let wo = commerce
            .work_orders()
            .get(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get work order", e))?;

        convert_optional_output(wo)
    }

    /// Get a work order by number
    #[napi]
    pub async fn get_by_number(
        &self,
        work_order_number: String,
    ) -> Result<Option<WorkOrderOutput>> {
        let commerce = self.commerce.get()?;
        let wo = commerce
            .work_orders()
            .get_by_number(&work_order_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get work order by number", e))?;
        convert_optional_output(wo)
    }

    /// Delete a work order
    #[napi]
    pub async fn delete(&self, id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "work_order_id")?;
        commerce
            .work_orders()
            .delete(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete work order", e))
    }

    /// List work orders, optionally filtered/paginated.
    ///
    /// Calling with no argument keeps the previous behaviour (server default page size).
    #[napi]
    pub async fn list(&self, filter: Option<WorkOrderFilterInput>) -> Result<Vec<WorkOrderOutput>> {
        let commerce = self.commerce.get()?;
        let filter = work_order_filter_from_input(filter)?;
        let orders = commerce
            .work_orders()
            .list(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list work orders", e))?;

        convert_outputs(orders)
    }

    /// List work orders for a product
    #[napi]
    pub async fn for_product(&self, product_id: String) -> Result<Vec<WorkOrderOutput>> {
        let commerce = self.commerce.get()?;
        let pid = stateset_core::ProductId::from(parse_uuid_str(&product_id, "product_id")?);
        let orders = commerce
            .work_orders()
            .for_product(pid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list work orders for product", e))?;
        convert_outputs(orders)
    }

    /// List work orders for a BOM
    #[napi]
    pub async fn for_bom(&self, bom_id: String) -> Result<Vec<WorkOrderOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&bom_id, "bom_id")?;
        let orders = commerce
            .work_orders()
            .for_bom(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list work orders for BOM", e))?;
        convert_outputs(orders)
    }

    #[napi]
    pub async fn start(&self, id: String) -> Result<WorkOrderOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let wo = commerce
            .work_orders()
            .start(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to start work order", e))?;

        convert_output(wo)
    }

    #[napi]
    pub async fn complete(
        &self,
        id: String,
        quantity_completed: Either<String, f64>,
    ) -> Result<WorkOrderOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let wo = commerce
            .work_orders()
            .complete(
                uuid,
                decimal_from_either(quantity_completed, "work order quantity completed")?,
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to complete work order", e))?;

        convert_output(wo)
    }

    /// Put a work order on hold
    #[napi]
    pub async fn hold(&self, id: String) -> Result<WorkOrderOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "work_order_id")?;
        let wo = commerce
            .work_orders()
            .hold(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to hold work order", e))?;
        convert_output(wo)
    }

    /// Resume a held work order
    #[napi]
    pub async fn resume(&self, id: String) -> Result<WorkOrderOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "work_order_id")?;
        let wo = commerce
            .work_orders()
            .resume(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to resume work order", e))?;
        convert_output(wo)
    }

    #[napi]
    pub async fn cancel(&self, id: String) -> Result<WorkOrderOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let wo = commerce
            .work_orders()
            .cancel(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel work order", e))?;

        convert_output(wo)
    }

    /// Add a task to a work order
    #[napi]
    pub async fn add_task(
        &self,
        work_order_id: String,
        input: CreateWorkOrderTaskInput,
    ) -> Result<WorkOrderTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&work_order_id, "work_order_id")?;
        let task = commerce
            .work_orders()
            .add_task(
                uuid,
                stateset_core::CreateWorkOrderTask {
                    sequence: input.sequence,
                    task_name: input.task_name,
                    estimated_hours: parse_optional_decimal_str(
                        input.estimated_hours,
                        "estimated_hours",
                    )?,
                    assigned_to: parse_optional_id::<uuid::Uuid>(input.assigned_to, "assigned_to")?,
                    notes: input.notes,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to add work order task", e))?;
        Ok(task.into())
    }

    /// Update a work order task
    #[napi]
    pub async fn update_task(
        &self,
        task_id: String,
        input: UpdateWorkOrderTaskInput,
    ) -> Result<WorkOrderTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&task_id, "task_id")?;
        let task = commerce
            .work_orders()
            .update_task(
                uuid,
                stateset_core::UpdateWorkOrderTask {
                    sequence: input.sequence,
                    task_name: input.task_name,
                    status: parse_optional_enum(input.status, "task status")?,
                    estimated_hours: parse_optional_decimal_str(
                        input.estimated_hours,
                        "estimated_hours",
                    )?,
                    actual_hours: parse_optional_decimal_str(input.actual_hours, "actual_hours")?,
                    assigned_to: parse_optional_id::<uuid::Uuid>(input.assigned_to, "assigned_to")?,
                    started_at: parse_optional_datetime(input.started_at, "started_at")?,
                    completed_at: parse_optional_datetime(input.completed_at, "completed_at")?,
                    notes: input.notes,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update work order task", e))?;
        Ok(task.into())
    }

    /// Remove a task from a work order
    #[napi]
    pub async fn remove_task(&self, task_id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&task_id, "task_id")?;
        commerce
            .work_orders()
            .remove_task(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to remove work order task", e))
    }

    /// Get tasks for a work order
    #[napi]
    pub async fn get_tasks(&self, work_order_id: String) -> Result<Vec<WorkOrderTaskOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&work_order_id, "work_order_id")?;
        let tasks = commerce
            .work_orders()
            .get_tasks(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get work order tasks", e))?;
        Ok(tasks.into_iter().map(Into::into).collect())
    }

    /// Start a work order task
    #[napi]
    pub async fn start_task(&self, task_id: String) -> Result<WorkOrderTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&task_id, "task_id")?;
        let task = commerce
            .work_orders()
            .start_task(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to start work order task", e))?;
        Ok(task.into())
    }

    /// Complete a work order task
    #[napi]
    pub async fn complete_task(
        &self,
        task_id: String,
        actual_hours: Option<String>,
    ) -> Result<WorkOrderTaskOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&task_id, "task_id")?;
        let hours = parse_optional_decimal_str(actual_hours, "actual_hours")?;
        let task = commerce
            .work_orders()
            .complete_task(uuid, hours)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to complete work order task", e))?;
        Ok(task.into())
    }

    /// Add a material requirement to a work order
    #[napi]
    pub async fn add_material(
        &self,
        work_order_id: String,
        input: AddWorkOrderMaterialInput,
    ) -> Result<WorkOrderMaterialOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&work_order_id, "work_order_id")?;
        let material = commerce
            .work_orders()
            .add_material(
                uuid,
                stateset_core::AddWorkOrderMaterial {
                    component_id: parse_optional_id::<uuid::Uuid>(
                        input.component_id,
                        "component_id",
                    )?,
                    component_sku: input.component_sku,
                    component_name: input.component_name,
                    quantity: parse_decimal_str(&input.quantity, "quantity")?,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to add work order material", e))?;
        Ok(material.into())
    }

    /// Consume material on a work order
    #[napi]
    pub async fn consume_material(
        &self,
        material_id: String,
        quantity: String,
    ) -> Result<WorkOrderMaterialOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&material_id, "material_id")?;
        let qty = parse_decimal_str(&quantity, "quantity")?;
        let material = commerce
            .work_orders()
            .consume_material(uuid, qty)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to consume work order material", e))?;
        Ok(material.into())
    }

    /// Get materials for a work order
    #[napi]
    pub async fn get_materials(
        &self,
        work_order_id: String,
    ) -> Result<Vec<WorkOrderMaterialOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&work_order_id, "work_order_id")?;
        let materials = commerce
            .work_orders()
            .get_materials(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get work order materials", e))?;
        Ok(materials.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn count(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .work_orders()
            .count(Default::default())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count work orders", e))?;

        Ok(count as u32)
    }
}
