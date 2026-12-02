"""End-to-end parity tests covering Finance (GL/AP/AR), Ops (Receiving/Fulfillment/Backorder),
Payments routing/cancel, Events/Webhooks, EDI Documents, and x402 in Python."""

import json
import stateset_embedded as ss


def test_python_finance_suite_gl_ap_ar_parity(tmp_path):
    commerce = ss.Commerce(str(tmp_path / "finance.db"))

    # 1. General Ledger: periods, journal entries, statements, balances
    accounts = commerce.general_ledger.initialize_chart_of_accounts()
    assert len(accounts) > 0
    cash = commerce.general_ledger.create_account("1011", "Operating Cash", "asset")
    rev = commerce.general_ledger.create_account("4011", "Product Sales", "revenue")
    assert cash is not None and rev is not None

    period = commerce.general_ledger.create_period(
        period_name="2026-01",
        fiscal_year=2026,
        period_number=1,
        start_date="2026-01-01",
        end_date="2026-01-31",
    )
    assert commerce.general_ledger.get_period(period.id) is not None
    assert len(commerce.general_ledger.list_periods(fiscal_year=2026)) == 1
    commerce.general_ledger.open_period(period.id)

    je = commerce.general_ledger.create_journal_entry(
        entry_date="2026-01-15",
        description="Cash sales",
        lines=[
            ss.CreateJournalEntryLineInput(account_id=cash.id, debit_amount=500.0, description="Cash in"),
            ss.CreateJournalEntryLineInput(account_id=rev.id, credit_amount=500.0, description="Sales rev"),
        ],
        auto_post=True,
    )
    assert je.total_debits == "500" or float(je.total_debits) == 500.0

    je2 = commerce.general_ledger.create_journal_entry_as(
        entry_date="2026-01-16",
        description="Secondary cash sale",
        lines=[
            ss.CreateJournalEntryLineInput(account_id=cash.id, debit_amount=100.0),
            ss.CreateJournalEntryLineInput(account_id=rev.id, credit_amount=100.0),
        ],
        actor="controller@example.com",
        auto_post=True,
    )
    assert len(commerce.general_ledger.list_journal_entries(status="posted")) >= 2

    reversed_je = commerce.general_ledger.reverse_journal_entry(je2.id, "2026-01-17")
    assert reversed_je.id != je2.id

    je3 = commerce.general_ledger.create_journal_entry(
        entry_date="2026-01-18",
        description="Voidable draft entry",
        lines=[
            ss.CreateJournalEntryLineInput(account_id=cash.id, debit_amount=25.0),
            ss.CreateJournalEntryLineInput(account_id=rev.id, credit_amount=25.0),
        ],
        auto_post=True,
    )
    voided = commerce.general_ledger.void_journal_entry(je3.id)
    assert voided.status.lower() == "voided"

    cash_bal = commerce.general_ledger.get_account_balance(cash.id, "2026-01-31")
    assert cash_bal is not None and abs(cash_bal - 500.0) < 1e-6

    bs = commerce.general_ledger.get_balance_sheet("2026-01-31")
    assert abs(bs.total_assets - 500.0) < 1e-6
    inc = commerce.general_ledger.get_income_statement("2026-01-01", "2026-01-31")
    assert abs(inc.total_revenue - 500.0) < 1e-6

    closed_p = commerce.general_ledger.close_period(period.id, "cfo@example.com")
    assert closed_p.status.lower() == "closed"
    reopened_p = commerce.general_ledger.reopen_period(period.id)
    assert reopened_p.status.lower() == "open"
    closed_again = commerce.general_ledger.close_period(period.id, "cfo@example.com")
    locked_p = commerce.general_ledger.lock_period(closed_again.id, "auditor@example.com")
    assert locked_p.status.lower() == "locked"

    # 2. Accounts Payable: bill lifecycle, dispute, items, count, due soon, payments, payment runs
    supplier = commerce.purchase_orders.create_supplier(name="Steel Corp", email="ap@steel.example")
    bill = commerce.accounts_payable.create_bill(supplier.id, "2027-12-31T00:00:00Z")
    assert commerce.accounts_payable.get_bill_by_number(bill.bill_number) is not None
    assert commerce.accounts_payable.count_bills(supplier_id=supplier.id) >= 1
    assert isinstance(commerce.accounts_payable.get_bill_items(bill.id), list)
    assert isinstance(commerce.accounts_payable.get_bills_due_soon(3650), list)
    assert commerce.accounts_payable.get_total_outstanding() >= 0.0

    disputed = commerce.accounts_payable.dispute_bill(bill.id)
    assert disputed.status.lower() == "disputed"
    resolved = commerce.accounts_payable.resolve_bill_dispute(bill.id)
    assert resolved.status.lower() != "disputed"
    bill2 = commerce.accounts_payable.create_bill(supplier.id, "2027-12-31T00:00:00Z")
    cancelled_bill = commerce.accounts_payable.cancel_bill(bill2.id)
    assert cancelled_bill.status.lower() == "cancelled"

    assert isinstance(commerce.accounts_payable.list_payment_runs(), list)

    # 3. Accounts Receivable: credit memos, unapplied credits, write-offs, total outstanding
    customer = commerce.customers.create(email="ar@example.com", first_name="Aria", last_name="Chen")
    cm = commerce.accounts_receivable.create_credit_memo(customer.id, 75.0, "service_credit")
    assert commerce.accounts_receivable.get_credit_memo(cm.id) is not None
    assert len(commerce.accounts_receivable.list_credit_memos(customer_id=customer.id)) == 1
    assert len(commerce.accounts_receivable.get_unapplied_credits(customer.id)) == 1
    voided_cm = commerce.accounts_receivable.void_credit_memo(cm.id)
    assert voided_cm.status.lower() == "voided"
    assert isinstance(commerce.accounts_receivable.list_write_offs(), list)
    assert commerce.accounts_receivable.get_total_outstanding() >= 0.0


def test_python_ops_receiving_fulfillment_backorder_parity(tmp_path):
    commerce = ss.Commerce(str(tmp_path / "ops-full.db"))

    wh = commerce.warehouse.create_warehouse("WH-OPS", "Ops Center")
    wh_id = int(wh.id)
    loc = commerce.warehouse.create_location(str(wh.id), "BULK-01", location_type="bulk")
    loc_id = int(loc.id)
    supplier = commerce.purchase_orders.create_supplier("Parts Co", "parts@example.com")

    # 1. Receiving: receipt lifecycle + count + cancel + list_put_aways
    rec = commerce.receiving.create_receipt(str(wh.id), supplier.id)
    assert commerce.receiving.get_receipt_by_number(rec.receipt_number) is not None
    assert commerce.receiving.count_receipts(warehouse_id=wh_id) >= 1
    started_rec = commerce.receiving.start_receiving(rec.id)
    assert started_rec.id == rec.id
    cancelled_rec = commerce.receiving.cancel_receipt(rec.id)
    assert cancelled_rec.status.lower() == "cancelled"
    assert isinstance(commerce.receiving.list_put_aways(warehouse_id=wh_id), list)

    # Receipt from PO
    po = commerce.purchase_orders.create(
        supplier.id,
        items=[ss.CreatePurchaseOrderItemInput(sku="SKU-REC", name="Bolt Pack", quantity=10.0, unit_cost=2.0)],
    )
    commerce.purchase_orders.submit(po.id)
    commerce.purchase_orders.approve(po.id, "buyer")
    commerce.purchase_orders.send(po.id)
    po_rec = commerce.receiving.create_receipt_from_po(po.id, wh_id)
    rec_items = commerce.receiving.get_receipt_items(po_rec.id)
    assert len(rec_items) == 1
    commerce.receiving.start_receiving(po_rec.id)
    commerce.receiving.receive_items(
        po_rec.id,
        [ss.ReceiveItemLineInput(receipt_item_id=rec_items[0].id, quantity_received=10.0)],
        receiving_location_id=loc_id,
        received_by="dock-1",
    )
    pa = commerce.receiving.create_put_away(
        receipt_id=po_rec.id,
        receipt_item_id=rec_items[0].id,
        sku="SKU-REC",
        to_location_id=loc_id,
        quantity=10.0,
    )
    assert commerce.receiving.get_put_away(pa.id) is not None
    commerce.receiving.assign_put_away(pa.id, "forklift-1")
    commerce.receiving.start_put_away(pa.id)
    completed_pa = commerce.receiving.complete_put_away(pa.id, completed_by="forklift-1")
    assert completed_pa.status.lower() == "completed"

    # 2. Fulfillment: wave lifecycle + count + readiness checks
    cust = commerce.customers.create("fulfill@example.com", "Fin", "Ray")
    order = commerce.orders.create(
        customer_id=cust.id,
        items=[ss.CreateOrderItemInput(sku="SKU-REC", name="Bolt Pack", quantity=1, unit_price=5.0)],
        currency="USD",
    )
    wave = commerce.fulfillment.create_wave(str(wh.id), [order.id])
    assert commerce.fulfillment.count_waves(warehouse_id=wh_id) >= 1
    cancelled_wave = commerce.fulfillment.cancel_wave(wave.id)
    assert cancelled_wave.status.lower() == "cancelled"
    assert isinstance(commerce.fulfillment.is_order_ready_to_pack(order.id), bool)
    assert isinstance(commerce.fulfillment.is_order_ready_to_ship(order.id), bool)

    # 3. Backorder: update, lookups, allocations, confirm/release/expire, auto_allocate, summary, count
    commerce.inventory.create_item(sku="SKU-BO", name="Rare Gear", initial_quantity=20.0)
    bo = commerce.backorder.create_backorder(order.id, cust.id, "SKU-BO", 5.0, priority="normal")
    assert commerce.backorder.get_backorder_by_number(bo.backorder_number) is not None
    updated_bo = commerce.backorder.update_backorder(bo.id, priority="high", notes="VIP order")
    assert updated_bo.priority.lower() == "high"
    assert len(commerce.backorder.get_backorders_for_order(order.id)) == 1
    assert len(commerce.backorder.get_backorders_for_customer(cust.id)) == 1
    assert len(commerce.backorder.get_backorders_for_sku("SKU-BO")) == 1
    assert commerce.backorder.count_pending() >= 1
    sku_sum = commerce.backorder.get_sku_summary("SKU-BO")
    assert sku_sum is not None and sku_sum.backorder_count >= 1

    alloc = commerce.backorder.allocate_backorder(bo.id, 3.0)
    assert len(commerce.backorder.get_allocations(bo.id)) == 1
    commerce.backorder.release_allocation(alloc.id)
    alloc2 = commerce.backorder.allocate_backorder(bo.id, 2.0)
    commerce.backorder.confirm_allocation(alloc2.id)
    assert commerce.backorder.expire_allocations() >= 0
    assert isinstance(commerce.backorder.get_fulfillment_history(bo.id), list)
    assert isinstance(commerce.backorder.auto_allocate_inventory("SKU-BO"), list)


def test_python_payments_events_edi_x402_parity(tmp_path):
    commerce = ss.Commerce(str(tmp_path / "edge-domains.db"))

    # 1. Events & Webhooks
    sub = commerce.subscribe_events()
    wh_id = commerce.register_webhook("https://example.com/hook", name="Orders Hook", secret="s3cr3t", event_types=["customer_created"])
    hooks = commerce.list_webhooks()
    assert any(h.id == wh_id and h.has_secret for h in hooks)
    assert commerce.unregister_webhook(wh_id) is True

    cust = commerce.customers.create("edge@example.com", "Edge", "User")
    # Trigger event bus poll (returns JSON string or None depending on event emission)
    evt = sub.try_recv()
    assert evt is None or isinstance(json.loads(evt), dict)

    # 2. Payments: cancel + route_card (selected & expire without external network)
    order = commerce.orders.create(
        customer_id=cust.id,
        items=[ss.CreateOrderItemInput(sku="SKU-EDGE", name="Edge Item", quantity=1, unit_price=40.0)],
        currency="USD",
    )
    pay = commerce.payments.create(order_id=order.id, amount=40.0, currency="USD", payment_method="credit_card")
    sel = json.loads(commerce.payments.route_card(json.dumps({"payment_id": pay.id, "action": "selected", "accounts": []})))
    assert sel["state"] == "unselected"
    exp = json.loads(commerce.payments.route_card(json.dumps({"payment_id": pay.id, "action": "expire", "accounts": []})))
    assert exp["state"] in ("expired", "retained")
    cancelled_pay = commerce.payments.cancel(pay.id)
    assert cancelled_pay.status.lower() == "cancelled"

    # 3. EDI Documents
    edi = commerce.edi_documents.create(
        document_type="850",
        direction="inbound",
        partner="ACME-EDI",
        reference="PO-850-001",
        payload="ISA*00*...",
    )
    assert commerce.edi_documents.get(edi.id) is not None
    assert len(commerce.edi_documents.list(document_type="850")) == 1
    ack = commerce.edi_documents.set_status(edi.id, "acknowledged")
    assert ack.status == "acknowledged"
    edi_sum = commerce.edi_documents.summary()
    assert edi_sum.total >= 1

    # 4. x402: intents, nonces, agent cards, credit ledger
    payer = "0x1111111111111111111111111111111111111111"
    payee = "0x2222222222222222222222222222222222222222"
    nonce = commerce.x402.get_next_nonce(payer)
    intent = commerce.x402.create_intent(
        payer_address=payer,
        payee_address=payee,
        amount=1_000_000,
        asset="usdc",
        network="set_chain",
        nonce=nonce,
    )
    assert commerce.x402.get_intent(intent.id) is not None
    assert len(commerce.x402.list_intents(payer_address=payer)) == 1

    card = commerce.x402.register_agent(
        name="Commerce Buyer Bot",
        wallet_address=payer,
        public_key="0x" + "ab" * 32,
        supported_networks=["set_chain"],
        supported_assets=["usdc"],
        a2a_skills=["buy"],
    )
    assert commerce.x402.get_agent(card.id) is not None
    assert commerce.x402.get_agent_by_wallet(payer) is not None
    verified = commerce.x402.verify_agent(card.id)
    assert verified.verified_at is not None
    assert len(commerce.x402.list_agents(wallet_address=payer)) == 1
    assert len(commerce.x402.discover_agents(network="set_chain", asset="usdc", skill="buy")) >= 1

    credit_tx = commerce.x402.credit_account(payer, 5_000_000, reason="Deposit")
    assert credit_tx.balance_after == 5_000_000
    assert commerce.x402.get_credit_balance(payer) == 5_000_000
    assert commerce.x402.get_credit_account(payer) is not None
    debit_tx = commerce.x402.debit_account(payer, 1_500_000, reason="Purchase")
    assert debit_tx.balance_after == 3_500_000
    assert len(commerce.x402.list_credit_transactions(payer_address=payer)) == 2


def test_python_agent_runtime_and_introspection_parity(tmp_path):
    import uuid
    from datetime import datetime, timezone
    import pytest

    commerce = ss.Commerce(str(tmp_path / "agent-introspect.db"))

    # 1. Backend, health check, metrics snapshot, calculate_cart_tax
    assert commerce.backend() == "sqlite"
    health = commerce.health_check()
    assert health.healthy is True
    assert health.database_reachable is True
    assert health.database_error is None
    assert health.backend == "sqlite"
    assert isinstance(health.checked_at, str)
    assert isinstance(health.metrics.orders_created, int)

    snap = commerce.metrics_snapshot()
    assert isinstance(snap.enabled, bool)
    assert isinstance(snap.red_global.requests, int)

    cart = commerce.carts.create(customer_email="py-tax@example.com", currency="USD")
    commerce.carts.add_item(
        cart.id,
        ss.AddCartItemInput(sku="PY-TAX-1", name="Widget", quantity=2, unit_price=25.0),
    )
    commerce.carts.set_shipping_address(
        cart.id,
        ss.CartAddress(
            first_name="Grace",
            last_name="Hopper",
            line1="100 Market St",
            city="San Francisco",
            state="CA",
            postal_code="94105",
            country="US",
        ),
    )
    tax = commerce.calculate_cart_tax(cart.id)
    assert tax.subtotal_exact in ("50", "50.0", "50.00")
    assert float(tax.total_exact) >= 50.0

    # 2. EconomicAgentRuntime: preview, promote, idempotent replay, approval gate, fail-closed
    agent = {
        "id": "agent:py-treasury",
        "principal_id": "operator:owner",
        "role": "payments",
        "tenant_id": "tenant:py",
        "store_id": "store:py",
        "capabilities": ["payments.create"],
    }
    authority = {
        "version": "py-authority-v1",
        "commands": {
            "payments.create": {
                "capability": "payments.create",
                "autonomous_up_to": {"amount": "20.00", "currency": "USD"},
                "approval_up_to": {"amount": "100.00", "currency": "USD"},
            }
        },
    }
    runtime = commerce.agent(json.dumps(agent), json.dumps(authority))
    identity = json.loads(runtime.identity)
    assert identity["id"] == "agent:py-treasury"
    assert identity["store_id"] == "store:py"

    now_iso = datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")
    pay_intent = {
        "intent_id": str(uuid.uuid4()),
        "idempotency_key": "py-intent-pay-1",
        "verb": "pay",
        "agent_id": agent["id"],
        "principal_id": agent["principal_id"],
        "tenant_id": agent["tenant_id"],
        "store_id": agent["store_id"],
        "commitment": {"amount": {"amount": "12.34", "currency": "USD"}},
        "payload": {"amount": "12.34", "currency": "USD", "payment_method": "credit_card"},
        "created_at": now_iso,
    }

    preview = json.loads(runtime.preview_intent(json.dumps(pay_intent)))
    assert preview["status"] == "previewed"
    assert commerce.payments.count() == 0

    applied = json.loads(runtime.apply_intent(json.dumps(pay_intent)))
    assert applied["status"] == "succeeded"
    assert applied["result"] is not None
    assert commerce.payments.count() == 1

    replay = json.loads(runtime.apply_intent(json.dumps(pay_intent)))
    assert replay["receipt_id"] == applied["receipt_id"]
    assert commerce.payments.count() == 1

    # Above autonomous_up_to requires approval
    over_autonomous = {
        **pay_intent,
        "intent_id": str(uuid.uuid4()),
        "idempotency_key": "py-intent-pay-approval",
        "commitment": {"amount": {"amount": "30.00", "currency": "USD"}},
        "payload": {"amount": "30.00", "currency": "USD", "payment_method": "credit_card"},
    }
    rejected = json.loads(runtime.preview_intent(json.dumps(over_autonomous)))
    assert rejected["status"] == "rejected"
    assert "policy.approval_required" in rejected["policy"]["reason_codes"]

    # Identity mismatch fails closed
    with pytest.raises(RuntimeError, match="identity does not match"):
        runtime.preview_intent(json.dumps({**pay_intent, "agent_id": "agent:impostor"}))

    # Unsupported verb fails closed
    quote_intent = {
        **pay_intent,
        "intent_id": str(uuid.uuid4()),
        "idempotency_key": "py-intent-quote-1",
        "verb": "quote",
        "commitment": None,
        "payload": {},
    }
    with pytest.raises(RuntimeError, match="no atomic governed execution mapping"):
        runtime.preview_intent(json.dumps(quote_intent))
