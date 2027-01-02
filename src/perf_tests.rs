//! How long interactions take with ten years of data: 20 accounts, 120 monthly snapshots and
//! about 4,800 bills. Ignored by default; take numbers from an optimised build, as Rune's docs
//! say (`--profile perf`):
//!
//! ```sh
//! ./dev cargo test --profile perf -- --ignored --nocapture --test-threads 1 perf_
//! ```
//!
//! Each figure is the median (and worst) wall time of one headless frame after the input: the
//! view rebuilt, laid out and diffed, as on screen. It leaves out GPU upload and presentation.

use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, Runtime};

use crate::{app::{App, Route}, projections::View};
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
                tags: Vec::new(), debt: None, splits: Vec::new() });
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
pub fn time(rt: &mut Runtime<App>, n: usize, mut input: impl FnMut(&mut Runtime<App>, usize)) -> (Duration, Duration) {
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

pub fn report(what: &str, (median, worst): (Duration, Duration)) {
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
    let tabs = [crate::networth::Tab::Overview, crate::networth::Tab::Accounts, crate::networth::Tab::Snapshots];
    report("Net worth: switch Overview / Accounts / Snapshots", time(&mut rt, 30, |rt, i| {
        let t = tabs[i % 3];
        rt.update(move |s, _| s.networth.tab = t);
    }));
    rt.update(|s, _| s.networth.tab = crate::networth::Tab::Overview);
    frames(&mut rt, 2);
    report("Net worth: drill Liquid / Review / Overview", time(&mut rt, 30, |rt, i| {
        let p = match i % 3 {
            0 => Some(crate::networth::OverviewPage::Tier(crate::model::tiers::Tier::Liquid)),
            1 => Some(crate::networth::OverviewPage::Review),
            _ => None,
        };
        rt.update(move |s, _| s.networth.overview_page = p);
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

/// 3,000 daily snapshots of 40 accounts. `then` is called once the first is in.
pub fn eight_years_of_days(then: impl Fn(&mut Data, Date)) -> Data {
    let mut d = Data::new_file();
    let ids: Vec<_> = (0..40).map(|i| d.add_account(&format!("Account {i}"), C::ALL[i % C::ALL.len()])).collect();
    let start = Date::new(2018, 9, 1).unwrap_or_else(demo::today);
    for day in 0..3_000_i64 {
        let balances = ids.iter().enumerate().map(|(i, &account)| Balance { account, amount: Money::from_units(5_000 + 900 * i as i64 + day * 7 + day % 31 * 40), by: Default::default() }).collect();
        d.upsert_snapshot(start.add_days(day), "", balances);
        if day == 0 { then(&mut d, start); }
    }
    d
}

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_saved_forecasts_beside_three_thousand_snapshots() {
    let d = eight_years_of_days(|d, start| (0..30).for_each(|i| { d.save_forecast(d.scenarios[i % d.scenarios.len()].id, 40, "", start); }));
    let forecasts: Vec<_> = d.forecasts.iter().map(|f| f.id).collect();
    let mut app = App::scene(d, Route::Projections);
    app.projections.view = View::Goals;
    let mut rt = crate::testutil::runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    report("Saved forecasts: open the view (first time)", time(&mut rt, 1, |rt, _| rt.update(|s, _| s.set_projections_view(View::Saved))));
    report("Saved forecasts: leave and come back", time(&mut rt, 20, |rt, i| rt.update(move |s, _| s.set_projections_view(if i % 2 == 0 { View::Goals } else { View::Saved }))));
    report("Saved forecasts: switch forecast", time(&mut rt, 15, |rt, i| { let id = forecasts[i % 30]; rt.update(move |s, _| s.choose_forecast(id)); }));
    report("Saved forecasts: switch Net worth / Difference", time(&mut rt, 20, |rt, i| rt.update(move |s, _| s.projections.saved.difference = i % 2 == 0)));
    report("Saved forecasts: hover the chart", time(&mut rt, 40, |rt, i| rt.update(move |s, _| s.projections.saved.hover = Some(i * 70))));
    report("Saved forecasts: open or close the list of dates", time(&mut rt, 20, |rt, i| rt.update(move |s, _| {
        let dates = &mut s.projections.saved.dates;
        if i % 2 == 0 { dates.open() } else { dates.close() }
    })));
    rt.update(|s, _| s.navigate(Route::NetWorth));
    frames(&mut rt, 2);
    report("For comparison, Net worth: hover the history chart", time(&mut rt, 20, |rt, i| rt.update(move |s, _| s.networth.hover = Some(i * 70))));
}

fn large_book() -> Data {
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
                tags: Vec::new(), debt: None, splits: Vec::new() });
        }
    }
    d
}

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_expenses_with_twenty_thousand_bills() {
    let d = large_book();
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
fn perf_csv_all_bills() {
    for d in [heavy(), large_book()] {
        let count = d.bills.len();
        let mut rt = crate::testutil::runtime(App::scene(d, Route::Expenses));
        rt.frame(0.0);
        rt.update(|s, _| s.open_csv_export(None));
        frames(&mut rt, 3);
        rt.settle_all();
        rt.frame(DT);
        assert_eq!(rt.state.csv_bills().len(), count);
        // Runtime::click draws frames of its own. Position the pointer once so only
        // the press, release and the single frame in time() are measured.
        let (x, y) = rt.find("csv/notes").unwrap_or_else(|| panic!("Include notes is missing"));
        rt.pointer_move(x, y);
        rt.frame(DT);
        report(&format!("Export CSV: toggle notes ({count} bills, all dates)"), time(&mut rt, 11, |rt, i| {
            assert_eq!(rt.state.csv.dialog.as_ref().map(|d| d.notes), Some(i % 2 == 1));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        }));
        assert!(rt.state.csv.dialog.as_ref().is_some_and(|d| d.notes));
    }
}

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_typing_a_tag() {
    let mut d = heavy();
    for (i, b) in d.bills.iter_mut().enumerate() {
        b.tags.push(format!("Project {}", i % 64));
    }
    let mut rt = crate::testutil::runtime(App::scene(d, Route::Expenses));
    rt.frame(0.0);
    rt.update(|s, tx| s.open_add_bill_focused(tx));
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("expenses/bill/tags", false));
    frames(&mut rt, 2);
    crate::testutil::type_text(&mut rt, "p");
    // Keep the suggestion list populated throughout.
    report("Add bill: edit a tag (4,800 bills, 64 tags)", time(&mut rt, 21, |rt, i| {
        rt.key(if i % 2 == 0 { typed('r') } else { Key::Backspace.into() });
    }));
    assert_eq!(rt.state.expenses.form.as_ref().map(|f| f.tags.typed()), Some("pr"));
    assert!(rt.find("expenses/bill/tag-list").is_some());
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
        rt.update(move |s, _| s.cashflow.view = if i % 2 == 0 { crate::cashflow::View::Income } else { crate::cashflow::View::Months });
    }));
    rt.update(|s, _| s.cashflow.view = crate::cashflow::View::Income);
    frames(&mut rt, 2);
    rt.update(|s, tx| s.open_receipt_form(tx));
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("cashflow/receipt/source", false));
    frames(&mut rt, 2);
    report("Cash flow: keystroke in Add income over the Income list", time(&mut rt, 40, |rt, i| rt.key(typed((b'a' + (i % 26) as u8) as char))));
}

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_typing_an_income_source() {
    let mut d = heavy();
    let today = demo::today();
    for i in 0..600 {
        d.add_receipt(crate::model::income::ReceiptInput {
            date: today.add_months(-(i / 5)), amount: Money::from_units(100),
            source: format!("Client {}", i % 120), note: String::new(),
        });
    }
    let mut app = App::scene(d, Route::CashFlow);
    app.cashflow.view = crate::cashflow::View::Income;
    let mut rt = crate::testutil::runtime(app);
    rt.frame(0.0);
    rt.update(|s, tx| s.open_receipt_form(tx));
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.focus("cashflow/receipt/source", false));
    frames(&mut rt, 2);
    crate::testutil::type_text(&mut rt, "c");
    report("Add income: edit source (600 receipts, 120 sources)", time(&mut rt, 21, |rt, i| {
        rt.key(if i % 2 == 0 { typed('l') } else { Key::Backspace.into() });
    }));
    assert_eq!(rt.state.cashflow.form.as_ref().map(|f| f.source.edit.text.as_str()), Some("cl"));
    assert!(rt.find("cashflow/receipt/sources").is_some());
}

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_cash_flow_schedules_and_next_12_months() {
    use crate::model::schedules::{Cadence, ScheduleInput};
    let mut d = heavy();
    let today = demo::today();
    d.create_income_schedule(
        ScheduleInput { source: "Alex".into(), amount: Money::from_cents(268_667), cadence: Cadence::EveryTwoWeeks, first_date: today, end_date: None, pay_link: None },
        today, false, false,
    );
    d.create_income_schedule(
        ScheduleInput { source: "Sam".into(), amount: Money::from_cents(397_494), cadence: Cadence::Monthly { last_day: true }, first_date: Date::new(2026, 11, 30).unwrap(), end_date: None, pay_link: None },
        today, false, false,
    );
    d.create_income_schedule(
        ScheduleInput { source: "Daily gig".into(), amount: Money::from_units(40), cadence: Cadence::Daily, first_date: today, end_date: None, pay_link: None },
        today, false, false,
    );
    let mut rt = crate::testutil::runtime(App::scene(d, Route::CashFlow));
    rt.frame(0.0);
    frames(&mut rt, 2);
    report("Cash flow: switch Schedules / Next 12 months (with daily)", time(&mut rt, 30, |rt, i| {
        rt.update(move |s, _| {
            s.cashflow.view = if i % 2 == 0 { crate::cashflow::View::Schedules } else { crate::cashflow::View::Next12Months };
        });
    }));
    rt.update(|s, _| s.cashflow.view = crate::cashflow::View::Next12Months);
    frames(&mut rt, 2);
    rt.update(|_, tx| tx.focus("cashflow/ahead/spending", false));
    frames(&mut rt, 2);
    report("Cash flow: keystroke in Monthly spending (4,800 bills)", time(&mut rt, 30, |rt, i| {
        rt.key(if i % 2 == 0 { typed('5') } else { Key::Backspace.into() });
    }));
}

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_csv_import_draft_and_handled_rows() {
    use crate::books::folder::{book_path, parse, to_bytes, write};
    use crate::model::csv_import::{
        AccountLayout, BuiltinLayout, FileInput, HandledOutcome, HandledRow, ParsedRow,
        RowIdentity, SourceKind, StatementKind,
    };
    use crate::testutil::TempDir;

    let today = demo::today();
    let base_data = heavy();
    let base_bytes = to_bytes(&base_data).unwrap().len();

    // 1. 5,000-row draft: JSON size, serialize, parse, recompute, and verified disk write.
    let mut with_draft = base_data.clone();
    let acct = with_draft.add_source_account(
        "Chase card",
        SourceKind::CreditCard,
        Some("4821".into()),
        Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)),
    );
    let mut draft_rows = Vec::with_capacity(5_000);
    for i in 0..5_000usize {
        draft_rows.push(ParsedRow {
            line: i + 2,
            date: today.add_days(-((i as i64) % 365)),
            payee: format!("Lantern Market {}", i % 150),
            original_description: format!("LANTERN MARKET #{:04} STORE {}", i % 150, i % 99),
            amount: Money::from_cents(1_250 + (i as i64 % 8_500)),
            bank_category: Some("Groceries".into()),
            statement_kind: StatementKind::Purchase,
        });
    }
    with_draft.start_or_add_import_draft(
        vec![FileInput { name: "Chase4821_5000.csv".into(), source_account: acct, rows: draft_rows, errors: vec![] }],
        today,
    );
    let draft_json = to_bytes(&with_draft).unwrap();
    let dir = TempDir::new("perf-csv-import");
    let path = book_path(&dir.0, "Home");

    fn bench(n: usize, mut f: impl FnMut()) -> (Duration, Duration) {
        let mut t: Vec<Duration> = (0..n).map(|_| { let s = Instant::now(); f(); s.elapsed() }).collect();
        t.sort();
        (t[n / 2], t[n - 1])
    }
    println!(
        "perf: 5,000-row draft adds {:.2} MB (total {:.2} MB)",
        (draft_json.len() - base_bytes) as f64 / 1_048_576.0,
        draft_json.len() as f64 / 1_048_576.0
    );
    report("5,000-row draft: to_bytes", bench(7, || { let _ = to_bytes(&with_draft).unwrap(); }));
    report("5,000-row draft: folder::parse", bench(7, || { let _ = parse(&draft_json).unwrap(); }));
    report("5,000-row draft: verified disk write", bench(5, || { write(&path, &with_draft).unwrap(); }));
    report("5,000-row draft: recompute", bench(7, || { with_draft.recompute_import_draft(today); }));

    // 2. 20,000 handled rows: added JSON size, serialize, parse, verified disk write, and recompute.
    let mut with_handled = base_data;
    let h_acct = with_handled.add_source_account(
        "Chase card",
        SourceKind::CreditCard,
        Some("4821".into()),
        Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)),
    );
    for i in 0..20_000u64 {
        with_handled.import.handled.push(HandledRow::new(
            RowIdentity {
                source_account: h_acct,
                date: today.add_days(-((i % 2_000) as i64)),
                amount: Money::from_cents(1_000 + (i % 9_000) as i64),
                description: format!("PINE & ROW MARKET #{:04}", i % 500),
            },
            HandledOutcome::Bill(crate::model::BillId(i + 1)),
            today.add_days(-((i % 2_000) as i64)),
        ));
    }
    let handled_json = to_bytes(&with_handled).unwrap();
    println!(
        "perf: 20,000 handled rows add {:.2} MB (total {:.2} MB)",
        (handled_json.len() - base_bytes) as f64 / 1_048_576.0,
        handled_json.len() as f64 / 1_048_576.0
    );
    report("20,000 handled rows: to_bytes", bench(7, || { let _ = to_bytes(&with_handled).unwrap(); }));
    report("20,000 handled rows: folder::parse", bench(7, || { let _ = parse(&handled_json).unwrap(); }));
    report("20,000 handled rows: verified disk write", bench(5, || { write(&path, &with_handled).unwrap(); }));
    let sample_200: Vec<ParsedRow> = (0..200usize)
        .map(|i| ParsedRow {
            line: i + 2,
            date: today.add_days(-(i as i64)),
            payee: format!("Pine & Row Market {}", i % 50),
            original_description: format!("PINE & ROW MARKET #{:04}", i % 500),
            amount: Money::from_cents(1_000 + (i as i64 % 9_000)),
            bank_category: None,
            statement_kind: StatementKind::Purchase,
        })
        .collect();
    with_handled.start_or_add_import_draft(
        vec![FileInput { name: "new200.csv".into(), source_account: h_acct, rows: sample_200, errors: vec![] }],
        today,
    );
    report("20,000 handled rows: recompute 200-row import", bench(9, || { with_handled.recompute_import_draft(today); }));
}
