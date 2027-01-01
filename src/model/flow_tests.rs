use super::*;
use crate::model::demo;
use crate::model::expenses::BillInput;
use crate::model::Date;

fn cat_id(d: &Data, name: &str) -> CategoryId {
    d.categories.iter().find(|c| c.name == name).map(|c| c.id).expect("category")
}

fn add_bill(d: &mut Data, date: Date, category: CategoryId, cents: i64) {
    d.add_bill(BillInput {
        date,
        category,
        amount: Money::from_cents(cents),
        payee: String::new(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });
}

#[test]
fn demo_year_flow_matches_design_totals_and_shares() {
    let d = demo::data();
    let flow = d.spending_flow(Period::year(2026), Scope::All, 9);
    assert!(flow.refunds.is_empty());
    assert!(flow.overflow.is_empty());
    assert_eq!(flow.positive_total, Money::from_cents(2_143_337));
    assert_eq!(flow.net_total, Money::from_cents(2_143_337));
    assert_eq!(flow.net_total, d.total(Period::year(2026), Scope::All));
    assert_eq!(flow.total_bills, 199);
    let actual: Vec<(&str, i64, u32)> = flow.items.iter()
        .map(|i| (i.label.as_str(), i.amount.cents(), i.share_tenths))
        .collect();
    assert_eq!(
        actual,
        [
            ("Groceries", 647_822, 302),
            ("Utilities", 474_213, 221),
            ("Insurance", 323_000, 151),
            ("Housing", 313_500, 146),
            ("Transport", 158_404, 74),
            ("Health", 99_559, 47),
            ("Other", 94_422, 44),
            ("Subscriptions", 32_417, 15),
        ]
    );
    assert_eq!(flow.items[1].kind, FlowKind::Utilities);
    let share_sum: u32 = flow.items.iter().map(|i| i.share_tenths).sum();
    assert_eq!(share_sum, 1000, "shares must add to 100.0%");
}

#[test]
fn utilities_only_splits_utilities_into_individual_categories() {
    let d = demo::data();
    let flow = d.spending_flow(Period::year(2026), Scope::Utilities, 9);
    assert!(flow.items.iter().all(|i| matches!(i.kind, FlowKind::Category(_))));
    assert!(flow.items.iter().any(|i| i.label == "Electricity"));
    assert!(flow.items.iter().any(|i| i.label == "Gas"));
    assert_eq!(flow.net_total, d.total(Period::year(2026), Scope::Utilities));
    assert_eq!(flow.items.iter().map(|i| i.share_tenths).sum::<u32>(), 1000);
}

#[test]
fn ties_break_alphabetically_by_name() {
    let mut d = Data::new_file();
    let date = Date::new(2026, 6, 1).unwrap();
    let health = cat_id(&d, "Health");
    let groceries = cat_id(&d, "Groceries");
    let other = cat_id(&d, "Other");
    add_bill(&mut d, date, other, 5_000);
    add_bill(&mut d, date, health, 5_000);
    add_bill(&mut d, date, groceries, 5_000);
    let flow = d.spending_flow(Period::year(2026), Scope::All, 9);
    let names: Vec<&str> = flow.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(names, ["Groceries", "Health", "Other"]);
    // Three equal thirds: largest remainder gives 33.4%, 33.3%, 33.3% = 100.0%.
    let shares: Vec<u32> = flow.items.iter().map(|i| i.share_tenths).collect();
    assert_eq!(shares, [334, 333, 333]);
    assert_eq!(shares.iter().sum::<u32>(), 1000);
}

#[test]
fn net_refunds_split_off_and_totals_still_add_up() {
    let mut d = demo::data();
    let subs = cat_id(&d, "Subscriptions");
    let date = Date::new(2026, 11, 20).unwrap();
    add_bill(&mut d, date, subs, -42_000);
    let flow = d.spending_flow(Period::year(2026), Scope::All, 9);
    assert_eq!(flow.refunds.len(), 1);
    assert_eq!(flow.refunds[0].label, "Subscriptions");
    assert!(flow.refunds[0].amount.is_negative());
    assert!(flow.items.iter().all(|i| i.label != "Subscriptions"));
    assert_eq!(flow.positive_total + flow.refund_total, flow.net_total);
    assert_eq!(flow.net_total, d.total(Period::year(2026), Scope::All));
    assert_eq!(flow.items.iter().map(|i| i.share_tenths).sum::<u32>(), 1000);
}

#[test]
fn every_category_net_refund_or_net_zero_has_no_ribbons() {
    let mut d = Data::new_file();
    let date = Date::new(2026, 5, 1).unwrap();
    let subs = cat_id(&d, "Subscriptions");
    let health = cat_id(&d, "Health");
    // Subscriptions: net refund (-$30). Health: net zero ($50 - $50 = $0).
    add_bill(&mut d, date, subs, 2_000);
    add_bill(&mut d, date, subs, -5_000);
    add_bill(&mut d, date, health, 5_000);
    add_bill(&mut d, date, health, -5_000);
    let flow = d.spending_flow(Period::year(2026), Scope::All, 9);
    assert!(flow.items.is_empty());
    assert_eq!(flow.positive_total, Money::ZERO);
    assert_eq!(flow.refunds.len(), 1);
    assert_eq!(flow.refunds[0].amount, Money::from_cents(-3_000));
    assert_eq!(flow.net_total, Money::from_cents(-3_000));
    assert_eq!(flow.total_bills, 4);

    // Pure net zero: no ribbons, no refunds, total_bills > 0.
    let mut z = Data::new_file();
    let h = cat_id(&z, "Health");
    add_bill(&mut z, date, h, 4_000);
    add_bill(&mut z, date, h, -4_000);
    let flow = z.spending_flow(Period::year(2026), Scope::All, 9);
    assert!(flow.items.is_empty() && flow.refunds.is_empty());
    assert_eq!(flow.net_total, Money::ZERO);
    assert_eq!(flow.total_bills, 2);
}

#[test]
fn overflow_folds_past_row_cap_and_preserves_sums_and_shares() {
    let mut d = Data::new_file();
    let date = Date::new(2026, 8, 10).unwrap();
    for i in 1..=15 {
        let id = d.add_category(&format!("Cat {i:02}"), false);
        add_bill(&mut d, date, id, i * 1_000);
    }
    let flow = d.spending_flow(Period::year(2026), Scope::All, 9);
    assert_eq!(flow.items.len(), 9);
    assert_eq!(flow.items[8].kind, FlowKind::More);
    assert_eq!(flow.items[8].label, "7 more categories");
    assert_eq!(flow.overflow.len(), 7);
    let sum_items: Money = flow.items.iter().map(|i| i.amount).sum();
    assert_eq!(sum_items, flow.positive_total);
    let sum_overflow: Money = flow.overflow.iter().map(|i| i.amount).sum();
    assert_eq!(sum_overflow, flow.items[8].amount);
    assert_eq!(flow.items.iter().map(|i| i.share_tenths).sum::<u32>(), 1000);
    assert_eq!(flow.overflow.iter().map(|i| i.share_tenths).sum::<u32>(), flow.items[8].share_tenths);
}

#[test]
fn archived_and_unknown_categories_are_marked_and_keep_raw_match_name() {
    let mut d = Data::new_file();
    let date = Date::new(2026, 4, 1).unwrap();
    let subs = cat_id(&d, "Subscriptions");
    d.set_category_archived(subs, true);
    add_bill(&mut d, date, subs, 4_000);
    add_bill(&mut d, date, CategoryId(99_999), 2_000);
    let flow = d.spending_flow(Period::year(2026), Scope::All, 9);
    assert_eq!(flow.items.len(), 2);
    assert_eq!(flow.items[0].label, "Subscriptions (archived)");
    assert_eq!(flow.items[0].match_name, "Subscriptions");
    assert_eq!(flow.items[1].label, "Unknown category");
    assert_eq!(flow.items[1].match_name, "");
}

#[test]
fn tags_count_a_multi_tagged_bill_once() {
    let mut d = Data::new_file();
    let date = Date::new(2026, 7, 1).unwrap();
    let groceries = cat_id(&d, "Groceries");
    d.add_bill(BillInput {
        date,
        category: groceries,
        amount: Money::from_cents(10_000),
        payee: "Market".into(),
        note: String::new(),
        tags: vec!["trip".into(), "shared".into()],
        debt: None, splits: Vec::new()
    });
    let mut filter = crate::model::tags::TagFilter::default();
    filter.toggle("trip");
    filter.toggle("shared");
    let tagged = d.tagged(&filter);
    let flow = tagged.spending_flow(Period::year(2026), Scope::All, 9);
    assert_eq!(flow.net_total, Money::from_cents(10_000));
    assert_eq!(flow.total_bills, 1);
    assert_eq!(flow.items[0].bills, 1);
}

#[test]
fn packing_uses_one_scale_for_both_ends_and_never_inflates_tiny_ribbons() {
    // Huge category + tiny 7-cent category.
    let cents = [2_000_000i64, 500_000, 7];
    let layout = pack_ribbons(&cents, 378.0, 36.0, 12.0, 0.88);
    assert_eq!(layout.ribbons.len(), 3);
    // Source ribbons stack seamlessly from source_top.
    let mut expected_sy = layout.source_top;
    for (r, &c) in layout.ribbons.iter().zip(&cents) {
        assert!((r.source_y - expected_sy).abs() < 1e-3);
        let expected_h = (layout.scale * c as f64) as f32;
        assert!((r.height - expected_h).abs() < 1e-3, "ribbon height must follow single scale");
        expected_sy += r.height;
    }
    assert!((expected_sy - (layout.source_top + layout.source_height)).abs() < 1e-2);
    // Tiny category keeps a full row gap without inflating its ribbon.
    let tiny = layout.ribbons[2];
    let huge = layout.ribbons[0];
    assert!(tiny.height < 0.01, "tiny ribbon must not be inflated: {}", tiny.height);
    assert!(huge.height > 100.0);
    assert!(layout.ribbons[2].center_y - layout.ribbons[1].center_y >= 35.9);
    // Single category centers straight across.
    let one = pack_ribbons(&[123_456], 378.0, 36.0, 12.0, 0.88);
    assert!((one.ribbons[0].source_y - one.ribbons[0].right_y).abs() < 1e-3);
}

#[test]
fn hit_test_finds_left_cap_curve_and_right_cap() {
    let cents = [600_000i64, 300_000, 100_000];
    let layout = pack_ribbons(&cents, 378.0, 36.0, 12.0, 0.88);
    for (i, r) in layout.ribbons.iter().enumerate() {
        // Left cap middle.
        assert_eq!(hit_test(&layout, 8.0, 350.0, 7.0, 0.48, 4.0, r.source_y + r.height * 0.5), Some(i));
        // Mid-curve.
        let mid = cubic_point(8.0, 350.0, 0.48, r.source_y, r.right_y, 0.5);
        assert_eq!(hit_test(&layout, 8.0, 350.0, 7.0, 0.48, mid[0], mid[1] + r.height * 0.5), Some(i));
        // Right cap middle.
        assert_eq!(hit_test(&layout, 8.0, 350.0, 7.0, 0.48, 353.0, r.right_y + r.height * 0.5), Some(i));
    }
    assert_eq!(hit_test(&layout, 8.0, 350.0, 7.0, 0.48, -5.0, 100.0), None);
}
