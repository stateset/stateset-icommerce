//! SQLite implementation for receiving management
//!
//! Provides goods receipt, receiving, and put-away functionality.

use crate::sqlite::{
    map_db_error, parse_datetime_opt_row, parse_datetime_row, parse_decimal_opt_row,
    parse_decimal_row, parse_enum_row, parse_uuid_opt_row, parse_uuid_row, sum_decimal_query,
    with_immediate_transaction,
};
use chrono::Utc;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{OptionalExtension, params};
use rust_decimal::Decimal;
use uuid::Uuid;

use stateset_core::{
    BatchResult, CommerceError, CompletePutAway, CreatePutAway, CreateReceipt, CreateReceiptItem,
    PutAway, PutAwayFilter, PutAwayStatus, Receipt, ReceiptFilter, ReceiptItem, ReceiptStatus,
    ReceiptType, ReceiveItems, ReceivingRepository, Result, UpdateReceipt, generate_receipt_number,
};

/// SQLite receiving repository
#[derive(Debug)]
pub struct SqliteReceivingRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqliteReceivingRepository {
    pub(super) fn cancel_put_away_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<PutAway> {
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE put_aways SET status = ?1
             WHERE id = ?2 AND status IN ('pending', 'assigned', 'in_progress')",
            params![PutAwayStatus::Cancelled.to_string(), id_str],
        )?;
        if changed == 0 {
            return Err(Self::put_away_conflict(tx, &id_str, "cancel"));
        }
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "put_away.cancelled",
                aggregate_type: "put_away",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": &id_str,
                    "status": PutAwayStatus::Cancelled.to_string(),
                }),
            },
        )?;
        Self::read_put_away_by_id_tx(tx, &id_str)
    }

    pub(super) fn assign_put_away_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        assigned_to: &str,
    ) -> rusqlite::Result<PutAway> {
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE put_aways SET assigned_to = ?1, status = ?2
             WHERE id = ?3 AND status IN ('pending', 'assigned')",
            params![assigned_to, PutAwayStatus::Assigned.to_string(), id_str],
        )?;
        if changed == 0 {
            return Err(Self::put_away_conflict(tx, &id_str, "assign"));
        }
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "put_away.assigned",
                aggregate_type: "put_away",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": &id_str,
                    "status": PutAwayStatus::Assigned.to_string(),
                }),
            },
        )?;
        Self::read_put_away_by_id_tx(tx, &id_str)
    }

    pub(super) fn start_put_away_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<PutAway> {
        let now = Utc::now().to_rfc3339();
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE put_aways SET status = ?1, started_at = ?2
             WHERE id = ?3 AND status IN ('pending', 'assigned')",
            params![PutAwayStatus::InProgress.to_string(), now, id_str],
        )?;
        if changed == 0 {
            return Err(Self::put_away_conflict(tx, &id_str, "start"));
        }
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "put_away.started",
                aggregate_type: "put_away",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": &id_str,
                    "status": PutAwayStatus::InProgress.to_string(),
                }),
            },
        )?;
        Self::read_put_away_by_id_tx(tx, &id_str)
    }

    pub(super) fn cancel_receipt_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<Receipt> {
        let id_str = id.to_string();

        let receipt = Self::read_receipt_by_id_tx(tx, &id_str)?;
        if receipt.reference_type.as_deref() == Some("purchase_order")
            && receipt.received_quantity > Decimal::ZERO
        {
            return Err(Self::smuggle(CommerceError::Conflict(
                "Cannot cancel a PO receipt after quantities have been received".into(),
            )));
        }

        let changed = tx.execute(
            "UPDATE receipts SET status = ?1
             WHERE id = ?2 AND status IN ('expected', 'in_progress')",
            params![ReceiptStatus::Cancelled.to_string(), id_str],
        )?;
        if changed == 0 {
            return Err(Self::receipt_guard_error(tx, &id_str, |status| {
                format!("Cannot cancel a receipt in {status} status (goods already received)")
            }));
        }
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.cancelled",
                aggregate_type: "receipt",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": &id_str,
                    "previous_status": receipt.status.to_string(),
                    "status": ReceiptStatus::Cancelled.to_string(),
                }),
            },
        )?;
        Self::read_receipt_by_id_tx(tx, &id_str)
    }

    pub(super) fn start_receiving_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<Receipt> {
        let now = Utc::now().to_rfc3339();
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE receipts SET status = ?1, received_date = ?2
             WHERE id = ?3 AND status = 'expected'",
            params![ReceiptStatus::InProgress.to_string(), now, id_str],
        )?;
        if changed == 0 {
            return Err(Self::receipt_guard_error(tx, &id_str, |_| {
                "Can only start receiving for 'expected' receipts".into()
            }));
        }
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.started",
                aggregate_type: "receipt",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": &id_str,
                    "status": ReceiptStatus::InProgress.to_string(),
                }),
            },
        )?;
        Self::read_receipt_by_id_tx(tx, &id_str)
    }

    fn validate_destination_tx(
        tx: &rusqlite::Transaction<'_>,
        receipt: Uuid,
        location: i32,
    ) -> rusqlite::Result<()> {
        let valid: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM locations l JOIN warehouses w ON w.id = l.warehouse_id JOIN receipts r ON r.warehouse_id = w.id WHERE r.id = ?1 AND l.id = ?2 AND l.is_active = 1 AND l.is_receivable = 1 AND w.is_active = 1)", params![receipt.to_string(), location], |r| r.get(0))?;
        if !valid {
            return Err(Self::smuggle(CommerceError::ValidationError(
                "Put-away destination must be active, receivable, and in the receipt warehouse"
                    .into(),
            )));
        }
        Ok(())
    }

    pub(super) fn po_receipt_tx(
        tx: &rusqlite::Transaction<'_>,
        po_id: Uuid,
        warehouse_id: i32,
    ) -> rusqlite::Result<CreateReceipt> {
        let (supplier, status): (Option<String>, String) = tx.query_row(
            "SELECT supplier_id, status FROM purchase_orders WHERE id = ?1",
            [po_id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if !matches!(status.as_str(), "sent" | "acknowledged" | "partially_received") {
            return Err(Self::smuggle(CommerceError::Conflict(format!(
                "Cannot receive purchase order in status '{status}'"
            ))));
        }
        let mut stmt = tx.prepare("SELECT id, sku, name, quantity_ordered, quantity_received, unit_cost FROM purchase_order_items WHERE purchase_order_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map([po_id.to_string()], |r| {
            Ok(CreateReceiptItem {
                po_line_id: Some(parse_uuid_row(
                    &r.get::<_, String>(0)?,
                    "purchase_order_item",
                    "id",
                )?),
                sku: r.get(1)?,
                description: r.get(2)?,
                expected_quantity: parse_decimal_row(
                    &r.get::<_, String>(3)?,
                    "purchase_order_item",
                    "quantity_ordered",
                )? - parse_decimal_row(
                    &r.get::<_, String>(4)?,
                    "purchase_order_item",
                    "quantity_received",
                )?,
                unit_cost: Some(parse_decimal_row(
                    &r.get::<_, String>(5)?,
                    "purchase_order_item",
                    "unit_cost",
                )?),
                ..Default::default()
            })
        })?;
        let mut items = Vec::new();
        for row in rows {
            let item = row?;
            if item.expected_quantity > Decimal::ZERO {
                items.push(item);
            }
        }
        if items.is_empty() {
            return Err(Self::smuggle(CommerceError::Conflict(
                "Purchase order has no outstanding quantities".into(),
            )));
        }
        Ok(CreateReceipt {
            receipt_type: ReceiptType::PurchaseOrder,
            reference_type: Some("purchase_order".into()),
            reference_id: Some(po_id),
            supplier_id: parse_uuid_opt_row(supplier, "purchase_order", "supplier_id")?,
            warehouse_id,
            items,
            ..Default::default()
        })
    }

    pub(super) fn receive_po_tx(
        tx: &rusqlite::Transaction<'_>,
        po_id: Uuid,
        input: stateset_core::ReceivePurchaseOrderItems,
    ) -> rusqlite::Result<()> {
        let outstanding = Self::po_receipt_tx(tx, po_id, input.warehouse_id)?;
        let selected = crate::po_receipt::select(outstanding, &input).map_err(Self::smuggle)?;
        let valid: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM locations l JOIN warehouses w ON w.id = l.warehouse_id WHERE l.id = ?1 AND l.warehouse_id = ?2 AND l.is_active = 1 AND l.is_receivable = 1 AND w.is_active = 1)", params![input.receiving_location_id, input.warehouse_id], |r| r.get(0))?;
        if !valid {
            return Err(Self::smuggle(CommerceError::ValidationError("Receiving location must be active, receivable, and belong to the specified active warehouse".into())));
        }
        let receipt = Self::create_receipt_tx(tx, selected)?;
        let lines = {
            let mut stmt = tx.prepare(
                "SELECT * FROM receipt_items WHERE receipt_id = ?1 ORDER BY line_number",
            )?;
            stmt.query_map([receipt.id.to_string()], Self::row_to_receipt_item)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        Self::receive_items_tx(
            tx,
            ReceiveItems {
                receipt_id: receipt.id,
                receiving_location_id: Some(input.receiving_location_id),
                received_by: None,
                items: lines
                    .iter()
                    .map(|line| stateset_core::ReceiveItemLine {
                        receipt_item_id: line.id,
                        quantity_received: line.expected_quantity,
                        quantity_rejected: None,
                        rejection_reason: None,
                        lot_number: None,
                        serial_numbers: None,
                        expiration_date: None,
                        notes: None,
                    })
                    .collect(),
            },
        )?;
        Self::complete_receiving_tx(tx, receipt.id)?;
        for line in lines {
            let task = Self::create_put_away_tx(
                tx,
                CreatePutAway {
                    receipt_id: receipt.id,
                    receipt_item_id: line.id,
                    sku: line.sku,
                    from_location_id: None,
                    to_location_id: input.receiving_location_id,
                    quantity: line.expected_quantity,
                    lot_id: None,
                    assigned_to: None,
                    notes: None,
                },
            )?;
            Self::complete_put_away_tx(
                tx,
                CompletePutAway {
                    put_away_id: task.id,
                    actual_location_id: None,
                    completed_by: None,
                    notes: None,
                },
            )?;
        }
        Ok(())
    }

    pub(super) fn create_receipt_tx(
        tx: &rusqlite::Transaction<'_>,
        input: CreateReceipt,
    ) -> rusqlite::Result<Receipt> {
        let mut initial_freight = Decimal::ZERO;
        if input.reference_type.as_deref() == Some("purchase_order") {
            let po = input.reference_id.ok_or_else(|| {
                Self::smuggle(CommerceError::ValidationError(
                    "PO receipt requires a purchase order ID".into(),
                ))
            })?;
            let outstanding = Self::po_receipt_tx(tx, po, input.warehouse_id)?;
            crate::po_receipt::validate(&input, &outstanding).map_err(Self::smuggle)?;

            // Pull proportional unallocated PO shipping_cost into freight_cost so
            // landed cost enters inventory valuation and leaves zero GRNI residual.
            let po_shipping_str: String = tx.query_row(
                "SELECT shipping_cost FROM purchase_orders WHERE id = ?1",
                params![po.to_string()],
                |r| r.get(0),
            )?;
            let po_shipping =
                parse_decimal_row(&po_shipping_str, "purchase_order", "shipping_cost")?;
            if po_shipping > Decimal::ZERO {
                let po_id_param = po.to_string();
                let po_params: [&dyn rusqlite::ToSql; 1] = [&po_id_param];
                let already_allocated = sum_decimal_query(
                    tx,
                    "SELECT freight_cost FROM receipts WHERE reference_type = 'purchase_order' AND reference_id = ?1 AND status != 'cancelled'",
                    &po_params,
                    "receipt",
                    "freight_cost",
                )
                .map_err(Self::smuggle)?;
                let remaining_freight = (po_shipping - already_allocated).max(Decimal::ZERO);
                if remaining_freight > Decimal::ZERO {
                    let outstanding_qty: Decimal =
                        outstanding.items.iter().map(|i| i.expected_quantity).sum();
                    let this_qty: Decimal = input.items.iter().map(|i| i.expected_quantity).sum();
                    if this_qty >= outstanding_qty {
                        initial_freight = remaining_freight;
                    } else {
                        let (po_total_value, po_total_qty) = {
                            let mut stmt = tx.prepare(
                                "SELECT quantity_ordered, unit_cost FROM purchase_order_items WHERE purchase_order_id = ?1",
                            )?;
                            let rows = stmt.query_map(params![po.to_string()], |r| {
                                Ok((
                                    parse_decimal_row(
                                        &r.get::<_, String>(0)?,
                                        "purchase_order_item",
                                        "quantity_ordered",
                                    )?,
                                    parse_decimal_row(
                                        &r.get::<_, String>(1)?,
                                        "purchase_order_item",
                                        "unit_cost",
                                    )?,
                                ))
                            })?;
                            let mut val = Decimal::ZERO;
                            let mut qty = Decimal::ZERO;
                            for row in rows {
                                let (q, c) = row?;
                                val += q * c;
                                qty += q;
                            }
                            (val, qty)
                        };
                        let this_value: Decimal = input
                            .items
                            .iter()
                            .map(|i| i.expected_quantity * i.unit_cost.unwrap_or(Decimal::ZERO))
                            .sum();
                        let share = if po_total_value > Decimal::ZERO && this_value > Decimal::ZERO
                        {
                            (po_shipping * this_value / po_total_value).round_dp(4)
                        } else if po_total_qty > Decimal::ZERO {
                            (po_shipping * this_qty / po_total_qty).round_dp(4)
                        } else {
                            Decimal::ZERO
                        };
                        initial_freight = share.min(remaining_freight);
                    }
                }
            }
        } else if input.items.iter().any(|line| line.po_line_id.is_some()) {
            return Err(Self::smuggle(CommerceError::ValidationError(
                "PO lines require a purchase_order receipt reference".into(),
            )));
        }

        let now = Utc::now().to_rfc3339();
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let receipt_number = input.receipt_number.unwrap_or_else(generate_receipt_number);

        // Calculate expected quantity from items
        let expected_total: Decimal = input.items.iter().map(|i| i.expected_quantity).sum();

        tx.execute(
            "INSERT INTO receipts (id, receipt_number, receipt_type, status, reference_type, reference_id,
             supplier_id, warehouse_id, carrier, tracking_number, expected_date, expected_quantity,
             freight_cost, duty_cost, other_landed_cost, notes, created_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, '0', '0', ?14, ?15, ?16, ?16)",
            params![
                id_str,
                receipt_number,
                input.receipt_type.to_string(),
                ReceiptStatus::Expected.to_string(),
                input.reference_type,
                input.reference_id.map(|id| id.to_string()),
                input.supplier_id.map(|id| id.to_string()),
                input.warehouse_id,
                input.carrier,
                input.tracking_number,
                input.expected_date.map(|d| d.to_rfc3339()),
                expected_total.to_string(),
                initial_freight.to_string(),
                input.notes,
                input.created_by,
                now,
            ],
        )?;

        // Create receipt items
        for (idx, item) in input.items.iter().enumerate() {
            let item_id = Uuid::new_v4();
            tx.execute(
                "INSERT INTO receipt_items (id, receipt_id, line_number, sku, description, po_line_id,
                 expected_quantity, unit_cost, lot_number, expiration_date, notes, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
                params![
                    item_id.to_string(),
                    id_str,
                    (idx + 1) as i32,
                    item.sku,
                    item.description,
                    item.po_line_id.map(|id| id.to_string()),
                    item.expected_quantity.to_string(),
                    item.unit_cost.map(|d| d.to_string()),
                    item.lot_number,
                    item.expiration_date.map(|d| d.to_rfc3339()),
                    item.notes,
                    now,
                ],
            )?;
        }

        if initial_freight > Decimal::ZERO {
            Self::allocate_landed_costs_tx(tx, &id_str)?;
        }

        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.created",
                aggregate_type: "receipt",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": &id_str,
                    "receipt_number": &receipt_number,
                    "receipt_type": input.receipt_type.to_string(),
                    "warehouse_id": input.warehouse_id,
                    "reference_type": &input.reference_type,
                    "reference_id": input.reference_id.map(|r| r.to_string()),
                    "expected_quantity": expected_total.to_string(),
                    "item_count": input.items.len(),
                }),
            },
        )?;

        Self::read_receipt_by_id_tx(tx, &id_str)
    }

    pub(super) fn receive_items_tx(
        tx: &rusqlite::Transaction<'_>,
        input: ReceiveItems,
    ) -> rusqlite::Result<Receipt> {
        let now = Utc::now().to_rfc3339();
        let receipt_id = input.receipt_id.to_string();

        // Verify receipt exists and is in correct status
        let status_str: String = tx
            .query_row("SELECT status FROM receipts WHERE id = ?1", params![receipt_id], |row| {
                row.get(0)
            })
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Self::smuggle(CommerceError::NotFound),
                other => other,
            })?;
        let status: ReceiptStatus = parse_enum_row(&status_str, "receipt", "status")?;

        if status != ReceiptStatus::InProgress && status != ReceiptStatus::Expected {
            return Err(Self::smuggle(CommerceError::ValidationError(
                "Receipt must be 'expected' or 'in_progress' to receive items".into(),
            )));
        }

        // Update receipt to in_progress if expected
        if status == ReceiptStatus::Expected {
            tx.execute(
                "UPDATE receipts SET status = ?1, received_date = ?2 WHERE id = ?3",
                params![ReceiptStatus::InProgress.to_string(), now, receipt_id],
            )?;
        }

        // Process each item
        for line in &input.items {
            let reject_qty = line.quantity_rejected.unwrap_or(Decimal::ZERO);
            let line_id = line.receipt_item_id.to_string();

            if line.quantity_received <= Decimal::ZERO {
                return Err(Self::smuggle(CommerceError::ValidationError(
                    "Received quantity must be greater than zero".into(),
                )));
            }
            if reject_qty < Decimal::ZERO {
                return Err(Self::smuggle(CommerceError::ValidationError(
                    "Rejected quantity cannot be negative".into(),
                )));
            }
            if reject_qty > line.quantity_received {
                return Err(Self::smuggle(CommerceError::ValidationError(
                    "Rejected quantity cannot exceed received quantity".into(),
                )));
            }

            // received_quantity, rejected_quantity and expected_quantity are TEXT
            // columns (migration 017), so accumulating in SQL via
            // 'CAST(received_quantity AS REAL) + ?1' would coerce both operands to
            // IEEE-754 floats ('0.1' + '0.2' = 0.30000000000000004) — corrupting
            // the stored quantity and misclassifying the status at the
            // received/expected boundary. Read the current row, add with
            // `rust_decimal::Decimal`, and write exact precomputed strings back.
            //
            // The read is scoped by `receipt_id` too: a line id belonging to
            // another receipt must not be receivable through this one.
            let (cur_received, cur_rejected, expected, cur_status): (
                String,
                String,
                String,
                String,
            ) = tx
                .query_row(
                    "SELECT received_quantity, rejected_quantity, expected_quantity, status
                     FROM receipt_items WHERE id = ?1 AND receipt_id = ?2",
                    params![line_id, receipt_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .map_err(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Self::smuggle(CommerceError::NotFound),
                    other => other,
                })?;

            let new_received =
                parse_decimal_row(&cur_received, "receipt_item", "received_quantity")?
                    + line.quantity_received;
            let new_rejected =
                parse_decimal_row(&cur_rejected, "receipt_item", "rejected_quantity")? + reject_qty;
            let expected = parse_decimal_row(&expected, "receipt_item", "expected_quantity")?;

            // A line with `expected_quantity = 0` is a blind receipt (no
            // ASN/PO quantity to check against): any positive quantity is
            // accepted and the line is `received` in full. Otherwise the
            // cumulative received quantity is capped at expected.
            let blind = expected == Decimal::ZERO;
            if !blind && new_received > expected {
                return Err(Self::smuggle(CommerceError::ValidationError(format!(
                    "Receiving {new_received} would exceed expected quantity {expected} for receipt item {line_id}"
                ))));
            }

            let serial_str =
                super::receipt_serials::register(tx, line, input.received_by.as_deref(), &now)?;

            let new_accepted = (new_received - new_rejected).max(Decimal::ZERO);
            let new_status = if new_received >= expected {
                if new_accepted.is_zero() { "rejected" } else { "received" }
            } else if new_received > Decimal::ZERO {
                "partially_received"
            } else {
                cur_status.as_str()
            };

            // Update receipt item
            tx.execute(
                "UPDATE receipt_items SET
                 received_quantity = ?1,
                 rejected_quantity = ?2,
                 lot_number = COALESCE(?3, lot_number),
                 serial_numbers = COALESCE(?4, serial_numbers),
                 expiration_date = COALESCE(?5, expiration_date),
                 notes = COALESCE(?6, notes),
                 status = ?8
                 WHERE id = ?7",
                params![
                    new_received.to_string(),
                    new_rejected.to_string(),
                    line.lot_number,
                    serial_str,
                    line.expiration_date.map(|d| d.to_rfc3339()),
                    line.notes,
                    line_id,
                    new_status,
                ],
            )?;
        }

        let header = Self::read_receipt_by_id_tx(tx, &receipt_id)?;
        if header.reference_type.as_deref() == Some("purchase_order") {
            let mut items = Vec::new();
            for line in &input.items {
                let accepted_qty =
                    line.quantity_received - line.quantity_rejected.unwrap_or(Decimal::ZERO);
                if accepted_qty <= Decimal::ZERO {
                    continue;
                }
                let po_line: Option<String> = tx.query_row(
                    "SELECT po_line_id FROM receipt_items WHERE id = ?1 AND receipt_id = ?2",
                    params![line.receipt_item_id.to_string(), receipt_id],
                    |r| r.get(0),
                )?;
                let po_line = po_line.ok_or_else(|| {
                    Self::smuggle(CommerceError::ValidationError(
                        "PO receipt line is missing its PO line reference".into(),
                    ))
                })?;
                items.push(stateset_core::ReceivePurchaseOrderItem {
                    item_id: parse_uuid_row(&po_line, "receipt_item", "po_line_id")?,
                    quantity_received: accepted_qty,
                    notes: line.notes.clone(),
                });
            }
            if !items.is_empty() {
                let po = header.reference_id.ok_or_else(|| {
                    Self::smuggle(CommerceError::ValidationError(
                        "PO receipt is missing its PO reference".into(),
                    ))
                })?;
                super::purchase_orders::SqlitePurchaseOrderRepository::receive_quantities_tx(
                    tx,
                    po.into(),
                    &items,
                )?;
            }
        }

        // Update receipt totals and re-allocate landed costs across accepted quantities
        Self::update_receipt_totals_tx(tx, &receipt_id)?;
        if header.put_away_quantity.is_zero() && header.total_landed_cost() > Decimal::ZERO {
            Self::allocate_landed_costs_tx(tx, &receipt_id)?;
        }

        let updated = Self::read_receipt_by_id_tx(tx, &receipt_id)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.items_received",
                aggregate_type: "receipt",
                aggregate_id: &receipt_id,
                payload: serde_json::json!({
                    "id": &receipt_id,
                    "status": updated.status.to_string(),
                    "received_quantity": updated.received_quantity.to_string(),
                    "item_count": input.items.len(),
                }),
            },
        )?;
        Ok(updated)
    }

    pub(super) fn complete_receiving_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<Receipt> {
        let now = Utc::now().to_rfc3339();
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE receipts SET status = ?1, completed_date = ?2
             WHERE id = ?3 AND status = 'in_progress'",
            params![ReceiptStatus::Received.to_string(), now, id_str],
        )?;
        if changed == 0 {
            return Err(Self::receipt_guard_error(tx, &id_str, |_| {
                "Can only complete 'in_progress' receipts".into()
            }));
        }

        // Line statuses remain derived from the quantities actually received.
        let completed = Self::read_receipt_by_id_tx(tx, &id_str)?;
        if completed.put_away_quantity.is_zero() && completed.total_landed_cost() > Decimal::ZERO {
            Self::allocate_landed_costs_tx(tx, &id_str)?;
        }
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.completed",
                aggregate_type: "receipt",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": &id_str,
                    "receipt_number": &completed.receipt_number,
                    "status": completed.status.to_string(),
                    "received_quantity": completed.received_quantity.to_string(),
                }),
            },
        )?;

        Ok(completed)
    }

    pub(super) fn create_put_away_tx(
        tx: &rusqlite::Transaction<'_>,
        input: CreatePutAway,
    ) -> rusqlite::Result<PutAway> {
        if input.quantity <= Decimal::ZERO {
            return Err(Self::smuggle(CommerceError::ValidationError(
                "Put-away quantity must be greater than zero".into(),
            )));
        }
        Self::validate_destination_tx(tx, input.receipt_id, input.to_location_id)?;
        let now = Utc::now().to_rfc3339();
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let receipt_id = input.receipt_id.to_string();
        let item_id = input.receipt_item_id.to_string();

        let (owner, received_str, rejected_str): (String, String, String) = tx
            .query_row(
                "SELECT receipt_id, received_quantity, rejected_quantity FROM receipt_items WHERE id = ?1",
                params![item_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Self::smuggle(CommerceError::NotFound),
                other => other,
            })?;
        if owner != receipt_id {
            return Err(Self::smuggle(CommerceError::ValidationError(format!(
                "Receipt item {item_id} does not belong to receipt {receipt_id}"
            ))));
        }
        let lot_id = Self::receipt_lot_tx(
            tx,
            input.receipt_id,
            input.receipt_item_id,
            &input.sku,
            input.lot_id,
        )?;
        let received = parse_decimal_row(&received_str, "receipt_item", "received_quantity")?;
        let rejected = parse_decimal_row(&rejected_str, "receipt_item", "rejected_quantity")?;
        let accepted = (received - rejected).max(Decimal::ZERO);

        let planned_params: [&dyn rusqlite::ToSql; 1] = [&item_id];
        let planned = sum_decimal_query(
            tx,
            "SELECT quantity FROM put_aways WHERE receipt_item_id = ?1 AND status != 'cancelled'",
            &planned_params,
            "put_aways",
            "quantity",
        )
        .map_err(Self::smuggle)?;

        if planned + input.quantity > accepted {
            return Err(Self::smuggle(CommerceError::ValidationError(format!(
                "Cannot put away {} of receipt item {item_id}: {received} received, {rejected} rejected ({accepted} accepted), {planned} already planned, {} available",
                input.quantity,
                accepted - planned
            ))));
        }

        tx.execute(
            "INSERT INTO put_aways (id, receipt_id, receipt_item_id, sku, from_location_id, to_location_id,
             quantity, lot_id, assigned_to, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                id_str,
                receipt_id,
                item_id,
                input.sku,
                input.from_location_id,
                input.to_location_id,
                input.quantity.to_string(),
                lot_id.map(|id| id.to_string()),
                input.assigned_to,
                input.notes,
                now,
            ],
        )?;

        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "put_away.created",
                aggregate_type: "put_away",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": &id_str,
                    "receipt_id": &receipt_id,
                    "receipt_item_id": &item_id,
                    "sku": &input.sku,
                    "to_location_id": input.to_location_id,
                    "quantity": input.quantity.to_string(),
                }),
            },
        )?;

        Self::read_put_away_by_id_tx(tx, &id_str)
    }

    pub(super) fn complete_put_away_tx(
        tx: &rusqlite::Transaction<'_>,
        input: CompletePutAway,
    ) -> rusqlite::Result<PutAway> {
        let now = Utc::now().to_rfc3339();
        let id_str = input.put_away_id.to_string();

        let existing = Self::read_put_away_by_id_tx(tx, &id_str)?;
        let lot = Self::receipt_lot_tx(
            tx,
            existing.receipt_id,
            existing.receipt_item_id,
            &existing.sku,
            existing.lot_id,
        )?;
        if lot != existing.lot_id {
            return Err(Self::smuggle(CommerceError::Conflict(
                "Receipt lot changed after put-away was planned".into(),
            )));
        }
        let to_location = input.actual_location_id.unwrap_or(existing.to_location_id);
        Self::validate_destination_tx(tx, existing.receipt_id, to_location)?;

        let changed = tx.execute(
            "UPDATE put_aways SET status = ?1, to_location_id = ?2, completed_at = ?3, notes = COALESCE(?4, notes)
             WHERE id = ?5 AND status IN ('pending', 'assigned', 'in_progress')",
            params![
                PutAwayStatus::Completed.to_string(),
                to_location,
                now,
                input.notes,
                id_str,
            ],
        )?;
        if changed == 0 {
            return Err(Self::put_away_conflict(tx, &id_str, "complete"));
        }

        // Update receipt put_away_quantity
        let receipt_id_param = existing.receipt_id.to_string();
        let put_away_params: [&dyn rusqlite::ToSql; 1] = [&receipt_id_param];
        let put_away_total = sum_decimal_query(
            tx,
            "SELECT quantity FROM put_aways WHERE receipt_id = ?1 AND status = 'completed'",
            &put_away_params,
            "put_aways",
            "quantity",
        )
        .map_err(Self::smuggle)?;

        tx.execute(
            "UPDATE receipts SET put_away_quantity = ?1 WHERE id = ?2",
            params![put_away_total.to_string(), receipt_id_param],
        )?;

        super::stock_move::post(
            tx,
            &crate::stock_move::StockMove {
                id: uuid::Uuid::new_v4(),
                sku: &existing.sku,
                lot_id: existing.lot_id,
                from: None,
                to: Some(to_location),
                quantity: existing.quantity,
                release_reserved: Decimal::ZERO,
                reserve_received: Decimal::ZERO,
                movement_type: stateset_core::MovementType::Receipt,
                lot_effect: crate::stock_move::LotEffect::Track,
                check_sellable: false,
                reference_type: Some("put_away"),
                reference_id: Some(existing.id),
                reference_label: None,
                reason: Some("put-away completed"),
                performed_by: existing.assigned_to.as_deref(),
            },
            &now,
        )?;

        super::receipt_serials::place(
            tx,
            existing.receipt_item_id,
            existing.id,
            existing.quantity,
            to_location,
            &now,
        )?;

        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "put_away.completed",
                aggregate_type: "put_away",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": &id_str,
                    "receipt_id": existing.receipt_id.to_string(),
                    "sku": &existing.sku,
                    "to_location_id": to_location,
                    "quantity": existing.quantity.to_string(),
                }),
            },
        )?;

        Self::read_put_away_by_id_tx(tx, &id_str)
    }

    fn receipt_lot_tx(
        tx: &rusqlite::Transaction<'_>,
        receipt: Uuid,
        item: Uuid,
        sku: &str,
        requested_lot: Option<Uuid>,
    ) -> rusqlite::Result<Option<Uuid>> {
        let (line_sku, lot_number, status): (String, Option<String>, String) = tx.query_row(
            "SELECT i.sku, i.lot_number, r.status FROM receipt_items i JOIN receipts r ON r.id = i.receipt_id
             WHERE i.id = ?1 AND r.id = ?2", params![item.to_string(), receipt.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        if status == "cancelled" {
            return Err(Self::smuggle(CommerceError::Conflict(
                "Cannot put away a cancelled receipt".into(),
            )));
        }
        if line_sku != sku {
            return Err(Self::smuggle(CommerceError::ValidationError(
                "Put-away SKU must match the receipt line".into(),
            )));
        }
        let lot = if let Some(number) = lot_number {
            let lot: Option<String> = tx
                .query_row(
                    "SELECT id FROM lots WHERE lot_number = ?1 AND sku = ?2",
                    params![number, sku],
                    |r| r.get(0),
                )
                .optional()?;
            Some(parse_uuid_row(
                &lot.ok_or_else(|| {
                    Self::smuggle(CommerceError::ValidationError(
                        "Receipt lot must be registered for this SKU before put-away".into(),
                    ))
                })?,
                "lots",
                "id",
            )?)
        } else {
            None
        };
        if requested_lot.is_some() && requested_lot != lot {
            return Err(Self::smuggle(CommerceError::ValidationError(
                "Put-away lot must match the receipt line".into(),
            )));
        }
        Ok(lot)
    }

    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn conn(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))
    }

    fn row_to_receipt(row: &rusqlite::Row<'_>) -> rusqlite::Result<Receipt> {
        Ok(Receipt {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "receipt", "id")?,
            receipt_number: row.get("receipt_number")?,
            receipt_type: parse_enum_row(
                &row.get::<_, String>("receipt_type")?,
                "receipt",
                "receipt_type",
            )?,
            status: parse_enum_row(&row.get::<_, String>("status")?, "receipt", "status")?,
            reference_type: row.get("reference_type")?,
            reference_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("reference_id")?,
                "receipt",
                "reference_id",
            )?,
            supplier_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("supplier_id")?,
                "receipt",
                "supplier_id",
            )?,
            warehouse_id: row.get("warehouse_id")?,
            carrier: row.get("carrier")?,
            tracking_number: row.get("tracking_number")?,
            expected_date: parse_datetime_opt_row(
                row.get::<_, Option<String>>("expected_date")?,
                "receipt",
                "expected_date",
            )?,
            received_date: parse_datetime_opt_row(
                row.get::<_, Option<String>>("received_date")?,
                "receipt",
                "received_date",
            )?,
            completed_date: parse_datetime_opt_row(
                row.get::<_, Option<String>>("completed_date")?,
                "receipt",
                "completed_date",
            )?,
            expected_quantity: parse_decimal_row(
                &row.get::<_, String>("expected_quantity")?,
                "receipt",
                "expected_quantity",
            )?,
            received_quantity: parse_decimal_row(
                &row.get::<_, String>("received_quantity")?,
                "receipt",
                "received_quantity",
            )?,
            pending_inspection_quantity: parse_decimal_row(
                &row.get::<_, String>("pending_inspection_quantity")?,
                "receipt",
                "pending_inspection_quantity",
            )?,
            put_away_quantity: parse_decimal_row(
                &row.get::<_, String>("put_away_quantity")?,
                "receipt",
                "put_away_quantity",
            )?,
            freight_cost: parse_decimal_row(
                &row.get::<_, String>("freight_cost").unwrap_or_else(|_| "0".into()),
                "receipt",
                "freight_cost",
            )?,
            duty_cost: parse_decimal_row(
                &row.get::<_, String>("duty_cost").unwrap_or_else(|_| "0".into()),
                "receipt",
                "duty_cost",
            )?,
            other_landed_cost: parse_decimal_row(
                &row.get::<_, String>("other_landed_cost").unwrap_or_else(|_| "0".into()),
                "receipt",
                "other_landed_cost",
            )?,
            notes: row.get("notes")?,
            created_by: row.get("created_by")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "receipt",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "receipt",
                "updated_at",
            )?,
        })
    }

    fn row_to_receipt_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<ReceiptItem> {
        Ok(ReceiptItem {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "receipt_item", "id")?,
            receipt_id: parse_uuid_row(
                &row.get::<_, String>("receipt_id")?,
                "receipt_item",
                "receipt_id",
            )?,
            line_number: row.get("line_number")?,
            sku: row.get("sku")?,
            description: row.get("description")?,
            po_line_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("po_line_id")?,
                "receipt_item",
                "po_line_id",
            )?,
            expected_quantity: parse_decimal_row(
                &row.get::<_, String>("expected_quantity")?,
                "receipt_item",
                "expected_quantity",
            )?,
            received_quantity: parse_decimal_row(
                &row.get::<_, String>("received_quantity")?,
                "receipt_item",
                "received_quantity",
            )?,
            rejected_quantity: parse_decimal_row(
                &row.get::<_, String>("rejected_quantity")?,
                "receipt_item",
                "rejected_quantity",
            )?,
            unit_cost: parse_decimal_opt_row(
                row.get::<_, Option<String>>("unit_cost")?,
                "receipt_item",
                "unit_cost",
            )?,
            allocated_landed_cost: parse_decimal_row(
                &row.get::<_, String>("allocated_landed_cost").unwrap_or_else(|_| "0".into()),
                "receipt_item",
                "allocated_landed_cost",
            )?,
            lot_number: row.get("lot_number")?,
            serial_numbers: row.get("serial_numbers")?,
            expiration_date: parse_datetime_opt_row(
                row.get::<_, Option<String>>("expiration_date")?,
                "receipt_item",
                "expiration_date",
            )?,
            status: parse_enum_row(&row.get::<_, String>("status")?, "receipt_item", "status")?,
            notes: row.get("notes")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "receipt_item",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "receipt_item",
                "updated_at",
            )?,
        })
    }

    fn row_to_put_away(row: &rusqlite::Row<'_>) -> rusqlite::Result<PutAway> {
        Ok(PutAway {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "put_away", "id")?,
            receipt_id: parse_uuid_row(
                &row.get::<_, String>("receipt_id")?,
                "put_away",
                "receipt_id",
            )?,
            receipt_item_id: parse_uuid_row(
                &row.get::<_, String>("receipt_item_id")?,
                "put_away",
                "receipt_item_id",
            )?,
            sku: row.get("sku")?,
            from_location_id: row.get("from_location_id")?,
            to_location_id: row.get("to_location_id")?,
            quantity: parse_decimal_row(
                &row.get::<_, String>("quantity")?,
                "put_away",
                "quantity",
            )?,
            lot_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("lot_id")?,
                "put_away",
                "lot_id",
            )?,
            status: parse_enum_row(&row.get::<_, String>("status")?, "put_away", "status")?,
            assigned_to: row.get("assigned_to")?,
            started_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("started_at")?,
                "put_away",
                "started_at",
            )?,
            completed_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("completed_at")?,
                "put_away",
                "completed_at",
            )?,
            notes: row.get("notes")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "put_away",
                "created_at",
            )?,
        })
    }

    /// Smuggle a domain error through the `rusqlite` closure boundary so
    /// [`map_db_error`] unwraps it again (and `with_retry` never mistakes it for
    /// a lock error and retries it).
    fn smuggle(e: CommerceError) -> rusqlite::Error {
        rusqlite::Error::ToSqlConversionFailure(Box::new(e))
    }

    /// Error for a guarded receipt write that matched no row: `NotFound` when
    /// the receipt is gone, otherwise the `ValidationError` the callers (and
    /// the Postgres backend) already produce, built from the status that
    /// actually blocked the write.
    fn receipt_guard_error(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        message: impl Fn(&str) -> String,
    ) -> rusqlite::Error {
        let current: Option<String> = tx
            .query_row("SELECT status FROM receipts WHERE id = ?1", params![id], |row| row.get(0))
            .ok();
        current.map_or_else(
            || Self::smuggle(CommerceError::NotFound),
            |status| Self::smuggle(CommerceError::ValidationError(message(&status))),
        )
    }

    /// Error for a status-guarded put-away UPDATE that matched no row: either
    /// the row is gone (`NotFound`) or its status forbids the transition
    /// (`Conflict`, naming the status that blocked it).
    fn put_away_conflict(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        action: &str,
    ) -> rusqlite::Error {
        let current: Option<String> = tx
            .query_row("SELECT status FROM put_aways WHERE id = ?1", params![id], |row| row.get(0))
            .ok();
        current.map_or_else(
            || Self::smuggle(CommerceError::NotFound),
            |status| {
                Self::smuggle(CommerceError::Conflict(format!(
                    "cannot {action} put-away {id}: status is {status}"
                )))
            },
        )
    }

    /// Read a single receipt by id from within a transaction.
    fn read_receipt_by_id_tx(
        tx: &rusqlite::Transaction<'_>,
        id_str: &str,
    ) -> std::result::Result<Receipt, rusqlite::Error> {
        let mut stmt = tx.prepare("SELECT * FROM receipts WHERE id = ?1")?;
        let mut rows = stmt.query(params![id_str])?;
        match rows.next()? {
            Some(row) => Self::row_to_receipt(row),
            None => Err(Self::smuggle(CommerceError::NotFound)),
        }
    }

    /// Read a single put-away by id from within a transaction.
    fn read_put_away_by_id_tx(
        tx: &rusqlite::Transaction<'_>,
        id_str: &str,
    ) -> std::result::Result<PutAway, rusqlite::Error> {
        let mut stmt = tx.prepare("SELECT * FROM put_aways WHERE id = ?1")?;
        let mut rows = stmt.query(params![id_str])?;
        match rows.next()? {
            Some(row) => Self::row_to_put_away(row),
            None => Err(Self::smuggle(CommerceError::NotFound)),
        }
    }

    /// Recompute a receipt's header quantities from its lines, inside the same
    /// transaction that changed those lines.
    ///
    /// The quantity columns are TEXT (migration 017), so the sums are taken with
    /// `rust_decimal::Decimal` rather than SQL `SUM`, which would coerce them to
    /// IEEE-754 floats.
    fn update_receipt_totals_tx(
        tx: &rusqlite::Transaction<'_>,
        receipt_id: &str,
    ) -> std::result::Result<(), rusqlite::Error> {
        let mut exp_total = Decimal::ZERO;
        let mut rcv_total = Decimal::ZERO;
        {
            let mut stmt = tx.prepare(
                "SELECT expected_quantity, received_quantity FROM receipt_items WHERE receipt_id = ?1",
            )?;
            let mut rows = stmt.query(params![receipt_id])?;
            while let Some(row) = rows.next()? {
                let expected_str: String = row.get(0)?;
                let received_str: String = row.get(1)?;
                exp_total += parse_decimal_row(&expected_str, "receipt_item", "expected_quantity")?;
                rcv_total += parse_decimal_row(&received_str, "receipt_item", "received_quantity")?;
            }
        }

        tx.execute(
            "UPDATE receipts SET expected_quantity = ?1, received_quantity = ?2 WHERE id = ?3",
            params![exp_total.to_string(), rcv_total.to_string(), receipt_id],
        )?;

        Ok(())
    }

    /// Allocate receipt landed costs (`freight_cost + duty_cost + other_landed_cost`)
    /// pro-rata across receipt lines by line value (falling back to quantity when unit
    /// costs are unset), plugging the final positive-weight line so the sum is exact.
    fn allocate_landed_costs_tx(
        tx: &rusqlite::Transaction<'_>,
        receipt_id: &str,
    ) -> rusqlite::Result<()> {
        let (freight_s, duty_s, other_s): (String, String, String) = tx.query_row(
            "SELECT freight_cost, duty_cost, other_landed_cost FROM receipts WHERE id = ?1",
            params![receipt_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let total_landed = parse_decimal_row(&freight_s, "receipt", "freight_cost")?
            + parse_decimal_row(&duty_s, "receipt", "duty_cost")?
            + parse_decimal_row(&other_s, "receipt", "other_landed_cost")?;

        let items: Vec<(String, Decimal, Decimal, Decimal, Option<Decimal>)> = {
            let mut stmt = tx.prepare(
                "SELECT id, expected_quantity, received_quantity, rejected_quantity, unit_cost
                 FROM receipt_items WHERE receipt_id = ?1 ORDER BY line_number, id",
            )?;
            let rows = stmt.query_map(params![receipt_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    parse_decimal_row(
                        &r.get::<_, String>(1)?,
                        "receipt_item",
                        "expected_quantity",
                    )?,
                    parse_decimal_row(
                        &r.get::<_, String>(2)?,
                        "receipt_item",
                        "received_quantity",
                    )?,
                    parse_decimal_row(
                        &r.get::<_, String>(3)?,
                        "receipt_item",
                        "rejected_quantity",
                    )?,
                    parse_decimal_opt_row(
                        r.get::<_, Option<String>>(4)?,
                        "receipt_item",
                        "unit_cost",
                    )?,
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        if items.is_empty() {
            return Ok(());
        }
        if total_landed <= Decimal::ZERO {
            tx.execute(
                "UPDATE receipt_items SET allocated_landed_cost = '0' WHERE receipt_id = ?1",
                params![receipt_id],
            )?;
            return Ok(());
        }

        let any_received = items.iter().any(|(_, _, rcv, _, _)| *rcv > Decimal::ZERO);
        let eff_qtys: Vec<Decimal> = items
            .iter()
            .map(|(_, exp, rcv, rej, _)| {
                if any_received {
                    (*rcv - *rej).max(Decimal::ZERO)
                } else {
                    (*exp).max(Decimal::ZERO)
                }
            })
            .collect();
        let value_weights: Vec<Decimal> = items
            .iter()
            .zip(&eff_qtys)
            .map(|((_, _, _, _, cost), qty)| {
                *qty * cost.unwrap_or(Decimal::ZERO).max(Decimal::ZERO)
            })
            .collect();
        let value_sum: Decimal = value_weights.iter().copied().sum();
        let weights = if value_sum > Decimal::ZERO { value_weights } else { eff_qtys };
        let weight_sum: Decimal = weights.iter().copied().sum();

        if weight_sum <= Decimal::ZERO {
            tx.execute(
                "UPDATE receipt_items SET allocated_landed_cost = '0' WHERE receipt_id = ?1",
                params![receipt_id],
            )?;
            return Ok(());
        }

        let last_positive_idx = weights.iter().rposition(|w| *w > Decimal::ZERO);
        let mut allocated_so_far = Decimal::ZERO;
        for (idx, ((item_id, _, _, _, _), weight)) in items.iter().zip(&weights).enumerate() {
            let share = if *weight <= Decimal::ZERO {
                Decimal::ZERO
            } else if Some(idx) == last_positive_idx {
                (total_landed - allocated_so_far).max(Decimal::ZERO)
            } else {
                let s = (total_landed * *weight / weight_sum).round_dp(4);
                allocated_so_far += s;
                s
            };
            tx.execute(
                "UPDATE receipt_items SET allocated_landed_cost = ?1 WHERE id = ?2",
                params![share.to_string(), item_id],
            )?;
        }
        Ok(())
    }
}

/// Append the predicates of a [`PutAwayFilter`], shared by `list_put_aways`
/// and `count_put_aways`. A put-away has no warehouse column of its own: it
/// belongs to the warehouse of its receipt.
fn push_put_away_filters(
    sql: &mut String,
    params: &mut Vec<Box<dyn rusqlite::ToSql>>,
    filter: &PutAwayFilter,
) {
    if let Some(receipt_id) = filter.receipt_id {
        sql.push_str(" AND receipt_id = ?");
        params.push(Box::new(receipt_id.to_string()));
    }
    if let Some(warehouse_id) = filter.warehouse_id {
        sql.push_str(" AND receipt_id IN (SELECT id FROM receipts WHERE warehouse_id = ?)");
        params.push(Box::new(warehouse_id));
    }
    if let Some(status) = &filter.status {
        sql.push_str(" AND status = ?");
        params.push(Box::new(status.to_string()));
    }
    if let Some(assigned_to) = &filter.assigned_to {
        sql.push_str(" AND assigned_to = ?");
        params.push(Box::new(assigned_to.clone()));
    }
}

impl ReceivingRepository for SqliteReceivingRepository {
    /// Create a receipt and its lines.
    ///
    /// Header and lines are written in one transaction: on a bare connection a
    /// failure part-way through the line loop left a receipt whose
    /// `expected_quantity` header total counted lines that were never inserted.
    fn create_receipt(&self, input: CreateReceipt) -> Result<Receipt> {
        with_immediate_transaction(&self.pool, |tx| Self::create_receipt_tx(tx, input.clone()))
    }

    fn get_receipt(&self, id: Uuid) -> Result<Option<Receipt>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT * FROM receipts WHERE id = ?1").map_err(map_db_error)?;

        let mut rows = stmt.query(params![id.to_string()]).map_err(map_db_error)?;

        if let Some(row) = rows.next().map_err(map_db_error)? {
            Ok(Some(Self::row_to_receipt(row).map_err(map_db_error)?))
        } else {
            Ok(None)
        }
    }

    fn get_receipt_by_number(&self, number: &str) -> Result<Option<Receipt>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare("SELECT * FROM receipts WHERE receipt_number = ?1")
            .map_err(map_db_error)?;

        let mut rows = stmt.query(params![number]).map_err(map_db_error)?;

        if let Some(row) = rows.next().map_err(map_db_error)? {
            Ok(Some(Self::row_to_receipt(row).map_err(map_db_error)?))
        } else {
            Ok(None)
        }
    }

    fn update_receipt(&self, id: Uuid, input: UpdateReceipt) -> Result<Receipt> {
        let id_str = id.to_string();
        with_immediate_transaction(&self.pool, |tx| {
            let existing = Self::read_receipt_by_id_tx(tx, &id_str)?;

            for (label, value) in [
                ("freight_cost", input.freight_cost),
                ("duty_cost", input.duty_cost),
                ("other_landed_cost", input.other_landed_cost),
            ] {
                if value.is_some_and(|v| v < Decimal::ZERO) {
                    return Err(Self::smuggle(CommerceError::ValidationError(format!(
                        "Receipt {label} cannot be negative"
                    ))));
                }
            }

            let new_freight = input.freight_cost.unwrap_or(existing.freight_cost);
            let new_duty = input.duty_cost.unwrap_or(existing.duty_cost);
            let new_other = input.other_landed_cost.unwrap_or(existing.other_landed_cost);
            let landed_changed = new_freight != existing.freight_cost
                || new_duty != existing.duty_cost
                || new_other != existing.other_landed_cost;
            if landed_changed && existing.put_away_quantity > Decimal::ZERO {
                return Err(Self::smuggle(CommerceError::Conflict(
                    "Cannot modify landed costs after put-away has posted stock".into(),
                )));
            }

            let carrier = input.carrier.clone().or(existing.carrier);
            let tracking_number = input.tracking_number.clone().or(existing.tracking_number);
            let expected_date = input.expected_date.or(existing.expected_date);
            let notes = input.notes.clone().or(existing.notes);

            tx.execute(
                "UPDATE receipts SET carrier = ?1, tracking_number = ?2, expected_date = ?3, notes = ?4, freight_cost = ?5, duty_cost = ?6, other_landed_cost = ?7 WHERE id = ?8",
                params![
                    carrier,
                    tracking_number,
                    expected_date.map(|d| d.to_rfc3339()),
                    notes,
                    new_freight.to_string(),
                    new_duty.to_string(),
                    new_other.to_string(),
                    &id_str,
                ],
            )?;
            if landed_changed {
                Self::allocate_landed_costs_tx(tx, &id_str)?;
            }
            let updated = Self::read_receipt_by_id_tx(tx, &id_str)?;
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "receipt.updated",
                    aggregate_type: "receipt",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "id": &id_str,
                        "receipt_number": &updated.receipt_number,
                        "status": updated.status.to_string(),
                    }),
                },
            )?;
            Ok(updated)
        })
    }

    fn list_receipts(&self, filter: ReceiptFilter) -> Result<Vec<Receipt>> {
        let conn = self.conn()?;
        let mut sql = "SELECT * FROM receipts WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(warehouse_id) = filter.warehouse_id {
            sql.push_str(" AND warehouse_id = ?");
            params_vec.push(Box::new(warehouse_id));
        }

        if let Some(receipt_type) = filter.receipt_type {
            sql.push_str(" AND receipt_type = ?");
            params_vec.push(Box::new(receipt_type.to_string()));
        }

        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(status.to_string()));
        }

        if let Some(supplier_id) = filter.supplier_id {
            sql.push_str(" AND supplier_id = ?");
            params_vec.push(Box::new(supplier_id.to_string()));
        }

        if let Some(reference_id) = filter.reference_id {
            sql.push_str(" AND reference_id = ?");
            params_vec.push(Box::new(reference_id.to_string()));
        }

        if let Some(from_date) = filter.from_date {
            sql.push_str(" AND created_at >= ?");
            params_vec.push(Box::new(from_date.to_rfc3339()));
        }

        if let Some(to_date) = filter.to_date {
            sql.push_str(" AND created_at <= ?");
            params_vec.push(Box::new(to_date.to_rfc3339()));
        }

        sql.push_str(" ORDER BY created_at DESC");

        crate::sqlite::append_limit_offset(&mut sql, filter.limit, filter.offset);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();

        let mut rows = stmt.query(params_refs.as_slice()).map_err(map_db_error)?;

        let mut receipts = Vec::new();
        while let Some(row) = rows.next().map_err(map_db_error)? {
            receipts.push(Self::row_to_receipt(row).map_err(map_db_error)?);
        }

        Ok(receipts)
    }

    /// Delete a receipt that has not started receiving.
    ///
    /// The status check and the DELETE are one guarded statement, so a receipt
    /// that starts receiving concurrently can no longer be deleted between the
    /// check and the write.
    fn delete_receipt(&self, id: Uuid) -> Result<()> {
        let id_str = id.to_string();

        with_immediate_transaction(&self.pool, |tx| {
            let changed = tx.execute(
                "DELETE FROM receipts WHERE id = ?1 AND status = 'expected'",
                params![id_str],
            )?;
            if changed == 0 {
                return Err(Self::receipt_guard_error(tx, &id_str, |_| {
                    "Can only delete receipts in 'expected' status".into()
                }));
            }
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "receipt.deleted",
                    aggregate_type: "receipt",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "id": &id_str,
                    }),
                },
            )?;
            Ok(())
        })
    }

    /// Start receiving against a receipt ([`ReceiptStatus::Expected`] only).
    fn start_receiving(&self, id: Uuid) -> Result<Receipt> {
        with_immediate_transaction(&self.pool, |tx| Self::start_receiving_tx(tx, id))
    }

    /// Record received quantities against a receipt's lines.
    ///
    /// The whole operation — receipt status guard, the `Expected -> InProgress`
    /// flip, every line update and the header totals — runs in ONE `IMMEDIATE`
    /// transaction. Previously each statement ran on a bare connection, so a
    /// failure part-way through left the receipt half-applied (line quantities
    /// updated but the header totals stale, or vice versa) and concurrent
    /// receipts could interleave and lose each other's quantities.
    ///
    /// Guards, in order:
    /// 1. the receipt must exist, and be `Expected` or `InProgress` — the
    ///    statuses in which goods can still arrive;
    /// 2. each line's quantity must be positive and its rejected quantity
    ///    non-negative (mirroring the purchase-order `receive` guard);
    /// 3. the line must belong to *this* receipt;
    /// 4. re-read under the write lock, the cumulative received quantity may not
    ///    exceed the line's expected quantity. Without this cap 100 units could
    ///    be received against a 10-unit line, corrupting inventory and the
    ///    downstream three-way match.
    fn receive_items(&self, input: ReceiveItems) -> Result<Receipt> {
        with_immediate_transaction(&self.pool, |tx| Self::receive_items_tx(tx, input.clone()))
    }

    /// Complete receiving ([`ReceiptStatus::InProgress`] only).
    ///
    /// The header flip and the line-status sweep are one transaction: on a bare
    /// connection a failure between them left a `Received` receipt whose lines
    /// still claimed to be pending (or vice versa).
    fn complete_receiving(&self, id: Uuid) -> Result<Receipt> {
        with_immediate_transaction(&self.pool, |tx| Self::complete_receiving_tx(tx, id))
    }

    /// Cancel a receipt.
    ///
    /// Legal only while [`ReceiptStatus::can_cancel`] holds (`Expected` or
    /// `InProgress`); once goods are received the receipt is a record of what
    /// physically arrived. The check and the write are now one guarded
    /// statement, so a receipt cannot be cancelled by a caller that read its
    /// status just before another thread completed it.
    fn cancel_receipt(&self, id: Uuid) -> Result<Receipt> {
        with_immediate_transaction(&self.pool, |tx| Self::cancel_receipt_tx(tx, id))
    }

    fn get_receipt_items(&self, receipt_id: Uuid) -> Result<Vec<ReceiptItem>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare("SELECT * FROM receipt_items WHERE receipt_id = ?1 ORDER BY line_number")
            .map_err(map_db_error)?;

        let mut rows = stmt.query(params![receipt_id.to_string()]).map_err(map_db_error)?;

        let mut items = Vec::new();
        while let Some(row) = rows.next().map_err(map_db_error)? {
            items.push(Self::row_to_receipt_item(row).map_err(map_db_error)?);
        }

        Ok(items)
    }

    /// Count receipts matching `filter`.
    ///
    /// Applies exactly the filters `list_receipts` applies (and that the
    /// Postgres backend counts on); a count that ignored `receipt_type`,
    /// `supplier_id`, `reference_id` or the date window reported a page total
    /// for a different result set than the page itself.
    fn count_receipts(&self, filter: ReceiptFilter) -> Result<u64> {
        let conn = self.conn()?;
        let mut sql = "SELECT COUNT(*) FROM receipts WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(warehouse_id) = filter.warehouse_id {
            sql.push_str(" AND warehouse_id = ?");
            params_vec.push(Box::new(warehouse_id));
        }

        if let Some(receipt_type) = filter.receipt_type {
            sql.push_str(" AND receipt_type = ?");
            params_vec.push(Box::new(receipt_type.to_string()));
        }

        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(status.to_string()));
        }

        if let Some(supplier_id) = filter.supplier_id {
            sql.push_str(" AND supplier_id = ?");
            params_vec.push(Box::new(supplier_id.to_string()));
        }

        if let Some(reference_id) = filter.reference_id {
            sql.push_str(" AND reference_id = ?");
            params_vec.push(Box::new(reference_id.to_string()));
        }

        if let Some(from_date) = filter.from_date {
            sql.push_str(" AND created_at >= ?");
            params_vec.push(Box::new(from_date.to_rfc3339()));
        }

        if let Some(to_date) = filter.to_date {
            sql.push_str(" AND created_at <= ?");
            params_vec.push(Box::new(to_date.to_rfc3339()));
        }

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();

        let count: i64 =
            conn.query_row(&sql, params_refs.as_slice(), |row| row.get(0)).map_err(map_db_error)?;

        Ok(count as u64)
    }

    // Put-away operations

    /// Create a put-away task against a received line.
    ///
    /// Guards (all inside one `IMMEDIATE` transaction so two concurrent
    /// put-aways cannot both pass the cap):
    /// 1. `quantity` must be positive;
    /// 2. `receipt_item_id` must be a line of `receipt_id` — a line from
    ///    another receipt cannot be put away through this one;
    /// 3. the requested quantity plus every non-cancelled put-away already
    ///    planned for the line may not exceed the line's `received_quantity`.
    ///    Without this cap a 10-unit receipt could plan 10 + 10 and, once both
    ///    completed, report `put_away_quantity = 20` for stock that never
    ///    arrived.
    fn create_put_away(&self, input: CreatePutAway) -> Result<PutAway> {
        with_immediate_transaction(&self.pool, |tx| Self::create_put_away_tx(tx, input.clone()))
    }

    fn get_put_away(&self, id: Uuid) -> Result<Option<PutAway>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT * FROM put_aways WHERE id = ?1").map_err(map_db_error)?;

        let mut rows = stmt.query(params![id.to_string()]).map_err(map_db_error)?;

        if let Some(row) = rows.next().map_err(map_db_error)? {
            Ok(Some(Self::row_to_put_away(row).map_err(map_db_error)?))
        } else {
            Ok(None)
        }
    }

    fn list_put_aways(&self, filter: PutAwayFilter) -> Result<Vec<PutAway>> {
        let conn = self.conn()?;
        let mut sql = "SELECT * FROM put_aways WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        push_put_away_filters(&mut sql, &mut params_vec, &filter);

        sql.push_str(" ORDER BY created_at, id");
        crate::sqlite::append_uncapped_limit_offset(&mut sql, filter.limit, filter.offset);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();

        let mut rows = stmt.query(params_refs.as_slice()).map_err(map_db_error)?;

        let mut put_aways = Vec::new();
        while let Some(row) = rows.next().map_err(map_db_error)? {
            put_aways.push(Self::row_to_put_away(row).map_err(map_db_error)?);
        }

        Ok(put_aways)
    }

    /// Assign (or re-assign) a put-away task.
    ///
    /// Legal from `Pending`/`Assigned`; the UPDATE also writes
    /// `status = 'assigned'`, so assigning a started task would rewind it and
    /// assigning a completed one would resurrect it — dropping its quantity out
    /// of `receipts.put_away_quantity` on the next recompute.
    fn assign_put_away(&self, id: Uuid, assigned_to: &str) -> Result<PutAway> {
        with_immediate_transaction(&self.pool, |tx| Self::assign_put_away_tx(tx, id, assigned_to))
    }

    /// Start a put-away task (`Pending`/`Assigned` only).
    fn start_put_away(&self, id: Uuid) -> Result<PutAway> {
        with_immediate_transaction(&self.pool, |tx| Self::start_put_away_tx(tx, id))
    }

    /// Complete a put-away task, move the stock, and fold its quantity into the
    /// receipt.
    ///
    /// Legal from `Pending`/`Assigned`/`InProgress`. Completing a cancelled task
    /// used to succeed and add its quantity to `receipts.put_away_quantity` for
    /// stock that was never put away. The status flip, the stock effect and the
    /// receipt total are one transaction, so the receipt can never quote a
    /// total that excludes a put-away already marked completed, and stock can
    /// never move without the task recording it.
    ///
    /// **Stock effect** (this is where received goods actually enter stock —
    /// receiving itself only counts paperwork): the put-away's quantity is
    /// added to the destination location's on-hand and to the warehouse-level
    /// balance, with an `inventory_movements` receipt row for the audit trail.
    /// Completing twice is impossible — the guarded UPDATE matches zero rows the
    /// second time and raises a conflict before any stock moves — so the
    /// movement can never be double counted.
    fn complete_put_away(&self, input: CompletePutAway) -> Result<PutAway> {
        with_immediate_transaction(&self.pool, |tx| Self::complete_put_away_tx(tx, input.clone()))
    }

    /// Cancel a put-away task.
    ///
    /// Legal from `Pending`/`Assigned`/`InProgress`. A `Completed` task is
    /// refused: the stock has physically moved, and cancelling it would leave
    /// `receipts.put_away_quantity` counting a put-away that claims not to have
    /// happened (cancellation does not recompute that total).
    fn cancel_put_away(&self, id: Uuid) -> Result<PutAway> {
        with_immediate_transaction(&self.pool, |tx| Self::cancel_put_away_tx(tx, id))
    }

    fn get_pending_put_aways(&self, receipt_id: Uuid) -> Result<Vec<PutAway>> {
        self.list_put_aways(PutAwayFilter {
            receipt_id: Some(receipt_id),
            status: Some(PutAwayStatus::Pending),
            ..Default::default()
        })
    }

    /// Count put-aways matching `filter` (same filters as `list_put_aways`).
    fn count_put_aways(&self, filter: PutAwayFilter) -> Result<u64> {
        let conn = self.conn()?;
        let mut sql = "SELECT COUNT(*) FROM put_aways WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        push_put_away_filters(&mut sql, &mut params_vec, &filter);

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();

        let count: i64 =
            conn.query_row(&sql, params_refs.as_slice(), |row| row.get(0)).map_err(map_db_error)?;

        Ok(count as u64)
    }

    fn create_receipt_from_po(&self, po_id: Uuid, warehouse_id: i32) -> Result<Receipt> {
        with_immediate_transaction(&self.pool, |tx| {
            Self::create_receipt_tx(tx, Self::po_receipt_tx(tx, po_id, warehouse_id)?)
        })
    }

    fn create_receipts_batch(&self, inputs: Vec<CreateReceipt>) -> Result<BatchResult<Receipt>> {
        stateset_core::validate_batch_size(&inputs)?;
        let mut result = BatchResult::new();

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_receipt(input) {
                Ok(receipt) => result.record_success(receipt),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    fn get_receipts_batch(&self, ids: Vec<Uuid>) -> Result<Vec<Receipt>> {
        let mut receipts = Vec::new();
        for id in ids {
            if let Some(receipt) = self.get_receipt(id)? {
                receipts.push(receipt);
            }
        }
        Ok(receipts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteDatabase;
    use rust_decimal_macros::dec;
    use stateset_core::{
        CompletePutAway, CreateLocation, CreatePutAway, CreateReceipt, CreateReceiptItem,
        CreateWarehouse, LocationType, ReceiptItemStatus, ReceiptType, ReceiveItemLine,
        ReceiveItems, WarehouseRepository, WarehouseType,
    };

    /// A DB with warehouse id 1 and one receivable location; returns
    /// `(db, location_id)`.
    fn fresh_db_with_location() -> (SqliteDatabase, i32) {
        let db = SqliteDatabase::in_memory().expect("in-memory");
        let wh = db
            .warehouse()
            .create_warehouse(CreateWarehouse {
                code: "WH-PA".into(),
                name: "Put-away Test".into(),
                warehouse_type: WarehouseType::Distribution,
                ..Default::default()
            })
            .expect("seed warehouse");
        let loc = db
            .warehouse()
            .create_location(CreateLocation {
                warehouse_id: wh.id,
                code: Some("BULK-1".into()),
                location_type: LocationType::Bulk,
                is_receivable: Some(true),
                ..Default::default()
            })
            .expect("seed location");
        (db, loc.id)
    }

    fn put_away(
        repo: &SqliteReceivingRepository,
        receipt_id: Uuid,
        item_id: Uuid,
        location_id: i32,
        qty: Decimal,
    ) -> Result<PutAway> {
        repo.create_put_away(CreatePutAway {
            receipt_id,
            receipt_item_id: item_id,
            sku: "SKU-1".into(),
            from_location_id: None,
            to_location_id: location_id,
            quantity: qty,
            lot_id: None,
            assigned_to: None,
            notes: None,
        })
    }

    fn complete(repo: &SqliteReceivingRepository, id: Uuid) -> PutAway {
        repo.complete_put_away(CompletePutAway {
            put_away_id: id,
            actual_location_id: None,
            notes: None,
            completed_by: None,
        })
        .expect("complete put-away")
    }

    /// A receiving repo backed by a DB that already has warehouse id 1 seeded
    /// (receipts carry a FOREIGN KEY onto `warehouses`).
    fn fresh_repo() -> SqliteReceivingRepository {
        let db = SqliteDatabase::in_memory().expect("in-memory");
        db.warehouse()
            .create_warehouse(CreateWarehouse {
                code: "WH-RCV".into(),
                name: "Receiving Test".into(),
                warehouse_type: WarehouseType::Distribution,
                ..Default::default()
            })
            .expect("seed warehouse");
        db.receiving()
    }

    /// Create a receipt with a single line of the given expected quantity and
    /// return `(receipt_id, receipt_item_id)`.
    fn receipt_with_one_item(repo: &SqliteReceivingRepository, expected: Decimal) -> (Uuid, Uuid) {
        let receipt = repo
            .create_receipt(CreateReceipt {
                receipt_type: ReceiptType::PurchaseOrder,
                warehouse_id: 1,
                items: vec![CreateReceiptItem {
                    sku: "SKU-1".into(),
                    expected_quantity: expected,
                    ..Default::default()
                }],
                ..Default::default()
            })
            .expect("create receipt");
        let items = repo.get_receipt_items(receipt.id).expect("items");
        let item_id = items.first().expect("one item").id;
        (receipt.id, item_id)
    }

    fn item_status(
        repo: &SqliteReceivingRepository,
        receipt_id: Uuid,
        item_id: Uuid,
    ) -> ReceiptItemStatus {
        repo.get_receipt_items(receipt_id)
            .expect("items")
            .into_iter()
            .find(|i| i.id == item_id)
            .expect("item present")
            .status
    }

    fn receive(repo: &SqliteReceivingRepository, receipt_id: Uuid, item_id: Uuid, qty: Decimal) {
        repo.receive_items(ReceiveItems {
            receipt_id,
            items: vec![ReceiveItemLine {
                receipt_item_id: item_id,
                quantity_received: qty,
                quantity_rejected: None,
                rejection_reason: None,
                lot_number: None,
                serial_numbers: None,
                expiration_date: None,
                notes: None,
            }],
            receiving_location_id: None,
            received_by: None,
        })
        .expect("receive items");
    }

    fn item_received(repo: &SqliteReceivingRepository, receipt_id: Uuid, item_id: Uuid) -> Decimal {
        repo.get_receipt_items(receipt_id)
            .expect("items")
            .into_iter()
            .find(|i| i.id == item_id)
            .expect("item present")
            .received_quantity
    }

    /// The status guards are expressed as SQL string literals; if an enum's
    /// `Display` ever drifts from those literals the guards would silently stop
    /// matching (allowing everything, or nothing). Pin the mapping.
    #[test]
    fn status_sql_literals_match_enum_display() {
        assert_eq!(ReceiptStatus::Expected.to_string(), "expected");
        assert_eq!(ReceiptStatus::InProgress.to_string(), "in_progress");
        assert_eq!(ReceiptStatus::Received.to_string(), "received");
        assert_eq!(ReceiptStatus::Cancelled.to_string(), "cancelled");

        assert_eq!(ReceiptItemStatus::Received.to_string(), "received");
        assert_eq!(ReceiptItemStatus::PartiallyReceived.to_string(), "partially_received");
        assert_eq!(ReceiptItemStatus::Rejected.to_string(), "rejected");

        assert_eq!(PutAwayStatus::Pending.to_string(), "pending");
        assert_eq!(PutAwayStatus::Assigned.to_string(), "assigned");
        assert_eq!(PutAwayStatus::InProgress.to_string(), "in_progress");
        assert_eq!(PutAwayStatus::Completed.to_string(), "completed");
        assert_eq!(PutAwayStatus::Cancelled.to_string(), "cancelled");
    }

    #[test]
    fn create_receipt_from_po_copies_po_lines() {
        // Regression: the PO-line query selected a nonexistent `quantity` column
        // (schema has `quantity_ordered`), so this call always failed.
        use stateset_core::{
            CreatePurchaseOrder, CreatePurchaseOrderItem, CreateSupplier, PurchaseOrderRepository,
        };
        let db = SqliteDatabase::in_memory().expect("in-memory");
        db.warehouse()
            .create_warehouse(CreateWarehouse {
                code: "WH-PO".into(),
                name: "PO Receiving".into(),
                warehouse_type: WarehouseType::Distribution,
                ..Default::default()
            })
            .expect("seed warehouse");
        let supplier = db
            .purchase_orders()
            .create_supplier(CreateSupplier { name: "Acme".into(), ..Default::default() })
            .expect("supplier");
        let po = db
            .purchase_orders()
            .create(CreatePurchaseOrder {
                supplier_id: supplier.id,
                items: vec![CreatePurchaseOrderItem {
                    sku: "SKU-PO".into(),
                    name: "Widget".into(),
                    quantity: dec!(7),
                    unit_cost: dec!(3.50),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .expect("create PO");

        assert!(db.receiving().create_receipt_from_po(po.id.into(), 1).is_err());
        db.purchase_orders().submit_for_approval(po.id).unwrap();
        db.purchase_orders().approve(po.id, "approver").unwrap();
        db.purchase_orders().send(po.id).unwrap();

        let receipt =
            db.receiving().create_receipt_from_po(po.id.into(), 1).expect("receipt from PO");
        let items = db.receiving().get_receipt_items(receipt.id).expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].sku, "SKU-PO");
        assert_eq!(items[0].expected_quantity, dec!(7));
        assert_eq!(items[0].po_line_id, Some(po.items[0].id));
    }

    #[test]
    fn binding_create_receipt_from_po_rejects_unknown_po() {
        // Regression: the supplier lookup's `.ok()` swallowed the miss, so an
        // unknown PO id produced an empty Expected receipt.
        use stateset_core::ReceiptFilter;
        let (db, _) = fresh_db_with_location();
        let err = db
            .receiving()
            .create_receipt_from_po(Uuid::new_v4(), 1)
            .expect_err("unknown PO must be refused");
        assert!(matches!(err, CommerceError::NotFound), "got {err:?}");
        assert!(
            db.receiving().list_receipts(ReceiptFilter::default()).expect("list").is_empty(),
            "no receipt may be written for an unknown PO"
        );
    }

    #[test]
    fn two_partial_receipts_keep_received_quantity_exact() {
        // Regression: received_quantity is a TEXT column and was accumulated via
        // 'CAST(received_quantity AS REAL) + ?', so 0.1 + 0.2 stored as
        // 0.30000000000000004. With Decimal arithmetic it must be exactly 0.3.
        let repo = fresh_repo();
        let (rid, iid) = receipt_with_one_item(&repo, dec!(1));

        receive(&repo, rid, iid, dec!(0.1));
        receive(&repo, rid, iid, dec!(0.2));

        assert_eq!(item_received(&repo, rid, iid), dec!(0.3));
    }

    #[test]
    fn receipt_item_status_tracks_received_vs_expected_exactly() {
        let repo = fresh_repo();
        let (rid, iid) = receipt_with_one_item(&repo, dec!(0.3));

        // Partial receipt -> partially_received.
        receive(&repo, rid, iid, dec!(0.1));
        assert_eq!(item_status(&repo, rid, iid), ReceiptItemStatus::PartiallyReceived);

        // 0.1 + 0.2 == 0.3 exactly meets expected -> received (a float residue
        // of 0.30000000000000004 would also pass >=, but an under-count like
        // 0.29999999999999998 would wrongly stay partially_received).
        receive(&repo, rid, iid, dec!(0.2));
        assert_eq!(item_status(&repo, rid, iid), ReceiptItemStatus::Received);
        assert_eq!(item_received(&repo, rid, iid), dec!(0.3));
    }

    // ----- W1: put-away creation is capped at the received quantity -----

    #[test]
    fn create_put_away_rejects_non_positive_quantity() {
        let (db, loc) = fresh_db_with_location();
        let repo = db.receiving();
        let (rid, iid) = receipt_with_one_item(&repo, dec!(10));
        receive(&repo, rid, iid, dec!(10));

        for qty in [dec!(0), dec!(-1)] {
            let err = put_away(&repo, rid, iid, loc, qty).expect_err("must reject");
            assert!(matches!(err, CommerceError::ValidationError(_)), "got {err:?}");
        }
    }

    #[test]
    fn create_put_away_rejects_item_from_another_receipt() {
        let (db, loc) = fresh_db_with_location();
        let repo = db.receiving();
        let (rid_a, iid_a) = receipt_with_one_item(&repo, dec!(10));
        let (rid_b, _iid_b) = receipt_with_one_item(&repo, dec!(10));
        receive(&repo, rid_a, iid_a, dec!(10));

        let err = put_away(&repo, rid_b, iid_a, loc, dec!(1)).expect_err("wrong receipt");
        assert!(
            matches!(err, CommerceError::ValidationError(ref m) if m.contains("does not belong")),
            "got {err:?}"
        );

        let err = put_away(&repo, rid_a, Uuid::new_v4(), loc, dec!(1)).expect_err("unknown line");
        assert!(matches!(err, CommerceError::NotFound), "got {err:?}");
    }

    #[test]
    fn create_put_away_caps_cumulative_planned_quantity_at_received() {
        // Regression: receive 10, plan 10 + 10, complete both -> the receipt
        // reported put_away_quantity = 20 for stock that never arrived.
        let (db, loc) = fresh_db_with_location();
        let repo = db.receiving();
        let (rid, iid) = receipt_with_one_item(&repo, dec!(10));

        // Nothing received yet: nothing can be put away.
        let err = put_away(&repo, rid, iid, loc, dec!(1)).expect_err("nothing received");
        assert!(
            matches!(err, CommerceError::ValidationError(ref m) if m.contains("0 received")),
            "got {err:?}"
        );

        receive(&repo, rid, iid, dec!(10));
        let first = put_away(&repo, rid, iid, loc, dec!(6)).expect("6 of 10");
        let err = put_away(&repo, rid, iid, loc, dec!(5)).expect_err("6 + 5 > 10");
        match err {
            CommerceError::ValidationError(m) => {
                assert!(m.contains("10 received"), "{m}");
                assert!(m.contains("6 already planned"), "{m}");
                assert!(m.contains("4 available"), "{m}");
            }
            other => panic!("got {other:?}"),
        }
        let second = put_away(&repo, rid, iid, loc, dec!(4)).expect("exactly the remainder");

        complete(&repo, first.id);
        complete(&repo, second.id);
        let receipt = repo.get_receipt(rid).expect("get").expect("exists");
        assert_eq!(receipt.put_away_quantity, dec!(10));
    }

    #[test]
    fn competing_put_away_completions_record_one_receipt() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        let (db, loc) = fresh_db_with_location();
        let db = Arc::new(db);
        let repo = db.receiving();
        let (rid, iid) = receipt_with_one_item(&repo, dec!(2));
        receive(&repo, rid, iid, dec!(2));
        let task = put_away(&repo, rid, iid, loc, dec!(2)).expect("plan");
        let gate = Arc::new(Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let db = Arc::clone(&db);
                let gate = Arc::clone(&gate);
                thread::spawn(move || {
                    gate.wait();
                    db.receiving().complete_put_away(CompletePutAway {
                        put_away_id: task.id,
                        actual_location_id: None,
                        notes: None,
                        completed_by: None,
                    })
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().expect("thread")).collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1, "{results:?}");
        let receipt = db.receiving().get_receipt(rid).expect("get").expect("receipt");
        assert_eq!(receipt.put_away_quantity, dec!(2));
    }

    #[test]
    fn cancelled_put_away_frees_its_planned_quantity() {
        let (db, loc) = fresh_db_with_location();
        let repo = db.receiving();
        let (rid, iid) = receipt_with_one_item(&repo, dec!(10));
        receive(&repo, rid, iid, dec!(10));

        let planned = put_away(&repo, rid, iid, loc, dec!(10)).expect("plan all");
        assert!(put_away(&repo, rid, iid, loc, dec!(1)).is_err(), "line fully planned");
        repo.cancel_put_away(planned.id).expect("cancel");
        put_away(&repo, rid, iid, loc, dec!(10)).expect("capacity returned after cancel");
    }

    // ----- W3: expected_quantity = 0 is a blind receipt -----

    #[test]
    fn blind_receipt_line_accepts_any_positive_quantity() {
        let repo = fresh_repo();
        let (rid, iid) = receipt_with_one_item(&repo, dec!(0));

        receive(&repo, rid, iid, dec!(7));
        assert_eq!(item_received(&repo, rid, iid), dec!(7));
        assert_eq!(item_status(&repo, rid, iid), ReceiptItemStatus::Received);

        // Still open: more can arrive against a blind line.
        receive(&repo, rid, iid, dec!(3));
        assert_eq!(item_received(&repo, rid, iid), dec!(10));
        let receipt = repo.get_receipt(rid).expect("get").expect("exists");
        assert_eq!(receipt.received_quantity, dec!(10));
    }

    #[test]
    fn non_blind_line_is_still_capped_at_expected() {
        let repo = fresh_repo();
        let (rid, iid) = receipt_with_one_item(&repo, dec!(5));
        let err = repo
            .receive_items(ReceiveItems {
                receipt_id: rid,
                items: vec![ReceiveItemLine {
                    receipt_item_id: iid,
                    quantity_received: dec!(6),
                    quantity_rejected: None,
                    rejection_reason: None,
                    lot_number: None,
                    serial_numbers: None,
                    expiration_date: None,
                    notes: None,
                }],
                receiving_location_id: None,
                received_by: None,
            })
            .expect_err("over-receipt");
        assert!(matches!(err, CommerceError::ValidationError(_)), "got {err:?}");
    }
}
