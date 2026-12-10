//! SQLite implementation of the vendor return repository

use super::{
    map_db_error, parse_datetime_opt_row, parse_datetime_row, parse_decimal_row, parse_enum_row,
    parse_uuid_opt_row, parse_uuid_row, resolve_currency_in_tx, with_immediate_transaction,
};
use chrono::Utc;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::OptionalExtension;
use stateset_core::{
    CommerceError, CreateVendorReturn, CurrencyCode, Result, VendorReturn, VendorReturnFilter,
    VendorReturnId, VendorReturnItem, VendorReturnItemId, VendorReturnReason, VendorReturnStatus,
};

#[derive(Debug)]
pub struct SqliteVendorReturnRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqliteVendorReturnRepository {
    pub(super) fn create_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreateVendorReturn,
    ) -> rusqlite::Result<VendorReturn> {
        if input.items.is_empty() {
            return Err(super::bins::smuggle(CommerceError::ValidationError(
                "a vendor return requires at least one item".into(),
            )));
        }
        let id = VendorReturnId::new();
        let id_str = id.to_string();
        let now_str = Utc::now().to_rfc3339();
        let number = format!("VR-{}", &id_str[..8]);
        let currency = resolve_currency_in_tx(input.currency, tx)?;
        super::vendor_return_stock::validate_create(tx, input, currency, &now_str)?;
        tx.execute(
            "INSERT INTO vendor_returns (id, number, supplier_id, purchase_order_id, status, currency, credit_generated, notes, created_at, updated_at, warehouse_id)
             VALUES (?, ?, ?, ?, 'draft', ?, 0, ?, ?, ?, ?)",
            rusqlite::params![
                &id_str,
                &number,
                input.supplier_id.to_string(),
                input.purchase_order_id.map(|p| p.to_string()),
                currency.to_string(),
                &input.notes,
                &now_str,
                &now_str,
                input.warehouse_id,
            ],
        )?;
        for item in &input.items {
            tx.execute(
                "INSERT INTO vendor_return_items (id, vendor_return_id, product_id, sku, quantity, unit_cost, reason, source_location_id, lot_id)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                rusqlite::params![
                    VendorReturnItemId::new().to_string(),
                    &id_str,
                    item.product_id.to_string(),
                    &item.sku,
                    item.quantity.to_string(),
                    item.unit_cost.to_string(),
                    item.reason.to_string(),
                    item.source_location_id,
                    item.lot_id.map(|id| id.to_string()),
                ],
            )?;
        }
        let created = Self::load_full(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "vendor_return.created",
                aggregate_type: "vendor_return",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "number": created.number,
                    "supplier_id": created.supplier_id,
                    "purchase_order_id": created.purchase_order_id,
                    "warehouse_id": created.warehouse_id,
                    "currency": created.currency.to_string(),
                    "item_count": created.items.len(),
                    "status": created.status.to_string(),
                }),
            },
        )?;
        Ok(created)
    }
    pub(super) fn submit_tx(
        tx: &rusqlite::Transaction<'_>,
        id: VendorReturnId,
    ) -> rusqlite::Result<VendorReturn> {
        let id_str = id.to_string();
        let now = Utc::now().to_rfc3339();
        if Self::current_status(tx, &id_str)? != VendorReturnStatus::Draft {
            return Err(Self::conflict("only draft vendor returns can be submitted"));
        }
        let rows = tx.execute(
            "UPDATE vendor_returns SET status = 'pending', updated_at = ? WHERE id = ?",
            rusqlite::params![&now, &id_str],
        )?;
        if rows != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        let submitted = Self::load_full(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "vendor_return.submitted",
                aggregate_type: "vendor_return",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "status": submitted.status.to_string(),
                }),
            },
        )?;
        Ok(submitted)
    }
    pub(super) fn process_tx(
        tx: &rusqlite::Transaction<'_>,
        id: VendorReturnId,
        generate_credit: bool,
    ) -> rusqlite::Result<VendorReturn> {
        let id_str = id.to_string();
        let now = Utc::now().to_rfc3339();
        if !generate_credit {
            return Err(super::bins::smuggle(CommerceError::ValidationError(
                "Processing a vendor return requires its linked credit; enable generate_credit"
                    .into(),
            )));
        }
        if Self::current_status(tx, &id_str)? != VendorReturnStatus::Pending {
            return Err(Self::conflict("Only submitted vendor returns can be processed"));
        }
        super::vendor_return_stock::process(tx, id.into(), &now)?;
        Self::load_full(tx, &id_str)
    }
    pub(super) fn cancel_tx(
        tx: &rusqlite::Transaction<'_>,
        id: VendorReturnId,
    ) -> rusqlite::Result<VendorReturn> {
        let id_str = id.to_string();
        let now = Utc::now().to_rfc3339();
        if Self::current_status(tx, &id_str)? == VendorReturnStatus::Processed {
            return Err(Self::conflict("processed vendor returns cannot be cancelled"));
        }
        let rows = tx.execute(
            "UPDATE vendor_returns SET status = 'cancelled', updated_at = ? WHERE id = ?",
            rusqlite::params![&now, &id_str],
        )?;
        if rows != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        let cancelled = Self::load_full(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "vendor_return.cancelled",
                aggregate_type: "vendor_return",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "status": cancelled.status.to_string(),
                }),
            },
        )?;
        Ok(cancelled)
    }

    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn conn(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))
    }

    fn row_to_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<VendorReturnItem> {
        Ok(VendorReturnItem {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "vendor_return_item", "id")?.into(),
            vendor_return_id: parse_uuid_row(
                &row.get::<_, String>("vendor_return_id")?,
                "vendor_return_item",
                "vendor_return_id",
            )?
            .into(),
            product_id: parse_uuid_row(
                &row.get::<_, String>("product_id")?,
                "vendor_return_item",
                "product_id",
            )?
            .into(),
            sku: row.get("sku")?,
            source_location_id: row.get("source_location_id")?,
            lot_id: parse_uuid_opt_row(row.get("lot_id")?, "vendor_return_item", "lot_id")?,
            quantity: parse_decimal_row(
                &row.get::<_, String>("quantity")?,
                "vendor_return_item",
                "quantity",
            )?,
            unit_cost: parse_decimal_row(
                &row.get::<_, String>("unit_cost")?,
                "vendor_return_item",
                "unit_cost",
            )?,
            reason: parse_enum_row::<VendorReturnReason>(
                &row.get::<_, String>("reason")?,
                "vendor_return_item",
                "reason",
            )?,
        })
    }

    fn row_to_head(row: &rusqlite::Row<'_>) -> rusqlite::Result<VendorReturn> {
        Ok(VendorReturn {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "vendor_return", "id")?.into(),
            number: row.get("number")?,
            supplier_id: parse_uuid_row(
                &row.get::<_, String>("supplier_id")?,
                "vendor_return",
                "supplier_id",
            )?,
            purchase_order_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("purchase_order_id")?,
                "vendor_return",
                "purchase_order_id",
            )?,
            warehouse_id: row.get("warehouse_id")?,
            status: parse_enum_row::<VendorReturnStatus>(
                &row.get::<_, String>("status")?,
                "vendor_return",
                "status",
            )?,
            currency: parse_enum_row::<CurrencyCode>(
                &row.get::<_, String>("currency")?,
                "vendor_return",
                "currency",
            )?,
            items: Vec::new(),
            credit_generated: row.get::<_, i32>("credit_generated")? != 0,
            notes: row.get("notes")?,
            processed_at: parse_datetime_opt_row(
                row.get::<_, Option<String>>("processed_at")?,
                "vendor_return",
                "processed_at",
            )?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "vendor_return",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "vendor_return",
                "updated_at",
            )?,
        })
    }

    fn load_items(
        conn: &rusqlite::Connection,
        id: &str,
    ) -> rusqlite::Result<Vec<VendorReturnItem>> {
        let mut stmt = conn
            .prepare("SELECT * FROM vendor_return_items WHERE vendor_return_id = ? ORDER BY sku")?;
        stmt.query_map([id], Self::row_to_item)?.collect()
    }

    fn load_items_batch(
        conn: &rusqlite::Connection,
        ids: &[String],
    ) -> rusqlite::Result<std::collections::HashMap<String, Vec<VendorReturnItem>>> {
        let mut map: std::collections::HashMap<String, Vec<VendorReturnItem>> =
            std::collections::HashMap::with_capacity(ids.len());
        for chunk in ids.chunks(500) {
            let placeholders = super::build_in_clause(chunk.len());
            let sql = format!(
                "SELECT * FROM vendor_return_items WHERE vendor_return_id IN ({placeholders}) ORDER BY sku"
            );
            let mut stmt = conn.prepare(&sql)?;
            let param_refs: Vec<&dyn rusqlite::types::ToSql> =
                chunk.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
            let rows = stmt.query_map(param_refs.as_slice(), |row| {
                let parent: String = row.get("vendor_return_id")?;
                Ok((parent, Self::row_to_item(row)?))
            })?;
            for row in rows {
                let (parent, item) = row?;
                map.entry(parent).or_default().push(item);
            }
        }
        Ok(map)
    }

    fn load_full(conn: &rusqlite::Connection, id: &str) -> rusqlite::Result<VendorReturn> {
        let mut head =
            conn.query_row("SELECT * FROM vendor_returns WHERE id = ?", [id], Self::row_to_head)?;
        head.items = Self::load_items(conn, id)?;
        Ok(head)
    }

    /// Guard a status transition, returning the current status or `NoRows`.
    fn current_status(tx: &rusqlite::Connection, id: &str) -> rusqlite::Result<VendorReturnStatus> {
        let s: Option<String> = tx
            .query_row("SELECT status FROM vendor_returns WHERE id = ?", [id], |r| r.get(0))
            .optional()?;
        let s = s.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        parse_enum_row::<VendorReturnStatus>(&s, "vendor_return", "status")
    }

    fn conflict(msg: &str) -> rusqlite::Error {
        rusqlite::Error::ToSqlConversionFailure(Box::new(CommerceError::Conflict(msg.to_string())))
    }
}

impl stateset_core::VendorReturnRepository for SqliteVendorReturnRepository {
    fn create(&self, input: CreateVendorReturn) -> Result<VendorReturn> {
        with_immediate_transaction(&self.pool, |tx| Self::create_tx(tx, &input))
    }

    fn get(&self, id: VendorReturnId) -> Result<Option<VendorReturn>> {
        let conn = self.conn()?;
        match Self::load_full(&conn, &id.to_string()) {
            Ok(r) => Ok(Some(r)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn list(&self, filter: VendorReturnFilter) -> Result<Vec<VendorReturn>> {
        let conn = self.conn()?;
        let mut sql = "SELECT * FROM vendor_returns WHERE 1=1".to_string();
        let mut params: Vec<Box<dyn rusqlite::types::ToSql>> = vec![];
        if let Some(supplier) = filter.supplier_id {
            sql.push_str(" AND supplier_id = ?");
            params.push(Box::new(supplier.to_string()));
        }
        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params.push(Box::new(status.to_string()));
        }
        sql.push_str(" ORDER BY created_at DESC");
        crate::sqlite::append_limit_offset(&mut sql, filter.limit, filter.offset);
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params.iter().map(|p| p.as_ref()).collect();
        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let heads = stmt
            .query_map(param_refs.as_slice(), Self::row_to_head)
            .map_err(map_db_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(map_db_error)?;
        let ids: Vec<String> = heads.iter().map(|h| h.id.to_string()).collect();
        let mut items_by_id = Self::load_items_batch(&conn, &ids).map_err(map_db_error)?;
        let mut out = Vec::with_capacity(heads.len());
        for mut head in heads {
            head.items = items_by_id.remove(&head.id.to_string()).unwrap_or_default();
            out.push(head);
        }
        Ok(out)
    }

    fn submit(&self, id: VendorReturnId) -> Result<VendorReturn> {
        with_immediate_transaction(&self.pool, |tx| Self::submit_tx(tx, id))
    }

    fn process(&self, id: VendorReturnId, generate_credit: bool) -> Result<VendorReturn> {
        with_immediate_transaction(&self.pool, |tx| Self::process_tx(tx, id, generate_credit))
    }

    fn cancel(&self, id: VendorReturnId) -> Result<VendorReturn> {
        with_immediate_transaction(&self.pool, |tx| Self::cancel_tx(tx, id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DatabaseConfig;
    use crate::sqlite::SqliteDatabase;
    use rust_decimal_macros::dec;
    use stateset_core::*;
    use uuid::Uuid;

    fn test_repo() -> SqliteVendorReturnRepository {
        let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("in-memory db");
        SqliteVendorReturnRepository::new(db.pool().clone())
    }

    fn new_return(repo: &SqliteVendorReturnRepository) -> VendorReturn {
        let sku = format!("VENDOR-RETURN-{}", Uuid::new_v4());
        let supplier = super::super::SqlitePurchaseOrderRepository::new(repo.pool.clone())
            .create_supplier(CreateSupplier { name: sku.clone(), ..Default::default() })
            .unwrap();
        let product = super::super::SqliteProductRepository::new(repo.pool.clone())
            .create(CreateProduct {
                name: sku.clone(),
                variants: Some(vec![CreateProductVariant {
                    sku: sku.clone(),
                    price: dec!(10),
                    is_default: Some(true),
                    ..Default::default()
                }]),
                ..Default::default()
            })
            .unwrap();
        let warehouse = super::super::SqliteWarehouseRepository::new(repo.pool.clone());
        let wh = warehouse
            .create_warehouse(CreateWarehouse {
                code: sku.clone(),
                name: sku.clone(),
                ..Default::default()
            })
            .unwrap();
        let location = warehouse
            .create_location(CreateLocation { warehouse_id: wh.id, ..Default::default() })
            .unwrap();
        warehouse
            .adjust_inventory(AdjustLocationInventory {
                location_id: location.id,
                sku: sku.clone(),
                lot_id: None,
                quantity: dec!(5),
                reason: "received stock".into(),
                reference_type: None,
                reference_id: None,
                performed_by: None,
            })
            .unwrap();
        repo.create(CreateVendorReturn {
            supplier_id: supplier.id,
            warehouse_id: wh.id,
            purchase_order_id: None,
            currency: Some(CurrencyCode::USD),
            items: vec![CreateVendorReturnItem {
                product_id: product.id,
                sku,
                source_location_id: location.id,
                lot_id: None,
                quantity: dec!(3),
                unit_cost: dec!(10),
                reason: VendorReturnReason::Defective,
            }],
            notes: Some("defective batch".into()),
        })
        .expect("create vendor return")
    }

    #[test]
    fn create_get_with_items() {
        let repo = test_repo();
        let r = new_return(&repo);
        assert_eq!(r.status, VendorReturnStatus::Draft);
        assert_eq!(r.items.len(), 1);
        let fetched = repo.get(r.id).expect("get").expect("found");
        assert_eq!(fetched.total_credit(), dec!(30));
    }

    #[test]
    fn create_rejects_empty_items() {
        let repo = test_repo();
        let res = repo.create(CreateVendorReturn {
            supplier_id: Uuid::new_v4(),
            warehouse_id: 1,
            purchase_order_id: None,
            currency: None,
            items: vec![],
            notes: None,
        });
        assert!(res.is_err());
    }

    #[test]
    fn submit_then_process_generates_credit() {
        let repo = test_repo();
        let r = new_return(&repo);
        let submitted = repo.submit(r.id).expect("submit");
        assert_eq!(submitted.status, VendorReturnStatus::Pending);
        let processed = repo.process(r.id, true).expect("process");
        assert_eq!(processed.status, VendorReturnStatus::Processed);
        assert!(processed.credit_generated);
        assert!(processed.processed_at.is_some());
    }

    #[test]
    fn submit_twice_conflicts() {
        let repo = test_repo();
        let r = new_return(&repo);
        repo.submit(r.id).expect("submit");
        assert!(repo.submit(r.id).is_err());
    }

    #[test]
    fn processed_cannot_be_cancelled() {
        let repo = test_repo();
        let r = new_return(&repo);
        repo.submit(r.id).expect("submit");
        repo.process(r.id, true).expect("process");
        assert!(repo.cancel(r.id).is_err());
    }

    #[test]
    fn processing_and_cancellation_choose_one_terminal_result() {
        use std::sync::{Arc, Barrier};

        let db = Arc::new(SqliteDatabase::in_memory().expect("in-memory"));
        let repo = db.vendor_returns();
        let r = new_return(&repo);
        repo.submit(r.id).expect("submit");
        let id = r.id;
        let barrier = Arc::new(Barrier::new(2));
        let process = {
            let db = Arc::clone(&db);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                db.vendor_returns().process(id, true)
            })
        };
        let cancel = {
            let db = Arc::clone(&db);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                db.vendor_returns().cancel(id)
            })
        };
        let processed = process.join().expect("process thread");
        let cancelled = cancel.join().expect("cancel thread");
        assert!(processed.is_ok() ^ cancelled.is_ok(), "{processed:?} {cancelled:?}");
        let after = repo.get(r.id).expect("get").expect("return");
        assert_eq!(after.total_credit(), dec!(30));
        assert_eq!(
            after.status,
            if processed.is_ok() {
                VendorReturnStatus::Processed
            } else {
                VendorReturnStatus::Cancelled
            }
        );
        assert_eq!(after.credit_generated, processed.is_ok());
    }

    #[test]
    fn list_filters_by_status() {
        let repo = test_repo();
        let a = new_return(&repo);
        new_return(&repo);
        repo.cancel(a.id).expect("cancel");
        let cancelled = repo
            .list(VendorReturnFilter {
                status: Some(VendorReturnStatus::Cancelled),
                ..Default::default()
            })
            .expect("list");
        assert_eq!(cancelled.len(), 1);
    }
}
