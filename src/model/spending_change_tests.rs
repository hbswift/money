use super::*;
use crate::model::demo;
use crate::model::demo_more;
use crate::model::expenses::BillInput;
use crate::model::expenses::Period;
use crate::model::household;
use crate::model::periods::whole_month;
use crate::model::tags::TagFilter;

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn cat_id(d: &Data, name: &str) -> CategoryId {
    d.categories.iter().find(|c| c.name == name).map(|c| c.id).expect(name)
}

fn assert_reconciles(r: &SpendingChanges) {
    let cat_cur: Money = r.categories.iter().map(|c| c.current).sum();
    let cat_pri: Money = r.categories.iter().map(|c| c.prior).sum();
    let cat_diff: Money = r.categories.iter().map(|c| c.diff).sum();
    assert_eq!(cat_cur, r.current, "category currents must sum to overall current");
    assert_eq!(cat_pri, r.prior, "category priors must sum to overall prior");
    assert_eq!(cat_diff, r.diff, "category diffs must sum to overall diff");
    assert_eq!(r.current - r.prior, r.diff);
    for c in &r.categories {
        assert_eq!(c.current - c.prior, c.diff, "category {} diff", c.label);
        let p_cur: Money = c.payees.iter().map(|p| p.current).sum();
        let p_pri: Money = c.payees.iter().map(|p| p.prior).sum();
        let p_diff: Money = c.payees.iter().map(|p| p.diff).sum();
        assert_eq!(p_cur, c.current, "payee currents must sum to category {}", c.label);
        assert_eq!(p_pri, c.prior, "payee priors must sum to category {}", c.label);
        assert_eq!(p_diff, c.diff, "payee diffs must sum to category {}", c.label);
        for p in &c.payees {
            let b_cur: Money = p.current_bills.iter().map(|b| b.amount).sum();
            let b_pri: Money = p.prior_bills.iter().map(|b| b.amount).sum();
            assert_eq!(b_cur, p.current, "current bills sum for {}", p.label);
            assert_eq!(b_pri, p.prior, "prior bills sum for {}", p.label);
            assert_eq!(p.current - p.prior, p.diff);
        }
    }
}

/// Issue #24 exact worked example on the sample household book (`model::household::household()`):
/// Jan 1 – Nov 20 in 2026 vs 2025.
#[test]
fn issue_24_household_example_exact_figures() {
    let d = household::household();
    let today = demo::today();
    let sel = BillSelection::default();
    let r = d.spending_changes(Choice::Year(2026), today, &sel);

    assert!(r.has_prior);
    assert_eq!(r.window.this, Period { from: on(2026, 1, 1), to: on(2026, 11, 20) });
    assert_eq!(r.window.last, Some(Period { from: on(2025, 1, 1), to: on(2025, 11, 20) }));
    assert_eq!(r.current, Money::from_cents(5_960_337)); // $59,603.37
    assert_eq!(r.prior, Money::from_cents(5_906_844));   // $59,068.44
    assert_eq!(r.diff, Money::from_cents(53_493));       // +$534.93
    assert_reconciles(&r);

    // Health leads the changes.
    let health = &r.categories[0];
    assert_eq!(health.group, ChangeGroup::Category(cat_id(&d, "Health")));
    assert_eq!(health.label, "Health");
    assert_eq!(health.prior, Money::from_cents(49_500));   // $495.00
    assert_eq!(health.current, Money::from_cents(99_559)); // $995.59
    assert_eq!(health.diff, Money::from_cents(50_059));    // +$500.59

    // Riverside Clinic leads Health with its three bills ($216.04, $112.76, $171.79); Peak Fitness is unchanged.
    assert_eq!(health.payees.len(), 2);
    let clinic = &health.payees[0];
    assert_eq!(clinic.label, "Riverside Clinic");
    assert_eq!(clinic.prior, Money::ZERO);
    assert_eq!(clinic.current, Money::from_cents(50_059));
    assert_eq!(clinic.diff, Money::from_cents(50_059));
    assert_eq!(clinic.percent, PercentChange::New);
    assert_eq!(clinic.percent.short_label(clinic.diff), "New");
    assert!(clinic.prior_bills.is_empty());
    let clinic_amounts: Vec<(Date, i64)> = clinic.current_bills.iter().map(|b| (b.date, b.amount.cents())).collect();
    assert_eq!(clinic_amounts, vec![
        (on(2026, 6, 15), 21_604),
        (on(2026, 5, 14), 11_276),
        (on(2026, 4, 20), 17_179),
    ]);

    let gym = &health.payees[1];
    assert_eq!(gym.label, "Peak Fitness");
    assert_eq!(gym.prior, Money::from_cents(49_500));
    assert_eq!(gym.current, Money::from_cents(49_500));
    assert_eq!(gym.diff, Money::ZERO);
    assert_eq!(gym.percent, PercentChange::Finite(0.0));

    // Housing is unchanged at $32,175.00.
    let housing = r.category(ChangeGroup::Category(cat_id(&d, "Housing"))).expect("Housing");
    assert_eq!(housing.prior, Money::from_units(32_175));
    assert_eq!(housing.current, Money::from_units(32_175));
    assert_eq!(housing.diff, Money::ZERO);

    // Other is second, a decrease (−$487.65), and Utilities is grouped (+$77.48).
    assert_eq!(r.categories[1].label, "Other");
    assert_eq!(r.categories[1].diff, Money::from_cents(-48_765));
    let util = r.category(ChangeGroup::Utilities).expect("Utilities");
    assert_eq!(util.diff, Money::from_cents(7_748));
}

/// What changed? must match Spending's `spending_bundle` identically across every period type,
/// scope, and tag filter.
#[test]
fn matches_spending_bundle_across_periods_scopes_and_tags() {
    let d = demo_more::tagged();
    let today = demo::today();
    let choices = [
        Choice::Year(2026),
        Choice::Year(2025),
        Choice::Year(2024),
        Choice::Last12,
        Choice::Last12Full,
        Choice::Dates(whole_month(on(2026, 10, 1))),
        Choice::Dates(Period { from: on(2026, 3, 1), to: on(2026, 8, 15) }),
    ];
    let tag_filters = [
        TagFilter::default(),
        TagFilter { tags: vec!["reimbursable".into()], all: false },
        TagFilter { tags: vec!["conference".into(), "reimbursable".into()], all: false },
        TagFilter { tags: vec!["conference".into(), "reimbursable".into()], all: true },
    ];
    // Verify shared BillSelection / window_for / selected_bills / spending_bundle_for match Data::tagged.
    for choice in choices {
        for scope in [Scope::All, Scope::Utilities] {
            for tags in &tag_filters {
                let sel = BillSelection::new(scope, tags.clone());
                let tagged = tags.is_active().then(|| d.tagged(tags));
                let ref_d = tagged.as_ref().unwrap_or(&d);
                let bundle = ref_d.spending_bundle(choice, today, scope);
                let bundle_for = d.spending_bundle_for(choice, today, &sel);
                let changes = d.spending_changes(choice, today, &sel);

                assert_eq!(bundle_for, bundle, "spending_bundle_for must match tagged spending_bundle");
                assert_eq!(d.window_for(choice, today, tags), bundle.window);
                assert_eq!(d.selected_bills(bundle.window.full, &sel).count(), bundle.count);
                assert_eq!(d.selected_total(bundle.window.full, &sel), if scope == Scope::Utilities { bundle.figure_util.total } else { bundle.figure_all.total });
                assert_eq!(changes.window, bundle.window, "{choice:?} {scope:?} {tags:?}");
                assert_eq!(changes.full_count, bundle.count, "{choice:?} {scope:?} {tags:?}");
                assert_eq!(changes.has_prior, bundle.categories_has_last, "{choice:?} {scope:?} {tags:?}");
                let fig = if scope == Scope::Utilities { bundle.figure_util } else { bundle.figure_all };
                assert_eq!(changes.current, fig.this, "{choice:?} {scope:?} {tags:?}");
                assert_eq!(changes.prior, fig.last.unwrap_or(Money::ZERO), "{choice:?} {scope:?} {tags:?}");
                assert_reconciles(&changes);
            }
        }
    }
}

#[test]
fn utilities_only_splits_individual_utility_categories() {
    let d = household::household();
    let sel = BillSelection::new(Scope::Utilities, TagFilter::default());
    let r = d.spending_changes(Choice::Year(2026), demo::today(), &sel);
    assert!(r.has_prior);
    assert!(r.category(ChangeGroup::Utilities).is_none());
    assert!(r.categories.iter().all(|c| matches!(c.group, ChangeGroup::Category(id) if d.category(id).is_some_and(|x| x.utility))));
    assert_eq!(r.diff, Money::from_cents(7_748));
    assert_reconciles(&r);
}

#[test]
fn refunds_and_undefined_percentages_reconcile() {
    let mut d = Data::new_file();
    let groceries = cat_id(&d, "Groceries");
    let health = cat_id(&d, "Health");
    let subs = cat_id(&d, "Subscriptions");
    let other = cat_id(&d, "Other");
    let transport = cat_id(&d, "Transport");

    let mut add = |date: Date, category: CategoryId, cents: i64, payee: &str| {
        d.add_bill(BillInput {
            date,
            category,
            amount: Money::from_cents(cents),
            payee: payee.into(),
            note: String::new(),
            tags: Vec::new(),
            debt: None, splits: Vec::new()
        });
    };

    // Groceries: prior $200, current $150 ($200 bill - $50 refund) => -$50 (-25.0%)
    add(on(2025, 3, 1), groceries, 20_000, "Fresh");
    add(on(2026, 3, 1), groceries, 20_000, "Fresh");
    add(on(2026, 3, 5), groceries, -5_000, "Fresh");

    // Health: no prior, current $120 => +$120 (New)
    add(on(2026, 4, 1), health, 12_000, "Clinic");

    // Subscriptions: no prior, current -$40 refund => -$40 (NewRefund)
    add(on(2026, 5, 1), subs, -4_000, "Stream");

    // Other: prior -$100 net refund, current $20 => +$120 (PriorRefund)
    add(on(2025, 2, 1), other, -10_000, "Store");
    add(on(2026, 2, 1), other, 2_000, "Store");

    // Transport: prior $80, current $0 (stopped spending) => -$80 (-100%)
    add(on(2025, 6, 1), transport, 8_000, "Transit");

    let r = d.spending_changes(Choice::Year(2026), on(2026, 11, 20), &BillSelection::default());
    assert!(r.has_prior);
    assert_reconciles(&r);
    assert_eq!(r.prior, Money::from_cents(18_000));   // 200 - 100 + 80
    assert_eq!(r.current, Money::from_cents(25_000)); // 150 + 120 - 40 + 20
    assert_eq!(r.diff, Money::from_cents(7_000));

    let g = r.category(ChangeGroup::Category(groceries)).unwrap();
    assert_eq!(g.diff, Money::from_cents(-5_000));
    assert_eq!(g.percent.short_label(g.diff), "\u{2212}25.0%");

    let h = r.category(ChangeGroup::Category(health)).unwrap();
    assert_eq!(h.percent, PercentChange::New);
    assert_eq!(h.percent.short_label(h.diff), "New");

    let s = r.category(ChangeGroup::Category(subs)).unwrap();
    assert_eq!(s.percent, PercentChange::NewRefund);
    assert_eq!(s.percent.short_label(s.diff), "New refund");

    let o = r.category(ChangeGroup::Category(other)).unwrap();
    assert_eq!(o.percent, PercentChange::PriorRefund);
    assert_eq!(o.percent.short_label(o.diff), "Prior refund");

    let t = r.category(ChangeGroup::Category(transport)).unwrap();
    assert_eq!(t.diff, Money::from_cents(-8_000));
    assert_eq!(t.percent.short_label(t.diff), "\u{2212}100%");

    // In Percent mode: finite percents rank first (Transport -100%, Groceries -25%), then
    // undefined percents ranked by |diff| (Health +$120, Other +$120, Subscriptions -$40).
    let order = r.category_order(ChangeUnit::Percent);
    let ordered: Vec<&str> = order.iter().map(|&i| r.categories[i].label.as_str()).collect();
    assert_eq!(ordered[0], "Transport");
    assert_eq!(ordered[1], "Groceries");
    assert_eq!(ordered[4], "Subscriptions");

    // Undefined percent rows draw no percent bar, while finite rows do.
    let pscale = r.bar_scale(ChangeUnit::Percent);
    assert!((pscale - 1.0).abs() < 1e-9);
    assert!(r.bar_fraction(t, ChangeUnit::Percent, pscale).is_some());
    assert!(r.bar_fraction(h, ChangeUnit::Percent, pscale).is_none());
    assert!(r.bar_fraction(s, ChangeUnit::Percent, pscale).is_none());
    assert!(r.bar_fraction(o, ChangeUnit::Percent, pscale).is_none());
}

#[test]
fn bar_scales_handle_all_negative_all_zero_and_tiny_values() {
    let mut d = Data::new_file();
    let health = cat_id(&d, "Health");
    let other = cat_id(&d, "Other");

    // All unchanged (zero diffs)
    for y in [2025, 2026] {
        d.add_bill(BillInput { date: on(y, 5, 1), category: health, amount: Money::from_cents(5_000), payee: "Gym".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    }
    let zero = d.spending_changes(Choice::Year(2026), on(2026, 11, 20), &BillSelection::default());
    assert_eq!(zero.diff, Money::ZERO);
    assert_eq!(zero.bar_scale(ChangeUnit::Amount), 0.0);
    assert_eq!(zero.bar_scale(ChangeUnit::Percent), 0.0);
    assert!(zero.bar_fraction(&zero.categories[0], ChangeUnit::Amount, 0.0).is_none());

    // All negative and tiny (1 cent and 2 cents)
    let mut d2 = Data::new_file();
    d2.add_bill(BillInput { date: on(2025, 5, 1), category: health, amount: Money::from_cents(10_000), payee: "Gym".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    d2.add_bill(BillInput { date: on(2026, 5, 1), category: health, amount: Money::from_cents(9_998), payee: "Gym".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    d2.add_bill(BillInput { date: on(2025, 5, 1), category: other, amount: Money::from_cents(10_000), payee: "Shop".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    d2.add_bill(BillInput { date: on(2026, 5, 1), category: other, amount: Money::from_cents(9_999), payee: "Shop".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    let tiny = d2.spending_changes(Choice::Year(2026), on(2026, 11, 20), &BillSelection::default());
    assert_eq!(tiny.diff, Money::from_cents(-3));
    let scale = tiny.bar_scale(ChangeUnit::Amount);
    assert_eq!(scale, 2.0);
    assert_eq!(tiny.bar_fraction(&tiny.categories[0], ChangeUnit::Amount, scale), Some(1.0));
    assert_eq!(tiny.bar_fraction(&tiny.categories[1], ChangeUnit::Amount, scale), Some(0.5));
    assert_eq!(tiny.categories[0].percent.short_label(tiny.categories[0].diff), "\u{2212}<0.1%");
}

#[test]
fn unnamed_and_named_no_payee_stay_distinct_and_reconcile() {
    let mut d = Data::new_file();
    let other = cat_id(&d, "Other");
    d.add_bill(BillInput { date: on(2025, 2, 1), category: other, amount: Money::from_cents(1_000), payee: "".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 2, 1), category: other, amount: Money::from_cents(2_500), payee: "   ".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: on(2026, 3, 1), category: other, amount: Money::from_cents(3_000), payee: "No payee".into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });

    let r = d.spending_changes(Choice::Year(2026), on(2026, 11, 20), &BillSelection::default());
    assert_reconciles(&r);
    let cat = &r.categories[0];
    assert_eq!(cat.payees.len(), 2);
    assert!(cat.payees.iter().any(|p| p.key.is_empty() && p.label == "No payee" && p.diff == Money::from_cents(1_500)));
    assert!(cat.payees.iter().any(|p| p.key == "no payee" && p.label == "No payee (named)" && p.diff == Money::from_cents(3_000)));
}

#[test]
fn overlapping_ranges_net_zero_prior_sign_flips_and_archived_unknown_categories() {
    let mut d = Data::new_file();
    let health = cat_id(&d, "Health");
    let subs = cat_id(&d, "Subscriptions");
    let other = cat_id(&d, "Other");
    let groceries = cat_id(&d, "Groceries");
    d.set_category_archived(other, true);

    let mut add = |date: Date, category: CategoryId, cents: i64, payee: &str| {
        d.add_bill(BillInput { date, category, amount: Money::from_cents(cents), payee: payee.into(), note: String::new(), tags: vec![], debt: None, splits: Vec::new() });
    };

    // Health: prior $100 + -$100 = $0 net (with 2 prior bills), current $120 => PriorZeroNet ("Zero prior"), NOT "New".
    add(on(2025, 3, 1), health, 10_000, "clinic");
    add(on(2025, 3, 2), health, -10_000, "  Clinic  ");
    add(on(2026, 3, 1), health, 12_000, "Clinic");

    // Subscriptions: prior $50 + -$50 = $0 net, current $0 => Unchanged (NOT 0.0%).
    add(on(2025, 4, 1), subs, 5_000, "Stream");
    add(on(2025, 4, 2), subs, -5_000, "Stream");

    // Groceries: positive-to-negative sign flip (prior $100 -> current -$50 => diff -$150, -150%).
    add(on(2025, 5, 1), groceries, 10_000, "Market");
    add(on(2026, 5, 1), groceries, -5_000, "Market");

    // Archived category & unknown category id.
    add(on(2025, 6, 1), other, 4_000, "Shop");
    add(on(2026, 6, 1), other, 6_000, "Shop");
    add(on(2026, 6, 2), CategoryId(99_999), 2_500, "Ghost");

    let r = d.spending_changes(Choice::Year(2026), on(2026, 11, 20), &BillSelection::default());
    assert_reconciles(&r);

    let h = r.category(ChangeGroup::Category(health)).unwrap();
    assert_eq!(h.percent, PercentChange::PriorZeroNet);
    assert_eq!(h.percent.short_label(h.diff), "Zero prior");
    // Merged payees ignore case/whitespace and pick the latest bill's spelling ("Clinic").
    assert_eq!(h.payees.len(), 1);
    assert_eq!(h.payees[0].label, "Clinic");
    assert_eq!(h.payees[0].percent, PercentChange::PriorZeroNet);

    let s = r.category(ChangeGroup::Category(subs)).unwrap();
    assert_eq!(s.diff, Money::ZERO);
    assert_eq!(s.percent, PercentChange::Unchanged);
    assert_eq!(s.percent.short_label(s.diff), "Unchanged");
    assert!(r.bar_fraction(s, ChangeUnit::Percent, r.bar_scale(ChangeUnit::Percent)).is_none());

    let g = r.category(ChangeGroup::Category(groceries)).unwrap();
    assert_eq!(g.diff, Money::from_cents(-15_000));
    assert_eq!(g.percent.short_label(g.diff), "\u{2212}150%");

    let o = r.category(ChangeGroup::Category(other)).unwrap();
    assert_eq!(o.label, "Other (archived)");

    let u = r.category(ChangeGroup::Category(CategoryId(99_999))).unwrap();
    assert_eq!(u.label, "Unknown category");

    // Overlapping custom range (> 1 year): 2025 bills appear in both windows and reconcile cleanly.
    let overlap = d.spending_changes(
        Choice::Dates(Period { from: on(2025, 1, 1), to: on(2026, 11, 20) }),
        on(2026, 11, 20),
        &BillSelection::default(),
    );
    assert!(overlap.has_prior);
    assert_reconciles(&overlap);
    let g_ov = overlap.category(ChangeGroup::Category(groceries)).unwrap();
    assert!(!g_ov.payees[0].current_bills.is_empty() && !g_ov.payees[0].prior_bills.is_empty());
}
