//! Spending › Review unusual purchases in the real app. Made-up payees throughout.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::View;
use super::unusual_actions::Page;
use crate::app::{App, Route};
use crate::model::household;
use crate::model::{BillId, Data, Date, Money};
use crate::testutil::{TempDir, boxed_runtime_at, focused_key, frames, node, press, shows_text, type_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("{y}-{m}-{d}"))
}

fn scene(name: &str) -> App {
    let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name}"));
    let mut app = App::scene(Data::new_file(), Route::Expenses);
    setup(&mut app);
    app
}

fn start(app: App) -> Box<Runtime<App>> {
    let mut rt = boxed_runtime_at(app, (1180.0, 1700.0));
    rt.frame(0.0);
    frames(&mut rt, 5);
    rt
}

fn open(name: &str) -> Box<Runtime<App>> {
    start(scene(name))
}

fn click(rt: &mut Runtime<App>, key: &str) {
    assert!(rt.find(key).is_some(), "{key} is on screen");
    rt.click(key);
    frames(rt, 30);
}

fn shows(rt: &Runtime<App>, words: &str) -> bool {
    shows_text(&rt.accessibility_json(), words)
}

fn worked_out(rt: &Runtime<App>) -> u64 {
    rt.state.expenses.caches.unusual.revision()
}

/// The bill of `payee`'s suggestion in the list that shows.
fn listed(rt: &Runtime<App>, payee: &str) -> Option<BillId> {
    let review = rt.state.unusual_review();
    rt.state.expenses.unusual.list(&review).iter().map(|f| f.bill()).find(|b| rt.state.data.bill(*b).is_some_and(|b| b.payee == payee))
}

fn pick(rt: &mut Runtime<App>, payee: &str) -> BillId {
    let bill = listed(rt, payee).unwrap_or_else(|| panic!("{payee}"));
    click(rt, &format!("expenses/unusual/row-{bill}"));
    bill
}

#[test]
fn nothing_is_worked_out_until_it_is_asked_for() {
    let mut rt = start(App::scene(scene("expenses-unusual").data, Route::Expenses));
    for key in ["expenses/view/segment1", "expenses/view/segment2", "expenses/view/segment0"] {
        click(&mut rt, key);
    }
    rt.update(|s, _| {
        let b = s.data.bills.last().cloned().unwrap_or_else(|| panic!());
        s.edit(|d| d.add_bill(crate::model::expenses::BillInput { date: b.date, category: b.category, amount: b.amount, payee: b.payee, note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() }));
    });
    frames(&mut rt, 10);
    assert_eq!(worked_out(&rt), 0);
    assert!(!shows(&rt, "To review"), "no count anywhere before");
    click(&mut rt, "expenses/unusual/open");
    let once = worked_out(&rt);
    assert!(once > 0 && shows(&rt, "Unusual purchases"));
    frames(&mut rt, 20);
    assert_eq!(worked_out(&rt), once, "once, not once a frame");
}

#[test]
fn the_page_says_why_each_is_there() {
    let mut rt = open("expenses-unusual");
    for words in ["To review \u{b7} 5", "Larger than usual", "Two charges on the same day", "Large for Health", "Recurring charge went up", "$542.56 more than the median of your last eight bills here.", "Nov 3, 2026, $105.60"] {
        assert!(shows(&rt, words), "{words}");
    }
    pick(&mut rt, "StreamFlix");
    assert!(shows(&rt, "Two charges of $15.49, $30.98 together."));
    pick(&mut rt, "Bright Dental");
    assert!(shows(&rt, "$1,405.00 more than the median of your last eight Health bills."));
    assert!(shows(&rt, "Bright Dental has too few earlier bills to compare with"));
    assert!(shows(&rt, "Riverside Clinic, Sep 17, 2026, $47.50"), "whose bills they were");
    let storage = pick(&mut rt, "Northside Storage");
    assert!(shows(&rt, "$90.00 more than the $120.00 it charged each month before."));
    rt.update(|s, _| s.expenses.subscriptions.listed = super::subscription_actions::Listed::Dismissed);
    click(&mut rt, "expenses/unusual/subscription");
    assert!(rt.state.expenses.subscriptions.listed == super::subscription_actions::Listed::Active, "the list it is in");
    assert!(rt.state.expenses.view == View::Recurring && shows(&rt, "Possible subscriptions") && shows(&rt, "Northside Storage"));
    assert!(rt.state.data.bill(storage).is_some() && !rt.state.is_dirty());
}

/// A plan that ended long ago isn't on the Subscriptions page, so its card doesn't lead there.
#[test]
fn a_rise_of_an_ended_plan_has_no_link() {
    let mut app = scene("expenses-unusual");
    let category = app.data.categories[0].id;
    for (m, units) in [60, 60, 60, 60, 60, 99].into_iter().enumerate() {
        let date = day(2025, 1, 6).add_months(m as i32);
        app.data.add_bill(crate::model::expenses::BillInput { date, category, amount: Money::from_units(units), payee: "Old Gym".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    }
    app.set_spending_period(crate::model::periods::Choice::Year(2025));
    app.expenses.unusual.page = Page::ToReview;
    let mut rt = start(app);
    pick(&mut rt, "Old Gym");
    assert!(shows(&rt, "Recurring charge went up") && rt.find("expenses/unusual/subscription").is_none());
}

#[test]
fn looks_right_hide_undo_and_taking_both_back() {
    let mut rt = open("expenses-unusual");
    let bills = rt.state.data.bills.clone();
    let grocer = pick(&mut rt, "Corner Grocer");
    click(&mut rt, "expenses/unusual/right");
    assert!(listed(&rt, "Corner Grocer").is_none() && shows(&rt, "Corner Grocer is under Reviewed."));
    assert_eq!(rt.state.expenses.unusual.chosen, listed(&rt, "StreamFlix"), "the next one shows");
    click(&mut rt, "expenses/unusual/undo");
    assert_eq!(rt.state.expenses.unusual.chosen, listed(&rt, "Corner Grocer"));
    assert!(rt.state.data.unusual.is_empty());
    click(&mut rt, "expenses/unusual/right");

    pick(&mut rt, "City Power & Light");
    click(&mut rt, "expenses/unusual/hide");
    click(&mut rt, "expenses/unusual/undo");
    assert_eq!(rt.state.expenses.unusual.chosen, listed(&rt, "City Power & Light"), "its card again");
    click(&mut rt, "expenses/unusual/hide");
    assert!(listed(&rt, "City Power & Light").is_none() && shows(&rt, "Bills from 1 payee you hid"));

    click(&mut rt, "expenses/unusual/page/segment1");
    assert_eq!(listed(&rt, "Corner Grocer"), Some(grocer));
    assert!(shows(&rt, "Hidden payees"));
    click(&mut rt, "expenses/unusual/show-city power & light");
    click(&mut rt, "expenses/unusual/again");
    assert!(rt.state.data.unusual.is_empty() && shows(&rt, "Nothing reviewed"));
    click(&mut rt, "expenses/unusual/page/segment0");
    assert!(listed(&rt, "Corner Grocer").is_some() && listed(&rt, "City Power & Light").is_some());
    assert_eq!(rt.state.data.bills, bills, "no bill was touched");
}

#[test]
fn settling_by_keyboard_keeps_the_focus_for_the_next() {
    let mut rt = open("expenses-unusual");
    rt.update(|_, tx| tx.focus("expenses/unusual/right", true));
    frames(&mut rt, 3);
    for left in (0..5).rev() {
        press(&mut rt, Key::Text(" ".into()));
        frames(&mut rt, 20);
        assert_eq!(rt.state.unusual_review().to_review.len(), left);
    }
    assert!(shows(&rt, "All 5 listed from Nov 1, 2026 through Nov 30, 2026 look right to you."));
}

/// In the smallest window the card is under the list: the button the focus stays on is in view.
#[test]
fn the_focused_button_stays_in_view() {
    for key in ["expenses/unusual/right", "expenses/unusual/hide"] {
        let mut rt = boxed_runtime_at(scene("expenses-unusual"), crate::shell::MIN_WINDOW_SIZE);
        rt.frame(0.0);
        frames(&mut rt, 10);
        rt.update(move |_, tx| tx.focus(key, true));
        frames(&mut rt, 60);
        for _ in 0..3 {
            press(&mut rt, Key::Text(" ".into()));
            frames(&mut rt, 90);
            assert_eq!(focused_key(&rt).as_deref(), Some(key));
            let y = rt.find(key).unwrap_or_else(|| panic!("{key}")).1;
            assert!((110.0..550.0).contains(&y), "{key}: {y}");
        }
    }
}

/// A pair is settled as one, and each of its bills can be opened.
#[test]
fn a_possible_duplicate_is_settled_together() {
    let mut rt = open("expenses-unusual-twice");
    let pair: Vec<BillId> = rt.state.data.bills.iter().filter(|b| b.payee == "StreamFlix" && b.date == day(2026, 11, 14)).map(|b| b.id).collect();
    assert_eq!(pair.len(), 2);
    click(&mut rt, &format!("expenses/unusual/edit-{}", pair[0]));
    assert_eq!(rt.state.expenses.form.as_ref().and_then(|f| f.editing), Some(pair[0]));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    click(&mut rt, "expenses/unusual/right");
    assert!(listed(&rt, "StreamFlix").is_none());
    assert_eq!(rt.state.data.unusual.right, [pair]);
}

#[test]
fn an_edit_made_from_it_is_followed() {
    let mut rt = open("expenses-unusual");
    let bill = pick(&mut rt, "Corner Grocer");
    click(&mut rt, "expenses/unusual/edit");
    rt.update(|_, tx| tx.focus("expenses/bill/amount", true));
    frames(&mut rt, 3);
    rt.key(KeyEvent { key: Key::Command('a'), mods: Mods::CMD });
    type_text(&mut rt, "104");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.bill(bill).map(|b| b.amount), Some(Money::from_units(104)));
    assert!(rt.state.expenses.unusual.page == Page::ToReview && listed(&rt, "Corner Grocer").is_none() && shows(&rt, "To review \u{b7} 4"));
}

#[test]
fn it_follows_the_period_and_not_the_filters() {
    let mut rt = open("expenses-unusual");
    rt.update(|s, _| {
        s.set_expense_scope(crate::model::expenses::Scope::Utilities);
        s.expenses.search = rune::TextEdit::new("nothing");
    });
    frames(&mut rt, 10);
    assert!(shows(&rt, "To review \u{b7} 5") && shows(&rt, "whatever Spending is filtered to"));
    click(&mut rt, "expenses/period-button");
    click(&mut rt, "expenses/period-2025");
    assert!(rt.state.expenses.unusual.page == Page::ToReview);
    assert!(listed(&rt, "Corner Grocer").is_none());
    // Bills dated after today count in the year on Spending, and are checked here.
    rt.update(|s, _| {
        let b = s.data.bills.iter().find(|b| b.payee == "Corner Grocer").cloned().unwrap_or_else(|| panic!());
        s.edit(|d| d.add_bill(crate::model::expenses::BillInput { date: day(2026, 12, 5), category: b.category, amount: Money::from_units(900), payee: b.payee, note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() }));
        s.set_spending_period(crate::model::periods::Choice::Year(2026));
    });
    frames(&mut rt, 10);
    assert!(rt.state.today == day(2026, 11, 20) && shows(&rt, "Dec 5  \u{b7}  Groceries"));
    click(&mut rt, "expenses/unusual/back");
    assert!(rt.state.expenses.scope == crate::model::expenses::Scope::Utilities && rt.state.expenses.search.text == "nothing", "as they were");
}

#[test]
fn go_to_keeps_the_dates_spending_shows() {
    let mut app = scene("expenses-unusual");
    app.set_spending_period(crate::model::periods::Choice::Year(2025));
    app.start_drill(None, crate::model::expenses::Period { from: day(2026, 11, 1), to: day(2026, 11, 30) });
    let mut rt = start(app);
    let go = |rt: &mut Runtime<App>| {
        let place = crate::goto::PLACES.iter().position(|p| p.id == "expenses-unusual").unwrap_or_else(|| panic!());
        rt.update(move |s, tx| s.go_to(place, tx));
        frames(rt, 10);
    };
    go(&mut rt);
    assert!(shows(&rt, "To review \u{b7} 5"));
    rt.update(|s, _| {
        s.navigate(Route::Overview);
        s.expenses.payee_search = rune::TextEdit::new("StreamFlix");
    });
    go(&mut rt);
    assert!(shows(&rt, "To review \u{b7} 1") && shows(&rt, "whatever Spending is filtered to"));
}

/// In view without scrolling at the default size. In the smallest window it is over the bill list.
#[test]
fn the_button_is_easy_to_find() {
    for (size, fixed) in [(crate::shell::WINDOW_SIZE, true), (crate::shell::MIN_WINDOW_SIZE, false)] {
        let mut rt = boxed_runtime_at(scene("expenses-spending"), size);
        rt.frame(0.0);
        frames(&mut rt, 10);
        let y = |rt: &Runtime<App>, key: &str| rt.find(key).unwrap_or_else(|| panic!("{key}")).1;
        let at = y(&rt, "expenses/unusual/open");
        assert_eq!((at - y(&rt, "expenses/scope")).abs() < 2.0, fixed, "{size:?}");
        assert!(at < if fixed { 100.0 } else { y(&rt, "expenses/bills/edit") - 200.0 }, "{size:?}: {at}");
    }
}

/// In the smallest window it is there on every tab, and when the filters leave out every bill the period has.
#[test]
fn the_narrow_button_is_never_lost() {
    for lower in super::Lower::ALL {
        let mut app = scene("expenses-spending");
        app.expenses.lower = lower;
        let mut rt = boxed_runtime_at(app, crate::shell::MIN_WINDOW_SIZE);
        rt.frame(0.0);
        frames(&mut rt, 5);
        assert!(rt.find("expenses/unusual/open").is_some(), "{lower:?}");
    }
    let mut app = scene("expenses-spending");
    let utilities = app.data.utility_id_set();
    app.data.bills.retain(|b| !utilities.contains(&b.category));
    app.set_expense_scope(crate::model::expenses::Scope::Utilities);
    let mut rt = boxed_runtime_at(app, crate::shell::MIN_WINDOW_SIZE);
    rt.frame(0.0);
    frames(&mut rt, 5);
    click(&mut rt, "expenses/unusual/open");
    assert!(rt.state.expenses.unusual.page == Page::ToReview);
}

/// The period stays as it was; what it leaves out of the import is said, with a way to it.
#[test]
fn an_import_outside_the_period_says_so() {
    let mut rt = open("expenses-unusual-imported");
    assert!(shows(&rt, "2 of the 3 bills you just imported are dated outside this period."));
    assert!(shows(&rt, "Show Oct 19 \u{2013} Nov 18, 2026"));
    click(&mut rt, "expenses/unusual/page/segment1");
    click(&mut rt, "expenses/unusual/page/segment0");
    click(&mut rt, "expenses/unusual/imported-dates");
    assert_eq!(rt.state.expenses.choice(rt.state.today), crate::model::periods::Choice::Dates(crate::model::expenses::Period { from: day(2026, 10, 19), to: day(2026, 11, 18) }));
    assert!(rt.state.expenses.unusual.page == Page::ToReview && rt.find("expenses/unusual/imported").is_none() && listed(&rt, "Corner Grocer").is_some());
    // Opened in any other way it says nothing of an import.
    rt.update(|s, tx| {
        s.set_spending_period(crate::model::periods::Choice::Year(2024));
        s.open_unusual(super::unusual_actions::From::GoTo, tx);
    });
    frames(&mut rt, 10);
    assert!(rt.find("expenses/unusual/imported").is_none());
}

/// From the button and back, by keyboard alone.
#[test]
fn escape_goes_back_to_the_button() {
    let mut app = App::scene(household::household(), Route::Expenses);
    app.expenses.search = rune::TextEdit::new("Costco");
    let mut rt = boxed_runtime_at(app, crate::shell::WINDOW_SIZE);
    rt.frame(0.0);
    frames(&mut rt, 5);
    rt.update(|_, tx| tx.focus("expenses/unusual/open", true));
    frames(&mut rt, 5);
    press(&mut rt, Key::Text(" ".into()));
    frames(&mut rt, 5);
    assert!(rt.state.expenses.unusual.page == Page::ToReview);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert!(rt.state.expenses.unusual.page == Page::Closed && rt.state.expenses.search.text == "Costco", "one step");
    assert_eq!(focused_key(&rt).as_deref(), Some("expenses/unusual/open"));
    let (_, y) = rt.find("expenses/unusual/open").unwrap_or_else(|| panic!());
    assert!((0.0..crate::shell::WINDOW_SIZE.1).contains(&y), "in view: {y}");
}

#[test]
fn tab_goes_down_the_list_then_through_the_card() {
    let mut rt = open("expenses-unusual");
    rt.update(|_, tx| tx.focus("expenses/unusual/back", true));
    frames(&mut rt, 3);
    let mut seen = Vec::new();
    for _ in 0..12 {
        press(&mut rt, Key::Tab);
        frames(&mut rt, 2);
        seen.extend(focused_key(&rt));
    }
    let at = |part: &str| seen.iter().position(|k| k.contains(part)).unwrap_or_else(|| panic!("{part} in {seen:?}"));
    let order = [at("segment0"), at("unusual/row-"), at("unusual/edit"), at("unusual/hide"), at("unusual/right")];
    assert!(order.is_sorted(), "{seen:?}");
    assert_eq!(seen.iter().filter(|k| k.contains("unusual/row-")).count(), 5);
}

#[test]
fn another_view_or_screen_closes_it() {
    for key in ["expenses/view/segment1", "nav/overview", "expenses/view/segment0"] {
        let mut rt = open("expenses-unusual");
        click(&mut rt, key);
        assert!(rt.state.expenses.unusual.page == Page::Closed, "{key}");
    }
}

/// The banner after an import offers it, for an import that added bills.
#[test]
fn an_import_offers_it_without_having_looked() {
    let mut rt = open("import-spending-posted");
    assert!(worked_out(&rt) == 0 && shows(&rt, "Imported 7 entries"));
    rt.update(|_, tx| tx.focus("import/post-banner/unusual", true));
    frames(&mut rt, 3);
    press(&mut rt, Key::Text(" ".into()));
    frames(&mut rt, 30);
    assert!(rt.state.expenses.unusual.page == Page::ToReview && worked_out(&rt) > 0);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert_eq!(focused_key(&rt).as_deref(), Some("import/post-banner/unusual"));
    let mut app = scene("import-spending-posted");
    if let Some(out) = &mut app.import.last_post { out.bills = 0; }
    assert!(start(app).find("import/post-banner/unusual").is_none());
}

#[test]
fn what_was_settled_is_saved_with_the_book() {
    let dir = TempDir::new("unusual");
    let source = scene("expenses-unusual");
    let mut app = App::new(source.data.clone(), Some(crate::testutil::store(&dir.0)), crate::model::demo::today());
    app.route = Route::Expenses;
    app.expenses.period = source.expenses.period;
    app.set_expenses_view(View::Spending);
    app.expenses.unusual.page = Page::ToReview;
    let mut rt = start(app);
    pick(&mut rt, "Corner Grocer");
    click(&mut rt, "expenses/unusual/right");
    pick(&mut rt, "Bright Dental");
    click(&mut rt, "expenses/unusual/hide");
    rt.state.flush();
    let data = crate::testutil::saved(&dir.0, "Home");
    assert_eq!((data.unusual.right.len(), data.unusual.hidden.len(), data.level), (1, 1, 3));
    assert_eq!(data.unusual, rt.state.data.unusual);
}

#[test]
fn a_newer_moneys_book_is_reviewed_and_never_changed() {
    let mut rt = open("expenses-unusual-newer");
    let before = rt.state.data.clone();
    pick(&mut rt, "Corner Grocer");
    for key in ["expenses/unusual/right", "expenses/unusual/hide", "expenses/unusual/edit"] {
        click(&mut rt, key);
    }
    assert!(rt.state.data == before && rt.state.expenses.form.is_none() && listed(&rt, "Corner Grocer").is_some());
    click(&mut rt, "expenses/unusual/back");
    click(&mut rt, "expenses/unusual/open");
    assert!(rt.state.expenses.unusual.page == Page::ToReview, "looking is allowed");
}

#[test]
fn each_empty_page_says_which_it_is() {
    for (name, words) in [
        ("expenses-unusual-none", "None is much larger, and none looks like a duplicate."),
        ("expenses-unusual-all-reviewed", "The one listed from Nov 1, 2026 through Nov 30, 2026 looks right to you."),
        ("expenses-unusual-too-little", "None of the bills in 2026 could be compared."),
        ("expenses-unusual-no-bills", "has no bills from Jan 1 through Mar 31, 2023"),
        ("expenses-unusual-empty", "No bills yet"),
    ] {
        assert!(shows(&open(name), words), "{name}: {words}");
    }
    // All of them from a payee that is hidden: not a book with too little history.
    let mut rt = open("expenses-unusual-imported");
    click(&mut rt, "expenses/unusual/hide");
    assert!(shows(&rt, "The one bill on Nov 18, 2026 is a refund") && !shows(&rt, "Too little history"));
    let mut rt = open("expenses-unusual-all-reviewed");
    click(&mut rt, "expenses/unusual/show-reviewed");
    assert!(listed(&rt, "StreamFlix").is_some());
}

#[test]
fn a_long_list_is_cut_and_scrolls() {
    let mut rt = boxed_runtime_at(scene("expenses-unusual-many"), crate::shell::WINDOW_SIZE);
    rt.frame(0.0);
    frames(&mut rt, 10);
    assert!(shows(&rt, "To review \u{b7} 21") && shows(&rt, "These 12 are the furthest from usual. 9 more come up as you settle them."));
    let last = rt.state.unusual_review().to_review.last().map(|f| f.bill()).unwrap_or_else(|| panic!());
    rt.update(move |_, tx| tx.scroll_into_view_in("expenses/unusual/scroll", format!("expenses/unusual/row-{last}")));
    frames(&mut rt, 60);
    click(&mut rt, &format!("expenses/unusual/row-{last}"));
    assert_eq!(rt.state.expenses.unusual.chosen, Some(last));
}

/// Beside the list the card moves nothing; under it, it comes into view.
#[test]
fn choosing_one_shows_its_card() {
    for (size, moves) in [(crate::shell::WINDOW_SIZE, false), (crate::shell::MIN_WINDOW_SIZE, true)] {
        let mut rt = boxed_runtime_at(scene("expenses-unusual"), size);
        rt.frame(0.0);
        frames(&mut rt, 10);
        let bill = listed(&rt, "StreamFlix").unwrap_or_else(|| panic!());
        let key = format!("expenses/unusual/row-{bill}");
        let before = rt.find(&key);
        rt.click(&key);
        frames(&mut rt, 90);
        assert_eq!(rt.state.expenses.unusual.chosen, Some(bill));
        assert_eq!(rt.find(&key) != before, moves, "{size:?}");
    }
}

/// While amounts are hidden nothing says which way a bill went, in words, labels or the chart.
#[test]
fn hidden_amounts_give_nothing_away() {
    let mut rt = open("expenses-unusual-hidden");
    for payee in ["Corner Grocer", "StreamFlix", "Bright Dental", "Northside Storage"] {
        pick(&mut rt, payee);
        let tree = rt.accessibility_json();
        for words in ["more than", "Larger than", "Large for", "went up", "$"] {
            assert!(!shows_text(&tree, words), "{payee}: {words}");
        }
        assert!(node(&tree, "expenses/unusual/chart-bill-0").is_none());
    }
}
