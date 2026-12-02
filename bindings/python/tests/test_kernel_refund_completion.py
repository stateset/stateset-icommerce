"""Real Python binding parity for governed refund settlement and replay."""
import json
from datetime import datetime, timezone
from uuid import uuid4

from stateset_embedded import Commerce


def test_governed_refund_preview_replay_and_exact_balance(tmp_path):
    path = str(tmp_path / "refund.db")
    commerce = Commerce(path)
    types = ["payments.create", "payments.complete", "payments.create_refund", "payments.complete_refund"]
    policy = {"version": "refund-v1", "trusted_authority_keys": {}, "commands": {
        name: {"required_capabilities": [name], "requires_approval": False,
               "requires_tenant": True, "requires_store": True,
               "requires_agent_delegation": True, "requires_signed_authority": False}
        for name in types
    }}

    def envelope(name, payload, mode="apply"):
        return {"contract_version": "1.0", "command_id": str(uuid4()),
                "idempotency_key": str(uuid4()), "command_type": name,
                "principal": {"id": "agent:refund", "kind": "agent", "tenant_id": "tenant:test",
                              "delegated_by": "operator:test", "capabilities": types},
                "store_id": "store:test", "policy_version": "refund-v1", "mode": mode,
                "payload": payload, "issued_at": datetime.now(timezone.utc).isoformat()}

    def execute(command):
        return json.loads(commerce.execute_kernel_command(json.dumps(command), json.dumps(policy)))

    payment = execute(envelope("payments.create", {"amount": "9007199254740993.25", "currency": "USD",
                                                  "payment_method": "credit_card"}))["result"]
    assert execute(envelope("payments.complete", {"payment_id": payment["id"]}))["status"] == "succeeded"
    refund = execute(envelope("payments.create_refund", {"payment_id": payment["id"], "amount": "0.10"}))["result"]
    command = envelope("payments.complete_refund", {"refund_id": refund["id"]}, "preview")
    preview = execute(command)
    assert preview["status"] == "previewed"
    assert preview["event_ids"] == []
    command["mode"] = "apply"
    command["command_id"] = str(uuid4())
    settled = execute(command)
    assert settled["status"] == "succeeded"
    assert settled["result"]["amount"] == "0.10"
    assert settled["audit_hash"]
    assert len(settled["event_ids"]) == 1

    # Reopen through a second native handle and replay the exact durable command.
    commerce = Commerce(path)
    command["command_id"] = str(uuid4())
    assert execute(command)["receipt_id"] == settled["receipt_id"]
    rest = execute(envelope("payments.create_refund", {"payment_id": payment["id"], "amount": "9007199254740993.15"}))
    assert rest["status"] == "succeeded"
    assert execute(envelope("payments.complete_refund", {"refund_id": rest["result"]["id"]}))["status"] == "succeeded"
    excess = execute(envelope("payments.create_refund", {"payment_id": payment["id"], "amount": "0.01"}))
    assert excess["status"] == "rejected"
    assert json.loads(commerce.kernel_audit.verify_chain())["valid"]
