use super::*;

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap_or_else(|| panic!("{y}-{m}-{day} is a date"))
}

#[test]
fn rejects_dates_that_do_not_exist() {
    assert!(Date::new(2025, 2, 29).is_none());
    assert!(Date::new(2024, 2, 29).is_some());
    assert!(Date::new(2025, 13, 1).is_none());
    assert!(Date::new(2025, 4, 31).is_none());
}

#[test]
fn month_arithmetic_clamps_to_month_end() {
    assert_eq!(d(2025, 1, 31).add_months(1), d(2025, 2, 28));
    assert_eq!(d(2024, 1, 31).add_months(1), d(2024, 2, 29));
    assert_eq!(d(2025, 3, 31).add_months(-1), d(2025, 2, 28));
    assert_eq!(d(2025, 11, 15).add_months(3), d(2026, 2, 15));
    assert_eq!(d(2025, 1, 15).add_months(-13), d(2023, 12, 15));
    assert_eq!(d(2025, 6, 1).add_months(0), d(2025, 6, 1));
    assert_eq!(d(2025, 6, 1).add_months(480), d(2065, 6, 1));
}

#[test]
fn month_and_day_differences() {
    assert_eq!(d(2025, 1, 31).months_until(d(2025, 2, 1)), 1);
    assert_eq!(d(2025, 12, 1).months_until(d(2024, 12, 31)), -12);
    assert_eq!(d(2024, 2, 28).days_until(d(2024, 3, 1)), 2);
    assert_eq!(d(2025, 3, 1).add_days(-1), d(2025, 2, 28));
    assert_eq!(d(2025, 12, 31).add_days(1), d(2026, 1, 1));
}

#[test]
fn month_and_year_bounds() {
    assert_eq!(d(2024, 2, 10).first_of_month(), d(2024, 2, 1));
    assert_eq!(d(2024, 2, 10).last_of_month(), d(2024, 2, 29));
    assert_eq!(d(2025, 12, 10).last_of_month(), d(2025, 12, 31));
    assert_eq!(d(2025, 8, 9).first_of_year(), d(2025, 1, 1));
    assert_eq!(d(2024, 2, 29).with_year(2025), d(2025, 2, 28));
    assert_eq!(d(2025, 7, 4).with_year(2024), d(2024, 7, 4));
}

#[test]
fn ordering_and_accessors() {
    let a = d(2025, 12, 31);
    let b = d(2026, 1, 1);
    assert!(a < b);
    assert_eq!((b.year(), b.month(), b.day()), (2026, 1, 1));
    let mut v = vec![b, a, d(2025, 1, 1)];
    v.sort();
    assert_eq!(v, vec![d(2025, 1, 1), a, b]);
}

#[test]
fn iso_round_trip_and_human_formats() {
    let x = d(2026, 3, 4);
    assert_eq!(x.iso(), "2026-03-04");
    assert_eq!(Date::parse_iso("2026-03-04"), Some(x));
    assert_eq!(Date::parse_iso(" 2026-03-04 "), Some(x));
    assert_eq!("2026-03-04".parse::<Date>(), Ok(x));
    assert_eq!(Date::parse_iso("2026-3-4"), Some(x), "chrono accepts unpadded fields");
    assert_eq!(Date::parse_iso("2026-02-30"), None);
    assert_eq!(Date::parse_iso("03/04/2026"), None);
    assert_eq!(Date::parse_iso(""), None);
    assert_eq!(x.short(), "Mar 4, 2026");
    assert_eq!(x.month_year(), "Mar 2026");
    assert_eq!(x.month_long(), "March");
    assert_eq!(month_short(12), "Dec");
}

#[test]
fn serializes_as_iso_string() {
    let x = d(2026, 11, 9);
    assert_eq!(serde_json::to_string(&x).ok().as_deref(), Some("\"2026-11-09\""));
    assert_eq!(serde_json::from_str::<Date>("\"2026-11-09\"").ok(), Some(x));
    assert!(serde_json::from_str::<Date>("\"2026-11-31\"").is_err());
    assert!(serde_json::from_str::<Date>("20261109").is_err());
}

#[test]
fn today_is_a_real_date() {
    let t = Date::today();
    assert!(t.year() >= 2024);
    assert_eq!(Date::parse_iso(&t.iso()), Some(t));
}
