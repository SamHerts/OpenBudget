use std::collections::HashMap;

use chrono::Datelike;
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::date_util::shift_ym;
use crate::error::AppResult;

const FINANCIAL_TABLES: &[&str] = &[
    "transfer_dismissals",
    "transfers",
    "bill_payments",
    "budget_overrides",
    "investment_holdings",
    "investment_statements",
    "investment_projection_settings",
    "mortgage_statements",
    "w2_forms",
    "tax_returns",
    "transactions",
    "paystubs",
    "balance_snapshots",
    "documents",
    "recurring_bills",
    "accounts",
];

async fn clear_financial_data_tx(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>) -> AppResult<()> {
    for table in FINANCIAL_TABLES {
        sqlx::query(&format!("DELETE FROM {table}"))
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// Seeds 6 months of realistic personal finance data for local exploration & UI testing.
pub async fn load_demo_data(pool: &SqlitePool) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    clear_financial_data_tx(&mut tx).await?;

    let cats: HashMap<String, String> =
        sqlx::query_as::<_, (String, String)>("SELECT name, id FROM categories")
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();

    let mut acct_ids = HashMap::new();
    let accounts: &[(&str, &str, &str, &str, &str, i64)] = &[
        ("Chase Total Checking", "JPMorgan Chase", "checking", "asset", "4821", 842_500),
        ("Ally High-Yield Savings", "Ally Bank", "savings", "asset", "9910", 3_650_000),
        ("Chase Sapphire Preferred", "JPMorgan Chase", "credit_card", "liability", "7742", 184_200),
        ("Fidelity Brokerage", "Fidelity", "investment", "asset", "3018", 7_240_000),
        ("Vanguard 401(k)", "Vanguard", "retirement", "asset", "6604", 12_850_000),
        ("Fidelity HSA", "Fidelity", "hsa", "asset", "1183", 1_120_000),
        ("Auto Loan", "Credit Union", "loan", "liability", "5520", 1_180_000),
    ];

    let now = crate::date_util::today();
    let cur_y = now.year();
    let cur_m = now.month() as i32;
    let today_str = crate::date_util::today_str();

    for (name, inst, atype, aclass, last4, bal) in accounts {
        let id = Uuid::new_v4().to_string();
        sqlx::query(
            r#"
            INSERT INTO accounts (id, name, institution, account_type, account_class, last_four, current_balance_cents, balance_updated_at, include_in_cash_flow)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            "#,
        )
        .bind(&id)
        .bind(name)
        .bind(inst)
        .bind(atype)
        .bind(aclass)
        .bind(last4)
        .bind(bal)
        .bind(&today_str)
        .bind(crate::db::models::default_include_in_cash_flow(atype))
        .execute(&mut *tx)
        .await?;
        acct_ids.insert(*name, id);
    }

    let checking = &acct_ids["Chase Total Checking"];
    let savings = &acct_ids["Ally High-Yield Savings"];
    let cc = &acct_ids["Chase Sapphire Preferred"];
    let brokerage = &acct_ids["Fidelity Brokerage"];
    let k401 = &acct_ids["Vanguard 401(k)"];
    let hsa = &acct_ids["Fidelity HSA"];
    let loan = &acct_ids["Auto Loan"];

    // 6 months of net-worth balance snapshots
    for step in (0..6).rev() {
        let (y, m) = shift_ym(cur_y, cur_m, -step);
        let snap_date = format!("{y:04}-{m:02}-28");
        let growth = (5 - step) as i64;
        let entries = [
            (checking, 720_000 + growth * 24_500),
            (savings, 3_100_000 + growth * 110_000),
            (cc, 155_000 + (growth % 3) * 14_600),
            (brokerage, 6_450_000 + growth * 158_000),
            (k401, 11_600_000 + growth * 250_000),
            (hsa, 940_000 + growth * 36_000),
            (loan, 1_405_000 - growth * 45_000),
        ];
        for (acct_id, bal) in entries {
            sqlx::query(
                r#"
                INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, notes)
                VALUES (?1, ?2, ?3, ?4, 'check_in', 'Monthly statement balance')
                "#,
            )
            .bind(Uuid::new_v4().to_string())
            .bind(acct_id)
            .bind(&snap_date)
            .bind(bal)
            .execute(&mut *tx)
            .await?;
        }
    }

    // 6 months of demo investment statements (Brokerage, 401k with employer match, HSA)
    let mut latest_brokerage_stmt = String::new();
    let mut latest_k401_stmt = String::new();
    let mut latest_hsa_stmt = String::new();
    let mut latest_demo_date = String::new();

    for step in (0..6).rev() {
        let (y, m) = shift_ym(cur_y, cur_m, -step);
        let stmt_date = format!("{y:04}-{m:02}-28");
        let period_start = format!("{y:04}-{m:02}-01");
        let growth = (5 - step) as i64;
        let mo_idx = growth + 1;
        latest_demo_date = stmt_date.clone();

        // Brokerage statement
        let b_stmt_id = Uuid::new_v4().to_string();
        let b_beg = 6_450_000 + (growth - 1).max(0) * 158_000;
        let b_end = 6_450_000 + growth * 158_000;
        let b_contrib = 50_000;
        let b_div = 14_200 + growth * 600;
        let b_gain = (b_end - b_beg - b_contrib).max(12_000);
        sqlx::query(
            r#"
            INSERT INTO investment_statements (
                id, account_id, statement_date, period_start,
                beginning_balance_cents, ending_balance_cents, cash_balance_cents, securities_value_cents,
                employee_contributions_cents, ytd_employee_contributions_cents,
                dividends_cents, ytd_dividends_cents, net_transfers_cents,
                gain_loss_cents, ytd_gain_loss_cents, prior_year_end_value_cents,
                estimated_annual_income_cents, notes
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, 125000, ?7, ?8, ?9, ?10, ?11, ?8, ?12, ?13, 6292000, 182400, 'Demo brokerage statement')
            "#,
        )
        .bind(&b_stmt_id)
        .bind(brokerage)
        .bind(&stmt_date)
        .bind(&period_start)
        .bind(b_beg)
        .bind(b_end)
        .bind(b_end - 125_000)
        .bind(b_contrib)
        .bind(b_contrib * mo_idx)
        .bind(b_div)
        .bind(b_div * mo_idx)
        .bind(b_gain)
        .bind(b_gain * mo_idx)
        .execute(&mut *tx)
        .await?;
        latest_brokerage_stmt = b_stmt_id;

        // 401(k) statement with employee deferral + employer match + vesting
        let k_stmt_id = Uuid::new_v4().to_string();
        let k_beg = 11_600_000 + (growth - 1).max(0) * 250_000;
        let k_end = 11_600_000 + growth * 250_000;
        let k_emp = 86_400;
        let k_er = 43_200;
        let k_gain = (k_end - k_beg - k_emp - k_er).max(25_000);
        let k_vested = (k_end as f64 * 0.92).round() as i64;
        sqlx::query(
            r#"
            INSERT INTO investment_statements (
                id, account_id, statement_date, period_start,
                beginning_balance_cents, ending_balance_cents, cash_balance_cents, securities_value_cents,
                employee_contributions_cents, employer_contributions_cents,
                ytd_employee_contributions_cents, ytd_employer_contributions_cents,
                fees_cents, net_transfers_cents, gain_loss_cents, ytd_gain_loss_cents,
                vested_balance_cents, prior_year_end_value_cents, notes
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?6, ?7, ?8, ?9, ?10, 450, ?11, ?12, ?13, ?14, 11350000, 'Demo 401(k) statement')
            "#,
        )
        .bind(&k_stmt_id)
        .bind(k401)
        .bind(&stmt_date)
        .bind(&period_start)
        .bind(k_beg)
        .bind(k_end)
        .bind(k_emp)
        .bind(k_er)
        .bind(k_emp * mo_idx)
        .bind(k_er * mo_idx)
        .bind(k_emp + k_er)
        .bind(k_gain)
        .bind(k_gain * mo_idx)
        .bind(k_vested)
        .execute(&mut *tx)
        .await?;
        latest_k401_stmt = k_stmt_id;

        // HSA statement
        let h_stmt_id = Uuid::new_v4().to_string();
        let h_beg = 940_000 + (growth - 1).max(0) * 36_000;
        let h_end = 940_000 + growth * 36_000;
        let h_emp = 30_000;
        let h_gain = (h_end - h_beg - h_emp).max(2_000);
        sqlx::query(
            r#"
            INSERT INTO investment_statements (
                id, account_id, statement_date, period_start,
                beginning_balance_cents, ending_balance_cents, cash_balance_cents, securities_value_cents,
                employee_contributions_cents, ytd_employee_contributions_cents,
                net_transfers_cents, gain_loss_cents, ytd_gain_loss_cents,
                prior_year_end_value_cents, notes
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, 100000, ?7, ?8, ?9, ?8, ?10, ?11, 904000, 'Demo HSA statement')
            "#,
        )
        .bind(&h_stmt_id)
        .bind(hsa)
        .bind(&stmt_date)
        .bind(&period_start)
        .bind(h_beg)
        .bind(h_end)
        .bind(h_end - 100_000)
        .bind(h_emp)
        .bind(h_emp * mo_idx)
        .bind(h_gain)
        .bind(h_gain * mo_idx)
        .execute(&mut *tx)
        .await?;
        latest_hsa_stmt = h_stmt_id;
    }

    // Seed demo holdings on the latest statements
    type DemoHolding<'a> = (&'a String, &'a String, &'a str, &'a str, &'a str, f64, i64, i64, Option<i64>, Option<i64>, Option<i64>);
    let demo_holdings: &[DemoHolding<'_>] = &[
        (brokerage, &latest_brokerage_stmt, "VOO", "Vanguard S&P 500 ETF", "us_equity", 68.5, 58000, 3_973_000, Some(3_120_000), Some(51_600), Some(130)),
        (brokerage, &latest_brokerage_stmt, "VXUS", "Vanguard Total International Stock ETF", "intl_equity", 210.0, 6400, 1_344_000, Some(1_180_000), Some(40_300), Some(300)),
        (brokerage, &latest_brokerage_stmt, "SCHD", "Schwab U.S. Dividend Equity ETF", "us_equity", 285.0, 3500, 997_500, Some(870_000), Some(34_900), Some(350)),
        (brokerage, &latest_brokerage_stmt, "BND", "Vanguard Total Bond Market ETF", "fixed_income", 108.2, 7400, 800_500, Some(820_000), Some(33_600), Some(420)),
        (k401, &latest_k401_stmt, "VFIAX", "Vanguard 500 Index Fund Admiral", "us_equity", 142.0, 56000, 7_952_000, None, Some(103_400), Some(130)),
        (k401, &latest_k401_stmt, "VTIAX", "Vanguard Total Intl Stock Index", "intl_equity", 720.0, 3700, 2_664_000, None, Some(79_900), Some(300)),
        (k401, &latest_k401_stmt, "VBTLX", "Vanguard Total Bond Market Index", "fixed_income", 1550.0, 1000, 1_550_000, None, Some(65_100), Some(420)),
        (k401, &latest_k401_stmt, "VNQ", "Vanguard Real Estate Index ETF", "real_estate", 72.0, 9500, 684_000, None, Some(25_300), Some(370)),
        (hsa, &latest_hsa_stmt, "VTI", "Vanguard Total Stock Market ETF", "us_equity", 31.875, 32000, 1_020_000, Some(840_000), Some(13_300), Some(130)),
    ];
    for (acct_id, stmt_id, sym, name, ac, qty, price, mv, cb, inc, ybps) in demo_holdings {
        let ug = cb.map(|c| mv - c);
        sqlx::query(
            r#"
            INSERT INTO investment_holdings (
                id, account_id, statement_id, as_of_date, symbol, name, asset_class,
                quantity, price_cents, market_value_cents, cost_basis_cents,
                unrealized_gain_cents, est_annual_income_cents, yield_bps
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(*acct_id)
        .bind(*stmt_id)
        .bind(&latest_demo_date)
        .bind(sym)
        .bind(name)
        .bind(ac)
        .bind(qty)
        .bind(price)
        .bind(mv)
        .bind(cb)
        .bind(ug)
        .bind(inc)
        .bind(ybps)
        .execute(&mut *tx)
        .await?;
    }

    // Recurring bills
    let bills_spec: &[(&str, &str, &str, &str, i64, i64)] = &[
        ("Apartment Rent", "Avalon Residential", "Housing & Rent", "Chase Total Checking", 215_000, 1),
        ("Electric Utility", "Metro Electric", "Utilities", "Chase Total Checking", 11_800, 12),
        ("Fiber Internet", "Verizon Fios", "Utilities", "Chase Sapphire Preferred", 7_999, 15),
        ("Auto Insurance", "Geico", "Insurance", "Chase Sapphire Preferred", 14_200, 18),
        ("Auto Loan Payment", "Credit Union Auto", "Transportation & Fuel", "Chase Total Checking", 45_000, 20),
        ("Streaming Bundle", "Netflix & Spotify", "Subscriptions", "Chase Sapphire Preferred", 3_248, 22),
    ];

    let mut bill_ids = HashMap::new();
    for (name, vendor, cat_name, acct_name, amt, due_day) in bills_spec {
        let id = Uuid::new_v4().to_string();
        sqlx::query(
            r#"
            INSERT INTO recurring_bills (id, name, vendor_pattern, category_id, account_id, expected_amount_cents, frequency, due_day, autopay)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'monthly', ?7, 1)
            "#,
        )
        .bind(&id)
        .bind(name)
        .bind(vendor)
        .bind(cats.get(*cat_name))
        .bind(&acct_ids[*acct_name])
        .bind(amt)
        .bind(due_day)
        .execute(&mut *tx)
        .await?;
        bill_ids.insert(*name, id);
    }

    // 6 months of transactions, paystubs & bill payment history
    for step in (0..6).rev() {
        let (y, m) = shift_ym(cur_y, cur_m, -step);
        let ym = format!("{y:04}-{m:02}");
        let jitter = ((step * 17) % 5) as i64;

        // 2 biweekly paystubs per month
        for day in [1, 15] {
            let pay_date = format!("{ym}-{day:02}");
            sqlx::query(
                r#"
                INSERT INTO paystubs (
                    id, pay_date, period_start, period_end, employer,
                    gross_pay_cents, net_pay_cents, federal_tax_cents, state_tax_cents,
                    fica_tax_cents, medicare_tax_cents, retirement_401k_cents, hsa_cents,
                    health_insurance_cents, employer_match_cents,
                    deposit_account_id, retirement_account_id, hsa_account_id
                )
                VALUES (?1, ?2, ?3, ?4, 'Acme Systems Inc', 540000, 326500, 86400, 27000, 33480, 7830, 43200, 15000, 14500, 21600, ?5, ?6, ?7)
                "#,
            )
            .bind(Uuid::new_v4().to_string())
            .bind(&pay_date)
            .bind(&pay_date)
            .bind(&pay_date)
            .bind(checking)
            .bind(k401)
            .bind(hsa)
            .execute(&mut *tx)
            .await?;

            // Matching payroll checking deposit
            sqlx::query(
                r#"
                INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, category_id, is_transfer)
                VALUES (?1, ?2, ?3, 'Acme Systems Payroll', 'DIRECT DEP ACME SYSTEMS PAYROLL', 326500, ?4, 0)
                "#,
            )
            .bind(Uuid::new_v4().to_string())
            .bind(checking)
            .bind(&pay_date)
            .bind(cats.get("Income / Salary"))
            .execute(&mut *tx)
            .await?;
        }

        // Monthly spending transactions
        let electric_amt = if step == 0 { 15_600 } else { 11_400 + jitter * 220 }; // anomaly spike in current month!
        let tx_items: &[(&String, u32, &str, i64, &str, i64)] = &[
            (checking, 1, "Avalon Residential", -215_000, "Housing & Rent", 0),
            (checking, 12, "Metro Electric", -electric_amt, "Utilities", 0),
            (cc, 3, "Trader Joe's", -(14_200 + jitter * 850), "Groceries", 0),
            (cc, 10, "Whole Foods Market", -(16_800 + jitter * 910), "Groceries", 0),
            (cc, 18, "Costco Wholesale", -(21_500 + jitter * 600), "Groceries", 0),
            (cc, 6, "Sweetgreen", -(1_850 + jitter * 120), "Dining & Coffee", 0),
            (cc, 11, "Blue Bottle Coffee", -(1_420 + jitter * 80), "Dining & Coffee", 0),
            (cc, 16, "Neighborhood Sushi", -(8_400 + jitter * 550), "Dining & Coffee", 0),
            (cc, 21, "Chipotle", -(1_690 + jitter * 90), "Dining & Coffee", 0),
            (cc, 15, "Verizon Fios", -7_999, "Utilities", 0),
            (cc, 18, "Geico Insurance", -14_200, "Insurance", 0),
            (checking, 20, "Credit Union Auto Loan", -45_000, "Transportation & Fuel", 0),
            (cc, 9, "Shell Oil", -(5_400 + jitter * 250), "Transportation & Fuel", 0),
            (cc, 14, "Amazon Marketplace", -(12_800 + jitter * 1_450), "Shopping", 0),
            (cc, 22, "Netflix", -2_299, "Subscriptions", 0),
            (cc, 22, "Spotify", -1_199, "Subscriptions", 0),
            (cc, 19, "AMC Theatres", -(4_200 + jitter * 200), "Entertainment", 0),
            (savings, 28, "Ally HYSA Interest", 12_400 + (5 - step) as i64 * 450, "Interest & Dividends", 0),
            // Internal credit card payment transfer (excluded from spending!)
            (checking, 25, "Chase Sapphire Autopay", -145_000, "Credit Card Payment", 1),
            (cc, 25, "Payment Thank You", 145_000, "Credit Card Payment", 1),
        ];

        for (acct, day, merchant, amt, cat_name, is_transfer) in tx_items {
            // For current month, skip dates in the future beyond today
            if step == 0 && *day > now.day() {
                continue;
            }
            let tx_date = format!("{ym}-{day:02}");
            sqlx::query(
                r#"
                INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, category_id, is_transfer)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                "#,
            )
            .bind(Uuid::new_v4().to_string())
            .bind(*acct)
            .bind(&tx_date)
            .bind(merchant)
            .bind(merchant.to_uppercase())
            .bind(amt)
            .bind(cats.get(*cat_name))
            .bind(is_transfer)
            .execute(&mut *tx)
            .await?;
        }

        // Bill payment records for history + drift calculation
        let bill_hist = [
            ("Apartment Rent", 215_000, 1),
            ("Electric Utility", electric_amt, 12),
            ("Fiber Internet", 7_999, 15),
            ("Auto Insurance", 14_200, 18),
            ("Auto Loan Payment", 45_000, 20),
            ("Streaming Bundle", 3_498, 22),
        ];
        for (bname, bamt, dday) in bill_hist {
            let is_paid = step > 0 || dday <= now.day();
            let due_date = format!("{ym}-{dday:02}");
            let status = if is_paid { "paid" } else { "upcoming" };
            let paid_date = is_paid.then(|| due_date.clone());
            sqlx::query(
                r#"
                INSERT INTO bill_payments (id, bill_id, billing_month, due_date, paid_date, amount_cents, status)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                "#,
            )
            .bind(Uuid::new_v4().to_string())
            .bind(&bill_ids[bname])
            .bind(&ym)
            .bind(&due_date)
            .bind(&paid_date)
            .bind(bamt)
            .bind(status)
            .execute(&mut *tx)
            .await?;
        }
    }

    crate::services::transfers::auto_match_in(&mut tx).await?;
    crate::services::mortgage_splits::rebuild_in(&mut tx).await?;

    tx.commit().await?;
    Ok(())
}

pub async fn clear_financial_data(pool: &SqlitePool) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    clear_financial_data_tx(&mut tx).await?;
    tx.commit().await?;
    Ok(())
}
