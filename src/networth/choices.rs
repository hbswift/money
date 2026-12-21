//! The "Net worth choices" dialog: configure an account's starting tier (`Include in` /
//! `Deduct from`), primary asset class, and optional fixed percentage split into a second class.
//!
//! Used both directly from Review accounts / Class detail ("Save") and as a child of Add account
//! or Edit account ("Apply", unmounting the parent while preserving its draft state).

use rune::TextEdit;
use rune_kit::SelectState;

use crate::app::App;
use crate::model::tiers::{
    AssetClass, Breakdown, ClassSplit, Tier, format_bps_plain, parse_share_bps,
};
use crate::model::{AccountCategory, AccountId, AccountKind, Money};

pub use super::choices_view::dialog;

/// Where "Net worth choices" commits when accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoicesTarget {
    /// Direct edit from Review accounts or a Class detail page ("Save").
    Direct(AccountId),
    /// Child of Add account ("Apply" stages onto `AddAccount`).
    AddDraft,
    /// Child of Edit account ("Apply" stages onto `EditAccount`).
    EditDraft(AccountId),
}

/// State of the open "Net worth choices" dialog.
#[derive(Clone, Debug)]
pub struct ChoicesEditor {
    pub target: ChoicesTarget,
    pub account_name: String,
    pub category: AccountCategory,
    pub original: Option<Breakdown>,
    pub starts_at: Tier,
    pub primary_class: AssetClass,
    pub class_menu: SelectState,
    pub split_on: bool,
    pub second_class: Option<AssetClass>,
    pub second_menu: SelectState,
    pub share_edit: TextEdit,
    pub second_error: Option<String>,
    pub share_error: Option<String>,
    /// Recorded or draft balance used for live split / debt impact preview.
    pub preview_balance: Option<Money>,
    /// Shown if a direct edit's underlying recorded balance changed before Save.
    pub stale_notice: Option<String>,
    /// Element key to restore focus to when this dialog closes.
    pub return_focus: Option<String>,
}

impl ChoicesEditor {
    pub fn new(
        target: ChoicesTarget,
        name: &str,
        category: AccountCategory,
        current: Option<Breakdown>,
        preview_balance: Option<Money>,
        return_focus: Option<String>,
    ) -> ChoicesEditor {
        let trimmed = name.trim();
        let account_name = if trimmed.is_empty() { "New account".to_owned() } else { trimmed.to_owned() };
        let starts_at = current.and_then(|b| b.starts_at).unwrap_or_else(|| Tier::default_for(category));
        let def_class = AssetClass::default_for(category).unwrap_or(AssetClass::Other);
        let primary_class = current.and_then(|b| b.asset_class).unwrap_or(def_class);
        let split = if category.kind() == AccountKind::Asset { current.and_then(|b| b.split) } else { None };
        let (split_on, second_class, share_text) = match split {
            Some(sp) => {
                // If a category change left second_class == primary_class, clear second_class
                // so the user picks a distinct class.
                let sc = (sp.second_class != primary_class).then_some(sp.second_class);
                (true, sc, format_bps_plain(sp.share_bps))
            }
            None => (false, None, "50".to_owned()),
        };
        ChoicesEditor {
            target,
            account_name,
            category,
            original: current,
            starts_at,
            primary_class,
            class_menu: SelectState::default(),
            split_on,
            second_class,
            second_menu: SelectState::default(),
            share_edit: TextEdit::new(share_text),
            second_error: None,
            share_error: None,
            preview_balance,
            stale_notice: None,
            return_focus,
        }
    }

    pub fn is_debt(&self) -> bool {
        self.category.kind() == AccountKind::Liability
    }

    pub fn is_child_of_add(&self) -> bool {
        matches!(self.target, ChoicesTarget::AddDraft)
    }

    pub fn is_child_of_edit(&self) -> bool {
        matches!(self.target, ChoicesTarget::EditDraft(_))
    }

    /// Whether the current draft matches category defaults exactly.
    pub fn is_at_defaults(&self) -> bool {
        if self.starts_at != Tier::default_for(self.category) {
            return false;
        }
        if self.is_debt() {
            return true;
        }
        let def_class = AssetClass::default_for(self.category).unwrap_or(AssetClass::Other);
        self.primary_class == def_class && !self.split_on
    }

    /// Resets just this draft to category defaults and clears errors.
    pub fn reset_to_defaults(&mut self) {
        self.starts_at = Tier::default_for(self.category);
        self.primary_class = AssetClass::default_for(self.category).unwrap_or(AssetClass::Other);
        self.split_on = false;
        self.second_class = None;
        self.share_edit = TextEdit::new("50");
        self.second_error = None;
        self.share_error = None;
        self.stale_notice = None;
    }

    /// Validates the form, returning `Ok(canonical_breakdown)` or `Err(first_invalid_key)`.
    pub fn validate(&mut self) -> Result<Option<Breakdown>, &'static str> {
        self.second_error = None;
        self.share_error = None;
        if self.is_debt() {
            let b = Breakdown { starts_at: Some(self.starts_at), asset_class: None, split: None };
            return Ok(b.canonical(self.category));
        }
        let split = if self.split_on {
            let mut first_bad: Option<&'static str> = None;
            let second = match self.second_class {
                Some(sc) if sc != self.primary_class => Some(sc),
                _ => {
                    self.second_error = Some("Choose a second class.".into());
                    first_bad = Some("networth/choices/second-class-trigger");
                    None
                }
            };
            let bps = match parse_share_bps(&self.share_edit.text) {
                Ok(bps) => Some(bps),
                Err(e) => {
                    self.share_error = Some(e.to_string());
                    if first_bad.is_none() {
                        first_bad = Some("networth/choices/share");
                    }
                    None
                }
            };
            if let Some(bad_key) = first_bad {
                return Err(bad_key);
            }
            Some(ClassSplit { second_class: second.unwrap_or(AssetClass::Commodities), share_bps: bps.unwrap_or(5000) })
        } else {
            None
        };
        let b = Breakdown { starts_at: Some(self.starts_at), asset_class: Some(self.primary_class), split };
        Ok(b.canonical(self.category))
    }
}

pub(super) fn editor(s: &mut App) -> &mut ChoicesEditor {
    s.networth.choices.get_or_insert_with(|| {
        ChoicesEditor::new(ChoicesTarget::AddDraft, "", AccountCategory::Cash, None, None, None)
    })
}

/// Summary line for the Add/Edit account dialog ("Cash · Liquid, investable and total" or
/// "Taxable + Commodities · All three").
pub fn summary_line(category: AccountCategory, breakdown: Option<Breakdown>, compact_scope: bool) -> String {
    let tier = breakdown.and_then(|b| b.starts_at).unwrap_or_else(|| Tier::default_for(category));
    let scope = if compact_scope { tier.short_scope() } else { tier.scope_label() };
    if category.kind() == AccountKind::Liability {
        return scope.to_owned();
    }
    let primary = breakdown.and_then(|b| b.asset_class).or_else(|| AssetClass::default_for(category)).unwrap_or(AssetClass::Other);
    let cls = match breakdown.and_then(|b| b.split) {
        Some(sp) if sp.second_class != primary => format!("{} + {}", primary.label(), sp.second_class.label()),
        _ => primary.label().to_owned(),
    };
    format!("{cls} \u{b7} {scope}")
}

pub(super) fn debt_impact(ed: &ChoicesEditor, sym: &str) -> Option<String> {
    let orig_tier = ed.original.and_then(|b| b.starts_at).unwrap_or_else(|| Tier::default_for(ed.category));
    if ed.starts_at == orig_tier {
        return None;
    }
    let kind_noun = match ed.category {
        AccountCategory::CreditCard => "credit card",
        AccountCategory::Mortgage => "mortgage",
        AccountCategory::Loan => "loan",
        _ => "debt",
    };
    let (added, figs) = match (orig_tier, ed.starts_at) {
        (Tier::Total, Tier::Investable) => (true, "investable net worth"),
        (Tier::Total, Tier::Liquid) => (true, "liquid and investable net worth"),
        (Tier::Investable, Tier::Liquid) => (true, "liquid net worth"),
        (Tier::Liquid, Tier::Investable) => (false, "liquid net worth"),
        (Tier::Liquid, Tier::Total) => (false, "liquid and investable net worth"),
        (Tier::Investable, Tier::Total) => (false, "investable net worth"),
        _ => return None,
    };
    let bal = ed.preview_balance.filter(|m| !m.is_zero());
    let sentence = match (bal, added) {
        (Some(m), true) if m.is_negative() => format!("This {kind_noun} will also add {} to {figs}.", m.abs().format(sym)),
        (Some(m), false) if m.is_negative() => format!("This {kind_noun} will no longer add {} to {figs}.", m.abs().format(sym)),
        (Some(m), true) => format!("This {kind_noun} will also reduce {figs} by {}.", m.format(sym)),
        (Some(m), false) => format!("This {kind_noun} will no longer reduce {figs} by {}.", m.format(sym)),
        (None, true) => format!("This {kind_noun} will also reduce {figs}."),
        (None, false) => format!("This {kind_noun} will no longer reduce {figs}."),
    };
    Some(sentence)
}

pub(super) fn asset_impact(ed: &ChoicesEditor) -> Option<String> {
    let had_split = ed.original.and_then(|b| b.split).is_some();
    if had_split && !ed.split_on && ed.is_at_defaults() {
        return Some(format!("Saving will remove the split and use the {} defaults.", ed.category.label()));
    }
    let orig_tier = ed.original.and_then(|b| b.starts_at).unwrap_or_else(|| Tier::default_for(ed.category));
    if ed.starts_at != orig_tier {
        let scope = match ed.starts_at {
            Tier::Liquid => "liquid, investable and total net worth",
            Tier::Investable => "investable and total net worth",
            Tier::Total => "total net worth only",
        };
        let subject = if ed.account_name.to_lowercase().contains("cd") && ed.target == ChoicesTarget::AddDraft {
            "This CD".to_owned()
        } else {
            ed.account_name.clone()
        };
        return Some(format!("{subject} will count toward {scope}."));
    }
    None
}
