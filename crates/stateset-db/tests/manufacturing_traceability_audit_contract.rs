//! Behavioral mutation-evidence contracts for Manufacturing, Traceability,
//! Quality, Backorders & Warranties repositories: BOMs, production batches,
//! work orders, quality inspections/NCRs/holds/defect codes, backorders &
//! allocations, warranties & claims, lots & genealogy/certificates, and serial
//! numbers & reservations.
#![cfg(feature = "sqlite")]

use chrono::{Duration, Utc};
use rust_decimal_macros::dec;
use stateset_core::{
    AddLotCertificate, AddWorkOrderMaterial, AdjustLocationInventory, AdjustLot, AllocateBackorder,
    BackorderRepository, BomRepository, BomStatus, CertificateType, ClaimResolution, ClaimStatus,
    ConsumeLot, CreateBackorder, CreateBom, CreateBomComponent, CreateCustomer, CreateDefectCode,
    CreateInspection, CreateInspectionItem, CreateInventoryItem, CreateLocation, CreateLot,
    CreateNonConformance, CreateProduct, CreateProductVariant, CreateProductionBatch,
    CreateQualityHold, CreateSerialNumber, CreateSerialNumbersBulk, CreateWarehouse,
    CreateWarranty, CreateWarrantyClaim, CreateWorkOrder, CreateWorkOrderTask, CustomerRepository,
    Disposition, FulfillBackorder, FulfillmentSourceType, HoldType, InspectionResult,
    InspectionType, InventoryRepository, LocationType, LotRepository, LotStatus, MergeLots,
    MoveSerial, NonConformanceSource, ProductRepository, ProductStatus, ProductionBatchRepository,
    QualityRepository, RecordInspectionResult, ReleaseQualityHold, ReserveLot, ReserveSerialNumber,
    SerialRepository, SerialStatus, Severity, SplitLot, TransferLot, TransferSerialOwnership,
    UpdateBackorder, UpdateBom, UpdateInspection, UpdateLot, UpdateNonConformance, UpdateProduct,
    UpdateProductionBatch, UpdateSerialNumber, UpdateWarranty, UpdateWarrantyClaim,
    UpdateWorkOrder, UpdateWorkOrderTask, WarehouseRepository, WarehouseType, WarrantyRepository,
    WarrantyType, WorkOrderPriority, WorkOrderRepository, WorkOrderStock,
};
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
fn manufacturing_traceability_quality_backorder_warranty_emit_facts_and_redact_pii() {
    let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("db");

    // Seed shared warehouse, locations, products, inventory, and customers
    let wh1 = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: "MFG-WH-1".into(),
            name: "Plant Alpha".into(),
            warehouse_type: WarehouseType::Distribution,
            ..Default::default()
        })
        .expect("wh1");
    let wh2 = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: "MFG-WH-2".into(),
            name: "Plant Beta".into(),
            warehouse_type: WarehouseType::Distribution,
            ..Default::default()
        })
        .expect("wh2");
    let loc_src = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh1.id,
            code: Some("MFG-SRC".into()),
            location_type: LocationType::Bulk,
            is_pickable: Some(true),
            is_receivable: Some(true),
            ..Default::default()
        })
        .expect("loc_src");
    let loc_out = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh1.id,
            code: Some("MFG-OUT".into()),
            location_type: LocationType::Receiving,
            is_pickable: Some(true),
            is_receivable: Some(true),
            ..Default::default()
        })
        .expect("loc_out");

    let finished_prod = db
        .products()
        .create(CreateProduct {
            name: "Finished Widget".into(),
            slug: None,
            description: None,
            product_type: None,
            attributes: None,
            seo: None,
            variants: Some(vec![CreateProductVariant {
                sku: "FIN-001".into(),
                price: dec!(100.00),
                ..Default::default()
            }]),
        })
        .expect("finished prod");
    db.products()
        .update(
            finished_prod.id,
            UpdateProduct { status: Some(ProductStatus::Active), ..Default::default() },
        )
        .expect("activate finished prod");

    let comp_prod = db
        .products()
        .create(CreateProduct {
            name: "Component Bolt".into(),
            slug: None,
            description: None,
            product_type: None,
            attributes: None,
            seo: None,
            variants: Some(vec![CreateProductVariant {
                sku: "COMP-001".into(),
                price: dec!(2.50),
                ..Default::default()
            }]),
        })
        .expect("comp prod");
    db.products()
        .update(
            comp_prod.id,
            UpdateProduct { status: Some(ProductStatus::Active), ..Default::default() },
        )
        .expect("activate comp prod");

    db.warehouse()
        .adjust_inventory(AdjustLocationInventory {
            location_id: loc_src.id,
            sku: "COMP-001".into(),
            lot_id: None,
            quantity: dec!(50),
            reason: "seed component stock".into(),
            reference_type: None,
            reference_id: None,
            performed_by: None,
        })
        .expect("seed comp stock");
    db.inventory()
        .create_item(CreateInventoryItem {
            sku: "BO-SKU-1".into(),
            name: "Backorder SKU".into(),
            description: None,
            unit_of_measure: None,
            initial_quantity: Some(dec!(20)),
            location_id: Some(1),
            reorder_point: None,
            safety_stock: None,
        })
        .expect("seed backorder sku inventory");

    let customer_a = db
        .customers()
        .create(CreateCustomer {
            email: "warranty-owner-a@example.com".into(),
            first_name: "Owner".into(),
            last_name: "Alpha".into(),
            ..Default::default()
        })
        .expect("customer a");
    let customer_b = db
        .customers()
        .create(CreateCustomer {
            email: "warranty-owner-b@example.com".into(),
            first_name: "Owner".into(),
            last_name: "Beta".into(),
            ..Default::default()
        })
        .expect("customer b");

    // 1. BOMs & Components
    let bom = db
        .bom()
        .create(CreateBom {
            product_id: finished_prod.id,
            name: "Widget BOM v1".into(),
            description: Some("SECRET_BOM_DESCRIPTION".into()),
            revision: Some("1.0".into()),
            components: Some(vec![CreateBomComponent {
                component_product_id: Some(comp_prod.id),
                component_sku: Some("COMP-001".into()),
                name: "Bolt".into(),
                quantity: dec!(2),
                unit_of_measure: Some("each".into()),
                position: Some("P1".into()),
                notes: Some("SECRET_BOM_COMP_NOTE".into()),
            }]),
            created_by: None,
        })
        .expect("create bom");
    let extra_comp = db
        .bom()
        .add_component(
            bom.id,
            CreateBomComponent {
                component_product_id: None,
                component_sku: Some("WASHER-01".into()),
                name: "Washer".into(),
                quantity: dec!(1),
                unit_of_measure: Some("each".into()),
                position: Some("P2".into()),
                notes: Some("SECRET_EXTRA_COMP_NOTE".into()),
            },
        )
        .expect("add component");
    db.bom()
        .update_component(
            extra_comp.id,
            CreateBomComponent {
                component_product_id: None,
                component_sku: Some("WASHER-01".into()),
                name: "Washer Updated".into(),
                quantity: dec!(3),
                unit_of_measure: Some("each".into()),
                position: Some("P2".into()),
                notes: Some("SECRET_UPDATED_COMP_NOTE".into()),
            },
        )
        .expect("update component");
    db.bom().remove_component(extra_comp.id).expect("remove component");
    let bom = db
        .bom()
        .update(
            bom.id,
            UpdateBom {
                status: Some(BomStatus::Active),
                description: Some("SECRET_BOM_UPDATED_DESC".into()),
                ..Default::default()
            },
        )
        .expect("activate bom");

    let batch_boms = db
        .bom()
        .create_batch_atomic(vec![CreateBom {
            product_id: finished_prod.id,
            name: "Batch BOM".into(),
            revision: Some("2.0".into()),
            ..Default::default()
        }])
        .expect("create bom batch");
    db.bom().delete_batch_atomic(vec![batch_boms[0].id]).expect("delete bom batch");

    // 2. Work Orders, Materials, Tasks & Production Batches
    let wo = db
        .work_orders()
        .create(CreateWorkOrder {
            product_id: finished_prod.id,
            bom_id: Some(bom.id),
            work_center_id: Some("WC-1".into()),
            assigned_to: Some(Uuid::new_v4()),
            priority: Some(WorkOrderPriority::High),
            quantity_to_build: dec!(5),
            scheduled_start: None,
            scheduled_end: None,
            notes: Some("SECRET_WO_NOTE".into()),
            tasks: None,
            stock: Some(WorkOrderStock {
                source_location_id: loc_src.id,
                output_location_id: loc_out.id,
                output_sku: "FIN-001".into(),
            }),
        })
        .expect("create wo");
    db.work_orders()
        .update(
            wo.id,
            UpdateWorkOrder {
                priority: Some(WorkOrderPriority::Urgent),
                notes: Some("SECRET_WO_UPDATED_NOTE".into()),
                ..Default::default()
            },
        )
        .expect("update wo");
    let extra_mat = db
        .work_orders()
        .add_material(
            wo.id,
            AddWorkOrderMaterial {
                component_id: None,
                component_sku: "COMP-001".into(),
                component_name: "Extra Bolt".into(),
                quantity: dec!(2),
            },
        )
        .expect("add material");
    let task = db
        .work_orders()
        .add_task(
            wo.id,
            CreateWorkOrderTask {
                sequence: Some(1),
                task_name: "Assemble".into(),
                estimated_hours: Some(dec!(1.5)),
                assigned_to: Some(Uuid::new_v4()),
                notes: Some("SECRET_TASK_NOTE".into()),
            },
        )
        .expect("add task");
    db.work_orders()
        .update_task(
            task.id,
            UpdateWorkOrderTask {
                notes: Some("SECRET_TASK_UPDATED_NOTE".into()),
                ..Default::default()
            },
        )
        .expect("update task");
    db.work_orders().start_task(task.id).expect("start task");
    db.work_orders().complete_task(task.id, Some(dec!(1.25))).expect("complete task");
    let task_del = db
        .work_orders()
        .add_task(
            wo.id,
            CreateWorkOrderTask {
                sequence: Some(2),
                task_name: "Remove Me".into(),
                ..Default::default()
            },
        )
        .expect("add task to remove");
    db.work_orders().remove_task(task_del.id).expect("remove task");

    db.work_orders().start(wo.id).expect("start wo");
    db.work_orders().consume_material(extra_mat.id, dec!(1)).expect("consume material");
    db.work_orders().complete(wo.id, dec!(5)).expect("complete wo");

    let wo_batch = db
        .work_orders()
        .create_batch_atomic(vec![CreateWorkOrder {
            product_id: finished_prod.id,
            bom_id: None,
            quantity_to_build: dec!(2),
            ..Default::default()
        }])
        .expect("wo batch");
    let prod_batch = db
        .production_batches()
        .create(CreateProductionBatch {
            name: "Run-001".into(),
            vendor_id: None,
            work_order_ids: vec![],
            notes: Some("SECRET_BATCH_NOTE".into()),
            scheduled_start: None,
            scheduled_end: None,
        })
        .expect("create production batch");
    db.production_batches()
        .update(
            prod_batch.id,
            UpdateProductionBatch {
                name: Some("Run-001-Updated".into()),
                notes: Some("SECRET_BATCH_UPDATED_NOTE".into()),
                ..Default::default()
            },
        )
        .expect("update production batch");
    db.production_batches()
        .add_work_orders(prod_batch.id, vec![wo_batch[0].id])
        .expect("add work orders");
    db.production_batches()
        .remove_work_order(prod_batch.id, wo_batch[0].id)
        .expect("remove work order");
    db.production_batches().delete(prod_batch.id).expect("delete production batch");
    db.work_orders().delete_batch_atomic(vec![wo_batch[0].id]).expect("cancel wo batch");

    // 3. Quality: Defect Codes, Inspections, NCRs & Holds
    let defect = db
        .quality()
        .create_defect_code(CreateDefectCode {
            code: "SCRATCH-01".into(),
            name: "Surface Scratch".into(),
            description: Some("SECRET_DEFECT_DESC".into()),
            category: "cosmetic".into(),
            severity: Severity::Minor,
        })
        .expect("create defect code");
    db.quality().deactivate_defect_code(defect.id).expect("deactivate defect code");
    let count_after_deact = list_outbox_events(&db).len();
    db.quality().deactivate_defect_code(defect.id).expect("repeat deactivate noop");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_deact,
        "repeat defect code deactivation must not emit a duplicate fact"
    );

    let insp = db
        .quality()
        .create_inspection(CreateInspection {
            inspection_type: InspectionType::Final,
            reference_type: "work_order".into(),
            reference_id: wo.id,
            inspector_id: Some("SECRET_INSPECTOR_ALICE".into()),
            scheduled_at: None,
            notes: Some("SECRET_INSP_NOTE".into()),
            items: vec![CreateInspectionItem {
                sku: "FIN-001".into(),
                lot_number: None,
                serial_number: None,
                quantity_to_inspect: dec!(5),
            }],
        })
        .expect("create inspection");
    db.quality()
        .update_inspection(
            insp.id,
            UpdateInspection {
                inspector_id: Some("SECRET_INSPECTOR_BOB".into()),
                notes: Some("SECRET_INSP_UPDATED_NOTE".into()),
                ..Default::default()
            },
        )
        .expect("update inspection");
    db.quality().start_inspection(insp.id).expect("start inspection");
    db.quality()
        .record_inspection_result(RecordInspectionResult {
            item_id: insp.items[0].id,
            quantity_passed: dec!(5),
            quantity_failed: dec!(0),
            result: InspectionResult::Pass,
            defect_codes: vec![],
            measurements: Some(serde_json::json!({ "secret_gauge": "SECRET_MEASURE_VAL" })),
            notes: Some("SECRET_ITEM_RESULT_NOTE".into()),
        })
        .expect("record result");
    db.quality().complete_inspection(insp.id).expect("complete inspection");

    let insp_del = db
        .quality()
        .create_inspection(CreateInspection {
            inspection_type: InspectionType::Random,
            reference_type: "work_order".into(),
            reference_id: wo.id,
            ..Default::default()
        })
        .expect("create delete inspection");
    db.quality().delete_inspection(insp_del.id).expect("delete inspection");

    let ncr = db
        .quality()
        .create_ncr(CreateNonConformance {
            inspection_id: Some(insp.id),
            source: NonConformanceSource::Inspection,
            severity: Severity::Major,
            sku: "FIN-001".into(),
            lot_number: None,
            serial_number: None,
            quantity_affected: dec!(1),
            description: "SECRET_NCR_DESCRIPTION".into(),
            assigned_to: Some("SECRET_QA_ENGINEER".into()),
        })
        .expect("create ncr");
    db.quality()
        .update_ncr(
            ncr.id,
            UpdateNonConformance {
                root_cause: Some("SECRET_ROOT_CAUSE".into()),
                corrective_action: Some("SECRET_CORRECTIVE_ACTION".into()),
                preventive_action: Some("SECRET_PREVENTIVE_ACTION".into()),
                disposition: Some(Disposition::Rework),
                disposition_quantity: Some(dec!(1)),
                assigned_to: Some("SECRET_QA_LEAD".into()),
                ..Default::default()
            },
        )
        .expect("update ncr");
    db.quality().close_ncr(ncr.id).expect("close ncr");
    let count_after_close = list_outbox_events(&db).len();
    db.quality().close_ncr(ncr.id).expect("repeat close ncr noop");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_close,
        "idempotent NCR close must not emit a duplicate fact"
    );

    let ncr_cancel = db
        .quality()
        .create_ncr(CreateNonConformance {
            source: NonConformanceSource::Inspection,
            severity: Severity::Minor,
            sku: "FIN-001".into(),
            quantity_affected: dec!(1),
            description: "Cancel me".into(),
            ..Default::default()
        })
        .expect("create cancel ncr");
    db.quality().cancel_ncr(ncr_cancel.id).expect("cancel ncr");

    let hold = db
        .quality()
        .create_hold(CreateQualityHold {
            sku: "FIN-001".into(),
            lot_number: None,
            serial_number: None,
            location_id: Some(loc_out.id),
            quantity: dec!(1),
            reason: "SECRET_HOLD_REASON".into(),
            hold_type: HoldType::QualityInspection,
            ncr_id: None,
            inspection_id: Some(insp.id),
            placed_by: "SECRET_HOLD_PLACER".into(),
            expires_at: None,
        })
        .expect("create hold");
    db.quality()
        .release_hold(
            hold.id,
            ReleaseQualityHold {
                released_by: "SECRET_HOLD_RELEASER".into(),
                release_notes: Some("SECRET_HOLD_RELEASE_NOTE".into()),
            },
        )
        .expect("release hold");

    // 4. Backorders & Allocations
    let bo = db
        .backorder()
        .create_backorder(CreateBackorder {
            order_id: Uuid::new_v4(),
            order_line_id: Some(Uuid::new_v4()),
            customer_id: customer_a.id.into_uuid(),
            sku: "BO-SKU-1".into(),
            quantity: dec!(5),
            priority: None,
            expected_date: None,
            promised_date: None,
            source_location_id: Some(1),
            notes: Some("SECRET_BO_NOTE".into()),
        })
        .expect("create backorder");
    db.backorder()
        .update_backorder(
            bo.id,
            UpdateBackorder { notes: Some("SECRET_BO_UPDATED_NOTE".into()), ..Default::default() },
        )
        .expect("update backorder");
    let alloc = db
        .backorder()
        .allocate_backorder(AllocateBackorder {
            backorder_id: bo.id,
            quantity: dec!(5),
            location_id: Some(1),
            lot_id: None,
            expires_at: None,
        })
        .expect("allocate backorder");
    db.backorder().confirm_allocation(alloc.id).expect("confirm allocation");
    db.backorder()
        .fulfill_backorder(FulfillBackorder {
            backorder_id: bo.id,
            quantity: dec!(5),
            source_type: FulfillmentSourceType::Inventory,
            source_id: None,
            notes: Some("SECRET_BO_FULFILL_NOTE".into()),
            fulfilled_by: Some("SECRET_BO_FULFILLER".into()),
        })
        .expect("fulfill backorder");

    let bo_cancel = db
        .backorder()
        .create_backorder(CreateBackorder {
            order_id: Uuid::new_v4(),
            order_line_id: None,
            customer_id: customer_a.id.into_uuid(),
            sku: "BO-SKU-1".into(),
            quantity: dec!(3),
            priority: None,
            expected_date: None,
            promised_date: None,
            source_location_id: Some(1),
            notes: None,
        })
        .expect("create cancel backorder");
    let alloc_rel = db
        .backorder()
        .allocate_backorder(AllocateBackorder {
            backorder_id: bo_cancel.id,
            quantity: dec!(1),
            location_id: Some(1),
            lot_id: None,
            expires_at: None,
        })
        .expect("allocate for release");
    db.backorder().release_allocation(alloc_rel.id).expect("release allocation");
    let count_after_rel = list_outbox_events(&db).len();
    db.backorder().release_allocation(alloc_rel.id).expect("repeat release noop");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_rel,
        "idempotent allocation release must not emit a duplicate fact"
    );
    let _alloc_exp = db
        .backorder()
        .allocate_backorder(AllocateBackorder {
            backorder_id: bo_cancel.id,
            quantity: dec!(1),
            location_id: Some(1),
            lot_id: None,
            expires_at: Some(Utc::now() - Duration::seconds(60)),
        })
        .expect("allocate expired");
    let expired_allocs = db.backorder().expire_allocations().expect("expire allocations");
    assert_eq!(expired_allocs, 1);
    db.backorder().cancel_backorder(bo_cancel.id).expect("cancel backorder");
    let count_after_bo_cancel = list_outbox_events(&db).len();
    db.backorder().cancel_backorder(bo_cancel.id).expect("repeat cancel bo noop");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_bo_cancel,
        "idempotent backorder cancel must not emit a duplicate fact"
    );

    // 5. Warranties & Claims
    let warranty = db
        .warranties()
        .create(CreateWarranty {
            customer_id: customer_a.id,
            product_id: Some(finished_prod.id),
            sku: Some("FIN-001".into()),
            warranty_type: Some(WarrantyType::Extended),
            provider: Some("StateSetCare".into()),
            coverage_description: Some("SECRET_WARRANTY_COVERAGE".into()),
            duration_months: Some(24),
            max_coverage_amount: Some(dec!(500.00)),
            max_claims: Some(5),
            terms: Some("SECRET_WARRANTY_TERMS".into()),
            notes: Some("SECRET_WARRANTY_NOTE".into()),
            ..Default::default()
        })
        .expect("create warranty");
    db.warranties()
        .update(
            warranty.id,
            UpdateWarranty {
                notes: Some("SECRET_WARRANTY_UPDATED_NOTE".into()),
                ..Default::default()
            },
        )
        .expect("update warranty");
    let claim1 = db
        .warranties()
        .create_claim(CreateWarrantyClaim {
            warranty_id: warranty.id,
            issue_description: "SECRET_CLAIM_ISSUE_DESC".into(),
            issue_category: Some("hardware".into()),
            contact_phone: Some("555-SECRET-CLAIM".into()),
            contact_email: Some("secret-claimant@example.com".into()),
            shipping_address: Some("SECRET_CLAIM_ADDRESS_123".into()),
            customer_notes: Some("SECRET_CLAIM_CUST_NOTE".into()),
            ..Default::default()
        })
        .expect("create claim1");
    db.warranties()
        .update_claim(
            claim1.id,
            UpdateWarrantyClaim {
                status: Some(ClaimStatus::UnderReview),
                internal_notes: Some("SECRET_CLAIM_INTERNAL_NOTE".into()),
                ..Default::default()
            },
        )
        .expect("update claim1");
    db.warranties().approve_claim(claim1.id).expect("approve claim1");
    db.warranties()
        .complete_claim(claim1.id, ClaimResolution::Replacement)
        .expect("complete claim1");

    let claim2 = db
        .warranties()
        .create_claim(CreateWarrantyClaim {
            warranty_id: warranty.id,
            issue_description: "SECRET_DENY_ISSUE".into(),
            ..Default::default()
        })
        .expect("create claim2");
    db.warranties().deny_claim(claim2.id, "SECRET_DENIAL_REASON").expect("deny claim2");

    let claim3 = db
        .warranties()
        .create_claim(CreateWarrantyClaim {
            warranty_id: warranty.id,
            issue_description: "Cancel claim".into(),
            ..Default::default()
        })
        .expect("create claim3");
    db.warranties().cancel_claim(claim3.id).expect("cancel claim3");

    db.warranties().transfer(warranty.id, customer_b.id).expect("transfer warranty");
    let batch_warranties = db
        .warranties()
        .create_batch_atomic(vec![CreateWarranty {
            customer_id: customer_a.id,
            sku: Some("FIN-001".into()),
            duration_months: Some(12),
            ..Default::default()
        }])
        .expect("create warranty batch");
    db.warranties()
        .update_batch_atomic(vec![(
            batch_warranties[0].id,
            UpdateWarranty { notes: Some("SECRET_BATCH_WRN_NOTE".into()), ..Default::default() },
        )])
        .expect("update warranty batch");
    db.warranties().delete_batch_atomic(vec![batch_warranties[0].id]).expect("void warranty batch");

    // 6. Lots, Reservations, Genealogy & Certificates
    let lot = db
        .lots()
        .create(CreateLot {
            lot_number: Some("LOT-AUD-001".into()),
            sku: "LOT-SKU-1".into(),
            quantity: dec!(50),
            initial_location_id: Some(wh1.id),
            attributes: Some(serde_json::json!({ "secret_attr": "SECRET_LOT_ATTR" })),
            notes: Some("SECRET_LOT_NOTE".into()),
            ..Default::default()
        })
        .expect("create lot");
    db.lots()
        .update(
            lot.id,
            UpdateLot { notes: Some("SECRET_LOT_UPDATED_NOTE".into()), ..Default::default() },
        )
        .expect("update lot");
    db.lots()
        .adjust(AdjustLot {
            lot_id: lot.id,
            quantity_change: dec!(5),
            location_id: Some(wh1.id),
            reason: "SECRET_LOT_ADJUST_REASON".into(),
            reference_type: None,
            reference_id: None,
            performed_by: Some("SECRET_LOT_OPERATOR".into()),
        })
        .expect("adjust lot");
    let lot_res1 = db
        .lots()
        .reserve(ReserveLot {
            lot_id: lot.id,
            quantity: dec!(5),
            reference_type: "order".into(),
            reference_id: Uuid::new_v4(),
            expires_in_seconds: None,
        })
        .expect("reserve lot1");
    db.lots().confirm_reservation(lot_res1).expect("confirm lot reservation");
    let lot_res2 = db
        .lots()
        .reserve(ReserveLot {
            lot_id: lot.id,
            quantity: dec!(5),
            reference_type: "order".into(),
            reference_id: Uuid::new_v4(),
            expires_in_seconds: None,
        })
        .expect("reserve lot2");
    db.lots().release_reservation(lot_res2).expect("release lot reservation");
    db.lots()
        .consume(ConsumeLot {
            lot_id: lot.id,
            quantity: dec!(5),
            reference_type: "order".into(),
            reference_id: Uuid::new_v4(),
            location_id: Some(wh1.id),
            performed_by: Some("SECRET_LOT_CONSUMER".into()),
        })
        .expect("consume lot");
    db.lots()
        .transfer(TransferLot {
            lot_id: lot.id,
            from_location_id: wh1.id,
            to_location_id: wh2.id,
            quantity: dec!(10),
            reason: Some("SECRET_LOT_TRANSFER_REASON".into()),
            performed_by: Some("SECRET_LOT_MOVER".into()),
        })
        .expect("transfer lot");
    let split_lot = db
        .lots()
        .split(SplitLot {
            lot_id: lot.id,
            quantity: dec!(10),
            new_lot_number: Some("LOT-AUD-001-S1".into()),
            reason: Some("SECRET_LOT_SPLIT_REASON".into()),
        })
        .expect("split lot");
    db.lots().quarantine(split_lot.id, "SECRET_LOT_QUARANTINE_REASON").expect("quarantine lot");
    db.lots().release_quarantine(split_lot.id).expect("release quarantine lot");

    let merge_src_a = db
        .lots()
        .create(CreateLot {
            lot_number: Some("LOT-MRG-A".into()),
            sku: "MRG-SKU-1".into(),
            quantity: dec!(10),
            initial_location_id: Some(wh1.id),
            ..Default::default()
        })
        .expect("merge src a");
    let merge_src_b = db
        .lots()
        .create(CreateLot {
            lot_number: Some("LOT-MRG-B".into()),
            sku: "MRG-SKU-1".into(),
            quantity: dec!(15),
            initial_location_id: Some(wh1.id),
            ..Default::default()
        })
        .expect("merge src b");
    db.lots()
        .merge(MergeLots {
            source_lot_ids: vec![merge_src_a.id, merge_src_b.id],
            target_lot_number: Some("LOT-MRG-OUT".into()),
            reason: Some("SECRET_LOT_MERGE_REASON".into()),
        })
        .expect("merge lots");

    let cert = db
        .lots()
        .add_certificate(AddLotCertificate {
            lot_id: lot.id,
            certificate_type: CertificateType::Coa,
            certificate_number: Some("COA-123".into()),
            document_url: Some("https://secret.example.com/SECRET_CERT_URL.pdf".into()),
            issued_by: Some("SECRET_CERT_ISSUER".into()),
            issued_at: None,
            expires_at: None,
            notes: Some("SECRET_CERT_NOTE".into()),
        })
        .expect("add cert");
    db.lots().delete_certificate(cert.id).expect("delete cert");

    let _exp_lot = db
        .lots()
        .create(CreateLot {
            lot_number: Some("LOT-EXP-1".into()),
            sku: "EXP-SKU-1".into(),
            quantity: dec!(5),
            expiration_date: Some(Utc::now() - Duration::days(1)),
            ..Default::default()
        })
        .expect("create expiring lot");
    assert_eq!(db.lots().expire_lots(Utc::now()).expect("expire lots"), 1);

    let del_lot = db
        .lots()
        .create(CreateLot {
            lot_number: Some("LOT-DEL-1".into()),
            sku: "DEL-SKU-1".into(),
            quantity: dec!(2),
            ..Default::default()
        })
        .expect("create delete lot");
    db.lots().delete(del_lot.id).expect("delete lot");

    // 7. Serials & Reservations
    let active_lot = db
        .lots()
        .create(CreateLot {
            lot_number: Some("LOT-SER-ACTIVE-1".into()),
            sku: "FIN-001".into(),
            quantity: dec!(5),
            initial_location_id: Some(loc_out.id),
            ..Default::default()
        })
        .expect("create active lot for serials");
    let ser = db
        .serials()
        .create(CreateSerialNumber {
            serial: Some("SN-AUD-001".into()),
            sku: "FIN-001".into(),
            lot_id: Some(active_lot.id),
            lot_number: Some(active_lot.lot_number),
            location_id: Some(loc_out.id),
            manufactured_at: None,
            notes: Some("SECRET_SERIAL_NOTE".into()),
            attributes: Some(serde_json::json!({ "secret": "SECRET_SERIAL_ATTR" })),
        })
        .expect("create serial");
    let bulk_serials = db
        .serials()
        .create_bulk(CreateSerialNumbersBulk {
            sku: "FIN-001".into(),
            quantity: 2,
            prefix: Some("SN-BULK".into()),
            lot_id: None,
            lot_number: None,
            location_id: Some(loc_out.id),
            manufactured_at: None,
        })
        .expect("create bulk serials");
    db.serials()
        .update(
            ser.id,
            UpdateSerialNumber {
                notes: Some("SECRET_SERIAL_UPDATED_NOTE".into()),
                ..Default::default()
            },
        )
        .expect("update serial");
    db.serials()
        .move_serial(MoveSerial {
            serial_id: ser.id,
            to_location_id: loc_src.id,
            performed_by: Some("SECRET_SERIAL_MOVER".into()),
            notes: Some("SECRET_SERIAL_MOVE_NOTE".into()),
        })
        .expect("move serial");
    let ser_res = db
        .serials()
        .reserve(ReserveSerialNumber {
            serial_id: ser.id,
            reference_type: "order".into(),
            reference_id: Uuid::new_v4(),
            reserved_by: Some("SECRET_SERIAL_RESERVER".into()),
            expires_in_seconds: Some(3600),
        })
        .expect("reserve serial");
    db.serials().confirm_reservation(ser_res.id).expect("confirm serial reservation");
    let count_after_ser_conf = list_outbox_events(&db).len();
    db.serials().confirm_reservation(ser_res.id).expect("repeat confirm serial noop");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_ser_conf,
        "idempotent serial reservation confirm must not emit a duplicate fact"
    );
    db.serials().mark_sold(ser.id, customer_a.id.into_uuid(), None).expect("mark serial sold");
    db.serials()
        .transfer_ownership(TransferSerialOwnership {
            serial_id: ser.id,
            new_owner_id: customer_b.id.into_uuid(),
            new_owner_type: "customer".into(),
            reference_type: None,
            reference_id: None,
            notes: Some("SECRET_TRANSFER_OWNER_NOTE".into()),
        })
        .expect("transfer ownership");
    db.serials().activate(ser.id).expect("activate serial");
    let count_after_act = list_outbox_events(&db).len();
    db.serials().activate(ser.id).expect("repeat activate noop");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_act,
        "idempotent serial activation must not emit a duplicate fact"
    );

    let ser2_res = db
        .serials()
        .reserve(ReserveSerialNumber {
            serial_id: bulk_serials[0].id,
            reference_type: "order".into(),
            reference_id: Uuid::new_v4(),
            reserved_by: None,
            expires_in_seconds: None,
        })
        .expect("reserve serial2");
    db.serials().release_reservation(ser2_res.id).expect("release serial reservation");
    let _ser2_exp = db
        .serials()
        .reserve(ReserveSerialNumber {
            serial_id: bulk_serials[0].id,
            reference_type: "order".into(),
            reference_id: Uuid::new_v4(),
            reserved_by: None,
            expires_in_seconds: Some(-60),
        })
        .expect("reserve expiring serial2");
    assert_eq!(
        db.serials().release_expired_reservations(Utc::now()).expect("expire serial res"),
        1
    );
    db.serials().quarantine(bulk_serials[0].id, "SECRET_SER_QUAR_REASON").expect("quarantine ser");
    db.serials().release_quarantine(bulk_serials[0].id).expect("release quarantine ser");
    db.serials().scrap(bulk_serials[0].id, "SECRET_SER_SCRAP_REASON").expect("scrap ser");
    db.serials().delete(bulk_serials[1].id).expect("delete unused serial");

    // Verify all expected event types were emitted
    let events = list_outbox_events(&db);
    let types: Vec<&str> = events.iter().map(|(t, _, _)| t.as_str()).collect();
    for expected in [
        "bom.created",
        "bom.updated",
        "bom_component.added",
        "bom_component.updated",
        "bom_component.removed",
        "work_order.created",
        "work_order.updated",
        "work_order.status_changed",
        "work_order.completed",
        "work_order_material.added",
        "work_order_material.consumed",
        "work_order_task.added",
        "work_order_task.updated",
        "work_order_task.started",
        "work_order_task.completed",
        "work_order_task.removed",
        "production_batch.created",
        "production_batch.updated",
        "production_batch.work_orders_added",
        "production_batch.work_order_removed",
        "production_batch.deleted",
        "defect_code.created",
        "defect_code.deactivated",
        "inspection.created",
        "inspection.updated",
        "inspection.started",
        "inspection.result_recorded",
        "inspection.completed",
        "inspection.deleted",
        "ncr.created",
        "ncr.updated",
        "ncr.closed",
        "ncr.cancelled",
        "quality_hold.created",
        "quality_hold.released",
        "backorder.created",
        "backorder.updated",
        "backorder.fulfilled",
        "backorder.cancelled",
        "backorder_allocation.created",
        "backorder_allocation.confirmed",
        "backorder_allocation.released",
        "backorder_allocation.expired",
        "warranty.created",
        "warranty.updated",
        "warranty.transferred",
        "warranty.voided",
        "warranty_claim.created",
        "warranty_claim.updated",
        "warranty_claim.approved",
        "warranty_claim.denied",
        "warranty_claim.completed",
        "warranty_claim.cancelled",
        "lot.created",
        "lot.updated",
        "lot.adjusted",
        "lot.consumed",
        "lot.transferred",
        "lot.split",
        "lot.merged",
        "lot.quarantined",
        "lot.quarantine_released",
        "lot.expired",
        "lot.deleted",
        "lot_reservation.created",
        "lot_reservation.confirmed",
        "lot_reservation.released",
        "lot_certificate.added",
        "lot_certificate.deleted",
        "serial.created",
        "serial.updated",
        "serial.moved",
        "serial.status_changed",
        "serial.activated",
        "serial.deleted",
        "serial_reservation.created",
        "serial_reservation.confirmed",
        "serial_reservation.released",
        "serial_reservation.expired",
    ] {
        assert!(
            types.contains(&expected),
            "expected outbox event '{expected}' to be recorded; got: {types:?}"
        );
    }

    // Verify PII / secret / free-text notes & staff identifiers are redacted
    let all_payloads: String =
        events.iter().map(|(_, _, p)| p.as_str()).collect::<Vec<_>>().join("\n");
    for secret in [
        "SECRET_BOM_DESCRIPTION",
        "SECRET_BOM_COMP_NOTE",
        "SECRET_EXTRA_COMP_NOTE",
        "SECRET_UPDATED_COMP_NOTE",
        "SECRET_BOM_UPDATED_DESC",
        "SECRET_WO_NOTE",
        "SECRET_WO_UPDATED_NOTE",
        "SECRET_TASK_NOTE",
        "SECRET_TASK_UPDATED_NOTE",
        "SECRET_BATCH_NOTE",
        "SECRET_BATCH_UPDATED_NOTE",
        "SECRET_DEFECT_DESC",
        "SECRET_INSPECTOR_ALICE",
        "SECRET_INSPECTOR_BOB",
        "SECRET_INSP_NOTE",
        "SECRET_INSP_UPDATED_NOTE",
        "SECRET_MEASURE_VAL",
        "SECRET_ITEM_RESULT_NOTE",
        "SECRET_INSP_COMPLETE_NOTE",
        "SECRET_NCR_DESCRIPTION",
        "SECRET_QA_ENGINEER",
        "SECRET_ROOT_CAUSE",
        "SECRET_CORRECTIVE_ACTION",
        "SECRET_PREVENTIVE_ACTION",
        "SECRET_QA_LEAD",
        "SECRET_HOLD_REASON",
        "SECRET_HOLD_PLACER",
        "SECRET_HOLD_RELEASER",
        "SECRET_HOLD_RELEASE_NOTE",
        "SECRET_BO_NOTE",
        "SECRET_BO_UPDATED_NOTE",
        "SECRET_BO_FULFILL_NOTE",
        "SECRET_BO_FULFILLER",
        "SECRET_WARRANTY_COVERAGE",
        "SECRET_WARRANTY_TERMS",
        "SECRET_WARRANTY_NOTE",
        "SECRET_WARRANTY_UPDATED_NOTE",
        "SECRET_CLAIM_ISSUE_DESC",
        "555-SECRET-CLAIM",
        "secret-claimant@example.com",
        "SECRET_CLAIM_ADDRESS_123",
        "SECRET_CLAIM_CUST_NOTE",
        "SECRET_CLAIM_INTERNAL_NOTE",
        "SECRET_DENY_ISSUE",
        "SECRET_DENIAL_REASON",
        "SECRET_BATCH_WRN_NOTE",
        "SECRET_LOT_ATTR",
        "SECRET_LOT_NOTE",
        "SECRET_LOT_UPDATED_NOTE",
        "SECRET_LOT_ADJUST_REASON",
        "SECRET_LOT_OPERATOR",
        "SECRET_LOT_CONSUMER",
        "SECRET_LOT_TRANSFER_REASON",
        "SECRET_LOT_MOVER",
        "SECRET_LOT_SPLIT_REASON",
        "SECRET_LOT_QUARANTINE_REASON",
        "SECRET_LOT_MERGE_REASON",
        "SECRET_CERT_URL",
        "SECRET_CERT_ISSUER",
        "SECRET_CERT_NOTE",
        "SECRET_SERIAL_NOTE",
        "SECRET_SERIAL_ATTR",
        "SECRET_SERIAL_UPDATED_NOTE",
        "SECRET_SERIAL_MOVER",
        "SECRET_SERIAL_MOVE_NOTE",
        "SECRET_SERIAL_RESERVER",
        "SECRET_TRANSFER_OWNER_NOTE",
        "SECRET_SER_QUAR_REASON",
        "SECRET_SER_SCRAP_REASON",
    ] {
        assert!(
            !all_payloads.contains(secret),
            "sensitive/free-text value '{secret}' leaked into kernel_outbox payload"
        );
    }
}

#[test]
fn manufacturing_and_traceability_mutations_roll_back_on_abort_and_silent_ignore_triggers() {
    let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("db");
    let prod = db
        .products()
        .create(CreateProduct {
            name: "Rollback Widget".into(),
            slug: None,
            description: None,
            product_type: None,
            attributes: None,
            seo: None,
            variants: Some(vec![CreateProductVariant {
                sku: "RB-001".into(),
                price: dec!(10.00),
                ..Default::default()
            }]),
        })
        .expect("prod");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "rb@example.com".into(),
            first_name: "Roll".into(),
            last_name: "Back".into(),
            ..Default::default()
        })
        .expect("customer");

    for mode in ["abort", "ignore"] {
        let before_events = list_outbox_events(&db).len();
        if mode == "abort" {
            install_abort_trigger(&db);
        } else {
            install_ignore_trigger(&db);
        }

        assert!(
            db.bom()
                .create(CreateBom {
                    product_id: prod.id,
                    name: format!("RB-BOM-{mode}"),
                    ..Default::default()
                })
                .is_err(),
            "{mode}: bom::create must fail when outbox fails"
        );
        assert!(
            db.work_orders()
                .create(CreateWorkOrder {
                    product_id: prod.id,
                    quantity_to_build: dec!(1),
                    ..Default::default()
                })
                .is_err(),
            "{mode}: work_orders::create must fail when outbox fails"
        );
        assert!(
            db.production_batches()
                .create(CreateProductionBatch {
                    name: format!("RB-BATCH-{mode}"),
                    vendor_id: None,
                    work_order_ids: vec![],
                    notes: None,
                    scheduled_start: None,
                    scheduled_end: None,
                })
                .is_err(),
            "{mode}: production_batches::create must fail when outbox fails"
        );
        assert!(
            db.quality()
                .create_defect_code(CreateDefectCode {
                    code: format!("RB-DEF-{mode}"),
                    name: "Defect".into(),
                    description: None,
                    category: "cat".into(),
                    severity: Severity::Minor,
                })
                .is_err(),
            "{mode}: quality::create_defect_code must fail when outbox fails"
        );
        assert!(
            db.backorder()
                .create_backorder(CreateBackorder {
                    order_id: Uuid::new_v4(),
                    order_line_id: None,
                    customer_id: customer.id.into_uuid(),
                    sku: "RB-001".into(),
                    quantity: dec!(2),
                    priority: None,
                    expected_date: None,
                    promised_date: None,
                    source_location_id: None,
                    notes: None,
                })
                .is_err(),
            "{mode}: backorder::create_backorder must fail when outbox fails"
        );
        assert!(
            db.warranties()
                .create(CreateWarranty {
                    customer_id: customer.id,
                    sku: Some("RB-001".into()),
                    ..Default::default()
                })
                .is_err(),
            "{mode}: warranties::create must fail when outbox fails"
        );
        assert!(
            db.lots()
                .create(CreateLot {
                    lot_number: Some(format!("RB-LOT-{mode}")),
                    sku: "RB-001".into(),
                    quantity: dec!(5),
                    ..Default::default()
                })
                .is_err(),
            "{mode}: lots::create must fail when outbox fails"
        );
        assert!(
            db.serials()
                .create(CreateSerialNumber {
                    serial: Some(format!("RB-SER-{mode}")),
                    sku: "RB-001".into(),
                    ..Default::default()
                })
                .is_err(),
            "{mode}: serials::create must fail when outbox fails"
        );

        assert_eq!(list_outbox_events(&db).len(), before_events, "{mode}: zero facts persisted");
        assert!(db.bom().list(Default::default()).expect("list bom").is_empty());
        assert!(db.work_orders().list(Default::default()).expect("list wo").is_empty());
        assert!(db.production_batches().list(Default::default()).expect("list pb").is_empty());
        assert!(db.quality().list_defect_codes(None).expect("list defect").is_empty());
        assert!(db.backorder().list_backorders(Default::default()).expect("list bo").is_empty());
        assert!(db.warranties().list(Default::default()).expect("list wrn").is_empty());
        assert!(db.lots().list(Default::default()).expect("list lot").is_empty());
        assert!(db.serials().list(Default::default()).expect("list ser").is_empty());

        drop_triggers(&db);
    }

    // Retrying cleanly after trigger removal succeeds and records outbox facts
    let lot = db
        .lots()
        .create(CreateLot {
            lot_number: Some("RB-LOT-OK".into()),
            sku: "RB-001".into(),
            quantity: dec!(5),
            ..Default::default()
        })
        .expect("retry lot");
    assert_eq!(lot.status, LotStatus::Active);
    let ser = db
        .serials()
        .create(CreateSerialNumber {
            serial: Some("RB-SER-OK".into()),
            sku: "RB-001".into(),
            ..Default::default()
        })
        .expect("retry serial");
    assert_eq!(ser.status, SerialStatus::Available);
}
