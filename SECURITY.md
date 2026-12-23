# Security Policy

## Supported Versions

We release patches for security vulnerabilities in the following versions:

| Version | Supported                          |
| ------- | ---------------------------------- |
| 1.x     | :white_check_mark: (current)       |
| 0.9.x   | :white_check_mark: (security only) |
| < 0.9.0 | :x:                                |

This table tracks the currently maintained release line for this repository and should be updated in the same change that advances the supported release series.

## Daily dependency monitoring

The `Daily Security Audit` workflow (`security-audit-nightly.yml`) audits
`master` every day at 06:43 UTC and supports manual dispatch on `master`.
It reuses the PR-time Rust lockfile audit and exception-reachability helper,
runs `cargo deny check advisories`, and installs the complete CLI and Node
binding dependency trees with `npm ci` before auditing at `high` severity.
No optional dependencies are omitted. A freshly packed storefront generator
scaffolds a disposable store, installs its current registry dependencies, and
runs the same `high` allowlist gate as the storefront golden path. This is a
dependency audit, not a native build or merchant journey acceptance run.

The Rust exceptions remain in `scripts/ci/check_rust_audits.sh`. The storefront
uses `scripts/ci/npm-audit-allowlist.json` unchanged, including its requirement
that an exception cannot hide an available patched registry release. These
policies are shared with PR checks rather than copied into the daily workflow.

Each audit uploads its commands, output, and audited commit as 30-day run
artifacts. Failures open or update one bot-owned issue titled
**Security audit: new advisory on master** with findings and a run link. Only
a complete, successful run for the audited commit closes it; timeouts, failed
installs, missing evidence, and registry outages require review too. The
reporter updates the issue body rather than adding daily duplicate comments.
Only that separate reporting job has `issues: write`; dependency installation
and audit jobs have `contents: read` and no persisted checkout credentials.
Artifacts are isolated by run attempt. After an interrupted or partial run,
rerun all jobs to produce complete recovery evidence.
This public dependency monitoring does not replace private vulnerability
reporting below.

## Reporting a Vulnerability

We take the security of StateSet iCommerce seriously. If you discover a security vulnerability, please report it responsibly.

### How to Report

**Please do NOT report security vulnerabilities through public GitHub issues.**

Instead, please send an email to: **security@stateset.io**

Include the following information in your report:

1. **Description** - A clear description of the vulnerability
2. **Impact** - What an attacker could achieve by exploiting it
3. **Steps to Reproduce** - Detailed steps to reproduce the issue
4. **Affected Components** - Which crates, bindings, or features are affected
5. **Suggested Fix** - If you have ideas on how to fix it (optional)

### What to Expect

- **Acknowledgment** - We will acknowledge receipt within 48 hours
- **Initial Assessment** - We will provide an initial assessment within 7 days
- **Updates** - We will keep you informed of our progress
- **Resolution** - We aim to resolve critical issues within 30 days
- **Credit** - We will credit you in our security advisories (unless you prefer anonymity)

### Disclosure Policy

- Please give us reasonable time to address the issue before public disclosure
- We follow coordinated disclosure practices
- We will work with you to understand and resolve the issue quickly

For the current audit, formal-verification, and trust-assumption status of the repo, see `docs/src/trust-foundation.md`.

## Security Considerations

### Database Security

- **SQLite**: Database files should be protected with appropriate file system permissions
- **PostgreSQL**: Use strong credentials and secure connection strings
- **MySQL is not supported.** The workspace enables only the PostgreSQL driver of `sqlx`, and neither `sqlx-mysql` nor its `rsa` dependency (RUSTSEC-2023-0071) is in the lockfile. Do not enable the MySQL driver in downstream crates.
- **Your own `sqlx` 0.8 next to the SQLite backend.** Declare it with `default-features = false` and without the `json`, `uuid`, `chrono`, `time`, `migrate`, `any` and `sqlite` features. Each of those puts `sqlx-sqlite` 0.8 in your lockfile, which needs the SQLite that CVE-2026-119375 affects, and Cargo then refuses to resolve. Turn the value types on in `sqlx-postgres` instead, as the workspace `Cargo.toml` does.
- Never commit database files or credentials to version control

### API Keys & Credentials

When using the CLI with AI capabilities:

```bash
# Use environment variables for API keys
export ANTHROPIC_API_KEY=sk-ant-...

# Never hardcode keys in scripts or commit them
```

### Safe Mode Architecture

The CLI implements a safety architecture for write operations:

```bash
# Read-only operations (safe) - no flag needed
stateset "list orders"
stateset "show inventory for SKU-001"

# Write operations require explicit --apply flag
stateset --apply "create order for customer@example.com"
stateset --apply "adjust inventory SKU-001 by -10"
```

This prevents accidental data modifications when using AI-powered commands.

### Input Validation

All input to the commerce engine is validated:

- Email addresses are validated before customer creation
- SKUs are checked against inventory before order creation
- Quantities must be positive numbers
- Currency codes must be valid ISO 4217 codes

### Event Auditing

All operations emit events that can be used for security auditing:

```rust
pub enum CommerceEvent {
    OrderCreated(Order),
    OrderStatusChanged { id, from, to },
    InventoryAdjusted { sku, delta, reason },
    PaymentProcessed(Payment),
    // All state changes are logged
}
```

## Security Best Practices

### For Production Deployments

1. **Use PostgreSQL** for production workloads with proper access controls
2. **Enable TLS** for all database connections
3. **Rotate credentials** regularly
4. **Monitor events** for suspicious activity
5. **Keep dependencies updated** - run `cargo update` regularly

### For Development

1. **Use in-memory SQLite** for testing: `Commerce::new(":memory:")`
2. **Never use production data** in development environments
3. **Review dependencies** before adding them

## Dependencies

We minimize dependencies and audit them regularly. Key dependencies:

| Dependency | Purpose          | Security Notes                                                                             |
| ---------- | ---------------- | ------------------------------------------------------------------------------------------ |
| `rusqlite` | SQLite bindings  | Uses bundled SQLite                                                                        |
| `sqlx`     | PostgreSQL async | Prepared statements prevent SQL injection; MySQL driver is disabled at the workspace level |
| `serde`    | Serialization    | No unsafe code                                                                             |
| `uuid`     | ID generation    | Cryptographically random UUIDs                                                             |

### Supply-chain auditing

We use [`cargo-vet`](https://mozilla.github.io/cargo-vet/) to track which
dependencies have been audited. Configuration lives under `supply-chain/`:

- `supply-chain/config.toml` — policy + trusted-import feeds
  (Mozilla, Google, Embark Studios, Bytecode Alliance, Zcash, ISRG).
- `supply-chain/audits.toml` — first-party audits we record ourselves.
- Exemptions cover the existing dep tree at bootstrap; the goal is to
  pay them down over time and eventually require every dep to be audited
  or imported.

The `.github/workflows/supply-chain.yml` workflow runs `cargo vet` on every
push and pull request as a **required check**. Bootstrap exemptions cover
the existing dep tree, so the gate passes today; from this point forward,
any new dependency must come with an audit, an imported audit, or an
explicit exemption. The goal is to pay exemptions down over time using
`cargo vet certify`.

In addition to `cargo-vet`:

- `cargo-deny` enforces the license allowlist and OpenSSL ban (`deny.toml`).
- `cargo-audit` runs against [RustSec](https://rustsec.org/) on every PR.
- `dependabot` opens weekly PRs across cargo, npm, pip, bundler, gradle,
  composer, gomod, and nuget.
- An SBOM is generated and uploaded as an artifact on every push to main
  (`.github/workflows/sbom.yml`).
- A nightly `cargo-fuzz` run exercises crypto + protocol decoders
  (`.github/workflows/fuzz-nightly.yml`).
- `gitleaks` scans every push and PR for leaked secrets
  (`.github/workflows/gitleaks.yml`).

### Signed releases (sigstore / cosign)

Every annotated `v*` tag triggers `.github/workflows/release-sign.yml`,
which:

1. Builds a deterministic source tarball from the tag.
2. Generates a CycloneDX SBOM.
3. Computes a SHA256SUMS file over both.
4. Signs the SHA256SUMS file with [`cosign`](https://github.com/sigstore/cosign)
   using **keyless OIDC** — the signing identity is the workflow run's
   ephemeral GitHub Actions OIDC token, recorded in the public
   [Rekor transparency log](https://docs.sigstore.dev/logging/overview/).
5. Attaches tarball, SBOM, SHA256SUMS, signature, and certificate to the
   GitHub Release.

To verify a release:

```bash
TAG="v1.5.0"
REPO="stateset/stateset-icommerce"

# Download artifacts
gh release download "$TAG" --repo "$REPO" \
  --pattern "stateset-icommerce-*.tar.gz" \
  --pattern "stateset-icommerce-*.SHA256SUMS" \
  --pattern "stateset-icommerce-*.SHA256SUMS.sig" \
  --pattern "stateset-icommerce-*.SHA256SUMS.pem"

# Verify the cosign signature on SHA256SUMS
cosign verify-blob \
  --certificate "stateset-icommerce-${TAG}.SHA256SUMS.pem" \
  --signature   "stateset-icommerce-${TAG}.SHA256SUMS.sig" \
  --certificate-identity-regexp \
    "^https://github.com/${REPO}/\.github/workflows/release-sign\.yml@refs/tags/v.*$" \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  "stateset-icommerce-${TAG}.SHA256SUMS"

# Then verify the tarball matches the signed checksum
sha256sum -c "stateset-icommerce-${TAG}.SHA256SUMS"
```

A successful verification proves that the artifacts were produced by the
expected GitHub Actions workflow at the expected tag, with the signature
publicly recorded in Rekor.

## Known Advisories

CI audits every tracked Rust lockfile with `scripts/ci/check_rust_audits.sh` and fails on any advisory, including unmaintained and unsound notices. It carries two exceptions, each for one advisory ID.

### RUSTSEC-2026-0543 — chrono is unmaintained

- **Affected crate**: `chrono` (direct dependency; `DateTime<Utc>` is in the public API)
- **Severity**: Informational. The advisory reports no vulnerability. The maintainer stopped work on the crate and recommends `jiff`.
- **Upstream fix**: None. No release clears the advisory.
- **Impact on this workspace**: None known. A later vulnerability in `chrono` would have a different advisory ID and would fail the audit.
- **Planned action**: Replace `chrono` with `jiff`. That changes the public API of every model, both database drivers and every binding, so it needs a major release.

### RUSTSEC-2026-0235 — rkyv 0.7 archive validation

- **Affected crate**: `rkyv` 0.7 (optional dependency of `rust_decimal`)
- **Severity**: Out-of-bounds read when a program validates an untrusted archive
- **Impact on this workspace**: **None.** No feature or target builds `rkyv`; Cargo only writes it into the lockfile. The audit script checks the complete normal and build graph of every manifest and fails if `rkyv` is ever compiled.

## Vulnerability History

### CVE-2026-119375 (RUSTSEC-2026-0459) — bundled SQLite returns uninitialized memory

- **Affected versions**: 2.8.0 and earlier. They bundle SQLite 3.46.0 through `libsqlite3-sys` 0.30.
- **Fixed**: in the release after 2.8.0, which bundles SQLite 3.54.1 (`rusqlite` 0.43, `libsqlite3-sys` 0.40).
- **Impact**: A process that opens a database file together with a crafted `-wal` file of a different page size can return stale bytes of its own memory from ordinary queries. The attack is local: the attacker must be able to write both files, and the store must open them. A store that only opens database files it created is not exposed.
- **Workaround for older versions**: Do not open a database file, or a `-wal` file beside it, that an untrusted party could have written.

### RUSTSEC-2026-0620 — curve25519-dalek AVX-512 scalar multiplication

- **Affected versions**: 2.8.0 and earlier depend on `curve25519-dalek` 4.1.3.
- **Fixed**: in the release after 2.8.0 (`curve25519-dalek` 5.1.0 through `ed25519-dalek` 3 and `x25519-dalek` 3).
- **Impact**: None for the published artifacts. The defect is in the AVX-512 backend, which `curve25519-dalek` 4 selects only when it is built with a nightly compiler. Every published crate and binding is built with the stable toolchain that `rust-toolchain.toml` pins.

---

Thank you for helping keep StateSet iCommerce and its users safe!
