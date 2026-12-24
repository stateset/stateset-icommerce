"""Offline conformance checks for the synthetic, single-package fixture only."""

import json
import unittest
from copy import deepcopy
from datetime import datetime
from hashlib import sha256
from pathlib import Path

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.serialization import load_pem_public_key
from jsonschema import Draft202012Validator, ValidationError

HERE = Path(__file__).resolve().parent
KEY = load_pem_public_key((HERE / "issuer.pub").read_bytes())
SCHEMA = json.loads((HERE.parent / "v1.schema.json").read_text())
VALIDATOR = Draft202012Validator(SCHEMA)
FIXTURE = json.loads((HERE.parent / "v1.fixture.json").read_text())


def digest(payload):
    # All fixture keys are ASCII, all numbers are safe integers. This is
    # deliberately limited to the vectors, not a general RFC 8785 encoder.
    unsigned = dict(payload, signatures=[])
    canonical = json.dumps(unsigned, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return sha256(canonical.encode("utf-8")).digest()


def verify_signature(payload):
    (record,) = payload["signatures"]
    identity = (record["signer_id"], record["key_id"], record["algorithm"])
    if identity != ("pilot-issuer", "pilot-key", "ed25519"):
        raise ValueError("unexpected fixture signer")
    KEY.verify(bytes.fromhex(record["signature"]), digest(payload))


def validate_revision(current, receipt, previous=None):
    VALIDATOR.validate(current)
    action = current["action"]
    identity = ("receipt_id", "command_id", "agent_id", "principal_id")
    if (
        any(action[field] != receipt[field] for field in identity)
        or action["outcome"] != receipt["status"]
        or action["receipt_signing_digest"] != digest(receipt).hex()
    ):
        raise ValueError("receipt mismatch")
    issued = datetime.fromisoformat(current["issued_at"])
    if issued < datetime.fromisoformat(receipt["timestamp"]):
        raise ValueError("issued before execution")
    seen = set()
    for event in current["evidence"]:
        ref = (event["issuer"], event["source_ref"])
        if ref in seen:
            raise ValueError("repeated source")
        seen.add(ref)
        observed = datetime.fromisoformat(event["observed_at"])
        collected = datetime.fromisoformat(event["collected_at"])
        fresh_until = datetime.fromisoformat(event["fresh_until"])
        if not observed <= collected <= issued or observed >= fresh_until:
            raise ValueError("invalid event time")
    if previous is None:
        if current["revision"] != 1:
            raise ValueError("missing first revision")
        return
    if (
        current["revision"] != previous["revision"] + 1
        or current["previous_digest"] != digest(previous).hex()
    ):
        raise ValueError("broken link")
    if any(current[k] != previous[k] for k in ("scope", "action")):
        raise ValueError("scope or action changed")
    old = previous["evidence"]
    if current["evidence"][:len(old)] != old or len(current["evidence"]) <= len(old):
        raise ValueError("evidence must be appended")
    if current["issued_at"] < previous["issued_at"]:
        raise ValueError("issuance time moved backwards")


class ManifestVectors(unittest.TestCase):
    def setUp(self):
        self.receipt = deepcopy(FIXTURE["receipt"])
        self.first, self.second = (deepcopy(r["manifest"]) for r in FIXTURE["history"])

    def test_signed_history_and_existing_receipt(self):
        VALIDATOR.check_schema(SCHEMA)
        verify_signature(self.receipt)
        self.assertEqual(digest(self.receipt).hex(), FIXTURE["receipt_digest"])
        previous = None
        for row in FIXTURE["history"]:
            current = row["manifest"]
            validate_revision(current, self.receipt, previous)
            verify_signature(current)
            self.assertEqual(digest(current).hex(), row["digest"])
            previous = current

    def test_unsupported_version_and_unknown_fields_rejected(self):
        for changes in ({"manifest_version": "v2"}, {"extra": True}, {"signatures": []},
                        {"revision": 2}, {"previous_digest": "0" * 64}):
            with self.subTest(changes=changes), self.assertRaises(ValidationError):
                VALIDATOR.validate(dict(self.first, **changes))

    def test_quantity_and_disclosure_constraints(self):
        for changes in ({"quantity": 0}, {"quantity": 1.5}, {"quantity": 2**53},
                        {"disclosure": "public"}, {"raw_payload": "example"}):
            event = dict(self.first["evidence"][0], **changes)
            with self.subTest(changes=changes), self.assertRaises(ValidationError):
                VALIDATOR.validate(dict(self.first, evidence=[event]))

    def test_invalid_revision_history(self):
        for changes in ({"revision": 3}, {"previous_digest": "0" * 64},
                        {"scope": dict(self.first["scope"], store_id="other")},
                        {"evidence": self.first["evidence"]},
                        {"evidence": self.second["evidence"][::-1]}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                validate_revision(dict(self.second, **changes), self.receipt, self.first)
        with self.assertRaisesRegex(ValueError, "missing first"):
            validate_revision(self.second, self.receipt)

    def test_repeated_source_and_time_order(self):
        last = self.second["evidence"][-1]
        last.update(issuer="warehouse", source_ref="event:1")
        with self.assertRaisesRegex(ValueError, "repeated source"):
            validate_revision(self.second, self.receipt, self.first)
        self.first["evidence"][0]["collected_at"] = "2026-12-31T00:00:00Z"
        with self.assertRaisesRegex(ValueError, "invalid event time"):
            validate_revision(self.first, self.receipt)

    def test_changed_receipt_and_signed_data(self):
        self.receipt["result_hash"] = "a" * 64
        with self.assertRaisesRegex(ValueError, "receipt mismatch"):
            validate_revision(self.first, self.receipt)
        self.first["evidence"][0]["quantity"] += 1
        with self.assertRaises(InvalidSignature):
            verify_signature(self.first)

    def test_signer_is_not_taken_on_trust(self):
        self.first["signatures"][0]["key_id"] = "untrusted"
        with self.assertRaisesRegex(ValueError, "unexpected fixture signer"):
            verify_signature(self.first)


if __name__ == "__main__":
    unittest.main()
