"""Tranche 5 parity tests: Lots, Serials, Vector, ERC-8004, Webhooks, KernelAudit, and x402."""

import hashlib
import json
import math
import struct
import uuid
from datetime import datetime, timedelta, timezone

import pytest
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

from stateset_embedded import (
    AddCartItemInput,
    CartAddress,
    Commerce,
    CreateLotInput,
    CreateOrderItemInput,
    CreateProductVariantInput,
    CreateSerialInput,
    X402QuotedItemInput,
)


def test_tranche5_lots_full_lifecycle():
    commerce = Commerce(":memory:")
    wh_a = commerce.warehouse.create_warehouse("WH-LOT-A", "Lot Warehouse A", "distribution")
    wh_b = commerce.warehouse.create_warehouse("WH-LOT-B", "Lot Warehouse B", "distribution")
    wh_a_id = int(wh_a.id)
    wh_b_id = int(wh_b.id)

    future_exp = (datetime.now(timezone.utc) + timedelta(days=90)).isoformat()
    past_exp = (datetime.now(timezone.utc) - timedelta(days=1)).isoformat()

    lot = commerce.lots.create_lot("SKU-LOT-5", "LOT-T5-001", 100.0, future_exp, wh_a_id)
    assert lot.lot_number == "LOT-T5-001"

    updated = commerce.lots.update(
        lot.id,
        notes="updated notes",
        cost_per_unit="13.25",
        attributes=json.dumps({"grade": "A"}),
    )
    assert updated.id == lot.id

    adj_tx = commerce.lots.adjust(
        lot.id,
        "20.5",
        "recount surplus",
        location_id=wh_a_id,
        performed_by="qa-bot",
    )
    assert adj_tx.quantity == "20.5"

    ref_order = str(uuid.uuid4())
    cons_tx = commerce.lots.consume(
        lot.id,
        "5.5",
        "order",
        ref_order,
        location_id=wh_a_id,
        performed_by="packer",
    )
    assert cons_tx.reference_id == ref_order

    res1 = commerce.lots.reserve(lot.id, "10", "order", str(uuid.uuid4()), expires_in_seconds=3600)
    assert res1
    commerce.lots.release_reservation(res1)

    res2 = commerce.lots.reserve(lot.id, "5", "order", str(uuid.uuid4()))
    confirm_tx = commerce.lots.confirm_reservation(res2)
    assert confirm_tx.lot_id == lot.id

    commerce.lots.reserve(lot.id, "2", "order", str(uuid.uuid4()), expires_in_seconds=-60)
    assert commerce.lots.release_expired_reservations() >= 1

    transfer_tx = commerce.lots.transfer(lot.id, "15", wh_a_id, wh_b_id, reason="rebalance")
    assert transfer_tx.to_location_id == wh_b_id

    locs = commerce.lots.get_locations(lot.id)
    assert len(locs) >= 2
    assert commerce.lots.get_quantity_at_location(lot.id, wh_b_id) == "15"

    child = commerce.lots.split(lot.id, "10", new_lot_number="LOT-T5-CHILD", reason="sample split")
    assert child.lot_number == "LOT-T5-CHILD"

    parents = commerce.lots.get_parents(child.id)
    assert len(parents) == 1
    assert parents[0].parent_lot_id == lot.id

    children = commerce.lots.get_children(lot.id)
    assert any(g.child_lot_id == child.id for g in children)

    traced = commerce.lots.trace(child.id)
    assert traced.lot.id == child.id

    src_a = commerce.lots.create_lot("SKU-MERGE", "LOT-M-A", 12.0, None, wh_a_id)
    src_b = commerce.lots.create_lot("SKU-MERGE", "LOT-M-B", 8.0, None, wh_a_id)
    merged = commerce.lots.merge([src_a.id, src_b.id], target_lot_number="LOT-M-TARGET", reason="consolidate")
    assert merged.lot_number == "LOT-M-TARGET"
    assert merged.quantity_produced == 20.0

    cert = commerce.lots.add_certificate(
        lot.id,
        "coa",
        certificate_number="COA-999",
        issued_by="Lab Corp",
        notes="passed",
    )
    assert cert.certificate_number == "COA-999"
    assert len(commerce.lots.get_certificates(lot.id)) == 1
    commerce.lots.delete_certificate(cert.id)
    assert len(commerce.lots.get_certificates(lot.id)) == 0

    assert len(commerce.lots.get_transactions(lot.id, 50)) >= 3

    commerce.lots.create_lot("SKU-OLD", "LOT-OLD", 5.0, past_exp)
    assert commerce.lots.expire_lots() >= 1

    batch = commerce.lots.create_batch(
        [
            CreateLotInput("SKU-B", "10", lot_number="LOT-BATCH-1"),
            CreateLotInput("SKU-B", "20", lot_number="LOT-BATCH-2"),
        ]
    )
    assert batch.success_count == 2
    fetched = commerce.lots.get_batch([l.id for l in batch.succeeded])
    assert len(fetched) == 2

    commerce.lots.delete(batch.succeeded[1].id)
    assert commerce.lots.get_lot(batch.succeeded[1].id) is None


def test_tranche5_serials_full_lifecycle():
    commerce = Commerce(":memory:")
    wh = commerce.warehouse.create_warehouse("WH-SER", "Serial Warehouse", "distribution")
    loc1 = commerce.warehouse.create_location(wh.id, "S-01", "pick")
    loc2 = commerce.warehouse.create_location(wh.id, "S-02", "bulk")
    loc1_id = int(loc1.id)
    loc2_id = int(loc2.id)
    customer = commerce.customers.create("serial-owner@example.com", "Ada", "Lovelace")
    lot = commerce.lots.create_lot("SKU-SER-5", "LOT-SER-1", 10.0)

    sn = commerce.serials.create(
        "SKU-SER-5",
        serial="SN-T5-001",
        lot_id=lot.id,
        lot_number=lot.lot_number,
        location_id=loc1_id,
        notes="unit 1",
    )
    assert sn.lot_id == lot.id

    bulk = commerce.serials.create_bulk(
        "SKU-SER-5",
        3,
        prefix="BLK-",
        lot_id=lot.id,
        lot_number=lot.lot_number,
        location_id=loc1_id,
    )
    assert len(bulk) == 3

    upd = commerce.serials.update(sn.id, notes="inspected", location_id=loc1_id)
    assert upd.id == sn.id

    in_svc = commerce.serials.change_status(sn.id, "in_service", notes="calibration")
    assert in_svc.status == "InService"
    back_avail = commerce.serials.change_status(sn.id, "available", notes="calibration complete")
    assert back_avail.status == "Available"
    activated = commerce.serials.activate(sn.id)
    assert activated.status == "Available"

    assert commerce.serials.quarantine_for_lot(lot.id, "batch hold") >= 4
    assert commerce.serials.release_quarantine_for_lot(lot.id) >= 4

    q_one = commerce.serials.quarantine(sn.id, "check")
    assert q_one.status == "Quarantined"
    rel_one = commerce.serials.release_quarantine(sn.id)
    assert rel_one.status == "Available"

    res1 = commerce.serials.reserve(sn.id, "order", str(uuid.uuid4()), reserved_by="agent", expires_in_seconds=600)
    got_res = commerce.serials.get_reservation(res1.id)
    assert got_res is not None and got_res.id == res1.id
    commerce.serials.release_reservation(res1.id)

    commerce.serials.reserve(bulk[0].id, "order", str(uuid.uuid4()), expires_in_seconds=-60)
    assert commerce.serials.release_expired_reservations() >= 1

    res3 = commerce.serials.reserve(bulk[1].id, "order", str(uuid.uuid4()))
    commerce.serials.confirm_reservation(res3.id)

    moved = commerce.serials.move_serial(sn.id, loc2_id, performed_by="forklift", notes="moved to bulk")
    assert moved.location_id == loc2_id
    assert commerce.serials.can_ship(sn.serial) is True

    valid = commerce.serials.validate(sn.serial)
    assert valid.is_valid is True
    assert valid.serial_id == sn.id

    looked_up = commerce.serials.lookup(sn.serial)
    assert looked_up is not None
    assert looked_up.serial.id == sn.id
    assert looked_up.lot is not None and looked_up.lot.id == lot.id

    shipped = commerce.serials.mark_shipped(sn.id, str(uuid.uuid4()))
    assert shipped.status == "Shipped"
    returned = commerce.serials.mark_returned(sn.id, str(uuid.uuid4()))
    assert returned.status == "Returned"
    commerce.serials.change_status(sn.id, "available", notes="restocked after return")

    owned = commerce.serials.transfer_ownership(sn.id, customer.id, "customer", notes="transferred")
    assert owned.owner_id == customer.id

    assert len(commerce.serials.get_for_lot(lot.id)) >= 4
    assert any(s.id == sn.id for s in commerce.serials.get_for_customer(customer.id))
    assert len(commerce.serials.get_history(sn.id, limit=20)) >= 3

    batch = commerce.serials.create_batch(
        [
            CreateSerialInput("SKU-SER-B", serial="SN-BATCH-1"),
            CreateSerialInput("SKU-SER-B", serial="SN-BATCH-2"),
        ]
    )
    assert batch.success_count == 2
    assert len(commerce.serials.get_batch([s.id for s in batch.succeeded])) == 2
    assert len(commerce.serials.get_batch_by_serial(["SN-BATCH-1", "SN-BATCH-2"])) == 2

    scrapped = commerce.serials.scrap(batch.succeeded[0].id, "damaged")
    assert scrapped.status == "Scrapped"

    commerce.serials.delete(batch.succeeded[1].id)
    assert commerce.serials.get(batch.succeeded[1].id) is None


def test_tranche5_vector_erc8004_events_and_signed_checkpoint():
    commerce = Commerce(":memory:")

    # ---- Vector (offline-safe surface) ----
    vector = commerce.vector("test-offline-key")
    assert callable(vector.embed)
    prod_id = str(uuid.uuid4())
    assert vector.is_indexed("product", prod_id) is False
    vector.unindex_product(prod_id)
    vector.unindex_customer(str(uuid.uuid4()))
    vector.unindex_order(str(uuid.uuid4()))
    vector.unindex_inventory_item("42")
    assert vector.search_products_by_embedding([0.1, 0.2, 0.3], 5) == []
    with pytest.raises(ValueError):
        vector.search_products_by_embedding([math.nan, 0.1])

    # ---- ERC-8004 (+9 methods) ----
    registry = "eip155:1:0x1111111111111111111111111111111111111111"
    agent_id = "agent-t5-1"
    commerce.erc8004.register_identity(registry, agent_id, "https://agents.example.com/t5-1")

    meta_bytes = b"stateset-erc8004-meta"
    commerce.erc8004.set_identity_metadata(registry, agent_id, "capability_doc", meta_bytes)
    assert commerce.erc8004.get_identity_metadata(registry, agent_id, "capability_doc") == meta_bytes
    commerce.erc8004.delete_identity_metadata(registry, agent_id, "capability_doc")
    assert commerce.erc8004.get_identity_metadata(registry, agent_id, "capability_doc") is None

    client_addr = "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    fb = commerce.erc8004.give_feedback(registry, agent_id, client_addr, "950", 2, tag1="speed")
    resp = commerce.erc8004.append_feedback_response(
        registry,
        agent_id,
        client_addr,
        fb.feedback_index,
        "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "https://agents.example.com/resp/1",
    )
    assert resp.feedback_index == fb.feedback_index
    assert commerce.erc8004.feedback_response_count(registry, agent_id, client_addr, fb.feedback_index) == "1"
    assert commerce.erc8004.feedback_clients(registry, agent_id) == [client_addr]
    assert commerce.erc8004.last_feedback_index(registry, agent_id, client_addr) == fb.feedback_index

    validator_addr = "0xcccccccccccccccccccccccccccccccccccccccc"
    req_hash = "0x" + "ab" * 32
    commerce.erc8004.request_validation(req_hash, registry, agent_id, validator_addr, "https://validators.example.com/req/1")
    assert commerce.erc8004.agent_validations(registry, agent_id) == [req_hash]
    assert commerce.erc8004.validator_requests(validator_addr) == [req_hash]

    # ---- Commerce webhooks & events (+4 methods) ----
    with pytest.raises(ValueError):
        commerce.register_webhook_strict("http://127.0.0.1:9999/hook", name="bad-local")
    assert commerce.try_register_webhook("http://127.0.0.1:9999/hook", name="bad-local-try") is None

    strict_id = commerce.register_webhook_strict(
        "https://example.com/webhooks/stateset",
        name="prod-hook",
        secret="whsec_test",
        event_types=["customer_created"],
    )
    assert strict_id
    try_id = commerce.try_register_webhook("https://example.com/webhooks/try", name="try-hook")
    assert try_id is not None
    assert commerce.webhook_deliveries(strict_id) == []

    sub = commerce.subscribe_events()
    emitted_cust_id = str(uuid.uuid4())
    event_json = json.dumps(
        {
            "type": "customer_created",
            "customer_id": emitted_cust_id,
            "email": "emitted@example.com",
            "timestamp": datetime.now(timezone.utc).isoformat(),
        }
    )
    commerce.emit_event(event_json)
    received_raw = sub.try_recv()
    assert received_raw is not None
    received = json.loads(received_raw)
    assert received["type"] == "customer_created"
    assert received["customer_id"] == emitted_cust_id

    with pytest.raises(ValueError):
        commerce.emit_event("not-valid-json")

    # ---- KernelAudit.signed_checkpoint (+1 method) ----
    with pytest.raises(ValueError):
        commerce.kernel_audit.signed_checkpoint("signer:1", "key:1", b"\x00" * 16)
    signed = json.loads(
        commerce.kernel_audit.signed_checkpoint("signer:ops", "ed25519:v1", bytes([7] * 32))
    )
    assert signed["signer_id"] == "signer:ops"
    assert signed["key_id"] == "ed25519:v1"
    assert signed["signature"]


def test_tranche5_x402_full_parity():
    commerce = Commerce(":memory:")

    # ---- Agent Cards (+8 methods) ----
    buyer = commerce.x402.register_agent(
        "Buyer Agent",
        "0x1111111111111111111111111111111111111111",
        "0x" + "11" * 32,
        supported_networks=["set_chain"],
        supported_assets=["usdc"],
        a2a_skills=["buy"],
    )
    seller = commerce.x402.register_agent(
        "Seller Agent",
        "0x2222222222222222222222222222222222222222",
        "0x" + "22" * 32,
        supported_networks=["set_chain"],
        supported_assets=["usdc"],
        a2a_skills=["sell", "quote"],
    )
    temp = commerce.x402.register_agent(
        "Temp Agent",
        "0x3333333333333333333333333333333333333333",
        "0x" + "33" * 32,
    )

    updated_seller = commerce.x402.update_agent(
        seller.id,
        description="Updated seller agent",
        merchant_name="Acme Agent Store",
    )
    assert updated_seller.merchant_name == "Acme Agent Store"
    assert commerce.x402.count_agents() == 3
    assert len(commerce.x402.active_agents()) == 3

    verified = commerce.x402.verify_agent(seller.id)
    assert verified.trust_level == "verified"
    assert any(a.id == seller.id for a in commerce.x402.verified_agents())
    assert any(a.id == seller.id for a in commerce.x402.agents_by_trust_level("verified"))

    suspended = commerce.x402.suspend_agent(temp.id, "policy audit")
    assert suspended.active is False
    assert suspended.suspension_reason == "policy audit"
    reactivated = commerce.x402.reactivate_agent(temp.id)
    assert reactivated.active is True

    commerce.x402.delete_agent(temp.id)
    assert commerce.x402.get_agent(temp.id) is None

    # ---- Payment Intent Lifecycle, Queries & Convenience (+17 methods) ----
    cust = commerce.customers.create("buyer-agent@example.com", "Buyer", "Agent")
    prod = commerce.products.create(
        "Autonomous Widget",
        variants=[CreateProductVariantInput("WIDGET-X", 5.0)],
    )
    commerce.products.activate(prod.id)
    order = commerce.orders.create(
        cust.id,
        [CreateOrderItemInput(sku="WIDGET-X", name="Autonomous Widget", quantity=1, unit_price=5.0, product_id=prod.id)],
        currency="USD",
    )
    order_id = order.id

    cart = commerce.carts.create(customer_email="buyer-agent@example.com", currency="USD")
    commerce.carts.add_item(cart.id, AddCartItemInput("WIDGET-CART", "Autonomous Cart Widget", 1, 12.50))
    cart_id = cart.id
    cart_intent = commerce.x402.create_cart_payment(
        cart_id,
        buyer.wallet_address,
        seller.wallet_address,
        "12.50",
        network="set_chain",
        asset="usdc",
    )
    assert cart_intent.cart_id == cart_id
    assert cart_intent.amount_decimal_exact == "12.50"

    active_for_cart = commerce.x402.active_intent_for_cart(cart_id)
    assert active_for_cart is not None and active_for_cart.id == cart_intent.id
    assert len(commerce.x402.intents_for_cart(cart_id)) == 1

    order_intent = commerce.x402.create_intent(
        buyer.wallet_address,
        seller.wallet_address,
        5000000,
        order_id=order_id,
        signature_scheme="ed25519",
    )
    assert len(commerce.x402.intents_for_order(order_id)) == 1
    assert commerce.x402.count_intents() >= 2
    assert len(commerce.x402.pending_intents()) >= 2
    assert len(commerce.x402.intents_by_status("created")) >= 2
    assert commerce.x402.has_valid_signature(order_intent.id) is False
    assert commerce.x402.is_ready_for_settlement(order_intent.id) is False

    ed_priv = Ed25519PrivateKey.generate()
    ed_pub_hex = "0x" + ed_priv.public_key().public_bytes_raw().hex()
    h = hashlib.sha256()
    h.update(b"X402_PAYMENT_V1")
    h.update(order_intent.payer_address.encode())
    h.update(order_intent.payee_address.encode())
    h.update(struct.pack(">Q", order_intent.amount))
    h.update(order_intent.asset.lower().encode())
    h.update(order_intent.network.encode())
    h.update(struct.pack(">Q", order_intent.chain_id))
    h.update(struct.pack(">Q", order_intent.valid_until))
    h.update(struct.pack(">Q", order_intent.nonce))
    h.update(b"\x00\x00")
    signing_hash_bytes = h.digest()
    raw_sig = ed_priv.sign(signing_hash_bytes)
    sig_hex = "0x" + raw_sig.hex()

    signed = commerce.x402.sign_intent(order_intent.id, sig_hex, ed_pub_hex, signature_scheme="ed25519")
    assert signed.status == "signed"
    assert commerce.x402.has_valid_signature(signed.id) is True
    assert commerce.x402.is_ready_for_settlement(signed.id) is True
    assert any(i.id == signed.id for i in commerce.x402.signed_intents())

    batch_id = str(uuid.uuid4())
    seq_intent = commerce.x402.mark_sequenced(signed.id, 42, batch_id)
    assert seq_intent.sequence_number == 42
    assert seq_intent.batch_id == batch_id

    lh = hashlib.sha256()
    lh.update(uuid.UUID(seq_intent.id).bytes)
    lh.update(struct.pack(">Q", seq_intent.sequence_number))
    lh.update(seq_intent.payer_address.encode())
    lh.update(seq_intent.payee_address.encode())
    lh.update(struct.pack(">Q", seq_intent.amount))
    lh.update(seq_intent.asset.lower().encode())
    lh.update(seq_intent.network.encode())
    lh.update(struct.pack(">Q", seq_intent.chain_id))
    lh.update(struct.pack(">Q", seq_intent.nonce))
    lh.update(struct.pack(">Q", seq_intent.valid_until))
    lh.update(signing_hash_bytes)
    lh.update(b"ed25519")
    lh.update(b"\x01")
    lh.update(struct.pack(">Q", len(raw_sig)))
    lh.update(raw_sig)
    lh.update(b"\x00")
    merkle_root = "0x" + lh.hexdigest()

    batched = commerce.x402.mark_batched(signed.id, merkle_root, [], 0, 1)
    assert batched.batch_merkle_root == merkle_root

    settled = commerce.x402.mark_settled(signed.id, "0x" + "ee" * 32, 12345)
    assert settled.status == "settled"
    assert any(i.id == settled.id for i in commerce.x402.settled_intents())

    to_fail = commerce.x402.create_intent(buyer.wallet_address, seller.wallet_address, 1000)
    assert commerce.x402.mark_failed(to_fail.id, "insufficient funds").status == "failed"

    to_expire = commerce.x402.create_intent(buyer.wallet_address, seller.wallet_address, 1000)
    assert commerce.x402.mark_expired(to_expire.id).status == "expired"

    to_cancel = commerce.x402.create_intent(buyer.wallet_address, seller.wallet_address, 1000)
    assert commerce.x402.cancel_intent(to_cancel.id).status == "cancelled"

    assert isinstance(commerce.x402.expire_stale_intents(), int)

    # ---- A2A Quotes (+6 methods) ----
    quote_items = [
        X402QuotedItemInput(
            1,
            "Autonomous Widget",
            2,
            "25.00",
            "50.00",
            sku="WIDGET-X",
            availability="in_stock",
            lead_time_days=2,
        )
    ]
    quote = commerce.x402.create_quote(
        buyer.id,
        seller.id,
        quote_items,
        "50.00",
        "60.00",
        (datetime.now(timezone.utc) + timedelta(days=1)).isoformat(),
        tax_amount="4.00",
        shipping_amount="6.00",
        currency="USD",
        payment_network="set_chain",
        payment_asset="usdc",
        shipping_address=CartAddress("Ada", "Lovelace", "100 Main St", "San Francisco", "94105", "US", state="CA"),
        notes="RFQ response",
    )
    assert quote.total == "60.00"
    assert commerce.x402.get_quote(quote.id).id == quote.id
    assert commerce.x402.get_quote_by_number(quote.quote_number).id == quote.id
    assert commerce.x402.update_quote_status(quote.id, "quoted").status == "quoted"
    assert commerce.x402.update_quote_status(quote.id, "accepted").status == "accepted"
    assert len(commerce.x402.list_quotes(buyer_agent_id=buyer.id)) == 1
    assert commerce.x402.count_quotes(seller_agent_id=seller.id) == 1

    # ---- A2A Purchases (+8 methods) ----
    purchase = commerce.x402.create_purchase(
        buyer.id,
        seller.id,
        quote_items,
        "60.00",
        quote_id=quote.id,
        payment_intent_id=settled.id,
        currency="USD",
        fulfillment_type="shipping",
    )
    assert purchase.total == "60.00"
    assert commerce.x402.get_purchase(purchase.id).id == purchase.id
    assert commerce.x402.get_purchase_by_number(purchase.purchase_number).id == purchase.id
    assert commerce.x402.update_purchase_status(purchase.id, "payment_pending").status == "payment_pending"
    assert commerce.x402.update_purchase_status(purchase.id, "paid").status == "paid"
    assert commerce.x402.update_purchase_status(purchase.id, "fulfilling").status == "fulfilling"
    assert commerce.x402.update_purchase_status(purchase.id, "shipped").status == "shipped"
    assert commerce.x402.link_purchase_to_order(purchase.id, order_id).order_id == order_id

    confirmed = commerce.x402.confirm_delivery(purchase.id, "0x" + "ff" * 32, rating=5, feedback="fast delivery")
    assert confirmed.status == "completed"
    assert confirmed.buyer_rating == 5
    assert confirmed.buyer_feedback == "fast delivery"
    assert len(commerce.x402.list_purchases(buyer_agent_id=buyer.id)) == 1
    assert commerce.x402.count_purchases(seller_agent_id=seller.id) == 1

    # ---- Credit Ledger (+2 methods) ----
    acct = commerce.x402.get_or_create_credit_account(buyer.wallet_address)
    assert acct.balance == 0
    cred_tx = commerce.x402.adjust_credit_balance(buyer.wallet_address, "credit", 100000, reason="topup")
    assert cred_tx.balance_after == 100000
    deb_tx = commerce.x402.adjust_credit_balance(buyer.wallet_address, "debit", 25000, reason="usage")
    assert deb_tx.balance_after == 75000

    # ---- A2A Credit Terms (+6 methods) ----
    tenant_id = "tenant-t5"
    terms = commerce.x402.create_credit_terms(
        tenant_id,
        seller.id,
        buyer.id,
        "5000.00",
        currency="USDC",
        payment_terms="net_30",
        min_trust_tier="verified",
    )
    assert terms.credit_limit == "5000.00"
    assert commerce.x402.get_credit_terms(tenant_id, terms.id).id == terms.id
    assert len(commerce.x402.list_credit_terms(tenant_id)) == 1

    charged = commerce.x402.charge_credit_terms(tenant_id, terms.id, "1250.50", reference_id=purchase.id, notes="invoice charge")
    assert charged.terms.outstanding_balance == "1250.50"
    assert charged.terms.available_credit == "3749.50"

    paid_back = commerce.x402.record_credit_terms_payment(tenant_id, terms.id, "250.50", reference_id="pay-1", notes="partial repayment")
    assert paid_back.terms.outstanding_balance == "1000.00"
    assert paid_back.terms.available_credit == "4000.00"
    assert len(commerce.x402.list_credit_terms_entries(tenant_id, terms.id)) == 2

    # ---- A2A Agent Messaging (+5 methods) ----
    msg1 = commerce.x402.send_agent_message(
        tenant_id,
        buyer.id,
        seller.id,
        "quote.request",
        json.dumps({"sku": "WIDGET-X", "qty": 2}),
        max_attempts=3,
    )
    assert msg1.message_type == "quote.request"
    assert commerce.x402.get_agent_message(tenant_id, msg1.id).id == msg1.id

    acked = commerce.x402.acknowledge_agent_message(tenant_id, msg1.id)
    assert acked.acknowledged_at is not None

    msg2 = commerce.x402.send_agent_message(
        tenant_id,
        seller.id,
        buyer.id,
        "quote.offer",
        json.dumps({"price": "60.00"}),
        conversation_id=msg1.conversation_id,
    )
    failed = commerce.x402.fail_agent_message(tenant_id, msg2.id, "endpoint timeout")
    assert failed.error == "endpoint timeout"
    assert len(commerce.x402.list_agent_messages(tenant_id, conversation_id=msg1.conversation_id)) == 2
