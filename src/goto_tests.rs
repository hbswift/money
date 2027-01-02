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
    assert_eq!(of("Net worth"), ["Overview", "Accounts", "Snapshots", "Milestones", "Saved vs grew", "Holdings"]);
    assert_eq!(of("Expenses"), ["Spending", "Bills", "Month by category", "Payees", "Receipts", "Budgets", "Recurring bills", "Subscriptions", "What changed?", "Trends", "Import transactions"]);
    assert_eq!(of("Cash flow"), ["By month", "Income", "Schedules", "Calendar", "Next 12 months"]);
    assert_eq!(of("Projections"), ["Scenarios", "Life events", "Regular investment", "Goals", "Saved forecasts"]);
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
            // (A page of its own, a page of Recurring bills, and a view of Snapshots.)
            if ["Import transactions", "Subscriptions", "Milestones"].contains(&name) {
                continue;
            }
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
    assert_eq!(names("month"), ["Monthly review (Overview)", "Month by category (Expenses)", "By month (Cash flow)", "Next 12 months (Cash flow)"]);
    assert_eq!(names("s")[0], "Settings", "a screen before the tabs that begin the same way");
    assert_eq!(names("over"), ["Overview", "Overview (Net worth)", "Monthly review (Overview)"]);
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
    assert!(rt.state.expenses.lower == crate::expenses::Lower::Payees);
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
    assert!(!rt.state.goto.open && rt.state.expenses.lower == crate::expenses::Lower::Payees);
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
        Route::Overview if s.review_shown().is_some() => "overview-review",
        Route::Overview => "overview",
        Route::NetWorth => match s.networth.tab {
            Tab::Overview => "networth-overview",
            Tab::Accounts => "networth-accounts",
            Tab::Snapshots if s.networth.history_view == crate::networth::HistoryView::Milestones => "networth-milestones",
            Tab::Snapshots => "networth-snapshots",
            Tab::Saved => "networth-saved",
            Tab::Holdings => "networth-holdings",
        },
        Route::Expenses if s.import.open || s.import.picker.is_some() => "expenses-import",
        Route::Expenses => match s.expenses.view {
            E::Spending => match s.expenses.lower {
                crate::expenses::Lower::Bills => "expenses-bills",
                crate::expenses::Lower::Grid => "expenses-months",
                crate::expenses::Lower::Payees => "expenses-payees",
                crate::expenses::Lower::Receipts => "expenses-receipts",
            },
            E::Budgets => "expenses-budgets",
            E::Recurring if s.expenses.subscriptions.page == crate::expenses::RecurringPage::Subscriptions => "expenses-subscriptions",
            E::Recurring => "expenses-recurring",
            E::WhatChanged => "expenses-what-changed",
            E::Trends => "expenses-trends",
        },
        Route::CashFlow => match s.cashflow.view {
            C::Months => "cashflow-months",
            C::Income => "cashflow-income",
            C::Schedules => "cashflow-schedules",
            C::Calendar => "cashflow-calendar",
            C::Next12Months => "cashflow-ahead",
        },
        Route::Projections => match s.projections.view {
            P::Scenarios => "projections-scenarios",
            P::Life => "projections-life",
            P::Invest => "projections-invest",
            P::Goals => "projections-goals",
            P::Saved => "projections-saved",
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
fn before_a_first_snapshot_milestones_goes_down_to_the_list() {
    let mut d = crate::model::household::with_milestones(household());
    d.snapshots.clear();
    let mut rt = opened(App::scene(d, Route::Expenses));
    type_text(&mut rt, "milestones");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 10);
    assert_eq!(rt.state.route, Route::NetWorth);
    let at = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("networth/milestones/add")).unwrap().rect;
    assert!(at[1] + at[3] <= crate::shell::WINDOW_SIZE.1, "{at:?}");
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

/// The scene `name`, set up.
fn scene(name: &str) -> App {
    let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name}"));
    let mut app = App::scene(Data::new_file(), Route::Overview);
    setup(&mut app);
    app
}

/// Where Settings hides Backups (a data folder this copy can only read), so does the palette,
/// and nothing else opens the page.
#[test]
fn a_folder_that_can_only_be_read_has_no_backups() {
    let mut app = App::scene(demo::data(), Route::Overview);
    app.books.no_folder = true;
    let mut rt = opened(app);
    assert_eq!(rt.state.places("").len(), PLACES.len() - 2);
    press(&mut rt, Key::Up);
    frames(&mut rt, 3);
    assert_eq!(highlighted(&rt).as_deref(), Some("goto/place-settings"), "the last row");
    type_text(&mut rt, "backups");
    assert!(shows_text(&rt.accessibility_json(), "Nothing matches \u{201c}backups\u{201d}"));
    press(&mut rt, Key::Enter);
    assert!(rt.state.goto.open && !rt.state.backups.page);
    press(&mut rt, Key::Escape);
    rt.update(|s, tx| s.open_backups(false, tx));
    frames(&mut rt, 3);
    assert_eq!((rt.state.route, rt.state.backups.page), (Route::Settings, false));
    // Any other folder has it.
    assert_eq!(App::scene(demo::data(), Route::Overview).places("backups"), matches("backups"));
}

type OnPage = (&'static str, fn() -> App, &'static [(&'static str, fn(&App) -> bool)]);

/// The menus, lists and notes a page can have open, each by the button that opens it.
const MENUS: &[OnPage] = &[
    ("Spending", || scene("expenses-period-rolling"), &[
        ("expenses/period-button", |s| s.expenses.period_menu),
        ("expenses/compared", |s| s.expenses.period_info),
        ("expenses/comparison-trigger", |s| s.expenses.comparison_menu.is_open()),
        ("expenses/bills/filter-trigger", |s| s.expenses.filter_menu.is_open()),
        ("books/switcher-trigger", |s| s.books.switcher_open),
    ]),
    ("Tags", || scene("expenses-tags"), &[("expenses/tags-menu-trigger", |s| s.expenses.tags_menu)]),
    ("Budgets", || scene("expenses-budget-month"), &[
        ("expenses/budget-year-button", |s| s.expenses.budget_year_menu),
        ("expenses/budget-month-trigger", |s| s.expenses.budget_month_menu.is_open()),
    ]),
    ("Recurring bills", || scene("expenses-recurring"), &[("expenses/reminder-filter-trigger", |s| s.expenses.reminder_filter_menu.is_open())]),
    ("Subscriptions", || scene("expenses-subscriptions"), &[("expenses/subscriptions/list-trigger", |s| s.expenses.subscriptions.listed_menu.is_open())]),
    ("Income", || scene("cashflow-income"), &[
        ("cashflow/period-button", |s| s.cashflow.period_menu),
        ("cashflow/source-trigger", |s| s.cashflow.source_menu.is_open()),
    ]),
    ("Schedules", || scene("cashflow-schedules"), &[
        ("cashflow/upcoming/month-trigger", |s| s.cashflow.schedules_month_menu.is_open()),
        ("cashflow/upcoming/source-trigger", |s| s.cashflow.schedules_source_menu.is_open()),
    ]),
    ("Next 12 months", || scene("cashflow-ahead"), &[("cashflow/ahead/spending-info", |s| s.cashflow.ahead_info_open)]),
    ("Net worth", || scene("networth-overview"), &[("networth/overview/info-classes", |s| s.networth.overview_tip.is_some())]),
    ("Accounts", || scene("networth-places"), &[
        ("networth/compare/from-trigger", |s| s.networth.compare.from_menu.is_open()),
        ("networth/compare/to-trigger", |s| s.networth.compare.to_menu.is_open()),
    ]),
    ("Balance dates", || scene("networth-balance-dates"), &[("networth/freshness/snap-trigger", |s| s.networth.freshness_snap_menu.is_open())]),
    ("Holdings", || scene("networth-holdings"), &[("networth/portfolio/by-trigger", |s| s.networth.portfolio.by_menu.is_open())]),
    ("An account", || scene("networth-account"), &[
        ("networth/holdings/order-trigger", |s| s.networth.order_menu.is_open()),
        ("networth/holdings/view-trigger", |s| s.networth.cost_menu.is_open()),
    ]),
    ("Projections", || scene("projections"), &[
        ("projections/scenarios-trigger", |s| s.projections.scenario_menu.is_open()),
        ("projections/scenario-menu-trigger", |s| s.projections.menu_open),
    ]),
    ("Regular investment", || scene("projections-invest"), &[("projections/invest/cadence-trigger", |s| s.projections.invest.cadence_menu.is_open())]),
    ("Pay", || {
        // Names too long for tabs are chosen from a list.
        let mut s = scene("pay");
        s.data.pay.people[0].name = "Alexandria Featherstonehaugh-Montgomery".into();
        s
    }, &[("pay/people-trigger", |s| s.pay.people_menu.is_open())]),
    ("Retirement", || scene("retirement"), &[("retirement/in/scenario-trigger", |s| s.retirement.scenario_menu.is_open())]),
    ("Settings", || scene("settings"), &[
        ("settings/currency-pick-trigger", |s| s.settings.currency_menu.is_open()),
        ("settings/lock-after-trigger", |s| s.settings.lock_menu.is_open()),
        ("settings/prices-info", |s| s.settings.info.is_some()),
    ]),
    ("Backups", || scene("settings-backups-history"), &[
        ("backups/book-trigger", |s| s.backups.book_menu),
        ("backups/always-info", |s| s.backups.info),
    ]),
];

#[test]
fn opening_it_shuts_the_pages_menus_lists_and_notes() {
    std::thread::scope(|scope| {
        for (page, app, menus) in MENUS {
            scope.spawn(move || {
                // Tall, so every button is on screen.
                let mut rt = crate::rune_app().init(app).headless_runtime((1180.0, 2400.0), rune::Env::new(false, 1.0));
                rt.set_strict_keys(true);
                rt.frame(0.0);
                frames(&mut rt, 3);
                for (button, is_open) in *menus {
                    rt.click(button);
                    frames(&mut rt, 15);
                    assert!(is_open(&rt.state), "{page}: {button} opens it");
                    command_k(&mut rt);
                    assert!(rt.state.goto.open && !is_open(&rt.state), "{page}: {button}'s is shut behind the palette");
                    type_text(&mut rt, "pay");
                    assert_eq!(rt.state.goto.query.text, "pay", "{page}: {button}: the palette has the focus");
                    press(&mut rt, Key::Escape);
                    frames(&mut rt, 20);
                    assert!(!rt.state.goto.open && !is_open(&rt.state), "{page}: {button}'s stays shut");
                }
            });
        }
    });
}

/// Only the menus: what is typed on the page and chosen in it stays.
#[test]
fn opening_it_keeps_what_was_typed_and_chosen() {
    let mut app = scene("expenses-period-rolling");
    app.expenses.search = rune::TextEdit::new("Costco");
    app.expenses.period_menu = true;
    let period = app.expenses.period;
    app.open_go_to();
    assert_eq!((app.expenses.search.text.as_str(), app.expenses.period), ("Costco", period));
    let mut app = scene("cashflow-ahead-trial");
    app.cashflow.ahead_info_open = true;
    let typed = app.cashflow.ahead_custom;
    app.open_go_to();
    assert!(typed.is_some() && app.cashflow.ahead_custom == typed && !app.cashflow.ahead_info_open);
}

/// Already on Spending and scrolled down to its lists: going there shows its top again, on
/// the tab it was on.
#[test]
fn spending_goes_back_to_its_top() {
    for id in ["expenses", "expenses-spending"] {
        let mut app = App::scene(household(), Route::Expenses);
        app.set_lower_tab(2);
        let mut rt = start(app);
        let y = |rt: &Runtime<App>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("expenses/charts")).map(|e| e.rect[1]).unwrap_or_else(|| panic!("charts"));
        let top = y(&rt);
        rt.update(|_, tx| tx.scroll_center_in_instant("expenses/page", "expenses/payees/total"));
        frames(&mut rt, 3);
        assert!(y(&rt) < top - 100.0, "scrolled down");
        command_k(&mut rt);
        rt.click(&format!("goto/place-{id}"));
        frames(&mut rt, 5);
        assert!((y(&rt) - top).abs() < 0.5, "{id}: {} is not the top, {top}", y(&rt));
        assert!(rt.state.expenses.lower == crate::expenses::Lower::Payees, "{id}: still on Payees");
    }
}

/// A long search nothing matches wraps inside the panel, words or not, and is cut after three
/// lines: the panel never grows with what is typed.
#[test]
fn a_long_search_with_no_match_stays_in_the_panel() {
    for query in ["where did I put the mortgage statement for the old flat ".repeat(6), "costco".repeat(60)] {
        for size in [(1180.0, 760.0), (860.0, 560.0)] {
            let mut app = App::scene(demo::data(), Route::Overview);
            app.open_go_to();
            app.goto.query = rune::TextEdit::new(query.clone());
            let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
            rt.frame(0.0);
            frames(&mut rt, 3);
            let all = rt.elements();
            let panel = all.iter().find(|e| e.key.as_deref() == Some("goto/none")).unwrap_or_else(|| panic!("no message")).rect;
            let said = all.iter().find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("Nothing matches"))).unwrap_or_else(|| panic!("no words"));
            let drawn = said.text_size.unwrap_or_default();
            assert!(panel[2] <= 540.5, "{panel:?}");
            assert!(said.rect[0] >= panel[0] + 19.0 && said.rect[0] + drawn[0].max(said.rect[2]) <= panel[0] + panel[2] - 19.0, "{:?} in {panel:?}", said.rect);
            assert!(panel[3] <= 110.0 && said.rect[1] + drawn[1] <= panel[1] + panel[3], "{panel:?}");
        }
    }
}
