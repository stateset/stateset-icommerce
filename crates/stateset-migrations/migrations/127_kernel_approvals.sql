-- Persistent multi-agent approval queue for governed kernel commands.
CREATE TABLE IF NOT EXISTS kernel_approval_requests (
    id TEXT PRIMARY KEY,
    command_type TEXT NOT NULL,
    idempotency_key TEXT NOT NULL UNIQUE,
    requested_by TEXT NOT NULL,
    tenant_id TEXT,
    store_id TEXT,
    scope TEXT NOT NULL,
    reason TEXT,
    amount TEXT,
    currency TEXT,
    payload_summary TEXT NOT NULL DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'approved', 'denied', 'expired', 'cancelled')),
    decided_by TEXT,
    decision_note TEXT,
    decided_at TEXT,
    expires_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_kernel_approvals_status_created
    ON kernel_approval_requests (status, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_kernel_approvals_scope_status
    ON kernel_approval_requests (tenant_id, store_id, status);

CREATE INDEX IF NOT EXISTS idx_kernel_approvals_requested_by
    ON kernel_approval_requests (requested_by, created_at DESC);
