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


def test_pq_finality_and_cnsa2_mlkem1024_golden_vectors():
    vectors_dir = Path(__file__).resolve().parents[2] / "test-vectors"

    # 1. Dual-family PQ hard finality verification + durable SQLite anchoring
    pq_vec = json.loads((vectors_dir / "pq-finality-dual-family-v1.json").read_text())
    verdict = json.loads(
        KernelAudit.verify_pq_finality_checkpoint(
            json.dumps(pq_vec["checkpoint"]),
            json.dumps(pq_vec["policy"]),
        )
    )
    assert verdict["finalized"] is True
    assert verdict["checkpoint_sha384"] == pq_vec["expected_checkpoint_sha384"]
    assert verdict["verified_families"] == ["hash-based", "module-lattice"]

    commerce = Commerce(":memory:")
    audit = commerce.kernel_audit
    anchored = json.loads(
        audit.anchor_pq_finality_checkpoint(
            json.dumps(pq_vec["checkpoint"]),
            json.dumps(pq_vec["policy"]),
            pq_vec["expected_checkpoint_sha384"],
            True,
        )
    )
    assert anchored["anchored"] is True
    assert anchored["idempotent_replay"] is False
    listed = json.loads(audit.list_pq_finality_checkpoints(10))
    assert listed["finalized_epoch"] == 1
    assert listed["finalized_sequence"] == 100

    # 2. CNSA 2.0 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM golden vector & roundtrip
    kem_vec = json.loads((vectors_dir / "cnsa2-mlkem1024-payload-v1.json").read_text())
    decrypted = json.loads(
        KernelAudit.decrypt_payload_cnsa2(
            json.dumps(kem_vec["payload_encrypted"]),
            kem_vec["expected_payload_aad_hex"],
            kem_vec["recipient"]["kid"],
            kem_vec["recipient"]["pq_seed_hex"],
            kem_vec["expected_payload_plain_hash_hex"],
        )
    )
    assert decrypted == kem_vec["plaintext_payload"]

    kp = json.loads(KernelAudit.generate_mlkem1024_keypair(55))
    assert kp["algorithm"] == "mlkem1024"
    enc = json.loads(
        KernelAudit.encrypt_payload_cnsa2(
            json.dumps({"order_id": "ORD-PY-1024", "total": "77.00"}),
            json.dumps(kem_vec["aad_params"]),
            json.dumps([
                {"kid": 55, "algorithm": "mlkem1024", "pq_public_key_hex": kp["pq_public_key_hex"]}
            ]),
        )
    )
    assert enc["profile"] == "cnsa-2.0"
    assert enc["payload_encrypted"]["hpke"]["kdf"] == "HKDF-SHA384"
    rt = json.loads(
        KernelAudit.decrypt_payload_cnsa2(
            json.dumps(enc["payload_encrypted"]),
            enc["payload_aad_hex"],
            55,
            kp["pq_seed_hex"],
            enc["payload_plain_hash_hex"],
        )
    )
    assert rt["order_id"] == "ORD-PY-1024"


def test_python_signed_checkpoint_ed25519_hex():
    commerce = Commerce(":memory:")
    envelope = json.loads(
        commerce.kernel_audit.signed_checkpoint_ed25519_hex(
            "operator:py-ed", "ed-key-1", "42" * 32
        )
    )
    assert len(envelope["public_key_hex"]) == 64
    assert envelope["signed_checkpoint"]["signer_id"] == "operator:py-ed"
    assert envelope["signed_checkpoint"]["key_id"] == "ed-key-1"

