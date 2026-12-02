"""Python binding tests for native durable kernel economic budgets & commitment listing."""
import json
import uuid
from datetime import datetime, timedelta, timezone

from stateset_embedded import Commerce


def test_python_native_economic_budget_lifecycle_and_inspection(tmp_path):
    commerce = Commerce(str(tmp_path / "kernel-budgets.db"))
    now = datetime.now(timezone.utc)
    budget_def = {
        "budget_id": "budget:py-agent-1",
        "principal_id": "agent:py-buyer",
        "tenant_id": "tenant:py",
        "store_id": "store:py",
        "limit": {"amount": "100.00", "currency": "USD"},
        "valid_from": (now - timedelta(minutes=5)).isoformat(),
        "expires_at": (now + timedelta(days=7)).isoformat(),
    }

    provisioned = json.loads(commerce.provision_economic_budget(json.dumps(budget_def)))
    assert provisioned["budget"]["budget_id"] == "budget:py-agent-1"
    assert provisioned["committed"]["amount"] == "0"
    assert provisioned["available"]["amount"] == "100.00"

    # Idempotent re-provisioning succeeds with identical definition
    provisioned_again = json.loads(commerce.provision_economic_budget(json.dumps(budget_def)))
    assert provisioned_again["budget"]["budget_id"] == "budget:py-agent-1"

    policy = {
        "version": "py-budget-v1",
        "trusted_authority_keys": {},
        "commands": {
            "payments.create": {
                "required_capabilities": ["payments.create"],
                "requires_approval": False,
                "requires_tenant": True,
                "requires_store": True,
                "allowed_tenant_ids": ["tenant:py"],
                "allowed_store_ids": ["store:py"],
                "requires_agent_delegation": True,
                "requires_signed_authority": False,
            }
        },
    }

    def pay_cmd(idem_key: str, amount: str, mode: str = "apply"):
        return {
            "contract_version": "1.0",
            "command_id": str(uuid.uuid4()),
            "idempotency_key": idem_key,
            "command_type": "payments.create",
            "store_id": "store:py",
            "policy_version": "py-budget-v1",
            "principal": {
                "id": "agent:py-buyer",
                "kind": "agent",
                "tenant_id": "tenant:py",
                "delegated_by": "operator:py-owner",
                "capabilities": ["payments.create"],
            },
            "commitment": {
                "budget_id": "budget:py-agent-1",
                "amount": {"amount": amount, "currency": "USD"},
            },
            "payload": {
                "amount": amount,
                "currency": "USD",
                "payment_method": "credit_card",
            },
            "mode": mode,
            "issued_at": now.isoformat(),
        }

    # Apply $42.50 payment -> debits durable budget atomically
    receipt = json.loads(
        commerce.execute_kernel_command(
            json.dumps(pay_cmd("py-budget-pay-1", "42.50")),
            json.dumps(policy),
        )
    )
    assert receipt["status"] == "succeeded"

    # Attempt $70.00 payment -> exceeds remaining $57.50 -> rejected cleanly
    overrun = json.loads(
        commerce.execute_kernel_command(
            json.dumps(pay_cmd("py-budget-pay-overrun", "70.00")),
            json.dumps(policy),
        )
    )
    assert overrun["status"] == "rejected"
    assert overrun["error_code"] == "kernel.budget_exceeded"

    # Operator listing with filter returns exact balances
    listed = json.loads(
        commerce.list_economic_budgets(
            json.dumps({"principal_id": "agent:py-buyer", "currency": "USD"})
        )
    )
    assert len(listed) == 1
    assert listed[0]["committed"]["amount"] == "42.50"
    assert listed[0]["available"]["amount"] == "57.50"

    # Commitment audit trail lists the exact debit tied to idempotency_key
    commitments = json.loads(commerce.list_economic_budget_commitments("budget:py-agent-1", 10))
    assert len(commitments) == 1
    assert commitments[0]["idempotency_key"] == "py-budget-pay-1"
    assert commitments[0]["amount"]["amount"] == "42.50"
    assert commitments[0]["amount"]["currency"] == "USD"
