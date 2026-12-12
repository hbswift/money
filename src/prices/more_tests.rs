//! More headless tests for "Refresh prices": a refresh that makes no snapshot, the book's
//! currency asked for whenever it isn't stored, stopping, and Update balances open while
//! prices are on their way. Canned answers only; nothing here touches the network.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::source::{Canned, ask_yahoo};
use super::tests::{all_good, ask, finish, id, ok, start, tall};
use super::{Source, State};
use crate::app::{App, Route};
use crate::model::holdings::{HoldingInput, Quantity};
use crate::model::prices::{Answer, Ask, By, QuoteError};
use crate::model::{AccountCategory, Data, Money, demo};
use crate::testutil::{frames, node, runtime, shows_text};

// ---- R1 ----

#[test]
fn repricing_only_accounts_without_a_balance_says_so_and_can_be_undone() {
    // A book with one account, no balance recorded yet, holding ten VTI.
    let mut data = Data::new_file();
    let a = data.add_account("New brokerage", AccountCategory::Investment);
    data.add_holding(a, HoldingInput { name: String::new(), ticker: "VTI".into(), quantity: Quantity::parse("10").unwrap_or_default(), value: Money::from_cents(290_000), ..Default::default() });
    data.allow_prices_in("USD");
    let mut app = App::scene(data, Route::NetWorth);
    app.price_source = Some(Arc::new(Canned(vec![(ask("VTI"), ok(300.0, "USD"))])));
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.click("prices/refresh");
    finish(&mut rt);
    assert!(rt.state.data.snapshots.is_empty(), "no snapshot: no recorded balance moved");
    assert_eq!(rt.state.data.holdings_of(a).map(|h| h.value).collect::<Vec<_>>(), [Money::from_cents(300_000)]);
    // The banner shows (on the page a book with no snapshot has), and says what happened.
    let tree = rt.accessibility_json();
    assert!(node(&tree, "prices/banner").is_some(), "the banner shows before the first snapshot too");
    assert!(shows_text(&tree, "1 of 1 prices refreshed") && shows_text(&tree, "holdings repriced, no snapshot"));
    assert!(shows_text(&tree, "No snapshot was made"));
    assert!(!shows_text(&tree, "saved as today's snapshot"));
    // The repricing can be undone.
    rt.click("prices/banner/undo");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.holdings_of(a).map(|h| h.value).collect::<Vec<_>>(), [Money::from_cents(290_000)]);
    assert!(node(&rt.accessibility_json(), "prices/banner").is_none());
}

// ---- R2 ----

#[test]
fn a_dollar_book_that_doesnt_say_which_dollar_is_asked_and_the_suggestion_isnt_acted_on() {
    // A Canadian book whose file names no currency: only "$".
    let mut rt = tall(crate::model::demo_more::held(), Route::NetWorth, all_good());
    rt.update(|s, _| {
        s.edit(|d| {
            d.set_prices_on(true);
            d.settings.currency_code.clear();
        });
        s.refresh_prices();
    });
    frames(&mut rt, 3);
    // The refresh doesn't take "$" for US dollars: it asks, with the list starting there.
    let State::AskCurrency { currency, .. } = &rt.state.prices.state else { panic!("the currency is asked for, nothing is sent") };
    assert_eq!(currency.map(|x| x.code), Some("USD"), "only what the list starts on");
    assert!(shows_text(&rt.accessibility_json(), "What is this book's currency?"));
    assert!(!rt.state.prices.running() && rt.state.data.snapshot_on(demo::today()).is_none());
    assert_eq!(rt.state.data.settings.currency_code, "");
    // It is a Canadian book: said so, the dollar prices are left unconverted.
    rt.update(|s, _| {
        s.choose_price_currency("XXX");
        s.choose_price_currency("CAD");
        s.confirm_price_currency();
    });
    finish(&mut rt);
    assert_eq!((rt.state.data.settings.currency_code.as_str(), rt.state.data.symbol()), ("CAD", "$"));
    assert!(shows_text(&rt.accessibility_json(), "not converted to CAD"));
    assert!(rt.state.data.snapshot_on(demo::today()).is_none(), "no US-dollar price became a balance");
}

// ---- R7 ----

/// A source whose first request waits to be let go, and which counts the requests it makes.
struct Gated {
    requests: Arc<AtomicUsize>,
    go: Arc<AtomicBool>,
}

impl Source for Gated {
    fn fetch(&self, asks: &[Ask], _: &str, stop: &AtomicBool) -> Vec<Answer> {
        asks.iter()
            .map(|a| {
                if stop.load(Ordering::Relaxed) {
                    return (a.clone(), Err(QuoteError::Stopped));
                }
                if self.requests.fetch_add(1, Ordering::Relaxed) == 0 {
                    while !self.go.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                }
                (a.clone(), ok(100.0, "USD"))
            })
            .collect()
    }
}

#[test]
fn switching_prices_off_stops_the_refresh_under_way() {
    let (requests, go) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
    let mut rt = tall(crate::model::demo_more::held(), Route::Settings, Vec::new());
    rt.update(|s, _| s.data.allow_prices_in("USD"));
    rt.state.price_source = Some(Arc::new(Gated { requests: requests.clone(), go: go.clone() }));
    let (snapshots, holdings) = (rt.state.data.snapshots.clone(), rt.state.data.holdings.clone());
    rt.update(|s, _| s.refresh_prices());
    assert!(rt.state.prices.running());
    // The first request is out. The Prices switch is turned off in Settings.
    while requests.load(Ordering::Relaxed) == 0 {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    frames(&mut rt, 2);
    rt.click("settings/prices-on");
    frames(&mut rt, 2);
    assert!(!rt.state.data.prices_on());
    assert!(!rt.state.prices.running(), "off is off at once");
    go.store(true, Ordering::Relaxed);
    // The request already out answers; nothing of it is applied in a book whose switch is off.
    std::thread::sleep(std::time::Duration::from_millis(150));
    finish(&mut rt);
    frames(&mut rt, 5);
    assert_eq!(requests.load(Ordering::Relaxed), 1, "the request already out finished; no other was made");
    assert!(matches!(rt.state.prices.state, super::State::Idle), "no banner");
    assert!(rt.state.data.snapshots == snapshots && rt.state.data.holdings == holdings, "nothing was repriced or recorded");
    // Switched on again, a new refresh is its own: the late answer isn't taken for its.
    rt.update(|s, _| s.set_prices_on(true));
    assert!(matches!(rt.state.prices.state, super::State::Idle) && !rt.state.prices.running());
}

#[test]
fn a_stopped_refresh_doesnt_go_on_to_yahoos_second_host() {
    // The first host refuses (429). Normally the same request goes to the second host…
    let stop = AtomicBool::new(false);
    let (mut asked, mut host) = (Vec::new(), 0);
    let r = ask_yahoo(
        |url| {
            asked.push(url.to_owned());
            Some(if asked.len() == 1 { (429, String::new()) } else { (200, include_str!("fixtures/yahoo-aapl.json").to_owned()) })
        },
        "AAPL",
        &mut host,
        &stop,
    );
    assert!(r.is_ok() && asked.len() == 2 && host == 1);
    assert!(asked[0].contains("query1.") && asked[1].contains("query2."));
    // …but not once the refresh was stopped while the first was out.
    let (mut asked, mut host) = (0, 0);
    let r = ask_yahoo(
        |_| {
            asked += 1;
            stop.store(true, Ordering::Relaxed);
            Some((429, String::new()))
        },
        "AAPL",
        &mut host,
        &stop,
    );
    assert_eq!((r, asked, host), (Err(QuoteError::RateLimited), 1, 0));
}

// ---- R9 ----

#[test]
fn prices_that_land_while_update_balances_is_open_wait_for_it_to_close() {
    let mut rt = start(all_good());
    rt.update(|s, _| s.data.allow_prices_in("USD"));
    let (brokerage, checking) = (id(&rt, "Brokerage"), id(&rt, "Everyday Checking"));
    let was = rt.state.data.latest_balance(brokerage).unwrap_or_default();
    // The refresh starts, and Update balances is opened before its answers are applied.
    rt.update(|s, _| {
        s.refresh_prices();
        s.open_update_balances(None);
    });
    let before = rt.state.data.clone();
    for _ in 0..40 {
        rt.frame(crate::testutil::DT);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(rt.state.prices.running(), "the answers wait");
    assert!(rt.state.data == before, "nothing changes under the open form");
    // The form is saved as it was offered: nothing typed.
    let mut saved = None;
    rt.update(|s, _| saved = s.submit_update_balances());
    assert!(saved.is_some() && rt.state.networth.update.is_none());
    finish(&mut rt);
    // Now the prices are applied: the untouched line was kept, not typed, so it is repriced.
    let today = rt.state.data.snapshot_on(demo::today()).cloned().unwrap_or_else(|| panic!("today's snapshot"));
    assert_eq!(today.by(brokerage), Some(By::Priced));
    assert_ne!(today.balance(brokerage), Some(was), "the refresh wasn't overwritten by the form");
    assert_eq!(today.by(checking), Some(By::Kept));
    assert!(matches!(rt.state.prices.state, State::Done(_)));
}

// ---- S1 ----

#[test]
fn a_refresh_after_midnight_is_the_new_days_snapshot() {
    let mut rt = start(all_good());
    rt.update(|s, _| s.data.allow_prices_in("USD"));
    let friday = demo::today();
    rt.click("prices/refresh");
    finish(&mut rt);
    let fridays = rt.state.data.snapshot_on(friday).cloned().unwrap_or_else(|| panic!("Friday's snapshot"));
    // Money is left open overnight. The calendar moves on, and `today` with it.
    let saturday = friday.add_days(1);
    let mut moved = (false, true);
    rt.update(|s, _| {
        moved = (s.roll_date(saturday), s.roll_date(saturday));
        s.dismiss_prices();
        s.prices.rest_until = 0;
    });
    assert_eq!(moved, (true, false), "it says when the date changed, once");
    assert_eq!(rt.state.today, saturday);
    rt.click("prices/refresh");
    finish(&mut rt);
    // One snapshot per day: Saturday's refresh is Saturday's, and Friday's is as it was.
    assert_eq!(rt.state.data.snapshot_on(friday), Some(&fridays));
    assert!(rt.state.data.snapshot_on(saturday).is_some(), "recorded under the day it happened on");
}

// ---- S2 ----

#[test]
fn prices_that_land_while_a_holding_is_being_edited_wait_for_it() {
    let mut rt = start(all_good());
    rt.update(|s, _| s.data.allow_prices_in("USD"));
    let brokerage = id(&rt, "Brokerage");
    let vti = rt.state.data.holdings_of(brokerage).find(|h| h.ticker == "VTI").cloned().unwrap_or_else(|| panic!("VTI"));
    let was = rt.state.data.latest_balance(brokerage).unwrap_or_default();
    // The refresh starts, and the holding's form is opened before its answers are applied.
    rt.update(|s, tx| {
        s.refresh_prices();
        s.open_edit_holding(vti.id, tx);
    });
    let before = rt.state.data.clone();
    for _ in 0..40 {
        rt.frame(crate::testutil::DT);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(rt.state.prices.running() && rt.state.data == before, "the answers wait for the form");
    // Only its name is changed, and it is saved: with the value the form was opened with.
    let mut saved = None;
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.holding {
            f.name.edit = rune::TextEdit::new("Total market");
        }
        saved = s.submit_holding();
    });
    assert!(saved.is_some() && rt.state.networth.holding.is_none());
    finish(&mut rt);
    // Then the prices: the holding is worth its shares at the new price, counted once.
    let now = rt.state.data.holding(vti.id).cloned().unwrap_or_else(|| panic!("still there"));
    let priced = Money::from_units_f64(vti.quantity.to_f64() * 300.0);
    assert_eq!((now.name.as_str(), now.value), ("Total market", priced));
    let after = rt.state.data.latest_balance(brokerage).unwrap_or_default();
    assert_ne!(after, was);
    // A second refresh at the same prices moves nothing: the gain isn't counted again.
    rt.update(|s, _| {
        s.dismiss_prices();
        s.prices.rest_until = 0;
        s.refresh_prices();
    });
    finish(&mut rt);
    assert_eq!(rt.state.data.latest_balance(brokerage), Some(after));
}

// ---- S3 ----

#[test]
fn answers_are_applied_in_the_currency_the_refresh_was_started_with() {
    // A Canadian book; the refresh asks in CAD and its first request is out.
    let (requests, go) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
    let mut data = crate::model::demo_more::held();
    data.allow_prices_in("CAD");
    let mut app = App::scene(data, Route::NetWorth);
    app.price_source = Some(Arc::new(Gated { requests: requests.clone(), go: go.clone() }));
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|s, _| s.refresh_prices());
    while requests.load(Ordering::Relaxed) == 0 {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    // Meanwhile the book's currency is changed to US dollars in Settings.
    rt.update(|s, _| s.set_currency("USD"));
    assert_eq!(rt.state.data.currency_code(), "USD");
    let before = rt.state.data.clone();
    go.store(true, Ordering::Relaxed);
    finish(&mut rt);
    // The answers are in US dollars; the refresh was for a CAD book. Nothing becomes a balance.
    assert_eq!(rt.state.data.snapshot_on(demo::today()), None);
    assert_eq!(rt.state.data.snapshots, before.snapshots);
    let values = |d: &Data| d.holdings.iter().map(|h| h.value).collect::<Vec<_>>();
    assert_eq!(values(&rt.state.data), values(&before));
    assert!(shows_text(&rt.accessibility_json(), "not converted to CAD"));
}
