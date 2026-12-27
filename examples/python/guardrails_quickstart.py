#!/usr/bin/env python3
"""
StateSet iCommerce - Python Governed Guardrails, Double-Entry GL & Offline Audit

Zero-API-key 10-second proof in Python:
  1. Seeds a paid $100.00 order in an embedded SQLite store.
  2. Attempts an AI agent $250.00 over-refund through the Rust Trust Kernel ->
     BLOCKED with a durable rejection receipt (`commerce.refund.exceeds_captured`).
  3. Executes a legitimate $40.00 partial refund + settlement (`$60.00` net).
  4. Posts a balanced double-entry GL journal entry (`Dr 1010 Cash $60.00 /
     Cr 4010 Revenue $60.00`) and asserts a balanced Trial Balance.
  5. Exports a `KernelAudit` bundle, drops the database handle, verifies the
     SHA-256 chain offline, and proves a 1-cent tamper is caught.

Run with: python examples/python/guardrails_quickstart.py
"""

from datetime import datetime, timezone
from decimal import Decimal
import json
from uuid import uuid4

from stateset_embedded import (
    Commerce,
    CreateJournalEntryLineInput,
    CreateOrderItemInput,
    KernelAudit,
)


def main():
    commerce = Commerce(":memory:")

    # 1. Seed a paid $100.00 order
    customer = commerce.customers.create(
        email="buyer@example.com",
        first_name="Ada",
        last_name="Buyer",
    )
    commerce.inventory.create_item(sku="WIDGET-1", name="Widget", initial_quantity=10)
    order = commerce.orders.create(
        customer_id=customer.id,
        items=[CreateOrderItemInput(sku="WIDGET-1", name="Widget", quantity=1, unit_price=100.0)],
        currency="USD",
    )
    payment = commerce.payments.create_exact(
        amount="100.00",
        currency="USD",
        order_id=order.id,
        customer_id=customer.id,
        payment_method="credit_card",
    )
    commerce.payments.complete(payment.id)

    caps = ["payments.create_refund", "payments.complete_refund"]
    policy = {
        "version": "py-guardrails-v1",
        "trusted_authority_keys": {},
        "commands": {
            cap: {
                "required_capabilities": [cap],
                "requires_approval": False,
                "requires_tenant": True,
                "requires_store": True,
                "allowed_tenant_ids": ["tenant:demo"],
                "allowed_store_ids": ["store:demo"],
                "requires_agent_delegation": True,
                "requires_signed_authority": False,
            }
            for cap in caps
        },
    }

    def execute(command_type, payload):
        envelope = {
            "contract_version": "1.0",
            "command_id": str(uuid4()),
            "idempotency_key": str(uuid4()),
            "command_type": command_type,
            "store_id": "store:demo",
            "policy_version": "py-guardrails-v1",
            "principal": {
                "id": "agent:py-support",
                "kind": "agent",
                "tenant_id": "tenant:demo",
                "delegated_by": "operator:store-owner",
                "capabilities": caps,
            },
            "payload": payload,
            "mode": "apply",
            "issued_at": datetime.now(timezone.utc).isoformat(),
        }
        return json.loads(commerce.execute_kernel_command(json.dumps(envelope), json.dumps(policy)))

    # 2. Agent attempts $250.00 over-refund against $100.00 payment -> BLOCKED
    blocked = execute(
        "payments.create_refund",
        {"payment_id": payment.id, "amount": "250.00", "reason": "agent hallucination"},
    )
    assert blocked["status"] == "rejected", blocked
    assert blocked["error_code"] == "commerce.refund.exceeds_captured", blocked
    print(f"Over-refund attempt: BLOCKED ({blocked['error_code']}) — {blocked['error_message']}")

    # 3. Legitimate $40.00 refund succeeds and settles cleanly
    allowed = execute(
        "payments.create_refund",
        {"payment_id": payment.id, "amount": "40.00", "reason": "customer request"},
    )
    assert allowed["status"] == "succeeded", allowed
    settled = execute("payments.complete_refund", {"refund_id": allowed["result"]["id"]})
    assert settled["status"] == "succeeded", settled
    payment_after = commerce.payments.get(payment.id)
    assert Decimal(payment_after.amount_refunded_exact) == Decimal("40.00")
    print(f"Legit $40 refund:    EXECUTED ({allowed['result']['id']})")

    # 4. Balanced double-entry GL posting for net settled revenue ($60.00)
    accounts = {a.account_number: a.id for a in commerce.general_ledger.initialize_chart_of_accounts()}
    year = datetime.now(timezone.utc).year
    period = commerce.general_ledger.create_period(
        period_name=f"FY{year}-PY-DEMO",
        fiscal_year=year,
        period_number=1,
        start_date=f"{year}-01-01",
        end_date=f"{year}-12-31",
    )
    commerce.general_ledger.open_period(period.id)
    je = commerce.general_ledger.create_journal_entry(
        entry_date=datetime.now(timezone.utc).strftime("%Y-%m-%d"),
        description="Net settled revenue ($100.00 captured - $40.00 refund)",
        lines=[
            CreateJournalEntryLineInput(account_id=accounts["1010"], debit_amount=60.0, description="Cash settled"),
            CreateJournalEntryLineInput(account_id=accounts["4010"], credit_amount=60.0, description="Net sales"),
        ],
        auto_post=True,
    )
    tb = commerce.general_ledger.get_trial_balance(f"{year}-12-31")
    assert tb.is_balanced is True
    assert Decimal(tb.total_debits_exact) == Decimal("60.00")
    assert Decimal(tb.total_credits_exact) == Decimal("60.00")
    print(f"Double-entry GL:     {je.entry_number} balanced (Dr $60.00 / Cr $60.00)")

    # 5. Export audit bundle, close DB, verify offline, and prove 1-cent tamper detection
    encoded = commerce.kernel_audit.export_bundle()
    del commerce
    verified = json.loads(KernelAudit.verify_bundle(encoded))
    assert verified["valid"] is True
    print(f"Offline audit chain: VALID ({verified['entries']} sealed receipts)")

    bundle = json.loads(encoded)
    refund_entry = next(
        e for e in bundle["entries"]
        if e["receipt"]["command_type"] == "payments.create_refund" and e["receipt"]["status"] == "succeeded"
    )
    refund_entry["receipt"]["result"]["amount"] = "40.01"
    tampered = json.loads(KernelAudit.verify_bundle(json.dumps(bundle)))
    assert tampered["valid"] is False
    print("Tamper 1 cent check: CAUGHT (offline hash chain invalidated)")


if __name__ == "__main__":
    main()
