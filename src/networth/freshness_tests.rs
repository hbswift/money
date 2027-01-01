//! Headless UI tests for Balance dates, account provenance, and Update balances review flow.

use rune::Key;

use super::{AccountsView, FreshnessFilter, Tab};
use crate::app::{App, Route};
use crate::model::prices::By;
use crate::model::{AccountCategory, Balance, Data, Date, Money, demo};
use crate::testutil::{focused_key, frames, node, press, runtime, shows_text, type_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

fn bal(account: crate::model::AccountId, cents: i64, by: By) -> Balance {
    Balance { account, amount: Money::from_cents(cents), by }
}

/// Recent carried balance (yesterday): Checking keeps its earlier date and reads Carried
/// forward in Balance dates and on its account page, while Balance dates reports nothing
/// needs review and hides the Review button and filter.
#[test]
fn price_refresh_carries_yesterdays_checking_keeping_its_earlier_date_without_flagging_review() {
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
    assert!(shows_text(&tree, "No balances need review"));
    assert!(shows_text(&tree, "No balance is older than 30 days."));
    assert!(shows_text(&tree, "1 carried forward"));
    assert!(node(&tree, "networth/freshness/review").is_none(), "recent carried needs no review");
    assert!(node(&tree, "networth/freshness/filter").is_none(), "filter hidden when nothing needs review");
    let chk_row = node(&tree, &format!("networth/freshness/account-{checking}")).expect("checking row");
    assert!(shows_text(chk_row, "Carried forward"));
    assert!(shows_text(chk_row, "Nov 19, 2026"), "checking retains yesterday's date: {chk_row}");
    let brk_row = node(&tree, &format!("networth/freshness/account-{brokerage}")).expect("brokerage row");
    assert!(shows_text(brk_row, "Prices refreshed"));
    assert!(shows_text(brk_row, "Nov 20, 2026"));

    // Opening checking's own page also retains yesterday's date and explains it was carried.
    rt.click(&format!("networth/freshness/account-{checking}"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Balance on Nov 19, 2026"));
    assert!(shows_text(&tree, "Carried forward in Nov 20, 2026 snapshot · typed Nov 19, 2026"));
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.accounts_view, AccountsView::Freshness);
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
    assert!(shows_text(&tree, "2 balances older than 30 days"));
    assert!(shows_text(&tree, "3 carried forward"));
    assert!(node(&tree, "networth/freshness/filter").is_some(), "read-only book still allows filtering");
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
fn balance_dates_shows_clear_summary_when_all_balances_are_within_30_days() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No balances need review"));
    assert!(shows_text(&tree, "No balance is older than 30 days."));
    assert!(shows_text(&tree, "11 typed"));
    assert!(node(&tree, "networth/freshness/review").is_none());
    assert!(node(&tree, "networth/freshness/filter").is_none());
}

#[test]
fn snapshot_picker_inspects_earlier_snapshots_without_claiming_review_and_preserves_compare() {
    let mut app = App::scene(super::scenes_freshness::freshness_sample(), Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let oldest = app.data.snapshots[0].id;
    let nov1 = app.data.snapshots[3].id;
    let mut rt = runtime(app);
    rt.frame(0.0);

    // Pick the oldest snapshot (Jun 1, 2026) via the Balance dates snapshot picker.
    rt.click("networth/freshness/snap-trigger");
    frames(&mut rt, 3);
    rt.click_by_role("list-box-option", "Jun 1, 2026");
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.freshness_snapshot, Some(oldest));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Net worth on Jun 1, 2026"));
    assert!(shows_text(&tree, "First snapshot"));
    assert!(shows_text(&tree, "All 8 balances typed"));
    assert!(shows_text(&tree, "Earlier snapshot · review applies to the latest snapshot only."));
    assert!(node(&tree, "networth/freshness/review").is_none());
    assert!(node(&tree, "networth/freshness/filter").is_none());

    // Pick an intermediate snapshot (Nov 1, 2026) that has kept balances: shows origins and
    // dates without claiming anything needs review today (Review and filter both hidden).
    rt.click("networth/freshness/snap-trigger");
    frames(&mut rt, 3);
    rt.click_by_role("list-box-option", "Nov 1, 2026");
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.freshness_snapshot, Some(nov1));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Balances on Nov 1, 2026"));
    assert!(shows_text(&tree, "Earlier snapshot · review applies to the latest snapshot only."));
    assert!(shows_text(&tree, "2 kept unchanged"));
    assert!(node(&tree, "networth/freshness/review").is_none(), "no Review on historical snapshot");
    assert!(node(&tree, "networth/freshness/filter").is_none(), "no review filter on historical snapshot");

    // Compare's pair was never overwritten.
    assert_eq!(rt.state.networth.compare.from, None);
    assert_eq!(rt.state.networth.compare.to, None);
}

#[test]
fn filtered_update_keeps_edited_rows_visible_expands_on_date_change_and_matches_live_status() {
    let mut app = App::scene(super::scenes_freshness::freshness_sample(), Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let checking = app.data.accounts.iter().find(|a| a.name == "Everyday Checking").unwrap().id;
    let home = app.data.accounts.iter().find(|a| a.name == "Home").unwrap().id;
    let mut rt = runtime(app);
    rt.frame(0.0);

    // Open Review -> switch to All -> clear Checking via keyboard -> switch back to Review:
    // Checking stays visible so no edited or cleared balance is ever hidden.
    rt.click("networth/freshness/review");
    frames(&mut rt, 3);
    rt.click("networth/update/review-filter/segment0");
    frames(&mut rt, 2);
    let replace_checking = |rt: &mut rune::Runtime<App>, text: &str| {
        rt.update(move |_, tx| tx.focus(format!("networth/update/amount-{checking}"), true));
        frames(rt, 2);
        rt.key(rune::KeyEvent { key: Key::Command('a'), mods: rune::Mods::CMD });
        frames(rt, 1);
        if text.is_empty() {
            press(rt, Key::Backspace);
        } else {
            type_text(rt, text);
        }
        frames(rt, 2);
    };
    replace_checking(&mut rt, "");
    rt.click("networth/update/review-filter/segment1");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/update/amount-{checking}")).is_some(), "edited row stays visible");
    assert!(shows_text(&tree, "Showing 2 to review and 1 edited"));

    // Invalid text does not claim "Typed".
    replace_checking(&mut rt, "12..x");
    let tree = rt.accessibility_json();
    let chk_line = node(&tree, &format!("networth/update/line-{checking}")).unwrap();
    assert!(!shows_text(chk_line, "Typed"), "invalid input must not claim Typed: {chk_line}");

    // Retyping today's Checking ($3,278.07, when Nov 1 was $3,215.00) says "Typed", not "Typed · unchanged".
    // Retyping Nov 1's amount ($3,215.00) says "Typed · unchanged", matching Balance dates after save.
    replace_checking(&mut rt, "3278.07");
    let tree = rt.accessibility_json();
    let chk_line = node(&tree, &format!("networth/update/line-{checking}")).unwrap();
    assert!(shows_text(chk_line, "Typed") && !shows_text(chk_line, "Typed · unchanged"), "{chk_line}");
    replace_checking(&mut rt, "3215.00");
    let tree = rt.accessibility_json();
    let chk_line = node(&tree, &format!("networth/update/line-{checking}")).unwrap();
    assert!(shows_text(chk_line, "Typed · unchanged"), "{chk_line}");

    // Backdating from Nov 20 to Nov 19 expands to All (never hides future defaults) and hides the review toggle.
    rt.update(|s, _| {
        let d = s.data.clone();
        if let Some(f) = &mut s.networth.update {
            f.date = crate::ui::DateDraft::new(day(2026, 11, 19));
            f.follow_date(&d);
        }
    });
    frames(&mut rt, 2);
    assert!(!rt.state.networth.update.as_ref().unwrap().review_only);
    assert!(node(&rt.accessibility_json(), "networth/update/review-bar").is_none());

    // Returning to Nov 20 restores the review toggle with all original review_ids intact.
    rt.update(|s, _| {
        let d = s.data.clone();
        if let Some(f) = &mut s.networth.update {
            f.date = crate::ui::DateDraft::new(day(2026, 11, 20));
            f.follow_date(&d);
        }
    });
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "networth/update/review-bar").is_some());
    assert!(rt.state.networth.update.as_ref().unwrap().review_ids.contains(&home));
}

#[test]
fn review_with_places_focuses_first_visual_invalid_row_and_handles_missing_and_deleted_accounts() {
    // 1. Places enabled: Home (no place, added first) and Brokerage (Fidelity, added second) in review.
    let mut d = Data::new_file();
    let home = d.add_account("Home", AccountCategory::Property);
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    let checking = d.add_account("Checking", AccountCategory::Cash);
    d.set_place(brokerage, "Fidelity");
    d.upsert_snapshot(day(2026, 10, 15), "", vec![
        bal(home, 50_000_000, By::Typed),
        bal(brokerage, 6_000_000, By::Typed),
        bal(checking, 300_000, By::Typed),
    ]);
    d.upsert_snapshot(day(2026, 11, 20), "", vec![
        bal(home, 50_000_000, By::Carried),
        bal(brokerage, 6_000_000, By::Carried),
        bal(checking, 320_000, By::Typed),
    ]);
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.click("networth/freshness/review");
    frames(&mut rt, 3);
    rt.update(move |s, _| {
        if let Some(f) = &mut s.networth.update {
            for id in [home, brokerage] {
                if let Some(l) = f.lines.iter_mut().find(|l| l.account == id) {
                    l.amount.set_text("bad");
                }
            }
        }
    });
    frames(&mut rt, 2);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    // Home is rendered first in flat review order, so Home gets focus (not Fidelity's Brokerage).
    assert_eq!(
        rt.state.networth.update.as_ref().unwrap().first_invalid(&rt.state.data),
        Some((format!("networth/update/line-{home}"), format!("networth/update/amount-{home}"))),
    );
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);

    // 2. Account without history opened from Balance dates and deleted -> view switch stays visible.
    let unrecorded = rt.state.edit(|d| d.add_account("New Wallet", AccountCategory::Cash));
    frames(&mut rt, 2);
    rt.click(&format!("networth/freshness/account-{unrecorded}"));
    frames(&mut rt, 2);
    rt.click("networth/account/edit");
    frames(&mut rt, 3);
    rt.click("networth/edit/manage");
    frames(&mut rt, 3);
    rt.click("networth/delete-account/confirm");
    frames(&mut rt, 3);
    assert!(node(&rt.accessibility_json(), "networth/accounts-mode").is_some());
}

#[test]
fn account_page_unknown_origin_and_missing_account_new_day_review_stay_honest() {
    // 1. Deleted intermediate snapshot -> meaningful_date is None; account page never claims "Balance on Nov 20".
    let mut d = Data::new_file();
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let savings = d.add_account("Savings", AccountCategory::Cash);
    let skipped = d.add_account("Travel Card", AccountCategory::CreditCard);
    d.upsert_snapshot(day(2026, 10, 1), "", vec![
        bal(checking, 100_000, By::Typed),
        bal(savings, 500_000, By::Typed),
        bal(skipped, 50_000, By::Typed),
    ]);
    let mid = d.upsert_snapshot(day(2026, 11, 1), "", vec![bal(checking, 200_000, By::Typed), bal(savings, 510_000, By::Typed)]);
    d.upsert_snapshot(day(2026, 11, 19), "", vec![bal(checking, 200_000, By::Carried), bal(savings, 520_000, By::Typed)]);
    d.delete_snapshot(mid);

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    app.open_account(checking);
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Balance in Nov 19, 2026 snapshot"), "{tree}");
    assert!(!shows_text(&tree, "Balance on Nov 19, 2026"), "{tree}");
    assert!(shows_text(&tree, "earlier date unknown"), "{tree}");

    // 2. Back to Balance dates (latest is Nov 19, today is Nov 20): reviewing Travel Card (missing
    // in Nov 19, last typed Oct 1) shows "Not in Nov 19", never a fresh "Typed · Oct 1".
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    rt.click("networth/freshness/review");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let skipped_line = node(&tree, &format!("networth/update/line-{skipped}")).unwrap();
    assert!(shows_text(skipped_line, "Not in Nov 19"), "{skipped_line}");
    assert!(!shows_text(skipped_line, "Typed · Oct 1"), "{skipped_line}");
    assert!(shows_text(&tree, "Other accounts are kept from their latest balances."));
}

/// Issue #46 worked example end-to-end: Nov 20 after a price refresh, Checking (Nov 19, 1d)
/// and Savings (Oct 21, 30d) stay Carried forward without review; Car (Oct 20, 31d) and
/// Credit card (Not recorded) are reviewed via the filtered Update balances form, saving all
/// five accounts cleanly and keeping keyboard focus on Balance dates when the button disappears.
#[test]
fn issue_46_worked_example_end_to_end_review_filter_save_and_focus() {
    let mut d = Data::new_file();
    d.allow_prices_in("USD");
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let savings = d.add_account("Savings", AccountCategory::Cash);
    let car = d.add_account("Car", AccountCategory::Vehicle);
    let card = d.add_account("Credit card", AccountCategory::CreditCard);

    d.upsert_snapshot(day(2026, 10, 20), "", vec![bal(car, 2_600_000, By::Typed)]);
    d.upsert_snapshot(day(2026, 10, 21), "", vec![bal(car, 2_600_000, By::Kept), bal(savings, 3_500_000, By::Typed)]);
    d.upsert_snapshot(
        day(2026, 11, 19),
        "",
        vec![
            bal(brokerage, 6_500_000, By::Typed),
            bal(checking, 327_807, By::Typed),
            bal(savings, 3_500_000, By::Kept),
            bal(car, 2_600_000, By::Kept),
        ],
    );
    d.upsert_snapshot(
        day(2026, 11, 20),
        "",
        vec![
            bal(brokerage, 6_817_685, By::Priced),
            bal(checking, 327_807, By::Carried),
            bal(savings, 3_500_000, By::Carried),
            bal(car, 2_600_000, By::Carried),
        ],
    );

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);

    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "2 balances to review"));
    assert!(shows_text(&tree, "1 older than 30 days, 1 not recorded."));
    assert!(shows_text(&tree, "3 carried forward"));
    assert!(shows_text(&tree, "Review 2 balances"));
    let chk = node(&tree, &format!("networth/freshness/account-{checking}")).unwrap();
    assert!(shows_text(chk, "Carried forward") && shows_text(chk, "Nov 19, 2026"));
    let sav = node(&tree, &format!("networth/freshness/account-{savings}")).unwrap();
    assert!(shows_text(sav, "Carried forward") && shows_text(sav, "Oct 21, 2026"));

    // Filter to To review · 2: only Car and Credit card appear; Escape returns to All.
    rt.click("networth/freshness/filter/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.freshness_filter, FreshnessFilter::Attention);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/freshness/account-{car}")).is_some());
    assert!(node(&tree, &format!("networth/freshness/account-{card}")).is_some());
    assert!(node(&tree, &format!("networth/freshness/account-{checking}")).is_none());
    assert!(node(&tree, &format!("networth/freshness/account-{savings}")).is_none());
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.freshness_filter, FreshnessFilter::All);

    // Open "Review 2 balances" via keyboard so focus restoration is tested when it disappears.
    rt.update(|_, tx| tx.focus("networth/freshness/review", true));
    frames(&mut rt, 2);
    press(&mut rt, Key::Text(" ".into()));
    frames(&mut rt, 3);
    assert!(rt.state.networth.update.is_some());
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/update/amount-{car}")).is_some());
    assert!(node(&tree, &format!("networth/update/amount-{card}")).is_some());
    assert!(node(&tree, &format!("networth/update/amount-{checking}")).is_none());
    assert!(node(&tree, &format!("networth/update/amount-{savings}")).is_none());
    assert!(node(&tree, &format!("networth/update/amount-{brokerage}")).is_none());

    // Update Car and Credit card, then save with Enter.
    type_text(&mut rt, "25500");
    press(&mut rt, Key::Tab);
    frames(&mut rt, 1);
    type_text(&mut rt, "420");
    frames(&mut rt, 1);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 4);
    assert!(rt.state.networth.update.is_none());

    // Saving preserved all five accounts and their origins.
    let latest = rt.state.data.latest_snapshot().unwrap();
    assert_eq!(latest.balances.len(), 5);
    assert_eq!(latest.by(brokerage), Some(By::Priced));
    assert_eq!(latest.by(checking), Some(By::Carried));
    assert_eq!(latest.by(savings), Some(By::Carried));
    assert_eq!(latest.by(car), Some(By::Typed));
    assert_eq!(latest.by(card), Some(By::Typed));

    // Balance dates now says nothing needs review, hides Review and filter, and focus stays live.
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No balances need review"));
    assert!(shows_text(&tree, "2 carried forward"));
    assert!(node(&tree, "networth/freshness/review").is_none());
    assert!(node(&tree, "networth/freshness/filter").is_none());
    let chk = node(&tree, &format!("networth/freshness/account-{checking}")).unwrap();
    assert!(shows_text(chk, "Carried forward") && shows_text(chk, "Nov 19, 2026"));
    let fk = focused_key(&rt);
    assert!(
        fk.as_deref().is_some_and(|k| k.starts_with("networth/freshness/account-")),
        "focus should land on Balance dates row when Review disappears, got {fk:?}"
    );
}
