-- Credit card reimbursement / statement credit offsets for recurring bills
-- (e.g. Amex Platinum Digital Entertainment Credit offsetting Peacock, Walmart+ Credit, Uber One Credit)
ALTER TABLE recurring_bills ADD COLUMN offset_cents INTEGER NOT NULL DEFAULT 0;
ALTER TABLE recurring_bills ADD COLUMN offset_pattern TEXT NOT NULL DEFAULT '';
ALTER TABLE recurring_bills ADD COLUMN offset_label TEXT NOT NULL DEFAULT '';
