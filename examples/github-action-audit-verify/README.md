# CI Offline Commerce Audit Verification Workflow

Copy [`audit-verify.yml`](audit-verify.yml) into `.github/workflows/verify-commerce-audit.yml` in any storefront or agent repository to verify exported `KernelAudit` JSON bundles on every pull request and release using zero-dependency `stateset-verify`.

- Verifies every entry in the canonical RFC-8785 (`sha256-jcs-v1`) hash chain.
- Optionally cross-checks an externally retained `--pin` checkpoint to detect history-rewrite or truncation attacks.
- Exits `0` on valid bundles and `1` immediately if even `$0.01` was altered.
