//! Goals (B6, windows 41–45): Projections' third view. Above, when net worth first reaches an
//! amount under each scenario (in B5's units); below, named account goals against fixed
//! targets (`model::goals`), each opening its own page (`goal_page.rs`). The form and the
//! delete confirmation are `goal_form.rs`.
//!
//! Keys: `projections/goals/target`, `projections/goals/quick-{scenario}`,
//! `projections/goals/goal-{id}`, `projections/goals/add`.

use rune::{Align, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::goal_form::GoalForm;
use crate::app::App;
use crate::model::goals::{First, Goal, Status};
use crate::model::projection::Projection;
use crate::model::{Date, GoalId, Money};
use crate::ui::{AmountDraft, AmountField, EmptyState, MoneyText, icons, series_color, theme};

/// Goals' view state.
#[derive(Default)]
pub struct State {
    /// The net-worth question's amount while typed (`None`: not touched yet).
    pub target: Option<AmountDraft>,
    pub form: Option<GoalForm>,
    /// The goal whose page is open.
    pub open: Option<GoalId>,
    pub deleting: Option<GoalId>,
}

/// A draft holding `m`, without cents when it is a whole amount (`1,500,000`).
pub fn draft(m: Option<Money>) -> AmountDraft {
    match m {
        Some(m) if m.cents() % 100 == 0 => AmountDraft::with_text(m.format_whole(crate::model::MoneyFmt::visible("")).replace(',', "")),
        _ => AmountDraft::grouped(m),
    }
}

/// The question's amount: the one typed, the milestone chip's, or a million.
pub fn quick_target(s: &App) -> Option<Money> {
    match &s.projections.goals.target {
        Some(d) => d.parse(s.currency_symbol(), false).ok().filter(|m| m.is_positive()),
        None => Some(s.projections.quick_target.unwrap_or(Money::from_units(1_000_000))),
    }
}

/// `Aug 2027`, `Reached`, `Not within 10 years`, `Not by Mar 2047`, or `••••••` while hidden.
pub fn first_words(start: Date, first: First, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    match first {
        First::Now => "Reached".into(),
        First::At(t) => start.add_months(t as i32).month_year(),
        First::Never(m) if m % 12 == 0 => format!("Not within {}", super::years_word(m / 12)),
        First::Never(m) => format!("Not by {}", start.add_months(m as i32).month_year()),
    }
}

/// How a figure reads: plain, good or short.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Good,
    Bad,
}

pub fn ink(k: &Kit, tone: Tone) -> rune::Color {
    match tone {
        Tone::Plain => k.c.text_muted,
        Tone::Good => crate::ui::gain(k),
        Tone::Bad => crate::ui::loss(k),
    }
}

/// A goal row's assessment under one scenario: `$2,668 short in Mar`, `Ahead of Dec 2027`.
pub fn assessment(s: &App, g: &Goal, st: &Status, scenario: usize) -> (String, Tone) {
    let sym = s.money_fmt();
    if sym.is_hidden() {
        return (crate::model::MASK.to_owned(), Tone::Plain);
    }
    let start = st.as_of.first_of_month();
    let Some(track) = st.tracks.get(scenario) else { return (String::new(), Tone::Plain) };
    if st.reached(g.target) {
        let over = st.balance - g.target;
        return if over.is_zero() { ("At target".into(), Tone::Good) } else { (format!("{} above target", gap_amount(over, sym)), Tone::Good) };
    }
    match (st.due_months, g.due()) {
        (Some(d), Some(_)) if d < 0 => ("Target month passed".into(), Tone::Bad),
        // No balance is projected that far: say so, never today's balance in its place.
        _ if st.beyond() => ("Target past 40 years".into(), Tone::Plain),
        (Some(d), Some(due)) => {
            let at = track.at_due.unwrap_or(st.balance);
            let gap = g.target - at;
            if gap.is_positive() {
                (format!("{} short in {}", gap_amount(gap, sym), due.month_short()), Tone::Bad)
            } else if matches!(track.first, First::At(t) if (t as i32) < d) {
                (format!("Ahead of {}", due.month_year()), Tone::Good)
            } else {
                (format!("On target in {}", start.add_months(d).month_year()), Tone::Good)
            }
        }
        _ => (format!("{} to go", gap_amount(g.target - st.balance, sym)), Tone::Plain),
    }
}

/// A gap in whole units (`$2,668`), or to the cent when it is under half a unit (`$0.30`):
/// a gap that is there never reads `$0 short` or `$0 above target`.
pub fn gap_amount(gap: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    let gap = gap.abs();
    if gap.cents() < 50 { gap.format(sym) } else { gap.format_whole(sym) }
}

/// `High-Yield Savings`, `401(k) and Roth IRA`, `A, B and C`.
pub fn account_names(s: &App, g: &Goal) -> String {
    let names: Vec<String> = g.accounts.iter().map(|id| s.data.account(*id).map_or_else(|| "A deleted account".to_owned(), |a| if a.archived { format!("{} (Archived)", a.name) } else { a.name.clone() })).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// B1's meter: a 6 pt track in the book's ink, clamped to 0–100%.
pub fn meter(s: &App, k: &Kit, tenths: i64, width: Option<f32>, height: f32) -> El {
    let track = el().h(height).radius(height / 2.0).fill(k.c.border_weak).clip_rounded(height / 2.0);
    let track = if s.hide_amounts {
        track.a11y_hidden()
    } else {
        let share = (tenths as f32 / 1000.0).clamp(0.0, 1.0);
        let ink = theme::book_ink(k, s.book_color());
        track.child(el().h(height).radius(height / 2.0).fill(ink).w_frac(share))
    };
    match width { Some(w) => track.w(w), None => track.w_full() }
}

/// `87.6%`, or `••••••` while privacy mode is on.
pub fn percent_words(tenths: i64, sym: crate::model::MoneyFmt<'_>) -> String {
    sym.mask_text(crate::model::income::rate_words(tenths))
}

/// The net-worth question: amount, one row per scenario, and the Today's money switch.
fn question(s: &App, k: &Kit, layer: &mut Vec<El>, projections: &[Projection], start: Date, compact: bool) -> El {
    let sym = s.money_fmt();
    let typed = s.projections.goals.target.clone().unwrap_or_else(|| draft(quick_target(s)));
    let target = quick_target(s);
    // A what-if, never saved: usable in a book that can't be changed.
    let field = {
        let _looking = crate::ui::edits::looking();
        AmountField::new(&typed, sym).bare().label("Net worth target").key("projections/goals/target").select_all_on_focus()
            .build(k, |s: &mut App| {
                let fresh = draft(quick_target(s));
                s.projections.goals.target.get_or_insert(fresh)
            })
    };
    let field = col().w(148.0).child(field).children(typed.error.clone().or_else(|| (s.projections.goals.target.is_some() && target.is_none() && typed.parse(s.currency_symbol(), false).is_ok()).then(|| "Enter a positive amount.".to_owned()))
        .map(|e| text(e).font(k.ty.small).color(k.c.danger.fg).role("alert").wrap()));
    let title = text("Net worth target").font(theme::TOOLBAR_TITLE).color(k.c.text_base).role("heading");
    let head = row().w_full().gap(12.0).items_center().flex_wrap().child(title).child(field);
    let years = s.projections.horizon;
    let end = start.add_months(years as i32 * 12);
    let h = |t: String, end: bool| { let x = text(t).font(k.ty.small).color(k.c.text_muted).w(0.0).single_line(); if end { x.align(Align::End) } else { x } };
    let mut table = col().key("projections/goals/question").w_full().label("Net worth target")
        .child(row().w_full().h(32.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(h("Scenario".into(), false).grow(1.1))
            .child(h("First reaches target".into(), true).grow(1.05))
            .child(h(format!("In {}", end.month_year()), true).grow(1.0))
            .child(h("Over or short".into(), true).grow(1.0)));
    for (i, (sc, p)) in s.data.scenarios.iter().zip(projections).enumerate() {
        let last = p.end().net_worth;
        let (first, gap) = match target {
            Some(t) => {
                let first = match p.points.iter().position(|x| x.net_worth >= t) { Some(0) => First::Now, Some(m) => First::At(m as u32), None => First::Never(years * 12) };
                let gap = last - t;
                let (w, tone) = if sym.is_hidden() { (crate::model::MASK.to_owned(), Tone::Plain) } else if gap.is_zero() { ("At target".to_owned(), Tone::Good) } else if gap.is_positive() { (format!("{} over", gap_amount(gap, sym)), Tone::Good) } else { (format!("{} short", gap_amount(gap, sym)), Tone::Bad) };
                (Some(first), Some((w, tone, gap)))
            }
            None => (None, None),
        };
        let first_text = first.map_or("\u{2014}".to_owned(), |f| first_words(start, f, sym));
        let strong = !sym.is_hidden() && matches!(first, Some(First::At(_) | First::Now));
        let gap_el = match &gap {
            Some((w, tone, m)) => text(w.clone()).font(theme::tabular(k.ty.ui)).color(ink(k, *tone)).help(m.format(sym)),
            None => text("\u{2014}").font(k.ty.ui).color(k.c.text_muted),
        };
        let row = row().key(format!("projections/goals/quick-{}", sc.id)).w_full().h(44.0).gap(12.0).items_center()
            .label(format!("{}, {first_text}, {} in {}", sc.name, last.format_whole(sym), end.month_year()))
            .child(row().grow(1.1).w(0.0).gap(8.0).items_center().child(el().size(8.0, 8.0).radius(4.0).fill(series_color(k, i)))
                .child(text(sc.name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate()))
            .child(text(first_text).font(if strong { theme::tabular(k.ty.ui_medium) } else { k.ty.ui }).color(if strong { k.c.text_base } else { k.c.text_muted }).align(Align::End).grow(1.05).w(0.0).single_line())
            .child(MoneyText::new(last, sym).whole().compact_if_huge().style(theme::tabular(k.ty.ui)).build(k).grow(1.0).w(0.0).help(last.format(sym)))
            .child(gap_el.align(Align::End).grow(1.0).w(0.0).single_line());
        table = table.child(row.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak));
    }
    let note = format!("First month at or above the target, starting {}.", start.month_year());
    let switch = super::inflation::control(s, k, layer, "projections/goals/todays-money");
    let foot = if compact {
        col().w_full().gap(4.0).child(switch).child(text(note).font(k.ty.small).color(k.c.text_muted).wrap())
    } else {
        row().w_full().gap(16.0).items_center().child(switch).child(text(note).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0).align(Align::End))
    };
    col().w_full().gap(12.0).child(head).child(table).child(foot)
}

/// The compact table folds the balance and target into Progress. Headings and rows
/// must still reserve the same space for each column and the trailing chevron.
fn goal_line(goal: El, progress: El, amounts: Option<(El, El)>, date: El, end: El) -> El {
    let (gap, name_share, progress_share) = if amounts.is_some() { (16.0, 1.38, 1.08) } else { (12.0, 1.15, 1.18) };
    let mut line = row().w_full().gap(gap).items_center()
        .child(goal.grow(name_share).w(0.0).min_w(0.0))
        .child(progress.grow(progress_share).w(0.0));
    if let Some((balance, target)) = amounts {
        line = line.child(balance.grow(0.94).w(0.0)).child(target.grow(0.92).w(0.0));
    }
    line.child(date.grow(1.05).w(0.0)).child(end.w(12.0))
}

/// A goal's row in the list.
fn goal_row(s: &App, k: &Kit, g: &Goal, st: Option<&Status>, scenario: usize, compact: bool) -> El {
    let sym = s.money_fmt();
    let id = g.id;
    let names = account_names(s, g);
    let lead = col().gap(4.0)
        .child(text(g.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(g.name.clone()))
        .child(text(names.clone()).font(k.ty.small).color(k.c.text_muted).single_line().truncate().help_when_truncated(names));
    let due = g.due().map_or("No date".to_owned(), |d| format!("by {}", d.month_year()));
    let target = col().items_end().gap(4.0)
        .child(MoneyText::new(g.target, sym).whole().style(theme::tabular(k.ty.ui_medium)).build(k))
        .child(text(due).font(k.ty.small).color(k.c.text_muted).single_line());
    let end = icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted);
    let line = match st {
        Some(st) => {
            let tenths = st.percent_tenths(g.target);
            let pct_ink = if sym.is_hidden() { k.c.text_muted } else if st.reached(g.target) { crate::ui::gain(k) } else { k.c.text_muted };
            let pct = text(percent_words(tenths, sym)).font(theme::tabular(k.ty.small)).color(pct_ink).w(55.0).align(Align::End);
            let progress = row().gap(8.0).items_center()
                .role("progressbar").label(format!("Progress toward {}", g.name)).a11y_value(format!("{} of {}, {}", st.balance.format(sym), g.target.format_whole(sym), percent_words(tenths, sym)))
                .child(meter(s, k, tenths, None, 6.0).grow(1.0).w(0.0)).child(pct);
            let (words, tone) = assessment(s, g, st, scenario);
            let first = st.tracks.get(scenario).map_or(String::new(), |t| first_words(st.as_of.first_of_month(), t.first, sym));
            let date = col().items_end().gap(4.0)
                .child(text(first).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base).single_line())
                .child(text(words).font(k.ty.small).color(ink(k, tone)).single_line());
            if compact {
                let combined = col().gap(4.0)
                    .child(text(format!("{} of {}", st.balance.format_whole(sym), g.target.format_whole(sym))).font(theme::tabular(k.ty.small)).color(k.c.text_base).single_line().help(st.balance.format(sym)))
                    .child(progress.w_full());
                goal_line(lead, combined, None, date, end)
            } else {
                let balance = MoneyText::new(st.balance, sym).style(theme::tabular(k.ty.ui_medium)).build(k);
                goal_line(lead, progress, Some((balance, target)), date, end)
            }
        }
        None => {
            let warning = text("Update the accounts for this goal.").font(k.ty.small).color(k.c.warning.fg).wrap();
            if compact {
                goal_line(lead, target.items_start(), None, warning.align(Align::End), end)
            } else {
                goal_line(lead, warning, Some((el(), target)), el(), end)
            }
        }
    };
    let goal = line.key(format!("projections/goals/goal-{id}")).min_h(if compact { 48.0 } else { 64.0 })
        .role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover)
        .label(format!("Open goal {}", g.name))
        .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| s.projections.goals.open = Some(id)));
    k.focus_ring(crate::ui::describe_row(goal), 2.0, 1.0)
}

/// The account goals: heading, scenario, rows, the explanation.
fn goals_list(s: &App, k: &Kit, layer: &mut Vec<El>, start: Date, compact: bool) -> El {
    if s.data.goal_accounts().next().is_none() && s.data.goals.is_empty() {
        return EmptyState::new("No asset accounts yet", "Add an asset account to track a goal.").icon(&icons::BOOK_STAR)
            .action("projections/goals/add-account", "Add account", crate::menu::add_account).build(k);
    }
    if s.data.goals.is_empty() {
        return EmptyState::new("No account goals yet", "Name a target and choose one or more accounts. Your snapshots show how close you are. A target date is optional.")
            .icon(&icons::BOOK_STAR).action_icon(&icons::PLUS)
            .action("projections/goals/add", "Add goal", |s: &mut App, _: &mut Tx| s.open_goal_form(None)).build(k);
    }
    let Some(sc) = s.edited_scenario() else { return el() };
    let scenario = s.data.scenarios.iter().position(|x| x.id == sc.id).unwrap_or(0);
    let picker = super::assumptions::picker(s, k, sc, layer, ("projections/goals/scenario", "Scenario for account goals"), None);
    let head = row().w_full().gap(12.0).items_center()
        .child(text("Account goals").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(text(format!("{} {} snapshot  \u{b7}  Fixed targets", start.month_short(), start.day())).font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0).single_line().truncate())
        .child(picker);
    let h = |t| text(t).font(k.ty.small).color(k.c.text_muted).single_line();
    let amounts = (!compact).then(|| (h("Balance").align(Align::End), h("Target").align(Align::End)));
    let header = goal_line(h("Goal"), h("Progress"), amounts, h("Projected date").align(Align::End), el())
        .h(if compact { 28.0 } else { 32.0 });
    let mut table = col().key("projections/goals/list").w_full().label("Account goals").child(header.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak));
    for (g, st) in s.data.goal_order(s.projections.horizon) {
        table = table.child(k.focus_ring(goal_row(s, k, g, st.as_ref(), scenario, compact).border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak), 2.0, 2.0));
    }
    let note = row().gap(8.0).items_center()
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted))
        .child(text("A goal tracks the full balances of its accounts. It doesn\u{2019}t set money aside. Dates are estimates using the selected scenario.").font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0));
    col().w_full().gap(12.0).child(head).child(table).child(note)
}

/// The Goals view's sections (the page, or the goal's own page when one is open).
pub fn build(s: &App, k: &Kit, layer: &mut Vec<El>, projections: &[Projection], page_w: f32) -> Vec<El> {
    super::goal_form::dialogs(s, k, layer);
    let compact = page_w < 700.0;
    let Some(snapshot) = s.data.latest_snapshot() else {
        let empty = EmptyState::new("Start with your balances", "Record balances to compare targets with what you have today.").icon(&icons::PROJECTIONS);
        let empty = if s.data.active_accounts().next().is_none() {
            empty.action("projections/start", "Add account", crate::menu::add_account)
        } else {
            empty.action("projections/start", "Update balances", crate::menu::update_balances)
        };
        return vec![empty.build(k)];
    };
    let start = snapshot.date.first_of_month();
    vec![col().key("projections/goals").w_full().gap(if compact { 12.0 } else { 24.0 })
        .child(question(s, k, layer, projections, start, compact))
        .child(theme::divider(k))
        .child(goals_list(s, k, layer, snapshot.date, compact))]
}
