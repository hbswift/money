//! Editable state, live reconciliation status, and validation for splitting a bill or CSV import
//! row across categories.

use std::collections::HashSet;

use rune_kit::SelectState;

use crate::model::csv_import::DraftSplitLine;
use crate::model::splits::{SplitError, SplitLine, validate_splits};
use crate::model::{CategoryId, MAX_CENTS, Money, MoneyFmt};
use crate::ui::AmountDraft;

/// One editable line inside a split editor.
#[derive(Clone, Debug, Default)]
pub struct SplitLineDraft {
    pub id: u64,
    pub category: Option<CategoryId>,
    pub category_menu: SelectState,
    pub category_error: Option<String>,
    pub amount: AmountDraft,
    /// True when `amount.error` is a sign-mismatch message (masked neutrally while Hide amounts is on).
    pub amount_wrong_sign: bool,
}

/// Scratch state for safe split-editor lenses after a dialog closes.
#[derive(Clone, Debug, Default)]
pub struct SplitScratch {
    pub draft: SplitDraft,
}

/// Form-level split validation error, formatted at render time through `MoneyFmt` so toggling
/// Hide amounts while an alert is on screen never leaks currency figures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitFormError {
    TooFewLines,
    Mismatch { bill_amount: Money },
    CheckLines,
}

impl SplitFormError {
    pub fn format(self, sym: MoneyFmt<'_>) -> String {
        match self {
            SplitFormError::TooFewLines => "Add at least two categories to split this bill.".to_owned(),
            SplitFormError::Mismatch { bill_amount } => {
                if sym.is_hidden() {
                    "Split lines must add up to the bill amount.".to_owned()
                } else {
                    format!("Split lines must add up to {}.", bill_amount.format(sym))
                }
            }
            SplitFormError::CheckLines => "Check each category and amount.".to_owned(),
        }
    }
}

/// Editable split state for a bill or CSV import row.
#[derive(Clone, Debug, Default)]
pub struct SplitDraft {
    pub lines: Vec<SplitLineDraft>,
    pub next_id: u64,
    pub error: Option<SplitFormError>,
    pub(crate) scratch_amount: AmountDraft,
    pub(crate) scratch_menu: SelectState,
}

/// Live reconciliation summary shown beside "+ Add category".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitStatus {
    NoBillAmount,
    WrongSign,
    Balanced,
    Left(Money),
    Over(Money),
}

impl SplitDraft {
    /// Starts a new 2-line split, carrying over any already-selected category on the first line.
    pub fn start(first_category: Option<CategoryId>) -> SplitDraft {
        SplitDraft {
            lines: vec![
                SplitLineDraft { id: 1, category: first_category, ..SplitLineDraft::default() },
                SplitLineDraft { id: 2, category: None, ..SplitLineDraft::default() },
            ],
            next_id: 3,
            error: None,
            ..SplitDraft::default()
        }
    }

    /// Prefills from saved [`SplitLine`]s on an existing bill.
    pub fn from_splits(splits: &[SplitLine]) -> SplitDraft {
        let mut next_id = 1u64;
        let lines = splits
            .iter()
            .map(|l| {
                let id = next_id;
                next_id += 1;
                SplitLineDraft {
                    id,
                    category: Some(l.category),
                    amount: AmountDraft::new(Some(l.amount)),
                    ..SplitLineDraft::default()
                }
            })
            .collect();
        SplitDraft { lines, next_id, error: None, ..SplitDraft::default() }
    }

    /// Prefills from saved [`DraftSplitLine`]s in a CSV import draft (finished or unfinished).
    pub fn from_draft_lines(lines: &[DraftSplitLine]) -> SplitDraft {
        let mut next_id = 1u64;
        let out = lines
            .iter()
            .map(|l| {
                let id = next_id;
                next_id += 1;
                SplitLineDraft {
                    id,
                    category: l.category,
                    amount: AmountDraft::new(l.amount),
                    ..SplitLineDraft::default()
                }
            })
            .collect();
        SplitDraft { lines: out, next_id, error: None, ..SplitDraft::default() }
    }

    /// Appends a new line prefilled with what is left to split (when non-zero and same sign as
    /// `bill_amount`). Returns the new line's stable id.
    pub fn add_line(&mut self, bill_amount: Option<Money>, symbol: &str) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let prefill = match self.status(bill_amount, symbol) {
            SplitStatus::Left(rem) if !rem.is_zero() => Some(rem),
            _ => None,
        };
        let mut amount = AmountDraft::new(prefill);
        if prefill.is_some() {
            let n = amount.edit.text.len();
            amount.edit.set_selection(0, n);
        }
        self.lines.push(SplitLineDraft { id, category: None, amount, ..SplitLineDraft::default() });
        self.error = None;
        id
    }

    /// Removes line `id`. Returns `Some(remaining_category)` when removing drops to 1 or fewer
    /// lines (turning the bill back into an ordinary single-category bill).
    pub fn remove_line(&mut self, id: u64) -> Option<Option<CategoryId>> {
        self.lines.retain(|l| l.id != id);
        self.error = None;
        if self.lines.len() <= 1 {
            Some(self.lines.first().and_then(|l| l.category))
        } else {
            None
        }
    }

    /// Validates syntax of non-empty amount fields for saving an unfinished CSV draft so typed
    /// unparseable text is never silently dropped. Blank amounts, missing categories, and
    /// unbalanced sums remain allowed.
    pub fn validate_unfinished(&mut self, symbol: &str) -> Option<Vec<DraftSplitLine>> {
        self.error = None;
        let mut ok = true;
        let mut out = Vec::with_capacity(self.lines.len());
        for line in &mut self.lines {
            line.category_error = None;
            line.amount.error = None;
            line.amount_wrong_sign = false;
            let raw = line.amount.edit.text.trim();
            let amount = if raw.is_empty() {
                None
            } else {
                match line.amount.validate(symbol, true) {
                    Some(m) => Some(m),
                    None => {
                        ok = false;
                        None
                    }
                }
            };
            out.push(DraftSplitLine { category: line.category, amount });
        }
        ok.then_some(out)
    }

    /// Whether every line has a distinct category in `known` and the amounts balance cleanly to
    /// `bill_amount` (i.e. Save split will succeed).
    pub fn is_complete(&self, bill_amount: Money, known: &[CategoryId], symbol: &str) -> bool {
        if self.lines.len() < 2 || self.status(Some(bill_amount), symbol) != SplitStatus::Balanced {
            return false;
        }
        let mut seen = HashSet::with_capacity(self.lines.len());
        self.lines
            .iter()
            .all(|l| l.category.is_some_and(|c| known.contains(&c) && seen.insert(c)))
    }

    /// Live reconciliation status against `bill_amount`.
    pub fn status(&self, bill_amount: Option<Money>, symbol: &str) -> SplitStatus {
        let Some(total) = bill_amount.filter(|m| !m.is_zero()) else {
            return SplitStatus::NoBillAmount;
        };
        let want_neg = total.is_negative();
        let mut sum: i128 = 0;
        let mut any_bad_text = false;
        let mut non_zero_lines = 0usize;
        for line in &self.lines {
            let raw = line.amount.edit.text.trim();
            if raw.is_empty() {
                continue;
            }
            match Money::parse(raw, symbol) {
                Ok(m) if !m.is_zero() => {
                    if m.is_negative() != want_neg {
                        return SplitStatus::WrongSign;
                    }
                    sum += i128::from(m.cents());
                    non_zero_lines += 1;
                }
                Ok(_) => {}
                Err(_) => any_bad_text = true,
            }
        }
        let diff = i128::from(total.cents()) - sum;
        if diff == 0 && !any_bad_text && non_zero_lines >= 2 && non_zero_lines == self.lines.len() {
            return SplitStatus::Balanced;
        }
        let clamped = diff.clamp(-i128::from(MAX_CENTS), i128::from(MAX_CENTS)) as i64;
        let rem = Money::from_cents(clamped);
        if diff == 0 {
            SplitStatus::Left(Money::ZERO)
        } else if rem.is_negative() == want_neg {
            SplitStatus::Left(rem)
        } else {
            SplitStatus::Over(rem.abs())
        }
    }

    /// Validates every line against `bill_amount` and `known` category ids, setting inline field
    /// and summary errors on failure.
    pub fn validate(
        &mut self,
        bill_amount: Money,
        known: &[CategoryId],
        symbol: &str,
    ) -> Option<Vec<SplitLine>> {
        self.error = None;
        if self.lines.len() < 2 {
            self.error = Some(SplitFormError::TooFewLines);
            return None;
        }
        let want_neg = bill_amount.is_negative();
        let mut seen = HashSet::with_capacity(self.lines.len());
        let mut ok = true;
        let mut out = Vec::with_capacity(self.lines.len());
        for line in &mut self.lines {
            line.category_error = None;
            line.amount_wrong_sign = false;
            let cat = line.category.filter(|c| known.contains(c));
            if cat.is_none() {
                line.category_error = Some("Choose a category.".to_owned());
                ok = false;
            } else if let Some(c) = cat
                && !seen.insert(c)
            {
                line.category_error = Some("Choose a different category.".to_owned());
                ok = false;
            }
            let amt = line.amount.validate(symbol, true);
            if let Some(m) = amt {
                if m.is_zero() {
                    line.amount.error = Some("Enter an amount other than zero.".to_owned());
                    ok = false;
                } else if m.is_negative() != want_neg {
                    line.amount_wrong_sign = true;
                    line.amount.error = Some(if want_neg {
                        "Enter a negative amount for a refund.".to_owned()
                    } else {
                        "Enter a positive amount.".to_owned()
                    });
                    ok = false;
                }
            } else {
                ok = false;
            }
            if let (Some(category), Some(amount)) = (cat, amt)
                && line.category_error.is_none()
                && line.amount.error.is_none()
            {
                out.push(SplitLine { category, amount });
            }
        }
        if !ok {
            return None;
        }
        match validate_splits(bill_amount, &out) {
            Ok(valid) => Some(valid),
            Err(SplitError::Mismatch { .. }) => {
                self.error = Some(SplitFormError::Mismatch { bill_amount });
                None
            }
            Err(_) => {
                self.error = Some(SplitFormError::CheckLines);
                None
            }
        }
    }

    /// Returns `(focus_key, primary_reveal_key, extra_reveal_key)` for the first invalid split
    /// field or form-level split error, so a scrolling dialog can bring the message into view and
    /// put focus somewhere useful.
    pub fn first_invalid_reveal(&self, prefix: &str) -> Option<(String, String, Option<String>)> {
        for line in &self.lines {
            if line.category_error.is_some() {
                return Some((
                    format!("{prefix}/cat-{}-trigger", line.id),
                    format!("{prefix}/line-{}", line.id),
                    None,
                ));
            }
            if line.amount.error.is_some() {
                return Some((
                    format!("{prefix}/amt-{}", line.id),
                    format!("{prefix}/line-{}", line.id),
                    None,
                ));
            }
        }
        self.error.map(|err| {
            let focus = match err {
                SplitFormError::TooFewLines => format!("{prefix}/add"),
                SplitFormError::Mismatch { .. } | SplitFormError::CheckLines => self
                    .lines
                    .last()
                    .map(|l| format!("{prefix}/amt-{}", l.id))
                    .unwrap_or_else(|| format!("{prefix}/add")),
            };
            (focus, format!("{prefix}/controls"), Some(format!("{prefix}/error")))
        })
    }

    pub fn line_mut(&mut self, id: u64) -> Option<&mut SplitLineDraft> {
        self.lines.iter_mut().find(|l| l.id == id)
    }

    pub(crate) fn line_menu_mut(&mut self, id: u64) -> &mut SelectState {
        if let Some(i) = self.lines.iter().position(|l| l.id == id) {
            &mut self.lines[i].category_menu
        } else {
            &mut self.scratch_menu
        }
    }

    pub(crate) fn line_amount_mut(&mut self, id: u64) -> &mut AmountDraft {
        if let Some(i) = self.lines.iter().position(|l| l.id == id) {
            &mut self.lines[i].amount
        } else {
            &mut self.scratch_amount
        }
    }
}
