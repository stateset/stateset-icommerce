#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Receiving Types
// ============================================================================

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Receipt {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) receipt_number: String,
    #[pyo3(get)]
    pub(crate) receipt_type: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) supplier_id: Option<String>,
    #[pyo3(get)]
    pub(crate) warehouse_id: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::Receipt> for Receipt {
    fn from(r: stateset_core::Receipt) -> Self {
        Self {
            id: r.id.to_string(),
            receipt_number: r.receipt_number,
            receipt_type: format!("{:?}", r.receipt_type),
            status: format!("{:?}", r.status),
            reference_id: r.reference_id.map(|id| id.to_string()),
            supplier_id: r.supplier_id.map(|id| id.to_string()),
            warehouse_id: r.warehouse_id.to_string(),
            created_at: r.created_at.to_rfc3339(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ReceiptLine {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) receipt_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) expected_quantity: f64,
    #[pyo3(get)]
    pub(crate) received_quantity: f64,
    #[pyo3(get)]
    pub(crate) unit_cost: Option<f64>,
    #[pyo3(get)]
    pub(crate) unit_cost_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
}

impl TryFrom<stateset_core::ReceiptItem> for ReceiptLine {
    type Error = PyErr;

    fn try_from(l: stateset_core::ReceiptItem) -> PyResult<Self> {
        let unit_cost_exact = l.unit_cost.map(|value| value.to_string());
        Ok(Self {
            id: l.id.to_string(),
            receipt_id: l.receipt_id.to_string(),
            sku: l.sku,
            expected_quantity: to_f64_result(
                l.expected_quantity,
                "receipt line expected quantity",
            )?,
            received_quantity: to_f64_result(
                l.received_quantity,
                "receipt line received quantity",
            )?,
            unit_cost: optional_to_f64_result(l.unit_cost, "receipt line unit cost")?,
            unit_cost_exact,
            status: format!("{:?}", l.status),
        })
    }
}

// ============================================================================
// Receiving API
// ============================================================================

#[pyclass]
pub struct ReceivingApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl ReceivingApi {
    #[pyo3(signature = (warehouse_id, supplier_id=None))]
    fn create_receipt(
        &self,
        warehouse_id: String,
        supplier_id: Option<String>,
    ) -> PyResult<Receipt> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let wh_id: i32 =
            warehouse_id.parse().map_err(|_| PyValueError::new_err("Invalid warehouse ID"))?;
        let sup_uuid = parse_optional_uuid(supplier_id.as_deref(), "supplier_id")?;
        let receipt = commerce
            .receiving()
            .create_receipt(stateset_core::CreateReceipt {
                warehouse_id: wh_id,
                supplier_id: sup_uuid,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipt.into())
    }

    fn get_receipt(&self, id: String) -> PyResult<Option<Receipt>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let receipt = commerce
            .receiving()
            .get_receipt(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipt.map(|r| r.into()))
    }

    fn list_receipts(&self) -> PyResult<Vec<Receipt>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let receipts = commerce
            .receiving()
            .list_receipts(Default::default())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipts.into_iter().map(|r| r.into()).collect())
    }

    fn get_receipt_items(&self, receipt_id: String) -> PyResult<Vec<ReceiptLine>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = receipt_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let items = commerce
            .receiving()
            .get_receipt_items(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(items)
    }

    fn complete_receiving(&self, id: String) -> PyResult<Receipt> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let receipt = commerce
            .receiving()
            .complete_receiving(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipt.into())
    }

    /// Get a receipt by its receipt number.
    fn get_receipt_by_number(&self, number: String) -> PyResult<Option<Receipt>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let receipt = commerce
            .receiving()
            .get_receipt_by_number(&number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipt.map(Into::into))
    }

    /// Create a receipt from an existing purchase order.
    fn create_receipt_from_po(&self, po_id: String, warehouse_id: i32) -> PyResult<Receipt> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            po_id.parse().map_err(|_| PyValueError::new_err("Invalid purchase order UUID"))?;
        let receipt = commerce
            .receiving()
            .create_receipt_from_po(uuid, warehouse_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipt.into())
    }

    /// Start receiving goods against a receipt.
    fn start_receiving(&self, id: String) -> PyResult<Receipt> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let receipt = commerce
            .receiving()
            .start_receiving(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipt.into())
    }

    /// Record received quantities for receipt line items.
    #[pyo3(signature = (receipt_id, items, receiving_location_id=None, received_by=None))]
    fn receive_items(
        &self,
        receipt_id: String,
        items: Vec<ReceiveItemLineInput>,
        receiving_location_id: Option<i32>,
        received_by: Option<String>,
    ) -> PyResult<Receipt> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rec_uuid: uuid::Uuid =
            receipt_id.parse().map_err(|_| PyValueError::new_err("Invalid receipt UUID"))?;
        let parsed_items = items
            .into_iter()
            .map(|item| {
                let item_id = item
                    .receipt_item_id
                    .parse()
                    .map_err(|_| PyValueError::new_err("Invalid receipt_item_id UUID"))?;
                Ok(stateset_core::ReceiveItemLine {
                    receipt_item_id: item_id,
                    quantity_received: decimal_from_f64(
                        item.quantity_received,
                        "quantity_received",
                    )?,
                    quantity_rejected: optional_decimal_from_f64(
                        item.quantity_rejected,
                        "quantity_rejected",
                    )?,
                    rejection_reason: item.rejection_reason,
                    lot_number: item.lot_number,
                    serial_numbers: item.serial_numbers,
                    expiration_date: parse_optional_datetime(
                        item.expiration_date.as_deref(),
                        "expiration_date",
                    )?,
                    notes: item.notes,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let receipt = commerce
            .receiving()
            .receive_items(stateset_core::ReceiveItems {
                receipt_id: rec_uuid,
                items: parsed_items,
                receiving_location_id,
                received_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipt.into())
    }

    /// Cancel a receipt.
    fn cancel_receipt(&self, id: String) -> PyResult<Receipt> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let receipt = commerce
            .receiving()
            .cancel_receipt(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipt.into())
    }

    /// Count receipts matching optional filters.
    #[pyo3(signature = (warehouse_id=None, supplier_id=None, status=None))]
    fn count_receipts(
        &self,
        warehouse_id: Option<i32>,
        supplier_id: Option<String>,
        status: Option<String>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::ReceiptStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid receipt status: {s}")))
            })
            .transpose()?;
        let count = commerce
            .receiving()
            .count_receipts(stateset_core::ReceiptFilter {
                warehouse_id,
                supplier_id: parse_optional_uuid(supplier_id.as_deref(), "supplier_id")?,
                status: parsed_status,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(count as u32)
    }

    /// Create a put-away task for received goods.
    #[pyo3(signature = (receipt_id, receipt_item_id, sku, to_location_id, quantity, from_location_id=None, lot_id=None, assigned_to=None, notes=None))]
    #[allow(clippy::too_many_arguments)]
    fn create_put_away(
        &self,
        receipt_id: String,
        receipt_item_id: String,
        sku: String,
        to_location_id: i32,
        quantity: f64,
        from_location_id: Option<i32>,
        lot_id: Option<String>,
        assigned_to: Option<String>,
        notes: Option<String>,
    ) -> PyResult<PutAway> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rec_uuid: uuid::Uuid =
            receipt_id.parse().map_err(|_| PyValueError::new_err("Invalid receipt UUID"))?;
        let item_uuid: uuid::Uuid = receipt_item_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid receipt_item_id UUID"))?;
        let pa = commerce
            .receiving()
            .create_put_away(stateset_core::CreatePutAway {
                receipt_id: rec_uuid,
                receipt_item_id: item_uuid,
                sku,
                from_location_id,
                to_location_id,
                quantity: decimal_from_f64(quantity, "quantity")?,
                lot_id: parse_optional_uuid(lot_id.as_deref(), "lot_id")?,
                assigned_to,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(pa)
    }

    /// Get a put-away task by ID.
    fn get_put_away(&self, id: String) -> PyResult<Option<PutAway>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let pa = commerce
            .receiving()
            .get_put_away(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(pa)
    }

    /// List put-away tasks with optional filtering.
    #[pyo3(signature = (receipt_id=None, warehouse_id=None, status=None, assigned_to=None, limit=None, offset=None))]
    fn list_put_aways(
        &self,
        receipt_id: Option<String>,
        warehouse_id: Option<i32>,
        status: Option<String>,
        assigned_to: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<PutAway>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::PutAwayStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid put-away status: {s}")))
            })
            .transpose()?;
        let items = commerce
            .receiving()
            .list_put_aways(stateset_core::PutAwayFilter {
                receipt_id: parse_optional_uuid(receipt_id.as_deref(), "receipt_id")?,
                warehouse_id,
                status: parsed_status,
                assigned_to,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(items)
    }

    /// Assign a put-away task to an operator.
    fn assign_put_away(&self, id: String, assigned_to: String) -> PyResult<PutAway> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let pa = commerce
            .receiving()
            .assign_put_away(uuid, &assigned_to)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(pa)
    }

    /// Start a put-away task.
    fn start_put_away(&self, id: String) -> PyResult<PutAway> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let pa = commerce
            .receiving()
            .start_put_away(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(pa)
    }

    /// Complete a put-away task.
    #[pyo3(signature = (put_away_id, actual_location_id=None, completed_by=None, notes=None))]
    fn complete_put_away(
        &self,
        put_away_id: String,
        actual_location_id: Option<i32>,
        completed_by: Option<String>,
        notes: Option<String>,
    ) -> PyResult<PutAway> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            put_away_id.parse().map_err(|_| PyValueError::new_err("Invalid put_away_id UUID"))?;
        let pa = commerce
            .receiving()
            .complete_put_away(stateset_core::CompletePutAway {
                put_away_id: uuid,
                actual_location_id,
                completed_by,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(pa)
    }

    /// Cancel a put-away task.
    fn cancel_put_away(&self, id: String) -> PyResult<PutAway> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let pa = commerce
            .receiving()
            .cancel_put_away(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(pa)
    }

    /// Update receipt metadata (carrier, tracking number, expected date, notes).
    #[pyo3(signature = (id, carrier=None, tracking_number=None, expected_date=None, notes=None))]
    fn update_receipt(
        &self,
        id: String,
        carrier: Option<String>,
        tracking_number: Option<String>,
        expected_date: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Receipt> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let receipt = commerce
            .receiving()
            .update_receipt(
                uuid,
                stateset_core::UpdateReceipt {
                    carrier,
                    tracking_number,
                    expected_date: parse_optional_datetime(
                        expected_date.as_deref(),
                        "expected_date",
                    )?,
                    notes,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipt.into())
    }

    /// Delete a draft/expected receipt.
    fn delete_receipt(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce
            .receiving()
            .delete_receipt(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Get pending put-away tasks for a receipt.
    fn get_pending_put_aways(&self, receipt_id: String) -> PyResult<Vec<PutAway>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            receipt_id.parse().map_err(|_| PyValueError::new_err("Invalid receipt UUID"))?;
        let items = commerce
            .receiving()
            .get_pending_put_aways(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(items)
    }

    /// Count put-away tasks matching optional filters.
    #[pyo3(signature = (receipt_id=None, warehouse_id=None, status=None, assigned_to=None))]
    fn count_put_aways(
        &self,
        receipt_id: Option<String>,
        warehouse_id: Option<i32>,
        status: Option<String>,
        assigned_to: Option<String>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::PutAwayStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid put-away status: {s}")))
            })
            .transpose()?;
        let count = commerce
            .receiving()
            .count_put_aways(stateset_core::PutAwayFilter {
                receipt_id: parse_optional_uuid(receipt_id.as_deref(), "receipt_id")?,
                warehouse_id,
                status: parsed_status,
                assigned_to,
                limit: None,
                offset: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Create multiple receipts in a single batch.
    fn create_receipts_batch(
        &self,
        inputs: Vec<CreateReceiptInput>,
    ) -> PyResult<ReceiptBatchResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let core_inputs: Vec<stateset_core::CreateReceipt> = inputs
            .into_iter()
            .map(|i| {
                let receipt_type = match i.receipt_type.as_deref() {
                    Some(t) => t
                        .parse::<stateset_core::ReceiptType>()
                        .map_err(|_| PyValueError::new_err(format!("Invalid receipt_type: {t}")))?,
                    None => stateset_core::ReceiptType::PurchaseOrder,
                };
                let items = i
                    .items
                    .unwrap_or_default()
                    .into_iter()
                    .map(|item| {
                        Ok(stateset_core::CreateReceiptItem {
                            sku: item.sku,
                            description: item.description,
                            po_line_id: parse_optional_uuid(
                                item.po_line_id.as_deref(),
                                "po_line_id",
                            )?,
                            expected_quantity: parse_decimal_py(
                                &item.expected_quantity,
                                "expected_quantity",
                            )?,
                            unit_cost: parse_optional_decimal_py(item.unit_cost, "unit_cost")?,
                            lot_number: item.lot_number,
                            expiration_date: parse_optional_datetime(
                                item.expiration_date.as_deref(),
                                "expiration_date",
                            )?,
                            notes: item.notes,
                        })
                    })
                    .collect::<PyResult<Vec<_>>>()?;
                Ok(stateset_core::CreateReceipt {
                    receipt_number: i.receipt_number,
                    receipt_type,
                    reference_type: i.reference_type,
                    reference_id: parse_optional_uuid(i.reference_id.as_deref(), "reference_id")?,
                    supplier_id: parse_optional_uuid(i.supplier_id.as_deref(), "supplier_id")?,
                    warehouse_id: i.warehouse_id,
                    carrier: i.carrier,
                    tracking_number: i.tracking_number,
                    expected_date: parse_optional_datetime(
                        i.expected_date.as_deref(),
                        "expected_date",
                    )?,
                    notes: i.notes,
                    created_by: i.created_by,
                    items,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let batch = commerce
            .receiving()
            .create_receipts_batch(core_inputs)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(ReceiptBatchResult {
            succeeded: batch.succeeded.into_iter().map(Into::into).collect(),
            failed: batch
                .failed
                .into_iter()
                .map(|err| ReceiptBatchError {
                    index: u32::try_from(err.index).unwrap_or(u32::MAX),
                    id: err.id,
                    error: err.error,
                })
                .collect(),
            total_attempted: u32::try_from(batch.total_attempted).unwrap_or(u32::MAX),
            success_count: u32::try_from(batch.success_count).unwrap_or(u32::MAX),
            failure_count: u32::try_from(batch.failure_count).unwrap_or(u32::MAX),
        })
    }

    /// Fetch multiple receipts by ID in a single batch query.
    fn get_receipts_batch(&self, ids: Vec<String>) -> PyResult<Vec<Receipt>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuids = parse_id_list(&ids, "receipt_id")?;
        let receipts = commerce
            .receiving()
            .get_receipts_batch(uuids)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(receipts.into_iter().map(Into::into).collect())
    }
}

/// Input line item for creating a receipt inside `create_receipts_batch`.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateReceiptItemInput {
    #[pyo3(get, set)]
    pub(crate) sku: String,
    #[pyo3(get, set)]
    pub(crate) expected_quantity: String,
    #[pyo3(get, set)]
    pub(crate) description: Option<String>,
    #[pyo3(get, set)]
    pub(crate) po_line_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) unit_cost: Option<String>,
    #[pyo3(get, set)]
    pub(crate) lot_number: Option<String>,
    #[pyo3(get, set)]
    pub(crate) expiration_date: Option<String>,
    #[pyo3(get, set)]
    pub(crate) notes: Option<String>,
}

#[pymethods]
impl CreateReceiptItemInput {
    #[new]
    #[pyo3(signature = (
        sku,
        expected_quantity,
        description=None,
        po_line_id=None,
        unit_cost=None,
        lot_number=None,
        expiration_date=None,
        notes=None
    ))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        sku: String,
        expected_quantity: String,
        description: Option<String>,
        po_line_id: Option<String>,
        unit_cost: Option<String>,
        lot_number: Option<String>,
        expiration_date: Option<String>,
        notes: Option<String>,
    ) -> Self {
        Self {
            sku,
            expected_quantity,
            description,
            po_line_id,
            unit_cost,
            lot_number,
            expiration_date,
            notes,
        }
    }
}

/// Input for creating a receipt inside `create_receipts_batch`.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateReceiptInput {
    #[pyo3(get, set)]
    pub(crate) warehouse_id: i32,
    #[pyo3(get, set)]
    pub(crate) receipt_type: Option<String>,
    #[pyo3(get, set)]
    pub(crate) receipt_number: Option<String>,
    #[pyo3(get, set)]
    pub(crate) reference_type: Option<String>,
    #[pyo3(get, set)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) supplier_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) carrier: Option<String>,
    #[pyo3(get, set)]
    pub(crate) tracking_number: Option<String>,
    #[pyo3(get, set)]
    pub(crate) expected_date: Option<String>,
    #[pyo3(get, set)]
    pub(crate) notes: Option<String>,
    #[pyo3(get, set)]
    pub(crate) created_by: Option<String>,
    #[pyo3(get, set)]
    pub(crate) items: Option<Vec<CreateReceiptItemInput>>,
}

#[pymethods]
impl CreateReceiptInput {
    #[new]
    #[pyo3(signature = (
        warehouse_id,
        receipt_type=None,
        receipt_number=None,
        reference_type=None,
        reference_id=None,
        supplier_id=None,
        carrier=None,
        tracking_number=None,
        expected_date=None,
        notes=None,
        created_by=None,
        items=None
    ))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        warehouse_id: i32,
        receipt_type: Option<String>,
        receipt_number: Option<String>,
        reference_type: Option<String>,
        reference_id: Option<String>,
        supplier_id: Option<String>,
        carrier: Option<String>,
        tracking_number: Option<String>,
        expected_date: Option<String>,
        notes: Option<String>,
        created_by: Option<String>,
        items: Option<Vec<CreateReceiptItemInput>>,
    ) -> Self {
        Self {
            warehouse_id,
            receipt_type,
            receipt_number,
            reference_type,
            reference_id,
            supplier_id,
            carrier,
            tracking_number,
            expected_date,
            notes,
            created_by,
            items,
        }
    }
}

/// Per-item error from `create_receipts_batch`.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ReceiptBatchError {
    #[pyo3(get)]
    pub(crate) index: u32,
    #[pyo3(get)]
    pub(crate) id: Option<String>,
    #[pyo3(get)]
    pub(crate) error: String,
}

/// Batch result from `create_receipts_batch`.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ReceiptBatchResult {
    #[pyo3(get)]
    pub(crate) succeeded: Vec<Receipt>,
    #[pyo3(get)]
    pub(crate) failed: Vec<ReceiptBatchError>,
    #[pyo3(get)]
    pub(crate) total_attempted: u32,
    #[pyo3(get)]
    pub(crate) success_count: u32,
    #[pyo3(get)]
    pub(crate) failure_count: u32,
}

/// Input line for receiving goods on a receipt.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct ReceiveItemLineInput {
    #[pyo3(get, set)]
    pub(crate) receipt_item_id: String,
    #[pyo3(get, set)]
    pub(crate) quantity_received: f64,
    #[pyo3(get, set)]
    pub(crate) quantity_rejected: Option<f64>,
    #[pyo3(get, set)]
    pub(crate) rejection_reason: Option<String>,
    #[pyo3(get, set)]
    pub(crate) lot_number: Option<String>,
    #[pyo3(get, set)]
    pub(crate) serial_numbers: Option<Vec<String>>,
    #[pyo3(get, set)]
    pub(crate) expiration_date: Option<String>,
    #[pyo3(get, set)]
    pub(crate) notes: Option<String>,
}

#[pymethods]
impl ReceiveItemLineInput {
    #[new]
    #[pyo3(signature = (receipt_item_id, quantity_received, quantity_rejected=None, rejection_reason=None, lot_number=None, serial_numbers=None, expiration_date=None, notes=None))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        receipt_item_id: String,
        quantity_received: f64,
        quantity_rejected: Option<f64>,
        rejection_reason: Option<String>,
        lot_number: Option<String>,
        serial_numbers: Option<Vec<String>>,
        expiration_date: Option<String>,
        notes: Option<String>,
    ) -> Self {
        Self {
            receipt_item_id,
            quantity_received,
            quantity_rejected,
            rejection_reason,
            lot_number,
            serial_numbers,
            expiration_date,
            notes,
        }
    }
}

/// Warehouse put-away task.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PutAway {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) receipt_id: String,
    #[pyo3(get)]
    pub(crate) receipt_item_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) from_location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) to_location_id: i32,
    #[pyo3(get)]
    pub(crate) quantity: f64,
    #[pyo3(get)]
    pub(crate) quantity_exact: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) assigned_to: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl TryFrom<stateset_core::PutAway> for PutAway {
    type Error = PyErr;

    fn try_from(p: stateset_core::PutAway) -> PyResult<Self> {
        let quantity_exact = p.quantity.to_string();
        Ok(Self {
            id: p.id.to_string(),
            receipt_id: p.receipt_id.to_string(),
            receipt_item_id: p.receipt_item_id.to_string(),
            sku: p.sku,
            from_location_id: p.from_location_id,
            to_location_id: p.to_location_id,
            quantity: to_f64_result(p.quantity, "put-away quantity")?,
            quantity_exact,
            status: format!("{:?}", p.status),
            assigned_to: p.assigned_to,
            created_at: p.created_at.to_rfc3339(),
        })
    }
}
