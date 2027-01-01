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
fn acceptance_price_refresh_updates_investments_and_checking_keeps_earlier_date() {
    let mut d = Data::new_file();
    d.allow_prices_in("USD");
    let checking = d.add_account("Everyday Checking", AccountCategory::Cash);
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    let yesterday = day(2026, 11, 19);
    let today = day(2026, 11, 20);
    d.upsert_snapshot(
        yesterday,
        "Yesterday's check",
        vec![bal(checking, 327_807, By::Typed), bal(brokerage, 6_500_000, By::Typed)],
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
    let (report, _) = d.apply_prices(today, &answers, "USD");
    assert!(report.snapshot);

    let latest = d.latest_snapshot().unwrap().id;
    let f = d.snapshot_freshness(latest, today).unwrap();
    assert_eq!(f.date, today);
    assert!(f.is_latest);
    assert_eq!(f.counts, FreshnessCounts { typed: 0, priced: 1, carried: 1, kept: 0, missing: 0 });
    // Yesterday's carried checking is only 1 day old, so nothing needs review.
    assert_eq!(f.review, ReviewCounts::default());
    assert!(f.review_ids().is_empty());

    // Carried-forward checking comes first and keeps yesterday's date.
    assert_eq!(f.rows[0].account, checking);
    assert_eq!(f.rows[0].status, BalanceOrigin::Carried);
    assert_eq!(f.rows[0].meaningful_date, Some(yesterday));
    assert_eq!(f.rows[0].meaningful_by, Some(MeaningfulBy::Typed));
    assert_eq!(f.rows[0].last_typed, Some(yesterday));
    assert!(!f.rows[0].confirmed_unchanged);

    // Priced brokerage has today as its meaningful date, yesterday as last_typed.
    assert_eq!(f.rows[1].account, brokerage);
    assert_eq!(f.rows[1].status, BalanceOrigin::Priced);
    assert_eq!(f.rows[1].meaningful_date, Some(today));
    assert_eq!(f.rows[1].meaningful_by, Some(MeaningfulBy::Priced));
    assert_eq!(f.rows[1].last_typed, Some(yesterday));
    assert!(!f.rows[1].confirmed_unchanged);

    // Latest-account helper agrees for checking (used on the account page and Update balances).
    let chk = d.latest_account_freshness(checking).unwrap();
    assert_eq!(chk.status, BalanceOrigin::Carried);
    assert_eq!(chk.meaningful_date, Some(yesterday));
    assert_eq!(chk.snapshot_date, today);
}

#[test]
fn distinguishes_confirmed_unchanged_kept_missing_and_recorded_zero() {
    let mut d = Data::new_file();
    let confirmed = d.add_account("Confirmed Checking", AccountCategory::Cash);
    let kept = d.add_account("Kept Home", AccountCategory::Property);
    let missing = d.add_account("Skipped Card", AccountCategory::CreditCard);
    let zero = d.add_account("Paid Off Card", AccountCategory::CreditCard);
    let never = d.add_account("New Savings", AccountCategory::Cash);

    let nov1 = day(2026, 11, 1);
    let nov20 = day(2026, 11, 20);
    d.upsert_snapshot(
        nov1,
        "",
        vec![
            bal(confirmed, 100_000, By::Typed),
            bal(kept, 50_000_000, By::Typed),
            bal(missing, 50_000, By::Typed),
            bal(zero, 25_000, By::Typed),
        ],
    );
    let latest = d.upsert_snapshot(
        nov20,
        "",
        vec![
            // Retyped the exact same amount: checked and confirmed unchanged.
            bal(confirmed, 100_000, By::Typed),
            // Left untouched in Update balances: kept, never claimed confirmed.
            bal(kept, 50_000_000, By::Kept),
            // missing is omitted from nov20.
            // Explicitly recorded $0.00.
            bal(zero, 0, By::Typed),
        ],
    );

    let f = d.snapshot_freshness(latest, nov20).unwrap();
    assert_eq!(f.counts, FreshnessCounts { typed: 2, priced: 0, carried: 0, kept: 1, missing: 2 });
    // Kept is only 19 days old; only the 2 missing accounts need review (never-recorded first).
    assert_eq!(f.review, ReviewCounts { old: 0, missing: 2, unknown_date: 0 });
    assert_eq!(f.review_ids(), vec![never, missing]);

    let row = |id| f.rows.iter().find(|r| r.account == id).unwrap();

    // Confirmed unchanged: Typed today, confirmed_unchanged = true.
    let c = row(confirmed);
    assert_eq!(c.status, BalanceOrigin::Typed);
    assert_eq!(c.balance, Some(Money::from_cents(100_000)));
    assert_eq!(c.meaningful_date, Some(nov20));
    assert_eq!(c.last_typed, Some(nov20));
    assert!(c.confirmed_unchanged);

    // Kept unchanged: Kept, retains Nov 1, confirmed_unchanged = false.
    let k = row(kept);
    assert_eq!(k.status, BalanceOrigin::Kept);
    assert_eq!(k.balance, Some(Money::from_cents(50_000_000)));
    assert_eq!(k.meaningful_date, Some(nov1));
    assert_eq!(k.meaningful_by, Some(MeaningfulBy::Typed));
    assert_eq!(k.last_typed, Some(nov1));
    assert!(!k.confirmed_unchanged);

    // Missing (omitted in nov20, had balance Nov 1): balance is None, not zero.
    let m = row(missing);
    assert_eq!(m.status, BalanceOrigin::Missing);
    assert_eq!(m.balance, None);
    assert_eq!(m.meaningful_date, None);
    assert_eq!(m.last_typed, Some(nov1));
    assert!(!m.confirmed_unchanged);

    // Recorded zero: Typed today, balance is Some(Money::ZERO).
    let z = row(zero);
    assert_eq!(z.status, BalanceOrigin::Typed);
    assert_eq!(z.balance, Some(Money::ZERO));
    assert_eq!(z.meaningful_date, Some(nov20));
    assert_eq!(z.last_typed, Some(nov20));
    assert!(!z.confirmed_unchanged);

    // Never recorded at all.
    let n = row(never);
    assert_eq!(n.status, BalanceOrigin::Missing);
    assert_eq!(n.balance, None);
    assert_eq!(n.meaningful_date, None);
    assert_eq!(n.last_typed, None);
    assert!(d.latest_account_freshness(never).is_none());
}

#[test]
fn walks_through_kept_carried_and_omitted_snapshots_to_typed_or_priced_origin() {
    let mut d = Data::new_file();
    let home = d.add_account("Home", AccountCategory::Property);
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);

    let jun = day(2026, 6, 1);
    let sep = day(2026, 9, 1);
    let oct = day(2026, 10, 1);
    let nov1 = day(2026, 11, 1);
    let nov20 = day(2026, 11, 20);

    d.upsert_snapshot(jun, "", vec![bal(home, 53_251_000, By::Typed), bal(brokerage, 6_000_000, By::Typed)]);
    // Brokerage repriced on Sep 1; home kept.
    d.upsert_snapshot(sep, "", vec![bal(home, 53_251_000, By::Kept), bal(brokerage, 6_400_000, By::Priced)]);
    // Oct 1 omits both (e.g. only another account recorded) — walk must skip it.
    let other = d.add_account("Checking", AccountCategory::Cash);
    d.upsert_snapshot(oct, "", vec![bal(other, 100_000, By::Typed)]);
    // Nov 1 keeps both.
    d.upsert_snapshot(nov1, "", vec![bal(home, 53_251_000, By::Kept), bal(brokerage, 6_400_000, By::Kept)]);
    // Nov 20 carries both forward.
    let latest = d.upsert_snapshot(nov20, "", vec![bal(home, 53_251_000, By::Carried), bal(brokerage, 6_400_000, By::Carried)]);

    let h = d.account_freshness_at(latest, home).unwrap();
    assert_eq!(h.status, BalanceOrigin::Carried);
    assert_eq!(h.meaningful_date, Some(jun));
    assert_eq!(h.meaningful_by, Some(MeaningfulBy::Typed));
    assert_eq!(h.last_typed, Some(jun));

    let b = d.account_freshness_at(latest, brokerage).unwrap();
    assert_eq!(b.status, BalanceOrigin::Carried);
    assert_eq!(b.meaningful_date, Some(sep));
    assert_eq!(b.meaningful_by, Some(MeaningfulBy::Priced));
    assert_eq!(b.last_typed, Some(jun));
}

#[test]
fn deleted_origin_snapshot_never_attributes_balance_to_wrong_date() {
    let mut d = Data::new_file();
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let oct = day(2026, 10, 1);
    let nov1 = day(2026, 11, 1);
    let nov20 = day(2026, 11, 20);

    d.upsert_snapshot(oct, "", vec![bal(checking, 100_000, By::Typed)]);
    let mid = d.upsert_snapshot(nov1, "", vec![bal(checking, 200_000, By::Typed)]);
    let latest = d.upsert_snapshot(nov20, "", vec![bal(checking, 200_000, By::Carried)]);
    // Remove Nov 1: now $2,000 was carried forward, while Oct 1 held $1,000.
    d.delete_snapshot(mid);

    let r = d.account_freshness_at(latest, checking).unwrap();
    assert_eq!(r.status, BalanceOrigin::Carried);
    assert_eq!(r.balance, Some(Money::from_cents(200_000)));
    assert_eq!(r.meaningful_date, None, "must not blame Oct 1 for a $2,000 balance");
    assert_eq!(r.meaningful_by, None);
    assert_eq!(r.last_typed, Some(oct), "Oct 1 is still the last known typed date");
}

#[test]
fn sort_order_puts_missing_then_oldest_carried_then_priced_then_typed() {
    let mut d = Data::new_file();
    let checking = d.add_account("Everyday Checking", AccountCategory::Cash);
    let savings = d.add_account("High-Yield Savings", AccountCategory::Cash);
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    let roth = d.add_account("Roth IRA", AccountCategory::Retirement);
    let home = d.add_account("Home", AccountCategory::Property);
    let car = d.add_account("Subaru Outback", AccountCategory::Vehicle);
    let visa = d.add_account("Visa Signature", AccountCategory::CreditCard);
    let mortgage = d.add_account("Mortgage", AccountCategory::Mortgage);
    let missing = d.add_account("Travel Card", AccountCategory::CreditCard);

    d.upsert_snapshot(day(2026, 6, 1), "", vec![bal(home, 53_251_000, By::Typed)]);
    d.upsert_snapshot(day(2026, 9, 1), "", vec![bal(car, 2_601_756, By::Typed)]);
    d.upsert_snapshot(day(2026, 10, 1), "", vec![bal(brokerage, 6_500_000, By::Typed)]);
    d.upsert_snapshot(
        day(2026, 11, 1),
        "",
        vec![bal(visa, 134_499, By::Typed), bal(roth, 4_600_000, By::Typed), bal(missing, 80_000, By::Typed)],
    );
    let latest = d.upsert_snapshot(
        day(2026, 11, 20),
        "",
        vec![
            bal(home, 53_251_000, By::Carried),
            bal(car, 2_601_756, By::Carried),
            bal(visa, 134_499, By::Carried),
            bal(brokerage, 6_817_685, By::Priced),
            bal(roth, 4_831_594, By::Priced),
            bal(checking, 327_807, By::Typed),
            bal(savings, 3_505_349, By::Typed),
            bal(mortgage, 39_482_892, By::Typed),
        ],
    );

    let f = d.snapshot_freshness(latest, day(2026, 11, 20)).unwrap();
    let names: Vec<&str> = f.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Travel Card",
            "Home",
            "Subaru Outback",
            "Visa Signature",
            "Brokerage",
            "Roth IRA",
            "Everyday Checking",
            "High-Yield Savings",
            "Mortgage",
        ]
    );
    // Travel Card (missing), Home (Jun 1, 172d) and Subaru Outback (Sep 1, 80d) need review;
    // Visa Signature (Nov 1, 19d) is recent carried and stays out of review.
    assert_eq!(f.review, ReviewCounts { old: 2, missing: 1, unknown_date: 0 });
    assert_eq!(f.review_ids(), vec![missing, home, car]);
}

#[test]
fn archived_accounts_excluded_from_attention_and_later_accounts_omitted_from_earlier_snapshots() {
    let mut d = Data::new_file();
    let active = d.add_account("Checking", AccountCategory::Cash);
    let closed = d.add_account("Closed Savings", AccountCategory::Cash);
    let s1 = d.upsert_snapshot(day(2026, 10, 1), "", vec![bal(active, 100_000, By::Typed), bal(closed, 50_000, By::Typed)]);
    let added_later = d.add_account("New Brokerage", AccountCategory::Investment);
    let s2 = d.upsert_snapshot(
        day(2026, 11, 1),
        "",
        vec![
            bal(active, 120_000, By::Typed),
            bal(closed, 50_000, By::Carried),
            bal(added_later, 500_000, By::Typed),
        ],
    );
    d.set_archived(closed, true);

    let today = day(2026, 11, 20);
    // Earlier snapshot s1 does not flag New Brokerage (first recorded on Nov 1) as Missing,
    // and earlier snapshots never claim anything needs review today.
    let f1 = d.snapshot_freshness(s1, today).unwrap();
    assert!(!f1.is_latest);
    assert_eq!(f1.rows.len(), 2);
    assert!(!f1.rows.iter().any(|r| r.account == added_later));
    assert_eq!(f1.counts.missing, 0);
    assert_eq!(f1.review, ReviewCounts::default());
    assert!(f1.review_ids().is_empty());

    // Latest snapshot s2 lists archived Closed Savings (carried from Oct 1, 50 days old),
    // but archived accounts never need review.
    let f2 = d.snapshot_freshness(s2, today).unwrap();
    assert!(f2.is_latest);
    assert_eq!(f2.rows.len(), 3);
    assert_eq!(f2.counts.carried, 1);
    assert_eq!(f2.review, ReviewCounts::default());
    assert!(f2.review_ids().is_empty());
    // Archived row sorts last.
    assert_eq!(f2.rows.last().unwrap().account, closed);
    assert!(!f2.rows.last().unwrap().needs_review(today));

    // An account recorded before an earlier snapshot and omitted in it STILL shows as Missing,
    // and needs review while s3 is the latest snapshot.
    let s3 = d.upsert_snapshot(day(2026, 11, 20), "", vec![bal(active, 130_000, By::Typed)]);
    let f3 = d.snapshot_freshness(s3, today).unwrap();
    assert_eq!(f3.rows.len(), 2);
    assert_eq!(f3.review_ids(), vec![added_later]);
    // Once s4 becomes latest, s3 is historical: added_later stays Missing in s3, but s3 no
    // longer claims anything needs review today.
    let _s4 = d.upsert_snapshot(day(2026, 12, 1), "", vec![bal(active, 140_000, By::Typed), bal(added_later, 510_000, By::Typed)]);
    let f3_mid = d.snapshot_freshness(s3, day(2026, 12, 1)).unwrap();
    assert!(!f3_mid.is_latest);
    assert_eq!(f3_mid.counts.missing, 1);
    assert_eq!(f3_mid.review, ReviewCounts::default());
    assert!(f3_mid.review_ids().is_empty());
}

#[test]
fn previous_balance_before_ignores_target_date_and_excluded_snapshot() {
    let mut d = Data::new_file();
    let checking = d.add_account("Checking", AccountCategory::Cash);
    let oct = d.upsert_snapshot(day(2026, 10, 1), "", vec![bal(checking, 100_000, By::Typed)]);
    let nov1 = d.upsert_snapshot(day(2026, 11, 1), "", vec![bal(checking, 200_000, By::Typed)]);
    let _nov20 = d.upsert_snapshot(day(2026, 11, 20), "", vec![bal(checking, 300_000, By::Typed)]);

    assert_eq!(d.previous_balance_before(day(2026, 11, 20), checking, None), Some(Money::from_cents(200_000)));
    assert_eq!(d.previous_balance_before(day(2026, 11, 20), checking, Some(nov1)), Some(Money::from_cents(100_000)));
    assert_eq!(d.previous_balance_before(day(2026, 10, 1), checking, None), None);
    assert_eq!(d.previous_balance_before(day(2026, 11, 1), checking, Some(oct)), None);
}
