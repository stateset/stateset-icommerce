"""Exercise native audit export and the shared offline-verifier contract."""
import json
from datetime import datetime, timezone
from pathlib import Path
from uuid import uuid4

import pytest
from stateset_embedded import Commerce, KernelAudit


VECTORS = json.loads((Path(__file__).resolve().parents[2] / "test-vectors/audit-bundle-v1.json").read_text())


@pytest.mark.parametrize("vector", VECTORS["cases"], ids=lambda case: case["id"])
def test_native_audit_conformance(vector):
    encoded = json.dumps(vector["bundle"])
    if vector["expected"] == "error":
        with pytest.raises(ValueError):
            KernelAudit.verify_bundle(encoded)
    else:
        assert json.loads(KernelAudit.verify_bundle(encoded))["valid"] == (vector["expected"] == "valid")


def test_exports_real_governed_receipt_and_rejects_tampering():
    commerce = Commerce(":memory:")
    audit = commerce.kernel_audit
    assert json.loads(audit.verify_chain())["entries"] == 0
    policy = {
        "version": "audit-test", "trusted_authority_keys": {},
        "commands": {"payments.create": {
            "required_capabilities": ["payments.create"], "requires_approval": False,
            "requires_tenant": True, "requires_store": True,
            "allowed_tenant_ids": ["tenant:test"], "allowed_store_ids": ["store:test"],
            "requires_agent_delegation": True, "requires_signed_authority": False,
        }},
    }
    command = {
        "contract_version": "1.0", "command_id": str(uuid4()), "idempotency_key": str(uuid4()),
        "command_type": "payments.create", "store_id": "store:test", "policy_version": "audit-test",
        "principal": {"id": "agent:audit", "kind": "agent", "tenant_id": "tenant:test",
                      "delegated_by": "operator:test", "capabilities": ["payments.create"]},
        "payload": {"amount": "12.34", "currency": "USD", "payment_method": "credit_card"},
        "mode": "apply", "issued_at": datetime.now(timezone.utc).isoformat(),
    }
    receipt = json.loads(commerce.execute_kernel_command(json.dumps(command), json.dumps(policy)))
    assert receipt["status"] == "succeeded"
    encoded = audit.export_bundle()
    bundle = json.loads(encoded)
    assert len(bundle["entries"]) == 1
    assert bundle["entries"][0]["receipt"]["receipt_id"] == receipt["receipt_id"]
    assert bundle["entries"][0]["receipt"]["result"]["amount"] == "12.34"
    assert audit.verify_checkpoint(audit.checkpoint())
    assert json.loads(KernelAudit.verify_bundle(encoded))["valid"]
    bundle["entries"][0]["receipt"]["result"]["amount"] = "12.35"
    assert not json.loads(KernelAudit.verify_bundle(json.dumps(bundle)))["valid"]
