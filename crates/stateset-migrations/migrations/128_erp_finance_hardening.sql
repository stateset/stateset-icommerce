-- ERP finance & operations hardening:
-- 1. AR credit-memo currency tracking + backfill from linked invoices.
-- 2. AP duplicate supplier-reference unique partial index (non-cancelled bills).
-- 3. Transactional settlement idempotency table.
-- 4. Fixed assets opening balance & units-of-production columns.
-- 5. Landed cost columns on receipts & receipt_items.
-- 6. Partial payment capture tracking, subscription pending plan changes, and return settlement links.

ALTER TABLE ar_credit_memos ADD COLUMN currency TEXT NOT NULL DEFAULT 'USD';

UPDATE ar_credit_memos
SET currency = (
    SELECT i.currency FROM invoices i WHERE i.id = ar_credit_memos.original_invoice_id
)
WHERE original_invoice_id IS NOT NULL
  AND EXISTS (SELECT 1 FROM invoices i WHERE i.id = ar_credit_memos.original_invoice_id);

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
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (scope, idempotency_key)
);

ALTER TABLE fixed_assets ADD COLUMN opening_accumulated_depreciation TEXT NOT NULL DEFAULT '0';
ALTER TABLE fixed_assets ADD COLUMN opening_depreciated_periods INTEGER NOT NULL DEFAULT 0;
ALTER TABLE fixed_assets ADD COLUMN total_estimated_units TEXT;
ALTER TABLE fixed_assets ADD COLUMN units_produced TEXT NOT NULL DEFAULT '0';

ALTER TABLE receipts ADD COLUMN freight_cost TEXT NOT NULL DEFAULT '0';
ALTER TABLE receipts ADD COLUMN duty_cost TEXT NOT NULL DEFAULT '0';
ALTER TABLE receipts ADD COLUMN other_landed_cost TEXT NOT NULL DEFAULT '0';
ALTER TABLE receipt_items ADD COLUMN allocated_landed_cost TEXT NOT NULL DEFAULT '0';

ALTER TABLE payments ADD COLUMN amount_captured TEXT NOT NULL DEFAULT '0';
UPDATE payments
SET amount_captured = amount
WHERE status IN ('completed', 'partially_refunded', 'refunded', 'disputed');

ALTER TABLE subscriptions ADD COLUMN pending_plan_id TEXT;

ALTER TABLE returns ADD COLUMN store_credit_id TEXT;
ALTER TABLE returns ADD COLUMN exchange_order_id TEXT;
