"""Cross-domain Core Commerce Parity Tranche 2 tests (+54 engine methods across 10 domains)."""

from decimal import Decimal

from stateset_embedded import (
    AddCartItemInput,
    CartAddress,
    Commerce,
    CreateOrderItemInput,
    CreateProductVariantInput,
    CreateReturnItemInput,
    ShipmentLineInput,
)


def test_tranche_2_customers_products_carts_currency() -> None:
    commerce = Commerce(":memory:")

    # 1. customers.anonymize
    customer = commerce.customers.create(
        email="gdpr-py@example.com",
        first_name="Grace",
        last_name="Hopper",
        phone="+15551234567",
    )
    anonymized = commerce.customers.anonymize(customer.id)
    assert anonymized.id == customer.id
    assert anonymized.email != "gdpr-py@example.com"

    # 2. products.list_active
    active_prod = commerce.products.create(
        name="Active Jacket",
        variants=[CreateProductVariantInput(sku="JKT-ACT", price=85.0)],
    )
    commerce.products.activate(active_prod.id)
    archived_prod = commerce.products.create(
        name="Archived Jacket",
        variants=[CreateProductVariantInput(sku="JKT-ARC", price=85.0)],
    )
    commerce.products.archive(archived_prod.id)
    active_list = commerce.products.list_active()
    assert len(active_list) == 1
    assert active_list[0].id == active_prod.id

    # 3. carts.complete_settled_externally
    buyer = commerce.customers.create(
        email="buyer-py@example.com",
        first_name="Ada",
        last_name="Buyer",
    )
    cart = commerce.carts.create(
        customer_id=buyer.id,
        customer_email=buyer.email,
        currency="USD",
    )
    commerce.carts.add_item(
        cart.id,
        AddCartItemInput(
            sku="JKT-ACT",
            name="Active Jacket",
            quantity=1,
            unit_price=85.0,
            product_id=active_prod.id,
        ),
    )
    commerce.carts.set_shipping_address(
        cart.id,
        CartAddress(
            first_name="Ada",
            last_name="Buyer",
            line1="123 Commerce Way",
            city="Austin",
            postal_code="78701",
            country="US",
            state="TX",
        ),
    )
    settled = commerce.carts.complete_settled_externally(cart.id)
    assert settled.order_id
    assert Decimal(settled.total_charged_exact) == Decimal("85.00")

    # 4. currency.convert_amount
    commerce.currency.set_rate("USD", "EUR", 0.92)
    converted = commerce.currency.convert_amount("100.00", "USD", "EUR")
    assert float(converted) == 92.0


def test_tranche_2_orders_and_returns() -> None:
    commerce = Commerce(":memory:")
    customer = commerce.customers.create(
        email="orders-py@example.com",
        first_name="Linus",
        last_name="Orders",
    )
    commerce.inventory.create_item(
        sku="SKU-A",
        name="Widget A",
        initial_quantity=5.0,
    )

    order = commerce.orders.create(
        customer_id=customer.id,
        items=[CreateOrderItemInput(sku="SKU-A", name="Widget A", quantity=2, unit_price=25.0)],
        currency="USD",
    )
    assert len(commerce.orders.list_for_customer(customer.id)) == 1

    added = commerce.orders.add_item(
        order.id,
        CreateOrderItemInput(sku="SKU-B", name="Widget B", quantity=1, unit_price=10.0),
    )
    assert added.sku == "SKU-B"
    assert Decimal(added.total_exact) == Decimal("10.00")

    added2 = commerce.orders.add_item(
        order.id,
        CreateOrderItemInput(sku="SKU-C", name="Widget C", quantity=1, unit_price=5.0),
    )
    commerce.orders.remove_item(order.id, added.id)
    commerce.orders.remove_item_with(order.id, added2.id, allow_overpayment=True)

    reloaded = commerce.orders.get(order.id)
    assert reloaded is not None and len(reloaded.items) == 1
    first_item = reloaded.items[0]

    commerce.orders.update_status(order.id, "confirmed")
    part1 = commerce.orders.ship_lines(
        order.id,
        tracking_number="TRK-PY-1",
        lines=[ShipmentLineInput(order_item_id=first_item.id, quantity=1)],
    )
    assert part1.tracking_number == "TRK-PY-1"

    part2 = commerce.orders.ship_lines(
        order.id,
        tracking_number="TRK-PY-2",
        lines=[ShipmentLineInput(order_item_id=first_item.id, quantity=1)],
    )
    assert part2.status == "shipped"

    delivered = commerce.orders.deliver(order.id)
    assert delivered.status == "delivered"

    # Returns update + set_item_disposition
    ret = commerce.returns.create(
        order_id=order.id,
        reason="defective",
        items=[CreateReturnItemInput(order_item_id=first_item.id, quantity=1)],
    )
    assert len(ret.items) == 1

    updated_ret = commerce.returns.update(
        ret.id,
        tracking_number="RMA-PY-99",
        refund_amount="25.00",
        refund_method="original_payment",
        notes="QA inspected",
    )
    assert updated_ret.tracking_number == "RMA-PY-99"
    assert updated_ret.refund_amount == "25.00"

    commerce.returns.approve(ret.id)
    commerce.returns.update(ret.id, status="in_transit")
    commerce.returns.mark_received(ret.id)
    disposed = commerce.returns.set_item_disposition(
        ret.id,
        ret.items[0].id,
        "restock",
        disposition_by="qa-py",
    )
    assert disposed.disposition == "restock"
    assert disposed.disposition_by == "qa-py"

    # cancel_with + delete
    to_cancel = commerce.orders.create(
        customer_id=customer.id,
        items=[CreateOrderItemInput(sku="SKU-X", name="Cancel", quantity=1, unit_price=12.0)],
    )
    cancelled = commerce.orders.cancel_with(to_cancel.id, void_payments=True)
    assert cancelled.status == "cancelled"

    to_delete = commerce.orders.create(
        customer_id=customer.id,
        items=[CreateOrderItemInput(sku="SKU-DEL", name="Delete", quantity=1, unit_price=5.0)],
    )
    commerce.orders.delete(to_delete.id)
    assert commerce.orders.get(to_delete.id) is None


def test_tranche_2_shipments() -> None:
    commerce = Commerce(":memory:")
    customer = commerce.customers.create(
        email="ship-py@example.com",
        first_name="Ship",
        last_name="Tester",
    )
    order = commerce.orders.create(
        customer_id=customer.id,
        items=[CreateOrderItemInput(sku="SHIP-1", name="Box", quantity=2, unit_price=20.0)],
    )

    shipment = commerce.shipments.create(
        order_id=order.id,
        recipient_name="Ship Tester",
        shipping_address="100 Main St, Austin, TX 78701",
        carrier="ups",
        tracking_number="1Z999PY10123456784",
    )

    by_num = commerce.shipments.get_by_number(shipment.shipment_number)
    assert by_num is not None and by_num.id == shipment.id

    by_trk = commerce.shipments.get_by_tracking("1Z999PY10123456784")
    assert by_trk is not None and by_trk.id == shipment.id

    assert len(commerce.shipments.for_order(order.id)) == 1

    item = commerce.shipments.add_item(shipment.id, "SHIP-1", "Box", 2)
    assert len(commerce.shipments.get_items(shipment.id)) == 1
    commerce.shipments.remove_item(item.id)
    assert len(commerce.shipments.get_items(shipment.id)) == 0

    ev = commerce.shipments.add_event(
        shipment.id,
        "label_created",
        location="Austin, TX",
        description="UPS label created",
    )
    assert ev.event_type == "label_created"
    assert len(commerce.shipments.get_events(shipment.id)) >= 1

    assert commerce.shipments.hold(shipment.id).status == "on_hold"
    assert commerce.shipments.mark_processing(shipment.id).status == "processing"
    assert commerce.shipments.mark_ready(shipment.id).status == "ready_to_ship"
    commerce.shipments.ship(shipment.id, tracking_number="1Z999PY10123456784")
    assert commerce.shipments.mark_in_transit(shipment.id).status == "in_transit"
    assert commerce.shipments.mark_out_for_delivery(shipment.id).status == "out_for_delivery"
    assert commerce.shipments.mark_failed(shipment.id).status == "failed"


def test_tranche_2_payments_tax_subscriptions() -> None:
    commerce = Commerce(":memory:")
    customer = commerce.customers.create(
        email="pts-py@example.com",
        first_name="Pat",
        last_name="Merchant",
    )
    order = commerce.orders.create(
        customer_id=customer.id,
        items=[CreateOrderItemInput(sku="PRO-1", name="Pro Seat", quantity=1, unit_price=49.0)],
    )
    invoice = commerce.invoices.create(
        customer_id=customer.id,
        items=[],
    )

    # Payments
    payment = commerce.payments.create_exact(
        amount="49.00",
        currency="USD",
        order_id=order.id,
        customer_id=customer.id,
        payment_method="credit_card",
    )
    by_num = commerce.payments.get_by_number(payment.payment_number)
    assert by_num is not None and by_num.id == payment.id
    assert commerce.payments.mark_processing(payment.id).status == "processing"
    assert len(commerce.payments.for_order(order.id)) == 1
    assert len(commerce.payments.for_invoice(invoice.id)) == 0
    assert isinstance(commerce.payments.open_captures_for_order(order.id), list)

    pm1 = commerce.payments.create_payment_method(
        customer.id,
        method_type="credit_card",
        is_default=True,
        card_brand="visa",
        card_last4="4242",
        card_exp_month=12,
        card_exp_year=2029,
    )
    pm2 = commerce.payments.create_payment_method(
        customer.id,
        method_type="credit_card",
        is_default=False,
        card_brand="mastercard",
        card_last4="5555",
    )
    assert pm1.card_last4 == "4242"
    commerce.payments.set_default_payment_method(customer.id, pm2.id)
    assert len(commerce.payments.get_payment_methods(customer.id)) == 2
    commerce.payments.delete_payment_method(pm1.id)
    assert len(commerce.payments.get_payment_methods(customer.id)) == 1

    # Tax
    jurisdiction = commerce.tax.get_jurisdiction_by_code("US-CA") or commerce.tax.create_jurisdiction(
        name="California",
        code="US-CA",
        country_code="US",
        level="state",
        state_code="CA",
    )
    commerce.tax.create_rate(
        jurisdiction_id=jurisdiction.id,
        tax_type="sales_tax",
        product_category="standard",
        rate=0.0725,
        name="CA State Sales Tax",
        effective_from="2025-01-01",
    )
    rates = commerce.tax.get_rates_for_address(
        country="US",
        state="CA",
        city="San Francisco",
        postal_code="94105",
        category="standard",
        date="2026-06-01",
    )
    assert len(rates) >= 1

    exemption = commerce.tax.create_exemption(
        customer_id=customer.id,
        exemption_type="resale",
        certificate_number="CA-RESALE-PY",
        issuing_authority="CDTFA",
        effective_from="2026-01-01",
        expires_at="2026-12-31",
    )
    verified = commerce.tax.verify_exemption(exemption.id, True)
    assert verified.verified is True
    assert commerce.tax.customer_is_exempt_on(customer.id, "2026-06-15") is True
    assert commerce.tax.customer_is_exempt_on(customer.id, "2027-06-15") is False

    # Subscriptions
    plan = commerce.subscriptions.create_plan(
        code="PRO-MONTHLY-PY",
        name="Pro Monthly",
        billing_interval="monthly",
        price=29.0,
        currency="USD",
        trial_days=14,
    )
    commerce.subscriptions.activate_plan(plan.id)
    assert any(p.id == plan.id for p in commerce.subscriptions.get_active_plans())

    sub = commerce.subscriptions.subscribe(customer_id=customer.id, plan_id=plan.id)
    assert len(commerce.subscriptions.get_customer_subscriptions(customer.id)) == 1
    assert commerce.subscriptions.is_in_trial(sub.id) is True
    assert len(commerce.subscriptions.get_trials_ending(30)) == 1

    commerce.subscriptions.update(
        sub.id,
        status="active",
        next_billing_date="2020-01-01T00:00:00Z",
    )
    assert commerce.subscriptions.is_active(sub.id) is True
    assert len(commerce.subscriptions.get_active_customer_subscriptions(customer.id)) == 1
    assert len(commerce.subscriptions.get_due_for_billing("2026-12-01T00:00:00Z")) == 1

    claimed = commerce.subscriptions.claim_due_for_billing(
        10,
        "worker-py-1",
        60,
        now="2026-12-01T00:00:00Z",
    )
    assert len(claimed) == 1

    c2 = commerce.subscriptions.create_claimed_billing_cycle(
        "worker-py-1",
        sub.id,
        2,
        "2026-11-01T00:00:00Z",
        "2026-12-01T00:00:00Z",
    )
    assert c2.cycle_number == 2

    assert commerce.subscriptions.release_billing_claim(sub.id, "worker-py-1") is True

    c3 = commerce.subscriptions.create_billing_cycle(
        sub.id,
        3,
        "2026-12-01T00:00:00Z",
        "2027-01-01T00:00:00Z",
    )
    assert commerce.subscriptions.update_billing_cycle_status(c3.id, "processing").status == "processing"
    assert commerce.subscriptions.mark_cycle_failed(c3.id).status == "failed"

    # Canonical snake_case enum serialization & custom/bimonthly/semiannual intervals
    custom_plan = commerce.subscriptions.create_plan(
        code="CUSTOM-14D-PY",
        name="Every 14 Days",
        billing_interval="custom",
        billing_interval_count=14,
        price=15.0,
        currency="USD",
    )
    assert custom_plan.billing_interval == "custom"
    assert custom_plan.billing_interval_count == 14

    bimonthly_plan = commerce.subscriptions.create_plan(
        code="BIMONTHLY-PY",
        name="Bimonthly",
        billing_interval="bimonthly",
        price=45.0,
        currency="USD",
    )
    assert bimonthly_plan.billing_interval == "bi-monthly"
    listed_bimonthly = commerce.subscriptions.list_plans(
        billing_interval=bimonthly_plan.billing_interval
    )
    assert any(p.id == bimonthly_plan.id for p in listed_bimonthly)

    import pytest
    with pytest.raises(ValueError):
        commerce.subscriptions.create_plan(
            code="BAD-COUNT-PY",
            name="Bad Count",
            billing_interval="monthly",
            billing_interval_count=3,
            price=10.0,
            currency="USD",
        )

    past_due_sub = commerce.subscriptions.update(sub.id, status="past_due")
    assert past_due_sub.status == "past_due"

    promo = commerce.promotions.create(
        name="Snake Case Promo",
        promotion_type="percentage_off",
        percentage_off=10.0,
    )
    assert promo.promotion_type == "percentage_off"
