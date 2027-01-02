//! Scenes for Recurring bills › Subscriptions (`--scene <name>`, issue #36). Made-up payees.

use super::View;
use super::subscription_actions::{Listed, Page};
use crate::app::{App, Route, Scene};
use crate::model::expenses::BillInput;
use crate::model::subscriptions::{Stage, Step};
use crate::model::{Data, Date, Money, SubscriptionId, currency::Currency, household};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(crate::model::demo::today)
}

fn add(d: &mut Data, category: &str, payee: &str, date: Date, cents: i64) {
    let category = d.categories.iter().find(|c| c.name == category).map(|c| c.id).unwrap_or_default();
    d.add_bill(BillInput { date, category, amount: Money::from_cents(cents), payee: payee.into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
}

/// The household, with StreamFlix $2.00 dearer since July and two payees that may be
/// subscriptions. Nothing confirmed.
fn bills() -> Data {
    let mut d = household::household();
    let july = on(2026, 7, 1);
    d.bills.iter_mut().filter(|b| b.payee == "StreamFlix" && b.date < july).for_each(|b| b.amount = Money::from_cents(1_349));
    for m in 9..=11 {
        add(&mut d, "Other", "Book Corner", on(2026, m, 8), 899);
    }
    for y in [2025, 2026] {
        add(&mut d, "Subscriptions", "Photo Vault", on(y, 10, 24), 3_999);
    }
    d
}

const CONFIRMED: [&str; 5] = ["StreamFlix", "Cloud Storage", "Tunes", "Peak Fitness", "Fiberlink"];

fn settle(d: &mut Data, payee: &str, stage: Stage) -> Option<SubscriptionId> {
    let t = d.subscription_report(crate::model::demo::today()).possible.into_iter().find(|t| t.payee == payee)?;
    Some(d.add_subscription(&t.payee, t.every, t.charges.iter().map(|c| c.bill).collect(), stage))
}

/// The mockup's page: five confirmed, two that may be.
fn designed() -> Data {
    let mut d = bills();
    for payee in CONFIRMED {
        settle(&mut d, payee, Stage::Active);
    }
    for payee in ["Maple Ridge HOA", "Homestead Mutual", "Roadway Insurance", "Waste Services"] {
        settle(&mut d, payee, Stage::Dismissed);
    }
    d
}

fn show(s: &mut App, d: Data) {
    *s = App::scene(d, Route::Expenses);
    s.set_expenses_view(View::Recurring);
    s.set_recurring_page(Page::Subscriptions);
    s.expenses.subscriptions.chosen = id(s, "StreamFlix");
}

fn id(s: &App, payee: &str) -> Option<SubscriptionId> {
    s.data.subscriptions.iter().find(|x| x.payee == payee).map(|x| x.id)
}

fn step(s: &mut App, payee: &str, step: Step) {
    if let Some(id) = id(s, payee) {
        s.edit(|d| d.step_subscription(id, step, crate::model::demo::today()));
    }
}

fn with(s: &mut App, payee: &str, f: fn(&mut App, SubscriptionId)) {
    if let Some(id) = id(s, payee) {
        s.expenses.subscriptions.chosen = Some(id);
        f(s, id);
    }
}

fn review(s: &mut App, payee: &str) {
    if let Some(bill) = s.subscriptions().possible.iter().find(|t| t.payee == payee).and_then(|t| t.last().map(|c| c.bill)) {
        s.expenses.subscriptions.dialog = Some(super::subscription_actions::Dialog::Review(bill));
    }
}

/// StreamFlix paused to March 1, with a bill dated since.
fn paused(s: &mut App, charged: bool) {
    show(s, designed());
    if let Some(id) = id(s, "StreamFlix") {
        s.edit(|d| {
            d.step_subscription(id, Step::Pause { until: on(2027, 3, 1) }, on(2026, 11, 10));
            if !charged {
                d.bills.retain(|b| b.payee != "StreamFlix" || b.date < on(2026, 11, 10));
            }
        });
    }
}

/// Tunes ended in September and charged in October and November; Peak Fitness just ended.
fn archived(s: &mut App) {
    show(s, designed());
    step(s, "Tunes", Step::Archive { ended: on(2026, 9, 19) });
    step(s, "Peak Fitness", Step::Archive { ended: on(2026, 11, 1) });
    s.expenses.subscriptions.listed = Listed::Archived;
    s.expenses.subscriptions.chosen = id(s, "Tunes");
}

fn long(s: &mut App) {
    let mut d = designed();
    if let Some(c) = Currency::by_code("CHF") {
        d.set_currency(c);
    }
    let longer = |p: &mut String| *p = format!("{p} International Regional Streaming & Entertainment Collective");
    d.bills.iter_mut().filter(|b| !b.payee.is_empty()).for_each(|b| {
        longer(&mut b.payee);
        b.amount = Money::from_cents(b.amount.cents() * 12_037);
    });
    d.subscriptions.iter_mut().for_each(|x| longer(&mut x.payee));
    show(s, d);
    s.expenses.subscriptions.chosen = None;
}

pub const SCENES: &[Scene] = &[
    ("expenses-subscriptions", |s| show(s, designed())),
    ("expenses-subscriptions-first", |s| show(s, bills())),
    ("expenses-subscriptions-mixed", |s| {
        let mut d = designed();
        for payee in ["Photo Vault", "Book Corner"] {
            settle(&mut d, payee, Stage::Active);
        }
        show(s, d);
        s.expenses.subscriptions.chosen = id(s, "Photo Vault");
    }),
    ("expenses-subscriptions-hidden", |s| {
        show(s, designed());
        s.hide_amounts = true;
    }),
    ("expenses-subscriptions-paused", |s| paused(s, false)),
    ("expenses-subscriptions-paused-charged", |s| paused(s, true)),
    ("expenses-subscriptions-archived", archived),
    ("expenses-subscriptions-archived-hidden", |s| {
        archived(s);
        s.hide_amounts = true;
    }),
    ("expenses-subscriptions-archived-only", |s| {
        let mut d = designed();
        d.bills.retain(|b| b.payee == "Tunes");
        d.subscriptions.retain(|x| x.payee == "Tunes");
        show(s, d);
        step(s, "Tunes", Step::Archive { ended: on(2026, 11, 19) });
    }),
    ("expenses-subscriptions-archived-possible", |s| {
        let mut d = bills();
        settle(&mut d, "StreamFlix", Stage::Active);
        show(s, d);
        step(s, "StreamFlix", Step::Archive { ended: on(2026, 11, 14) });
    }),
    ("expenses-subscriptions-stopped", |s| {
        let mut d = designed();
        d.bills.retain(|b| b.payee != "Tunes" || b.date < on(2026, 7, 1));
        show(s, d);
        s.expenses.subscriptions.chosen = id(s, "Tunes");
    }),
    ("expenses-subscriptions-dismissed", |s| {
        show(s, designed());
        s.expenses.subscriptions.listed = Listed::Dismissed;
    }),
    ("expenses-subscriptions-confirmed", |s| {
        show(s, designed());
        review(s, "Book Corner");
        if let Some(super::subscription_actions::Dialog::Review(bill)) = s.expenses.subscriptions.dialog {
            s.settle_suggestion(bill, Stage::Active);
        }
    }),
    ("expenses-subscriptions-review", |s| {
        show(s, bills());
        review(s, "StreamFlix");
    }),
    ("expenses-subscriptions-bills", |s| {
        archived(s);
        with(s, "Tunes", |s, id| s.expenses.subscriptions.dialog = Some(super::subscription_actions::Dialog::Bills(id)));
    }),
    ("expenses-subscriptions-pause", |s| {
        show(s, designed());
        with(s, "Fiberlink", App::open_pause);
    }),
    ("expenses-subscriptions-pause-date", |s| {
        paused(s, false);
        with(s, "StreamFlix", App::open_pause);
    }),
    ("expenses-subscriptions-archive", |s| {
        show(s, designed());
        with(s, "Fiberlink", App::open_archive);
    }),
    ("expenses-subscriptions-reminder", |s| {
        show(s, designed());
        with(s, "StreamFlix", |s, id| s.open_subscription_reminder(id, &mut rune::Tx::default()));
    }),
    ("expenses-subscriptions-paused-reminder", |s| {
        show(s, designed());
        step(s, "Fiberlink", Step::Pause { until: on(2027, 3, 1) });
        s.set_recurring_page(Page::Reminders);
        s.expenses.reminder_filter = super::recurring::Filter::All;
    }),
    ("expenses-subscriptions-edit-reminder", |s| {
        show(s, designed());
        step(s, "Fiberlink", Step::Pause { until: on(2027, 3, 1) });
        if let Some(r) = id(s, "Fiberlink").and_then(|id| s.data.subscription(id)).and_then(|x| x.reminder) {
            s.open_edit_reminder(r, &mut rune::Tx::default());
        }
    }),
    ("expenses-subscriptions-reminder-leaves", |s| {
        show(s, designed());
        if let Some(r) = id(s, "Fiberlink").and_then(|id| s.data.subscription(id)).and_then(|x| x.reminder) {
            s.open_edit_reminder(r, &mut rune::Tx::default());
        }
        if let Some(f) = &mut s.expenses.reminder_form {
            f.payee = crate::ui::TextDraft::new("Gigawire");
        }
    }),
    ("expenses-subscriptions-long", long),
    ("expenses-subscriptions-newer", |s| {
        let mut d = designed();
        d.level = crate::model::LEVEL + 1;
        show(s, d);
    }),
    ("expenses-subscriptions-nothing", |s| {
        let mut d = Data::new_file();
        for (m, dd, cents) in [(9, 3, 8_412), (10, 17, 12_960), (11, 6, 4_725)] {
            add(&mut d, "Groceries", "Fresh Market", on(2026, m, dd), cents);
        }
        show(s, d);
    }),
    ("expenses-subscriptions-empty", |s| show(s, Data::new_file())),
];
