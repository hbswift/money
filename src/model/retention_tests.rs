use chrono::{NaiveDate, NaiveDateTime};

use super::*;

fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d).and_then(|d| d.and_hms_opt(h, min, 0)).unwrap()
}

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

#[test]
fn the_designs_eight_copies_are_six_daily_and_two_monthly() {
    let copies = [
        at(2026, 11, 20, 9, 0),
        at(2026, 11, 19, 19, 15),
        at(2026, 11, 16, 18, 40),
        at(2026, 11, 12, 8, 5),
        at(2026, 11, 3, 9, 20),
        at(2026, 10, 31, 16, 10),
        at(2026, 9, 30, 18, 32),
        at(2026, 8, 31, 19, 46),
    ];
    let kept = sort_out(&copies, day(2026, 11, 20));
    use Kept::*;
    assert_eq!(kept, vec![Some(Daily), Some(Daily), Some(Daily), Some(Daily), Some(Daily), Some(Daily), Some(Monthly), Some(Monthly)]);
}

#[test]
fn the_window_is_ages_zero_to_twenty_nine() {
    let today = day(2026, 11, 20);
    // Oct 22 is 29 days back, Oct 21 is 30.
    let kept = sort_out(&[at(2026, 10, 22, 12, 0), at(2026, 10, 21, 12, 0)], today);
    assert_eq!(kept, vec![Some(Kept::Daily), Some(Kept::Monthly)]);
}

#[test]
fn only_the_latest_copy_of_a_month_outside_the_window_stays() {
    let today = day(2026, 11, 20);
    let copies = [at(2026, 9, 2, 8, 0), at(2026, 9, 30, 8, 0), at(2026, 9, 15, 8, 0)];
    assert_eq!(sort_out(&copies, today), vec![None, Some(Kept::Monthly), None]);
}

#[test]
fn a_bucket_next_to_the_window_keeps_only_its_older_days() {
    // Today Nov 20: Oct 22 on is the window; October's bucket is Oct 1 to Oct 21.
    let today = day(2026, 11, 20);
    let copies = [at(2026, 10, 25, 8, 0), at(2026, 10, 20, 8, 0), at(2026, 10, 3, 8, 0)];
    assert_eq!(sort_out(&copies, today), vec![Some(Kept::Daily), Some(Kept::Monthly), None]);
}

#[test]
fn twelve_months_and_no_more() {
    let today = day(2026, 11, 20);
    // The buckets are Oct 2026 back to Nov 2025.
    let copies = [at(2025, 11, 30, 8, 0), at(2025, 10, 31, 8, 0)];
    assert_eq!(sort_out(&copies, today), vec![Some(Kept::Monthly), None]);
}

#[test]
fn a_copy_from_after_today_is_kept() {
    assert_eq!(sort_out(&[at(2026, 12, 25, 8, 0)], day(2026, 11, 20)), vec![Some(Kept::Daily)]);
}

#[test]
fn a_deleted_book_keeps_its_copies_sixty_days() {
    let deleted = day(2026, 11, 4);
    assert_eq!(deadline(deleted), day(2027, 1, 3));
    assert!(!expired(deleted, day(2027, 1, 2)));
    assert!(expired(deleted, day(2027, 1, 3)));
    assert_eq!(deadline(day(2026, 11, 20)), day(2027, 1, 19));
}

#[test]
fn days_are_counted_across_a_leap_day() {
    let today = day(2028, 3, 30);
    // Mar 1 is 29 days back in a leap year (Feb has 29 days): still in the window.
    assert_eq!(sort_out(&[at(2028, 3, 1, 8, 0)], today), vec![Some(Kept::Daily)]);
    assert_eq!(sort_out(&[at(2028, 2, 29, 8, 0)], today), vec![Some(Kept::Monthly)]);
}

#[test]
fn a_books_newest_copy_stays_however_old_it_is() {
    let t = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).and_then(|d| d.and_hms_opt(9, 0, 0)).unwrap_or_else(|| panic!("date"));
    let copies = [t(2024, 3, 1), t(2024, 6, 1), t(2024, 9, 1)];
    // Two years later every copy is past the twelfth month: only the newest stays.
    let today = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap_or_else(|| panic!("date"));
    assert_eq!(sort_out(&copies, today), [None, None, Some(Kept::Monthly)]);
    // A clock set far ahead: the same.
    let far = NaiveDate::from_ymd_opt(2090, 1, 1).unwrap_or_else(|| panic!("date"));
    assert_eq!(sort_out(&copies, far), [None, None, Some(Kept::Monthly)]);
}
