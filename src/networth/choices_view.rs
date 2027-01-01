//! View for the "Net worth choices" modal dialog.

use rune::{Cursor, El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};
use rune_kit::{Field, Kit, Select, SelectAppearance, Switch, TextInput};

use super::OverviewTip;
use super::choices::{ChoicesTarget, asset_impact, debt_impact, editor};
use crate::app::App;
use crate::model::Money;
use crate::model::tiers::{AssetClass, ClassSplit, Tier, format_bps, parse_share_bps};
use crate::ui::info::info_tip;
use crate::ui::theme::{self, tabular};
use crate::ui::{FormDialog, MoneyText, buttons};

const ABOUT_INCLUDE_IN: &str = "Choose when you could use this money. A class changes the charts only. These choices leave your Retirement plan alone.";
const ABOUT_DEDUCT_FROM: &str = "Choose which figures this debt reduces. A credit raises those same figures. Total always includes this debt.";

/// Mounts the "Net worth choices" modal while open.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(ed) = &s.networth.choices else { return };
    let sym = s.money_fmt();
    let is_debt = ed.is_debt();
    let default_tier = Tier::default_for(ed.category);

    // Header row: account name + category.
    let acct_row = row()
        .w_full()
        .items_center()
        .pb(8.0)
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
    let radio_head = row().w_full().gap(4.0).items_center().child(text(radio_title).font(k.ty.ui_medium).color(k.c.text_base)).child(info);
    let mut radios = col()
        .key("networth/choices/tiers")
        .w_full()
        .gap(4.0)
        .role("radiogroup")
        .label(radio_title)
        .on_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            if ev.mods != rune::Mods::NONE {
                return false;
            }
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
            .py(4.0)
            .gap(8.0)
            .radius(k.radius.sm)
            .items_center()
            .hover_fill(k.c.hover)
            .cursor(Cursor::Pointer)
            .role("radio")
            .label(label_text)
            .checked(selected)
            .focusable(selected)
            .on_press(move |s: &mut App, tx: &mut Tx| {
                let ed = editor(s);
                ed.starts_at = t;
                ed.stale_notice = None;
                tx.focus(format!("networth/choices/tier-{i}"), false);
            })
            .child(circle.a11y_hidden())
            .child(text(t.scope_label()).font(k.ty.ui).color(k.c.text_base).grow(1.0))
            .children(is_default.then(|| text("Default").font(k.ty.small).color(k.c.text_muted)));
        radios = radios.child(k.focus_ring(item, 2.0, 1.0));
    }
    let tier_block = col().w_full().gap(4.0).child(radio_head).child(radios);

    let mut form = FormDialog::new("networth/choices", "Net worth choices")
        .width(455.0)
        .open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "networth/choices"))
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
            .gap(4.0)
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
            .gap(16.0)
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
                let bal_opt = if sym.is_hidden() { Some(Money::ZERO) } else { ed.preview_balance.filter(|b| b.is_positive()) };
                if let Some(bal) = bal_opt {
                    let (p_amt, s_amt) = sp.split_balance(bal);
                    let preview_row = |cls: AssetClass, pct: u16, amt: Money| {
                        row()
                            .w_full()
                            .items_center()
                            .child(
                                row()
                                    .grow(1.0)
                                    .gap(4.0)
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
                            .gap(4.0)
                            .px(12.0)
                            .py(8.0)
                            .radius(k.radius.md)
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
            .press_on_return(true)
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
        .py(8.0)
        .radius(k.radius.md)
        .fill(theme::tint(k))
        .role("status")
        .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
}
