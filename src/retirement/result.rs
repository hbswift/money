//! The outcome at the chosen age and the first ages the model found
//! that meet the spending goal. All balances are in today's money.

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::{Input, jump, timeline};
use crate::app::App;
use crate::model::Money;
use crate::model::retire::Answer;
use crate::ui::{SECTION_PAD, buttons, card, headline, headline_label, icons, theme};

pub(super) fn build(s: &App, k: &Kit, answer: Option<&Answer>, width: f32, narrow: bool, layout: crate::ui::Layout) -> El {
    let Some(a) = answer else {
        return col().key("retirement/ask").w_full().gap(8.0).pt(12.0)
            .child(text("Tell it three things").font(theme::display(24.0)).color(k.c.text_base).role("heading"))
            .child(text("Enter your age, when you want to retire and what you expect to spend each month in today’s money. You’ll see how long your savings could last and the earliest age you could retire.")
                .font(k.ty.ui).color(k.c.text_muted).wrap());
    };
    let mut body = col().key("retirement/result").w_full().pt(4.0);
    if s.retirement.cells.iter().any(|(_, cell)| cell.error.is_some()) {
        body = body.child(text("Using the saved values for the highlighted fields.")
            .key("retirement/invalid").font(k.ty.ui_medium).color(k.c.warning.fg).wrap().mb(8.0).role("alert"));
    }
    body = body.child(status(s, k, a, narrow))
        .child(figures(s, k, a, width, layout).mt(theme::SECTION_GAP));
    if !a.asked.rows.is_empty() {
        body = body.child(timeline::build(s, k, &a.asked, width, layout.size(208.0, 380.0)).mt(8.0));
    }
    body.child(shortcuts(s, k, width).mt(theme::TILE_GAP)).child(rule(s, k, a).mt(theme::TILE_GAP))
}

/// How the ages a plan retires each person at read (`model::retire::retire_ages`: never
/// before their age now): `at 62`, `now (at 67)`, `at 62, with your partner retiring now (at
/// 67)`. The two need not fall in the same year.
fn ages(s: &App, ages: &[u32]) -> String {
    let people = &s.retirement_preview().people;
    let one = |i: usize| {
        let now = (s.today.year() - people.get(i).map_or(s.today.year(), |p| p.born)).max(0) as u32;
        let at = ages.get(i).copied().unwrap_or(now);
        if at <= now { format!("now (at {now})") } else { format!("at {at}") }
    };
    match ages.len() {
        2 => format!("{}, with your partner retiring {}", one(0), one(1)),
        _ => one(0),
    }
}

fn status(s: &App, k: &Kit, a: &Answer, narrow: bool) -> El {
    let r = s.retirement_preview();
    let timing = ages(s, &a.asked_ages);
    let end = r.end_age;
    if s.hide_amounts {
        let head = row().w_full().items_center().gap(8.0)
            .child(icon(&icons::EYE_OFF, 16.0).color(k.c.icon_muted))
            .child(text("Retirement estimate hidden").key("retirement/verdict").role("status").font(k.ty.ui_medium).color(k.c.text_muted)
                .grow(1.0).shrink().min_w(0.0).wrap())
            .children(narrow.then(|| buttons::link(k, "retirement/edit-plan", "Edit plan".into(),
                |_: &mut App, tx| jump(tx, "retirement/in/age-0"))));
        return col().w_full().gap(8.0).child(head)
            .child(text(format!("Retiring {timing} \u{b7} through age {end}")).key("retirement/outcome").role("heading")
                .font(theme::TILE_FIGURE).color(k.c.text_base).wrap())
            .child(text("Turn off privacy mode to see whether savings last and the earliest retirement age.")
                .key("retirement/earliest").font(k.ty.ui).color(k.c.text_muted).wrap());
    }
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
            .child(icon(&icons::CHECK, 12.0).color(k.c.bg_base))
    } else {
        icon(&icons::WARNING, 16.0).color(ink)
    };
    let head = row().w_full().items_center().gap(8.0).child(badge)
        .child(text(summary).key("retirement/verdict").role("status").font(k.ty.ui_medium).color(ink)
            .grow(1.0).shrink().min_w(0.0).wrap())
        .children(narrow.then(|| buttons::link(k, "retirement/edit-plan", "Edit plan".into(),
            |_: &mut App, tx| jump(tx, "retirement/in/age-0"))));
    col().w_full().gap(8.0).child(head)
        .child(text(heading).key("retirement/outcome").role("heading")
            .font(theme::TILE_FIGURE).color(k.c.text_base).wrap())
        .child(earliest(s, k, a))
}

fn earliest(s: &App, k: &Kit, a: &Answer) -> El {
    let r = s.retirement_preview();
    let single = r.people.len() == 1;
    let now: Vec<u32> = r.people.iter().map(|p| (s.today.year() - p.born).max(0) as u32).collect();
    // What the plan as asked retires each at (the age typed, or now once it has passed), and
    // the earliest that lasts: the sentence and the button compare these, never the typed ages.
    let asked = &a.asked_ages;
    let all_now = |ages: &[u32]| ages.iter().zip(&now).all(|(a, n)| a <= n);
    let mut words = match &a.earliest {
        Some(e) if e == asked && all_now(e) => "Now is the earliest there is.".to_owned(),
        Some(e) if e == asked => "This is the earliest retirement that covers the full plan.".to_owned(),
        Some(e) if e.iter().zip(asked).all(|(e, a)| e <= a) && single => format!("With these assumptions, you could retire as early as {}.", e[0]),
        Some(e) if e.iter().zip(asked).all(|(e, a)| e <= a) => format!("The earliest you could retire is {}.", ages(s, e)),
        Some(e) => {
            let n = e.iter().zip(asked).map(|(e, a)| e.saturating_sub(*a)).max().unwrap_or(0);
            format!("The earliest that works is {n} year{} later, {}.", if n == 1 { "" } else { "s" }, ages(s, e))
        }
        None => format!("No retirement age up to {} makes the money last. Try lower spending, more savings or other income.", r.end_age),
    };
    // Someone whose typed age has passed is retired now; say so before anything else.
    let passed: Vec<usize> = r.people.iter().enumerate().filter(|(i, p)| p.retire_age < now[*i]).map(|(i, _)| i).collect();
    words = match (single, passed.as_slice()) {
        (true, [_]) => format!("The age to retire at, {}, has passed, so the test retires you now. {words}", r.people[0].retire_age),
        (false, [0]) => format!("Your age to retire at, {}, has passed, so the test retires you now. {words}", r.people[0].retire_age),
        (false, [1]) => format!("Your partner\u{2019}s age to retire at, {}, has passed, so the test retires them now. {words}", r.people[1].retire_age),
        (false, [_, _]) => format!("Both ages to retire at have passed, so the test retires you both now. {words}"),
        _ => words,
    };
    let mut line = row().w_full().items_center().gap(12.0);
    let label = text(words).key("retirement/earliest").font(k.ty.ui).color(k.c.text_muted).wrap().shrink().min_w(0.0);
    line = line.child(label);
    if let Some(e) = a.earliest.clone().filter(|e| e != asked) {
        let title = if single { format!("Try age {}", e[0]) } else { format!("Try {} & {}", e[0], e.get(1).copied().unwrap_or_default()) };
        // Exactly the ages the sentence names: their plan is the one that was found to last.
        let try_age = buttons::link(k, "retirement/try-age", title, move |s: &mut App, _| {
            s.set_retirement(|r| {
                for (p, age) in r.people.iter_mut().zip(&e) { p.retire_age = *age; }
            });
            s.retirement.cells.retain(|(input, _)| !matches!(input, Input::RetireAge(_)));
        }).help("Set the retirement age in this plan");
        line = line.child(try_age);
    }
    line
}

fn figures(s: &App, k: &Kit, a: &Answer, width: f32, layout: crate::ui::Layout) -> El {
    let sym = s.money_fmt();
    let plan = &a.asked;
    let retire_year = s.today.year() + plan.years_to_retire as i32;
    let end = s.retirement_preview().end_age;
    let figure = |key: &str, title: String, m: Money, label: String| {
        col().key(key.to_owned()).gap(4.0).label(label)
            .child(text(title).font(k.ty.ui).color(k.c.text_muted).wrap())
            .child(headline(k, m, sym, (width - 80.0) / 2.0, layout.size(24.0, 36.0)))
    };
    let first = figure("retirement/at-retirement", format!("At retirement in {retire_year}"), plan.at_retirement,
        format!("saved by {retire_year}, in today's money: {}", plan.at_retirement.format(sym)));
    let mut out = row().w_full().gap(if width >= 500.0 { 32.0 } else { 16.0 }).items_center().child(first);
    if plan.tested() {
        let title = if s.retirement_preview().people.len() == 1 { format!("Remaining at age {end}") } else { "Remaining at plan end".to_string() };
        out = out.child(el().w(1.0).h(48.0).fill(k.c.border_base))
            .child(figure("retirement/left", title, plan.left(), format!("left at {end}: {}", plan.left().format(sym))));
    }
    out
}

fn shortcuts(s: &App, k: &Kit, width: f32) -> El {
    let sym = s.money_fmt();
    let w = (width - theme::TILE_GAP) * 0.5;
    let tile = |key: &'static str, title: &'static str, amount: Option<Money>, value: String, compact: String, note: String, target: &'static str| {
        let top = row().w_full().gap(4.0).items_center()
            .child(text(title).font(theme::CARD_LABEL).color(k.c.text_base).grow(1.0))
            .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted));
        let body = card(k).key(key).w(w).padding(SECTION_PAD).role("link").label(format!("{title}, {value}, {note}"))
            .focusable(true).press_on_return().hover_fill(theme::tint(k)).hover_border(k.c.border_strong).cursor(Cursor::Pointer)
            .on_press(move |_: &mut App, tx: &mut Tx| jump(tx, target)).child(top)
            .child(headline_label(k, amount, &value, &compact, crate::ui::section_body_width(w), 24.0).mt(8.0))
            .child(text(note.clone()).font(k.ty.ui).color(k.c.text_muted).mt(4.0)
                .min_w(0.0).single_line().truncate().help_when_truncated(note));
        k.focus_ring(body, 2.0, 2.0)
    };
    let total = s.data.retirement_counted();
    let n = s.data.retirement_accounts().into_iter().filter(|a| s.data.counts_toward_retirement(a)).count();
    let accounts = tile("retirement/show-accounts", "Retirement savings", (!sym.is_hidden()).then_some(total), total.format_whole(sym), total.format_compact(sym),
        format!("{n} account{} included", if n == 1 { "" } else { "s" }), "retirement/accounts");
    // Pensions can start and stop at different ages. Adding the nominal
    // payments of several lines can invent a monthly income that never exists.
    let (amount, value, compact, note) = match s.data.retire.incomes.as_slice() {
        [] => (None, "None yet".to_owned(), "None".to_owned(), "Add a pension or other income".to_owned()),
        [i] => {
            let when = i.to_age.map_or_else(|| format!("from age {}", i.from_age), |to| format!("ages {}–{}", i.from_age, to.saturating_sub(1)));
            let who = if i.person == 0 { "" } else { "Partner’s " };
            ((!sym.is_hidden()).then_some(i.monthly), format!("{} / month", i.monthly.format_whole(sym)), format!("{} / mo", i.monthly.format_compact(sym)),
                format!("{who}{} {when}", i.name))
        }
        lines => {
            let n = format!("{} sources", lines.len());
            (None, n.clone(), n, lines.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join(" · "))
        }
    };
    let income = tile("retirement/show-incomes", "Other income", amount, value, compact, note, "retirement/incomes/add");
    row().w_full().gap(theme::TILE_GAP).child(accounts).child(income)
}

fn rule(s: &App, k: &Kit, a: &Answer) -> El {
    let fp = a.four_percent;
    let sym = s.money_fmt();
    let gap = fp.has - fp.needs;
    let message = if sym.is_hidden() {
        "Compares your projected savings against the 4% rule.".to_owned()
    } else if gap.is_zero() {
        "Your projected savings match that amount.".to_owned()
    } else {
        let at = if s.retirement_preview().people.len() == 1 {
            format!("at {}", s.today.year() - s.retirement_preview().people[0].born + a.asked.years_to_retire as i32)
        } else { "at retirement".to_owned() };
        let direction = if gap.is_positive() { "above" } else { "below" };
        let difference = if gap.abs().cents() < 100 { gap.abs().format(sym) } else { gap.abs().format_whole(sym) };
        format!("Your projected savings {at} are {difference} {direction} that amount.")
    };
    let words = col().grow(1.0).w(0.0).min_w(0.0).gap(4.0)
        .child(text(format!("The 4% rule suggests {}.", fp.needs.format_whole(sym)))
            .font(k.ty.ui_medium).color(k.c.text_base).wrap())
        .child(text(message).font(k.ty.small).color(k.c.text_muted).wrap());
    let how = buttons::link(k, "retirement/how", "How it works".to_owned(), |_: &mut App, tx| jump(tx, "retirement/assumptions"));
    row().key("retirement/four-percent").w_full().min_h(64.0).px(SECTION_PAD).py(12.0)
        .items_center().gap(12.0).radius(k.radius.lg).fill(theme::tint(k)).child(words).child(how)
}
