#!/usr/bin/env python3
"""
Zero-dependency offline verifier for StateSet iCommerce Trust Kernel audit bundles
(`sha256-jcs-v1`, contract v1.0).

Uses ONLY the Python 3 standard library (`hashlib`, `json`, `argparse`) — zero pip
installs, zero Rust/native bindings — so third-party auditors, Python AI teams,
and air-gapped compliance pipelines can verify exported `KernelAudit` bundles
independently with byte-for-byte parity against `stateset-verify` (Node.js) and
the browser Web Crypto verifier.

Exit codes:
  0  Valid audit bundle (and valid checkpoint pin if provided)
  1  Invalid / tampered audit bundle or checkpoint fork/truncation
  2  Usage, IO, or JSON parse error

Usage:
  python3 examples/verify-python/verify_audit_bundle.py --bundle ./audit-bundle.json
  python3 examples/verify-python/verify_audit_bundle.py --bundle ./audit-bundle.json --pin ./checkpoint.json
  python3 examples/verify-python/verify_audit_bundle.py --self-test
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from typing import Any


def canonical_json(value: Any) -> str:
    """Deterministic RFC 8785 canonical JSON matching `stateset-verify.js`."""
    if isinstance(value, list):
        return "[" + ",".join(canonical_json(item) for item in value) + "]"
    if isinstance(value, dict):
        # Match JS UTF-16 code unit ordering for full RFC 8785 parity
        sorted_keys = sorted(value.keys(), key=lambda k: str(k).encode("utf-16-be"))
        parts = [
            f"{json.dumps(k, ensure_ascii=False)}:{canonical_json(value[k])}"
            for k in sorted_keys
        ]
        return "{" + ",".join(parts) + "}"
    return json.dumps(value, ensure_ascii=False, allow_nan=False, separators=(",", ":"))


def hash_hex(value: Any, algorithm: str = "sha256-jcs-v1") -> str:
    raw = canonical_json(value).encode("utf-8")
    if algorithm == "sha384-jcs-v1":
        return hashlib.sha384(raw).hexdigest()
    return hashlib.sha256(raw).hexdigest()


def sha256_hex(value: Any) -> str:
    return hash_hex(value, "sha256-jcs-v1")


def receipt_audit_hash(
    previous_hash: str | None,
    request_hash: str,
    receipt: Any,
    algorithm: str = "sha256-jcs-v1",
) -> str:
    return hash_hex(
        {
            "algorithm": algorithm,
            "previous_audit_hash": previous_hash,
            "request_hash": request_hash,
            "receipt": receipt,
        },
        algorithm,
    )


def checkpoint_hash_is_valid(checkpoint: Any) -> bool:
    if not isinstance(checkpoint, dict):
        return False
    algorithm = checkpoint.get("algorithm")
    if algorithm not in ("sha256-jcs-v1", "sha384-jcs-v1"):
        return False
    expected = hash_hex(
        {
            "contract_version": checkpoint.get("contract_version"),
            "algorithm": algorithm,
            "entries": checkpoint.get("entries"),
            "head_hash": checkpoint.get("head_hash"),
            "generated_at": checkpoint.get("generated_at"),
        },
        algorithm,
    )
    return checkpoint.get("checkpoint_hash") == expected


def verify_audit_bundle(bundle: Any) -> dict[str, Any]:
    if not isinstance(bundle, dict):
        raise ValueError("audit bundle must be a JSON object")
    algorithm = bundle.get("algorithm")
    if (
        bundle.get("contract_version") != "1.0"
        or algorithm not in ("sha256-jcs-v1", "sha384-jcs-v1")
    ):
        raise ValueError(
            f"unsupported audit bundle contract {bundle.get('contract_version')} / algorithm {algorithm}"
        )
    entries_list = bundle.get("entries")
    if not isinstance(entries_list, list):
        raise ValueError("audit bundle is missing entries array")

    previous: str | None = None
    last_sequence: int | None = None
    count = 0

    for entry in entries_list:
        count += 1
        seq = entry.get("sequence")
        computed = receipt_audit_hash(
            previous, entry.get("request_hash"), entry.get("receipt"), algorithm
        )
        if (
            (last_sequence is not None and seq <= last_sequence)
            or entry.get("previous_audit_hash") != previous
            or entry.get("audit_hash") != computed
        ):
            return {
                "valid": False,
                "entries": count,
                "head_hash": previous,
                "first_invalid_sequence": seq,
                "reason": "hash_chain_mismatch",
            }
        last_sequence = seq
        previous = entry.get("audit_hash")

    checkpoint = bundle.get("checkpoint")
    if (
        not isinstance(checkpoint, dict)
        or checkpoint.get("contract_version") != bundle.get("contract_version")
        or checkpoint.get("algorithm") != bundle.get("algorithm")
        or not checkpoint_hash_is_valid(checkpoint)
        or checkpoint.get("entries") != count
        or checkpoint.get("head_hash") != previous
    ):
        return {
            "valid": False,
            "entries": count,
            "head_hash": previous,
            "first_invalid_sequence": last_sequence if last_sequence is not None else 0,
            "reason": "checkpoint_mismatch",
        }

    return {
        "valid": True,
        "entries": count,
        "head_hash": previous,
        "checkpoint_hash": checkpoint.get("checkpoint_hash"),
        "first_invalid_sequence": None,
        "reason": None,
    }


def verify_checkpoint_pin(bundle: dict[str, Any], pinned_checkpoint: Any) -> dict[str, Any]:
    if not checkpoint_hash_is_valid(pinned_checkpoint):
        return {"valid": False, "reason": "pinned_checkpoint_corrupt"}
    target_entries = pinned_checkpoint.get("entries")
    entries_list = bundle.get("entries", [])
    if target_entries > len(entries_list):
        return {
            "valid": False,
            "reason": f"bundle_truncated: expected at least {target_entries} entries, found {len(entries_list)}",
        }
    actual_head = None if target_entries == 0 else entries_list[target_entries - 1].get("audit_hash")
    if actual_head != pinned_checkpoint.get("head_hash"):
        return {
            "valid": False,
            "reason": f"history_fork_at_entry_{target_entries}: expected head {pinned_checkpoint.get('head_hash')}, got {actual_head}",
        }
    return {"valid": True, "reason": None}


def build_sample_bundle() -> dict[str, Any]:
    records = [
        (
            {"command_type": "customers.create", "payload": {"email": "ada@test.local"}},
            {"receipt_id": "r1", "command_type": "customers.create", "status": "succeeded"},
        ),
        (
            {"command_type": "payments.create", "payload": {"amount": "125.50"}},
            {
                "receipt_id": "r2",
                "command_type": "payments.create",
                "status": "succeeded",
                "result": {"amount": "125.50", "currency": "USD"},
            },
        ),
    ]
    entries = []
    previous = None
    for idx, (req, rcpt) in enumerate(records, start=1):
        req_hash = sha256_hex(req)
        audit_hash = receipt_audit_hash(previous, req_hash, rcpt)
        entries.append(
            {
                "sequence": idx,
                "previous_audit_hash": previous,
                "request_hash": req_hash,
                "audit_hash": audit_hash,
                "receipt": rcpt,
            }
        )
        previous = audit_hash

    cp_base = {
        "contract_version": "1.0",
        "algorithm": "sha256-jcs-v1",
        "entries": len(entries),
        "head_hash": previous,
        "generated_at": "2026-12-01T12:00:00.000Z",
    }
    return {
        "contract_version": "1.0",
        "algorithm": "sha256-jcs-v1",
        "entries": entries,
        "checkpoint": {**cp_base, "checkpoint_hash": sha256_hex(cp_base)},
    }


def run_self_test() -> int:
    bundle = build_sample_bundle()
    res = verify_audit_bundle(bundle)
    assert res["valid"] is True, f"Expected valid bundle, got {res}"
    assert res["entries"] == 2

    pin_res = verify_checkpoint_pin(bundle, bundle["checkpoint"])
    assert pin_res["valid"] is True

    # Tamper 1 cent ($125.50 -> $125.49) and assert exact detection at sequence #2
    tampered = json.loads(json.dumps(bundle))
    tampered["entries"][1]["receipt"]["result"]["amount"] = "125.49"
    bad = verify_audit_bundle(tampered)
    assert bad["valid"] is False
    assert bad["reason"] == "hash_chain_mismatch"
    assert bad["first_invalid_sequence"] == 2

    # Truncate history and assert checkpoint pin detects truncation
    truncated = json.loads(json.dumps(bundle))
    truncated["entries"] = truncated["entries"][:1]
    trunc_pin = verify_checkpoint_pin(truncated, bundle["checkpoint"])
    assert trunc_pin["valid"] is False
    assert "bundle_truncated" in trunc_pin["reason"]

    print(
        f"PYTHON OFFLINE VERIFIER SELF-TEST: PASS (entries={res['entries']}, head={res['head_hash'][:16]}..., 1c tamper & truncation caught)"
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Zero-dependency Python offline verifier for StateSet sha256-jcs-v1 audit bundles"
    )
    parser.add_argument("--bundle", help="Path to exported KernelAudit bundle JSON")
    parser.add_argument("--pin", help="Optional path to externally retained checkpoint JSON")
    parser.add_argument("--json", action="store_true", help="Emit structured JSON output")
    parser.add_argument("--self-test", action="store_true", help="Run built-in verification self-test")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    if not args.bundle:
        parser.print_help()
        return 2

    try:
        with open(args.bundle, "r", encoding="utf-8") as fh:
            bundle = json.load(fh)
        bundle_res = verify_audit_bundle(bundle)
        pin_res = None
        if args.pin:
            with open(args.pin, "r", encoding="utf-8") as fh:
                pinned = json.load(fh)
            pin_res = verify_checkpoint_pin(bundle, pinned)
    except Exception as exc:
        if args.json:
            print(json.dumps({"valid": False, "error": str(exc)}, indent=2))
        else:
            print(f"verify_audit_bundle error: {exc}", file=sys.stderr)
        return 2

    overall_valid = bool(bundle_res["valid"] and (pin_res is None or pin_res["valid"]))
    report = {"valid": overall_valid, "bundle": bundle_res}
    if pin_res is not None:
        report["checkpointPin"] = pin_res

    if args.json:
        print(json.dumps(report, indent=2))
    elif overall_valid:
        print(
            f"PASS: VALID audit bundle ({bundle_res['entries']} entries, head={bundle_res['head_hash'] or 'empty'})"
        )
    else:
        reasons = []
        if not bundle_res["valid"]:
            reasons.append(
                f"bundle {bundle_res['reason']} at sequence {bundle_res['first_invalid_sequence']}"
            )
        if pin_res is not None and not pin_res["valid"]:
            reasons.append(f"checkpoint pin: {pin_res['reason']}")
        print(f"FAIL: {'; '.join(reasons)}", file=sys.stderr)

    return 0 if overall_valid else 1


if __name__ == "__main__":
    raise SystemExit(main())
