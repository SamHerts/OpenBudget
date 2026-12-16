-- Widen documents.document_kind CHECK constraint to include 'mortgage', 'w2', and 'tax_return'
-- and idempotently upgrade the untouched default Credit Card Autopay / Payment rule.
-- Executed with foreign_keys = OFF on the migration connection (SQLite 12-step table rebuild).

CREATE TABLE documents_new (
    id TEXT PRIMARY KEY NOT NULL,
    original_filename TEXT NOT NULL,
    stored_path TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    file_size_bytes INTEGER NOT NULL,
    sha256 TEXT NOT NULL UNIQUE,
    source TEXT NOT NULL DEFAULT 'upload',
    document_kind TEXT NOT NULL DEFAULT 'unknown' CHECK (
        document_kind IN ('statement', 'paystub', 'bill', 'balance_statement', 'mortgage', 'w2', 'tax_return', 'unknown')
    ),
    parser_used TEXT NOT NULL DEFAULT 'none',
    account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
    status TEXT NOT NULL DEFAULT 'staged' CHECK (
        status IN ('staged', 'committed', 'error', 'discarded')
    ),
    extracted_text TEXT,
    staged_payload_json TEXT,
    warnings_json TEXT NOT NULL DEFAULT '[]',
    error_message TEXT,
    statement_date TEXT,
    committed_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

INSERT INTO documents_new (
    id, original_filename, stored_path, mime_type, file_size_bytes, sha256,
    source, document_kind, parser_used, account_id, status,
    extracted_text, staged_payload_json, warnings_json, error_message,
    statement_date, committed_at, created_at
)
SELECT
    id, original_filename, stored_path, mime_type, file_size_bytes, sha256,
    source, document_kind, parser_used, account_id, status,
    extracted_text, staged_payload_json, warnings_json, error_message,
    statement_date, committed_at, created_at
FROM documents;

DROP TABLE documents;
ALTER TABLE documents_new RENAME TO documents;

CREATE INDEX IF NOT EXISTS idx_documents_status ON documents(status);
CREATE INDEX IF NOT EXISTS idx_documents_created ON documents(created_at DESC);

UPDATE categorization_rules
SET match_pattern = '(?i)(payment[\s\-]+thank\s+you|payment\s+received[\s\-]+thank|chase\s*credit\s*crd|amex\s*epayment|citi\s*autopay|capital\s*one\s*mobile\s*pmt|visa\s*payment|card\s*autopay)'
WHERE name = 'Credit Card Autopay / Payment'
  AND match_pattern IN (
    '(?i)(autopay|payment[\s\-]+thank\s+you|online\s*payment|chase\s*credit\s*crd|amex\s*epayment|citi\s*autopay|capital\s*one\s*mobile\s*pmt)',
    '(?i)(payment[\s\-]+thank\s+you|chase\s*credit\s*crd|amex\s*epayment|citi\s*autopay|capital\s*one\s*mobile\s*pmt|visa\s*payment|card\s*autopay)'
  );
