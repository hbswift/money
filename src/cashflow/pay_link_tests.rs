//! Headless UI and persistence tests for Pay-linked income schedules (Part 2).

use crate::app::{App, Route};
use crate::cashflow::View;
use crate::model::household::household;
use crate::model::pay::Frequency;
use crate::model::schedules::{Cadence, PayLink, PayLinkStatus, ScheduleInput};
use crate::model::{Date, Money};
use crate::testutil::{TempDir, focused_key, frames, has_state, node, runtime, saved, shows_text, store};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

#[test]
fn fill_from_pay_links_schedule_and_edit_shows_bar_and_unlink() {
    let dir = TempDir::new("pay-link-roundtrip");
    let today = day(2026, 11, 20);
    let data = household();
    let alex_id = data.pay.people[0].id;
    let sam_id = data.pay.people[1].id;

    let mut app = App::new(data, Some(store(&dir.0)), today);
    app.route = Route::CashFlow;
    app.cashflow.view = View::Schedules;
    let mut rt = runtime(app);
    frames(&mut rt, 2);

    // 1. Start from Pay (Alex) -> opens New schedule with Alex filled and linked.
    rt.click(&format!("cashflow/schedules/from-pay-{alex_id}"));
    frames(&mut rt, 2);
    assert!(rt.state.cashflow.schedule_form.is_some());
    assert_eq!(
        rt.state.cashflow.schedule_form.as_ref().unwrap().pay_link,
        Some(PayLink {
            person: alex_id,
            amount: Money::from_cents(268_667),
            frequency: Frequency::EveryTwoWeeks,
        })
    );
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Linked to Alex in Pay."));

    // Typing a custom amount over Alex's Pay figure KEEPS the link (comparison is against Pay).
    rt.update(|s, _| {
        if let Some(f) = s.cashflow.schedule_form.as_mut() {
            f.amount.set_text("2650");
            f.first_date = crate::ui::DateDraft::new(day(2026, 12, 4));
        }
    });
    rt.click("cashflow/schedule/submit");
    frames(&mut rt, 2);
    assert!(rt.state.cashflow.schedule_form.is_none());
    assert_eq!(rt.state.data.income_schedules.len(), 1);
    let sid = rt.state.data.income_schedules[0].id;
    assert_eq!(rt.state.data.income_schedules[0].amount, Money::from_units(2_650));
    assert_eq!(
        rt.state.data.income_schedules[0].pay_link,
        Some(PayLink {
            person: alex_id,
            amount: Money::from_cents(268_667),
            frequency: Frequency::EveryTwoWeeks,
        })
    );

    // 2. Round-trip to disk preserves pay_link at LEVEL 7.
    rt.state.flush();
    let on_disk = saved(&dir.0, "Home");
    assert_eq!(on_disk.level, crate::model::LEVEL);
    assert_eq!(on_disk.income_schedules[0].pay_link, rt.state.data.income_schedules[0].pay_link);

    // 3. Edit schedule ALSO shows the Fill from Pay bar and Unlink button.
    rt.click(&format!("cashflow/schedules/row-{sid}"));
    frames(&mut rt, 2);
    let edit_tree = rt.accessibility_json();
    assert!(node(&edit_tree, &format!("cashflow/schedule/pay-{alex_id}")).is_some());
    assert!(node(&edit_tree, &format!("cashflow/schedule/pay-{sam_id}")).is_some());
    assert!(node(&edit_tree, "cashflow/schedule/unlink").is_some());
    assert!(shows_text(&edit_tree, "Linked to Alex in Pay."));

    // Clicking Unlink clears the draft link only; Cancel leaves the saved link intact!
    rt.click("cashflow/schedule/unlink");
    frames(&mut rt, 2);
    assert_eq!(rt.state.cashflow.schedule_form.as_ref().unwrap().pay_link, None);
    rt.click("cashflow/schedule/cancel");
    frames(&mut rt, 2);
    assert!(rt.state.data.income_schedules[0].pay_link.is_some(), "Cancel must not save unlink");

    // Re-open Edit, click Unlink, and Save -> link is cleared.
    rt.click(&format!("cashflow/schedules/row-{sid}"));
    frames(&mut rt, 2);
    rt.click("cashflow/schedule/unlink");
    frames(&mut rt, 2);
    rt.click("cashflow/schedule/submit");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.income_schedules[0].pay_link, None);
}

#[test]
fn pay_change_shows_quiet_row_notice_and_opens_edit_ready_to_fill_without_auto_updating() {
    let today = day(2026, 11, 20);
    let mut data = household();
    let alex_id = data.pay.people[0].id;
    let initial_link = data.pay_link_for(alex_id, today).unwrap();
    let (sid, _) = data.create_income_schedule(
        ScheduleInput {
            source: "Alex".into(),
            amount: initial_link.amount,
            cadence: Cadence::EveryTwoWeeks,
            first_date: day(2026, 12, 4),
            end_date: None,
            pay_link: Some(initial_link),
        },
        today,
        false,
        false,
    );

    // Raise Alex's salary in Pay: schedule's own amount MUST NOT change automatically!
    data.person_mut(alex_id).unwrap().set_salary(today, Money::from_units(125_000));
    let new_take_home = data.payday_take_home(data.person(alex_id).unwrap(), today).unwrap();
    assert_ne!(new_take_home, initial_link.amount);
    assert_eq!(data.income_schedule(sid).unwrap().amount, initial_link.amount);

    // Next 12 months keeps reading the schedule's own amount, not Pay's new amount.
    let f = data.forecast_next_12_months(today, None).unwrap();
    assert_eq!(f.months[0].income, initial_link.amount + initial_link.amount);

    let mut app = App::scene(data, Route::CashFlow);
    app.cashflow.view = View::Schedules;
    let mut rt = runtime(app);
    frames(&mut rt, 2);

    // Row shows the quiet notice naming the new figure and the Update… button.
    let tree = rt.accessibility_json();
    let expected_row_notice = format!("Pay is now {}", new_take_home.format("$"));
    assert!(shows_text(&tree, &expected_row_notice), "row notice missing: {expected_row_notice}");
    assert!(node(&tree, &format!("cashflow/schedules/pay-update-{sid}")).is_some());

    // Pressing Update… opens Edit schedule ready to fill (focusing Alex's Fill from Pay button),
    // WITHOUT silently changing the draft or saved schedule amount.
    rt.click(&format!("cashflow/schedules/pay-update-{sid}"));
    frames(&mut rt, 2);
    assert_eq!(focused_key(&rt).as_deref(), Some(format!("cashflow/schedule/pay-{alex_id}").as_str()));
    assert_eq!(rt.state.data.income_schedule(sid).unwrap().amount, initial_link.amount);
    let edit_tree = rt.accessibility_json();
    assert!(shows_text(&edit_tree, &format!("Alex\u{2019}s pay is now {}", new_take_home.format("$"))));

    // Clicking Alex's Fill from Pay button updates the draft and clears the warning; Save commits.
    rt.click(&format!("cashflow/schedule/pay-{alex_id}"));
    frames(&mut rt, 2);
    let after_fill = rt.accessibility_json();
    assert!(shows_text(&after_fill, "Linked to Alex in Pay."));
    assert_eq!(rt.state.data.income_schedule(sid).unwrap().amount, initial_link.amount, "unsaved until Save");
    rt.click("cashflow/schedule/submit");
    frames(&mut rt, 2);
    assert_eq!(rt.state.data.income_schedule(sid).unwrap().amount, new_take_home);
    assert_eq!(
        rt.state.data.schedule_pay_status(rt.state.data.income_schedule(sid).unwrap(), today),
        Some(PayLinkStatus::Current { person: alex_id, person_name: "Alex".into() })
    );
    let final_tree = rt.accessibility_json();
    assert!(node(&final_tree, &format!("cashflow/schedules/pay-update-{sid}")).is_none());
}

#[test]
fn read_only_newer_book_shows_pay_notice_with_update_button_disabled() {
    let today = day(2026, 11, 20);
    let mut data = household();
    let alex_id = data.pay.people[0].id;
    let initial_link = data.pay_link_for(alex_id, today).unwrap();
    let sid = data.add_income_schedule(ScheduleInput {
        source: "Alex".into(),
        amount: initial_link.amount,
        cadence: Cadence::EveryTwoWeeks,
        first_date: day(2026, 12, 4),
        end_date: None,
        pay_link: Some(initial_link),
    });
    data.person_mut(alex_id).unwrap().set_salary(today, Money::from_units(125_000));
    let new_take_home = data.payday_take_home(data.person(alex_id).unwrap(), today).unwrap();
    data.level = crate::model::LEVEL + 1;

    let mut app = App::scene(data, Route::CashFlow);
    app.cashflow.view = View::Schedules;
    let mut rt = runtime(app);
    frames(&mut rt, 2);

    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, &format!("Pay is now {}", new_take_home.format("$"))));
    let update_node = node(&tree, &format!("cashflow/schedules/pay-update-{sid}")).expect("Update… shown");
    assert!(has_state(update_node, "disabled"), "{update_node}");
    // Clicking the disabled button does not open Edit schedule.
    rt.click(&format!("cashflow/schedules/pay-update-{sid}"));
    frames(&mut rt, 2);
    assert!(rt.state.cashflow.schedule_form.is_none());
}

#[test]
fn deleting_linked_person_in_pay_unlinks_schedule_cleanly() {
    let today = day(2026, 11, 20);
    let mut data = household();
    let alex_id = data.pay.people[0].id;
    let link = data.pay_link_for(alex_id, today).unwrap();
    let sid = data.add_income_schedule(ScheduleInput {
        source: "Alex".into(),
        amount: link.amount,
        cadence: Cadence::EveryTwoWeeks,
        first_date: day(2026, 12, 4),
        end_date: None,
        pay_link: Some(link),
    });

    let mut app = App::scene(data, Route::Pay);
    app.pay.delete_person = Some(alex_id);
    let mut rt = runtime(app);
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Schedules filled from their pay stay, unlinked."));
    rt.click("pay/delete-person/confirm");
    frames(&mut rt, 2);
    assert!(rt.state.data.person(alex_id).is_none());
    let sc = rt.state.data.income_schedule(sid).unwrap();
    assert_eq!(sc.pay_link, None);
    assert_eq!(sc.amount, link.amount);
}
