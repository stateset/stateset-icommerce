//! PostgreSQL implementation for receiving management

use super::{block_on, map_db_error};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::postgres::PgPool;
use sqlx::{FromRow, Postgres, QueryBuilder};
use stateset_core::{
    BatchResult, CommerceError, CompletePutAway, CreatePutAway, CreateReceipt, CreateReceiptItem,
    PutAway, PutAwayFilter, PutAwayStatus, Receipt, ReceiptFilter, ReceiptItem, ReceiptItemStatus,
    ReceiptStatus, ReceiptType, ReceiveItems, ReceivingRepository, Result, UpdateReceipt,
    generate_receipt_number, validate_batch_size,
};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PgReceivingRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct ReceiptRow {
    id: Uuid,
    receipt_number: String,
    receipt_type: String,
    status: String,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    supplier_id: Option<Uuid>,
    warehouse_id: i32,
    carrier: Option<String>,
    tracking_number: Option<String>,
    expected_date: Option<DateTime<Utc>>,
    received_date: Option<DateTime<Utc>>,
    completed_date: Option<DateTime<Utc>>,
    expected_quantity: Decimal,
    received_quantity: Decimal,
    pending_inspection_quantity: Decimal,
    put_away_quantity: Decimal,
    freight_cost: Decimal,
    duty_cost: Decimal,
    other_landed_cost: Decimal,
    notes: Option<String>,
    created_by: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ReceiptItemRow {
    id: Uuid,
    receipt_id: Uuid,
    line_number: i32,
    sku: String,
    description: Option<String>,
    po_line_id: Option<Uuid>,
    expected_quantity: Decimal,
    received_quantity: Decimal,
    rejected_quantity: Decimal,
    unit_cost: Option<Decimal>,
    allocated_landed_cost: Decimal,
    lot_number: Option<String>,
    serial_numbers: Option<String>,
    expiration_date: Option<DateTime<Utc>>,
    status: String,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct PutAwayRow {
    id: Uuid,
    receipt_id: Uuid,
    receipt_item_id: Uuid,
    sku: String,
    from_location_id: Option<i32>,
    to_location_id: i32,
    quantity: Decimal,
    lot_id: Option<Uuid>,
    status: String,
    assigned_to: Option<String>,
    started_at: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
}

/// Append the predicates of a [`PutAwayFilter`], shared by
/// `list_put_aways_async` and `count_put_aways_async`. A put-away has no
/// warehouse column of its own: it belongs to the warehouse of its receipt.
fn push_put_away_filters(builder: &mut QueryBuilder<'_, Postgres>, filter: &PutAwayFilter) {
    if let Some(receipt_id) = filter.receipt_id {
        builder.push(" AND receipt_id = ").push_bind(receipt_id);
    }
    if let Some(warehouse_id) = filter.warehouse_id {
        builder
            .push(" AND receipt_id IN (SELECT id FROM receipts WHERE warehouse_id = ")
            .push_bind(warehouse_id)
            .push(")");
    }
    if let Some(status) = &filter.status {
        builder.push(" AND status = ").push_bind(status.to_string());
    }
    if let Some(assigned_to) = &filter.assigned_to {
        builder.push(" AND assigned_to = ").push_bind(assigned_to.clone());
    }
}

impl PgReceivingRepository {
    async fn validate_destination_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        receipt: Uuid,
        location: i32,
    ) -> Result<()> {
        let valid: Option<i32> = sqlx::query_scalar("SELECT l.id FROM locations l JOIN warehouses w ON w.id = l.warehouse_id JOIN receipts r ON r.warehouse_id = w.id WHERE r.id = $1 AND l.id = $2 AND l.is_active AND l.is_receivable AND w.is_active FOR SHARE OF l, w")
            .bind(receipt).bind(location).fetch_optional(tx.as_mut()).await.map_err(map_db_error)?;
        if valid.is_none() {
            return Err(CommerceError::ValidationError(
                "Put-away destination must be active, receivable, and in the receipt warehouse"
                    .into(),
            ));
        }
        Ok(())
    }

    pub(super) async fn po_receipt_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        po_id: Uuid,
        warehouse_id: i32,
    ) -> Result<CreateReceipt> {
        let (supplier_id, status): (Option<Uuid>, String) = sqlx::query_as(
            "SELECT supplier_id, status FROM purchase_orders WHERE id = $1 FOR UPDATE",
        )
        .bind(po_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        if !matches!(status.as_str(), "sent" | "acknowledged" | "partially_received") {
            return Err(CommerceError::Conflict(format!(
                "Cannot receive purchase order in status '{status}'"
            )));
        }
        let rows: Vec<(Uuid, String, Option<String>, Decimal, Decimal)> = sqlx::query_as("SELECT id, sku, name, quantity_ordered - quantity_received, unit_cost FROM purchase_order_items WHERE purchase_order_id = $1 AND quantity_ordered > quantity_received ORDER BY id")
            .bind(po_id).fetch_all(tx.as_mut()).await.map_err(map_db_error)?;
        let items: Vec<_> = rows
            .into_iter()
            .map(|(id, sku, description, expected_quantity, cost)| CreateReceiptItem {
                po_line_id: Some(id),
                sku,
                description,
                expected_quantity,
                unit_cost: Some(cost),
                ..Default::default()
            })
            .collect();
        if items.is_empty() {
            return Err(CommerceError::Conflict(
                "Purchase order has no outstanding quantities".into(),
            ));
        }
        Ok(CreateReceipt {
            receipt_type: ReceiptType::PurchaseOrder,
            reference_type: Some("purchase_order".into()),
            reference_id: Some(po_id),
            supplier_id,
            warehouse_id,
            items,
            ..Default::default()
        })
    }

    pub(super) async fn receive_po_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        po_id: Uuid,
        input: stateset_core::ReceivePurchaseOrderItems,
    ) -> Result<()> {
        let outstanding = Self::po_receipt_tx(tx, po_id, input.warehouse_id).await?;
        let selected = crate::po_receipt::select(outstanding, &input)?;
        let valid: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM locations l JOIN warehouses w ON w.id = l.warehouse_id WHERE l.id = $1 AND l.warehouse_id = $2 AND l.is_active AND l.is_receivable AND w.is_active)")
            .bind(input.receiving_location_id).bind(input.warehouse_id).fetch_one(tx.as_mut()).await.map_err(map_db_error)?;
        if !valid {
            return Err(CommerceError::ValidationError("Receiving location must be active, receivable, and belong to the specified active warehouse".into()));
        }
        let receipt = Self::create_receipt_tx(tx, selected).await?;
        let lines = sqlx::query_as::<_, ReceiptItemRow>(
            "SELECT * FROM receipt_items WHERE receipt_id = $1 ORDER BY line_number",
        )
        .bind(receipt.id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(map_db_error)?;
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
        )
        .await?;
        Self::complete_receiving_tx(tx, receipt.id).await?;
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
            )
            .await?;
            Self::complete_put_away_tx(
                tx,
                CompletePutAway {
                    put_away_id: task.id,
                    actual_location_id: None,
                    completed_by: None,
                    notes: None,
                },
            )
            .await?;
        }
        Ok(())
    }

    async fn read_put_away_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<PutAway> {
        let row = sqlx::query_as::<_, PutAwayRow>("SELECT * FROM put_aways WHERE id = $1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        Self::row_to_put_away(row)
    }

    async fn receipt_lot_pg(
        conn: &mut sqlx::PgConnection,
        receipt: Uuid,
        item: Uuid,
        sku: &str,
        requested_lot: Option<Uuid>,
    ) -> Result<Option<Uuid>> {
        // Serialize with cancellation and receipt quantity changes.
        let status: String =
            sqlx::query_scalar("SELECT status FROM receipts WHERE id = $1 FOR UPDATE")
                .bind(receipt)
                .fetch_optional(&mut *conn)
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        if status == "cancelled" {
            return Err(CommerceError::Conflict("Cannot put away a cancelled receipt".into()));
        }
        let (line_sku, lot_number): (String, Option<String>) = sqlx::query_as(
            "SELECT sku, lot_number FROM receipt_items WHERE id = $1 AND receipt_id = $2",
        )
        .bind(item)
        .bind(receipt)
        .fetch_optional(&mut *conn)
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        if line_sku != sku {
            return Err(CommerceError::ValidationError(
                "Put-away SKU must match the receipt line".into(),
            ));
        }
        let lot = if let Some(number) = lot_number {
            Some(
                sqlx::query_scalar::<_, Uuid>(
                    "SELECT id FROM lots WHERE lot_number = $1 AND sku = $2",
                )
                .bind(number)
                .bind(sku)
                .fetch_optional(&mut *conn)
                .await
                .map_err(map_db_error)?
                .ok_or_else(|| {
                    CommerceError::ValidationError(
                        "Receipt lot must be registered for this SKU before put-away".into(),
                    )
                })?,
            )
        } else {
            None
        };
        if requested_lot.is_some() && requested_lot != lot {
            return Err(CommerceError::ValidationError(
                "Put-away lot must match the receipt line".into(),
            ));
        }
        Ok(lot)
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_receipt(row: ReceiptRow) -> Result<Receipt> {
        let ReceiptRow {
            id,
            receipt_number,
            receipt_type,
            status,
            reference_type,
            reference_id,
            supplier_id,
            warehouse_id,
            carrier,
            tracking_number,
            expected_date,
            received_date,
            completed_date,
            expected_quantity,
            received_quantity,
            pending_inspection_quantity,
            put_away_quantity,
            freight_cost,
            duty_cost,
            other_landed_cost,
            notes,
            created_by,
            created_at,
            updated_at,
        } = row;

        let receipt_type: ReceiptType = receipt_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid receipt.receipt_type '{}': {}",
                receipt_type, e
            ))
        })?;
        let status: ReceiptStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid receipt.status '{}': {}", status, e))
        })?;

        Ok(Receipt {
            id,
            receipt_number,
            receipt_type,
            status,
            reference_type,
            reference_id,
            supplier_id,
            warehouse_id,
            carrier,
            tracking_number,
            expected_date,
            received_date,
            completed_date,
            expected_quantity,
            received_quantity,
            pending_inspection_quantity,
            put_away_quantity,
            freight_cost,
            duty_cost,
            other_landed_cost,
            notes,
            created_by,
            created_at,
            updated_at,
        })
    }

    fn row_to_receipt_item(row: ReceiptItemRow) -> Result<ReceiptItem> {
        let ReceiptItemRow {
            id,
            receipt_id,
            line_number,
            sku,
            description,
            po_line_id,
            expected_quantity,
            received_quantity,
            rejected_quantity,
            unit_cost,
            allocated_landed_cost,
            lot_number,
            serial_numbers,
            expiration_date,
            status,
            notes,
            created_at,
            updated_at,
        } = row;

        let status: ReceiptItemStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid receipt_item.status '{}': {}", status, e))
        })?;

        Ok(ReceiptItem {
            id,
            receipt_id,
            line_number,
            sku,
            description,
            po_line_id,
            expected_quantity,
            received_quantity,
            rejected_quantity,
            unit_cost,
            allocated_landed_cost,
            lot_number,
            serial_numbers,
            expiration_date,
            status,
            notes,
            created_at,
            updated_at,
        })
    }

    fn row_to_put_away(row: PutAwayRow) -> Result<PutAway> {
        let PutAwayRow {
            id,
            receipt_id,
            receipt_item_id,
            sku,
            from_location_id,
            to_location_id,
            quantity,
            lot_id,
            status,
            assigned_to,
            started_at,
            completed_at,
            notes,
            created_at,
        } = row;

        let status: PutAwayStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid put_away.status '{}': {}", status, e))
        })?;

        Ok(PutAway {
            id,
            receipt_id,
            receipt_item_id,
            sku,
            from_location_id,
            to_location_id,
            quantity,
            lot_id,
            status,
            assigned_to,
            started_at,
            completed_at,
            notes,
            created_at,
        })
    }

    /// Recompute a receipt's header quantities from its lines, on the same
    /// connection (and so inside the same transaction) that changed them.
    async fn update_receipt_totals(conn: &mut sqlx::PgConnection, receipt_id: Uuid) -> Result<()> {
        let (expected_total, received_total): (Decimal, Decimal) = sqlx::query_as(
            "SELECT COALESCE(SUM(expected_quantity), 0), COALESCE(SUM(received_quantity), 0) FROM receipt_items WHERE receipt_id = $1",
        )
        .bind(receipt_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(map_db_error)?;

        sqlx::query(
            "UPDATE receipts SET expected_quantity = $1, received_quantity = $2 WHERE id = $3",
        )
        .bind(expected_total)
        .bind(received_total)
        .bind(receipt_id)
        .execute(conn)
        .await
        .map_err(map_db_error)?;

        Ok(())
    }

    async fn allocate_landed_costs_on(
        conn: &mut sqlx::PgConnection,
        receipt_id: Uuid,
    ) -> Result<()> {
        let (freight, duty, other): (Decimal, Decimal, Decimal) = sqlx::query_as(
            "SELECT freight_cost, duty_cost, other_landed_cost FROM receipts WHERE id = $1",
        )
        .bind(receipt_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(map_db_error)?;
        let total_landed = freight + duty + other;

        let items: Vec<(Uuid, Decimal, Decimal, Decimal, Option<Decimal>)> = sqlx::query_as(
            "SELECT id, expected_quantity, received_quantity, rejected_quantity, unit_cost
             FROM receipt_items WHERE receipt_id = $1 ORDER BY line_number, id",
        )
        .bind(receipt_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(map_db_error)?;

        if items.is_empty() {
            return Ok(());
        }
        if total_landed <= Decimal::ZERO {
            sqlx::query("UPDATE receipt_items SET allocated_landed_cost = 0 WHERE receipt_id = $1")
                .bind(receipt_id)
                .execute(&mut *conn)
                .await
                .map_err(map_db_error)?;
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
            sqlx::query("UPDATE receipt_items SET allocated_landed_cost = 0 WHERE receipt_id = $1")
                .bind(receipt_id)
                .execute(&mut *conn)
                .await
                .map_err(map_db_error)?;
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
            sqlx::query("UPDATE receipt_items SET allocated_landed_cost = $1 WHERE id = $2")
                .bind(share)
                .bind(item_id)
                .execute(&mut *conn)
                .await
                .map_err(map_db_error)?;
        }
        Ok(())
    }

    /// Error for a guarded receipt write that matched no row: `NotFound` when
    /// the receipt is gone, otherwise the `ValidationError` callers already
    /// expect, built from the status that actually blocked the write.
    async fn receipt_guard_error(
        conn: &mut sqlx::PgConnection,
        id: Uuid,
        message: impl Fn(&str) -> String,
    ) -> CommerceError {
        let current: Option<String> =
            sqlx::query_scalar("SELECT status FROM receipts WHERE id = $1")
                .bind(id)
                .fetch_optional(conn)
                .await
                .ok()
                .flatten();
        current.map_or(CommerceError::NotFound, |status| {
            CommerceError::ValidationError(message(&status))
        })
    }

    /// Error for a status-guarded put-away UPDATE that matched no row: either
    /// the row is gone (`NotFound`) or its status forbids the transition
    /// (`Conflict`, naming the status that blocked it).
    async fn put_away_conflict(
        conn: &mut sqlx::PgConnection,
        id: Uuid,
        action: &str,
    ) -> CommerceError {
        let current: Option<String> =
            sqlx::query_scalar("SELECT status FROM put_aways WHERE id = $1")
                .bind(id)
                .fetch_optional(conn)
                .await
                .ok()
                .flatten();
        current.map_or(CommerceError::NotFound, |status| {
            CommerceError::Conflict(format!("cannot {action} put-away {id}: status is {status}"))
        })
    }

    /// Create a receipt and its lines.
    ///
    /// Header and lines are written in one transaction: run separately on the
    /// pool, a failure part-way through the line loop left a receipt whose
    /// `expected_quantity` header total counted lines that were never inserted.
    pub async fn create_receipt_async(&self, input: CreateReceipt) -> Result<Receipt> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_receipt_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn create_receipt_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: CreateReceipt,
    ) -> Result<Receipt> {
        let mut initial_freight = Decimal::ZERO;
        if input.reference_type.as_deref() == Some("purchase_order") {
            let po = input.reference_id.ok_or_else(|| {
                CommerceError::ValidationError("PO receipt requires a purchase order ID".into())
            })?;
            let outstanding = Self::po_receipt_tx(tx, po, input.warehouse_id).await?;
            crate::po_receipt::validate(&input, &outstanding)?;

            let po_shipping: Decimal =
                sqlx::query_scalar("SELECT shipping_cost FROM purchase_orders WHERE id = $1")
                    .bind(po)
                    .fetch_one(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
            if po_shipping > Decimal::ZERO {
                let already_allocated: Decimal = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(freight_cost), 0) FROM receipts WHERE reference_type = 'purchase_order' AND reference_id = $1 AND status != 'cancelled'",
                )
                .bind(po)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
                let remaining_freight = (po_shipping - already_allocated).max(Decimal::ZERO);
                if remaining_freight > Decimal::ZERO {
                    let outstanding_qty: Decimal =
                        outstanding.items.iter().map(|i| i.expected_quantity).sum();
                    let this_qty: Decimal = input.items.iter().map(|i| i.expected_quantity).sum();
                    if this_qty >= outstanding_qty {
                        initial_freight = remaining_freight;
                    } else {
                        let po_rows: Vec<(Decimal, Decimal)> = sqlx::query_as(
                            "SELECT quantity_ordered, unit_cost FROM purchase_order_items WHERE purchase_order_id = $1",
                        )
                        .bind(po)
                        .fetch_all(tx.as_mut())
                        .await
                        .map_err(map_db_error)?;
                        let po_total_value: Decimal = po_rows.iter().map(|(q, c)| *q * *c).sum();
                        let po_total_qty: Decimal = po_rows.iter().map(|(q, _)| *q).sum();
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
            return Err(CommerceError::ValidationError(
                "PO lines require a purchase_order receipt reference".into(),
            ));
        }

        let now = Utc::now();
        let id = Uuid::new_v4();
        let receipt_number = input.receipt_number.unwrap_or_else(generate_receipt_number);

        let expected_total: Decimal = input.items.iter().map(|i| i.expected_quantity).sum();

        sqlx::query(
            r#"
            INSERT INTO receipts (
                id, receipt_number, receipt_type, status, reference_type, reference_id,
                supplier_id, warehouse_id, carrier, tracking_number, expected_date, expected_quantity,
                freight_cost, duty_cost, other_landed_cost, notes, created_by, created_at, updated_at
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,0,0,$14,$15,$16,$16)
            "#,
        )
        .bind(id)
        .bind(&receipt_number)
        .bind(input.receipt_type.to_string())
        .bind(ReceiptStatus::Expected.to_string())
        .bind(&input.reference_type)
        .bind(input.reference_id)
        .bind(input.supplier_id)
        .bind(input.warehouse_id)
        .bind(&input.carrier)
        .bind(&input.tracking_number)
        .bind(input.expected_date)
        .bind(expected_total)
        .bind(initial_freight)
        .bind(&input.notes)
        .bind(&input.created_by)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        for (idx, item) in input.items.iter().enumerate() {
            let item_id = Uuid::new_v4();
            sqlx::query(
                r#"
                INSERT INTO receipt_items (
                    id, receipt_id, line_number, sku, description, po_line_id,
                    expected_quantity, unit_cost, lot_number, expiration_date, notes, created_at, updated_at
                ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$12)
                "#,
            )
            .bind(item_id)
            .bind(id)
            .bind((idx + 1) as i32)
            .bind(&item.sku)
            .bind(&item.description)
            .bind(item.po_line_id)
            .bind(item.expected_quantity)
            .bind(item.unit_cost)
            .bind(&item.lot_number)
            .bind(item.expiration_date)
            .bind(&item.notes)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }

        if initial_freight > Decimal::ZERO {
            Self::allocate_landed_costs_on(tx.as_mut(), id).await?;
        }

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.created",
                aggregate_type: "receipt",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "receipt_number": &receipt_number,
                    "receipt_type": input.receipt_type.to_string(),
                    "warehouse_id": input.warehouse_id,
                    "reference_type": &input.reference_type,
                    "reference_id": input.reference_id.map(|r| r.to_string()),
                    "expected_quantity": expected_total.to_string(),
                    "item_count": input.items.len(),
                }),
            },
        )
        .await?;

        let row = sqlx::query_as::<_, ReceiptRow>("SELECT * FROM receipts WHERE id = $1")
            .bind(id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or_else(|| CommerceError::DatabaseError("Failed to create receipt".into()))?;

        Self::row_to_receipt(row)
    }

    pub async fn get_receipt_async(&self, id: Uuid) -> Result<Option<Receipt>> {
        let row = sqlx::query_as::<_, ReceiptRow>("SELECT * FROM receipts WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_receipt).transpose()
    }

    pub async fn get_receipt_by_number_async(&self, number: &str) -> Result<Option<Receipt>> {
        let row =
            sqlx::query_as::<_, ReceiptRow>("SELECT * FROM receipts WHERE receipt_number = $1")
                .bind(number)
                .fetch_optional(&self.pool)
                .await
                .map_err(map_db_error)?;

        row.map(Self::row_to_receipt).transpose()
    }

    pub async fn update_receipt_async(&self, id: Uuid, input: UpdateReceipt) -> Result<Receipt> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        for (label, value) in [
            ("freight_cost", input.freight_cost),
            ("duty_cost", input.duty_cost),
            ("other_landed_cost", input.other_landed_cost),
        ] {
            if value.is_some_and(|v| v < Decimal::ZERO) {
                return Err(CommerceError::ValidationError(format!(
                    "Receipt {label} cannot be negative"
                )));
            }
        }
        let existing_row =
            sqlx::query_as::<_, ReceiptRow>("SELECT * FROM receipts WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let existing = Self::row_to_receipt(existing_row)?;
        let new_freight = input.freight_cost.unwrap_or(existing.freight_cost);
        let new_duty = input.duty_cost.unwrap_or(existing.duty_cost);
        let new_other = input.other_landed_cost.unwrap_or(existing.other_landed_cost);
        let landed_changed = new_freight != existing.freight_cost
            || new_duty != existing.duty_cost
            || new_other != existing.other_landed_cost;
        if landed_changed && existing.put_away_quantity > Decimal::ZERO {
            return Err(CommerceError::Conflict(
                "Cannot modify landed costs after put-away has posted stock".into(),
            ));
        }

        let row = sqlx::query_as::<_, ReceiptRow>(
            r#"
            UPDATE receipts SET
                carrier = COALESCE($1, carrier),
                tracking_number = COALESCE($2, tracking_number),
                expected_date = COALESCE($3, expected_date),
                notes = COALESCE($4, notes),
                freight_cost = $5,
                duty_cost = $6,
                other_landed_cost = $7
            WHERE id = $8
            RETURNING *
            "#,
        )
        .bind(input.carrier)
        .bind(input.tracking_number)
        .bind(input.expected_date)
        .bind(input.notes)
        .bind(new_freight)
        .bind(new_duty)
        .bind(new_other)
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        if landed_changed {
            Self::allocate_landed_costs_on(tx.as_mut(), id).await?;
        }
        let updated = Self::row_to_receipt(row)?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.updated",
                aggregate_type: "receipt",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "receipt_number": &updated.receipt_number,
                    "status": updated.status.to_string(),
                }),
            },
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(updated)
    }

    pub async fn list_receipts_async(&self, filter: ReceiptFilter) -> Result<Vec<Receipt>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM receipts WHERE 1=1");

        if let Some(warehouse_id) = filter.warehouse_id {
            builder.push(" AND warehouse_id = ").push_bind(warehouse_id);
        }
        if let Some(receipt_type) = filter.receipt_type {
            builder.push(" AND receipt_type = ").push_bind(receipt_type.to_string());
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(supplier_id) = filter.supplier_id {
            builder.push(" AND supplier_id = ").push_bind(supplier_id);
        }
        if let Some(reference_id) = filter.reference_id {
            builder.push(" AND reference_id = ").push_bind(reference_id);
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND created_at >= ").push_bind(from_date);
        }
        if let Some(to_date) = filter.to_date {
            builder.push(" AND created_at <= ").push_bind(to_date);
        }

        builder.push(" ORDER BY created_at DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<ReceiptRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_receipt).collect::<Result<Vec<_>>>()
    }

    /// Delete a receipt that has not started receiving.
    ///
    /// The status check and the DELETE are one guarded statement, so a receipt
    /// that starts receiving concurrently can no longer be deleted between the
    /// check and the write.
    pub async fn delete_receipt_async(&self, id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        let changed = sqlx::query("DELETE FROM receipts WHERE id = $1 AND status = 'expected'")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
        if changed == 0 {
            return Err(Self::receipt_guard_error(tx.as_mut(), id, |_| {
                "Can only delete receipts in 'expected' status".into()
            })
            .await);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.deleted",
                aggregate_type: "receipt",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                }),
            },
        )
        .await?;

        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    /// Start receiving against a receipt ([`ReceiptStatus::Expected`] only).
    pub async fn start_receiving_async(&self, id: Uuid) -> Result<Receipt> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::start_receiving_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn start_receiving_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<Receipt> {
        let now = Utc::now();

        let changed = sqlx::query(
            "UPDATE receipts SET status = $1, received_date = $2
             WHERE id = $3 AND status = 'expected'",
        )
        .bind(ReceiptStatus::InProgress.to_string())
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if changed == 0 {
            return Err(Self::receipt_guard_error(tx.as_mut(), id, |_| {
                "Can only start receiving for 'expected' receipts".into()
            })
            .await);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.started",
                aggregate_type: "receipt",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "status": ReceiptStatus::InProgress.to_string(),
                }),
            },
        )
        .await?;

        let row = sqlx::query_as::<_, ReceiptRow>("SELECT * FROM receipts WHERE id = $1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        Self::row_to_receipt(row)
    }

    /// Record received quantities against a receipt's lines.
    ///
    /// The whole operation — receipt status guard, the `Expected -> InProgress`
    /// flip, every line update and the header totals — runs in ONE transaction,
    /// with `SELECT ... FOR UPDATE` on the receipt and on each line being
    /// received. Previously each statement ran on the pool, so a failure
    /// part-way through left the receipt half-applied (line quantities updated
    /// but the header totals stale, or vice versa) and concurrent receipts could
    /// interleave.
    ///
    /// Guards, in order (identical to the SQLite backend):
    /// 1. the receipt must exist, and be `Expected` or `InProgress` — the
    ///    statuses in which goods can still arrive;
    /// 2. each line's quantity must be positive and its rejected quantity
    ///    non-negative (mirroring the purchase-order `receive` guard);
    /// 3. the line must belong to *this* receipt;
    /// 4. re-read under the row lock, the cumulative received quantity may not
    ///    exceed the line's expected quantity. Without this cap 100 units could
    ///    be received against a 10-unit line, corrupting inventory and the
    ///    downstream three-way match.
    pub async fn receive_items_async(&self, input: ReceiveItems) -> Result<Receipt> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::receive_items_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn receive_items_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: ReceiveItems,
    ) -> Result<Receipt> {
        let now = Utc::now();
        let receipt_id = input.receipt_id;

        let status_str: String =
            sqlx::query_scalar("SELECT status FROM receipts WHERE id = $1 FOR UPDATE")
                .bind(receipt_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let status: ReceiptStatus = status_str.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid receipt.status '{status_str}': {e}"))
        })?;

        if status != ReceiptStatus::InProgress && status != ReceiptStatus::Expected {
            return Err(CommerceError::ValidationError(
                "Receipt must be 'expected' or 'in_progress' to receive items".into(),
            ));
        }

        if status == ReceiptStatus::Expected {
            sqlx::query("UPDATE receipts SET status = $1, received_date = $2 WHERE id = $3")
                .bind(ReceiptStatus::InProgress.to_string())
                .bind(now)
                .bind(receipt_id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        }

        for line in &input.items {
            let reject_qty = line.quantity_rejected.unwrap_or(Decimal::ZERO);

            if line.quantity_received <= Decimal::ZERO {
                return Err(CommerceError::ValidationError(
                    "Received quantity must be greater than zero".into(),
                ));
            }
            if reject_qty < Decimal::ZERO {
                return Err(CommerceError::ValidationError(
                    "Rejected quantity cannot be negative".into(),
                ));
            }
            if reject_qty > line.quantity_received {
                return Err(CommerceError::ValidationError(
                    "Rejected quantity cannot exceed received quantity".into(),
                ));
            }

            // Locked read of the line, scoped by `receipt_id` so a line
            // belonging to another receipt cannot be received through this one.
            let (cur_received, cur_rejected, expected, cur_status): (
                Decimal,
                Decimal,
                Decimal,
                String,
            ) = sqlx::query_as(
                "SELECT received_quantity, rejected_quantity, expected_quantity, status
                 FROM receipt_items WHERE id = $1 AND receipt_id = $2 FOR UPDATE",
            )
            .bind(line.receipt_item_id)
            .bind(receipt_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or(CommerceError::NotFound)?;

            let new_received = cur_received + line.quantity_received;
            let new_rejected = cur_rejected + reject_qty;

            // `expected_quantity = 0` marks a blind receipt: any positive
            // quantity is accepted and the line is `received` in full.
            let blind = expected == Decimal::ZERO;
            if !blind && new_received > expected {
                return Err(CommerceError::ValidationError(format!(
                    "Receiving {new_received} would exceed expected quantity {expected} for receipt item {}",
                    line.receipt_item_id
                )));
            }

            let serial_str =
                super::receipt_serials::register(tx, line, input.received_by.as_deref(), now)
                    .await?;

            let new_accepted = (new_received - new_rejected).max(Decimal::ZERO);
            let new_status = if new_received >= expected {
                if new_accepted.is_zero() { "rejected" } else { "received" }
            } else if new_received > Decimal::ZERO {
                "partially_received"
            } else {
                cur_status.as_str()
            };

            sqlx::query(
                r#"
                UPDATE receipt_items SET
                    received_quantity = $1,
                    rejected_quantity = $2,
                    lot_number = COALESCE($3, lot_number),
                    serial_numbers = COALESCE($4, serial_numbers),
                    expiration_date = COALESCE($5, expiration_date),
                    notes = COALESCE($6, notes),
                    status = $8
                WHERE id = $7
                "#,
            )
            .bind(new_received)
            .bind(new_rejected)
            .bind(&line.lot_number)
            .bind(serial_str)
            .bind(line.expiration_date)
            .bind(&line.notes)
            .bind(line.receipt_item_id)
            .bind(new_status)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }

        let (reference_type, reference_id, put_away_qty, freight, duty, other): (
            Option<String>,
            Option<Uuid>,
            Decimal,
            Decimal,
            Decimal,
            Decimal,
        ) = sqlx::query_as(
            "SELECT reference_type, reference_id, put_away_quantity, freight_cost, duty_cost, other_landed_cost FROM receipts WHERE id = $1",
        )
        .bind(receipt_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if reference_type.as_deref() == Some("purchase_order") {
            let mut items = Vec::new();
            for line in &input.items {
                let accepted_qty =
                    line.quantity_received - line.quantity_rejected.unwrap_or(Decimal::ZERO);
                if accepted_qty <= Decimal::ZERO {
                    continue;
                }
                let po_line: Option<Uuid> = sqlx::query_scalar(
                    "SELECT po_line_id FROM receipt_items WHERE id = $1 AND receipt_id = $2",
                )
                .bind(line.receipt_item_id)
                .bind(receipt_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
                let item_id = po_line.ok_or_else(|| {
                    CommerceError::ValidationError(
                        "PO receipt line is missing its PO line reference".into(),
                    )
                })?;
                items.push(stateset_core::ReceivePurchaseOrderItem {
                    item_id,
                    quantity_received: accepted_qty,
                    notes: line.notes.clone(),
                });
            }
            if !items.is_empty() {
                let po = reference_id.ok_or_else(|| {
                    CommerceError::ValidationError("PO receipt is missing its PO reference".into())
                })?;
                super::purchase_orders::PgPurchaseOrderRepository::receive_quantities_tx(
                    tx, po, &items,
                )
                .await?;
            }
        }

        Self::update_receipt_totals(tx.as_mut(), receipt_id).await?;
        if put_away_qty.is_zero() && (freight + duty + other) > Decimal::ZERO {
            Self::allocate_landed_costs_on(tx.as_mut(), receipt_id).await?;
        }

        let row = sqlx::query_as::<_, ReceiptRow>("SELECT * FROM receipts WHERE id = $1")
            .bind(receipt_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or_else(|| CommerceError::DatabaseError("Failed to retrieve receipt".into()))?;
        let updated = Self::row_to_receipt(row)?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.items_received",
                aggregate_type: "receipt",
                aggregate_id: &receipt_id.to_string(),
                payload: serde_json::json!({
                    "id": receipt_id.to_string(),
                    "status": updated.status.to_string(),
                    "received_quantity": updated.received_quantity.to_string(),
                    "item_count": input.items.len(),
                }),
            },
        )
        .await?;

        Ok(updated)
    }

    /// Complete receiving ([`ReceiptStatus::InProgress`] only).
    ///
    /// The status guard is now part of the header UPDATE and runs in the same
    /// transaction as the line sweep, so a receipt cannot be completed twice by
    /// two callers that both read `in_progress` before either wrote.
    pub async fn complete_receiving_async(&self, id: Uuid) -> Result<Receipt> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::complete_receiving_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn complete_receiving_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<Receipt> {
        let now = Utc::now();

        // Complete the receipt header and mark its non-rejected line items
        // `received` in one transaction (matching the SQLite backend, which marks
        // items received on completion — the Postgres path previously updated only
        // the header, leaving items in their prior status).

        let changed = sqlx::query(
            "UPDATE receipts SET status = $1, completed_date = $2
             WHERE id = $3 AND status = 'in_progress'",
        )
        .bind(ReceiptStatus::Received.to_string())
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if changed == 0 {
            return Err(Self::receipt_guard_error(tx.as_mut(), id, |_| {
                "Can only complete 'in_progress' receipts".into()
            })
            .await);
        }

        // Line statuses remain derived from the quantities actually received.

        let row = sqlx::query_as::<_, ReceiptRow>("SELECT * FROM receipts WHERE id = $1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let completed = Self::row_to_receipt(row)?;
        if completed.put_away_quantity.is_zero() && completed.total_landed_cost() > Decimal::ZERO {
            Self::allocate_landed_costs_on(tx.as_mut(), id).await?;
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.completed",
                aggregate_type: "receipt",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "receipt_number": &completed.receipt_number,
                    "status": completed.status.to_string(),
                    "received_quantity": completed.received_quantity.to_string(),
                }),
            },
        )
        .await?;

        Ok(completed)
    }

    /// Cancel a receipt.
    ///
    /// Legal only while [`ReceiptStatus::can_cancel`] holds (`Expected` or
    /// `InProgress`); once goods are received the receipt is a record of what
    /// physically arrived. The check and the write are now one guarded
    /// statement.
    pub async fn cancel_receipt_async(&self, id: Uuid) -> Result<Receipt> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::cancel_receipt_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn cancel_receipt_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<Receipt> {
        let (previous_status, blocked): (String, bool) = sqlx::query_as("SELECT status, COALESCE(reference_type = 'purchase_order', FALSE) AND received_quantity > 0 FROM receipts WHERE id = $1 FOR UPDATE")
            .bind(id).fetch_optional(tx.as_mut()).await.map_err(map_db_error)?.ok_or(CommerceError::NotFound)?;
        if blocked {
            return Err(CommerceError::Conflict(
                "Cannot cancel a PO receipt after quantities have been received".into(),
            ));
        }
        let changed = sqlx::query(
            "UPDATE receipts SET status = $1
             WHERE id = $2 AND status IN ('expected', 'in_progress')",
        )
        .bind(ReceiptStatus::Cancelled.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if changed == 0 {
            return Err(Self::receipt_guard_error(tx.as_mut(), id, |status| {
                format!("Cannot cancel a receipt in {status} status (goods already received)")
            })
            .await);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "receipt.cancelled",
                aggregate_type: "receipt",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "previous_status": previous_status,
                    "status": ReceiptStatus::Cancelled.to_string(),
                }),
            },
        )
        .await?;

        let row = sqlx::query_as::<_, ReceiptRow>("SELECT * FROM receipts WHERE id = $1")
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        Self::row_to_receipt(row)
    }

    pub async fn get_receipt_items_async(&self, receipt_id: Uuid) -> Result<Vec<ReceiptItem>> {
        let rows = sqlx::query_as::<_, ReceiptItemRow>(
            "SELECT * FROM receipt_items WHERE receipt_id = $1 ORDER BY line_number",
        )
        .bind(receipt_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_receipt_item).collect::<Result<Vec<_>>>()
    }

    pub async fn count_receipts_async(&self, filter: ReceiptFilter) -> Result<u64> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM receipts WHERE 1=1");

        if let Some(warehouse_id) = filter.warehouse_id {
            builder.push(" AND warehouse_id = ").push_bind(warehouse_id);
        }
        if let Some(receipt_type) = filter.receipt_type {
            builder.push(" AND receipt_type = ").push_bind(receipt_type.to_string());
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(supplier_id) = filter.supplier_id {
            builder.push(" AND supplier_id = ").push_bind(supplier_id);
        }
        if let Some(reference_id) = filter.reference_id {
            builder.push(" AND reference_id = ").push_bind(reference_id);
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND created_at >= ").push_bind(from_date);
        }
        if let Some(to_date) = filter.to_date {
            builder.push(" AND created_at <= ").push_bind(to_date);
        }

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    /// Create a put-away task against a received line.
    ///
    /// Guards (inside one transaction, with `SELECT ... FOR UPDATE` on the
    /// receipt line so two concurrent put-aways serialize on the cap):
    /// 1. `quantity` must be positive;
    /// 2. `receipt_item_id` must be a line of `receipt_id`;
    /// 3. the requested quantity plus every non-cancelled put-away already
    ///    planned for the line may not exceed the line's `received_quantity`.
    pub async fn create_put_away_async(&self, input: CreatePutAway) -> Result<PutAway> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_put_away_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn create_put_away_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: CreatePutAway,
    ) -> Result<PutAway> {
        if input.quantity <= Decimal::ZERO {
            return Err(CommerceError::ValidationError(
                "Put-away quantity must be greater than zero".into(),
            ));
        }
        Self::validate_destination_tx(tx, input.receipt_id, input.to_location_id).await?;
        let now = Utc::now();
        let id = Uuid::new_v4();
        let item_id = input.receipt_item_id;

        // Ownership first, as on SQLite: the lot lookup below is scoped to the
        // receipt and would report a foreign line as missing.
        let (owner, received, rejected): (Uuid, Decimal, Decimal) = sqlx::query_as(
            "SELECT receipt_id, received_quantity, rejected_quantity FROM receipt_items WHERE id = $1 FOR UPDATE",
        )
        .bind(item_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        if owner != input.receipt_id {
            return Err(CommerceError::ValidationError(format!(
                "Receipt item {item_id} does not belong to receipt {}",
                input.receipt_id
            )));
        }
        let accepted = (received - rejected).max(Decimal::ZERO);
        let lot_id =
            Self::receipt_lot_pg(tx.as_mut(), input.receipt_id, item_id, &input.sku, input.lot_id)
                .await?;

        let (planned,): (Decimal,) = sqlx::query_as(
            "SELECT COALESCE(SUM(quantity), 0) FROM put_aways
             WHERE receipt_item_id = $1 AND status != 'cancelled'",
        )
        .bind(item_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        if planned + input.quantity > accepted {
            return Err(CommerceError::ValidationError(format!(
                "Cannot put away {} of receipt item {item_id}: {received} received, {rejected} rejected ({accepted} accepted), {planned} already planned, {} available",
                input.quantity,
                accepted - planned
            )));
        }

        sqlx::query(
            r#"
            INSERT INTO put_aways (
                id, receipt_id, receipt_item_id, sku, from_location_id, to_location_id,
                quantity, lot_id, assigned_to, notes, created_at
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
            "#,
        )
        .bind(id)
        .bind(input.receipt_id)
        .bind(item_id)
        .bind(&input.sku)
        .bind(input.from_location_id)
        .bind(input.to_location_id)
        .bind(input.quantity)
        .bind(lot_id)
        .bind(&input.assigned_to)
        .bind(&input.notes)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "put_away.created",
                aggregate_type: "put_away",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "receipt_id": input.receipt_id.to_string(),
                    "receipt_item_id": item_id.to_string(),
                    "sku": &input.sku,
                    "to_location_id": input.to_location_id,
                    "quantity": input.quantity.to_string(),
                }),
            },
        )
        .await?;

        Self::read_put_away_tx(tx, id).await
    }

    pub async fn get_put_away_async(&self, id: Uuid) -> Result<Option<PutAway>> {
        let row = sqlx::query_as::<_, PutAwayRow>("SELECT * FROM put_aways WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_put_away).transpose()
    }

    pub async fn list_put_aways_async(&self, filter: PutAwayFilter) -> Result<Vec<PutAway>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM put_aways WHERE 1=1");
        push_put_away_filters(&mut builder, &filter);

        builder.push(" ORDER BY created_at, id");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<PutAwayRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_put_away).collect::<Result<Vec<_>>>()
    }

    /// Assign (or re-assign) a put-away task.
    ///
    /// Legal from `Pending`/`Assigned`; the UPDATE also writes
    /// `status = 'assigned'`, so assigning a started task would rewind it and
    /// assigning a completed one would resurrect it — dropping its quantity out
    /// of `receipts.put_away_quantity` on the next recompute.
    pub async fn assign_put_away_async(&self, id: Uuid, assigned_to: &str) -> Result<PutAway> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::assign_put_away_tx(&mut tx, id, assigned_to).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn assign_put_away_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
        assigned_to: &str,
    ) -> Result<PutAway> {
        let changed = sqlx::query(
            "UPDATE put_aways SET assigned_to = $1, status = $2
             WHERE id = $3 AND status IN ('pending', 'assigned')",
        )
        .bind(assigned_to)
        .bind(PutAwayStatus::Assigned.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if changed == 0 {
            return Err(Self::put_away_conflict(tx.as_mut(), id, "assign").await);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "put_away.assigned",
                aggregate_type: "put_away",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "status": PutAwayStatus::Assigned.to_string(),
                }),
            },
        )
        .await?;

        Self::read_put_away_tx(tx, id).await
    }

    /// Start a put-away task (`Pending`/`Assigned` only).
    pub async fn start_put_away_async(&self, id: Uuid) -> Result<PutAway> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::start_put_away_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn start_put_away_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<PutAway> {
        let now = Utc::now();

        let changed = sqlx::query(
            "UPDATE put_aways SET status = $1, started_at = $2
             WHERE id = $3 AND status IN ('pending', 'assigned')",
        )
        .bind(PutAwayStatus::InProgress.to_string())
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if changed == 0 {
            return Err(Self::put_away_conflict(tx.as_mut(), id, "start").await);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "put_away.started",
                aggregate_type: "put_away",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "status": PutAwayStatus::InProgress.to_string(),
                }),
            },
        )
        .await?;

        Self::read_put_away_tx(tx, id).await
    }

    /// Complete a put-away task, move the stock, and fold its quantity into the
    /// receipt.
    ///
    /// Legal from `Pending`/`Assigned`/`InProgress`. Completing a cancelled task
    /// used to succeed and add its quantity to `receipts.put_away_quantity` for
    /// stock that was never put away. The status flip, the stock effect and the
    /// receipt total are one transaction.
    ///
    /// **Stock effect** (mirrors the SQLite backend): the quantity is added to
    /// the destination location's on-hand and to the warehouse-level balance,
    /// with an `inventory_movements` receipt row. This is where received goods
    /// actually enter stock — receiving itself only counts paperwork. The
    /// guarded UPDATE matches zero rows on a second attempt, so completing twice
    /// raises a conflict before any stock moves.
    pub async fn complete_put_away_async(&self, input: CompletePutAway) -> Result<PutAway> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::complete_put_away_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn complete_put_away_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: CompletePutAway,
    ) -> Result<PutAway> {
        let now = Utc::now();
        let id = input.put_away_id;

        let existing =
            sqlx::query_as::<_, PutAwayRow>("SELECT * FROM put_aways WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let lot = Self::receipt_lot_pg(
            tx.as_mut(),
            existing.receipt_id,
            existing.receipt_item_id,
            &existing.sku,
            existing.lot_id,
        )
        .await?;
        if lot != existing.lot_id {
            return Err(CommerceError::Conflict(
                "Receipt lot changed after put-away was planned".into(),
            ));
        }
        let receipt_id = existing.receipt_id;
        let to_location = input.actual_location_id.unwrap_or(existing.to_location_id);
        Self::validate_destination_tx(tx, existing.receipt_id, to_location).await?;

        let changed = sqlx::query(
            "UPDATE put_aways SET status = $1, to_location_id = $2, completed_at = $3, notes = COALESCE($4, notes)
             WHERE id = $5 AND status IN ('pending', 'assigned', 'in_progress')",
        )
        .bind(PutAwayStatus::Completed.to_string())
        .bind(to_location)
        .bind(now)
        .bind(input.notes)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if changed == 0 {
            return Err(Self::put_away_conflict(tx.as_mut(), id, "complete").await);
        }

        let (put_away_total,): (Decimal,) = sqlx::query_as(
            "SELECT COALESCE(SUM(quantity), 0) FROM put_aways WHERE receipt_id = $1 AND status = 'completed'",
        )
        .bind(receipt_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        sqlx::query("UPDATE receipts SET put_away_quantity = $1 WHERE id = $2")
            .bind(put_away_total)
            .bind(receipt_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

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
            now,
        )
        .await?;

        super::receipt_serials::place(
            tx,
            existing.receipt_item_id,
            existing.id,
            existing.quantity,
            to_location,
            now,
        )
        .await?;

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "put_away.completed",
                aggregate_type: "put_away",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "receipt_id": existing.receipt_id.to_string(),
                    "sku": &existing.sku,
                    "to_location_id": to_location,
                    "quantity": existing.quantity.to_string(),
                }),
            },
        )
        .await?;

        Self::read_put_away_tx(tx, id).await
    }

    /// Cancel a put-away task.
    ///
    /// Legal from `Pending`/`Assigned`/`InProgress`. A `Completed` task is
    /// refused: the stock has physically moved, and cancelling it would leave
    /// `receipts.put_away_quantity` counting a put-away that claims not to have
    /// happened (cancellation does not recompute that total).
    pub async fn cancel_put_away_async(&self, id: Uuid) -> Result<PutAway> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::cancel_put_away_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn cancel_put_away_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<PutAway> {
        let changed = sqlx::query(
            "UPDATE put_aways SET status = $1
             WHERE id = $2 AND status IN ('pending', 'assigned', 'in_progress')",
        )
        .bind(PutAwayStatus::Cancelled.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if changed == 0 {
            return Err(Self::put_away_conflict(tx.as_mut(), id, "cancel").await);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "put_away.cancelled",
                aggregate_type: "put_away",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "status": PutAwayStatus::Cancelled.to_string(),
                }),
            },
        )
        .await?;

        Self::read_put_away_tx(tx, id).await
    }

    pub async fn get_pending_put_aways_async(&self, receipt_id: Uuid) -> Result<Vec<PutAway>> {
        self.list_put_aways_async(PutAwayFilter {
            receipt_id: Some(receipt_id),
            status: Some(PutAwayStatus::Pending),
            ..Default::default()
        })
        .await
    }

    /// Count put-aways matching `filter` (same filters as
    /// `list_put_aways_async`).
    pub async fn count_put_aways_async(&self, filter: PutAwayFilter) -> Result<u64> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM put_aways WHERE 1=1");
        push_put_away_filters(&mut builder, &filter);

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    pub async fn create_receipt_from_po_async(
        &self,
        po_id: Uuid,
        warehouse_id: i32,
    ) -> Result<Receipt> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let input = Self::po_receipt_tx(&mut tx, po_id, warehouse_id).await?;
        let receipt = Self::create_receipt_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(receipt)
    }

    pub async fn create_receipts_batch_async(
        &self,
        inputs: Vec<CreateReceipt>,
    ) -> Result<BatchResult<Receipt>> {
        validate_batch_size(&inputs)?;

        let mut result = BatchResult::with_capacity(inputs.len());

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_receipt_async(input).await {
                Ok(receipt) => result.record_success(receipt),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    pub async fn get_receipts_batch_async(&self, ids: Vec<Uuid>) -> Result<Vec<Receipt>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM receipts WHERE id IN (");
        {
            let mut separated = builder.separated(", ");
            for id in ids {
                separated.push_bind(id);
            }
        }
        builder.push(")");

        let rows = builder
            .build_query_as::<ReceiptRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_receipt).collect::<Result<Vec<_>>>()
    }
}

impl ReceivingRepository for PgReceivingRepository {
    fn create_receipt(&self, input: CreateReceipt) -> Result<Receipt> {
        block_on(self.create_receipt_async(input))
    }

    fn get_receipt(&self, id: Uuid) -> Result<Option<Receipt>> {
        block_on(self.get_receipt_async(id))
    }

    fn get_receipt_by_number(&self, number: &str) -> Result<Option<Receipt>> {
        block_on(self.get_receipt_by_number_async(number))
    }

    fn update_receipt(&self, id: Uuid, input: UpdateReceipt) -> Result<Receipt> {
        block_on(self.update_receipt_async(id, input))
    }

    fn list_receipts(&self, filter: ReceiptFilter) -> Result<Vec<Receipt>> {
        block_on(self.list_receipts_async(filter))
    }

    fn delete_receipt(&self, id: Uuid) -> Result<()> {
        block_on(self.delete_receipt_async(id))
    }

    fn start_receiving(&self, id: Uuid) -> Result<Receipt> {
        block_on(self.start_receiving_async(id))
    }

    fn receive_items(&self, input: ReceiveItems) -> Result<Receipt> {
        block_on(self.receive_items_async(input))
    }

    fn complete_receiving(&self, id: Uuid) -> Result<Receipt> {
        block_on(self.complete_receiving_async(id))
    }

    fn cancel_receipt(&self, id: Uuid) -> Result<Receipt> {
        block_on(self.cancel_receipt_async(id))
    }

    fn get_receipt_items(&self, receipt_id: Uuid) -> Result<Vec<ReceiptItem>> {
        block_on(self.get_receipt_items_async(receipt_id))
    }

    fn count_receipts(&self, filter: ReceiptFilter) -> Result<u64> {
        block_on(self.count_receipts_async(filter))
    }

    fn create_put_away(&self, input: CreatePutAway) -> Result<PutAway> {
        block_on(self.create_put_away_async(input))
    }

    fn get_put_away(&self, id: Uuid) -> Result<Option<PutAway>> {
        block_on(self.get_put_away_async(id))
    }

    fn list_put_aways(&self, filter: PutAwayFilter) -> Result<Vec<PutAway>> {
        block_on(self.list_put_aways_async(filter))
    }

    fn assign_put_away(&self, id: Uuid, assigned_to: &str) -> Result<PutAway> {
        block_on(self.assign_put_away_async(id, assigned_to))
    }

    fn start_put_away(&self, id: Uuid) -> Result<PutAway> {
        block_on(self.start_put_away_async(id))
    }

    fn complete_put_away(&self, input: CompletePutAway) -> Result<PutAway> {
        block_on(self.complete_put_away_async(input))
    }

    fn cancel_put_away(&self, id: Uuid) -> Result<PutAway> {
        block_on(self.cancel_put_away_async(id))
    }

    fn get_pending_put_aways(&self, receipt_id: Uuid) -> Result<Vec<PutAway>> {
        block_on(self.get_pending_put_aways_async(receipt_id))
    }

    fn count_put_aways(&self, filter: PutAwayFilter) -> Result<u64> {
        block_on(self.count_put_aways_async(filter))
    }

    fn create_receipt_from_po(&self, po_id: Uuid, warehouse_id: i32) -> Result<Receipt> {
        block_on(self.create_receipt_from_po_async(po_id, warehouse_id))
    }

    fn create_receipts_batch(&self, inputs: Vec<CreateReceipt>) -> Result<BatchResult<Receipt>> {
        block_on(self.create_receipts_batch_async(inputs))
    }

    fn get_receipts_batch(&self, ids: Vec<Uuid>) -> Result<Vec<Receipt>> {
        block_on(self.get_receipts_batch_async(ids))
    }
}
