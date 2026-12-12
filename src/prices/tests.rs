//! Headless tests for "Refresh prices", with canned answers: consent the first time, the
//! day's snapshot, a typed balance standing, undo, every failure state, the resting button.
//! Nothing here touches the network: the source is [`Canned`].

use std::sync::Arc;

use rune::Runtime;

use super::source::{Canned, parse_yahoo, path_segment};
use super::{REST, State};
use crate::app::{App, Route};
use crate::model::prices::{Ask, By, Quote, QuoteError, RecordedBy};
use crate::model::{AccountId, Money, demo, demo_more};
use crate::testutil::{frames, node, runtime, shows_text};

fn ok(price: f64, currency: &str) -> Result<Quote, QuoteError> {
    Ok(Quote { price, currency: currency.into(), at: 1_797_000_000 })
}

fn ask(t: &str) -> Ask {
    Ask::Ticker(t.into())
}

/// The demo with holdings, on Net worth, with `answers` for prices.
fn start(answers: Vec<(Ask, Result<Quote, QuoteError>)>) -> Runtime<App> {
    let mut app = App::scene(demo_more::held(), Route::NetWorth);
    app.price_source = Some(Arc::new(Canned(answers)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt
}

/// Runs frames until the refresh is over.
fn finish(rt: &mut Runtime<App>) {
    for _ in 0..2_000 {
        rt.frame(crate::testutil::DT);
        if !rt.state.prices.running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    frames(rt, 2);
    assert!(!rt.state.prices.running(), "the refresh finished");
}

fn id(rt: &Runtime<App>, name: &str) -> AccountId {
    rt.state.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

fn all_good() -> Vec<(Ask, Result<Quote, QuoteError>)> {
    vec![(ask("VTI"), ok(300.0, "USD")), (ask("VXUS"), ok(70.0, "USD")), (ask("AAPL"), ok(250.0, "USD")), (ask("BND"), ok(73.0, "USD"))]
}

#[test]
fn the_first_refresh_asks_first_and_says_exactly_what_is_sent() {
    let mut rt = start(all_good());
    let before = rt.state.data.clone();
    rt.click("prices/refresh");
    frames(&mut rt, 3);
    // Nothing is fetched yet: a consent, once per book.
    assert!(matches!(rt.state.prices.state, State::Consent { .. }));
    assert!(crate::menu::dialog_open(&rt.state));
    let tree = rt.accessibility_json();
    let sent = node(&tree, "prices/consent/sent").and_then(|n| n["name"].as_str()).unwrap_or_default().to_owned();
    assert_eq!(sent, "Sent to Yahoo Finance (query1.finance.yahoo.com): 4 symbols, and nothing else: AAPL, BND, VTI and VXUS.");
    assert!(shows_text(&tree, "Never sent: how many shares you hold"));
    assert_eq!(rt.state.data, before);
    // "Not now" leaves everything as it was.
    rt.click("prices/consent/cancel");
    frames(&mut rt, 3);
    assert!(matches!(rt.state.prices.state, State::Idle) && !rt.state.data.settings.price_consent);
    // A currency that isn't a code is refused; then consent is remembered in the book.
    rt.click("prices/refresh");
    frames(&mut rt, 3);
    rt.update(|s, _| {
        if let State::Consent { code } = &mut s.prices.state {
            code.edit = rune::TextEdit::new("dollars");
        }
        s.confirm_price_consent();
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Enter the currency's three-letter code, like USD."));
    rt.update(|s, _| {
        if let State::Consent { code } = &mut s.prices.state {
            code.edit = rune::TextEdit::new("usd");
        }
    });
    rt.click("prices/consent/submit");
    finish(&mut rt);
    let d = &rt.state.data;
    assert!(d.settings.price_consent && d.settings.currency_code == "USD");
    assert!(matches!(rt.state.prices.state, State::Done(_)));
    // The next time it just refreshes (after its minute's rest).
    rt.update(|s, _| {
        s.dismiss_prices();
        s.prices.rest_until = 0;
        s.refresh_prices();
    });
    assert!(rt.state.prices.running() || matches!(rt.state.prices.state, State::Done(_)));
    finish(&mut rt);
}

#[test]
fn a_refresh_is_todays_snapshot_and_can_be_undone() {
    let mut rt = start(all_good());
    rt.update(|s, _| s.data.settings.price_consent = true);
    let (brokerage, roth, checking) = (id(&rt, "Brokerage"), id(&rt, "Roth IRA"), id(&rt, "Everyday Checking"));
    let before = rt.state.data.clone();
    let was = before.latest_balance(brokerage).unwrap_or_default();
    rt.click("prices/refresh");
    finish(&mut rt);
    let d = &rt.state.data;
    let snap = d.latest_snapshot().cloned().unwrap_or_else(|| panic!("a snapshot"));
    assert_eq!((snap.date, snap.recorded_by()), (demo::today(), RecordedBy::Refresh));
    assert_eq!(d.snapshots.len(), before.snapshots.len() + 1);
    // Brokerage: 135 × 300 + 240 × 70 + 26 × 250 + 60 × 73 = 68,180; it held 66,399.28.
    let moved = Money::from_cents(6_818_000 - 6_639_928);
    assert_eq!((snap.balance(brokerage), snap.by(brokerage)), (Some(was + moved), Some(By::Priced)));
    assert_eq!(d.allocation(brokerage).unallocated, before.allocation(brokerage).unallocated, "Unallocated is left alone");
    // Roth: its VTI is repriced (100 × 300, up 860); its fund without a ticker isn't.
    assert_eq!(snap.balance(roth), before.latest_balance(roth).map(|m| m + Money::from_cents(86_000)));
    // Accounts without tickers are carried forward, and the table says so.
    assert_eq!((snap.balance(checking), snap.by(checking)), (before.latest_balance(checking), Some(By::Carried)));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "4 of 4 prices refreshed") && shows_text(&tree, "saved as today's snapshot"));
    assert!(shows_text(&tree, "carried forward"));
    assert!(rt.state.is_dirty() || !rt.state.saves());
    // The button rests for a minute.
    assert!(node(&tree, "prices/refresh").is_some_and(|n| crate::testutil::has_state(n, "disabled")));
    assert_eq!(rt.state.prices.rest_until, rt.state.vault_now() + REST);
    rt.update(|s, _| s.refresh_prices());
    assert!(!rt.state.prices.running(), "pressing again does nothing yet");
    // Snapshots says how each was recorded.
    rt.update(|s, _| s.networth.tab = crate::networth::Tab::Snapshots);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Recorded by") && shows_text(&tree, "Price refresh") && shows_text(&tree, "Typed"));
    // Undo puts the snapshots and the holdings back.
    rt.click("prices/banner/undo");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.snapshots, before.snapshots);
    assert_eq!(rt.state.data.holdings, before.holdings);
    assert!(node(&rt.accessibility_json(), "prices/banner").is_none());
}

#[test]
fn a_balance_typed_today_stands_and_the_banner_says_so() {
    let mut rt = start(all_good());
    let brokerage = id(&rt, "Brokerage");
    rt.update(move |s, _| {
        s.data.settings.price_consent = true;
        // Typed in Update balances this morning: the brokerage line changed, the rest left.
        s.open_update_balances(None);
        if let Some(l) = s.networth.update.as_mut().and_then(|f| f.lines.iter_mut().find(|l| l.account == brokerage)) {
            l.amount.edit = rune::TextEdit::new("70000");
        }
        s.submit_update_balances();
    });
    let typed = rt.state.data.latest_snapshot().cloned().unwrap_or_else(|| panic!("today"));
    assert_eq!(typed.by(brokerage), Some(By::Typed));
    assert!(typed.balances.iter().filter(|b| b.account != brokerage).all(|b| b.by == By::Kept), "lines left as offered weren't typed");
    rt.update(|s, _| s.refresh_prices());
    finish(&mut rt);
    let snap = rt.state.data.latest_snapshot().cloned().unwrap_or_else(|| panic!("today"));
    assert_eq!((snap.balance(brokerage), snap.by(brokerage)), (Some(Money::from_cents(7_000_000)), Some(By::Typed)), "it stands");
    assert_eq!(snap.recorded_by(), RecordedBy::Both);
    assert_eq!(rt.state.data.snapshots.len(), 19, "one snapshot for the day");
    let roth = id(&rt, "Roth IRA");
    assert_eq!(snap.by(roth), Some(By::Priced), "an account that wasn't typed is repriced");
    assert!(shows_text(&rt.accessibility_json(), "Brokerage kept the balance typed today; its holdings were repriced."));
}

#[test]
fn every_failure_has_its_own_words_and_changes_nothing_it_shouldnt() {
    // Offline: nothing changes, no snapshot.
    let offline: Vec<_> = ["VTI", "VXUS", "AAPL", "BND"].iter().map(|t| (ask(t), Err(QuoteError::Offline))).collect();
    let mut rt = start(offline);
    rt.update(|s, _| s.data.settings.price_consent = true);
    let before = rt.state.data.clone();
    rt.click("prices/refresh");
    finish(&mut rt);
    assert_eq!(rt.state.data.snapshots, before.snapshots);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No prices were refreshed. Yahoo Finance didn't answer."));
    assert!(node(&tree, "prices/banner/undo").is_none(), "nothing to undo");
    // Refused for now.
    let limited: Vec<_> = ["VTI", "VXUS", "AAPL", "BND"].iter().map(|t| (ask(t), Err(QuoteError::RateLimited))).collect();
    let mut rt = start(limited);
    rt.update(|s, _| {
        s.data.settings.price_consent = true;
        s.refresh_prices();
    });
    finish(&mut rt);
    assert!(shows_text(&rt.accessibility_json(), "Yahoo Finance is refusing requests for now (too many)."));
    // Some priced, one not found (absent from the canned answers), one in another currency.
    let partial = vec![(ask("VTI"), ok(300.0, "USD")), (ask("VXUS"), ok(55.0, "GBP")), (ask("AAPL"), Err(QuoteError::Unreadable))];
    let mut rt = start(partial);
    rt.update(|s, _| {
        s.data.settings.price_consent = true;
        s.refresh_prices();
    });
    finish(&mut rt);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "2 of 4 prices refreshed"));
    assert!(shows_text(&tree, "Not priced: AAPL: an answer Money couldn't read; BND: not found."));
    assert!(shows_text(&tree, "Left as typed, not converted to USD: VXUS (priced in GBP)."));
    let brokerage = id(&rt, "Brokerage");
    let vxus = rt.state.data.holdings_of(brokerage).find(|h| h.ticker == "VXUS").cloned().unwrap_or_else(|| panic!("VXUS"));
    assert_eq!(vxus.value, Money::from_cents(1_638_000), "left as typed");
    rt.update(move |s, _| s.open_account(brokerage));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "priced in GBP, not converted") && shows_text(&tree, "prices from"));
    // No source at all (a scene): it says it couldn't ask rather than pretend.
    let mut rt = runtime(App::scene(demo_more::held(), Route::NetWorth));
    rt.update(|s, _| {
        s.data.settings.price_consent = true;
        s.refresh_prices();
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "No prices were refreshed."));
}

#[test]
fn a_book_without_tickers_has_no_button_and_stopping_asks_for_no_more() {
    let rt = {
        let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
        rt.frame(0.0);
        rt
    };
    assert!(node(&rt.accessibility_json(), "prices/refresh").is_none());
    // Stopped before anything was asked: every answer is "stopped", and nothing changes.
    let stop = std::sync::atomic::AtomicBool::new(true);
    let answers = super::Source::fetch(&Canned(all_good()), &[ask("VTI"), ask("BND")], &stop);
    assert!(answers.iter().all(|(_, r)| *r == Err(QuoteError::Stopped)));
    let mut d = demo_more::held();
    let before = d.clone();
    let (report, _) = d.apply_prices(demo::today(), &answers);
    assert!(!report.snapshot && d == before);
    assert_eq!(report.sole_failure(), Some(&QuoteError::Stopped));
}

/// The shapes Yahoo's chart endpoint answers with (from its long-standing public behaviour;
/// see TODO.md for what could be confirmed at build time).
#[test]
fn yahoos_answers_are_read_and_anything_else_is_an_error_not_a_panic() {
    let good = r#"{"chart":{"result":[{"meta":{"currency":"USD","symbol":"GC=F","exchangeName":"CMX","instrumentType":"FUTURE","regularMarketTime":1797040000,"regularMarketPrice":3753.4,"chartPreviousClose":3700.1},"timestamp":[1797040000],"indicators":{"quote":[{}]}}],"error":null}}"#;
    assert_eq!(parse_yahoo(good), Ok(Quote { price: 3753.4, currency: "USD".into(), at: 1_797_040_000 }));
    let missing = r#"{"chart":{"result":null,"error":{"code":"Not Found","description":"No data found, symbol may be delisted"}}}"#;
    assert_eq!(parse_yahoo(missing), Err(QuoteError::Unknown));
    for bad in ["", "Too Many Requests", "<html>", "{}", r#"{"chart":{"result":[],"error":null}}"#, r#"{"chart":{"result":[{"meta":{"currency":"USD"}}],"error":null}}"#, r#"{"chart":{"result":[{"meta":{"regularMarketPrice":"12","currency":"USD"}}],"error":null}}"#] {
        assert_eq!(parse_yahoo(bad), Err(QuoteError::Unreadable), "{bad}");
    }
    assert_eq!((path_segment("GC=F"), path_segment("BRK-B"), path_segment("^GSPC"), path_segment("VOD.L")), ("GC%3DF".to_owned(), "BRK-B".to_owned(), "%5EGSPC".to_owned(), "VOD.L".to_owned()));
}
