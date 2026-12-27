-- ERP finance & operations hardening (PostgreSQL twin of SQLite 128_erp_finance_hardening.sql).

ALTER TABLE ar_credit_memos ADD COLUMN IF NOT EXISTS currency TEXT NOT NULL DEFAULT 'USD';

UPDATE ar_credit_memos cm
SET currency = i.currency
FROM invoices i
WHERE cm.original_invoice_id = i.id;

CREATE UNIQUE INDEX IF NOT EXISTS idx_ap_bills_supplier_reference_unique
    ON ap_bills(supplier_id, LOWER(TRIM(reference_number)))
    WHERE reference_number IS NOT NULL
      AND TRIM(reference_number) <> ''
      AND status != 'cancelled';

CREATE TABLE IF NOT EXISTS settlement_idempotency_keys (
    scope TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    payload_hash TEXT NOT NULL,
    result_json TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (scope, idempotency_key)
);

ALTER TABLE fixed_assets ADD COLUMN IF NOT EXISTS opening_accumulated_depreciation NUMERIC NOT NULL DEFAULT 0;
ALTER TABLE fixed_assets ADD COLUMN IF NOT EXISTS opening_depreciated_periods INTEGER NOT NULL DEFAULT 0;
ALTER TABLE fixed_assets ADD COLUMN IF NOT EXISTS total_estimated_units NUMERIC;
ALTER TABLE fixed_assets ADD COLUMN IF NOT EXISTS units_produced NUMERIC NOT NULL DEFAULT 0;

ALTER TABLE receipts ADD COLUMN IF NOT EXISTS freight_cost NUMERIC NOT NULL DEFAULT 0;
ALTER TABLE receipts ADD COLUMN IF NOT EXISTS duty_cost NUMERIC NOT NULL DEFAULT 0;
ALTER TABLE receipts ADD COLUMN IF NOT EXISTS other_landed_cost NUMERIC NOT NULL DEFAULT 0;
ALTER TABLE receipt_items ADD COLUMN IF NOT EXISTS allocated_landed_cost NUMERIC NOT NULL DEFAULT 0;

ALTER TABLE payments ADD COLUMN IF NOT EXISTS amount_captured NUMERIC NOT NULL DEFAULT 0;
UPDATE payments
SET amount_captured = amount
WHERE status IN ('completed', 'partially_refunded', 'refunded', 'disputed')
  AND amount_captured = 0;

ALTER TABLE subscriptions ADD COLUMN IF NOT EXISTS pending_plan_id UUID;

ALTER TABLE returns ADD COLUMN IF NOT EXISTS store_credit_id UUID;
ALTER TABLE returns ADD COLUMN IF NOT EXISTS exchange_order_id UUID;
