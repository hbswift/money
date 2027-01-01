use super::*;
use crate::books::folder::{ReadError, parse};
use crate::model::{AccountCategory, AccountId, Balance, Data, Date, LEVEL, Money, Snapshot, SnapshotId, household};

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn acc_id(d: &Data, name: &str) -> AccountId {
    d.accounts.iter().find(|a| a.name == name).map(|a| a.id).unwrap_or_else(|| panic!("account {name}"))
}

fn home_split() -> Data {
    let mut d = household::household();
    let brok = acc_id(&d, "Brokerage");
    d.set_breakdown(
        brok,
        Some(Breakdown {
            starts_at: None,
            asset_class: None,
            split: Some(ClassSplit { second_class: AssetClass::Commodities, share_bps: 5000 }),
        }),
    );
    d
}

#[test]
fn home_worked_example_matches_figures_json_to_the_cent() {
    let d = home_split();
    let rep = d.net_worth_overview().expect("latest snapshot exists");
    assert_eq!(rep.date, on(2026, 11, 1));
    assert_eq!(rep.customized_count, 1);
    assert_eq!(rep.customized_label(), "1 account customized");

    let liq = rep.tier(Tier::Liquid);
    assert_eq!(liq.assets, Money::from_cents(10_650_841));
    assert_eq!(liq.debts, Money::from_cents(134_499));
    assert_eq!(liq.net, Money::from_cents(10_516_342));

    let inv = rep.tier(Tier::Investable);
    assert_eq!(inv.assets, Money::from_cents(32_489_774));
    assert_eq!(inv.debts, Money::from_cents(134_499));
    assert_eq!(inv.net, Money::from_cents(32_355_275));

    let tot = rep.tier(Tier::Total);
    assert_eq!(tot.assets, Money::from_cents(88_342_530));
    assert_eq!(tot.debts, Money::from_cents(42_154_930));
    assert_eq!(tot.net, Money::from_cents(46_187_600));

    // Exact equality to Snapshot::totals and sidebar Overview.
    let snap_totals = d.current_totals();
    assert_eq!((tot.assets, tot.debts, tot.net), (snap_totals.assets, snap_totals.liabilities, snap_totals.net_worth));

    // Class table in descending All assets order, tie broken by display label.
    let got: Vec<_> = rep
        .classes
        .iter()
        .map(|c| (c.class, c.all.cents(), c.all_share.as_str(), c.liquid.map(Money::cents), c.liquid_share.as_deref()))
        .collect();
    assert_eq!(
        got,
        vec![
            (AssetClass::RealEstate, 53_251_000, "60.3%", None, None),
            (AssetClass::Retirement, 21_838_933, "24.7%", None, None),
            (AssetClass::Cash, 3_833_156, "4.3%", Some(3_833_156), Some("36.0%")),
            (AssetClass::Commodities, 3_408_843, "3.9%", Some(3_408_843), Some("32.0%")),
            (AssetClass::Taxable, 3_408_842, "3.9%", Some(3_408_842), Some("32.0%")),
            (AssetClass::Vehicles, 2_601_756, "2.9%", None, None),
        ]
    );
    assert_eq!(rep.debt_summary(crate::model::MoneyFmt::visible("$")), "Credit cards reduce all three figures. Loans and mortgages reduce total only.");
}

#[test]
fn loan_exception_card_credit_overdraft_missing_and_onlydebt() {
    // 1. Loan exception (window 144/145): Student Loan in Investable.
    let mut d = household::household();
    let sl = acc_id(&d, "Student Loan");
    d.set_breakdown(sl, Some(Breakdown { starts_at: Some(Tier::Investable), ..Default::default() }));
    let rep = d.net_worth_overview().unwrap();
    assert_eq!(rep.tier(Tier::Investable).debts, Money::from_cents(1_211_251));
    assert_eq!(rep.tier(Tier::Investable).net, Money::from_cents(31_278_523));
    assert_eq!(rep.tier(Tier::Liquid).net, Money::from_cents(10_516_342));
    assert_eq!(rep.tier(Tier::Total).net, Money::from_cents(46_187_600));
    assert!(rep.debt_summary(crate::model::MoneyFmt::visible("$")).contains("Student Loan reduces investable and total"));

    // 2. Card in credit (window 155): Visa -$120.00.
    let mut d = Data::new_file();
    let chk = d.add_account("Everyday Checking", AccountCategory::Cash);
    let sav = d.add_account("High-Yield Savings", AccountCategory::Cash);
    let brk = d.add_account("Brokerage", AccountCategory::Investment);
    let visa = d.add_account("Visa Signature", AccountCategory::CreditCard);
    d.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: chk, amount: Money::from_cents(327_807), by: Default::default() },
            Balance { account: sav, amount: Money::from_cents(3_505_349), by: Default::default() },
            Balance { account: brk, amount: Money::from_cents(6_817_685), by: Default::default() },
            Balance { account: visa, amount: Money::from_cents(-12_000), by: Default::default() },
        ],
    );
    let rep = d.net_worth_overview().unwrap();
    assert_eq!(rep.tier(Tier::Liquid).net, Money::from_cents(10_662_841));
    assert_eq!(rep.debt_summary(crate::model::MoneyFmt::visible("$")), "Your Visa Signature credit adds to all three figures.");

    // 3. Overdraft (window 160): Checking -$250, Savings $35,053.49, Visa $1,344.99.
    let mut d = Data::new_file();
    let chk = d.add_account("Everyday Checking", AccountCategory::Cash);
    let sav = d.add_account("High-Yield Savings", AccountCategory::Cash);
    let visa = d.add_account("Visa Signature", AccountCategory::CreditCard);
    d.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: chk, amount: Money::from_cents(-25_000), by: Default::default() },
            Balance { account: sav, amount: Money::from_cents(3_505_349), by: Default::default() },
            Balance { account: visa, amount: Money::from_cents(134_499), by: Default::default() },
        ],
    );
    let rep = d.net_worth_overview().unwrap();
    assert_eq!(rep.tier(Tier::Liquid).positive_assets, Money::from_cents(3_505_349));
    assert_eq!(rep.tier(Tier::Liquid).assets, Money::from_cents(3_480_349));
    assert_eq!(rep.tier(Tier::Liquid).net, Money::from_cents(3_345_850));
    assert_eq!(rep.tier(Tier::Liquid).overdrafts, Money::from_cents(-25_000));
    assert_eq!(rep.debt_summary(crate::model::MoneyFmt::visible("$")), "Your overdraft and Visa Signature reduce all three figures.");

    // 4. Missing Brokerage (window 158): omitted on Nov 1 even though Oct 1 had it.
    let mut d = household::household();
    let brok = acc_id(&d, "Brokerage");
    d.snapshots.last_mut().unwrap().balances.retain(|b| b.account != brok);
    let rep = d.net_worth_overview().unwrap();
    assert_eq!(rep.tier(Tier::Total).net, Money::from_cents(39_369_915));
    assert_eq!(rep.missing_active, vec![brok]);

    // 5. onlydebt fixture: 401(k) + Visa only -> zero liquid assets, negative liquid net.
    let mut d = Data::new_file();
    let k401 = d.add_account("401(k)", AccountCategory::Retirement);
    let visa = d.add_account("Visa Signature", AccountCategory::CreditCard);
    d.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: k401, amount: Money::from_cents(17_007_339), by: Default::default() },
            Balance { account: visa, amount: Money::from_cents(134_499), by: Default::default() },
        ],
    );
    let rep = d.net_worth_overview().unwrap();
    assert_eq!(rep.tier(Tier::Liquid).net, Money::from_cents(-134_499));
    assert_eq!(rep.tier(Tier::Investable).net, Money::from_cents(16_872_840));
    assert_eq!(rep.tier(Tier::Liquid).positive_assets, Money::ZERO);
}

#[test]
fn split_penny_rounding_tiny_shares_and_overflow_safety() {
    // 1 cent at 50%: second gets 1 cent, primary gets 0.
    let half = ClassSplit { second_class: AssetClass::Commodities, share_bps: 5000 };
    assert_eq!(half.split_balance(Money::from_cents(1)), (Money::ZERO, Money::from_cents(1)));
    // 1 cent at 49.99%: floor((1 * 4999 + 5000) / 10000) = 0 -> primary gets 1, second gets 0.
    let under = ClassSplit { second_class: AssetClass::Commodities, share_bps: 4999 };
    assert_eq!(under.split_balance(Money::from_cents(1)), (Money::from_cents(1), Money::ZERO));
    // Dormant below zero.
    assert_eq!(half.split_balance(Money::from_cents(-500)), (Money::ZERO, Money::ZERO));
    // Overflow-safe at MAX_CENTS.
    let big = Money::from_cents(crate::model::MAX_CENTS);
    let (p, s) = ClassSplit { second_class: AssetClass::Commodities, share_bps: 9999 }.split_balance(big);
    assert_eq!(p + s, big);
    assert!(p.is_positive() && s.is_positive());

    // Tiny nonzero share displays "<0.1%".
    assert_eq!(share_words(Money::from_cents(1), Money::from_cents(100_000)), "<0.1%");
    assert_eq!(share_words(Money::from_cents(50), Money::from_cents(100_000)), "<0.1%");
    assert_eq!(share_words(Money::from_cents(51), Money::from_cents(100_000)), "0.1%");
}

#[test]
fn parse_share_bps_and_formatting() {
    assert_eq!(parse_share_bps("50"), Ok(5000));
    assert_eq!(parse_share_bps("50%"), Ok(5000));
    assert_eq!(parse_share_bps("0.01"), Ok(1));
    assert_eq!(parse_share_bps("99.99"), Ok(9999));
    assert_eq!(parse_share_bps("12.5"), Ok(1250));
    assert_eq!(parse_share_bps(""), Err(ShareError::Empty));
    assert_eq!(parse_share_bps("0"), Err(ShareError::OutOfRange));
    assert_eq!(parse_share_bps("100"), Err(ShareError::OutOfRange));
    assert_eq!(parse_share_bps("-5"), Err(ShareError::OutOfRange));
    assert_eq!(parse_share_bps("12.345"), Err(ShareError::TooManyDecimals));

    assert_eq!(format_bps(5000), "50%");
    assert_eq!(format_bps(1250), "12.5%");
    assert_eq!(format_bps(3333), "33.33%");
}

#[test]
fn wire_format_omits_defaults_and_rejects_invalid_splits() {
    let d = Data::new_file();
    let json = serde_json::to_string(&d).unwrap();
    assert!(!json.contains("breakdown"));

    let mut d = Data::new_file();
    let brk = d.add_account("Brokerage", AccountCategory::Investment);
    d.set_breakdown(brk, Some(Breakdown { starts_at: Some(Tier::Liquid), asset_class: Some(AssetClass::Taxable), split: None }));
    assert!(d.account(brk).unwrap().breakdown.is_none(), "defaults are omitted");

    d.set_breakdown(
        brk,
        Some(Breakdown {
            starts_at: None,
            asset_class: None,
            split: Some(ClassSplit { second_class: AssetClass::Commodities, share_bps: 5000 }),
        }),
    );
    let val: serde_json::Value = serde_json::to_value(&d).unwrap();
    assert_eq!(
        val["accounts"][0]["breakdown"],
        serde_json::json!({"split": {"second_class": "commodities", "share_bps": 5000}})
    );
    let round = parse(serde_json::to_string(&d).unwrap().as_bytes()).unwrap();
    assert_eq!(round, d);

    // Invalid same-class split is rejected as Damaged at this level and Newer at the next.
    let mut bad = val.clone();
    bad["accounts"][0]["breakdown"] = serde_json::json!({"split": {"second_class": "taxable", "share_bps": 5000}});
    assert!(matches!(parse(bad.to_string().as_bytes()), Err(ReadError::Damaged(_))));
    bad["level"] = serde_json::json!(LEVEL + 1);
    assert!(matches!(parse(bad.to_string().as_bytes()), Err(ReadError::Newer(_))));

    // Out-of-range share_bps (0 or 10000) is rejected.
    let mut zero_share = val.clone();
    zero_share["accounts"][0]["breakdown"] = serde_json::json!({"split": {"second_class": "commodities", "share_bps": 0}});
    assert!(matches!(parse(zero_share.to_string().as_bytes()), Err(ReadError::Damaged(_))));

    // Liability with asset_class or split is rejected.
    let mut d_debt = Data::new_file();
    d_debt.add_account("Loan", AccountCategory::Loan);
    let mut bad_debt = serde_json::to_value(&d_debt).unwrap();
    bad_debt["accounts"][0]["breakdown"] = serde_json::json!({"asset_class": "cash"});
    assert!(matches!(parse(bad_debt.to_string().as_bytes()), Err(ReadError::Damaged(_))));

    // Unknown key inside breakdown is caught by serde_ignored.
    let mut extra_key = val.clone();
    extra_key["accounts"][0]["breakdown"] = serde_json::json!({"starts_at": "investable", "future_flag": true});
    assert!(matches!(parse(extra_key.to_string().as_bytes()), Err(ReadError::Damaged(_))));
}

#[test]
fn archived_balance_counts_and_missing_archived_gives_no_warning() {
    let mut d = household::household();
    let hys = acc_id(&d, "High-Yield Savings");
    d.set_archived(hys, true);
    let rep = d.net_worth_overview().unwrap();
    assert_eq!(rep.archived_recorded, vec![hys]);
    assert!(rep.missing_active.is_empty());
    // Credit Union Savings is archived and missing on Nov 1: produces no warning and no review row.
    assert!(rep.review.iter().all(|r| r.name != "Credit Union Savings"));
    assert!(rep.review.iter().any(|r| r.account == hys && r.archived));
}

#[test]
fn duplicate_account_id_reconciles_to_snapshot_totals_without_duplicates() {
    let mut d = Data::new_file();
    let chk = d.add_account("Checking", AccountCategory::Cash);
    // Hand-edited duplicate Account with same id and duplicate Balance entry.
    let mut dup = d.account(chk).unwrap().clone();
    dup.name = "Duplicate Checking".into();
    d.accounts.push(dup);
    d.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: chk, amount: Money::from_units(1_000), by: Default::default() },
            Balance { account: chk, amount: Money::from_units(250), by: Default::default() },
        ],
    );
    let rep = d.net_worth_overview().unwrap();
    let snap_tot = d.current_totals();
    let tot = rep.tier(Tier::Total);
    assert_eq!((tot.assets, tot.debts, tot.net), (snap_tot.assets, snap_tot.liabilities, snap_tot.net_worth));
    assert_eq!(tot.net, Money::from_units(1_250));
    assert_eq!(rep.review.len(), 1, "review deduplicates repeated account ids");
    assert_eq!(rep.review[0].name, "Checking");
    let contribs = d.class_contributors(AssetClass::Cash);
    assert_eq!(contribs.len(), 1);
    assert_eq!(contribs[0].all_part, Money::from_units(1_250));
}

#[test]
fn recorded_zero_coexists_with_blank_active_account_on_latest_snapshot() {
    let mut d = Data::new_file();
    let zero_acc = d.add_account("Empty Checking", AccountCategory::Cash);
    let blank_acc = d.add_account("Blank Brokerage", AccountCategory::Investment);
    d.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![Balance { account: zero_acc, amount: Money::ZERO, by: Default::default() }],
    );
    let rep = d.net_worth_overview().unwrap();
    assert_eq!(rep.recorded_count, 1);
    assert_eq!(rep.missing_active, vec![blank_acc]);
    assert_eq!(rep.tier(Tier::Liquid).assets, Money::ZERO);
    assert_eq!(rep.tier(Tier::Liquid).asset_entries.len(), 1);
    assert_eq!(rep.tier(Tier::Liquid).asset_entries[0].account, zero_acc);
    assert!(rep.classes.is_empty(), "$0.00 balance gets no pie slice");
}

#[test]
fn duplicate_snapshot_id_is_deduplicated_on_normalize() {
    let mut d = Data::new_file();
    let chk = d.add_account("Checking", AccountCategory::Cash);
    let sav = d.add_account("Savings", AccountCategory::Cash);
    let jan_id = d.upsert_snapshot(
        on(2026, 1, 1),
        "",
        vec![
            Balance { account: chk, amount: Money::from_units(100), by: Default::default() },
            Balance { account: sav, amount: Money::from_units(50), by: Default::default() },
        ],
    );
    d.snapshots.push(Snapshot {
        id: jan_id,
        date: on(2026, 2, 1),
        note: String::new(),
        balances: vec![Balance { account: chk, amount: Money::from_units(200), by: Default::default() }],
    });
    d.normalize();
    assert_eq!(d.snapshots.len(), 2);
    assert_ne!(d.snapshots[0].id, d.snapshots[1].id, "duplicate snapshot IDs across dates are made unique");
    let latest = d.latest_snapshot().unwrap();
    assert_eq!(latest.date, on(2026, 2, 1));
    assert_eq!(latest.id, jan_id, "latest snapshot retains its id");
    assert_eq!(d.snapshot(latest.id).unwrap().date, on(2026, 2, 1));
    let rep = d.net_worth_overview().unwrap();
    assert_eq!(rep.snapshot_id, latest.id);
    assert_eq!(rep.tier(Tier::Total).net, Money::from_units(200));

    // Even u64::MAX duplicate IDs terminate and deduplicate safely.
    d.snapshots[0].id = SnapshotId(u64::MAX);
    d.snapshots[1].id = SnapshotId(u64::MAX);
    d.normalize();
    assert_ne!(d.snapshots[0].id, d.snapshots[1].id);
    assert_eq!(d.latest_snapshot().unwrap().id, SnapshotId(u64::MAX));

    // Saved vs grew `paid_in` on an unambiguous adjacent pair `[Jan(41), Feb(42), Mar(41)]` is preserved across dedup and prune.
    let mut d2 = Data::new_file();
    let a = d2.add_account("Checking", AccountCategory::Cash);
    d2.snapshots = vec![
        Snapshot { id: SnapshotId(41), date: on(2026, 1, 1), note: String::new(), balances: vec![Balance { account: a, amount: Money::from_units(100), by: Default::default() }] },
        Snapshot { id: SnapshotId(42), date: on(2026, 2, 1), note: String::new(), balances: vec![Balance { account: a, amount: Money::from_units(600), by: Default::default() }] },
        Snapshot { id: SnapshotId(41), date: on(2026, 3, 1), note: String::new(), balances: vec![Balance { account: a, amount: Money::from_units(700), by: Default::default() }] },
    ];
    d2.paid_in.push(crate::model::saved::PaidIn {
        account: a,
        from: SnapshotId(41),
        to: SnapshotId(42),
        amount: Some(Money::from_units(500)),
        adjustment: None,
    });
    d2.normalize();
    d2.prune_paid_in();
    assert_eq!(d2.paid_in.len(), 1, "unambiguous Jan->Feb contribution survives dedup and prune");
    assert_eq!(d2.paid_in[0].from, d2.snapshots[0].id);
    assert_eq!(d2.paid_in[0].to, d2.snapshots[1].id);
    assert_ne!(d2.snapshots[0].id, d2.snapshots[2].id);
}

#[test]
fn overdraft_and_credit_debt_copy_stays_accurate() {
    // 1. Overdraft with default debts keeps the category debt rule and appends the overdraft clause.
    let mut d = household::household();
    let chk = acc_id(&d, "Everyday Checking");
    if let Some(last) = d.snapshots.last_mut()
        && let Some(b) = last.balances.iter_mut().find(|b| b.account == chk)
    {
        b.amount = Money::from_units(-50);
    }
    let summary = d.net_worth_overview().unwrap().debt_summary(crate::model::MoneyFmt::visible("$"));
    assert!(summary.contains("Credit cards reduce all three figures. Loans and mortgages reduce total only."), "summary: {summary}");
    assert!(summary.contains("Everyday Checking overdraft ($50.00)"), "summary: {summary}");

    // 2. Multiple overdrafts with no debts include count and combined amount.
    let mut d2 = Data::new_file();
    let a1 = d2.add_account("Checking", AccountCategory::Cash);
    let a2 = d2.add_account("Savings", AccountCategory::Cash);
    d2.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: a1, amount: Money::from_units(-250), by: Default::default() },
            Balance { account: a2, amount: Money::from_units(-100), by: Default::default() },
        ],
    );
    assert_eq!(d2.net_worth_overview().unwrap().debt_summary(crate::model::MoneyFmt::visible("$")), "2 overdrawn accounts totaling $350.00 reduce net worth.");

    // 3. Customized credit debt says "plus ... credit", never "less".
    let mut d3 = Data::new_file();
    let c = d3.add_account("Checking", AccountCategory::Cash);
    let v = d3.add_account("Visa", AccountCategory::CreditCard);
    d3.set_breakdown(v, Some(Breakdown { starts_at: Some(Tier::Investable), asset_class: None, split: None }));
    d3.upsert_snapshot(
        on(2026, 11, 1),
        "",
        vec![
            Balance { account: c, amount: Money::from_units(1_000), by: Default::default() },
            Balance { account: v, amount: Money::from_units(-120), by: Default::default() },
        ],
    );
    let rep3 = d3.net_worth_overview().unwrap();
    assert_eq!(rep3.tier(Tier::Investable).net, Money::from_units(1_120));
    let mem = rep3.tier_membership_summary(Tier::Investable, crate::model::MoneyFmt::visible("$"));
    assert_eq!(mem, "Includes Checking, plus Visa credit.");

    // 4. Fallback debt summary + overdraft separates sentences with a period.
    let mut d4 = household::household();
    let chk4 = acc_id(&d4, "Everyday Checking");
    let visa4 = acc_id(&d4, "Visa Signature");
    if let Some(last) = d4.snapshots.last_mut() {
        for b in &mut last.balances {
            if b.account == chk4 { b.amount = Money::from_units(-50); }
            if b.account == visa4 { b.amount = Money::from_units(-120); }
        }
    }
    let s4 = d4.net_worth_overview().unwrap().debt_summary(crate::model::MoneyFmt::visible("$"));
    assert!(s4.contains(". Your Everyday Checking overdraft ($50.00)"), "fallback + overdraft needs period: {s4}");

    // 5. Four credits do not repeat "credit", and $0.00 recorded debt is never erased.
    let mut d5 = Data::new_file();
    let mut b5 = Vec::new();
    for i in 1..=4 {
        let id = d5.add_account(&format!("Card {i}"), AccountCategory::CreditCard);
        b5.push(Balance { account: id, amount: Money::from_units(-10 * i), by: Default::default() });
    }
    d5.upsert_snapshot(on(2026, 11, 1), "", b5);
    let m5 = d5.net_worth_overview().unwrap().tier_membership_summary(Tier::Liquid, crate::model::MoneyFmt::visible("$"));
    assert_eq!(m5, "No assets, plus 4 credits (Credit card).");

    let mut d6 = Data::new_file();
    let v0 = d6.add_account("Visa", AccountCategory::CreditCard);
    d6.upsert_snapshot(on(2026, 11, 1), "", vec![Balance { account: v0, amount: Money::ZERO, by: Default::default() }]);
    assert_eq!(d6.net_worth_overview().unwrap().tier_membership_summary(Tier::Liquid, crate::model::MoneyFmt::visible("$")), "No assets, less Visa.");

    // 6. Colliding archived + active debt names across different tiers fall back to exact amounts.
    let mut d7 = Data::new_file();
    let old_v = d7.add_account("Visa", AccountCategory::CreditCard);
    d7.set_archived(old_v, true);
    let new_v = d7.add_account("Visa", AccountCategory::CreditCard);
    d7.set_breakdown(new_v, Some(Breakdown { starts_at: Some(Tier::Total), asset_class: None, split: None }));
    d7.upsert_snapshot(on(2026, 11, 1), "", vec![
        Balance { account: old_v, amount: Money::from_units(100), by: Default::default() },
        Balance { account: new_v, amount: Money::from_units(200), by: Default::default() },
    ]);
    let s7 = d7.net_worth_overview().unwrap().debt_summary(crate::model::MoneyFmt::visible("$"));
    assert!(s7.starts_with("Debts deducted"), "duplicate debt names across tiers must disambiguate: {s7}");
}
