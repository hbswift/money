//! Split purchase support inside CSV import drafts (`ImportReview`).
//!
//! A single purchase or refund row may carry an in-progress or completed split (`DraftSplitLine`s)
//! saved inside [`super::state::UserOutcome::Split`]. Unfinished splits persist in the draft,
//! stay in `ToReview` with a plain [`SplitIssue`] reason, and block posting until every line has
//! a distinct active category and a same-sign non-zero amount adding up to the row's amount to
//! the cent. Splits never create or update a merchant rule.

use std::collections::HashMap;
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::state::InvalidationReason;
use crate::model::splits::{SplitError, SplitLine, check_splits};
use crate::model::{CategoryId, MAX_CENTS, Money};

/// One line of a split stored in a CSV import draft (may be unfinished until the user completes it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DraftSplitLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<CategoryId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<Money>,
}

/// Why an unfinished or invalid draft split stays in `ToReview`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SplitIssue {
    NeedMoreLines,
    MissingCategory,
    DuplicateCategory,
    InvalidAmount,
    WrongSign,
    Mismatch { remaining: Money },
}

/// Validates a draft split against `row_amount` and the book's categories.
///
/// Returns `Ok(valid_lines)` when ready to post, or `Err((issue, invalidation))` when the row
/// must stay in `ToReview`.
pub(crate) fn evaluate_draft_split(
    row_amount: Money,
    lines: &[DraftSplitLine],
    category_archived: &HashMap<CategoryId, bool>,
) -> Result<Vec<SplitLine>, (SplitIssue, Option<InvalidationReason>)> {
    let mut inv: Option<InvalidationReason> = None;
    for line in lines {
        if let Some(cat) = line.category {
            match category_archived.get(&cat) {
                None => inv = inv.or(Some(InvalidationReason::CategoryDeleted)),
                Some(true) => inv = inv.or(Some(InvalidationReason::CategoryArchived)),
                Some(false) => {}
            }
        }
    }
    if inv.is_some() {
        return Err((SplitIssue::MissingCategory, inv));
    }
    if lines.len() < 2 {
        return Err((SplitIssue::NeedMoreLines, None));
    }
    if let Some(resolved) = lines
        .iter()
        .map(|l| Some(SplitLine { category: l.category?, amount: l.amount? }))
        .collect::<Option<Vec<SplitLine>>>()
    {
        return match check_splits(row_amount, &resolved) {
            Ok(()) => Ok(resolved),
            Err(SplitError::TooFewLines) => Err((SplitIssue::NeedMoreLines, None)),
            Err(SplitError::DuplicateCategory(_)) => Err((SplitIssue::DuplicateCategory, None)),
            Err(SplitError::ZeroBill | SplitError::ZeroLine | SplitError::Overflow) => {
                Err((SplitIssue::InvalidAmount, None))
            }
            Err(SplitError::WrongSign) => Err((SplitIssue::WrongSign, None)),
            Err(SplitError::Mismatch { remaining }) => Err((SplitIssue::Mismatch { remaining }, None)),
        };
    }

    if row_amount.is_zero() {
        return Err((SplitIssue::InvalidAmount, None));
    }
    let want_neg = row_amount.is_negative();
    let mut seen_cats = HashSet::with_capacity(lines.len());
    let mut missing_cat = false;
    let mut dup_cat = false;
    let mut sum: i128 = 0;

    for line in lines {
        match line.category {
            Some(c) => {
                if !seen_cats.insert(c) {
                    dup_cat = true;
                }
            }
            None => missing_cat = true,
        }
        if let Some(a) = line.amount
            && !a.is_zero()
        {
            if a.is_negative() != want_neg {
                return Err((SplitIssue::WrongSign, None));
            }
            if a.cents().unsigned_abs() > MAX_CENTS as u64 {
                return Err((SplitIssue::InvalidAmount, None));
            }
            sum += i128::from(a.cents());
        }
    }

    let diff = i128::from(row_amount.cents()) - sum;
    if diff != 0 {
        let clamped = diff.clamp(-i128::from(MAX_CENTS), i128::from(MAX_CENTS)) as i64;
        return Err((SplitIssue::Mismatch { remaining: Money::from_cents(clamped) }, None));
    }
    if dup_cat {
        return Err((SplitIssue::DuplicateCategory, None));
    }
    if missing_cat {
        return Err((SplitIssue::MissingCategory, None));
    }
    Err((SplitIssue::InvalidAmount, None))
}
