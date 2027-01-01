//! Headless scenes for Balance dates and Update balances provenance.

use super::{AccountsView, FreshnessFilter, Tab};
use crate::app::{App, Route, Scene};
use crate::model::holdings::{HoldingInput, Quantity};
use crate::model::prices::{Ask, By, Price, Quote};
use crate::model::{AccountCategory, Balance, Data, Date, Money, demo};

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(demo::today)
}

fn bal(account: crate::model::AccountId, cents: i64, by: By) -> Balance {
    Balance { account, amount: Money::from_cents(cents), by }
}

/// A household book on Nov 20, 2026 with 3 typed, 2 prices refreshed, and 3 carried forward
/// balances: Home (Jun 1, >30 days), Subaru Outback (Sep 1, >30 days), and Visa Signature
/// (Nov 1, 19 days — recent carried, not listed for review).
pub(super) fn freshness_sample() -> Data {
    let mut d = Data::new_file();
    d.allow_prices_in("USD");
    let checking = d.add_account("Everyday Checking", AccountCategory::Cash);
    let savings = d.add_account("High-Yield Savings", AccountCategory::Cash);
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    let roth = d.add_account("Roth IRA", AccountCategory::Retirement);
    let home = d.add_account("Home", AccountCategory::Property);
    let car = d.add_account("Subaru Outback", AccountCategory::Vehicle);
    let visa = d.add_account("Visa Signature", AccountCategory::CreditCard);
    let mortgage = d.add_account("Mortgage", AccountCategory::Mortgage);

    d.upsert_snapshot(
        day(2026, 6, 1),
        "Summer check-in",
        vec![
            bal(checking, 295_000, By::Typed),
            bal(savings, 3_120_000, By::Typed),
            bal(brokerage, 6_180_000, By::Typed),
            bal(roth, 4_390_000, By::Typed),
            bal(home, 53_251_000, By::Typed),
            bal(car, 2_720_000, By::Typed),
            bal(visa, 98_500, By::Typed),
            bal(mortgage, 40_120_000, By::Typed),
        ],
    );
    d.upsert_snapshot(
        day(2026, 9, 1),
        "",
        vec![
            bal(checking, 310_400, By::Typed),
            bal(savings, 3_300_000, By::Typed),
            bal(brokerage, 6_410_000, By::Typed),
            bal(roth, 4_520_000, By::Typed),
            bal(home, 53_251_000, By::Kept),
            bal(car, 2_601_756, By::Typed),
            bal(visa, 118_200, By::Typed),
            bal(mortgage, 39_800_000, By::Typed),
        ],
    );
    d.upsert_snapshot(
        day(2026, 10, 1),
        "",
        vec![
            bal(checking, 318_900, By::Typed),
            bal(savings, 3_410_000, By::Typed),
            bal(brokerage, 6_540_000, By::Typed),
            bal(roth, 4_610_000, By::Typed),
            bal(home, 53_251_000, By::Kept),
            bal(car, 2_601_756, By::Kept),
            bal(visa, 121_050, By::Typed),
            bal(mortgage, 39_640_000, By::Typed),
        ],
    );
    d.upsert_snapshot(
        day(2026, 11, 1),
        "",
        vec![
            bal(checking, 321_500, By::Typed),
            bal(savings, 3_460_000, By::Typed),
            bal(brokerage, 6_695_000, By::Priced),
            bal(roth, 4_715_000, By::Typed),
            bal(home, 53_251_000, By::Kept),
            bal(car, 2_601_756, By::Kept),
            bal(visa, 134_499, By::Typed),
            bal(mortgage, 39_561_000, By::Typed),
        ],
    );
    d.upsert_snapshot(
        day(2026, 11, 20),
        "",
        vec![
            bal(checking, 327_807, By::Typed),
            bal(savings, 3_505_349, By::Typed),
            bal(brokerage, 6_817_685, By::Priced),
            bal(roth, 4_831_594, By::Priced),
            bal(home, 53_251_000, By::Carried),
            bal(car, 2_601_756, By::Carried),
            bal(visa, 134_499, By::Carried),
            bal(mortgage, 39_482_892, By::Typed),
        ],
    );
    d
}

/// A book showing every balance-freshness distinction side by side: confirmed unchanged,
/// old kept unchanged (Oct 15, >30 days), recent carried forward (Nov 1, 19 days), recorded
/// $0.00, missing balance, prices refreshed, and a card in credit.
fn mixed_origins_sample() -> Data {
    let mut d = Data::new_file();
    let checking = d.add_account("Everyday Checking", AccountCategory::Cash);
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    let home = d.add_account("Home", AccountCategory::Property);
    let car = d.add_account("Subaru Outback", AccountCategory::Vehicle);
    let zero_card = d.add_account("Paid Off Card", AccountCategory::CreditCard);
    let missing_card = d.add_account("Travel Card", AccountCategory::CreditCard);
    let credit_card = d.add_account("Store Card", AccountCategory::CreditCard);

    d.upsert_snapshot(
        day(2026, 10, 15),
        "",
        vec![
            bal(checking, 315_000, By::Typed),
            bal(brokerage, 6_400_000, By::Typed),
            bal(home, 53_251_000, By::Typed),
            bal(car, 2_650_000, By::Typed),
            bal(zero_card, 50_000, By::Typed),
            bal(missing_card, 72_000, By::Typed),
            bal(credit_card, 0, By::Typed),
        ],
    );
    d.upsert_snapshot(
        day(2026, 11, 1),
        "",
        vec![
            bal(checking, 327_807, By::Typed),
            bal(brokerage, 6_500_000, By::Typed),
            bal(home, 53_251_000, By::Kept),
            bal(car, 2_601_756, By::Typed),
            bal(zero_card, 42_000, By::Typed),
            bal(missing_card, 84_500, By::Typed),
            bal(credit_card, -12_000, By::Typed),
        ],
    );
    d.upsert_snapshot(
        day(2026, 11, 20),
        "",
        vec![
            // Retyped same amount: confirmed unchanged.
            bal(checking, 327_807, By::Typed),
            bal(brokerage, 6_817_685, By::Priced),
            // Kept from Oct 15 (36 days old -> needs review).
            bal(home, 53_251_000, By::Kept),
            // Carried from Nov 1 (19 days old -> recent, does not need review).
            bal(car, 2_601_756, By::Carried),
            // Explicit recorded zero.
            bal(zero_card, 0, By::Typed),
            // missing_card omitted from Nov 20 snapshot -> needs review.
            bal(credit_card, -12_000, By::Typed),
        ],
    );
    d
}

/// Three recent carried balances (all within 30 days) after a price refresh: none needs review.
fn recent_carried_sample() -> Data {
    let mut d = Data::new_file();
    d.allow_prices_in("USD");
    let checking = d.add_account("Everyday Checking", AccountCategory::Cash);
    let savings = d.add_account("High-Yield Savings", AccountCategory::Cash);
    let visa = d.add_account("Visa Signature", AccountCategory::CreditCard);
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    let roth = d.add_account("Roth IRA", AccountCategory::Retirement);

    d.upsert_snapshot(
        day(2026, 10, 21),
        "",
        vec![
            bal(checking, 310_000, By::Typed),
            bal(savings, 3_460_000, By::Typed),
            bal(visa, 120_000, By::Typed),
            bal(brokerage, 6_500_000, By::Typed),
            bal(roth, 4_600_000, By::Typed),
        ],
    );
    d.upsert_snapshot(
        day(2026, 11, 19),
        "",
        vec![
            bal(checking, 327_807, By::Typed),
            bal(savings, 3_460_000, By::Kept),
            bal(visa, 134_499, By::Typed),
            bal(brokerage, 6_700_000, By::Typed),
            bal(roth, 4_750_000, By::Typed),
        ],
    );
    d.upsert_snapshot(
        day(2026, 11, 20),
        "",
        vec![
            bal(checking, 327_807, By::Carried),
            bal(savings, 3_460_000, By::Carried),
            bal(visa, 134_499, By::Carried),
            bal(brokerage, 6_817_685, By::Priced),
            bal(roth, 4_831_594, By::Priced),
        ],
    );
    d
}

/// Price refresh today updates Brokerage and carries yesterday's Everyday Checking balance.
pub(super) fn yesterday_carried_sample() -> Data {
    let mut d = Data::new_file();
    d.allow_prices_in("USD");
    let checking = d.add_account("Everyday Checking", AccountCategory::Cash);
    let brokerage = d.add_account("Brokerage", AccountCategory::Investment);
    d.upsert_snapshot(
        day(2026, 11, 19),
        "",
        vec![bal(checking, 327_807, By::Typed), bal(brokerage, 6_500_000, By::Typed)],
    );
    d.add_holding(
        brokerage,
        HoldingInput {
            ticker: "VTI".into(),
            quantity: Quantity::parse("100").unwrap_or_default(),
            value: Money::from_cents(2_800_000),
            ..Default::default()
        },
    );
    let answers = [(
        Ask::Ticker("VTI".into()),
        Ok(Quote { price: Price::sample(296.10), currency: "USD".into(), at: 1_795_190_400 }),
    )];
    d.apply_prices(day(2026, 11, 20), &answers, "USD");
    d
}

pub const SCENES: &[Scene] = &[
    ("networth-balance-dates", |s| {
        *s = App::scene(freshness_sample(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.accounts_view = AccountsView::Freshness;
    }),
    ("networth-balance-dates-filtered", |s| {
        *s = App::scene(freshness_sample(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.accounts_view = AccountsView::Freshness;
        s.networth.freshness_filter = FreshnessFilter::Attention;
    }),
    ("networth-balance-dates-mixed", |s| {
        *s = App::scene(mixed_origins_sample(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.accounts_view = AccountsView::Freshness;
    }),
    ("networth-balance-dates-all-typed", |s| {
        *s = App::scene(demo::data(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.accounts_view = AccountsView::Freshness;
    }),
    ("networth-balance-dates-recent", |s| {
        *s = App::scene(recent_carried_sample(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.accounts_view = AccountsView::Freshness;
    }),
    ("networth-balance-dates-long", |s| {
        *s = App::scene(demo::extreme(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.accounts_view = AccountsView::Freshness;
    }),
    ("networth-update-review", |s| {
        *s = App::scene(freshness_sample(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.accounts_view = AccountsView::Freshness;
        if let Some(latest) = s.data.latest_snapshot().map(|x| x.id)
            && let Some(rep) = s.data.snapshot_freshness(latest, s.today)
        {
            let label = super::freshness_copy::review_filter_label(rep.review);
            s.open_update_balances_review(rep.review_ids(), label);
        }
    }),
    ("networth-account-carried", |s| {
        *s = App::scene(yesterday_carried_sample(), Route::NetWorth);
        s.networth.tab = Tab::Accounts;
        s.networth.accounts_view = AccountsView::Freshness;
        s.networth.account = s.data.accounts.iter().find(|a| a.name == "Everyday Checking").map(|a| a.id);
    }),
];
