use super::*;
use crate::model::holdings::{HoldingInput, Quantity};
use crate::model::prices::{Ask, Price, Quote};
use crate::model::{AccountCategory, Balance, Data, Date, Money};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).expect("valid date")
}

fn bal(account: AccountId, cents: i64, by: By) -> Balance {
    Balance { account, amount: Money::from_cents(cents), by }
}

#[test]
fn issue_46_worked_example_and_review_rule_across_origins() {
    let mut d = Data::new_file();
    d.allow_prices_in("USD");
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let savings = d.add_account("Savings", AccountCategory::Cash);
    let car = d.add_account("Car", AccountCategory::Vehicle);
    let card = d.add_account("Credit card", AccountCategory::CreditCard);

    let oct20 = day(2026, 10, 20); // 31 days before Nov 20
    let oct21 = day(2026, 10, 21); // 30 days before Nov 20
    let nov19 = day(2026, 11, 19); // 1 day before Nov 20
    let nov20 = day(2026, 11, 20);

    d.upsert_snapshot(oct20, "", vec![bal(car, 2_600_000, By::Typed)]);
    d.upsert_snapshot(oct21, "", vec![bal(car, 2_600_000, By::Kept), bal(savings, 3_500_000, By::Typed)]);
    d.upsert_snapshot(
        nov19,
        "",
        vec![
            bal(brokerage, 6_500_000, By::Typed),
            bal(checking, 327_807, By::Typed),
            bal(savings, 3_500_000, By::Kept),
            bal(car, 2_600_000, By::Kept),
        ],
    );
    d.add_holding(
        brokerage,
        HoldingInput {
            ticker: "VTI".into(),
            quantity: Quantity::parse("100").unwrap(),
            value: Money::from_cents(2_800_000),
            ..Default::default()
        },
    );
    let answers = [(
        Ask::Ticker("VTI".into()),
        Ok(Quote { price: Price::sample(296.10), currency: "USD".into(), at: 1_795_190_400 }),
    )];
    d.apply_prices(nov20, &answers, "USD");

    let latest = d.latest_snapshot().unwrap().id;
    let f = d.snapshot_freshness(latest, nov20).unwrap();
    let row = |id| f.rows.iter().find(|r| r.account == id).unwrap();

    // Checking: Nov 19 (1 day) -> Carried forward, no review.
    assert_eq!(row(checking).status, BalanceOrigin::Carried);
    assert_eq!(row(checking).meaningful_date, Some(nov19));
    assert_eq!(row(checking).review_reason(nov20), None);
    // Savings: Oct 21 (30 days exact) -> Carried forward, no review.
    assert_eq!(row(savings).status, BalanceOrigin::Carried);
    assert_eq!(row(savings).meaningful_date, Some(oct21));
    assert_eq!(row(savings).review_reason(nov20), None);
    // Car: Oct 20 (31 days) -> Carried forward, needs review.
    assert_eq!(row(car).status, BalanceOrigin::Carried);
    assert_eq!(row(car).meaningful_date, Some(oct20));
    assert_eq!(row(car).review_reason(nov20), Some(ReviewReason::OlderThanLimit));
    // Credit card: Not recorded -> needs review.
    assert_eq!(row(card).status, BalanceOrigin::Missing);
    assert_eq!(row(card).review_reason(nov20), Some(ReviewReason::Missing));
    // Brokerage: Priced today -> no review.
    assert_eq!(row(brokerage).status, BalanceOrigin::Priced);
    assert_eq!(row(brokerage).review_reason(nov20), None);

    assert_eq!(f.review, ReviewCounts { old: 1, missing: 1, unknown_date: 0 });
    assert_eq!(f.review_ids(), vec![card, car]);

    // Rolling one day forward to Nov 21 makes Savings 31 days old too.
    let f_next = d.snapshot_freshness(latest, day(2026, 11, 21)).unwrap();
    assert_eq!(f_next.review, ReviewCounts { old: 2, missing: 1, unknown_date: 0 });
    assert_eq!(f_next.review_ids(), vec![card, car, savings]);
}

#[test]
fn review_rule_applies_equally_to_typed_priced_kept_carried_unknown_archived_and_future() {
    let mut d = Data::new_file();
    let typed = d.add_account("Typed", AccountCategory::Cash);
    let priced = d.add_account("Priced", AccountCategory::Investment);
    let kept = d.add_account("Kept", AccountCategory::Cash);
    let carried = d.add_account("Carried", AccountCategory::Cash);
    let unknown = d.add_account("Unknown", AccountCategory::Cash);
    let missing = d.add_account("Missing", AccountCategory::CreditCard);
    let archived = d.add_account("Archived", AccountCategory::Cash);

    let oct6 = day(2026, 10, 6); // 45 days before Nov 20
    let oct20 = day(2026, 10, 20); // 31 days before Nov 20
    let oct21 = day(2026, 10, 21); // 30 days before Nov 20
    let nov20 = day(2026, 11, 20);

    // 1. Typed & Priced balances 45 days old in the latest snapshot still need review.
    let s_old = d.upsert_snapshot(
        oct6,
        "",
        vec![
            bal(typed, 100_000, By::Typed),
            bal(priced, 200_000, By::Priced),
            bal(archived, 50_000, By::Typed),
        ],
    );
    d.set_archived(archived, true);
    let f_old = d.snapshot_freshness(s_old, nov20).unwrap();
    assert_eq!(f_old.review, ReviewCounts { old: 2, missing: 4, unknown_date: 0 });
    let row_old = |id| f_old.rows.iter().find(|r| r.account == id).unwrap();
    assert_eq!(row_old(typed).review_reason(nov20), Some(ReviewReason::OlderThanLimit));
    assert_eq!(row_old(priced).review_reason(nov20), Some(ReviewReason::OlderThanLimit));
    assert_eq!(row_old(archived).review_reason(nov20), None);

    // 2. Exact 30 vs 31 day boundary for Typed, Priced, Kept, Carried, plus UnknownDate & Missing.
    let mid = d.upsert_snapshot(oct20, "", vec![bal(kept, 300_000, By::Typed), bal(unknown, 999_000, By::Typed)]);
    d.upsert_snapshot(oct21, "", vec![bal(carried, 400_000, By::Typed)]);
    let latest = d.upsert_snapshot(
        nov20,
        "",
        vec![
            bal(typed, 100_000, By::Typed),
            bal(priced, 200_000, By::Priced),
            bal(kept, 300_000, By::Kept),
            bal(carried, 400_000, By::Carried),
            bal(unknown, 999_000, By::Carried),
            bal(archived, 50_000, By::Carried),
        ],
    );
    // Delete Oct 20's unknown origin by replacing Oct 20 without `unknown` so `unknown` has no origin.
    d.delete_snapshot(mid);
    d.upsert_snapshot(oct20, "", vec![bal(kept, 300_000, By::Typed)]);

    let f = d.snapshot_freshness(latest, nov20).unwrap();
    let row = |id| f.rows.iter().find(|r| r.account == id).unwrap();
    assert_eq!(row(typed).review_reason(nov20), None);
    assert_eq!(row(priced).review_reason(nov20), None);
    assert_eq!(row(carried).review_reason(nov20), None); // 30 days exact
    assert_eq!(row(kept).review_reason(nov20), Some(ReviewReason::OlderThanLimit)); // 31 days
    assert_eq!(row(unknown).review_reason(nov20), Some(ReviewReason::UnknownDate));
    assert_eq!(row(missing).review_reason(nov20), Some(ReviewReason::Missing));
    assert_eq!(row(archived).review_reason(nov20), None);
    assert_eq!(f.review, ReviewCounts { old: 1, missing: 1, unknown_date: 1 });
    assert_eq!(f.review_ids(), vec![missing, unknown, kept]);

    // 3. Future-dated snapshot / account dated after today is never old.
    let future = d.upsert_snapshot(
        day(2026, 12, 15),
        "",
        vec![
            bal(typed, 110_000, By::Typed),
            bal(priced, 210_000, By::Priced),
            bal(kept, 310_000, By::Typed),
            bal(carried, 410_000, By::Typed),
            bal(unknown, 999_000, By::Typed),
            bal(missing, 10_000, By::Typed),
        ],
    );
    let f_fut = d.snapshot_freshness(future, nov20).unwrap();
    assert_eq!(f_fut.review, ReviewCounts::default());
    assert!(f_fut.review_ids().is_empty());
}

#[test]
fn review_boundary_across_leap_years_and_year_ends() {
    let cases = [
        // Leap year 2028 (Feb has 29 days).
        (day(2028, 1, 30), day(2028, 2, 29), false), // 30 days
        (day(2028, 1, 29), day(2028, 2, 29), true),  // 31 days
        (day(2028, 2, 29), day(2028, 3, 30), false), // 30 days
        (day(2028, 2, 29), day(2028, 3, 31), true),  // 31 days
        // Non-leap year 2027 (Feb has 28 days).
        (day(2027, 1, 29), day(2027, 2, 28), false), // 30 days
        (day(2027, 1, 28), day(2027, 2, 28), true),  // 31 days
        (day(2027, 2, 28), day(2027, 3, 30), false), // 30 days
        (day(2027, 2, 28), day(2027, 3, 31), true),  // 31 days
        // Year ends (Dec -> Jan).
        (day(2026, 12, 2), day(2027, 1, 1), false),  // 30 days
        (day(2026, 12, 1), day(2027, 1, 1), true),   // 31 days
        (day(2026, 12, 31), day(2027, 1, 30), false), // 30 days
        (day(2026, 12, 31), day(2027, 1, 31), true),  // 31 days
    ];
    for (recorded, today, expected) in cases {
        let mut d = Data::new_file();
        let cash = d.add_account("Cash", AccountCategory::Cash);
        let snap = d.upsert_snapshot(recorded, "", vec![bal(cash, 100_000, By::Typed)]);
        let f = d.snapshot_freshness(snap, today).unwrap();
        assert_eq!(
            f.rows[0].needs_review(today),
            expected,
            "recorded={recorded}, today={today}, days={}",
            recorded.days_until(today)
        );
        assert_eq!(f.review.total(), usize::from(expected));
    }
}
