-- Schedule anchor for non-monthly recurring bills.
-- A known (past or upcoming) due date that pins which months a quarterly/annual bill
-- falls in, and which weekday/phase a weekly/biweekly bill follows.
-- NULL = infer at runtime from the most recent matched payment.
ALTER TABLE recurring_bills ADD COLUMN anchor_date TEXT;
