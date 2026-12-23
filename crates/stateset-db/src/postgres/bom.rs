//! PostgreSQL BOM repository implementation

use super::map_db_error;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::FromRow;
use sqlx::postgres::PgPool;
use stateset_core::{
    BatchResult, BillOfMaterials, BomComponent, BomFilter, BomRepository, BomStatus, CommerceError,
    CreateBom, CreateBomComponent, Result, UpdateBom, validate_batch_size,
};
use uuid::Uuid;

/// PostgreSQL implementation of `BomRepository`
#[derive(Debug, Clone)]
pub struct PgBomRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct BomRow {
    id: Uuid,
    bom_number: String,
    product_id: Uuid,
    name: String,
    description: Option<String>,
    revision: String,
    status: String,
    created_by: Option<Uuid>,
    updated_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct BomComponentRow {
    id: Uuid,
    bom_id: Uuid,
    component_product_id: Option<Uuid>,
    component_sku: Option<String>,
    name: String,
    quantity: Decimal,
    unit_of_measure: String,
    position: Option<String>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl PgBomRepository {
    async fn get_components_on(
        conn: &mut sqlx::PgConnection,
        bom_id: Uuid,
    ) -> Result<Vec<BomComponent>> {
        let rows = sqlx::query_as::<_, BomComponentRow>(
            "SELECT * FROM manufacturing_bom_components WHERE bom_id = $1 ORDER BY position, created_at",
        )
        .bind(bom_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(map_db_error)?;

        Ok(rows.into_iter().map(Self::row_to_component).collect())
    }
    pub(super) async fn create_batch_atomic_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        inputs: Vec<CreateBom>,
    ) -> Result<Vec<BillOfMaterials>> {
        validate_batch_size(&inputs)?;

        super::bom_integrity::lock_graph(tx).await?;
        let mut boms = Vec::with_capacity(inputs.len());

        for input in inputs {
            let id = Uuid::new_v4();
            let bom_number = BillOfMaterials::generate_bom_number();
            let now = Utc::now();
            let revision = input.revision.unwrap_or_else(|| "A".to_string());

            sqlx::query(
                r#"
                INSERT INTO manufacturing_boms (id, bom_number, product_id, name, description, revision, status, created_by, created_at, updated_at)
                VALUES ($1, $2, $3, $4, $5, $6, 'draft', $7, $8, $9)
                "#,
            )
            .bind(id)
            .bind(&bom_number)
            .bind(input.product_id)
            .bind(&input.name)
            .bind(&input.description)
            .bind(&revision)
            .bind(input.created_by)
            .bind(now)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            super::bom_integrity::validate_revision(tx, id, now).await?;

            // Create components if provided
            let mut components = Vec::new();
            if let Some(comp_inputs) = input.components {
                for comp_input in comp_inputs {
                    crate::bom_integrity::component(&comp_input)?;
                    let comp_id = Uuid::new_v4();
                    let uom =
                        comp_input.unit_of_measure.clone().unwrap_or_else(|| "each".to_string());

                    sqlx::query(
                        r#"
                        INSERT INTO manufacturing_bom_components (id, bom_id, component_product_id, component_sku, name, quantity, unit_of_measure, position, notes, created_at, updated_at)
                        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
                        "#,
                    )
                    .bind(comp_id)
                    .bind(id)
                    .bind(comp_input.component_product_id)
                    .bind(&comp_input.component_sku)
                    .bind(&comp_input.name)
                    .bind(comp_input.quantity)
                    .bind(&uom)
                    .bind(&comp_input.position)
                    .bind(&comp_input.notes)
                    .bind(now)
                    .bind(now)
                    .execute(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;

                    components.push(BomComponent {
                        id: comp_id,
                        bom_id: id,
                        component_product_id: comp_input.component_product_id,
                        component_sku: comp_input.component_sku,
                        name: comp_input.name,
                        quantity: comp_input.quantity,
                        unit_of_measure: uom,
                        position: comp_input.position,
                        notes: comp_input.notes,
                        created_at: now,
                        updated_at: now,
                    });
                }
            }

            boms.push(BillOfMaterials {
                id,
                bom_number,
                product_id: input.product_id,
                name: input.name,
                description: input.description,
                revision,
                status: BomStatus::Draft,
                components,
                created_by: input.created_by,
                updated_by: None,
                created_at: now,
                updated_at: now,
            });
        }

        for bom in &boms {
            super::bom_integrity::validate_graph(tx, bom.id, Utc::now()).await?;
            let bom_id_str = bom.id.to_string();
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "bom.created",
                    aggregate_type: "bom",
                    aggregate_id: &bom_id_str,
                    payload: serde_json::json!({
                        "bom_id": bom_id_str,
                        "bom_number": bom.bom_number,
                        "product_id": bom.product_id.to_string(),
                        "revision": bom.revision,
                        "status": bom.status.to_string(),
                        "component_count": bom.components.len(),
                    }),
                },
            )
            .await?;
        }
        Ok(boms)
    }
    pub(super) async fn update_batch_atomic_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        updates: Vec<(Uuid, UpdateBom)>,
    ) -> Result<Vec<BillOfMaterials>> {
        validate_batch_size(&updates)?;

        super::bom_integrity::lock_graph(tx).await?;
        let mut boms = Vec::with_capacity(updates.len());

        for (id, input) in updates {
            let now = Utc::now();
            super::bom_integrity::prepare_update(tx, id, &input, now).await?;

            // Fetch existing BOM
            let existing_row =
                sqlx::query_as::<_, BomRow>("SELECT * FROM manufacturing_boms WHERE id = $1")
                    .bind(id)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(map_db_error)?
                    .ok_or(CommerceError::NotFound)?;

            let existing_components = sqlx::query_as::<_, BomComponentRow>(
                "SELECT * FROM manufacturing_bom_components WHERE bom_id = $1 ORDER BY position, created_at"
            )
            .bind(id)
            .fetch_all(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let existing = Self::row_to_bom(
                existing_row,
                existing_components.into_iter().map(Self::row_to_component).collect(),
            )?;

            let new_name = input.name.unwrap_or(existing.name);
            let new_description = input.description.or(existing.description);
            let new_revision = input.revision.unwrap_or(existing.revision);
            let new_status = input.status.unwrap_or(existing.status);

            sqlx::query(
                "UPDATE manufacturing_boms SET name = $1, description = $2, revision = $3, status = $4, updated_by = $5, updated_at = $6 WHERE id = $7",
            )
            .bind(&new_name)
            .bind(&new_description)
            .bind(&new_revision)
            .bind(new_status.to_string())
            .bind(input.updated_by)
            .bind(now)
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            super::bom_integrity::validate_revision(tx, id, now).await?;
            super::bom_integrity::validate_graph(tx, id, now).await?;

            // Fetch updated BOM
            let updated_row =
                sqlx::query_as::<_, BomRow>("SELECT * FROM manufacturing_boms WHERE id = $1")
                    .bind(id)
                    .fetch_one(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;

            let updated_components = sqlx::query_as::<_, BomComponentRow>(
                "SELECT * FROM manufacturing_bom_components WHERE bom_id = $1 ORDER BY position, created_at"
            )
            .bind(id)
            .fetch_all(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            boms.push(Self::row_to_bom(
                updated_row,
                updated_components.into_iter().map(Self::row_to_component).collect(),
            )?);
        }

        // A later activation may have retired an earlier result in this batch.
        for bom in &mut boms {
            let row = sqlx::query_as::<_, BomRow>("SELECT * FROM manufacturing_boms WHERE id = $1")
                .bind(bom.id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            *bom = Self::row_to_bom(row, std::mem::take(&mut bom.components))?;
            let bom_id_str = bom.id.to_string();
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "bom.updated",
                    aggregate_type: "bom",
                    aggregate_id: &bom_id_str,
                    payload: serde_json::json!({
                        "bom_id": bom_id_str,
                        "bom_number": bom.bom_number,
                        "product_id": bom.product_id.to_string(),
                        "revision": bom.revision,
                        "status": bom.status.to_string(),
                    }),
                },
            )
            .await?;
        }

        Ok(boms)
    }
    pub(super) async fn add_component_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        bom_id: Uuid,
        component: CreateBomComponent,
    ) -> Result<BomComponent> {
        super::bom_integrity::lock_graph(tx).await?;

        super::bom_integrity::editable(tx, bom_id, Utc::now()).await?;
        crate::bom_integrity::component(&component)?;
        let id = Uuid::new_v4();
        let now = Utc::now();
        let uom = component.unit_of_measure.unwrap_or_else(|| "each".to_string());

        sqlx::query(
            r#"
            INSERT INTO manufacturing_bom_components (id, bom_id, component_product_id, component_sku, name, quantity, unit_of_measure, position, notes, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            "#,
        )
        .bind(id)
        .bind(bom_id)
        .bind(component.component_product_id)
        .bind(&component.component_sku)
        .bind(&component.name)
        .bind(component.quantity)
        .bind(&uom)
        .bind(&component.position)
        .bind(&component.notes)
        .bind(now)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        super::bom_integrity::validate_graph(tx, bom_id, Utc::now()).await?;
        let bom_id_str = bom_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "bom_component.added",
                aggregate_type: "bom",
                aggregate_id: &bom_id_str,
                payload: serde_json::json!({
                    "bom_id": bom_id_str,
                    "component_id": id.to_string(),
                    "component_product_id": component.component_product_id.map(|u| u.to_string()),
                    "component_sku": component.component_sku,
                    "quantity": component.quantity.to_string(),
                    "unit_of_measure": uom,
                    "position": component.position,
                }),
            },
        )
        .await?;
        Ok(BomComponent {
            id,
            bom_id,
            component_product_id: component.component_product_id,
            component_sku: component.component_sku,
            name: component.name,
            quantity: component.quantity,
            unit_of_measure: uom,
            position: component.position,
            notes: component.notes,
            created_at: now,
            updated_at: now,
        })
    }

    pub(super) async fn update_component_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        component_id: Uuid,
        component: CreateBomComponent,
    ) -> Result<BomComponent> {
        super::bom_integrity::lock_graph(tx).await?;

        let bom_id: Uuid =
            sqlx::query_scalar("SELECT bom_id FROM manufacturing_bom_components WHERE id = $1")
                .bind(component_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        super::bom_integrity::editable(tx, bom_id, Utc::now()).await?;
        crate::bom_integrity::component(&component)?;
        let now = Utc::now();
        let uom = component.unit_of_measure.unwrap_or_else(|| "each".to_string());

        sqlx::query(
            "UPDATE manufacturing_bom_components SET component_product_id = $1, component_sku = $2, name = $3, quantity = $4, unit_of_measure = $5, position = $6, notes = $7, updated_at = $8 WHERE id = $9",
        )
        .bind(component.component_product_id)
        .bind(&component.component_sku)
        .bind(&component.name)
        .bind(component.quantity)
        .bind(&uom)
        .bind(&component.position)
        .bind(&component.notes)
        .bind(now)
        .bind(component_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let row = sqlx::query_as::<_, BomComponentRow>(
            "SELECT * FROM manufacturing_bom_components WHERE id = $1",
        )
        .bind(component_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        super::bom_integrity::validate_graph(tx, bom_id, Utc::now()).await?;
        let bom_id_str = bom_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "bom_component.updated",
                aggregate_type: "bom",
                aggregate_id: &bom_id_str,
                payload: serde_json::json!({
                    "bom_id": bom_id_str,
                    "component_id": component_id.to_string(),
                    "component_product_id": component.component_product_id.map(|u| u.to_string()),
                    "component_sku": component.component_sku,
                    "quantity": component.quantity.to_string(),
                    "unit_of_measure": uom,
                    "position": component.position,
                }),
            },
        )
        .await?;
        Ok(Self::row_to_component(row))
    }

    pub(super) async fn remove_component_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        component_id: Uuid,
    ) -> Result<Uuid> {
        super::bom_integrity::lock_graph(tx).await?;

        let bom_id: Uuid =
            sqlx::query_scalar("SELECT bom_id FROM manufacturing_bom_components WHERE id = $1")
                .bind(component_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        super::bom_integrity::editable(tx, bom_id, Utc::now()).await?;
        let res = sqlx::query("DELETE FROM manufacturing_bom_components WHERE id = $1")
            .bind(component_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        if res.rows_affected() > 0 {
            let bom_id_str = bom_id.to_string();
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "bom_component.removed",
                    aggregate_type: "bom",
                    aggregate_id: &bom_id_str,
                    payload: serde_json::json!({
                        "bom_id": bom_id_str,
                        "component_id": component_id.to_string(),
                    }),
                },
            )
            .await?;
        }

        Ok(bom_id)
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_bom(row: BomRow, components: Vec<BomComponent>) -> Result<BillOfMaterials> {
        let BomRow {
            id,
            bom_number,
            product_id,
            name,
            description,
            revision,
            status,
            created_by,
            updated_by,
            created_at,
            updated_at,
        } = row;

        let status: BomStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid bom.status '{}': {}", status, e))
        })?;

        Ok(BillOfMaterials {
            id,
            bom_number,
            product_id: product_id.into(),
            name,
            description,
            revision,
            status,
            components,
            created_by,
            updated_by,
            created_at,
            updated_at,
        })
    }

    fn row_to_component(row: BomComponentRow) -> BomComponent {
        BomComponent {
            id: row.id,
            bom_id: row.bom_id,
            component_product_id: row.component_product_id.map(Into::into),
            component_sku: row.component_sku,
            name: row.name,
            quantity: row.quantity,
            unit_of_measure: row.unit_of_measure,
            position: row.position,
            notes: row.notes,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }

    async fn get_components_async(&self, bom_id: Uuid) -> Result<Vec<BomComponent>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::get_components_on(&mut conn, bom_id).await
    }

    async fn get_components_batch_async(
        &self,
        ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, Vec<BomComponent>>> {
        let mut map: std::collections::HashMap<Uuid, Vec<BomComponent>> =
            std::collections::HashMap::with_capacity(ids.len());
        if ids.is_empty() {
            return Ok(map);
        }
        let rows = sqlx::query_as::<_, BomComponentRow>(
            "SELECT * FROM manufacturing_bom_components WHERE bom_id = ANY($1) ORDER BY position, created_at",
        )
        .bind(ids.to_vec())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;
        for row in rows {
            let parent = row.bom_id;
            map.entry(parent).or_default().push(Self::row_to_component(row));
        }
        Ok(map)
    }

    /// Create a BOM (async)
    pub async fn create_async(&self, input: CreateBom) -> Result<BillOfMaterials> {
        self.create_batch_atomic_async(vec![input])
            .await?
            .into_iter()
            .next()
            .ok_or(CommerceError::NotFound)
    }

    /// Get BOM by ID (async)
    pub async fn get_async(&self, id: Uuid) -> Result<Option<BillOfMaterials>> {
        let result = sqlx::query_as::<_, BomRow>("SELECT * FROM manufacturing_boms WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        match result {
            Some(row) => {
                let components = self.get_components_async(row.id).await?;
                Ok(Some(Self::row_to_bom(row, components)?))
            }
            None => Ok(None),
        }
    }

    /// Get BOM by number (async)
    pub async fn get_by_number_async(&self, bom_number: &str) -> Result<Option<BillOfMaterials>> {
        let result =
            sqlx::query_as::<_, BomRow>("SELECT * FROM manufacturing_boms WHERE bom_number = $1")
                .bind(bom_number)
                .fetch_optional(&self.pool)
                .await
                .map_err(map_db_error)?;

        match result {
            Some(row) => {
                let components = self.get_components_async(row.id).await?;
                Ok(Some(Self::row_to_bom(row, components)?))
            }
            None => Ok(None),
        }
    }

    /// Update BOM (async)
    pub async fn update_async(&self, id: Uuid, input: UpdateBom) -> Result<BillOfMaterials> {
        self.update_batch_atomic_async(vec![(id, input)])
            .await?
            .into_iter()
            .next()
            .ok_or(CommerceError::NotFound)
    }

    /// List BOMs (async)
    pub async fn list_async(&self, filter: BomFilter) -> Result<Vec<BillOfMaterials>> {
        let limit = super::effective_limit(filter.limit);
        let offset = filter.offset.unwrap_or(0) as i64;

        // Build the WHERE clause cumulatively so product_id/status/search compose
        // (matching SQLite). The previous if/else-if dropped `status` when
        // `product_id` was also set and ignored `search` entirely.
        let mut query = String::from("SELECT * FROM manufacturing_boms WHERE 1=1");
        let mut param_idx = 1;
        if filter.product_id.is_some() {
            query.push_str(&format!(" AND product_id = ${param_idx}"));
            param_idx += 1;
        }
        if filter.status.is_some() {
            query.push_str(&format!(" AND status = ${param_idx}"));
            param_idx += 1;
        }
        if filter.search.is_some() {
            query.push_str(&format!(
                " AND (name ILIKE ${param_idx} OR bom_number ILIKE ${param_idx})"
            ));
            param_idx += 1;
        }
        query.push_str(&format!(
            " ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
            param_idx,
            param_idx + 1
        ));

        let mut q = sqlx::query_as::<_, BomRow>(&query);
        if let Some(product_id) = filter.product_id {
            q = q.bind(product_id);
        }
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }
        if let Some(search) = filter.search {
            q = q.bind(format!("%{search}%"));
        }
        let rows = q.bind(limit).bind(offset).fetch_all(&self.pool).await.map_err(map_db_error)?;

        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let mut components_by_id = self.get_components_batch_async(&ids).await?;
        let mut boms = Vec::new();
        for row in rows {
            let components = components_by_id.remove(&row.id).unwrap_or_default();
            boms.push(Self::row_to_bom(row, components)?);
        }

        Ok(boms)
    }

    /// Delete BOM (async) - marks as obsolete
    pub async fn delete_async(&self, id: Uuid) -> Result<()> {
        self.update_async(
            id,
            UpdateBom { status: Some(BomStatus::Obsolete), ..Default::default() },
        )
        .await?;
        Ok(())
    }

    /// Add component (async)
    pub async fn add_component_async(
        &self,
        bom_id: Uuid,
        component: CreateBomComponent,
    ) -> Result<BomComponent> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::add_component_in_tx(&mut tx, bom_id, component).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Update component (async)
    pub async fn update_component_async(
        &self,
        component_id: Uuid,
        component: CreateBomComponent,
    ) -> Result<BomComponent> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::update_component_in_tx(&mut tx, component_id, component).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Remove component (async)
    pub async fn remove_component_async(&self, component_id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        Self::remove_component_in_tx(&mut tx, component_id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    /// Activate BOM (async)
    pub async fn activate_async(&self, id: Uuid) -> Result<BillOfMaterials> {
        self.update_async(id, UpdateBom { status: Some(BomStatus::Active), ..Default::default() })
            .await
    }

    /// Count BOMs (async)
    pub async fn count_async(&self, filter: BomFilter) -> Result<u64> {
        // Mirror list_async's cumulative WHERE so the count matches the filtered list.
        let mut query = String::from("SELECT COUNT(*) FROM manufacturing_boms WHERE 1=1");
        let mut param_idx = 1;
        if filter.product_id.is_some() {
            query.push_str(&format!(" AND product_id = ${param_idx}"));
            param_idx += 1;
        }
        if filter.status.is_some() {
            query.push_str(&format!(" AND status = ${param_idx}"));
            param_idx += 1;
        }
        if filter.search.is_some() {
            query.push_str(&format!(
                " AND (name ILIKE ${param_idx} OR bom_number ILIKE ${param_idx})"
            ));
        }

        let mut q = sqlx::query_as::<_, (i64,)>(&query);
        if let Some(product_id) = filter.product_id {
            q = q.bind(product_id);
        }
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }
        if let Some(search) = filter.search {
            q = q.bind(format!("%{search}%"));
        }
        let count: (i64,) = q.fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(count.0 as u64)
    }

    // =========================================================================
    // Batch Operations
    // =========================================================================

    /// Create multiple BOMs - partial success allowed (async)
    pub async fn create_batch_async(
        &self,
        inputs: Vec<CreateBom>,
    ) -> Result<BatchResult<BillOfMaterials>> {
        validate_batch_size(&inputs)?;

        let mut result = BatchResult::with_capacity(inputs.len());

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_async(input).await {
                Ok(bom) => result.record_success(bom),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    /// Create multiple BOMs - atomic (all-or-nothing) (async)
    pub async fn create_batch_atomic_async(
        &self,
        inputs: Vec<CreateBom>,
    ) -> Result<Vec<BillOfMaterials>> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_batch_atomic_in_tx(&mut tx, inputs).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Update multiple BOMs - partial success allowed (async)
    pub async fn update_batch_async(
        &self,
        updates: Vec<(Uuid, UpdateBom)>,
    ) -> Result<BatchResult<BillOfMaterials>> {
        validate_batch_size(&updates)?;

        let mut result = BatchResult::with_capacity(updates.len());

        for (index, (id, input)) in updates.into_iter().enumerate() {
            match self.update_async(id, input).await {
                Ok(bom) => result.record_success(bom),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    /// Update multiple BOMs - atomic (all-or-nothing) (async)
    pub async fn update_batch_atomic_async(
        &self,
        updates: Vec<(Uuid, UpdateBom)>,
    ) -> Result<Vec<BillOfMaterials>> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::update_batch_atomic_in_tx(&mut tx, updates).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Delete multiple BOMs - partial success allowed (async)
    pub async fn delete_batch_async(&self, ids: Vec<Uuid>) -> Result<BatchResult<Uuid>> {
        validate_batch_size(&ids)?;

        let mut result = BatchResult::with_capacity(ids.len());

        for (index, id) in ids.into_iter().enumerate() {
            match self.delete_async(id).await {
                Ok(()) => result.record_success(id),
                Err(e) => result.record_failure(index, Some(id.to_string()), &e),
            }
        }

        Ok(result)
    }

    /// Delete multiple BOMs - atomic (all-or-nothing) (async)
    pub async fn delete_batch_atomic_async(&self, ids: Vec<Uuid>) -> Result<()> {
        self.update_batch_atomic_async(
            ids.into_iter()
                .map(|id| {
                    (id, UpdateBom { status: Some(BomStatus::Obsolete), ..Default::default() })
                })
                .collect(),
        )
        .await?;
        Ok(())
    }

    /// Get multiple BOMs by ID (async)
    pub async fn get_batch_async(&self, ids: Vec<Uuid>) -> Result<Vec<BillOfMaterials>> {
        validate_batch_size(&ids)?;

        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let rows =
            sqlx::query_as::<_, BomRow>("SELECT * FROM manufacturing_boms WHERE id = ANY($1)")
                .bind(&ids)
                .fetch_all(&self.pool)
                .await
                .map_err(map_db_error)?;

        let row_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let mut components_by_id = self.get_components_batch_async(&row_ids).await?;
        let mut boms = Vec::with_capacity(rows.len());
        for row in rows {
            let components = components_by_id.remove(&row.id).unwrap_or_default();
            boms.push(Self::row_to_bom(row, components)?);
        }

        Ok(boms)
    }
}

impl BomRepository for PgBomRepository {
    fn create(&self, input: CreateBom) -> Result<BillOfMaterials> {
        super::block_on(self.create_async(input))
    }

    fn get(&self, id: Uuid) -> Result<Option<BillOfMaterials>> {
        super::block_on(self.get_async(id))
    }

    fn get_by_number(&self, bom_number: &str) -> Result<Option<BillOfMaterials>> {
        super::block_on(self.get_by_number_async(bom_number))
    }

    fn update(&self, id: Uuid, input: UpdateBom) -> Result<BillOfMaterials> {
        super::block_on(self.update_async(id, input))
    }

    fn list(&self, filter: BomFilter) -> Result<Vec<BillOfMaterials>> {
        super::block_on(self.list_async(filter))
    }

    fn delete(&self, id: Uuid) -> Result<()> {
        super::block_on(self.delete_async(id))
    }

    fn add_component(&self, bom_id: Uuid, component: CreateBomComponent) -> Result<BomComponent> {
        super::block_on(self.add_component_async(bom_id, component))
    }

    fn update_component(
        &self,
        component_id: Uuid,
        component: CreateBomComponent,
    ) -> Result<BomComponent> {
        super::block_on(self.update_component_async(component_id, component))
    }

    fn remove_component(&self, component_id: Uuid) -> Result<()> {
        super::block_on(self.remove_component_async(component_id))
    }

    fn get_components(&self, bom_id: Uuid) -> Result<Vec<BomComponent>> {
        super::block_on(self.get_components_async(bom_id))
    }

    fn activate(&self, id: Uuid) -> Result<BillOfMaterials> {
        super::block_on(self.activate_async(id))
    }

    fn count(&self, filter: BomFilter) -> Result<u64> {
        super::block_on(self.count_async(filter))
    }

    // =========================================================================
    // Batch Operations
    // =========================================================================

    fn create_batch(&self, inputs: Vec<CreateBom>) -> Result<BatchResult<BillOfMaterials>> {
        super::block_on(self.create_batch_async(inputs))
    }

    fn create_batch_atomic(&self, inputs: Vec<CreateBom>) -> Result<Vec<BillOfMaterials>> {
        super::block_on(self.create_batch_atomic_async(inputs))
    }

    fn update_batch(
        &self,
        updates: Vec<(Uuid, UpdateBom)>,
    ) -> Result<BatchResult<BillOfMaterials>> {
        super::block_on(self.update_batch_async(updates))
    }

    fn update_batch_atomic(&self, updates: Vec<(Uuid, UpdateBom)>) -> Result<Vec<BillOfMaterials>> {
        super::block_on(self.update_batch_atomic_async(updates))
    }

    fn delete_batch(&self, ids: Vec<Uuid>) -> Result<BatchResult<Uuid>> {
        super::block_on(self.delete_batch_async(ids))
    }

    fn delete_batch_atomic(&self, ids: Vec<Uuid>) -> Result<()> {
        super::block_on(self.delete_batch_atomic_async(ids))
    }

    fn get_batch(&self, ids: Vec<Uuid>) -> Result<Vec<BillOfMaterials>> {
        super::block_on(self.get_batch_async(ids))
    }
}
