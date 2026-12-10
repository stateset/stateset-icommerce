//! SQLite implementation of the payment obligation repository

use super::{
    map_db_error, parse_date_row, parse_datetime_row, parse_decimal_row, parse_enum_row,
    parse_json_row, parse_uuid_opt_row, parse_uuid_row, resolve_currency_in_tx,
    with_immediate_transaction,
};
use chrono::{NaiveDate, Utc};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rust_decimal::Decimal;
use stateset_core::{
    CommerceError, CreatePaymentObligation, CurrencyCode, PaymentObligation,
    PaymentObligationDashboard, PaymentObligationFilter, PaymentObligationId,
    PaymentObligationRepository, PaymentObligationStatus, Result,
};

#[derive(Debug)]
pub struct SqlitePaymentObligationRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqlitePaymentObligationRepository {
    pub(super) fn create_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreatePaymentObligation,
    ) -> rusqlite::Result<PaymentObligation> {
        if input.amount <= Decimal::ZERO {
            return Err(super::bins::smuggle(CommerceError::ValidationError(
                "payment obligation amount must be positive".into(),
            )));
        }
        let id = PaymentObligationId::new();
        let id_str = id.to_string();
        let now_str = Utc::now().to_rfc3339();
        let number = format!("OBL-{}", &id_str[..8]);
        let currency = resolve_currency_in_tx(input.currency, tx)?;
        tx.execute(
            "INSERT INTO payment_obligations (id, number, supplier_id, purchase_order_id, amount, amount_paid, currency, due_date, status, linked_bill_ids, notes, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, '0', ?, ?, 'pending', '[]', ?, ?, ?)",
            rusqlite::params![
                &id_str,
                &number,
                input.supplier_id.to_string(),
                input.purchase_order_id.map(|p| p.to_string()),
                input.amount.to_string(),
                currency.to_string(),
                input.due_date.to_string(),
                &input.notes,
                &now_str,
                &now_str,
            ],
        )?;
        let obligation = Self::fetch(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "payment_obligation.created",
                aggregate_type: "payment_obligation",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "number": obligation.number,
                    "supplier_id": obligation.supplier_id,
                    "purchase_order_id": obligation.purchase_order_id,
                    "amount": obligation.amount.to_string(),
                    "currency": obligation.currency.to_string(),
                    "due_date": obligation.due_date.to_string(),
                    "status": obligation.status.to_string(),
                }),
            },
        )?;
        Ok(obligation)
    }
    pub(super) fn record_payment_tx(
        tx: &rusqlite::Transaction<'_>,
        id: PaymentObligationId,
        amount: Decimal,
    ) -> rusqlite::Result<PaymentObligation> {
        if amount <= Decimal::ZERO {
            return Err(super::bins::smuggle(CommerceError::ValidationError(
                "payment amount must be positive".into(),
            )));
        }
        let id_str = id.to_string();
        let now = Utc::now().to_rfc3339();
        let mut obligation = Self::fetch(tx, &id_str)?;
        if obligation.status == PaymentObligationStatus::Cancelled {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                CommerceError::Conflict("cannot pay a cancelled obligation".into()),
            )));
        }
        if amount > obligation.outstanding() {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                CommerceError::ValidationError(format!(
                    "payment {amount} exceeds outstanding balance {}",
                    obligation.outstanding()
                )),
            )));
        }
        obligation.amount_paid += amount;
        let new_status = obligation.derive_status();
        let rows = tx.execute(
            "UPDATE payment_obligations SET amount_paid = ?, status = ?, updated_at = ? WHERE id = ?",
            rusqlite::params![
                obligation.amount_paid.to_string(),
                new_status.to_string(),
                &now,
                &id_str
            ],
        )?;
        if rows != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        let updated = Self::fetch(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "payment_obligation.payment_recorded",
                aggregate_type: "payment_obligation",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "amount": amount.to_string(),
                    "amount_paid": updated.amount_paid.to_string(),
                    "status": updated.status.to_string(),
                }),
            },
        )?;
        Ok(updated)
    }
    pub(super) fn set_status_tx(
        tx: &rusqlite::Transaction<'_>,
        id: PaymentObligationId,
        status: PaymentObligationStatus,
    ) -> rusqlite::Result<PaymentObligation> {
        let id_str = id.to_string();
        let now = Utc::now().to_rfc3339();
        let current = Self::fetch(tx, &id_str)?;
        if !current.status.allows_manual_transition(status) {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                CommerceError::Conflict(format!(
                    "cannot set payment obligation status from {} to {}",
                    current.status, status
                )),
            )));
        }
        let rows = tx.execute(
            "UPDATE payment_obligations SET status = ?, updated_at = ? WHERE id = ?",
            rusqlite::params![status.to_string(), &now, &id_str],
        )?;
        if rows != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        let updated = Self::fetch(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "payment_obligation.status_changed",
                aggregate_type: "payment_obligation",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "id": id_str,
                    "previous_status": current.status.to_string(),
                    "status": updated.status.to_string(),
                }),
            },
        )?;
        Ok(updated)
    }
    pub(super) fn link_bill_tx(
        tx: &rusqlite::Transaction<'_>,
        id: PaymentObligationId,
        bill_id: uuid::Uuid,
    ) -> rusqlite::Result<PaymentObligation> {
        let id_str = id.to_string();
        let now = Utc::now().to_rfc3339();
        let current: String = tx.query_row(
            "SELECT linked_bill_ids FROM payment_obligations WHERE id = ?",
            [&id_str],
            |r| r.get(0),
        )?;
        let mut ids: Vec<uuid::Uuid> = serde_json::from_str(&current).map_err(Self::json_err)?;
        let newly_linked = !ids.contains(&bill_id);
        if newly_linked {
            ids.push(bill_id);
        }
        let json = serde_json::to_string(&ids).map_err(Self::json_err)?;
        let rows = tx.execute(
            "UPDATE payment_obligations SET linked_bill_ids = ?, updated_at = ? WHERE id = ?",
            rusqlite::params![&json, &now, &id_str],
        )?;
        if rows != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        let updated = Self::fetch(tx, &id_str)?;
        if newly_linked {
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "payment_obligation.bill_linked",
                    aggregate_type: "payment_obligation",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "id": id_str,
                        "bill_id": bill_id,
                        "linked_bill_count": updated.linked_bill_ids.len(),
                    }),
                },
            )?;
        }
        Ok(updated)
    }

    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn conn(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))
    }

    fn row_to_obligation(row: &rusqlite::Row<'_>) -> rusqlite::Result<PaymentObligation> {
        let linked_json: String = row.get("linked_bill_ids")?;
        Ok(PaymentObligation {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "payment_obligation", "id")?.into(),
            number: row.get("number")?,
            supplier_id: parse_uuid_row(
                &row.get::<_, String>("supplier_id")?,
                "payment_obligation",
                "supplier_id",
            )?,
            purchase_order_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("purchase_order_id")?,
                "payment_obligation",
                "purchase_order_id",
            )?,
            amount: parse_decimal_row(
                &row.get::<_, String>("amount")?,
                "payment_obligation",
                "amount",
            )?,
            amount_paid: parse_decimal_row(
                &row.get::<_, String>("amount_paid")?,
                "payment_obligation",
                "amount_paid",
            )?,
            currency: parse_enum_row::<CurrencyCode>(
                &row.get::<_, String>("currency")?,
                "payment_obligation",
                "currency",
            )?,
            due_date: parse_date_row(
                &row.get::<_, String>("due_date")?,
                "payment_obligation",
                "due_date",
            )?,
            status: parse_enum_row::<PaymentObligationStatus>(
                &row.get::<_, String>("status")?,
                "payment_obligation",
                "status",
            )?,
            linked_bill_ids: parse_json_row(&linked_json, "payment_obligation", "linked_bill_ids")?,
            notes: row.get("notes")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "payment_obligation",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "payment_obligation",
                "updated_at",
            )?,
        })
    }

    fn fetch(tx: &rusqlite::Connection, id: &str) -> rusqlite::Result<PaymentObligation> {
        tx.query_row(
            "SELECT * FROM payment_obligations WHERE id = ?",
            [id],
            Self::row_to_obligation,
        )
    }

    fn json_err(e: serde_json::Error) -> rusqlite::Error {
        rusqlite::Error::ToSqlConversionFailure(Box::new(CommerceError::DatabaseError(
            e.to_string(),
        )))
    }
}

impl PaymentObligationRepository for SqlitePaymentObligationRepository {
    fn create(&self, input: CreatePaymentObligation) -> Result<PaymentObligation> {
        with_immediate_transaction(&self.pool, |tx| Self::create_tx(tx, &input))
    }

    fn get(&self, id: PaymentObligationId) -> Result<Option<PaymentObligation>> {
        let conn = self.conn()?;
        match Self::fetch(&conn, &id.to_string()) {
            Ok(o) => Ok(Some(o)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn list(&self, filter: PaymentObligationFilter) -> Result<Vec<PaymentObligation>> {
        let conn = self.conn()?;
        let mut sql = "SELECT * FROM payment_obligations WHERE 1=1".to_string();
        let mut params: Vec<Box<dyn rusqlite::types::ToSql>> = vec![];
        if let Some(supplier) = filter.supplier_id {
            sql.push_str(" AND supplier_id = ?");
            params.push(Box::new(supplier.to_string()));
        }
        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params.push(Box::new(status.to_string()));
        }
        if let Some(due) = filter.due_before {
            sql.push_str(" AND due_date <= ?");
            params.push(Box::new(due.to_string()));
        }
        sql.push_str(" ORDER BY due_date ASC");
        crate::sqlite::append_limit_offset(&mut sql, filter.limit, filter.offset);
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params.iter().map(|p| p.as_ref()).collect();
        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let rows = stmt
            .query_map(param_refs.as_slice(), Self::row_to_obligation)
            .map_err(map_db_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(map_db_error)?;
        Ok(rows)
    }

    fn record_payment(
        &self,
        id: PaymentObligationId,
        amount: Decimal,
    ) -> Result<PaymentObligation> {
        with_immediate_transaction(&self.pool, |tx| Self::record_payment_tx(tx, id, amount))
    }

    fn set_status(
        &self,
        id: PaymentObligationId,
        status: PaymentObligationStatus,
    ) -> Result<PaymentObligation> {
        with_immediate_transaction(&self.pool, |tx| Self::set_status_tx(tx, id, status))
    }

    fn link_bill(&self, id: PaymentObligationId, bill_id: uuid::Uuid) -> Result<PaymentObligation> {
        with_immediate_transaction(&self.pool, |tx| Self::link_bill_tx(tx, id, bill_id))
    }

    fn dashboard(&self, today: NaiveDate) -> Result<PaymentObligationDashboard> {
        let conn = self.conn()?;
        conn.query_row("SELECT COUNT(*),decimal_sum(amount),decimal_sum(amount_paid),COUNT(CASE WHEN due_date<?1 THEN 1 END),decimal_sum(CASE WHEN due_date<?1 THEN amount END),decimal_sum(CASE WHEN due_date<?1 THEN amount_paid END) FROM payment_obligations WHERE status IN ('pending','scheduled','partially_paid')",[today.to_string()],|row|{
            let amount=|column|parse_decimal_row(&row.get::<_,String>(column)?,"payment_obligation","aggregate");
            Ok(PaymentObligationDashboard{open_count:row.get::<_,i64>(0)? as u64,total_outstanding:amount(1)?-amount(2)?,overdue_count:row.get::<_,i64>(3)? as u64,overdue_amount:amount(4)?-amount(5)?})
        }).map_err(map_db_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DatabaseConfig;
    use crate::sqlite::SqliteDatabase;
    use rust_decimal_macros::dec;
    use uuid::Uuid;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn test_repo() -> SqlitePaymentObligationRepository {
        let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("in-memory db");
        SqlitePaymentObligationRepository::new(db.pool().clone())
    }

    fn new_obl(
        repo: &SqlitePaymentObligationRepository,
        amount: Decimal,
        due: NaiveDate,
    ) -> PaymentObligation {
        repo.create(CreatePaymentObligation {
            supplier_id: Uuid::new_v4(),
            purchase_order_id: None,
            amount,
            currency: Some(CurrencyCode::USD),
            due_date: due,
            notes: None,
        })
        .expect("create obligation")
    }

    #[test]
    fn record_payment_progresses_status() {
        let repo = test_repo();
        let o = new_obl(&repo, dec!(100), day(2026, 7, 1));
        let after = repo.record_payment(o.id, dec!(40)).expect("pay");
        assert_eq!(after.status, PaymentObligationStatus::PartiallyPaid);
        assert_eq!(after.outstanding(), dec!(60));
        let after = repo.record_payment(o.id, dec!(60)).expect("pay rest");
        assert_eq!(after.status, PaymentObligationStatus::Paid);
        assert_eq!(after.outstanding(), dec!(0));
    }

    #[test]
    fn rejects_overpayment() {
        let repo = test_repo();
        let o = new_obl(&repo, dec!(100), day(2026, 7, 1));
        // Cannot pay more than the full amount in one shot.
        assert!(repo.record_payment(o.id, dec!(150)).is_err());
        // Partial payment, then an overpayment of the remainder is rejected.
        repo.record_payment(o.id, dec!(60)).expect("partial");
        assert!(repo.record_payment(o.id, dec!(50)).is_err());
        // Exact remaining balance still succeeds.
        let done = repo.record_payment(o.id, dec!(40)).expect("pay rest");
        assert_eq!(done.status, PaymentObligationStatus::Paid);
        assert_eq!(done.outstanding(), dec!(0));
    }

    #[test]
    fn link_bill_idempotent() {
        let repo = test_repo();
        let o = new_obl(&repo, dec!(100), day(2026, 7, 1));
        let bill = Uuid::new_v4();
        let after = repo.link_bill(o.id, bill).expect("link");
        assert_eq!(after.linked_bill_ids, vec![bill]);
        let again = repo.link_bill(o.id, bill).expect("link again");
        assert_eq!(again.linked_bill_ids.len(), 1);
    }

    #[test]
    fn dashboard_counts_outstanding_and_overdue() {
        let repo = test_repo();
        let today = day(2026, 6, 15);
        new_obl(&repo, dec!(100), day(2026, 6, 1)); // overdue
        new_obl(&repo, dec!(50), day(2026, 7, 1)); // future
        let paid = new_obl(&repo, dec!(200), day(2026, 6, 1));
        repo.record_payment(paid.id, dec!(200)).expect("pay"); // paid → excluded

        let dash = repo.dashboard(today).expect("dashboard");
        assert_eq!(dash.open_count, 2);
        assert_eq!(dash.total_outstanding, dec!(150));
        assert_eq!(dash.overdue_count, 1);
        assert_eq!(dash.overdue_amount, dec!(100));
    }

    #[test]
    fn cancel_blocks_payment() {
        let repo = test_repo();
        let o = new_obl(&repo, dec!(100), day(2026, 7, 1));
        repo.set_status(o.id, PaymentObligationStatus::Cancelled).expect("cancel");
        assert!(repo.record_payment(o.id, dec!(10)).is_err());
    }

    #[test]
    fn manual_status_cannot_forge_payment_or_reopen_terminal_obligation() {
        let repo = test_repo();
        let o = new_obl(&repo, dec!(100), day(2026, 7, 1));
        assert!(repo.set_status(o.id, PaymentObligationStatus::Paid).is_err());
        assert!(repo.set_status(o.id, PaymentObligationStatus::PartiallyPaid).is_err());
        repo.set_status(o.id, PaymentObligationStatus::Scheduled).expect("schedule");
        repo.record_payment(o.id, dec!(40)).expect("partial payment");
        assert!(repo.set_status(o.id, PaymentObligationStatus::Pending).is_err());
        repo.set_status(o.id, PaymentObligationStatus::Cancelled).expect("cancel remainder");
        assert!(repo.set_status(o.id, PaymentObligationStatus::Scheduled).is_err());
        assert!(repo.record_payment(o.id, dec!(60)).is_err());
        let after = repo.get(o.id).expect("get").expect("obligation");
        assert_eq!(after.status, PaymentObligationStatus::Cancelled);
        assert_eq!(after.amount_paid, dec!(40));
    }
}
