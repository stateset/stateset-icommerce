# Zero-Dependency Python Offline Audit Verifier (`sha256-jcs-v1`)

Verify StateSet iCommerce `KernelAudit` bundles independently using **only Python 3's standard library** (`hashlib`, `json`, `argparse`) — zero `pip install`s and zero database access required. Matches `stateset-verify` (Node.js) and the browser Web Crypto verifier byte-for-byte.

```bash
# Run built-in self-test (valid bundle + 1¢ tamper + truncation detection):
python3 examples/verify-python/verify_audit_bundle.py --self-test

# Verify an exported audit bundle offline:
python3 examples/verify-python/verify_audit_bundle.py --bundle ./audit-bundle.json

# Verify with an externally retained checkpoint pin (catches full history rewrites):
python3 examples/verify-python/verify_audit_bundle.py \
  --bundle ./audit-bundle.json \
  --pin ./pinned-checkpoint.json
```
