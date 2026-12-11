//! Expense data: user-editable categories and bills logged one by one.

use serde::{Deserialize, Serialize};

use super::{BillId, CategoryId, Data, Date, Money};

/// The categories a new file starts with: name and whether it is a utility.
pub const DEFAULT_CATEGORIES: &[(&str, bool)] = &[
    ("Electricity", true),
    ("Gas", true),
    ("Water", true),
    ("Internet", true),
    ("Phone", true),
    ("Trash", true),
    ("Housing", false),
    ("Insurance", false),
    ("Groceries", false),
    ("Transport", false),
    ("Subscriptions", false),
    ("Health", false),
    ("Other", false),
];

/// A bill category. `utility` puts it in the utilities totals and filter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExpenseCategory {
    pub id: CategoryId,
    pub name: String,
    pub utility: bool,
    /// Hidden from pickers for new bills; bills that use it keep it. Archive a category that has
    /// bills instead of deleting it.
    #[serde(default)]
    pub archived: bool,
}

/// One bill paid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bill {
    pub id: BillId,
    pub date: Date,
    pub category: CategoryId,
    /// Positive amount paid (a refund may be negative).
    pub amount: Money,
    #[serde(default)]
    pub payee: String,
    #[serde(default)]
    pub note: String,
}

impl Data {
    pub fn category(&self, id: CategoryId) -> Option<&ExpenseCategory> {
        self.categories.iter().find(|c| c.id == id)
    }

    /// Whether the bill's category is a utility (false for an unknown category).
    pub fn is_utility(&self, bill: &Bill) -> bool {
        self.category(bill.category).is_some_and(|c| c.utility)
    }
}

// Expense arithmetic goes here (pure functions + tests): totals for a year, utilities-only
// totals, the month-by-category grid, monthly sums for the bar chart, and year-over-year per
// category to the same date.
