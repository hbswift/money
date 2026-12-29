//! Plain serializable types that PR 3 stores in `Data`: source accounts, merchant rules,
//! handled rows, and import files.

use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt;

use serde::Deserialize;
use serde::Serialize;

use super::filename::hints_from_filename;
use super::layout::BuiltinLayout;
use super::layout::SourceKind;
use super::parse::ParsedRow;
use crate::model::BillId;
use crate::model::CategoryId;
use crate::model::Date;
use crate::model::IncomeScheduleId;
use crate::model::Money;
use crate::model::ReceiptId;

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

/// A bank or card source account remembered by the book (separate from Net worth accounts).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceAccount {
    pub id: SourceAccountId,
    pub name: String,
    pub kind: SourceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_four: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<BuiltinLayout>,
}

/// Result of suggesting which existing [`SourceAccount`] a CSV file belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceAccountSuggestion {
    /// Confident match from matching last-four digits or overlapping handled rows.
    Matched(SourceAccountId),
    /// Weak match resting only on layout or kind (no digits, no overlapping rows): the picker
    /// pre-fills this account but asks the person to confirm or choose another.
    NeedsConfirmation(SourceAccountId),
    Ambiguous(Vec<SourceAccountId>),
    None,
}

/// Suggests a [`SourceAccount`] from the file name, previously handled rows, and layout/kind.
///
/// An account whose known `last_four` digits differ from the file name's digits is never
/// suggested. Matches that rest only on layout or kind (without digits or overlapping handled
/// rows) return [`SourceAccountSuggestion::NeedsConfirmation`] so a second card of the same
/// layout isn't silently merged into the first.
pub fn suggest_source_account(
    accounts: &[SourceAccount],
    handled: &[HandledRow],
    file_name: &str,
    layout: Option<BuiltinLayout>,
    rows: &[ParsedRow],
) -> SourceAccountSuggestion {
    if accounts.is_empty() {
        return SourceAccountSuggestion::None;
    }
    let hints = hints_from_filename(file_name);
    let expected_kind = layout.map(BuiltinLayout::source_kind).or(hints.kind);
    let compatible_digits = |a: &SourceAccount| match (&hints.last_four, &a.last_four) {
        (Some(file_digits), Some(acct_digits)) => file_digits == acct_digits,
        _ => true,
    };

    if let Some(ref digits) = hints.last_four {
        let mut by_digits: Vec<SourceAccountId> = accounts
            .iter()
            .filter(|a| a.last_four.as_deref() == Some(digits.as_str()))
            .filter(|a| expected_kind.is_none_or(|k| a.kind == k))
            .map(|a| a.id)
            .collect();
        if by_digits.is_empty() {
            by_digits = accounts
                .iter()
                .filter(|a| a.last_four.as_deref() == Some(digits.as_str()))
                .map(|a| a.id)
                .collect();
        }
        if !by_digits.is_empty() {
            return one_or_ambiguous(by_digits);
        }
    }

    if !rows.is_empty() && !handled.is_empty() {
        let mut keys_by_account: HashMap<SourceAccountId, HashSet<(Date, Money, &str)>> =
            HashMap::new();
        for h in handled {
            keys_by_account
                .entry(h.source_account)
                .or_default()
                .insert((h.date, h.amount, h.description.as_str()));
        }
        let mut overlaps: Vec<(SourceAccountId, usize)> = accounts
            .iter()
            .filter(|a| compatible_digits(a))
            .filter(|a| expected_kind.is_none_or(|k| a.kind == k))
            .filter_map(|a| {
                let set = keys_by_account.get(&a.id)?;
                let hits = rows
                    .iter()
                    .filter(|r| {
                        let desc = collapse_whitespace(&r.original_description);
                        set.contains(&(r.date, r.amount, desc.as_str()))
                    })
                    .count();
                (hits > 0).then_some((a.id, hits))
            })
            .collect();
        overlaps.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        if let Some(&(_, best)) = overlaps.first() {
            let tied: Vec<SourceAccountId> =
                overlaps.into_iter().filter(|&(_, n)| n == best).map(|(id, _)| id).collect();
            return one_or_ambiguous(tied);
        }
    }

    if let Some(bl) = layout {
        let matching: Vec<SourceAccountId> = accounts
            .iter()
            .filter(|a| compatible_digits(a) && a.layout == Some(bl))
            .map(|a| a.id)
            .collect();
        if !matching.is_empty() {
            return confirm_or_ambiguous(matching);
        }
    }

    if let Some(kind) = expected_kind {
        let matching: Vec<SourceAccountId> = accounts
            .iter()
            .filter(|a| {
                compatible_digits(a)
                    && a.kind == kind
                    && (layout.is_none() || a.layout.is_none() || a.layout == layout)
            })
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

pub(crate) fn collapse_whitespace(s: &str) -> String {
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
