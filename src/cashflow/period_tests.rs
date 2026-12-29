//! Review round 3: Cash flow's dates (Gemini 3, the Income view for dates that haven't come;
//! Gemini 6, one Add income).

use crate::app::{App, Route};
use crate::model::expenses::Period;
use crate::model::household::household;
use crate::model::periods::Choice;
use crate::model::Date;
use crate::testutil::{frames, node, runtime, shows_text};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(|| panic!("date"))
}

/// Gemini 3: dates after today on Income are "These dates haven't arrived yet", as on By
/// month; the picker names them the right way round, and Choose dates starts on them.
#[test]
fn income_for_dates_that_havent_come_says_so() {
    let mut app = App::scene(household(), Route::CashFlow);
    app.set_cashflow_period(Choice::Year(2027));
    app.cashflow.view = crate::cashflow::View::Income;
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "These dates haven\u{2019}t arrived yet"), "{tree}");
    assert!(!shows_text(&tree, "No income recorded"), "{tree}");
    assert!(!shows_text(&tree, "Nov 20, 2026"), "nothing names a range ending before it starts: {tree}");
    assert!(node(&tree, "cashflow/add-income").is_none(), "no Add income for dates to come");
    // The picker's tooltip names these dates.
    assert_eq!(rt.state.cashflow_named_span(), Period { from: day(2027, 1, 1), to: day(2027, 12, 31) });
    rt.click("cashflow/future-choose");
    frames(&mut rt, 3);
    let f = rt.state.cashflow.dates.as_ref().unwrap_or_else(|| panic!("Choose dates"));
    assert_eq!((f.from.date(), f.to.date()), (Some(day(2027, 1, 1)), Some(day(2027, 12, 31))));
}

/// Gemini 6: Income with receipts in other dates only has one primary Add income (the
/// page's).
#[test]
fn income_with_no_receipt_in_the_dates_has_one_add_income() {
    let mut app = App::scene(household(), Route::CashFlow);
    app.set_cashflow_period(Choice::Dates(Period { from: day(2026, 11, 18), to: day(2026, 11, 19) }));
    app.cashflow.view = crate::cashflow::View::Income;
    assert!(!app.data.receipts.is_empty());
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "cashflow/add-income").is_none(), "{tree}");
    assert!(shows_text(&tree, "Add income"), "the page's own: {tree}");
}

#[test]
fn choose_dates_error_and_unfinished_state_match_expenses() {
    use crate::testutil::{has_state, press};

    let app = App::scene(household(), Route::CashFlow);
    let mut rt = crate::rune_app().init(move || app).headless_runtime((860.0, 560.0), rune::Env::new(false, 1.0));
    rt.set_strict_keys(true);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Open Choose dates through the real period picker.
    rt.click("cashflow/period-button");
    frames(&mut rt, 6);
    rt.click("cashflow/period-dates");
    frames(&mut rt, 6);
    assert!(rt.state.cashflow.dates.is_some());

    // 1. Valid dates: preview box with role="status" and submit enabled.
    let tree = rt.accessibility_json();
    let preview = node(&tree, "cashflow/dates/preview").expect("valid preview box");
    assert_eq!(preview["role"].as_str(), Some("status"));
    assert!(shows_text(preview, "income entries"));
    assert!(shows_text(preview, "bills"));
    let submit = node(&tree, "cashflow/dates/submit").expect("submit");
    assert!(!has_state(submit, "disabled"));

    // 2. End date before start date: compact Banner::Error with icon, alert role, label, submit disabled.
    rt.update(|s, _| {
        if let Some(f) = &mut s.cashflow.dates {
            f.from = crate::ui::DateDraft::new(day(2026, 11, 20));
            f.to = crate::ui::DateDraft::new(day(2026, 11, 1));
        }
    });
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(node(&tree, "cashflow/dates/preview").is_none(), "no preview box on error");
    let alert = node(&tree, "cashflow/dates/error").expect("dates error banner");
    assert_eq!(alert["role"].as_str(), Some("alert"));
    assert_eq!(alert["name"].as_str(), Some("Choose an end date on or after Nov 20, 2026."));
    let submit = node(&tree, "cashflow/dates/submit").expect("submit");
    assert!(has_state(submit, "disabled"));
    let all = rt.elements();
    let idx = all.iter().position(|e| e.key.as_deref() == Some("cashflow/dates/error")).unwrap();
    let banner = all[idx].rect;
    let children: Vec<_> = all.iter().filter(|e| e.parent == Some(idx)).collect();
    assert_eq!(children.len(), 2, "error banner has warning icon + message");
    let (icon, words) = (children[0].rect, children[1].rect);
    assert!((icon[0] - banner[0] - 12.0).abs() < 0.5, "compact px(12): icon={icon:?} in {banner:?}");
    assert!((words[1] - banner[1] - 8.0).abs() < 0.5, "compact py(8): words={words:?} in {banner:?}");
    assert!((words[0] - (icon[0] + icon[2]) - 8.0).abs() < 0.5, "compact gap(8): icon={icon:?} words={words:?}");

    // 3. Unfinished date via Backspace on year segment: no error banner, no empty box, submit disabled.
    rt.update(|_, tx| tx.focus("cashflow/dates/to-year", true));
    frames(&mut rt, 2);
    press(&mut rt, rune::Key::Backspace);
    frames(&mut rt, 3);
    assert!(rt.state.cashflow.dates.as_ref().unwrap().to.date().is_none(), "to date unfinished");
    let tree = rt.accessibility_json();
    assert!(node(&tree, "cashflow/dates/error").is_none(), "no error while unfinished");
    assert!(node(&tree, "cashflow/dates/preview").is_none(), "no preview box while unfinished");
    let submit = node(&tree, "cashflow/dates/submit").expect("submit");
    assert!(has_state(submit, "disabled"), "submit disabled while unfinished");
    let all = rt.elements();
    let content_idx = all.iter().position(|e| e.path.ends_with("cashflow%2Fdates-dialog/body/#0") && !e.exiting).unwrap();
    let content_children: Vec<_> = all.iter().filter(|e| e.parent == Some(content_idx) && !e.exiting).collect();
    // Dialog content holds only the title row and the date fields row (no empty tinted box).
    assert_eq!(content_children.len(), 2, "no empty box in dialog body: {content_children:#?}");
}
