//! Plain serializable types that PR 3 stores in `Data`: source accounts, merchant rules,
//! handled rows, and import files.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use super::filename::hints_from_filename;
use super::layout::{BuiltinLayout, ColumnMapping, DetectedLayout, LayoutSignature, SourceKind};
use super::parse::{ParsedRow, parse_mapped};
use super::reader::CsvTable;
use crate::model::{BillId, CategoryId, Date, IncomeScheduleId, Money, ReceiptId};

macro_rules! import_id {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {$(
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    )*};
}

import_id! {
    /// Stable id of a [`SourceAccount`] saved in the book.
    SourceAccountId,
    /// Stable id of a CSV file inside an [`super::ImportReview`].
    ImportFileId,
    /// Stable id of a transaction row inside an [`super::ImportReview`].
    ImportRowId,
}

/// The CSV layout remembered for a [`SourceAccount`]: either a built-in bank format or a saved
/// column mapping for an unfamiliar layout signature.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccountLayout {
    Builtin(BuiltinLayout),
    Mapped {
        signature: LayoutSignature,
        mapping: ColumnMapping,
    },
}

impl AccountLayout {
    /// Exact layout match: same built-in, or same mapped signature.
    pub fn matches_exact(&self, detected: &DetectedLayout) -> bool {
        match (self, detected) {
            (AccountLayout::Builtin(a), DetectedLayout::Builtin(b)) => a == b,
            (
                AccountLayout::Mapped { signature: a, .. },
                DetectedLayout::Unfamiliar { signature: b },
            ) => a == b,
            _ => false,
        }
    }

    /// Layout match for account suggestion: an exact match, or Amex's `Date,Description,Amount`
    /// headings matching whichever of the layout or file is unfamiliar.
    pub fn matches_detected(&self, detected: &DetectedLayout) -> bool {
        if self.matches_exact(detected) {
            return true;
        }
        let amex_sig = BuiltinLayout::AmexCredit.header_signature();
        matches!(
            (self, detected),
            (
                AccountLayout::Builtin(BuiltinLayout::AmexCredit),
                DetectedLayout::Unfamiliar { signature },
            ) | (
                AccountLayout::Mapped { signature, .. },
                DetectedLayout::Builtin(BuiltinLayout::AmexCredit),
            ) if *signature == amex_sig
        )
    }

    pub fn mapping_for(&self, signature: &LayoutSignature) -> Option<&ColumnMapping> {
        match self {
            AccountLayout::Mapped { signature: s, mapping } if s == signature => Some(mapping),
            _ => None,
        }
    }
}

/// Adds or replaces one layout in an account's remembered layout list without overwriting other
/// built-in formats or other heading signatures.
pub fn upsert_account_layout(layouts: &mut Vec<AccountLayout>, layout: AccountLayout) {
    match &layout {
        AccountLayout::Builtin(b) => {
            if !layouts.iter().any(|l| matches!(l, AccountLayout::Builtin(x) if x == b)) {
                layouts.push(layout);
            }
        }
        AccountLayout::Mapped { signature, .. } => {
            if let Some(slot) = layouts
                .iter_mut()
                .find(|l| matches!(l, AccountLayout::Mapped { signature: s, .. } if s == signature))
            {
                *slot = layout;
            } else {
                layouts.push(layout);
            }
        }
    }
}

/// A bank or card source account remembered by the book (separate from Net worth accounts).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceAccount {
    pub id: SourceAccountId,
    pub name: String,
    pub kind: SourceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_four: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<AccountLayout>,
}

impl SourceAccount {
    pub fn matches_exact(&self, detected: &DetectedLayout) -> bool {
        self.layouts.iter().any(|l| l.matches_exact(detected))
    }

    pub fn matches_detected(&self, detected: &DetectedLayout) -> bool {
        self.layouts.iter().any(|l| l.matches_detected(detected))
    }

    pub fn has_builtin_amex(&self) -> bool {
        self.layouts.iter().any(|l| matches!(l, AccountLayout::Builtin(BuiltinLayout::AmexCredit)))
    }

    pub fn mapping_for(&self, signature: &LayoutSignature) -> Option<&ColumnMapping> {
        self.layouts.iter().find_map(|l| l.mapping_for(signature))
    }
}

/// Result of suggesting which existing [`SourceAccount`] a CSV file belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceAccountSuggestion {
    /// Confident match from matching last-four digits (and kind) or overlapping rows.
    Matched(SourceAccountId),
    /// Weak match resting only on layout or sparse row overlap: the picker pre-fills this
    /// account but asks the person to confirm or choose another.
    NeedsConfirmation(SourceAccountId),
    Ambiguous(Vec<SourceAccountId>),
    None,
}

/// Suggests a [`SourceAccount`] from evidence in strict order:
/// 1. Same last four digits **and** the same kind (never a different kind).
/// 2. Overlapping rows already handled **or** in the open draft (matches by itself only when
///    exactly one account shares rows and that overlap is strong; when several accounts share
///    rows, suggests the one with the most hits and asks, or returns `Ambiguous` on a tie).
/// 3. The same layout (always asks for confirmation).
///
/// An account whose known `last_four` digits differ from the file name's digits is never
/// suggested. When `rows` is empty and `detected` is an unfamiliar layout, parses `table` using
/// each matching account's saved column mapping so overlapping rows still identify the account
/// before Match columns runs.
pub fn suggest_source_account_for_table(
    accounts: &[SourceAccount],
    handled: &[HandledRow],
    draft_files: &[ImportFile],
    file_name: &str,
    detected: Option<&DetectedLayout>,
    rows: &[ParsedRow],
    table_ctx: Option<(&CsvTable, &str, Date)>,
) -> SourceAccountSuggestion {
    if accounts.is_empty() {
        return SourceAccountSuggestion::None;
    }
    let hints = hints_from_filename(file_name);
    let is_amex = matches!(detected, Some(DetectedLayout::Builtin(BuiltinLayout::AmexCredit)));
    let expected_kind = match detected {
        Some(DetectedLayout::Builtin(b)) => Some(b.source_kind()),
        _ => hints.kind,
    };
    let compatible_digits = |a: &SourceAccount| match (&hints.last_four, &a.last_four) {
        (Some(file_digits), Some(acct_digits)) => file_digits == acct_digits,
        _ => true,
    };
    let compatible_kind = |a: &SourceAccount| expected_kind.is_none_or(|k| a.kind == k);

    // 1. Confident digits match: same last four digits AND same kind (for Amex, only an Amex
    // account auto-matches; non-Amex accounts with those digits ask below).
    if let Some(ref digits) = hints.last_four {
        let by_digits: Vec<SourceAccountId> = accounts
            .iter()
            .filter(|a| {
                a.last_four.as_deref() == Some(digits.as_str())
                    && match expected_kind {
                        Some(_) if is_amex => a.has_builtin_amex(),
                        Some(k) => a.kind == k,
                        None => detected.is_some_and(|d| a.matches_exact(d)),
                    }
            })
            .map(|a| a.id)
            .collect();
        if !by_digits.is_empty() {
            return one_or_ambiguous(by_digits);
        }
    }

    // 2. Rows that overlap ones already handled or in the open draft.
    let can_check_overlap = (!handled.is_empty() || !draft_files.is_empty())
        && (!rows.is_empty()
            || (table_ctx.is_some()
                && matches!(detected, Some(DetectedLayout::Unfamiliar { .. }))));
    if can_check_overlap {
        let mut handled_by_acct: HashMap<SourceAccountId, HashSet<(Date, Money, &str)>> =
            HashMap::new();
        let mut span_by_acct: HashMap<SourceAccountId, (Date, Date)> = HashMap::new();
        let mut extend_span = |acct: SourceAccountId, date: Date| {
            span_by_acct
                .entry(acct)
                .and_modify(|(lo, hi)| {
                    *lo = (*lo).min(date);
                    *hi = (*hi).max(date);
                })
                .or_insert((date, date));
        };
        for h in handled {
            handled_by_acct
                .entry(h.source_account)
                .or_default()
                .insert((h.date, h.amount, h.description.as_str()));
            extend_span(h.source_account, h.date);
        }
        let mut draft_by_acct: HashMap<SourceAccountId, HashSet<(Date, Money, String)>> =
            HashMap::new();
        for f in draft_files {
            let entry = draft_by_acct.entry(f.source_account).or_default();
            for r in &f.rows {
                entry.insert((r.date, r.amount, collapse_whitespace(&r.original_description)));
                extend_span(f.source_account, r.date);
            }
        }

        let overlaps: Vec<(SourceAccountId, usize, bool)> = accounts
            .iter()
            .filter(|a| compatible_digits(a) && compatible_kind(a))
            .filter_map(|a| {
                let &(min_date, max_date) = span_by_acct.get(&a.id)?;
                let h_set = handled_by_acct.get(&a.id);
                let d_set = draft_by_acct.get(&a.id);
                let candidate_rows: Cow<'_, [ParsedRow]> = if !rows.is_empty() {
                    Cow::Borrowed(rows)
                } else if let (
                    Some((tbl, currency_symbol, today)),
                    Some(DetectedLayout::Unfamiliar { signature }),
                ) = (table_ctx, detected)
                    && let Some(mapping) = a
                        .mapping_for(signature)
                        .filter(|m| m.contradicted_date_order(tbl).is_none())
                    && let Ok(parsed) = parse_mapped(file_name, tbl, mapping, currency_symbol, today)
                {
                    Cow::Owned(parsed.rows)
                } else {
                    return None;
                };
                let mut hits = 0usize;
                let mut in_span = 0usize;
                for r in candidate_rows.iter() {
                    if r.date >= min_date && r.date <= max_date {
                        in_span += 1;
                    }
                    let desc = collapse_whitespace(&r.original_description);
                    if h_set.is_some_and(|s| s.contains(&(r.date, r.amount, desc.as_str())))
                        || d_set.is_some_and(|s| s.contains(&(r.date, r.amount, desc)))
                    {
                        hits += 1;
                    }
                }
                let strong = hits > 0 && hits.saturating_mul(2) >= in_span && (!is_amex || a.has_builtin_amex());
                (hits > 0).then_some((a.id, hits, strong))
            })
            .collect();
        if let [(only, _, strong)] = overlaps.as_slice() {
            return if *strong {
                SourceAccountSuggestion::Matched(*only)
            } else {
                SourceAccountSuggestion::NeedsConfirmation(*only)
            };
        }
        if let Some(best_hits) = overlaps.iter().map(|&(_, hits, _)| hits).max() {
            let tied: Vec<SourceAccountId> = overlaps
                .into_iter()
                .filter(|&(_, hits, _)| hits == best_hits)
                .map(|(id, _, _)| id)
                .collect();
            return confirm_or_ambiguous(tied);
        }
    }

    // 3. Same last four digits when kind isn't known or file was heuristically detected as Amex
    // (a saved non-Amex account with those digits is suggested and asked).
    if (expected_kind.is_none() || is_amex)
        && let Some(ref digits) = hints.last_four
    {
        let by_digits: Vec<SourceAccountId> = accounts
            .iter()
            .filter(|a| a.last_four.as_deref() == Some(digits.as_str()))
            .map(|a| a.id)
            .collect();
        if !by_digits.is_empty() {
            return confirm_or_ambiguous(by_digits);
        }
    }

    // 4. Same layout (always asks; for Amex, also includes non-Amex accounts with their own
    // columns for Date,Description,Amount).
    if let Some(det) = detected {
        let matching: Vec<SourceAccountId> = accounts
            .iter()
            .filter(|a| compatible_digits(a) && (compatible_kind(a) || is_amex) && a.matches_detected(det))
            .map(|a| a.id)
            .collect();
        if !matching.is_empty() {
            return confirm_or_ambiguous(matching);
        }
    }

    SourceAccountSuggestion::None
}

fn one_or_ambiguous(mut ids: Vec<SourceAccountId>) -> SourceAccountSuggestion {
    ids.sort_unstable();
    ids.dedup();
    match ids.as_slice() {
        [] => SourceAccountSuggestion::None,
        [only] => SourceAccountSuggestion::Matched(*only),
        _ => SourceAccountSuggestion::Ambiguous(ids),
    }
}

fn confirm_or_ambiguous(mut ids: Vec<SourceAccountId>) -> SourceAccountSuggestion {
    ids.sort_unstable();
    ids.dedup();
    match ids.as_slice() {
        [] => SourceAccountSuggestion::None,
        [only] => SourceAccountSuggestion::NeedsConfirmation(*only),
        _ => SourceAccountSuggestion::Ambiguous(ids),
    }
}

/// One saved merchant rule in a book (one per normalized merchant key, no tags).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MerchantRule {
    /// Normalized merchant key (`payees::key` of the tidied payee).
    pub key: String,
    /// Display spelling shown in the Rules dialog.
    pub payee: String,
    pub category: CategoryId,
}

/// Identity of a transaction row within a source account (without its occurrence counter).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RowIdentity {
    pub source_account: SourceAccountId,
    pub date: Date,
    pub amount: Money,
    /// Original CSV description with whitespace collapsed.
    pub description: String,
}

impl RowIdentity {
    pub fn from_parsed(source_account: SourceAccountId, row: &ParsedRow) -> RowIdentity {
        RowIdentity {
            source_account,
            date: row.date,
            amount: row.amount,
            description: collapse_whitespace(&row.original_description),
        }
    }
}

pub fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What became of a previously handled CSV row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HandledOutcome {
    Bill(BillId),
    ExistingBill(BillId),
    Receipt(ReceiptId),
    ExistingReceipt(ReceiptId),
    ScheduledIncome {
        schedule: IncomeScheduleId,
        nominal: Date,
    },
    Skipped,
}

/// Borrowed identity key for zero-allocation lookups against [`HandledIndex`].
pub(crate) type IdentityRef<'a> = (SourceAccountId, Date, Money, &'a str);

/// One CSV row previously handled in this book (remembered even after its bill is edited/deleted).
///
/// Kept flat and minimal (no payee, category, file name or anything derivable) so tens of
/// thousands of rows stay small in JSON and fast to load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandledRow {
    pub source_account: SourceAccountId,
    pub date: Date,
    pub amount: Money,
    /// Original CSV description with whitespace collapsed.
    pub description: String,
    pub outcome: HandledOutcome,
    pub handled_on: Date,
}

impl HandledRow {
    pub fn new(identity: RowIdentity, outcome: HandledOutcome, handled_on: Date) -> HandledRow {
        HandledRow {
            source_account: identity.source_account,
            date: identity.date,
            amount: identity.amount,
            description: identity.description,
            outcome,
            handled_on,
        }
    }

    pub(crate) fn identity_ref(&self) -> IdentityRef<'_> {
        (self.source_account, self.date, self.amount, self.description.as_str())
    }
}

/// On-demand index over `&[HandledRow]` built once per recompute with zero string clones.
pub(crate) struct HandledIndex<'a> {
    by_slot: HashMap<(SourceAccountId, Date, Money), Vec<&'a HandledRow>>,
}

impl<'a> HandledIndex<'a> {
    pub fn build(handled: &'a [HandledRow]) -> Self {
        let mut by_slot: HashMap<(SourceAccountId, Date, Money), Vec<&'a HandledRow>> =
            HashMap::with_capacity(handled.len());
        for h in handled {
            by_slot.entry((h.source_account, h.date, h.amount)).or_default().push(h);
        }
        for list in by_slot.values_mut() {
            if list.len() > 1 {
                list.sort_by_key(|h| h.handled_on);
            }
        }
        HandledIndex { by_slot }
    }

    pub fn nth(&self, key: &RowIdentity, occurrence: usize) -> Option<&'a HandledRow> {
        let list = self.by_slot.get(&(key.source_account, key.date, key.amount))?;
        list.iter().copied().filter(|h| h.description == key.description).nth(occurrence)
    }
}

/// One unreadable-row error stored with its [`ImportFile`] (no cell contents).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRowError {
    pub line: usize,
    pub field: String,
    pub reason: String,
}

impl From<super::parse::RowError> for FileRowError {
    fn from(e: super::parse::RowError) -> Self {
        FileRowError { line: e.line, field: e.field, reason: e.reason }
    }
}

/// One parsed CSV file included in an import review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportFile {
    pub id: ImportFileId,
    pub name: String,
    pub source_account: SourceAccountId,
    pub rows: Vec<ParsedRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<FileRowError>,
}

impl ImportFile {
    /// Count of distinct CSV lines in this file that had at least one parsing error.
    pub fn error_row_count(&self) -> usize {
        let mut lines = HashSet::with_capacity(self.errors.len());
        for e in &self.errors {
            lines.insert(e.line);
        }
        lines.len()
    }
}
