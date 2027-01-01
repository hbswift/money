//! Click-through UI and copy tests for Balance dates review, retype-to-confirm, all-stale
//! books, midnight rollover while Update balances is open, and summary wording variants.

use rune::Key;

use super::freshness_copy::summary_copy;
use super::{AccountsView, FreshnessFilter, Tab};
use crate::app::{App, Route};
use crate::model::freshness::{FreshnessCounts, ReviewCounts};
use crate::model::prices::By;
use crate::model::{AccountCategory, Balance, Data, Date, Money};
use crate::testutil::{frames, node, press, runtime, shows_text, type_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

fn bal(account: crate::model::AccountId, cents: i64, by: By) -> Balance {
    Balance { account, amount: Money::from_cents(cents), by }
}

#[test]
fn review_bar_explains_retype_to_confirm_and_retyping_same_digits_clears_review() {
    let mut app = App::scene(super::scenes_freshness::freshness_sample(), Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let home = app.data.accounts.iter().find(|a| a.name == "Home").unwrap().id;
    let car = app.data.accounts.iter().find(|a| a.name == "Subaru Outback").unwrap().id;
    let visa = app.data.accounts.iter().find(|a| a.name == "Visa Signature").unwrap().id;
    let mut rt = runtime(app);
    rt.frame(0.0);

    // Open "Review 2 balances": Review mode shows the retype-to-confirm hint.
    rt.click("networth/freshness/review");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let bar = node(&tree, "networth/update/review-bar").expect("review bar");
    assert!(shows_text(bar, "Retype an amount to confirm it's still right."), "{bar}");

    // Switching to All hides the hint; switching back to Review restores it.
    rt.click("networth/update/review-filter/segment0");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let bar = node(&tree, "networth/update/review-bar").expect("review bar");
    assert!(!shows_text(bar, "Retype an amount to confirm it's still right."), "{bar}");
    rt.click("networth/update/review-filter/segment1");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let bar = node(&tree, "networth/update/review-bar").expect("review bar");
    assert!(shows_text(bar, "Retype an amount to confirm it's still right."), "{bar}");

    // Saving without retyping leaves Home and Subaru Outback as Carried and still listed.
    rt.click("networth/update/submit");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "2 balances older than 30 days"));
    assert!(node(&tree, "networth/freshness/review").is_some());

    // Reopen Review 2 balances and retype the exact same digits for Home and Subaru Outback.
    rt.click("networth/freshness/review");
    frames(&mut rt, 3);
    rt.update(move |_, tx| tx.focus(format!("networth/update/amount-{home}"), true));
    frames(&mut rt, 2);
    rt.key(rune::KeyEvent { key: Key::Command('a'), mods: rune::Mods::CMD });
    frames(&mut rt, 1);
    type_text(&mut rt, "532510.00");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let home_line = node(&tree, &format!("networth/update/line-{home}")).expect("home line");
    assert!(shows_text(home_line, "Typed · unchanged"), "{home_line}");

    press(&mut rt, Key::Tab);
    frames(&mut rt, 2);
    type_text(&mut rt, "26017.56");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    let car_line = node(&tree, &format!("networth/update/line-{car}")).expect("car line");
    assert!(shows_text(car_line, "Typed · unchanged"), "{car_line}");

    rt.click("networth/update/submit");
    frames(&mut rt, 4);
    assert!(rt.state.networth.update.is_none());

    // Both retyped balances are saved as Typed on Nov 20 and cleared from the review list;
    // Visa Signature stays Carried forward from Nov 1.
    let latest = rt.state.data.latest_snapshot().unwrap();
    assert_eq!(latest.by(home), Some(By::Typed));
    assert_eq!(latest.by(car), Some(By::Typed));
    assert_eq!(latest.by(visa), Some(By::Carried));
    assert_eq!(latest.balance(home), Some(Money::from_cents(53_251_000)));
    assert_eq!(latest.balance(car), Some(Money::from_cents(2_601_756)));

    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No balances need review"));
    assert!(node(&tree, "networth/freshness/review").is_none());
    assert!(node(&tree, "networth/freshness/filter").is_none());
    let home_row = node(&tree, &format!("networth/freshness/account-{home}")).unwrap();
    assert!(shows_text(home_row, "Typed · unchanged") && shows_text(home_row, "Nov 20, 2026"), "{home_row}");
    let car_row = node(&tree, &format!("networth/freshness/account-{car}")).unwrap();
    assert!(shows_text(car_row, "Typed · unchanged") && shows_text(car_row, "Nov 20, 2026"), "{car_row}");
    let visa_row = node(&tree, &format!("networth/freshness/account-{visa}")).unwrap();
    assert!(shows_text(visa_row, "Carried forward") && shows_text(visa_row, "Nov 1, 2026"), "{visa_row}");
}

#[test]
fn review_bar_omits_retype_hint_when_all_review_accounts_are_blank() {
    let mut d = Data::new_file();
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let _missing = d.add_account("New Card", AccountCategory::CreditCard);
    d.upsert_snapshot(day(2026, 11, 20), "", vec![bal(checking, 300_000, By::Typed)]);

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);

    rt.click("networth/freshness/review");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let bar = node(&tree, "networth/update/review-bar").expect("review bar");
    assert!(!shows_text(bar, "Retype an amount to confirm it's still right."), "{bar}");
}

#[test]
fn all_accounts_needing_review_hides_noop_filter_and_still_shows_retype_hint() {
    // Works for both a single-account book and a multi-account book after >30 days.
    for names in [&["Home"][..], &["Home", "Checking"][..]] {
        let mut d = Data::new_file();
        let ids: Vec<_> = names.iter().map(|n| d.add_account(n, AccountCategory::Cash)).collect();
        d.upsert_snapshot(
            day(2026, 10, 10),
            "",
            ids.iter().map(|&id| bal(id, 100_000, By::Typed)).collect(),
        );

        let mut app = App::scene(d, Route::NetWorth);
        app.networth.tab = Tab::Accounts;
        app.networth.accounts_view = AccountsView::Freshness;
        let mut rt = runtime(app);
        rt.frame(0.0);

        // Balance dates hides the redundant All | Older than 30 days filter when every row needs review.
        let tree = rt.accessibility_json();
        assert!(node(&tree, "networth/freshness/review").is_some());
        assert!(node(&tree, "networth/freshness/filter").is_none(), "no-op filter must stay hidden");

        // Opening Review omits the redundant All/Review toggle but still shows the retype hint.
        rt.click("networth/freshness/review");
        frames(&mut rt, 3);
        let tree = rt.accessibility_json();
        assert!(node(&tree, "networth/update/review-filter").is_none(), "redundant toggle must stay hidden");
        let bar = node(&tree, "networth/update/review-bar").expect("retype hint bar");
        assert!(shows_text(bar, "Retype an amount to confirm it's still right."), "{bar}");

        // Retyping the exact same digits for every account clears review on save.
        for (i, &id) in ids.iter().enumerate() {
            if i == 0 {
                rt.update(move |_, tx| tx.focus(format!("networth/update/amount-{id}"), true));
                frames(&mut rt, 2);
                rt.key(rune::KeyEvent { key: Key::Command('a'), mods: rune::Mods::CMD });
                frames(&mut rt, 1);
            } else {
                press(&mut rt, Key::Tab);
                frames(&mut rt, 2);
            }
            type_text(&mut rt, "1000.00");
            frames(&mut rt, 1);
        }
        rt.click("networth/update/submit");
        frames(&mut rt, 4);
        assert!(rt.state.networth.update.is_none());
        let tree = rt.accessibility_json();
        assert!(shows_text(&tree, "No balances need review"));
        assert!(node(&tree, "networth/freshness/review").is_none());
    }
}

#[test]
fn open_review_dialog_expands_safely_at_midnight_preserving_edits_and_date() {
    let mut d = Data::new_file();
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let savings = d.add_account("Savings", AccountCategory::Cash);
    let car = d.add_account("Car", AccountCategory::Vehicle);

    d.upsert_snapshot(day(2026, 10, 20), "", vec![bal(car, 2_600_000, By::Typed)]);
    d.upsert_snapshot(day(2026, 10, 21), "", vec![bal(car, 2_600_000, By::Kept), bal(savings, 3_500_000, By::Typed)]);
    d.upsert_snapshot(
        day(2026, 11, 19),
        "",
        vec![bal(checking, 300_000, By::Typed), bal(savings, 3_500_000, By::Kept), bal(car, 2_600_000, By::Kept)],
    );

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);

    // On Nov 20, only Car needs review. Open Review 1 balance and type a new amount for Car.
    rt.click("networth/freshness/review");
    frames(&mut rt, 3);
    assert!(node(&rt.accessibility_json(), &format!("networth/update/amount-{savings}")).is_none());
    type_text(&mut rt, "25000");
    frames(&mut rt, 2);

    // Midnight rolls to Nov 21 while the dialog is open: Savings is now 31 days old too.
    // The dialog expands safely so nothing is hidden behind a stale filter, keeping Car's edit and Nov 20 date.
    rt.update(|s, _| assert!(s.roll_date(day(2026, 11, 21))));
    frames(&mut rt, 2);
    let form = rt.state.networth.update.as_ref().expect("dialog stays open");
    assert!(!form.review_only);
    assert_eq!(form.date.date(), Some(day(2026, 11, 20)));
    let car_line = form.lines.iter().find(|l| l.account == car).unwrap();
    assert_eq!(car_line.amount.edit.text, "25000");
    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/update/review-bar").is_none(), "stale filter bar must clear");
    assert!(node(&tree, &format!("networth/update/amount-{savings}")).is_some(), "Savings now visible");
    assert!(node(&tree, &format!("networth/update/amount-{checking}")).is_some());

    // Rolling further on Balance dates when every account becomes old also clears a selected filter.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    rt.click("networth/freshness/filter/segment1");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.freshness_filter, FreshnessFilter::Attention);
    rt.update(|s, _| assert!(s.roll_date(day(2026, 12, 20))));
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.freshness_filter, FreshnessFilter::All);
    assert!(node(&rt.accessibility_json(), "networth/freshness/filter").is_none());
}

#[test]
fn unknown_date_after_editing_earlier_snapshot_uses_cause_neutral_subtitle() {
    let mut d = Data::new_file();
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let s1 = d.upsert_snapshot(day(2026, 11, 19), "", vec![bal(checking, 100_000, By::Typed)]);
    d.upsert_snapshot(day(2026, 11, 20), "", vec![bal(checking, 100_000, By::Carried)]);
    // Edit Nov 19 without deleting any snapshot -> amount mismatch leaves Nov 20's origin date unknown.
    d.save_snapshot(Some(s1), day(2026, 11, 19), "", vec![bal(checking, 110_000, By::Typed)]);

    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    app.networth.accounts_view = AccountsView::Freshness;
    let mut rt = runtime(app);
    rt.frame(0.0);

    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "1 balance with an unknown date"), "{tree}");
    assert!(shows_text(&tree, "The date this balance was last typed or repriced isn't known."), "{tree}");
    assert!(!shows_text(&tree, "no longer in the book"), "{tree}");
}

#[test]
fn summary_copy_covers_archived_unknown_missing_and_historical_variants() {
    let nov20 = day(2026, 11, 20);
    let any = FreshnessCounts { typed: 2, ..Default::default() };

    // Up-to-date variants with archived accounts.
    assert_eq!(
        summary_copy(true, nov20, ReviewCounts::default(), any, false, true),
        ("No balances need review".into(), "Archived accounts don't need review.".into()),
    );
    assert_eq!(
        summary_copy(true, nov20, ReviewCounts::default(), any, true, true),
        ("No balances need review".into(), "No active balance is older than 30 days.".into()),
    );

    // Old balances qualify as "active" when archived accounts are shown in the snapshot.
    assert_eq!(
        summary_copy(true, nov20, ReviewCounts { old: 1, ..Default::default() }, any, true, true).0,
        "1 active balance older than 30 days",
    );
    assert_eq!(
        summary_copy(true, nov20, ReviewCounts { old: 2, ..Default::default() }, any, true, true).0,
        "2 active balances older than 30 days",
    );

    // Missing-only singular and plural.
    assert_eq!(
        summary_copy(true, nov20, ReviewCounts { missing: 1, ..Default::default() }, any, true, false),
        ("1 account not recorded".into(), "No balance was recorded for this account in this snapshot.".into()),
    );
    assert_eq!(
        summary_copy(true, nov20, ReviewCounts { missing: 2, ..Default::default() }, any, true, false),
        ("2 accounts not recorded".into(), "No balance was recorded for these accounts in this snapshot.".into()),
    );

    // Unknown-date singular, plural, and with archived accounts present.
    assert_eq!(
        summary_copy(true, nov20, ReviewCounts { unknown_date: 1, ..Default::default() }, any, true, false),
        ("1 balance with an unknown date".into(), "The date this balance was last typed or repriced isn't known.".into()),
    );
    assert_eq!(
        summary_copy(true, nov20, ReviewCounts { unknown_date: 2, ..Default::default() }, any, true, false),
        ("2 balances with unknown dates".into(), "The dates these balances were last typed or repriced aren't known.".into()),
    );
    assert_eq!(
        summary_copy(true, nov20, ReviewCounts { unknown_date: 1, ..Default::default() }, any, true, true).0,
        "1 active balance with an unknown date",
    );

    // Mixed reasons with archived accounts present.
    assert_eq!(
        summary_copy(true, nov20, ReviewCounts { old: 1, missing: 1, unknown_date: 1 }, any, true, true),
        ("3 active balances to review".into(), "1 older than 30 days, 1 not recorded, 1 with an unknown date.".into()),
    );

    // Earlier-snapshot variants: typed, priced-only, and mixed typed + priced.
    let sub = "Earlier snapshot \u{b7} review applies to the latest snapshot only.".to_owned();
    assert_eq!(
        summary_copy(false, nov20, ReviewCounts::default(), FreshnessCounts { priced: 1, ..Default::default() }, true, false),
        ("1 balance refreshed from prices".into(), sub.clone()),
    );
    assert_eq!(
        summary_copy(false, nov20, ReviewCounts::default(), FreshnessCounts { priced: 3, ..Default::default() }, true, false),
        ("All 3 balances refreshed from prices".into(), sub.clone()),
    );
    assert_eq!(
        summary_copy(false, nov20, ReviewCounts::default(), FreshnessCounts { typed: 2, priced: 1, ..Default::default() }, true, false),
        ("All 3 balances typed or repriced".into(), sub),
    );
}
