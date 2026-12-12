//! Headless tests for "Refresh prices", with canned answers: consent the first time, the
//! day's snapshot, a typed balance standing, undo, every failure state, the resting button.
//! Nothing here touches the network: the source is [`Canned`].

use std::sync::Arc;

use rune::Runtime;

use super::source::{Canned, parse_coingecko, parse_yahoo, path_segment, read_yahoo};
use super::{REST, State};
use crate::app::{App, Route};
use crate::model::prices::{Ask, By, Quote, QuoteError, RecordedBy};
use crate::model::{AccountId, Money, demo, demo_more};
use crate::testutil::{frames, node, press, runtime, shows_text, type_text};
use rune::Key;

pub(super) fn ok(price: f64, currency: &str) -> Result<Quote, QuoteError> {
    Ok(Quote { price, currency: currency.into(), at: 1_797_000_000 })
}

pub(super) fn ask(t: &str) -> Ask {
    Ask::Ticker(t.into())
}

/// The demo with holdings, on Net worth, with `answers` for prices.
pub(super) fn start(answers: Vec<(Ask, Result<Quote, QuoteError>)>) -> Runtime<App> {
    let mut app = App::scene(demo_more::held(), Route::NetWorth);
    app.price_source = Some(Arc::new(Canned(answers)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt
}

/// Runs frames until the refresh is over.
pub(super) fn finish(rt: &mut Runtime<App>) {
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

pub(super) fn id(rt: &Runtime<App>, name: &str) -> AccountId {
    rt.state.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

pub(super) fn all_good() -> Vec<(Ask, Result<Quote, QuoteError>)> {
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
    assert_eq!(sent, "Sent to Yahoo Finance (query1.finance.yahoo.com or query2.finance.yahoo.com): 4 symbols, and nothing else: AAPL, BND, VTI and VXUS.");
    assert!(node(&tree, "prices/consent/sent-coins").is_none(), "no coins in this book: CoinGecko isn't asked or named");
    assert!(shows_text(&tree, "Never sent: how much of anything you hold"));
    assert_eq!(rt.state.data, before);
    // "Not now" leaves everything as it was.
    rt.click("prices/consent/cancel");
    frames(&mut rt, 3);
    assert!(matches!(rt.state.prices.state, State::Idle) && !rt.state.data.settings.price_consent);
    // The book says its currency (a new book is US dollars), so the dialog doesn't ask for
    // it; agreeing is remembered in the book.
    rt.click("prices/refresh");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "prices/consent/currency-trigger").is_none() && !shows_text(&tree, "This book's currency"));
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
    rt.update(|s, _| s.data.allow_prices_in("USD"));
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
        s.data.allow_prices_in("USD");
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
fn a_balance_retyped_at_the_amount_offered_was_typed_by_hand_and_stands() {
    let mut rt = start(all_good());
    let (brokerage, roth) = (id(&rt, "Brokerage"), id(&rt, "Roth IRA"));
    let offered = rt.state.data.latest_snapshot().and_then(|s| s.balance(brokerage)).unwrap_or_else(|| panic!("a balance"));
    rt.update(move |s, _| {
        s.data.allow_prices_in("USD");
        s.open_update_balances(None);
        // The same amount, typed over what the form offered (grouped, where it was plain).
        if let Some(l) = s.networth.update.as_mut().and_then(|f| f.lines.iter_mut().find(|l| l.account == brokerage)) {
            let plain = l.amount.edit.text.clone();
            let retyped = offered.format("");
            assert_ne!(plain, retyped, "{plain} / {retyped}");
            l.amount.edit = rune::TextEdit::new(retyped);
        }
        s.submit_update_balances();
    });
    let typed = rt.state.data.latest_snapshot().cloned().unwrap_or_else(|| panic!("today"));
    assert_eq!((typed.balance(brokerage), typed.by(brokerage)), (Some(offered), Some(By::Typed)));
    assert_eq!(typed.by(roth), Some(By::Kept), "a line left alone wasn't typed");
    rt.update(|s, _| s.refresh_prices());
    finish(&mut rt);
    let snap = rt.state.data.latest_snapshot().cloned().unwrap_or_else(|| panic!("today"));
    assert_eq!((snap.balance(brokerage), snap.by(brokerage)), (Some(offered), Some(By::Typed)), "it stands");
    assert_eq!(snap.by(roth), Some(By::Priced));
}

#[test]
fn every_failure_has_its_own_words_and_changes_nothing_it_shouldnt() {
    // Offline: nothing changes, no snapshot.
    let offline: Vec<_> = ["VTI", "VXUS", "AAPL", "BND"].iter().map(|t| (ask(t), Err(QuoteError::Offline))).collect();
    let mut rt = start(offline);
    rt.update(|s, _| s.data.allow_prices_in("USD"));
    let before = rt.state.data.clone();
    rt.click("prices/refresh");
    finish(&mut rt);
    assert_eq!(rt.state.data.snapshots, before.snapshots);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No prices were refreshed. No answer came back."));
    assert!(node(&tree, "prices/banner/undo").is_none(), "nothing to undo");
    // Refused for now.
    let limited: Vec<_> = ["VTI", "VXUS", "AAPL", "BND"].iter().map(|t| (ask(t), Err(QuoteError::RateLimited))).collect();
    let mut rt = start(limited);
    rt.update(|s, _| {
        s.data.allow_prices_in("USD");
        s.refresh_prices();
    });
    finish(&mut rt);
    assert!(shows_text(&rt.accessibility_json(), "The price service is refusing requests for now (too many)."));
    // Some priced, one not found (absent from the canned answers), one in another currency.
    let partial = vec![(ask("VTI"), ok(300.0, "USD")), (ask("VXUS"), ok(55.0, "GBP")), (ask("AAPL"), Err(QuoteError::Unreadable))];
    let mut rt = start(partial);
    rt.update(|s, _| {
        s.data.allow_prices_in("USD");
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
        s.data.allow_prices_in("USD");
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
    let answers = super::Source::fetch(&Canned(all_good()), &[ask("VTI"), ask("BND")], "USD", &stop);
    assert!(answers.iter().all(|(_, r)| *r == Err(QuoteError::Stopped)));
    let mut d = demo_more::held();
    let before = d.clone();
    let (report, _) = d.apply_prices(demo::today(), &answers, "USD");
    assert!(!report.snapshot && d == before);
    assert_eq!(report.sole_failure(), Some(&QuoteError::Stopped));
}

/// Real answers from the two services, captured on 2026-12-11 and trimmed (`fixtures/`):
/// Yahoo's for AAPL and for gold futures (HTTP 200), its answer for an unknown symbol (HTTP
/// 404), and CoinGecko's simple price.
#[test]
fn the_services_real_answers_are_read() {
    let aapl = include_str!("fixtures/yahoo-aapl.json");
    assert_eq!(read_yahoo(200, aapl), Ok(Quote { price: 338.65, currency: "USD".into(), at: 1_797_022_801 }));
    let gold = include_str!("fixtures/yahoo-gold.json");
    assert_eq!(read_yahoo(200, gold), Ok(Quote { price: 3753.4, currency: "USD".into(), at: 1_797_026_395 }));
    // An unknown ticker arrives as a 404 whose body carries Yahoo's error: "not found", not
    // a generic failure. A 404 with any other body is still "not found".
    let unknown = include_str!("fixtures/yahoo-unknown.json");
    assert_eq!(read_yahoo(404, unknown), Err(QuoteError::Unknown));
    assert_eq!(parse_yahoo(unknown), Err(QuoteError::Unknown));
    assert_eq!(read_yahoo(404, "<html>Not Found</html>"), Err(QuoteError::Unknown));
    // Refused: plain text, HTTP 429.
    assert_eq!(read_yahoo(429, "Too Many Requests\n"), Err(QuoteError::RateLimited));
    assert_eq!(read_yahoo(500, "oops"), Err(QuoteError::Unreadable));
    assert_eq!(read_yahoo(200, "Too Many Requests\n"), Err(QuoteError::Unreadable));

    let cg = include_str!("fixtures/coingecko-simple-price.json");
    let ids: Vec<String> = ["bitcoin", "ethereum", "notacoinxyz"].iter().map(|s| (*s).to_owned()).collect();
    let read = parse_coingecko(cg, &ids, "usd");
    assert_eq!(read[0], ("bitcoin".to_owned(), Ok(Quote { price: 47_426.0, currency: "USD".into(), at: 1_797_047_828 })));
    assert_eq!(read[1].1, Ok(Quote { price: 1_456.7, currency: "USD".into(), at: 1_797_047_835 }));
    assert_eq!(read[2].1, Err(QuoteError::Unknown), "a coin CoinGecko leaves out of its answer");
    // Asked in a currency it didn't answer in, or answered with something else entirely.
    assert!(parse_coingecko(cg, &ids[..1], "XYZ").iter().all(|(_, r)| *r == Err(QuoteError::Unreadable)));
    assert!(parse_coingecko("Throttled", &ids, "usd").iter().all(|(_, r)| *r == Err(QuoteError::Unreadable)));
}

/// Coins and metal through the same button: the consent names both services and what each is
/// sent; metal is priced per troy ounce (grams converted); coins fail together.
#[test]
fn coins_and_metal_refresh_with_everything_else() {
    use crate::model::prices::Ask;
    let coin = |id: &str| Ask::Coin(id.into());
    let mut answers = all_good();
    answers.extend([(ask("GC=F"), ok(3_800.0, "USD")), (ask("SI=F"), ok(45.0, "USD")), (coin("bitcoin"), ok(50_000.0, "USD")), (coin("ethereum"), ok(1_500.0, "USD"))]);
    let mut app = App::scene(demo_more::hoard(), Route::NetWorth);
    app.price_source = Some(Arc::new(Canned(answers)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    let before = rt.state.data.clone();
    rt.click("prices/refresh");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let said = |key: &str| node(&tree, key).and_then(|n| n["name"].as_str()).unwrap_or_default().to_owned();
    assert_eq!(said("prices/consent/sent"), "Sent to Yahoo Finance (query1.finance.yahoo.com or query2.finance.yahoo.com): 6 symbols, and nothing else: AAPL, BND, GC=F, SI=F, VTI and VXUS.");
    assert_eq!(said("prices/consent/sent-coins"), "Sent to CoinGecko (api.coingecko.com): 2 coin ids and this book's currency code, and nothing else: bitcoin and ethereum.");
    rt.click("prices/consent/submit");
    finish(&mut rt);
    let d = &rt.state.data;
    let (exchange, wallet, safe) = (id(&rt, "Coinbase"), id(&rt, "Cold storage"), id(&rt, "Bullion"));
    // 0.04 BTC × 50,000 + 0.5 ETH × 1,500 = 2,750; the wallet's 0.1 BTC = 5,000.
    assert_eq!(d.holdings_of(exchange).map(|h| h.value).collect::<Vec<_>>(), [Money::from_cents(200_000), Money::from_cents(75_000)]);
    assert_eq!(d.holdings_of(wallet).map(|h| h.value).collect::<Vec<_>>(), [Money::from_cents(500_000)]);
    // 5 oz t of gold × 3,800 = 19,000; 5,000 g of silver = 160.7537 oz t × 45 = 7,233.92.
    assert_eq!(d.holdings_of(safe).map(|h| h.value).collect::<Vec<_>>(), [Money::from_cents(1_900_000), Money::from_cents(723_392)]);
    let moved = |a| d.latest_balance(a).unwrap_or_default() - before.latest_balance(a).unwrap_or_default();
    assert_eq!(moved(exchange), Money::from_cents(275_000 - 189_704 - 72_835));
    assert_eq!(moved(safe), Money::from_cents(1_900_000 + 723_392 - 1_876_700 - 705_467));
    assert!(shows_text(&rt.accessibility_json(), "8 of 8 prices refreshed"));

    // CoinGecko refuses: every coin fails the same way, and the rest is still refreshed.
    let mut answers = all_good();
    answers.extend([(ask("GC=F"), ok(3_800.0, "USD")), (ask("SI=F"), ok(45.0, "USD")), (coin("bitcoin"), Err(QuoteError::RateLimited)), (coin("ethereum"), Err(QuoteError::RateLimited))]);
    let mut app = App::scene(demo_more::hoard(), Route::NetWorth);
    app.data.allow_prices_in("USD");
    app.price_source = Some(Arc::new(Canned(answers)));
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.click("prices/refresh");
    finish(&mut rt);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "6 of 8 prices refreshed"));
    assert!(shows_text(&tree, "Not priced: bitcoin: refused for now (too many requests); ethereum: refused for now (too many requests)."));
    assert_eq!(rt.state.data.holdings_of(id(&rt, "Coinbase")).map(|h| h.value).collect::<Vec<_>>(), [Money::from_cents(189_704), Money::from_cents(72_835)], "left as they were");
}

/// What isn't a price is an error, never a panic.
#[test]
fn anything_else_is_an_error_not_a_panic() {
    for bad in ["", "<html>", "{}", r#"{"chart":{"result":[],"error":null}}"#, r#"{"chart":{"result":[{"meta":{"currency":"USD"}}],"error":null}}"#, r#"{"chart":{"result":[{"meta":{"regularMarketPrice":"12","currency":"USD"}}],"error":null}}"#] {
        assert_eq!(parse_yahoo(bad), Err(QuoteError::Unreadable), "{bad}");
    }
    assert_eq!((path_segment("GC=F"), path_segment("BRK-B"), path_segment("^GSPC"), path_segment("VOD.L")), ("GC%3DF".to_owned(), "BRK-B".to_owned(), "%5EGSPC".to_owned(), "VOD.L".to_owned()));
}

/// A taller window on `route`, so Settings' lines are all on screen.
pub(super) fn tall(data: crate::model::Data, route: Route, answers: Vec<(Ask, Result<Quote, QuoteError>)>) -> Runtime<App> {
    let mut app = App::scene(data, route);
    app.price_source = Some(Arc::new(Canned(answers)));
    let mut rt = crate::rune_app().init(move || app).headless_runtime((1180.0, 2200.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    rt
}

#[test]
fn undo_goes_once_something_has_been_edited_since() {
    use crate::model::holdings::{HoldingInput, Quantity};
    let mut rt = start(all_good());
    rt.update(|s, _| s.data.allow_prices_in("USD"));
    rt.click("prices/refresh");
    finish(&mut rt);
    assert!(node(&rt.accessibility_json(), "prices/banner/undo").is_some());
    // A holding added after the refresh: Undo would put the old list back and wipe it.
    let brokerage = id(&rt, "Brokerage");
    rt.update(move |s, _| {
        s.edit(|d| {
            d.add_holding(brokerage, HoldingInput { name: String::new(), ticker: "MSFT".into(), quantity: Quantity::parse("2").unwrap_or_default(), value: Money::from_cents(90_000), ..Default::default() });
        });
    });
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "prices/banner/undo").is_none(), "no longer offered");
    assert!(node(&rt.accessibility_json(), "prices/banner/dismiss").is_some());
    let edited = rt.state.data.clone();
    rt.update(|s, _| s.undo_refresh());
    assert!(rt.state.data == edited, "and does nothing if asked anyway");
}

#[test]
fn each_service_is_agreed_to_before_anything_goes_to_it() {
    use crate::model::holdings::{HoldingInput, Quantity};
    use crate::model::prices::Service;
    let mut answers = all_good();
    answers.push((Ask::Coin("bitcoin".into()), ok(50_000.0, "USD")));
    let mut rt = start(answers);
    // Tickers only: the consent names Yahoo, and that is all that is agreed to.
    rt.click("prices/refresh");
    frames(&mut rt, 3);
    rt.click("prices/consent/submit");
    finish(&mut rt);
    assert!(rt.state.data.agreed_to(Service::Yahoo) && !rt.state.data.agreed_to(Service::CoinGecko));
    // A coin is added later. The next refresh would reach CoinGecko: it asks first, naming
    // it and what it would be sent, and nothing is fetched meanwhile.
    let brokerage = id(&rt, "Brokerage");
    rt.update(move |s, _| {
        s.edit(|d| {
            d.add_holding(brokerage, HoldingInput { coin: "bitcoin".into(), quantity: Quantity::parse("0.01").unwrap_or_default(), value: Money::from_cents(40_000), ..Default::default() });
        });
        s.dismiss_prices();
        s.prices.rest_until = 0;
    });
    frames(&mut rt, 2);
    rt.click("prices/refresh");
    frames(&mut rt, 3);
    assert!(matches!(&rt.state.prices.state, State::Consent { services, .. } if *services == [Service::CoinGecko]), "asks before sending coin ids");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Refresh prices from another service?") && shows_text(&tree, "has asked only Yahoo Finance"));
    let coins = node(&tree, "prices/consent/sent-coins").and_then(|n| n["name"].as_str()).unwrap_or_default().to_owned();
    assert_eq!(coins, "Sent to CoinGecko (api.coingecko.com): 1 coin id and this book's currency code, and nothing else: bitcoin.");
    assert!(node(&tree, "prices/consent/sent").is_none(), "Yahoo was agreed to already");
    // "Not now": nothing was sent and nothing agreed.
    rt.click("prices/consent/cancel");
    frames(&mut rt, 3);
    assert!(!rt.state.data.agreed_to(Service::CoinGecko) && matches!(rt.state.prices.state, State::Idle));
    rt.click("prices/refresh");
    frames(&mut rt, 3);
    rt.click("prices/consent/submit");
    finish(&mut rt);
    assert!(rt.state.data.agreed_to(Service::CoinGecko));
    assert!(shows_text(&rt.accessibility_json(), "5 of 5 prices refreshed"));
}

#[test]
fn settings_can_only_turn_consent_off_and_a_book_without_a_currency_is_asked_from_the_list() {
    use crate::model::prices::Service;
    let mut rt = tall(demo_more::held(), Route::Settings, all_good());
    // Not agreed yet: there is nothing in Settings to turn it on with.
    let tree = rt.accessibility_json();
    assert!(node(&tree, "settings/price-consent").is_none() && node(&tree, "settings/price-consent-off").is_some());
    assert!(shows_text(&tree, "Refresh prices asks first"));
    // Agreed (through the dialog): the switch is there, and turns it off.
    rt.update(|s, _| {
        s.edit(|d| {
            d.agree_to(&[Service::Yahoo]);
            d.settings.currency_code = "USD".into();
        });
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Allowed for Yahoo Finance."));
    rt.click("settings/price-consent");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.services_to_ask(), [Service::Yahoo], "asked again before anything is sent");
    assert!(node(&rt.accessibility_json(), "settings/price-consent").is_none(), "and it can't be ticked back on here");
    // A file that doesn't say its currency (none was stored): a refresh asks for it, from the
    // list, rather than sending without one or guessing from "kr".
    rt.update(|s, _| {
        s.edit(|d| {
            d.agree_to(&[Service::Yahoo]);
            d.settings.currency_symbol = "kr".into();
            d.settings.currency_code.clear();
        });
        s.navigate(Route::NetWorth);
        s.refresh_prices();
    });
    frames(&mut rt, 3);
    assert!(matches!(&rt.state.prices.state, State::Consent { services, currency: None, .. } if services.is_empty()), "nothing new to agree to, only the currency");
    assert!(shows_text(&rt.accessibility_json(), "What is this book's currency?"));
    rt.click("prices/consent/submit");
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Choose this book's currency."));
    assert!(!rt.state.prices.running());
    // The list is the thirty, as `CODE symbol`; there is no field to type a code into.
    rt.click("prices/consent/currency-trigger");
    frames(&mut rt, 30);
    let tree = rt.accessibility_json();
    for x in &crate::model::currency::CURRENCIES {
        assert!(shows_text(&tree, &x.label()), "{}", x.label());
    }
    type_text(&mut rt, "SEK");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert!(matches!(&rt.state.prices.state, State::Consent { currency: Some(x), missing: false, .. } if x.code == "SEK"));
    assert_eq!(rt.state.data.settings.currency_code, "", "nothing is stored until Refresh prices is pressed");
    rt.click("prices/consent/submit");
    finish(&mut rt);
    assert_eq!((rt.state.data.settings.currency_code.as_str(), rt.state.data.symbol()), ("SEK", "kr"));
    // The prices came back in dollars: left as typed, and it says which currency.
    assert!(shows_text(&rt.accessibility_json(), "not converted to SEK"));
}
