use rust_decimal_macros::dec;
use stateset_core::*;
use stateset_db::Database;
use uuid::Uuid;

pub(crate) fn approved_lines_are_immutable(db: &dyn Database) {
    let name = format!("PO-EDIT-{}", Uuid::new_v4());
    let supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier { name: name.clone(), ..Default::default() })
        .unwrap();
    let line = |cost| CreatePurchaseOrderItem {
        sku: name.clone(),
        name: name.clone(),
        quantity: dec!(2),
        unit_cost: cost,
        ..Default::default()
    };
    let po = db
        .purchase_orders()
        .create(CreatePurchaseOrder {
            supplier_id: supplier.id,
            items: vec![line(dec!(10))],
            ..Default::default()
        })
        .unwrap();
    let initial = po.items[0].id;
    let added = db.purchase_orders().add_item(po.id, line(dec!(5))).unwrap();
    db.purchase_orders().update_item(initial, line(dec!(12))).unwrap();
    assert_eq!(db.purchase_orders().get(po.id).unwrap().unwrap().total, dec!(34));
    db.purchase_orders().submit_for_approval(po.id).unwrap();
    db.purchase_orders().remove_item(added.id).unwrap();
    assert_eq!(db.purchase_orders().get(po.id).unwrap().unwrap().total, dec!(24));
    db.purchase_orders().approve(po.id, "approver").unwrap();
    for sent in [false, true] {
        if sent {
            db.purchase_orders().send(po.id).unwrap();
        }
        assert!(matches!(
            db.purchase_orders().add_item(po.id, line(dec!(50))),
            Err(CommerceError::Conflict(_))
        ));
        assert!(matches!(
            db.purchase_orders().update_item(initial, line(dec!(50))),
            Err(CommerceError::Conflict(_))
        ));
        assert!(matches!(
            db.purchase_orders().remove_item(initial),
            Err(CommerceError::Conflict(_))
        ));
        let po = db.purchase_orders().get(po.id).unwrap().unwrap();
        assert_eq!(po.total, dec!(24));
        assert_eq!(po.items.len(), 1);
        assert_eq!(po.items[0].unit_cost, dec!(12));
    }
}

pub(crate) fn receipt_serials_and_line_statuses(db: &dyn Database) {
    let sku = format!("RECEIPT-SERIAL-{}", Uuid::new_v4());
    let warehouse = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: sku.clone(),
            name: sku.clone(),
            ..Default::default()
        })
        .unwrap();
    let location = db
        .warehouse()
        .create_location(CreateLocation { warehouse_id: warehouse.id, ..Default::default() })
        .unwrap();
    let receipt = db
        .receiving()
        .create_receipt(CreateReceipt {
            warehouse_id: warehouse.id,
            items: vec![
                CreateReceiptItem {
                    sku: sku.clone(),
                    expected_quantity: dec!(3),
                    ..Default::default()
                },
                CreateReceiptItem {
                    sku: format!("{sku}-EMPTY"),
                    expected_quantity: dec!(2),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .unwrap();
    let items = db.receiving().get_receipt_items(receipt.id).unwrap();
    let line = |quantity, serials| ReceiveItemLine {
        receipt_item_id: items[0].id,
        quantity_received: quantity,
        quantity_rejected: None,
        rejection_reason: None,
        lot_number: None,
        serial_numbers: serials,
        expiration_date: None,
        notes: None,
    };
    let receive = |lines| {
        db.receiving().receive_items(ReceiveItems {
            receipt_id: receipt.id,
            items: lines,
            receiving_location_id: Some(location.id),
            received_by: Some("receiver".into()),
        })
    };
    let a = format!("{sku}-A");
    let b = format!("{sku}-B");
    assert!(receive(vec![line(dec!(2), Some(vec![a.clone()]))]).is_err());
    assert!(receive(vec![line(dec!(0.5), Some(vec![a.clone()]))]).is_err());
    assert!(receive(vec![line(dec!(2), Some(vec![a.clone(), a.clone()]))]).is_err());
    assert_eq!(db.receiving().get_receipt(receipt.id).unwrap().unwrap().received_quantity, dec!(0));
    receive(vec![line(dec!(1), Some(vec![a.clone()]))]).unwrap();
    // Missing serials and a duplicate on the second line roll back all quantities and registrations.
    assert!(receive(vec![line(dec!(1), None)]).is_err());
    assert!(
        receive(vec![line(dec!(1), Some(vec![b.clone()])), line(dec!(1), Some(vec![a.clone()]))])
            .is_err()
    );
    assert!(db.serials().get_by_serial(&b).unwrap().is_none());
    assert_eq!(db.receiving().get_receipt(receipt.id).unwrap().unwrap().received_quantity, dec!(1));
    receive(vec![line(dec!(1), Some(vec![b.clone()]))]).unwrap();
    let serial = db.serials().get_by_serial(&a).unwrap().unwrap();
    assert_eq!(serial.sku, sku);
    assert!(
        db.serials()
            .reserve(ReserveSerialNumber {
                serial_id: serial.id,
                reference_type: "order".into(),
                reference_id: Uuid::new_v4(),
                reserved_by: None,
                expires_in_seconds: None
            })
            .is_err()
    );
    db.receiving().complete_receiving(receipt.id).unwrap();
    let lines = db.receiving().get_receipt_items(receipt.id).unwrap();
    assert_eq!(lines[0].status, ReceiptItemStatus::PartiallyReceived);
    assert_eq!(lines[1].status, ReceiptItemStatus::Pending);
    assert_eq!(lines[0].serial_numbers.as_deref(), Some(format!("{a},{b}").as_str()));
    for _ in 0..2 {
        let put = db
            .receiving()
            .create_put_away(CreatePutAway {
                receipt_id: receipt.id,
                receipt_item_id: items[0].id,
                sku: sku.clone(),
                from_location_id: None,
                to_location_id: location.id,
                quantity: dec!(1),
                lot_id: None,
                assigned_to: None,
                notes: None,
            })
            .unwrap();
        db.receiving()
            .complete_put_away(CompletePutAway {
                put_away_id: put.id,
                actual_location_id: None,
                completed_by: None,
                notes: None,
            })
            .unwrap();
    }
    for serial in [&a, &b] {
        let registered = db.serials().get_by_serial(serial).unwrap().unwrap();
        assert_eq!(registered.current_location_id, Some(location.id));
        let reservation = db
            .serials()
            .reserve(ReserveSerialNumber {
                serial_id: registered.id,
                reference_type: "order".into(),
                reference_id: Uuid::new_v4(),
                reserved_by: None,
                expires_in_seconds: None,
            })
            .unwrap();
        db.serials().release_reservation(reservation.id).unwrap();
    }
    assert_eq!(db.inventory().get_stock(&sku).unwrap().unwrap().total_on_hand, dec!(2));
}

pub(crate) fn po_backorders_consume_received_stock(db: &dyn Database) {
    let sku = format!("PO-BACKORDER-{}", Uuid::new_v4());
    let supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier { name: sku.clone(), ..Default::default() })
        .unwrap();
    let warehouse = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: sku.clone(),
            name: sku.clone(),
            ..Default::default()
        })
        .unwrap();
    let location = db
        .warehouse()
        .create_location(CreateLocation { warehouse_id: warehouse.id, ..Default::default() })
        .unwrap();
    let po = db
        .purchase_orders()
        .create(CreatePurchaseOrder {
            supplier_id: supplier.id,
            items: vec![CreatePurchaseOrderItem {
                sku: sku.clone(),
                name: sku.clone(),
                quantity: dec!(5),
                unit_cost: dec!(10),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    let create = |quantity| {
        db.backorder()
            .create_backorder(CreateBackorder {
                order_id: Uuid::new_v4(),
                order_line_id: None,
                customer_id: Uuid::new_v4(),
                sku: sku.clone(),
                quantity,
                priority: None,
                expected_date: None,
                promised_date: None,
                source_location_id: Some(warehouse.id),
                notes: None,
            })
            .unwrap()
    };
    let first = create(dec!(3));
    let fulfill = |id, source, quantity| {
        db.backorder().fulfill_backorder(FulfillBackorder {
            backorder_id: id,
            quantity,
            source_type: FulfillmentSourceType::PurchaseOrder,
            source_id: source,
            notes: None,
            fulfilled_by: None,
        })
    };
    assert!(fulfill(first.id, None, dec!(3)).is_err());
    assert!(fulfill(first.id, Some(Uuid::new_v4()), dec!(3)).is_err());
    assert!(fulfill(first.id, Some(po.id.into()), dec!(3)).is_err());
    db.purchase_orders().submit_for_approval(po.id).unwrap();
    db.purchase_orders().approve(po.id, "approver").unwrap();
    db.purchase_orders().send(po.id).unwrap();
    db.purchase_orders()
        .receive(
            po.id,
            ReceivePurchaseOrderItems {
                items: vec![ReceivePurchaseOrderItem {
                    item_id: po.items[0].id,
                    quantity_received: dec!(5),
                    notes: None,
                }],
                warehouse_id: warehouse.id,
                receiving_location_id: location.id,
                notes: None,
            },
        )
        .unwrap();
    assert_eq!(db.inventory().get_stock(&sku).unwrap().unwrap().total_on_hand, dec!(5));
    // Existing backorder allocations are released and replaced by the selected receipt stock atomically.
    db.backorder()
        .allocate_backorder(AllocateBackorder {
            backorder_id: first.id,
            quantity: dec!(3),
            location_id: Some(warehouse.id),
            lot_id: None,
            expires_at: None,
        })
        .unwrap();
    fulfill(first.id, Some(po.id.into()), dec!(3)).unwrap();
    let stock = db.inventory().get_stock(&sku).unwrap().unwrap();
    assert_eq!((stock.total_on_hand, stock.total_allocated), (dec!(2), dec!(0)));
    let second = create(dec!(3));
    assert!(fulfill(second.id, Some(po.id.into()), dec!(3)).is_err());
    assert_eq!(db.inventory().get_stock(&sku).unwrap().unwrap().total_on_hand, dec!(2));
    assert_eq!(
        db.backorder().get_backorder(second.id).unwrap().unwrap().quantity_fulfilled,
        dec!(0)
    );
    fulfill(second.id, Some(po.id.into()), dec!(2)).unwrap();
    assert_eq!(db.inventory().get_stock(&sku).unwrap().unwrap().total_on_hand, dec!(0));
    db.warehouse()
        .adjust_inventory(AdjustLocationInventory {
            location_id: location.id,
            sku: sku.clone(),
            lot_id: None,
            quantity: dec!(5),
            reason: "unrelated stock".into(),
            reference_type: None,
            reference_id: None,
            performed_by: None,
        })
        .unwrap();
    // Replenishment at the same shelf cannot reuse a fully attributed PO receipt.
    assert!(fulfill(second.id, Some(po.id.into()), dec!(1)).is_err());
    assert_eq!(db.inventory().get_stock(&sku).unwrap().unwrap().total_on_hand, dec!(5));
}

pub(crate) fn wave5_po_locks_netted_rejections_partial_match_and_landed_cost(db: &dyn Database) {
    use chrono::{Datelike, NaiveDate, Utc};

    // 1. Setup GL with full ERP COA + auto-posting config (so GRNI & Inventory post automatically)
    let gl = db.general_ledger();
    for account in create_erp_chart_of_accounts() {
        if gl.get_account_by_number(&account.account_number).unwrap().is_none() {
            gl.create_account(account).unwrap();
        }
    }
    let acct = |num| gl.get_account_by_number(num).unwrap().unwrap().id;
    let year = Utc::now().year();
    let period = gl
        .create_period(CreateGlPeriod {
            period_name: format!("Wave5-{year}"),
            fiscal_year: year,
            period_number: 1,
            start_date: NaiveDate::from_ymd_opt(year, 1, 1).unwrap(),
            end_date: NaiveDate::from_ymd_opt(year, 12, 31).unwrap(),
        })
        .unwrap();
    gl.open_period(period.id).unwrap();
    let grni_id = acct("2050");
    let inv_id = acct("1200");
    gl.set_auto_posting_config(CreateAutoPostingConfig {
        config_name: "Wave5".into(),
        cash_account_id: acct("1010"),
        accounts_receivable_account_id: acct("1100"),
        inventory_account_id: inv_id,
        accounts_payable_account_id: acct("2010"),
        unearned_revenue_account_id: Some(acct("2300")),
        sales_revenue_account_id: acct("4010"),
        shipping_revenue_account_id: Some(acct("4020")),
        sales_tax_payable_account_id: Some(acct("2100")),
        goods_received_not_invoiced_account_id: Some(grni_id),
        inventory_adjustment_account_id: Some(acct("5200")),
        work_in_progress_account_id: Some(acct("1250")),
        cogs_account_id: acct("5010"),
        bad_debt_expense_account_id: Some(acct("5900")),
        fx_gain_loss_account_id: Some(acct("6900")),
        auto_post_depreciation: false,
        auto_post_revenue_recognition: false,
    })
    .unwrap();

    let tag = Uuid::new_v4().to_string();
    let sku = format!("LANDED-{tag}");
    let supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier { name: format!("Supplier-{tag}"), ..Default::default() })
        .unwrap();
    let warehouse = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: format!("WH-{tag}"),
            name: "Wave5 WH".into(),
            ..Default::default()
        })
        .unwrap();
    let location = db
        .warehouse()
        .create_location(CreateLocation { warehouse_id: warehouse.id, ..Default::default() })
        .unwrap();

    // 2. PO validation refuses negative shipping or zero quantity
    assert!(
        db.purchase_orders()
            .create(CreatePurchaseOrder {
                supplier_id: supplier.id,
                shipping_cost: Some(dec!(-5)),
                items: vec![CreatePurchaseOrderItem {
                    sku: sku.clone(),
                    name: "Widget".into(),
                    quantity: dec!(10),
                    unit_cost: dec!(10),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .is_err()
    );
    assert!(
        db.purchase_orders()
            .create(CreatePurchaseOrder {
                supplier_id: supplier.id,
                items: vec![CreatePurchaseOrderItem {
                    sku: sku.clone(),
                    name: "Widget".into(),
                    quantity: dec!(0),
                    unit_cost: dec!(10),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .is_err()
    );

    // 3. Create PO: 10 units @ $10 + $50 shipping ($150 total)
    let po = db
        .purchase_orders()
        .create(CreatePurchaseOrder {
            supplier_id: supplier.id,
            shipping_cost: Some(dec!(50)),
            items: vec![CreatePurchaseOrderItem {
                sku: sku.clone(),
                name: "Widget".into(),
                quantity: dec!(10),
                unit_cost: dec!(10),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    let po_line_id = po.items[0].id;
    db.purchase_orders().submit_for_approval(po.id).unwrap();
    db.purchase_orders().approve(po.id, "buyer-1").unwrap();
    db.purchase_orders().send(po.id).unwrap();

    // Commercial terms locked after approval, while operational notes remain editable.
    assert!(matches!(
        db.purchase_orders().update(
            po.id,
            UpdatePurchaseOrder { shipping_cost: Some(dec!(99)), ..Default::default() }
        ),
        Err(CommerceError::Conflict(_))
    ));
    db.purchase_orders()
        .update(
            po.id,
            UpdatePurchaseOrder { notes: Some("Carrier confirmed".into()), ..Default::default() },
        )
        .unwrap();

    // 4. Partial receipt #1: receive 6 with 2 rejected (accepted = 4).
    // Verify PO quantity_received only advances by 4 (not 6!), put-away caps at 4,
    // and receipt auto-pulled proportional PO freight ($20 of $50).
    let r1 = db
        .receiving()
        .create_receipt(CreateReceipt {
            receipt_type: ReceiptType::PurchaseOrder,
            reference_type: Some("purchase_order".into()),
            reference_id: Some(po.id.into()),
            supplier_id: Some(supplier.id),
            warehouse_id: warehouse.id,
            items: vec![CreateReceiptItem {
                sku: sku.clone(),
                po_line_id: Some(po_line_id),
                expected_quantity: dec!(6),
                unit_cost: Some(dec!(10)),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(r1.freight_cost, dec!(30)); // 6/10 of $50
    // Override freight on r1 to $20 (corresponding to 4 accepted units) before put-away
    let r1 = db
        .receiving()
        .update_receipt(r1.id, UpdateReceipt { freight_cost: Some(dec!(20)), ..Default::default() })
        .unwrap();
    assert_eq!(r1.freight_cost, dec!(20));
    let r1_item = db.receiving().get_receipt_items(r1.id).unwrap()[0].clone();
    assert_eq!(r1_item.allocated_landed_cost, dec!(20));

    // Rejecting more than received is rejected
    assert!(
        db.receiving()
            .receive_items(ReceiveItems {
                receipt_id: r1.id,
                receiving_location_id: Some(location.id),
                received_by: Some("dock".into()),
                items: vec![ReceiveItemLine {
                    receipt_item_id: r1_item.id,
                    quantity_received: dec!(6),
                    quantity_rejected: Some(dec!(7)),
                    rejection_reason: Some("Damaged".into()),
                    lot_number: None,
                    serial_numbers: None,
                    expiration_date: None,
                    notes: None,
                }],
            })
            .is_err()
    );

    db.receiving()
        .receive_items(ReceiveItems {
            receipt_id: r1.id,
            receiving_location_id: Some(location.id),
            received_by: Some("dock".into()),
            items: vec![ReceiveItemLine {
                receipt_item_id: r1_item.id,
                quantity_received: dec!(6),
                quantity_rejected: Some(dec!(2)),
                rejection_reason: Some("Damaged in transit".into()),
                lot_number: None,
                serial_numbers: None,
                expiration_date: None,
                notes: None,
            }],
        })
        .unwrap();
    db.receiving().complete_receiving(r1.id).unwrap();

    // PO must have received only 4 accepted units (still partially_received)!
    let po_mid = db.purchase_orders().get(po.id).unwrap().unwrap();
    assert_eq!(po_mid.status, PurchaseOrderStatus::PartiallyReceived);
    assert_eq!(po_mid.items[0].quantity_received, dec!(4));

    // Put-away cannot exceed 4 accepted units
    assert!(
        db.receiving()
            .create_put_away(CreatePutAway {
                receipt_id: r1.id,
                receipt_item_id: r1_item.id,
                sku: sku.clone(),
                from_location_id: None,
                to_location_id: location.id,
                quantity: dec!(5),
                lot_id: None,
                assigned_to: None,
                notes: None,
            })
            .is_err()
    );
    let pa1 = db
        .receiving()
        .create_put_away(CreatePutAway {
            receipt_id: r1.id,
            receipt_item_id: r1_item.id,
            sku: sku.clone(),
            from_location_id: None,
            to_location_id: location.id,
            quantity: dec!(4),
            lot_id: None,
            assigned_to: None,
            notes: None,
        })
        .unwrap();
    db.receiving()
        .complete_put_away(CompletePutAway {
            put_away_id: pa1.id,
            actual_location_id: None,
            completed_by: None,
            notes: None,
        })
        .unwrap();
    // Landed cost cannot be edited after put-away posted stock
    assert!(matches!(
        db.receiving().update_receipt(
            r1.id,
            UpdateReceipt { duty_cost: Some(dec!(10)), ..Default::default() }
        ),
        Err(CommerceError::Conflict(_))
    ));
    // Inventory received 4 * $10 + $20 freight = $60; GRNI credited $60
    assert_eq!(gl.get_account(inv_id).unwrap().unwrap().current_balance, dec!(60));
    assert_eq!(gl.get_account(grni_id).unwrap().unwrap().current_balance, dec!(60));

    // 5. Partial 3-way match bill #1: 4 units @ $10 + $20 freight = $60.
    // Approves cleanly WITHOUT override and clears GRNI to $0!
    let bill1 = db
        .accounts_payable()
        .create_bill(CreateBill {
            supplier_id: supplier.id,
            purchase_order_id: Some(po.id.into()),
            due_date: Utc::now(),
            items: vec![CreateBillItem {
                description: "Widget batch 1".into(),
                quantity: dec!(4),
                unit_price: dec!(10),
                po_line_id: Some(po_line_id),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    let approved_b1 = db.accounts_payable().approve_bill(bill1.id).unwrap();
    assert_eq!(approved_b1.status, BillStatus::Approved);
    assert!(approved_b1.match_override_reason.is_none());

    // 6. Replacement / remaining receipt #2 for the remaining 6 accepted units:
    // auto-pulls exact remaining PO freight ($50 - $20 = $30).
    let r2 = db.receiving().create_receipt_from_po(po.id.into(), warehouse.id).unwrap();
    assert_eq!(r2.freight_cost, dec!(30));
    let r2_item = db.receiving().get_receipt_items(r2.id).unwrap()[0].clone();
    assert_eq!(r2_item.expected_quantity, dec!(6));
    assert_eq!(r2_item.allocated_landed_cost, dec!(30));
    db.receiving()
        .receive_items(ReceiveItems {
            receipt_id: r2.id,
            receiving_location_id: Some(location.id),
            received_by: Some("dock".into()),
            items: vec![ReceiveItemLine {
                receipt_item_id: r2_item.id,
                quantity_received: dec!(6),
                quantity_rejected: None,
                rejection_reason: None,
                lot_number: None,
                serial_numbers: None,
                expiration_date: None,
                notes: None,
            }],
        })
        .unwrap();
    db.receiving().complete_receiving(r2.id).unwrap();
    let pa2 = db
        .receiving()
        .create_put_away(CreatePutAway {
            receipt_id: r2.id,
            receipt_item_id: r2_item.id,
            sku,
            from_location_id: None,
            to_location_id: location.id,
            quantity: dec!(6),
            lot_id: None,
            assigned_to: None,
            notes: None,
        })
        .unwrap();
    db.receiving()
        .complete_put_away(CompletePutAway {
            put_away_id: pa2.id,
            actual_location_id: None,
            completed_by: None,
            notes: None,
        })
        .unwrap();
    // Total inventory carrying cost = 10 * $10 + $50 freight = $150!
    assert_eq!(gl.get_account(inv_id).unwrap().unwrap().current_balance, dec!(150));

    // Partial bill #2 for remaining 6 units approves cleanly WITHOUT override!
    let bill2 = db
        .accounts_payable()
        .create_bill(CreateBill {
            supplier_id: supplier.id,
            purchase_order_id: Some(po.id.into()),
            due_date: Utc::now(),
            items: vec![CreateBillItem {
                description: "Widget batch 2".into(),
                quantity: dec!(6),
                unit_price: dec!(10),
                po_line_id: Some(po_line_id),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(db.accounts_payable().approve_bill(bill2.id).unwrap().status, BillStatus::Approved);

    // Freight bill (not PO-linked, clears remaining $50 GRNI accrued from freight)
    let freight_bill = db
        .accounts_payable()
        .create_bill(CreateBill {
            supplier_id: supplier.id,
            due_date: Utc::now(),
            items: vec![CreateBillItem {
                description: "Inbound freight".into(),
                quantity: dec!(1),
                unit_price: dec!(50),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    db.accounts_payable().approve_bill(freight_bill.id).unwrap();
    // GRNI residual is EXACTLY ZERO ($150 credited on put-aways - $40 - $60 - $50 debited on bills)!
    assert_eq!(gl.get_account(grni_id).unwrap().unwrap().current_balance, dec!(0));

    // Over-billing bill #3 (1 more unit on fully billed PO) MUST fail 3-way match
    let bill3 = db
        .accounts_payable()
        .create_bill(CreateBill {
            supplier_id: supplier.id,
            purchase_order_id: Some(po.id.into()),
            due_date: Utc::now(),
            items: vec![CreateBillItem {
                description: "Overbill".into(),
                quantity: dec!(1),
                unit_price: dec!(10),
                po_line_id: Some(po_line_id),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    assert!(db.accounts_payable().approve_bill(bill3.id).is_err());

    // Complete PO and verify header is fully immutable
    db.purchase_orders().complete(po.id).unwrap();
    assert!(matches!(
        db.purchase_orders().update(
            po.id,
            UpdatePurchaseOrder { notes: Some("After complete".into()), ..Default::default() }
        ),
        Err(CommerceError::Conflict(_))
    ));
}
