//! Life events' scenes: the designed household with issue #22's three events, and the view's
//! other states.

use super::View;
use super::life::Shows;
use crate::app::{App, Route, Scene};
use crate::model::household::{household, with_life_events};
use crate::model::life_events::{EventInput, Flow, When};
use crate::model::{AccountId, Data, Money, MAX_CENTS};
use crate::ui::{AmountDraft, TextDraft};

fn life(s: &mut App) {
    open(s, with_life_events(household()));
}

fn open(s: &mut App, d: Data) {
    *s = App::scene(d, Route::Projections);
    s.projections.view = View::Life;
}

fn account(d: &Data, name: &str) -> Option<AccountId> {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id)
}

fn add(d: &mut Data, name: &str, on: &str, flow: Flow, cents: i64, when: When) {
    let account = account(d, on);
    d.add_life_event(&EventInput { name: name.into(), account, flow, amount: Some(Money::from_cents(cents)), when });
}

pub const SCENES: &[Scene] = &[
    ("projections-life", life),
    ("projections-life-net-worth", |s| {
        life(s);
        s.projections.life.shows = Shows::NetWorth;
    }),
    ("projections-life-hover", |s| {
        life(s);
        s.projections.hover = Some(18);
    }),
    ("projections-life-today", |s| {
        life(s);
        s.set_todays_money(true);
    }),
    ("projections-life-empty", |s| open(s, household())),
    ("projections-life-no-snapshot", |s| {
        let mut d = with_life_events(household());
        d.snapshots.clear();
        open(s, d);
    }),
    ("projections-life-off", |s| {
        life(s);
        s.data.life_events.iter_mut().for_each(|e| e.on = false);
    }),
    // Every reason an event, or part of one, doesn't count.
    ("projections-life-not-counted", |s| {
        let mut d = household();
        let fund = d.add_account("Car fund", crate::model::AccountCategory::Cash);
        let old = d.add_account("Credit union savings", crate::model::AccountCategory::Cash);
        add(&mut d, "New laptop", "Everyday Checking", Flow::Withdrawal, 180_000, When::Once((2026, 11)));
        add(&mut d, "Course fees", "High-Yield Savings", Flow::Withdrawal, 42_550, When::Between { first: (2026, 9), last: (2027, 5) });
        add(&mut d, "Save for a car", "Car fund", Flow::Deposit, 30_000, When::From((2027, 2)));
        add(&mut d, "Old savings plan", "Credit union savings", Flow::Deposit, 10_000, When::From((2027, 3)));
        add(&mut d, "Rent out a room", "Everyday Checking", Flow::Deposit, 65_000, When::Between { first: (2035, 1), last: (2038, 12) });
        add(&mut d, "New roof", "High-Yield Savings", Flow::Withdrawal, 1_400_000, When::Once((2041, 6)));
        d.set_archived(old, true);
        if let Some(e) = d.life_events.last_mut() { e.on = false; }
        add(&mut d, "Wedding", "Car fund", Flow::Withdrawal, 900_000, When::Once((2029, 6)));
        if let Some(e) = d.life_events.last_mut() { e.account = AccountId(fund.0 + 1_000_000); }
        open(s, d);
    }),
    ("projections-life-short", |s| {
        let mut d = with_life_events(household());
        add(&mut d, "Help with a deposit", "High-Yield Savings", Flow::Withdrawal, 6_000_000, When::Once((2029, 9)));
        add(&mut d, "Start a business", "Everyday Checking", Flow::Withdrawal, 350_000, When::Between { first: (2028, 2), last: (2028, 12) });
        open(s, d);
    }),
    ("projections-life-debts", |s| {
        let mut d = household();
        add(&mut d, "Bonus to the car loan", "Auto Loan", Flow::Deposit, 500_000, When::Once((2027, 4)));
        add(&mut d, "Pay more on the car", "Auto Loan", Flow::Deposit, 15_000, When::From((2027, 6)));
        add(&mut d, "New boiler on the card", "Visa Signature", Flow::Withdrawal, 420_000, When::Once((2028, 1)));
        add(&mut d, "Extra on the mortgage", "Mortgage", Flow::Deposit, 25_000, When::Between { first: (2028, 1), last: (2032, 12) });
        open(s, d);
    }),
    // Thirty events, some in one month, most of them in the same few years.
    ("projections-life-many", |s| {
        let mut d = with_life_events(household());
        for i in 0..27_u32 {
            let month = (2027 + (i / 7) as i32, 1 + (i * 5) % 12);
            add(&mut d, &format!("Trip {}", i + 1), "Everyday Checking", Flow::Withdrawal, 20_000 + i64::from(i) * 1_550, When::Once(month));
        }
        d.life_events.iter_mut().step_by(6).for_each(|e| e.on = false);
        open(s, d);
    }),
    ("projections-life-extreme", |s| {
        let mut d = with_life_events(household());
        for a in &mut d.accounts { a.name = format!("{} held jointly at the bank on the corner", a.name); }
        for sc in &mut d.scenarios { sc.name = format!("{} until the children leave home", sc.name).chars().take(40).collect(); }
        for (e, cents) in d.life_events.iter_mut().zip([98_765_432_178, 12_345_678_912, MAX_CENTS]) {
            e.name = format!("{} and whatever else it needs", e.name).chars().take(40).collect();
            e.amount = Money::from_cents(cents);
        }
        open(s, d);
    }),
    ("projections-life-add", |s| {
        open(s, household());
        s.open_event_form(None);
        let savings = account(&s.data, "High-Yield Savings");
        if let Some(f) = &mut s.projections.life.form {
            f.name = TextDraft::new("Take six months off");
            f.account = savings;
            f.amount = AmountDraft::with_text("4000");
            f.repeat = super::life_form::Repeat::MonthlyUntil;
            (f.first, f.last) = (Some((2031, 7)), Some((2031, 12)));
        }
    }),
    ("projections-life-invalid", |s| {
        open(s, household());
        s.open_event_form(None);
        if let Some(f) = &mut s.projections.life.form {
            f.amount = AmountDraft::with_text("lots");
            f.repeat = super::life_form::Repeat::MonthlyUntil;
        }
        s.save_event_form();
    }),
    ("projections-life-month", |s| {
        life(s);
        s.open_event_form(s.data.life_events.first().map(|e| e.id));
        if let Some(f) = &mut s.projections.life.form { f.month = Some((super::life_form::End::First, (2028, 5))); }
    }),
    ("projections-life-edit-debt", |s| {
        let mut d = household();
        add(&mut d, "Pay more on the car", "Auto Loan", Flow::Deposit, 15_000, When::From((2027, 6)));
        open(s, d);
        s.open_event_form(s.data.life_events.first().map(|e| e.id));
    }),
    ("projections-life-delete", |s| {
        life(s);
        s.projections.life.deleting = s.data.life_events.first().map(|e| e.id);
    }),
];
