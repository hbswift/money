//! The edited scenario's assumptions: scenario picker and actions, then every active account
//! with its rate and monthly amount editable in place, and where it ends up.

use rune::{Align, El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, Menu, MenuItem, Select, SelectOption, TextInput};

use super::actions::field_text;
use super::{Field, years_word};
use crate::app::App;
use crate::model::projection::{AccountProjection, Payoff, Projection, format_rate_percent};
use crate::model::places::group_by_place;
use crate::model::{Account, AccountId, AccountKind, Assumption, Money, Scenario};
use crate::ui::theme::tabular;
use crate::ui::{Layout, MoneyText, badges, icons, series_color, theme};

const RATE_W: f32 = 76.0;
const MONTHLY_W: f32 = 104.0;
const END_W: f32 = 89.0;
const GAP: f32 = 16.0;
/// With more room a debt's note ("Paid off in 100+ yrs" is the longest) is on one line; smaller windows keep [`END_W`] and wrap it.
const END_WIDE_W: f32 = 124.0;

fn end_width(layout: Layout) -> f32 {
    if layout.roomy() { END_WIDE_W } else { END_W }
}

/// An account's row: the extra height of a large window goes inside it, around its content,
/// so a debt's second line stays clear of the rule below.
fn row_height(layout: Layout) -> f32 {
    if layout.wide() { layout.size(super::ROW_HEIGHT, 56.0).max(48.0) } else { super::ROW_HEIGHT }
}

pub fn build(s: &App, k: &Kit, layer: &mut Vec<El>, projections: &[Projection], layout: Layout) -> El {
    let Some(scenario) = s.edited_scenario() else { return el() };
    let projection = projections.iter().find(|p| p.scenario == scenario.id);
    let head = row()
        .w_full()
        .gap(8.0).min_h(32.0)
        .items_center()
        .flex_wrap()
        .child(text("Assumptions").font(crate::ui::theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(row().grow(1.0))
        .child(picker(s, k, scenario, layer, ("projections/scenarios", "Scenario to edit"), None))
        .child(menu(s, k, layer));
    let defaults = match scenario.preset {
        Some(p) => format!("Accounts you haven't set use {}'s defaults for their kind.", p.name()),
        None => "Accounts you haven't set grow at 0% with no monthly amount.".to_owned(),
    };
    let editing = text(format!("Editing {} \u{b7} {defaults}", scenario.name))
        .key("projections/editing")
        .font(k.ty.small)
        .color(k.c.text_muted)
        .wrap();
    col().key("projections/assumptions").min_w(0.0)
        .child(head).child(table(s, k, scenario, projection, layout)).child(editing.mt(12.0))
}

/// The shared choice of scenario, each with its own colour; or only the chosen one's dot, in `ink`,
/// where the page draws it in that.
pub(super) fn picker(s: &App, k: &Kit, edited: &Scenario, layer: &mut Vec<El>, (key, label): (&'static str, &str), ink: Option<rune::Color>) -> El {
    let mut options = Vec::new();
    let mut colors = Vec::new();
    for (i, sc) in s.data.scenarios.iter().enumerate() {
        options.push(SelectOption::new(sc.id.to_string(), sc.name.clone()));
        colors.push((sc.id.to_string(), series_color(k, i)));
    }
    let current = edited.id.to_string();
    let dot = |ink| el().size(8.0, 8.0).radius(4.0).fill(ink);
    let chosen = ink.unwrap_or_else(|| colors.iter().find(|(id, _)| *id == current).map_or(k.c.text_muted, |(_, c)| *c));
    if ink.is_some() { colors.clear(); }
    Select::options(key, &options).label(label.to_owned())
        .leading(dot(chosen)).current(Some(&current))
        .open_state(&s.projections.scenario_menu, |s: &mut App| &mut s.projections.scenario_menu)
        .option_leading(move |opt| colors.iter().find(|(id, _)| id == opt.id).map(|(_, c)| dot(*c)))
        .on_toggle_tx(move |s: &mut App, tx: &mut Tx| {
            if let Some(sc) = s.edited_scenario() {
                tx.scroll_center_in_instant(format!("{key}-content"), format!("{key}-option-{}", sc.id));
            }
        })
        .on_choose(|s: &mut App, id: &str, tx: &mut Tx| {
            if let Ok(n) = id.parse() { s.select_scenario(crate::model::ScenarioId(n)); }
            s.land_switch(tx);
        }).build(k, layer).h(32.0).px(12.0).gap(8.0).max_w(202.0).radius(k.radius.md)
        .fill(k.c.bg_button_neutral).border(1.0, k.c.border_base)
}

/// The edited scenario's actions: Rename, Duplicate, Delete (not the last one).
fn menu(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let trigger = IconButton::new(&icons::DOTS)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .label("Scenario actions")
        .help("Rename, duplicate or delete this scenario")
        .on_press(|s: &mut App, _: &mut Tx| s.projections.menu_open = !s.projections.menu_open)
        .build(k);
    let mut m = Menu::new("projections/scenario-menu")
        .trigger(trigger)
        .open(s.projections.menu_open)
        .on_close(|s: &mut App| s.projections.menu_open = false)
        .item(MenuItem::new("Rename…").disabled(crate::ui::edits::locked()).key("projections/rename-scenario").on_select(|s: &mut App| {
            s.projections.menu_open = false;
            s.open_rename_scenario();
        }))
        .item(MenuItem::new("Duplicate").disabled(crate::ui::edits::locked()).key("projections/duplicate-scenario").on_select_tx(|s: &mut App, tx: &mut Tx| {
            s.projections.menu_open = false;
            s.duplicate_edited_scenario();
            s.land_switch(tx);
        }));
    if s.data.scenarios.len() > 1 {
        m = m.separator().item(MenuItem::new("Delete…").disabled(crate::ui::edits::locked()).key("projections/delete-scenario").danger(true).on_select(|s: &mut App| {
            s.projections.menu_open = false;
            s.ask_delete_scenario();
        }));
    }
    m.build(k, layer)
}

fn table(s: &App, k: &Kit, sc: &Scenario, p: Option<&Projection>, layout: Layout) -> El {
    let group = |kind: AccountKind| {
        let accounts: Vec<&Account> = s.data.active_accounts().filter(|a| a.kind() == kind).collect();
        if accounts.is_empty() {
            return None;
        }
        let (title, rate, monthly) = match kind {
            AccountKind::Asset => ("Account", "Growth / yr", "Monthly in"),
            AccountKind::Liability => ("Liabilities", "Interest / yr", "Payment / mo"),
        };
        let start = s.data.latest_snapshot().map_or(s.today, |snap| snap.date);
        let end_year = start.add_months(s.projections.horizon as i32 * 12).year();
        let head = row()
            .w_full().h(32.0).border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .gap(GAP)
            .pb(8.0)
            .items_end()
            .child(heading(k, title).grow(1.0).shrink().min_w(0.0))
            .child(heading(k, rate).w(RATE_W).align(Align::End))
            .child(heading(k, monthly).w(MONTHLY_W).align(Align::End))
            .child(heading(k, &format!("In {end_year}")).w(end_width(layout)).align(Align::End));
        let key = if kind == AccountKind::Asset { "projections/assets" } else { "projections/liabilities" };
        let mut c = col().key(key).w_full().child(head);
        if !s.data.uses_places() {
            return Some(c.children(accounts.into_iter().map(|a| account_row(s, k, sc, a, p, layout))));
        }
        // The same place headings as Net worth, each with where its accounts end up together.
        // Assumptions stay account by account.
        for g in group_by_place(accounts) {
            let end: Money = g.accounts.iter().filter_map(|a| p.and_then(|p| p.account(a.id))).map(|x| x.end).sum();
            let half = if kind == AccountKind::Asset { "assets" } else { "liabilities" };
            c = c.child(
                row()
                    .key(format!("projections/place-{half}-{}", g.key()))
                    .w_full()
                    .gap(GAP)
                    .pt(8.0)
                    .pb(4.0)
                    .items_center()
                    .label(format!("{}, {} in {}", g.title(), whole_words(kind == AccountKind::Liability, end, s.money_fmt()), years_word(s.projections.horizon)))
                    .child(text(g.title().to_owned()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).shrink().min_w(0.0).single_line().truncate())
                    .child({
                        let end = MoneyText::new(end, s.money_fmt()).whole().compact_if_huge().muted();
                        if kind == AccountKind::Liability { end.owed() } else { end }.build(k).w(end_width(layout))
                    }),
            );
            c = c.children(g.accounts.into_iter().map(|a| account_row(s, k, sc, a, p, layout)));
        }
        Some(c)
    };
    let held: Vec<String> =
        s.data.held_accounts().map(|(a, m)| format!("{} ({})", a.name, whole_words(a.is_liability(), m, s.money_fmt()))).collect();
    let note = (!held.is_empty()).then(|| {
        let (what, verb) = if held.len() == 1 { ("An archived account", "is") } else { ("Archived accounts", "are") };
        text(format!(
            "{what} with a balance in your latest snapshot {verb} held at it in every scenario: {}. \
             Record it at zero on Net worth once it's closed.",
            held.join(", ")
        ))
        .font(k.ty.caption())
        .color(k.c.text_muted)
        .wrap()
        .key("projections/held")
    });
    col().w_full().gap(16.0).children(group(AccountKind::Asset)).children(group(AccountKind::Liability)).children(note)
}

fn heading(k: &Kit, words: &str) -> El {
    text(words.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).single_line()
}

fn account_row(s: &App, k: &Kit, sc: &Scenario, a: &Account, p: Option<&Projection>, layout: Layout) -> El {
    let sym = s.money_fmt();
    let assumption = sc.assumption(a);
    let path = p.and_then(|p| p.account(a.id));
    let now = path.map(|x| x.start).unwrap_or_default();
    let status = if sc.is_custom(a.id) {
        let id = a.id;
        let default = sc.default_assumption(a);
        IconButton::new(&icons::RESET_VALUE)
            .variant(IconButtonVariant::GhostMuted).control_size(ControlSize::Small)
            .disabled(crate::ui::edits::locked())
            .help(format!("Reset {} to {} a year and nothing monthly", a.name, format_rate_percent(default.annual_rate_bp)))
            .label(format!("Reset {}", a.name))
            .on_press(move |s: &mut App, _: &mut Tx| s.reset_assumption_to_default(id))
            .build(k).key(format!("projections/reset-{id}"))
    } else {
        text("Default").font(k.ty.small).color(k.c.text_muted).key(format!("projections/default-{}", a.id))
    };
    let name = row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_center()
        .label(format!("{}, {} now", a.name, whole_words(a.is_liability(), now, sym)))
        .child(badges::account(k, a.category, &a.name).glyph(16.0))
        .child(text(a.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate()
            .help_when_truncated(a.name.clone()).grow(1.0).min_w(0.0).shrink())
        .child(status.group_opacity(0.0, 1.0));
    let line = row().w_full().min_h(row_height(layout)).gap(GAP).items_center()
        .child(name)
        .child(input(s, k, a, Field::Rate, &assumption))
        .child(input(s, k, a, Field::Monthly, &assumption))
        .child(outcome(s, k, path, end_width(layout)));
    let errors: Vec<El> = [Field::Rate, Field::Monthly]
        .into_iter()
        .filter_map(|f| s.assumption_cell(a.id, f).and_then(|c| c.error.clone()))
        .map(|e| text(e).font(k.ty.caption()).color(k.c.danger.fg).wrap().w_full().align(Align::End).role("alert"))
        .collect();
    col()
        .key(format!("projections/account-{}", a.id)).hover_group()
        .w_full()
        .pb(if errors.is_empty() { 0.0 } else { 8.0 })
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(line)
        .children(errors)
}

/// The lens from the app to a field's draft, created from the current value on first use.
fn cell_lens(account: AccountId, field: Field, hidden: bool) -> impl for<'a> Fn(&'a mut App) -> &'a mut TextEdit + Clone + 'static {
    let grouped = field == Field::Monthly;
    move |s: &mut App| crate::ui::sync_mask(&mut s.assumption_cell_mut(account, field).edit, hidden, grouped)
}

fn input(s: &App, k: &Kit, a: &Account, field: Field, current: &Assumption) -> El {
    let id = a.id;
    let grouped = field == Field::Monthly;
    let hidden = grouped && s.hide_amounts;
    let draft = s.assumption_cell(id, field);
    let shown;
    let raw_edit = match draft {
        Some(d) => &d.edit,
        None => {
            shown = TextEdit::new(field_text(current, field));
            &shown
        }
    };
    let mut view_edit = None;
    let edit = crate::ui::masked_edit(raw_edit, hidden, grouped, &mut view_edit);
    let (what, width, key) = match (field, a.is_liability()) {
        (Field::Rate, false) => ("yearly growth, percent", RATE_W, "rate"),
        (Field::Rate, true) => ("yearly interest, percent", RATE_W, "rate"),
        (Field::Monthly, false) => ("monthly contribution", MONTHLY_W, "monthly"),
        (Field::Monthly, true) => ("monthly payment", MONTHLY_W, "monthly"),
    };
    let affix = |t: &str| text(t.to_owned()).font(k.ty.ui_compact).color(k.c.text_muted);
    let mut input = TextInput::new(edit).disabled(crate::ui::edits::locked())
        .label(format!("{} {what}", a.name))
        .width(Some(width)).height(32.0).caret_color(theme::blue(k))
        .text_style(tabular(k.ty.ui_compact))
        .invalid(draft.is_some_and(|d| d.error.is_some()));
    let edit_lens = cell_lens(id, field, hidden);
    if grouped {
        input = crate::ui::apply_numeric_mask(
            input,
            &raw_edit.text,
            hidden,
            true,
            edit_lens.clone(),
            move |s: &mut App, _: &mut Tx| s.assumption_typed(id, field),
        );
    }
    input = input
        .on_edit(edit_lens)
        .on_change(move |s: &mut App, _: &mut Tx| s.assumption_typed(id, field))
        .on_submit(move |s: &mut App, _: &mut Tx| {
            s.commit_assumption(id, field);
        })
        .on_blur(move |s: &mut App, _: &mut Tx| {
            s.commit_assumption(id, field);
        })
        .on_key(move |s: &mut App, ev: &KeyEvent, _: &mut Tx| match ev.key {
            Key::Up | Key::Down => {
                s.step_assumption(id, field, ev.key == Key::Up);
                true
            }
            _ => false,
        });
    // Leave just the measured text width to the right of the prefix.
    // An oversized amount keeps its editable, horizontally scrolling text.
    // A monthly amount is measured as it is drawn, its commas included.
    let measure = |v: &str| rune::text::measure(v, &[], tabular(k.ty.ui_compact), None).0.ceil();
    let drawn = if field == Field::Monthly { crate::ui::numeric_drawn(&raw_edit.text, hidden) } else { raw_edit.text.clone() };
    let space = width - measure(&drawn) - 25.0;
    input = match field {
        Field::Rate => input.leading(el().w((space - measure("%") - 8.0).max(0.0))).trailing(affix("%")),
        Field::Monthly => input.leading(crate::ui::symbol_before(k, s.money_fmt(), &raw_edit.text, k.ty.ui_compact).w(space.max(crate::ui::symbol_room(s.money_fmt(), &raw_edit.text, tabular(k.ty.ui_compact))))),
    };
    // Esc puts the value back. A focused text field takes keys before `on_key` (Rune's key
    // routing skips the bubble walk for it), so this catches Escape on the way down with
    // `on_key_preview`, which does reach a focused field. Covered by
    // `bad_input_shows_an_inline_message_and_esc_puts_it_back`.
    let esc = move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
        if ev.key != Key::Escape || s.assumption_cell(id, field).is_none() {
            return false;
        }
        s.revert_assumption(id, field);
        tx.blur();
        true
    };
    let mut look = k.clone();
    look.c.bg_base = theme::tint(k);
    row().on_key_preview(esc).child(input.build(&look).key(format!("projections/{key}-{id}")))
}

/// Where the account ends up at the horizon, and for a debt, when it's paid off.
fn outcome(s: &App, k: &Kit, path: Option<&AccountProjection>, end_w: f32) -> El {
    let mut c = col().w(end_w).items_end();
    let Some(path) = path else { return c };
    // A debt that starts in credit stays there (nothing is owed, nothing is paid): a credit.
    let end = MoneyText::new(path.end, s.money_fmt()).whole().compact_if_huge().style(k.ty.ui_medium);
    c = c.child(if path.liability { end.owed() } else { end }.build(k).w_full().truncate().help(whole_words(path.liability, path.end, s.money_fmt())));
    let horizon_months = s.projections.horizon * 12;
    let note = if s.hide_amounts {
        None
    } else {
        match path.payoff {
            Some(Payoff::InMonths(m)) => {
                let when = s.data.latest_snapshot().map_or(s.today, |snap| snap.date).add_months(m as i32).month_year();
                let color = if m <= horizon_months { crate::ui::gain(k) } else { k.c.text_muted };
                Some((format!("Paid off {when}"), color))
            }
            Some(Payoff::Grows) => Some(("Grows every month".to_owned(), k.c.warning.fg)),
            Some(Payoff::Never) => Some(("Never paid off".to_owned(), k.c.text_muted)),
            Some(Payoff::Beyond) => Some(("Paid off in 100+ yrs".to_owned(), k.c.text_muted)),
            Some(Payoff::Clear) | None => None,
        }
    };
    if let Some((words, color)) = note {
        c = c.child(text(words).key("payoff").font(k.ty.caption()).color(color).wrap().w_full().align(Align::End));
    }
    c
}

/// A balance in whole units for a label or a sentence: a debt in credit is a credit, never a
/// minus.
fn whole_words(liability: bool, amount: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    if liability { crate::ui::owed_words_whole(amount, sym) } else { amount.format_whole(sym) }
}
