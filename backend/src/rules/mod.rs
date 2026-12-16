mod classifier;
mod merchant_memory;

#[cfg(test)]
mod tests;

pub use classifier::{classify_purchase_description, ClassificationAlternative, ClassificationResult};
pub use merchant_memory::{
    merchant_memory_key, merchants_match_for_propagation, normalize_merchant_name,
    train_memory_with_notes, LearnedMatch, MerchantMemory,
};

use regex::Regex;
use sqlx::SqlitePool;

use crate::db::models::CategorizationRule;
use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct RuleMatchOutcome {
    pub category_id: Option<String>,
    pub merchant: Option<String>,
    pub is_transfer: Option<bool>,
    pub tags: Vec<String>,
    pub matched_rule_name: Option<String>,
}

pub struct CompiledRule {
    pub rule: CategorizationRule,
    regex: Option<Regex>,
}

impl CompiledRule {
    pub fn compile(rule: CategorizationRule) -> Self {
        let regex = if rule.match_type == "regex" {
            Regex::new(&rule.match_pattern).ok()
        } else {
            None
        };
        Self { rule, regex }
    }

    pub fn matches(
        &self,
        merchant: &str,
        raw_description: &str,
        account_id: Option<&str>,
        amount_cents: i64,
    ) -> bool {
        if self.rule.is_active == 0 {
            return false;
        }
        if let Some(ref req_acct) = self.rule.account_id
            && account_id != Some(req_acct.as_str())
        {
            return false;
        }
        if let Some(min) = self.rule.min_amount_cents
            && amount_cents < min
        {
            return false;
        }
        if let Some(max) = self.rule.max_amount_cents
            && amount_cents > max
        {
            return false;
        }

        let targets: Vec<&str> = match self.rule.match_field.as_str() {
            "merchant" => vec![merchant],
            "description" => vec![raw_description],
            _ => vec![merchant, raw_description],
        };

        let pat_lower = self.rule.match_pattern.to_lowercase();
        for target in targets {
            if target.is_empty() {
                continue;
            }
            let matched = match self.rule.match_type.as_str() {
                "contains" => target.to_lowercase().contains(&pat_lower),
                "starts_with" => target.to_lowercase().starts_with(&pat_lower),
                "exact" => target.eq_ignore_ascii_case(&self.rule.match_pattern),
                "regex" => self.regex.as_ref().is_some_and(|re| re.is_match(target)),
                _ => false,
            };
            if matched {
                return true;
            }
        }
        false
    }
}

pub async fn load_compiled_rules(pool: &SqlitePool) -> AppResult<Vec<CompiledRule>> {
    let rules = sqlx::query_as::<_, CategorizationRule>(
        "SELECT * FROM categorization_rules WHERE is_active = 1 ORDER BY priority ASC, created_at ASC",
    )
    .fetch_all(pool)
    .await?;

    Ok(rules.into_iter().map(CompiledRule::compile).collect())
}

pub fn evaluate_rules(
    rules: &[CompiledRule],
    merchant: &str,
    raw_description: &str,
    account_id: Option<&str>,
    amount_cents: i64,
) -> RuleMatchOutcome {
    for compiled in rules {
        if compiled.matches(merchant, raw_description, account_id, amount_cents) {
            let tags: Vec<String> = compiled
                .rule
                .set_tags_json
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();

            return RuleMatchOutcome {
                category_id: compiled.rule.set_category_id.clone(),
                merchant: compiled.rule.set_merchant.clone(),
                is_transfer: compiled.rule.set_is_transfer.map(|v| v != 0),
                tags,
                matched_rule_name: Some(compiled.rule.name.clone()),
            };
        }
    }

    RuleMatchOutcome {
        category_id: None,
        merchant: None,
        is_transfer: None,
        tags: Vec::new(),
        matched_rule_name: None,
    }
}


/// Run Tier 1 (explicit rules) + Tier 2 (learned merchant memory) across existing transactions.
/// Executes all updates atomically in a single SQLite transaction. Returns number of updated rows.
pub async fn run_rules_retroactively(pool: &SqlitePool, only_uncategorized: bool) -> AppResult<u64> {
    let compiled = load_compiled_rules(pool).await?;
    let memory = MerchantMemory::train_from_db(pool).await?;
    let uncat_id: Option<(String,)> =
        sqlx::query_as("SELECT id FROM categories WHERE name = 'Uncategorized'")
            .fetch_optional(pool)
            .await?;
    let uncat_id = uncat_id.map(|r| r.0);

    type TxRuleRow = (String, String, String, String, i64, Option<String>, i64);
    let rows: Vec<TxRuleRow> = sqlx::query_as(
        "SELECT id, account_id, merchant, raw_description, amount_cents, category_id, is_transfer FROM transactions",
    )
    .fetch_all(pool)
    .await?;

    let mut tx = pool.begin().await?;
    let mut updated = 0u64;
    for (id, account_id, merchant, raw_desc, amount_cents, category_id, is_transfer) in rows {
        let is_currently_uncat =
            category_id.is_none() || category_id.as_deref() == uncat_id.as_deref();
        if only_uncategorized && !is_currently_uncat {
            continue;
        }

        let outcome = evaluate_rules(
            &compiled,
            &merchant,
            &raw_desc,
            Some(&account_id),
            amount_cents,
        );

        let learned = if outcome.category_id.is_none() && is_currently_uncat {
            memory.predict(&merchant, &raw_desc)
        } else {
            None
        };

        let new_cat = outcome
            .category_id
            .or_else(|| learned.as_ref().map(|l| l.category_id.clone()))
            .or(category_id.clone());
        let new_merchant = outcome.merchant.unwrap_or_else(|| merchant.clone());
        let new_transfer = outcome
            .is_transfer
            .or_else(|| learned.as_ref().map(|l| l.is_transfer))
            .map(|b| if b { 1 } else { 0 })
            .unwrap_or(is_transfer);

        if new_cat != category_id || new_merchant != merchant || new_transfer != is_transfer {
            sqlx::query(
                r#"
                UPDATE transactions
                SET category_id = ?1, merchant = ?2, is_transfer = ?3, updated_at = datetime('now')
                WHERE id = ?4
                "#,
            )
            .bind(&new_cat)
            .bind(&new_merchant)
            .bind(new_transfer)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
            updated += 1;
        }
    }

    tx.commit().await?;
    Ok(updated)
}
