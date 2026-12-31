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

#[test]
fn snapshot_picker_inspects_oldest_snapshot_hides_review_and_preserves_compare() {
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
    assert!(node(&tree, "networth/freshness/review").is_none());

    // Pick an intermediate snapshot (Nov 1, 2026) that has kept balances: Review stays hidden
    // on historical snapshots, while filtering still works for inspection.
    rt.click("networth/freshness/snap-trigger");
    frames(&mut rt, 3);
    rt.click_by_role("list-box-option", "Nov 1, 2026");
    frames(&mut rt, 3);
    assert_eq!(rt.state.networth.freshness_snapshot, Some(nov1));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "2 balances kept unchanged"));
    assert!(shows_text(&tree, "Recorded from an earlier snapshot without a new entry."));
    assert!(node(&tree, "networth/freshness/review").is_none(), "no Review on historical snapshot");
    assert!(node(&tree, "networth/freshness/filter").is_some());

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
    assert!(shows_text(&tree, "Showing 3 to review and 1 edited"));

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
    d.upsert_snapshot(day(2026, 11, 1), "", vec![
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

#[test]
fn balance_as_of_and_last_typed_distinguish_priced_then_carried_dates() {
    let mut d = Data::new_file();
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    let checking = d.add_account("Checking", AccountCategory::Cash);
    d.upsert_snapshot(day(2026, 9, 1), "", vec![bal(brokerage, 6_000_000, By::Typed), bal(checking, 100_000, By::Typed)]);
    d.upsert_snapshot(day(2026, 10, 15), "", vec![bal(brokerage, 6_400_000, By::Priced), bal(checking, 100_000, By::Carried)]);
    d.upsert_snapshot(day(2026, 11, 20), "", vec![bal(brokerage, 6_400_000, By::Carried), bal(checking, 120_000, By::Typed)]);

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    let brk = node(&tree, &format!("networth/freshness/account-{brokerage}")).unwrap();
    assert!(shows_text(brk, "as of Oct 15, 2026"), "Balance as of uses priced date: {brk}");
    assert!(shows_text(brk, "last typed Sep 1, 2026"), "Last typed stays on typed date: {brk}");
}
