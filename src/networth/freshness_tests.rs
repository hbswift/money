//! Headless UI tests for Balance dates, account provenance, and Update balances review flow.

use rune::Key;

use super::{AccountsView, FreshnessFilter, Tab};
use crate::app::{App, Route};
use crate::model::prices::By;
use crate::model::{AccountCategory, Balance, Data, Date, Money, demo};
use crate::testutil::{frames, node, press, runtime, shows_text, type_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

fn bal(account: crate::model::AccountId, cents: i64, by: By) -> Balance {
    Balance { account, amount: Money::from_cents(cents), by }
}

/// Acceptance check: in a book where a price refresh updates investments today and carries
/// yesterday's checking balance, checking keeps yesterday's date in Balance dates, on its
/// account page, and in Update balances; reviewing opens the existing update form focused on
/// checking and saves both accounts cleanly.
#[test]
fn price_refresh_carries_yesterdays_checking_keeping_its_earlier_date_end_to_end() {
    let mut app = App::scene(super::scenes_freshness::yesterday_carried_sample(), Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    let checking = app.data.accounts.iter().find(|a| a.name == "Everyday Checking").unwrap().id;
    let brokerage = app.data.accounts.iter().find(|a| a.name == "Brokerage").unwrap().id;
    let mut rt = runtime(app);
    rt.frame(0.0);

    // Switch Accounts from Compare to Balance dates.
    rt.click("networth/accounts-mode/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.accounts_view, AccountsView::Freshness);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "1 balance carried forward"));
    assert!(shows_text(&tree, "Review 1 balance"));
    let chk_row = node(&tree, &format!("networth/freshness/account-{checking}")).expect("checking row");
    assert!(shows_text(chk_row, "Carried forward"));
    assert!(shows_text(chk_row, "Nov 19, 2026"), "checking retains yesterday's date: {chk_row}");
    let brk_row = node(&tree, &format!("networth/freshness/account-{brokerage}")).expect("brokerage row");
    assert!(shows_text(brk_row, "Prices refreshed"));
    assert!(shows_text(brk_row, "Nov 20, 2026"));

    // Filter to Carried forward · 1: checking stays visible, brokerage is filtered out.
    rt.click("networth/freshness/filter/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.freshness_filter, FreshnessFilter::Attention);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/freshness/account-{checking}")).is_some());
    assert!(node(&tree, &format!("networth/freshness/account-{brokerage}")).is_none());

    // Opening checking's own page also retains yesterday's date and explains it was carried.
    rt.click(&format!("networth/freshness/account-{checking}"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Balance on Nov 19, 2026"));
    assert!(shows_text(&tree, "Carried forward in Nov 20, 2026 snapshot · typed Nov 19, 2026"));
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.accounts_view, AccountsView::Freshness);

    // Click "Review 1 balance" -> opens Update balances focused on Checking with Brokerage preserved.
    rt.click("networth/freshness/review");
    frames(&mut rt, 3);
    assert!(rt.state.networth.update.is_some());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Carried · Nov 19"), "Update balances shows checking's earlier date");
    assert!(shows_text(&tree, "Showing 1 of 2 accounts. Other balances stay unchanged when saved."));
    assert!(node(&tree, &format!("networth/update/amount-{checking}")).is_some());
    assert!(node(&tree, &format!("networth/update/amount-{brokerage}")).is_none(), "filtered to review");

    // Retype the exact same checking balance to confirm it unchanged and save.
    type_text(&mut rt, "3278.07");
    frames(&mut rt, 1);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Typed · unchanged"));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.networth.update.is_none());

    // Both accounts are in today's snapshot: checking is now Typed (today), brokerage stays Priced.
    let latest = rt.state.data.latest_snapshot().unwrap();
    assert_eq!(latest.date, day(2026, 11, 20));
    assert_eq!(latest.by(checking), Some(By::Typed));
    assert_eq!(latest.by(brokerage), Some(By::Priced));

    // Balance dates now shows no carried-forward balances and lists checking as Typed · unchanged.
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No balances carried forward"));
    let chk_row = node(&tree, &format!("networth/freshness/account-{checking}")).expect("checking row");
    assert!(shows_text(chk_row, "Typed · unchanged"));
    assert!(shows_text(chk_row, "Nov 20, 2026"));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn distinguishes_confirmed_unchanged_kept_missing_and_recorded_zero_in_ui() {
    let mut d = Data::new_file();
    let confirmed = d.add_account("Confirmed Checking", AccountCategory::Cash);
    let kept = d.add_account("Kept Home", AccountCategory::Property);
    let missing = d.add_account("Skipped Card", AccountCategory::CreditCard);
    let zero = d.add_account("Zero Card", AccountCategory::CreditCard);

    d.upsert_snapshot(
        day(2026, 11, 1),
        "",
        vec![
            bal(confirmed, 100_000, By::Typed),
            bal(kept, 50_000_000, By::Typed),
            bal(missing, 50_000, By::Typed),
            bal(zero, 25_000, By::Typed),
        ],
    );
    d.upsert_snapshot(
        day(2026, 11, 20),
        "",
        vec![
            bal(confirmed, 100_000, By::Typed),
            bal(kept, 50_000_000, By::Kept),
            bal(zero, 0, By::Typed),
        ],
    );

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();

    let c = node(&tree, &format!("networth/freshness/account-{confirmed}")).unwrap();
    assert!(shows_text(c, "Typed · unchanged"));
    assert!(shows_text(c, "Nov 20, 2026"));

    let k = node(&tree, &format!("networth/freshness/account-{kept}")).unwrap();
    assert!(shows_text(k, "Kept unchanged"));
    assert!(shows_text(k, "Nov 1, 2026"), "kept retains its earlier typed date");

    let m = node(&tree, &format!("networth/freshness/account-{missing}")).unwrap();
    assert!(shows_text(m, "Not recorded"));
    assert!(!shows_text(m, "$0.00"), "missing is never shown as zero");

    let z = node(&tree, &format!("networth/freshness/account-{zero}")).unwrap();
    assert!(shows_text(z, "Typed"));
    assert!(shows_text(z, "$0.00"), "recorded zero is shown as $0.00");
    assert!(shows_text(z, "Nov 20, 2026"));
}

#[test]
fn read_only_newer_book_hides_review_button_and_renders_balance_dates() {
    let mut d = super::scenes_freshness::freshness_sample();
    d.level = crate::model::LEVEL + 1;
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "3 balances carried forward"));
    assert!(node(&tree, "networth/freshness/review").is_none(), "no edit action in read-only book");
}

#[test]
fn update_balances_review_filter_can_expand_to_all_accounts() {
    let mut app = App::scene(super::scenes_freshness::freshness_sample(), Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let checking = app.data.accounts.iter().find(|a| a.name == "Everyday Checking").unwrap().id;
    let home = app.data.accounts.iter().find(|a| a.name == "Home").unwrap().id;
    let mut rt = runtime(app);
    rt.frame(0.0);

    rt.click("networth/freshness/review");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/update/amount-{home}")).is_some());
    assert!(node(&tree, &format!("networth/update/amount-{checking}")).is_none());

    // Switch filter inside Update balances to All · 8.
    rt.click("networth/update/review-filter/segment0");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/update/amount-{checking}")).is_some());
    assert!(shows_text(&tree, "Showing all 8 accounts."));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn balance_dates_shows_clear_summary_when_all_balances_were_typed() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "All 11 balances typed"));
    assert!(node(&tree, "networth/freshness/review").is_none());
    assert!(node(&tree, "networth/freshness/filter").is_none());
}
