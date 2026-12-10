CREATE INDEX IF NOT EXISTS idx_kernel_receipt_key_history
    ON kernel_receipt_audit_log(idempotency_key, sequence DESC);
