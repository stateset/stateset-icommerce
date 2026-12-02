"""Python binding parity tests for paid membership enrollment/renewals and coupon orders."""
from stateset_embedded import (
    AddCartItemInput,
    Commerce,
    CreateOrderItemInput,
    CreateProductVariantInput,
)


def test_python_paid_membership_enrollment_and_renewal(tmp_path):
    commerce = Commerce(str(tmp_path / "membership.db"))
    customer = commerce.customers.create("member@example.com", "Ada", "Member")
    product = commerce.products.create(
        name="Pro Plan",
        description="Membership product",
        variants=[CreateProductVariantInput(sku="PRO-PY", price=29.99, name="Pro Plan")],
    )
    commerce.products.update(product.id, status="active")
    plan = commerce.subscriptions.create_plan("PRO-PY", "Pro Plan", 29.99, "monthly")
    commerce.subscriptions.activate_plan(plan.id)

    order = commerce.orders.create(
        customer.id,
        [CreateOrderItemInput("PRO-PY", "Pro Plan", 1, 29.99, product.id)],
        "USD",
    )
    commerce.orders.update_status(order.id, "confirmed")
    payment = commerce.payments.create(
        order_id=order.id,
        customer_id=customer.id,
        amount=29.99,
        currency="USD",
    )
    commerce.payments.complete(payment.id)

    sub = commerce.subscriptions.enroll_paid_membership(payment.id, plan.id)
    assert sub.status == "active"
    assert sub.customer_id == customer.id
    # Idempotent retry returns the same membership.
    sub_retry = commerce.subscriptions.enroll_paid_membership(payment.id, plan.id)
    assert sub_retry.id == sub.id

    renewal_payment = commerce.payments.create(
        order_id=None,
        customer_id=customer.id,
        amount=31.49,
        currency="USD",
    )
    commerce.payments.complete(renewal_payment.id)
    cycle = commerce.subscriptions.record_paid_renewal(
        sub.id,
        renewal_payment.id,
        "in_py_renewal_1",
        "2026-12-01T00:00:00Z",
        "2027-01-01T00:00:00Z",
        "1.50",
    )
    assert cycle.status == "paid"
    assert cycle.subscription_id == sub.id
    # Replay with the same invoice key returns the same billing cycle.
    cycle_retry = commerce.subscriptions.record_paid_renewal(
        sub.id,
        renewal_payment.id,
        "in_py_renewal_1",
        "2026-12-01T00:00:00Z",
        "2027-01-01T00:00:00Z",
        "1.50",
    )
    assert cycle_retry.id == cycle.id


def test_python_create_order_from_cart_with_coupon(tmp_path):
    commerce = Commerce(str(tmp_path / "coupon.db"))
    customer = commerce.customers.create("coupon@example.com", "Grace", "Buyer")
    product = commerce.products.create(
        name="Widget",
        description="A widget for coupon checkout",
        variants=[CreateProductVariantInput(sku="WIDGET-COUPON", price=50.0, name="Widget")],
    )
    commerce.products.update(product.id, status="active")
    commerce.inventory.create_item("WIDGET-COUPON", "Widget", initial_quantity=10.0)

    promo = commerce.promotions.create(
        name="Save 10",
        promotion_type="fixed_amount_off",
        target="order",
        fixed_amount_off=10.0,
    )
    commerce.promotions.activate(promo.id)
    commerce.promotions.create_coupon(promo.id, "SAVE10CODE", usage_limit=5)

    cart = commerce.carts.create(
        customer_id=customer.id,
        customer_email=customer.email,
        currency="USD",
    )
    commerce.carts.add_item(
        cart.id,
        AddCartItemInput(
            sku="WIDGET-COUPON",
            name="Widget",
            quantity=1,
            unit_price=50.0,
            product_id=product.id,
        ),
    )
    commerce.carts.apply_discount(cart.id, "SAVE10CODE")

    order = commerce.orders.create_from_cart_with_coupon(
        cart.id,
        customer.id,
        [CreateOrderItemInput("WIDGET-COUPON", "Widget", 1, 50.0, product.id)],
        "SAVE10CODE",
        "10.00",
        "USD",
        "python coupon test",
    )
    assert order.customer_id == customer.id
    assert order.total_amount_exact == "40.00"
