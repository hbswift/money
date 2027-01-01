//! Category and Pays-debt suggestion engine for CSV import (brief decision 10).
//!
//! Order of precedence for categories:
//! 1. An explicit [`MerchantRule`] in this book (or queued in this review) whose category is active.
//! 2. A consistent past category across all bills in `data.bills` with the same payee key
//!    (`payees::key`). If past bills disagree, stop and send to To review (`Conflict`).
//! 3. A mapped bank category whose meaning matches an active category in the book. Chase's `Gas`
//!    means fuel -> Transport, never the `Gas` utility category. Vague bank categories
//!    (`Bills & Utilities`, `Shopping`, `Drugstores`, etc.) are never auto-mapped; `Food & Drink`
//!    maps only when the book has an active Dining-like category.
//!
//! Pays debt from history: if every past bill for a payee pays the same still-payable debt
//! (`Data::payable_debts`), suggest that debt alongside the category so mortgage and loan
//! payments keep their link unless the person clears it.

use std::collections::HashMap;
use std::collections::HashSet;

use super::classify::StatementKind;
use super::state::SuggestionSource;
use super::types::MerchantRule;
use crate::model::AccountId;
use crate::model::CategoryId;
use crate::model::Data;
use crate::model::ExpenseCategory;
use crate::model::payees;

/// Result of attempting to suggest an active category for one bill or refund row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CategorySuggestion {
    Suggested {
        category: CategoryId,
        source: SuggestionSource,
    },
    Conflict(Vec<CategoryId>),
    None {
        /// Optional non-binding hint (e.g. `Drugstores` -> Health) while staying To review.
        hint: Option<CategoryId>,
    },
}

enum PayeeHistory {
    Single(CategoryId),
    Conflict(Vec<CategoryId>),
}

enum DebtHistory {
    Consistent(AccountId),
    MixedOrNone,
}

struct PayeeEntry {
    category: Option<PayeeHistory>,
    debt: DebtHistory,
}

/// Pre-indexed past payee categories and debt links built once per recompute (`O(bills)`).
pub(crate) struct CategoryIndex<'a> {
    active_categories: HashSet<CategoryId>,
    rules: HashMap<String, CategoryId>,
    history: HashMap<String, PayeeEntry>,
    payable_debts: HashSet<AccountId>,
    active_by_key: HashMap<String, Vec<&'a ExpenseCategory>>,
}

impl<'a> CategoryIndex<'a> {
    pub fn build(data: &'a Data, saved_rules: &[MerchantRule]) -> Self {
        let mut active_by_key: HashMap<String, Vec<&'a ExpenseCategory>> = HashMap::new();
        let mut active_categories: HashSet<CategoryId> = HashSet::with_capacity(data.categories.len());
        for cat in data.active_categories() {
            active_categories.insert(cat.id);
            active_by_key.entry(payees::key(&cat.name)).or_default().push(cat);
        }
        let payable_debts: HashSet<AccountId> =
            data.payable_debts().into_iter().map(|a| a.id).collect();

        let mut rules: HashMap<String, CategoryId> = HashMap::new();
        for r in saved_rules {
            let k = payees::key(&r.key);
            if !k.is_empty() && active_categories.contains(&r.category) {
                rules.insert(k, r.category);
            }
        }

        let mut history: HashMap<String, PayeeEntry> = HashMap::new();
        for bill in &data.bills {
            let k = payees::key(&bill.payee);
            if k.is_empty() {
                continue;
            }
            // Split bills don't say which single category a payee usually has, so they are left
            // out of past-payee category suggestions while still participating in Pays-debt history.
            let single_cat = (!bill.is_split()).then_some(bill.category);
            match history.get_mut(&k) {
                None => {
                    let debt = match bill.debt {
                        Some(aid) => DebtHistory::Consistent(aid),
                        None => DebtHistory::MixedOrNone,
                    };
                    history.insert(k, PayeeEntry { category: single_cat.map(PayeeHistory::Single), debt });
                }
                Some(entry) => {
                    if let Some(cat) = single_cat {
                        match &mut entry.category {
                            None => entry.category = Some(PayeeHistory::Single(cat)),
                            Some(hist) => record_payee_cat(hist, cat),
                        }
                    }
                    match (&entry.debt, bill.debt) {
                        (DebtHistory::Consistent(existing), Some(aid)) if *existing == aid => {}
                        _ => entry.debt = DebtHistory::MixedOrNone,
                    }
                }
            }
        }

        CategoryIndex { active_categories, rules, history, payable_debts, active_by_key }
    }

    /// Suggests a payable debt if every past bill of `merchant_key` pays that same still-payable
    /// debt. Checks and refunds never auto-suggest a debt.
    pub fn suggest_debt(
        &self,
        merchant_key: &str,
        statement_kind: StatementKind,
        is_refund: bool,
    ) -> Option<AccountId> {
        if merchant_key.is_empty()
            || is_refund
            || statement_kind == StatementKind::Check
            || is_payment_service(merchant_key)
        {
            return None;
        }
        match self.history.get(merchant_key).map(|e| &e.debt) {
            Some(DebtHistory::Consistent(aid)) if self.payable_debts.contains(aid) => Some(*aid),
            _ => None,
        }
    }

    pub fn suggest(
        &self,
        merchant_key: &str,
        bank_category: Option<&str>,
        statement_kind: StatementKind,
    ) -> CategorySuggestion {
        if !merchant_key.is_empty()
            && let Some(&category) = self.rules.get(merchant_key)
        {
            return CategorySuggestion::Suggested {
                category,
                source: SuggestionSource::MerchantRule,
            };
        }

        if statement_kind == StatementKind::Check || is_payment_service(merchant_key) {
            return CategorySuggestion::None { hint: None };
        }

        if !merchant_key.is_empty()
            && let Some(entry) = self.history.get(merchant_key)
            && let Some(cat_hist) = &entry.category
        {
            match cat_hist {
                PayeeHistory::Single(cat_id) => {
                    if self.active_categories.contains(cat_id) {
                        return CategorySuggestion::Suggested {
                            category: *cat_id,
                            source: SuggestionSource::PastPayee,
                        };
                    }
                }
                PayeeHistory::Conflict(cats) => {
                    return CategorySuggestion::Conflict(cats.clone());
                }
            }
        }

        let Some(raw) = bank_category else {
            return CategorySuggestion::None { hint: None };
        };
        self.map_bank_category(raw)
    }

    /// Maps `raw` bank category to an active book category (exposed for per-recompute caching).
    pub(crate) fn map_bank_category_cached(&self, raw: &str) -> CategorySuggestion {
        self.map_bank_category(raw)
    }

    fn map_bank_category(&self, raw: &str) -> CategorySuggestion {
        let key = payees::key(raw);
        if key.is_empty() {
            return CategorySuggestion::None { hint: None };
        }

        if matches!(key.as_str(), "drugstores" | "drugstore" | "pharmacy" | "pharmacies") {
            let hint = self.find_active(&["health", "healthcare", "medical"], false);
            return CategorySuggestion::None { hint };
        }

        if is_vague_bank_category(&key) {
            return CategorySuggestion::None { hint: None };
        }

        if matches!(
            key.as_str(),
            "gas"
                | "gas station"
                | "gas stations"
                | "fuel"
                | "automotive"
                | "auto"
                | "auto & transport"
                | "auto and transport"
                | "transit"
                | "public transit"
                | "parking"
                | "tolls"
                | "commute"
        ) {
            return self.mapped_or_none(self.find_active(
                &[
                    "transport",
                    "transportation",
                    "auto",
                    "automotive",
                    "car",
                    "fuel",
                    "transit",
                    "commute",
                ],
                false,
            ));
        }

        if matches!(
            key.as_str(),
            "food & drink"
                | "food and drink"
                | "dining"
                | "restaurants"
                | "restaurant"
                | "coffee shops"
                | "fast food"
                | "bars"
                | "cafes"
        ) {
            return self.mapped_or_none(self.find_active(
                &[
                    "dining",
                    "restaurants",
                    "restaurant",
                    "eating out",
                    "food & drink",
                    "food and drink",
                ],
                false,
            ));
        }

        let mapped = match key.as_str() {
            "groceries" | "grocery" | "supermarkets" | "supermarket" => {
                self.find_active(&["groceries", "grocery", "supermarkets"], false)
            }
            "health & wellness" | "health and wellness" | "health" | "healthcare" | "medical"
            | "doctor" | "dentist" | "vision" => {
                self.find_active(&["health", "healthcare", "medical"], false)
            }
            "insurance" | "auto insurance" | "health insurance" | "home insurance"
            | "life insurance" => self.find_active(&["insurance"], false),
            "housing" | "rent" | "mortgage" | "rent & mortgage" | "mortgage & rent" => {
                self.find_active(&["housing", "rent", "mortgage"], false)
            }
            "subscriptions" | "subscription" | "streaming" | "digital services" | "software"
            | "memberships" => self.find_active(&["subscriptions", "subscription"], false),
            "internet" | "internet & cable" | "cable & internet" | "broadband" => {
                self.find_active(&["internet", "internet & cable"], true)
            }
            "phone" | "mobile phone" | "cell phone" | "wireless" | "telephone" => {
                self.find_active(&["phone", "mobile", "wireless"], true)
            }
            "electricity" | "electric" | "power" => {
                self.find_active(&["electricity", "electric"], true)
            }
            "water" | "water & sewer" => self.find_active(&["water"], true),
            "trash" | "garbage" | "waste" | "sanitation" => {
                self.find_active(&["trash", "garbage", "waste"], true)
            }
            _ => self.exact_non_utility_match(&key),
        };
        self.mapped_or_none(mapped)
    }

    fn mapped_or_none(&self, category: Option<CategoryId>) -> CategorySuggestion {
        match category {
            Some(category) => CategorySuggestion::Suggested {
                category,
                source: SuggestionSource::BankCategory,
            },
            None => CategorySuggestion::None { hint: None },
        }
    }

    fn find_active(&self, names: &[&str], allow_utility: bool) -> Option<CategoryId> {
        let mut found: Option<CategoryId> = None;
        for &name in names {
            let Some(cats) = self.active_by_key.get(name) else { continue };
            for cat in cats {
                if !allow_utility && cat.utility {
                    continue;
                }
                if found.is_some() {
                    return None;
                }
                found = Some(cat.id);
            }
            if found.is_some() {
                return found;
            }
        }
        None
    }

    fn exact_non_utility_match(&self, bank_key: &str) -> Option<CategoryId> {
        let cats = self.active_by_key.get(bank_key)?;
        let non_util: Vec<&ExpenseCategory> = cats.iter().copied().filter(|c| !c.utility).collect();
        match non_util.as_slice() {
            [only] => Some(only.id),
            _ => None,
        }
    }
}

fn record_payee_cat(hist: &mut PayeeHistory, cat: CategoryId) {
    match hist {
        PayeeHistory::Single(existing) if *existing == cat => {}
        PayeeHistory::Single(existing) => {
            let mut cats = vec![*existing, cat];
            cats.sort_unstable();
            *hist = PayeeHistory::Conflict(cats);
        }
        PayeeHistory::Conflict(cats) => {
            if !cats.contains(&cat) {
                cats.push(cat);
                cats.sort_unstable();
            }
        }
    }
}

pub(crate) fn is_payment_service(merchant_key: &str) -> bool {
    const SERVICES: &[&str] = &["venmo", "paypal", "zelle", "cash app", "cashapp"];
    SERVICES.iter().any(|&svc| {
        merchant_key
            .strip_prefix(svc)
            .is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_alphanumeric()))
    })
}

fn is_vague_bank_category(key: &str) -> bool {
    matches!(
        key,
        "bills & utilities"
            | "bills and utilities"
            | "utilities"
            | "shopping"
            | "personal"
            | "miscellaneous"
            | "misc"
            | "other"
            | "uncategorized"
            | "fees & adjustments"
            | "fees and adjustments"
            | "fees"
            | "home"
            | "gifts & donations"
            | "gifts and donations"
            | "professional services"
            | "services"
            | "general merchandise"
            | "merchandise"
            | "cash & atm"
            | "atm"
            | "transfers"
            | "transfer"
            | "payment"
            | "payments"
            | "credit card payment"
            | "adjustment"
            | "adjustments"
    )
}
