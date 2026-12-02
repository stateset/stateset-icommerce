"""Core commerce parity tests for 12 domains in Python."""

import pytest
import stateset_embedded as ss


def test_python_customers_full_lifecycle_and_addresses(tmp_path):
    commerce = ss.Commerce(str(tmp_path / "customers.db"))

    c1 = commerce.customers.find_or_create(
        email="ada@example.com",
        first_name="Ada",
        last_name="Lovelace",
        phone="+1-555-0100",
    )
    c1_again = commerce.customers.find_or_create(
        email="ada@example.com",
        first_name="Ada",
        last_name="Lovelace",
    )
    assert c1.id == c1_again.id

    updated = commerce.customers.update(
        c1.id,
        first_name="Augusta",
        accepts_marketing=True,
    )
    assert updated.first_name == "Augusta"
    assert updated.accepts_marketing is True

    addr = commerce.customers.add_address(
        customer_id=c1.id,
        first_name="Augusta",
        last_name="Lovelace",
        line1="12 St James Sq",
        city="London",
        postal_code="SW1Y 4LB",
        country="GB",
        address_type="both",
        is_default=True,
    )
    assert addr.city == "London"

    addrs = commerce.customers.get_addresses(c1.id)
    assert len(addrs) == 1
    assert addrs[0].id == addr.id

    addr_updated = commerce.customers.update_address(
        address_id=addr.id,
        customer_id=c1.id,
        first_name="Augusta",
        last_name="Lovelace",
        line1="14 St James Sq",
        city="London",
        postal_code="SW1Y 4LB",
        country="GB",
        address_type="both",
        is_default=True,
    )
    assert addr_updated.line1 == "14 St James Sq"

    commerce.customers.set_default_address(c1.id, addr.id, "shipping")
    commerce.customers.delete_address(addr.id)
    assert commerce.customers.get_addresses(c1.id) == []

    commerce.customers.delete(c1.id)
    deleted = commerce.customers.get(c1.id)
    assert deleted is None or deleted.status == "deleted"


def test_python_products_variants_search_and_lifecycle(tmp_path):
    commerce = ss.Commerce(str(tmp_path / "products.db"))

    product = commerce.products.create(
        name="Quantum Widget",
        description="Precision embedded widget",
        variants=[ss.CreateProductVariantInput(sku="QW-STD", price=49.99, name="Standard")],
    )
    assert product.status == "draft"

    by_slug = commerce.products.get_by_slug(product.slug)
    assert by_slug is not None and by_slug.id == product.id

    active = commerce.products.activate(product.id)
    assert active.status == "active"

    found = commerce.products.search("Quantum")
    assert any(p.id == product.id for p in found)

    pro_variant = commerce.products.add_variant(
        product_id=product.id,
        sku="QW-PRO",
        price=99.99,
        name="Pro Edition",
        compare_at_price=129.99,
    )
    assert pro_variant.sku == "QW-PRO"
    assert pro_variant.price_exact == "99.99"

    fetched_v = commerce.products.get_variant(pro_variant.id)
    assert fetched_v is not None and fetched_v.sku == "QW-PRO"

    all_variants = commerce.products.get_variants(product.id)
    assert len(all_variants) == 2

    updated_v = commerce.products.update_variant(
        id=pro_variant.id,
        sku="QW-PRO",
        price=89.50,
        name="Pro V2",
    )
    assert updated_v.name == "Pro V2"
    assert updated_v.price_exact in ("89.5", "89.50")

    commerce.products.delete_variant(pro_variant.id)
    archived = commerce.products.archive(product.id)
    assert archived.status == "archived"

    commerce.products.delete(product.id)


def test_python_orders_and_returns_full_lifecycle(tmp_path):
    commerce = ss.Commerce(str(tmp_path / "orders-returns.db"))

    customer = commerce.customers.create(
        email="grace@example.com",
        first_name="Grace",
        last_name="Hopper",
    )
    product = commerce.products.create(
        name="Compiler Book",
        variants=[ss.CreateProductVariantInput(sku="CB-001", price=35.00)],
    )
    commerce.products.activate(product.id)

    order = commerce.orders.create(
        customer_id=customer.id,
        items=[ss.CreateOrderItemInput(sku="CB-001", name="Compiler Book", quantity=2, unit_price=35.00)],
        currency="USD",
    )
    updated_order = commerce.orders.update(order.id, notes="Priority dispatch")
    assert updated_order.id == order.id

    shipped = commerce.orders.ship(order.id, tracking_number="TRK-1001")
    assert shipped.tracking_number == "TRK-1001"

    ret = commerce.returns.create(
        order_id=order.id,
        reason="defective",
        items=[ss.CreateReturnItemInput(order_item_id=shipped.items[0].id, quantity=1)],
    )
    pending = commerce.returns.list_pending()
    assert any(r.id == ret.id for r in pending)
    assert len(commerce.returns.list_for_order(order.id)) == 1
    assert len(commerce.returns.list_for_customer(customer.id)) == 1

    approved = commerce.returns.approve(ret.id)
    assert approved.status == "approved"

    tracked = commerce.returns.add_tracking(ret.id, "RET-TRK-999")
    assert tracked.id == ret.id

    received = commerce.returns.mark_received(ret.id)
    assert received.status == "received"

    # Engine enforces warehouse disposition before completion
    with pytest.raises(RuntimeError, match="disposition"):
        commerce.returns.complete(ret.id)

    # Second return for the remaining unit -> cancel path
    ret2 = commerce.returns.create(
        order_id=order.id,
        reason="changed_mind",
        items=[ss.CreateReturnItemInput(order_item_id=shipped.items[0].id, quantity=1)],
    )
    cancelled = commerce.returns.cancel(ret2.id)
    assert cancelled.status == "cancelled"


def test_python_eight_domains_parity_lifecycle(tmp_path):
    commerce = ss.Commerce(str(tmp_path / "eight-domains.db"))

    # 1. Inventory: fulfill_order_stock (requires shipped/delivered order)
    customer = commerce.customers.create(
        email="ops@example.com",
        first_name="Ops",
        last_name="Lead",
    )
    commerce.inventory.create_item(sku="SKU-PARITY", name="Parity Widget", initial_quantity=10.0)
    order = commerce.orders.create(
        customer_id=customer.id,
        items=[ss.CreateOrderItemInput(sku="SKU-PARITY", name="Parity Widget", quantity=2, unit_price=25.0)],
        currency="USD",
    )
    commerce.inventory.reserve("SKU-PARITY", 2.0, "order", order.id)
    commerce.orders.ship(order.id, tracking_number="TRK-OPS")
    commerce.inventory.fulfill_order_stock(order.id)
    stock = commerce.inventory.get_stock("SKU-PARITY")
    assert stock is not None and stock.total_allocated == 0.0 and stock.total_on_hand <= 8.0

    # 2. Shipments: update, add_item_with_version, remove_item_with_version
    ship_order = commerce.orders.create(
        customer_id=customer.id,
        items=[ss.CreateOrderItemInput(sku="SKU-PARITY", name="Parity Widget", quantity=2, unit_price=25.0)],
        currency="USD",
    )
    shipment = commerce.shipments.create(
        order_id=ship_order.id,
        recipient_name="Ops Lead",
        shipping_address="100 Depot Way, Austin, TX 78701",
        carrier="ups",
    )
    updated_ship = commerce.shipments.update(
        shipment.id,
        expected_version=shipment.version,
        notes="Fragile handling",
        tracking_number="1Z999AA10123456784",
    )
    assert updated_ship.tracking_number == "1Z999AA10123456784"
    ship_item = commerce.shipments.add_item_with_version(
        shipment_id=updated_ship.id,
        sku="SKU-PARITY",
        name="Parity Widget",
        quantity=2,
        order_item_id=ship_order.items[0].id,
        expected_version=updated_ship.version,
    )
    assert ship_item.sku == "SKU-PARITY"
    refreshed_ship = commerce.shipments.get(updated_ship.id)
    assert refreshed_ship is not None
    commerce.shipments.remove_item_with_version(ship_item.id, expected_version=refreshed_ship.version)

    # 3. Promotions: update, is_valid
    promo = commerce.promotions.create(
        name="Autumn Sale",
        promotion_type="percentage_off",
        percentage_off=10.0,
    )
    assert commerce.promotions.is_valid(promo.id) is False
    updated_promo = commerce.promotions.update(promo.id, name="Autumn Flash Sale", percentage_off=15.0)
    assert updated_promo.name == "Autumn Flash Sale"
    commerce.promotions.activate(promo.id)
    assert commerce.promotions.is_valid(promo.id) is True

    # 4. Subscriptions: get_plan_by_code, update_plan, update
    plan = commerce.subscriptions.create_plan(
        code="PRO-MONTHLY",
        name="Pro Plan",
        price=29.99,
        billing_interval="monthly",
    )
    fetched_plan = commerce.subscriptions.get_plan_by_code("PRO-MONTHLY")
    assert fetched_plan is not None and fetched_plan.id == plan.id
    updated_plan = commerce.subscriptions.update_plan(plan.id, name="Pro Plan V2", price=34.99)
    assert updated_plan.name == "Pro Plan V2"
    commerce.subscriptions.activate_plan(plan.id)
    sub = commerce.subscriptions.subscribe(customer.id, plan.id, skip_trial=True)
    updated_sub = commerce.subscriptions.update(sub.id, price=31.99)
    assert updated_sub.id == sub.id

    # 5. Tax: update_settings, calculate, calculate_for_item, get_effective_rate
    settings = commerce.tax.update_settings(enabled=True, tax_shipping=True, rounding_mode="half_up")
    assert settings.enabled is True
    assert settings.tax_shipping is True
    jur = commerce.tax.create_jurisdiction(
        name="Test Region",
        code="XX-TR",
        country_code="XX",
        level="state",
        state_code="TR",
    )
    commerce.tax.create_rate(
        jurisdiction_id=jur.id,
        rate=0.08,
        name="Test Region Sales Tax",
        effective_from="2020-01-01",
    )
    eff_rate = commerce.tax.get_effective_rate(country="XX", state="TR")
    assert abs(eff_rate - 0.08) < 1e-6
    item_tax = commerce.tax.calculate_for_item(unit_price=100.0, quantity=2.0, country="XX", state="TR")
    assert abs(item_tax - 16.0) < 1e-6
    calc = commerce.tax.calculate(
        line_items=[ss.TaxLineItemInput(id="line-1", quantity=2.0, unit_price=100.0)],
        country="XX",
        state="TR",
        shipping_amount=10.0,
    )
    assert abs(calc.total_tax - 16.8) < 1e-6

    # 6. PurchaseOrders: get_items, receive
    wh = commerce.warehouse.create_warehouse(code="WH-MAIN", name="Main Warehouse")
    loc = commerce.warehouse.create_location(warehouse_id=str(wh.id), code="RCV-01", location_type="receiving")
    supplier = commerce.purchase_orders.create_supplier(name="Acme Supply", email="acme@example.com")
    po = commerce.purchase_orders.create(
        supplier_id=supplier.id,
        items=[ss.CreatePurchaseOrderItemInput(sku="SKU-PARITY", name="Parity Widget", quantity=5.0, unit_cost=10.0)],
    )
    po_items = commerce.purchase_orders.get_items(po.id)
    assert len(po_items) == 1
    commerce.purchase_orders.submit(po.id)
    commerce.purchase_orders.approve(po.id, "buyer-1")
    commerce.purchase_orders.send(po.id)
    received_po = commerce.purchase_orders.receive(
        po_id=po.id,
        warehouse_id=int(wh.id),
        receiving_location_id=int(loc.id),
        items=[ss.ReceivePurchaseOrderItemInput(item_id=po_items[0].id, quantity_received=5.0)],
        notes="Received intact",
    )
    assert received_po.status == "received"

    # 7. WorkOrders: update
    product = commerce.products.create(name="Assembly Unit", variants=[ss.CreateProductVariantInput(sku="ASM-1", price=150.0)])
    wo = commerce.work_orders.create(product_id=product.id, quantity_to_build=10.0)
    updated_wo = commerce.work_orders.update(wo.id, priority="high", notes="Expedite batch")
    assert updated_wo.priority == "high"

    # 8. CostAccounting: list_item_costs
    commerce.cost_accounting.set_item_cost(sku="SKU-PARITY", standard_cost=12.50)
    costs = commerce.cost_accounting.list_item_costs(sku="SKU-PARITY")
    assert len(costs) == 1
    assert costs[0].sku == "SKU-PARITY"


def test_python_maintenance_credit_warehouse_lots_serials_quality_parity(tmp_path):
    db_path = tmp_path / "ops.db"
    commerce = ss.Commerce(str(db_path))

    # 1. Maintenance: supports_backup, backup_to, restore_from, export/import, exportable/importable
    assert commerce.maintenance.supports_backup() is True
    exportable = commerce.maintenance.exportable_domains()
    importable = commerce.maintenance.importable_domains()
    assert "customers" in exportable
    assert "customers" in importable

    cust = commerce.customers.create(
        email="maint@example.com",
        first_name="Maya",
        last_name="Lin",
    )

    backup_path = tmp_path / "ops-backup.db"
    backup_report = commerce.maintenance.backup_to(str(backup_path))
    assert backup_report.manifest.size_bytes > 0
    assert len(backup_report.manifest.checksum) == 64

    restored_path = tmp_path / "ops-restored.db"
    restore_report = commerce.maintenance.restore_from(str(backup_path), str(restored_path))
    assert restore_report.checksum_verified is True
    restored = ss.Commerce(str(restored_path))
    assert restored.customers.get_by_email("maint@example.com") is not None

    export_path = tmp_path / "export.json"
    exp = commerce.maintenance.export_to_file_with(str(export_path), domains=["customers"], pretty=True)
    assert exp.total >= 1

    fresh = ss.Commerce(str(tmp_path / "imported.db"))
    imp = fresh.maintenance.import_from_file(str(export_path), domains=["customers"], on_conflict="skip")
    assert imp.total_created >= 1
    assert fresh.customers.get_by_email("maint@example.com") is not None

    # 2. Credit: get_credit_account, list_credit_accounts, suspend, reactivate
    acct = commerce.credit.create_credit_account(cust.id, 10000.0, payment_terms="NET30")
    assert commerce.credit.get_credit_account(acct.id) is not None
    assert len(commerce.credit.list_credit_accounts(customer_id=cust.id)) == 1
    suspended = commerce.credit.suspend_credit_account(cust.id, "Past due invoice")
    assert suspended.status.lower() == "suspended"
    reactivated = commerce.credit.reactivate_credit_account(cust.id)
    assert reactivated.status.lower() == "active"

    # 3. Warehouse: get_warehouse_by_code, count_warehouses, get_location, list_locations, get_pickable_locations, get_total_available
    wh = commerce.warehouse.create_warehouse(code="WH-WEST", name="West DC")
    assert commerce.warehouse.get_warehouse_by_code("WH-WEST") is not None
    assert commerce.warehouse.count_warehouses(is_active=True) >= 1
    loc = commerce.warehouse.create_location(str(wh.id), "PICK-A1", location_type="pick")
    loc_id = int(loc.id)
    wh_id = int(wh.id)
    assert commerce.warehouse.get_location(loc_id) is not None
    assert len(commerce.warehouse.list_locations(warehouse_id=wh_id, location_type="pick")) == 1
    commerce.inventory.create_item(sku="SKU-WMS", name="WMS Unit", initial_quantity=0.0)
    commerce.warehouse.adjust_inventory(loc_id, "SKU-WMS", "15", "Initial stock")
    assert len(commerce.warehouse.get_pickable_locations(wh_id, "SKU-WMS")) >= 1
    assert commerce.warehouse.get_total_available(wh_id, "SKU-WMS") >= 15.0

    # 4. Lots: get_by_number, get_active_lots, get_quarantined, release_quarantine, get_expired_lots, count
    lot = commerce.lots.create_lot(sku="SKU-WMS", lot_number="LOT-2026-01", quantity=50.0)
    assert commerce.lots.get_by_number("LOT-2026-01") is not None
    assert len(commerce.lots.get_active_lots("SKU-WMS")) == 1
    assert commerce.lots.count(sku="SKU-WMS") == 1
    commerce.lots.quarantine_lot(lot.id, "Sample check")
    assert len(commerce.lots.get_quarantined()) == 1
    released_lot = commerce.lots.release_quarantine(lot.id)
    assert released_lot.status.lower() == "active"
    assert isinstance(commerce.lots.get_expired_lots(), list)

    # 5. Serials: get, is_available, get_available, quarantine, mark_sold, count
    s1 = commerce.serials.create(sku="SKU-WMS", serial="SN-0001")
    s2 = commerce.serials.create(sku="SKU-WMS", serial="SN-0002")
    assert commerce.serials.get(s1.id) is not None
    assert commerce.serials.is_available("SN-0001") is True
    assert len(commerce.serials.get_available("SKU-WMS", limit=10)) == 2
    assert commerce.serials.count(sku="SKU-WMS") == 2
    q_s2 = commerce.serials.quarantine(s2.id, "Cosmetic defect")
    assert q_s2.status.lower() == "quarantined"
    sold_s1 = commerce.serials.mark_sold(s1.id, cust.id)
    assert sold_s1.status.lower() == "sold"

    # 6. Quality: start_inspection, get_inspection_items, get_ncr, get_hold, list_holds, count_active_holds, get_active_holds
    insp = commerce.quality.create_inspection(
        reference_type="lot",
        reference_id=lot.id,
        inspection_type="incoming",
    )
    started = commerce.quality.start_inspection(insp.id)
    assert started.id == insp.id
    assert isinstance(commerce.quality.get_inspection_items(insp.id), list)

    ncr = commerce.quality.create_ncr(
        sku="SKU-WMS",
        description="Minor packaging dent",
        quantity_affected=1.0,
        source="inspection",
        severity="minor",
    )
    assert commerce.quality.get_ncr(ncr.id) is not None

    hold = commerce.quality.create_hold(sku="SKU-WMS", reason="Audit sample", quantity=2.0)
    assert commerce.quality.get_hold(hold.id) is not None
    assert commerce.quality.count_active_holds() >= 1
    assert len(commerce.quality.get_active_holds()) >= 1
    assert len(commerce.quality.list_holds(sku="SKU-WMS", active_only=True)) >= 1
