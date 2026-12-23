"""End-to-end tests for Python Approvals and Outbox operator APIs."""

import json
from datetime import datetime, timedelta, timezone
from decimal import Decimal

import pytest

from stateset_embedded import Commerce


def test_python_approvals_and_outbox_lifecycle():
    commerce = Commerce(":memory:")
    expires_at = (datetime.now(timezone.utc) + timedelta(hours=2)).isoformat().replace("+00:00", "Z")

    created = commerce.approvals.create(
        command_type="payments.create_refund",
        idempotency_key="py-approval-1",
        requested_by="agent:refund-bot",
        tenant_id="tenant:acme",
        store_id="store:prod",
        scope="payments.create_refund",
        reason="Damaged item",
        amount=Decimal("149.99"),
        currency="USD",
        payload_summary_json=json.dumps({"order_id": "ord-py-1"}),
        expires_at=expires_at,
    )
    assert created.status == "pending"
    assert created.amount_exact == "149.99"
    assert created.currency == "USD"

    fetched = commerce.approvals.get_by_idempotency_key("py-approval-1")
    assert fetched is not None
    assert fetched.id == created.id

    # Self-approval must fail closed
    with pytest.raises(ValueError):
        commerce.approvals.approve(created.id, "agent:refund-bot", "self")

    # Operator approves -> evidence minted
    approved = commerce.approvals.approve(created.id, "operator:alice", "Verified return")
    assert approved.status == "approved"
    assert approved.decided_by == "operator:alice"

    evidence = json.loads(commerce.approvals.evidence_for(created.id))
    assert evidence["approval_id"] == created.id
    assert evidence["approved_by"] == "operator:alice"
    assert evidence["idempotency_key"] == "py-approval-1"

    listed = commerce.approvals.list(status="approved", limit=10)
    assert len(listed) == 1
    assert listed[0].id == created.id

    # Outbox received kernel.approval.created + kernel.approval.approved atomically
    health_before = commerce.outbox.delivery_health()
    assert health_before.ready >= 2
    assert health_before.dead_lettered == 0

    claimed = commerce.outbox.claim_pending("worker-py-1", limit=1, lease_seconds=30)
    assert len(claimed) == 1
    assert claimed[0].lease_owner is not None

    # Record failure at max_attempts=1 -> dead-lettered
    assert commerce.outbox.record_failure_by(
        claimed[0].id, claimed[0].lease_owner, "downstream 503", 0, 1
    ) is True
    dead = commerce.outbox.dead_letters(limit=10)
    assert len(dead) == 1
    assert dead[0].id == claimed[0].id
    assert dead[0].last_error == "downstream 503"

    # Redrive dead letter and publish cleanly
    assert commerce.outbox.redrive_dead_letter(dead[0].id, reset_attempts=True) is True
    assert len(commerce.outbox.dead_letters(limit=10)) == 0

    reclaimed = commerce.outbox.claim_pending("worker-py-2", limit=10, lease_seconds=30)
    assert len(reclaimed) >= 2
    for ev in reclaimed:
        assert ev.lease_owner is not None
        assert commerce.outbox.mark_published_by(ev.id, ev.lease_owner) is True

    health_after = commerce.outbox.delivery_health()
    assert health_after.ready == 0
    assert health_after.dead_lettered == 0
    assert health_after.published >= 2
