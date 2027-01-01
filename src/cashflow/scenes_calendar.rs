//! Scenes for Cash flow › Calendar (issue #23).

use crate::app::{App, Route, Scene};
use crate::cashflow::View;
use crate::model::cashflow_calendar::CalendarFilter;
use crate::model::expenses::BillInput;
use crate::model::household::household;
use crate::model::reminders::Reminder;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{Data, Date, Money, ReminderId};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn with_both(today: Date) -> Data {
    let mut d = household();
    d.create_income_schedule(
        ScheduleInput {
            source: "Alex".into(),
            amount: Money::from_cents(268_667),
            cadence: Cadence::EveryTwoWeeks,
            first_date: today,
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    d.create_income_schedule(
        ScheduleInput {
            source: "Sam".into(),
            amount: Money::from_cents(397_494),
            cadence: Cadence::Monthly { last_day: true },
            first_date: on(2026, 11, 30),
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    d
}

fn open_cal(s: &mut App, data: Data, year: i32, month: u32, selected: Option<Date>) {
    *s = App::scene(data, Route::CashFlow);
    s.cashflow.view = View::Calendar;
    s.set_calendar_month(year, month, selected);
}

pub const SCENES: &[Scene] = &[
    // Default Calendar mockup scene: Home in Dec 2026 with Dec 4 selected ($9,348.28 / $3,699.08, 9 entries).
    ("cashflow-calendar", |s| {
        open_cal(s, with_both(on(2026, 11, 20)), 2026, 12, Some(on(2026, 12, 4)));
    }),
    // Current month (Nov 2026): mixed recorded + upcoming income & bills + overdue Municipal Water.
    ("cashflow-calendar-november", |s| {
        open_cal(s, with_both(on(2026, 11, 20)), 2026, 11, Some(on(2026, 11, 20)));
    }),
    // Wholly past month (Oct 2026): Recorded bills wording.
    ("cashflow-calendar-past", |s| {
        open_cal(s, with_both(on(2026, 11, 20)), 2026, 10, Some(on(2026, 10, 5)));
    }),
    // Reminder with no prior bill (unknown amount excluded from total, counted in words).
    ("cashflow-calendar-unknown", |s| {
        let mut d = with_both(on(2026, 11, 20));
        let cat = d.categories[0].id;
        let rid = ReminderId(d.new_id());
        d.reminders.push(Reminder {
            id: rid,
            payee: "Neighborhood Gym".into(),
            category: cat,
            debt: None,
            seed: None,
            every: 1,
            anchor: on(2026, 12, 22),
            paused: false,
            fill_amount: true,
            resolved: Vec::new(),
            earlier: Vec::new(),
        });
        open_cal(s, d, 2026, 12, Some(on(2026, 12, 22)));
    }),
    // Busy day (4 entries on Dec 5 -> "+N more" in cell) + daily income (31+ entries virtualized).
    ("cashflow-calendar-busy", |s| {
        let mut d = with_both(on(2026, 11, 20));
        let cat = d.categories[0].id;
        for (payee, cents) in [("Home Insurance", 18_500), ("Property Tax Escrow", 42_000), ("Solar Lease", 12_900)] {
            let bid = d.add_bill(BillInput {
                date: on(2026, 11, 5),
                category: cat,
                amount: Money::from_cents(cents),
                payee: payee.into(),
                note: String::new(),
                tags: Vec::new(),
                debt: None, splits: Vec::new()
            });
            let rid = ReminderId(d.new_id());
            d.reminders.push(Reminder {
                id: rid,
                payee: payee.into(),
                category: cat,
                debt: None,
                seed: Some(bid),
                every: 1,
                anchor: on(2026, 12, 5),
                paused: false,
                fill_amount: true,
                resolved: Vec::new(),
                earlier: Vec::new(),
            });
        }
        d.add_income_schedule(ScheduleInput {
            source: "Daily Delivery".into(),
            amount: Money::from_cents(8_500),
            cadence: Cadence::Daily,
            first_date: on(2026, 12, 1),
            end_date: None,
            pay_link: None,
        });
        open_cal(s, d, 2026, 12, Some(on(2026, 12, 5)));
    }),
    // Long payee/source names and large CHF amounts to verify zero cell clipping or overflow.
    ("cashflow-calendar-long", |s| {
        let mut d = Data::new_file();
        if let Some(chf) = crate::model::currency::CURRENCIES.iter().find(|c| c.code == "CHF") {
            d.set_currency(chf);
        }
        d.add_income_schedule(ScheduleInput {
            source: "International Consulting & Advisory Holdings AG Payroll".into(),
            amount: Money::from_cents(125_000_000),
            cadence: Cadence::Monthly { last_day: false },
            first_date: on(2026, 12, 4),
            end_date: None,
            pay_link: None,
        });
        let cat = d.categories[0].id;
        let bid = d.add_bill(BillInput {
            date: on(2026, 11, 5),
            category: cat,
            amount: Money::from_cents(48_500_000),
            payee: "Zurich Metropolitan Residential Property Management Association".into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
        let rid = ReminderId(d.new_id());
        d.reminders.push(Reminder {
            id: rid,
            payee: "Zurich Metropolitan Residential Property Management Association".into(),
            category: cat,
            debt: None,
            seed: Some(bid),
            every: 1,
            anchor: on(2026, 12, 5),
            paused: false,
            fill_amount: true,
            resolved: Vec::new(),
            earlier: Vec::new(),
        });
        open_cal(s, d, 2026, 12, Some(on(2026, 12, 5)));
    }),
    // Filtered to Bills only.
    ("cashflow-calendar-bills", |s| {
        open_cal(s, with_both(on(2026, 11, 20)), 2026, 12, Some(on(2026, 12, 5)));
        s.set_calendar_filter(CalendarFilter::Bills);
    }),
    // Empty book (no schedules or reminders yet).
    ("cashflow-calendar-empty", |s| {
        open_cal(s, Data::new_file(), 2026, 11, None);
    }),
    // Book with schedules/reminders viewing a blank month with 0 entries.
    ("cashflow-calendar-empty-month", |s| {
        open_cal(s, with_both(on(2026, 11, 20)), 2024, 1, None);
    }),
    // Read-only newer Money book: no editing actions, overdue schedule shown safely.
    ("cashflow-calendar-newer", |s| {
        let mut d = household();
        let today = on(2026, 11, 20);
        d.add_income_schedule(ScheduleInput {
            source: "Alex".into(),
            amount: Money::from_cents(268_667),
            cadence: Cadence::EveryTwoWeeks,
            first_date: today,
            end_date: None,
            pay_link: None,
        });
        d.add_income_schedule(ScheduleInput {
            source: "Sam".into(),
            amount: Money::from_cents(397_494),
            cadence: Cadence::Monthly { last_day: true },
            first_date: on(2026, 11, 30),
            end_date: None,
            pay_link: None,
        });
        d.level = crate::model::LEVEL + 1;
        open_cal(s, d, 2026, 11, Some(on(2026, 11, 20)));
    }),
    // Leap-year February 2028 (29 days) and 6-row month (Aug 2026).
    ("cashflow-calendar-leap", |s| {
        open_cal(s, with_both(on(2026, 11, 20)), 2028, 2, Some(on(2028, 2, 29)));
    }),
];
