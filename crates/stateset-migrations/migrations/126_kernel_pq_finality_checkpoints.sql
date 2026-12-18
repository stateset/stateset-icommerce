-- Durable store for verified dual-family post-quantum hard finality checkpoints
-- (`VES_PQ_FINALITY_SHA384_V1`: ML-DSA-87 lattice + LMS-SHA256 / SLH-DSA-SHA2-128s hash-based).
CREATE TABLE IF NOT EXISTS kernel_pq_finality_checkpoints (
    epoch INTEGER PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    store_id TEXT NOT NULL,
    start_sequence INTEGER NOT NULL,
    end_sequence INTEGER NOT NULL,
    merkle_root_sha384 TEXT NOT NULL,
    previous_checkpoint_sha384 TEXT,
    checkpoint_sha384 TEXT NOT NULL UNIQUE,
    quorum_threshold INTEGER NOT NULL,
    require_dual_family INTEGER NOT NULL,
    verified_witnesses_json TEXT NOT NULL CHECK (json_valid(verified_witnesses_json)),
    verified_families_json TEXT NOT NULL CHECK (json_valid(verified_families_json)),
    checkpoint_json TEXT NOT NULL CHECK (json_valid(checkpoint_json)),
    anchored_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_kernel_pq_finality_scope
    ON kernel_pq_finality_checkpoints(tenant_id, store_id, epoch);
