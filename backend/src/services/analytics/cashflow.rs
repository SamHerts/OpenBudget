//! Single definition of how a ledger row counts toward income vs. spending.
//!
//! Sign alone is not enough: a positive amount in a real expense category (a merchant
//! refund, a card statement credit) reduces that category's spending instead of counting
//! as income. Positive amounts that are uncategorized (NULL category or the
//! `Uncategorized` bucket) stay income, because they are often genuine inflows such as
//! tax refunds or brokerage credits and we cannot tell them apart from refunds.
//!
//! Two kinds of outflow are not spending:
//! - rows in a `savings`-kind category (e.g. *Savings & Investment*) are money put
//!   aside, so they count toward Saved/Invested instead (a positive row there is money
//!   taken back out, which reduces Saved/Invested rather than counting as income);
//! - the principal part of a mortgage payment matched to its statement (see
//!   `services::mortgage_splits`) pays down debt and also counts as Saved/Invested. Its
//!   interest and escrow stay spending in the payment's category.
//!
//! Every fragment assumes the query aliases `transactions` as `t` and includes
//! [`CASHFLOW_JOIN`]. Transfer and exclusion filtering is left to the caller.

/// True when the row's account counts toward household cash flow. Investment and
/// retirement accounts are off by default: their dividends and trades are not household
/// income or spending, and money moving in or out of them is a transfer.
pub const IN_CASH_FLOW_ACCOUNT: &str =
    "t.account_id IN (SELECT id FROM accounts WHERE include_in_cash_flow = 1)";

/// Joins every cashflow query must include for the fragments below.
pub const CASHFLOW_JOIN: &str = "LEFT JOIN categories c ON c.id = t.category_id \
    LEFT JOIN mortgage_payment_splits mps ON mps.transaction_id = t.id";

/// Refund condition, NULL-safe for uncategorized rows (always TRUE or FALSE).
macro_rules! is_refund {
    () => {
        "(t.amount_cents > 0 AND COALESCE(c.kind, '') = 'expense' AND COALESCE(c.name, '') <> 'Uncategorized')"
    };
}

macro_rules! is_savings {
    () => {
        "(COALESCE(c.kind, '') = 'savings')"
    };
}

/// True when a row is a refund/credit that offsets spending.
pub const IS_REFUND: &str = is_refund!();

/// True when a row is in a `savings`-kind category (counts toward Saved/Invested).
pub const IS_SAVINGS: &str = is_savings!();

/// True when a row counts toward spending (outflows plus refunds, which net against them).
pub const IS_SPENDING: &str = concat!(
    "(NOT ",
    is_savings!(),
    " AND (t.amount_cents < 0 OR ",
    is_refund!(),
    "))"
);

/// Per-row income contribution in cents (0 for spending and savings rows).
pub const INCOME_CENTS: &str = concat!(
    "(CASE WHEN t.amount_cents > 0 AND NOT ",
    is_refund!(),
    " AND NOT ",
    is_savings!(),
    " THEN t.amount_cents ELSE 0 END)"
);

/// Per-row net spending contribution in cents: positive for outflows (less any mortgage
/// principal), negative for refunds.
pub const SPENDING_CENTS: &str = concat!(
    "(CASE WHEN ",
    is_savings!(),
    " THEN 0 WHEN t.amount_cents < 0 OR ",
    is_refund!(),
    " THEN -t.amount_cents - COALESCE(mps.principal_cents, 0) ELSE 0 END)"
);

/// Per-row Saved/Invested contribution from the ledger in cents: savings-category
/// outflows (negative when money comes back out) plus mortgage principal. Money moved to
/// investment accounts as transfers is counted from the `transfers` table instead.
pub const SAVED_CENTS: &str = concat!(
    "((CASE WHEN ",
    is_savings!(),
    " THEN -t.amount_cents ELSE 0 END) + COALESCE(mps.principal_cents, 0))"
);

/// Mortgage principal alone, for the Saved/Invested breakdown.
pub const PRINCIPAL_CENTS: &str = "COALESCE(mps.principal_cents, 0)";

/// How one ledger row counts, in cents. Mirrors the SQL fragments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CashFlowSplit {
    pub income_cents: i64,
    /// Net spending: negative for refunds.
    pub spending_cents: i64,
    /// Saved/Invested: savings-category rows and mortgage principal.
    pub saved_cents: i64,
}

/// Rust equivalent of the SQL fragments, for code paths that filter rows in memory
/// (e.g. regex search). `principal_cents` is the row's matched mortgage principal (0
/// when it is not a split mortgage payment).
pub fn split_cash_flow(
    amount_cents: i64,
    category_kind: Option<&str>,
    category_name: Option<&str>,
    principal_cents: i64,
) -> CashFlowSplit {
    if category_kind == Some("savings") {
        return CashFlowSplit { saved_cents: -amount_cents + principal_cents, ..Default::default() };
    }
    let is_refund = amount_cents > 0
        && category_kind == Some("expense")
        && category_name.is_some_and(|n| n != "Uncategorized");
    if amount_cents < 0 || is_refund {
        CashFlowSplit {
            income_cents: 0,
            spending_cents: -amount_cents - principal_cents,
            saved_cents: principal_cents,
        }
    } else {
        CashFlowSplit { income_cents: amount_cents, ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::{split_cash_flow, CashFlowSplit};

    fn s(income: i64, spending: i64, saved: i64) -> CashFlowSplit {
        CashFlowSplit { income_cents: income, spending_cents: spending, saved_cents: saved }
    }

    #[test]
    fn refunds_in_expense_categories_net_against_spending() {
        assert_eq!(split_cash_flow(-5_000, Some("expense"), Some("Shopping"), 0), s(0, 5_000, 0));
        assert_eq!(split_cash_flow(2_000, Some("expense"), Some("Shopping"), 0), s(0, -2_000, 0));
        assert_eq!(split_cash_flow(2_000, Some("expense"), Some("Uncategorized"), 0), s(2_000, 0, 0));
        assert_eq!(split_cash_flow(2_000, None, None, 0), s(2_000, 0, 0));
        assert_eq!(split_cash_flow(9_000, Some("income"), Some("Salary"), 0), s(9_000, 0, 0));
    }

    #[test]
    fn savings_rows_and_mortgage_principal_count_as_saved() {
        let inv = Some("Savings & Investment");
        assert_eq!(split_cash_flow(-10_000, Some("savings"), inv, 0), s(0, 0, 10_000));
        // Money taken back out of savings reduces Saved/Invested; it is not income.
        assert_eq!(split_cash_flow(4_000, Some("savings"), inv, 0), s(0, 0, -4_000));
        // A $2,680.85 mortgage payment with $420.61 principal: the rest is spending.
        let housing = Some("Housing & Rent");
        assert_eq!(split_cash_flow(-218_342, Some("expense"), housing, 40_218), s(0, 178_124, 40_218));
    }
}
