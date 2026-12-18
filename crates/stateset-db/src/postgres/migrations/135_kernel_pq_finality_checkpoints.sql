-- Durable store for verified dual-family post-quantum hard finality checkpoints
-- (`VES_PQ_FINALITY_SHA384_V1`: ML-DSA-87 lattice + LMS-SHA256 / SLH-DSA-SHA2-128s hash-based).
CREATE TABLE IF NOT EXISTS kernel_pq_finality_checkpoints (
    epoch BIGINT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    store_id TEXT NOT NULL,
    start_sequence BIGINT NOT NULL,
    end_sequence BIGINT NOT NULL,
    merkle_root_sha384 TEXT NOT NULL,
    previous_checkpoint_sha384 TEXT,
    checkpoint_sha384 TEXT NOT NULL UNIQUE,
    quorum_threshold INTEGER NOT NULL,
    require_dual_family BOOLEAN NOT NULL,
    verified_witnesses_json JSONB NOT NULL,
    verified_families_json JSONB NOT NULL,
    checkpoint_json JSONB NOT NULL,
    anchored_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_kernel_pq_finality_scope
    ON kernel_pq_finality_checkpoints(tenant_id, store_id, epoch);
