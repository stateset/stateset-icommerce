#!/usr/bin/env python3
"""CrewAI + AutoGen governed commerce guardrails quickstart.

Shows how to hand a single operator-governed `EmbeddedAgentToolkit` to both
CrewAI and AutoGen agents so database-enforced invariants block over-refunds
(`commerce.refund.exceeds_captured`) regardless of prompt or agent framework.

Run: python examples/python/crewai_autogen_guardrails.py
"""

from __future__ import annotations

from uuid import uuid4

from embedded_runtime import (
    DemoAutoGenTool,
    DemoCrewAITool,
    emit_summary,
    load_stateset_embedded,
)
from stateset_embedded import CreateOrderItemInput

REFUND_COMMAND = "payments.create_refund"


def demo_kernel() -> dict:
    return {
        "store_id": "store:demo",
        "policy": {
            "version": "py-framework-guardrails-v1",
            "trusted_authority_keys": {},
            "commands": {
                REFUND_COMMAND: {
                    "required_capabilities": [REFUND_COMMAND],
                    "requires_approval": False,
                    "requires_tenant": True,
                    "requires_store": True,
                    "allowed_tenant_ids": ["tenant:demo"],
                    "allowed_store_ids": ["store:demo"],
                    "requires_agent_delegation": True,
                    "requires_signed_authority": False,
                }
            },
        },
        "principal": {
            "id": "agent:py-support",
            "kind": "agent",
            "tenant_id": "tenant:demo",
            "delegated_by": "operator:store-owner",
            "capabilities": [REFUND_COMMAND],
        },
    }


def main() -> None:
    (
        commerce_cls,
        create_toolkit,
        _,
        create_crewai_tools,
        create_autogen_tools,
        source,
    ) = load_stateset_embedded()
    commerce = commerce_cls(":memory:")

    customer = commerce.customers.create(
        email="buyer@example.com",
        first_name="Grace",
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

    governed_toolkit = create_toolkit(
        commerce,
        allow_apply=True,
        capabilities=["execute_kernel_command", REFUND_COMMAND],
        kernel=demo_kernel(),
    )

    crewai_tool = create_crewai_tools(
        governed_toolkit,
        filter=["execute_kernel_command"],
        tool_factory=DemoCrewAITool,
    )[0]
    autogen_tool = create_autogen_tools(
        governed_toolkit,
        filter=["execute_kernel_command"],
        tool_factory=DemoAutoGenTool,
    )[0]

    # CrewAI agent attempts a $250.00 over-refund against a $100.00 payment -> BLOCKED.
    crewai_call = crewai_tool.run(
        {
            "command_type": REFUND_COMMAND,
            "idempotency_key": str(uuid4()),
            "payload": {
                "payment_id": payment.id,
                "amount": "250.00",
                "reason": "crewai agent hallucination",
            },
        }
    )
    blocked_receipt = crewai_call["result"]["receipt"]

    # AutoGen agent executes a legitimate $40.00 partial refund -> SUCCEEDED.
    autogen_call = autogen_tool.call(
        {
            "command_type": REFUND_COMMAND,
            "idempotency_key": str(uuid4()),
            "payload": {
                "payment_id": payment.id,
                "amount": "40.00",
                "reason": "autogen verified partial return",
            },
        }
    )
    allowed_receipt = autogen_call["result"]["receipt"]

    summary = {
        "runtimeSource": source,
        "frameworks": ["crewai", "autogen"],
        "overRefundBlocked": blocked_receipt["status"] == "rejected",
        "invariantCode": blocked_receipt["error_code"],
        "legitRefundExecuted": allowed_receipt["status"] == "succeeded",
    }
    emit_summary(
        summary,
        [
            f"Runtime source: {source}",
            f"CrewAI over-refund attempt: BLOCKED ({blocked_receipt['error_code']})",
            f"AutoGen legit $40 refund:   {allowed_receipt['status'].upper()}",
        ],
    )


if __name__ == "__main__":
    main()
