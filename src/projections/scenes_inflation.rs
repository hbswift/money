//! B5's scenes: Projections in today's money (windows 36–40 and the chapter's other states),
//! all from the designed household (Home, Nov 20, 2026).

use rune::TextEdit;

use super::View;
use crate::app::{App, Route, Scene};
use crate::model::household::household;
use crate::model::{AccountCategory, Date, Money};

fn home(s: &mut App) {
    *s = App::scene(household(), Route::Projections);
}

fn on(s: &mut App) {
    home(s);
    s.set_todays_money(true);
}

fn invest(s: &mut App) {
    on(s);
    s.projections.view = View::Invest;
    s.data.invest.amount = Money::from_cents(150_000);
}

fn select(s: &mut App, name: &str) {
    if let Some(id) = s.data.scenarios.iter().find(|x| x.name == name).map(|x| x.id) {
        s.select_scenario(id);
    }
}

pub const SCENES: &[Scene] = &[
    ("projections-inflation", on),
    ("projections-inflation-off", home),
    ("projections-inflation-rate", |s| {
        on(s);
        s.open_inflation_rate();
        if let Some(r) = &mut s.projections.rate {
            r.follow = false;
            r.edit = TextEdit::new("2.5");
            r.edit.focused = true;
        }
    }),
    ("projections-invest-inflation", invest),
    ("projections-inflation-empty", |s| {
        let mut d = household();
        d.snapshots.clear();
        *s = App::scene(d, Route::Projections);
        s.set_todays_money(true);
    }),
    ("projections-inflation-custom", |s| {
        on(s);
        s.data.inflation.custom_bp = Some(250);
    }),
    ("projections-inflation-retirement", |s| {
        on(s);
        s.data.retire.inflation_bp = 400;
    }),
    ("projections-inflation-invalid", |s| {
        on(s);
        s.open_inflation_rate();
        if let Some(r) = &mut s.projections.rate {
            r.follow = false;
            r.edit = TextEdit::new("20.01");
            r.edit.focused = true;
        }
        s.apply_inflation_rate();
    }),
    ("projections-inflation-zero", |s| {
        on(s);
        s.data.inflation.custom_bp = Some(0);
    }),
    ("projections-inflation-negative-worth", |s| {
        let mut d = household();
        let loan = d.add_account("Business loan", AccountCategory::Loan);
        if let Some(day) = d.latest_snapshot().map(|x| x.date) {
            d.record_balance(day, loan, Money::from_units(900_000));
        }
        *s = App::scene(d, Route::Projections);
        s.set_todays_money(true);
    }),
    ("projections-inflation-archived", |s| {
        let mut d = crate::model::demo_more::overpaid();
        let old = d.accounts.iter().find(|a| a.archived).map(|a| a.id);
        if let (Some(id), Some(last)) = (old, d.latest_snapshot().map(|x| x.date)) {
            d.record_balance(last, id, Money::from_cents(100_000));
        }
        *s = App::scene(d, Route::Projections);
        s.set_todays_money(true);
    }),
    ("projections-inflation-stale", |s| {
        let mut d = household();
        if let Some(last) = d.snapshots.last_mut() {
            last.date = Date::new(2026, 8, 1).unwrap_or(last.date);
        }
        d.snapshots.retain(|x| x.date <= Date::new(2026, 8, 1).unwrap_or(x.date));
        *s = App::scene(d, Route::Projections);
        s.set_todays_money(true);
    }),
    ("projections-inflation-stepper", |s| {
        on(s);
        s.projections.custom_horizon = true;
        s.set_projection_horizon(11);
    }),
    ("projections-inflation-no-crossing", |s| {
        on(s);
        select(s, "Conservative");
    }),
    ("projections-invest-inflation-end", |s| {
        invest(s);
        s.data.invest.at_beginning = false;
    }),
    ("projections-invest-inflation-empty", |s| {
        on(s);
        s.projections.view = View::Invest;
    }),
    ("projections-invest-inflation-no-snapshot", |s| {
        let mut d = household();
        d.snapshots.clear();
        *s = App::scene(d, Route::Projections);
        s.set_todays_money(true);
        s.projections.view = View::Invest;
        s.data.invest.amount = Money::from_cents(150_000);
    }),
];
