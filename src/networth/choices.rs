//! The "Net worth choices" dialog: configure an account's starting tier (`Include in` /
//! `Deduct from`), primary asset class, and optional fixed percentage split into a second class.
//!
//! Used both directly from Review accounts / Class detail ("Save") and as a child of Add account
//! or Edit account ("Apply", unmounting the parent while preserving its draft state).

use rune::{Cursor, El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};
use rune_kit::{Field, Kit, Select, SelectAppearance, SelectState, Switch, TextInput};

use super::OverviewTip;
use crate::app::App;
use crate::model::tiers::{
    AssetClass, Breakdown, ClassSplit, Tier, format_bps, format_bps_plain, parse_share_bps,
};
use crate::model::{AccountCategory, AccountId, AccountKind, Money};
use crate::ui::info::info_tip;
use crate::ui::theme::{self, tabular};
use crate::ui::{FormDialog, MoneyText, buttons};

const ABOUT_INCLUDE_IN: &str = "Choose when you could use this money. A class changes the charts only. These choices leave your Retirement plan alone.";
const ABOUT_DEDUCT_FROM: &str = "Choose which figures this debt reduces. A credit raises those same figures. Total always includes this debt.";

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

fn editor(s: &mut App) -> &mut ChoicesEditor {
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

/// Mounts the "Net worth choices" modal while open.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(ed) = &s.networth.choices else { return };
    let sym = s.symbol();
    let is_debt = ed.is_debt();
    let default_tier = Tier::default_for(ed.category);

    // Header row: account name + category.
    let acct_row = row()
        .w_full()
        .items_center()
        .pb(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text(ed.account_name.clone()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).w(0.0).single_line().truncate())
        .child(text(ed.category.label()).font(k.ty.ui).color(k.c.text_muted).single_line());

    // Radio group: Include in / Deduct from.
    let (radio_title, about_title, about_words) = if is_debt {
        ("Deduct from", "About Deduct from", ABOUT_DEDUCT_FROM)
    } else {
        ("Include in", "About Include in", ABOUT_INCLUDE_IN)
    };
    let info = info_tip(
        k,
        layer,
        "networth/choices/info",
        about_title,
        about_words,
        s.networth.overview_tip == Some(OverviewTip::Choices),
        |s: &mut App, open| s.networth.overview_tip = open.then_some(OverviewTip::Choices),
    );
    let radio_head = row().w_full().gap(6.0).items_center().child(text(radio_title).font(k.ty.ui_medium).color(k.c.text_base)).child(info);
    let mut radios = col()
        .key("networth/choices/tiers")
        .w_full()
        .gap(6.0)
        .role("radiogroup")
        .label(radio_title)
        .on_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            let delta: i32 = match ev.key {
                Key::Down | Key::Right => 1,
                Key::Up | Key::Left => -1,
                _ => return false,
            };
            let Some(ed) = &mut s.networth.choices else { return false };
            let next_idx = (ed.starts_at.index() as i32 + delta).rem_euclid(3) as usize;
            let next_tier = Tier::ALL[next_idx];
            ed.starts_at = next_tier;
            ed.stale_notice = None;
            tx.focus(format!("networth/choices/tier-{next_idx}"), true);
            true
        });
    for (i, t) in Tier::ALL.into_iter().enumerate() {
        let selected = ed.starts_at == t;
        let is_default = t == default_tier;
        let circle = if selected {
            row()
                .size(16.0, 16.0)
                .radius(8.0)
                .fill(k.c.bg_accent)
                .center()
                .child(el().size(6.0, 6.0).radius(3.0).fill(k.c.white))
        } else {
            el().size(16.0, 16.0).radius(8.0).border(1.5, k.c.border_strong)
        };
        let label_text = if is_default { format!("{}, Default", t.scope_label()) } else { t.scope_label().to_owned() };
        let item = row()
            .key(format!("networth/choices/tier-{i}"))
            .w_full()
            .min_h(28.0)
            .px(4.0)
            .py(3.0)
            .gap(10.0)
            .radius(6.0)
            .items_center()
            .hover_fill(k.c.hover)
            .cursor(Cursor::Pointer)
            .role("radio")
            .label(label_text)
            .checked(selected)
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut App, _: &mut Tx| {
                let ed = editor(s);
                ed.starts_at = t;
                ed.stale_notice = None;
            })
            .child(circle.a11y_hidden())
            .child(text(t.scope_label()).font(k.ty.ui).color(k.c.text_base).grow(1.0))
            .children(is_default.then(|| text("Default").font(k.ty.small).color(k.c.text_muted)));
        radios = radios.child(k.focus_ring(item, 2.0, 1.0));
    }
    let tier_block = col().w_full().gap(6.0).child(radio_head).child(radios);

    let mut form = FormDialog::new("networth/choices", "Net worth choices")
        .width(455.0)
        .open(true)
        .field(acct_row)
        .field(tier_block);

    if is_debt {
        if let Some(msg) = debt_impact(ed, sym) {
            form = form.field(impact_box(k, "networth/choices/impact", msg));
        }
    } else {
        // Asset class + Split by class switch.
        let class_labels: Vec<&str> = AssetClass::ALL.iter().map(|c| c.label()).collect();
        let primary_select = Select::new("networth/choices/primary-class", &class_labels)
            .appearance(SelectAppearance::Field)
            .fill()
            .label("Asset class")
            .current(Some(ed.primary_class.label()))
            .open_state(&ed.class_menu, |s: &mut App| &mut editor(s).class_menu)
            .on_choose(|s: &mut App, label: &str, _: &mut Tx| {
                if let Some(c) = AssetClass::from_label(label) {
                    let ed = editor(s);
                    ed.primary_class = c;
                    if ed.second_class == Some(c) {
                        ed.second_class = None;
                    }
                    ed.second_error = None;
                }
            })
            .build(k, layer)
            .key("networth/choices/primary-class-trigger");
        let primary_field = Field::new().label("Asset class").control(primary_select).build(k);

        let split_switch = Switch::new(ed.split_on)
            .label("Split by class")
            .hide_label()
            .on_toggle(|s: &mut App| {
                let ed = editor(s);
                ed.split_on = !ed.split_on;
                ed.second_error = None;
                ed.share_error = None;
                if ed.split_on && ed.share_edit.text.trim().is_empty() {
                    ed.share_edit = TextEdit::new("50");
                }
            })
            .build(k)
            .key("networth/choices/split-switch");
        let split_col = col()
            .gap(6.0)
            .child(text("Split by class").font(k.ty.ui_medium).color(k.c.text_base))
            .child(
                row()
                    .h(32.0)
                    .gap(8.0)
                    .items_center()
                    .child(split_switch)
                    .child(text(if ed.split_on { "On" } else { "Off" }).font(k.ty.ui).color(k.c.text_muted)),
            );
        let top_class_row = row()
            .w_full()
            .gap(18.0)
            .pt(12.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
            .items_start()
            .child(primary_field.grow(1.0).w(0.0))
            .child(split_col);
        form = form.field(top_class_row);

        if ed.split_on {
            let second_labels: Vec<&str> = AssetClass::ALL
                .iter()
                .filter(|&&c| c != ed.primary_class)
                .map(|c| c.label())
                .collect();
            let second_select = Select::new("networth/choices/second-class", &second_labels)
                .appearance(SelectAppearance::Field)
                .fill()
                .label("Second class")
                .placeholder("Choose a class")
                .current(ed.second_class.map(AssetClass::label))
                .open_state(&ed.second_menu, |s: &mut App| &mut editor(s).second_menu)
                .on_choose(|s: &mut App, label: &str, _: &mut Tx| {
                    if let Some(c) = AssetClass::from_label(label) {
                        let ed = editor(s);
                        ed.second_class = Some(c);
                        ed.second_error = None;
                    }
                })
                .build(k, layer)
                .key("networth/choices/second-class-trigger");
            let mut second_field = Field::new().label("Second class").control(second_select);
            if let Some(e) = &ed.second_error {
                second_field = second_field.error(e.clone());
            }

            let share_input = TextInput::new(&ed.share_edit)
                .label("Fixed share")
                .width(None)
                .invalid(ed.share_error.is_some())
                .trailing(text("%").font(k.ty.ui).color(k.c.text_muted))
                .on_edit(|s: &mut App| &mut editor(s).share_edit)
                .on_change(|s: &mut App, _| editor(s).share_error = None)
                .build(k)
                .key("networth/choices/share");
            let mut share_field = Field::new().label("Fixed share").control(share_input);
            if let Some(e) = &ed.share_error {
                share_field = share_field.error(e.clone());
            }

            let split_inputs = row()
                .w_full()
                .gap(16.0)
                .items_start()
                .child(second_field.build(k).grow(1.0).w(0.0))
                .child(share_field.build(k).w(122.0));
            let mut split_block = col().w_full().gap(8.0).child(split_inputs);

            // Live split preview when valid.
            if ed.second_error.is_none()
                && ed.share_error.is_none()
                && let Some(sc) = ed.second_class.filter(|&c| c != ed.primary_class)
                && let Ok(bps) = parse_share_bps(&ed.share_edit.text)
            {
                let sp = ClassSplit { second_class: sc, share_bps: bps };
                if let Some(bal) = ed.preview_balance.filter(|b| b.is_positive()) {
                    let (p_amt, s_amt) = sp.split_balance(bal);
                    let preview_row = |cls: AssetClass, pct: u16, amt: Money| {
                        row()
                            .w_full()
                            .items_center()
                            .child(
                                row()
                                    .grow(1.0)
                                    .gap(6.0)
                                    .items_center()
                                    .child(text(cls.label()).font(k.ty.ui_medium).color(k.c.text_base))
                                    .child(text(format!("\u{b7}  {}", format_bps(pct))).font(tabular(k.ty.ui)).color(k.c.text_muted)),
                            )
                            .child(MoneyText::new(amt, sym).compact_if_huge().build(k).help(amt.format(sym)))
                    };
                    split_block = split_block.child(
                        col()
                            .key("networth/choices/split-preview")
                            .w_full()
                            .gap(6.0)
                            .px(12.0)
                            .py(10.0)
                            .radius(10.0)
                            .fill(theme::tint(k))
                            .child(preview_row(ed.primary_class, sp.primary_bps(), p_amt))
                            .child(preview_row(sc, sp.share_bps, s_amt)),
                    );
                } else {
                    split_block = split_block.child(impact_box(k, "networth/choices/split-dormant", "The split will apply to the next positive balance.".into()));
                }
            }
            split_block = split_block.child(
                text("The split stays fixed until you change it. Both parts count in the same figures.")
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .wrap(),
            );
            form = form.field(split_block);
        } else {
            form = form.field(text("Changing the class only changes the charts.").font(k.ty.small).color(k.c.text_muted).wrap());
            if let Some(msg) = asset_impact(ed) {
                form = form.field(impact_box(k, "networth/choices/impact", msg));
            }
        }
    }

    if let Some(stale) = &ed.stale_notice {
        form = form.field(text(stale.clone()).font(k.ty.small).color(k.c.warning.fg).wrap().role("status").key("networth/choices/stale"));
    }

    if !ed.is_at_defaults() {
        let reset = buttons::section_action("Use category defaults")
            .on_press(|s: &mut App, _: &mut Tx| editor(s).reset_to_defaults())
            .build(k)
            .key("networth/choices/reset");
        form = form.footer_leading(reset);
    }

    let verb = match ed.target {
        ChoicesTarget::Direct(_) => "Save",
        ChoicesTarget::AddDraft | ChoicesTarget::EditDraft(_) => "Apply",
    };
    form.submit(verb, |s: &mut App, tx: &mut Tx| { s.submit_choices(tx); })
        .on_cancel(|s: &mut App, tx: &mut Tx| s.cancel_choices(tx))
        .build(k, layer);
}

fn impact_box(k: &Kit, key: &str, msg: String) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .px(12.0)
        .py(10.0)
        .radius(10.0)
        .fill(theme::tint(k))
        .role("status")
        .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
}

fn debt_impact(ed: &ChoicesEditor, sym: &str) -> Option<String> {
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

fn asset_impact(ed: &ChoicesEditor) -> Option<String> {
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
