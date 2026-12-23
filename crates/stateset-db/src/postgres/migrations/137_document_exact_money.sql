-- Order, purchase order, shipment, supplier and warranty claim amounts were
-- stored as DECIMAL(12, 2). PostgreSQL rounds a value to the column scale when
-- it is written, so an amount in a three-decimal currency (BHD, KWD, JOD, OMR,
-- TND, LYD, IQD) lost its last digit without an error, and an amount of 10^10
-- or more (a routine total in IDR, VND or KRW) was refused with
-- `numeric field overflow`. SQLite stores the same amounts as exact text, so
-- the two backends disagreed about the documents they held.
--
-- The rounded columns also disagreed with their own rows: `orders.total_amount`
-- is NUMERIC(19, 4) and kept the exact sum while `orders.tax_amount` beside it
-- was rounded, and `purchase_order_items.unit_cost` is NUMERIC(12, 4) while the
-- line total computed from it was rounded.
--
-- Use unconstrained NUMERIC, as migrations 107, 134 and 136 do for carts,
-- credit, promotions, catalog and payments: it stores each amount exactly, at
-- the scale it was written with. Removing the precision limit never rounds an
-- existing value and does not rewrite the table.
--
-- Invoice amounts stay DECIMAL(12, 2) on purpose. Both backends round invoice
-- money to cents, SQLite in code and PostgreSQL through those columns, so
-- widening them alone would make the backends disagree.
ALTER TABLE orders
    ALTER COLUMN tax_amount TYPE NUMERIC,
    ALTER COLUMN shipping_amount TYPE NUMERIC,
    ALTER COLUMN discount_amount TYPE NUMERIC;

ALTER TABLE purchase_orders
    ALTER COLUMN subtotal TYPE NUMERIC,
    ALTER COLUMN tax_amount TYPE NUMERIC,
    ALTER COLUMN shipping_cost TYPE NUMERIC,
    ALTER COLUMN discount_amount TYPE NUMERIC,
    ALTER COLUMN total TYPE NUMERIC,
    ALTER COLUMN amount_paid TYPE NUMERIC;

ALTER TABLE purchase_order_items
    ALTER COLUMN line_total TYPE NUMERIC,
    ALTER COLUMN tax_amount TYPE NUMERIC,
    ALTER COLUMN discount_amount TYPE NUMERIC;

ALTER TABLE shipments
    ALTER COLUMN shipping_cost TYPE NUMERIC,
    ALTER COLUMN insurance_amount TYPE NUMERIC;

ALTER TABLE suppliers
    ALTER COLUMN minimum_order TYPE NUMERIC;

ALTER TABLE warranty_claims
    ALTER COLUMN repair_cost TYPE NUMERIC,
    ALTER COLUMN refund_amount TYPE NUMERIC;
