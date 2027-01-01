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

use super::review::ImportReview;
use super::state::{InvalidationReason, UserOutcome};
use crate::model::splits::{SplitLine, validate_splits};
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
    let want_neg = row_amount.is_negative();
    let mut seen_cats = HashSet::with_capacity(lines.len());
    let mut missing_cat = false;
    let mut dup_cat = false;
    let mut missing_or_zero_amt = false;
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
        match line.amount {
            Some(a) if !a.is_zero() => {
                if a.is_negative() != want_neg {
                    return Err((SplitIssue::WrongSign, None));
                }
                if a.cents().abs() > MAX_CENTS {
                    return Err((SplitIssue::InvalidAmount, None));
                }
                sum += i128::from(a.cents());
            }
            _ => missing_or_zero_amt = true,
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
    if missing_or_zero_amt {
        return Err((SplitIssue::InvalidAmount, None));
    }

    let resolved: Vec<SplitLine> = lines
        .iter()
        .filter_map(|l| Some(SplitLine { category: l.category?, amount: l.amount? }))
        .collect();
    validate_splits(row_amount, &resolved).map_err(|_| (SplitIssue::InvalidAmount, None))
}

impl ImportReview {
    /// Remaps category `from` to `into` across draft decisions (including split lines) and
    /// pending rules when `from` is merged into `into`.
    pub(crate) fn replace_category(&mut self, from: CategoryId, into: CategoryId) {
        if from == into {
            return;
        }
        for rule in &mut self.pending_rules {
            if rule.category == from {
                rule.category = into;
            }
        }
        for row in &mut self.rows {
            let parsed_amt = self.files.get(row.file_idx).and_then(|f| f.rows.get(row.row_index)).map(|p| p.amount);
            remap_outcome(&mut row.decision.action, from, into, parsed_amt);
            remap_outcome(&mut row.decision.before_skip, from, into, parsed_amt);
        }
    }
}

fn remap_outcome(
    slot: &mut Option<UserOutcome>,
    from: CategoryId,
    into: CategoryId,
    row_amount: Option<Money>,
) {
    match slot {
        Some(UserOutcome::Bill { category }) if *category == from => {
            *category = into;
        }
        Some(UserOutcome::Split { lines }) => {
            if !lines.iter().any(|l| l.category == Some(from)) {
                return;
            }
            let mut combined: Vec<DraftSplitLine> = Vec::with_capacity(lines.len());
            for mut line in lines.drain(..) {
                if line.category == Some(from) {
                    line.category = Some(into);
                }
                if let Some(cat) = line.category
                    && let Some(prev) = combined.iter_mut().find(|p| p.category == Some(cat))
                {
                    prev.amount = match (prev.amount, line.amount) {
                        (Some(a), Some(b)) => Some(a + b),
                        (Some(a), None) | (None, Some(a)) => Some(a),
                        (None, None) => None,
                    };
                } else {
                    combined.push(line);
                }
            }
            if combined.len() == 1
                && let Some(cat) = combined[0].category
                && row_amount.is_some_and(|amt| combined[0].amount == Some(amt))
            {
                *slot = Some(UserOutcome::Bill { category: cat });
            } else {
                *lines = combined;
            }
        }
        _ => {}
    }
}
