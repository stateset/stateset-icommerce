# Fulfillment receipt manifest v1

This experimental contract links one successful
[`EconomicReceipt`](../../crates/stateset-core/src/economic.rs) to observations
about one order line in one package. It has no dispatch, persistence or export
path. The [fixture](v1.fixture.json) uses synthetic evidence and a test-only
Ed25519 issuer. Never use the fixture key in a trust policy.

The first revision records a warehouse's X12 945 shipping advice for 300
units. The second adds independent carrier acceptance for the same package.
A reviewer can still reconstruct the moment when carrier acceptance was
pending. Neither record establishes delivery.

## Wire contract

- Keep the original signed economic receipt unchanged. Legacy consumers can
  read the original without a manifest. If a relying policy needs new
  evidence, a missing or unsupported manifest cannot satisfy that requirement.
- Validate against [v1.schema.json](v1.schema.json) before using the data.
  Reject duplicate object keys at input, unsupported versions, unknown fields,
  unsafe integers and invalid dates. Timestamps are UTC at second precision.
  This version covers successful, non-monetary fulfillment only.
- Preserve `scope` and `action` across revisions. Match the receipt identity,
  agent, principal, status and signing digest to the original. Check scope
  against independently supplied tenant, store and order context. The
  idempotency and source references are opaque handles to restricted records.
- Start at revision 1 with a null predecessor. For each subsequent revision
  increment by one and set `previous_digest` to the prior manifest's signing
  digest. Preserve the old evidence array as an exact prefix. Append at least
  one new observation with a unique issuer and source reference. Never edit
  an earlier revision. Detect competing successors against a separately
  trusted head before relying on the result.
- `signed_digest` identifies the digest signed at the source. The fixture
  uses placeholder source digests. Verifying the manifest signature alone
  cannot authenticate a warehouse or carrier. The source records and
  signer policies must be checked independently.

## Signing bytes

Use the [economic receipt signing convention](../../crates/stateset-core/src/economic.rs).
For each artifact, copy the complete object and set its top-level
`signatures` field to the empty array. Include that field in the RFC 8785
canonical JSON serialization. Hash the UTF-8 bytes with SHA-256. Use lowercase
hex for digest references. Sign the raw 32-byte digest with Ed25519.
`manifest_version` is part of the signed object. The signed manifest must have
one signature in this profile. The fixture wrapper, expected digests and test
key are outside the signed object.

Verify signer identity, role, key lifecycle and algorithm against independent
trust configuration. Keep per-check decisions outside the signed observation
history so each relying party can evaluate its own policy at the time of use.
Evaluate authority, execution, inclusion, policy, payload binding, anchoring,
payment and carrier acceptance separately. For each return a status, reason,
evidence reference and evaluation time. Only a relying policy can mark a check
`not_applicable`. Required checks must `pass`. A `fail`, `pending` or
`unsupported` result blocks reliance.

## Run the fixture checks

From the repository root with Node 22+ and Python 3.11+ with
`cryptography` and `jsonschema` (4.18 or later) installed, run

```sh
python3 kernel/receipt-manifest/tests/test_manifest.py -v
node --test kernel/receipt-manifest/tests/manifest.test.mjs
```

Both suites reproduce the original receipt digest and two manifest digests
and verify all three signatures. Node uses the existing canonical JSON helper.
Python independently serializes these vectors, which have ASCII keys and safe
integer numbers. The Python code is a fixture check only. Its serializer
does not support arbitrary RFC 8785 inputs.

The tests exercise structure, historical linkage and fixture integrity.
Runtime issuance, independent source verification, authorization, freshness
policy, atomic append and storage migration remain separate work.
