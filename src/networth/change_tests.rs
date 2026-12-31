//! End-to-end headless UI tests for Net worth › Saved vs grew › Breakdown (issue #28).

use crate::app::{App, Route};
use crate::model::household::{household, partly_paid_in, with_paid_in};
use crate::model::prices::{Ask, Price, Quote};
use crate::model::saved_change::ChangePartKind;
use crate::model::{AccountCategory, Balance, Data, Date, Money};
use crate::networth::{AccountsView, SavedView, Tab};
use crate::testutil::{frames, node, runtime, shows_text};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("valid date"))
}

fn snap(d: &Data, y: i32, m: u32) -> crate::model::SnapshotId {
    d.snapshot_on(on(y, m, 1)).map(|s| s.id).unwrap_or_else(|| panic!("snap {y}-{m}"))
}

#[test]
fn headline_change_opens_breakdown_for_selected_pair() {
    let d = with_paid_in(household());
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Overview;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    assert!(node(&rt.accessibility_json(), "networth/explain-change").is_some());
    rt.click("networth/explain-change");
    frames(&mut rt, 2);

    assert_eq!(rt.state.networth.tab, Tab::Saved);
    assert_eq!(rt.state.networth.saved_view, SavedView::Breakdown);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "\u{2212}$3,517.31"), "headline change missing: {tree}");
    assert!(shows_text(&tree, "$465,393.31"), "start balance missing: {tree}");
    assert!(shows_text(&tree, "$461,876.00"), "end balance missing: {tree}");
    assert!(shows_text(&tree, "+$4,283.13"), "net paid missing: {tree}");
    assert!(shows_text(&tree, "\u{2212}$7,800.44"), "growth missing: {tree}");
    assert!(shows_text(&tree, "Oct 1, 2026"), "earlier date missing: {tree}");
    assert!(shows_text(&tree, "Nov 1, 2026"), "later date missing: {tree}");
}

#[test]
fn headline_change_from_balance_dates_carries_inspected_pair_and_hides_on_oldest() {
    let d = with_paid_in(household());
    let aug = snap(&d, 2026, 8);
    let sep = snap(&d, 2026, 9);
    let oldest = d.snapshots.first().map(|s| s.id).unwrap_or_else(|| panic!("oldest"));

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    app.networth.freshness_snapshot = Some(oldest);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    assert!(
        node(&rt.accessibility_json(), "networth/explain-change").is_none(),
        "oldest snapshot has no prior snapshot to explain",
    );

    // Pick Sep 1 in Balance dates (summary shows Aug 1 -> Sep 1, while compare is still default).
    rt.update(|s, _| s.networth.freshness_snapshot = Some(sep));
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "networth/explain-change").is_some());
    rt.click("networth/explain-change");
    frames(&mut rt, 2);

    assert_eq!(rt.state.networth.tab, Tab::Saved);
    assert_eq!(rt.state.networth.saved_view, SavedView::Breakdown);
    assert_eq!(rt.state.networth.compare.from, Some(aug));
    assert_eq!(rt.state.networth.compare.to, Some(sep));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Aug 1, 2026"));
    assert!(shows_text(&tree, "Sep 1, 2026"));
}

#[test]
fn opening_parts_reveals_accounts_linked_bills_recorded_zero_and_account_navigation() {
    let d = with_paid_in(household());
    let mortgage_bill = d
        .bills
        .iter()
        .find(|b| b.payee == "Cedar Mortgage" && b.date == on(2026, 10, 5))
        .map(|b| b.id)
        .unwrap_or_else(|| panic!("mortgage bill"));
    let brokerage = d
        .accounts
        .iter()
        .find(|a| a.name == "Brokerage")
        .map(|a| a.id)
        .unwrap_or_else(|| panic!("brokerage"));

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    // Open Debt payments -> shows linked bills and Visa Signature.
    rt.click("networth/change/part-debt-payments");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Cedar Mortgage"), "linked mortgage bill missing");
    assert!(shows_text(&tree, "Metro Auto Finance"), "linked auto bill missing");
    assert!(shows_text(&tree, "EdLoan Services"), "linked student bill missing");
    assert!(shows_text(&tree, "Visa Signature"), "card debt missing");

    // Clicking a linked bill opens Edit bill directly.
    let bill_key = format!("networth/change/bill-{mortgage_bill}");
    rt.update(|_, tx| tx.scroll_center_in_instant("networth/page", bill_key.clone()));
    frames(&mut rt, 2);
    rt.click(&bill_key);
    frames(&mut rt, 2);
    assert!(rt.state.expenses.form.is_some(), "clicking linked bill should open Edit bill");
    rt.update(|s, _| s.expenses.form = None);
    frames(&mut rt, 2);

    // Open Net deposits & withdrawals -> Home shows Recorded as $0.00 (distinct from unknown).
    rt.update(|s, _| {
        s.networth.change_open.clear();
        s.networth.change_open.insert(ChangePartKind::Deposits);
    });
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Recorded as $0.00"), "recorded zero label missing: {tree}");

    // Clicking an account opens its page with back link to Saved vs grew.
    let acct_key = format!("networth/change/deposits-acct-{brokerage}");
    rt.update(|_, tx| tx.scroll_center_in_instant("networth/page", acct_key.clone()));
    frames(&mut rt, 2);
    rt.click(&acct_key);
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.account, Some(brokerage));
    assert!(shows_text(&rt.accessibility_json(), "Saved vs grew"));
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.account, None);
    assert_eq!(rt.state.networth.saved_view, SavedView::Breakdown);
}

#[test]
fn missing_inputs_separated_and_money_in_and_out_resolves_gaps() {
    let mut app = App::scene(partly_paid_in(household()), Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    app.networth.change_open.insert(ChangePartKind::Unexplained);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/change/missing-banner").is_some());
    assert!(node(&tree, "networth/change/explained-subtotal").is_some());
    assert!(node(&tree, "networth/change/part-missing").is_some());
    assert!(shows_text(&tree, "No amount entered (unknown, not $0)"));

    // Open Money in and out from the warning banner, zero all blanks, and save.
    rt.click("networth/change/banner-edit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.saved.is_some());
    rt.update(|s, _| {
        s.zero_saved_blanks();
        s.save_saved_amounts();
    });
    frames(&mut rt, 2);

    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/change/missing-banner").is_none());
    assert!(node(&tree, "networth/change/part-missing").is_none());
    assert!(shows_text(&tree, "\u{2212}$3,517.31"), "total change unchanged");
}

#[test]
fn read_only_newer_book_hides_editing_actions_and_bill_edit_buttons() {
    let mut d = partly_paid_in(household());
    d.level = crate::model::LEVEL + 1;
    let mortgage_bill = d
        .bills
        .iter()
        .find(|b| b.payee == "Cedar Mortgage" && b.date == on(2026, 10, 5))
        .map(|b| b.id)
        .unwrap_or_else(|| panic!("bill"));

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    app.networth.change_open.insert(ChangePartKind::DebtPayments);
    app.networth.change_open.insert(ChangePartKind::Unexplained);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/change/edit-amounts").is_none());
    assert!(node(&tree, "networth/change/banner-edit").is_none());
    assert!(node(&tree, "networth/change/missing-enter").is_none());
    // Linked bill row still displays text, but is NOT an editable button.
    let bill_node = node(&tree, &format!("networth/change/bill-{mortgage_bill}"));
    assert!(bill_node.and_then(|n| n.get("role")).and_then(|r| r.as_str()) != Some("button"));
    assert!(shows_text(&tree, "Cedar Mortgage"));
}

#[test]
fn stale_breakdown_state_clears_across_mutations_and_book_switch() {
    let mut d = crate::model::demo_more::held();
    d.allow_prices_in("USD");
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    app.networth.change_open.insert(ChangePartKind::Unexplained);
    app.networth.change_hover = Some(1);

    // Deleting a snapshot clears open parts and hover cleanly.
    let latest = app.data.latest_snapshot().map(|s| s.id).unwrap_or_else(|| panic!("latest"));
    app.networth.delete_snapshot = Some(latest);
    app.confirm_delete_snapshot();
    assert!(app.networth.change_open.is_empty());
    assert_eq!(app.networth.change_hover, None);

    // Price refresh and undo both reset picks and open parts cleanly.
    app.networth.change_open.insert(ChangePartKind::Deposits);
    app.networth.change_hover = Some(2);
    let source = crate::prices::source::Canned(vec![(
        Ask::Ticker("VTI".into()),
        Ok(Quote { price: Price::sample(300.0), currency: "USD".into(), at: 1_795_190_400 }),
    )]);
    app.price_source = Some(std::sync::Arc::new(source));
    app.refresh_prices();
    while app.prices.running() {
        app.poll_prices();
        std::thread::yield_now();
    }
    assert!(app.networth.change_open.is_empty());
    assert_eq!(app.networth.change_hover, None);

    app.networth.change_open.insert(ChangePartKind::Growth);
    app.undo_refresh();
    assert!(app.networth.change_open.is_empty());

    // Book switch resets saved_view, change_open, and change_hover.
    app.networth.saved_view = SavedView::ByAccount;
    app.networth.change_open.insert(ChangePartKind::Deposits);
    app.open_book("Other".into(), Data::new_file());
    assert_eq!(app.networth.saved_view, SavedView::Breakdown);
    assert!(app.networth.change_open.is_empty());
    assert_eq!(app.networth.change_hover, None);
}

#[test]
fn single_same_and_future_snapshots_render_cleanly() {
    // Single snapshot: empty prompt, no explain-change button.
    let mut one = household();
    one.snapshots.truncate(1);
    let mut app = App::scene(one, Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    let mut rt = runtime(app);
    rt.frame(0.0);
    assert!(shows_text(&rt.accessibility_json(), "Choose two different snapshots"));
    assert!(node(&rt.accessibility_json(), "networth/explain-change").is_none());

    // Future-dated snapshot renders and reconciles cleanly.
    let mut fut = Data::new_file();
    let cash = fut.add_account("Checking", AccountCategory::Cash);
    let s1 = fut.upsert_snapshot(on(2026, 11, 1), "", vec![Balance { account: cash, amount: Money::from_units(1_000), by: Default::default() }]);
    let s2 = fut.upsert_snapshot(on(2027, 6, 1), "", vec![Balance { account: cash, amount: Money::from_units(1_450), by: Default::default() }]);
    fut.set_paid_in(cash, s1, s2, Some(Money::from_units(400)), None);
    let mut app = App::scene(fut, Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Jun 1, 2027"));
    assert!(shows_text(&tree, "+$450.00"));
    assert!(shows_text(&tree, "+$400.00"));
    assert!(shows_text(&tree, "+$50.00"));
}

#[test]
fn waterfall_bar_toggles_part_close_menus_closes_pickers_and_currency_respected() {
    let mut d = partly_paid_in(household());
    if let Some(eur) = crate::model::currency::CURRENCIES.iter().find(|c| c.code == "EUR") {
        d.set_currency(eur);
    }
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    // Click the Missing inputs waterfall bar (index 4: Start, Deposits, DebtPayments, Growth, Missing).
    rt.click("networth/change/bar-4");
    frames(&mut rt, 2);
    assert!(rt.state.networth.change_open.contains(&ChangePartKind::Unexplained));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "unknown, not \u{20ac}0"), "expected euro zero: {tree}");

    // Date pickers open via their trigger and close via App::close_menus().
    rt.click("networth/change/from-trigger");
    frames(&mut rt, 2);
    assert!(rt.state.networth.compare.from_menu.is_open());
    rt.update(|s, _| s.close_menus());
    assert!(!rt.state.networth.compare.from_menu.is_open());
    assert!(!rt.state.networth.compare.to_menu.is_open());
}
