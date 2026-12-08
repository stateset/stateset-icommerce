//! Behavioral mutation-evidence contracts for the final 17 repositories that
//! completed 100% engine-wide transactional outbox coverage:
//! Cost Accounting, Channels, Custom Objects, EDI Documents, Price Levels,
//! Price Schedules, Supplier SKUs, Units of Measure, Integration Mappings,
//! Integration Field Mappings, Print Stations, Purgatory, Search Configs,
//! Stock Snapshots, Topology Snapshots, Activity Logs, and Vector Search.
#![cfg(feature = "sqlite")]

use chrono::{TimeZone, Utc};
use rust_decimal_macros::dec;
use stateset_core::{
    ActivityLogRepository, ActorKind, BulkSupplierSkuItem, CaptureStockSnapshot,
    CaptureTopologySnapshot, ChannelProductSyncItem, ChannelRepository, ChannelType,
    ConversionRuleType, CostAccountingRepository, CostAdjustmentType, CostLayerSource, CostMethod,
    CostTransactionType, CreateChannel, CreateCostAdjustment, CreateCostLayer, CreateCustomObject,
    CreateCustomObjectType, CreateEdiDocument, CreateIntegrationFieldMapping,
    CreateIntegrationMapping, CreateInventoryItem, CreatePriceLevel, CreatePriceSchedule,
    CreatePrintStation, CreateSearchConfig, CreateSupplierSku, CreateUnitClass,
    CreateUnitConversionRule, CreateUnitOfMeasure, CurrencyCode, CustomFieldDefinition,
    CustomFieldType, CustomObjectRepository, EdiDirection, EdiDocumentRepository, EdiStatus,
    EnqueuePrintJob, FieldTransform, IngestLineItem, IngestOrder,
    IntegrationFieldMappingRepository, IntegrationMappingRepository, InventoryRepository,
    IssueCostLayers, MapPurgatoryLine, PriceAdjustmentType, PriceLevelRepository,
    PriceScheduleRepository, PrintPayloadKind, PrintStationRepository, ProductId,
    PurgatoryRepository, RecordActivity, RecordCostVariance, SearchConfigRepository, SearchField,
    SetItemCost, StockSnapshotRepository, SupplierSkuRepository, Tokenizer,
    TopologySnapshotRepository, UnitOfMeasureRepository, UpdateChannel, UpdateCustomObject,
    UpdateCustomObjectType, UpdateIntegrationFieldMapping, UpdateIntegrationMapping,
    UpdatePriceLevel, UpdatePriceSchedule, UpdateSearchConfig, UpdateSupplierSku, VarianceType,
};
#[cfg(feature = "vector")]
use stateset_core::{EntityType, VectorRepository};
use stateset_db::{DatabaseConfig, SqliteDatabase};
use uuid::Uuid;

fn list_outbox_events(db: &SqliteDatabase) -> Vec<(String, String, String)> {
    let conn = db.pool().get().expect("conn");
    let mut stmt = conn
        .prepare("SELECT event_type, aggregate_id, payload FROM kernel_outbox ORDER BY rowid ASC")
        .expect("prepare");
    stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .expect("query")
        .collect::<std::result::Result<Vec<_>, _>>()
        .expect("collect")
}

fn install_abort_trigger(db: &SqliteDatabase) {
    let conn = db.pool().get().expect("conn");
    conn.execute_batch(
        "CREATE TRIGGER block_outbox_abort BEFORE INSERT ON kernel_outbox
         BEGIN
             SELECT RAISE(ABORT, 'injected outbox failure');
         END;",
    )
    .expect("abort trigger");
}

fn install_ignore_trigger(db: &SqliteDatabase) {
    let conn = db.pool().get().expect("conn");
    conn.execute_batch(
        "CREATE TRIGGER block_outbox_ignore BEFORE INSERT ON kernel_outbox
         BEGIN
             SELECT RAISE(IGNORE);
         END;",
    )
    .expect("ignore trigger");
}

fn drop_triggers(db: &SqliteDatabase) {
    let conn = db.pool().get().expect("conn");
    conn.execute_batch(
        "DROP TRIGGER IF EXISTS block_outbox_abort;
         DROP TRIGGER IF EXISTS block_outbox_ignore;",
    )
    .expect("drop triggers");
}

#[test]
fn all_wave_k1_domains_emit_transactional_facts_redact_secrets_and_suppress_noops() {
    let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("db");

    // 1. Cost Accounting (all 13 mutating write paths)
    // Set item cost BEFORE receiving initial inventory so managed opening cost layers align.
    let ca = db.cost_accounting();
    ca.set_item_cost(SetItemCost {
        sku: "COST-SKU-1".into(),
        cost_method: Some(CostMethod::Average),
        standard_cost: Some(dec!(12.50)),
        material_cost: Some(dec!(8.00)),
        labor_cost: Some(dec!(2.50)),
        overhead_cost: Some(dec!(2.00)),
        currency: Some(CurrencyCode::USD),
    })
    .expect("set_item_cost");

    // Seed an inventory item for cost accounting & stock snapshots
    db.inventory()
        .create_item(CreateInventoryItem {
            sku: "COST-SKU-1".into(),
            name: "Cost Widget".into(),
            initial_quantity: Some(dec!(10)),
            ..Default::default()
        })
        .expect("seed inventory");
    ca.update_average_cost("COST-SKU-1", dec!(5), dec!(15.50)).expect("update_average_cost");
    ca.update_last_cost("COST-SKU-1", dec!(16.00)).expect("update_last_cost");
    let layer1 = ca
        .create_cost_layer(CreateCostLayer {
            sku: "LAYER-SKU-1".into(),
            quantity: dec!(10),
            unit_cost: dec!(5.00),
            source_type: CostLayerSource::Purchase,
            source_id: None,
            lot_id: None,
            location_id: None,
        })
        .expect("create_cost_layer 1");
    ca.create_cost_layer(CreateCostLayer {
        sku: "LAYER-SKU-1".into(),
        quantity: dec!(10),
        unit_cost: dec!(7.00),
        source_type: CostLayerSource::Purchase,
        source_id: None,
        lot_id: None,
        location_id: None,
    })
    .expect("create_cost_layer 2");
    ca.issue_fifo(IssueCostLayers {
        sku: "LAYER-SKU-1".into(),
        quantity: dec!(4),
        reference_type: Some("order".into()),
        reference_id: None,
        notes: Some("SECRET-FIFO-NOTE".into()),
    })
    .expect("issue_fifo");
    ca.issue_lifo(IssueCostLayers {
        sku: "LAYER-SKU-1".into(),
        quantity: dec!(3),
        reference_type: Some("order".into()),
        reference_id: None,
        notes: Some("SECRET-LIFO-NOTE".into()),
    })
    .expect("issue_lifo");
    ca.record_cost_transaction(
        "COST-SKU-1",
        CostTransactionType::Receipt,
        dec!(2),
        dec!(13.00),
        Some(layer1.id),
        Some("po"),
        None,
        Some("SECRET-COST-TX-NOTE"),
    )
    .expect("record_cost_transaction");
    ca.record_variance(RecordCostVariance {
        sku: "COST-SKU-1".into(),
        variance_type: VarianceType::Purchase,
        standard_cost: dec!(12.50),
        actual_cost: dec!(13.25),
        quantity: dec!(10),
        reference_type: Some("po".into()),
        reference_id: None,
        notes: Some("SECRET-VARIANCE-NOTE".into()),
    })
    .expect("record_variance");
    let adj_apply = ca
        .create_adjustment(CreateCostAdjustment {
            sku: "COST-SKU-1".into(),
            adjustment_type: CostAdjustmentType::Revaluation,
            new_cost: dec!(14.00),
            reason: "SECRET-ADJ-REASON".into(),
            created_by: Some("SECRET-COST-CREATOR".into()),
        })
        .expect("create_adjustment 1");
    ca.approve_adjustment(adj_apply.id, "SECRET-COST-APPROVER").expect("approve_adjustment");
    ca.apply_adjustment(adj_apply.id).expect("apply_adjustment");
    let adj_reject = ca
        .create_adjustment(CreateCostAdjustment {
            sku: "COST-SKU-1".into(),
            adjustment_type: CostAdjustmentType::StandardCostUpdate,
            new_cost: dec!(19.00),
            reason: "SECRET-REJECT-REASON".into(),
            created_by: Some("SECRET-COST-CREATOR".into()),
        })
        .expect("create_adjustment 2");
    ca.reject_adjustment(adj_reject.id).expect("reject_adjustment");
    ca.calculate_rollup("COST-SKU-1", None).expect("calculate_rollup");

    // 2. Channels
    let ch_repo = db.channels();
    let ch = ch_repo
        .create(CreateChannel {
            name: "SECRET-CHANNEL-NAME".into(),
            channel_type: ChannelType::SalesChannel,
            integration: Some("shopify".into()),
            default_warehouse_id: None,
            tags: vec!["SECRET-TAG".into()],
            metadata: serde_json::json!({"api_secret": "SECRET-CHANNEL-META"}),
        })
        .expect("channel create");
    ch_repo
        .update(
            ch.id,
            UpdateChannel {
                name: Some("SECRET-CHANNEL-UPDATED".into()),
                metadata: Some(serde_json::json!({"token": "SECRET-CH-UPD"})),
                ..Default::default()
            },
        )
        .expect("channel update");
    ch_repo.set_lock(ch.id, true).expect("channel lock");
    ch_repo.set_lock(ch.id, false).expect("channel unlock");
    ch_repo
        .sync_products(
            ch.id,
            vec![ChannelProductSyncItem {
                channel_sku: "EXT-CH-1".into(),
                product_id: Some(ProductId::new()),
                internal_sku: Some("COST-SKU-1".into()),
                delete: false,
            }],
        )
        .expect("channel sync");
    ch_repo.delete(ch.id).expect("channel delete");
    let count_after_first_ch_delete = list_outbox_events(&db).len();
    ch_repo.delete(ch.id).expect("channel repeat delete");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_first_ch_delete,
        "repeat delete of already-deleted channel must not emit duplicate fact"
    );

    // 3. Custom Objects
    let co_repo = db.custom_objects();
    let co_type = co_repo
        .create_type(CreateCustomObjectType {
            handle: "warranty_ext".into(),
            display_name: "SECRET-TYPE-DISPLAY".into(),
            description: Some("SECRET-TYPE-DESC".into()),
            fields: vec![CustomFieldDefinition {
                key: "notes".into(),
                field_type: CustomFieldType::String,
                required: true,
                list: false,
                description: Some("SECRET-FIELD-DESC".into()),
            }],
        })
        .expect("create_type");
    co_repo
        .update_type(
            co_type.id,
            UpdateCustomObjectType {
                display_name: Some("SECRET-TYPE-DISPLAY-2".into()),
                description: Some("SECRET-TYPE-DESC-2".into()),
                fields: None,
            },
        )
        .expect("update_type");
    let co_obj = co_repo
        .create_object(CreateCustomObject {
            type_handle: "warranty_ext".into(),
            handle: Some("rec-1".into()),
            owner_type: Some("order".into()),
            owner_id: Some(Uuid::new_v4().to_string()),
            values: serde_json::json!({"notes": "SECRET-CUSTOM-OBJECT-VALUE"}),
        })
        .expect("create_object");
    co_repo
        .update_object(
            co_obj.id,
            UpdateCustomObject {
                handle: None,
                owner_type: None,
                owner_id: None,
                values: Some(serde_json::json!({"notes": "SECRET-CUSTOM-OBJECT-VALUE-2"})),
            },
        )
        .expect("update_object");
    co_repo.delete_object(co_obj.id).expect("delete_object");
    co_repo.delete_type(co_type.id).expect("delete_type");

    // 4. EDI Documents
    let edi_repo = db.edi_documents();
    let edi = edi_repo
        .create(CreateEdiDocument {
            document_type: "850".into(),
            direction: EdiDirection::Inbound,
            partner: Some("SECRET-EDI-PARTNER".into()),
            reference: Some("SECRET-EDI-REF".into()),
            payload: Some("ISA*00*SECRET-EDI-X12-PAYLOAD*ZZ~".into()),
        })
        .expect("edi create");
    edi_repo
        .set_status(edi.id, EdiStatus::Error, Some("SECRET-EDI-ERROR-PROSE".into()))
        .expect("edi set_status error");
    edi_repo.set_status(edi.id, EdiStatus::Processed, None).expect("edi set_status processed");

    // 5. Price Levels
    let pl_repo = db.price_levels();
    let pl = pl_repo
        .create(CreatePriceLevel {
            name: "SECRET-PL-NAME".into(),
            code: "VIP-PL".into(),
            description: Some("SECRET-PL-DESC".into()),
            adjustment_type: PriceAdjustmentType::PercentageDiscount,
            adjustment_value: dec!(15),
            currency: Some(CurrencyCode::USD),
        })
        .expect("price_level create");
    pl_repo
        .update(pl.id, UpdatePriceLevel { adjustment_value: Some(dec!(20)), ..Default::default() })
        .expect("price_level update");
    let pid = ProductId::new();
    pl_repo.set_entry(pl.id, pid, dec!(49.99)).expect("price_level set_entry");
    pl_repo.delete_entry(pl.id, pid).expect("price_level delete_entry");
    let cnt = list_outbox_events(&db).len();
    pl_repo.delete_entry(pl.id, pid).expect("price_level delete_entry noop");
    assert_eq!(list_outbox_events(&db).len(), cnt, "0-row price_level.delete_entry must not emit");
    pl_repo.delete(pl.id).expect("price_level delete");
    let cnt = list_outbox_events(&db).len();
    pl_repo.delete(pl.id).expect("price_level delete noop");
    assert_eq!(list_outbox_events(&db).len(), cnt, "0-row price_level.delete must not emit");

    // 6. Price Schedules
    let ps_repo = db.price_schedules();
    let ps = ps_repo
        .create(CreatePriceSchedule {
            name: "SECRET-PS-NAME".into(),
            code: Some("FALL-26".into()),
            currency: Some(CurrencyCode::USD),
            starts_at: Some(Utc.with_ymd_and_hms(2026, 9, 1, 0, 0, 0).unwrap()),
            ends_at: Some(Utc.with_ymd_and_hms(2026, 9, 30, 23, 59, 59).unwrap()),
            priority: 10,
        })
        .expect("price_schedule create");
    ps_repo
        .update(ps.id, UpdatePriceSchedule { priority: Some(20), ..Default::default() })
        .expect("price_schedule update");
    ps_repo.set_entry(ps.id, pid, dec!(39.99)).expect("price_schedule set_entry");
    ps_repo.delete_entry(ps.id, pid).expect("price_schedule delete_entry");
    let cnt = list_outbox_events(&db).len();
    ps_repo.delete_entry(ps.id, pid).expect("price_schedule delete_entry noop");
    assert_eq!(
        list_outbox_events(&db).len(),
        cnt,
        "0-row price_schedule.delete_entry must not emit"
    );
    ps_repo.delete(ps.id).expect("price_schedule delete");
    let cnt = list_outbox_events(&db).len();
    ps_repo.delete(ps.id).expect("price_schedule delete noop");
    assert_eq!(list_outbox_events(&db).len(), cnt, "0-row price_schedule.delete must not emit");

    // 7. Supplier SKUs
    let ss_repo = db.supplier_skus();
    let sup_id = Uuid::new_v4();
    let ss = ss_repo
        .create(CreateSupplierSku {
            product_id: pid,
            supplier_id: sup_id,
            sku: "SUP-SKU-1".into(),
            unit_cost: Some(dec!(11.25)),
            currency: Some(CurrencyCode::USD),
            min_order_qty: Some(dec!(50)),
            lead_time_days: Some(7),
        })
        .expect("supplier_sku create");
    ss_repo
        .update(ss.id, UpdateSupplierSku { is_preferred: Some(true), ..Default::default() })
        .expect("supplier_sku update");
    ss_repo
        .bulk_upsert(
            sup_id,
            vec![BulkSupplierSkuItem {
                product_id: ProductId::new(),
                sku: "SUP-SKU-2".into(),
                unit_cost: Some(dec!(9.50)),
            }],
        )
        .expect("supplier_sku bulk_upsert");
    ss_repo.delete(ss.id).expect("supplier_sku delete");
    let cnt = list_outbox_events(&db).len();
    ss_repo.delete(ss.id).expect("supplier_sku delete noop");
    assert_eq!(list_outbox_events(&db).len(), cnt, "0-row supplier_sku.delete must not emit");

    // 8. Units of Measure
    let uom_repo = db.units_of_measure();
    let uclass = uom_repo
        .create_class(CreateUnitClass {
            name: "Mass".into(),
            description: Some("SECRET-UOM-DESC".into()),
        })
        .expect("create_class");
    let u1 = uom_repo
        .create_uom(CreateUnitOfMeasure {
            unit_class_id: uclass.id,
            name: "Gram".into(),
            abbreviation: "g".into(),
            factor: dec!(1),
        })
        .expect("create_uom 1");
    let u2 = uom_repo
        .create_uom(CreateUnitOfMeasure {
            unit_class_id: uclass.id,
            name: "Kilogram".into(),
            abbreviation: "kg".into(),
            factor: dec!(1000),
        })
        .expect("create_uom 2");
    uom_repo.set_base_uom(u1.id).expect("set_base_uom");
    let rule = uom_repo
        .create_rule(CreateUnitConversionRule {
            rule_type: ConversionRuleType::System,
            product_id: None,
            from_uom_id: u2.id,
            to_uom_id: u1.id,
            factor: dec!(1000),
        })
        .expect("create_rule");
    uom_repo.delete_rule(rule.id).expect("delete_rule");
    let cnt = list_outbox_events(&db).len();
    uom_repo.delete_rule(rule.id).expect("delete_rule noop");
    assert_eq!(list_outbox_events(&db).len(), cnt, "0-row delete_rule must not emit");
    uom_repo.delete_uom(u2.id).expect("delete_uom 2");
    uom_repo.delete_uom(u1.id).expect("delete_uom 1");
    uom_repo.delete_class(uclass.id).expect("delete_class");

    // 9. Integration Mappings
    let im_repo = db.integration_mappings();
    let im = im_repo
        .create(CreateIntegrationMapping {
            integration: "shopify".into(),
            mapping_group: "carrier".into(),
            field_name: "carrier_code".into(),
            external_value: "SECRET-EXT-VAL".into(),
            internal_value: "SECRET-INT-VAL".into(),
        })
        .expect("im create");
    im_repo
        .update(
            im.id,
            UpdateIntegrationMapping {
                internal_value: Some("SECRET-INT-VAL-2".into()),
                is_active: Some(false),
            },
        )
        .expect("im update");
    im_repo
        .bulk_upsert(vec![CreateIntegrationMapping {
            integration: "shopify".into(),
            mapping_group: "carrier".into(),
            field_name: "carrier_code".into(),
            external_value: "SECRET-BULK-EXT".into(),
            internal_value: "SECRET-BULK-INT".into(),
        }])
        .expect("im bulk_upsert");
    im_repo.delete(im.id).expect("im delete");
    let cnt = list_outbox_events(&db).len();
    im_repo.delete(im.id).expect("im delete noop");
    assert_eq!(
        list_outbox_events(&db).len(),
        cnt,
        "0-row integration_mapping.delete must not emit"
    );

    // 10. Integration Field Mappings
    let ifm_repo = db.integration_field_mappings();
    let ifm = ifm_repo
        .create(CreateIntegrationFieldMapping {
            integration_account: "SECRET-IFM-ACCOUNT".into(),
            mapping_group: "order".into(),
            source_field: "order.ref".into(),
            destination_field: "external_ref".into(),
            template: Some("SECRET-IFM-TEMPLATE-{{x}}".into()),
            transform: FieldTransform::Uppercase,
            fallback: Some("SECRET-IFM-FALLBACK".into()),
        })
        .expect("ifm create");
    ifm_repo
        .update(
            ifm.id,
            UpdateIntegrationFieldMapping { is_active: Some(false), ..Default::default() },
        )
        .expect("ifm update");
    ifm_repo.delete(ifm.id).expect("ifm delete");
    ifm_repo
        .bulk_create(vec![CreateIntegrationFieldMapping {
            integration_account: "SECRET-IFM-ACCOUNT-2".into(),
            mapping_group: "order".into(),
            source_field: "order.code".into(),
            destination_field: "code".into(),
            template: None,
            transform: FieldTransform::Trim,
            fallback: None,
        }])
        .expect("ifm bulk_create");
    let ifm_ids: Vec<_> =
        ifm_repo.list(Default::default()).expect("ifm list").into_iter().map(|m| m.id).collect();
    let deleted_ifm = ifm_repo.bulk_delete(ifm_ids.clone()).expect("ifm bulk_delete");
    assert_eq!(deleted_ifm, 1);
    let cnt = list_outbox_events(&db).len();
    assert_eq!(ifm_repo.bulk_delete(ifm_ids).expect("ifm bulk_delete noop"), 0);
    assert_eq!(list_outbox_events(&db).len(), cnt, "0-row bulk_delete must not emit");

    // 11. Print Stations
    let ps_st = db.print_stations();
    let paired = ps_st
        .pair(CreatePrintStation {
            name: "SECRET-STATION-NAME".into(),
            printers: vec!["SECRET-PRINTER-1".into()],
        })
        .expect("pair");
    let pairing_token = paired.token.clone();
    let job = ps_st
        .enqueue_job(
            paired.station.id,
            EnqueuePrintJob {
                printer_name: Some("SECRET-PRINTER-1".into()),
                payload_kind: PrintPayloadKind::Zpl,
                payload: "^XA^FDSECRET-SHIPPING-LABEL-PII^FS^XZ".into(),
            },
        )
        .expect("enqueue_job");
    let picked = ps_st.next_job(paired.station.id).expect("next_job").expect("picked");
    assert_eq!(picked.id, job.id);
    // Empty queue poll must NOT emit a print_job.picked_up fact
    let cnt = list_outbox_events(&db).len();
    assert!(ps_st.next_job(paired.station.id).expect("empty next_job").is_none());
    assert_eq!(
        list_outbox_events(&db).len(),
        cnt,
        "empty poll heartbeat must not emit outbox fact"
    );
    ps_st.complete_job(job.id, true).expect("complete_job");
    ps_st.revoke_station(paired.station.id).expect("revoke_station");

    // 12. Purgatory
    let purg = db.purgatory();
    let pord = purg
        .ingest(IngestOrder {
            channel_id: None,
            external_order_id: "SHOP-9001".into(),
            external_status: Some("paid".into()),
            metadata: serde_json::json!({"buyer_email": "SECRET-PURGATORY-PII@example.com"}),
            items: vec![IngestLineItem {
                external_sku: "EXT-P1".into(),
                quantity: dec!(1),
                product_id: None,
            }],
        })
        .expect("purgatory ingest");
    purg.map_line(
        pord.id,
        pord.items[0].id,
        MapPurgatoryLine { product_id: Some(pid), ..Default::default() },
    )
    .expect("purgatory map_line");
    purg.post(pord.id).expect("purgatory post");
    purg.delete(pord.id).expect("purgatory delete");
    let cnt = list_outbox_events(&db).len();
    purg.delete(pord.id).expect("purgatory delete noop");
    assert_eq!(list_outbox_events(&db).len(), cnt, "0-row purgatory.delete must not emit");

    // 13. Search Configs (ensure table exists if not yet migrated)
    {
        let conn = db.pool().get().expect("conn");
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS search_configs (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT,
                searchable_fields TEXT NOT NULL DEFAULT '[]',
                facets TEXT NOT NULL DEFAULT '[]',
                synonyms TEXT NOT NULL DEFAULT '[]',
                boost_rules TEXT NOT NULL DEFAULT '[]',
                is_active INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now'))
            );",
        )
        .expect("ensure search_configs");
    }
    let sc_repo = db.search_configs();
    let sc = sc_repo
        .create(CreateSearchConfig {
            name: "SECRET-SC-NAME".into(),
            description: Some("SECRET-SC-DESC".into()),
            searchable_fields: vec![SearchField {
                field_name: "title".into(),
                weight: 1.5,
                tokenizer: Tokenizer::Standard,
                enabled: true,
            }],
            facets: vec![],
            synonyms: vec![],
            boost_rules: vec![],
        })
        .expect("search_config create");
    sc_repo
        .update(
            sc.id,
            UpdateSearchConfig {
                description: Some(Some("SECRET-SC-DESC-2".into())),
                ..Default::default()
            },
        )
        .expect("search_config update");
    sc_repo.set_active(sc.id).expect("search_config set_active");
    sc_repo.delete(sc.id).expect("search_config delete");
    let cnt = list_outbox_events(&db).len();
    sc_repo.delete(sc.id).expect("search_config delete noop");
    assert_eq!(list_outbox_events(&db).len(), cnt, "0-row search_config.delete must not emit");

    // 14. Stock Snapshots
    let snap_repo = db.stock_snapshots();
    let snap = snap_repo
        .capture(CaptureStockSnapshot { label: Some("SECRET-SNAP-LABEL".into()), lines: vec![] })
        .expect("stock_snapshot capture");
    snap_repo.delete(snap.id).expect("stock_snapshot delete");
    let cnt = list_outbox_events(&db).len();
    snap_repo.delete(snap.id).expect("stock_snapshot delete noop");
    assert_eq!(list_outbox_events(&db).len(), cnt, "0-row stock_snapshot.delete must not emit");

    // 15. Topology Snapshots
    let topo_repo = db.topology_snapshots();
    let topo = topo_repo
        .capture(CaptureTopologySnapshot {
            channels_total: 3,
            channels_active: 2,
            warehouses_total: 1,
            products_total: 100,
            open_orders: 5,
            signals: serde_json::json!({"secret_signal": "SECRET-TOPO-SIGNAL"}),
        })
        .expect("topology_snapshot capture");
    topo_repo.delete(topo.id).expect("topology_snapshot delete");
    let cnt = list_outbox_events(&db).len();
    topo_repo.delete(topo.id).expect("topology_snapshot delete noop");
    assert_eq!(list_outbox_events(&db).len(), cnt, "0-row topology_snapshot.delete must not emit");

    // 16. Activity Logs
    let act_repo = db.activity_logs();
    act_repo
        .record(RecordActivity {
            subject_type: "order".into(),
            subject_id: Uuid::new_v4(),
            action: "reviewed".into(),
            summary: "SECRET-ACTIVITY-SUMMARY".into(),
            actor_kind: ActorKind::User,
            actor: Some("SECRET-ACTOR-PII@example.com".into()),
            metadata: serde_json::json!({"note": "SECRET-ACTIVITY-META"}),
        })
        .expect("activity_log record");

    // 17. Vector Search
    #[cfg(feature = "vector")]
    {
        let vec_repo = db.vector();
        vec_repo
            .store_embedding(
                EntityType::Product,
                "prod-1",
                &[0.1, 0.2, 0.3],
                "SECRET-TEXT-HASH",
                "m1",
            )
            .expect("store_embedding 1");
        vec_repo
            .store_embedding(
                EntityType::Product,
                "prod-2",
                &[0.4, 0.5, 0.6],
                "SECRET-TEXT-HASH-2",
                "m1",
            )
            .expect("store_embedding 2");
        vec_repo.delete_embedding(EntityType::Product, "prod-1").expect("delete_embedding");
        let cnt = list_outbox_events(&db).len();
        vec_repo.delete_embedding(EntityType::Product, "prod-1").expect("delete_embedding noop");
        assert_eq!(list_outbox_events(&db).len(), cnt, "0-row delete_embedding must not emit");
        let cleared = vec_repo.clear_embeddings(EntityType::Product).expect("clear_embeddings");
        assert_eq!(cleared, 1);
        let cnt = list_outbox_events(&db).len();
        assert_eq!(vec_repo.clear_embeddings(EntityType::Product).expect("clear noop"), 0);
        assert_eq!(list_outbox_events(&db).len(), cnt, "0-row clear_embeddings must not emit");
    }

    // Verify every expected fact type was recorded
    let events = list_outbox_events(&db);
    let types: Vec<&str> = events.iter().map(|(t, _, _)| t.as_str()).collect();
    for expected in [
        "item_cost.set",
        "item_cost.average_updated",
        "item_cost.last_updated",
        "cost_layer.created",
        "cost_layer.issued_fifo",
        "cost_layer.issued_lifo",
        "cost_transaction.recorded",
        "cost_variance.recorded",
        "cost_adjustment.created",
        "cost_adjustment.approved",
        "cost_adjustment.applied",
        "cost_adjustment.rejected",
        "cost_rollup.calculated",
        "channel.created",
        "channel.updated",
        "channel.lock_changed",
        "channel.products_synced",
        "channel.deleted",
        "custom_object_type.created",
        "custom_object_type.updated",
        "custom_object_type.deleted",
        "custom_object.created",
        "custom_object.updated",
        "custom_object.deleted",
        "edi_document.created",
        "edi_document.status_changed",
        "price_level.created",
        "price_level.updated",
        "price_level.entry_set",
        "price_level.entry_deleted",
        "price_level.deleted",
        "price_schedule.created",
        "price_schedule.updated",
        "price_schedule.entry_set",
        "price_schedule.entry_deleted",
        "price_schedule.deleted",
        "supplier_sku.created",
        "supplier_sku.updated",
        "supplier_sku.bulk_upserted",
        "supplier_sku.deleted",
        "unit_class.created",
        "unit_class.deleted",
        "unit_of_measure.created",
        "unit_of_measure.base_set",
        "unit_of_measure.deleted",
        "unit_conversion_rule.created",
        "unit_conversion_rule.deleted",
        "integration_mapping.created",
        "integration_mapping.updated",
        "integration_mapping.bulk_upserted",
        "integration_mapping.deleted",
        "integration_field_mapping.created",
        "integration_field_mapping.updated",
        "integration_field_mapping.deleted",
        "integration_field_mapping.bulk_deleted",
        "print_station.paired",
        "print_station.revoked",
        "print_job.enqueued",
        "print_job.picked_up",
        "print_job.completed",
        "purgatory_order.ingested",
        "purgatory_order.line_mapped",
        "purgatory_order.posted",
        "purgatory_order.deleted",
        "search_config.created",
        "search_config.updated",
        "search_config.activated",
        "search_config.deleted",
        "stock_snapshot.captured",
        "stock_snapshot.deleted",
        "topology_snapshot.captured",
        "topology_snapshot.deleted",
        "activity_log.recorded",
        #[cfg(feature = "vector")]
        "vector.embedding_stored",
        #[cfg(feature = "vector")]
        "vector.embedding_deleted",
        #[cfg(feature = "vector")]
        "vector.embeddings_cleared",
    ] {
        assert!(
            types.contains(&expected),
            "missing expected outbox fact `{expected}`; recorded types: {types:?}"
        );
    }

    // Strict PII, secret, raw-payload, and free-text redaction check
    let all_payloads: String =
        events.iter().map(|(_, _, p)| p.as_str()).collect::<Vec<_>>().join("\n");
    for secret in [
        pairing_token.as_str(),
        "SECRET-FIFO-NOTE",
        "SECRET-LIFO-NOTE",
        "SECRET-COST-TX-NOTE",
        "SECRET-VARIANCE-NOTE",
        "SECRET-ADJ-REASON",
        "SECRET-REJECT-REASON",
        "SECRET-COST-CREATOR",
        "SECRET-COST-APPROVER",
        "SECRET-CHANNEL-NAME",
        "SECRET-CHANNEL-UPDATED",
        "SECRET-CHANNEL-META",
        "SECRET-CH-UPD",
        "SECRET-TAG",
        "SECRET-TYPE-DISPLAY",
        "SECRET-TYPE-DESC",
        "SECRET-FIELD-DESC",
        "SECRET-CUSTOM-OBJECT-VALUE",
        "SECRET-EDI-PARTNER",
        "SECRET-EDI-REF",
        "SECRET-EDI-X12-PAYLOAD",
        "SECRET-EDI-ERROR-PROSE",
        "SECRET-PL-NAME",
        "SECRET-PL-DESC",
        "SECRET-PS-NAME",
        "SECRET-UOM-DESC",
        "SECRET-EXT-VAL",
        "SECRET-INT-VAL",
        "SECRET-BULK-EXT",
        "SECRET-BULK-INT",
        "SECRET-IFM-ACCOUNT",
        "SECRET-IFM-TEMPLATE",
        "SECRET-IFM-FALLBACK",
        "SECRET-STATION-NAME",
        "SECRET-PRINTER-1",
        "SECRET-SHIPPING-LABEL-PII",
        "SECRET-PURGATORY-PII",
        "SECRET-SC-NAME",
        "SECRET-SC-DESC",
        "SECRET-SNAP-LABEL",
        "SECRET-TOPO-SIGNAL",
        "SECRET-ACTIVITY-SUMMARY",
        "SECRET-ACTOR-PII",
        "SECRET-ACTIVITY-META",
        "SECRET-TEXT-HASH",
    ] {
        assert!(
            !all_payloads.contains(secret),
            "sensitive value `{secret}` leaked into kernel_outbox payload!"
        );
    }
}

#[test]
fn outbox_abort_and_silent_ignore_roll_back_mutations_atomically() {
    for mode in ["abort", "ignore"] {
        let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("db");

        // Pre-seed records for update/transition rollback tests before installing triggers
        let edi = db
            .edi_documents()
            .create(CreateEdiDocument {
                document_type: "850".into(),
                direction: EdiDirection::Inbound,
                partner: None,
                reference: None,
                payload: None,
            })
            .expect("seed edi");
        let ch = db
            .channels()
            .create(CreateChannel {
                name: "RB Channel".into(),
                channel_type: ChannelType::SalesChannel,
                integration: None,
                default_warehouse_id: None,
                tags: vec![],
                metadata: serde_json::json!({}),
            })
            .expect("seed channel");
        db.cost_accounting()
            .set_item_cost(SetItemCost {
                sku: "RB-SKU".into(),
                standard_cost: Some(dec!(10.00)),
                ..Default::default()
            })
            .expect("seed item_cost");
        let baseline_events = list_outbox_events(&db).len();

        if mode == "abort" {
            install_abort_trigger(&db);
        } else {
            install_ignore_trigger(&db);
        }

        // 1. Cost accounting mutation must roll back
        assert!(
            db.cost_accounting().update_last_cost("RB-SKU", dec!(99.00)).is_err(),
            "{mode}: update_last_cost must fail when outbox insert fails"
        );
        assert_eq!(
            db.cost_accounting().get_item_cost("RB-SKU").expect("get").expect("exists").last_cost,
            dec!(10.00),
            "{mode}: item_cost.last_cost must roll back"
        );

        // 2. EDI status transition must roll back
        assert!(
            db.edi_documents().set_status(edi.id, EdiStatus::Processed, None).is_err(),
            "{mode}: edi.set_status must fail when outbox insert fails"
        );
        assert_eq!(
            db.edi_documents().get(edi.id).expect("get").expect("exists").status,
            EdiStatus::Pending,
            "{mode}: edi status must roll back to pending"
        );

        // 3. Channel lock change must roll back
        assert!(
            db.channels().set_lock(ch.id, true).is_err(),
            "{mode}: channel.set_lock must fail when outbox insert fails"
        );
        assert!(
            !db.channels().get(ch.id).expect("get").expect("exists").api_locked,
            "{mode}: channel api_locked must roll back"
        );

        // 4. Activity log insert must roll back
        assert!(
            db.activity_logs()
                .record(RecordActivity {
                    subject_type: "order".into(),
                    subject_id: Uuid::new_v4(),
                    action: "blocked".into(),
                    summary: "nope".into(),
                    actor_kind: ActorKind::System,
                    actor: None,
                    metadata: serde_json::json!({}),
                })
                .is_err(),
            "{mode}: activity_logs.record must fail when outbox insert fails"
        );
        assert!(
            db.activity_logs().list(Default::default()).expect("list").is_empty(),
            "{mode}: activity_logs table must remain empty after rollback"
        );

        // 5. Print station pairing must roll back
        assert!(
            db.print_stations()
                .pair(CreatePrintStation { name: "Bench".into(), printers: vec![] })
                .is_err(),
            "{mode}: print_stations.pair must fail when outbox insert fails"
        );
        assert!(
            db.print_stations().list_stations().expect("list").is_empty(),
            "{mode}: print_stations must remain empty after rollback"
        );

        // 6. Vector embedding store must roll back
        #[cfg(feature = "vector")]
        {
            assert!(
                db.vector()
                    .store_embedding(EntityType::Product, "rb-p", &[1.0, 0.0], "h", "m")
                    .is_err(),
                "{mode}: vector.store_embedding must fail when outbox insert fails"
            );
            assert!(
                !db.vector().has_embedding(EntityType::Product, "rb-p").expect("has"),
                "{mode}: vector embedding must roll back"
            );
        }

        assert_eq!(
            list_outbox_events(&db).len(),
            baseline_events,
            "{mode}: zero new outbox rows may commit on rollback"
        );

        // Drop trigger and confirm clean retry succeeds with exactly one new fact each
        drop_triggers(&db);
        let processed = db
            .edi_documents()
            .set_status(edi.id, EdiStatus::Processed, None)
            .expect("retry edi set_status");
        assert_eq!(processed.status, EdiStatus::Processed);
        assert_eq!(list_outbox_events(&db).len(), baseline_events + 1);
    }
}
