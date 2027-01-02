use super::*;
use crate::model::csv_import::{AccountLayout, BuiltinLayout, FileInput, ParsedRow, ReviewAction, SourceKind, StatementKind};
use crate::model::expenses::BillInput;
use crate::model::household::{bill_on, household, with_goals, with_paid_in, without_bills};
use crate::model::income::ReceiptInput;
use crate::model::reminders::Reminder;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::schedules_due::PendingResolution;
use crate::model::subscriptions::{Stage, Step};
use crate::model::{AccountCategory, Balance, BillId, demo, loans};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

const OCT: (i32, u32, u32) = (2026, 10, 1);

fn october() -> Date {
    on(OCT.0, OCT.1, OCT.2)
}

fn full() -> Data {
    with_goals(with_paid_in(household()))
}

fn bill(d: &mut Data, date: Date, c: i64, payee: &str) -> BillId {
    let category = d.categories[0].id;
    d.add_bill(BillInput { date, category, amount: cents(c), payee: payee.into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() })
}

fn reminder(d: &mut Data, payee: &str, anchor: Date, every: u8) -> ReminderId {
    let (id, category) = (ReminderId(d.new_id()), d.categories[0].id);
    d.reminders.push(Reminder { id, payee: payee.into(), category, debt: None, seed: None, every, anchor, paused: false, fill_amount: true, resolved: Vec::new(), earlier: Vec::new() });
    id
}

/// One cash account with a balance on each date.
fn recorded(dates: &[Date]) -> Data {
    let mut d = Data::new_file();
    let a = d.add_account("Checking", AccountCategory::Cash);
    for (i, date) in dates.iter().enumerate() {
        d.upsert_snapshot(*date, "", vec![Balance { account: a, amount: cents(100_000 + 1_000 * i as i64), by: Default::default() }]);
    }
    d
}

fn bills(r: &MonthReview) -> (usize, usize, usize, Standing) {
    r.items.iter().find_map(|i| match i {
        Item::Bills { open, answered, skipped, .. } => Some((open.len(), *answered, *skipped, i.standing())),
        _ => None,
    }).unwrap()
}

fn balances(r: &MonthReview) -> (&Balances, Standing) {
    r.items.iter().find_map(|i| match i { Item::Balances(b) => Some((b, i.standing())), _ => None }).unwrap()
}

/// The dates of the change.
fn between(r: &MonthReview) -> Option<(Date, Date)> {
    match &r.worth {
        Worth::Between(change) => Some((change.from_date, change.to_date)),
        Worth::Unknown { .. } => None,
    }
}

#[test]
fn the_households_october() {
    let d = full();
    let r = d.month_review(october(), demo::today());
    assert!(r.over && !r.gap && !r.logged_only);
    assert_eq!(r.period, Period { from: october(), to: on(2026, 10, 31) });
    assert_eq!((r.flow.income.cents(), r.flow.receipts), (1_005_145, 3));
    assert_eq!((r.flow.spent.cents(), r.flow.bills), (502_930, 20));
    assert_eq!((r.kept(), r.rate_tenths()), (Some(cents(502_215)), Some(500)));
    let Worth::Between(change) = &r.worth else { panic!("{:?}", r.worth) };
    assert_eq!((change.from_date, change.to_date), (october(), on(2026, 11, 1)));
    assert_eq!((change.change.cents(), change.net_paid.cents(), change.growth_total.cents()), (-351_731, 428_313, -780_044));
    assert_eq!(bills(&r), (0, 3, 0, Standing::Settled));
    assert!(r.items.contains(&Item::Loans { gaps: Vec::new(), paid: 3, notes: Vec::new() }));
    let income = Item::Income { sources: vec![("Alex".into(), 2), ("Sam".into(), 1)], held: Vec::new(), unrecorded: 0, scheduled: false };
    assert!(r.items.contains(&income), "{:?}", r.items);
    assert_eq!(income.standing(), Standing::Look, "typed by hand: nothing says it is all of it");
    assert!(matches!(balances(&r), (Balances::Recorded { accounts: 11, missing: 0, .. }, Standing::Settled)));
    let spending = r.items.iter().find_map(|i| match i { Item::Spending { before, year_ago } => Some((*before, *year_ago)), _ => None }).unwrap();
    assert_eq!(spending.0, Some(cents(-4_969)), "less than September");
    assert_eq!(spending.1.unwrap().0, Period { from: on(2025, 10, 1), to: on(2025, 10, 31) });
    assert!(matches!(r.items.last(), Some(Item::Goals { stands: Some(GoalStands { tenths: 876, reached: false, .. }), count: 3, .. })), "{:?}", r.items.last());
    assert_eq!(r.settled(), (3, 3));
}

/// A book with a different shape each time: odd snapshot dates, missing balances, refunds, loan
/// payments, entries in and out of the month.
fn random_book(seed: u64) -> Data {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % n
    };
    let mut d = Data::new_file();
    let kinds = [AccountCategory::Cash, AccountCategory::Investment, AccountCategory::Property, AccountCategory::Loan, AccountCategory::CreditCard];
    let accounts: Vec<AccountId> = kinds.iter().enumerate().map(|(i, k)| d.add_account(&format!("Account {i}"), *k)).collect();
    let mut date = on(2025, 12, 1).add_days(next(25) as i64);
    for _ in 0..next(14) {
        let held = accounts.iter().filter(|_| next(8) > 0).copied().collect::<Vec<_>>();
        let held = held.into_iter().map(|account| Balance { account, amount: cents(next(90_000_000) as i64 - 2_000_000), by: Default::default() }).collect();
        d.upsert_snapshot(date, "", held);
        date = date.add_days(1 + next(50) as i64);
    }
    for _ in 0..next(90) {
        let id = bill(&mut d, on(2025, 12, 1).add_days(next(360) as i64), next(400_000) as i64 - 60_000, "Payee");
        if next(4) == 0 { d.link_bill_to_debt(id, accounts[3]); }
    }
    for _ in 0..next(40) {
        let input = ReceiptInput { date: on(2025, 12, 1).add_days(next(360) as i64), amount: cents(1 + next(900_000) as i64), source: format!("Source {}", next(3)), note: String::new() };
        d.add_receipt(input);
    }
    for w in d.snapshots.clone().windows(2) {
        for a in &accounts {
            if next(3) > 0 { d.set_paid_in(*a, w[0].id, w[1].id, Some(cents(next(300_000) as i64 - 100_000)), None); }
        }
    }
    d
}

#[test]
fn the_figures_are_cash_flows_and_net_worths_in_any_book() {
    let today = on(2026, 10, 9);
    let (mut changes, mut gaps) = (0, 0);
    for seed in 1..=300 {
        let d = random_book(seed);
        let before = d.clone();
        let whole = Period { from: on(2025, 12, 1), to: today };
        let (months, _) = d.monthly_flows(whole);
        let known = d.loan_gaps(whole, today);
        for (span, flow) in months {
            let month = span.from;
            let r = d.month_review(month, today);
            assert_eq!((r.period, r.flow), (span, flow), "book {seed}, {month}");
            let gap = known.iter().any(|g| g.month == month);
            gaps += usize::from(gap);
            assert_eq!(r.kept(), if gap { None } else { flow.kept() }, "book {seed}, {month}");
            assert_eq!(r.rate_tenths(), if gap { None } else { flow.rate_tenths() });
            // Nearest to each day, inside the month first, whenever those are two snapshots.
            let last = month.last_of_month();
            let nearest = |day: Date| d.snapshots.iter().map(|s| (s.date.days_until(day).abs(), s.date < month || s.date > last, s.id))
                .filter(|(off, ..)| *off <= NEAR_DAYS).min_by_key(|(off, out, _)| (*off, *out)).map(|(.., id)| id);
            let (first, end) = (nearest(month), nearest(last));
            if let Worth::Between(change) = &r.worth {
                changes += 1;
                let c = d.compare(change.from, change.to).unwrap();
                assert_eq!(change.change, c.change().net_worth, "book {seed}, {month}");
                assert_eq!(change.net_paid + change.growth_total + change.unexplained_total, change.change);
                assert!((c.from_date, c.to_date) == (change.from_date, change.to_date) && c.from_date < c.to_date);
                assert!(c.from_date.days_until(month).abs() <= NEAR_DAYS && c.to_date.days_until(last).abs() <= NEAR_DAYS);
                if first != end { assert_eq!((Some(change.from), Some(change.to)), (first, end), "book {seed}, {month}"); }
            } else {
                assert!(first.is_none() || end.is_none() || first == end, "book {seed}, {month}");
            }
        }
        assert_eq!(d, before, "reading a month changes nothing");
    }
    assert!(changes > 300 && gaps > 100, "{changes} changes and {gaps} gaps tried");
}

#[test]
fn a_months_change_is_between_the_snapshots_nearest_its_first_and_last_day() {
    let today = on(2026, 12, 20);
    let of = |dates: &[Date], m: u32| between(&recorded(dates).month_review(on(2026, m, 1), today));
    let every = |day: i64| -> Vec<Date> { (1..=12).map(|m| on(2026, m, 1).add_days(day - 1)).collect() };
    // On the 1st, at each month's end, and a few days either side.
    assert_eq!(of(&every(1), 10), Some((october(), on(2026, 11, 1))));
    let ends: Vec<Date> = (1..=11).map(|m| on(2026, m, 1).last_of_month()).collect();
    assert_eq!(of(&ends, 10), Some((on(2026, 9, 30), on(2026, 10, 31))));
    assert_eq!(of(&ends, 2), Some((on(2026, 1, 31), on(2026, 2, 28))));
    assert_eq!(of(&[on(2026, 9, 28), on(2026, 11, 3)], 10), Some((on(2026, 9, 28), on(2026, 11, 3))));
    // Several in the month: the ones nearest its ends.
    assert_eq!(of(&[on(2026, 10, 2), on(2026, 10, 14), on(2026, 10, 30), on(2026, 11, 3)], 10), Some((on(2026, 10, 2), on(2026, 10, 30))));
    // In the middle of each month, on any day: every month has its change, and each begins where the
    // one before it ended.
    for day in 12..=17 {
        let mut last = None;
        for m in 2..=11 {
            let now = of(&every(day), m);
            assert!(now.is_some(), "day {day}, month {m}");
            if let (Some((_, to)), Some((from, _))) = (last, now) { assert_eq!(from, to, "day {day}, month {m}"); }
            last = now;
        }
    }
    assert_eq!(of(&every(15), 11), Some((on(2026, 11, 15), on(2026, 12, 15))), "one snapshot isn't both ends of November");
    assert_eq!(of(&every(15), 2), Some((on(2026, 2, 15), on(2026, 3, 15))));
    // As near on both sides: the one inside the month.
    assert_eq!(of(&[on(2026, 9, 28), on(2026, 10, 4), on(2026, 10, 28), on(2026, 11, 3)], 10), Some((on(2026, 10, 4), on(2026, 10, 28))));
    // Sixteen days off counts, and seventeen doesn't.
    assert_eq!(of(&[on(2026, 9, 15), on(2026, 11, 16)], 10), Some((on(2026, 9, 15), on(2026, 11, 16))));
    assert_eq!(of(&[on(2026, 9, 14), on(2026, 11, 16)], 10), None);
    assert_eq!(of(&[on(2026, 9, 15), on(2026, 11, 17)], 10), None);
}

#[test]
fn without_balances_near_both_ends_there_is_no_change_and_the_rest_is_as_usual() {
    let today = on(2026, 12, 20);
    let of = |dates: &[Date]| {
        let r = recorded(dates).month_review(october(), today);
        let (b, standing) = balances(&r);
        (r.worth.clone(), b.clone(), standing)
    };
    let unknown = |missing, before, after| Worth::Unknown { missing, before, after };
    // A missed month, and balances further off: nothing is stretched over several months.
    let (sep, nov) = (on(2026, 9, 1), on(2026, 11, 1));
    let (worth, _, standing) = of(&[on(2026, 8, 1), sep, nov]);
    assert_eq!((worth, standing), (unknown(Ends::Start, Some(sep), Some(nov)), Standing::Settled));
    assert_eq!(of(&[on(2026, 9, 12), on(2026, 11, 20)]).0, unknown(Ends::Both, Some(on(2026, 9, 12)), Some(on(2026, 11, 20))));
    // The latest month, before its balances are updated.
    assert_eq!(of(&[sep, october()]), (unknown(Ends::End, Some(october()), None), Balances::Missing { last: Some(october()) }, Standing::Open));
    // Only one: it stands for the day it is nearer, and the other has none.
    assert_eq!(of(&[on(2026, 10, 17)]).0, unknown(Ends::Start, None, Some(on(2026, 10, 17))));
    assert_eq!(of(&[on(2026, 10, 15)]).0, unknown(Ends::End, Some(on(2026, 10, 15)), None));
    let (worth, b, standing) = of(&[nov]);
    assert_eq!((worth, standing), (unknown(Ends::Start, None, Some(nov)), Standing::Settled));
    assert!(matches!(b, Balances::Recorded { on, .. } if on == nov), "the first balances end the month before them");
    assert!(matches!(of(&[on(2026, 12, 15)]), (Worth::Unknown { missing: Ends::Both, .. }, Balances::BeforeFirst { .. }, Standing::Look)));
    assert!(matches!(of(&[]), (Worth::Unknown { missing: Ends::Both, before: None, after: None }, Balances::Missing { last: None }, Standing::Open)));
    // Income, spent and kept don't wait for balances.
    let mut d = full();
    let was = d.month_review(october(), demo::today());
    d.snapshots.clear();
    let r = d.month_review(october(), demo::today());
    assert_eq!((r.flow, r.kept(), r.rate_tenths()), (was.flow, was.kept(), was.rate_tenths()));
}

#[test]
fn balances_say_what_was_carried_and_what_is_missing() {
    use crate::model::prices::By;
    let mut d = recorded(&[october()]);
    let (first, second) = (d.accounts[0].id, d.add_account("Savings", AccountCategory::Cash));
    d.snapshots[0].balances.push(Balance { account: second, amount: cents(5), by: By::Typed });
    let nov = |d: &mut Data, held: Vec<Balance>| d.upsert_snapshot(on(2026, 11, 1), "", held);
    nov(&mut d, vec![Balance { account: first, amount: cents(100_000), by: By::Kept }]);
    let today = on(2026, 11, 20);
    let r = d.month_review(october(), today);
    assert!(matches!(balances(&r), (Balances::Recorded { accounts: 1, carried: 1, missing: 1, .. }, Standing::Open)), "{r:?}");
    let Worth::Between(change) = &r.worth else { panic!() };
    assert_eq!(change.missing_balance_count, 1);
    // An account opened later, or archived, isn't missing.
    nov(&mut d, vec![Balance { account: first, amount: cents(1), by: By::Typed }, Balance { account: second, amount: cents(0), by: By::Typed }]);
    d.add_account("New", AccountCategory::Cash);
    assert!(matches!(balances(&d.month_review(october(), today)), (Balances::Recorded { accounts: 2, carried: 0, missing: 0, .. }, Standing::Settled)));
}

#[test]
fn the_current_month_is_read_up_to_today_and_asks_for_nothing_to_come() {
    let d = full();
    let today = demo::today();
    let r = d.month_review(on(2026, 11, 1), today);
    assert!(!r.over);
    assert_eq!(r.flow, d.flow(Period { from: on(2026, 11, 1), to: today }));
    assert_eq!(balances(&r), (&Balances::SoFar { last: Some(on(2026, 11, 1)) }, Standing::Look));
    assert_eq!(between(&r), None, "nothing recorded since Nov 1");
    // Municipal Water is due today; Fiberlink's December isn't asked for.
    assert_eq!(bills(&r), (1, 3, 0, Standing::Open));
    let spending = r.items.iter().find_map(|i| match i { Item::Spending { before, year_ago } => Some((*before, year_ago.is_some())), _ => None });
    assert_eq!(spending, Some((None, true)), "part of a month isn't set against a whole one");
}

#[test]
fn a_reminder_belongs_to_the_month_it_was_due_in() {
    let today = on(2026, 12, 20);
    let mut d = Data::new_file();
    let water = reminder(&mut d, "Water", on(2026, 9, 28), 1);
    let of = |d: &Data, m: u32| bills(&d.month_review(on(2026, m, 1), today));
    assert_eq!([of(&d, 8).0, of(&d, 9).0, of(&d, 10).0, of(&d, 12).0], [0, 1, 1, 0], "December's isn't due yet");
    // September's answered late, by a bill dated in October; October's skipped.
    let late = bill(&mut d, on(2026, 10, 4), 4_000, "Water");
    d.resolve_reminder(water, 0, Some(late));
    d.resolve_reminder(water, 1, None);
    assert_eq!(of(&d, 9), (0, 1, 0, Standing::Settled));
    assert_eq!(of(&d, 10), (0, 0, 1, Standing::Settled));
    assert_eq!(d.month_review(october(), today).flow.bills, 1, "the bill counts where it is dated");
    assert_eq!(of(&d, 11), (1, 0, 0, Standing::Open));
    // Deleting the bill opens September again, finished or not.
    d.set_review_finished(on(2026, 9, 1), Some(on(2026, 10, 2)));
    d.reopen_for_bill(late);
    d.delete_bill(late);
    assert_eq!(of(&d, 9), (1, 0, 0, Standing::Open));
    // Paused by hand it asks for nothing, and there is nothing to tick.
    d.reminder_mut(water).unwrap().paused = true;
    assert_eq!((of(&d, 9), of(&d, 11)), ((0, 0, 0, Standing::Look), (0, 0, 0, Standing::Look)));
}

#[test]
fn a_reminder_paused_with_its_subscription_is_never_open() {
    let mut d = Data::new_file();
    let paid: Vec<BillId> = [8, 9].iter().map(|m| bill(&mut d, on(2026, *m, 5), 1_500, "Films")).collect();
    let r = reminder(&mut d, "Films", on(2026, 10, 5), 1);
    d.reminder_mut(r).unwrap().seed = Some(paid[1]);
    let s = d.add_subscription("Films", 1, paid, Stage::Active);
    let today = on(2026, 11, 20);
    assert_eq!(bills(&d.month_review(october(), today)).0, 1);
    assert!(d.step_subscription(s, Step::Pause { until: on(2027, 1, 1) }, today));
    assert_eq!(bills(&d.month_review(october(), today)), (0, 0, 0, Standing::Look));
}

#[test]
fn a_missing_loan_payment_is_one_row_and_withholds_what_was_kept() {
    let today = demo::today();
    let d = without_bills(full(), &[("EdLoan Services", on(2026, 10, 15))]);
    let r = d.month_review(october(), today);
    let student = d.accounts.iter().find(|a| a.name == "Student Loan").unwrap().id;
    let Some(row) = r.items.iter().find(|i| matches!(i, Item::Loans { .. })) else { panic!() };
    assert_eq!(*row, Item::Loans { gaps: vec![student], paid: 2, notes: Vec::new() });
    assert_eq!(row.standing(), Standing::Open);
    assert_eq!(bills(&r), (0, 2, 0, Standing::Settled), "its reminder isn't listed a second time");
    assert!(r.gap && r.kept().is_none() && r.rate_tenths().is_none());
    assert_eq!(d.month_review(on(2026, 9, 1), today).kept(), full().month_review(on(2026, 9, 1), today).kept());
    // Skipped, or paid by another month's bill, nothing is missing.
    let mut skipped = d.clone();
    let (id, i) = skipped.reminders.iter().find(|r| r.debt == Some(student)).map(|r| (r.id, 22)).unwrap();
    assert!(skipped.resolve_reminder(id, i, None));
    let r = skipped.month_review(october(), today);
    let Some(Item::Loans { gaps, notes, .. }) = r.items.iter().find(|i| matches!(i, Item::Loans { .. })) else { panic!() };
    assert!(gaps.is_empty() && notes[0].why == loans::Unsure::Skipped && r.logged_only && r.kept().is_some());
    let mut d = full();
    let paid = bill_on(&d, "EdLoan Services", on(2026, 10, 15)).unwrap();
    d.bills.iter_mut().find(|b| b.id == paid).unwrap().date = on(2026, 11, 2);
    let r = d.month_review(october(), today);
    assert!(r.items.iter().any(|i| matches!(i, Item::Loans { gaps, notes, .. } if gaps.is_empty() && notes[0].why == loans::Unsure::Elsewhere)));
}

#[test]
fn scheduled_income_waits_in_its_own_month_until_it_is_chosen() {
    let mut d = Data::new_file();
    let today = on(2026, 11, 20);
    let first = ScheduleInput { source: "Sam".into(), amount: cents(200_000), cadence: Cadence::Monthly { last_day: false }, first_date: on(2026, 10, 15), end_date: None, pay_link: None };
    let id = d.add_income_schedule(first);
    d.add_receipt(ReceiptInput { date: on(2026, 10, 15), amount: cents(190_000), source: "Sam".into(), note: String::new() });
    let income = |d: &Data, m: u32| d.month_review(on(2026, m, 1), today).items.into_iter().find(|i| matches!(i, Item::Income { .. })).unwrap();
    assert!(matches!(income(&d, 10), Item::Income { unrecorded: 1, .. }), "due, in a book opened read-only");
    d.process_due_schedules(today);
    let Item::Income { held, .. } = income(&d, 10) else { panic!() };
    assert_eq!(held, vec![(id, on(2026, 10, 15))]);
    assert_eq!((income(&d, 10).standing(), income(&d, 11).standing(), income(&d, 9).standing()), (Standing::Open, Standing::Settled, Standing::Look));
    d.resolve_pending_match(id, on(2026, 10, 15), PendingResolution::KeepOne, today);
    assert_eq!(income(&d, 10).standing(), Standing::Settled, "the entry typed by hand was kept for it");
}

fn draft_row(date: Date, c: i64, payee: &str) -> ParsedRow {
    ParsedRow { line: 2, date, payee: payee.into(), original_description: payee.to_uppercase(), amount: cents(c), bank_category: None, statement_kind: StatementKind::Unknown }
}

#[test]
fn a_csv_draft_belongs_to_the_months_its_rows_left_are_in() {
    let mut d = Data::new_file();
    let today = on(2026, 11, 20);
    bill(&mut d, on(2026, 9, 9), 1_200, "Bakery");
    let account = d.add_source_account("Card", SourceKind::CreditCard, None, Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)));
    let rows = vec![draft_row(on(2026, 9, 30), 900, "Bakery"), draft_row(on(2026, 10, 2), 1_500, "Bakery"), draft_row(on(2026, 10, 9), 7_700, "Garden Centre")];
    d.start_or_add_import_draft(vec![FileInput { name: "a.csv".into(), source_account: account, rows, errors: Vec::new() }], today);
    let import = |d: &Data, m: u32| d.month_review(on(2026, m, 1), today).items.into_iter().find(|i| matches!(i, Item::Import { .. }));
    assert_eq!(import(&d, 9), Some(Item::Import { rows: 1, to_review: 0 }));
    assert_eq!(import(&d, 10), Some(Item::Import { rows: 2, to_review: 1 }));
    assert_eq!(import(&d, 11), None);
    let ids: Vec<_> = d.import.draft.as_ref().unwrap().rows.iter().skip(1).map(|r| r.id).collect();
    d.step_import_draft(ReviewAction::Skip { rows: ids }, today).unwrap();
    assert_eq!((import(&d, 9).is_some(), import(&d, 10)), (true, None), "skipped rows aren't left to do");
}

#[test]
fn only_what_applies_is_listed() {
    let today = on(2026, 11, 20);
    let empty = Data::new_file().month_review(october(), today);
    assert!(empty.items.is_empty() && empty.kept().is_none() && empty.settled() == (0, 0));
    let mut d = Data::new_file();
    bill(&mut d, on(2026, 10, 3), 2_000, "Bakery");
    let r = d.month_review(october(), today);
    assert_eq!(r.items, vec![Item::Bills { logged: 1, open: Vec::new(), answered: 0, skipped: 0 }]);
    assert_eq!(r.settled(), (0, 0), "no ticks for a book without reminders, loans or balances");
    assert!(!full().month_review(on(2026, 8, 1), today).items.iter().any(|i| matches!(i, Item::Goals { .. })), "a goal says where it stands now");
}

#[test]
fn the_months_run_from_the_first_record_to_this_one() {
    let today = on(2026, 11, 20);
    assert_eq!(Data::new_file().review_months(today), [on(2026, 11, 1), october()]);
    let mut d = Data::new_file();
    bill(&mut d, on(2026, 8, 31), 1, "Bakery");
    assert_eq!(d.review_months(today), [on(2026, 11, 1), october(), on(2026, 9, 1), on(2026, 8, 1)]);
    // Something dated ahead adds no month, and an ancient one doesn't add thousands.
    bill(&mut d, on(2027, 3, 1), 1, "Bakery");
    assert_eq!(d.review_months(today).len(), 4);
    bill(&mut d, on(1, 1, 1), 1, "Bakery");
    assert_eq!(d.review_months(today).len(), 601);
    assert_eq!((last_complete(on(2026, 1, 31)), last_complete(today)), (on(2025, 12, 1), october()));
}

#[test]
fn a_note_and_a_finish_change_nothing_else_and_leave_no_trace() {
    let was = full();
    let mut d = was.clone();
    d.set_review_note(october(), "  Kept up the deposits.\r\nCheck the quote.\n\n");
    assert_eq!(d.reviewed_month(october()).unwrap().note, "Kept up the deposits.\nCheck the quote.");
    d.set_review_finished(october(), Some(demo::today()));
    d.set_review_finished(on(2026, 8, 1), Some(demo::today()));
    assert_eq!(d.reviewed_months.iter().map(|r| r.month).collect::<Vec<_>>(), [on(2026, 8, 1), october()]);
    assert_eq!(Data { reviewed_months: Vec::new(), ..d.clone() }, was);
    assert_eq!(d.month_review(october(), demo::today()), was.month_review(october(), demo::today()), "finishing locks and hides nothing");
    d.set_review_finished(on(2026, 8, 1), None);
    d.set_review_finished(october(), None);
    assert!(!d.reviewed_month(october()).unwrap().note.is_empty(), "the note stays when the finish is taken back");
    d.set_review_note(october(), " \n ");
    assert_eq!(d, was);
    assert!(!serde_json::to_string(&d).unwrap().contains("reviewed_months"));
}

#[test]
fn a_saved_month_reads_back_and_a_hand_edited_one_is_put_right() {
    let mut d = full();
    d.set_review_note(october(), "Quote due");
    d.set_review_finished(october(), Some(on(2026, 11, 3)));
    let json = serde_json::to_string(&d).unwrap();
    assert_eq!(serde_json::from_str::<Data>(&json).unwrap(), d);
    let edited = |months: &str| {
        let mut d: Data = serde_json::from_str(&format!(r#"{{"reviewed_months": {months}}}"#)).unwrap();
        d.normalize();
        d.reviewed_months
    };
    // Two for one month, one of them mid-month: both notes, the later finish, in order.
    let both = edited(r#"[{"month":"2026-11-01","note":"b"},{"month":"2026-10-20","note":"First","finished":"2026-11-02"},{"month":"2026-10-01","note":"Second","finished":"2026-11-09"},{"month":"2026-10-01"},{"month":"2026-09-01"}]"#);
    assert_eq!(both, [
        ReviewedMonth { month: october(), note: "First\nSecond".into(), finished: Some(on(2026, 11, 9)) },
        ReviewedMonth { month: on(2026, 11, 1), note: "b".into(), finished: None },
    ]);
    assert!(serde_json::from_str::<Data>(r#"{"reviewed_months":[{"month":"2026-13-01"}]}"#).is_err(), "a month that doesn't exist is damage, as any date is");
}

#[test]
fn the_largest_amounts_and_the_oldest_dates_are_read() {
    let d = demo::extreme();
    let today = demo::today();
    for month in d.review_months(today).into_iter().take(40).chain([on(1, 1, 1), on(9999, 12, 1)]) {
        assert_eq!(d.month_review(month, today).period.from, month);
    }
}
