//! Retirement: can I retire at the age I'd like, and how early could I?
//!
//! The page: what it is told (ages, spending, inflation, rates of tax per kind of money, the
//! scenario that grows the accounts until then) beside the answer (does the money last at the
//! age asked for, the earliest age at which it does, the 4% rule as a cross-check, and the
//! savings year by year as a chart); then which accounts count and how each is taxed; other
//! income in retirement; every year as a table; and the assumptions in plain words. Inputs
//! are dials saved with the book (`Data::retire`); the test is `model::retire`. An estimate,
//! not financial or tax advice, and the page says so.

mod inputs;
mod lists;
#[cfg(test)]
mod tests;

use rune::{Cx, El, col, row, text};
use rune_kit::{Kit, SelectState};

pub use inputs::{Cell, Input};
pub use lists::IncomeForm;

use crate::app::{App, Route, Scene};
use crate::model::retire::Answer;
use crate::model::{Data, Money, demo};
use crate::ui::plot::Plot;
use crate::ui::theme::{CARD_LABEL, HEADLINE, book_ink, tabular};
use crate::ui::{EmptyState, MoneyText, Screen, TopBar, card, gain, icons, page};

/// Retirement's transient view state.
#[derive(Default)]
pub struct Ui {
    /// Fields being typed in.
    pub cells: Vec<(Input, Cell)>,
    pub scenario_menu: SelectState,
    /// The add / edit income dialog, while open.
    pub income_form: Option<IncomeForm>,
    /// The chart's hovered year.
    pub hover: Option<usize>,
}

fn scene(s: &mut App) {
    *s = App::scene(crate::model::demo_more::retiring(), Route::Retirement);
}

/// Headless scenes for this screen (`--scene <name>`).
pub const SCENES: &[Scene] = &[
    ("retirement", scene),
    ("retirement-empty", |s| *s = App::scene(Data::new_file(), Route::Retirement)),
    ("retirement-setup", |s| *s = App::scene(demo::data(), Route::Retirement)),
    ("retirement-short", |s| {
        // Asking for too much too soon: the money runs out, and a later age is offered.
        scene(s);
        s.data.retire.monthly_spend = Money::from_cents(900_000);
        s.data.retire.people[0].retire_age = 52;
    }),
    ("retirement-archived", |s| {
        // An archived account that still has a balance: the plan starts from it, so it is in
        // the tick-list (marked archived) to be unticked.
        scene(s);
        let old = s.data.add_account("Old 401(k)", crate::model::AccountCategory::Retirement);
        if let Some(on) = s.data.latest_snapshot().map(|x| x.date) {
            s.data.record_balance(on, old, Money::from_cents(8_450_000));
        }
        s.data.set_archived(old, true);
    }),
    ("retirement-age-passed", |s| {
        // 70 this year with "retire at 65" still in the field: the test retires them now.
        scene(s);
        s.data.retire.people[0].born = s.today.year() - 70;
        s.data.retire.monthly_spend = Money::from_cents(200_000);
    }),
    ("retirement-untested", |s| {
        // Retiring at the age the money has to last to: no retired year, nothing to test.
        scene(s);
        s.data.retire.people[0].retire_age = s.data.retire.end_age;
    }),
    ("retirement-couple", |s| {
        scene(s);
        s.data.retire.people.push(crate::model::retire::Retiree { name: String::new(), born: 1988, retire_age: 58 });
    }),
    ("retirement-income", |s| {
        scene(s);
        s.open_add_income();
        if let Some(f) = &mut s.retirement.income_form {
            f.name.edit = rune::TextEdit::new("Pension");
            f.monthly.edit = rune::TextEdit::new("850");
            f.from.edit = rune::TextEdit::new("65");
        }
    }),
    ("retirement-invalid", |s| {
        scene(s);
        for (input, typed) in [(Input::RetireAge(0), "30"), (Input::IncomeTax, "150")] {
            s.retirement_type(input, typed);
        }
    }),
];

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    lists::income_dialog(s, k, layer);
    let bar = TopBar::new("Retirement").subtitle("An estimate, not financial or tax advice");
    if s.data.accounts.iter().all(|a| a.is_liability()) {
        let empty = EmptyState::new(
            "No accounts to retire on",
            "The test starts from this book's accounts: what is in them now, and how the scenario you pick grows them. Add your accounts and record their balances on Net worth, then come back.",
        )
        .icon(&icons::RETIRE)
        .action("retirement/start", "Add account", crate::menu::add_account)
        .build(k);
        return bar.over(page(k, "retirement", [empty]));
    }
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let width = crate::ui::page_width(cx.window_size().0, sidebar);
    let answer = s.data.retirement_answer(s.today);
    let (form, result) = (inputs::card(s, k, layer), result(s, k, answer.as_ref()));
    let top = if width >= 860.0 {
        row().key("retirement/top").w_full().gap(14.0).items_start().child(form.w(340.0)).child(result.grow(1.0).w(0.0).min_w(0.0))
    } else {
        col().key("retirement/top").w_full().gap(14.0).child(form).child(result)
    };
    let mut sections = vec![top, lists::accounts(s, k, width), lists::incomes(s, k)];
    if let Some(a) = &answer {
        sections.push(lists::years(s, k, a, width));
    }
    sections.push(lists::assumptions(s, k));
    bar.over(page(k, "retirement", sections))
}

/// "at 62" for one person, "when you are 62 and your partner 58" for two. `shift` is in
/// years from the ages typed, as the engine's is. One person already at or past the age
/// named retires now (nobody retires in the past), so the words give their age now: "now (at
/// 70)". Two people's words are the ages as typed and shifted, as before.
fn ages_words(s: &App, shift: i32) -> String {
    let p = &s.data.retire.people;
    let at = |i: usize| p.get(i).map(|x| (x.retire_age as i32 + shift).max(0)).unwrap_or(0);
    let now = p.first().map(|x| s.today.year() - x.born).unwrap_or(0);
    match p.len() {
        2 => format!("when you are {} and your partner {}", at(0), at(1)),
        _ if at(0) <= now => format!("now (at {now})"),
        _ => format!("at {}", at(0)),
    }
}

/// The answer: does it work at the ages asked for, the earliest that does, the 4% rule beside
/// it, and the savings year by year.
fn result(s: &App, k: &Kit, answer: Option<&Answer>) -> El {
    let sym = s.symbol();
    let r = &s.data.retire;
    let Some(a) = answer else {
        let ask = col()
            .max_w(440.0)
            .gap(8.0)
            .items_center()
            .child(text("Tell it three things").font(CARD_LABEL).color(k.c.text_base))
            .child(
                text("Your age, the age you would like to retire at, and what you expect to spend each month in today's money. The answer appears here: whether the money lasts, and the earliest age at which it would.")
                    .font(k.ty.ui)
                    .color(k.c.text_muted)
                    .align(rune::Align::Center)
                    .wrap(),
            );
        return card(k).key("retirement/ask").padding(32.0).items_center().child(ask);
    };
    // The age the plan really retires the first person at: the one asked for, or their age
    // now when that has passed (the engine retires them at once; nobody retires in the past).
    let age_now = r.people.first().map(|p| (s.today.year() - p.born).max(0) as u32).unwrap_or(0);
    let typed_age = r.people.first().map(|p| p.retire_age).unwrap_or(0);
    // (One person. With two the ages move together and the lines stay as they were.)
    let single = r.people.len() == 1;
    let asked_age = if single { typed_age.max(age_now) } else { typed_age };
    let passed = (single && typed_age < age_now).then(|| format!("The age to retire at, {typed_age}, has passed, so the test retires you now"));
    let asked = &a.asked;
    let (verdict, ink) = match asked.runs_out_at {
        // Retiring at or past the age the money has to last to: no retired year to test.
        _ if !asked.tested() => (format!("Nothing to test: retiring {} leaves no retired year before {}", ages_words(s, 0), r.end_age), k.c.warning.fg),
        None => (format!("Yes: retiring {} works", ages_words(s, 0)), gain(k)),
        Some(age) => (format!("Not {}: the money runs out when you are {age}", ages_words(s, 0)), k.c.warning.fg),
    };
    // The search's ages are the first person's; `ages_words` shifts from the ages typed.
    let shift = |e: u32| e as i32 - typed_age as i32;
    let earliest = match a.earliest {
        Some(e) if e < asked_age => {
            let n = asked_age - e;
            format!("You could retire {n} year{} earlier: {} is the earliest at which the money lasts until {}.", if n == 1 { "" } else { "s" }, ages_words(s, shift(e)), r.end_age)
        }
        // Retiring now: there is no "a year sooner", and no later age to offer against it.
        Some(e) if single && e == asked_age && asked_age == age_now => "Now is the earliest there is.".to_owned(),
        Some(e) if e == asked_age => format!("That is also the earliest: a year sooner and the money doesn't last until {}.", r.end_age),
        Some(e) => {
            let n = e - asked_age;
            format!("The earliest that works is {n} year{} later, {}.", if n == 1 { "" } else { "s" }, ages_words(s, shift(e)))
        }
        None => format!("No retirement age up to {} makes the money last: spend less, save more, or add other income.", r.end_age),
    };
    let earliest = match passed {
        Some(passed) => format!("{passed}. {earliest}"),
        None => earliest,
    };
    let fp = a.four_percent;
    let rule = format!(
        "The 4% rule, as a cross-check: 25 times a year's spending is {}, and you would have {} then. {} It knows nothing of taxes, other income or how long the money must last.",
        fp.needs.format_whole(sym),
        fp.has.format_whole(sym),
        match (fp.enough(), asked.lasts()) {
            _ if !asked.tested() => "Year by year there was nothing to compare it with.",
            (true, true) => "It agrees: enough.",
            (false, false) => "It agrees: not enough.",
            (true, false) => "It says enough, but year by year the money runs out.",
            (false, true) => "It says not enough, but year by year the money lasts.",
        }
    );
    let figure = |label: String, m: Money, key: &str| {
        col()
            .key(key.to_owned())
            .gap(1.0)
            .label(format!("{label}: {}", m.format(sym)))
            .child(MoneyText::new(m, sym).whole().compact_if_huge().style(tabular(k.ty.ui_medium)).align_start().build(k))
            .child(text(label).font(k.ty.small).color(k.c.text_muted).single_line())
    };
    let retire_year = s.today.year() + asked.years_to_retire as i32;
    let head = col()
        .gap(6.0)
        .child(text(verdict.clone()).font(rune::TextStyle { size: 22.0, line_height: 28.0, ..HEADLINE }).color(ink).wrap().key("retirement/verdict").role("status"))
        .child(text(earliest).font(k.ty.ui).color(k.c.text_base).wrap().key("retirement/earliest"))
        .child(
            row()
                .gap(28.0)
                .pt(6.0)
                .flex_wrap()
                .child(figure(format!("saved by {retire_year}, in today's money"), asked.at_retirement, "retirement/at-retirement"))
                // With no retired year tested there is no "left at the end age": the rows
                // stop at the retirement age, which is past it.
                .children(asked.tested().then(|| figure(format!("left at {}", r.end_age), asked.left(), "retirement/left"))),
        );
    // Savings at the start of each year, in today's money; the retirement year is marked.
    let rows = &asked.rows;
    let n = rows.len();
    let stride = [1usize, 2, 5, 10].into_iter().find(|x| n / x <= 7).unwrap_or(10);
    let chart = Plot::new("retirement/chart", sym)
        .label("Savings each year, in today's money")
        .labels(rows.iter().map(|y| format!("{}, age {}", y.year, y.ages.first().copied().unwrap_or(0))))
        .line("Savings", rows.iter().map(|y| y.start).collect(), book_ink(k, s.book_color()))
        .include_zero()
        .marks([(asked.years_to_retire as usize).min(n.saturating_sub(1))])
        .x_labels((0..n).filter(|i| i % stride == 0).map(|i| (i, format!("{}", rows[i].ages.first().copied().unwrap_or(0)))))
        .height(190.0)
        .hovered(s.retirement.hover)
        .on_hover(|s: &mut App, i| s.retirement.hover = i)
        .build(k);
    card(k)
        .key("retirement/result")
        .padding(20.0)
        .gap(14.0)
        .child(head)
        .child(col().w_full().gap(2.0).child(chart).child(text("Your age along the bottom; the ring marks retirement.").font(k.ty.small).color(k.c.text_muted)))
        .child(text(rule).font(k.ty.ui).color(k.c.text_muted).wrap().key("retirement/four-percent"))
}

impl App {
    /// Drops the drafts of fields that no longer exist (a second person removed).
    pub(crate) fn retirement_tidy(&mut self) {
        let people = self.data.retire.people.len();
        self.retirement.cells.retain(|(i, _)| !matches!(i, Input::Age(n) | Input::RetireAge(n) if *n >= people.max(1)));
    }
}
