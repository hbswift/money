//! The outcome at the chosen age and the first ages the model found
//! that meet the spending goal. All balances are in today's money.

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::{Input, jump, timeline};
use crate::app::App;
use crate::model::Money;
use crate::model::retire::Answer;
use crate::ui::{buttons, card, headline, headline_label, icons, theme};

pub(super) fn build(s: &App, k: &Kit, answer: Option<&Answer>, width: f32, narrow: bool) -> El {
    let Some(a) = answer else {
        return col().key("retirement/ask").w_full().gap(9.0).pt(12.0)
            .child(text("Tell it three things").font(theme::display(24.0)).color(k.c.text_base).role("heading"))
            .child(text("Enter your age, when you want to retire and what you expect to spend each month in today’s money. You’ll see how long your savings could last and the earliest age you could retire.")
                .font(k.ty.ui).color(k.c.text_muted).wrap());
    };
    let mut body = col().key("retirement/result").w_full().pt(4.0);
    if s.retirement.cells.iter().any(|(_, cell)| cell.error.is_some()) {
        body = body.child(text("Using the last valid values. Check the highlighted fields.")
            .key("retirement/invalid").font(k.ty.ui_medium).color(k.c.warning.fg).wrap().mb(8.0).role("alert"));
    }
    body = body.child(status(s, k, a, narrow))
        .child(figures(s, k, a, width).mt(19.0));
    if !a.asked.rows.is_empty() {
        body = body.child(timeline::build(s, k, &a.asked, width).mt(10.0));
    }
    body.child(shortcuts(s, k, width).mt(15.0)).child(rule(s, k, a).mt(16.0))
}

/// Ages in the model are relative to the requested ages, even when
/// the person has already passed the age originally entered.
fn ages(s: &App, shift: i32) -> String {
    let people = &s.data.retire.people;
    let at = |i: usize| (people[i].retire_age as i32 + shift).max(0);
    let now = s.today.year() - people[0].born;
    match people.len() {
        // The two chosen retirement ages need not fall in the same year.
        2 => format!("at {}, with your partner retiring at {}", at(0), at(1)),
        _ if at(0) <= now => format!("now (at {now})"),
        _ => format!("at {}", at(0)),
    }
}

fn status(s: &App, k: &Kit, a: &Answer, narrow: bool) -> El {
    let r = &s.data.retire;
    let timing = ages(s, 0);
    let end = r.end_age;
    let (summary, heading) = match a.asked.runs_out_at {
        _ if !a.asked.tested() => (
            "Nothing to test".to_string(),
            format!("Retiring {timing} leaves no retired year before {end}"),
        ),
        None if r.people.len() > 1 => (
            format!("On track to retire {timing}"),
            format!("Savings last until the younger of you is {end}"),
        ),
        None => (format!("On track to retire {timing}"), format!("Your savings last to age {end}")),
        Some(age) => (format!("Shortfall if you retire {timing}"), format!("Your savings run out at age {age}")),
    };
    let ok = a.asked.lasts();
    let ink = if ok { theme::gain(k) } else { k.c.warning.fg };
    let badge = if ok {
        row().size(16.0, 16.0).radius(8.0).fill(ink).items_center().justify_center()
            .child(icon(&icons::CHECK, 14.0).color(k.c.bg_base))
    } else {
        icon(&icons::WARNING, 16.0).color(ink)
    };
    let head = row().w_full().items_center().gap(8.0).child(badge)
        .child(text(summary).key("retirement/verdict").role("status").font(k.ty.ui_medium).color(ink)
            .grow(1.0).shrink().min_w(0.0).wrap())
        .children(narrow.then(|| buttons::link(k, "retirement/edit-plan", "Edit plan".into(),
            |_: &mut App, tx| jump(tx, "retirement/in/age-0"))));
    col().w_full().gap(7.0).child(head)
        .child(text(heading).key("retirement/outcome").role("heading")
            .font(theme::display(28.0)).color(k.c.text_base).wrap())
        .child(earliest(s, k, a))
}

fn earliest(s: &App, k: &Kit, a: &Answer) -> El {
    let r = &s.data.retire;
    let single = r.people.len() == 1;
    let typed = r.people[0].retire_age;
    let now = (s.today.year() - r.people[0].born).max(0) as u32;
    let asked = if single { typed.max(now) } else { typed };
    let mut words = match a.earliest {
        Some(e) if e < asked && single => format!("With these assumptions, you could retire as early as {e}."),
        Some(e) if e < asked => format!("The earliest you could retire is {}.", ages(s, e as i32 - typed as i32)),
        Some(e) if single && e == asked && e == now => "Now is the earliest there is.".to_owned(),
        Some(e) if e == asked => "This is the earliest retirement that covers the full plan.".to_owned(),
        Some(e) => {
            let n = e - asked;
            format!("The earliest that works is {n} year{} later, {}.", if n == 1 { "" } else { "s" }, ages(s, e as i32 - typed as i32))
        }
        None => format!("No retirement age up to {} makes the money last. Try lower spending, more savings or other income.", r.end_age),
    };
    if single && typed < now {
        words = format!("The age to retire at, {typed}, has passed, so the test retires you now. {words}");
    }
    let mut line = row().w_full().items_center().gap(12.0);
    let label = text(words).key("retirement/earliest").font(k.ty.ui).color(k.c.text_muted).wrap().shrink().min_w(0.0);
    line = line.child(label);
    if let Some(e) = a.earliest.filter(|&e| e != asked) {
        let shift = e as i32 - typed as i32;
        // The model shifts both requested ages. Never offer a change
        // that the user's own age fields would reject.
        let valid = r.people.iter().all(|p| {
            let age = p.retire_age as i32 + shift;
            (1..=110).contains(&age) && age >= s.today.year() - p.born
        });
        if valid {
            let title = if single { format!("Try age {e}") }
                else { format!("Try {e} & {}", r.people[1].retire_age as i32 + shift) };
            let try_age = buttons::link(k, "retirement/try-age", title, move |s: &mut App, _| {
                s.set_retirement(|r| {
                    for p in &mut r.people { p.retire_age = (p.retire_age as i32 + shift) as u32; }
                });
                s.retirement.cells.retain(|(input, _)| !matches!(input, Input::RetireAge(_)));
            }).help("Set the retirement age in this plan");
            line = line.child(try_age);
        }
    }
    line
}

fn figures(s: &App, k: &Kit, a: &Answer, width: f32) -> El {
    let sym = s.symbol();
    let plan = &a.asked;
    let retire_year = s.today.year() + plan.years_to_retire as i32;
    let end = s.data.retire.end_age;
    let figure = |key: &str, title: String, m: Money, label: String| {
        col().key(key.to_owned()).gap(4.0).label(label)
            .child(text(title).font(k.ty.ui).color(k.c.text_muted).wrap())
            .child(headline(k, m, sym, (width - 80.0) / 2.0, 23.0))
    };
    let first = figure("retirement/at-retirement", format!("At retirement in {retire_year}"), plan.at_retirement,
        format!("saved by {retire_year}, in today's money: {}", plan.at_retirement.format(sym)));
    let mut out = row().w_full().gap(if width >= 500.0 { 32.0 } else { 18.0 }).items_center().child(first);
    if plan.tested() {
        let title = if s.data.retire.people.len() == 1 { format!("Remaining at age {end}") } else { "Remaining at plan end".to_string() };
        out = out.child(el().w(1.0).h(50.0).fill(k.c.border_base))
            .child(figure("retirement/left", title, plan.left(), format!("left at {end}: {}", plan.left().format(sym))));
    }
    out
}

fn shortcuts(s: &App, k: &Kit, width: f32) -> El {
    let sym = s.symbol();
    let w = (width - 14.0) * 0.5;
    let tile = |key: &'static str, title: &'static str, amount: Option<Money>, value: String, compact: String, note: String, target: &'static str| {
        let top = row().w_full().gap(5.0).items_center()
            .child(text(title).font(theme::body(14.0, 610.0, 19.0)).color(k.c.text_base))
            .child(icon(&icons::CHEVRON_RIGHT, 14.0).color(k.c.icon_muted));
        let body = card(k).key(key).w(w).padding(15.0).role("link").label(format!("{title}, {value}, {note}"))
            .focusable(true).press_on_return().hover_fill(theme::tint(k)).cursor(Cursor::Pointer)
            .on_press(move |_: &mut App, tx: &mut Tx| jump(tx, target)).child(top)
            .child(headline_label(k, amount, &value, &compact, w - 32.0, 22.0).mt(7.0))
            .child(text(note.clone()).font(k.ty.ui).color(k.c.text_muted).mt(3.0)
                .min_w(0.0).single_line().truncate().help_when_truncated(note));
        k.focus_ring(body, 2.0, 2.0)
    };
    let total = s.data.retirement_counted();
    let n = s.data.retirement_accounts().into_iter().filter(|a| s.data.counts_toward_retirement(a)).count();
    let accounts = tile("retirement/show-accounts", "Retirement savings", Some(total), total.format_whole(sym), total.format_compact(sym),
        format!("{n} account{} included", if n == 1 { "" } else { "s" }), "retirement/accounts");
    // Pensions can start and stop at different ages. Adding the nominal
    // payments of several lines can invent a monthly income that never exists.
    let (amount, value, compact, note) = match s.data.retire.incomes.as_slice() {
        [] => (None, "None yet".to_owned(), "None".to_owned(), "Add a pension or other income".to_owned()),
        [i] => {
            let when = i.to_age.map_or_else(|| format!("from age {}", i.from_age), |to| format!("ages {}–{}", i.from_age, to.saturating_sub(1)));
            let who = if i.person == 0 { "" } else { "Partner’s " };
            (Some(i.monthly), format!("{} / month", i.monthly.format_whole(sym)), format!("{} / mo", i.monthly.format_compact(sym)),
                format!("{who}{} {when}", i.name))
        }
        lines => {
            let n = format!("{} sources", lines.len());
            (None, n.clone(), n, lines.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join(" · "))
        }
    };
    let income = tile("retirement/show-incomes", "Other income", amount, value, compact, note, "retirement/incomes/add");
    row().w_full().gap(14.0).child(accounts).child(income)
}

fn rule(s: &App, k: &Kit, a: &Answer) -> El {
    let fp = a.four_percent;
    let sym = s.symbol();
    let gap = fp.has - fp.needs;
    let message = if gap.is_zero() { "Your projected savings match that amount.".to_owned() } else {
        let at = if s.data.retire.people.len() == 1 {
            format!("at {}", s.today.year() - s.data.retire.people[0].born + a.asked.years_to_retire as i32)
        } else { "at retirement".to_owned() };
        let direction = if gap.is_positive() { "above" } else { "below" };
        let difference = if gap.abs().cents() < 100 { gap.abs().format(sym) } else { gap.abs().format_whole(sym) };
        format!("Your projected savings {at} are {difference} {direction} that amount.")
    };
    let badge = row().size(32.0, 32.0).radius(16.0).fill(theme::blue(k).alpha(0.10)).items_center().justify_center()
        .child(icon(&icons::BARS, 17.0).color(theme::blue(k)));
    let words = col().grow(1.0).w(0.0).min_w(0.0).gap(1.0)
        .child(text(format!("The 4% rule suggests {}.", fp.needs.format_whole(sym)))
            .font(theme::body(12.8, 600.0, 17.0)).color(k.c.text_base).wrap())
        .child(text(message).font(theme::body(12.4, 445.0, 17.0)).color(k.c.text_muted).wrap());
    let how = buttons::link(k, "retirement/how", "How it works".to_owned(), |_: &mut App, tx| jump(tx, "retirement/assumptions"));
    row().key("retirement/four-percent").w_full().min_h(62.0).px(15.0).py(11.0)
        .items_center().gap(11.0).radius(15.0).fill(theme::tint(k)).child(badge).child(words).child(how)
}
