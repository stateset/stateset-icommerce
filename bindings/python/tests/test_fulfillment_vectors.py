"""Check per-line outcomes against the same inputs as Rust, Node and MCP."""
import json
from pathlib import Path

import pytest
from stateset_embedded import Commerce, CreateOrderItemInput, ShipmentLineInput


def test_split_shipment_matches_shared_fixture():
    fixture = Path(__file__).resolve().parents[2] / "test-vectors/fulfillment-v1.json"
    scenario = json.loads(fixture.read_text())
    commerce = Commerce(":memory:")
    buyer = commerce.customers.create(
        email="split@example.invalid", first_name="Test", last_name="Buyer"
    )
    orders = commerce.orders
    order = orders.create(
        customer_id=buyer.id,
        items=[
            CreateOrderItemInput(sku=sku, name=sku, quantity=qty, unit_price="1.00")
            for sku, qty in scenario["ordered"].items()
        ],
    )
    orders.update_status(order.id, "confirmed")
    current = orders.update_status(order.id, "processing")

    for step in scenario["steps"]:
        item = next(item for item in current.items if item.sku == step["sku"])
        lines = [ShipmentLineInput(order_item_id=item.id, quantity=step["quantity"])]
        before = current.version
        if step["reject"]:
            with pytest.raises(RuntimeError, match="exceeds ordered quantity"):
                orders.ship_lines(order.id, lines=lines)
        else:
            orders.ship_lines(order.id, lines=lines)
        current = orders.get(order.id)
        if step["reject"]:
            assert current.version == before
        assert current.status == step["status"]
        assert {item.sku: item.shipped_quantity for item in current.items} == step["shipped"]
