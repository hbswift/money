use super::*;
use crate::model::demo;

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap_or_else(|| panic!("bad date {y}-{m}-{day}"))
}

fn usd(units: i64) -> Money {
    Money::from_units(units)
}

/// A new file (13 default categories) and the ids of a few of them.
struct Fixture {
    data: Data,
    elec: CategoryId,
    water: CategoryId,
    groceries: CategoryId,
    other: CategoryId,
}

fn fixture() -> Fixture {
    let data = Data::new_file();
    let id = |name: &str| data.categories.iter().find(|c| c.name == name).map(|c| c.id).unwrap_or_else(|| panic!("{name}"));
    let (elec, water, groceries, other) = (id("Electricity"), id("Water"), id("Groceries"), id("Other"));
    Fixture { data, elec, water, groceries, other }
}

impl Fixture {
    fn bill(&mut self, date: Date, category: CategoryId, units: i64) -> BillId {
        self.data.add_bill(BillInput { date, category, amount: usd(units), payee: String::new(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() })
    }
}

#[test]
fn year_totals_and_utilities_only() {
    let mut f = fixture();
    f.bill(d(2025, 1, 5), f.elec, 100);
    f.bill(d(2025, 6, 5), f.groceries, 250);
    f.bill(d(2025, 12, 31), f.water, 40);
    f.bill(d(2026, 1, 1), f.elec, 1_000);
    f.bill(d(2024, 12, 31), f.elec, 1_000);
    assert_eq!(f.data.total(Period::year(2025), Scope::All), usd(390));
    assert_eq!(f.data.total(Period::year(2025), Scope::Utilities), usd(140));
    assert_eq!(f.data.total(Period::year(2023), Scope::All), Money::ZERO);
}

#[test]
fn year_boundaries_are_inclusive_and_exclusive_correctly() {
    let p = Period::year(2025);
    assert!(p.contains(d(2025, 1, 1)) && p.contains(d(2025, 12, 31)));
    assert!(!p.contains(d(2024, 12, 31)) && !p.contains(d(2026, 1, 1)));
    assert!(p.is_whole_year());
    assert!(!Period { from: d(2025, 1, 1), to: d(2025, 6, 1) }.is_whole_year());
}

#[test]
fn refunds_subtract() {
    let mut f = fixture();
    f.bill(d(2025, 3, 1), f.groceries, 120);
    f.bill(d(2025, 3, 9), f.groceries, -20);
    assert_eq!(f.data.total(Period::year(2025), Scope::All), usd(100));
    assert_eq!(f.data.monthly_totals(2025, Scope::All)[2], usd(100));
    // A refund alone makes a negative month.
    f.bill(d(2025, 4, 2), f.elec, -15);
    assert_eq!(f.data.monthly_totals(2025, Scope::Utilities)[3], usd(-15));
}

#[test]
fn monthly_totals_by_calendar_month() {
    let mut f = fixture();
    f.bill(d(2024, 1, 31), f.elec, 10);
    f.bill(d(2024, 2, 1), f.elec, 20);
    f.bill(d(2024, 2, 29), f.elec, 5); // leap day
    f.bill(d(2024, 12, 31), f.groceries, 7);
    let m = f.data.monthly_totals(2024, Scope::All);
    assert_eq!((m[0], m[1], m[11]), (usd(10), usd(25), usd(7)));
    assert_eq!(m.iter().sum::<Money>(), usd(42));
    assert_eq!(f.data.monthly_totals(2024, Scope::Utilities)[11], Money::ZERO);
}

#[test]
fn comparison_is_to_date_for_the_current_year_only() {
    let today = d(2026, 11, 20);
    let c = comparison(2026, today);
    assert!(c.to_date);
    assert_eq!(c.this, Period { from: d(2026, 1, 1), to: today });
    assert_eq!(c.last, Period { from: d(2025, 1, 1), to: d(2025, 11, 20) });
    let past = comparison(2025, today);
    assert!(!past.to_date);
    assert_eq!((past.this, past.last), (Period::year(2025), Period::year(2024)));
}

#[test]
fn leap_day_today_compares_with_feb_28() {
    let c = comparison(2028, d(2028, 2, 29));
    assert_eq!(c.last.to, d(2027, 2, 28));
    // And on Mar 1 after a leap year, last year's Feb 29 is inside the window.
    let c = comparison(2029, d(2029, 3, 1));
    assert_eq!(c.last, Period { from: d(2028, 1, 1), to: d(2028, 3, 1) });
    let mut f = fixture();
    f.bill(d(2028, 2, 29), f.elec, 50);
    assert_eq!(f.data.total(c.last, Scope::All), usd(50));
    // A leap-day bill belongs to February of its year.
    assert_eq!(f.data.monthly_totals(2028, Scope::All)[1], usd(50));
}

#[test]
fn year_to_date_cut_off() {
    let mut f = fixture();
    let today = d(2026, 3, 15);
    f.bill(d(2025, 1, 2), f.elec, 5); // tracking began in January
    f.bill(d(2025, 3, 15), f.elec, 100); // on the cut-off: counts
    f.bill(d(2025, 3, 16), f.elec, 1_000); // the day after: doesn't
    f.bill(d(2026, 2, 1), f.elec, 80);
    f.bill(d(2026, 4, 1), f.elec, 30); // dated after today: in the year's total, not the comparison
    let fig = f.data.figure(2026, today, Scope::All);
    assert_eq!(fig.total, usd(110));
    assert_eq!(fig.this, usd(80));
    assert_eq!(fig.last, Some(usd(105)));
    assert_eq!(fig.change().map(|c| c.0), Some(usd(-25)));
    let yoy = f.data.year_over_year(2026, today, Scope::All);
    assert_eq!((yoy.total.this, yoy.total.last), (usd(80), usd(105)));
    assert_eq!(yoy.cmp.since, None);
    // A past year compares whole years.
    let fig = f.data.figure(2025, today, Scope::All);
    assert_eq!((fig.this, fig.last), (usd(1_105), None), "no 2024 bills: nothing to compare");
}

#[test]
fn monthly_average_counts_months_so_far() {
    let mut f = fixture();
    f.bill(d(2025, 1, 1), f.elec, 1_200);
    assert_eq!(f.data.monthly_average(2025, d(2026, 3, 1), Scope::All), (usd(100), 12));
    f.bill(d(2026, 1, 1), f.elec, 100);
    f.bill(d(2026, 3, 1), f.elec, 1);
    f.bill(d(2026, 5, 1), f.elec, 1_000); // after today: not in the average
    assert_eq!(f.data.monthly_average(2026, d(2026, 3, 1), Scope::All), (Money::from_cents(3_367), 3));
    let mut g = fixture();
    g.bill(d(2026, 1, 1), g.elec, -1);
    assert_eq!(g.data.monthly_average(2026, d(2026, 3, 1), Scope::All), (Money::from_cents(-33), 3));
    // Tracking began in October: that year averages over October to December.
    let mut h = fixture();
    h.bill(d(2024, 10, 20), h.elec, 300);
    h.bill(d(2025, 1, 2), h.elec, 1);
    assert_eq!(h.data.monthly_average(2024, d(2026, 3, 1), Scope::All), (usd(100), 3));
    assert_eq!(h.data.monthly_average(2025, d(2026, 3, 1), Scope::All).1, 12);
    // Begun this month: one month.
    assert_eq!(h.data.monthly_average(2024, d(2024, 10, 25), Scope::All), (usd(300), 1));
}

#[test]
fn a_year_tracking_began_in_is_compared_from_then() {
    let mut f = fixture();
    f.bill(d(2024, 12, 12), f.elec, 100); // first bill ever
    f.bill(d(2025, 1, 12), f.elec, 1_000);
    f.bill(d(2025, 12, 12), f.elec, 120);
    let cmp = f.data.comparison(2025, d(2026, 6, 1));
    assert_eq!(cmp.since, Some(d(2024, 12, 1)));
    assert_eq!(cmp.this, Period { from: d(2025, 12, 1), to: d(2025, 12, 31) });
    assert_eq!(cmp.last, Period { from: d(2024, 12, 1), to: d(2024, 12, 31) });
    let fig = f.data.figure(2025, d(2026, 6, 1), Scope::All);
    assert_eq!(fig.total, usd(1_120), "the headline is still the whole year");
    assert_eq!(fig.change(), Some((usd(20), Some(0.2))), "December against December");
    // Once the year before is complete, whole years again.
    assert_eq!(f.data.comparison(2026, d(2026, 6, 1)).since, None);
    // Tracking began after today's date last year: nothing to trim (and nothing to compare).
    let mut g = fixture();
    g.bill(d(2025, 9, 1), g.elec, 10);
    let cmp = g.data.comparison(2026, d(2026, 3, 1));
    assert_eq!((cmp.since, cmp.last.from), (None, d(2025, 1, 1)));
    assert_eq!(g.data.figure(2026, d(2026, 3, 1), Scope::All).last, None);
}

#[test]
fn no_previous_year_means_no_comparison() {
    let mut f = fixture();
    f.bill(d(2026, 1, 3), f.elec, 10);
    let fig = f.data.figure(2026, d(2026, 6, 1), Scope::All);
    assert_eq!(fig.last, None);
    assert_eq!(fig.change(), None);
    assert!(!f.data.year_over_year(2026, d(2026, 6, 1), Scope::All).has_last);
    // Last year had bills, but only after today's date: still nothing to compare to date.
    f.bill(d(2025, 12, 1), f.elec, 10);
    let fig = f.data.figure(2026, d(2026, 6, 1), Scope::All);
    assert_eq!(fig.last, None);
    assert!(!f.data.year_over_year(2026, d(2026, 6, 1), Scope::All).has_last);
    // A bill last year before the cut-off, even a refund to zero, makes a comparison.
    f.bill(d(2025, 1, 1), f.elec, 0);
    let fig = f.data.figure(2026, d(2026, 6, 1), Scope::All);
    assert_eq!(fig.change(), Some((usd(10), None)), "compared with zero: no percent");
    // In utilities-only scope, last year's groceries don't count as "having bills".
    let mut g = fixture();
    g.bill(d(2025, 5, 1), g.groceries, 10);
    g.bill(d(2026, 5, 1), g.elec, 10);
    assert_eq!(g.data.figure(2026, d(2026, 6, 1), Scope::Utilities).last, None);
    assert_eq!(g.data.figure(2026, d(2026, 6, 1), Scope::All).last, Some(usd(10)));
}

#[test]
fn year_over_year_rows_cover_categories_in_either_year() {
    let mut f = fixture();
    let today = d(2026, 12, 31);
    f.bill(d(2025, 2, 1), f.water, 60); // only last year
    f.bill(d(2026, 2, 1), f.groceries, 200); // only this year
    f.bill(d(2025, 2, 1), f.elec, 100);
    f.bill(d(2026, 2, 1), f.elec, 150);
    let yoy = f.data.year_over_year(2026, today, Scope::All);
    let row = |c: CategoryId| yoy.rows.iter().find(|r| r.category == Some(c)).copied();
    assert_eq!(row(f.water).map(|r| (r.this, r.last, r.diff(), r.ratio())), Some((usd(0), usd(60), usd(-60), Some(-1.0))));
    assert_eq!(row(f.groceries).map(|r| (r.this, r.last, r.diff(), r.ratio())), Some((usd(200), usd(0), usd(200), None)));
    assert_eq!(row(f.elec).map(|r| (r.diff(), r.ratio())), Some((usd(50), Some(0.5))));
    assert!(row(f.other).is_none(), "no bills either year: no row");
    // Category order follows the category list (Electricity, Water, ..., Groceries).
    let order: Vec<_> = yoy.rows.iter().filter_map(|r| r.category).collect();
    assert_eq!(order, vec![f.elec, f.water, f.groceries]);
    assert_eq!((yoy.total.this, yoy.total.last, yoy.total.category), (usd(350), usd(160), None));
    assert!(yoy.has_last);
    let utilities = f.data.year_over_year(2026, today, Scope::Utilities);
    assert_eq!(utilities.rows.len(), 2);
    assert_eq!((utilities.total.this, utilities.total.last), (usd(150), usd(160)));
}

#[test]
fn month_grid_has_row_and_column_totals() {
    let mut f = fixture();
    f.bill(d(2025, 1, 10), f.elec, 100);
    f.bill(d(2025, 1, 20), f.elec, 10);
    f.bill(d(2025, 7, 4), f.groceries, 300);
    f.bill(d(2025, 7, 5), f.groceries, -50);
    f.bill(d(2024, 7, 5), f.groceries, 999);
    let g = f.data.month_grid(2025, Scope::All);
    assert_eq!(g.rows.len(), 13, "every active category, even without bills");
    let row = |c: CategoryId| g.rows.iter().find(|r| r.category == c).cloned().unwrap_or_else(|| panic!("row"));
    assert_eq!((row(f.elec).months[0], row(f.elec).total), (usd(110), usd(110)));
    assert_eq!((row(f.groceries).months[6], row(f.groceries).total), (usd(250), usd(250)));
    assert_eq!(row(f.water).total, Money::ZERO);
    assert_eq!((g.months[0], g.months[6], g.total), (usd(110), usd(250), usd(360)));
    // Rows sum to the grand total; so do the columns.
    assert_eq!(g.rows.iter().map(|r| r.total).sum::<Money>(), g.total);
    assert_eq!(g.months.iter().sum::<Money>(), g.total);
    let u = f.data.month_grid(2025, Scope::Utilities);
    assert_eq!(u.rows.len(), 6, "the six default utilities");
    assert_eq!(u.total, usd(110));
}

#[test]
fn archived_categories_keep_their_bills_and_past_totals() {
    let mut f = fixture();
    f.bill(d(2025, 3, 3), f.other, 70);
    assert!(f.data.set_category_archived(f.other, true));
    assert!(f.data.active_categories().all(|c| c.id != f.other), "not offered for new bills");
    assert_eq!(f.data.total(Period::year(2025), Scope::All), usd(70), "still counted");
    let g = f.data.month_grid(2025, Scope::All);
    assert!(g.rows.iter().any(|r| r.category == f.other && r.total == usd(70)), "shown in the year it has bills");
    let g = f.data.month_grid(2026, Scope::All);
    assert!(g.rows.iter().all(|r| r.category != f.other), "hidden in a year it has none");
    assert_eq!(g.rows.len(), 12);
    let yoy = f.data.year_over_year(2026, d(2026, 12, 31), Scope::All);
    assert!(yoy.rows.iter().any(|r| r.category == Some(f.other) && r.last == usd(70)));
    // Restoring brings it back.
    f.data.set_category_archived(f.other, false);
    assert!(f.data.active_categories().any(|c| c.id == f.other));
}

#[test]
fn categories_can_be_added_renamed_flagged_and_deleted_only_when_unused() {
    let mut f = fixture();
    let pets = f.data.add_category("  Pets ", false);
    assert_eq!(f.data.category(pets).map(|c| c.name.as_str()), Some("Pets"));
    assert!(f.data.category_name_taken("pets", None));
    assert!(!f.data.category_name_taken("pets", Some(pets)), "its own name isn't taken");
    assert!(f.data.update_category(pets, "Pet care", true));
    assert_eq!(f.data.category(pets).map(|c| (c.name.as_str(), c.utility)), Some(("Pet care", true)));
    let bill = f.bill(d(2025, 1, 1), pets, 30);
    assert_eq!(f.data.total(Period::year(2025), Scope::Utilities), usd(30), "now counted as a utility");
    assert_eq!(f.data.category_bill_count(pets), 1);
    assert!(!f.data.delete_category(pets), "in use");
    assert!(f.data.category(pets).is_some());
    assert!(f.data.delete_bill(bill));
    assert!(f.data.delete_category(pets));
    assert!(f.data.category(pets).is_none());
    assert!(!f.data.delete_category(pets), "already gone");
    assert!(!f.data.update_category(pets, "x", false));
}

#[test]
fn bills_can_be_edited_and_deleted() {
    let mut f = fixture();
    let id = f.bill(d(2025, 1, 1), f.elec, 30);
    let input = BillInput { date: d(2026, 2, 2), category: f.water, amount: usd(45), payee: "Muni".into(), note: "n".into(), tags: Vec::new(), debt: None, splits: Vec::new() };
    assert!(f.data.update_bill(id, input));
    let b = f.data.bill(id).cloned().unwrap_or_else(|| panic!("bill"));
    assert_eq!((b.date, b.category, b.amount, b.payee.as_str()), (d(2026, 2, 2), f.water, usd(45), "Muni"));
    assert!(!f.data.update_bill(BillId(9_999), BillInput { date: d(2026, 1, 1), category: f.water, amount: usd(1), payee: String::new(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() }));
    assert!(f.data.delete_bill(id));
    assert!(!f.data.delete_bill(id));
    assert!(f.data.bills.is_empty());
}

#[test]
fn bill_list_is_newest_first_and_filtered() {
    let mut f = fixture();
    let a = f.bill(d(2025, 1, 1), f.elec, 1);
    let b = f.bill(d(2025, 6, 1), f.groceries, 1);
    let c = f.bill(d(2025, 6, 1), f.elec, 1);
    let _other_year = f.bill(d(2024, 6, 1), f.elec, 1);
    assert_eq!(f.data.bill_list(2025, Scope::All, None), vec![c, b, a]);
    assert_eq!(f.data.bill_list(2025, Scope::Utilities, None), vec![c, a]);
    assert_eq!(f.data.bill_list(2025, Scope::All, Some(f.groceries)), vec![b]);
    assert_eq!(f.data.bill_list(2025, Scope::Utilities, Some(f.groceries)), Vec::<BillId>::new());
}

#[test]
fn bill_years_include_today_and_are_newest_first() {
    let mut f = fixture();
    assert_eq!(f.data.bill_years(d(2026, 5, 1)), vec![2026]);
    f.bill(d(2024, 3, 1), f.elec, 1);
    f.bill(d(2022, 3, 1), f.elec, 1);
    f.bill(d(2024, 9, 1), f.elec, 1);
    assert_eq!(f.data.bill_years(d(2026, 5, 1)), vec![2026, 2024, 2022]);
    assert_eq!(f.data.first_bill_date(), Some(d(2022, 3, 1)));
}

#[test]
fn unknown_categories_count_in_all_but_not_utilities() {
    let mut f = fixture();
    f.bill(d(2025, 1, 1), CategoryId(4_242), 10);
    assert_eq!(f.data.total(Period::year(2025), Scope::All), usd(10));
    assert_eq!(f.data.total(Period::year(2025), Scope::Utilities), Money::ZERO);
    let g = f.data.month_grid(2025, Scope::All);
    assert_eq!(g.rows.last().map(|r| (r.category, r.total)), Some((CategoryId(4_242), usd(10))));
    assert_eq!(g.total, usd(10));
}

#[test]
fn demo_data_adds_up() {
    let data = demo::data();
    let today = demo::today();
    assert_eq!(data.bill_years(today), vec![2026, 2025, 2024]);
    let g = data.month_grid(2025, Scope::All);
    assert_eq!(g.total, data.total(Period::year(2025), Scope::All));
    assert_eq!(data.monthly_totals(2025, Scope::All), g.months);
    let fig = data.figure(2026, today, Scope::Utilities);
    assert!(fig.last.is_some() && fig.this > Money::ZERO);
    assert!(fig.this < data.figure(2026, today, Scope::All).this);
}

#[test]
fn bill_search_accepts_a_displayed_amount_with_a_letter_currency_symbol() {
    let mut f = fixture();
    f.data.set_currency(crate::model::currency::Currency::by_code("CHF").unwrap());
    let id = f.bill(d(2026, 1, 4), f.elec, 1234);
    let amount = usd(1234).format(crate::model::MoneyFmt::visible(f.data.symbol()));
    for query in [amount.clone(), amount.to_lowercase()] {
        assert_eq!(f.data.matching_bills(2026, Scope::All, None, &query), [id]);
    }
}

#[test]
fn a_comparison_month_before_the_first_tagged_bill_is_unknown_not_zero() {
    let mut f = fixture();
    f.bill(d(2024, 1, 1), f.water, 5);
    f.bill(d(2024, 9, 1), f.elec, 40);
    f.bill(d(2025, 1, 1), f.elec, 50);
    for b in &mut f.data.bills {
        if b.category == f.elec { b.tags.push("cabin".into()); }
    }
    let all = f.data.prior_months(2025, Scope::All);
    assert_eq!(all[0], Some(usd(5)));
    let tagged = f.data.tagged(&crate::model::tags::TagFilter { tags: vec!["cabin".into()], all: false });
    let prior = tagged.prior_months(2025, Scope::All);
    assert_eq!(prior[0], None);
    assert_eq!(prior[8], Some(usd(40)));
    assert_eq!(prior[9], Some(Money::ZERO), "October was tracked");
    assert_eq!(tagged.prior_months(2024, Scope::All), [None; 12]);
}

/// Opus: a category a reminder or a budget names is in use: archived, never deleted, so they
/// never point at a category that is gone.
#[test]
fn a_category_named_by_a_reminder_or_a_budget_isnt_deleted() {
    let d = crate::model::household::household();
    let water = d.reminders.iter().find(|r| r.payee == "Municipal Water").map(|r| r.category).unwrap_or_else(|| panic!("reminder"));
    let mut bare = d.clone();
    bare.bills.retain(|b| b.category != water);
    assert!(bare.category_in_use(water), "its reminder names it");
    assert!(!bare.delete_category(water));
    let budgeted = d.budgets.first().map(|t| t.category).unwrap_or_else(|| panic!("budget"));
    let mut bare = d.clone();
    bare.bills.retain(|b| b.category != budgeted);
    bare.reminders.retain(|r| r.category != budgeted);
    assert!(!bare.delete_category(budgeted), "a budget names it");
    bare.budgets.retain(|t| t.category != budgeted);
    assert!(bare.delete_category(budgeted));
}
