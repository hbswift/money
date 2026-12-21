//! The first month of a new user, end to end: a brand-new file in an empty data folder, two
//! accounts, balances recorded twice a month apart (with the app quit and reopened in between),
//! a category and bills, an assumption changed — then the file reloaded from disk and every
//! screen checked against it. Proves the screens work together and nothing typed is lost.

use rune::{Key, KeyEvent, Mods, Runtime};

use crate::app::{App, Route};
use crate::model::{AccountCategory, AccountId, Data, Date, Money};
use crate::testutil::{TempDir, focused_key, frames, node, press, runtime, saved, settle, shows_text, trash_of, type_text};

fn date(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("valid date"))
}

/// The app as `main` would start it on `today`, over whatever the data folder holds. A
/// brand-new folder shows the first-launch screen: the first book is made there ("Home").
fn launch(dir: &TempDir, today: Date, route: Route) -> Runtime<App> {
    let startup = crate::books::migrate::startup(&dir.0, Some("Home"));
    assert!(startup.notices.is_empty(), "{:?}", startup.notices);
    let mut app = App::start(startup, Some(dir.0.clone()), trash_of(&dir.0), today);
    let first = app.book.is_none();
    app.route = route;
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 1);
    if first {
        assert!(shows_text(&rt.accessibility_json(), "Welcome to Money"));
        rt.click("first/create");
        settle(&mut rt);
        assert_eq!(rt.state.book.as_deref(), Some("Home"), "the first book was made");
        rt.update(move |s, _| s.navigate(route));
        frames(&mut rt, 2);
    }
    rt
}

/// Quits as the app does (`on_quit` flushes) and returns what is on disk.
fn quit(rt: Runtime<App>, dir: &TempDir) -> Data {
    let mut rt = rt;
    rt.state.flush();
    drop(rt);
    saved(&dir.0, "Home")
}

fn shortcut(rt: &mut Runtime<App>, key: char) {
    rt.key(KeyEvent { key: Key::Command(key), mods: Mods::CMD });
    frames(rt, 3);
}

fn account(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("no account {name}"))
}

/// Chooses in the focused select by typing the start of an option (Down opens it).
fn choose(rt: &mut Runtime<App>, prefix: &str) {
    frames(rt, 90); // type-ahead joins keys typed within about a second
    press(rt, Key::Down);
    type_text(rt, prefix);
    press(rt, Key::Enter);
}

fn net_worth_shows(rt: &mut Runtime<App>, text: &str) -> bool {
    shows_text(&rt.accessibility_json(), text)
}

#[test]
fn a_new_users_first_month_survives_quitting_and_shows_on_every_screen() {
    let dir = TempDir::new("first-run");
    assert!(dir.files().is_empty(), "a brand-new data folder");

    // ---- October 1: two accounts with their balances. ----
    let oct = date(2026, 10, 1);
    let mut rt = launch(&dir, oct, Route::NetWorth);
    assert!(net_worth_shows(&mut rt, "No accounts yet"));
    rt.click("networth/empty-add");
    frames(&mut rt, 2);
    type_text(&mut rt, "Checking");
    press(&mut rt, Key::Tab); // category: Cash is the default
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "2,500");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none(), "Checking added");

    rt.click("networth/add-account");
    frames(&mut rt, 2);
    type_text(&mut rt, "Visa");
    press(&mut rt, Key::Tab);
    // "cr" alone is Crypto now, which the list has first; "cre" is the card.
    choose(&mut rt, "cre");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "$450.25");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.add.is_none(), "Visa added");
    let visa = account(&rt.state.data, "Visa");
    assert_eq!(rt.state.data.account(visa).map(|a| a.category), Some(AccountCategory::CreditCard));
    // One snapshot on Oct 1 with both; net worth 2,500 − 450.25.
    assert_eq!(rt.state.data.snapshots.len(), 1);
    assert_eq!(rt.state.data.current_totals().net_worth, Money::from_cents(204_975));
    assert!(net_worth_shows(&mut rt, "$2,050"), "the net worth card (whole units)");

    let on_disk = quit(rt, &dir);
    assert_eq!(on_disk.accounts.len(), 2);
    // The books, and the history on this Mac beside them.
    assert_eq!(dir.files(), vec!["Backups".to_owned(), "Books".to_owned()], "two folders");
    let books: Vec<String> = std::fs::read_dir(dir.0.join("Books")).map(|r| r.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    assert_eq!(books, ["Home.json"], "one file, no temp or corrupt copies");

    // ---- November 1, reopened: new balances from the menu shortcut, then bills. ----
    let nov = date(2026, 11, 1);
    let mut rt = launch(&dir, nov, Route::Expenses);
    assert_eq!(rt.state.data, on_disk, "reopened exactly as saved");
    shortcut(&mut rt, 'u'); // File › Update Balances…, from Expenses
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.networth.update.is_some());
    // The first amount (Checking) has focus with its text selected; Tab selects the next.
    type_text(&mut rt, "3,100");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "380");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.networth.update.is_none(), "saved");
    assert_eq!(rt.state.data.snapshots.len(), 2);
    assert_eq!(rt.state.data.current_totals().net_worth, Money::from_cents(272_000));

    // A category of their own.
    shortcut(&mut rt, '3');
    assert_eq!(rt.state.route, Route::Expenses);
    assert!(net_worth_shows(&mut rt, "No bills yet"));
    rt.click("expenses/manage-categories");
    frames(&mut rt, 2);
    rt.click("expenses/categories/add");
    frames(&mut rt, 2);
    type_text(&mut rt, "Pet care");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.data.categories.iter().any(|c| c.name == "Pet care" && !c.utility));
    rt.click("expenses/categories/done");
    frames(&mut rt, 2);
    assert!(rt.state.expenses.categories.is_none());

    // Two bills in a row from the keyboard (⌘N opens the dialog on the category).
    shortcut(&mut rt, 'n');
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/bill/category-trigger"));
    choose(&mut rt, "pet");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "42.50");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "Vet");
    // "Add another" saves and keeps the dialog open for the next bill.
    rt.click("expenses/bill/secondary");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.bills.len(), 1);
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/bill/category-trigger"));
    choose(&mut rt, "el");
    press(&mut rt, Key::Tab);
    type_text(&mut rt, "96.41");
    // Enter is "Add bill": it saves and closes.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    assert!(rt.state.expenses.form.is_none());
    assert_eq!(rt.state.data.bills.len(), 2);

    // Projections: Checking grows at 3% in the scenario being edited.
    shortcut(&mut rt, '5');
    assert_eq!(rt.state.route, Route::Projections);
    let checking = account(&rt.state.data, "Checking");
    let field = format!("projections/rate-{checking}");
    let k = field.clone();
    rt.update(move |_, tx| tx.scroll_center_in_instant("projections/page", k));
    frames(&mut rt, 3);
    rt.click(&field);
    frames(&mut rt, 2);
    press(&mut rt, Key::End);
    for _ in 0..8 {
        press(&mut rt, Key::Backspace);
    }
    type_text(&mut rt, "3");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 2);
    let edited = rt.state.edited_scenario().map(|s| s.id).unwrap_or_else(|| panic!("a scenario"));
    assert_eq!(rt.state.current_assumption(checking).map(|a| a.annual_rate_bp), Some(300));

    // ---- Quit, and read the file back. ----
    let d = quit(rt, &dir);
    assert_eq!(d.accounts.len(), 2);
    let (checking, visa) = (account(&d, "Checking"), account(&d, "Visa"));
    let snaps: Vec<(Date, Option<Money>, Option<Money>)> =
        d.snapshots.iter().map(|s| (s.date, s.balance(checking), s.balance(visa))).collect();
    assert_eq!(snaps, vec![
        (oct, Some(Money::from_cents(250_000)), Some(Money::from_cents(45_025))),
        (nov, Some(Money::from_cents(310_000)), Some(Money::from_cents(38_000))),
    ]);
    assert_eq!(d.categories.len(), 14, "the 13 defaults and Pet care");
    let pet = d.categories.iter().find(|c| c.name == "Pet care").map(|c| c.id);
    let elec = d.categories.iter().find(|c| c.name == "Electricity").map(|c| c.id);
    let bills: Vec<_> = d.bills.iter().map(|b| (b.date, Some(b.category), b.amount, b.payee.as_str())).collect();
    assert_eq!(bills, vec![
        (nov, pet, Money::from_cents(4_250), "Vet"),
        (nov, elec, Money::from_cents(9_641), ""),
    ]);
    let rate = d.scenario(edited).and_then(|s| s.assumptions.iter().find(|a| a.account == checking)).map(|a| a.annual_rate_bp);
    assert_eq!(rate, Some(300));
    assert_eq!(d.scenarios.len(), 3);

    // ---- Every screen, from the reloaded file. ----
    let mut rt = launch(&dir, nov, Route::NetWorth);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "$2,720"), "net worth");
    assert!(shows_text(&tree, "as of Nov 1, 2026 · 2 snapshots"));
    rt.click("networth/tabs/segment1");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("networth/account-{checking}")).is_some());
    assert!(shows_text(&tree, "$3,100.00") && shows_text(&tree, "$380.00"));

    shortcut(&mut rt, '3');
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "2 bills in 2026"));
    assert!(shows_text(&tree, "$138.91"), "exact spending available to assistive technology");
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("expenses/total/amount")
        && e.text.as_deref() == Some("$139")), "spent this year, whole units: 42.50 + 96.41");
    assert!(shows_text(&tree, "$96"), "utilities: the electricity bill");

    shortcut(&mut rt, '5');
    let tree = rt.accessibility_json();
    // The projection starts where Net worth stands.
    assert!(shows_text(&tree, "Now: net worth $2,720"));
    assert!(node(&tree, "projections/chart").is_some());

    {
        shortcut(&mut rt, '1');
        assert_eq!(rt.state.route, Route::Overview);
        assert!(shows_text(&rt.accessibility_json(), "$2,720"), "Overview's net worth");
    }
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}
