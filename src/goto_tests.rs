//! Go to: what it lists and how it ranks, by keyboard and by mouse, every place landing where
//! it says, and when it doesn't open.

use rune::{Key, KeyEvent, Mods, PhysicalInput, Runtime};

use super::{PLACES, matches};
use crate::app::{App, Route};
use crate::model::household::{household, with_goals};
use crate::model::{Data, demo, demo_more};
use crate::testutil::{DT, focused_key, frames, has_state, node, press, runtime, shows_text, type_text};

fn start(app: App) -> Runtime<App> {
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 10);
    rt
}

fn command_k(rt: &mut Runtime<App>) {
    rt.key(KeyEvent { key: Key::Command('k'), mods: Mods::CMD });
    frames(rt, 5);
}

fn opened(app: App) -> Runtime<App> {
    let mut rt = start(app);
    command_k(&mut rt);
    assert!(rt.state.goto.open);
    rt
}

fn names(query: &str) -> Vec<String> {
    matches(query).into_iter().map(|i| PLACES[i].page.map_or(PLACES[i].name.to_owned(), |p| format!("{} ({p})", PLACES[i].name))).collect()
}

/// The row the palette highlights, as the accessibility tree has it.
fn highlighted(rt: &Runtime<App>) -> Option<String> {
    let tree = rt.accessibility_json();
    crate::testutil::find(&tree, &|n| (n["role"] == "option" || n["role"] == "list-box-option") && has_state(n, "selected")).and_then(|n| n["key"].as_str().map(str::to_owned))
}

#[test]
fn it_lists_every_screen_and_every_tab_in_sidebar_order() {
    let screens: Vec<&str> = PLACES.iter().filter(|p| p.page.is_none()).map(|p| p.name).collect();
    assert_eq!(screens, ["Overview", "Net worth", "Expenses", "Cash flow", "Projections", "Pay", "Retirement", "Settings"]);
    let of = |page: &str| PLACES.iter().filter(|p| p.page == Some(page)).map(|p| p.name).collect::<Vec<_>>();
    assert_eq!(of("Net worth"), ["Overview", "Accounts", "Snapshots", "Saved vs grew", "Holdings"]);
    assert_eq!(of("Expenses"), ["Spending", "Bills", "Month by category", "Payees", "Budgets", "Recurring bills"]);
    assert_eq!(of("Cash flow"), ["By month", "Income", "Schedules", "Next 12 months"]);
    assert_eq!(of("Projections"), ["Scenarios", "Regular investment", "Goals"]);
    assert_eq!(of("Settings"), ["Backups"]);
    let mut ids: Vec<&str> = PLACES.iter().map(|p| p.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), PLACES.len());
    // The names are the ones on the screens' own tabs.
    let mut rt = start(App::scene(household(), Route::NetWorth));
    for (route, page) in [(Route::NetWorth, "Net worth"), (Route::Expenses, "Expenses"), (Route::CashFlow, "Cash flow"), (Route::Projections, "Projections")] {
        rt.update(move |s, _| s.navigate(route));
        frames(&mut rt, 3);
        let tree = rt.accessibility_json();
        for name in of(page) {
            assert!(crate::testutil::find(&tree, &|n| n["role"] == "tab" && n["name"] == name).is_some(), "{page} has a tab named {name}");
        }
    }
}

#[test]
fn typing_ranks_names_before_pages_and_screens_before_tabs() {
    assert_eq!(names("").len(), PLACES.len());
    assert_eq!(names("   ").len(), PLACES.len());
    assert_eq!(names("pay"), ["Pay", "Payees (Expenses)"]);
    assert_eq!(names("PAY"), names("pay"));
    assert_eq!(names("bills"), ["Bills (Expenses)", "Recurring bills (Expenses)"]);
    assert_eq!(names("month"), ["Month by category (Expenses)", "By month (Cash flow)", "Next 12 months (Cash flow)"]);
    assert_eq!(names("s")[0], "Settings", "a screen before the tabs that begin the same way");
    assert_eq!(names("over"), ["Overview", "Overview (Net worth)"]);
    // By the page too, after the page itself; in any order; without the space.
    assert_eq!(names("net")[0], "Net worth");
    assert_eq!(names("networth")[0], "Net worth");
    assert_eq!(names("net worth hold"), ["Holdings (Net worth)"]);
    assert_eq!(names("cash inc"), ["Income (Cash flow)"]);
    assert_eq!(names("12"), ["Next 12 months (Cash flow)"]);
    assert_eq!(names("shots"), ["Snapshots (Net worth)"]);
    for none in ["costco", "brokerage", "add bill", "lock", "!!"] {
        assert!(names(none).is_empty(), "{none}");
    }
}

#[test]
fn by_keyboard() {
    let mut rt = opened(App::scene(demo::data(), Route::Overview));
    let tree = rt.accessibility_json();
    let field = node(&tree, "goto/field").unwrap_or_else(|| panic!("{tree}"));
    assert!(crate::testutil::find(field, &|n| n["name"] == "Go to a page or tab").is_some(), "{field}");
    assert!(crate::testutil::find(&tree, &|n| n["role"] == "dialog" && n["name"] == "Go to").is_some(), "{tree}");
    assert_eq!(node(&tree, "goto/list").map(|n| n["role"].clone()), Some("list-box".into()));
    assert_eq!(node(&tree, "goto/place-expenses-payees").map(|n| n["name"].clone()), Some("Payees, Expenses".into()));
    assert_eq!(highlighted(&rt).as_deref(), Some("goto/place-overview"));
    // The arrows move the highlight, round the ends, and keep it in view.
    press(&mut rt, Key::Up);
    frames(&mut rt, 3);
    assert_eq!(highlighted(&rt).as_deref(), Some("goto/place-backups"));
    let seen = |rt: &Runtime<App>, key: &str| {
        let at = |k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).map(|e| e.rect).unwrap_or_else(|| panic!("{k}"));
        let (row, list) = (at(key), at("goto/list"));
        row[1] >= list[1] - 0.5 && row[1] + row[3] <= list[1] + list[3] + 0.5
    };
    assert!(seen(&rt, "goto/place-backups"), "the last row scrolled into view");
    press(&mut rt, Key::Down);
    frames(&mut rt, 3);
    assert!(seen(&rt, "goto/place-overview"));
    // Typing starts at the best match again; Return goes there.
    press(&mut rt, Key::Down);
    type_text(&mut rt, "pay");
    assert_eq!(highlighted(&rt).as_deref(), Some("goto/place-pay"));
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert!(!rt.state.goto.open);
    assert_eq!(rt.state.route, Route::Expenses);
    assert!(rt.state.expenses.payees_tab);
    assert_eq!(rt.state.unlanded, 0);
    frames(&mut rt, 5);
    let tabs = rt.find("expenses/lower-tabs").unwrap_or_else(|| panic!("tabs"));
    assert!(tabs.1 > 0.0 && tabs.1 < crate::shell::WINDOW_SIZE.1, "the tab it went to is in view: {tabs:?}");
    // Nothing found: said, and Return does nothing.
    command_k(&mut rt);
    assert!(rt.state.goto.open && rt.state.goto.query.text.is_empty(), "it opens empty again");
    type_text(&mut rt, "costco");
    assert!(shows_text(&rt.accessibility_json(), "Nothing matches \u{201c}costco\u{201d}"));
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Down);
    assert!(rt.state.goto.open && rt.state.expenses.form.is_none());
    // Escape closes it, leaving the page as it was; so does ⌘K again.
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert!(!rt.state.goto.open && rt.state.expenses.payees_tab);
    // A field asks for its text again after it closes: that never opens it.
    rt.update(|s, _| s.goto.query = rune::TextEdit::new("late"));
    frames(&mut rt, 3);
    assert!(!rt.state.goto.open);
    command_k(&mut rt);
    command_k(&mut rt);
    assert!(!rt.state.goto.open);
}

#[test]
fn by_mouse() {
    let mut rt = opened(App::scene(demo::data(), Route::Overview));
    // A press in the panel keeps the field's focus; a row is pressed over some frames.
    let (x, y) = rt.find("goto/place-networth-accounts").unwrap_or_else(|| panic!("row"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    frames(&mut rt, 5);
    assert!(focused_key(&rt).is_some() && rt.state.goto.open);
    rt.pointer_up(x, y);
    rt.frame(DT);
    assert!(!rt.state.goto.open);
    assert_eq!((rt.state.route, rt.state.networth.tab), (Route::NetWorth, crate::networth::Tab::Accounts));
    assert_eq!(rt.state.unlanded, 0);
    // A press outside closes it and goes nowhere.
    frames(&mut rt, 30);
    command_k(&mut rt);
    rt.pointer_down(20.0, 740.0);
    rt.pointer_up(20.0, 740.0);
    frames(&mut rt, 30);
    assert!(!rt.state.goto.open);
    assert_eq!(rt.state.networth.tab, crate::networth::Tab::Accounts);
}

/// Which place the app is showing, as an id of the table (the more particular of two).
fn showing(s: &App) -> &'static str {
    use crate::{cashflow::View as C, expenses::View as E, networth::Tab, projections::View as P};
    match s.route {
        Route::Overview => "overview",
        Route::NetWorth => match s.networth.tab {
            Tab::Overview => "networth-overview",
            Tab::Accounts => "networth-accounts",
            Tab::Snapshots => "networth-snapshots",
            Tab::Saved => "networth-saved",
            Tab::Holdings => "networth-holdings",
        },
        Route::Expenses => match s.expenses.view {
            E::Spending if s.expenses.payees_tab => "expenses-payees",
            E::Spending if s.expenses.grid_tab => "expenses-months",
            E::Spending => "expenses-bills",
            E::Budgets => "expenses-budgets",
            E::Recurring => "expenses-recurring",
        },
        Route::CashFlow => match s.cashflow.view {
            C::Months => "cashflow-months",
            C::Income => "cashflow-income",
            C::Schedules => "cashflow-schedules",
            C::Next12Months => "cashflow-ahead",
        },
        Route::Projections => match s.projections.view {
            P::Scenarios => "projections-scenarios",
            P::Invest => "projections-invest",
            P::Goals => "projections-goals",
        },
        Route::Pay => "pay",
        Route::Retirement => "retirement",
        Route::Settings if s.backups.page => "backups",
        Route::Settings => "settings",
        Route::Widgets => "widgets",
    }
}

#[test]
fn every_place_lands_on_its_page_and_tab_at_its_start() {
    let app = || {
        let mut s = App::scene(with_goals(demo_more::held()), Route::NetWorth);
        // Deep in another page, with a drill over Spending: all of it is left.
        s.start_drill(None, s.data.window(crate::model::periods::Choice::Last12, s.today).full);
        s.route = Route::NetWorth;
        s.networth.account = s.data.accounts.first().map(|a| a.id);
        s.projections.goals.open = s.data.goals.first().map(|g| g.id);
        s
    };
    for (i, place) in PLACES.iter().enumerate() {
        let mut rt = opened(app());
        rt.update(move |s, _| s.goto.at = i);
        frames(&mut rt, 2);
        rt.key(KeyEvent::from(Key::Enter));
        rt.physical_input(PhysicalInput::Modifiers(Mods::NONE));
        rt.frame(DT);
        let want = match place.id {
            "networth" => "networth-overview",
            // Spending keeps the tab under its charts, as from the sidebar.
            "expenses" | "expenses-spending" => "expenses-bills",
            "cashflow" => "cashflow-months",
            "projections" => "projections-scenarios",
            id => id,
        };
        assert_eq!(showing(&rt.state), want, "{}", place.id);
        let s = &rt.state;
        assert!(s.networth.account.is_none() && s.expenses.drill.is_none() && s.projections.goals.open.is_none(), "{}: a page or drill left open", place.id);
        assert_eq!(s.unlanded, 0, "{}", place.id);
    }
}

#[test]
fn before_a_first_snapshot_net_worths_tabs_go_to_net_worth() {
    let mut rt = opened(App::scene(Data::new_file(), Route::Overview));
    type_text(&mut rt, "holdings");
    press(&mut rt, Key::Enter);
    assert_eq!((rt.state.route, rt.state.networth.tab), (Route::NetWorth, crate::networth::Tab::Overview));
}

#[test]
fn it_waits_as_the_other_commands_do_and_holds_them_back() {
    let closed = |rt: &mut Runtime<App>, what: &str| {
        command_k(rt);
        assert!(!rt.state.goto.open, "{what}");
    };
    // A dialog, the first-launch screen, a book job under way, a locked book.
    let mut rt = start(App::scene(demo::data(), Route::Expenses));
    rt.click("expenses/add-bill");
    frames(&mut rt, 5);
    closed(&mut rt, "a dialog is open");
    let mut rt = start(App::scene(demo::data(), Route::Overview));
    rt.update(|s, _| s.books.busy = Some(crate::books::Busy::Opening("Nora".into())));
    closed(&mut rt, "a book is opening");
    rt.update(|s, _| {
        s.books.busy = None;
        s.book = None;
    });
    closed(&mut rt, "no book");
    let mut rt = start(crate::books::scenes::family(Route::Overview));
    rt.update(|s, _| s.show_locked("Home".into(), Default::default(), Default::default(), false));
    closed(&mut rt, "locked");
    // Open, it holds the others back; and a lock takes it away.
    let mut rt = opened(App::scene(demo::data(), Route::Overview));
    rt.key(KeyEvent { key: Key::Command('3'), mods: Mods::CMD });
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::Overview);
    rt.update(|s, _| s.show_locked("Home".into(), Default::default(), Default::default(), false));
    assert!(!rt.state.goto.open);
}

#[test]
fn it_works_in_a_newer_moneys_book() {
    let mut d = demo::data();
    d.level = crate::model::LEVEL + 1;
    let mut rt = opened(App::scene(d, Route::Overview));
    assert!(rt.state.read_only());
    type_text(&mut rt, "accounts");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.networth.tab, crate::networth::Tab::Accounts);
}
