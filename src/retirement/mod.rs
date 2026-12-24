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
mod result;
mod timeline;
mod lists;
#[cfg(test)]
mod tests;

use rune::{Cx, El, Tx, col, icon, row, text};
use rune_kit::{Kit, SelectState};

pub use inputs::{Cell, Input};
pub use lists::IncomeForm;

use crate::app::{App, Route, Scene};
use crate::model::{Data, Money, demo};
use crate::ui::{EmptyState, Screen, TopBar, buttons, icons, page};

/// Retirement's transient view state.
#[derive(Default)]
pub struct Ui {
    /// A valid edit affects the answer before it affects the book.
    preview: Option<(Input, crate::model::retire::Retirement)>,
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
    ("retirement-partner-past", |s| {
        // Your partner is 67 with "retire at 65" still typed: retired now, and it bounds
        // nothing; the earliest you could retire is said, and Try sets exactly that.
        scene(s);
        let year = s.today.year();
        s.data.retire.people = vec![
            crate::model::retire::Retiree { name: String::new(), born: year - 56, retire_age: 65 },
            crate::model::retire::Retiree { name: String::new(), born: year - 67, retire_age: 65 },
        ];
        s.data.retire.monthly_spend = crate::model::Money::from_units(4_000);
    }),
    ("retirement-partner-past-later", |s| {
        // The same couple with too little for 65: the earliest is later, and your partner,
        // already retired, stays retired now (Try sets your age and theirs at 67).
        scene(s);
        let year = s.today.year();
        s.data.retire.people = vec![
            crate::model::retire::Retiree { name: String::new(), born: year - 56, retire_age: 65 },
            crate::model::retire::Retiree { name: String::new(), born: year - 67, retire_age: 65 },
        ];
        s.data.retire.monthly_spend = crate::model::Money::from_units(9_000);
    }),
    ("retirement-partner-at-age", |s| {
        // You are 65 with 65 typed, your partner 60 with 65 typed: your partner could retire
        // now, and you being exactly at your age doesn't hold that back (Try 65 & 60).
        scene(s);
        let year = s.today.year();
        s.data.retire.people = vec![
            crate::model::retire::Retiree { name: String::new(), born: year - 65, retire_age: 65 },
            crate::model::retire::Retiree { name: String::new(), born: year - 60, retire_age: 65 },
        ];
        s.data.retire.monthly_spend = crate::model::Money::from_units(2_000);
    }),
    ("retirement-income", |s| {
        scene(s);
        s.open_add_income();
        if let Some(f) = &mut s.retirement.income_form {
            f.name.set_text("Pension");
            f.monthly.set_text("850");
            f.from.set_text("65");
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
    let layout = crate::ui::Layout::new(s, cx);
    let mut bar = TopBar::new("Retirement").subtitle("Plan estimate");
    if s.data.accounts.iter().all(|a| a.is_liability()) {
        let empty = EmptyState::new(
            "No accounts to retire on",
            "The test starts from this book's accounts: what is in them now, and how the scenario you pick grows them. Add your accounts and record their balances on Net worth, then come back.",
        )
        .icon(&icons::RETIRE)
        .action("retirement/start", "Add account", crate::menu::add_account)
        .build(k);
        return bar.over(page(k, layout, "retirement", [empty]));
    }
    let width = layout.width;
    let answer = match &s.retirement.preview {
        Some((_, r)) => r.is_ready().then(|| crate::model::retire::answer(r, &s.data.retirement_pots(), s.today.year())),
        None => s.data.retirement_answer(s.today),
    };
    if answer.is_some() {
        let annual = buttons::secondary("Year by year").icon(&icons::CALENDAR)
            .on_press(|_: &mut App, tx: &mut Tx| jump(tx, "retirement/years-head"))
            .build(k).key("retirement/show-years");
        bar = bar.action(annual);
    }
    let add = buttons::primary("Add income").icon(&icons::PLUS)
        .on_press(|s: &mut App, _: &mut Tx| s.open_add_income())
        .build(k).key("retirement/add-income");
    let form = inputs::card(s, k, layer);
    let wide = width >= 793.0;
    let plan_w = layout.size(274.0, 396.0);
    let body_w = if wide { width - plan_w - 31.0 } else { width };
    let result = result::build(s, k, answer.as_ref(), body_w, !wide, layout);
    let top = if wide {
        row().key("retirement/top").w_full().gap(31.0).items_start()
            .child(form.w(plan_w)).child(result.grow(1.0).w(0.0).min_w(0.0))
    } else {
        col().key("retirement/top").w_full().gap(17.0).child(result).child(form.w_full())
    };
    let info = row().w_full().gap(6.0).items_start()
        .child(icon(&icons::INFO, 14.0).color(k.c.icon_muted).mt(1.0))
        .child(text("For planning only. This estimate uses the growth, tax and spending assumptions you enter.")
            .font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0));
    let result = col().w_full().gap(12.0).child(top).child(info);
    if layout.expansive() {
        let left_w = ((width - layout.gap()) * 0.49).floor();
        let left = col().gap(layout.gap()).child(lists::accounts(s, k, left_w, layout))
            .child(lists::incomes(s, k, left_w, layout)).child(lists::assumptions(s, k, answer.as_ref()));
        let lower = match &answer {
            Some(a) => layout.columns(left, left_w, lists::years(s, k, a, width - left_w - layout.gap())),
            None => left.w_full().max_w(crate::ui::layout::LIST_MAX),
        };
        return bar.action(add).over(layout.page(k, "retirement", layout.gap(), [result, lower]));
    }
    let mut sections = vec![result];
    if layout.wide() {
        let left = (width * 0.63).round();
        sections.push(layout.columns(lists::accounts(s, k, left, layout), left, lists::incomes(s, k, width - left - layout.gap(), layout)));
    } else {
        sections.extend([lists::accounts(s, k, width, layout), lists::incomes(s, k, width, layout)]);
    }
    if let Some(a) = &answer {
        sections.push(lists::years(s, k, a, width));
    }
    sections.push(lists::assumptions(s, k, answer.as_ref()));
    bar.action(add).over(layout.page(k, "retirement", layout.gap(), sections))
}

fn jump(tx: &mut Tx, key: &'static str) {
    tx.scroll_center_in_instant("retirement/page", key);
    tx.focus(key, true);
}

impl App {
    /// Drops the drafts of fields that no longer exist (a second person removed).
    pub(crate) fn retirement_tidy(&mut self) {
        let people = self.data.retire.people.len();
        self.retirement.cells.retain(|(i, _)| !matches!(i, Input::Age(n) | Input::RetireAge(n) if *n >= people.max(1)));
    }
}

impl Ui {
    /// Retirement's income dialog is open.
    pub fn dialog_open(&self) -> bool {
        self.income_form.is_some()
    }
}
