"""Cross-interface business-outcome conformance runner (Python stateset_embedded).

Consumes `bindings/test-vectors/business-outcomes-v1.json` — the exact same
specification verified by Rust, Node, and Governed MCP.
"""

from datetime import datetime, timedelta, timezone
from decimal import Decimal
import json
from pathlib import Path
from uuid import uuid4

import pytest
from stateset_embedded import (
    Commerce,
    CreateJournalEntryLineInput,
    CreateOrderItemInput,
    KernelAudit,
    ShipmentLineInput,
)

CORPUS_PATH = Path(__file__).resolve().parents[2] / "test-vectors" / "business-outcomes-v1.json"


@pytest.fixture(scope="module")
def corpus():
    doc = json.loads(CORPUS_PATH.read_text())
    assert doc["version"] == 1
    return doc


def test_conformance_partial_fulfillment_split_lines(corpus):
    sc = corpus["scenarios"]["partial_fulfillment_split_lines"]
    commerce = Commerce(":memory:")

    customer = commerce.customers.create(
        email="conf-split-py@example.com",
        first_name="Ada",
        last_name="Conformance",
    )

    order_items = []
    for line in sc["lines"]:
        commerce.products.create(name=line["name"])
        commerce.inventory.create_item(
            sku=line["sku"],
            name=line["name"],
            initial_quantity=float(sc["initial_stock"]),
        )
        order_items.append(
            CreateOrderItemInput(
                sku=line["sku"],
                name=line["name"],
                quantity=line["quantity"],
                unit_price=float(line["unit_price"]),
            )
        )

    order = commerce.orders.create(
        customer_id=customer.id,
        items=order_items,
        currency=sc["currency"],
    )
    line_a, line_b = sc["lines"]
    item_a = next(i for i in order.items if i.sku == line_a["sku"])
    item_b = next(i for i in order.items if i.sku == line_b["sku"])

    first = sc["first_shipment"]
    after_first = commerce.orders.ship_lines(
        order.id,
        tracking_number=first["tracking_number"],
        lines=[ShipmentLineInput(order_item_id=item_a.id, quantity=first["quantity"])],
    )
    assert after_first.status == first["expected_order_status"]
    assert next(i for i in after_first.items if i.id == item_a.id).shipped_quantity == first["expected_shipped_a"]
    assert next(i for i in after_first.items if i.id == item_b.id).shipped_quantity == first["expected_shipped_b"]

    stock_a_1 = commerce.inventory.get_stock(line_a["sku"])
    stock_b_1 = commerce.inventory.get_stock(line_b["sku"])
    assert Decimal(str(stock_a_1.total_on_hand)) == Decimal(first["expected_on_hand_a"])
    assert Decimal(str(stock_b_1.total_on_hand)) == Decimal(first["expected_on_hand_b"])
    assert Decimal(str(stock_b_1.total_allocated)) == Decimal(first["expected_allocated_b"])

    second = sc["second_shipment"]
    after_second = commerce.orders.ship_lines(
        order.id,
        tracking_number=second["tracking_number"],
        lines=[ShipmentLineInput(order_item_id=item_b.id, quantity=second["quantity"])],
    )
    assert after_second.status == second["expected_order_status"]
    assert next(i for i in after_second.items if i.id == item_a.id).shipped_quantity == second["expected_shipped_a"]
    assert next(i for i in after_second.items if i.id == item_b.id).shipped_quantity == second["expected_shipped_b"]

    stock_a_2 = commerce.inventory.get_stock(line_a["sku"])
    stock_b_2 = commerce.inventory.get_stock(line_b["sku"])
    assert Decimal(str(stock_a_2.total_on_hand)) == Decimal(second["expected_on_hand_a"])
    assert Decimal(str(stock_b_2.total_on_hand)) == Decimal(second["expected_on_hand_b"])
    assert Decimal(str(stock_a_2.total_allocated)) == Decimal(second["expected_allocated_a"])
    assert Decimal(str(stock_b_2.total_allocated)) == Decimal(second["expected_allocated_b"])


def test_conformance_atomic_overship_rejection_zero_drift(corpus):
    sc = corpus["scenarios"]["atomic_overship_rejection_zero_drift"]
    commerce = Commerce(":memory:")

    customer = commerce.customers.create(
        email="conf-atom-py@example.com",
        first_name="Grace",
        last_name="Conformance",
    )
    commerce.products.create(name=sc["line"]["name"])
    commerce.inventory.create_item(
        sku=sc["line"]["sku"],
        name=sc["line"]["name"],
        initial_quantity=float(sc["initial_stock"]),
    )
    order = commerce.orders.create(
        customer_id=customer.id,
        items=[
            CreateOrderItemInput(
                sku=sc["line"]["sku"],
                name=sc["line"]["name"],
                quantity=sc["line"]["quantity"],
                unit_price=float(sc["line"]["unit_price"]),
            )
        ],
        currency=sc["currency"],
    )

    with pytest.raises(RuntimeError):
        commerce.orders.ship_lines(
            order.id,
            tracking_number="CONF-OVERSHIP",
            lines=[
                ShipmentLineInput(
                    order_item_id=order.items[0].id,
                    quantity=sc["attempt_ship_quantity"],
                )
            ],
        )

    after = commerce.orders.get(order.id)
    stock = commerce.inventory.get_stock(sc["line"]["sku"])
    assert after.status == sc["expected_status_after_rejection"]
    assert after.version == sc["expected_version_after_rejection"]
    assert after.items[0].shipped_quantity == sc["expected_shipped_after_rejection"]
    assert Decimal(str(stock.total_on_hand)) == Decimal(sc["expected_on_hand_after_rejection"])
    assert Decimal(str(stock.total_allocated)) == Decimal(sc["expected_allocated_after_rejection"])


def test_conformance_omitted_amount_refund_replay_and_conflict(corpus):
    sc = corpus["scenarios"]["omitted_amount_refund_replay_and_conflict"]
    commerce = Commerce(":memory:")

    payment = commerce.payments.create_exact(
        amount=sc["payment_amount"],
        currency=sc["currency"],
        payment_method="credit_card",
    )
    commerce.payments.complete(payment.id)

    refund = commerce.payments.create_refund_exact(
        payment.id,
        amount=sc["initial_refund_amount"],
        reason=sc["reason"],
        idempotency_key=sc["idempotency_key"],
    )
    settled = commerce.payments.complete_refund(refund.id)
    assert settled.status == "completed"

    # Retry with omitted amount (None) + same key -> exact same refund ID
    replayed_omitted = commerce.payments.create_refund_exact(
        payment.id,
        amount=None,
        reason=sc["reason"],
        idempotency_key=sc["idempotency_key"],
    )
    assert replayed_omitted.id == refund.id
    assert replayed_omitted.status == "completed"

    # Retry with explicit matching amount + same key -> exact same refund ID
    replayed_explicit = commerce.payments.create_refund_exact(
        payment.id,
        amount=sc["initial_refund_amount"],
        reason=sc["reason"],
        idempotency_key=sc["idempotency_key"],
    )
    assert replayed_explicit.id == refund.id

    # Conflicting explicit amount + same key -> rejected
    with pytest.raises(RuntimeError):
        commerce.payments.create_refund_exact(
            payment.id,
            amount=sc["conflicting_refund_amount"],
            reason=sc["reason"],
            idempotency_key=sc["idempotency_key"],
        )

    reloaded = commerce.payments.get(payment.id)
    refunds = commerce.payments.get_refunds(payment.id)
    assert len(refunds) == sc["expected_refund_count"]
    assert Decimal(reloaded.amount_refunded_exact) == Decimal(sc["expected_amount_refunded"])
    assert reloaded.status == sc["expected_payment_status"]


def test_conformance_verifiable_order_to_cash_with_gl_and_offline_audit(corpus, tmp_path):
    sc = corpus["scenarios"]["verifiable_order_to_cash_with_gl_and_offline_audit"]
    db_path = str(tmp_path / "otc-conformance.db")
    commerce = Commerce(db_path)

    caps = [
        "customers.create",
        "payments.create",
        "payments.complete",
        "payments.create_refund",
        "payments.complete_refund",
    ]
    policy = {
        "version": sc["policy_version"],
        "trusted_authority_keys": {},
        "commands": {
            cap: {
                "required_capabilities": [cap],
                "requires_approval": False,
                "requires_tenant": True,
                "requires_store": True,
                "allowed_tenant_ids": [sc["tenant_id"]],
                "allowed_store_ids": [sc["store_id"]],
                "requires_agent_delegation": True,
                "requires_signed_authority": False,
            }
            for cap in caps
        },
    }

    now = datetime.now(timezone.utc)
    commerce.provision_economic_budget(
        json.dumps(
            {
                "budget_id": "budget:conformance-py",
                "principal_id": "agent:conformance",
                "tenant_id": sc["tenant_id"],
                "store_id": sc["store_id"],
                "limit": {"amount": sc["budget_limit"], "currency": sc["currency"]},
                "valid_from": (now - timedelta(minutes=1)).isoformat(),
                "expires_at": (now + timedelta(days=7)).isoformat(),
            }
        )
    )

    def run(cmd_type, payload, commitment=None):
        env = {
            "contract_version": "1.0",
            "command_id": str(uuid4()),
            "idempotency_key": str(uuid4()),
            "command_type": cmd_type,
            "store_id": sc["store_id"],
            "policy_version": sc["policy_version"],
            "principal": {
                "id": "agent:conformance",
                "kind": "agent",
                "tenant_id": sc["tenant_id"],
                "delegated_by": "operator:conformance",
                "capabilities": caps,
            },
            "payload": payload,
            "mode": "apply",
            "issued_at": datetime.now(timezone.utc).isoformat(),
        }
        if commitment is not None:
            env["commitment"] = commitment
        res = json.loads(commerce.execute_kernel_command(json.dumps(env), json.dumps(policy)))
        assert res["status"] == "succeeded", res
        return res

    cust = run(
        "customers.create",
        {"email": "otc-py@example.com", "first_name": "Ada", "last_name": "OTC"},
    )
    pay = run(
        "payments.create",
        {
            "customer_id": cust["result"]["id"],
            "amount": sc["payment_amount"],
            "currency": sc["currency"],
            "payment_method": "credit_card",
        },
        {
            "budget_id": "budget:conformance-py",
            "amount": {"amount": sc["payment_amount"], "currency": sc["currency"]},
        },
    )
    run("payments.complete", {"payment_id": pay["result"]["id"]})
    ref_create = run(
        "payments.create_refund",
        {
            "payment_id": pay["result"]["id"],
            "amount": sc["refund_amount"],
            "reason": "Partial return",
        },
        {
            "budget_id": "budget:conformance-py",
            "amount": {"amount": sc["refund_amount"], "currency": sc["currency"]},
        },
    )
    run("payments.complete_refund", {"refund_id": ref_create["result"]["id"]})

    payment_after = commerce.payments.get(pay["result"]["id"])
    assert Decimal(payment_after.amount_refunded_exact) == Decimal(sc["expected_net_refunded"])

    # Balanced double-entry GL journal entry for net settled revenue ($100.00)
    accounts = {a.account_number: a.id for a in commerce.general_ledger.initialize_chart_of_accounts()}
    period = commerce.general_ledger.create_period(
        period_name="FY2026-Conformance",
        fiscal_year=2026,
        period_number=1,
        start_date="2026-01-01",
        end_date="2026-12-31",
    )
    commerce.general_ledger.open_period(period.id)
    commerce.general_ledger.create_journal_entry(
        entry_date="2026-12-15",
        description="Net settled revenue (order-to-cash conformance)",
        lines=[
            CreateJournalEntryLineInput(
                account_id=accounts[sc["gl_accounts"]["cash"]],
                debit_amount=float(sc["net_revenue"]),
                description="Cash settled",
            ),
            CreateJournalEntryLineInput(
                account_id=accounts[sc["gl_accounts"]["revenue"]],
                credit_amount=float(sc["net_revenue"]),
                description="Net sales",
            ),
        ],
        auto_post=True,
    )
    tb = commerce.general_ledger.get_trial_balance("2026-12-31")
    assert tb.is_balanced is sc["expected_trial_balance_balanced"]
    assert Decimal(tb.total_debits_exact) == Decimal(sc["net_revenue"])
    assert Decimal(tb.total_credits_exact) == Decimal(sc["net_revenue"])

    # Export audit bundle, drop DB handle, verify offline, and prove 1-cent tamper detection
    encoded = commerce.kernel_audit.export_bundle()
    del commerce
    bundle = json.loads(encoded)
    assert len(bundle["entries"]) >= sc["expected_minimum_audit_entries"]
    assert json.loads(KernelAudit.verify_bundle(encoded))["valid"] is True

    pay_entry = next(e for e in bundle["entries"] if e["receipt"]["command_type"] == "payments.create")
    pay_entry["receipt"]["result"]["amount"] = sc["tampered_amount"]
    assert json.loads(KernelAudit.verify_bundle(json.dumps(bundle)))["valid"] is False
