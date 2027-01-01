//! Headless UI tests: the worked example of driving a screen with clicks and keys.

use rune::Key;

use crate::app::{App, Route};
use crate::model::{AccountCategory, Data, Money, demo};
use crate::testutil::{saved, store};
use crate::testutil::{TempDir, frames, has_state, node, press, runtime, shows_text, type_text};

fn open_dialog(rt: &mut rune::Runtime<App>) {
    rt.click("networth/add-account");
    frames(rt, 2);
    assert!(rt.state.networth.add.is_some(), "the dialog opened");
}

#[test]
fn add_account_end_to_end_saves_and_shows_it() {
    let dir = TempDir::new("add-account");
    let mut app = App::new(Data::new_file(), Some(store(&dir.0)), demo::today());
    app.route = Route::NetWorth;
    let mut rt = runtime(app);
    rt.frame(0.0);

    // Empty state first, with its own way in.
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No accounts yet"));
    assert!(node(&tree, "networth/empty-add").is_some());

    open_dialog(&mut rt);
    // The name field has focus as the dialog opens: type straight away.
    type_text(&mut rt, "Joint Checking");
    // Tab to the category picker, then to the balance field.
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "$2,500.75");
    assert_eq!(rt.state.networth.add.as_ref().map(|a| a.balance.edit.text.as_str()), Some("$2,500.75"));

    // Enter submits from inside a field.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none(), "the dialog closed");
    let account = rt.state.data.accounts.first().cloned().unwrap_or_else(|| panic!("an account was added"));
    assert_eq!((account.name.as_str(), account.category), ("Joint Checking", AccountCategory::Cash));
    assert_eq!(rt.state.data.latest_balance(account.id), Some(Money::from_cents(250_075)));
    assert_eq!(rt.state.data.latest_snapshot().map(|s| s.date), Some(demo::today()), "recorded today");

    // It re-rendered: Overview shows the new balance, and Accounts lists the row.
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$2,500.75"));
    rt.click("networth/tabs/segment1");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/account-{}", account.id)).is_some());
    assert!(shows_text(&tree, "$2,500.75"));

    // And it was saved: the poll handed it to the store; quitting flushes it to disk.
    rt.state.flush();
    let loaded = saved(&dir.0, "Home");
    assert!(loaded.accounts.iter().any(|a| a.name == "Joint Checking"));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn invalid_input_shows_inline_errors_and_keeps_the_dialog_open() {
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    let before = rt.state.data.accounts.len();
    open_dialog(&mut rt);

    // Empty name and a bad amount.
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "12.345");
    rt.click("networth/add/submit");
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_some(), "still open");
    assert_eq!(rt.state.data.accounts.len(), before, "nothing added");
    assert!(!rt.state.is_dirty());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Enter a name for the account."));
    assert!(shows_text(&tree, "Use at most two decimal places."));
    let input = node(&tree, "networth/add/balance").and_then(|n| node(n, "input"));
    assert!(input.is_some_and(|n| has_state(n, "invalid")), "the balance input is marked invalid: {input:?}");

    // A duplicate name is refused too (case-insensitive).
    rt.update(|_, tx| tx.focus("networth/add/name", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "brokerage");
    rt.click("networth/add/submit");
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "You already have an account named"));

    // Esc cancels without saving.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none());
    assert_eq!(rt.state.data.accounts.len(), before);
}

/// A run of accounts by keyboard: Command-Enter (from the balance field) adds one and stays,
/// keeping the category; "Add another" is the same action; Enter adds the last and closes.
#[test]
fn command_enter_adds_an_account_and_stays_for_the_next() {
    let mut rt = runtime(App::scene(Data::new_file(), Route::NetWorth));
    rt.frame(0.0);
    rt.update(|s, _| s.open_add_account());
    frames(&mut rt, 2);
    rt.update(|s, _| {
        if let Some(a) = &mut s.networth.add {
            a.category = AccountCategory::Retirement;
        }
    });
    frames(&mut rt, 1);
    assert_eq!(crate::testutil::focused_key(&rt).as_deref(), Some("input"), "the name field has the focus");
    type_text(&mut rt, "Roth IRA");
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "48,315.94");
    rt.key(rune::KeyEvent { key: Key::Enter, mods: rune::Mods::CMD });
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.accounts.len(), 1);
    let form = rt.state.networth.add.as_ref().unwrap_or_else(|| panic!("still open"));
    assert_eq!((form.added.len(), form.category), (1, AccountCategory::Retirement), "the category is kept");
    assert!(form.name.edit.text.is_empty() && form.balance.edit.text.is_empty(), "name and balance are cleared");
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Added Roth IRA · Retirement · $48,315.94."));
    assert!(node(&tree, "networth/add/cancel").is_some_and(|n| n["name"] == "Done"));
    let name = node(&tree, "networth/add/name").and_then(|n| node(n, "input"));
    assert!(name.is_some_and(|n| has_state(n, "focused")), "focus is back on the name: {name:?}");

    // The button does the same.
    type_text(&mut rt, "HSA");
    rt.click("networth/add/secondary");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.accounts.len(), 2);
    assert!(shows_text(&rt.accessibility_json(), "2 accounts added"));
    // A bad form stays open with its error and adds nothing.
    rt.key(rune::KeyEvent { key: Key::Enter, mods: rune::Mods::CMD });
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.accounts.len(), 2);
    assert!(shows_text(&rt.accessibility_json(), "Enter a name for the account."));
    // Enter adds the last one and closes.
    type_text(&mut rt, "401(k)");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none());
    let d = &rt.state.data;
    assert_eq!(d.accounts.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Roth IRA", "HSA", "401(k)"]);
    assert!(d.accounts.iter().all(|a| a.category == AccountCategory::Retirement));
}

#[test]
fn typing_clears_a_fields_error() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    app.open_add_account();
    assert!(app.submit_add_account().is_none());
    assert!(app.networth.add.as_ref().is_some_and(|a| a.name.error.is_some()));
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("networth/add/name", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "S");
    assert!(rt.state.networth.add.as_ref().is_some_and(|a| a.name.error.is_none()));
}

#[test]
fn liabilities_and_blank_balances() {
    let mut app = App::scene(Data::new_file(), Route::NetWorth);
    app.open_add_account();
    if let Some(a) = &mut app.networth.add {
        a.name.set_text("Car loan");
        a.category = AccountCategory::Loan;
    }
    let id = app.submit_add_account();
    assert!(id.is_some());
    assert!(app.is_dirty());
    assert!(app.data.snapshots.is_empty(), "no balance typed, no snapshot");
    assert!(app.data.accounts[0].is_liability());

    // What isn't an amount is still refused, under the field.
    app.open_add_account();
    if let Some(a) = &mut app.networth.add {
        a.name.set_text("Card");
        a.balance.set_text("12,34.567");
    }
    assert!(app.submit_add_account().is_none());
    assert!(app.networth.add.as_ref().is_some_and(|a| a.balance.error.is_some()));
}

#[test]
fn an_account_can_start_below_zero_and_a_debt_in_credit_reads_as_a_credit() {
    // A credit card paid over (the bank owes you) and a current account that starts
    // overdrawn: Add account takes the balance, as Update balances always has.
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    let before = rt.state.data.current_totals();
    rt.click("networth/add-account");
    frames(&mut rt, 2);
    type_text(&mut rt, "Store card");
    rt.update(|s, tx| {
        if let Some(a) = &mut s.networth.add {
            a.category = AccountCategory::CreditCard;
        }
        tx.focus("networth/add/balance", false);
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Use a minus sign for a credit."), "the field says a negative amount is welcome");
    type_text(&mut rt, "-45.10");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.networth.add.is_none(), "saved and closed, not refused");
    let card = rt.state.data.accounts.iter().find(|a| a.name == "Store card").map(|a| a.id).unwrap_or_else(|| panic!("the card was added"));
    assert_eq!(rt.state.data.latest_balance(card), Some(Money::from_cents(-4_510)));
    // Net worth = assets − liabilities: the credit takes from what is owed, so net worth is
    // up by it.
    let now = rt.state.data.current_totals();
    assert_eq!(now.liabilities, before.liabilities - Money::from_cents(4_510));
    assert_eq!((now.assets, now.net_worth), (before.assets, before.net_worth + Money::from_cents(4_510)));
    // It reads as a credit in the page's ordinary words, never as a minus (a loss).
    rt.click("networth/tabs/segment1");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$45.10 credit"), "the card's balance, in the table");
    let row = node(&tree, &format!("networth/account-{card}")).unwrap_or_else(|| panic!("the card's row")).clone();
    assert_eq!(row["name"].as_str(), Some("Store card, $45.10 credit"));
    // Its balance is never written with a minus. (Its change is: what is owed fell by $45.10,
    // which is the one signed figure in the row, and a good one.)
    let said = row["description"].as_str().unwrap_or_default();
    let minus: Vec<&str> = said.split(", ").filter(|t| t.contains("$45.10") && (t.starts_with('\u{2212}') || t.starts_with('-'))).collect();
    assert_eq!(minus, ["\u{2212}$45.10"], "the change");
    // Its own page says the same.
    rt.update(move |s, _| s.networth.account = Some(card));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    let balance = node(&tree, "networth/account/balance").and_then(|n| n["name"].as_str()).unwrap_or_default().to_owned();
    assert!(balance.starts_with("Owed on") && balance.ends_with("$45.10 credit"), "{balance}");
    // An asset below zero (overdrawn) is taken too, and stays a minus: that one is a loss.
    let mut app = App::scene(demo::data(), Route::NetWorth);
    app.open_add_account();
    if let Some(a) = &mut app.networth.add {
        a.name.set_text("Overdrawn current account");
        a.category = AccountCategory::Cash;
        a.balance.set_text("\u{2212}$120.00");
    }
    let id = app.submit_add_account().unwrap_or_else(|| panic!("an overdrawn opening balance is accepted"));
    assert_eq!(app.data.latest_balance(id), Some(Money::from_cents(-12_000)));
    // The shared words: a debt's amount below zero is a credit; anything else is as it was.
    assert_eq!(crate::ui::owed_words(Money::from_cents(-12_000), crate::model::MoneyFmt::visible("$")), "$120.00 credit");
    assert_eq!(crate::ui::owed_words(Money::from_cents(134_499), crate::model::MoneyFmt::visible("$")), "$1,344.99");
    assert_eq!(crate::ui::owed_words(Money::ZERO, crate::model::MoneyFmt::visible("$")), "$0.00");
}

#[test]
fn snapshots_picked_the_other_way_round_still_read_earlier_to_later() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    let (prev, latest) = (app.data.previous_snapshot().map(|s| s.id), app.data.latest_snapshot().map(|s| s.id));
    app.networth.compare.from = latest;
    app.networth.compare.to = prev;
    assert_eq!(super::table::picked(&app), latest.map(|l| (prev, l)), "the later one is the one compared to");
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Total net worth on Nov 1, 2026") && shows_text(&tree, "since Oct 1"), "the headline follows the later date");
}

#[test]
fn an_archived_account_can_still_be_reached_when_no_snapshot_is_left() {
    let mut d = Data::new_file();
    let id = d.add_account("Old savings", AccountCategory::Cash);
    let snap = d.record_balance(demo::today(), id, Money::from_cents(10_000));
    assert!(d.delete_account(id) && d.accounts.iter().any(|a| a.archived), "an account with history is archived");
    d.delete_snapshot(snap);
    let mut rt = runtime(App::scene(d, Route::NetWorth));
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/account-{id}")).is_some(), "listed, so it can be restored");
    assert!(shows_text(&tree, "archived"));
    assert!(node(&tree, "networth/first-update").is_none(), "nothing to record balances for yet");
    rt.click(&format!("networth/account-{id}"));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Restore account"));
}

#[test]
fn each_snapshot_picker_keeps_what_it_shows_when_the_other_changes() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    let ids: Vec<_> = app.data.snapshots.iter().map(|s| s.id).collect();
    let (first, second, prev, latest) = (ids[0], ids[1], ids[ids.len() - 2], ids[ids.len() - 1]);
    assert_eq!(super::table::picked(&app), Some((Some(prev), latest)));
    // An older date in the right picker: the pair reads earlier to later, first then prev.
    super::table::choose(&mut app, false, first);
    assert_eq!(super::table::picked(&app), Some((Some(first), prev)));
    // Now the right picker (showing prev) goes to the latest: the left one stays where it was.
    super::table::choose(&mut app, false, latest);
    assert_eq!(super::table::picked(&app), Some((Some(first), latest)));
    // And the left one changes without moving the right.
    super::table::choose(&mut app, true, second);
    assert_eq!(super::table::picked(&app), Some((Some(second), latest)));
    // A later date on the left swaps them, and both pickers still hold what they show.
    super::table::choose(&mut app, false, prev);
    super::table::choose(&mut app, true, latest);
    assert_eq!(super::table::picked(&app), Some((Some(prev), latest)));
    assert_eq!((app.networth.compare.from, app.networth.compare.to), (Some(prev), Some(latest)));
}

#[test]
fn a_balance_left_blank_isnt_shown_as_a_fall_to_zero() {
    let mut d = Data::new_file();
    let checking = d.add_account("Everyday Checking", AccountCategory::Cash);
    let savings = d.add_account("Savings", AccountCategory::Cash);
    let day = |n| crate::model::Date::new(2026, 10, n).unwrap_or_else(|| panic!("date"));
    let bal = |account, cents| crate::model::Balance { account, amount: Money::from_cents(cents), by: Default::default() };
    d.upsert_snapshot(day(1), "", vec![bal(checking, 638_710), bal(savings, 100_000)]);
    d.upsert_snapshot(day(20), "", vec![bal(savings, 110_000)]);
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.tab = super::Tab::Accounts;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "No change to show"), "the change cell says there is none");
    assert!(!shows_text(&tree, "−$6,387.10"), "not a loss of the whole balance");
}

#[test]
fn overviews_all_accounts_link_opens_the_accounts_whichever_tab_was_left() {
    let mut app = App::scene(demo::data(), Route::Overview);
    app.networth.tab = super::Tab::Snapshots;
    app.expenses.lower = crate::expenses::Lower::Grid;
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.click("overview/all-accounts");
    frames(&mut rt, 2);
    assert!(rt.state.route == Route::NetWorth && rt.state.networth.tab == super::Tab::Accounts);
    rt.update(|s, _| s.navigate(Route::Overview));
    frames(&mut rt, 2);
    rt.update(|_, tx| tx.scroll_center_in_instant("overview/page", "overview/all-bills"));
    frames(&mut rt, 2);
    rt.click("overview/all-bills");
    frames(&mut rt, 2);
    assert!(rt.state.route == Route::Expenses && rt.state.expenses.lower != crate::expenses::Lower::Grid);
}

#[test]
fn a_debt_in_credit_reads_as_a_credit_under_the_pointer_on_its_chart() {
    let d = crate::model::demo_more::overpaid();
    let card = d.accounts.iter().find(|a| a.name == "Visa Signature").map(|a| a.id).unwrap_or_else(|| panic!("the card"));
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.account = Some(card);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("Visa Signature $120 credit"), "the latest point's words");
    assert!(!tree.contains("Visa Signature \u{2212}$120") && !tree.contains("Visa Signature −$120"));
}

#[test]
fn a_credit_under_half_a_unit_is_nothing_in_whole_units() {
    use crate::model::Money;
    assert_eq!(crate::ui::owed_words_whole(Money::from_cents(-25), crate::model::MoneyFmt::visible("$")), "$0");
    assert_eq!(crate::ui::owed_words_whole(Money::from_cents(-50), crate::model::MoneyFmt::visible("$")), "$1 credit");
    assert_eq!(crate::ui::owed_words_whole(Money::from_cents(-12_000), crate::model::MoneyFmt::visible("$")), "$120 credit");
    assert_eq!(crate::ui::owed_words(Money::from_cents(-25), crate::model::MoneyFmt::visible("$")), "$0.25 credit", "to the cent it is a credit");
    // The same on a chart's readout, which is compact: the card 25 cents in credit.
    let mut d = crate::model::demo_more::overpaid();
    let card = d.accounts.iter().find(|a| a.name == "Visa Signature").map(|a| a.id).unwrap_or_else(|| panic!("the card"));
    let latest = d.latest_snapshot().map(|s| s.date).unwrap_or_else(|| panic!("a snapshot"));
    d.record_balance(latest, card, Money::from_cents(-25));
    let mut app = App::scene(d, Route::NetWorth);
    app.networth.account = Some(card);
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("Visa Signature $0") && !tree.contains("$0 credit"), "nothing owed, and no credit to speak of");
}

#[test]
fn breakdown_readout_stays_below_the_lines_and_both_axes() {
    for size in [crate::shell::WINDOW_SIZE, (860.0, 560.0)] {
        let mut app = App::scene(demo::data(), Route::NetWorth);
        app.networth.breakdown = true;
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
        rt.set_strict_keys(true);
        rt.frame(0.0);
        let plot = rt.presented("networth/chart-plot").unwrap().0;
        for index in [0, 12] {
            let [x, y, w, h] = rt.presented(&format!("networth/chart-band-{index}")).unwrap().0;
            rt.pointer_move(x + w * 0.5, y + h * 0.5);
            frames(&mut rt, 2);
            assert_eq!(rt.state.networth.hover, Some(index));
            assert_eq!(rt.presented("networth/chart-plot").unwrap().0, plot);
            let [left, top, width, _] = rt.presented("readout").unwrap().0;
            assert!(left >= plot[0] && left + width <= size.0);
            for key in ["x-axis", "y-axis"] {
                let [_, y, _, h] = rt.presented(key).unwrap().0;
                assert!(top >= y + h, "{key} at {y}+{h}, readout at {top}");
            }
        }
    }
}

#[test]
fn balance_sheet_footer_aligns_with_the_table_and_leaves_room_for_the_rule() {
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    rt.click("networth/update-balances");
    frames(&mut rt, 3);
    rt.settle_all();
    let [left, top, width, height] = rt.presented("networth/update/lines").unwrap().0;
    let [preview, y, _, _] = rt.presented("networth/update/preview").unwrap().0;
    let [submit, _, button, _] = rt.presented("networth/update/submit").unwrap().0;
    assert!((preview - left).abs() < 1.0);
    assert!((submit + button - left - width).abs() < 1.0);
    assert!(y - (top + height) >= 32.0, "16 points on each side of the footer rule");
}

#[test]
fn invalid_balances_keep_the_account_and_figures_on_the_input_line() {
    let mut rt = runtime(App::scene(demo::data(), Route::NetWorth));
    rt.frame(0.0);
    rt.click("networth/update-balances");
    frames(&mut rt, 3);
    let id = rt.state.networth.update.as_ref().unwrap().lines[0].account;
    type_text(&mut rt, "bad");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    rt.settle_all();
    let all = rt.elements();
    let key = format!("networth/update/amount-{id}");
    let field = all.iter().find(|e| e.key.as_deref() == Some(&key)).unwrap().rect;
    let name = &rt.state.data.account(id).unwrap().name;
    let line = format!("networth/update/line-{id}");
    let line = all.iter().position(|e| e.key.as_deref() == Some(&line)).unwrap();
    let label = all.iter().find(|e| e.text.as_ref() == Some(name)
        && std::iter::successors(e.parent, |&i| all[i].parent).any(|i| i == line)).unwrap();
    let center = |r: [f32; 4]| r[1] + r[3] / 2.0;
    assert!((center(label.rect) - center(field)).abs() < 1.0, "{:?} {field:?}", label.rect);
    let error = rt.state.networth.update.as_ref().unwrap().lines[0].amount.error.as_ref().unwrap();
    let alert = all.iter().find(|e| e.text.as_ref() == Some(error)).unwrap();
    assert!(alert.rect[1] >= field[1] + field[3] && (alert.rect[0] - field[0]).abs() < 1.0, "{:?} {field:?}", alert.rect);
}
