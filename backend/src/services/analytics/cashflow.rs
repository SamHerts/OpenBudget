//! Single definition of how a ledger row counts toward income vs. spending.
//!
//! Sign alone is not enough: a positive amount in a real expense category (a merchant
//! refund, a card statement credit) reduces that category's spending instead of counting
//! as income. Positive amounts that are uncategorized (NULL category or the
//! `Uncategorized` bucket) stay income, because they are often genuine inflows such as
//! tax refunds or brokerage credits and we cannot tell them apart from refunds.
//!
//! Every fragment assumes the query aliases `transactions` as `t` and has
//! `LEFT JOIN categories c ON c.id = t.category_id` (see [`CATEGORY_JOIN`]). Transfer
//! and exclusion filtering is left to the caller.

/// Join every cashflow query must include for the fragments below.
pub const CATEGORY_JOIN: &str = "LEFT JOIN categories c ON c.id = t.category_id";

/// Refund condition, NULL-safe for uncategorized rows (always TRUE or FALSE).
macro_rules! is_refund {
    () => {
        "(t.amount_cents > 0 AND COALESCE(c.kind, '') = 'expense' AND COALESCE(c.name, '') <> 'Uncategorized')"
    };
}

/// True when a row is a refund/credit that offsets spending.
pub const IS_REFUND: &str = is_refund!();

/// True when a row counts toward spending (outflows plus refunds, which net against them).
pub const IS_SPENDING: &str = concat!("(t.amount_cents < 0 OR ", is_refund!(), ")");

/// Per-row income contribution in cents (0 for spending rows).
pub const INCOME_CENTS: &str = concat!(
    "(CASE WHEN t.amount_cents > 0 AND NOT ",
    is_refund!(),
    " THEN t.amount_cents ELSE 0 END)"
);

/// Per-row net spending contribution in cents: positive for outflows, negative for refunds.
pub const SPENDING_CENTS: &str = concat!(
    "(CASE WHEN t.amount_cents < 0 OR ",
    is_refund!(),
    " THEN -t.amount_cents ELSE 0 END)"
);

/// Rust equivalent of the SQL fragments, for code paths that filter rows in memory
/// (e.g. regex search). Returns `(income_cents, net_spending_cents)` for one row;
/// refunds yield a negative spending contribution.
pub fn split_income_spending(
    amount_cents: i64,
    category_kind: Option<&str>,
    category_name: Option<&str>,
) -> (i64, i64) {
    let is_refund = amount_cents > 0
        && category_kind == Some("expense")
        && category_name.is_some_and(|n| n != "Uncategorized");
    if amount_cents < 0 || is_refund {
        (0, -amount_cents)
    } else {
        (amount_cents, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::split_income_spending;

    #[test]
    fn refunds_in_expense_categories_net_against_spending() {
        assert_eq!(split_income_spending(-5_000, Some("expense"), Some("Shopping")), (0, 5_000));
        assert_eq!(split_income_spending(2_000, Some("expense"), Some("Shopping")), (0, -2_000));
        assert_eq!(split_income_spending(2_000, Some("expense"), Some("Uncategorized")), (2_000, 0));
        assert_eq!(split_income_spending(2_000, None, None), (2_000, 0));
        assert_eq!(split_income_spending(9_000, Some("income"), Some("Salary")), (9_000, 0));
    }
}
