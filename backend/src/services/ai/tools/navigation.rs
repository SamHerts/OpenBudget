use serde_json::Value;
use sqlx::SqlitePool;

use crate::error::AppResult;
use crate::services::ai::tools::definitions::UiNavigationAction;
use crate::services::ai::tools::handlers::{
    resolve_account_id, resolve_bill_id, resolve_category_id,
};

pub async fn build_validated_navigation(
    pool: &SqlitePool,
    args: &Value,
) -> AppResult<(UiNavigationAction, bool)> {
    let kind = args["kind"]
        .as_str()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "dashboard".to_string());
    let primary = args["primary"].as_bool().unwrap_or(true);
    let label = args["label"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("Open {kind}"));

    let str_opt = |key: &str| -> Option<String> {
        args[key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
    };

    let action = match kind.as_str() {
        "transactions" => {
            let category_id = if let Some(cat) = str_opt("category") {
                resolve_category_id(pool, &cat).await?
            } else {
                None
            };
            let account_id = if let Some(acct) = str_opt("account") {
                resolve_account_id(pool, &acct).await?
            } else {
                None
            };
            let min_amount_cents = args["min_amount_dollars"]
                .as_f64()
                .map(|d| (d.abs() * 100.0).round() as i64);
            let max_amount_cents = args["max_amount_dollars"]
                .as_f64()
                .map(|d| (d.abs() * 100.0).round() as i64);
            let chart_mode = str_opt("chart_mode").filter(|m| {
                matches!(m.as_str(), "none" | "monthly" | "category" | "merchant")
            });
            let direction =
                str_opt("direction").filter(|d| matches!(d.as_str(), "all" | "expense" | "income"));
            let sort_by = str_opt("sort_by").filter(|s| {
                matches!(
                    s.as_str(),
                    "date_desc" | "date_asc" | "amount_desc" | "amount_asc"
                )
            });

            UiNavigationAction::Transactions {
                label: label.clone(),
                search: str_opt("search"),
                merchant: str_opt("merchant"),
                account_id,
                category_id,
                month: str_opt("month"),
                from_date: str_opt("from_date"),
                to_date: str_opt("to_date"),
                direction,
                include_transfers: args["include_transfers"].as_bool(),
                include_excluded: args["include_excluded"].as_bool(),
                min_amount_cents,
                max_amount_cents,
                sort_by,
                chart_mode,
                highlight_tx_id: str_opt("highlight_tx_id"),
                context_title: str_opt("context_title").or(Some(label)),
                context_subtitle: str_opt("context_subtitle"),
            }
        }
        "networth" => {
            let section_raw = str_opt("section");
            if section_raw.as_deref() == Some("mortgage") {
                UiNavigationAction::Mortgage {
                    label,
                    section: Some("chart".to_string()),
                }
            } else {
                let months = args["months"].as_i64().map(|m| match m {
                    0 => 0,
                    ..=6 => 6,
                    7..=12 => 12,
                    _ => 24,
                });
                let section = section_raw
                    .filter(|s| matches!(s.as_str(), "kpis" | "chart" | "accounts"));
                let highlight_account_id = if let Some(acct) = str_opt("account") {
                    resolve_account_id(pool, &acct).await?
                } else {
                    None
                };
                UiNavigationAction::Networth {
                    label,
                    months,
                    section,
                    highlight_account_id,
                }
            }
        }
        "mortgage" => {
            let section = str_opt("section").filter(|s| {
                matches!(s.as_str(), "kpis" | "equity" | "chart" | "calculator" | "history")
            });
            UiNavigationAction::Mortgage { label, section }
        }
        "investments" => {
            let section = str_opt("section").filter(|s| {
                matches!(
                    s.as_str(),
                    "kpis"
                        | "accounts"
                        | "performance"
                        | "holdings"
                        | "allocation"
                        | "projections"
                        | "statements"
                )
            });
            let account_id = if let Some(acct) = str_opt("account") {
                resolve_account_id(pool, &acct).await?
            } else {
                None
            };
            UiNavigationAction::Investments {
                label,
                section,
                account_id,
            }
        }
        "documents" => {
            let document_kind = str_opt("document_kind").filter(|k| {
                matches!(
                    k.as_str(),
                    "statement"
                        | "paystub"
                        | "bill"
                        | "balance_statement"
                        | "mortgage"
                        | "w2"
                        | "tax_return"
                        | "unknown"
                )
            });
            let status = str_opt("status").filter(|s| {
                matches!(s.as_str(), "staged" | "committed" | "error" | "discarded")
            });
            UiNavigationAction::Documents {
                label,
                document_kind,
                status,
                search: str_opt("search"),
                document_id: str_opt("document_id"),
            }
        }
        "bills" => {
            let filter = str_opt("filter").filter(|f| {
                matches!(
                    f.as_str(),
                    "all" | "due" | "paid" | "upcoming" | "overdue" | "awaiting" | "not_due" | "anomalies"
                )
            });
            let highlight_bill_id = if let Some(bn) = str_opt("bill_name") {
                resolve_bill_id(pool, &bn).await?
            } else {
                None
            };
            UiNavigationAction::Bills {
                label,
                month: str_opt("month"),
                filter,
                show_chart: args["show_chart"].as_bool(),
                highlight_bill_id,
            }
        }
        "paystubs" => {
            let chart_mode =
                str_opt("chart_mode").filter(|m| matches!(m.as_str(), "breakdown" | "trend"));
            let section =
                str_opt("section").filter(|s| matches!(s.as_str(), "kpis" | "chart" | "history"));
            UiNavigationAction::Paystubs {
                label,
                year: args["year"].as_i64().map(|y| y as i32),
                chart_mode,
                section,
                highlight_paystub_id: str_opt("highlight_paystub_id"),
            }
        }
        "taxes" => {
            let section = str_opt("section").filter(|s| {
                matches!(
                    s.as_str(),
                    "kpis" | "chart" | "reconciliation" | "returns" | "w2s"
                )
            });
            UiNavigationAction::Taxes {
                label,
                year: args["year"].as_i64().map(|y| y as i32),
                section,
            }
        }
        // Budgets used to be a tab of the Rules page; accept the old form.
        "budgets" => UiNavigationAction::Budgets {
            label,
            month: str_opt("month").filter(|m| crate::date_util::parse_ym(m).is_some()),
        },
        "rules" if str_opt("tab").as_deref() == Some("budgets") => UiNavigationAction::Budgets {
            label,
            month: None,
        },
        "rules" => {
            let tab = str_opt("tab")
                .filter(|t| matches!(t.as_str(), "rules" | "categories" | "parsers"));
            UiNavigationAction::Rules {
                label,
                tab,
                highlight_id: str_opt("highlight_id"),
            }
        }
        "inbox" => {
            let status =
                str_opt("status").filter(|s| matches!(s.as_str(), "staged" | "committed" | "error"));
            UiNavigationAction::Inbox {
                label,
                status,
                document_id: str_opt("document_id"),
            }
        }
        _ => {
            let timeframe = str_opt("timeframe").filter(|t| {
                matches!(
                    t.as_str(),
                    "month" | "3m" | "6m" | "ytd" | "12m" | "all" | "custom"
                )
            });
            let chart_mode =
                str_opt("chart_mode").filter(|m| matches!(m.as_str(), "cashflow" | "networth"));
            let highlight = str_opt("highlight").filter(|h| {
                matches!(
                    h.as_str(),
                    "kpis"
                        | "chart"
                        | "categories"
                        | "budgets"
                        | "merchants"
                        | "bills"
                        | "timeframes"
                )
            });
            UiNavigationAction::Dashboard {
                label,
                timeframe,
                month: str_opt("month"),
                ytd_year: args["ytd_year"].as_i64().map(|y| y as i32),
                custom_start: str_opt("custom_start"),
                custom_end: str_opt("custom_end"),
                chart_mode,
                highlight,
            }
        }
    };

    Ok((action, primary))
}
