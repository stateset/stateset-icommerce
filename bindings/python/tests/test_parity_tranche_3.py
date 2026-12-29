"""Finance Suite, Procurement, BOM & Ops Parity Tranche 3 tests (+101 Python engine methods)."""

import os
import tempfile

from stateset_embedded import (
    Commerce,
    CreateBillInput,
    CreateBillItemInput,
    CreateInvoiceItemInput,
    CreateOrderItemInput,
    CreateProductVariantInput,
    CreatePurchaseOrderItemInput,
    CreateReceiptInput,
    PaymentAllocationInput,
    ReceivePurchaseOrderItemInput,
)


def test_tranche_3_accounts_payable_and_receivable() -> None:
    commerce = Commerce(":memory:")

    # AP (+14)
    supplier = commerce.purchase_orders.create_supplier(
        name="Acme AP Supplier",
        email="ap-py@acme.test",
    )
    bill1 = commerce.accounts_payable.create_bill(
        supplier_id=supplier.id,
        due_date="2026-12-31T00:00:00Z",
    )
    upd = commerce.accounts_payable.update_bill(
        bill1.id,
        payment_terms="Net 45",
        reference_number="INV-PY-1",
        memo="Updated terms",
    )
    assert upd.id == bill1.id

    item1 = commerce.accounts_payable.add_bill_item(
        bill1.id,
        CreateBillItemInput(description="Raw Steel", quantity="2", unit_price="100.00"),
    )
    assert item1.amount_exact == "200.00"
    item2 = commerce.accounts_payable.add_bill_item(
        bill1.id,
        CreateBillItemInput(description="Freight", quantity="1", unit_price="25.00"),
    )
    commerce.accounts_payable.remove_bill_item(item2.id)

    batch = commerce.accounts_payable.create_bills_batch(
        [
            CreateBillInput(
                supplier_id=supplier.id,
                due_date="2026-12-31T00:00:00Z",
                items=[CreateBillItemInput(description="Batch 1", quantity="1", unit_price="50.00")],
            ),
            CreateBillInput(
                supplier_id=supplier.id,
                due_date="2026-12-31T00:00:00Z",
                items=[CreateBillItemInput(description="Batch 2", quantity="1", unit_price="75.00")],
            ),
        ]
    )
    assert batch.success_count == 2
    fetched = commerce.accounts_payable.get_bills_batch([b.id for b in batch.succeeded])
    assert len(fetched) == 2

    deletable = batch.succeeded[1]
    commerce.accounts_payable.delete_bill(deletable.id)
    assert commerce.accounts_payable.get_bill(deletable.id) is None

    bill2 = batch.succeeded[0]
    commerce.accounts_payable.approve_bill(bill2.id)
    ap_pay = commerce.accounts_payable.create_payment(
        supplier_id=supplier.id,
        amount=50.0,
        allocations=[PaymentAllocationInput(bill_id=bill2.id, amount=50.0)],
        payment_method="ach",
    )
    by_num = commerce.accounts_payable.get_payment_by_number(ap_pay.payment_number)
    assert by_num is not None and by_num.id == ap_pay.id
    assert len(commerce.accounts_payable.list_payments(supplier_id=supplier.id)) >= 1
    assert commerce.accounts_payable.count_payments(supplier_id=supplier.id) >= 1

    cleared = commerce.accounts_payable.clear_payment(ap_pay.id)
    assert cleared.status.lower() == "cleared"
    assert len(commerce.accounts_payable.get_payment_allocations(ap_pay.id)) == 1
    assert len(commerce.accounts_payable.get_payments_for_bill(bill2.id)) == 1

    commerce.accounts_payable.approve_bill(bill1.id)
    run = commerce.accounts_payable.create_payment_run(
        payment_date="2026-12-15T00:00:00Z",
        payment_method="ach",
        bill_ids=[bill1.id],
        created_by="treasury@py",
    )
    run_bills = commerce.accounts_payable.get_payment_run_bills(run.id)
    assert len(run_bills) == 1 and run_bills[0].id == bill1.id

    supp_summary = commerce.accounts_payable.get_supplier_summary(supplier.id)
    assert supp_summary is not None and supp_summary.supplier_id == supplier.id

    # AR (+13)
    customer = commerce.customers.create(
        email="ar-py@example.com",
        first_name="Ada",
        last_name="Receivable",
    )
    inv = commerce.invoices.create(
        customer_id=customer.id,
        items=[CreateInvoiceItemInput(description="Platform License", quantity=1.0, unit_price=500.0)],
    )
    commerce.invoices.update(inv.id, due_date="2025-01-01T00:00:00Z")
    commerce.invoices.send(inv.id)

    aging = commerce.accounts_receivable.get_customer_aging(customer.id)
    assert aging is not None and aging.customer_id == customer.id
    assert len(commerce.accounts_receivable.get_aging_report(customer_id=customer.id)) >= 1

    act = commerce.accounts_receivable.log_collection_activity(
        inv.id,
        "phone_call",
        notes="Spoke with AP",
        contact_method="phone",
        contact_result="promised",
        promise_to_pay_amount="500.00",
        performed_by="collector@py",
    )
    assert act.activity_type == "phone_call"
    assert len(commerce.accounts_receivable.list_collection_activities(invoice_id=inv.id)) >= 1

    commerce.accounts_receivable.update_collection_status(inv.id, "reminder_1_sent")
    assert isinstance(commerce.accounts_receivable.get_invoices_due_for_dunning(), list)
    dunning = commerce.accounts_receivable.send_dunning_letter(
        inv.id, "reminder_2", sent_by="collector@py"
    )
    assert dunning.dunning_letter_type == "reminder_2"

    cm = commerce.accounts_receivable.create_credit_memo(
        customer_id=customer.id,
        amount=25.0,
        reason="goodwill",
    )
    cm_by_num = commerce.accounts_receivable.get_credit_memo_by_number(cm.credit_memo_number)
    assert cm_by_num is not None and cm_by_num.id == cm.id

    wo = commerce.accounts_receivable.create_write_off(
        invoice_id=inv.id,
        amount=10.0,
        reason="small_balance",
        approved_by="controller@py",
    )
    fetched_wo = commerce.accounts_receivable.get_write_off(wo.id)
    assert fetched_wo is not None and fetched_wo.id == wo.id

    summary = commerce.accounts_receivable.get_customer_summary(customer.id)
    assert summary is not None and summary.customer_id == customer.id

    stmt = commerce.accounts_receivable.generate_statement(
        customer.id, currency="USD", include_paid_invoices=True
    )
    assert stmt.customer_id == customer.id

    avg = commerce.accounts_receivable.get_average_days_to_pay(customer.id)
    assert avg is None or isinstance(avg, int)
    assert len(commerce.accounts_receivable.get_customers_batch([customer.id])) == 1


def test_tranche_3_cost_accounting_and_credit() -> None:
    commerce = Commerce(":memory:")

    # Cost Accounting (+23)
    commerce.inventory.create_item(
        sku="COST-PY-1",
        name="Costed Widget Py",
        initial_quantity=10.0,
    )
    commerce.cost_accounting.set_item_cost(
        sku="COST-PY-1",
        standard_cost=10.0,
        material_cost=6.0,
        labor_cost=2.5,
        overhead_cost=1.5,
    )
    assert commerce.cost_accounting.update_last_cost("COST-PY-1", "11.25").last_cost_exact == "11.25"

    l1 = commerce.cost_accounting.create_cost_layer("COST-PY-1", "10", "10.00", source_type="purchase")
    l2 = commerce.cost_accounting.create_cost_layer("COST-PY-1", "10", "12.00", source_type="purchase")
    fetched_l1 = commerce.cost_accounting.get_cost_layer(l1.id)
    assert fetched_l1 is not None and fetched_l1.id == l1.id
    assert len(commerce.cost_accounting.list_cost_layers(sku="COST-PY-1")) == 2
    assert commerce.cost_accounting.get_layers_remaining("COST-PY-1") == "20"

    fifo = commerce.cost_accounting.issue_fifo("COST-PY-1", "5", notes="FIFO")
    assert len(fifo) == 1 and fifo[0].unit_cost == "10.00"
    lifo = commerce.cost_accounting.issue_lifo("COST-PY-1", "5", notes="LIFO")
    assert len(lifo) == 1 and lifo[0].unit_cost == "12.00"
    assert commerce.cost_accounting.get_layers_remaining("COST-PY-1") == "10"

    tx = commerce.cost_accounting.record_cost_transaction(
        "COST-PY-1", "adjustment", "1", "10.00", layer_id=l2.id, notes="Recount"
    )
    assert tx.sku == "COST-PY-1"
    assert len(commerce.cost_accounting.list_cost_transactions(sku="COST-PY-1")) >= 3

    var = commerce.cost_accounting.record_variance(
        "COST-PY-1", "purchase", "10.00", "12.00", "5", notes="Tariff"
    )
    assert var.total_variance == "10.00"
    assert len(commerce.cost_accounting.list_variances(sku="COST-PY-1")) == 1
    assert float(
        commerce.cost_accounting.get_variance_summary(
            "2020-01-01T00:00:00Z", "2030-01-01T00:00:00Z"
        )
    ) == 10.0

    adj1 = commerce.cost_accounting.create_adjustment(
        "COST-PY-1", "standard_cost_update", "11.50", "Annual revision", created_by="acct@py"
    )
    fetched_adj = commerce.cost_accounting.get_adjustment(adj1.id)
    assert fetched_adj is not None and fetched_adj.id == adj1.id
    assert len(commerce.cost_accounting.list_adjustments(sku="COST-PY-1")) == 1
    assert commerce.cost_accounting.approve_adjustment(adj1.id, "cfo@py").status == "approved"
    assert commerce.cost_accounting.apply_adjustment(adj1.id).status == "applied"

    adj2 = commerce.cost_accounting.create_adjustment("COST-PY-1", "revaluation", "99.00", "Typo")
    assert commerce.cost_accounting.reject_adjustment(adj2.id).status == "rejected"

    rollup = commerce.cost_accounting.calculate_rollup("COST-PY-1")
    assert rollup.sku == "COST-PY-1"
    fetched_rollup = commerce.cost_accounting.get_rollup("COST-PY-1")
    assert fetched_rollup is not None and fetched_rollup.sku == "COST-PY-1"

    sku_summary = commerce.cost_accounting.get_sku_cost_summary("COST-PY-1")
    assert sku_summary is not None and sku_summary.sku == "COST-PY-1"

    cogs = commerce.cost_accounting.transaction_cogs("2026-01-01", "2026-12-31")
    assert cogs.from_date == "2026-01-01"
    close_check = commerce.cost_accounting.close_books_check()
    assert isinstance(close_check.is_ready, bool)

    # Credit (+20)
    customer = commerce.customers.create(
        email="credit-py@example.com", first_name="B2B", last_name="Buyer"
    )
    order = commerce.orders.create(
        customer_id=customer.id,
        items=[CreateOrderItemInput(sku="COST-PY-1", name="Bulk", quantity=10, unit_price=50.0)],
    )
    acct = commerce.credit.create_credit_account(
        customer_id=customer.id, credit_limit=5000.0, payment_terms="Net 30"
    )
    upd = commerce.credit.update_credit_account(
        acct.id, credit_limit="7500.00", risk_rating="low", notes="Verified"
    )
    assert upd.credit_limit_exact == "7500.00"

    commerce.credit.reserve_credit(customer.id, order.id, "500.00")
    commerce.credit.release_credit_reservation(customer.id, order.id)
    charged = commerce.credit.charge_credit(customer.id, order.id, "500.00")
    assert charged.current_balance_exact == "500.00"
    after_pay = commerce.credit.apply_payment(customer.id, "200.00")
    assert after_pay.current_balance_exact == "300.00"

    hold = commerce.credit.place_hold(
        customer.id, "manual", "500.00", "Compliance check", order_id=order.id, placed_by="risk@py"
    )
    fetched_hold = commerce.credit.get_hold(hold.id)
    assert fetched_hold is not None and fetched_hold.id == hold.id
    assert len(commerce.credit.list_holds(customer_id=customer.id)) == 1
    assert len(commerce.credit.get_active_holds(customer.id)) == 1
    assert len(commerce.credit.get_holds_for_order(order.id)) == 1
    assert commerce.credit.release_hold(hold.id, released_by="risk@py").status == "released"

    app1 = commerce.credit.submit_application(
        customer.id, "25000.00", business_name="Buyer Corp", years_in_business=7
    )
    fetched_app = commerce.credit.get_application(app1.id)
    assert fetched_app is not None and fetched_app.id == app1.id
    assert len(commerce.credit.list_applications(customer_id=customer.id)) == 1
    reviewed = commerce.credit.review_application(
        app1.id, "approved", "underwriter@py", approved_limit="20000.00"
    )
    assert reviewed.status == "approved"

    app2 = commerce.credit.submit_application(customer.id, "100000.00")
    assert commerce.credit.withdraw_application(app2.id).status == "withdrawn"

    ctx = commerce.credit.record_transaction(customer.id, "adjustment", "-50.00", notes="Rebate")
    assert ctx.customer_id == customer.id
    assert len(commerce.credit.list_transactions(customer_id=customer.id)) >= 1

    csum = commerce.credit.get_customer_summary(customer.id)
    assert csum is not None and csum.customer_id == customer.id
    assert isinstance(commerce.credit.get_aging_report(), list)


def test_tranche_3_procurement_bom_and_ops() -> None:
    commerce = Commerce(":memory:")

    # Purchase Orders (+13)
    supp = commerce.purchase_orders.create_supplier(name="Global Parts Py", email="gp@py.test")
    by_code = commerce.purchase_orders.get_supplier_by_code(supp.supplier_code)
    assert by_code is not None and by_code.id == supp.id
    assert commerce.purchase_orders.update_supplier(
        supp.id, lead_time_days=14, minimum_order="100.00", payment_terms="net_30"
    ).id == supp.id
    assert commerce.purchase_orders.count_suppliers(active_only=True) >= 1

    tmp_supp = commerce.purchase_orders.create_supplier(name="Temp Py")
    commerce.purchase_orders.delete_supplier(tmp_supp.id)
    deleted_supp = commerce.purchase_orders.get_supplier(tmp_supp.id)
    assert deleted_supp is not None and deleted_supp.is_active is False

    po = commerce.purchase_orders.create(
        supplier_id=supp.id,
        items=[CreatePurchaseOrderItemInput(sku="PART-1", name="Bolt", quantity=10.0, unit_cost=1.5)],
    )
    by_num = commerce.purchase_orders.get_by_number(po.po_number)
    assert by_num is not None and by_num.id == po.id
    assert len(commerce.purchase_orders.for_supplier(supp.id)) == 1
    assert commerce.purchase_orders.update(po.id, shipping_cost="15.00", notes="Expedite").id == po.id

    added = commerce.purchase_orders.add_item(
        po.id, CreatePurchaseOrderItemInput(sku="PART-2", name="Nut", quantity=20.0, unit_cost=0.5)
    )
    updated_item = commerce.purchase_orders.update_item(
        added.id,
        CreatePurchaseOrderItemInput(sku="PART-2", name="Hex Nut", quantity=25.0, unit_cost=0.55),
    )
    assert updated_item.quantity_ordered_exact == "25"
    commerce.purchase_orders.remove_item(added.id)

    wh = commerce.warehouse.create_warehouse(code="WH-PY-T3", name="Py T3 WH")
    loc = commerce.warehouse.create_location(str(wh.id), "REC-PY-1", location_type="receiving")
    commerce.inventory.create_item(sku="PART-1", name="Bolt", initial_quantity=0.0)

    commerce.purchase_orders.submit(po.id)
    commerce.purchase_orders.approve(po.id, "buyer@py")
    commerce.purchase_orders.send(po.id)
    assert commerce.purchase_orders.acknowledge(po.id, "SUP-REF-PY").status == "acknowledged"
    po_items = commerce.purchase_orders.get_items(po.id)
    commerce.purchase_orders.receive(
        po.id,
        int(wh.id),
        int(loc.id),
        [ReceivePurchaseOrderItemInput(item_id=po_items[0].id, quantity_received=10.0)],
    )
    assert commerce.purchase_orders.complete(po.id).status == "completed"

    po2 = commerce.purchase_orders.create(
        supplier_id=supp.id,
        items=[CreatePurchaseOrderItemInput(sku="PART-H", name="Washer", quantity=5.0, unit_cost=1.0)],
    )
    commerce.purchase_orders.submit(po2.id)
    assert commerce.purchase_orders.hold(po2.id).status == "on_hold"

    # Receiving (+6)
    batch_rec = commerce.receiving.create_receipts_batch(
        [
            CreateReceiptInput(warehouse_id=int(wh.id), carrier="UPS"),
            CreateReceiptInput(warehouse_id=int(wh.id), carrier="FedEx"),
        ]
    )
    assert batch_rec.success_count == 2
    assert len(commerce.receiving.get_receipts_batch([r.id for r in batch_rec.succeeded])) == 2
    upd_rec = commerce.receiving.update_receipt(
        batch_rec.succeeded[0].id, tracking_number="TRK-PY-REC", notes="Dock 2"
    )
    assert upd_rec.id == batch_rec.succeeded[0].id
    assert commerce.receiving.get_pending_put_aways(batch_rec.succeeded[0].id) == []
    assert commerce.receiving.count_put_aways(warehouse_id=int(wh.id)) >= 1
    commerce.receiving.delete_receipt(batch_rec.succeeded[1].id)
    assert commerce.receiving.get_receipt(batch_rec.succeeded[1].id) is None

    # BOM (+6)
    prod = commerce.products.create(
        name="Assembly Drone Py",
        variants=[CreateProductVariantInput(sku="DRONE-PY", price=299.0)],
    )
    bom = commerce.bom.create(name="Drone Py BOM", product_id=prod.id, revision="1.0")
    bom_by_num = commerce.bom.get_by_number(bom.bom_number)
    assert bom_by_num is not None and bom_by_num.id == bom.id
    assert len(commerce.bom.for_product(prod.id)) == 1
    assert commerce.bom.update(bom.id, revision="1.1", description="Updated spec").revision == "1.1"
    comp = commerce.bom.add_component(bom.id, "Motor", 4.0, component_sku="MOTOR-PY")
    assert commerce.bom.update_component(comp.id, "Motor Pro", 4.0, component_sku="MOTOR-PY").name == "Motor Pro"
    commerce.bom.remove_component(comp.id)
    commerce.bom.delete(bom.id)
    deleted_bom = commerce.bom.get(bom.id)
    assert deleted_bom is not None and deleted_bom.status == "obsolete"

    # Segments (+1), Stock Snapshots (+1), EDI (+1), Maintenance (+3)
    cust = commerce.customers.create(email="vip-py@example.com", first_name="Vip", last_name="Py")
    seg = commerce.segments.create("VIPs Py", segment_type="static")
    commerce.segments.add_member(seg.id, cust.id)
    assert commerce.segments.count_members(seg.id) == 1

    aging = commerce.stock_snapshots.inventory_aging("2026-12-01")
    assert aging.as_of == "2026-12-01"
    assert isinstance(aging.buckets, list)

    assert isinstance(commerce.edi_documents.is_supported(), bool)

    exported = commerce.maintenance.export_all(domains=["customers"])
    assert "vip-py@example.com" in exported.data
    target = Commerce(":memory:")
    imported = target.maintenance.import_all(exported.data, domains=["customers"], on_conflict="skip")
    assert imported.total_created >= 1

    with tempfile.TemporaryDirectory() as tmpdir:
        out_path = os.path.join(tmpdir, "export.json")
        rep = commerce.maintenance.export_to_file(out_path)
        assert rep.total >= 1
        assert os.path.exists(out_path)
