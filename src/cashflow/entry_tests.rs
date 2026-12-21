//! Keyboard entry and recent income choices after Mac build 317.

use crate::app::{App, Route};
use crate::model::{Data, Date, Money};
use crate::testutil::{frames, press, runtime, type_text};
use rune::{Key, KeyEvent, Mods};

fn day(year: i32, month: u32, day: u32) -> Date {
    Date::new(year, month, day).unwrap()
}

/// E-02: returning in a date segment validates, records once and closes. Command-Return
/// does the same validation and starts another entry.
#[test]
fn receipt_dates_submit_from_the_keyboard() {
    for navigation in [false, true] {
        let dir = crate::testutil::TempDir::new("receipt-entry");
        let mut app = App::new(Data::new_file(), Some(crate::testutil::store(&dir.0)), crate::model::demo::today());
        app.navigate(Route::CashFlow);
        app.cashflow.view = crate::cashflow::View::Income;
        let mut rt = runtime(app);
        rt.set_full_keyboard_access(navigation);
        rt.frame(0.0);
        rt.key(KeyEvent { key: Key::Command('i'), mods: Mods::CMD });
        frames(&mut rt, 25);
        for (i, date) in ["01152026", "02132026"].into_iter().enumerate() {
            type_text(&mut rt, "4000");
            press(&mut rt, Key::Tab);
            if i == 0 {
                type_text(&mut rt, "Employer");
            }
            press(&mut rt, Key::Tab);
            press(&mut rt, Key::Backspace);
            press(&mut rt, Key::Enter);
            assert!(rt.state.cashflow.form.as_ref().unwrap().date.error.is_some());
            assert_eq!(rt.state.data.receipts.len(), i);
            type_text(&mut rt, date);
            rt.key(KeyEvent { key: Key::Enter, mods: if i == 0 { Mods::CMD } else { Mods::NONE } });
            frames(&mut rt, 25);
            assert_eq!(rt.state.data.receipts.len(), i + 1);
            let r = rt.state.data.receipts.last().unwrap();
            assert_eq!(r.date, [day(2026, 1, 15), day(2026, 2, 13)][i]);
            assert_eq!(r.amount, Money::from_units(4_000));
            assert_eq!(r.source, "Employer");
        }
        assert!(rt.state.cashflow.form.is_none());
        assert_eq!(rt.state.cashflow.view, crate::cashflow::View::Income);
        rt.state.flush();
        assert_eq!(crate::testutil::saved(&dir.0, "Home").receipts, rt.state.data.receipts);
    }
}

#[test]
fn recent_income_with_different_notes_offers_distinct_choices() {
    let mut app = App::scene(Data::new_file(), Route::CashFlow);
    app.cashflow.view = crate::cashflow::View::Income;
    for note in ["", "QA pay"] {
        app.data.add_receipt(crate::model::income::ReceiptInput {
            date: day(2026, 2, 13), amount: Money::from_units(4_000), source: "Employer".into(), note: note.into(),
        });
    }
    let mut rt = runtime(app);
    frames(&mut rt, 2);
    let ids: Vec<_> = rt.state.data.recent_receipts().iter().map(|r| r.id).collect();
    let tree = rt.accessibility_json();
    for (id, expected) in ids.iter().zip(["Note “QA pay”", "No note"]) {
        let key = format!("cashflow/recent-{id}");
        let chip = crate::testutil::node(&tree, &key).unwrap();
        assert!(crate::testutil::shows_text(chip, expected), "{chip}");
    }
    rt.click(&format!("cashflow/recent-{}", ids[0]));
    frames(&mut rt, 3);
    let f = rt.state.cashflow.form.as_ref().unwrap();
    assert_eq!(f.note.value(), "QA pay");
    assert_eq!(f.date.date(), Some(rt.state.today));
}

#[test]
fn a_linked_bill_without_income_is_counted_once_and_explained() {
    let mut app = App::scene(crate::model::household::household(), Route::CashFlow);
    app.data.receipts.retain(|r| r.date.month() != 3);
    let month = day(2026, 3, 1);
    let span = crate::model::expenses::Period { from: month, to: month.last_of_month() };
    app.cashflow.month = Some(month);
    let f = app.data.flow(span);
    assert!(f.linked_bills > 0);
    assert_eq!((f.kept(), f.rate_tenths()), (None, None));
    let mut rt = runtime(app);
    frames(&mut rt, 2);
    assert!(crate::testutil::shows_text(&rt.accessibility_json(), "No income recorded for these dates."));
    rt.update(|s, _| {
        s.data.add_receipt(crate::model::income::ReceiptInput {
            date: month, amount: Money::from_units(4_000), source: "Employer".into(), note: String::new(),
        });
    });
    frames(&mut rt, 2);
    let after = rt.state.data.flow(span);
    assert_eq!(after.kept(), Some(Money::from_units(4_000) - f.spent));
    assert!(!crate::testutil::shows_text(&rt.accessibility_json(), "No income recorded for these dates."));
}
