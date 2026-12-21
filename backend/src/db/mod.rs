pub mod models;

use std::str::FromStr;
use std::time::Duration;

use anyhow::Context;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{ConnectOptions, Connection, SqlitePool};
use uuid::Uuid;

use crate::config::AppConfig;

pub async fn init_db(config: &AppConfig) -> anyhow::Result<SqlitePool> {
    tokio::fs::create_dir_all(&config.data_dir)
        .await
        .context("creating data dir")?;
    tokio::fs::create_dir_all(config.inbox_dir())
        .await
        .context("creating inbox dir")?;
    tokio::fs::create_dir_all(config.archive_dir())
        .await
        .context("creating archive dir")?;

    let db_path = config.db_path();
    let db_url = format!("sqlite://{}", db_path.display());
    let connect_options = SqliteConnectOptions::from_str(&db_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10));

    // Run migrations on a dedicated connection with foreign_keys = OFF so SQLite
    // table-rebuild migrations (e.g. 0004) follow the 12-step ALTER TABLE procedure
    // without triggering ON DELETE SET NULL or FK constraint failures on referencing rows.
    let mut mig_conn = connect_options
        .clone()
        .foreign_keys(false)
        .connect()
        .await
        .context("connecting to SQLite database for migrations")?;

    sqlx::migrate!("./migrations")
        .run(&mut mig_conn)
        .await
        .context("running SQLite migrations")?;

    let fk_violations: Vec<(String, i64, String, i64)> =
        sqlx::query_as("PRAGMA foreign_key_check")
            .fetch_all(&mut mig_conn)
            .await
            .context("verifying SQLite foreign key integrity after migrations")?;
    if !fk_violations.is_empty() {
        anyhow::bail!("SQLite foreign_key_check failed after migrations: {fk_violations:?}");
    }
    mig_conn.close().await.ok();

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(connect_options)
        .await
        .context("connecting to SQLite database")?;

    seed_defaults(&pool).await?;

    // Link transfer pairs already in the ledger (e.g. after upgrading to transfer tracking).
    // Idempotent; a failure here must not keep the app from starting.
    if let Err(e) = crate::services::transfers::auto_match(&pool).await {
        tracing::warn!("automatic transfer matching at startup failed: {e}");
    }
    // Split mortgage payments into principal / interest / escrow (derived data).
    if let Err(e) = crate::services::mortgage_splits::rebuild(&pool).await {
        tracing::warn!("rebuilding mortgage payment splits at startup failed: {e}");
    }

    Ok(pool)
}

pub async fn seed_defaults(pool: &SqlitePool) -> anyhow::Result<()> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM categories")
        .fetch_one(pool)
        .await?;

    if count > 0 {
        return Ok(());
    }

    type SeedCategory<'a> = (&'a str, &'a str, &'a str, &'a str, Option<i64>, i64, i64);
    let defaults: &[SeedCategory<'_>] = &[
        ("Housing & Rent", "expense", "#6366f1", "home", Some(220_000), 10, 0),
        ("Utilities", "expense", "#0ea5e9", "zap", Some(30_000), 20, 0),
        ("Groceries", "expense", "#10b981", "shopping-cart", Some(70_000), 30, 0),
        ("Dining & Coffee", "expense", "#f59e0b", "utensils", Some(45_000), 40, 0),
        ("Transportation & Fuel", "expense", "#3b82f6", "car", Some(30_000), 50, 0),
        ("Subscriptions", "expense", "#8b5cf6", "repeat", Some(15_000), 60, 0),
        ("Shopping", "expense", "#ec4899", "shopping-bag", Some(40_000), 70, 0),
        ("Healthcare", "expense", "#ef4444", "heart-pulse", Some(20_000), 80, 0),
        ("Insurance", "expense", "#14b8a6", "shield", Some(25_000), 90, 0),
        ("Entertainment", "expense", "#a855f7", "film", Some(20_000), 100, 0),
        ("Travel", "expense", "#06b6d4", "plane", None, 110, 0),
        ("Personal Care", "expense", "#f97316", "sparkles", Some(15_000), 120, 0),
        ("Home & Maintenance", "expense", "#84cc16", "wrench", Some(20_000), 130, 0),
        ("Taxes & Fees", "expense", "#64748b", "landmark", None, 140, 0),
        ("Income / Salary", "income", "#22c55e", "banknote", None, 200, 1),
        ("Interest & Dividends", "income", "#16a34a", "trending-up", None, 210, 1),
        ("Credit Card Payment", "transfer", "#94a3b8", "credit-card", None, 300, 1),
        ("Transfer", "transfer", "#94a3b8", "arrow-left-right", None, 310, 1),
        ("Savings & Investment", "savings", "#059669", "piggy-bank", None, 320, 1),
        ("Uncategorized", "expense", "#71717a", "help-circle", None, 999, 1),
    ];

    let mut tx = pool.begin().await?;
    let mut cat_ids = std::collections::HashMap::new();
    for (name, kind, color, icon, budget, sort_order, is_system) in defaults {
        let id = Uuid::new_v4().to_string();
        sqlx::query(
            r#"
            INSERT INTO categories (id, name, kind, color, icon, monthly_budget_cents, sort_order, is_system)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
        )
        .bind(&id)
        .bind(name)
        .bind(kind)
        .bind(color)
        .bind(icon)
        .bind(budget)
        .bind(sort_order)
        .bind(is_system)
        .execute(&mut *tx)
        .await?;
        cat_ids.insert(*name, id);
    }

    // Seed smart starter deterministic rules
    type StarterRule<'a> = (&'a str, i64, &'a str, &'a str, &'a str, Option<&'a str>, Option<i64>);
    let starter_rules: &[StarterRule<'_>] = &[
        ("Credit Card Autopay / Payment", 10, "regex", r"(?i)(payment[\s\-]+thank\s+you|payment\s+received[\s\-]+thank|chase\s*credit\s*crd|amex\s*epayment|citi\s*autopay|capital\s*one\s*mobile\s*pmt|visa\s*payment|card\s*autopay)", "Credit Card Payment", None, Some(1)),
        ("Internal Transfer", 15, "regex", r"(?i)(online\s*transfer|ach\s*transfer|xfer|trnsfer|instant\s*transfer|transfer\s+from\s+linked|transfer\s+to\s+sav|transfer\s+from\s+sav|m1\s+finance\s*\(mofi)", "Transfer", None, Some(1)),
        ("Payroll Direct Deposit", 20, "regex", r"(?i)(payroll|direct\s*dep|adp\s*payroll|workday\s*pay|gusto\s*pay|ut-battelle)", "Income / Salary", None, Some(0)),
        ("Mortgage & Housing", 30, "regex", r"(?i)(pennymac|mortgage|rent\s*payment)", "Housing & Rent", None, Some(0)),
        ("Groceries — Major Chains", 40, "regex", r"(?i)(trader\s*joe|whole\s*foods|kroger|safeway|publix|aldi|wegmans|costco\s*whse|heb\s|sprouts|meijer|target\s*grocery)", "Groceries", None, None),
        ("Dining & Coffee", 50, "regex", r"(?i)(starbucks|chipotle|panera|sweetgreen|chick-fil-a|doordash|uber\s*eats|grubhub|dunkin|mcdonald|shake\s*shack|cafe|coffee|bakery|grill|bistro|pizza|sushi|taqueria)", "Dining & Coffee", None, None),
        ("Utilities & Internet", 60, "regex", r"(?i)(electric|power\s*co|water\s*dept|con\s*edison|pg&e|duke\s*energy|knox\s*util|kub\s*paymnt|hallsdale-powell|ums\s*bill|comcast|xfinity|verizon\s*fios|at&t\s*fiber|spectrum|t-mobile|national\s*grid)", "Utilities", None, None),
        ("Insurance", 65, "regex", r"(?i)(usaa\s*p&c|geico|progressive|state\s*farm|allstate|liberty\s*mutual)", "Insurance", None, None),
        ("Subscriptions & Streaming", 70, "regex", r"(?i)(netflix|spotify|hulu|disney\+|apple\.com/bill|icloud|youtube\s*premium|amazon\s*prime|openai|anthropic|github|cloudflare|nyt\s*digital)", "Subscriptions", None, None),
        ("Fuel & Transit", 80, "regex", r"(?i)(costco\s*gas|shell\s*oil|chevron|exxon|mobil|bp\s*#|sunoco|wawa|sheetz|uber\s*trip|lyft|mta|metro|ezpass|toll)", "Transportation & Fuel", None, None),
        ("Shopping — Online & Retail", 90, "regex", r"(?i)(amazon|amzn|target|walmart|best\s*buy|ikea|home\s*depot|lowe's|apple\s*store)", "Shopping", None, None),
        ("Healthcare & Pharmacy", 100, "regex", r"(?i)(cvs/pharmacy|walgreens|rite\s*aid|quest\s*diag|labcorp|dental|clinic|hospital|medical|pharmacy)", "Healthcare", None, None),
        ("Interest & Dividends", 110, "regex", r"(?i)(interest\s*payment|interest\s*earned|interest\s*application|dividend\s*paid|dividend|hysa\s*interest|rewards\s*cash\s*back)", "Interest & Dividends", None, Some(0)),
    ];

    for (name, priority, match_type, pattern, cat_name, set_merchant, is_transfer) in starter_rules {
        if let Some(cat_id) = cat_ids.get(cat_name) {
            sqlx::query(
                r#"
                INSERT INTO categorization_rules
                    (id, name, priority, match_field, match_type, match_pattern, set_category_id, set_merchant, set_is_transfer, is_active)
                VALUES (?1, ?2, ?3, 'any', ?4, ?5, ?6, ?7, ?8, 1)
                "#,
            )
            .bind(Uuid::new_v4().to_string())
            .bind(name)
            .bind(priority)
            .bind(match_type)
            .bind(pattern)
            .bind(cat_id)
            .bind(set_merchant)
            .bind(is_transfer)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;
    Ok(())
}

pub async fn get_setting(pool: &SqlitePool, key: &str) -> sqlx::Result<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM app_settings WHERE key = ?1")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| r.0))
}

pub async fn set_setting(pool: &SqlitePool, key: &str, value: &str) -> sqlx::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO app_settings (key, value, updated_at)
        VALUES (?1, ?2, datetime('now'))
        ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')
        "#,
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await?;
    Ok(())
}
