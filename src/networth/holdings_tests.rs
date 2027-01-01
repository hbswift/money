//! Headless tests for an account's page and its holdings.

use rune::{Key, KeyEvent, Mods, Runtime};

use crate::app::{App, Route};
use crate::model::holdings::Quantity;
use crate::model::{AccountId, Money, demo_more};
use crate::testutil::{TempDir, frames, has_state, node, press, runtime, saved, shows_text, store, type_text};

fn start() -> Runtime<App> {
    let mut app = App::scene(demo_more::held(), Route::NetWorth);
    app.networth.tab = super::Tab::Accounts;
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt
}

fn id(rt: &Runtime<App>, name: &str) -> AccountId {
    rt.state.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

fn name_of(rt: &Runtime<App>, key: &str) -> String {
    let tree = rt.accessibility_json();
    node(&tree, key).and_then(|n| n["name"].as_str()).unwrap_or_else(|| panic!("{key} isn't shown")).to_owned()
}

fn open(rt: &mut Runtime<App>, name: &str) -> AccountId {
    let a = id(rt, name);
    rt.update(move |_, tx| tx.focus(format!("networth/account-{a}"), false));
    frames(rt, 1);
    press(rt, Key::Text(" ".into()));
    frames(rt, 2);
    assert_eq!(rt.state.networth.account, Some(a), "the row opens the account's page");
    a
}

#[test]
fn an_accounts_page_shows_its_holdings_unallocated_and_a_total_equal_to_the_balance() {
    let mut rt = start();
    let a = open(&mut rt, "Brokerage");
    let d = &rt.state.data;
    let al = d.allocation(a);
    let balance = d.latest_balance(a).unwrap_or_default();
    assert_eq!(al.allocated + al.unallocated, balance);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Fidelity · Investment"), "where it's held and what it is");
    assert_eq!(name_of(&rt, "networth/account/balance"), format!("Balance on Nov 1, 2026: {}", balance.format(crate::model::MoneyFmt::visible("$"))));
    assert_eq!(name_of(&rt, "networth/account/in-holdings"), format!("In 4 holdings: {}", al.allocated.format(crate::model::MoneyFmt::visible("$"))));
    assert_eq!(name_of(&rt, "networth/holdings/unallocated"), format!("Unallocated: {}", al.unallocated.format(crate::model::MoneyFmt::visible("$"))));
    assert_eq!(name_of(&rt, "networth/holdings/total"), format!("Brokerage: {}", balance.format(crate::model::MoneyFmt::visible("$"))));
    for h in d.holdings_of(a) {
        assert_eq!(name_of(&rt, &format!("networth/holding-{}", h.id)), format!("{}, {}", h.label(), h.value.format(crate::model::MoneyFmt::visible("$"))));
    }
    assert!(node(&tree, "networth/holdings/over-note").is_none());
    assert!(shows_text(&tree, "$291.40"), "the price a share works out to");

    // Back to Accounts; the sidebar's Net worth lands on Overview.
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    assert!(rt.state.networth.account.is_none());
    open(&mut rt, "Brokerage");
    rt.click("nav/networth");
    frames(&mut rt, 2);
    assert!(rt.state.networth.account.is_none() && rt.state.networth.tab == super::Tab::Overview);
    rt.click("networth/tabs/segment1");
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "networth/accounts").is_some());

    // An account without holdings works as it always has; a debt has no holdings at all.
    open(&mut rt, "401(k)");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No holdings yet") && node(&tree, "networth/account/in-holdings").is_none());
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    let mortgage = id(&rt, "Mortgage");
    rt.update(move |s, _| s.open_account(mortgage));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Owed on Nov 1, 2026"));
    assert!(node(&tree, "networth/holdings").is_none() && node(&tree, "networth/account/add-holding").is_none());
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn holdings_are_added_by_keyboard_with_command_enter_for_a_run() {
    let dir = TempDir::new("holdings");
    let mut app = App::new(demo_more::held(), Some(store(&dir.0)), crate::model::demo::today());
    app.route = Route::NetWorth;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let a = id(&rt, "401(k)");
    rt.update(move |s, _| s.open_account(a));
    frames(&mut rt, 2);
    rt.click("networth/holdings/empty-add");
    frames(&mut rt, 3);
    assert!(rt.state.networth.holding.is_some());
    assert!(crate::menu::dialog_open(&rt.state), "menu commands wait");
    // Focus starts in Ticker. Ticker, Tab, shares, Tab, value; Command-Enter saves and stays.
    type_text(&mut rt, "vti");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "62.5");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "18,212.50");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$291.40 a share."));
    let balance = rt.state.data.latest_balance(a).unwrap_or_default();
    let left = balance - Money::from_cents(1_821_250);
    assert_eq!(name_of(&rt, "networth/holding/after"), format!("401(k) after this: {} of {} left unallocated.", left.format(crate::model::MoneyFmt::visible("$")), balance.format(crate::model::MoneyFmt::visible("$"))));
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::CMD });
    frames(&mut rt, 2);
    let form = rt.state.networth.holding.as_ref().unwrap_or_else(|| panic!("still open"));
    assert!(form.kind == super::holding_form::FormKind::Ticker && form.ticker.edit.text.is_empty() && form.added.len() == 1);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Added VTI · $18,212.50."));
    let ticker = node(&tree, "networth/holding/ticker").and_then(|n| node(n, "input"));
    assert!(ticker.is_some_and(|n| has_state(n, "focused")), "focus is back in Ticker");

    // The next: something without a ticker is a name and an amount.
    rt.click("networth/holding/kind/segment3");
    frames(&mut rt, 3);
    type_text(&mut rt, "Stable value fund");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "40000");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.holding.is_none(), "Enter saves and closes");
    let held: Vec<(String, String, Money)> = rt.state.data.holdings_of(a).map(|h| (h.label().to_owned(), h.quantity.plain(), h.value)).collect();
    assert_eq!(held, [("VTI".to_owned(), "62.5".to_owned(), Money::from_cents(1_821_250)), ("Stable value fund".to_owned(), "0".to_owned(), Money::from_cents(4_000_000))]);
    assert_eq!(name_of(&rt, "networth/account/in-holdings"), "In 2 holdings: $58,212.50");

    // Saved with the book.
    rt.state.flush();
    let back = saved(&dir.0, "Home");
    assert_eq!(back.holdings_of(a).count(), 2);
    assert_eq!(back.holdings_of(a).next().map(|h| h.quantity), Quantity::parse("62.5").ok());
}

#[test]
fn bad_input_is_refused_inline() {
    let mut rt = start();
    let a = id(&rt, "Brokerage");
    let before = rt.state.data.holdings.len();
    rt.update(move |s, tx| {
        s.open_account(a);
        s.open_add_holding(a, tx);
    });
    frames(&mut rt, 3);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Enter a ticker, like VTI.") && shows_text(&tree, "Enter how many."));
    type_text(&mut rt, "not a ticker");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "1.123456789");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "12.345");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "A ticker is letters and digits"));
    assert!(shows_text(&tree, "Use at most eight decimal places."));
    assert!(shows_text(&tree, "Use at most two decimal places."));
    assert_eq!(rt.state.data.holdings.len(), before);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert!(rt.state.networth.holding.is_none());
}

#[test]
fn more_than_the_balance_is_flagged_and_one_button_records_the_holdings_total() {
    let mut rt = start();
    let a = id(&rt, "Roth IRA");
    rt.update(move |s, _| s.open_account(a));
    frames(&mut rt, 2);
    let al = rt.state.data.allocation(a);
    assert!(al.is_over());
    let net_worth = rt.state.data.current_totals().net_worth;
    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/holdings/over-note").is_some());
    assert!(node(&tree, "networth/holdings/unallocated").is_none(), "never a negative Unallocated");
    assert_eq!(name_of(&rt, "networth/holdings/over"), format!("The holdings come to {} more than the balance", al.over.format(crate::model::MoneyFmt::visible("$"))));
    assert_eq!(name_of(&rt, "networth/holdings/total"), format!("Roth IRA: {}", al.balance.format(crate::model::MoneyFmt::visible("$"))), "the balance stays the truth");

    // Adding to it is allowed, and the dialog says what will happen.
    rt.click("networth/account/add-holding");
    frames(&mut rt, 3);
    type_text(&mut rt, "BND");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "10");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "730.60");
    assert!(name_of(&rt, "networth/holding/after").contains("You can add it anyway"));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.holdings_of(a).count(), 3);
    assert_eq!(rt.state.data.current_totals().net_worth, net_worth, "net worth doesn't move");

    // One button records the holdings' total as today's balance.
    let total = rt.state.data.allocation(a).allocated;
    rt.click("networth/holdings/set-balance");
    frames(&mut rt, 3);
    let d = &rt.state.data;
    assert_eq!(d.latest_balance(a), Some(total));
    assert_eq!(d.latest_snapshot().map(|s| s.date), Some(crate::model::demo::today()));
    assert!(!d.allocation(a).is_over());
    assert_eq!(d.current_totals().net_worth, net_worth + al.over + Money::from_cents(73_060));
    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/holdings/over-note").is_none());
    assert_eq!(name_of(&rt, "networth/holdings/unallocated"), "Unallocated: $0.00");
}

#[test]
fn a_holding_is_edited_and_removed_from_its_row() {
    let mut rt = start();
    let a = open(&mut rt, "Brokerage");
    let aapl = rt.state.data.holdings_of(a).find(|h| h.ticker == "AAPL").map(|h| (h.id, h.value)).unwrap_or_else(|| panic!("AAPL"));
    let unallocated = rt.state.data.allocation(a).unallocated;
    rt.click(&format!("networth/holding-{}", aapl.0));
    frames(&mut rt, 3);
    let form = rt.state.networth.holding.as_ref().unwrap_or_else(|| panic!("the dialog opened"));
    assert_eq!((form.editing, form.ticker.value(), form.shares.value()), (Some(aapl.0), "AAPL", "26"));
    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/holding/secondary").is_none(), "no Add another when editing");
    let ticker = node(&tree, "networth/holding/ticker").and_then(|n| node(n, "input"));
    assert!(ticker.is_some_and(|n| has_state(n, "focused")), "editing from the holdings list starts in Ticker");
    // Fewer shares, a new value.
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.holding {
            f.shares.set_text("20");
            f.value.set_text("4843.60");
        }
    });
    rt.click("networth/holding/submit");
    frames(&mut rt, 3);
    let h = rt.state.data.holding(aapl.0).cloned().unwrap_or_else(|| panic!("still there"));
    assert_eq!((h.quantity.plain().as_str(), h.value), ("20", Money::from_cents(484_360)));
    // Remove: confirmed, its value goes back to Unallocated.
    rt.click(&format!("networth/holding-{}", aapl.0));
    frames(&mut rt, 3);
    rt.click("networth/holding/remove");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Its $4,843.60 goes back to Unallocated."));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.data.holding(aapl.0).is_none());
    assert_eq!(rt.state.data.allocation(a).unallocated, unallocated + aapl.1);
}

/// Item 5: a crypto account's holdings are coins from the bundled list (the CoinGecko id is
/// stored and shown), and physical metal is a metal and a weight, with what its price is said.
#[test]
fn coins_and_metal_are_added_from_the_same_dialog() {
    use crate::model::holdings::{Kind, Metal, WeightUnit};
    use crate::model::{AccountCategory, Data};
    let mut d = Data::new_file();
    let wallet = d.add_account("Cold storage", AccountCategory::Crypto);
    d.set_place(wallet, "Ledger Nano X");
    let safe = d.add_account("Bullion", AccountCategory::OtherAsset);
    d.record_balance(crate::model::demo::today(), wallet, Money::from_cents(500_000));
    d.record_balance(crate::model::demo::today(), safe, Money::from_cents(2_000_000));
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    assert!(shows_text(&rt.accessibility_json(), "Crypto"), "the kind is listed");
    rt.update(move |s, _| s.open_account(wallet));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Ledger Nano X · Crypto"), "its place is the wallet");
    // In a crypto account the dialog opens on Crypto, focus on how many.
    rt.click("networth/account/add-holding");
    frames(&mut rt, 3);
    let f = rt.state.networth.holding.clone().unwrap_or_else(|| panic!("the dialog"));
    assert_eq!((f.kind, f.coin.as_str()), (super::holding_form::FormKind::Coin, "bitcoin"));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Priced by CoinGecko as “bitcoin”."));
    type_text(&mut rt, "0.1");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "4,742.60");
    assert!(shows_text(&rt.accessibility_json(), "$47,426.00 a coin."));
    // Another coin for the next one: Command-Enter keeps the kind.
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::CMD });
    frames(&mut rt, 2);
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.holding {
            f.coin = "ethereum".into();
        }
    });
    type_text(&mut rt, "1.5");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    let held: Vec<(Kind, String, String, String)> = rt.state.data.holdings_of(wallet).map(|h| (h.kind(), h.coin.clone(), h.label().to_owned(), h.quantity.plain())).collect();
    assert_eq!(held, [(Kind::Coin, "bitcoin".to_owned(), "BTC".to_owned(), "0.1".to_owned()), (Kind::Coin, "ethereum".to_owned(), "ETH".to_owned(), "1.5".to_owned())]);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Bitcoin · CoinGecko id bitcoin") && shows_text(&tree, "No value yet"), "the id is shown; ETH has no value until one is typed or fetched");
    assert_eq!(rt.state.data.price_asks().len(), 2);

    // Metal: which, its weight, and the unit; the dialog and the page say what the price is.
    rt.update(move |s, tx| {
        s.open_account(safe);
        s.open_add_holding(safe, tx);
    });
    frames(&mut rt, 3);
    rt.click("networth/holding/kind/segment2");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "close to, but not, the spot price") && shows_text(&tree, "Coins and small bars sell for more than their metal"));
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.holding {
            f.metal = Metal::Silver;
        }
    });
    rt.click("networth/holding/unit/segment1");
    frames(&mut rt, 2);
    rt.update(|_, tx| tx.focus("networth/holding/shares", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "311.034768");
    // Tab passes the unit switch on the way to the value.
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "450");
    assert!(shows_text(&rt.accessibility_json(), "$45.00 a troy ounce (31.1 g)."), "ten troy ounces' worth");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    let h = rt.state.data.holdings_of(safe).next().cloned().unwrap_or_else(|| panic!("the silver"));
    assert_eq!((h.kind(), h.unit, h.label(), h.quantity_words(crate::model::MoneyFmt::visible("$")).as_str()), (Kind::Metal(Metal::Silver), WeightUnit::Gram, "Silver", "311.034768 g"));
    assert_eq!(h.ask(), Some(crate::model::prices::Ask::Ticker("SI=F".into())), "priced from the futures symbol");
    assert!((h.priced_quantity() - 10.0).abs() < 1e-9);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/holdings/metal-note").is_some() && shows_text(&tree, "priced from SI=F futures"));
    // A weight is needed.
    rt.update(move |s, tx| {
        s.open_add_holding(safe, tx);
        if let Some(f) = &mut s.networth.holding {
            f.kind = super::holding_form::FormKind::Metal;
        }
        s.submit_holding();
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Enter how many."));
}

#[test]
fn old_books_read_without_the_new_kinds_and_new_ones_round_trip() {
    use crate::model::holdings::{Holding, Kind, Metal};
    use crate::model::{Account, AccountCategory, AccountKind};
    let old: Holding = serde_json::from_str(r#"{"id":9,"account":2,"ticker":"VTI","quantity":"3","value":90000}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((old.kind(), old.coin.as_str(), old.metal), (Kind::Ticker, "", None));
    assert!(!serde_json::to_string(&old).unwrap_or_default().contains("coin"), "nothing new is written for it");
    let d = demo_more::hoard();
    let back: crate::model::Data = serde_json::from_str(&serde_json::to_string(&d).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.holdings, d.holdings);
    let crypto: Account = serde_json::from_str(r#"{"id":1,"name":"Coinbase","category":"crypto"}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((crypto.category, crypto.kind()), (AccountCategory::Crypto, AccountKind::Asset));
    assert_eq!(Metal::ALL.map(Metal::symbol), ["GC=F", "SI=F", "PL=F", "PA=F"]);
    assert!(crate::model::coins::COINS.iter().all(|(s, n, id)| !s.is_empty() && !n.is_empty() && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')));
    assert_eq!(crate::model::coins::picker_label("bitcoin"), "Bitcoin · BTC · bitcoin");
}

#[test]
fn holdings_in_an_account_with_no_balance_yet_say_so() {
    use crate::model::holdings::{HoldingInput, Quantity};
    let mut data = crate::model::Data::new_file();
    let a = data.add_account("New brokerage", crate::model::AccountCategory::Investment);
    data.add_holding(a, HoldingInput { name: String::new(), ticker: "VTI".into(), quantity: Quantity::parse("10").unwrap_or_default(), value: Money::from_cents(290_000), ..Default::default() });
    let mut app = App::scene(data, Route::NetWorth);
    app.networth.account = Some(a);
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "The holdings come to $2,900.00, but this account has no balance recorded yet"));
    assert!(!shows_text(&tree, "recorded on ."), "not a sentence with a missing date");
    assert!(!shows_text(&tree, "more than the balance of $0.00"));
    // With a balance recorded the note is the usual one, with its date.
    rt.update(move |s, _| {
        s.edit(|d| {
            d.record_balance(crate::model::demo::today(), a, Money::from_cents(100_000));
        });
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "$1,900.00 more than the balance of $1,000.00 recorded on Nov 20, 2026."));
}

#[test]
fn refresh_prices_isnt_offered_on_a_page_it_wouldnt_price() {
    // An active asset with ticker holdings (and the book's Prices switch on): the button is
    // on its page.
    let mut held = demo_more::held();
    held.allow_prices_in("USD");
    let mut rt = runtime(App::scene(held, Route::NetWorth));
    let brokerage = rt.state.data.accounts.iter().find(|a| a.name == "Brokerage").map(|a| a.id).unwrap_or_else(|| panic!("Brokerage"));
    rt.update(move |s, _| s.networth.account = Some(brokerage));
    rt.frame(0.0);
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "prices/refresh").is_some());
    // Archived: a refresh skips its holdings, so the button isn't there (it is on Net worth,
    // for the other accounts).
    rt.update(move |s, _| s.edit(|d| d.set_archived(brokerage, true)));
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "prices/refresh").is_none(), "not on an archived account's page");
    // Changed into a debt: the same.
    rt.update(move |s, _| {
        s.edit(|d| {
            d.set_archived(brokerage, false);
            d.update_account(brokerage, "Margin loan", crate::model::AccountCategory::Loan);
        });
    });
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "prices/refresh").is_none(), "not on a debt's page");
    rt.update(|s, _| s.close_account());
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "prices/refresh").is_some(), "still on Net worth: the Roth IRA has holdings");
}

#[test]
fn range_and_sort_change_the_view_without_reordering_the_books_holdings() {
    let mut rt = start();
    let a = open(&mut rt, "Brokerage");
    let original: Vec<_> = rt.state.data.holdings_of(a).map(|h| h.id).collect();
    rt.click("networth/account/range/segment0");
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.account_range, crate::ui::plot::Range::SixMonths);
    rt.click("networth/holdings/order-trigger");
    frames(&mut rt, 4);
    rt.click_by_role("option", "By name");
    frames(&mut rt, 4);
    assert_eq!(rt.state.networth.holding_order, super::holdings::Order::Name);
    let ordinate = |ticker: &str| {
        let h = rt.state.data.holdings_of(a).find(|h| h.label() == ticker).unwrap_or_else(|| panic!("{ticker}"));
        rt.presented(&format!("networth/holding-{}", h.id)).unwrap_or_else(|| panic!("no row")).0[1]
    };
    assert!(ordinate("AAPL") < ordinate("VTI"));
    assert_eq!(rt.state.data.holdings_of(a).map(|h| h.id).collect::<Vec<_>>(), original);
    assert_eq!(rt.state.data.allocation(a).unallocated, Money::from_cents(177_757));
}

/// Astra 19, Gemini 15: a holding's page has one row per account, metal in troy ounces with
/// one comparable price, and a sub-cent price to its own precision.
#[test]
fn a_holdings_page_compares_like_with_like_per_account() {
    let mut app = App::scene(crate::model::Data::new_file(), Route::NetWorth);
    let scene = crate::networth::scenes_holdings::SCENES.iter().find(|(n, _)| *n == "networth-holdings-metals").unwrap_or_else(|| panic!("scene"));
    (scene.1)(&mut app);
    app.networth.portfolio.group = Some("metal:gold".into());
    let brokerage = app.data.accounts.iter().find(|a| a.name == "Brokerage").map(|a| a.id).unwrap_or_else(|| panic!("Brokerage"));
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let row = node(&tree, &format!("networth/portfolio/position-{brokerage}")).unwrap_or_else(|| panic!("no Brokerage row: {tree}"));
    assert!(shows_text(row, "2 oz t") && shows_text(row, "$2,650.00"), "{row}");
    assert!(shows_text(&tree, "Value per troy ounce"), "{tree}");
    assert!(!shows_text(&tree, "Prices vary"), "{tree}");
    assert_eq!(crate::model::holdings::Holding::price_words(0.0042, crate::model::MoneyFmt::visible("$")), "$0.0042");
}

#[test]
fn a_missing_cost_has_room_for_its_help_and_add_cost_focuses_the_cost() {
    let mut data = demo_more::held();
    let account = data.accounts.iter().find(|a| a.name == "Brokerage").unwrap().id;
    let holding = data.holdings.iter_mut().find(|h| h.account == account && h.ticker == "VTI").unwrap();
    holding.name.clear(); // A single-line name, as in a new book.
    holding.cost = None;
    let id = holding.id;
    let mut app = App::scene(data, Route::NetWorth);
    app.open_account(account);
    app.networth.cost_view = true;
    let mut rt = crate::rune_app().init(move || app).headless_runtime((860.0, 1250.0), rune::Env::new(true, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    let [x, y, _, height] = rt.presented(&format!("networth/holdings/cost-{id}")).unwrap().0;
    rt.pointer_move(x + 28.0, y + height * 0.5);
    frames(&mut rt, 60);
    let (words, [left, _, width, _]) = rt.help_tooltip().expect("holding name has cost help");
    assert_eq!(words, "Cost basis not entered");
    assert!(left >= 0.0 && left + width <= 860.0);
    rt.click(&format!("networth/holdings/add-cost-{id}"));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let cost = node(&tree, "networth/holding/cost").and_then(|n| node(n, "input"));
    assert!(cost.is_some_and(|n| has_state(n, "focused")));
}

#[test]
fn an_asset_made_a_debt_keeps_its_holdings_in_the_file_but_counts_them_nowhere() {
    use crate::model::accounts::{AccountCategory, Balance};
    use crate::model::holdings::HoldingInput;
    use crate::model::{Data, Date};
    let mut d = Data::new_file();
    let margin = d.add_account("Margin", AccountCategory::Investment);
    let today = crate::model::demo::today();
    d.upsert_snapshot(Date::new(2026, 3, 1).unwrap(), "", vec![Balance { account: margin, amount: Money::from_units(50_000), by: Default::default() }]);
    d.add_holding(margin, HoldingInput { ticker: "VTI".into(), quantity: Quantity::parse("100").unwrap(), value: Money::from_units(30_000), ..Default::default() });
    assert!(d.update_account(margin, "Margin", AccountCategory::Loan));
    assert_eq!(d.holdings.len(), 1, "kept in the file");
    assert_eq!(d.holdings_of(margin).count(), 0);
    let al = d.allocation(margin);
    assert_eq!((al.holdings, al.allocated, al.unallocated, al.over), (0, Money::ZERO, Money::from_units(50_000), Money::ZERO));
    assert!(!d.set_balance_to_holdings(margin, today));
    assert!(d.portfolio(crate::model::portfolio::By::Holding, None).groups.is_empty());
    let mut app = App::scene(d.clone(), Route::NetWorth);
    app.open_account(margin);
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    // Its page read "In 1 holding: $30,000" and "Unallocated: $20,000" against the amount owed.
    assert!(node(&tree, "networth/account/in-holdings").is_none(), "{tree}");
    assert!(node(&tree, "networth/account/unallocated").is_none());
    assert!(!shows_text(&tree, "$30,000"));
    // Made an asset again, they are back.
    assert!(d.update_account(margin, "Margin", AccountCategory::Investment));
    assert_eq!(d.allocation(margin).allocated, Money::from_units(30_000));
}
