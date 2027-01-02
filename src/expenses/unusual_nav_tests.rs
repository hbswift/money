//! The ways into the review of unusual purchases and out of it, and what is in view then.

use rune::{Key, Runtime};

use super::unusual_actions::Page;
use super::unusual_tests::{click, day, listed, open, scene, shows, start};
use crate::app::{App, Route};
use crate::model::{Money, household};
use crate::testutil::{boxed_runtime_at, focused_key, frames, press};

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

/// Over the bill list, the button is brought back into view with the focus.
#[test]
fn leaving_goes_back_to_the_button_in_a_small_window() {
    for key in ["escape", "click"] {
        let mut rt = boxed_runtime_at(scene("expenses-unusual-button"), crate::shell::MIN_WINDOW_SIZE);
        rt.frame(0.0);
        rt.update(|_, tx| {
            tx.scroll_center_in_instant("expenses/page", "expenses/unusual/open");
            tx.focus("expenses/unusual/open", true);
        });
        frames(&mut rt, 10);
        press(&mut rt, Key::Text(" ".into()));
        frames(&mut rt, 10);
        assert!(rt.state.expenses.unusual.page == Page::ToReview);
        if key == "escape" { press(&mut rt, Key::Escape) } else { rt.click("expenses/unusual/back") };
        frames(&mut rt, 30);
        assert_eq!(focused_key(&rt).as_deref(), Some("expenses/unusual/open"), "{key}");
        let y = rt.find("expenses/unusual/open").unwrap_or_else(|| panic!("{key}")).1;
        assert!((110.0..550.0).contains(&y), "{key}: {y}");
    }
}

/// The suggested plan is in view, however many are suggested before it.
#[test]
fn open_subscriptions_shows_the_suggested_plan() {
    for size in [crate::shell::WINDOW_SIZE, crate::shell::MIN_WINDOW_SIZE] {
        let mut app = scene("expenses-unusual-recurring");
        let category = app.data.categories[0].id;
        for i in 0..16 {
            for m in 0..6 {
                let date = day(2026, 6, 10).add_months(m).add_days(i % 8);
                app.data.add_bill(crate::model::expenses::BillInput { date, category, amount: Money::from_units(20 + i), payee: format!("Plan {i}"), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
            }
        }
        let mut rt = boxed_runtime_at(app, size);
        rt.frame(0.0);
        frames(&mut rt, 10);
        let bill = listed(&rt, "Northside Storage").unwrap_or_else(|| panic!());
        rt.update(|_, tx| tx.focus("expenses/unusual/subscription", true));
        frames(&mut rt, 30);
        press(&mut rt, Key::Enter);
        frames(&mut rt, 60);
        let y = rt.find(&format!("expenses/subscriptions/possible-{bill}")).unwrap_or_else(|| panic!("{size:?}")).1;
        assert!((110.0..size.1).contains(&y), "{size:?}: {y}");
    }
}

#[test]
fn another_view_or_screen_closes_it() {
    for key in ["expenses/view/segment1", "nav/overview", "expenses/view/segment0"] {
        let mut rt = open("expenses-unusual");
        click(&mut rt, key);
        assert!(rt.state.expenses.unusual.page == Page::Closed, "{key}");
    }
}
