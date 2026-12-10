-- These inputs and computed balances are exact Rust Decimals. Fixed-scale
-- NUMERIC silently rounds on assignment, changing what the command authorizes.
ALTER TABLE credit_accounts
    ALTER COLUMN credit_limit TYPE NUMERIC,
    ALTER COLUMN available_credit TYPE NUMERIC,
    ALTER COLUMN current_balance TYPE NUMERIC,
    ALTER COLUMN hold_amount TYPE NUMERIC;

ALTER TABLE credit_transactions
    ALTER COLUMN amount TYPE NUMERIC,
    ALTER COLUMN running_balance TYPE NUMERIC;

ALTER TABLE credit_holds
    ALTER COLUMN hold_amount TYPE NUMERIC;

ALTER TABLE credit_reservations
    ALTER COLUMN amount TYPE NUMERIC;

ALTER TABLE item_costs
    ALTER COLUMN standard_cost TYPE NUMERIC,
    ALTER COLUMN average_cost TYPE NUMERIC,
    ALTER COLUMN last_cost TYPE NUMERIC,
    ALTER COLUMN material_cost TYPE NUMERIC,
    ALTER COLUMN labor_cost TYPE NUMERIC,
    ALTER COLUMN overhead_cost TYPE NUMERIC;

ALTER TABLE tax_rates
    ALTER COLUMN rate TYPE NUMERIC;

ALTER TABLE promotions
    ALTER COLUMN percentage_off TYPE NUMERIC,
    ALTER COLUMN fixed_amount_off TYPE NUMERIC,
    ALTER COLUMN max_discount_amount TYPE NUMERIC,
    ALTER COLUMN get_discount_percent TYPE NUMERIC,
    ALTER COLUMN bundle_discount TYPE NUMERIC;

ALTER TABLE promotion_usage
    ALTER COLUMN discount_amount TYPE NUMERIC;

ALTER TABLE warranties
    ALTER COLUMN max_coverage_amount TYPE NUMERIC,
    ALTER COLUMN deductible TYPE NUMERIC;
