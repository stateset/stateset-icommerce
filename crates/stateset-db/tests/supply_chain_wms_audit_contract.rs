//! Behavioral mutation-evidence contracts for the Procure-to-Fulfill Supply
//! Chain & WMS repositories: warehouses, zones, locations, bins, cycle counts,
//! suppliers & purchase orders, inbound shipments, transfer orders, receiving
//! & put-away, and fulfillment waves/pick/pack/carton/ship tasks.
#![cfg(feature = "sqlite")]

use rust_decimal_macros::dec;
use stateset_core::{
    AddCarton, AddCartonItem, AdjustLocationInventory, BinRepository, BinType, CompletePick,
    CompletePutAway, CompleteShip, CreateCustomer, CreateCycleCount, CreateCycleCountLine,
    CreateInboundShipment, CreateInboundShipmentItem, CreateLocation, CreateOrder, CreateOrderItem,
    CreatePackTask, CreatePickTask, CreateProduct, CreateProductVariant, CreatePurchaseOrder,
    CreatePurchaseOrderItem, CreatePutAway, CreateReceipt, CreateReceiptItem, CreateShipTask,
    CreateSupplier, CreateTransferOrder, CreateTransferOrderItem, CreateWarehouse,
    CreateWarehouseBin, CreateWave, CreateZone, CustomerRepository, FulfillmentRepository,
    InboundShipmentRepository, LocationType, MoveInventory, OrderItemId, OrderRepository,
    PackageType, ProductId, ProductRepository, ProductStatus, PurchaseOrderRepository, ReceiptType,
    ReceiveItemLine, ReceiveItems, ReceivePurchaseOrderItem, ReceivePurchaseOrderItems,
    ReceivingRepository, RecordCycleCountLine, ShipmentId, TransferOrderRepository, UpdateLocation,
    UpdateProduct, UpdatePurchaseOrder, UpdateReceipt, UpdateSupplier, UpdateWarehouse,
    UpdateWarehouseBin, UpdateZone, WarehouseAddress, WarehouseId, WarehouseRepository,
    WarehouseType,
};
use stateset_db::{DatabaseConfig, SqliteDatabase};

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
fn supply_chain_and_wms_mutations_emit_facts_redact_pii_and_suppress_noops() {
    let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("db");

    // 1. Warehouse, Zones, Locations, Adjustments, Moves & Cycle Counts
    let wh_main = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: "WH-MAIN".into(),
            name: "Main Distribution Center".into(),
            warehouse_type: WarehouseType::Distribution,
            address: WarehouseAddress {
                street1: "SECRET_WH_STREET_999".into(),
                street2: Some("SECRET_SUITE_404".into()),
                city: "Austin".into(),
                state: "TX".into(),
                postal_code: "78701".into(),
                country: "US".into(),
                phone: Some("555-SECRET-WH".into()),
            },
            timezone: Some("America/Chicago".into()),
        })
        .expect("create main warehouse");
    db.warehouse()
        .update_warehouse(
            wh_main.id,
            UpdateWarehouse { name: Some("Main DC Updated".into()), ..Default::default() },
        )
        .expect("update warehouse");

    let wh_temp = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: "WH-TMP".into(),
            name: "Temp Warehouse".into(),
            warehouse_type: WarehouseType::Distribution,
            ..Default::default()
        })
        .expect("create temp warehouse");
    db.warehouse().delete_warehouse(wh_temp.id).expect("delete temp warehouse");

    let zone = db
        .warehouse()
        .create_zone(CreateZone {
            warehouse_id: wh_main.id,
            code: "Z-A".into(),
            name: "Zone Alpha".into(),
            description: Some("SECRET_ZONE_DESC".into()),
        })
        .expect("create zone");
    db.warehouse()
        .update_zone(
            zone.id,
            UpdateZone { name: Some("Zone Alpha 2".into()), ..Default::default() },
        )
        .expect("update zone");
    let zone_temp = db
        .warehouse()
        .create_zone(CreateZone {
            warehouse_id: wh_main.id,
            code: "Z-DEL".into(),
            name: "Zone Delete".into(),
            ..Default::default()
        })
        .expect("create temp zone");
    db.warehouse().delete_zone(zone_temp.id).expect("delete temp zone");

    let loc_pick = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh_main.id,
            code: Some("LOC-PICK-1".into()),
            location_type: LocationType::Pick,
            is_pickable: Some(true),
            is_receivable: Some(true),
            ..Default::default()
        })
        .expect("create pick location");
    let loc_bulk = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh_main.id,
            code: Some("LOC-BULK-1".into()),
            location_type: LocationType::Bulk,
            is_pickable: Some(true),
            is_receivable: Some(true),
            ..Default::default()
        })
        .expect("create bulk location");
    db.warehouse()
        .update_location(
            loc_bulk.id,
            UpdateLocation { is_active: Some(true), ..Default::default() },
        )
        .expect("update location");
    let loc_temp = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh_main.id,
            code: Some("LOC-DEL".into()),
            location_type: LocationType::Bulk,
            ..Default::default()
        })
        .expect("create temp location");
    db.warehouse().delete_location(loc_temp.id).expect("delete temp location");

    let wh_dst = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: "WH-DST".into(),
            name: "Destination DC".into(),
            warehouse_type: WarehouseType::Distribution,
            ..Default::default()
        })
        .expect("create dst warehouse");
    let loc_dst = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh_dst.id,
            code: Some("LOC-DST-1".into()),
            location_type: LocationType::Receiving,
            is_receivable: Some(true),
            ..Default::default()
        })
        .expect("create dst location");

    let product = db
        .products()
        .create(CreateProduct {
            name: "Supply Chain Widget".into(),
            slug: None,
            description: None,
            product_type: None,
            attributes: None,
            seo: None,
            variants: Some(vec![CreateProductVariant {
                sku: "SKU-SC-1".into(),
                price: dec!(25.00),
                ..Default::default()
            }]),
        })
        .expect("create product");
    db.products()
        .update(
            product.id,
            UpdateProduct { status: Some(ProductStatus::Active), ..Default::default() },
        )
        .expect("activate product");

    db.warehouse()
        .adjust_inventory(AdjustLocationInventory {
            location_id: loc_bulk.id,
            sku: "SKU-SC-1".into(),
            lot_id: None,
            quantity: dec!(40),
            reason: "SECRET_ADJUST_REASON".into(),
            reference_type: None,
            reference_id: None,
            performed_by: Some("SECRET_OPERATOR_ALICE".into()),
        })
        .expect("adjust inventory");
    db.warehouse()
        .move_inventory(MoveInventory {
            from_location_id: loc_bulk.id,
            to_location_id: loc_pick.id,
            sku: "SKU-SC-1".into(),
            lot_id: None,
            quantity: dec!(15),
            reason: Some("SECRET_MOVE_REASON".into()),
            performed_by: Some("SECRET_OPERATOR_BOB".into()),
        })
        .expect("move inventory");

    let cc = db
        .warehouse()
        .create_cycle_count(CreateCycleCount {
            warehouse_id: wh_main.id,
            location_id: Some(loc_pick.id),
            scheduled_date: None,
            counted_by: Some("SECRET_COUNTER_CAROL".into()),
            lines: vec![CreateCycleCountLine {
                sku: "SKU-SC-1".into(),
                lot_id: None,
                expected_quantity: dec!(15),
            }],
        })
        .expect("create cycle count");
    db.warehouse().start_cycle_count(cc.id).expect("start cycle count");
    db.warehouse()
        .record_cycle_counts(
            cc.id,
            vec![RecordCycleCountLine {
                sku: "SKU-SC-1".into(),
                lot_id: None,
                counted_quantity: dec!(15),
            }],
        )
        .expect("record cycle counts");
    db.warehouse().complete_cycle_count(cc.id).expect("complete cycle count");

    // 2. Warehouse Bins
    let bin = db
        .bins()
        .create_bin(CreateWarehouseBin {
            warehouse_id: wh_main.id,
            code: "BIN-A1".into(),
            zone: Some("A".into()),
            aisle: Some("01".into()),
            rack: Some("R1".into()),
            shelf: Some("S1".into()),
            position: Some("P1".into()),
            bin_type: BinType::Pick,
            capacity: Some(dec!(100)),
        })
        .expect("create bin");
    db.bins()
        .update_bin(
            bin.id,
            UpdateWarehouseBin { capacity: Some(Some(dec!(200))), ..Default::default() },
        )
        .expect("update bin");
    db.bins().delete_bin(bin.id).expect("delete bin");

    // 3. Suppliers & Purchase Orders
    let supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier {
            name: "Acme Parts Co".into(),
            contact_name: Some("SECRET_SUPPLIER_CONTACT".into()),
            email: Some("secret-supplier@example.com".into()),
            phone: Some("555-SECRET-SUP".into()),
            address: Some("SECRET_SUPPLIER_ADDR".into()),
            tax_id: Some("SECRET_TAX_ID_999".into()),
            notes: Some("SECRET_SUPPLIER_NOTE".into()),
            ..Default::default()
        })
        .expect("create supplier");
    db.purchase_orders()
        .update_supplier(
            supplier.id,
            UpdateSupplier {
                email: Some("updated-secret@example.com".into()),
                notes: Some("SECRET_SUPPLIER_UPDATED_NOTE".into()),
                ..Default::default()
            },
        )
        .expect("update supplier");

    let temp_supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier { name: "Temp Supplier".into(), ..Default::default() })
        .expect("create temp supplier");
    db.purchase_orders().delete_supplier(temp_supplier.id).expect("deactivate supplier");
    let count_after_deact = list_outbox_events(&db).len();
    db.purchase_orders().delete_supplier(temp_supplier.id).expect("repeat deactivate noop");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_deact,
        "repeat supplier deactivation must be a no-op with zero duplicate facts"
    );

    let po = db
        .purchase_orders()
        .create(CreatePurchaseOrder {
            supplier_id: supplier.id,
            ship_to_address: Some("SECRET_PO_SHIP_TO".into()),
            notes: Some("SECRET_PO_NOTE".into()),
            supplier_notes: Some("SECRET_PO_SUPPLIER_NOTE".into()),
            items: vec![CreatePurchaseOrderItem {
                product_id: Some(product.id),
                sku: "SKU-SC-1".into(),
                name: "Widget".into(),
                quantity: dec!(10),
                unit_cost: dec!(12.50),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("create PO");
    db.purchase_orders()
        .update(
            po.id,
            UpdatePurchaseOrder {
                notes: Some("SECRET_PO_UPDATED_NOTE".into()),
                ship_to_address: Some("SECRET_PO_ADDR_2".into()),
                ..Default::default()
            },
        )
        .expect("update PO");
    let extra_item = db
        .purchase_orders()
        .add_item(
            po.id,
            CreatePurchaseOrderItem {
                product_id: Some(product.id),
                sku: "SKU-SC-EXTRA".into(),
                name: "Extra Widget".into(),
                quantity: dec!(2),
                unit_cost: dec!(5.00),
                ..Default::default()
            },
        )
        .expect("add PO item");
    db.purchase_orders()
        .update_item(
            extra_item.id,
            CreatePurchaseOrderItem {
                product_id: Some(product.id),
                sku: "SKU-SC-EXTRA".into(),
                name: "Extra Widget".into(),
                quantity: dec!(3),
                unit_cost: dec!(5.00),
                ..Default::default()
            },
        )
        .expect("update PO item");
    db.purchase_orders().remove_item(extra_item.id).expect("remove PO item");
    db.purchase_orders().submit_for_approval(po.id).expect("submit PO");
    db.purchase_orders().approve(po.id, "SECRET_APPROVER_DAN").expect("approve PO");
    db.purchase_orders().send(po.id).expect("send PO");
    db.purchase_orders().acknowledge(po.id, Some("SUP-REF-1")).expect("ack PO");
    let po_with_items = db.purchase_orders().get(po.id).expect("get PO").expect("found");
    db.purchase_orders()
        .receive(
            po.id,
            ReceivePurchaseOrderItems {
                items: vec![ReceivePurchaseOrderItem {
                    item_id: po_with_items.items[0].id,
                    quantity_received: dec!(10),
                    notes: Some("SECRET_PO_RCV_NOTE".into()),
                }],
                notes: Some("SECRET_PO_RCV_HEADER_NOTE".into()),
                warehouse_id: wh_main.id,
                receiving_location_id: loc_bulk.id,
            },
        )
        .expect("receive PO");

    let draft_po = db
        .purchase_orders()
        .create(CreatePurchaseOrder {
            supplier_id: supplier.id,
            items: vec![],
            ..Default::default()
        })
        .expect("create draft PO");
    db.purchase_orders().delete(draft_po.id).expect("delete draft PO");

    let batch_pos = db
        .purchase_orders()
        .create_batch_atomic(vec![
            CreatePurchaseOrder { supplier_id: supplier.id, items: vec![], ..Default::default() },
            CreatePurchaseOrder { supplier_id: supplier.id, items: vec![], ..Default::default() },
        ])
        .expect("create PO batch");
    db.purchase_orders()
        .update_batch_atomic(vec![(
            batch_pos[0].id,
            UpdatePurchaseOrder {
                notes: Some("SECRET_BATCH_PO_NOTE".into()),
                ..Default::default()
            },
        )])
        .expect("update PO batch");
    db.purchase_orders()
        .delete_batch_atomic(batch_pos.iter().map(|p| p.id).collect())
        .expect("delete PO batch");

    // 4. Inbound Shipments
    let asn = db
        .inbound_shipments()
        .create(CreateInboundShipment {
            supplier_id: supplier.id,
            purchase_order_id: None,
            warehouse_id: None,
            carrier: Some("UPS".into()),
            tracking_number: Some("SECRET_ASN_TRACKING_12345".into()),
            expected_at: None,
            items: vec![CreateInboundShipmentItem {
                product_id: product.id,
                sku: "SKU-SC-1".into(),
                quantity_expected: dec!(6),
            }],
            notes: Some("SECRET_ASN_NOTE".into()),
        })
        .expect("create inbound shipment");
    db.inbound_shipments().mark_in_transit(asn.id).expect("asn in transit");
    db.inbound_shipments().mark_arrived(asn.id).expect("asn arrived");
    db.inbound_shipments().receive_line(asn.id, asn.items[0].id, dec!(6)).expect("asn receive");

    let asn_cancel = db
        .inbound_shipments()
        .create(CreateInboundShipment {
            supplier_id: supplier.id,
            purchase_order_id: None,
            warehouse_id: None,
            carrier: None,
            tracking_number: None,
            expected_at: None,
            items: vec![CreateInboundShipmentItem {
                product_id: product.id,
                sku: "SKU-SC-1".into(),
                quantity_expected: dec!(2),
            }],
            notes: None,
        })
        .expect("create cancel asn");
    db.inbound_shipments().cancel(asn_cancel.id).expect("cancel asn");

    // 5. Transfer Orders
    let transfer = db
        .transfer_orders()
        .create(CreateTransferOrder {
            source_location_id: loc_bulk.id,
            destination_location_id: loc_dst.id,
            source_warehouse_id: WarehouseId::new(),
            destination_warehouse_id: WarehouseId::new(),
            items: vec![CreateTransferOrderItem {
                product_id: product.id,
                sku: "SKU-SC-1".into(),
                lot_id: None,
                quantity: dec!(5),
            }],
            expected_at: None,
            notes: Some("SECRET_TRANSFER_NOTE".into()),
        })
        .expect("create transfer");
    let transfer = db.transfer_orders().ship(transfer.id).expect("ship transfer");
    db.transfer_orders()
        .receive_line(transfer.id, transfer.items[0].id, dec!(3))
        .expect("partial receive transfer");
    db.transfer_orders().complete_receiving(transfer.id).expect("complete transfer receiving");

    let transfer_cancel = db
        .transfer_orders()
        .create(CreateTransferOrder {
            source_location_id: loc_bulk.id,
            destination_location_id: loc_dst.id,
            source_warehouse_id: WarehouseId::new(),
            destination_warehouse_id: WarehouseId::new(),
            items: vec![CreateTransferOrderItem {
                product_id: product.id,
                sku: "SKU-SC-1".into(),
                lot_id: None,
                quantity: dec!(1),
            }],
            expected_at: None,
            notes: None,
        })
        .expect("create cancel transfer");
    db.transfer_orders().cancel(transfer_cancel.id).expect("cancel transfer");

    // 6. Receiving & Put-Away
    let receipt = db
        .receiving()
        .create_receipt(CreateReceipt {
            receipt_number: None,
            receipt_type: ReceiptType::PurchaseOrder,
            warehouse_id: wh_main.id,
            reference_type: None,
            reference_id: None,
            supplier_id: Some(supplier.id),
            carrier: Some("FedEx".into()),
            tracking_number: Some("SECRET_RCV_TRACKING_888".into()),
            expected_date: None,
            notes: Some("SECRET_RCV_NOTE".into()),
            created_by: Some("SECRET_RCV_CREATOR".into()),
            items: vec![CreateReceiptItem {
                sku: "SKU-SC-1".into(),
                description: Some("Widget".into()),
                expected_quantity: dec!(4),
                unit_cost: Some(dec!(12.50)),
                po_line_id: None,
                lot_number: None,
                expiration_date: None,
                notes: Some("SECRET_RCV_LINE_NOTE".into()),
            }],
        })
        .expect("create receipt");
    db.receiving()
        .update_receipt(
            receipt.id,
            UpdateReceipt {
                tracking_number: Some("SECRET_RCV_TRACKING_999".into()),
                notes: Some("SECRET_RCV_UPDATED_NOTE".into()),
                ..Default::default()
            },
        )
        .expect("update receipt");
    db.receiving().start_receiving(receipt.id).expect("start receiving");
    let rcv_items = db.receiving().get_receipt_items(receipt.id).expect("get receipt items");
    db.receiving()
        .receive_items(ReceiveItems {
            receipt_id: receipt.id,
            items: vec![ReceiveItemLine {
                receipt_item_id: rcv_items[0].id,
                quantity_received: dec!(4),
                quantity_rejected: None,
                rejection_reason: None,
                lot_number: None,
                serial_numbers: None,
                expiration_date: None,
                notes: Some("SECRET_RCV_ITEM_NOTE".into()),
            }],
            received_by: Some("SECRET_RECEIVER_EVE".into()),
            receiving_location_id: Some(loc_bulk.id),
        })
        .expect("receive items");
    db.receiving().complete_receiving(receipt.id).expect("complete receiving");

    let pa = db
        .receiving()
        .create_put_away(CreatePutAway {
            receipt_id: receipt.id,
            receipt_item_id: rcv_items[0].id,
            sku: "SKU-SC-1".into(),
            from_location_id: None,
            to_location_id: loc_bulk.id,
            quantity: dec!(2),
            lot_id: None,
            assigned_to: Some("SECRET_PUTAWAY_ASSIGNEE".into()),
            notes: Some("SECRET_PUTAWAY_NOTE".into()),
        })
        .expect("create put-away");
    db.receiving().assign_put_away(pa.id, "SECRET_PUTAWAY_WORKER").expect("assign put-away");
    db.receiving().start_put_away(pa.id).expect("start put-away");
    db.receiving()
        .complete_put_away(CompletePutAway {
            put_away_id: pa.id,
            actual_location_id: None,
            notes: Some("SECRET_PUTAWAY_DONE_NOTE".into()),
            completed_by: Some("SECRET_PUTAWAY_COMPLETER".into()),
        })
        .expect("complete put-away");

    let pa_cancel = db
        .receiving()
        .create_put_away(CreatePutAway {
            receipt_id: receipt.id,
            receipt_item_id: rcv_items[0].id,
            sku: "SKU-SC-1".into(),
            from_location_id: None,
            to_location_id: loc_bulk.id,
            quantity: dec!(1),
            lot_id: None,
            assigned_to: None,
            notes: None,
        })
        .expect("create cancel put-away");
    db.receiving().cancel_put_away(pa_cancel.id).expect("cancel put-away");

    let rcv_delete = db
        .receiving()
        .create_receipt(CreateReceipt {
            receipt_number: None,
            warehouse_id: wh_main.id,
            receipt_type: ReceiptType::Adjustment,
            reference_type: None,
            reference_id: None,
            supplier_id: None,
            carrier: None,
            tracking_number: None,
            expected_date: None,
            notes: None,
            created_by: None,
            items: vec![],
        })
        .expect("create delete receipt");
    db.receiving().delete_receipt(rcv_delete.id).expect("delete receipt");

    let rcv_cancel = db
        .receiving()
        .create_receipt(CreateReceipt {
            receipt_number: None,
            warehouse_id: wh_main.id,
            receipt_type: ReceiptType::Adjustment,
            reference_type: None,
            reference_id: None,
            supplier_id: None,
            carrier: None,
            tracking_number: None,
            expected_date: None,
            notes: None,
            created_by: None,
            items: vec![],
        })
        .expect("create cancel receipt");
    db.receiving().cancel_receipt(rcv_cancel.id).expect("cancel receipt");

    // 7. Fulfillment: Waves, Picks, Packs, Cartons & Ship Tasks
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "fulfill-buyer@example.com".into(),
            first_name: "Fulfill".into(),
            last_name: "Buyer".into(),
            ..Default::default()
        })
        .expect("create customer");
    let order = db
        .orders()
        .create(CreateOrder {
            customer_id: customer.id,
            items: vec![CreateOrderItem {
                product_id: product.id,
                sku: "SKU-SC-1".into(),
                name: "Widget".into(),
                quantity: 2,
                unit_price: dec!(25.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("create order");

    let wave = db
        .fulfillment()
        .create_wave(CreateWave {
            warehouse_id: wh_main.id,
            order_ids: vec![order.id],
            priority: Some(1),
            notes: Some("SECRET_WAVE_NOTE".into()),
            created_by: Some("SECRET_WAVE_CREATOR".into()),
        })
        .expect("create wave");
    db.fulfillment().release_wave(wave.id).expect("release wave");

    let pick = db
        .fulfillment()
        .create_pick(CreatePickTask {
            wave_id: Some(wave.id),
            order_id: order.id,
            order_item_id: order.items[0].id,
            warehouse_id: wh_main.id,
            sku: "SKU-SC-1".into(),
            product_name: Some("Widget".into()),
            source_location_id: loc_pick.id,
            quantity_requested: dec!(2),
            lot_id: None,
            serial_number: None,
            priority: Some(1),
            notes: Some("SECRET_PICK_NOTE".into()),
        })
        .expect("create pick");
    db.fulfillment().assign_pick(pick.id, "SECRET_PICKER_FRANK").expect("assign pick");
    db.fulfillment().start_pick(pick.id).expect("start pick");
    db.fulfillment()
        .complete_pick(CompletePick {
            pick_id: pick.id,
            quantity_picked: dec!(2),
            quantity_short: None,
            short_reason: None,
            lot_id: None,
            serial_number: None,
            completed_by: Some("SECRET_PICKER_FRANK".into()),
        })
        .expect("complete pick");
    let count_after_pick = list_outbox_events(&db).len();
    db.fulfillment()
        .complete_pick(CompletePick {
            pick_id: pick.id,
            quantity_picked: dec!(2),
            quantity_short: None,
            short_reason: None,
            lot_id: None,
            serial_number: None,
            completed_by: Some("SECRET_PICKER_FRANK".into()),
        })
        .expect("idempotent complete pick");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_pick,
        "idempotent re-completion of a pick task must not emit a duplicate fact"
    );

    let pick_short = db
        .fulfillment()
        .create_pick(CreatePickTask {
            wave_id: Some(wave.id),
            order_id: order.id,
            order_item_id: OrderItemId::new(),
            warehouse_id: wh_main.id,
            sku: "SKU-SC-1".into(),
            product_name: None,
            source_location_id: loc_pick.id,
            quantity_requested: dec!(2),
            lot_id: None,
            serial_number: None,
            priority: None,
            notes: None,
        })
        .expect("create short pick");
    db.fulfillment()
        .report_short(pick_short.id, dec!(2), "SECRET_SHORT_REASON")
        .expect("report short");

    let pick_cancel = db
        .fulfillment()
        .create_pick(CreatePickTask {
            wave_id: Some(wave.id),
            order_id: order.id,
            order_item_id: OrderItemId::new(),
            warehouse_id: wh_main.id,
            sku: "SKU-SC-1".into(),
            product_name: None,
            source_location_id: loc_pick.id,
            quantity_requested: dec!(1),
            lot_id: None,
            serial_number: None,
            priority: None,
            notes: None,
        })
        .expect("create cancel pick");
    db.fulfillment().cancel_pick(pick_cancel.id).expect("cancel pick");
    db.fulfillment().complete_wave(wave.id).expect("complete wave");

    let wave_cancel = db
        .fulfillment()
        .create_wave(CreateWave {
            warehouse_id: wh_main.id,
            order_ids: vec![order.id],
            priority: None,
            notes: None,
            created_by: None,
        })
        .expect("create cancel wave");
    db.fulfillment().cancel_wave(wave_cancel.id).expect("cancel wave");

    let pack = db
        .fulfillment()
        .create_pack(CreatePackTask { order_id: order.id, notes: Some("SECRET_PACK_NOTE".into()) })
        .expect("create pack");
    db.fulfillment().assign_pack(pack.id, "SECRET_PACKER_GRACE").expect("assign pack");
    db.fulfillment().start_pack(pack.id).expect("start pack");
    let carton = db
        .fulfillment()
        .add_carton(AddCarton {
            pack_task_id: pack.id,
            package_type: PackageType::Box,
            weight_kg: Some(dec!(1.5)),
            length_cm: Some(dec!(20)),
            width_cm: Some(dec!(15)),
            height_cm: Some(dec!(10)),
        })
        .expect("add carton");
    db.fulfillment()
        .add_carton_item(AddCartonItem {
            carton_id: carton.id,
            sku: "SKU-SC-1".into(),
            quantity: dec!(2),
            lot_id: None,
            serial_number: None,
        })
        .expect("add carton item");
    db.fulfillment().mark_label_printed(carton.id).expect("mark carton label printed");
    db.fulfillment().complete_pack(pack.id).expect("complete pack");

    let pack_cancel = db
        .fulfillment()
        .create_pack(CreatePackTask { order_id: order.id, notes: None })
        .expect("create cancel pack");
    db.fulfillment().cancel_pack(pack_cancel.id).expect("cancel pack");

    let ship = db
        .fulfillment()
        .create_ship(CreateShipTask {
            order_id: order.id,
            shipment_id: ShipmentId::new(),
            pack_task_id: pack.id,
            carrier: Some("UPS".into()),
            service_level: Some("Ground".into()),
            notes: Some("SECRET_SHIP_NOTE".into()),
        })
        .expect("create ship");
    db.fulfillment().assign_ship(ship.id, "SECRET_SHIPPER_HANK").expect("assign ship");
    db.fulfillment()
        .print_label(ship.id, "https://secret-labels.internal/token=SECRET_LABEL_URL")
        .expect("print label");
    db.fulfillment()
        .complete_ship(CompleteShip {
            ship_task_id: ship.id,
            tracking_number: "SECRET_SHIP_TRACKING_777".into(),
            shipping_cost: Some(dec!(8.95)),
            shipped_by: Some("SECRET_SHIPPER_HANK".into()),
        })
        .expect("complete ship");

    let ship_cancel = db
        .fulfillment()
        .create_ship(CreateShipTask {
            order_id: order.id,
            shipment_id: ShipmentId::new(),
            pack_task_id: pack.id,
            carrier: Some("USPS".into()),
            service_level: None,
            notes: None,
        })
        .expect("create cancel ship");
    db.fulfillment().cancel_ship(ship_cancel.id).expect("cancel ship");

    // Verify every expected event type was emitted
    let events = list_outbox_events(&db);
    let event_types: Vec<&str> = events.iter().map(|(t, _, _)| t.as_str()).collect();
    let expected = [
        "warehouse.created",
        "warehouse.updated",
        "warehouse.deleted",
        "warehouse_zone.created",
        "warehouse_zone.updated",
        "warehouse_zone.deleted",
        "warehouse_location.created",
        "warehouse_location.updated",
        "warehouse_location.deleted",
        "warehouse_inventory.adjusted",
        "warehouse_inventory.moved",
        "cycle_count.created",
        "cycle_count.status_changed",
        "cycle_count.counts_recorded",
        "cycle_count.completed",
        "warehouse_bin.created",
        "warehouse_bin.updated",
        "warehouse_bin.deleted",
        "supplier.created",
        "supplier.updated",
        "supplier.deactivated",
        "purchase_order.created",
        "purchase_order.updated",
        "purchase_order.deleted",
        "purchase_order.status_changed",
        "purchase_order.received",
        "purchase_order.item_added",
        "purchase_order.item_updated",
        "purchase_order.item_removed",
        "inbound_shipment.created",
        "inbound_shipment.status_changed",
        "inbound_shipment.line_received",
        "inbound_shipment.cancelled",
        "transfer_order.created",
        "transfer_order.shipped",
        "transfer_order.line_received",
        "transfer_order.receiving_completed",
        "transfer_order.cancelled",
        "receipt.created",
        "receipt.updated",
        "receipt.deleted",
        "receipt.started",
        "receipt.items_received",
        "receipt.completed",
        "receipt.cancelled",
        "put_away.created",
        "put_away.assigned",
        "put_away.started",
        "put_away.completed",
        "put_away.cancelled",
        "wave.created",
        "wave.released",
        "wave.completed",
        "wave.cancelled",
        "pick_task.created",
        "pick_task.assigned",
        "pick_task.started",
        "pick_task.completed",
        "pick_task.short_reported",
        "pick_task.cancelled",
        "pack_task.created",
        "pack_task.assigned",
        "pack_task.started",
        "pack_task.completed",
        "pack_task.cancelled",
        "carton.added",
        "carton.item_added",
        "carton.label_printed",
        "ship_task.created",
        "ship_task.assigned",
        "ship_task.label_printed",
        "ship_task.completed",
        "ship_task.cancelled",
    ];
    for required in expected {
        assert!(
            event_types.contains(&required),
            "expected outbox fact `{required}` was not emitted; got: {event_types:?}"
        );
    }

    // Verify PII, notes, tracking numbers, label URLs, serial numbers, and staff IDs are never leaked
    let all_payloads: String =
        events.iter().map(|(_, _, p)| p.as_str()).collect::<Vec<_>>().join("\n");
    for secret in [
        "SECRET_WH_STREET_999",
        "SECRET_SUITE_404",
        "555-SECRET-WH",
        "SECRET_ZONE_DESC",
        "SECRET_ADJUST_REASON",
        "SECRET_OPERATOR_ALICE",
        "SECRET_MOVE_REASON",
        "SECRET_OPERATOR_BOB",
        "SECRET_COUNTER_CAROL",
        "SECRET_CC_NOTE",
        "SECRET_SUPPLIER_CONTACT",
        "secret-supplier@example.com",
        "updated-secret@example.com",
        "555-SECRET-SUP",
        "SECRET_SUPPLIER_ADDR",
        "SECRET_TAX_ID_999",
        "SECRET_SUPPLIER_NOTE",
        "SECRET_SUPPLIER_UPDATED_NOTE",
        "SECRET_PO_SHIP_TO",
        "SECRET_PO_NOTE",
        "SECRET_PO_SUPPLIER_NOTE",
        "SECRET_PO_UPDATED_NOTE",
        "SECRET_PO_ADDR_2",
        "SECRET_APPROVER_DAN",
        "SECRET_PO_RCV_NOTE",
        "SECRET_PO_RCV_HEADER_NOTE",
        "SECRET_BATCH_PO_NOTE",
        "SECRET_ASN_TRACKING_12345",
        "SECRET_ASN_NOTE",
        "SECRET_TRANSFER_NOTE",
        "SECRET_RCV_TRACKING_888",
        "SECRET_RCV_TRACKING_999",
        "SECRET_RCV_NOTE",
        "SECRET_RCV_LINE_NOTE",
        "SECRET_RCV_UPDATED_NOTE",
        "SECRET_RCV_ITEM_NOTE",
        "SECRET_RECEIVER_EVE",
        "SECRET_PUTAWAY_ASSIGNEE",
        "SECRET_PUTAWAY_NOTE",
        "SECRET_PUTAWAY_WORKER",
        "SECRET_PUTAWAY_DONE_NOTE",
        "SECRET_PUTAWAY_COMPLETER",
        "SECRET_WAVE_NOTE",
        "SECRET_WAVE_CREATOR",
        "SECRET_PICK_SERIAL_1",
        "SECRET_PICK_NOTE",
        "SECRET_PICKER_FRANK",
        "SECRET_SHORT_REASON",
        "SECRET_PACK_NOTE",
        "SECRET_PACKER_GRACE",
        "SECRET_CARTON_SERIAL_99",
        "SECRET_SHIP_NOTE",
        "SECRET_SHIPPER_HANK",
        "SECRET_LABEL_URL",
        "SECRET_SHIP_TRACKING_777",
    ] {
        assert!(
            !all_payloads.contains(secret),
            "sensitive field `{secret}` leaked into supply-chain/WMS outbox payload"
        );
    }
}

#[test]
fn supply_chain_and_wms_writes_roll_back_on_outbox_abort_and_silent_ignore() {
    let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("db");

    let wh = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: "WH-RB".into(),
            name: "Rollback WH".into(),
            warehouse_type: WarehouseType::Distribution,
            ..Default::default()
        })
        .expect("seed warehouse");
    let loc1 = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh.id,
            code: Some("RB-L1".into()),
            location_type: LocationType::Pick,
            is_pickable: Some(true),
            is_receivable: Some(true),
            ..Default::default()
        })
        .expect("seed loc1");
    let loc2 = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh.id,
            code: Some("RB-L2".into()),
            location_type: LocationType::Bulk,
            is_receivable: Some(true),
            ..Default::default()
        })
        .expect("seed loc2");
    let supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier { name: "Rollback Supplier".into(), ..Default::default() })
        .expect("seed supplier");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "rb@example.com".into(),
            first_name: "Roll".into(),
            last_name: "Back".into(),
            ..Default::default()
        })
        .expect("seed customer");
    let order = db
        .orders()
        .create(CreateOrder {
            customer_id: customer.id,
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: "SKU-RB".into(),
                name: "RB Item".into(),
                quantity: 1,
                unit_price: dec!(10.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("seed order");
    let pack = db
        .fulfillment()
        .create_pack(CreatePackTask { order_id: order.id, notes: None })
        .expect("seed pack");

    for mode in ["abort", "ignore"] {
        drop_triggers(&db);
        if mode == "abort" {
            install_abort_trigger(&db);
        } else {
            install_ignore_trigger(&db);
        }

        let before_events = list_outbox_events(&db).len();

        // Warehouse
        let wh_code = format!("WH-FAIL-{mode}");
        assert!(
            db.warehouse()
                .create_warehouse(CreateWarehouse {
                    code: wh_code.clone(),
                    name: "Should Roll Back".into(),
                    warehouse_type: WarehouseType::Distribution,
                    ..Default::default()
                })
                .is_err(),
            "{mode}: warehouse create must fail"
        );
        assert!(db.warehouse().get_warehouse_by_code(&wh_code).expect("query").is_none());

        // Bin
        let bin_code = format!("BIN-FAIL-{mode}");
        assert!(
            db.bins()
                .create_bin(CreateWarehouseBin {
                    warehouse_id: wh.id,
                    code: bin_code.clone(),
                    zone: None,
                    aisle: None,
                    rack: None,
                    shelf: None,
                    position: None,
                    bin_type: BinType::Pick,
                    capacity: None,
                })
                .is_err(),
            "{mode}: bin create must fail"
        );
        assert!(db.bins().get_bin_by_code(wh.id, &bin_code).expect("query").is_none());

        // Supplier & PO
        assert!(
            db.purchase_orders()
                .create(CreatePurchaseOrder {
                    supplier_id: supplier.id,
                    items: vec![],
                    ..Default::default()
                })
                .is_err(),
            "{mode}: PO create must fail"
        );
        assert!(
            db.purchase_orders().list(Default::default()).expect("list POs").is_empty(),
            "{mode}: PO row must roll back"
        );

        // Inbound shipment
        assert!(
            db.inbound_shipments()
                .create(CreateInboundShipment {
                    supplier_id: supplier.id,
                    purchase_order_id: None,
                    warehouse_id: None,
                    carrier: None,
                    tracking_number: None,
                    expected_at: None,
                    items: vec![CreateInboundShipmentItem {
                        product_id: ProductId::new(),
                        sku: "SKU-RB".into(),
                        quantity_expected: dec!(1),
                    }],
                    notes: None,
                })
                .is_err(),
            "{mode}: inbound shipment create must fail"
        );
        assert!(
            db.inbound_shipments().list(Default::default()).expect("list ASNs").is_empty(),
            "{mode}: inbound shipment row must roll back"
        );

        // Transfer order
        assert!(
            db.transfer_orders()
                .create(CreateTransferOrder {
                    source_location_id: loc1.id,
                    destination_location_id: loc2.id,
                    source_warehouse_id: WarehouseId::new(),
                    destination_warehouse_id: WarehouseId::new(),
                    items: vec![CreateTransferOrderItem {
                        product_id: ProductId::new(),
                        sku: "SKU-RB".into(),
                        lot_id: None,
                        quantity: dec!(1),
                    }],
                    expected_at: None,
                    notes: None,
                })
                .is_err(),
            "{mode}: transfer order create must fail"
        );
        assert!(
            db.transfer_orders().list(Default::default()).expect("list transfers").is_empty(),
            "{mode}: transfer order row must roll back"
        );

        // Receipt
        assert!(
            db.receiving()
                .create_receipt(CreateReceipt {
                    receipt_number: None,
                    warehouse_id: wh.id,
                    receipt_type: ReceiptType::Adjustment,
                    reference_type: None,
                    reference_id: None,
                    supplier_id: None,
                    carrier: None,
                    tracking_number: None,
                    expected_date: None,
                    notes: None,
                    created_by: None,
                    items: vec![],
                })
                .is_err(),
            "{mode}: receipt create must fail"
        );
        assert!(
            db.receiving().list_receipts(Default::default()).expect("list receipts").is_empty(),
            "{mode}: receipt row must roll back"
        );

        // Fulfillment wave, pack & ship
        assert!(
            db.fulfillment()
                .create_wave(CreateWave {
                    warehouse_id: wh.id,
                    order_ids: vec![order.id],
                    priority: None,
                    notes: None,
                    created_by: None,
                })
                .is_err(),
            "{mode}: wave create must fail"
        );
        assert!(
            db.fulfillment().list_waves(Default::default()).expect("list waves").is_empty(),
            "{mode}: wave row must roll back"
        );

        assert!(
            db.fulfillment()
                .create_ship(CreateShipTask {
                    order_id: order.id,
                    shipment_id: ShipmentId::new(),
                    pack_task_id: pack.id,
                    carrier: Some("UPS".into()),
                    service_level: None,
                    notes: None,
                })
                .is_err(),
            "{mode}: ship task create must fail"
        );
        assert!(
            db.fulfillment().list_ships(Default::default()).expect("list ships").is_empty(),
            "{mode}: ship task row must roll back"
        );

        assert_eq!(
            list_outbox_events(&db).len(),
            before_events,
            "{mode}: failed writes must not leave stray outbox facts"
        );
    }

    // Drop triggers and verify clean retry commits business row + exactly 1 fact
    drop_triggers(&db);
    let before_retry = list_outbox_events(&db).len();
    let retried_wave = db
        .fulfillment()
        .create_wave(CreateWave {
            warehouse_id: wh.id,
            order_ids: vec![order.id],
            priority: None,
            notes: None,
            created_by: None,
        })
        .expect("retry wave create succeeds");
    assert_eq!(
        db.fulfillment().get_wave(retried_wave.id).expect("get").expect("exists").id,
        retried_wave.id
    );
    let after_retry = list_outbox_events(&db);
    assert_eq!(after_retry.len(), before_retry + 1);
    assert_eq!(after_retry.last().expect("fact").0, "wave.created");
}
