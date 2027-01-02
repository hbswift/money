//! Headless tests: the dashboard's figures against the models, navigation by pointer and
//! keyboard, and every state.

use rune::{Key, Runtime};
use rune::rune_json::Value;

use super::scenes;
use crate::app::{App, Route};
use crate::model::expenses::{Period, Scope};
use crate::model::overview::{OUTLOOK_YEARS, age_words};
use crate::model::{Data, Date, Money, demo};
use crate::testutil::{frames, node, press, runtime, shows_text};

fn open(data: Data) -> Runtime<App> {
    let mut rt = runtime(App::scene(data, Route::Overview));
    rt.frame(0.0);
    frames(&mut rt, 1);
    rt
}

/// The accessible name of the node keyed `key` (a block's whole reading).
fn name(tree: &Value, key: &str) -> String {
    node(tree, key)
        .and_then(|n| n.get("name"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("no node {key} with a name in {tree:#}"))
        .to_owned()
}

fn has(tree: &Value, key: &str) -> bool {
    node(tree, key).is_some()
}

fn focused(rt: &Runtime<App>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key)
}

fn day(d: Date) -> String {
    format!("{} {}", d.month_short(), d.day())
}

#[test]
fn the_demo_dashboard_shows_the_models_figures() {
    let d = demo::data();
    let today = demo::today();
    let sym = d.symbol().to_owned();
    let rt = open(d.clone());
    let tree = rt.accessibility_json();

    // Net worth: the latest snapshot, its change since the one before, assets and liabilities.
    let now = d.net_worth_now(today).unwrap_or_else(|| panic!("demo has snapshots"));
    let (prev_date, _) = now.previous.unwrap_or_else(|| panic!("demo has two snapshots"));
    let change = now.change().unwrap_or_else(|| panic!("change")).net_worth;
    let nw = name(&tree, "overview/net-worth");
    for expected in [
        format!("Net worth {}", now.totals.net_worth.format_whole(crate::model::MoneyFmt::visible(&sym))),
        format!("{} {}", if change.is_negative() { "down" } else { "up" }, change.abs().format(crate::model::MoneyFmt::visible(&sym))),
        crate::ui::percent(now.ratio().unwrap_or_default().abs(), crate::model::MoneyFmt::visible(&sym)),
        format!("since {}", prev_date.short()),
        format!("Assets {}", now.totals.assets.format_whole(crate::model::MoneyFmt::visible(&sym))),
        format!("liabilities {}", now.totals.liabilities.format_whole(crate::model::MoneyFmt::visible(&sym))),
        format!("Balances from {}", now.date.short()),
    ] {
        assert!(nw.contains(&expected), "net worth block says {nw:?}, missing {expected:?}");
    }
    assert!(has(&tree, "overview/chart"), "the history chart is drawn");
    assert!(!has(&tree, "overview/stale"), "19 days isn't stale");

    // Spending and utilities: this year against last year to the same date, as Expenses has it.
    let year = today.year();
    let cmp = d.comparison(year, today);
    assert!(cmp.to_date && cmp.since.is_none(), "the demo compares 2026 with 2025 to Nov 20");
    for (key, scope, title) in [
        ("overview/spending", Scope::All, format!("Spent in {year}")),
        ("overview/utilities", Scope::Utilities, format!("Utilities in {year}")),
    ] {
        let fig = d.figure(year, today, scope);
        let (delta, _) = fig.change().unwrap_or_else(|| panic!("2025 has bills"));
        let (average, months) = d.monthly_average(year, today, scope);
        let said = name(&tree, key);
        for expected in [
            format!("{title}: {}", fig.to_date.format_whole(crate::model::MoneyFmt::visible(&sym))),
            format!("{} {}", if delta.is_positive() { "up" } else { "down" }, delta.abs().format(crate::model::MoneyFmt::visible(&sym))),
            format!("vs. Jan 1 – {}, {}", day(cmp.last.to), year - 1),
            format!("{} a month on average over {months} months", average.format_whole(crate::model::MoneyFmt::visible(&sym))),
        ] {
            assert!(said.contains(&expected), "{key} says {said:?}, missing {expected:?}");
        }
    }

    // Ten years ahead under Expected, with the range across the three scenarios.
    let o = d.outlook(OUTLOOK_YEARS).unwrap_or_else(|| panic!("demo projects"));
    let said = name(&tree, "overview/outlook");
    for expected in [
        format!("In 10 years: {} under the Expected scenario", o.net_worth.format_whole(crate::model::MoneyFmt::visible(&sym))),
        format!("From {} to {} across 3 scenarios", o.low.format_compact(crate::model::MoneyFmt::visible(&sym)), o.high.format_compact(crate::model::MoneyFmt::visible(&sym))),
    ] {
        assert!(said.contains(&expected), "outlook says {said:?}, missing {expected:?}");
    }
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
}

const BLOCKS: [(&str, Route); 4] = [
    ("overview/net-worth", Route::NetWorth),
    ("overview/spending", Route::Expenses),
    ("overview/utilities", Route::Expenses),
    ("overview/outlook", Route::Projections),
];

fn back_to_overview(rt: &mut Runtime<App>) {
    rt.update(|s, _| s.navigate(Route::Overview));
    frames(rt, 2);
    assert_eq!(rt.state.route, Route::Overview);
}

#[test]
fn each_block_opens_its_screen_on_click() {
    let mut rt = open(demo::data());
    for (key, route) in BLOCKS {
        rt.click(key);
        frames(&mut rt, 2);
        assert_eq!(rt.state.route, route, "clicking {key}");
        back_to_overview(&mut rt);
    }
}

#[test]
fn each_block_opens_its_screen_with_return_or_space() {
    let mut rt = open(demo::data());
    for (key, route) in BLOCKS {
        for k in [Key::Enter, Key::Text(" ".into())] {
            rt.update(|_, tx| tx.focus(key, true));
            frames(&mut rt, 1);
            assert_eq!(focused(&rt).as_deref(), Some(key));
            press(&mut rt, k.clone());
            frames(&mut rt, 1);
            assert_eq!(rt.state.route, route, "{k:?} on {key}");
            back_to_overview(&mut rt);
        }
    }
}

#[test]
fn tab_visits_the_blocks_in_reading_order() {
    let mut rt = open(scenes::stale());
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..17 {
        press(&mut rt, Key::Tab);
        if let Some(k) = focused(&rt).filter(|k| k.starts_with("overview/"))
            && !seen.contains(&k)
        {
            seen.push(k);
        }
    }
    let order = ["overview/add-bill", "overview/update-balances", "overview/stale-update", "overview/net-worth", "overview/spending", "overview/utilities", "overview/outlook", "overview/review-link", "overview/all-accounts", "overview/all-bills"];
    assert_eq!(seen, order, "focus order");
}

#[test]
fn a_new_file_gets_the_welcome_and_the_first_step() {
    let mut rt = open(Data::new_file());
    let tree = rt.accessibility_json();
    assert!(has(&tree, "overview/welcome"));
    assert!(shows_text(&tree, "today's balance"));
    assert!(shows_text(&tree, "missing balances"));
    for words in ["Home is a new, empty book", "Add accounts", "Record balances", "Log bills", "Nothing is shared", "Home.json"] {
        assert!(shows_text(&tree, words), "{words}");
    }
    assert!(!has(&tree, "overview/net-worth") && !has(&tree, "overview/spending"), "no zeros");
    assert!(!shows_text(&tree, "$0"), "no zeros");
    rt.click("overview/add-account");
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.networth.add.is_some(), "the Add account dialog opens");
    rt.update(|s, _| s.cancel_add_account());
    back_to_overview(&mut rt);
    rt.click("overview/add-bill");
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::Expenses);
    assert!(rt.state.expenses.form.is_some(), "the Add bill dialog opens");
}

#[test]
fn accounts_without_balances_ask_for_the_first_snapshot() {
    let mut rt = open(scenes::accounts_only());
    let tree = rt.accessibility_json();
    assert!(!has(&tree, "overview/welcome") && !has(&tree, "overview/net-worth"));
    assert!(shows_text(&tree, "Record your first balances"));
    assert!(shows_text(&tree, "You have 3 accounts."));
    assert!(name(&tree, "overview/spending").contains("no bills logged yet"));
    assert!(name(&tree, "overview/outlook").contains("Record your balances"));
    rt.click("overview/record-balances");
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.networth.update.is_some(), "the balances form opens");
}

#[test]
fn one_snapshot_shows_net_worth_without_a_change_or_chart() {
    let d = scenes::one_snapshot();
    let now = d.current_totals();
    let rt = open(d.clone());
    let tree = rt.accessibility_json();
    let nw = name(&tree, "overview/net-worth");
    assert!(nw.contains(&format!("Net worth {}.", now.net_worth.format_whole(crate::model::MoneyFmt::visible(d.symbol())))), "{nw}");
    assert!(!nw.contains("since"), "{nw}");
    assert!(shows_text(&tree, "The chart starts with your second snapshot."));
    assert!(!has(&tree, "overview/chart"));
    // Bills and the projection don't depend on a second snapshot.
    assert!(has(&tree, "overview/utilities"));
    let o = d.outlook(OUTLOOK_YEARS).unwrap_or_else(|| panic!("projects"));
    assert!(name(&tree, "overview/outlook").contains(&o.net_worth.format_whole(crate::model::MoneyFmt::visible(d.symbol()))));
}

#[test]
fn no_bills_leaves_net_worth_and_the_outlook_alone() {
    let d = scenes::no_bills();
    let rt = open(d.clone());
    let tree = rt.accessibility_json();
    let nw = name(&tree, "overview/net-worth");
    assert!(nw.contains(&d.current_totals().net_worth.format_whole(crate::model::MoneyFmt::visible(d.symbol()))), "{nw}");
    assert!(has(&tree, "overview/chart"));
    assert!(name(&tree, "overview/spending").contains("no bills logged yet"));
    assert!(shows_text(&tree, "No bills logged yet"));
    assert!(!has(&tree, "overview/utilities"), "one prompt, not two empty tiles");
    let o = d.outlook(OUTLOOK_YEARS).unwrap_or_else(|| panic!("projects"));
    assert!(name(&tree, "overview/outlook").contains(&o.net_worth.format_whole(crate::model::MoneyFmt::visible(d.symbol()))));
}

#[test]
fn bills_without_accounts_show_spending_and_ask_for_accounts() {
    let d = scenes::bills_only();
    let today = demo::today();
    let mut rt = open(d.clone());
    let tree = rt.accessibility_json();
    assert!(!has(&tree, "overview/welcome") && !has(&tree, "overview/net-worth"));
    assert!(shows_text(&tree, "Add your accounts"));
    let total = d.figure(today.year(), today, Scope::All).to_date;
    assert!(name(&tree, "overview/spending").contains(&total.format_whole(crate::model::MoneyFmt::visible(d.symbol()))));
    let utilities = d.figure(today.year(), today, Scope::Utilities).to_date;
    assert!(name(&tree, "overview/utilities").contains(&utilities.format_whole(crate::model::MoneyFmt::visible(d.symbol()))));
    assert!(name(&tree, "overview/outlook").contains("Once your accounts have balances"));
    rt.click("overview/add-accounts");
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.networth.add.is_some(), "the Add account dialog opens");
}

#[test]
fn old_balances_get_a_gentle_reminder_with_the_way_to_update() {
    let d = scenes::stale();
    let now = d.net_worth_now(demo::today()).unwrap_or_else(|| panic!("snapshots"));
    assert!(now.is_stale() && now.age_days == 80, "{now:?}");
    let mut rt = open(d);
    let tree = rt.accessibility_json();
    assert!(has(&tree, "overview/stale"));
    let words = format!("Your balances are from {}, {}.", now.date.short(), age_words(now.age_days));
    assert!(shows_text(&tree, &words), "{words}");
    // Fresh balances: no reminder (checked on the demo in the first test too).
    rt.click("overview/stale-update");
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::NetWorth);
    assert!(rt.state.networth.update.is_some(), "the balances form opens");
}

#[test]
fn a_new_year_before_its_first_bill_shows_last_year_instead_of_a_comparison() {
    let d = demo::data();
    let mut app = App::scene(d.clone(), Route::Overview);
    app.today = Date::new(2027, 1, 4).unwrap_or_else(|| panic!("date"));
    let mut rt = runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 1);
    let tree = rt.accessibility_json();
    let said = name(&tree, "overview/spending");
    assert!(said.contains("Nothing logged yet this year"), "{said}");
    let last = d.total(Period::year(2026), Scope::All);
    assert!(said.contains(&format!("{} in 2026 as a whole", last.format_whole(crate::model::MoneyFmt::visible(d.symbol())))), "{said}");
    assert!(!said.contains(" up ") && !said.contains(" down "), "an empty year isn't a saving: {said}");
}

#[test]
fn without_an_expected_scenario_the_outlook_names_the_one_it_uses() {
    let d = scenes::one_scenario();
    let rt = open(d.clone());
    let tree = rt.accessibility_json();
    let said = name(&tree, "overview/outlook");
    assert!(said.contains("under the Retire at 55 scenario (there is no Expected scenario)"), "{said}");
    assert!(shows_text(&tree, "Retire at 55 scenario · 2036"));
    assert!(!said.contains("across"), "one scenario, no range: {said}");
}

#[test]
fn the_lists_show_the_biggest_changes_and_latest_bills_and_lead_on() {
    let d = demo::data();
    let mut rt = open(d.clone());
    let tree = rt.accessibility_json();
    for r in d.biggest_changes(super::lists::ROWS) {
        assert!(has(&tree, &format!("overview/change-{}", r.account)), "{}", r.name);
    }
    for b in d.latest_bills(super::lists::ROWS) {
        assert!(has(&tree, &format!("overview/bill-{}", b.id)));
    }
    assert!(shows_text(&tree, "Biggest changes since Oct 1"));
    rt.click("overview/all-bills");
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::Expenses);
    back_to_overview(&mut rt);
    rt.click("overview/all-accounts");
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::NetWorth);
}

#[test]
fn a_book_with_no_debts_says_nothing_owed() {
    let rt = {
        let mut rt = runtime(crate::books::scenes::family_on("Nora", Route::Overview));
        rt.frame(0.0);
        frames(&mut rt, 1);
        rt
    };
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Nothing owed"));
    assert!(shows_text(&tree, "Nora"), "the switcher names the book");
}

#[test]
fn range_ends_at_the_last_snapshot_and_does_not_open_net_worth() {
    let mut rt = open(demo::data());
    for (index, count, first) in [(0, 7, "May 1, 2026"), (1, 13, "Nov 1, 2025"), (2, 18, "Jun 1, 2025")] {
        rt.update(|s, _| s.overview.hover = Some(8));
        frames(&mut rt, 1);
        rt.click(&format!("overview/range/segment{index}"));
        frames(&mut rt, 3);
        assert_eq!(rt.state.route, Route::Overview);
        assert_eq!(rt.state.overview.hover, None);
        let tree = rt.accessibility_json();
        assert!(name(&tree, "overview/chart-band-0").contains(first));
        assert!(name(&tree, &format!("overview/chart-band-{}", count - 1)).contains("Nov 1, 2026"));
        assert!(!has(&tree, &format!("overview/chart-band-{count}")));
    }
}

#[test]
fn a_card_payment_adds_to_net_worth() {
    let d = demo::data();
    let rows = d.biggest_changes(super::lists::ROWS);
    let card = rows.iter().find(|r| r.is_liability() && r.change().is_negative()).unwrap();
    let rt = open(d.clone());
    let tree = rt.accessibility_json();
    let row = node(&tree, &format!("overview/change-{}", card.account)).unwrap();
    assert!(shows_text(row, &(-card.change()).format_signed(crate::model::MoneyFmt::visible(d.symbol()))));
    assert!(shows_text(row, "Lower card balance"));
}

#[test]
fn dashboard_links_follow_the_scope_of_the_figure() {
    let mut rt = open(demo::data());
    rt.update(|s, _| {
        s.set_expense_year(2025);
        s.expenses.category = s.data.categories.first().map(|c| c.id);
        s.expenses.tags.toggle("travel");
        s.expenses.search = rune::TextEdit::new("bus");
        s.expenses.lower = crate::expenses::Lower::Grid;
    });
    rt.click("overview/utilities");
    frames(&mut rt, 2);
    let ui = &rt.state.expenses;
    assert_eq!((ui.scope, ui.choice(demo::today())), (Scope::Utilities, crate::model::periods::Choice::Year(demo::today().year())));
    assert!(ui.search.text.is_empty() && !ui.tags.is_active() && ui.category.is_none() && ui.lower != crate::expenses::Lower::Grid);
    back_to_overview(&mut rt);
    rt.click("overview/all-bills");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.scope, Scope::All);
    back_to_overview(&mut rt);
    rt.update(|s, _| {
        s.projections.view = crate::projections::View::Invest;
        s.set_projection_horizon(5);
    });
    rt.click("overview/outlook");
    frames(&mut rt, 2);
    assert_eq!(rt.state.projections.view, crate::projections::View::Scenarios);
    assert_eq!(rt.state.projections.horizon, OUTLOOK_YEARS);
}

#[test]
fn the_month_section_shows_each_signal_alone_all_together_and_none() {
    use super::scenes::{month_all, no_extras};
    use crate::model::household::{household, with_goals};
    let keys = ["overview/month/reminder", "overview/month/budget", "overview/month/cash", "overview/month/goal"];
    let shown = |d: crate::model::Data| {
        let mut rt = crate::testutil::runtime(App::scene(d, Route::Overview));
        rt.frame(0.0);
        let tree = rt.accessibility_json();
        (crate::testutil::node(&tree, "overview/month").is_some(), keys.map(|k| crate::testutil::node(&tree, k).is_some()))
    };
    assert_eq!(shown(month_all()), (true, [true, true, true, true]));
    assert_eq!(shown(no_extras()), (false, [false; 4]));
    // Each alone: the household with only that feature in use.
    let full = with_goals(household());
    let only = |keep: usize| {
        let mut d = no_extras();
        match keep {
            0 => d.reminders = full.reminders.iter().filter(|r| r.payee == "Municipal Water").cloned().collect(),
            1 => d.budgets = full.budgets.clone(),
            2 => d.receipts = full.receipts.clone(),
            _ => d.goals = full.goals.clone(),
        }
        d
    };
    for (i, _) in keys.iter().enumerate() {
        let (section, rows) = shown(only(i));
        assert!(section, "{}", keys[i]);
        let mut want = [false; 4];
        want[i] = true;
        assert_eq!(rows, want, "{}", keys[i]);
    }
    // Pay puts nothing on the Overview, whatever it holds.
    let mut paid = no_extras();
    paid.pay = crate::model::demo_more::paid().pay;
    assert_eq!(shown(paid), (false, [false; 4]));
}

/// The budget row opens Budgets with that budget's row in view, centred (Budgets selects no
/// row).
#[test]
fn the_budget_row_opens_budgets_with_its_row_in_view() {
    let d = super::scenes::month_all();
    let gas = d.categories.iter().find(|c| c.name == "Gas").map(|c| c.id).unwrap_or_else(|| panic!("no Gas"));
    let mut rt = crate::rune_app().init(move || App::scene(d, Route::Overview)).headless_runtime((1180.0, 560.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    frames(&mut rt, 2);
    rt.update(|_, tx| tx.scroll_center_in_instant("overview/page", "overview/month/budget"));
    frames(&mut rt, 2);
    rt.click("overview/month/budget");
    frames(&mut rt, 4);
    assert_eq!(rt.state.expenses.view, crate::expenses::View::Budgets);
    let tree = rt.accessibility_json();
    let row = crate::testutil::node(&tree, &format!("expenses/budget-monthly-{gas}")).unwrap_or_else(|| panic!("no Gas row: {tree}"));
    let b = row["bounds"].as_array().map(|b| b.iter().filter_map(rune::rune_json::Value::as_f64).collect::<Vec<_>>()).unwrap_or_default();
    let centre = b[1] + b[3] / 2.0;
    assert!((200.0..460.0).contains(&centre), "Gas's row at {b:?}");
}

#[test]
fn the_spending_headline_counts_through_today_like_its_comparison() {
    use crate::model::expenses::BillInput;
    let mut d = Data::new_file();
    let cat = d.categories[0].id;
    let on = |y, m, dd| Date::new(y, m, dd).unwrap_or_else(|| panic!("date"));
    for (date, units) in [(on(2025, 3, 1), 1_000), (on(2026, 3, 1), 1_000), (on(2026, 12, 15), 500)] {
        d.add_bill(BillInput { date, category: cat, amount: Money::from_units(units), payee: String::new(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    }
    let today = demo::today();
    let fig = d.figure(2026, today, Scope::All);
    assert_eq!((fig.total, fig.to_date, fig.this), (Money::from_units(1_500), Money::from_units(1_000), Money::from_units(1_000)));
    assert_eq!(d.monthly_totals_to_date(2026, today, Scope::All)[11], Money::ZERO, "December's bill hasn't come");
    assert_eq!(d.monthly_totals_to_date(2025, today, Scope::All)[2], Money::from_units(1_000), "a past year is whole");
    let rt = open(d);
    let tree = rt.accessibility_json();
    let said = name(&tree, "overview/spending");
    // It read "Spent in 2026: $1,500" beside "0% vs. last year to date".
    assert!(said.contains("Spent in 2026: $1,000"), "{said}");
    assert!(!said.contains("$1,500"), "{said}");
    assert!(shows_text(&tree, "$1,000"));
}

#[test]
fn a_change_badge_that_falls_back_to_an_amount_reading_zero_is_no_change() {
    // Last year's bills come to nothing, so there is no percentage and the badge shows the
    // change itself: 25 cents read "$0" with the up arrow in the loss colour.
    use crate::model::expenses::BillInput;
    let mut d = Data::new_file();
    let cat = d.categories.iter().find(|c| c.utility).map(|c| c.id).unwrap();
    for (y, day, cents) in [(2025, 1, 1000), (2025, 2, -1000), (2026, 1, 25)] {
        d.add_bill(BillInput { date: Date::new(y, 1, day).unwrap(), category: cat, amount: Money::from_cents(cents), payee: String::new(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    }
    for dark in [false, true] {
        let k = crate::ui::theme::kit(dark);
        let mut rt = crate::testutil::runtime_with(App::scene(d.clone(), Route::Overview), dark);
        frames(&mut rt, 3);
        for tile in ["spending", "utilities"] {
            let zeros: Vec<_> = rt.elements().into_iter().filter(|e| e.path.contains(&format!("#!overview%2F{tile}")) && e.text.as_deref() == Some("$0")).collect();
            assert_eq!(zeros.len(), 2, "{tile}: the headline and the change");
            assert!(zeros.iter().all(|e| e.text_color != Some(crate::ui::loss(&k)) && e.text_color != Some(crate::ui::gain(&k))), "{tile}, dark {dark}");
        }
        assert!(shows_text(&rt.accessibility_json(), "No change $0"));
    }
}

#[test]
fn the_toolbar_opens_add_account_when_only_bills_exist() {
    let mut rt = open(scenes::bills_only());
    assert!(rt.find("overview/update-balances").is_none());
    rt.click("overview/add-account");
    rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
    frames(&mut rt, 3);
    assert!(rt.state.networth.add.is_some());
    assert_eq!(rt.state.unlanded, 0);
}
