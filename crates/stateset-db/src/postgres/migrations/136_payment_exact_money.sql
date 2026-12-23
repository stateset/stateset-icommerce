-- Payment and refund amounts were stored as DECIMAL(12, 2). PostgreSQL rounds
-- a value to the column scale when it is written, so a payment in a
-- three-decimal currency (BHD, KWD, JOD, OMR, TND, LYD, IQD) lost its last
-- digit without an error, and an amount of 10^10 or more was refused with
-- `numeric field overflow`. SQLite stores the same amounts as exact text, so
-- the two backends disagreed about the money they held.
--
-- Use unconstrained NUMERIC, as migrations 107 and 134 do for carts, credit
-- and promotions: it stores each amount exactly, at the scale it was written
-- with. Removing the precision limit never rounds an existing value and does
-- not rewrite the table.
ALTER TABLE payments
    ALTER COLUMN amount TYPE NUMERIC,
    ALTER COLUMN amount_refunded TYPE NUMERIC;

ALTER TABLE refunds
    ALTER COLUMN amount TYPE NUMERIC;
