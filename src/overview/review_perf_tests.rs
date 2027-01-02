//! How long the monthly review takes with 10,000 bills, eight years of daily snapshots and 40 accounts.
//! Run as `perf_tests.rs` says.

use rune::{Key, KeyEvent};

use crate::app::{App, Route};
use crate::model::expenses::BillInput;
use crate::model::{Money, demo};
use crate::perf_tests::{eight_years_of_days, report, time};
use crate::testutil::{frames, runtime};

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_monthly_review_with_ten_thousand_bills_and_three_thousand_snapshots() {
    let mut d = eight_years_of_days(|_, _| {});
    let first = d.snapshots[0].date;
    let categories: Vec<_> = d.categories.iter().map(|c| c.id).collect();
    for i in 0..10_000_i64 {
        d.add_bill(BillInput {
            date: first.add_days(i * 3 / 10), category: categories[i as usize % categories.len()], amount: Money::from_cents(500 + i * 37 % 30_000),
            payee: format!("Payee {}", i % 40), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new(),
        });
    }
    let months = d.review_months(demo::today());
    let start = std::time::Instant::now();
    for m in &months[1..41] { std::hint::black_box(d.month_review(*m, demo::today())); }
    println!("perf: Monthly review: working a month out                        mean   {:>7.2} ms", start.elapsed().as_secs_f64() * 1e3 / 40.0);
    let mut rt = runtime(App::scene(d, Route::Overview));
    rt.frame(0.0);
    frames(&mut rt, 3);
    report("Monthly review: Overview, then the page", time(&mut rt, 20, |rt, _| {
        rt.update(|s, tx| s.close_review(tx));
        rt.frame(0.0);
        rt.update(|s, tx| s.open_review(tx));
    }));
    report("Monthly review: another month", time(&mut rt, 40, |rt, i| {
        let m = months[1 + i];
        rt.update(move |s, tx| s.show_review_month(m, tx));
    }));
    report("Monthly review: open or close the list of months", time(&mut rt, 20, |rt, _| rt.update(|s, _| s.overview.review.month_menu ^= true)));
    rt.update(|s, tx| s.open_review_note(tx));
    frames(&mut rt, 5);
    report("Monthly review: keystroke in the note", time(&mut rt, 40, |rt, i| rt.key(KeyEvent::from(Key::Text(((b'a' + (i % 26) as u8) as char).to_string())))));
}
