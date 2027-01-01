//! Headless tests of the main flows: update balances, same-date replace, edit a snapshot,
//! Compare, delete a snapshot, edit/archive/delete accounts, the thin states.

use rune::Key;
use rune::rune_json::Value;

use super::Tab;
use super::scenes::{many_accounts, one_snapshot};
use crate::app::{App, Route};
use crate::model::{AccountId, Data, Money, demo};
use crate::testutil::{TempDir, frames, has_state, node, press, runtime, shows_text, type_text};

type Rt = rune::Runtime<App>;

fn start(data: Data) -> Rt {
    let mut app = App::scene(data, Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt
}

fn account(rt: &Rt, name: &str) -> AccountId {
    rt.state.data.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

fn amount_input(tree: &Value, id: AccountId) -> Option<&Value> {
    node(tree, &format!("networth/update/amount-{id}")).and_then(|n| node(n, "input"))
}

fn focused(rt: &Rt, id: AccountId) -> bool {
    amount_input(&rt.accessibility_json(), id).is_some_and(|n| has_state(n, "focused"))
}

fn line_text(rt: &Rt, id: AccountId) -> String {
    rt.state.networth.update.as_ref().and_then(|f| f.lines.iter().find(|l| l.account == id)).map(|l| l.amount.edit.text.clone()).unwrap_or_default()
}

/// Opens an account row from the keyboard (it may be below the fold): focus it, press Space.
fn activate(rt: &mut Rt, key: &str) {
    let key = key.to_owned();
    rt.update(move |_, tx| tx.focus(&key, false));
    frames(rt, 1);
    press(rt, Key::Text(" ".into()));
    frames(rt, 2);
}

/// Opens "Edit account" the way a person does: the account's row opens its page, and the
/// page's "Edit account" opens the dialog.
fn open_edit(rt: &mut Rt, id: AccountId) {
    if rt.state.networth.account != Some(id) {
        activate(rt, &format!("networth/account-{id}"));
        assert_eq!(rt.state.networth.account, Some(id), "the row opens the account's page");
    }
    rt.click("networth/account/edit");
    frames(rt, 3);
    assert_eq!(rt.state.networth.edit.as_ref().map(|f| f.id), Some(id));
}

fn open_update(rt: &mut Rt) {
    rt.click("networth/update-balances");
    frames(rt, 3);
    assert!(rt.state.networth.update.is_some(), "the form opened");
}

#[test]
fn update_balances_saves_a_snapshot_and_the_screen_shows_it() {
    let dir = TempDir::new("update-balances");
    let mut app = App::new(demo::data(), Some(crate::testutil::store(&dir.0)), demo::today());
    app.route = Route::NetWorth;
    app.networth.tab = Tab::Accounts;
    let mut rt = runtime(app);
    rt.frame(0.0);
    let before = rt.state.data.snapshots.len();
    let (checking, savings, card) = (account(&rt, "Everyday Checking"), account(&rt, "High-Yield Savings"), account(&rt, "Visa Signature"));
    let old_savings = rt.state.data.latest_balance(savings);

    open_update(&mut rt);
    // Every active account is listed, prefilled; the archived one isn't.
    let tree = rt.accessibility_json();
    for a in rt.state.data.active_accounts() {
        assert!(amount_input(&tree, a.id).is_some(), "{} is listed", a.name);
    }
    assert!(amount_input(&tree, account(&rt, "Credit Union Savings")).is_none());
    // Prefilled with no comma in the text, and drawn grouped.
    assert_eq!(line_text(&rt, checking), "3278.07");
    assert_eq!(amount_input(&tree, checking).and_then(|n| n["value"].as_str()), Some("3,278.07"));
    assert!(shows_text(&tree, "Save snapshot"));

    // The first amount has focus with its text selected: typing replaces it.
    assert!(focused(&rt, checking), "first amount focused on open");
    type_text(&mut rt, "5,000");
    assert_eq!(line_text(&rt, checking), "5,000");
    // Tab moves down the list, selecting the next amount; leave savings as it is.
    press(&mut rt, Key::Tab);
    assert!(focused(&rt, savings));
    // Walk on to the card (two liabilities and the assets in between) and type over it.
    let order: Vec<AccountId> = rt.state.networth.update.as_ref().map(|f| f.lines.iter().map(|l| l.account).collect()).unwrap_or_default();
    let steps = order.iter().position(|id| *id == card).unwrap_or_else(|| panic!()) - 1;
    for _ in 0..steps {
        press(&mut rt, Key::Tab);
    }
    assert!(focused(&rt, card), "Tab reached the card");
    type_text(&mut rt, "($12.50)");
    // Enter saves.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.update.is_none(), "the form closed");

    let d = &rt.state.data;
    assert_eq!(d.snapshots.len(), before + 1);
    let latest = d.latest_snapshot().unwrap_or_else(|| panic!());
    assert_eq!(latest.date, demo::today());
    assert_eq!(latest.balance(checking), Some(Money::from_units(5_000)));
    assert_eq!(latest.balance(savings), old_savings, "unchanged amounts are carried");
    assert_eq!(latest.balance(card), Some(Money::from_cents(-1_250)), "negative amounts are accepted");
    assert_eq!(latest.balances.len(), d.active_accounts().count());

    // The screen moved on: header, cards and the account's row.
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &format!("as of Nov 20, 2026 · {} snapshots", before + 1)));
    assert!(shows_text(&tree, "since Nov 1"));
    assert!(shows_text(&tree, "Everyday Checking, $5,000.00"));
    assert!(shows_text(&tree, "Nov 1, 2026") && shows_text(&tree, "Nov 20, 2026"), "the table compares the two");

    rt.state.flush();
    let loaded = crate::testutil::saved(&dir.0, "Home");
    assert_eq!(loaded.snapshots.len(), before + 1);
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

#[test]
fn saving_on_the_same_date_warns_then_replaces() {
    let mut rt = start(demo::data());
    let checking = account(&rt, "Everyday Checking");
    // Today's first update.
    open_update(&mut rt);
    assert!(node(&rt.accessibility_json(), "networth/update/replaces").is_none(), "nothing on today yet");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let count = rt.state.data.snapshots.len();
    let id = rt.state.data.latest_snapshot().map(|s| s.id);

    // Again the same day: the form says it will replace, before saving.
    open_update(&mut rt);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "networth/update/replaces").is_some());
    assert!(shows_text(&tree, "There's already a snapshot on Nov 20, 2026. Saving replaces"));
    assert!(shows_text(&tree, "Replace snapshot"));
    type_text(&mut rt, "1");
    rt.update(|_, tx| tx.focus("networth/update/note", false));
    frames(&mut rt, 1);
    type_text(&mut rt, "Second try");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let d = &rt.state.data;
    assert_eq!(d.snapshots.len(), count, "replaced, not added");
    assert_eq!(d.latest_snapshot().map(|s| s.id), id, "same snapshot");
    assert_eq!(d.latest_snapshot().and_then(|s| s.balance(checking)), Some(Money::from_units(1)));
    assert_eq!(d.latest_snapshot().map(|s| s.note.as_str()), Some("Second try"));
}

#[test]
fn invalid_amounts_keep_the_form_open() {
    let mut rt = start(demo::data());
    let checking = account(&rt, "Everyday Checking");
    let before = rt.state.data.snapshots.len();
    open_update(&mut rt);
    type_text(&mut rt, "12.345");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.update.is_some(), "still open");
    assert_eq!(rt.state.data.snapshots.len(), before);
    assert!(!rt.state.is_dirty());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Use at most two decimal places."));
    assert!(amount_input(&tree, checking).is_some_and(|n| has_state(n, "invalid")));
    // Typing clears the error.
    type_text(&mut rt, "0");
    assert!(rt.state.networth.update.as_ref().is_some_and(|f| f.lines.iter().all(|l| l.amount.error.is_none())));
    // Esc cancels.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 2);
    assert!(rt.state.networth.update.is_none());
    assert_eq!(rt.state.data.snapshots.len(), before);
}

#[test]
fn a_long_form_tabs_to_the_last_account() {
    let mut rt = start(many_accounts());
    open_update(&mut rt);
    let order: Vec<AccountId> = rt.state.networth.update.as_ref().map(|f| f.lines.iter().map(|l| l.account).collect()).unwrap_or_default();
    assert!(order.len() >= 15, "{} lines", order.len());
    for id in &order[1..] {
        press(&mut rt, Key::Tab);
        assert!(focused(&rt, *id), "Tab reached {id}");
    }
    // The last line scrolled into the dialog, above the pinned buttons.
    let last = format!("networth/update/amount-{}", order[order.len() - 1]);
    let ([_, y, _, h], _) = rt.presented(&last).unwrap_or_else(|| panic!("{last} presented"));
    let ([_, by, _, _], _) = rt.presented("networth/update/submit").unwrap_or_else(|| panic!("submit presented"));
    assert!(y + h <= by, "the last amount ({y}+{h}) is above the buttons ({by})");
    // Blank lines (new accounts) are left out of the snapshot.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let latest = rt.state.data.latest_snapshot().unwrap_or_else(|| panic!());
    assert_eq!(latest.balances.len(), 11, "only the accounts with amounts");
}

#[test]
fn edit_a_snapshot_from_history() {
    let mut rt = start(demo::data());
    rt.click_by_role("tab", "Snapshots");
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.tab, Tab::Snapshots);
    let jan = rt.state.data.snapshots.iter().find(|s| s.date.iso() == "2026-01-01").map(|s| s.id).unwrap_or_else(|| panic!());
    rt.update(|s, _| s.networth.snapshots.select(jan.to_string()));
    frames(&mut rt, 1);
    rt.click("networth/snapshot-edit");
    frames(&mut rt, 3);
    let form = rt.state.networth.update.as_ref().unwrap_or_else(|| panic!("form open"));
    assert_eq!(form.editing, Some(jan));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Edit snapshot"));
    assert!(shows_text(&tree, "Save snapshot"), "editing its own date doesn't warn");
    type_text(&mut rt, "1");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let checking = account(&rt, "Everyday Checking");
    assert_eq!(rt.state.data.snapshot(jan).and_then(|s| s.balance(checking)), Some(Money::from_units(1)));
    assert_eq!(rt.state.data.snapshots.len(), 18);
}

#[test]
fn the_accounts_table_compares_two_snapshots_with_totals() {
    let mut rt = start(demo::data());
    let d = rt.state.data.clone();
    let c = d.latest_comparison().unwrap_or_else(|| panic!());
    let tree = rt.accessibility_json();
    for r in c.assets.iter().chain(&c.liabilities) {
        assert!(node(&tree, &format!("networth/account-{}", r.account)).is_some(), "{} listed", r.name);
    }
    let sym = d.symbol();
    let (from, to) = (c.totals_from(), c.totals_to());
    assert!(shows_text(&tree, &format!("Net worth: {} to {}", from.net_worth.format(crate::model::MoneyFmt::visible(sym)), to.net_worth.format(crate::model::MoneyFmt::visible(sym)))));
    assert!(shows_text(&tree, &format!("Liabilities: {} to {}", from.liabilities.format(crate::model::MoneyFmt::visible(sym)), to.liabilities.format(crate::model::MoneyFmt::visible(sym)))));
    assert!(shows_text(&tree, "Compare"), "the two pickers");
    assert!(shows_text(&tree, "Oct 1, 2026") && shows_text(&tree, "Nov 1, 2026"));
    // The closed account isn't in either of the last two snapshots.
    let closed = account(&rt, "Credit Union Savings");
    assert!(node(&tree, &format!("networth/account-{closed}")).is_none());

    // From the first snapshot: the closed account appears, with no balance on the right.
    let first = d.snapshots.first().map(|s| s.id);
    rt.update(|s, _| s.networth.compare.from = first);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/account-{closed}")).is_some());
    assert!(shows_text(&tree, "Not recorded"));
    assert!(shows_text(&tree, "Jun 1, 2025"));
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());

    // A pick that no longer exists falls back to the default.
    rt.update(|s, _| s.networth.compare.from = Some(crate::model::SnapshotId(999_999)));
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "Oct 1, 2026"));
}

#[test]
fn delete_a_snapshot_with_confirmation() {
    let mut rt = start(demo::data());
    rt.click_by_role("tab", "Snapshots");
    frames(&mut rt, 2);
    let latest = rt.state.data.latest_snapshot().map(|s| s.id).unwrap_or_else(|| panic!());
    rt.update(|s, _| s.networth.snapshots.select(latest.to_string()));
    frames(&mut rt, 1);
    rt.click("networth/snapshot-delete");
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Delete the snapshot of Nov 1, 2026?"));
    // Cancel first: nothing happens.
    rt.click("networth/delete-snapshot/cancel");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.snapshots.len(), 18);
    rt.click("networth/snapshot-delete");
    frames(&mut rt, 3);
    rt.click("networth/delete-snapshot/confirm");
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.snapshots.len(), 17);
    assert!(rt.state.data.snapshot(latest).is_none());
    assert!(rt.state.is_dirty() || !rt.state.saves());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "as of Oct 1, 2026 · 17 snapshots"));
    assert!(shows_text(&tree, "since Sep 1"));
}

#[test]
fn edit_rename_archive_and_restore_an_account() {
    let mut rt = start(demo::data());
    let brokerage = account(&rt, "Brokerage");
    open_edit(&mut rt, brokerage);
    // Rename: select all and type.
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.edit {
            f.name.set_text("");
        }
    });
    frames(&mut rt, 1);
    type_text(&mut rt, "roth ira");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "You already have an account named"), "names stay unique");
    rt.update(|s, _| {
        if let Some(f) = &mut s.networth.edit {
            f.name.set_text("Taxable Brokerage");
        }
    });
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.edit.is_none());
    assert_eq!(rt.state.data.account(brokerage).map(|a| a.name.as_str()), Some("Taxable Brokerage"));

    // Archive: it has history, so archiving is what's offered.
    open_edit(&mut rt, brokerage);
    assert!(shows_text(&rt.accessibility_json(), "Archive account"));
    rt.click("networth/edit/manage");
    frames(&mut rt, 3);
    assert!(rt.state.data.account(brokerage).is_some_and(|a| a.archived));
    // Back to the table.
    rt.click("networth/account/back");
    frames(&mut rt, 2);
    assert!(rt.state.networth.account.is_none());
    // Still in the compared snapshots, so still in the table (marked archived), the totals
    // adding up. An archived account outside them shows only on request.
    assert!(node(&rt.accessibility_json(), &format!("networth/account-{brokerage}")).is_some(), "kept in the comparison");
    let closed = account(&rt, "Credit Union Savings");
    assert!(node(&rt.accessibility_json(), &format!("networth/account-{closed}")).is_none());
    rt.update(|_, tx| tx.scroll_center_in_instant("networth/page", "networth/show-archived"));
    frames(&mut rt, 2);
    rt.click("networth/show-archived");
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), &format!("networth/account-{closed}")).is_some(), "shown on request");
    open_edit(&mut rt, brokerage);
    assert!(shows_text(&rt.accessibility_json(), "Restore account"));
    rt.click("networth/edit/manage");
    frames(&mut rt, 3);
    assert!(rt.state.data.account(brokerage).is_some_and(|a| !a.archived));
}

#[test]
fn delete_an_account_without_history() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    app.networth.tab = Tab::Accounts;
    let id = app.edit(|d| d.add_account("Old Wallet", crate::model::AccountCategory::Cash));
    let mut rt = runtime(app);
    rt.frame(0.0);
    open_edit(&mut rt, id);
    assert!(shows_text(&rt.accessibility_json(), "Delete account"));
    rt.click("networth/edit/manage");
    frames(&mut rt, 3);
    assert!(shows_text(&rt.accessibility_json(), "Delete “Old Wallet”?"));
    assert!(shows_text(&rt.accessibility_json(), "so nothing else changes"));
    rt.click("networth/delete-account/confirm");
    frames(&mut rt, 3);
    assert!(rt.state.data.account(id).is_none(), "deleted outright");
    // Its page went with it: the table is back.
    assert!(node(&rt.accessibility_json(), "networth/accounts").is_some());
}

#[test]
fn thin_states() {
    // Accounts but no snapshot: a prompt, no tabs.
    let mut rt = start(super::scenes::accounts_only());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Record your first balances"));
    assert!(node(&tree, "networth/tabs").is_none());
    rt.click("networth/first-update");
    frames(&mut rt, 3);
    assert!(rt.state.networth.update.is_some());

    // One snapshot: figures without a change, one balance column, no chart yet, no pickers.
    let mut rt = start(one_snapshot());
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "First snapshot"));
    assert!(shows_text(&tree, "The chart starts with your second snapshot."));
    assert!(node(&tree, "networth/compare/from-trigger").is_none());
    let d = one_snapshot();
    assert!(shows_text(&tree, &format!("Net worth: {}", d.current_totals().net_worth.format(crate::model::MoneyFmt::visible(d.symbol())))));
    rt.click_by_role("tab", "Snapshots");
    frames(&mut rt, 2);
    assert!(node(&rt.accessibility_json(), "networth/snapshots").is_some());
}

#[test]
fn a_balance_typed_again_exactly_as_offered_was_still_typed_by_hand() {
    use crate::model::prices::By;
    let mut rt = start(demo::data());
    let (checking, savings) = (account(&rt, "Everyday Checking"), account(&rt, "High-Yield Savings"));
    open_update(&mut rt);
    // The first amount is focused with its text selected; the very same digits are typed
    // over it, and the next line is tabbed past.
    assert!(focused(&rt, checking));
    let offered = line_text(&rt, checking);
    type_text(&mut rt, &offered);
    assert_eq!(line_text(&rt, checking), offered);
    press(&mut rt, Key::Tab);
    assert!(focused(&rt, savings));
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert!(rt.state.networth.update.is_none(), "saved");
    let snap = rt.state.data.snapshot_on(demo::today()).cloned().unwrap_or_else(|| panic!("today's snapshot"));
    assert_eq!(snap.by(checking), Some(By::Typed), "typed by hand, so a refresh that day leaves it");
    assert_eq!(snap.by(savings), Some(By::Kept), "tabbed past, not typed");
}

#[test]
fn a_snapshot_moved_to_another_date_keeps_how_its_balances_were_recorded() {
    use crate::model::prices::By;
    let mut rt = start(demo::data());
    // January's balances were typed by hand (as every snapshot from before price refreshes).
    let jan = rt.state.data.snapshots.iter().find(|s| s.date.iso() == "2026-01-01").cloned().unwrap_or_else(|| panic!());
    assert!(jan.balances.iter().all(|b| b.by == By::Typed));
    let today = demo::today();
    assert!(rt.state.data.snapshot_on(today).is_none());
    rt.update(move |s, _| {
        s.open_update_balances(Some(jan.id));
        if let Some(f) = &mut s.networth.update {
            f.date = crate::ui::DateDraft::new(today);
        }
        s.submit_update_balances();
    });
    frames(&mut rt, 2);
    let moved = rt.state.data.snapshot_on(today).cloned().unwrap_or_else(|| panic!("moved to today"));
    assert_eq!(moved.balances.len(), jan.balances.len());
    assert!(moved.balances.iter().all(|b| b.by == By::Typed), "still typed by hand, so a refresh today leaves them: {:?}", moved.balances);
}

#[test]
fn a_live_preview_treats_a_smaller_debt_as_a_gain_and_matches_the_saved_snapshot() {
    let mut rt = start(demo::data());
    let card = account(&rt, "Visa Signature");
    let before = rt.state.data.current_totals();
    open_update(&mut rt);
    type_text(&mut rt, "4,478.07");
    rt.update(move |_, tx| tx.focus(format!("networth/update/amount-{card}"), false));
    frames(&mut rt, 2);
    type_text(&mut rt, "1,094.99");
    let tree = rt.accessibility_json();
    let summary = node(&tree, "networth/update/preview").and_then(|n| n["name"].as_str()).unwrap_or_default();
    assert_eq!(summary, "New net worth $463,326.00, +$1,450.00 since Nov 1, 2026");
    assert_eq!(rt.state.data.current_totals(), before);
    press(&mut rt, Key::Enter);
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.current_totals().net_worth, Money::from_units(463_326));
}

#[test]
fn the_preview_only_counts_recorded_amounts_and_never_shows_a_partial_sum_for_a_typo() {
    let mut rt = start(demo::data());
    let checking = account(&rt, "Everyday Checking");
    let prev = rt.state.data.current_totals().net_worth;
    let balance = rt.state.data.latest_balance(checking).unwrap_or_default();
    open_update(&mut rt);
    type_text(&mut rt, "4,12x");
    assert!(!shows_text(&rt.accessibility_json(), "New net worth $"));
    rt.update(move |s, _| {
        if let Some(f) = &mut s.networth.update {
            f.lines[0].amount.set_text("");
        }
    });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), &format!("New net worth {}", (prev - balance).format(crate::model::MoneyFmt::visible("$")))));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 3);
    assert_eq!(rt.state.data.current_totals().net_worth, prev);
}

#[test]
fn folding_assets_and_liabilities_keeps_both_totals_and_both_dates() {
    let mut rt = start(demo::data());
    let checking = format!("networth/account-{}", account(&rt, "Everyday Checking"));
    let mortgage = format!("networth/account-{}", account(&rt, "Mortgage"));
    for (key, assets, debts) in [("assets", false, true), ("liabilities", false, false), ("assets", true, false)] {
        rt.click(&format!("networth/total-{key}"));
        frames(&mut rt, 2);
        assert_eq!(rt.find(&checking).is_some(), assets);
        assert_eq!(rt.find(&mortgage).is_some(), debts);
        for target in ["networth/total-net-worth", "networth/compare/from-trigger", "networth/compare/to-trigger"] {
            assert!(rt.find(target).is_some());
        }
    }
}

#[test]
fn the_inline_date_edits_by_segment_and_opens_its_calendar() {
    let mut rt = start(demo::data());
    open_update(&mut rt);
    rt.click("networth/update/date-day");
    frames(&mut rt, 2);
    press(&mut rt, Key::Up);
    frames(&mut rt, 2);
    assert_eq!(rt.state.networth.update.as_ref().and_then(|f| f.date.date()).map(|d| d.day()), Some(21));
    rt.click("networth/update/date-picker");
    frames(&mut rt, 3);
    assert!(rt.state.networth.update.as_ref().is_some_and(|f| f.date.state.is_picker_open()));
}

/// Opus round 2, 10: a debt whose bills say they pay it is deleted with what that changes
/// said, never "nothing else changes".
#[test]
fn deleting_a_linked_debt_never_says_nothing_else_changes() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    let id = app.edit(|d| d.add_account("Car Loan", crate::model::AccountCategory::Loan));
    app.edit(|d| {
        if let Some(b) = d.bills.first_mut() {
            b.debt = Some(id);
        }
    });
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|s, _| s.networth.delete_account = Some(id));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "without the link to Car Loan"), "{tree}");
    assert!(!shows_text(&tree, "nothing else changes"), "{tree}");
}
