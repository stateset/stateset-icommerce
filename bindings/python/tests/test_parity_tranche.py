import json
import pytest
from stateset_embedded import Commerce, CreateGlAccountInput, CreateInvoiceItemInput


def test_inventory_parity_tranche():
    commerce = Commerce(":memory:")
    created = commerce.inventory.create_item(
        sku="PY-PARITY-1",
        name="Python Parity Widget",
        initial_quantity=25.0,
        reorder_point=30.0,
    )

    by_id = commerce.inventory.get_item(created.id)
    assert by_id is not None and by_id.sku == "PY-PARITY-1"

    by_sku = commerce.inventory.get_item_by_sku("PY-PARITY-1")
    assert by_sku is not None and by_sku.id == created.id

    listed = commerce.inventory.list(sku="PY-PARITY-1", is_active=True, limit=10)
    assert len(listed) == 1

    assert commerce.inventory.has_stock("PY-PARITY-1", "25") is True
    assert commerce.inventory.has_stock("PY-PARITY-1", "25.01") is False

    tx = commerce.inventory.adjust_at_location("PY-PARITY-1", 1, "5.50", "cycle recount")
    assert tx.item_id == created.id
    assert tx.location_id == 1
    assert tx.quantity == "5.50"

    txs = commerce.inventory.get_transactions(created.id, limit=10)
    assert len(txs) >= 1

    assert isinstance(commerce.inventory.get_reorder_needed(), list)

    res = commerce.inventory.reserve("PY-PARITY-1", 2.0, "order", "ord-py-1", 1)
    fetched = commerce.inventory.get_reservation(res.id)
    assert fetched is not None and fetched.id == res.id

    by_ref = commerce.inventory.list_reservations_by_reference("order", "ord-py-1")
    assert len(by_ref) == 1 and by_ref[0].id == res.id

    expired = commerce.inventory.expire_reservations("2099-01-01T00:00:00Z", 100)
    assert expired == 1


def test_invoices_parity_tranche():
    commerce = Commerce(":memory:")
    customer = commerce.customers.create(
        email="py-inv-parity@example.com",
        first_name="Grace",
        last_name="Hopper",
    )

    inv = commerce.invoices.create(
        customer_id=customer.id,
        billing_email=customer.email,
        items=[CreateInvoiceItemInput("Consulting hours", 2.0, 150.25, sku="SVC-1")],
    )

    by_num = commerce.invoices.get_by_number(inv.invoice_number)
    assert by_num is not None and by_num.id == inv.id

    updated = commerce.invoices.update(inv.id, notes="Net 30", po_number="PO-99", shipping_amount="12.50")
    assert updated.id == inv.id

    added = commerce.invoices.add_item(
        inv.id, CreateInvoiceItemInput("Support retainer", 1.0, 50.0, sku="SVC-2")
    )
    assert added.line_total == "50" or added.line_total == "50.00" or float(added.line_total) == 50.0

    updated_item = commerce.invoices.update_item(
        added.id, CreateInvoiceItemInput("Support retainer (priority)", 2.0, 50.0, sku="SVC-2")
    )
    assert float(updated_item.line_total) == 100.0

    assert len(commerce.invoices.get_items(inv.id)) == 2
    commerce.invoices.remove_item(added.id)
    assert len(commerce.invoices.get_items(inv.id)) == 1

    recalc = commerce.invoices.recalculate(inv.id)
    assert recalc.subtotal_exact == "300.50"

    assert len(commerce.invoices.for_customer(customer.id)) == 1
    assert commerce.invoices.for_order("00000000-0000-0000-0000-000000000001") == []

    commerce.invoices.send(inv.id)
    viewed = commerce.invoices.mark_viewed(inv.id)
    assert viewed.status == "viewed"

    bal = commerce.invoices.customer_balance(customer.id)
    assert isinstance(bal, str) and float(bal) > 0

    disputed = commerce.invoices.dispute(inv.id)
    assert disputed.status == "disputed"

    inv2 = commerce.invoices.create(
        customer_id=customer.id,
        items=[CreateInvoiceItemInput("Bad debt test", 1.0, 25.0)],
    )
    commerce.invoices.send(inv2.id)
    written_off = commerce.invoices.write_off(inv2.id)
    assert written_off.status == "written_off"


def test_gl_and_payments_parity_tranche():
    commerce = Commerce(":memory:")
    commerce.general_ledger.initialize_chart_of_accounts()

    batch = commerce.general_ledger.create_accounts_batch(
        [
            CreateGlAccountInput("1020", "Stripe Clearing", "asset", currency="USD"),
            CreateGlAccountInput("5200", "Payment Fees", "expense", currency="USD"),
        ]
    )
    assert batch.success_count == 2
    assert batch.failure_count == 0

    fetched = commerce.general_ledger.get_accounts_batch([a.id for a in batch.succeeded])
    assert len(fetched) == 2

    updated = commerce.general_ledger.update_account(
        batch.succeeded[0].id, name="Stripe Clearing USD", description="Processor clearing"
    )
    assert updated.name == "Stripe Clearing USD"

    temp = commerce.general_ledger.create_account("9999", "Temp Unused", "expense")
    commerce.general_ledger.delete_account(temp.id)
    assert commerce.general_ledger.get_account(temp.id) is None

    hierarchy = commerce.general_ledger.get_account_hierarchy()
    assert len(hierarchy) >= 2

    period = commerce.general_ledger.create_period("2026-12", 2026, 12, "2026-12-01", "2026-12-31")
    commerce.general_ledger.open_period(period.id)

    assert commerce.general_ledger.get_current_period() is not None
    for_date = commerce.general_ledger.get_period_for_date("2026-12-15")
    assert for_date is not None and for_date.id == period.id

    from stateset_embedded import CreateJournalEntryLineInput

    accounts = commerce.general_ledger.list_accounts()
    rev = next(
        (a for a in accounts if a.account_number.startswith("4") and a.account_number != "4000"),
        None,
    )
    assert rev is not None

    je = commerce.general_ledger.create_journal_entry_as(
        "2026-12-15",
        "Python parity posting",
        [
            CreateJournalEntryLineInput(batch.succeeded[0].id, debit_amount=97.10),
            CreateJournalEntryLineInput(batch.succeeded[1].id, debit_amount=2.90),
            CreateJournalEntryLineInput(rev.id, credit_amount=100.00),
        ],
        "system:py-parity",
        auto_post=True,
    )

    by_num = commerce.general_ledger.get_journal_entry_by_number(je.entry_number)
    assert by_num is not None and by_num.id == je.id

    lines = commerce.general_ledger.get_journal_entry_lines(je.id)
    assert len(lines) == 3

    txs = commerce.general_ledger.get_account_transactions(batch.succeeded[0].id, limit=10)
    assert len(txs) == 1
    assert txs[0].debit_amount == "97.10" or float(txs[0].debit_amount) == pytest.approx(97.10)

    for method in (
        "auto_post_invoice",
        "auto_post_payment_received",
        "auto_post_bill",
        "auto_post_bill_payment",
        "auto_post_inventory_cost",
        "auto_post_credit_memo",
        "auto_post_write_off",
    ):
        assert callable(getattr(commerce.general_ledger, method))

    payment = commerce.payments.create_exact(
        "100.00",
        currency="USD",
        payment_method="credit_card",
        idempotency_key="py_idem_123",
        external_id="pi_py_parity_123",
    )
    assert payment.external_id == "pi_py_parity_123"

    found = commerce.payments.get_by_external_id("pi_py_parity_123")
    assert found is not None and found.id == payment.id

    completed = commerce.payments.complete(payment.id)
    assert completed.status == "completed"

    disputed = commerce.payments.update(
        payment.id,
        status="disputed",
        metadata=json.dumps({"dispute_id": "dp_py_123"}),
    )
    assert disputed.status == "disputed"

    closed_entry = commerce.general_ledger.run_period_close(period.id, "auditor@example.com")
    assert closed_entry.id
