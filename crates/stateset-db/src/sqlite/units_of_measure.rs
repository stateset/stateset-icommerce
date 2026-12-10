//! SQLite implementation of the units-of-measure repository
//!
//! Covers unit classes, units of measure, and conversion rules.

use super::{
    map_db_error, parse_datetime_row, parse_decimal_row, parse_enum_row, parse_uuid_opt_row,
    parse_uuid_row, with_immediate_transaction,
};
use chrono::Utc;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use stateset_core::{
    CommerceError, ConversionRuleType, CreateUnitClass, CreateUnitConversionRule,
    CreateUnitOfMeasure, Result, UnitClass, UnitClassId, UnitConversionRule, UnitConversionRuleId,
    UnitOfMeasure, UnitOfMeasureFilter, UnitOfMeasureId, UnitOfMeasureRepository,
};

#[derive(Debug)]
pub struct SqliteUnitOfMeasureRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqliteUnitOfMeasureRepository {
    pub(super) fn create_class_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreateUnitClass,
    ) -> rusqlite::Result<UnitClass> {
        let id = UnitClassId::new();
        let id_str = id.to_string();
        let now_str = Utc::now().to_rfc3339();
        tx.execute(
            "INSERT INTO unit_classes (id, name, description, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?)",
            rusqlite::params![&id_str, &input.name, &input.description, &now_str, &now_str],
        )?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "unit_class.created",
                aggregate_type: "unit_class",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "unit_class_id": &id_str,
                    "name": &input.name,
                }),
            },
        )?;
        tx.query_row("SELECT * FROM unit_classes WHERE id = ?", [&id_str], Self::row_to_class)
    }
    pub(super) fn delete_class_tx(
        tx: &rusqlite::Transaction<'_>,
        id: UnitClassId,
    ) -> rusqlite::Result<()> {
        let id_str = id.to_string();
        let referenced: i64 = tx.query_row(
            "SELECT COUNT(*) FROM units_of_measure WHERE unit_class_id = ?",
            [&id_str],
            |r| r.get(0),
        )?;
        if referenced > 0 {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                CommerceError::Conflict("unit class still has units of measure".into()),
            )));
        }
        let deleted = tx.execute("DELETE FROM unit_classes WHERE id = ?", [&id_str])?;
        if deleted > 0 {
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "unit_class.deleted",
                    aggregate_type: "unit_class",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "unit_class_id": &id_str,
                    }),
                },
            )?;
        }
        Ok(())
    }
    pub(super) fn create_uom_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreateUnitOfMeasure,
    ) -> rusqlite::Result<UnitOfMeasure> {
        let id = UnitOfMeasureId::new();
        let id_str = id.to_string();
        let class_id_str = input.unit_class_id.to_string();
        let factor_str = input.factor.to_string();
        let now_str = Utc::now().to_rfc3339();
        tx.execute(
            "INSERT INTO units_of_measure (id, unit_class_id, name, abbreviation, factor, is_base, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, 0, ?, ?)",
            rusqlite::params![
                &id_str,
                &class_id_str,
                &input.name,
                &input.abbreviation,
                &factor_str,
                &now_str,
                &now_str,
            ],
        )?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "unit_of_measure.created",
                aggregate_type: "unit_of_measure",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "uom_id": &id_str,
                    "unit_class_id": &class_id_str,
                    "abbreviation": &input.abbreviation,
                    "factor": &factor_str,
                    "is_base": false,
                }),
            },
        )?;
        tx.query_row("SELECT * FROM units_of_measure WHERE id = ?", [&id_str], Self::row_to_uom)
    }
    pub(super) fn set_base_uom_tx(
        tx: &rusqlite::Transaction<'_>,
        id: UnitOfMeasureId,
    ) -> rusqlite::Result<UnitOfMeasure> {
        let id_str = id.to_string();
        let now_str = Utc::now().to_rfc3339();
        let class_id: String = tx.query_row(
            "SELECT unit_class_id FROM units_of_measure WHERE id = ?",
            [&id_str],
            |r| r.get(0),
        )?;
        // Unset any current base in the class, set the new one.
        tx.execute(
            "UPDATE units_of_measure SET is_base = 0, updated_at = ? WHERE unit_class_id = ?",
            rusqlite::params![&now_str, &class_id],
        )?;
        tx.execute(
            "UPDATE units_of_measure SET is_base = 1, updated_at = ? WHERE id = ?",
            rusqlite::params![&now_str, &id_str],
        )?;
        tx.execute(
            "UPDATE unit_classes SET base_uom_id = ?, updated_at = ? WHERE id = ?",
            rusqlite::params![&id_str, &now_str, &class_id],
        )?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "unit_of_measure.base_set",
                aggregate_type: "unit_of_measure",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "uom_id": &id_str,
                    "unit_class_id": &class_id,
                }),
            },
        )?;
        tx.query_row("SELECT * FROM units_of_measure WHERE id = ?", [&id_str], Self::row_to_uom)
    }
    pub(super) fn delete_uom_tx(
        tx: &rusqlite::Transaction<'_>,
        id: UnitOfMeasureId,
    ) -> rusqlite::Result<()> {
        let id_str = id.to_string();
        let referenced: i64 = tx.query_row(
            "SELECT COUNT(*) FROM unit_conversion_rules WHERE from_uom_id = ?1 OR to_uom_id = ?1",
            [&id_str],
            |r| r.get(0),
        )?;
        if referenced > 0 {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                CommerceError::Conflict(
                    "unit of measure is still referenced by a conversion rule".into(),
                ),
            )));
        }
        let deleted = tx.execute("DELETE FROM units_of_measure WHERE id = ?", [&id_str])?;
        if deleted > 0 {
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "unit_of_measure.deleted",
                    aggregate_type: "unit_of_measure",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "uom_id": &id_str,
                    }),
                },
            )?;
        }
        Ok(())
    }
    pub(super) fn create_rule_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreateUnitConversionRule,
    ) -> rusqlite::Result<UnitConversionRule> {
        // Enforce the rule_type / product_id invariant.
        match input.rule_type {
            ConversionRuleType::Sku if input.product_id.is_none() => {
                return Err(super::bins::smuggle(CommerceError::ValidationError(
                    "SKU conversion rules require a product_id".into(),
                )));
            }
            ConversionRuleType::System if input.product_id.is_some() => {
                return Err(super::bins::smuggle(CommerceError::ValidationError(
                    "SYSTEM conversion rules must not carry a product_id".into(),
                )));
            }
            _ => {}
        }
        let id = UnitConversionRuleId::new();
        let id_str = id.to_string();
        let rule_type_str = input.rule_type.to_string();
        let product_id_str = input.product_id.map(|p| p.to_string());
        let from_str = input.from_uom_id.to_string();
        let to_str = input.to_uom_id.to_string();
        let factor_str = input.factor.to_string();
        let now_str = Utc::now().to_rfc3339();
        tx.execute(
            "INSERT INTO unit_conversion_rules (id, rule_type, product_id, from_uom_id, to_uom_id, factor, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            rusqlite::params![
                &id_str,
                &rule_type_str,
                &product_id_str,
                &from_str,
                &to_str,
                &factor_str,
                &now_str,
                &now_str,
            ],
        )?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "unit_conversion_rule.created",
                aggregate_type: "unit_conversion_rule",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "rule_id": &id_str,
                    "rule_type": &rule_type_str,
                    "product_id": &product_id_str,
                    "from_uom_id": &from_str,
                    "to_uom_id": &to_str,
                    "factor": &factor_str,
                }),
            },
        )?;
        tx.query_row(
            "SELECT * FROM unit_conversion_rules WHERE id = ?",
            [&id_str],
            Self::row_to_rule,
        )
    }
    pub(super) fn delete_rule_tx(
        tx: &rusqlite::Transaction<'_>,
        id: UnitConversionRuleId,
    ) -> rusqlite::Result<()> {
        let id_str = id.to_string();
        let deleted = tx.execute("DELETE FROM unit_conversion_rules WHERE id = ?", [&id_str])?;
        if deleted > 0 {
            super::kernel_outbox::record_outbox_fact(
                tx,
                crate::kernel_outbox::RecordedFact {
                    event_type: "unit_conversion_rule.deleted",
                    aggregate_type: "unit_conversion_rule",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "rule_id": &id_str,
                    }),
                },
            )?;
        }
        Ok(())
    }

    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn conn(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))
    }

    fn row_to_class(row: &rusqlite::Row<'_>) -> rusqlite::Result<UnitClass> {
        Ok(UnitClass {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "unit_class", "id")?.into(),
            name: row.get("name")?,
            description: row.get("description")?,
            base_uom_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("base_uom_id")?,
                "unit_class",
                "base_uom_id",
            )?
            .map(Into::into),
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "unit_class",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "unit_class",
                "updated_at",
            )?,
        })
    }

    fn row_to_uom(row: &rusqlite::Row<'_>) -> rusqlite::Result<UnitOfMeasure> {
        Ok(UnitOfMeasure {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "uom", "id")?.into(),
            unit_class_id: parse_uuid_row(
                &row.get::<_, String>("unit_class_id")?,
                "uom",
                "unit_class_id",
            )?
            .into(),
            name: row.get("name")?,
            abbreviation: row.get("abbreviation")?,
            factor: parse_decimal_row(&row.get::<_, String>("factor")?, "uom", "factor")?,
            is_base: row.get::<_, i32>("is_base")? != 0,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "uom",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "uom",
                "updated_at",
            )?,
        })
    }

    fn row_to_rule(row: &rusqlite::Row<'_>) -> rusqlite::Result<UnitConversionRule> {
        Ok(UnitConversionRule {
            id: parse_uuid_row(&row.get::<_, String>("id")?, "conversion_rule", "id")?.into(),
            rule_type: parse_enum_row::<ConversionRuleType>(
                &row.get::<_, String>("rule_type")?,
                "conversion_rule",
                "rule_type",
            )?,
            product_id: parse_uuid_opt_row(
                row.get::<_, Option<String>>("product_id")?,
                "conversion_rule",
                "product_id",
            )?
            .map(Into::into),
            from_uom_id: parse_uuid_row(
                &row.get::<_, String>("from_uom_id")?,
                "conversion_rule",
                "from_uom_id",
            )?
            .into(),
            to_uom_id: parse_uuid_row(
                &row.get::<_, String>("to_uom_id")?,
                "conversion_rule",
                "to_uom_id",
            )?
            .into(),
            factor: parse_decimal_row(
                &row.get::<_, String>("factor")?,
                "conversion_rule",
                "factor",
            )?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "conversion_rule",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "conversion_rule",
                "updated_at",
            )?,
        })
    }
}

impl UnitOfMeasureRepository for SqliteUnitOfMeasureRepository {
    fn create_class(&self, input: CreateUnitClass) -> Result<UnitClass> {
        with_immediate_transaction(&self.pool, |tx| Self::create_class_tx(tx, &input))
    }

    fn list_classes(&self) -> Result<Vec<UnitClass>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT * FROM unit_classes ORDER BY name").map_err(map_db_error)?;
        let rows = stmt
            .query_map([], Self::row_to_class)
            .map_err(map_db_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(map_db_error)?;
        Ok(rows)
    }

    fn delete_class(&self, id: UnitClassId) -> Result<()> {
        with_immediate_transaction(&self.pool, |tx| Self::delete_class_tx(tx, id))
    }

    fn create_uom(&self, input: CreateUnitOfMeasure) -> Result<UnitOfMeasure> {
        with_immediate_transaction(&self.pool, |tx| Self::create_uom_tx(tx, &input))
    }

    fn list_uoms(&self, filter: UnitOfMeasureFilter) -> Result<Vec<UnitOfMeasure>> {
        let conn = self.conn()?;
        let (mut sql, param): (String, Option<String>) = match filter.class_id {
            Some(c) => (
                "SELECT * FROM units_of_measure WHERE unit_class_id = ? ORDER BY name".to_string(),
                Some(c.to_string()),
            ),
            None => ("SELECT * FROM units_of_measure ORDER BY name".to_string(), None),
        };
        crate::sqlite::append_limit_offset(&mut sql, filter.limit, filter.offset);
        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let rows = if let Some(p) = param {
            stmt.query_map([p], Self::row_to_uom)
        } else {
            stmt.query_map([], Self::row_to_uom)
        }
        .map_err(map_db_error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(map_db_error)?;
        Ok(rows)
    }

    fn set_base_uom(&self, id: UnitOfMeasureId) -> Result<UnitOfMeasure> {
        with_immediate_transaction(&self.pool, |tx| Self::set_base_uom_tx(tx, id))
    }

    fn delete_uom(&self, id: UnitOfMeasureId) -> Result<()> {
        with_immediate_transaction(&self.pool, |tx| Self::delete_uom_tx(tx, id))
    }

    fn create_rule(&self, input: CreateUnitConversionRule) -> Result<UnitConversionRule> {
        with_immediate_transaction(&self.pool, |tx| Self::create_rule_tx(tx, &input))
    }

    fn list_rules(&self) -> Result<Vec<UnitConversionRule>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare("SELECT * FROM unit_conversion_rules ORDER BY created_at DESC")
            .map_err(map_db_error)?;
        let rows = stmt
            .query_map([], Self::row_to_rule)
            .map_err(map_db_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(map_db_error)?;
        Ok(rows)
    }

    fn delete_rule(&self, id: UnitConversionRuleId) -> Result<()> {
        with_immediate_transaction(&self.pool, |tx| Self::delete_rule_tx(tx, id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DatabaseConfig;
    use crate::sqlite::SqliteDatabase;
    use rust_decimal_macros::dec;
    use stateset_core::ProductId;

    fn test_repo() -> SqliteUnitOfMeasureRepository {
        let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("in-memory db");
        SqliteUnitOfMeasureRepository::new(db.pool().clone())
    }

    #[test]
    fn class_uom_lifecycle() {
        let repo = test_repo();
        let class = repo
            .create_class(CreateUnitClass { name: "Weight".into(), description: None })
            .expect("class");
        let g = repo
            .create_uom(CreateUnitOfMeasure {
                unit_class_id: class.id,
                name: "Gram".into(),
                abbreviation: "g".into(),
                factor: dec!(1),
            })
            .expect("uom");
        let _kg = repo
            .create_uom(CreateUnitOfMeasure {
                unit_class_id: class.id,
                name: "Kilogram".into(),
                abbreviation: "kg".into(),
                factor: dec!(1000),
            })
            .expect("uom2");

        assert_eq!(
            repo.list_uoms(UnitOfMeasureFilter { class_id: Some(class.id), ..Default::default() })
                .expect("list")
                .len(),
            2
        );

        let based = repo.set_base_uom(g.id).expect("base");
        assert!(based.is_base);

        // class can't be deleted while UOMs exist
        assert!(repo.delete_class(class.id).is_err());
    }

    #[test]
    fn list_uoms_applies_limit_and_offset() {
        let repo = test_repo();
        let class = repo
            .create_class(CreateUnitClass { name: "Length".into(), description: None })
            .expect("class");
        for (name, abbr) in [("Meter", "m"), ("Centimeter", "cm"), ("Kilometer", "km")] {
            repo.create_uom(CreateUnitOfMeasure {
                unit_class_id: class.id,
                name: name.into(),
                abbreviation: abbr.into(),
                factor: dec!(1),
            })
            .expect("uom");
        }

        let all = repo.list_uoms(UnitOfMeasureFilter::default()).expect("list all");
        assert_eq!(all.len(), 3);

        let page = repo
            .list_uoms(UnitOfMeasureFilter { limit: Some(2), ..Default::default() })
            .expect("limited");
        assert_eq!(page.len(), 2, "limit must bound the result set");
        assert_eq!(page[0].name, all[0].name);

        let rest = repo
            .list_uoms(UnitOfMeasureFilter {
                limit: Some(2),
                offset: Some(2),
                ..Default::default()
            })
            .expect("offset");
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].name, all[2].name);
    }

    #[test]
    fn sku_rule_requires_product() {
        let repo = test_repo();
        let res = repo.create_rule(CreateUnitConversionRule {
            rule_type: ConversionRuleType::Sku,
            product_id: None,
            from_uom_id: UnitOfMeasureId::new(),
            to_uom_id: UnitOfMeasureId::new(),
            factor: dec!(2),
        });
        assert!(res.is_err());
    }

    #[test]
    fn system_rule_rejects_product() {
        let repo = test_repo();
        let res = repo.create_rule(CreateUnitConversionRule {
            rule_type: ConversionRuleType::System,
            product_id: Some(ProductId::new()),
            from_uom_id: UnitOfMeasureId::new(),
            to_uom_id: UnitOfMeasureId::new(),
            factor: dec!(2),
        });
        assert!(res.is_err());
    }

    #[test]
    fn create_and_list_rules() {
        let repo = test_repo();
        let rule = repo
            .create_rule(CreateUnitConversionRule {
                rule_type: ConversionRuleType::System,
                product_id: None,
                from_uom_id: UnitOfMeasureId::new(),
                to_uom_id: UnitOfMeasureId::new(),
                factor: dec!(12),
            })
            .expect("rule");
        assert_eq!(rule.factor, dec!(12));
        assert_eq!(repo.list_rules().expect("list").len(), 1);
        repo.delete_rule(rule.id).expect("delete");
        assert_eq!(repo.list_rules().expect("list").len(), 0);
    }
}
