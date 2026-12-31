//! Additional headless UI regression tests for Balance dates and Update balances provenance.

use super::{AccountsView, FreshnessFilter, Tab};
use crate::app::{App, Route};
use crate::model::holdings::{HoldingInput, Quantity};
use crate::model::prices::{Ask, By, Price, Quote};
use crate::model::{AccountCategory, Balance, Data, Date, Money};
use crate::testutil::{frames, node, runtime, shows_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

fn bal(account: crate::model::AccountId, cents: i64, by: By) -> Balance {
    Balance { account, amount: Money::from_cents(cents), by }
}

#[test]
fn reviewing_with_a_future_snapshot_opens_unfiltered_whether_today_has_a_snapshot_or_not() {
    for today_exists in [false, true] {
        let mut d = Data::new_file();
        let checking = d.add_account("Checking", AccountCategory::Cash);
        let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
        if today_exists {
            d.upsert_snapshot(
                day(2026, 11, 20),
                "",
                vec![bal(checking, 300_000, By::Typed), bal(brokerage, 6_000_000, By::Typed)],
            );
        }
        // Future-dated latest snapshot (Nov 21) while app.today is Nov 20.
        d.upsert_snapshot(
            day(2026, 11, 21),
            "",
            vec![bal(checking, 300_000, By::Carried), bal(brokerage, 6_500_000, By::Priced)],
        );

        let mut app = App::scene(d, Route::NetWorth);
        app.networth.tab = Tab::Accounts;
        app.networth.accounts_view = AccountsView::Freshness;
        let mut rt = runtime(app);
        rt.frame(0.0);
        rt.click("networth/freshness/review");
        frames(&mut rt, 3);
        let form = rt.state.networth.update.as_ref().expect("form open");
        assert!(!form.review_only, "today_exists={today_exists}: must not filter today with future snapshot's list");
        let tree = rt.accessibility_json();
        assert!(node(&tree, &format!("networth/update/amount-{checking}")).is_some());
        assert!(node(&tree, &format!("networth/update/amount-{brokerage}")).is_some());
    }
}

#[test]
fn overview_all_accounts_and_view_archived_switch_back_to_compare() {
    // 1. Overview -> "All accounts" resets Balance dates snapshot/filter and switches to Compare.
    let mut app = App::scene(super::scenes_freshness::freshness_sample(), Route::Overview);
    let nov1 = app.data.snapshots[3].id;
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    app.networth.freshness_snapshot = Some(nov1);
    app.networth.freshness_filter = FreshnessFilter::Attention;
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.click("overview/all-accounts");
    frames(&mut rt, 3);
    assert_eq!(rt.state.route, Route::NetWorth);
    assert_eq!(rt.state.networth.tab, Tab::Accounts);
    assert_eq!(rt.state.networth.accounts_view, AccountsView::Compare);
    assert_eq!(rt.state.networth.freshness_snapshot, None);
    assert_eq!(rt.state.networth.freshness_filter, FreshnessFilter::All);
    assert!(node(&rt.accessibility_json(), "networth/accounts").is_some());

    // 2. Net worth Overview -> "View archived accounts" switches from Balance dates to Compare.
    let mut d = Data::new_file();
    let old_cash = d.add_account("Closed Cash", AccountCategory::Cash);
    let card = d.add_account("Card", AccountCategory::CreditCard);
    d.upsert_snapshot(day(2026, 10, 1), "", vec![bal(old_cash, 100_000, By::Typed), bal(card, 20_000, By::Typed)]);
    d.set_archived(old_cash, true);
    d.upsert_snapshot(day(2026, 11, 20), "", vec![bal(card, 15_000, By::Typed)]);

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Overview;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.click("networth/overview/restore-accounts");
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.tab, Tab::Accounts);
    assert_eq!(rt.state.networth.accounts_view, AccountsView::Compare);
    assert!(rt.state.networth.show_archived);
    assert!(node(&rt.accessibility_json(), &format!("networth/account-{old_cash}")).is_some());
}

#[test]
fn missing_priced_only_account_and_backdated_prefill_labels_stay_honest() {
    // 1. Brokerage recorded only by Priced (typed origin deleted), omitted on Nov 10 -> never "No balance yet".
    // Also: Savings first appears on Nov 10 ($500), and Card had $100 on Sep 1, omitted on Oct 1, $120 on Nov 10.
    let mut d = Data::new_file();
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    let savings = d.add_account("Savings", AccountCategory::Cash);
    let card = d.add_account("Card", AccountCategory::CreditCard);
    let s0 = d.upsert_snapshot(
        day(2026, 9, 1),
        "",
        vec![bal(checking, 100_000, By::Typed), bal(brokerage, 6_000_000, By::Typed), bal(card, 10_000, By::Typed)],
    );
    d.upsert_snapshot(day(2026, 10, 1), "", vec![bal(checking, 100_000, By::Carried), bal(brokerage, 6_817_685, By::Priced)]);
    d.delete_snapshot(s0);
    // Re-add a Sep 1 snapshot for Card alone so Card has an earlier recorded balance ($100) before Oct 1
    // while Brokerage still has no Typed history on record.
    d.upsert_snapshot(day(2026, 9, 1), "", vec![bal(card, 10_000, By::Typed)]);
    d.upsert_snapshot(
        day(2026, 11, 10),
        "",
        vec![bal(checking, 120_000, By::Typed), bal(savings, 50_000, By::Typed), bal(card, 12_000, By::Typed)],
    );

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);
    // In Balance dates, Brokerage has no typed date on record (never claims "never typed").
    let tree = rt.accessibility_json();
    let brk_row = node(&tree, &format!("networth/freshness/account-{brokerage}")).unwrap();
    assert!(shows_text(brk_row, "no typed date on record"), "{brk_row}");

    rt.click("networth/freshness/review");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let brk = node(&tree, &format!("networth/update/line-{brokerage}")).unwrap();
    assert!(shows_text(brk, "Not in Nov 10"), "{brk}");
    assert!(!shows_text(brk, "No balance yet"), "{brk}");
    assert!(!shows_text(brk, "No balance recorded yet"), "{brk}");

    // 2. Backdating between Oct 1 and Nov 10 to Oct 15:
    // - Checking ($1,200 prefilled vs Oct 1 $1,000) -> neutral prefill label.
    // - Savings ($500 prefilled, first recorded Nov 10, absent Oct 1) -> neutral prefill label, NOT "No balance yet".
    // - Card ($120 prefilled from Nov 10, omitted Oct 1, $100 on Sep 1) -> neutral prefill label, NOT "Not in Oct 1".
    rt.update(|s, _| {
        let d = s.data.clone();
        if let Some(f) = &mut s.networth.update {
            f.date = crate::ui::DateDraft::new(day(2026, 10, 15));
            f.follow_date(&d);
        }
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let chk = node(&tree, &format!("networth/update/line-{checking}")).unwrap();
    assert!(!shows_text(chk, "Carried"), "mismatched prefill must not claim baseline origin: {chk}");
    assert!(shows_text(chk, "Prefilled from latest balance"), "{chk}");
    let sav = node(&tree, &format!("networth/update/line-{savings}")).unwrap();
    assert!(!shows_text(sav, "No balance yet"), "prefilled Savings must not say No balance yet: {sav}");
    assert!(shows_text(sav, "Prefilled from latest balance"), "{sav}");
    let crd = node(&tree, &format!("networth/update/line-{card}")).unwrap();
    assert!(!shows_text(crd, "Not in Oct 1"), "mismatched prefilled Card must not say Not in Oct 1: {crd}");
    assert!(shows_text(crd, "Prefilled from latest balance"), "{crd}");

    // 3. Date before the first snapshot also shows neutral prefill label rather than "No balance yet".
    rt.update(|s, _| {
        let d = s.data.clone();
        if let Some(f) = &mut s.networth.update {
            f.date = crate::ui::DateDraft::new(day(2026, 8, 1));
            f.follow_date(&d);
        }
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let chk = node(&tree, &format!("networth/update/line-{checking}")).unwrap();
    assert!(!shows_text(chk, "No balance yet"), "prefilled line before first snapshot must not say No balance yet: {chk}");
}

#[test]
fn deleting_default_latest_snapshot_and_recording_holdings_or_prices_reset_freshness() {
    // 1. Deleting the implicitly selected latest snapshot clears freshness_filter.
    let mut app = App::scene(super::scenes_freshness::freshness_sample(), Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    app.networth.freshness_filter = FreshnessFilter::Attention;
    assert_eq!(app.networth.freshness_snapshot, None);
    let latest = app.data.latest_snapshot().unwrap().id;
    app.networth.delete_snapshot = Some(latest);
    app.confirm_delete_snapshot();
    assert_eq!(app.networth.freshness_filter, FreshnessFilter::All);

    // 2. set_balance_to_holdings resets an explicit older freshness_snapshot back to latest.
    let mut d = super::scenes_freshness::freshness_sample();
    let brokerage = d.accounts.iter().find(|a| a.name == "Brokerage").unwrap().id;
    d.add_holding(
        brokerage,
        HoldingInput {
            ticker: "VTI".into(),
            quantity: Quantity::parse("100").unwrap(),
            value: Money::from_cents(7_000_000),
            ..Default::default()
        },
    );
    let oldest = d.snapshots[0].id;
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    app.networth.freshness_snapshot = Some(oldest);
    app.set_balance_to_holdings(brokerage);
    assert_eq!(app.networth.freshness_snapshot, None);
    assert_eq!(app.networth.freshness_filter, FreshnessFilter::All);

    // 3. Refresh prices resets an explicit older freshness_snapshot so Balance dates shows today.
    let mut d = super::scenes_freshness::freshness_sample();
    let brokerage = d.accounts.iter().find(|a| a.name == "Brokerage").unwrap().id;
    d.add_holding(
        brokerage,
        HoldingInput {
            ticker: "VTI".into(),
            quantity: Quantity::parse("100").unwrap(),
            value: Money::from_cents(2_800_000),
            ..Default::default()
        },
    );
    let oldest = d.snapshots[0].id;
    let mut app = App::scene(d, Route::NetWorth);
    app.price_source = Some(std::sync::Arc::new(crate::prices::source::Canned(vec![(
        Ask::Ticker("VTI".into()),
        Ok(Quote { price: Price::sample(296.10), currency: "USD".into(), at: 1_795_190_400 }),
    )])));
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    app.networth.freshness_snapshot = Some(oldest);
    app.networth.freshness_filter = FreshnessFilter::Attention;
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.state.refresh_prices();
    for _ in 0..40 {
        rt.frame(crate::testutil::DT);
        if !rt.state.prices.running() {
            break;
        }
    }
    assert_eq!(rt.state.networth.freshness_snapshot, None);
    assert_eq!(rt.state.networth.freshness_filter, FreshnessFilter::All);
}
