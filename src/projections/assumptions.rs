//! The edited scenario's assumptions: scenario chips and actions, then every active account
//! with its rate and monthly amount editable in place, and where it ends up.

use rune::{Align, El, Key, KeyEvent, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, ControlSize, Kit, TextInput};

use super::actions::field_text;
use super::{Field, years_word};
use crate::app::App;
use crate::model::projection::{AccountProjection, Payoff, Projection, format_rate_percent};
use crate::model::{Account, AccountId, AccountKind, Assumption, Scenario};
use crate::ui::theme::tabular;
use crate::ui::{MoneyText, icons, section, series_color};

const RATE_W: f32 = 80.0;
const MONTHLY_W: f32 = 108.0;
const END_W: f32 = 104.0;
const STATUS_W: f32 = 60.0;
const GAP: f32 = 10.0;

pub fn build(s: &App, k: &Kit, projections: &[Projection]) -> El {
    let Some(scenario) = s.edited_scenario() else { return el() };
    let projection = projections.iter().find(|p| p.scenario == scenario.id);
    let add = Button::new("New scenario")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .leading_with(|c| icon(&icons::PLUS, 12.0).color(c))
        .on_press(|s: &mut App, _: &mut Tx| s.open_new_scenario())
        .build(k)
        .key("projections/new-scenario");
    let body = col()
        .w_full()
        .gap(14.0)
        .child(chips(s, k, scenario))
        .child(editing(s, k, scenario))
        .child(table(s, k, scenario, projection));
    section(k, "projections/assumptions", "Assumptions", Some(add), body)
}

/// One chip per scenario, dotted in its line's colour; the edited one pressed.
fn chips(s: &App, k: &Kit, edited: &Scenario) -> El {
    let chips = s.data.scenarios.iter().enumerate().map(|(i, sc)| {
        let selected = sc.id == edited.id;
        let id = sc.id;
        let dot = el().size(8.0, 8.0).radius(4.0).fill(series_color(k, i));
        Button::new(sc.name.clone())
            .variant(if selected { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .control_size(ControlSize::Small)
            .pressed(selected)
            .leading(dot)
            .on_press(move |s: &mut App, _: &mut Tx| s.select_scenario(id))
            .build(k)
            .key(format!("projections/scenario-{id}"))
    });
    row().key("projections/scenarios").w_full().gap(6.0).flex_wrap().label("Scenarios").children(chips)
}

/// "Editing Expected", where its defaults come from, and rename / duplicate / delete.
fn editing(s: &App, k: &Kit, sc: &Scenario) -> El {
    let defaults = match sc.preset {
        Some(p) => format!("Accounts you haven't set use {}'s defaults for their kind.", p.name()),
        None => "Accounts you haven't set grow at 0% with no monthly amount.".to_owned(),
    };
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(200.0)
        .gap(2.0)
        .child(text(format!("Editing {}", sc.name)).font(k.ty.ui_medium).color(k.c.text_base).truncate())
        .child(text(defaults).font(k.ty.caption()).color(k.c.text_muted).wrap());
    let only = s.data.scenarios.len() <= 1;
    let action = |label: &str, key: &str, f: fn(&mut App)| {
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut App, _: &mut Tx| f(s))
            .build(k)
            .key(key.to_owned())
    };
    let delete = Button::new("Delete")
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .disabled(only)
        .help(if only { "Keep at least one scenario" } else { "Delete this scenario" })
        .on_press(|s: &mut App, _: &mut Tx| s.ask_delete_scenario())
        .build(k)
        .key("projections/delete-scenario");
    row()
        .key("projections/editing")
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(words)
        .child(
            row()
                .gap(2.0)
                .child(action("Rename", "projections/rename-scenario", App::open_rename_scenario))
                .child(action("Duplicate", "projections/duplicate-scenario", |s| {
                    s.duplicate_edited_scenario();
                }))
                .child(delete),
        )
}

fn table(s: &App, k: &Kit, sc: &Scenario, p: Option<&Projection>) -> El {
    let group = |kind: AccountKind| {
        let accounts: Vec<&Account> = s.data.active_accounts().filter(|a| a.kind() == kind).collect();
        if accounts.is_empty() {
            return None;
        }
        let (title, rate, monthly) = match kind {
            AccountKind::Asset => ("ASSETS", "Growth / yr", "Contribution"),
            AccountKind::Liability => ("LIABILITIES", "Interest / yr", "Payment"),
        };
        let head = row()
            .w_full()
            .gap(GAP)
            .pb(2.0)
            .items_end()
            .child(heading(k, title).grow(1.0).shrink().min_w(0.0))
            .child(heading(k, rate).w(RATE_W))
            .child(heading(k, monthly).w(MONTHLY_W))
            .child(heading(k, &format!("In {}", years_word(s.projections.horizon))).w(END_W).align(Align::End))
            .child(el().w(STATUS_W));
        let key = if kind == AccountKind::Asset { "projections/assets" } else { "projections/liabilities" };
        Some(col().key(key).w_full().child(head).children(accounts.into_iter().map(|a| account_row(s, k, sc, a, p))))
    };
    col().w_full().gap(18.0).children(group(AccountKind::Asset)).children(group(AccountKind::Liability))
}

fn heading(k: &Kit, words: &str) -> El {
    text(words.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).single_line()
}

fn account_row(s: &App, k: &Kit, sc: &Scenario, a: &Account, p: Option<&Projection>) -> El {
    let sym = s.symbol();
    let assumption = sc.assumption(a);
    let path = p.and_then(|p| p.account(a.id));
    let now = path.map(|x| x.start).unwrap_or_default();
    let name = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(text(a.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).truncate())
        .child(
            row()
                .gap(4.0)
                .child(MoneyText::new(now, sym).whole().muted().style(k.ty.caption()).align_start().build(k))
                .child(text("now").font(k.ty.caption()).color(k.c.text_faint)),
        );
    let status = if sc.is_custom(a.id) {
        let id = a.id;
        let default = sc.default_assumption(a);
        Button::new("Reset")
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .help(format!("Back to the default: {} a year, nothing monthly", format_rate_percent(default.annual_rate_bp)))
            .on_press(move |s: &mut App, _: &mut Tx| s.reset_assumption_to_default(id))
            .build(k)
            .key(format!("projections/reset-{id}"))
    } else {
        Badge::new("Default").variant(BadgeVariant::Subtle).build(k).key(format!("projections/default-{}", a.id))
    };
    let line = row()
        .w_full()
        .min_h(48.0)
        .gap(GAP)
        .items_center()
        .child(name)
        .child(input(s, k, a, Field::Rate, &assumption))
        .child(input(s, k, a, Field::Monthly, &assumption))
        .child(outcome(s, k, path))
        .child(row().w(STATUS_W).justify_end().child(status));
    let errors: Vec<El> = [Field::Rate, Field::Monthly]
        .into_iter()
        .filter_map(|f| s.assumption_cell(a.id, f).and_then(|c| c.error.clone()))
        .map(|e| text(e).font(k.ty.caption()).color(k.c.danger.fg).wrap().w_full().align(Align::End).role("alert"))
        .collect();
    col()
        .key(format!("projections/account-{}", a.id))
        .w_full()
        .pb(if errors.is_empty() { 0.0 } else { 8.0 })
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(line)
        .children(errors)
}

/// The lens from the app to a field's draft, created from the current value on first use.
fn cell_lens(account: AccountId, field: Field) -> impl for<'a> Fn(&'a mut App) -> &'a mut TextEdit + Clone + 'static {
    move |s: &mut App| &mut s.assumption_cell_mut(account, field).edit
}

fn input(s: &App, k: &Kit, a: &Account, field: Field, current: &Assumption) -> El {
    let id = a.id;
    let draft = s.assumption_cell(id, field);
    let shown;
    let edit = match draft {
        Some(d) => &d.edit,
        None => {
            shown = TextEdit::new(field_text(current, field));
            &shown
        }
    };
    let (what, width, key) = match (field, a.is_liability()) {
        (Field::Rate, false) => ("yearly growth, percent", RATE_W, "rate"),
        (Field::Rate, true) => ("yearly interest, percent", RATE_W, "rate"),
        (Field::Monthly, false) => ("monthly contribution", MONTHLY_W, "monthly"),
        (Field::Monthly, true) => ("monthly payment", MONTHLY_W, "monthly"),
    };
    let affix = |t: &str| text(t.to_owned()).font(k.ty.ui_compact).color(k.c.text_muted);
    let mut input = TextInput::new(edit)
        .label(format!("{} {what}", a.name))
        .width(Some(width))
        .text_style(tabular(k.ty.ui_compact))
        .invalid(draft.is_some_and(|d| d.error.is_some()))
        .on_edit(cell_lens(id, field))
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
    input = match field {
        Field::Rate => input.trailing(affix("%").pr(8.0)),
        Field::Monthly => input.leading(affix(s.symbol()).pl(8.0)),
    };
    // Esc puts the value back. It's caught on the way down (`on_key_preview`) as well as being
    // offered to the field; in headless tests neither sees Escape (something earlier in Rune's
    // routing takes it), so this path is only exercised through `revert_assumption` directly.
    let esc = move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
        if ev.key != Key::Escape || s.assumption_cell(id, field).is_none() {
            return false;
        }
        s.revert_assumption(id, field);
        tx.blur();
        true
    };
    row().on_key_preview(esc).child(input.build(k).key(format!("projections/{key}-{id}")))
}

/// Where the account ends up at the horizon, and for a debt, when it's paid off.
fn outcome(s: &App, k: &Kit, path: Option<&AccountProjection>) -> El {
    let mut c = col().w(END_W).items_end();
    let Some(path) = path else { return c };
    c = c.child(MoneyText::new(path.end, s.symbol()).whole().build(k).w_full());
    let horizon_months = s.projections.horizon * 12;
    let note = match path.payoff {
        Some(Payoff::InMonths(m)) => {
            let when = s.today.add_months(m as i32).month_year();
            let color = if m <= horizon_months { crate::ui::gain(k) } else { k.c.text_muted };
            Some((format!("Paid off {when}"), color))
        }
        Some(Payoff::Grows) => Some(("Grows every month".to_owned(), k.c.warning.fg)),
        Some(Payoff::Never) => Some(("Never paid off".to_owned(), k.c.text_muted)),
        Some(Payoff::Beyond) => Some(("Paid off in 100+ yrs".to_owned(), k.c.text_muted)),
        Some(Payoff::Clear) | None => None,
    };
    if let Some((words, color)) = note {
        c = c.child(text(words).font(k.ty.caption()).color(color).single_line());
    }
    c
}
