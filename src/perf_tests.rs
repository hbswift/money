//! How long interactions take with ten years of data: 20 accounts, 120 monthly snapshots and
//! about 4,800 bills. Ignored by default; take numbers from an optimised build, as Rune's docs
//! say (`--profile perf`):
//!
//! ```sh
//! CARGO_TARGET_DIR=target/polish ./dev cargo test --profile perf --no-default-features \
//!     --features networth,expenses,projections -- --ignored --nocapture --test-threads 1 perf_
//! ```
//!
//! Each figure is the median (and worst) wall time of one headless frame after the input: the
//! view rebuilt, laid out and diffed, as on screen. It leaves out GPU upload and presentation.

use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, Runtime};

use crate::app::{App, Route};
use crate::model::{AccountCategory as C, Balance, Data, Date, Money, demo};
use crate::testutil::{DT, frames};

/// Ten years of a heavy user's data, ending at the demo's today.
pub fn heavy() -> Data {
    let mut d = Data::new_file();
    let accounts = [
        ("Checking", C::Cash, 4_000.0),
        ("Joint checking", C::Cash, 6_000.0),
        ("Savings", C::Cash, 20_000.0),
        ("Emergency fund", C::Cash, 15_000.0),
        ("Brokerage", C::Investment, 60_000.0),
        ("Index funds", C::Investment, 40_000.0),
        ("401(k)", C::Retirement, 150_000.0),
        ("Roth IRA", C::Retirement, 45_000.0),
        ("Spouse 401(k)", C::Retirement, 90_000.0),
        ("HSA", C::Retirement, 9_000.0),
        ("529 plan", C::Investment, 18_000.0),
        ("Home", C::Property, 520_000.0),
        ("Cabin", C::Property, 210_000.0),
        ("Car", C::Vehicle, 24_000.0),
        ("Mortgage", C::Mortgage, 380_000.0),
        ("Cabin loan", C::Mortgage, 120_000.0),
        ("Car loan", C::Loan, 14_000.0),
        ("Student loan", C::Loan, 11_000.0),
        ("Visa", C::CreditCard, 1_800.0),
        ("Amex", C::CreditCard, 900.0),
    ];
    let ids: Vec<_> = accounts.iter().map(|(name, cat, _)| d.add_account(name, *cat)).collect();
    let start = Date::new(2016, 12, 1).unwrap_or_else(demo::today);
    for m in 0..120 {
        let on = start.add_months(m);
        let balances = ids
            .iter()
            .zip(&accounts)
            .map(|(id, (_, _, base))| {
                let wobble = 1.0 + 0.004 * f64::from(m) + 0.01 * f64::from((m * 7 + id.0 as i32) % 5);
                Balance { account: *id, amount: Money::from_units_f64(base * wobble), by: Default::default() }
            })
            .collect();
        d.upsert_snapshot(on, "", balances);
    }
    let categories: Vec<_> = d.categories.iter().map(|c| c.id).collect();
    let mut n = 0u64;
    for m in 0..120 {
        let month = start.add_months(m);
        for i in 0..40u32 {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let category = categories[(n >> 33) as usize % categories.len()];
            let day = Date::new(month.year(), month.month(), 1 + (i % 28)).unwrap_or(month);
            let amount = Money::from_cents(500 + (n >> 40) as i64 % 30_000);
            d.add_bill(crate::model::expenses::BillInput {
                date: day,
                category,
                amount,
                payee: format!("Payee {}", i % 17),
                note: String::new(),
                tags: Vec::new(), debt: None });
        }
    }
    d
}

fn rt_on(route: Route) -> Runtime<App> {
    let mut rt = crate::testutil::runtime(App::scene(heavy(), route));
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt
}

/// Runs `input` then one frame, `n` times; returns (median, worst).
fn time(rt: &mut Runtime<App>, n: usize, mut input: impl FnMut(&mut Runtime<App>, usize)) -> (Duration, Duration) {
    let mut t: Vec<Duration> = (0..n)
        .map(|i| {
            let start = Instant::now();
            input(rt, i);
            rt.frame(DT);
            start.elapsed()
        })
        .collect();
    t.sort();
    (t[n / 2], t[n - 1])
}

fn report(what: &str, (median, worst): (Duration, Duration)) {
    println!("perf: {what:<58} median {:>7.2} ms   worst {:>7.2} ms", median.as_secs_f64() * 1e3, worst.as_secs_f64() * 1e3);
}

fn typed(c: char) -> KeyEvent {
    KeyEvent::from(Key::Text(c.to_string()))
}

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_every_screen_with_ten_years_of_data() {
    let d = heavy();
    println!(
        "perf: data: {} accounts, {} snapshots, {} bills",
        d.accounts.len(),
        d.snapshots.len(),
        d.bills.len()
    );

    // Switching screens (⌘2 … ⌘4) and the first frame of each.
    let mut rt = rt_on(Route::NetWorth);
    let routes = [Route::NetWorth, Route::Expenses, Route::Projections];
    report("switch screen (Net worth / Expenses / Projections)", time(&mut rt, 30, |rt, i| {
        let r = routes[i % 3];
        rt.update(move |s, _| s.navigate(r));
    }));

    // Expenses: a keystroke in the Add bill dialog's payee field.
    let mut rt = rt_on(Route::Expenses);
    rt.update(|s, tx| s.open_add_bill_focused(tx));
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("expenses/bill/payee", false));
    frames(&mut rt, 2);
    report("Expenses: keystroke in Add bill", time(&mut rt, 40, |rt, i| rt.key(typed((b'a' + (i % 26) as u8) as char))));
    rt.update(|s, _| s.cancel_bill_form());
    frames(&mut rt, 2);
    report("Expenses: hover a bar of the monthly chart", time(&mut rt, 40, |rt, i| {
        rt.update(move |s, _| s.expenses.hover = Some(i % 12));
    }));
    report("Expenses: change year", time(&mut rt, 20, |rt, i| {
        rt.update(move |s, _| s.set_expense_year(2026 - (i % 5) as i32));
    }));

    // Net worth: a keystroke in Update balances, and the tabs.
    let mut rt = rt_on(Route::NetWorth);
    rt.update(|s, _| s.open_update_balances(None));
    frames(&mut rt, 3);
    report("Net worth: keystroke in Update balances", time(&mut rt, 40, |rt, i| rt.key(typed((b'0' + (i % 10) as u8) as char))));
    rt.update(|s, _| s.networth.update = None);
    frames(&mut rt, 2);
    let tabs = [crate::networth::Tab::Accounts, crate::networth::Tab::Snapshots];
    report("Net worth: switch Accounts / Snapshots", time(&mut rt, 30, |rt, i| {
        let t = tabs[i % 2];
        rt.update(move |s, _| s.networth.tab = t);
    }));
    rt.update(|s, _| s.networth.tab = crate::networth::Tab::Snapshots);
    frames(&mut rt, 2);
    report("Net worth: hover the history chart", time(&mut rt, 40, |rt, i| {
        rt.update(move |s, _| s.networth.hover = Some(i % 120));
    }));

    // Projections: a keystroke in a rate field (every scenario re-projected), at 40 years.
    let mut rt = rt_on(Route::Projections);
    rt.update(|s, _| s.set_projection_horizon(40));
    frames(&mut rt, 2);
    let id = rt.state.data.accounts[4].id;
    report("Projections: keystroke in a rate (40-year horizon)", time(&mut rt, 40, |rt, i| {
        let text = format!("{}.{}", 5 + i % 3, i % 10);
        rt.update(move |s, _| s.type_assumption(id, crate::projections::Field::Rate, &text));
    }));
    report("Projections: hover the chart", time(&mut rt, 40, |rt, i| {
        rt.update(move |s, _| s.projections.hover = Some(i % 40));
    }));
}

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_expenses_with_twenty_thousand_bills() {
    // Four times the heavy user: the case measured at ~0.2 s per keystroke in a debug build.
    let mut d = heavy();
    let more: Vec<_> = d.bills.clone();
    for _ in 0..3 {
        for b in &more {
            d.add_bill(crate::model::expenses::BillInput {
                date: b.date,
                category: b.category,
                amount: b.amount,
                payee: b.payee.clone(),
                note: String::new(),
                tags: Vec::new(), debt: None });
        }
    }
    println!("perf: data: {} bills", d.bills.len());
    let mut rt = crate::testutil::runtime(App::scene(d, Route::Expenses));
    rt.frame(0.0);
    frames(&mut rt, 2);
    rt.update(|s, tx| s.open_add_bill_focused(tx));
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("expenses/bill/payee", false));
    frames(&mut rt, 2);
    report("Expenses (19,200 bills): keystroke in Add bill", time(&mut rt, 40, |rt, i| rt.key(typed((b'a' + (i % 26) as u8) as char))));
}

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_cash_flow_income_with_ten_years_of_receipts() {
    // The heavy user with two salaries paid twice a month and a monthly side income, ten
    // years of them, all on the Income list at once.
    let mut d = heavy();
    let start = Date::new(2016, 12, 1).unwrap_or_else(demo::today);
    for m in 0..120 {
        let month = start.add_months(m);
        for (day, source, cents) in [(1, "Alex", 284_281), (15, "Alex", 284_281), (5, "Sam", 211_050), (20, "Sam", 211_050), (28, "Side work", 40_000 + i64::from(m) * 100)] {
            let date = Date::new(month.year(), month.month(), day).unwrap_or(month);
            d.add_receipt(crate::model::income::ReceiptInput { date, amount: Money::from_cents(cents), source: source.into(), note: String::new() });
        }
    }
    println!("perf: data: {} receipts", d.receipts.len());
    let mut rt = crate::testutil::runtime(App::scene(d, Route::CashFlow));
    rt.frame(0.0);
    let all = crate::model::expenses::Period { from: start, to: demo::today() };
    rt.update(move |s, _| s.cashflow.period = Some(crate::model::periods::Choice::Dates(all)));
    frames(&mut rt, 2);
    report("Cash flow: switch By month / Income (600 receipts)", time(&mut rt, 30, |rt, i| {
        rt.update(move |s, _| s.cashflow.income = i % 2 == 0);
    }));
    rt.update(|s, _| s.cashflow.income = true);
    frames(&mut rt, 2);
    rt.update(|s, tx| s.open_receipt_form(tx));
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("cashflow/receipt/source", false));
    frames(&mut rt, 2);
    report("Cash flow: keystroke in Add income over the Income list", time(&mut rt, 40, |rt, i| rt.key(typed((b'a' + (i % 26) as u8) as char))));
}
