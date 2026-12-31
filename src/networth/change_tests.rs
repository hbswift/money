//! End-to-end headless UI tests for Net worth › Saved vs grew › Breakdown (issue #28).

use crate::app::{App, Route};
use crate::model::household::{household, partly_paid_in, with_paid_in};
use crate::model::prices::{Ask, Price, Quote};
use crate::model::saved_change::ChangePartKind;
use crate::model::{AccountCategory, Balance, Data, Date, Money};
use crate::networth::{AccountsView, SavedView, Tab};
use crate::testutil::{boxed_runtime_at, focused_key, frames, node, press, runtime, shows_text};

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
    assert!(!rt.state.networth.change_open.contains(&ChangePartKind::Unexplained), "disappeared part must be pruned from change_open");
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
    // Linked bill row still displays text, but is NOT an editable button.
    let bill_node = node(&tree, &format!("networth/change/bill-{mortgage_bill}"));
    assert!(bill_node.and_then(|n| n.get("role")).and_then(|r| r.as_str()) != Some("button"));
    assert!(shows_text(&tree, "Cedar Mortgage"));

    // Read-only book with zero explained accounts does not tell the person to "Enter amounts".
    let mut ro_empty = household();
    for bill in ro_empty.bills.iter_mut().filter(|b| b.date >= on(2026, 10, 1) && b.date < on(2026, 11, 1)) {
        bill.debt = None;
    }
    ro_empty.level = crate::model::LEVEL + 1;
    let mut app_empty = App::scene(ro_empty, Route::NetWorth);
    app_empty.networth.tab = Tab::Saved;
    app_empty.networth.saved_view = SavedView::Breakdown;
    let mut rt_empty = runtime(app_empty);
    rt_empty.frame(0.0);
    frames(&mut rt_empty, 2);
    assert!(!shows_text(&rt_empty.accessibility_json(), "Enter amounts"));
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

    // Navigate away clears change_open and change_hover.
    app.networth.change_open.insert(ChangePartKind::Growth);
    app.networth.change_hover = Some(1);
    app.navigate(Route::Overview);
    assert!(app.networth.change_open.is_empty());
    assert_eq!(app.networth.change_hover, None);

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

    // Date pickers open via their trigger and close via App::close_menus().
    rt.click("networth/change/from-trigger");
    frames(&mut rt, 2);
    assert!(rt.state.networth.compare.from_menu.is_open());
    rt.update(|s, _| s.close_menus());
    assert!(!rt.state.networth.compare.from_menu.is_open());
    assert!(!rt.state.networth.compare.to_menu.is_open());

    // Click the Missing inputs waterfall bar (index 4: Start, Deposits, DebtPayments, Growth, Missing).
    rt.click("networth/change/bar-4");
    frames(&mut rt, 2);
    assert!(rt.state.networth.change_open.contains(&ChangePartKind::Unexplained));
    assert!(
        !rt.elements().iter().any(|e| e.key.as_deref() == Some("networth/change/part-missing") && e.focus_visible),
        "pointer click on waterfall bar should not draw a keyboard focus ring on the row",
    );
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "unknown, not \u{20ac}0"), "expected euro zero: {tree}");
}

#[test]
fn keyboard_expand_keeps_focus_and_tab_enters_revealed_contributors() {
    let mut app = App::scene(with_paid_in(household()), Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    rt.update(|_, tx| tx.focus("networth/change/part-debt-payments", true));
    frames(&mut rt, 2);
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/change/part-debt-payments"));

    // Return opens Debt payments and keeps focus on the trigger (does not jump to Growth).
    press(&mut rt, rune::Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.change_open.contains(&ChangePartKind::DebtPayments));
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/change/part-debt-payments"));

    // Tab enters the first revealed contributor inside Debt payments.
    press(&mut rt, rune::Key::Tab);
    frames(&mut rt, 2);
    let next = focused_key(&rt).unwrap_or_default();
    assert!(next.starts_with("networth/change/debt-payments-acct-"), "Tab should enter Debt payments contributors, got {next}");

    // Returning focus to the trigger and pressing Enter closes it and keeps focus on the trigger.
    rt.update(|_, tx| tx.focus("networth/change/part-debt-payments", true));
    frames(&mut rt, 2);
    press(&mut rt, rune::Key::Enter);
    frames(&mut rt, 2);
    assert!(!rt.state.networth.change_open.contains(&ChangePartKind::DebtPayments));
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/change/part-debt-payments"));
}

#[test]
fn multi_interval_credit_and_positive_debt_growth_wording_are_honest() {
    let mut d = Data::new_file();
    let cash = d.add_account("Checking", AccountCategory::Cash);
    let gapped = d.add_account("Mid Gap", AccountCategory::Cash);
    let partial = d.add_account("Partial", AccountCategory::Cash);
    let card = d.add_account("Card", AccountCategory::CreditCard);

    let s1 = d.upsert_snapshot(
        on(2026, 9, 1),
        "",
        vec![
            Balance { account: cash, amount: Money::from_units(1_000), by: Default::default() },
            Balance { account: gapped, amount: Money::from_units(200), by: Default::default() },
            Balance { account: partial, amount: Money::from_units(300), by: Default::default() },
            Balance { account: card, amount: Money::from_units(100), by: Default::default() },
        ],
    );
    let s2 = d.upsert_snapshot(
        on(2026, 10, 1),
        "",
        vec![
            Balance { account: cash, amount: Money::from_units(1_500), by: Default::default() },
            Balance { account: partial, amount: Money::from_units(350), by: Default::default() },
            Balance { account: card, amount: Money::from_units(50), by: Default::default() },
        ],
    );
    let s3 = d.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: cash, amount: Money::from_units(1_050), by: Default::default() },
            Balance { account: gapped, amount: Money::from_units(220), by: Default::default() },
            Balance { account: partial, amount: Money::from_units(400), by: Default::default() },
            Balance { account: card, amount: Money::from_units(-20), by: Default::default() },
        ],
    );
    // Cash: +$500 then -$500 (net $0, NOT recorded $0).
    d.set_paid_in(cash, s1, s2, Some(Money::from_units(500)), None);
    d.set_paid_in(cash, s2, s3, Some(Money::from_units(-500)), None);
    // Partial: only first interval entered.
    d.set_paid_in(partial, s1, s2, Some(Money::from_units(50)), None);
    // Card: paid $80 total, balance moved $100 owed -> $20 credit (+$120 change => +$40 debt growth).
    d.set_paid_in(card, s1, s2, Some(Money::from_units(40)), None);
    d.set_paid_in(card, s2, s3, Some(Money::from_units(40)), None);

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    app.networth.compare.from = Some(s1);
    app.networth.compare.to = Some(s3);
    app.networth.change_open.insert(ChangePartKind::Deposits);
    app.networth.change_open.insert(ChangePartKind::DebtPayments);
    app.networth.change_open.insert(ChangePartKind::Growth);
    app.networth.change_open.insert(ChangePartKind::Unexplained);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Net $0.00"), "offsetting entries should say Net $0.00: {tree}");
    assert!(!shows_text(&tree, "Recorded as $0.00"), "offsetting entries must not say Recorded as $0.00");
    assert!(shows_text(&tree, "Missing entry in 1 of 2 intervals"), "partial span wording missing: {tree}");
    assert!(shows_text(&tree, "missing a balance in an intervening snapshot"), "intervening gap wording missing: {tree}");
    assert!(!shows_text(&tree, "missing a balance on one of these dates"), "intervening gap must not blame endpoint dates");
    assert!(shows_text(&tree, "$100.00 \u{2192} $20.00 credit"), "credit balance wording missing: {tree}");
    assert!(shows_text(&tree, "Other assets"), "Growth summary should start capitalized: {tree}");
    assert!(!shows_text(&tree, "debt costs +"), "positive debt growth must not say debt costs");
}

#[test]
fn small_window_waterfall_bar_is_focusable_and_reveals_opened_row() {
    let mut app = App::scene(with_paid_in(household()), Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    let mut rt = boxed_runtime_at(app, (860.0, 560.0));
    rt.frame(0.0);
    frames(&mut rt, 2);

    let before_y = rt.find("networth/change/part-debt-payments").map(|p| p.1).unwrap_or(0.0);
    assert!(before_y > 560.0, "precondition: Debt payments starts below 560pt viewport, got {before_y}");
    rt.update(|_, tx| tx.focus("networth/change/bar-2", true));
    frames(&mut rt, 2);
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/change/bar-2"));

    press(&mut rt, rune::Key::Enter);
    frames(&mut rt, 4);
    assert!(rt.state.networth.change_open.contains(&ChangePartKind::DebtPayments));
    let after_y = rt.find("networth/change/part-debt-payments").map(|p| p.1).unwrap_or(999.0);
    assert!(after_y < 560.0, "opening offscreen part from chart should scroll it into view, got {after_y}");
    assert_eq!(focused_key(&rt).as_deref(), Some("networth/change/part-debt-payments"));
    press(&mut rt, rune::Key::Tab);
    frames(&mut rt, 2);
    let next = focused_key(&rt).unwrap_or_default();
    assert!(next.starts_with("networth/change/debt-payments-acct-"), "Tab should enter Debt payments contributors, got {next}");
}

#[test]
fn link_bill_prunes_disappeared_breakdown_part() {
    let mut d = with_paid_in(household());
    let mortgage = d.accounts.iter().find(|a| a.name == "Mortgage").map(|a| a.id).unwrap_or_else(|| panic!("mortgage"));
    let bill = d.bills.iter_mut().find(|b| b.payee == "Cedar Mortgage" && b.date == on(2026, 10, 5)).unwrap_or_else(|| panic!("bill"));
    let bill_id = bill.id;
    bill.debt = None;

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Saved;
    app.networth.saved_view = SavedView::Breakdown;
    app.networth.change_open.insert(ChangePartKind::Unexplained);
    let (from, to) = (snap(&app.data, 2026, 10), snap(&app.data, 2026, 11));
    app.open_saved_pair(from, to);
    app.open_link_bill_span(mortgage, on(2026, 10, 1), on(2026, 11, 1));
    if let Some(link) = &mut app.cashflow.link {
        link.chosen = Some(bill_id);
    }
    app.link_bill();
    app.networth.saved = None;
    assert!(!app.networth.change_open.contains(&ChangePartKind::Unexplained), "linking bill must prune vanished Missing inputs");
    // Unlinking the bill brings Missing inputs back collapsed rather than spontaneously expanded.
    app.edit(|d| if let Some(b) = d.bills.iter_mut().find(|b| b.id == bill_id) { b.debt = None; });
    assert!(!app.networth.change_open.contains(&ChangePartKind::Unexplained));
}
