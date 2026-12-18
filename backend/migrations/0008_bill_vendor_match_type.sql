-- Add configurable vendor match mode (contains, starts_with, exact, regex) to recurring bills
-- so bills can use editable regex patterns matching categorization rules while keeping existing
-- literal substring patterns backwards-compatible.
ALTER TABLE recurring_bills
    ADD COLUMN vendor_match_type TEXT NOT NULL DEFAULT 'contains';
