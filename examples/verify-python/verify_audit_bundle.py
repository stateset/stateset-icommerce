#!/usr/bin/env python3
"""
Zero-dependency offline verifier for StateSet iCommerce Trust Kernel audit bundles
(`sha256-jcs-v1` & CNSA 2.0 `sha384-jcs-v1`, contract v1.0) and dual-family
post-quantum hard finality checkpoints (`VES_PQ_FINALITY_SHA384_V1`).

Uses ONLY the Python 3 standard library (`hashlib`, `json`, `struct`, `argparse`) —
zero pip installs, zero Rust/native bindings — so third-party auditors, Python AI
teams, and air-gapped compliance pipelines can verify exported `KernelAudit`
bundles independently with byte-for-byte parity against `stateset-verify` (Node.js)
and the Rust engine.

For `--verify-pq-finality`, stdlib Python recomputes the exact 48-byte `SHA-384`
checkpoint digest (`VES_PQ_FINALITY_SHA384_V1`), verifies `expected_checkpoint_sha384`
if present, and validates quorum & dual-family (`module-lattice` + `hash-based`)
policy structure; full FIPS 204/205 cryptographic signature verification requires
`stateset-verify` (Node.js + `@stateset/embedded`) or Rust `stateset-sync`.

Exit codes:
  0  Valid audit bundle (and valid checkpoint pin if provided) or valid PQ finality digest/structure
  1  Invalid / tampered audit bundle, checkpoint fork/truncation, or PQ finality policy/digest mismatch
  2  Usage, IO, or JSON parse error

Usage:
  python3 examples/verify-python/verify_audit_bundle.py --bundle ./audit-bundle.json
  python3 examples/verify-python/verify_audit_bundle.py --bundle ./audit-bundle.json --pin ./checkpoint.json
  python3 examples/verify-python/verify_audit_bundle.py --verify-pq-finality bindings/test-vectors/pq-finality-dual-family-v1.json --json
  python3 examples/verify-python/verify_audit_bundle.py --verify-cnsa2-payload bindings/test-vectors/cnsa2-mlkem1024-payload-v1.json --json
  python3 examples/verify-python/verify_audit_bundle.py --self-test
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import struct
import sys
import uuid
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


PQ_FINALITY_DOMAIN = b"VES_PQ_FINALITY_SHA384_V1"

_WITNESS_FAMILY_MAP = {
    "ml-dsa87": ("ml-dsa87", "module-lattice"),
    "mldsa87": ("ml-dsa87", "module-lattice"),
    "slh-dsa-sha2-128s": ("slh-dsa-sha2-128s", "hash-based"),
    "slh_dsa_sha2_128s": ("slh-dsa-sha2-128s", "hash-based"),
    "lms-sha256": ("lms-sha256", "hash-based"),
}


def _encode_ves_string(value: str) -> bytes:
    raw = value.encode("utf-8")
    return struct.pack(">I", len(raw)) + raw


def _parse_hex_bytes(value: Any, label: str) -> bytes:
    if not isinstance(value, str):
        raise ValueError(f"{label} must be a hex string")
    cleaned = value[2:] if value.startswith(("0x", "0X")) else value
    if not cleaned or len(cleaned) % 2 != 0:
        raise ValueError(f"{label} must be valid non-empty hex")
    try:
        return bytes.fromhex(cleaned)
    except ValueError as exc:
        raise ValueError(f"{label} contains invalid hex: {exc}") from exc


def _parse_u64(value: Any, label: str) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or value < 0 or value >= (1 << 64):
        raise ValueError(f"{label} must be an unsigned 64-bit integer")
    return value


def compute_pq_finality_digest_sha384(checkpoint: Any) -> bytes:
    """Compute the 48-byte SHA-384 digest of a `PqFinalityCheckpoint` (`VES_PQ_FINALITY_SHA384_V1`).

    Byte-identical to Rust `stateset_crypto::pq_finality::compute_pq_finality_digest_sha384`
    and Node.js `stateset-verify.js` `computePqFinalityDigestSha384`.
    """
    if not isinstance(checkpoint, dict):
        raise ValueError("checkpoint must be a JSON object")
    tenant_id = checkpoint.get("tenant_id", checkpoint.get("tenantId"))
    store_id = checkpoint.get("store_id", checkpoint.get("storeId"))
    if not isinstance(tenant_id, str) or not isinstance(store_id, str):
        raise ValueError("checkpoint tenant_id and store_id must be strings")

    epoch = _parse_u64(checkpoint.get("epoch"), "epoch")
    start_seq = _parse_u64(
        checkpoint.get("start_sequence", checkpoint.get("startSequence")), "start_sequence"
    )
    end_seq = _parse_u64(
        checkpoint.get("end_sequence", checkpoint.get("endSequence")), "end_sequence"
    )
    merkle_root = _parse_hex_bytes(
        checkpoint.get("merkle_root_sha384", checkpoint.get("merkleRootSha384")),
        "merkle_root_sha384",
    )
    if len(merkle_root) != 48:
        raise ValueError(f"merkle_root_sha384 must be 48 bytes, got {len(merkle_root)}")

    prev_raw = checkpoint.get(
        "previous_checkpoint_sha384", checkpoint.get("previousCheckpointSha384")
    )
    prev_bytes: bytes | None = None
    if prev_raw is not None:
        prev_bytes = _parse_hex_bytes(prev_raw, "previous_checkpoint_sha384")
        if len(prev_bytes) != 48:
            raise ValueError(f"previous_checkpoint_sha384 must be 48 bytes, got {len(prev_bytes)}")

    h = hashlib.sha384()
    h.update(PQ_FINALITY_DOMAIN)
    h.update(_encode_ves_string(tenant_id))
    h.update(_encode_ves_string(store_id))
    h.update(struct.pack(">QQQ", epoch, start_seq, end_seq))
    h.update(merkle_root)
    if prev_bytes is not None:
        h.update(b"\x01")
        h.update(prev_bytes)
    else:
        h.update(b"\x00")
    return h.digest()


def verify_pq_finality_digest_and_policy(
    doc: Any, explicit_policy: Any = None
) -> dict[str, Any]:
    """Validate `VES_PQ_FINALITY_SHA384_V1` SHA-384 digest, sequence bounds, and dual-family policy.

    Note: Pure stdlib Python does not implement FIPS 204/205 signature verification;
    cryptographic witness signatures must be verified with `stateset-verify` or Rust `stateset-sync`.
    """
    if not isinstance(doc, dict):
        raise ValueError("PQ finality document must be a JSON object")
    checkpoint = doc["checkpoint"] if isinstance(doc.get("checkpoint"), dict) else doc
    policy = explicit_policy if explicit_policy is not None else doc.get("policy")
    if isinstance(policy, dict) and isinstance(policy.get("policy"), dict):
        policy = policy["policy"]
    if not isinstance(policy, dict):
        raise ValueError(
            "PQ finality policy is required (pass --finality-policy or embed policy in envelope)"
        )

    sha384_bytes = compute_pq_finality_digest_sha384(checkpoint)
    checkpoint_sha384 = sha384_bytes.hex()
    agile_digest32 = hashlib.sha256(PQ_FINALITY_DOMAIN + sha384_bytes).hexdigest()

    errors: list[str] = []
    rejected: list[str] = []

    expected = doc.get("expected_checkpoint_sha384")
    if isinstance(expected, str) and expected.lower() != checkpoint_sha384.lower():
        errors.append(
            f"expected_checkpoint_sha384 mismatch: expected {expected}, got {checkpoint_sha384}"
        )

    start_seq = _parse_u64(
        checkpoint.get("start_sequence", checkpoint.get("startSequence")), "start_sequence"
    )
    end_seq = _parse_u64(
        checkpoint.get("end_sequence", checkpoint.get("endSequence")), "end_sequence"
    )
    if start_seq > end_seq:
        errors.append(f"checkpoint start_sequence ({start_seq}) exceeds end_sequence ({end_seq})")

    threshold = policy.get("quorum_threshold", policy.get("quorumThreshold", 0))
    if isinstance(threshold, bool) or not isinstance(threshold, int) or threshold < 1:
        errors.append("policy quorum_threshold must be a positive integer")
        threshold = 0
    require_dual = bool(policy.get("require_dual_family", policy.get("requireDualFamily", True)))
    witnesses = policy.get("witnesses") if isinstance(policy.get("witnesses"), dict) else {}

    matched_witnesses: set[str] = set()
    matched_families: set[str] = set()
    attestations = checkpoint.get("attestations")
    if not isinstance(attestations, list):
        attestations = []

    for att in attestations:
        if not isinstance(att, dict):
            rejected.append("malformed attestation entry")
            continue
        wid = att.get("witness_id", att.get("witnessId"))
        if not isinstance(wid, str) or not wid.strip():
            rejected.append("attestation missing witness_id")
            continue
        if wid not in witnesses or not isinstance(witnesses[wid], dict):
            rejected.append(f"unknown witness_id '{wid}'")
            continue
        pub_entry = witnesses[wid]
        sig_entry = att.get("signature") if isinstance(att.get("signature"), dict) else {}
        pub_spec = _WITNESS_FAMILY_MAP.get(str(pub_entry.get("type", "")).strip().lower())
        sig_spec = _WITNESS_FAMILY_MAP.get(str(sig_entry.get("type", "")).strip().lower())
        if not pub_spec or not sig_spec:
            rejected.append(f"unsupported witness algorithm for '{wid}'")
            continue
        if pub_spec[0] != sig_spec[0]:
            rejected.append(
                f"witness '{wid}' algorithm mismatch (policy={pub_spec[0]}, sig={sig_spec[0]})"
            )
            continue
        if pub_spec[0] in ("ml-dsa87", "slh-dsa-sha2-128s"):
            try:
                _parse_hex_bytes(
                    pub_entry.get("public_key", pub_entry.get("publicKey")), f"{wid}.public_key"
                )
                _parse_hex_bytes(sig_entry.get("signature"), f"{wid}.signature")
            except ValueError as exc:
                rejected.append(str(exc))
                continue
        matched_witnesses.add(wid)
        matched_families.add(pub_spec[1])

    if threshold >= 1 and len(matched_witnesses) < threshold:
        errors.append(
            f"insufficient structurally valid witnesses: got {len(matched_witnesses)}, required {threshold}"
        )
    if require_dual and not (
        "module-lattice" in matched_families and "hash-based" in matched_families
    ):
        errors.append(
            f"dual-family PQ quorum not satisfied: observed {sorted(matched_families)}, required both module-lattice and hash-based"
        )

    # Automatically upgrade to full FIPS 204/205 + RFC 8554 cryptographic verification
    # when the optional native `stateset_embedded` Python package is installed.
    native_verify = None
    try:
        import stateset_embedded  # type: ignore[import-not-found]

        kernel_audit_cls = getattr(stateset_embedded, "KernelAudit", None)
        native_verify = getattr(kernel_audit_cls, "verify_pq_finality_checkpoint", None)
    except Exception:
        native_verify = None

    if callable(native_verify):
        native_raw = native_verify(json.dumps(checkpoint), json.dumps(policy))
        native_report = json.loads(native_raw)
        native_errors = list(errors) + list(native_report.get("errors", []))
        finalized = bool(native_report.get("finalized")) and len(errors) == 0
        return {
            "finalized": finalized,
            "digest_and_policy_valid": finalized,
            "signature_verification": "cryptographic (stateset_embedded)",
            "checkpoint_sha384": native_report.get("checkpoint_sha384", checkpoint_sha384),
            "agile_digest_sha256": agile_digest32,
            "epoch": checkpoint.get("epoch"),
            "start_sequence": start_seq,
            "end_sequence": end_seq,
            "quorum_threshold": threshold,
            "require_dual_family": require_dual,
            "matched_witnesses": list(native_report.get("verified_witnesses", [])),
            "matched_families": list(native_report.get("verified_families", [])),
            "rejected_attestations": rejected,
            "errors": native_errors,
        }

    return {
        "digest_and_policy_valid": len(errors) == 0,
        "signature_verification": "structural-only (install stateset-embedded or use stateset-verify / Rust stateset-sync for FIPS 204/205 signature verification)",
        "checkpoint_sha384": checkpoint_sha384,
        "agile_digest_sha256": agile_digest32,
        "epoch": checkpoint.get("epoch"),
        "start_sequence": start_seq,
        "end_sequence": end_seq,
        "quorum_threshold": threshold,
        "require_dual_family": require_dual,
        "matched_witnesses": sorted(matched_witnesses),
        "matched_families": sorted(matched_families),
        "rejected_attestations": rejected,
        "errors": errors,
    }


def _decode_base64url(value: str) -> bytes:
    padded = value + "=" * ((4 - len(value) % 4) % 4)
    return base64.urlsafe_b64decode(padded.encode("ascii"))


def _uuid_to_16_bytes(value: Any, label: str) -> bytes:
    if not isinstance(value, str):
        raise ValueError(f"invalid UUID for {label}: {value!r}")
    try:
        return uuid.UUID(value).bytes
    except ValueError as exc:
        raise ValueError(f"invalid UUID for {label}: {value!r}") from exc


def compute_ves_payload_aad_hex(aad_params: Any, plain_hash_hex: str) -> str:
    """Compute the 32-byte `VES_PAYLOAD_AAD_V1` SHA-256 digest (hex).

    Byte-identical to Rust `stateset_crypto::encrypt::compute_payload_aad` and
    Node `stateset-verify.js` `computeVesPayloadAadHex`.
    """
    if not isinstance(aad_params, dict):
        raise ValueError("aad_params must be a JSON object")
    plain_hash = _parse_hex_bytes(plain_hash_hex, "payload_plain_hash")
    if len(plain_hash) != 32:
        raise ValueError(f"payload_plain_hash must be 32 bytes, got {len(plain_hash)}")

    ves_version = aad_params.get("ves_version", aad_params.get("vesVersion", 1))
    agent_key_id = aad_params.get("agent_key_id", aad_params.get("agentKeyId", 1))
    if isinstance(ves_version, bool) or not isinstance(ves_version, int) or ves_version < 0:
        raise ValueError("ves_version must be a non-negative integer")
    if isinstance(agent_key_id, bool) or not isinstance(agent_key_id, int) or agent_key_id < 0:
        raise ValueError("agent_key_id must be a non-negative integer")

    h = hashlib.sha256()
    h.update(b"VES_PAYLOAD_AAD_V1")
    h.update(struct.pack(">I", ves_version & 0xFFFFFFFF))
    h.update(_uuid_to_16_bytes(aad_params.get("tenant_id", aad_params.get("tenantId")), "tenant_id"))
    h.update(_uuid_to_16_bytes(aad_params.get("store_id", aad_params.get("storeId")), "store_id"))
    h.update(_uuid_to_16_bytes(aad_params.get("event_id", aad_params.get("eventId")), "event_id"))
    h.update(
        _uuid_to_16_bytes(
            aad_params.get("source_agent_id", aad_params.get("sourceAgentId")), "source_agent_id"
        )
    )
    h.update(struct.pack(">I", agent_key_id & 0xFFFFFFFF))
    h.update(_encode_ves_string(str(aad_params.get("entity_type", aad_params.get("entityType", "")))))
    h.update(_encode_ves_string(str(aad_params.get("entity_id", aad_params.get("entityId", "")))))
    h.update(_encode_ves_string(str(aad_params.get("event_type", aad_params.get("eventType", "")))))
    h.update(_encode_ves_string(str(aad_params.get("created_at", aad_params.get("createdAt", "")))))
    h.update(plain_hash)
    return h.hexdigest()


def verify_cnsa2_payload_offline(
    doc: Any, seed_hex: str | None = None, recipient_kid: int | None = None
) -> dict[str, Any]:
    """Verify a CNSA 2.0 Level 5 FIPS 203 `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM` payload envelope.

    Enforces strict CNSA 2.0 invariants (rejects `HKDF-SHA256`, `ML-KEM-768`, and
    classical X25519 shares), checks 1568-byte ML-KEM-1024 ciphertext length,
    recomputes `VES_PAYLOAD_AAD_V1` SHA-256 when `aad_params` are provided, and
    automatically upgrades to full native ML-KEM-1024 decryption when
    `stateset_embedded` is installed and a 64-byte recipient seed is available.
    """
    errors: list[str] = []
    if not isinstance(doc, dict):
        return {
            "valid": False,
            "profile": None,
            "kem": None,
            "kdf": None,
            "aead": None,
            "recipient_count": 0,
            "decrypted": False,
            "verifier_engine": "structural",
            "aad_hex": None,
            "errors": ["input must be a JSON object"],
        }

    envelope = (
        doc["payload_encrypted"]
        if isinstance(doc.get("payload_encrypted"), dict)
        else doc
    )
    hpke = envelope.get("hpke") if isinstance(envelope.get("hpke"), dict) else {}
    recipients = envelope.get("recipients") if isinstance(envelope.get("recipients"), list) else []

    if envelope.get("enc_version") != 4:
        errors.append(f"CNSA 2.0 payload requires enc_version=4, got {envelope.get('enc_version')}")
    if envelope.get("profile") != "cnsa-2.0":
        errors.append(
            f"CNSA 2.0 payload requires profile=\"cnsa-2.0\", got {envelope.get('profile')}"
        )
    if envelope.get("aead") != "AES-256-GCM":
        errors.append(f"CNSA 2.0 payload requires aead=\"AES-256-GCM\", got {envelope.get('aead')}")
    if hpke.get("mode") != "pqc-cnsa2":
        errors.append(f"CNSA 2.0 payload requires hpke.mode=\"pqc-cnsa2\", got {hpke.get('mode')}")
    if hpke.get("kem") != "mlkem1024":
        errors.append(f"CNSA 2.0 payload requires hpke.kem=\"mlkem1024\", got {hpke.get('kem')}")
    if hpke.get("kdf") != "HKDF-SHA384":
        errors.append(f"CNSA 2.0 payload requires hpke.kdf=\"HKDF-SHA384\", got {hpke.get('kdf')}")
    if hpke.get("aead") != "AES-256-GCM":
        errors.append(
            f"CNSA 2.0 payload requires hpke.aead=\"AES-256-GCM\", got {hpke.get('aead')}"
        )
    if len(recipients) == 0:
        errors.append("CNSA 2.0 payload envelope must have at least one ML-KEM-1024 recipient")

    for idx, rec in enumerate(recipients):
        if not isinstance(rec, dict):
            errors.append(f"recipient[{idx}] must be a JSON object")
            continue
        if rec.get("wrap_alg") != "mlkem1024+hkdf-sha384":
            errors.append(
                f"recipient[{idx}] wrap_alg must be \"mlkem1024+hkdf-sha384\", got {rec.get('wrap_alg')}"
            )
        if rec.get("ephemeral_x25519_pk") or rec.get("ephemeral_pk_b64u"):
            errors.append(
                f"recipient[{idx}] carries forbidden classical X25519 share under cnsa-2.0"
            )
        ct_field = rec.get("mlkem_ct_b64u") or rec.get("ml_kem_ct_b64u") or rec.get("ml_kem_ct")
        if not isinstance(ct_field, str) or not ct_field:
            errors.append(f"recipient[{idx}] missing ML-KEM-1024 ciphertext (mlkem_ct_b64u)")
        else:
            try:
                ct_len = len(_decode_base64url(ct_field))
                if ct_len != 1568:
                    errors.append(
                        f"recipient[{idx}] ML-KEM-1024 ciphertext must be 1568 bytes, got {ct_len}"
                    )
            except Exception as exc:
                errors.append(f"recipient[{idx}] invalid base64url ML-KEM-1024 ciphertext: {exc}")

    computed_aad_hex: str | None = None
    plain_hash_hex = doc.get("expected_payload_plain_hash_hex") or doc.get("payload_plain_hash_hex")
    if isinstance(doc.get("aad_params"), dict) and isinstance(plain_hash_hex, str):
        try:
            computed_aad_hex = compute_ves_payload_aad_hex(doc["aad_params"], plain_hash_hex)
            expected_aad = doc.get("expected_payload_aad_hex")
            if isinstance(expected_aad, str) and expected_aad.lower() != computed_aad_hex.lower():
                errors.append(
                    f"expected_payload_aad_hex mismatch: expected {expected_aad}, got {computed_aad_hex}"
                )
        except Exception as exc:
            errors.append(str(exc))
    elif isinstance(doc.get("expected_payload_aad_hex"), str):
        computed_aad_hex = doc["expected_payload_aad_hex"]

    rec_meta = doc.get("recipient") if isinstance(doc.get("recipient"), dict) else {}
    effective_seed = seed_hex or rec_meta.get("pq_seed_hex")
    first_rec = recipients[0] if recipients and isinstance(recipients[0], dict) else {}
    effective_kid = (
        recipient_kid
        if recipient_kid is not None
        else rec_meta.get("kid", first_rec.get("recipient_kid", first_rec.get("kid")))
    )

    decrypted = False
    verifier_engine = "structural"
    if (
        isinstance(effective_seed, str)
        and effective_seed
        and isinstance(computed_aad_hex, str)
        and isinstance(plain_hash_hex, str)
        and effective_kid is not None
        and len(errors) == 0
    ):
        native_decrypt = None
        try:
            import stateset_embedded  # type: ignore[import-not-found]

            kernel_audit_cls = getattr(stateset_embedded, "KernelAudit", None)
            native_decrypt = getattr(kernel_audit_cls, "decrypt_payload_cnsa2", None)
        except Exception:
            native_decrypt = None

        if callable(native_decrypt):
            try:
                plain_str = native_decrypt(
                    json.dumps(envelope),
                    computed_aad_hex,
                    int(effective_kid),
                    effective_seed,
                    plain_hash_hex,
                )
                plain_obj = json.loads(plain_str)
                verifier_engine = "stateset_embedded"
                decrypted = True
                if "plaintext_payload" in doc:
                    if canonical_json(plain_obj) != canonical_json(doc["plaintext_payload"]):
                        decrypted = False
                        errors.append(
                            "decrypted plaintext does not match expected plaintext_payload"
                        )
            except Exception as exc:
                errors.append(f"ML-KEM-1024 decryption failed: {exc}")

    return {
        "valid": len(errors) == 0,
        "profile": envelope.get("profile"),
        "kem": hpke.get("kem"),
        "kdf": hpke.get("kdf"),
        "aead": hpke.get("aead") or envelope.get("aead"),
        "recipient_count": len(recipients),
        "decrypted": decrypted,
        "verifier_engine": verifier_engine,
        "aad_hex": computed_aad_hex,
        "errors": errors,
    }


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

    # Verify CNSA 2.0 sha384-jcs-v1 audit bundle as well
    cp384_entries = []
    prev384 = None
    req384 = hash_hex({"command_type": "orders.create"}, "sha384-jcs-v1")
    rcpt384 = {"receipt_id": "r384", "status": "succeeded"}
    h384 = receipt_audit_hash(prev384, req384, rcpt384, "sha384-jcs-v1")
    cp384_entries.append(
        {
            "sequence": 1,
            "previous_audit_hash": None,
            "request_hash": req384,
            "audit_hash": h384,
            "receipt": rcpt384,
        }
    )
    cp384_base = {
        "contract_version": "1.0",
        "algorithm": "sha384-jcs-v1",
        "entries": 1,
        "head_hash": h384,
        "generated_at": "2026-12-16T00:00:00Z",
    }
    bundle384 = {
        "contract_version": "1.0",
        "algorithm": "sha384-jcs-v1",
        "entries": cp384_entries,
        "checkpoint": {**cp384_base, "checkpoint_hash": hash_hex(cp384_base, "sha384-jcs-v1")},
    }
    res384 = verify_audit_bundle(bundle384)
    assert res384["valid"] is True and len(res384["head_hash"]) == 96

    # Cross-check golden dual-family PQ hard finality vector SHA-384 digest if available
    repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
    golden_pq_path = os.path.join(
        repo_root, "bindings", "test-vectors", "pq-finality-dual-family-v1.json"
    )
    pq_note = ""
    if os.path.exists(golden_pq_path):
        with open(golden_pq_path, "r", encoding="utf-8") as fh:
            golden_pq = json.load(fh)
        pq_res = verify_pq_finality_digest_and_policy(golden_pq)
        assert pq_res["digest_and_policy_valid"] is True, f"Golden PQ finality failed: {pq_res}"
        assert pq_res["checkpoint_sha384"] == golden_pq["expected_checkpoint_sha384"]
        assert pq_res["matched_families"] == ["hash-based", "module-lattice"]
        pq_note = f", PQ finality SHA-384={pq_res['checkpoint_sha384'][:16]}..."

    # Cross-check golden CNSA 2.0 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM vector if available
    golden_kem_path = os.path.join(
        repo_root, "bindings", "test-vectors", "cnsa2-mlkem1024-payload-v1.json"
    )
    kem_note = ""
    if os.path.exists(golden_kem_path):
        with open(golden_kem_path, "r", encoding="utf-8") as fh:
            golden_kem = json.load(fh)
        kem_res = verify_cnsa2_payload_offline(golden_kem)
        assert kem_res["valid"] is True, f"Golden CNSA 2.0 ML-KEM payload failed: {kem_res}"
        assert kem_res["aad_hex"] == golden_kem["expected_payload_aad_hex"]
        assert kem_res["kem"] == "mlkem1024" and kem_res["kdf"] == "HKDF-SHA384"

        # Tampered AAD must fail closed
        tampered_aad = json.loads(json.dumps(golden_kem))
        tampered_aad["aad_params"]["entity_id"] = "ord-tampered"
        assert verify_cnsa2_payload_offline(tampered_aad)["valid"] is False

        # Downgraded KDF must fail closed
        downgraded_kdf = json.loads(json.dumps(golden_kem))
        downgraded_kdf["payload_encrypted"]["hpke"]["kdf"] = "HKDF-SHA256"
        assert verify_cnsa2_payload_offline(downgraded_kdf)["valid"] is False

        # Classical X25519 share must fail closed under cnsa-2.0
        hybrid_share = json.loads(json.dumps(golden_kem))
        hybrid_share["payload_encrypted"]["recipients"][0]["ephemeral_x25519_pk"] = "aa" * 32
        assert verify_cnsa2_payload_offline(hybrid_share)["valid"] is False

        kem_note = f", ML-KEM-1024 payload AAD={kem_res['aad_hex'][:16]}... ({kem_res['verifier_engine']})"

    print(
        f"PYTHON OFFLINE VERIFIER SELF-TEST: PASS (entries={res['entries']}, head={res['head_hash'][:16]}..., sha384-jcs-v1 ok, 1c tamper & truncation caught{pq_note}{kem_note})"
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Zero-dependency Python offline verifier for StateSet audit bundles (sha256/sha384-jcs-v1) & PQ finality digests"
    )
    parser.add_argument("--bundle", help="Path to exported KernelAudit bundle JSON")
    parser.add_argument("--pin", help="Optional path to externally retained checkpoint JSON")
    parser.add_argument(
        "--verify-pq-finality",
        help="Path to VES_PQ_FINALITY_SHA384_V1 checkpoint or conformance vector JSON",
    )
    parser.add_argument(
        "--finality-policy",
        help="Optional path to PqFinalityPolicy JSON (when not embedded in --verify-pq-finality envelope)",
    )
    parser.add_argument(
        "--verify-cnsa2-payload",
        help="Path to CNSA 2.0 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM payload or conformance vector JSON",
    )
    parser.add_argument(
        "--seed-hex",
        help="Optional 128-hex (64-byte) ML-KEM-1024 recipient seed for native decryption with --verify-cnsa2-payload",
    )
    parser.add_argument("--json", action="store_true", help="Emit structured JSON output")
    parser.add_argument("--self-test", action="store_true", help="Run built-in verification self-test")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    if args.verify_cnsa2_payload:
        try:
            with open(args.verify_cnsa2_payload, "r", encoding="utf-8") as fh:
                doc = json.load(fh)
            kem_res = verify_cnsa2_payload_offline(doc, seed_hex=args.seed_hex)
        except Exception as exc:
            if args.json:
                print(json.dumps({"valid": False, "error": str(exc)}, indent=2))
            else:
                print(f"verify_audit_bundle error: {exc}", file=sys.stderr)
            return 2

        if args.json:
            print(json.dumps(kem_res, indent=2))
        elif kem_res["valid"]:
            decrypt_note = (
                f"decrypted via {kem_res['verifier_engine']}"
                if kem_res["decrypted"]
                else "structural + AAD verified"
            )
            print(
                f"PASS: CNSA 2.0 payload verified ({kem_res['kem']} + {kem_res['kdf']} + {kem_res['aead']}; "
                f"recipients={kem_res['recipient_count']}; {decrypt_note})"
            )
        else:
            print(f"FAIL: {'; '.join(kem_res['errors'])}", file=sys.stderr)
        return 0 if kem_res["valid"] else 1

    if args.verify_pq_finality:
        try:
            with open(args.verify_pq_finality, "r", encoding="utf-8") as fh:
                doc = json.load(fh)
            explicit_policy = None
            if args.finality_policy:
                with open(args.finality_policy, "r", encoding="utf-8") as fh:
                    explicit_policy = json.load(fh)
            pq_res = verify_pq_finality_digest_and_policy(doc, explicit_policy)
        except Exception as exc:
            if args.json:
                print(json.dumps({"digest_and_policy_valid": False, "error": str(exc)}, indent=2))
            else:
                print(f"verify_audit_bundle error: {exc}", file=sys.stderr)
            return 2

        if args.json:
            print(json.dumps(pq_res, indent=2))
        elif pq_res["digest_and_policy_valid"]:
            print(
                f"PASS: VALID PQ finality SHA-384 digest & dual-family policy structure "
                f"(families={', '.join(pq_res['matched_families'])}, sha384={pq_res['checkpoint_sha384']}; "
                f"verify FIPS 204/205 signatures via stateset-verify)"
            )
        else:
            print(f"FAIL: {'; '.join(pq_res['errors'])}", file=sys.stderr)
        return 0 if pq_res["digest_and_policy_valid"] else 1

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
