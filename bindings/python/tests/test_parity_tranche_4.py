"""Parity Tranche 4 tests: warehouse (+33), fulfillment (+31), quality (+16), work_orders (+15), warranties (+16)."""

import json
import pytest
import stateset_embedded as ss


def test_tranche_4_warehouse():
    commerce = ss.Commerce(":memory:")

    # Warehouses: update + delete
    wh = commerce.warehouse.create_warehouse("WH-PY4-MAIN", "Main Distribution")
    wh_id = int(wh.id)
    wh_updated = commerce.warehouse.update_warehouse(
        wh_id,
        name="Main Distribution West",
        warehouse_type="third_party",
        timezone="America/Los_Angeles",
        street1="100 Logistics Way",
        city="Reno",
        state="NV",
        postal_code="89501",
        country="US",
    )
    assert wh_updated.name == "Main Distribution West"
    assert wh_updated.address is not None

    wh_tmp = commerce.warehouse.create_warehouse("WH-PY4-TMP", "Temp Warehouse")
    commerce.warehouse.delete_warehouse(int(wh_tmp.id))

    # Zones
    zone = commerce.warehouse.create_zone(wh_id, "Z-COLD", "Cold Storage", description="Chilled")
    assert commerce.warehouse.get_zone(zone.id).code == "Z-COLD"
    assert any(z.id == zone.id for z in commerce.warehouse.get_zones(wh_id))
    zone_upd = commerce.warehouse.update_zone(zone.id, name="Cold Storage A")
    assert zone_upd.name == "Cold Storage A"
    zone_tmp = commerce.warehouse.create_zone(wh_id, "Z-TMP", "Temp Zone")
    commerce.warehouse.delete_zone(zone_tmp.id)
    assert commerce.warehouse.get_zone(zone_tmp.id) is None

    # Locations
    loc_recv = commerce.warehouse.create_location(str(wh_id), "RECV-01", location_type="receiving")
    loc_pick = commerce.warehouse.create_location(str(wh_id), "PICK-01", location_type="pick")
    recv_id = int(loc_recv.id)
    pick_id = int(loc_pick.id)
    assert commerce.warehouse.get_location_by_code(wh_id, "RECV-01").id == loc_recv.id
    upd_loc = commerce.warehouse.update_location(
        pick_id,
        aisle="A1",
        rack="R2",
        level="L1",
        max_weight_kg="500.25",
        max_volume_m3="12.5",
        is_pickable=True,
    )
    assert upd_loc.id == loc_pick.id

    batch = commerce.warehouse.create_locations_batch(
        [
            ss.CreateLocationInput(wh_id, location_type="bulk", code="BULK-01"),
            ss.CreateLocationInput(wh_id, location_type="bulk", code="BULK-02"),
        ]
    )
    assert batch.success_count == 2
    assert batch.failure_count == 0
    batch_ids = [int(loc.id) for loc in batch.succeeded]
    assert len(commerce.warehouse.get_locations_batch(batch_ids)) == 2
    assert commerce.warehouse.count_locations(warehouse_id=wh_id) >= 4
    assert any(int(l.id) == recv_id for l in commerce.warehouse.get_receivable_locations(wh_id))
    commerce.warehouse.delete_location(batch_ids[1])

    # Location Inventory + Movements
    qty = commerce.warehouse.adjust_inventory(recv_id, "WMS-PY-1", "50.5", "Initial receipt")
    assert qty == "50.5"
    assert len(commerce.warehouse.get_location_inventory(recv_id)) == 1
    assert len(commerce.warehouse.get_inventory_for_sku(wh_id, "WMS-PY-1")) == 1
    assert len(commerce.warehouse.list_location_inventory(warehouse_id=wh_id, sku="WMS-PY-1")) == 1
    assert commerce.warehouse.get_total_on_hand(wh_id, "WMS-PY-1") == "50.5"

    mv = commerce.warehouse.move_inventory(
        recv_id, pick_id, "WMS-PY-1", "20.5", reason="Put-away", performed_by="tester"
    )
    assert mv.quantity == "20.5"
    assert len(commerce.warehouse.get_movements(warehouse_id=wh_id, sku="WMS-PY-1")) >= 2
    assert commerce.warehouse.count_movements(warehouse_id=wh_id) >= 2

    # Bins
    bin1 = commerce.warehouse.create_bin(wh_id, "BIN-A1", bin_type="pick", zone="Z-COLD", capacity="100")
    bin2 = commerce.warehouse.create_bin(wh_id, "BIN-A2", bin_type="bulk", zone="Z-COLD", capacity="200")
    bin_tmp = commerce.warehouse.create_bin(wh_id, "BIN-TMP", bin_type="staging")
    assert commerce.warehouse.get_bin(bin1.id).code == "BIN-A1"
    assert commerce.warehouse.get_bin_by_code(wh_id, "BIN-A1").id == bin1.id
    b1_upd = commerce.warehouse.update_bin(bin1.id, shelf="S1", position="P1", capacity="150")
    assert b1_upd.capacity == "150"
    b1_clr = commerce.warehouse.update_bin(bin1.id, clear_capacity=True)
    assert b1_clr.capacity is None
    assert len(commerce.warehouse.list_bins(warehouse_id=wh_id)) >= 3
    assert commerce.warehouse.count_bins(warehouse_id=wh_id) >= 3
    commerce.warehouse.delete_bin(bin_tmp.id)

    lvl1 = commerce.warehouse.adjust_bin_level(bin1.id, "WMS-PY-1", "50.5", "Bin stock load")
    assert lvl1.quantity_on_hand == "50.5"
    assert len(commerce.warehouse.get_bin_levels(bin1.id)) == 1
    bin_mv = commerce.warehouse.move_between_bins(bin1.id, bin2.id, "WMS-PY-1", "10.5", reason="Rebalance")
    assert bin_mv.quantity == "10.5"
    assert len(commerce.warehouse.get_bin_levels_for_sku(wh_id, "WMS-PY-1")) >= 2

    recon = commerce.warehouse.reconcile_bins(wh_id, "WMS-PY-1")
    assert recon.warehouse_id == wh_id
    assert recon.sku == "WMS-PY-1"


def test_tranche_4_fulfillment():
    commerce = ss.Commerce(":memory:")

    customer = commerce.customers.create("fulfill-py4@example.com", "Ada", "Lovelace")
    product = commerce.products.create("Widget PY4")
    commerce.products.activate(product.id)
    wh = commerce.warehouse.create_warehouse("WH-FUL-PY4", "Fulfillment Center")
    wh_id = int(wh.id)
    loc_pick = commerce.warehouse.create_location(str(wh_id), "PICK-PY1", location_type="pick")
    pick_loc_id = int(loc_pick.id)
    commerce.warehouse.adjust_inventory(pick_loc_id, "FUL-PY-1", "100", "Seed pick face")

    item1 = ss.CreateOrderItemInput(sku="FUL-PY-1", name="Widget PY4", quantity=2, unit_price=25.0, product_id=product.id)
    order1 = commerce.orders.create(customer.id, [item1], currency="USD")
    item2 = ss.CreateOrderItemInput(sku="FUL-PY-1", name="Widget PY4", quantity=2, unit_price=25.0, product_id=product.id)
    order2 = commerce.orders.create(customer.id, [item2], currency="USD")

    # Waves
    wave1 = commerce.fulfillment.create_wave(str(wh_id), [order1.id])
    assert commerce.fulfillment.get_wave_by_number(wave1.wave_number).id == wave1.id
    assert commerce.fulfillment.get_wave_orders(wave1.id) == [order1.id]

    wave_batch = commerce.fulfillment.create_waves_batch(
        [ss.CreateWaveInput(wh_id, [order2.id], priority=2, created_by="ops")]
    )
    assert wave_batch.success_count == 1

    # Picks
    order_picks = commerce.fulfillment.create_picks_for_order(order1.id, wh_id)
    assert len(order_picks) >= 1
    assert len(commerce.fulfillment.get_picks_for_order(order1.id)) >= 1

    # Over-picking an already fully-picked order line is rejected.
    with pytest.raises(RuntimeError, match="exceeds remaining unpicked"):
        commerce.fulfillment.create_pick(
            order1.id,
            order1.items[0].id,
            wh_id,
            "FUL-PY-1",
            pick_loc_id,
            "2",
            wave_id=wave1.id,
        )

    manual_pick = commerce.fulfillment.create_pick(
        order2.id,
        order2.items[0].id,
        wh_id,
        "FUL-PY-1",
        pick_loc_id,
        "2",
        wave_id=wave1.id,
    )
    assert any(p.id == manual_pick.id for p in commerce.fulfillment.get_picks_for_wave(wave1.id))
    assert len(commerce.fulfillment.get_picks_batch([order_picks[0].id, manual_pick.id])) == 2
    assert commerce.fulfillment.count_picks(warehouse_id=wh_id) >= 2

    commerce.fulfillment.assign_pick(order_picks[0].id, "picker-1")
    commerce.fulfillment.start_pick(order_picks[0].id)
    done_pick = commerce.fulfillment.complete_pick(order_picks[0].id, 2.0)
    assert done_pick.status == "Completed"

    commerce.fulfillment.assign_pick(manual_pick.id, "picker-2")
    commerce.fulfillment.start_pick(manual_pick.id)
    short_pick = commerce.fulfillment.report_short(manual_pick.id, "1", "Damaged unit")
    assert short_pick.status == "Short"

    # Packs + Cartons
    pack = commerce.fulfillment.create_pack(order1.id, notes="Fragile")
    assert commerce.fulfillment.get_pack(pack.id).id == pack.id
    assert len(commerce.fulfillment.list_packs(order_id=order1.id)) >= 1
    assert commerce.fulfillment.count_packs(order_id=order1.id) >= 1

    assert commerce.fulfillment.assign_pack(pack.id, "packer-1").assigned_to == "packer-1"
    assert commerce.fulfillment.start_pack(pack.id).status == "in_progress"
    carton = commerce.fulfillment.add_carton(
        pack.id, package_type="box", weight_kg="1.25", length_cm="20", width_cm="15", height_cm="10"
    )
    assert carton.weight_kg == "1.25"
    c_item = commerce.fulfillment.add_carton_item(carton.id, "FUL-PY-1", "2")
    assert c_item.quantity == "2"
    assert len(commerce.fulfillment.get_cartons(pack.id)) == 1
    assert len(commerce.fulfillment.get_carton_items(carton.id)) == 1
    assert commerce.fulfillment.mark_label_printed(carton.id).label_printed is True
    assert commerce.fulfillment.complete_pack(pack.id).status == "completed"

    pack2 = commerce.fulfillment.create_pack(order2.id)
    assert commerce.fulfillment.cancel_pack(pack2.id).status == "cancelled"

    # Ships
    shipment1 = commerce.shipments.create(order1.id, "Ada Lovelace", "10 Downing St", carrier="ups")
    ship = commerce.fulfillment.create_ship(
        order1.id, shipment1.id, pack.id, carrier="UPS", service_level="Ground"
    )
    assert commerce.fulfillment.get_ship(ship.id).id == ship.id
    assert len(commerce.fulfillment.list_ships(order_id=order1.id)) >= 1
    assert commerce.fulfillment.count_ships(order_id=order1.id) >= 1
    assert commerce.fulfillment.assign_ship(ship.id, "shipper-1").assigned_to == "shipper-1"
    assert (
        commerce.fulfillment.print_label(ship.id, "https://labels.example.test/1z999.pdf").status
        == "label_printed"
    )
    ship_done = commerce.fulfillment.complete_ship(
        ship.id, "1Z999AA10123456784", shipping_cost="12.45", shipped_by="shipper-1"
    )
    assert ship_done.status == "shipped"
    assert ship_done.shipping_cost == "12.45"

    shipment2 = commerce.shipments.create(order2.id, "Ada Lovelace", "10 Downing St", carrier="fedex")
    ship2 = commerce.fulfillment.create_ship(order2.id, shipment2.id, pack2.id, carrier="FedEx")
    assert commerce.fulfillment.cancel_ship(ship2.id).status == "cancelled"


def test_tranche_4_quality_work_orders_warranties():
    commerce = ss.Commerce(":memory:")

    customer1 = commerce.customers.create("qww-py1@example.com", "Grace", "Hopper")
    customer2 = commerce.customers.create("qww-py2@example.com", "Alan", "Turing")
    product = commerce.products.create("Precision Module PY")
    commerce.products.add_variant(product.id, "QWW-PY-1", 199.0)
    commerce.products.activate(product.id)
    item = ss.CreateOrderItemInput(sku="QWW-PY-1", name="Precision Module PY", quantity=1, unit_price=199.0, product_id=product.id)
    order = commerce.orders.create(customer1.id, [item], currency="USD")

    # ---- Quality (+16) ----
    defect = commerce.quality.create_defect_code(
        "DEF-SCRATCH", "Surface Scratch", "cosmetic", "minor", description="Scratch > 2mm"
    )
    assert commerce.quality.get_defect_code("DEF-SCRATCH").id == defect.id
    assert any(d.id == defect.id for d in commerce.quality.list_defect_codes("cosmetic"))
    commerce.quality.deactivate_defect_code(defect.id)

    insp = commerce.quality.create_inspection(
        "order",
        order.id,
        "incoming",
        inspector_id="qa-1",
        items=[ss.CreateInspectionItemInput("QWW-PY-1", "10")],
    )
    assert commerce.quality.get_inspection_by_number(insp.inspection_number).id == insp.id
    assert commerce.quality.count_inspections() >= 1
    assert any(i.id == insp.id for i in commerce.quality.get_pending_inspections())
    assert commerce.quality.update_inspection(insp.id, inspector_id="qa-2", notes="Reassigned").id == insp.id

    commerce.quality.start_inspection(insp.id)
    insp_items = commerce.quality.get_inspection_items(insp.id)
    assert len(insp_items) == 1
    rec = commerce.quality.record_inspection_result(
        insp_items[0].id,
        "9",
        "1",
        "conditional_pass",
        defect_codes=["DEF-SCRATCH"],
        measurements=json.dumps({"toleranceMm": 0.05}),
        notes="Minor flaw",
    )
    assert rec.quantity_passed == 9.0
    assert rec.quantity_failed == 1.0
    commerce.quality.complete_inspection(insp.id)

    insp_tmp = commerce.quality.create_inspection("order", order.id, "random")
    commerce.quality.delete_inspection(insp_tmp.id)
    assert commerce.quality.get_inspection(insp_tmp.id) is None

    ncr = commerce.quality.create_ncr("QWW-PY-1", "Scratch found", 1.0, "inspection", "minor")
    assert commerce.quality.get_ncr_by_number(ncr.ncr_number).id == ncr.id
    assert commerce.quality.count_ncrs() >= 1
    assert any(n.id == ncr.id for n in commerce.quality.get_open_ncrs())
    assert commerce.quality.cancel_ncr(ncr.id).status == "Cancelled"

    commerce.quality.create_hold("QWW-PY-1", "Inspection review", 5.0, lot_number="LOT-PY-1")
    assert len(commerce.quality.get_active_holds_for_sku("QWW-PY-1")) >= 1
    assert len(commerce.quality.get_active_holds_for_lot("LOT-PY-1")) >= 1

    # ---- Work Orders (+15) ----
    wh_wo = commerce.warehouse.create_warehouse("WH-WO-PY4", "Factory Floor")
    wh_wo_id = int(wh_wo.id)
    loc_src = commerce.warehouse.create_location(str(wh_wo_id), "SRC-01", location_type="bulk")
    loc_out = commerce.warehouse.create_location(str(wh_wo_id), "OUT-01", location_type="bulk")
    src_id = int(loc_src.id)
    out_id = int(loc_out.id)
    commerce.inventory.create_item("COMP-RES-1", "Resistor 10k", initial_quantity=100.0)
    commerce.inventory.create_item("COMP-CAP-1", "Capacitor 10uF", initial_quantity=100.0)
    commerce.inventory.create_item("QWW-PY-1", "Precision Module PY", initial_quantity=0.0)
    commerce.warehouse.adjust_inventory(src_id, "COMP-RES-1", "100", "Factory raw material seed")
    commerce.warehouse.adjust_inventory(src_id, "COMP-CAP-1", "100", "Factory raw material seed")

    bom = commerce.bom.create("Precision Module BOM PY", product_id=product.id)
    commerce.bom.add_component(bom.id, "Resistor 10k", 4.0, component_sku="COMP-RES-1")
    commerce.bom.activate(bom.id)
    wo = commerce.work_orders.create(
        product.id,
        10.0,
        bom_id=bom.id,
        priority="high",
        source_location_id=src_id,
        output_location_id=out_id,
        output_sku="QWW-PY-1",
    )
    assert commerce.work_orders.get_by_number(wo.work_order_number).id == wo.id
    assert any(w.id == wo.id for w in commerce.work_orders.for_product(product.id))
    assert any(w.id == wo.id for w in commerce.work_orders.for_bom(bom.id))

    mat = commerce.work_orders.add_material(wo.id, "COMP-CAP-1", "Capacitor 10uF", "20")
    assert mat.reserved_quantity == "20"

    commerce.work_orders.start(wo.id)
    assert commerce.work_orders.hold(wo.id).status == "on_hold"
    assert commerce.work_orders.resume(wo.id).status == "in_progress"

    task1 = commerce.work_orders.add_task(wo.id, "Assemble PCB", sequence=1, estimated_hours="2.5")
    task2 = commerce.work_orders.add_task(wo.id, "Temp QA step", sequence=2)
    assert len(commerce.work_orders.get_tasks(wo.id)) == 2
    assert commerce.work_orders.update_task(task1.id, notes="Lead-free solder").notes == "Lead-free solder"
    assert commerce.work_orders.start_task(task1.id).status == "in_progress"
    t1_done = commerce.work_orders.complete_task(task1.id, actual_hours="2.25")
    assert t1_done.status == "completed"
    assert t1_done.actual_hours == "2.25"
    commerce.work_orders.remove_task(task2.id)
    assert len(commerce.work_orders.get_tasks(wo.id)) == 1

    consumed = commerce.work_orders.consume_material(mat.id, "15.5")
    assert consumed.consumed_quantity == "15.5"
    assert any(m.id == mat.id for m in commerce.work_orders.get_materials(wo.id))

    wo_tmp = commerce.work_orders.create(product.id, 1.0)
    commerce.work_orders.delete(wo_tmp.id)
    assert commerce.work_orders.get(wo_tmp.id).status == "cancelled"

    # ---- Warranties (+16) ----
    war1 = commerce.warranties.create(
        customer1.id, product_id=product.id, order_id=order.id, duration_months=24, serial_number="SN-WAR-PY4-001"
    )
    assert commerce.warranties.get_by_number(war1.warranty_number).id == war1.id
    assert commerce.warranties.get_by_serial("SN-WAR-PY4-001").id == war1.id
    assert any(w.id == war1.id for w in commerce.warranties.for_customer(customer1.id))
    assert any(w.id == war1.id for w in commerce.warranties.for_order(order.id))
    assert commerce.warranties.is_valid(war1.id) is True
    assert commerce.warranties.update(war1.id, coverage_description="Full parts and labor").id == war1.id

    claim = commerce.warranties.create_claim(war1.id, "Power unit humming", contact_email="qww-py1@example.com")
    assert commerce.warranties.get_claim(claim.id).id == claim.id
    assert commerce.warranties.get_claim_by_number(claim.claim_number).id == claim.id
    upd_claim = commerce.warranties.update_claim(
        claim.id, status="under_review", repair_cost="45.00", internal_notes="Bench diagnosis"
    )
    assert upd_claim.status == "under_review"
    assert len(commerce.warranties.get_claims(war1.id)) == 1
    assert len(commerce.warranties.list_claims(warranty_id=war1.id)) >= 1
    assert commerce.warranties.count_claims(warranty_id=war1.id) >= 1
    assert commerce.warranties.cancel_claim(claim.id).status == "cancelled"

    assert commerce.warranties.transfer(war1.id, customer2.id).customer_id == customer2.id

    war2 = commerce.warranties.create(customer1.id, duration_months=12)
    assert commerce.warranties.expire(war2.id).status == "expired"
    assert commerce.warranties.is_valid(war2.id) is False

    war3 = commerce.warranties.create(customer1.id, duration_months=12)
    assert commerce.warranties.void(war3.id).status == "voided"
    assert commerce.warranties.is_valid(war3.id) is False
