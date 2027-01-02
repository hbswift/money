//! Projections' scenes: the scenarios and the regular investment. Each later view has its own file.

use super::{Field, View, invest};
use crate::app::{App, Route, Scene};
use crate::model::{AccountCategory, AccountId, Balance, Data, Date, Money, demo};

/// Headless scenes for this screen (`--scene <name>`).
pub const SCENES: &[Scene] = &[
    ("projections", |s| *s = App::scene(demo::data(), Route::Projections)),
    ("projections-stale", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.today = s.today.add_months(14);
    }),
    ("projections-years", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.by_year = true;
    }),
    ("projections-cents", |s| {
        // An account overdrawn by 25 cents, held there: every compact figure reads "$0", in
        // the ordinary ink rather than the loss colour.
        let mut d = Data::new_file();
        let cash = d.add_account("Checking", AccountCategory::Cash);
        d.upsert_snapshot(demo::today(), "", vec![Balance { account: cash, amount: Money::from_cents(-25), by: Default::default() }]);
        for sc in &mut d.scenarios {
            sc.preset = None;
        }
        *s = App::scene(d, Route::Projections);
        s.projections.by_year = true;
    }),
    ("projections-custom", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.set_projection_horizon(7);
    }),
    ("projections-empty", |s| *s = App::scene(Data::new_file(), Route::Projections)),
    ("projections-places", |s| *s = App::scene(crate::model::demo_more::placed(), Route::Projections)),
    // A card in credit: it starts below zero and is held there (nothing is owed or paid).
    ("projections-liability-credit", |s| *s = App::scene(crate::model::demo_more::overpaid(), Route::Projections)),
    ("projections-extreme", |s| *s = App::scene(demo::extreme(), Route::Projections)),
    ("projections-no-snapshot", |s| {
        let mut d = Data::new_file();
        d.add_account("Everyday Checking", AccountCategory::Cash);
        d.add_account("Brokerage", AccountCategory::Investment);
        *s = App::scene(d, Route::Projections);
    }),
    ("projections-single", |s| {
        let mut d = thin_data();
        let keep = d.scenarios.get(1).map(|x| x.id);
        d.scenarios.retain(|x| Some(x.id) == keep);
        *s = App::scene(d, Route::Projections);
    }),
    ("projections-editing", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.horizon = 20;
        s.projections.selected = s.data.scenarios.get(1).map(|x| x.id);
        if let Some(id) = demo_account(s, "Brokerage") {
            s.start_assumption_edit(id, Field::Rate);
            s.type_assumption(id, Field::Rate, "8.5");
        }
        if let Some(id) = demo_account(s, "Visa Signature") {
            s.start_assumption_edit(id, Field::Monthly);
            s.type_assumption(id, Field::Monthly, "40");
            s.commit_assumption(id, Field::Monthly);
            s.start_assumption_edit(id, Field::Rate);
            s.type_assumption(id, Field::Rate, "24");
            s.commit_assumption(id, Field::Rate);
        }
    }),
    ("projections-monthly-grouped", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        if let Some(id) = demo_account(s, "401(k)") {
            s.start_assumption_edit(id, Field::Monthly);
            s.type_assumption(id, Field::Monthly, "9876543");
            s.commit_assumption(id, Field::Monthly);
        }
        if let Some(id) = demo_account(s, "Brokerage") {
            s.start_assumption_edit(id, Field::Monthly);
            s.type_assumption(id, Field::Monthly, "9876543");
        }
    }),
    ("projections-invalid", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        if let Some(id) = demo_account(s, "401(k)") {
            s.start_assumption_edit(id, Field::Rate);
            s.type_assumption(id, Field::Rate, "650");
            s.commit_assumption(id, Field::Rate);
        }
        if let Some(id) = demo_account(s, "Roth IRA") {
            s.start_assumption_edit(id, Field::Monthly);
            s.type_assumption(id, Field::Monthly, "lots");
            s.commit_assumption(id, Field::Monthly);
        }
    }),
    ("projections-rename", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.open_rename_scenario();
    }),
    ("projections-delete", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.selected = s.data.scenarios.get(2).map(|x| x.id);
        s.ask_delete_scenario();
    }),
    ("projections-archived", |s| {
        // An archived account that still has a balance in the latest snapshot: held flat.
        let mut d = demo::data();
        let old = d.accounts.iter().find(|a| a.archived).map(|a| a.id);
        if let (Some(id), Some(last)) = (old, d.latest_snapshot().map(|x| x.date)) {
            d.record_balance(last, id, Money::from_cents(125_000));
        }
        *s = App::scene(d, Route::Projections);
    }),
    ("projections-invest", |s| {
        // The owner's example: $1,500 at the beginning of each month, 10%, 20 years.
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.view = View::Invest;
        s.data.invest.amount = Money::from_cents(150_000);
    }),
    ("projections-invest-biweekly", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.view = View::Invest;
        s.data.invest = crate::model::invest::InvestPlan {
            start: Money::ZERO,
            amount: Money::from_cents(70_000),
            cadence: crate::model::invest::Cadence::EveryTwoWeeks,
            at_beginning: false,
            annual_rate_bp: 700,
            years: 30,
            compounding: crate::model::invest::Compounding::Monthly,
        };
        s.projections.invest.hover = Some(18);
    }),
    ("projections-invest-start", |s| {
        // The header's example: $10,000 to start and $500 at the beginning of each month, 7%,
        // 10 years; the starting amount being typed (drawn grouped).
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.view = View::Invest;
        s.data.invest.amount = Money::from_cents(50_000);
        s.data.invest.annual_rate_bp = 700;
        s.data.invest.years = 10;
        s.projections.invest.start = Some(invest::Cell::new("10000"));
        s.invest_typed(invest::Input::Start);
    }),
    ("projections-invest-start-only", |s| {
        // A starting amount and no regular amount: a real answer, not the example.
        *s = App::scene(Data::new_file(), Route::Projections);
        s.projections.view = View::Invest;
        s.data.invest.start = Money::from_units(25_000);
    }),
    ("projections-invest-empty", |s| {
        // Nothing typed yet, in a book with no accounts: an example, not a row of zeros.
        *s = App::scene(Data::new_file(), Route::Projections);
        s.projections.view = View::Invest;
    }),
    ("projections-invest-invalid", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.projections.view = View::Invest;
        s.data.invest.amount = Money::from_cents(150_000);
        s.projections.invest.rate = Some(invest::Cell::new("120"));
        s.invest_typed(invest::Input::Rate);
        s.projections.invest.years = Some(invest::Cell::new("0"));
        s.invest_typed(invest::Input::Years);
    }),
    ("projections-breakdown", |s| {
        *s = App::scene(demo::data(), Route::Projections);
        s.duplicate_edited_scenario();
        s.projections.horizon = 40;
        s.projections.hover = Some(20);
    }),
];

fn demo_account(s: &App, name: &str) -> Option<AccountId> {
    s.data.accounts.iter().find(|a| a.name == name).map(|a| a.id)
}

/// A small document with one snapshot and only default assumptions.
fn thin_data() -> Data {
    let mut d = Data::new_file();
    let on = Date::new(2026, 10, 1).unwrap_or_else(demo::today);
    let accounts = [
        ("Checking", AccountCategory::Cash, 4_200.0),
        ("Index fund", AccountCategory::Investment, 38_000.0),
        ("Car", AccountCategory::Vehicle, 18_500.0),
        ("Car loan", AccountCategory::Loan, 12_400.0),
    ];
    let mut balances = Vec::new();
    for (name, category, units) in accounts {
        let account = d.add_account(name, category);
        balances.push(Balance { account, amount: Money::from_units_f64(units), by: Default::default() });
    }
    d.upsert_snapshot(on, "", balances);
    d
}
