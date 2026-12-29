# Versioning

This book represents the **latest** documentation from the main branch.

## Semantic Versioning

iCommerce follows [Semantic Versioning](https://semver.org/):

- **Major** (`X.0.0`): Breaking changes to stable public surfaces
- **Minor** (`X.Y.0`): Backward-compatible additions and new capabilities
- **Patch** (`X.Y.Z`): Bug fixes, security fixes, performance work, and documentation updates

## Current Line

The current workspace release is `v2.9.1`. Within the `v2.x` line, new
capabilities ship in minor releases. Breaking changes to documented stable
surfaces require a new major release.

## Compatibility for v1 Consumers

The `v1.0.0` contract is active for the published `v1.x` line:

- Patch releases in `v1.x` are non-breaking bug, security, performance, and
  documentation updates.
- Minor releases in `v1.x` are additive for the documented stable surfaces.
- Stable surfaces for `v1.x` are the curated Rust SDK and embedded preludes,
  language binding version line, MCP tool names and schemas, CLI flags, policy
  YAML, and additive SQLite migrations.
- Deprecations require runtime warnings and documentation updates, and remain
  supported for at least two minor releases and 90 days before removal in the
  next major.
- `v1.0.x` is the initial stabilization line: critical regressions and security
  fixes are eligible for backport there until `v1.5.0` ships. After that, the
  latest `v1.y` and previous `v1.(y-1)` lines receive security and
  release-blocking bug backports.

## Current Release

**v2.9.1** hardens atomic order shipping, MCP partial fulfillment, idempotent
refund recovery, transactional GL auto-posting, single-path month-end close, and
4-surface cross-interface conformance across Rust, Node.js, Governed MCP, and
Python on the frozen `1,227`-tool (`809/809` audited SDK methods, `661/661`
governed mutations) `v2.9.x` surface. See the
[2.9.1 release notes](https://github.com/stateset/stateset-icommerce/blob/master/docs/releases/2.9.1.md)
and [changelog](https://github.com/stateset/stateset-icommerce/blob/master/CHANGELOG.md).

## Compatibility Guarantees

| Layer | Guarantee |
|-------|-----------|
| Rust API (`Commerce`, `AsyncCommerce`) | Stable within major version |
| Language bindings | Match Rust API version |
| MCP tool names | Stable once shipped (1,227 tools frozen during stabilization) — tools are never renamed, only deprecated |
| MCP tool schemas | Backward compatible — new optional fields may be added |
| SQLite store-file format | Additive checksum-verified migrations (`001`–`128+`); documented in [Store-File Format Specification (v1)](advanced/store-file-format.md) and guarded by cross-release upgrade tests |
| Cross-interface semantics | Pinned by `bindings/test-vectors/business-outcomes-v1.json` across Rust, Node, Python, and Governed MCP |
| Policy YAML / JSON format | Stable within major version |
| CLI flags | Stable — new flags are added, existing flags are not removed |
| VES v1.0 wire format | Immutable — versioned protocol, new versions are additive |

## Deprecation Policy

When a feature is deprecated:

1. It continues to work for at least one minor version
2. A deprecation warning is emitted at runtime
3. Documentation is updated with the replacement
4. The feature is removed in the next major version

## Upgrade Path

### Tier Upgrades

Tier upgrades are non-breaking — your database, policies, and configuration carry forward:

```
Tier 1 → Tier 2: Add .stateset/sync.json
Tier 2 → Tier 3: Add chain RPC URL to sync.json
```

### Version Upgrades

```bash
# Update the CLI
npm install -g @stateset/cli@latest

# Migrations run automatically on first connection
stateset "show me all customers"   # triggers any pending migrations
```

## Documentation for older releases

`docs/src/` always tracks `master`. There is no separate copy of the book per
release: every release is an annotated git tag, so the documentation for any
published version is the `docs/src/` tree at that tag.

```bash
git show v2.0.0:docs/src/getting-started.md   # read one page at a release
git worktree add ../docs-v2.0.0 v2.0.0       # or check the whole book out
```

See `RELEASING.md` for the release procedure.

For exact guarantee boundaries and current open trust gaps, see [Trust Foundation](trust-foundation.md).
