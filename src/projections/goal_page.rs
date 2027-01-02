//! A goal's own page (window 44): its current balance against the target, the accounts that
//! count, and every scenario's estimate at the target month (or the horizon's end).

use rune::{Align, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::goals::{Tone, account_names, first_words, ink, meter, percent_words};
use crate::app::{App, Route};
use crate::model::goals::{First, Goal, Status};
use crate::model::Money;
use crate::ui::{Screen, TopBar, icons, page, series_color, theme};

/// `$3,390.15 short`, `$13,825.65 over`, `At target`.
fn gap_words(gap: Money, sym: crate::model::MoneyFmt<'_>) -> (String, Tone) {
    if sym.is_hidden() { return (crate::model::MASK.to_owned(), Tone::Plain); }
    if gap.is_zero() { ("At target".into(), Tone::Good) }
    else if gap.is_positive() { (format!("{} short", gap.format(sym)), Tone::Bad) }
    else { (format!("{} over", gap.abs().format(sym)), Tone::Good) }
}

/// `two`, `three`…: how the note counts scenarios.
fn count_words(n: usize) -> String {
    ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].get(n).map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

/// The note under the estimates.
fn note(s: &App, g: &Goal, st: &Status) -> String {
    let sym = s.money_fmt();
    let tail = "These estimates use your monthly amounts and growth rates. No deposits are scheduled.";
    if let (true, Some(due)) = (st.beyond(), g.due()) {
        let end = st.as_of.first_of_month().add_months(st.months as i32);
        return format!("{} is more than 40 years after the latest snapshot. Money projects 40 years at most, so these estimates end in {}. {tail}", due.month_year(), end.month_year());
    }
    if sym.is_hidden() {
        return tail.into();
    }
    let (Some(d), Some(due)) = (st.due_months.filter(|d| *d >= 0), g.due()) else { return tail.into() };
    let target = g.target.format_whole(sym);
    let n = st.tracks.len();
    let by = st.tracks.iter().filter(|t| t.at_due.is_some_and(|b| b >= g.target)).count();
    let later = st.tracks.iter().filter(|t| matches!(t.first, First::At(m) if m as i32 > d)).count();
    if n == 1 {
        return if by == 1 { format!("This scenario reaches {target} by {}. {tail}", due.month_year()) } else { format!("This scenario doesn\u{2019}t reach {target} by {}. {tail}", due.month_year()) };
    }
    if by == 0 && later == n {
        let all = if n == 2 { "Both scenarios".to_owned() } else { format!("All {} scenarios", count_words(n)) };
        return format!("{all} reach {target} after {}. {tail}", due.month_long());
    }
    let some = count_words(by);
    let some = some.get(..1).map_or_else(String::new, str::to_uppercase) + some.get(1..).unwrap_or("");
    let some = if by == 0 { "None".to_owned() } else { some };
    let verb = if by == 1 { "reaches" } else { "reach" };
    format!("{some} of {} scenarios {verb} {target} by {}. {tail}", count_words(n), due.month_year())
}

impl App {
    /// The goal page's Update balances: the form on Net worth, as everywhere, and back to
    /// this goal's page once it is saved or cancelled (`App::close_update_balances`).
    pub fn update_balances_for_goal(&mut self, goal: crate::model::GoalId, tx: &mut Tx) {
        crate::menu::update_balances(self, tx);
        match &mut self.networth.update {
            Some(f) => f.back_to = Some(goal),
            // No form to come back from (no active account, a newer Money's book): stay here.
            None => {
                self.navigate(Route::Projections);
                self.projections.goals.open = Some(goal);
            }
        }
        self.land_switch(tx);
    }
}

pub fn view(s: &App, k: &Kit, g: &Goal, layout: crate::ui::Layout) -> Screen {
    let sym = s.money_fmt();
    let back = crate::ui::buttons::back(k, "Goals", crate::instant::switching(|s: &mut App, _: &mut Tx| s.close_goal()))
        .key("projections/goal-page/back");
    let id = g.id;
    let update = crate::ui::buttons::primary("Update balances").on_press(move |s: &mut App, tx: &mut Tx| s.update_balances_for_goal(id, tx)).build(k).key("projections/goal-page/update");
    let edit = crate::ui::buttons::secondary("Edit goal").on_press(move |s: &mut App, _: &mut Tx| s.open_goal_form(Some(id))).build(k).key("projections/goal-page/edit");
    let st = s.data.goal_status(g, s.projections.horizon);
    let mut body = col().key("projections/goal-page").w_full().gap(24.0);
    let head = row().w_full().items_center().child(text("Current balance").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0)).child(edit);
    let Some(st) = st else {
        body = body.child(col().w_full().gap(12.0).child(head)
            .child(text("Update the accounts for this goal.").font(k.ty.ui).color(k.c.warning.fg).wrap())
            .child(text(account_names(s, g)).font(k.ty.small).color(k.c.text_muted).wrap()));
        return TopBar::new(g.name.clone()).back(back).action(update).fixed_row(super::view_row(s, k, layout.width, |_| None)).over(page(k, layout, "projections-goal", [body]));
    };
    let tenths = st.percent_tenths(g.target);
    let due = g.due().map_or(String::new(), |d| format!(" by {} {}", d.month_long(), d.year()));
    let gap = g.target - st.balance;
    let to_go = if sym.is_hidden() { crate::model::MASK.to_owned() } else if gap.is_zero() { "At target".to_owned() } else if gap.is_positive() { format!("{} to go", gap.format(sym)) } else { format!("{} above target", gap.abs().format(sym)) };
    let pct_ink = if sym.is_hidden() { k.c.text_base } else if st.reached(g.target) { crate::ui::gain(k) } else { k.c.text_base };
    let big = row().w_full().gap(12.0).items_end().flex_wrap()
        .child(text(st.balance.format(sym)).font(theme::HEADLINE).color(k.c.text_base).single_line())
        .child(text(format!("of {}{due}", g.target.format_whole(sym))).font(k.ty.ui).color(k.c.text_muted).pb(4.0).grow(1.0))
        .child(text(percent_words(tenths, sym)).font(theme::display(20.0)).color(pct_ink).pb(4.0));
    let bar = col().w_full().gap(12.0).role("progressbar").label(format!("Progress toward {}", g.name))
        .a11y_value(format!("{} of {}, {}", st.balance.format(sym), g.target.format_whole(sym), percent_words(tenths, sym)))
        .child(meter(s, k, tenths, None, 8.0))
        .child(row().w_full().child(text(format!("{} snapshot", st.as_of.short())).font(k.ty.small).color(k.c.text_muted).grow(1.0))
            .child(text(to_go).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base)));
    body = body.child(col().w_full().gap(8.0).child(head).child(big).child(bar));
    // The accounts that count.
    let snapshot = s.data.latest_snapshot();
    let mut cards = col().w_full().gap(8.0);
    for a in g.accounts.iter().filter_map(|id| s.data.account(*id)) {
        let aid = a.id;
        let balance = snapshot.and_then(|x| x.balance(aid)).unwrap_or(Money::ZERO);
        let under = if g.accounts.len() == 1 { "Only this account counts toward the goal".to_owned() } else { format!("Balance on {}", st.as_of.short()) };
        cards = cards.child(k.focus_ring(crate::ui::describe_row(row().key(format!("projections/goal-page/account-{aid}")).w_full().padding(16.0).gap(12.0).items_center()
            .radius(k.radius.lg).fill(theme::card_fill(k)).border(1.0, k.c.border_weak)
            .role("button").label(format!("Open {}, {}", a.name, balance.format(sym))).focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover)
            .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| { s.navigate(Route::NetWorth); s.networth.tab = crate::networth::Tab::Accounts; s.open_account(aid); }))
            .child(crate::ui::badges::account(k, a.category, &a.name).glyph(16.0))
            .child(col().grow(1.0).w(0.0).gap(4.0)
                .child(text(if a.archived { format!("{} (Archived)", a.name) } else { a.name.clone() }).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(text(under).font(k.ty.small).color(k.c.text_muted)))
            .child(text(balance.format(sym)).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base))
            .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted))), 2.0, 2.0));
    }
    body = body.child(cards);
    // Estimated progress.
    let start = st.as_of.first_of_month();
    // A target month beyond the 40 years projected has no figure of its own: the columns are
    // the last month projected's, under its own name.
    let (at_label, gap_label) = match (st.due_months.filter(|d| *d >= 0 && !st.beyond()), g.due()) {
        (Some(_), Some(due)) => (format!("By {}", due.month_year()), "Gap at target date".to_owned()),
        _ => (format!("In {}", start.add_months(st.months as i32).month_year()), "Gap at the end".to_owned()),
    };
    let scen = k.focus_ring(row().key("projections/goal-page/assumptions").items_center().gap(4.0)
        .role("button").label("Scenario assumptions").focusable(true).press_on_return()
        .cursor(rune::Cursor::Pointer).radius(k.radius.sm).hover_fill(k.c.hover)
        .on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| { s.projections.goals.open = None; s.projections.view = super::View::Scenarios; }))
        .child(text("Scenario assumptions").font(k.ty.ui_medium).color(k.c.text_accent))
        .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.text_accent)), 2.0, 2.0);
    let h = |t: String, end: bool| { let x = text(t).font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0).single_line(); if end { x.align(Align::End) } else { x } };
    let mut table = col().w_full().label("Estimated progress")
        .child(row().w_full().h(32.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(h("Scenario".into(), false)).child(h(at_label, true)).child(h(gap_label, true)).child(h(format!("First reaches {}", g.target.format_whole(sym)), true)));
    for (i, (sc, t)) in s.data.scenarios.iter().zip(&st.tracks).enumerate() {
        let value = t.at_due.unwrap_or(t.end);
        let (gw, tone) = gap_words(g.target - value, sym);
        table = table.child(row().key(format!("projections/goal-page/scenario-{}", sc.id)).w_full().h(44.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(row().grow(1.0).w(0.0).gap(8.0).items_center().child(el().size(8.0, 8.0).radius(4.0).fill(series_color(k, i))).child(text(sc.name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate()))
            .child(text(value.format(sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_base).align(Align::End).grow(1.0).w(0.0))
            .child(text(gw).font(theme::tabular(k.ty.ui)).color(ink(k, tone)).align(Align::End).grow(1.0).w(0.0))
            .child(text(first_words(start, t.first, sym)).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base).align(Align::End).grow(1.0).w(0.0)));
    }
    let mut lower = col().w_full().gap(12.0).pt(24.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
        .child(row().w_full().items_center().child(text("Estimated progress").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0)).child(scen))
        .child(table);
    if let (Some(Some(observed)), Some(due)) = (st.observed, g.due()) {
        lower = lower.child(text(format!("Recorded in {}: {}.", due.month_year(), observed.format(sym))).font(k.ty.small).color(k.c.text_muted));
    } else if let (Some(None), Some(due)) = (st.observed, g.due()) {
        lower = lower.child(text(format!("No snapshot for {}.", due.month_year())).font(k.ty.small).color(k.c.text_muted));
    }
    lower = lower.child(row().w_full().gap(8.0).items_center().padding(12.0).radius(12.0).fill(theme::tint(k))
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted))
        .child(text(note(s, g, &st)).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0)));
    body = body.child(lower);
    TopBar::new(g.name.clone()).back(back).action(update).fixed_row(super::view_row(s, k, layout.width, |_| None)).over(page(k, layout, "projections-goal", [body]))
}
