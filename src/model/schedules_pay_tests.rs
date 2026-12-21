use crate::model::pay::Frequency;
use crate::model::schedules::{Cadence, PayLink, PayLinkStatus, ScheduleInput};
use crate::model::{Date, Money, PersonId, household};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

#[test]
fn pay_link_matches_until_salary_or_frequency_or_tax_year_changes() {
    let today = day(2026, 11, 20);
    let mut d = household::household();
    let alex_id = d.pay.people[0].id;
    let link = d.pay_link_for(alex_id, today).expect("Alex has positive take-home");
    assert_eq!(link.person, alex_id);
    assert_eq!(link.amount, Money::from_cents(268_667));
    assert_eq!(link.frequency, Frequency::EveryTwoWeeks);

    let sid = d.add_income_schedule(ScheduleInput {
        source: "Alex".into(),
        amount: Money::from_cents(260_000), // User typed a different rounded amount
        cadence: Cadence::EveryTwoWeeks,
        first_date: day(2026, 12, 4),
        end_date: None,
        pay_link: Some(link),
    });

    // Typing a different schedule amount does NOT falsely flag a Pay change: comparison is
    // against Pay's figure at fill time.
    let sc = d.income_schedule(sid).unwrap();
    assert_eq!(
        d.schedule_pay_status(sc, today),
        Some(PayLinkStatus::Current { person: alex_id, person_name: "Alex".into() })
    );
    assert!(d.schedule_pay_change(sc, today).is_none());

    // Give Alex a raise in Pay -> PayLinkStatus::Changed names the new amount.
    d.person_mut(alex_id).unwrap().set_salary(today, Money::from_units(120_000));
    let new_take_home = d.payday_take_home(d.person(alex_id).unwrap(), today).unwrap();
    assert_ne!(new_take_home, link.amount);
    let sc = d.income_schedule(sid).unwrap();
    assert_eq!(
        d.schedule_pay_change(sc, today),
        Some(PayLinkStatus::Changed {
            person: alex_id,
            person_name: "Alex".into(),
            copied_amount: Money::from_cents(268_667),
            copied_frequency: Frequency::EveryTwoWeeks,
            current_amount: Some(new_take_home),
            current_frequency: Frequency::EveryTwoWeeks,
        })
    );

    // Changing frequency also shows in Changed.
    d.person_mut(alex_id).unwrap().frequency = Frequency::Monthly;
    let monthly_take_home = d.payday_take_home(d.person(alex_id).unwrap(), today).unwrap();
    let sc = d.income_schedule(sid).unwrap();
    assert_eq!(
        d.schedule_pay_change(sc, today),
        Some(PayLinkStatus::Changed {
            person: alex_id,
            person_name: "Alex".into(),
            copied_amount: Money::from_cents(268_667),
            copied_frequency: Frequency::EveryTwoWeeks,
            current_amount: Some(monthly_take_home),
            current_frequency: Frequency::Monthly,
        })
    );
}

#[test]
fn tax_year_roll_is_detected_as_a_real_pay_change() {
    let today_2026 = day(2026, 11, 20);
    let today_2027 = day(2027, 1, 5);
    let mut d = household::household();
    let alex_id = d.pay.people[0].id;
    let link = d.pay_link_for(alex_id, today_2026).unwrap();
    let sid = d.add_income_schedule(ScheduleInput {
        source: "Alex".into(),
        amount: link.amount,
        cadence: Cadence::EveryTwoWeeks,
        first_date: day(2026, 12, 4),
        end_date: None,
        pay_link: Some(link),
    });
    let sc = d.income_schedule(sid).unwrap();
    assert!(!d.schedule_pay_status(sc, today_2026).unwrap().is_changed());
    let next_year_take_home = d.payday_take_home(d.person(alex_id).unwrap(), today_2027).unwrap();
    assert_ne!(next_year_take_home, link.amount);
    assert!(d.schedule_pay_change(sc, today_2027).is_some());
}

#[test]
fn deleted_or_missing_person_clears_or_ignores_link_without_panicking() {
    let today = day(2026, 11, 20);
    let mut d = household::household();
    let alex_id = d.pay.people[0].id;
    let link = d.pay_link_for(alex_id, today).unwrap();
    let sid = d.add_income_schedule(ScheduleInput {
        source: "Alex".into(),
        amount: link.amount,
        cadence: Cadence::EveryTwoWeeks,
        first_date: day(2026, 12, 4),
        end_date: None,
        pay_link: Some(link),
    });

    // Deleting the person removes the link cleanly while keeping the schedule.
    d.delete_person(alex_id);
    assert!(d.person(alex_id).is_none());
    let sc = d.income_schedule(sid).unwrap();
    assert_eq!(sc.pay_link, None);
    assert_eq!(d.schedule_pay_status(sc, today), None);

    // Even a dangling person id from a hand-edited file never panics and yields None.
    d.income_schedule_mut(sid).unwrap().pay_link = Some(PayLink {
        person: PersonId(999_999),
        amount: Money::from_units(1_000),
        frequency: Frequency::Monthly,
    });
    let sc = d.income_schedule(sid).unwrap();
    assert!(sc.is_valid());
    assert_eq!(d.schedule_pay_status(sc, today), None);
    assert_eq!(d.schedule_pay_change(sc, today), None);

    // Loading/normalizing a hand-edited file whose dangling pay_link.person equals next_id
    // clears the link so a subsequently added person can never silently attach to it.
    let colliding = d.next_id;
    d.income_schedule_mut(sid).unwrap().pay_link = Some(PayLink {
        person: PersonId(colliding),
        amount: Money::from_units(1_000),
        frequency: Frequency::Monthly,
    });
    let json = serde_json::to_string(&d).unwrap();
    let mut loaded: crate::model::Data = serde_json::from_str(&json).unwrap();
    loaded.normalize();
    assert_eq!(loaded.income_schedule(sid).unwrap().pay_link, None);
    let new_pid = loaded.add_person("Taylor", Frequency::Monthly, Money::from_units(90_000), today);
    assert_eq!(loaded.schedule_pay_status(loaded.income_schedule(sid).unwrap(), today), None);
    assert_ne!(loaded.income_schedule(sid).unwrap().pay_link.map(|l| l.person), Some(new_pid));
}

#[test]
fn zero_or_negative_take_home_reports_changed_with_none_amount() {
    let today = day(2026, 11, 20);
    let mut d = household::household();
    let alex_id = d.pay.people[0].id;
    let link = d.pay_link_for(alex_id, today).unwrap();
    let sid = d.add_income_schedule(ScheduleInput {
        source: "Alex".into(),
        amount: link.amount,
        cadence: Cadence::EveryTwoWeeks,
        first_date: day(2026, 12, 4),
        end_date: None,
        pay_link: Some(link),
    });
    // Zero out Alex's salary so take-home is no longer positive.
    d.person_mut(alex_id).unwrap().set_salary(today, Money::ZERO);
    let sc = d.income_schedule(sid).unwrap();
    assert_eq!(
        d.schedule_pay_change(sc, today),
        Some(PayLinkStatus::Changed {
            person: alex_id,
            person_name: "Alex".into(),
            copied_amount: link.amount,
            copied_frequency: Frequency::EveryTwoWeeks,
            current_amount: None,
            current_frequency: Frequency::EveryTwoWeeks,
        })
    );
}

#[test]
fn ended_schedule_suppresses_row_change_notice_while_status_still_reports_it() {
    let today = day(2026, 11, 20);
    let mut d = household::household();
    let alex_id = d.pay.people[0].id;
    let link = d.pay_link_for(alex_id, today).unwrap();
    let sid = d.add_income_schedule(ScheduleInput {
        source: "Alex".into(),
        amount: link.amount,
        cadence: Cadence::EveryTwoWeeks,
        first_date: day(2026, 11, 1),
        end_date: Some(day(2026, 11, 15)),
        pay_link: Some(link),
    });
    d.person_mut(alex_id).unwrap().set_salary(today, Money::from_units(130_000));
    let sc = d.income_schedule(sid).unwrap();
    assert!(d.schedule_pay_status(sc, today).unwrap().is_changed());
    assert!(d.schedule_pay_change(sc, today).is_none());
}
