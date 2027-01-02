//! Scenes of the monthly review, and the books behind them (the tests use the same ones). The
//! household's October is the month it opens on.

use rune::TextEdit;

use super::review_actions::{At, NoteDraft};
use crate::app::{App, Route, Scene};
use crate::model::csv_import::{AccountLayout, BuiltinLayout, FileInput, ParsedRow, SourceKind, StatementKind};
use crate::model::household::{household, with_goals, with_paid_in, without_bills};
use crate::model::income::ReceiptInput;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{AccountCategory, Balance, Data, Date, Money, demo};

const NOTE: &str = "Kept up the monthly deposits even with markets down.\nCheck the new home insurance quote in November.";

fn on(m: u32, d: u32) -> Date {
    Date::new(2026, m, d).unwrap_or_else(demo::today)
}

/// The review of `data`, on the month it opens on.
pub fn review(data: Data) -> App {
    let mut app = App::scene(data, Route::Overview);
    app.overview.review.at = At::Open;
    app.recompute_import_draft();
    app
}

pub const SCENES: &[Scene] = &[
    ("overview-review", |s| *s = review(noted())),
    ("overview-review-finished", |s| {
        let mut d = noted();
        d.set_review_finished(on(10, 1), Some(on(11, 3)));
        *s = review(d);
    }),
    ("overview-review-unfinished", |s| *s = review(unfinished())),
    ("overview-review-current", |s| {
        *s = review(full());
        s.overview.review.month = Some(on(11, 1));
    }),
    ("overview-review-new-book", |s| *s = review(Data::new_file())),
    ("overview-review-quiet", |s| *s = review(quiet())),
    ("overview-review-no-income", |s| {
        let mut d = with_paid_in(household());
        d.receipts.clear();
        *s = review(d);
    }),
    ("overview-review-one-snapshot", |s| *s = review(super::scenes::one_snapshot())),
    ("overview-review-no-snapshot", |s| {
        let mut d = household();
        d.snapshots.clear();
        *s = review(d);
    }),
    ("overview-review-apart", |s| *s = review(recorded_on([on(9, 12), on(11, 20)]))),
    ("overview-review-mid-month", |s| *s = review(recorded_on([on(10, 15), on(11, 15)]))),
    ("overview-review-note", |s| {
        *s = review(full());
        let mut edit = TextEdit::new(NOTE);
        edit.set_caret(NOTE.len());
        edit.focused = true;
        s.overview.review.note = Some(NoteDraft { month: on(10, 1), edit });
    }),
    ("overview-review-long", |s| *s = review(long())),
    ("overview-review-balances", |s| {
        *s = review(unfinished());
        s.open_past_balances(on(11, 1));
    }),
    ("overview-review-away", |s| {
        *s = review(full());
        s.navigate(Route::CashFlow);
        s.show_receipts_for(s.data.month_review(on(10, 1), s.today).period);
        s.cashflow.view = crate::cashflow::View::Months;
        s.overview.review.at = At::Away;
    }),
    ("overview-review-away-import", |s| {
        *s = review(unfinished());
        s.open_import_from_goto();
        s.overview.review.at = At::Away;
    }),
    ("overview-review-away-expenses", |s| {
        *s = review(full());
        s.navigate(Route::Expenses);
        s.start_drill(None, s.data.month_review(on(10, 1), s.today).period);
        s.expenses.view = crate::expenses::View::WhatChanged;
        s.overview.review.at = At::Away;
    }),
];

/// The household with its goals, and what was paid in through October.
pub fn full() -> Data {
    with_goals(with_paid_in(household()))
}

fn noted() -> Data {
    let mut d = full();
    d.set_review_note(on(10, 1), NOTE);
    d
}

/// October with one of everything open: a CSV draft, two reminders, a loan payment, a scheduled
/// payment that may already be recorded, and no balances at its end.
pub fn unfinished() -> Data {
    let mut d = without_bills(full(), &[("EdLoan Services", on(10, 15))]);
    d.snapshots.retain(|s| s.date < on(10, 2));
    d.prune_paid_in();
    for (payee, day) in [("Municipal Water", 20), ("Fiberlink", 3)] {
        d.reminders.iter_mut().filter(|r| r.payee == payee).for_each(|r| r.anchor = on(10, day));
    }
    d.add_income_schedule(ScheduleInput {
        source: "Sam".into(), amount: Money::from_cents(436_583), cadence: Cadence::Monthly { last_day: true }, first_date: on(10, 31), end_date: None, pay_link: None,
    });
    d.process_due_schedules(demo::today());
    let account = d.add_source_account("Visa Signature", SourceKind::CreditCard, None, Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)));
    let row = |line: usize, date: Date, payee: &str, cents: i64| ParsedRow {
        line, date, payee: payee.into(), original_description: payee.to_uppercase(), amount: Money::from_cents(cents), bank_category: None, statement_kind: StatementKind::Unknown,
    };
    let rows = vec![
        row(2, on(9, 29), "Corner Bakery", 1_240), row(3, on(10, 6), "Garden Centre", 8_615), row(4, on(10, 11), "Corner Bakery", 965),
        row(5, on(10, 22), "City Theatre", 5_400), row(6, on(11, 2), "Garden Centre", 2_310),
    ];
    d.start_or_add_import_draft(vec![FileInput { name: "statement.csv".into(), source_account: account, rows, errors: Vec::new() }], demo::today());
    d
}

/// A few bills and balances at both ends, and nothing else.
fn quiet() -> Data {
    let mut d = super::scenes::no_extras();
    d.bills.iter_mut().for_each(|b| b.debt = None);
    for a in d.accounts.iter().map(|a| (a.id, a.category)).collect::<Vec<_>>() {
        if matches!(a.1, AccountCategory::Mortgage | AccountCategory::Loan) {
            d.snapshots.iter_mut().for_each(|s| s.balances.retain(|b| b.account != a.0));
            d.accounts.retain(|x| x.id != a.0);
        }
    }
    d
}

/// The household's balances from Sep 1 and Nov 1, as if they had been recorded on `dates`.
fn recorded_on(dates: [Date; 2]) -> Data {
    let mut d = full();
    d.paid_in.clear();
    d.snapshots.retain(|s| [on(9, 1), on(11, 1)].contains(&s.date));
    for (s, date) in d.snapshots.iter_mut().zip(dates) { s.date = date; }
    d
}

/// Long names, and amounts of eight and nine digits in francs.
fn long() -> Data {
    let mut d = unfinished();
    if let Some(c) = crate::model::currency::CURRENCIES.iter().find(|c| c.code == "CHF") { d.set_currency(c); }
    let longer = |s: &mut String| *s = format!("{s} of the long and winding kind, Llanfairpwllgwyngyllgogerychwyrndrobwll");
    d.accounts.iter_mut().for_each(|a| longer(&mut a.name));
    d.reminders.iter_mut().for_each(|r| longer(&mut r.payee));
    d.goals.iter_mut().for_each(|g| longer(&mut g.name));
    d.receipts.iter_mut().for_each(|r| { longer(&mut r.source); r.amount = Money::from_cents(r.amount.cents() * 2_311); });
    d.bills.iter_mut().for_each(|b| b.amount = Money::from_cents(b.amount.cents() * 2_013));
    d.add_receipt(ReceiptInput { date: on(10, 9), amount: Money::from_cents(7), source: "Interest".into(), note: String::new() });
    d.reminders.iter_mut().filter(|r| r.debt.is_some()).for_each(|r| r.debt = None);
    d.bills.iter_mut().for_each(|b| b.debt = None);
    let balances = d.snapshots.last().map(|s| s.balances.clone()).unwrap_or_default();
    let held = balances.into_iter().map(|b| Balance { amount: Money::from_cents(b.amount.cents() * 311), ..b }).collect();
    d.upsert_snapshot(on(11, 1), "", held);
    d.set_review_note(on(10, 1), &"Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft ".repeat(5));
    d
}
