use crate::model::csv::{bills, bills_preview_summary};
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::periods::Choice;
use crate::model::spending::BillSelection;
use crate::model::spending_trend::{TrendCategory, TrendSubject};
use crate::model::splits::SplitLine;
use crate::model::tags::TagFilter;
use crate::model::{CategoryId, Data, Date, Money};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cat(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

fn make_book() -> (Data, CategoryId, CategoryId, CategoryId, CategoryId, CategoryId) {
    let mut data = Data::new_file();
    let household = data.add_category("Household", false);
    let groceries = cat(&data, "Groceries");
    let water = cat(&data, "Water");
    let elec = cat(&data, "Electricity");
    let health = cat(&data, "Health");
    (data, groceries, household, water, elec, health)
}

#[test]
fn csv_export_writes_one_row_per_split_part_and_filters_accurately() {
    let (mut data, groceries, household, water, _, _) = make_book();
    let b_split = data.add_bill(BillInput {
        date: d(2026, 11, 16), category: groceries, amount: Money::from_units(120),
        payee: "Costco".into(), note: "Bulk run".into(), tags: vec!["home".into()], debt: None,
        splits: vec![
            SplitLine { category: groceries, amount: Money::from_units(85) },
            SplitLine { category: water, amount: Money::from_units(35) },
        ],
    });
    let b_plain = data.add_bill(BillInput {
        date: d(2026, 11, 15), category: household, amount: Money::from_units(20),
        payee: "Hardware".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new(),
    });
    let list = vec![data.bill(b_split).unwrap(), data.bill(b_plain).unwrap()];

    let full = bills(&data, &list, Scope::All, None, true, true);
    assert_eq!(full.rows, 3);
    assert!(full.text.contains("2026-11-16,Costco,Groceries,85.00,home,Bulk run\r\n"));
    assert!(full.text.contains("2026-11-16,Costco,Water,35.00,home,Bulk run\r\n"));
    assert!(full.text.contains("2026-11-15,Hardware,Household,20.00,,\r\n"));

    let util_only = bills(&data, &list, Scope::Utilities, None, false, false);
    assert_eq!(util_only.rows, 1);
    assert!(util_only.text.contains("2026-11-16,Costco,Water,35.00\r\n"));

    let preview = bills_preview_summary(&data, Period::year(2026), Scope::All, None, "", |_| true);
    assert_eq!(preview.count, 2);
    assert_eq!(preview.row_count, 3);
    assert!(preview.has_splits);
    assert_eq!(preview.total, Money::from_units(140));

    let preview_u = bills_preview_summary(&data, Period::year(2026), Scope::Utilities, None, "", |_| true);
    assert_eq!(preview_u.count, 1);
    assert_eq!(preview_u.row_count, 1);
    assert_eq!(preview_u.total, Money::from_units(35));

    // Utilities scope + non-utility category filter must match nothing in both list and CSV preview.
    assert!(data.matching_bill_indices(Period::year(2026), Scope::Utilities, Some(groceries), "", |_| true).is_empty());
    let preview_mismatch = bills_preview_summary(&data, Period::year(2026), Scope::Utilities, Some(groceries), "", |_| true);
    assert_eq!(preview_mismatch.count, 0);
    assert_eq!(preview_mismatch.row_count, 0);
    assert_eq!(preview_mismatch.total, Money::ZERO);

    // Searching by displayed combined utility subtotal ($80.00 of $110.00) matches in both list and CSV.
    let elec = cat(&data, "Electricity");
    data.add_bill(BillInput {
        date: d(2026, 11, 17), category: water, amount: Money::from_units(110),
        payee: "City Services".into(), note: String::new(), tags: Vec::new(), debt: None,
        splits: vec![
            SplitLine { category: water, amount: Money::from_units(45) },
            SplitLine { category: elec, amount: Money::from_units(35) },
            SplitLine { category: household, amount: Money::from_units(30) },
        ],
    });
    assert_eq!(data.matching_bill_indices(Period::year(2026), Scope::Utilities, None, "$80.00", |_| true).len(), 1);
    assert_eq!(bills_preview_summary(&data, Period::year(2026), Scope::Utilities, None, "$80.00", |_| true).count, 1);
}

#[test]
fn generated_bills_reconcile_category_sums_against_overall_total_in_every_view() {
    let (mut data, groceries, household, water, elec, health) = make_book();
    let cats = [groceries, household, water, elec, health];
    let payees_pool = ["Costco", "Target", "City Util", "Corner Mart", ""];
    let mut seed: u64 = 0x51a7_3500_9911;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        seed
    };

    for i in 0..64usize {
        let year = if i < 24 { 2025 } else { 2026 };
        let month = ((next() % 11) + 1) as u32;
        let day = ((next() % 27) + 1) as u32;
        let refund = next() % 7 == 0;
        let sign = if refund { -1i64 } else { 1i64 };
        let total_cents = ((next() % 40_000) as i64 + 500) * sign;
        let payee = payees_pool[(next() as usize) % payees_pool.len()].to_owned();
        let tags = if next() % 3 == 0 { vec!["reimbursable".into()] } else { Vec::new() };
        let split_kind = next() % 3;
        let (category, splits) = if split_kind == 0 {
            (cats[(next() as usize) % cats.len()], Vec::new())
        } else {
            let n = if split_kind == 1 { 2 } else { 3 };
            let start = (next() as usize) % cats.len();
            let chosen: Vec<CategoryId> = (0..n).map(|k| cats[(start + k) % cats.len()]).collect();
            let mut rem = total_cents.abs();
            let mut lines = Vec::new();
            for (idx, &c) in chosen.iter().enumerate() {
                let part = if idx + 1 == chosen.len() {
                    rem
                } else {
                    let max_take = (rem - (chosen.len() - 1 - idx) as i64).max(1);
                    let take = ((next() as i64).abs() % max_take) + 1;
                    rem -= take;
                    take
                };
                lines.push(SplitLine { category: c, amount: Money::from_cents(part * sign) });
            }
            (chosen[0], lines)
        };
        data.add_bill(BillInput {
            date: d(year, month, day),
            category,
            amount: Money::from_cents(total_cents),
            payee,
            note: String::new(),
            tags,
            debt: None,
            splits,
        });
    }

    let today = d(2026, 11, 20);
    let choice = Choice::Year(2026);
    for scope in [Scope::All, Scope::Utilities] {
        for tag_active in [false, true] {
            let tags = if tag_active {
                TagFilter { tags: vec!["reimbursable".into()], all: false }
            } else {
                TagFilter::default()
            };
            let sel = BillSelection::new(scope, tags.clone());
            let filtered = if tag_active { data.tagged(&tags) } else { data.clone() };
            let w = data.window_for(choice, today, &tags);

            let expected_full = data.selected_total(w.full, &sel);
            let expected_this = data.selected_total(w.this, &sel);
            let expected_last = w.last.map_or(Money::ZERO, |p| data.selected_total(p, &sel));

            // 1. SpendingBundle
            let bundle = data.spending_bundle_for(choice, today, &sel);
            let fig = if scope == Scope::All { bundle.figure_all } else { bundle.figure_util };
            assert_eq!(fig.total, expected_full);
            assert_eq!(fig.this, expected_this);
            assert_eq!(bundle.months.iter().map(|m| m.total).sum::<Money>(), expected_full);
            assert_eq!(bundle.categories.iter().map(|r| r.full).sum::<Money>(), expected_this);
            assert_eq!(bundle.categories.iter().map(|r| r.this).sum::<Money>(), expected_this);
            assert_eq!(bundle.categories.iter().map(|r| r.last).sum::<Money>(), expected_last);

            // 2. Grid & MonthGrid & YoY
            let grid = filtered.grid_in(&w, scope);
            assert_eq!(grid.total, expected_full);
            assert_eq!(grid.rows.iter().map(|r| r.total).sum::<Money>(), expected_full);
            let mg = filtered.month_grid(2026, scope);
            assert_eq!(mg.total, expected_full);
            let yoy = filtered.year_over_year(2026, today, scope);
            assert_eq!(yoy.total.this, expected_this);
            assert_eq!(yoy.total.last, expected_last);

            // 3. Flow
            let flow = filtered.spending_flow(w.full, scope, 9);
            assert_eq!(flow.net_total, expected_full);

            // 4. What changed?
            let wc = data.spending_changes(choice, today, &sel);
            assert_eq!(wc.current, expected_this);
            assert_eq!(wc.categories.iter().map(|c| c.current).sum::<Money>(), expected_this);
            assert_eq!(wc.categories.iter().map(|c| c.prior).sum::<Money>(), wc.prior);
            for cat in &wc.categories {
                assert_eq!(cat.payees.iter().map(|p| p.current).sum::<Money>(), cat.current);
                assert_eq!(cat.payees.iter().map(|p| p.prior).sum::<Money>(), cat.prior);
                for p in &cat.payees {
                    assert_eq!(p.current_bills.iter().map(|b| b.amount).sum::<Money>(), p.current);
                    assert_eq!(p.prior_bills.iter().map(|b| b.amount).sum::<Money>(), p.prior);
                }
            }

            // 5. Trends (sum across individual categories equals expected_full)
            let cat_trend_sum: Money = cats
                .iter()
                .filter(|&&c| scope == Scope::All || data.category(c).is_some_and(|cat| cat.utility))
                .map(|&c| {
                    let t = data.spending_trend(choice, today, &sel, TrendSubject::Category(TrendCategory::Category(c)));
                    assert_eq!(t.months.iter().map(|m| m.total).sum::<Money>(), t.full_total);
                    assert_eq!(t.breakdown.iter().map(|r| r.full_total).sum::<Money>(), t.full_total);
                    t.full_total
                })
                .sum();
            assert_eq!(cat_trend_sum, expected_full);

            // 6. Budgets (sum of category_spent across all categories in scope equals expected_full)
            let budget_sum: Money = cats
                .iter()
                .filter(|&&c| scope == Scope::All || data.category(c).is_some_and(|cat| cat.utility))
                .map(|&c| filtered.category_spent(c, w.full))
                .sum();
            assert_eq!(budget_sum, expected_full);

            // 7. CSV export summary total equals expected_full
            let csv_sum = bills_preview_summary(&filtered, w.full, scope, None, "", |_| true);
            assert_eq!(csv_sum.total, expected_full);
        }
    }
}
