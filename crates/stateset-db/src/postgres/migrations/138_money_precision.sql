-- These money columns were NUMERIC(12, 4), and the general ledger balances
-- NUMERIC(14, 4). NUMERIC(12, 4) refuses 100,000,000 and above with
-- `numeric field overflow`, and that is an ordinary amount in a
-- high-denomination currency: 150,000,000 rupiah or dong is a few thousand US
-- dollars. A supplier bill, a gift card, a subscription price, a tax
-- calculation or a stock receipt of that size failed on PostgreSQL and
-- succeeded on SQLite, which stores the same amounts as exact text.
--
-- Raise the precision to 28 digits, the most a `rust_decimal::Decimal`
-- guarantees, and keep the scale. Nothing else changes: a value still rounds
-- to four decimals as it did before, existing values are untouched, and
-- PostgreSQL does not rewrite a table when only the precision grows.
--
-- The scale stays because removing it would change how computed unit costs
-- and averages round on this backend, which is a separate decision. Four
-- decimals cover every ISO 4217 currency; an amount in a currency the engine
-- gives more (BTC and ETH, eight) still rounds to four here.
--
-- Left alone on purpose: quantities, weights and dimensions that share the
-- type, and `invoice_items.unit_price`, because invoice money is still capped
-- by the NUMERIC(12, 2) columns beside it (see migration 137).

ALTER TABLE ap_bill_items
    ALTER COLUMN amount TYPE NUMERIC(28, 4),
    ALTER COLUMN tax_amount TYPE NUMERIC(28, 4),
    ALTER COLUMN unit_price TYPE NUMERIC(28, 4);

ALTER TABLE ap_bills
    ALTER COLUMN amount_due TYPE NUMERIC(28, 4),
    ALTER COLUMN amount_paid TYPE NUMERIC(28, 4),
    ALTER COLUMN discount_amount TYPE NUMERIC(28, 4),
    ALTER COLUMN shipping_amount TYPE NUMERIC(28, 4),
    ALTER COLUMN subtotal TYPE NUMERIC(28, 4),
    ALTER COLUMN tax_amount TYPE NUMERIC(28, 4),
    ALTER COLUMN total_amount TYPE NUMERIC(28, 4);

ALTER TABLE ap_payment_allocations
    ALTER COLUMN amount TYPE NUMERIC(28, 4);

ALTER TABLE ap_payment_runs
    ALTER COLUMN total_amount TYPE NUMERIC(28, 4);

ALTER TABLE ap_payments
    ALTER COLUMN amount TYPE NUMERIC(28, 4);

ALTER TABLE ar_collection_activities
    ALTER COLUMN promise_to_pay_amount TYPE NUMERIC(28, 4);

ALTER TABLE ar_credit_memo_applications
    ALTER COLUMN applied_amount TYPE NUMERIC(28, 4);

ALTER TABLE ar_credit_memos
    ALTER COLUMN amount TYPE NUMERIC(28, 4),
    ALTER COLUMN applied_amount TYPE NUMERIC(28, 4),
    ALTER COLUMN unapplied_amount TYPE NUMERIC(28, 4);

ALTER TABLE ar_payment_applications
    ALTER COLUMN applied_amount TYPE NUMERIC(28, 4);

ALTER TABLE ar_write_offs
    ALTER COLUMN amount TYPE NUMERIC(28, 4);

ALTER TABLE billing_cycles
    ALTER COLUMN discount TYPE NUMERIC(28, 4),
    ALTER COLUMN subtotal TYPE NUMERIC(28, 4),
    ALTER COLUMN tax TYPE NUMERIC(28, 4),
    ALTER COLUMN total TYPE NUMERIC(28, 4);

ALTER TABLE cost_adjustments
    ALTER COLUMN adjustment_amount TYPE NUMERIC(28, 4),
    ALTER COLUMN new_cost TYPE NUMERIC(28, 4),
    ALTER COLUMN previous_cost TYPE NUMERIC(28, 4);

ALTER TABLE cost_layers
    ALTER COLUMN total_cost TYPE NUMERIC(28, 4),
    ALTER COLUMN unit_cost TYPE NUMERIC(28, 4);

ALTER TABLE cost_rollups
    ALTER COLUMN cost_change TYPE NUMERIC(28, 4),
    ALTER COLUMN labor_cost TYPE NUMERIC(28, 4),
    ALTER COLUMN material_cost TYPE NUMERIC(28, 4),
    ALTER COLUMN overhead_cost TYPE NUMERIC(28, 4),
    ALTER COLUMN previous_cost TYPE NUMERIC(28, 4),
    ALTER COLUMN total_cost TYPE NUMERIC(28, 4);

ALTER TABLE cost_transactions
    ALTER COLUMN total_cost TYPE NUMERIC(28, 4),
    ALTER COLUMN unit_cost TYPE NUMERIC(28, 4);

ALTER TABLE cost_variances
    ALTER COLUMN actual_cost TYPE NUMERIC(28, 4),
    ALTER COLUMN standard_cost TYPE NUMERIC(28, 4),
    ALTER COLUMN total_variance TYPE NUMERIC(28, 4),
    ALTER COLUMN variance_amount TYPE NUMERIC(28, 4);

ALTER TABLE credit_applications
    ALTER COLUMN annual_revenue TYPE NUMERIC(28, 4),
    ALTER COLUMN approved_limit TYPE NUMERIC(28, 4),
    ALTER COLUMN requested_limit TYPE NUMERIC(28, 4);

ALTER TABLE gift_card_transactions
    ALTER COLUMN amount TYPE NUMERIC(28, 4),
    ALTER COLUMN balance_after TYPE NUMERIC(28, 4);

ALTER TABLE gift_cards
    ALTER COLUMN current_balance TYPE NUMERIC(28, 4),
    ALTER COLUMN initial_balance TYPE NUMERIC(28, 4);

ALTER TABLE gl_account_balances
    ALTER COLUMN closing_balance TYPE NUMERIC(28, 4),
    ALTER COLUMN opening_balance TYPE NUMERIC(28, 4),
    ALTER COLUMN total_credits TYPE NUMERIC(28, 4),
    ALTER COLUMN total_debits TYPE NUMERIC(28, 4);

ALTER TABLE lots
    ALTER COLUMN cost_per_unit TYPE NUMERIC(28, 4);

ALTER TABLE purchase_order_items
    ALTER COLUMN unit_cost TYPE NUMERIC(28, 4);

ALTER TABLE receipt_items
    ALTER COLUMN unit_cost TYPE NUMERIC(28, 4);

ALTER TABLE rewards
    ALTER COLUMN value TYPE NUMERIC(28, 4);

ALTER TABLE ship_tasks
    ALTER COLUMN shipping_cost TYPE NUMERIC(28, 4);

ALTER TABLE subscription_items
    ALTER COLUMN line_total TYPE NUMERIC(28, 4),
    ALTER COLUMN unit_price TYPE NUMERIC(28, 4);

ALTER TABLE subscription_plan_items
    ALTER COLUMN unit_price TYPE NUMERIC(28, 4);

ALTER TABLE subscription_plans
    ALTER COLUMN discount_amount TYPE NUMERIC(28, 4),
    ALTER COLUMN price TYPE NUMERIC(28, 4),
    ALTER COLUMN setup_fee TYPE NUMERIC(28, 4);

ALTER TABLE subscriptions
    ALTER COLUMN discount_amount TYPE NUMERIC(28, 4),
    ALTER COLUMN price TYPE NUMERIC(28, 4);

ALTER TABLE tax_calculations
    ALTER COLUMN shipping_tax TYPE NUMERIC(28, 4),
    ALTER COLUMN subtotal TYPE NUMERIC(28, 4),
    ALTER COLUMN total_tax TYPE NUMERIC(28, 4),
    ALTER COLUMN total TYPE NUMERIC(28, 4);

ALTER TABLE tax_rates
    ALTER COLUMN fixed_amount TYPE NUMERIC(28, 4),
    ALTER COLUMN threshold_max TYPE NUMERIC(28, 4),
    ALTER COLUMN threshold_min TYPE NUMERIC(28, 4);

ALTER TABLE zone_shipping_methods
    ALTER COLUMN base_rate TYPE NUMERIC(28, 4);
