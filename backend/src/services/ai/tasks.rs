use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{AppError, AppResult};
use crate::parsers::ParsedDocument;
use crate::services::ai::gemini::AiTaskKind;
use crate::services::ai::provider::{call_structured_json, extract_json_payload, AiProviderKind};
use crate::services::analytics::{compute_dashboard_overview, OverviewRequest};
use crate::AppState;

#[derive(Debug, Serialize, Deserialize)]
pub struct MonthlyAiInsights {
    pub month: String,
    pub timeframe: String,
    pub timeframe_label: String,
    pub model_used: String,
    pub headline: String,
    pub highlights: Vec<String>,
    pub watchouts: Vec<String>,
    pub actionable_tips: Vec<String>,
}

pub async fn generate_monthly_insights(
    state: &AppState,
    req: &OverviewRequest,
) -> AppResult<MonthlyAiInsights> {
    let overview = compute_dashboard_overview(&state.pool, req).await?;

    // Send only aggregated metrics (no account numbers or PII)
    let summary_payload = json!({
        "timeframe": overview.timeframe,
        "timeframe_label": overview.timeframe_label,
        "date_range": overview.date_range_label,
        "month_count": overview.month_count,
        "active_month_count": overview.active_month_count,
        "income_dollars": overview.income_cents as f64 / 100.0,
        "spending_dollars": overview.spending_cents as f64 / 100.0,
        "net_savings_dollars": overview.net_savings_cents as f64 / 100.0,
        "avg_monthly_income_dollars": overview.avg_monthly_income_cents as f64 / 100.0,
        "avg_monthly_spending_dollars": overview.avg_monthly_spending_cents as f64 / 100.0,
        "savings_rate_pct": (overview.savings_rate_pct * 10.0).round() / 10.0,
        "comparison_label": overview.comparison_label,
        "prev_period_spending_dollars": overview.prev_month_spending_cents as f64 / 100.0,
        "spending_delta_pct": overview.spending_delta_pct,
        "net_worth_dollars": overview.net_worth.net_worth_cents as f64 / 100.0,
        "net_worth_period_change_dollars": overview.net_worth.period_change_cents.map(|c| c as f64 / 100.0),
        "categories": overview.spending_by_category.iter().map(|c| json!({
            "name": c.category_name,
            "spent": c.spent_cents as f64 / 100.0,
            "avg_monthly_spent": c.avg_monthly_spent_cents as f64 / 100.0,
            "period_budget": c.budget_cents.map(|b| b as f64 / 100.0),
            "monthly_budget": c.monthly_budget_cents.map(|b| b as f64 / 100.0),
            "tx_count": c.transaction_count
        })).collect::<Vec<_>>(),
        "top_merchants": overview.top_merchants.iter().map(|m| json!({
            "merchant": m.merchant,
            "spent": m.spent_cents as f64 / 100.0,
            "count": m.transaction_count
        })).collect::<Vec<_>>(),
        "bill_anomalies": overview.bills.iter().filter(|b| b.is_anomaly).map(|b| json!({
            "bill": b.bill.name,
            "amount": b.actual_amount_cents as f64 / 100.0,
            "drift_pct": b.drift_pct
        })).collect::<Vec<_>>()
    });

    let system = "You are a concise, data-driven personal finance analyst. Return strict JSON with keys: headline (string), highlights (array of 3 concise strings), watchouts (array of 2-3 concise strings), actionable_tips (array of 2-3 concrete strings). Use exact dollar figures from the provided data and tailor commentary to the timeframe covered.";
    let prompt = format!(
        "Analyze this personal finance snapshot for {} ({}):\n{summary_payload}",
        overview.timeframe_label, overview.date_range_label
    );

    let (raw, model_used, _) =
        call_structured_json(state, AiTaskKind::DeepAnalysis, system, &prompt).await?;

    #[derive(Deserialize)]
    struct RawInsights {
        headline: String,
        #[serde(default)]
        highlights: Vec<String>,
        #[serde(default)]
        watchouts: Vec<String>,
        #[serde(default)]
        actionable_tips: Vec<String>,
    }

    let parsed: RawInsights = serde_json::from_str(extract_json_payload(&raw)).map_err(|e| {
        AppError::Internal(anyhow::anyhow!(
            "Failed to parse AI insights JSON: {e}"
        ))
    })?;

    Ok(MonthlyAiInsights {
        month: overview.month,
        timeframe: overview.timeframe,
        timeframe_label: overview.timeframe_label,
        model_used,
        headline: parsed.headline,
        highlights: parsed.highlights,
        watchouts: parsed.watchouts,
        actionable_tips: parsed.actionable_tips,
    })
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CategorySuggestion {
    pub merchant: String,
    pub suggested_category: String,
    pub suggested_pattern: String,
    pub reasoning: String,
}

pub async fn suggest_categories_for_uncategorized(
    state: &AppState,
) -> AppResult<Vec<CategorySuggestion>> {
    let cats: Vec<(String,)> = sqlx::query_as("SELECT name FROM categories ORDER BY sort_order ASC")
        .fetch_all(&state.pool)
        .await?;
    let cat_names: Vec<String> = cats.into_iter().map(|c| c.0).collect();

    let merchants: Vec<(String,)> = sqlx::query_as(
        r#"
        SELECT DISTINCT t.merchant
        FROM transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        WHERE t.category_id IS NULL OR c.name = 'Uncategorized'
        LIMIT 25
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    if merchants.is_empty() {
        return Ok(Vec::new());
    }

    let merchant_list: Vec<String> = merchants.into_iter().map(|m| m.0).collect();
    let system = "You categorize financial merchants into one of the user's exact category names. Return strict JSON object: {\"suggestions\": [{\"merchant\": string, \"suggested_category\": string, \"suggested_pattern\": string (case-insensitive substring to match future transactions), \"reasoning\": string (brief)}]}.";
    let prompt = json!({
        "categories": cat_names,
        "merchants": merchant_list
    })
    .to_string();

    let (raw, _, _) =
        call_structured_json(state, AiTaskKind::FastStructured, system, &prompt).await?;
    let clean = extract_json_payload(&raw);
    let val: serde_json::Value = serde_json::from_str(clean).map_err(|e| {
        AppError::Internal(anyhow::anyhow!(
            "Failed to parse AI categorization suggestions: {e}"
        ))
    })?;
    let suggestions: Vec<CategorySuggestion> = if val.is_array() {
        serde_json::from_value(val)
    } else if let Some(arr) = val.get("suggestions").cloned() {
        serde_json::from_value(arr)
    } else {
        Ok(Vec::new())
    }
    .map_err(|e| {
        AppError::Internal(anyhow::anyhow!(
            "Failed to deserialize AI categorization suggestions: {e}"
        ))
    })?;
    Ok(suggestions)
}

/// Optional AI assist for unfamiliar non-tax PDF documents whose deterministic parse returned incomplete.
pub async fn assist_parse_document_text(
    state: &AppState,
    extracted_text: &str,
) -> AppResult<ParsedDocument> {
    let truncated: String = extracted_text.chars().take(24_000).collect();
    let system = r#"Extract structured personal finance data from this document text into strict JSON matching:
{
  "document_kind": "statement" | "paystub" | "bill" | "balance_statement",
  "detected_institution": string | null,
  "detected_account_last_four": string | null,
  "statement_date": "YYYY-MM-DD" | null,
  "ending_balance_cents": integer | null,
  "transactions": [
    { "tx_date": "YYYY-MM-DD", "merchant": string, "raw_description": string, "amount_cents": integer }
  ],
  "paystub": {
    "pay_date": "YYYY-MM-DD", "employer": string, "gross_pay_cents": integer, "net_pay_cents": integer,
    "federal_tax_cents": integer, "state_tax_cents": integer, "fica_tax_cents": integer,
    "medicare_tax_cents": integer, "retirement_401k_cents": integer, "hsa_cents": integer,
    "health_insurance_cents": integer, "employer_match_cents": integer
  } | null,
  "bill": {
    "vendor": string, "due_date": "YYYY-MM-DD" | null, "billing_month": "YYYY-MM" | null,
    "amount_due_cents": integer, "account_number": string | null
  } | null
}
All monetary values MUST be integer cents. For transactions: negative = spending/expense, positive = income/payment/refund."#;

    let (raw, model_used, provider) =
        call_structured_json(state, AiTaskKind::FastStructured, system, &truncated).await?;
    let v: serde_json::Value = serde_json::from_str(extract_json_payload(&raw))
        .map_err(|e| AppError::Internal(anyhow::anyhow!("AI assist invalid JSON: {e}")))?;

    let provider_label = match provider {
        AiProviderKind::OpenaiCompatible => "Local/OpenAI AI Assist",
        AiProviderKind::Gemini => "Gemini AI Assist",
        AiProviderKind::Disabled => "AI Assist",
    };

    let mut doc = ParsedDocument {
        document_kind: v["document_kind"]
            .as_str()
            .unwrap_or("statement")
            .to_string(),
        parser_used: format!("{provider_label} ({model_used})"),
        detected_institution: v["detected_institution"].as_str().map(ToString::to_string),
        detected_account_last_four: v["detected_account_last_four"]
            .as_str()
            .map(ToString::to_string),
        statement_date: v["statement_date"].as_str().map(ToString::to_string),
        ending_balance_cents: v["ending_balance_cents"].as_i64(),
        warnings: vec![format!(
            "Extracted via {provider_label} ({model_used}) — review carefully before committing."
        )],
        ..Default::default()
    };

    if let Some(arr) = v["transactions"].as_array() {
        for (idx, item) in arr.iter().enumerate() {
            let Some(date) = item["tx_date"].as_str() else {
                continue;
            };
            let Some(amt) = item["amount_cents"].as_i64() else {
                continue;
            };
            let raw_desc = item["raw_description"]
                .as_str()
                .or_else(|| item["merchant"].as_str())
                .unwrap_or("Transaction")
                .to_string();
            let merchant = item["merchant"].as_str().unwrap_or(&raw_desc).to_string();
            let dedup_hash = crate::parsers::compute_tx_dedup_hash(date, amt, &raw_desc, idx);
            doc.transactions.push(crate::parsers::StagedTransaction {
                tx_date: date.to_string(),
                post_date: None,
                merchant,
                raw_description: raw_desc,
                amount_cents: amt,
                category_id: None,
                category_name: None,
                is_transfer: false,
                external_tx_id: None,
                dedup_hash,
                is_duplicate: false,
                include: true,
                notes: String::new(),
            });
        }
    }

    if let Some(ps) = v["paystub"].as_object() {
        doc.paystub = Some(crate::parsers::StagedPaystub {
            pay_date: ps
                .get("pay_date")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            period_start: None,
            period_end: None,
            employer: ps
                .get("employer")
                .and_then(|x| x.as_str())
                .unwrap_or("Employer")
                .to_string(),
            gross_pay_cents: ps.get("gross_pay_cents").and_then(|x| x.as_i64()).unwrap_or(0),
            net_pay_cents: ps.get("net_pay_cents").and_then(|x| x.as_i64()).unwrap_or(0),
            federal_tax_cents: ps.get("federal_tax_cents").and_then(|x| x.as_i64()).unwrap_or(0),
            state_tax_cents: ps.get("state_tax_cents").and_then(|x| x.as_i64()).unwrap_or(0),
            fica_tax_cents: ps.get("fica_tax_cents").and_then(|x| x.as_i64()).unwrap_or(0),
            medicare_tax_cents: ps.get("medicare_tax_cents").and_then(|x| x.as_i64()).unwrap_or(0),
            retirement_401k_cents: ps
                .get("retirement_401k_cents")
                .and_then(|x| x.as_i64())
                .unwrap_or(0),
            hsa_cents: ps.get("hsa_cents").and_then(|x| x.as_i64()).unwrap_or(0),
            health_insurance_cents: ps
                .get("health_insurance_cents")
                .and_then(|x| x.as_i64())
                .unwrap_or(0),
            other_pretax_cents: 0,
            post_tax_deductions_cents: 0,
            employer_match_cents: ps
                .get("employer_match_cents")
                .and_then(|x| x.as_i64())
                .unwrap_or(0),
            line_items: Vec::new(),
        });
    }

    if let Some(b) = v["bill"].as_object() {
        doc.bill = Some(crate::parsers::StagedBill {
            vendor: b
                .get("vendor")
                .and_then(|x| x.as_str())
                .unwrap_or("Vendor")
                .to_string(),
            due_date: b.get("due_date").and_then(|x| x.as_str()).map(ToString::to_string),
            billing_month: b
                .get("billing_month")
                .and_then(|x| x.as_str())
                .map(ToString::to_string),
            amount_due_cents: b.get("amount_due_cents").and_then(|x| x.as_i64()).unwrap_or(0),
            account_number: b
                .get("account_number")
                .and_then(|x| x.as_str())
                .map(ToString::to_string),
            matched_bill_id: None,
            mark_paid: false,
        });
    }

    Ok(doc)
}

