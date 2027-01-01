//! Click-through UI tests for confirming unchanged balances in Update balances' Review mode.

use rune::Key;

use super::{AccountsView, Tab};
use crate::app::{App, Route};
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
