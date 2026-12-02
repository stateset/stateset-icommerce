//! SQLite implementation of the vendor credit repository

use super::{
    map_db_error, parse_datetime_row, parse_decimal_row, parse_enum_row, parse_uuid_opt_row,
    parse_uuid_row, resolve_currency_in_tx, with_immediate_transaction,
};
use chrono::Utc;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::OptionalExtension;
use rust_decimal::Decimal;
use stateset_core::{
    ApplyVendorCredit, CommerceError, CreateVendorCredit, CurrencyCode, Result, VendorCredit,
    VendorCreditApplication, VendorCreditApplicationId, VendorCreditFilter, VendorCreditId,
    VendorCreditRepository, VendorCreditStatus, VendorCreditTargetType,
};

#[derive(Debug)]
pub struct SqliteVendorCreditRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqliteVendorCreditRepository {
    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn conn(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))
    }

    fn row_to_credit(row: &rusqlite::Row<'_>) -> rusqlite::Result<VendorCredit> {
        Ok(VendorCredit {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "vendor_credit", "id")?.into(),
            number: row.get("number")?,
            supplier_id: parse_uuid_row(
                &row.get::<_, String>("supplier_id")?,
                "vendor_credit",
                "supplier_id",
            )?,
            vendor_return_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("vendor_return_id")?,
                "vendor_credit",
                "vendor_return_id",
            )?,
            amount: parse_decimal_row(&row.get::<_, String>("amount")?, "vendor_credit", "amount")?,
            remaining: parse_decimal_row(
                &row.get::<_, String>("remaining")?,
                "vendor_credit",
                "remaining",
            )?,
            currency: parse_enum_row::<CurrencyCode>(
                &row.get::<_, String>("currency")?,
                "vendor_credit",
                "currency",
            )?,
            status: parse_enum_row::<VendorCreditStatus>(
                &row.get::<_, String>("status")?,
                "vendor_credit",
                "status",
            )?,
            memo: row.get("memo")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "vendor_credit",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "vendor_credit",
                "updated_at",
            )?,
        })
    }

    fn row_to_app(row: &rusqlite::Row<'_>) -> rusqlite::Result<VendorCreditApplication> {
        Ok(VendorCreditApplication {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "vendor_credit_app", "id")?.into(),
            vendor_credit_id: parse_uuid_row(
                &row.get::<_, String>("vendor_credit_id")?,
                "vendor_credit_app",
                "vendor_credit_id",
            )?
            .into(),
            target_type: parse_enum_row::<VendorCreditTargetType>(
                &row.get::<_, String>("target_type")?,
                "vendor_credit_app",
                "target_type",
            )?,
            target_id: parse_uuid_row(
                &row.get::<_, String>("target_id")?,
                "vendor_credit_app",
                "target_id",
            )?,
            amount: parse_decimal_row(
                &row.get::<_, String>("amount")?,
                "vendor_credit_app",
                "amount",
            )?,
            reversed: row.get::<_, i32>("reversed")? != 0,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "vendor_credit_app",
                "created_at",
            )?,
        })
    }

    fn fetch(tx: &rusqlite::Connection, id: &str) -> rusqlite::Result<VendorCredit> {
        tx.query_row("SELECT * FROM vendor_credits WHERE id = ?", [id], Self::row_to_credit)
    }

    fn conflict(msg: &str) -> rusqlite::Error {
        rusqlite::Error::ToSqlConversionFailure(Box::new(CommerceError::Conflict(msg.to_string())))
    }

    fn validation(msg: &str) -> rusqlite::Error {
        rusqlite::Error::ToSqlConversionFailure(Box::new(CommerceError::ValidationError(
            msg.to_string(),
        )))
    }

    /// Recompute status from remaining balance (does not touch cancelled).
    fn status_for(remaining: Decimal, current: VendorCreditStatus) -> VendorCreditStatus {
        if current == VendorCreditStatus::Cancelled {
            VendorCreditStatus::Cancelled
        } else if remaining <= Decimal::ZERO {
            VendorCreditStatus::Applied
        } else {
            VendorCreditStatus::Open
        }
    }
}

impl VendorCreditRepository for SqliteVendorCreditRepository {
    fn create(&self, input: CreateVendorCredit) -> Result<VendorCredit> {
        if input.amount <= Decimal::ZERO {
            return Err(CommerceError::ValidationError(
                "vendor credit amount must be positive".into(),
            ));
        }
        let id = VendorCreditId::new();
        let id_str = id.to_string();
        let now_str = Utc::now().to_rfc3339();
        let number = format!("VC-{}", &id_str[..8]);
        with_immediate_transaction(&self.pool, |tx| {
            let currency = resolve_currency_in_tx(input.currency, tx)?;
            if let Some(return_id) = input.vendor_return_id {
                super::vendor_return_stock::validate_credit_link(
                    tx,
                    input.supplier_id,
                    return_id,
                    input.amount,
                    currency,
                    &now_str,
                )?;
            }
            tx.execute(
                "INSERT INTO vendor_credits (id, number, supplier_id, vendor_return_id, amount, remaining, currency, status, memo, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, 'open', ?, ?, ?)",
                rusqlite::params![
                    &id_str,
                    &number,
                    input.supplier_id.to_string(),
                    input.vendor_return_id.map(|v| v.to_string()),
                    input.amount.to_string(),
                    input.amount.to_string(),
                    currency.to_string(),
                    &input.memo,
                    &now_str,
                    &now_str,
                ],
            )?;
            let created = Self::fetch(tx, &id_str)?;
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "vendor_credit.created",
                    aggregate_type: "vendor_credit",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "id": id_str,
                        "number": created.number,
                        "supplier_id": created.supplier_id,
                        "vendor_return_id": created.vendor_return_id,
                        "amount": created.amount.to_string(),
                        "currency": created.currency.to_string(),
                        "status": created.status.to_string(),
                    }),
                },
            )?;
            Ok(created)
        })
    }

    fn get(&self, id: VendorCreditId) -> Result<Option<VendorCredit>> {
        let conn = self.conn()?;
        match Self::fetch(&conn, &id.to_string()) {
            Ok(c) => Ok(Some(c)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(map_db_error(e)),
        }
    }

    fn list(&self, filter: VendorCreditFilter) -> Result<Vec<VendorCredit>> {
        let conn = self.conn()?;
        let mut sql = "SELECT * FROM vendor_credits WHERE 1=1".to_string();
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
        let rows = stmt
            .query_map(param_refs.as_slice(), Self::row_to_credit)
            .map_err(map_db_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(map_db_error)?;
        Ok(rows)
    }

    fn apply(&self, id: VendorCreditId, input: ApplyVendorCredit) -> Result<VendorCredit> {
        let id_str = id.to_string();
        let now = Utc::now().to_rfc3339();
        with_immediate_transaction(&self.pool, |tx| {
            let credit =
                Self::fetch(tx, &id_str).optional()?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
            if credit.status == VendorCreditStatus::Cancelled {
                return Err(Self::conflict("cannot apply a cancelled vendor credit"));
            }
            if input.amount <= Decimal::ZERO {
                return Err(Self::validation("application amount must be positive"));
            }
            if input.amount > credit.remaining {
                return Err(Self::validation("application exceeds remaining balance"));
            }
            super::ap_settlement::apply(
                tx,
                &input.target_type.to_string(),
                input.target_id,
                credit.supplier_id,
                credit.currency,
                input.amount,
            )?;
            let new_remaining = credit.remaining - input.amount;
            let new_status = Self::status_for(new_remaining, credit.status);
            let app_id = VendorCreditApplicationId::new();
            tx.execute(
                "INSERT INTO vendor_credit_applications (id, vendor_credit_id, target_type, target_id, amount, reversed, created_at)
                 VALUES (?, ?, ?, ?, ?, 0, ?)",
                rusqlite::params![
                    app_id.to_string(),
                    &id_str,
                    input.target_type.to_string(),
                    input.target_id.to_string(),
                    input.amount.to_string(),
                    &now,
                ],
            )?;
            let rows = tx.execute(
                "UPDATE vendor_credits SET remaining = ?, status = ?, updated_at = ? WHERE id = ?",
                rusqlite::params![new_remaining.to_string(), new_status.to_string(), &now, &id_str],
            )?;
            if rows != 1 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            let updated = Self::fetch(tx, &id_str)?;
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "vendor_credit.applied",
                    aggregate_type: "vendor_credit",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "id": id_str,
                        "application_id": app_id.to_string(),
                        "target_type": input.target_type.to_string(),
                        "target_id": input.target_id,
                        "amount": input.amount.to_string(),
                        "remaining": updated.remaining.to_string(),
                        "status": updated.status.to_string(),
                    }),
                },
            )?;
            Ok(updated)
        })
    }

    fn list_applications(&self, id: VendorCreditId) -> Result<Vec<VendorCreditApplication>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare("SELECT * FROM vendor_credit_applications WHERE vendor_credit_id = ? ORDER BY created_at")
            .map_err(map_db_error)?;
        let rows = stmt
            .query_map([id.to_string()], Self::row_to_app)
            .map_err(map_db_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(map_db_error)?;
        Ok(rows)
    }

    fn reverse_application(
        &self,
        id: VendorCreditId,
        application_id: VendorCreditApplicationId,
    ) -> Result<VendorCredit> {
        let id_str = id.to_string();
        let app_str = application_id.to_string();
        let now = Utc::now().to_rfc3339();
        with_immediate_transaction(&self.pool, |tx| {
            let row: Option<(String, i32)> = tx
                .query_row(
                    "SELECT amount, reversed FROM vendor_credit_applications WHERE id = ? AND vendor_credit_id = ?",
                    rusqlite::params![&app_str, &id_str],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (amount_str, reversed) = row.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
            if reversed != 0 {
                return Err(Self::conflict("application already reversed"));
            }
            let amount = parse_decimal_row(&amount_str, "supplier_application", "amount")?;
            let credit = Self::fetch(tx, &id_str)?;
            let (target_kind, target_id) = tx.query_row(
                "SELECT target_type,target_id FROM vendor_credit_applications WHERE id = ?1",
                rusqlite::params![(uuid::Uuid::from(application_id)).to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        super::parse_uuid_row(&r.get::<_, String>(1)?, "stock", "id")?,
                    ))
                },
            )?;
            super::ap_settlement::apply(
                tx,
                &target_kind,
                target_id,
                credit.supplier_id,
                credit.currency,
                -amount,
            )?;
            let new_remaining = credit.remaining + amount;
            let new_status = Self::status_for(new_remaining, credit.status);
            let app_rows = tx.execute(
                "UPDATE vendor_credit_applications SET reversed = 1 WHERE id = ?",
                [&app_str],
            )?;
            let credit_rows = tx.execute(
                "UPDATE vendor_credits SET remaining = ?, status = ?, updated_at = ? WHERE id = ?",
                rusqlite::params![new_remaining.to_string(), new_status.to_string(), &now, &id_str],
            )?;
            if app_rows != 1 || credit_rows != 1 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            let updated = Self::fetch(tx, &id_str)?;
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "vendor_credit.application_reversed",
                    aggregate_type: "vendor_credit",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "id": id_str,
                        "application_id": app_str,
                        "target_type": target_kind,
                        "target_id": target_id,
                        "amount": amount.to_string(),
                        "remaining": updated.remaining.to_string(),
                        "status": updated.status.to_string(),
                    }),
                },
            )?;
            Ok(updated)
        })
    }

    fn cancel(&self, id: VendorCreditId) -> Result<VendorCredit> {
        let id_str = id.to_string();
        let now = Utc::now().to_rfc3339();
        with_immediate_transaction(&self.pool, |tx| {
            let active: i64 = tx.query_row(
                "SELECT COUNT(*) FROM vendor_credit_applications WHERE vendor_credit_id = ? AND reversed = 0",
                [&id_str],
                |r| r.get(0),
            )?;
            if active > 0 {
                return Err(Self::conflict(
                    "cannot cancel a vendor credit with active applications",
                ));
            }
            let rows = tx.execute(
                "UPDATE vendor_credits SET status = 'cancelled', updated_at = ? WHERE id = ?",
                rusqlite::params![&now, &id_str],
            )?;
            if rows != 1 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            let cancelled = Self::fetch(tx, &id_str)?;
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "vendor_credit.cancelled",
                    aggregate_type: "vendor_credit",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "id": id_str,
                        "status": cancelled.status.to_string(),
                    }),
                },
            )?;
            Ok(cancelled)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DatabaseConfig;
    use crate::sqlite::SqliteDatabase;
    use rust_decimal_macros::dec;
    use uuid::Uuid;

    fn test_repo() -> SqliteVendorCreditRepository {
        let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("in-memory db");
        SqliteVendorCreditRepository::new(db.pool().clone())
    }

    fn new_credit(repo: &SqliteVendorCreditRepository, amount: Decimal) -> VendorCredit {
        repo.create(CreateVendorCredit {
            supplier_id: Uuid::new_v4(),
            vendor_return_id: None,
            amount,
            currency: Some(CurrencyCode::USD),
            memo: Some("RTV credit".into()),
        })
        .expect("create vendor credit")
    }

    fn apply(
        repo: &SqliteVendorCreditRepository,
        target: VendorCreditTargetType,
        amount: Decimal,
    ) -> ApplyVendorCredit {
        let supplier = repo.list(Default::default()).unwrap()[0].supplier_id;
        if target == VendorCreditTargetType::PaymentObligation {
            use stateset_core::PaymentObligationRepository;
            let target =
                crate::sqlite::payment_obligations::SqlitePaymentObligationRepository::new(
                    repo.pool.clone(),
                )
                .create(stateset_core::CreatePaymentObligation {
                    supplier_id: supplier,
                    purchase_order_id: None,
                    amount: dec!(1000),
                    currency: Some(CurrencyCode::USD),
                    due_date: Utc::now().date_naive(),
                    notes: None,
                })
                .unwrap();
            return ApplyVendorCredit {
                target_type: VendorCreditTargetType::PaymentObligation,
                target_id: target.id.into(),
                amount,
            };
        }
        use stateset_core::AccountsPayableRepository;
        let ap = crate::sqlite::accounts_payable::SqliteAccountsPayableRepository::new(
            repo.pool.clone(),
        );
        let bill = ap
            .create_bill(stateset_core::CreateBill {
                created_by: None,
                bill_number: None,
                supplier_id: supplier,
                purchase_order_id: None,
                bill_date: None,
                due_date: Utc::now(),
                payment_terms: None,
                currency: Some(CurrencyCode::USD),
                reference_number: None,
                memo: None,
                items: vec![stateset_core::CreateBillItem {
                    description: "Settlement target".into(),
                    quantity: dec!(1),
                    unit_price: dec!(1000),
                    ..Default::default()
                }],
            })
            .unwrap();
        ap.approve_bill(bill.id).unwrap();
        ApplyVendorCredit { target_type: VendorCreditTargetType::Bill, target_id: bill.id, amount }
    }

    #[test]
    fn create_rejects_non_positive() {
        let repo = test_repo();
        assert!(
            repo.create(CreateVendorCredit {
                supplier_id: Uuid::new_v4(),
                vendor_return_id: None,
                amount: dec!(0),
                currency: None,
                memo: None,
            })
            .is_err()
        );
    }

    #[test]
    fn apply_decrements_and_marks_applied() {
        let repo = test_repo();
        let c = new_credit(&repo, dec!(100));
        let after =
            repo.apply(c.id, apply(&repo, VendorCreditTargetType::Bill, dec!(40))).expect("apply");
        assert_eq!(after.remaining, dec!(60));
        assert_eq!(after.status, VendorCreditStatus::Open);

        let after = repo
            .apply(c.id, apply(&repo, VendorCreditTargetType::PaymentObligation, dec!(60)))
            .expect("apply rest");
        assert_eq!(after.remaining, dec!(0));
        assert_eq!(after.status, VendorCreditStatus::Applied);
        assert_eq!(repo.list_applications(c.id).expect("apps").len(), 2);
    }

    #[test]
    fn apply_over_balance_rejected() {
        let repo = test_repo();
        let c = new_credit(&repo, dec!(50));
        assert!(repo.apply(c.id, apply(&repo, VendorCreditTargetType::Bill, dec!(60))).is_err());
    }

    #[test]
    fn reverse_restores_balance() {
        let repo = test_repo();
        let c = new_credit(&repo, dec!(100));
        repo.apply(c.id, apply(&repo, VendorCreditTargetType::Bill, dec!(100))).expect("apply");
        let apps = repo.list_applications(c.id).expect("apps");
        let reversed = repo.reverse_application(c.id, apps[0].id).expect("reverse");
        assert_eq!(reversed.remaining, dec!(100));
        assert_eq!(reversed.status, VendorCreditStatus::Open);
        // double reverse fails
        assert!(repo.reverse_application(c.id, apps[0].id).is_err());
    }

    #[test]
    fn cancel_blocked_with_active_applications() {
        let repo = test_repo();
        let c = new_credit(&repo, dec!(100));
        repo.apply(c.id, apply(&repo, VendorCreditTargetType::Bill, dec!(10))).expect("apply");
        assert!(repo.cancel(c.id).is_err());

        let apps = repo.list_applications(c.id).expect("apps");
        repo.reverse_application(c.id, apps[0].id).expect("reverse");
        let cancelled = repo.cancel(c.id).expect("cancel");
        assert_eq!(cancelled.status, VendorCreditStatus::Cancelled);
    }

    #[test]
    fn competing_applications_cannot_exceed_vendor_credit() {
        let repo = std::sync::Arc::new(test_repo());
        let credit = new_credit(&repo, dec!(3));
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let mut handles = Vec::new();
        for _ in 0..2 {
            let repo = std::sync::Arc::clone(&repo);
            let barrier = std::sync::Arc::clone(&barrier);
            let id = credit.id;
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                repo.apply(id, apply(&repo, VendorCreditTargetType::Bill, dec!(2)))
            }));
        }
        let mut successes = 0;
        for handle in handles {
            if handle.join().expect("join application").is_ok() {
                successes += 1;
            }
        }
        assert_eq!(successes, 1);
        let stored = repo.get(credit.id).expect("get").expect("credit");
        assert_eq!(stored.remaining, dec!(1));
        let apps = repo
            .list_applications(credit.id)
            .unwrap_or_else(|_| panic!("application lookup failed"));
        assert_eq!(apps.len(), 1);
        assert_eq!(stored.remaining + apps[0].amount, credit.amount);
    }
}
