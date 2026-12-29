//! Staged source-account types and labels inside the CSV file picker.

use rune_kit::SelectState;

use crate::model::csv_import::{
    AccountLayout, BuiltinLayout, ColumnMapping, CsvTable, DetectedLayout, LayoutSignature,
    SourceAccount, SourceAccountId, SourceKind, upsert_account_layout,
};
use crate::ui::TextDraft;

/// Identifier for a staged account inside [`super::files::PickerState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StagedAccountId(pub u64);

/// How the picker arrived at a staged file's source account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountStatus {
    /// Confidently matched or a unique new account (no confirmation needed).
    AutoConfirmed,
    /// Weak match (digits with unknown kind, same layout, shared digitless new account, or a new
    /// account when another account already uses this layout) — requires confirmation.
    NeedsConfirmation,
    /// Explicitly chosen, edited, or confirmed by the person (never overridden by re-suggestion).
    Chosen,
}

/// One source account staged in the picker — either a saved [`SourceAccount`] in use or a new
/// account to create when entering Review. This is the sole home for columns in the picker.
#[derive(Clone, Debug)]
pub struct StagedAccount {
    pub id: StagedAccountId,
    /// `Some(id)` for a saved account in the book; `None` for a new account.
    pub existing: Option<SourceAccountId>,
    pub name: TextDraft,
    pub kind: SourceKind,
    pub last_four: Option<String>,
    /// All remembered built-in and mapped layouts for this account.
    pub layouts: Vec<AccountLayout>,
    /// Unfamiliar signatures associated with a new account before Match columns runs.
    pub unmapped_signatures: Vec<LayoutSignature>,
    /// True once the person edited this new account's name or kind.
    pub user_edited: bool,
    pub kind_menu: SelectState,
}

impl StagedAccount {
    pub fn is_new(&self) -> bool {
        self.existing.is_none()
    }

    pub fn display_label(&self) -> String {
        let name = self.name.edit.text.trim();
        let base = if name.is_empty() { "New account" } else { name };
        match &self.last_four {
            Some(d) if !d.is_empty() => format!("{base} \u{2022}{d}"),
            _ => base.to_owned(),
        }
    }

    pub fn matches_detected(&self, detected: &DetectedLayout) -> bool {
        self.layouts.iter().any(|l| l.matches_detected(detected))
            || matches!(
                detected,
                DetectedLayout::Unfamiliar { signature }
                    if self.unmapped_signatures.contains(signature)
            )
    }

    pub fn mapping_for(&self, signature: &LayoutSignature) -> Option<&ColumnMapping> {
        self.layouts.iter().find_map(|l| l.mapping_for(signature))
    }

    /// Saved mapping for `signature`, unless `table`'s dates unambiguously contradict its order.
    pub fn usable_mapping_for(
        &self,
        signature: &LayoutSignature,
        table: Option<&CsvTable>,
    ) -> Option<&ColumnMapping> {
        let m = self.mapping_for(signature)?;
        if table.is_some_and(|t| m.contradicted_date_order(t).is_some()) {
            return None;
        }
        Some(m)
    }

    pub fn record_layout(&mut self, layout: AccountLayout) {
        if let AccountLayout::Mapped { ref signature, .. } = layout {
            self.unmapped_signatures.retain(|s| s != signature);
        }
        upsert_account_layout(&mut self.layouts, layout);
    }

    pub fn record_detected(&mut self, detected: &DetectedLayout) {
        match detected {
            DetectedLayout::Builtin(b) => self.record_layout(AccountLayout::Builtin(*b)),
            DetectedLayout::Unfamiliar { signature } => {
                if self.mapping_for(signature).is_none()
                    && !self.unmapped_signatures.contains(signature)
                {
                    self.unmapped_signatures.push(signature.clone());
                }
            }
        }
    }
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
