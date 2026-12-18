use std::collections::HashMap;

use crate::db::models::Category;
use crate::rules::{evaluate_rules, CompiledRule, MerchantMemory};

#[derive(Debug, Clone, serde::Serialize)]
pub struct ClassificationAlternative {
    pub category_id: String,
    pub category_name: String,
    pub category_color: String,
    pub score: f64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ClassificationResult {
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
    pub is_transfer: bool,
    pub confidence: f64,
    pub reason: String,
    pub alternatives: Vec<ClassificationAlternative>,
}

/// Pure-Rust deterministic natural-language purchase classifier.
/// Takes a plain-English description of what the purchase was (e.g. "water bill",
/// "lunch with friends", "monthly car payment", "dog food", "transfer to savings")
/// and deterministically maps it to the best matching category in the user's budget.
pub fn classify_purchase_description(
    description: &str,
    merchant: &str,
    amount_cents: Option<i64>,
    categories: &[Category],
    rules: &[CompiledRule],
    memory: &MerchantMemory,
) -> ClassificationResult {
    let combined = format!("{} {}", description.trim(), merchant.trim())
        .trim()
        .to_string();
    let desc_lower = description.trim().to_lowercase();
    let full_lower = combined.to_lowercase();

    // Canonical concept lexicon: (canonical_category_hint, is_transfer, weighted_phrases)
    // Phrases with spaces are checked via substring; single words via word-boundary/stem matching.
    type ConceptGroup<'a> = (&'a str, bool, &'a [(&'a str, f64)]);
    const LEXICON: &[ConceptGroup<'_>] = &[
        (
            "Credit Card Payment",
            true,
            &[
                ("credit card payment", 5.0),
                ("cc payment", 5.0),
                ("paid off card", 4.5),
                ("card autopay", 4.5),
                ("visa payment", 4.5),
                ("amex payment", 4.5),
                ("chase payment", 4.5),
                ("pay credit card", 4.5),
                ("mastercard payment", 4.5),
            ],
        ),
        (
            "Transfer",
            true,
            &[
                ("internal transfer", 5.0),
                ("bank transfer", 4.5),
                ("transfer to savings", 4.5),
                ("transfer from savings", 4.5),
                ("transfer to checking", 4.5),
                ("moved money", 4.0),
                ("move money", 4.0),
                ("account transfer", 4.5),
                ("transfer between", 4.5),
                ("zelle to self", 4.5),
                ("venmo cashout", 3.5),
                ("transfer", 2.8),
                ("xfer", 3.0),
            ],
        ),
        (
            "Savings & Investment",
            false,
            &[
                ("roth ira", 5.0),
                ("traditional ira", 5.0),
                ("ira contribution", 5.0),
                ("brokerage deposit", 4.5),
                ("investment deposit", 4.5),
                ("emergency fund", 4.5),
                ("hsa contribution", 4.5),
                ("529", 4.0),
                ("invest", 3.0),
                ("investing", 3.0),
                ("savings deposit", 3.5),
                ("index fund", 4.0),
                ("etf", 3.0),
            ],
        ),
        (
            "Housing & Rent",
            false,
            &[
                ("mortgage", 5.0),
                ("house payment", 5.0),
                ("home loan", 4.5),
                ("monthly rent", 5.0),
                ("apartment rent", 5.0),
                ("rent", 4.0),
                ("hoa", 4.5),
                ("hoa fee", 5.0),
                ("hoa dues", 5.0),
                ("property tax", 4.5),
                ("landlord", 4.0),
                ("lease", 3.0),
                ("escrow", 3.5),
                ("pennymac", 4.5),
                ("housing", 3.5),
            ],
        ),
        (
            "Utilities",
            false,
            &[
                ("water bill", 5.0),
                ("electric bill", 5.0),
                ("power bill", 5.0),
                ("gas bill", 5.0),
                ("internet bill", 5.0),
                ("phone bill", 5.0),
                ("cell phone", 4.5),
                ("mobile plan", 4.5),
                ("sewer", 4.5),
                ("trash", 4.0),
                ("garbage", 4.0),
                ("recycling", 3.5),
                ("electricity", 4.5),
                ("electric", 3.8),
                ("water", 3.5),
                ("utility", 4.5),
                ("utilities", 4.5),
                ("internet", 4.0),
                ("fiber", 3.8),
                ("wifi", 4.0),
                ("broadband", 4.0),
                ("natural gas", 4.5),
                ("heating", 3.5),
                ("propane", 4.0),
            ],
        ),
        (
            "Groceries",
            false,
            &[
                ("grocery", 5.0),
                ("groceries", 5.0),
                ("supermarket", 4.5),
                ("food shopping", 4.5),
                ("weekly food", 4.0),
                ("produce", 3.8),
                ("vegetables", 3.8),
                ("fruit", 3.5),
                ("meat", 3.5),
                ("chicken", 3.2),
                ("milk", 3.5),
                ("bread", 3.5),
                ("eggs", 3.5),
                ("pantry", 4.0),
                ("snacks", 3.2),
                ("household supplies", 3.8),
                ("paper towels", 3.8),
                ("toilet paper", 3.8),
                ("laundry detergent", 3.8),
                ("dish soap", 3.5),
                ("costco", 3.0),
                ("farmers market", 4.0),
            ],
        ),
        (
            "Dining & Coffee",
            false,
            &[
                ("fast food", 5.0),
                ("eating out", 5.0),
                ("date night", 4.5),
                ("happy hour", 4.5),
                ("coffee shop", 4.5),
                ("ice cream", 4.5),
                ("restaurant", 5.0),
                ("dinner", 4.5),
                ("lunch", 4.5),
                ("breakfast", 4.5),
                ("brunch", 4.5),
                ("coffee", 4.2),
                ("latte", 4.2),
                ("espresso", 4.2),
                ("cafe", 4.0),
                ("boba", 4.0),
                ("takeout", 4.5),
                ("take out", 4.5),
                ("food delivery", 4.5),
                ("doordash", 4.5),
                ("ubereats", 4.5),
                ("pizza", 4.2),
                ("sushi", 4.2),
                ("burger", 4.2),
                ("burgers", 4.2),
                ("taco", 4.2),
                ("tacos", 4.2),
                ("thai", 3.8),
                ("mexican", 3.5),
                ("italian", 3.5),
                ("chinese", 3.5),
                ("bbq", 4.0),
                ("wings", 4.0),
                ("sandwich", 4.0),
                ("bakery", 4.0),
                ("donuts", 4.0),
                ("bar", 3.5),
                ("drinks", 3.8),
                ("brewery", 4.0),
                ("beer", 3.5),
                ("wine", 3.2),
                ("dessert", 4.0),
            ],
        ),
        (
            "Transportation & Fuel",
            false,
            &[
                ("car payment", 5.0),
                ("auto loan", 5.0),
                ("car loan", 5.0),
                ("oil change", 5.0),
                ("car repair", 5.0),
                ("auto repair", 5.0),
                ("car wash", 4.5),
                ("ev charging", 4.5),
                ("supercharger", 4.5),
                ("costco gas", 5.2),
                ("sam's gas", 5.2),
                ("gas station", 5.0),
                ("fill up", 4.2),
                ("fuel", 4.5),
                ("gasoline", 4.5),
                ("gas", 3.4),
                ("petrol", 4.5),
                ("tires", 4.5),
                ("mechanic", 4.5),
                ("brakes", 4.5),
                ("registration", 4.0),
                ("dmv", 4.5),
                ("parking", 4.5),
                ("toll", 4.2),
                ("tolls", 4.2),
                ("uber", 4.2),
                ("lyft", 4.2),
                ("taxi", 4.2),
                ("subway", 4.0),
                ("train", 3.8),
                ("transit", 4.2),
                ("commute", 4.0),
                ("car", 2.5),
            ],
        ),
        (
            "Subscriptions",
            false,
            &[
                ("streaming", 4.8),
                ("subscription", 5.0),
                ("monthly plan", 4.2),
                ("membership", 4.0),
                ("gym membership", 4.8),
                ("gym", 4.0),
                ("cloud storage", 4.5),
                ("software", 3.8),
                ("saas", 4.2),
                ("domain", 4.0),
                ("hosting", 4.0),
                ("vpn", 4.2),
                ("netflix", 4.8),
                ("spotify", 4.8),
                ("hulu", 4.8),
                ("disney", 4.2),
                ("youtube", 4.0),
                ("icloud", 4.5),
                ("audible", 4.5),
                ("patreon", 4.5),
                ("newsletter", 4.0),
                ("magazine", 4.0),
                ("newspaper", 4.0),
            ],
        ),
        (
            "Shopping",
            false,
            &[
                ("birthday gift", 5.0),
                ("christmas gift", 5.0),
                ("online order", 4.0),
                ("office supplies", 4.2),
                ("dog food", 4.0),
                ("cat food", 4.0),
                ("pet supplies", 4.2),
                ("clothes", 4.5),
                ("clothing", 4.5),
                ("shoes", 4.5),
                ("sneakers", 4.5),
                ("jacket", 4.2),
                ("shirt", 4.2),
                ("pants", 4.2),
                ("jeans", 4.2),
                ("dress", 4.0),
                ("electronics", 4.5),
                ("laptop", 4.5),
                ("computer", 4.2),
                ("keyboard", 4.2),
                ("mouse", 4.0),
                ("monitor", 4.2),
                ("headphones", 4.5),
                ("charger", 4.0),
                ("cable", 3.8),
                ("gadget", 4.2),
                ("book", 4.0),
                ("books", 4.0),
                ("gift", 4.2),
                ("present", 4.0),
                ("toy", 4.2),
                ("toys", 4.2),
                ("furniture", 4.5),
                ("decor", 4.2),
                ("kitchenware", 4.2),
                ("camping", 4.0),
                ("gear", 3.5),
                ("shopping", 4.5),
                ("amazon", 3.0),
                ("pet", 3.5),
            ],
        ),
        (
            "Healthcare",
            false,
            &[
                ("doctor visit", 5.0),
                ("urgent care", 5.0),
                ("physical therapy", 5.0),
                ("cold medicine", 4.5),
                ("blood work", 4.5),
                ("doctor", 4.8),
                ("dentist", 4.8),
                ("dental", 4.8),
                ("orthodontist", 4.8),
                ("optometrist", 4.8),
                ("glasses", 4.5),
                ("contacts", 4.5),
                ("pharmacy", 4.8),
                ("prescription", 5.0),
                ("medication", 4.8),
                ("medicine", 4.5),
                ("copay", 5.0),
                ("co-pay", 5.0),
                ("hospital", 4.8),
                ("clinic", 4.5),
                ("therapy", 4.5),
                ("therapist", 4.8),
                ("counseling", 4.5),
                ("medical", 4.8),
                ("healthcare", 5.0),
                ("chiropractor", 4.5),
                ("vitamins", 3.8),
                ("vet", 4.0),
                ("veterinarian", 4.2),
            ],
        ),
        (
            "Insurance",
            false,
            &[
                ("car insurance", 5.5),
                ("auto insurance", 5.5),
                ("home insurance", 5.5),
                ("homeowners insurance", 5.5),
                ("renters insurance", 5.5),
                ("life insurance", 5.5),
                ("health insurance", 5.5),
                ("dental insurance", 5.0),
                ("umbrella policy", 5.0),
                ("insurance", 4.8),
                ("policy premium", 4.5),
            ],
        ),
        (
            "Entertainment",
            false,
            &[
                ("movie tickets", 5.0),
                ("concert tickets", 5.0),
                ("video game", 4.8),
                ("theme park", 4.8),
                ("board game", 4.5),
                ("movie", 4.5),
                ("movies", 4.5),
                ("cinema", 4.5),
                ("theater", 4.5),
                ("concert", 4.8),
                ("tickets", 4.2),
                ("show", 3.5),
                ("bowling", 4.5),
                ("golf", 4.5),
                ("arcade", 4.5),
                ("museum", 4.5),
                ("zoo", 4.5),
                ("aquarium", 4.5),
                ("hobby", 4.2),
                ("craft", 3.8),
                ("sports", 4.0),
                ("entertainment", 5.0),
            ],
        ),
        (
            "Travel",
            false,
            &[
                ("plane ticket", 5.0),
                ("hotel room", 5.0),
                ("rental car", 5.0),
                ("flight", 5.0),
                ("airline", 5.0),
                ("airfare", 5.0),
                ("hotel", 5.0),
                ("airbnb", 5.0),
                ("vrbo", 5.0),
                ("motel", 4.5),
                ("resort", 4.8),
                ("vacation", 4.8),
                ("trip", 4.0),
                ("luggage", 4.5),
                ("suitcase", 4.5),
                ("passport", 4.5),
                ("cruise", 4.8),
                ("baggage", 4.5),
                ("airport", 4.5),
                ("travel", 5.0),
            ],
        ),
        (
            "Personal Care",
            false,
            &[
                ("dry cleaning", 4.8),
                ("haircut", 5.0),
                ("hair cut", 5.0),
                ("barber", 5.0),
                ("salon", 4.8),
                ("nails", 4.5),
                ("manicure", 4.8),
                ("pedicure", 4.8),
                ("spa", 4.5),
                ("massage", 4.5),
                ("skincare", 4.5),
                ("cosmetics", 4.5),
                ("makeup", 4.5),
                ("shampoo", 4.2),
                ("toiletries", 4.5),
                ("grooming", 4.5),
                ("laundry", 4.0),
                ("personal care", 5.0),
            ],
        ),
        (
            "Home & Maintenance",
            false,
            &[
                ("home improvement", 5.0),
                ("lawn care", 5.0),
                ("mowing lawn", 5.0),
                ("lawn mowing", 5.0),
                ("ac repair", 5.0),
                ("pest control", 5.0),
                ("house cleaning", 4.8),
                ("plumber", 5.0),
                ("plumbing", 5.0),
                ("electrician", 5.0),
                ("hvac", 5.0),
                ("roof", 4.5),
                ("roofing", 4.8),
                ("lawn", 4.5),
                ("mowing", 4.5),
                ("landscaping", 4.8),
                ("mulch", 4.5),
                ("garden", 4.0),
                ("gardening", 4.2),
                ("hardware", 4.5),
                ("paint", 4.2),
                ("tools", 4.2),
                ("lumber", 4.5),
                ("handyman", 5.0),
                ("repair", 3.5),
                ("maintenance", 4.5),
                ("appliance", 4.2),
                ("filter", 3.8),
                ("housekeeper", 4.8),
                ("cleaning", 3.8),
            ],
        ),
        (
            "Taxes & Fees",
            false,
            &[
                ("tax payment", 5.0),
                ("income tax", 5.0),
                ("filing fee", 4.8),
                ("bank fee", 4.8),
                ("atm fee", 4.8),
                ("wire fee", 4.8),
                ("late fee", 4.8),
                ("credit card fee", 5.5),
                ("annual membership fee", 5.5),
                ("annual fee", 5.5),
                ("card fee", 5.0),
                ("membership fee", 4.8),
                ("foreign transaction fee", 5.0),
                ("irs", 4.8),
                ("cpa", 4.8),
                ("accountant", 4.5),
                ("turbotax", 4.8),
                ("taxes", 4.5),
                ("tax", 3.8),
                ("fee", 3.2),
                ("fine", 3.8),
            ],
        ),
        (
            "Income / Salary",
            false,
            &[
                ("paycheck", 5.0),
                ("salary", 5.0),
                ("payroll", 5.0),
                ("bonus", 4.8),
                ("reimbursement", 4.5),
                ("tax refund", 4.5),
                ("freelance", 4.5),
                ("side hustle", 4.5),
                ("commission", 4.2),
                ("stipend", 4.2),
                ("income", 4.0),
            ],
        ),
        (
            "Interest & Dividends",
            false,
            &[
                ("hysa interest", 5.0),
                ("savings interest", 5.0),
                ("cash back", 4.5),
                ("cashback", 4.5),
                ("dividend", 5.0),
                ("dividends", 5.0),
                ("interest earned", 5.0),
                ("interest", 3.5),
            ],
        ),
    ];

    let has_term = |haystack: &str, term: &str| -> bool {
        if term.contains(' ') {
            haystack.contains(term)
        } else {
            // Word-boundary check so "car" doesn't match "card" or "care", and "gas" doesn't match "vegas"
            haystack
                .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '\'')
                .any(|tok| tok == term || (term.len() >= 5 && tok.starts_with(term)))
        }
    };

    // Map category_id -> (score, is_transfer, best_matched_phrase)
    let mut scores: HashMap<String, (f64, bool, String)> = HashMap::new();
    let find_cat = |target_name: &str| -> Option<&Category> {
        let tl = target_name.to_lowercase();
        categories.iter().find(|c| {
            let cl = c.name.to_lowercase();
            cl == tl || cl.contains(&tl) || tl.contains(&cl)
        })
    };

    // 1. Score directly against the user's own category names (supports ANY custom category like "Pets", "Kids", "Homelab"!)
    //    For transfer categories (e.g. "Credit Card Payment"), require the full category name so
    //    partial words like "credit" or "card" in "Chase Credit Card Fee" never flip a fee into a transfer.
    for cat in categories {
        if cat.name == "Uncategorized" {
            continue;
        }
        if cat.kind == "transfer" {
            let full_cat = cat.name.trim().to_lowercase();
            if full_cat.len() >= 4 && has_term(&desc_lower, &full_cat) {
                let entry = scores
                    .entry(cat.id.clone())
                    .or_insert((0.0, true, String::new()));
                entry.0 += 4.2;
                if entry.2.is_empty() {
                    entry.2 = format!("category \"{full_cat}\"");
                }
            }
            continue;
        }
        let cat_tokens: Vec<String> = cat
            .name
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 3 && *w != "and")
            .map(ToString::to_string)
            .collect();
        for tok in &cat_tokens {
            if has_term(&desc_lower, tok) {
                let entry = scores
                    .entry(cat.id.clone())
                    .or_insert((0.0, false, String::new()));
                entry.0 += 4.2;
                if entry.2.is_empty() {
                    entry.2 = format!("category keyword \"{tok}\"");
                }
            }
        }
    }

    // 2. Score against the curated semantic concept lexicon (prioritizing user's description 2x over noisy merchant)
    for &(cat_hint, is_xfer, terms) in LEXICON {
        let Some(cat) = find_cat(cat_hint) else {
            continue;
        };
        let mut best_term = String::new();
        let mut best_term_w = 0.0f64;
        let mut total_w = 0.0f64;

        for &(term, weight) in terms {
            if !desc_lower.is_empty() && has_term(&desc_lower, term) {
                let w = weight * 1.3;
                total_w += w;
                if w > best_term_w {
                    best_term_w = w;
                    best_term = term.to_string();
                }
            } else if !full_lower.is_empty() && has_term(&full_lower, term) {
                let w = weight * 0.75;
                total_w += w;
                if w > best_term_w {
                    best_term_w = w;
                    best_term = term.to_string();
                }
            }
        }

        if total_w > 0.0 {
            let entry = scores
                .entry(cat.id.clone())
                .or_insert((0.0, is_xfer || cat.kind == "transfer", String::new()));
            entry.0 += total_w;
            if is_xfer {
                entry.1 = true;
            }
            if entry.2.is_empty() || best_term_w > 4.0 {
                entry.2 = format!("\"{best_term}\"");
            }
        }
    }

    // 3. Boost from Tier 1 explicit user rules (when merchant or description matches a saved rule)
    let rule_outcome = evaluate_rules(rules, merchant, &combined, None, amount_cents.unwrap_or(0));
    if let Some(ref cid) = rule_outcome.category_id {
        let entry = scores.entry(cid.clone()).or_insert((
            0.0,
            rule_outcome.is_transfer.unwrap_or(false),
            String::new(),
        ));
        // If user typed a specific description that matched lexicon strongly, let description win;
        // otherwise boost the explicit rule match!
        entry.0 += if desc_lower.is_empty() { 7.0 } else { 2.5 };
        if let Some(tr) = rule_outcome.is_transfer {
            entry.1 = tr;
        }
        if entry.2.is_empty() {
            entry.2 = format!(
                "rule \"{}\"",
                rule_outcome.matched_rule_name.as_deref().unwrap_or("saved")
            );
        }
    }

    // 4. Boost from Tier 2 learned merchant & historical purchase-note memory
    if let Some(learned) = memory.predict(&combined, description) {
        let entry = scores
            .entry(learned.category_id.clone())
            .or_insert((0.0, learned.is_transfer, String::new()));
        let boost = if learned.source == "exact_history" {
            4.5
        } else {
            3.2
        };
        entry.0 += boost;
        if learned.is_transfer {
            entry.1 = true;
        }
        if entry.2.is_empty() {
            entry.2 = "your past history".to_string();
        }
    }

    // Rank candidates descending by score
    let cat_lookup: HashMap<&str, &Category> =
        categories.iter().map(|c| (c.id.as_str(), c)).collect();
    let mut ranked: Vec<(&Category, f64, bool, String)> = scores
        .into_iter()
        .filter_map(|(cid, (sc, xfer, reason))| {
            cat_lookup
                .get(cid.as_str())
                .map(|&cat| (cat, sc, xfer, reason))
        })
        .collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    if let Some((top_cat, top_score, is_xfer, top_reason)) = ranked.first() {
        let second_score = ranked.get(1).map(|r| r.1).unwrap_or(0.0);
        let margin = (top_score - second_score).max(0.0);
        let confidence = ((top_score / (top_score + 2.2)) * 0.75 + (margin / (top_score + 0.5)) * 0.25)
            .clamp(0.45, 0.99);

        let alternatives = ranked
            .iter()
            .skip(1)
            .take(2)
            .map(|(cat, sc, _, _)| ClassificationAlternative {
                category_id: cat.id.clone(),
                category_name: cat.name.clone(),
                category_color: cat.color.clone(),
                score: (*sc * 10.0).round() / 10.0,
            })
            .collect();

        ClassificationResult {
            category_id: Some(top_cat.id.clone()),
            category_name: Some(top_cat.name.clone()),
            category_color: Some(top_cat.color.clone()),
            is_transfer: *is_xfer || top_cat.kind == "transfer",
            confidence: (confidence * 100.0).round() / 100.0,
            reason: format!("Matched {top_reason} → {}", top_cat.name),
            alternatives,
        }
    } else {
        ClassificationResult {
            category_id: None,
            category_name: None,
            category_color: None,
            is_transfer: false,
            confidence: 0.0,
            reason: "No strong match yet — describe the item in a few words".to_string(),
            alternatives: Vec::new(),
        }
    }
}

