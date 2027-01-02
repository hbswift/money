//! Life events' form: its months, keys and what it opens with, clicked and typed in the real app.

use rune::Key;

use super::life_form::End;
use super::life_tests::{click, event_id, focus, open, scene, shows};
use crate::app::{App, Route};
use crate::model::household::{household, with_life_events};
use crate::model::life_events::When;
use crate::model::{AccountCategory, Balance, Data, Date, Money};
use crate::testutil::{focused_key, frames, press, type_text};

#[test]
fn escape_closes_the_month_before_the_form() {
    let mut rt = scene(with_life_events(household()));
    let id = event_id(&rt, "Renovate the kitchen");
    click(&mut rt, &format!("projections/life/event-{id}"));
    frames(&mut rt, 30);
    type_text(&mut rt, " and bath");
    rt.click("projections/life/first/month");
    frames(&mut rt, 30);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    let form = rt.state.projections.life.form.as_ref().expect("the form stays open");
    assert!(form.month.is_none());
    assert!(form.name.edit.text.contains("and bath"), "what was typed stays: {}", form.name.edit.text);
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert!(rt.state.projections.life.form.is_none());
    assert_eq!(rt.state.data.life_event(id).unwrap().name, "Renovate the kitchen");
}

#[test]
fn a_month_is_picked_with_return_and_the_form_stays() {
    let mut rt = scene(with_life_events(household()));
    let id = event_id(&rt, "Take six months off");
    click(&mut rt, &format!("projections/life/event-{id}"));
    frames(&mut rt, 30);
    focus(&mut rt, "projections/life/first/month");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    for key in ["projections/life/first/month-3", "projections/life/first/year-less", "projections/life/first/month-done"] {
        focus(&mut rt, key);
        press(&mut rt, Key::Enter);
        frames(&mut rt, 30);
        assert!(rt.state.projections.life.form.is_some(), "Return on {key} leaves the form open");
    }
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().first, Some((2030, 3)));
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/life/first/month"), "focus goes back to the field");

    // At the first year offered the arrow goes off, and the other one has the focus.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    focus(&mut rt, "projections/life/first/year-less");
    for _ in 0..4 {
        press(&mut rt, Key::Enter);
        frames(&mut rt, 3);
    }
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().month, Some((End::First, (2026, 3))));
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/life/first/year-more"));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);

    // Tab can come round to the field too, where Return closes the popover.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    focus(&mut rt, "projections/life/first/month");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().month, None);
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/life/first/month"));

    // Tab can leave the popover. Return in the form then goes back to it and saves nothing.
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    focus(&mut rt, "projections/life/first/month-9");
    press(&mut rt, Key::Enter);
    focus(&mut rt, "projections/life/name");
    press(&mut rt, Key::Enter);
    frames(&mut rt, 30);
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().month, Some((End::First, (2030, 9))));
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/life/first/month-done"));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().first, Some((2030, 3)), "Escape leaves the month as it was");
    assert_eq!(focused_key(&rt).as_deref(), Some("projections/life/first/month"));
    press(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.life_event(id).unwrap().when, When::Between { first: (2031, 7), last: (2031, 12) });
}

#[test]
fn a_month_no_calendar_has_can_be_put_right() {
    let mut d = with_life_events(household());
    d.life_events[0].when = When::Once((i32::MAX, 5));
    let id = d.life_events[0].id;
    let mut rt = scene(d);
    assert!(shows(&rt, "Its months or its amount can\u{2019}t be used."));
    click(&mut rt, &format!("projections/life/event-{id}"));
    frames(&mut rt, 30);
    rt.click("projections/life/form/submit");
    frames(&mut rt, 3);
    assert!(rt.state.projections.life.form.is_some(), "it asks for the month");
    rt.click("projections/life/first/month");
    frames(&mut rt, 30);
    rt.click("projections/life/first/month-done");
    frames(&mut rt, 30);
    rt.click("projections/life/form/submit");
    frames(&mut rt, 30);
    assert_eq!(rt.state.data.life_event(id).unwrap().when, When::Once((2026, 12)), "the month offered is one that can be saved");

    // A last month that isn't one opens on the first.
    rt.update(move |s, _| s.edit(|d| d.life_events.iter_mut().filter(|e| e.id == id).for_each(|e| e.when = When::Between { first: (2028, 5), last: (2028, 13) })));
    rt.update(move |s, _| s.open_event_form(Some(id)));
    frames(&mut rt, 30);
    rt.click("projections/life/last/month");
    frames(&mut rt, 30);
    assert_eq!(rt.state.projections.life.form.as_ref().unwrap().month, Some((End::Last, (2028, 5))));
}

#[test]
fn the_form_hides_the_amount_it_opens_with() {
    let mut app = App::scene(with_life_events(household()), Route::Projections);
    app.hide_amounts = true;
    app.open_event_form(app.data.life_events.first().map(|e| e.id));
    let rt = open(app);
    assert!(rt.state.projections.life.form.is_some());
    assert!(!shows(&rt, "20,000") && !shows(&rt, "20000"));
    assert!(rt.elements().iter().all(|e| e.text.as_deref().is_none_or(|t| !t.contains("20,000") && !t.contains("20000"))));
}

#[test]
fn a_new_event_starts_after_both_today_and_the_latest_snapshot() {
    let mut d = Data::new_file();
    let a = d.add_account("Savings", AccountCategory::Cash);
    let on = |y, m, day| Date::new(y, m, day).unwrap();
    d.upsert_snapshot(on(2026, 3, 31), "", vec![Balance { account: a, amount: Money::from_units(9), by: Default::default() }]);
    let mut app = App::scene(d, Route::Projections);
    app.today = on(2026, 11, 20);
    app.open_event_form(None);
    assert_eq!(app.projections.life.form.as_ref().unwrap().first, Some((2026, 12)));
    app.today = on(2026, 2, 1);
    app.open_event_form(None);
    assert_eq!(app.projections.life.form.as_ref().unwrap().first, Some((2026, 4)));
    app.today = on(2070, 2, 1);
    app.open_event_form(None);
    assert_eq!(app.projections.life.form.as_ref().unwrap().first, Some((2066, 3)), "the last month there is");
}
