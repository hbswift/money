//! Source-account types and labels staged inside the CSV file picker.

use rune_kit::SelectState;

use crate::model::csv_import::{
    AccountLayout, BuiltinLayout, ColumnMapping, DetectedLayout, LayoutSignature, SourceAccount,
    SourceAccountId, SourceKind,
};
use crate::ui::TextDraft;

/// Identifier for a staged new source account inside [`super::files::PickerState`].
pub type PendingAccountId = u64;

/// The CSV layout known for a staged [`PendingAccount`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingLayout {
    None,
    Builtin(BuiltinLayout),
    Unmapped(LayoutSignature),
    Mapped {
        signature: LayoutSignature,
        mapping: ColumnMapping,
    },
}

impl PendingLayout {
    pub fn from_detected(
        detected: Option<&DetectedLayout>,
        mapping: Option<&ColumnMapping>,
    ) -> PendingLayout {
        match detected {
            Some(DetectedLayout::Builtin(b)) => PendingLayout::Builtin(*b),
            Some(DetectedLayout::Unfamiliar { signature }) => match mapping {
                Some(m) => PendingLayout::Mapped {
                    signature: signature.clone(),
                    mapping: m.clone(),
                },
                None => PendingLayout::Unmapped(signature.clone()),
            },
            None => PendingLayout::None,
        }
    }

    pub fn matches_detected(&self, detected: &DetectedLayout) -> bool {
        match (self, detected) {
            (PendingLayout::Builtin(a), DetectedLayout::Builtin(b)) => a == b,
            (
                PendingLayout::Unmapped(a) | PendingLayout::Mapped { signature: a, .. },
                DetectedLayout::Unfamiliar { signature: b },
            ) => a == b,
            _ => false,
        }
    }

    pub fn mapping_for(&self, signature: &LayoutSignature) -> Option<&ColumnMapping> {
        match self {
            PendingLayout::Mapped { signature: s, mapping } if s == signature => Some(mapping),
            _ => None,
        }
    }

    pub fn to_account_layout(&self) -> Option<AccountLayout> {
        match self {
            PendingLayout::Builtin(b) => Some(AccountLayout::Builtin(*b)),
            PendingLayout::Mapped { signature, mapping } => Some(AccountLayout::Mapped {
                signature: signature.clone(),
                mapping: mapping.clone(),
            }),
            PendingLayout::None | PendingLayout::Unmapped(_) => None,
        }
    }
}

/// How the picker arrived at a staged file's source account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountStatus {
    /// Confidently matched or a unique new account (no confirmation needed).
    AutoConfirmed,
    /// Weak match (same layout, shared digitless pending account, or new account when another
    /// account already uses this layout) — requires confirmation before continuing.
    NeedsConfirmation,
    /// Explicitly chosen or confirmed by the person (never overridden by re-suggestion).
    Chosen,
}

/// A new source account staged inside [`super::files::PickerState`], shared by files with the
/// same kind, layout and last-four digits (or none) until the user enters Review.
#[derive(Clone, Debug)]
pub struct PendingAccount {
    pub id: PendingAccountId,
    pub name: TextDraft,
    pub kind: SourceKind,
    pub last_four: Option<String>,
    pub layout: PendingLayout,
    pub kind_menu: SelectState,
}

impl PendingAccount {
    pub fn display_label(&self) -> String {
        let name = self.name.edit.text.trim();
        let base = if name.is_empty() { "New account" } else { name };
        match &self.last_four {
            Some(d) if !d.is_empty() => format!("{base} \u{2022}{d}"),
            _ => base.to_owned(),
        }
    }
}

/// Which source account a staged file in the picker points to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAccount {
    Existing(SourceAccountId),
    Pending(PendingAccountId),
    Unassigned,
}

pub fn default_account_name(
    file_name: &str,
    detected: Option<&DetectedLayout>,
    kind: SourceKind,
) -> String {
    match detected {
        Some(DetectedLayout::Builtin(BuiltinLayout::ChaseCredit)) => return "Chase card".into(),
        Some(DetectedLayout::Builtin(BuiltinLayout::ChaseChecking)) => {
            return "Chase checking".into();
        }
        Some(DetectedLayout::Builtin(BuiltinLayout::AmexCredit)) => return "Amex card".into(),
        _ => {}
    }
    let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s);
    let words: String =
        stem.chars().map(|c| if c.is_ascii_alphabetic() || c == ' ' { c } else { ' ' }).collect();
    let cleaned = words
        .split_whitespace()
        .filter(|w| {
            !matches!(
                w.to_ascii_lowercase().as_str(),
                "activity" | "statement" | "export" | "transactions" | "csv"
            )
        })
        .take(3)
        .collect::<Vec<_>>()
        .join(" ");
    if !cleaned.is_empty() {
        return cleaned;
    }
    match kind {
        SourceKind::CreditCard => "Credit card".into(),
        SourceKind::Checking => "Checking".into(),
        SourceKind::Savings => "Savings".into(),
    }
}

pub fn source_kind_label(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::CreditCard => "Credit card",
        SourceKind::Checking => "Checking",
        SourceKind::Savings => "Savings",
    }
}

pub fn format_source_account(acct: &SourceAccount) -> String {
    match &acct.last_four {
        Some(digits) if !digits.is_empty() => format!("{} \u{2022}{digits}", acct.name),
        _ => acct.name.clone(),
    }
}
