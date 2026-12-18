//! Database schema migration upgrade tests verifying foreign-key preservation
//! and data upgrades across SQLite schema versions.

use std::str::FromStr;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tempfile::TempDir;

use homebudget::db::init_db;

use crate::common::test_config;

#[tokio::test]
async fn test_migration_0004_preserves_document_fks_and_upgrades_cc_rule() {
    let tmp = TempDir::new().expect("temp dir");
    let mig_v3_dir = tmp.path().join("migrations_v3");
    std::fs::create_dir_all(&mig_v3_dir).unwrap();
    let src_mig_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    for fname in [
        "0001_initial_schema.sql",
        "0002_taxes_and_mortgages.sql",
        "0003_bill_credit_offsets.sql",
    ] {
        std::fs::copy(src_mig_dir.join(fname), mig_v3_dir.join(fname)).unwrap();
    }

    let config = test_config(tmp.path().join("data"));
    std::fs::create_dir_all(&config.data_dir).unwrap();

    // 1. Initialize DB at schema v3 (before migration 0004)
    let db_url = format!("sqlite://{}", config.db_path().display());
    let pre_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::from_str(&db_url)
                .unwrap()
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
    Migrator::new(mig_v3_dir.as_path())
        .await
        .unwrap()
        .run(&pre_pool)
        .await
        .unwrap();

    // Seed account, document, referencing transaction + balance snapshot, and old CC payment rule
    sqlx::query(
        "INSERT INTO accounts (id, name, institution, account_type, account_class, current_balance_cents)
         VALUES ('acct-1', 'Test Checking', 'Test Bank', 'checking', 'asset', 100000)",
    )
    .execute(&pre_pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO documents (id, original_filename, stored_path, mime_type, file_size_bytes, sha256, document_kind, status)
         VALUES ('doc-1', 'stmt.pdf', 'archive/stmt.pdf', 'application/pdf', 1024, 'sha-doc-1', 'statement', 'committed')",
    )
    .execute(&pre_pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, document_id)
         VALUES ('tx-1', 'acct-1', '2026-11-15', 'Coffee', 'Coffee', -500, 'doc-1')",
    )
    .execute(&pre_pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, document_id)
         VALUES ('snap-1', 'acct-1', '2026-11-30', 100000, 'statement', 'doc-1')",
    )
    .execute(&pre_pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO categorization_rules (id, name, priority, match_field, match_type, match_pattern, set_is_transfer)
         VALUES ('rule-cc', 'Credit Card Autopay / Payment', 5, 'any', 'regex',
                 '(?i)(autopay|payment[\\s\\-]+thank\\s+you|online\\s*payment|chase\\s*credit\\s*crd|amex\\s*epayment|citi\\s*autopay|capital\\s*one\\s*mobile\\s*pmt)', 1)",
    )
    .execute(&pre_pool)
    .await
    .unwrap();

    // Pre-0004 CHECK constraint must reject 'w2'
    let pre_w2 = sqlx::query(
        "INSERT INTO documents (id, original_filename, stored_path, mime_type, file_size_bytes, sha256, document_kind, status)
         VALUES ('doc-w2-pre', 'w2.pdf', 'archive/w2.pdf', 'application/pdf', 100, 'sha-w2-pre', 'w2', 'staged')",
    )
    .execute(&pre_pool)
    .await;
    assert!(pre_w2.is_err());

    pre_pool.close().await;

    // 2. Run init_db (applies migration 0004 and verifies PRAGMA foreign_key_check)
    let pool = init_db(&config)
        .await
        .expect("init_db upgrades from v3 to v4");

    // 3. Child FK references must be preserved (NOT set to NULL by DROP TABLE documents)
    let (tx_doc,): (Option<String>,) =
        sqlx::query_as("SELECT document_id FROM transactions WHERE id = 'tx-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tx_doc.as_deref(), Some("doc-1"));

    let (snap_doc,): (Option<String>,) =
        sqlx::query_as("SELECT document_id FROM balance_snapshots WHERE id = 'snap-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(snap_doc.as_deref(), Some("doc-1"));

    // 4. Widened CHECK constraint must accept 'mortgage', 'w2', and 'tax_return'
    for (id, kind) in [("doc-m", "mortgage"), ("doc-w2", "w2"), ("doc-tr", "tax_return")] {
        sqlx::query(
            "INSERT INTO documents (id, original_filename, stored_path, mime_type, file_size_bytes, sha256, document_kind, status)
             VALUES (?1, ?2, ?2, 'application/pdf', 100, ?1, ?3, 'staged')",
        )
        .bind(id)
        .bind(format!("{id}.pdf"))
        .bind(kind)
        .execute(&pool)
        .await
        .unwrap_or_else(|e| panic!("failed to insert document_kind='{kind}': {e}"));
    }

    // 5. Untouched default CC payment rule regex was upgraded
    let (pattern,): (String,) =
        sqlx::query_as("SELECT match_pattern FROM categorization_rules WHERE id = 'rule-cc'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(pattern.contains(r"payment\s+received"));
}
