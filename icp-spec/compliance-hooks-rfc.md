# Compliance Hooks RFC (Draft)

Status: internal draft for outside-counsel review. Not normative.
Not legal advice. Nothing in this document authorizes money transmission
in any jurisdiction.

## Purpose

Define where compliance evidence attaches to an ICP transaction so a
Settler can refuse or hold settlement *before* funds move, using
references to evidence held by regulated providers — never raw personal
data on the protocol wire and never screening logic inside the kernel.

Exit criterion for this RFC (roadmap item 3.1): reviewed by outside
counsel for the first launch corridors. Until then every field below is
proposed, optional, and unfrozen.

## Principles

1. **References, not data.** Intents and receipts carry opaque evidence
   references plus hashes. Names, documents, dates of birth, and account
   numbers never appear in intents, receipts, audit bundles, or logs.
2. **Fail closed pre-settlement.** When corridor policy requires a
   check, a missing, expired, or denied result blocks escrow funding or
   release. A timeout is a hold, never an allow.
3. **Policy is operator-owned.** Which checks a corridor requires is
   declared by the Settler and pinned by the operator, like kernel
   policy files. Agents cannot select, weaken, or attest their own
   compliance status through tool arguments.
4. **Evidence is hash-bound.** Any compliance block in an intent is part
   of the signed payload and the semantic request hash, so it cannot be
   swapped under an existing idempotency key.
5. **Minimization and expiry.** Every reference carries an issuer and
   an expiry. Expired evidence is absent evidence.

## Intent extension (proposed)

```json
"compliance": {
  "policy_version": "corridor-policy-id",
  "jurisdiction": "US-CA",
  "sanctions_screening_ref": "provider:check-id",
  "kyc_attestation_ref": "provider:attestation-id",
  "evidence_hash": "<sha256 hex of the provider result document>",
  "checked_at": "2026-01-01T00:00:00Z",
  "expires_at": "2026-01-02T00:00:00Z"
}
```

All fields except `policy_version` are corridor-dependent. A corridor
that requires no checks omits the block entirely; absence is only valid
where the Settler's declared policy permits it.

## Checkpoints

Three decision points, each returning `allow`, `deny`, or `review`
with stable reason codes and the evidence reference relied on:

| Checkpoint | When | Deny means |
| --- | --- | --- |
| `pre_quote` | Before a binding quote | Do not quote this counterparty/corridor |
| `pre_acceptance` | Before escrow funding | Do not take funds into escrow |
| `pre_settlement` | Before release/payout | Hold in escrow pending review or refund path |

Proposed (unfrozen) error namespace: `compliance.screening_required`,
`compliance.screening_denied`, `compliance.evidence_expired`,
`compliance.corridor_not_served`, `compliance.review_pending`.

## Settler capability declaration

Settlers publish, in their discovery document: served corridors,
per-transaction and aggregate limits, required evidence kinds per
corridor, and evidence issuers accepted. An agent must be able to
determine *before quoting* whether a trade is servable. Declarations
are signed like other discovery data and versioned with the policy.

## Settlement receipt extensions (proposed)

`jurisdiction`, `tax_collected` (exact decimal string plus currency),
and a per-rail reporting identifier. Amounts follow the existing exact
decimal rules; adapters reject unrepresentable values rather than
rounding a regulated figure.

## Privacy and retention

Evidence resolves only through the issuing provider under the
operator's own agreements. Retention, deletion, data-residency, and
subject-rights handling are operator/provider obligations; the
protocol stores only references and hashes so erasure at the provider
does not require rewriting receipt history.

## Conformance once frozen

Deny-before-escrow, expired-attestation, corridor-mismatch, and
review-hold vectors join the ICP vector families. No vector ships
before counsel review freezes the field meanings.

## Open questions for counsel

Money-transmission analysis per corridor; whether `review` holds need
maximum durations; sanctions-list update latency obligations; whether
attestation issuers need accreditation per corridor; record-retention
periods for references and hashes; consumer disclosures for agent-
initiated purchases.
