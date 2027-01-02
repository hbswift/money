//! The rules of the review, one by one. Made-up payees and amounts.

use super::*;
use crate::model::SplitLine;
use crate::model::expenses::BillInput;
use crate::model::subscriptions::Stage;

fn on(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap()
}

fn category(d: &Data, name: &str) -> CategoryId {
    d.categories.iter().find(|c| c.name == name).unwrap().id
}

fn add(d: &mut Data, cat: &str, payee: &str, date: Date, cents: i64) -> BillId {
    let category = category(d, cat);
    d.add_bill(BillInput { date, category, amount: Money::from_cents(cents), payee: payee.into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() })
}

/// A book with other spending, so what is typical in it is about $60.
fn book() -> Data {
    let mut d = Data::new_file();
    for m in 0..36 {
        add(&mut d, "Water", "Municipal Water", on(2024, 1, 20).add_months(m), 6_000 + i64::from(m % 5) * 40);
    }
    d
}

fn all(d: &Data) -> Review {
    d.unusual_review(Period { from: on(2020, 1, 1), to: on(2030, 12, 31) })
}

fn listed(d: &Data) -> Vec<(Vec<BillId>, Reason)> {
    all(d).to_review.into_iter().map(|f| (f.bills, f.reason)).collect()
}

/// A monthly bill of each amount, the last in November 2026.
fn monthly(d: &mut Data, cat: &str, payee: &str, cents: &[i64]) -> Vec<BillId> {
    let first = on(2026, 11, 12).add_months(1 - cents.len() as i32);
    cents.iter().enumerate().map(|(i, c)| add(d, cat, payee, first.add_months(i as i32), *c)).collect()
}

const POWER: [i64; 6] = [8_400, 11_000, 10_200, 9_900, 12_600, 10_600];

#[test]
fn a_large_electricity_bill_is_listed_with_what_it_was_compared_with() {
    let mut d = book();
    let past = monthly(&mut d, "Electricity", "City Power", &POWER);
    let big = add(&mut d, "Electricity", " CITY  power", on(2026, 12, 12), 39_000);
    let r = all(&d);
    let [f] = r.to_review.as_slice() else { panic!("{:?}", r.to_review) };
    assert_eq!((f.bills.as_slice(), f.reason, f.usual, f.extra()), ([big].as_slice(), Reason::Payee, Money::from_cents(10_400), Money::from_cents(28_600)));
    assert_eq!(f.past.iter().map(|p| p.bill).collect::<Vec<_>>(), past);
    assert_eq!((r.bills, r.uncompared), (43, 8), "the first four of each payee have too few before them");
}

#[test]
fn an_ordinary_bill_a_small_rise_and_a_small_amount_are_not() {
    let mut d = book();
    monthly(&mut d, "Electricity", "City Power", &[8_400, 11_000, 10_200, 9_900, 12_600, 10_600, 15_000]);
    // Two and a half times the usual coffee, in a book where a bill is $60.
    monthly(&mut d, "Other", "Bean Bar", &[450, 475, 450, 525, 475, 450, 1_200]);
    assert_eq!(listed(&d), []);
}

/// Nobody looked at its size while it was one of two.
#[test]
fn what_is_left_of_a_settled_pair_is_listed_for_its_size() {
    let mut d = book();
    monthly(&mut d, "Electricity", "City Power", &POWER);
    let pair = [0, 0].map(|_| add(&mut d, "Electricity", "City Power", on(2026, 12, 12), 39_000));
    d.mark_right(&pair);
    assert_eq!(listed(&d), []);
    d.delete_bill(pair[0]);
    assert_eq!(listed(&d), [(vec![pair[1]], Reason::Payee)]);
}

#[test]
fn a_very_steady_payee_still_needs_half_as_much_again() {
    let mut d = book();
    let b = monthly(&mut d, "Other", "Storage Unit", &[10_000, 10_000, 10_001, 10_000, 9_999, 14_900, 40_000]);
    assert_eq!(listed(&d), [(vec![b[6]], Reason::Payee)]);
}

/// Half as much again is enough to the cent, whatever the amounts.
#[test]
fn exactly_half_as_much_again_is_listed() {
    for usual in [12_000, 20_000, 23_456, 99_998] {
        let mut d = book();
        let b = monthly(&mut d, "Other", "Storage Unit", &[usual, usual + 1, usual, usual - 1, usual / 2 * 3]);
        assert_eq!(listed(&d), [(vec![b[4]], Reason::Payee)], "{usual}");
        d.bills.last_mut().unwrap().amount = Money::from_cents(usual / 2 * 3 - 1);
        assert_eq!(listed(&d), [], "{usual}");
    }
}

#[test]
fn a_payee_whose_amounts_vary_is_given_room() {
    let mut d = book();
    let b = monthly(&mut d, "Other", "Harper & Lane", &[2_000, 15_000, 4_500, 30_000, 6_000, 9_000, 52_000]);
    assert_eq!(listed(&d), []);
    d.bills.iter_mut().find(|x| x.id == b[6]).unwrap().amount = Money::from_cents(290_000);
    assert_eq!(listed(&d), [(vec![b[6]], Reason::Payee)]);
}

#[test]
fn a_first_visit_is_compared_with_its_category_and_only_its_size_lists_it() {
    let mut d = book();
    for i in 0..9 {
        add(&mut d, "Health", &format!("Clinic {i}"), on(2026, 2, 3).add_months(i), 3_000 + i64::from(i) * 250);
    }
    let visit = add(&mut d, "Health", "Bright Dental", on(2026, 11, 5), 7_500);
    assert_eq!(listed(&d), []);
    d.bills.iter_mut().find(|b| b.id == visit).unwrap().amount = Money::from_cents(145_000);
    let health = category(&d, "Health");
    assert_eq!(listed(&d), [(vec![visit], Reason::Category(health))]);
    // It was as much there once: no longer news for the category, nor at that payee.
    add(&mut d, "Health", "Bright Dental", on(2026, 11, 25), 150_000);
    add(&mut d, "Health", "Another Dentist", on(2026, 11, 26), 120_000);
    assert_eq!(listed(&d), [(vec![visit], Reason::Category(health))]);
}

/// A second visit at the price of the first was compared, when the category has enough to compare with.
#[test]
fn a_bill_like_the_payees_last_counts_as_compared() {
    let mut d = Data::new_file();
    for i in 0..8 {
        add(&mut d, "Health", &format!("Clinic {i}"), on(2026, 2, 3).add_months(i), 10_000);
    }
    add(&mut d, "Health", "Clinic 7", on(2026, 11, 5), 10_000);
    let r = all(&d);
    assert_eq!((r.to_review.len(), r.compared, r.uncompared), (0, 1, 8));
}

#[test]
fn a_category_with_few_bills_says_nothing() {
    let mut d = Data::new_file();
    for i in 0..7 {
        add(&mut d, "Health", &format!("Clinic {i}"), on(2026, 2, 3).add_months(i), 3_000);
    }
    add(&mut d, "Health", "Bright Dental", on(2026, 11, 5), 500_000);
    let r = all(&d);
    assert_eq!((r.to_review.len(), r.compared, r.uncompared), (0, 0, 8));
}

/// Trips: the amounts of a category that holds flights and museums vary too much to say.
#[test]
fn a_category_of_large_one_offs_is_not_surprised_by_another() {
    let mut d = book();
    d.add_category("Travel", false);
    for (i, cents) in [4_500, 62_000, 1_800, 31_000, 7_500, 12_000, 2_400, 48_000, 9_000].into_iter().enumerate() {
        add(&mut d, "Travel", &format!("Trip {i}"), on(2026, 6, 1).add_days(i as i64), cents);
    }
    add(&mut d, "Travel", "Blue Air", on(2026, 9, 1), 88_000);
    assert_eq!(listed(&d), []);
}

#[test]
fn winter_heating_is_expected_once_there_was_a_winter() {
    let mut d = book();
    let heat = [16_000, 15_500, 9_000, 4_000, 3_200, 3_000, 2_900, 3_000, 3_300, 4_200, 9_500, 15_000];
    for year in 0..3 {
        for (m, cents) in heat.iter().enumerate() {
            add(&mut d, "Gas", "Northern Gas", on(2024 + year, m as u32 + 1, 16), cents + i64::from(year) * 300);
        }
    }
    let r = d.unusual_review(Period { from: on(2025, 1, 1), to: on(2026, 12, 31) });
    assert_eq!(r.to_review, []);
    // Three times last January's.
    let cold = add(&mut d, "Gas", "Northern Gas", on(2027, 1, 16), 48_000);
    assert_eq!(listed(&d).last(), Some(&(vec![cold], Reason::Payee)));
}

#[test]
fn a_yearly_fee_beside_a_monthly_plan_is_listed_once() {
    let mut d = book();
    for m in 0..30 {
        add(&mut d, "Subscriptions", "Photo Vault", on(2024, 6, 3).add_months(m), 1_200);
    }
    let fees: Vec<BillId> = [2024, 2025, 2026].map(|y| add(&mut d, "Subscriptions", "Photo Vault", on(y, 11, 20), 14_000)).into();
    assert_eq!(listed(&d), [(vec![fees[0]], Reason::Payee)]);
}

/// One large bill doesn't make the next one ordinary. Two do.
#[test]
fn one_large_bill_does_not_hide_the_next() {
    let mut d = book();
    let b = monthly(&mut d, "Electricity", "City Power", &[10_000, 10_500, 9_800, 10_200, 39_000, 10_100, 9_900, 39_500, 10_000, 40_000]);
    assert_eq!(listed(&d), [(vec![b[7]], Reason::Payee), (vec![b[4]], Reason::Payee)]);
}

#[test]
fn a_recurring_charge_that_went_up_is_told_apart() {
    let mut d = book();
    let b = monthly(&mut d, "Other", "Storage Unit", &[10_000, 10_000, 10_000, 10_000, 10_000, 10_000, 18_000, 18_000]);
    let r = all(&d);
    let [f] = r.to_review.as_slice() else { panic!("{:?}", r.to_review) };
    assert_eq!((f.bill(), f.reason, f.usual, f.past.len()), (b[6], Reason::Recurring { every: 1 }, Money::from_cents(10_000), 6));
    // The same when it is a saved subscription, and when it pays something else there too.
    d.add_subscription("Storage Unit", 1, b[..3].to_vec(), Stage::Active);
    assert_eq!(listed(&d), [(vec![b[6]], Reason::Recurring { every: 1 })]);
    // Too far from the price to be one: a purchase.
    d.bills.iter_mut().filter(|x| b[6..].contains(&x.id)).for_each(|x| x.amount = Money::from_cents(39_000));
    assert_eq!(listed(&d), [(vec![b[7]], Reason::Payee), (vec![b[6]], Reason::Payee)]);
}

/// The plan's own charge came that day too, entered before the purchase or after it.
#[test]
fn a_purchase_on_a_charges_day_is_no_rise() {
    for day in [[18_000, 10_000], [10_000, 18_000]] {
        let mut d = book();
        let b = monthly(&mut d, "Other", "Storage Unit", &[10_000; 6]);
        let ids = day.map(|cents| add(&mut d, "Other", "Storage Unit", on(2026, 12, 12), cents));
        let bought = ids[usize::from(day[0] == 10_000)];
        assert_eq!(listed(&d), [(vec![bought], Reason::Payee)], "{day:?}");
        d.add_subscription("Storage Unit", 1, b, Stage::Active);
        assert_eq!(listed(&d), [(vec![bought], Reason::Payee)], "{day:?}");
    }
}

#[test]
fn a_rise_too_small_to_list_is_left_to_subscriptions() {
    let mut d = book();
    monthly(&mut d, "Subscriptions", "StreamFlix", &[999, 999, 999, 999, 999, 1_549, 1_549]);
    monthly(&mut d, "Housing", "Maple Court", &[150_000, 150_000, 150_000, 150_000, 150_000, 172_000]);
    assert_eq!(listed(&d), []);
}

#[test]
fn refunds_zero_bills_and_debt_payments_are_no_part_of_it() {
    let mut d = book();
    let b = monthly(&mut d, "Electricity", "City Power", &[10_000, -39_000, 10_500, 0, 9_800, 10_200]);
    let extra = add(&mut d, "Electricity", "City Power", on(2026, 11, 20), 90_000);
    let debt = Some(crate::model::AccountId(9));
    d.bills.iter_mut().find(|x| x.id == extra).unwrap().debt = debt;
    assert_eq!(listed(&d), []);
    // The same payment twice is listed all the same.
    let again = add(&mut d, "Electricity", "City Power", on(2026, 11, 20), 90_000);
    d.bills.iter_mut().find(|x| x.id == again).unwrap().debt = debt;
    assert_eq!(listed(&d), [(vec![extra, again], Reason::Twice)]);
    let _ = b;
}

#[test]
fn a_bill_given_back_in_full_is_settled() {
    let mut d = book();
    monthly(&mut d, "Electricity", "City Power", &POWER);
    add(&mut d, "Electricity", "City Power", on(2026, 11, 20), 39_000);
    // Bought, given back, bought again in one day.
    add(&mut d, "Other", "Harper & Lane", on(2026, 11, 3), 8_000);
    add(&mut d, "Other", "Harper & Lane", on(2026, 11, 3), -8_000);
    add(&mut d, "Other", "Harper & Lane", on(2026, 11, 3), 8_000);
    assert_eq!(listed(&d).len(), 1);
    add(&mut d, "Electricity", "City Power", on(2026, 12, 1), -39_000);
    assert_eq!(listed(&d), []);
}

/// What was given back is no history: it excuses nothing later, and no card shows it.
#[test]
fn nothing_is_compared_with_a_bill_given_back() {
    let mut d = book();
    for m in 0..24 {
        add(&mut d, "Electricity", "City Power", on(2024, 12, 12).add_months(m), 10_000 + i64::from(m % 4) * 300);
    }
    let back = add(&mut d, "Electricity", "City Power", on(2025, 11, 14), 39_000);
    add(&mut d, "Electricity", "City Power", on(2025, 11, 15), -39_000);
    let winter = add(&mut d, "Electricity", "City Power", on(2026, 1, 14), 39_000);
    let r = all(&d);
    assert_eq!(r.to_review.iter().map(Finding::bill).collect::<Vec<_>>(), [winter]);
    assert!(r.to_review[0].past.iter().all(|p| p.bill != back));
    d.delete_bill(winter);
    let later = add(&mut d, "Electricity", "City Power", on(2026, 11, 14), 39_000);
    assert_eq!(listed(&d), [(vec![later], Reason::Payee)]);
}

/// A yearly plan has too few charges for its payee's own median, and Subscriptions knows it.
#[test]
fn a_yearly_plan_that_doubled_is_a_recurring_charge() {
    for saved in [true, false] {
        for others in [0, 10] {
            let mut d = book();
            for i in 0..others {
                add(&mut d, "Insurance", &format!("Insurer {i}"), on(2026, 1, 5).add_days(i * 9), 12_000 + i * 100);
            }
            let b: Vec<BillId> = [(2024, 60_000), (2025, 60_000), (2026, 120_000)].map(|(y, cents)| add(&mut d, "Insurance", "Roadway Annual", on(y, 6, 8), cents)).into();
            if saved {
                d.add_subscription("Roadway Annual", 12, b[..2].to_vec(), Stage::Active);
            }
            let r = all(&d);
            let [f] = r.to_review.as_slice() else { panic!("{saved} {others}: {:?}", r.to_review) };
            assert_eq!((f.bill(), f.reason, f.usual), (b[2], Reason::Recurring { every: 12 }, Money::from_cents(60_000)), "{saved} {others}");
        }
    }
}

/// Of two at one price, one given back leaves one, in whatever order a file had them.
#[test]
fn a_refund_of_one_of_a_pair_leaves_no_pair() {
    for order in [[-1, 1, 1], [1, -1, 1], [1, 1, -1]] {
        let mut d = book();
        for sign in order {
            add(&mut d, "Other", "Harper & Lane", on(2026, 11, 11), sign * 39_000);
        }
        assert_eq!(listed(&d), [], "{order:?}");
    }
}

#[test]
fn a_split_bill_is_compared_whole_with_its_payee() {
    let mut d = book();
    monthly(&mut d, "Groceries", "Fresh Market", &[9_000, 9_500, 8_800, 9_200, 9_100]);
    let big = add(&mut d, "Groceries", "Fresh Market", on(2026, 12, 1), 50_000);
    let other = add(&mut d, "Groceries", "New Place", on(2026, 12, 2), 90_000);
    let (groceries, health) = (category(&d, "Groceries"), category(&d, "Health"));
    for b in d.bills.iter_mut().filter(|b| b.id == big || b.id == other) {
        let part = Money::from_cents(b.amount.cents() / 2);
        b.splits = vec![SplitLine { category: groceries, amount: part }, SplitLine { category: health, amount: part }];
    }
    assert_eq!(listed(&d), [(vec![big], Reason::Payee)]);
}

#[test]
fn two_charges_on_one_day() {
    let mut d = book();
    monthly(&mut d, "Subscriptions", "StreamFlix", &[1_549; 6]);
    let (a, b) = (d.bills.last().unwrap().id, add(&mut d, "Subscriptions", "streamflix", on(2026, 11, 12), 1_549));
    let r = all(&d);
    assert_eq!(r.to_review.iter().map(|f| (f.bills.clone(), f.reason, f.past.len())).collect::<Vec<_>>(), [(vec![a, b], Reason::Twice, 5)]);
    let c = add(&mut d, "Subscriptions", "StreamFlix", on(2026, 11, 12), 1_549);
    assert_eq!(listed(&d), [(vec![a, b, c], Reason::Twice)]);
}

#[test]
fn two_coffees_two_plans_and_two_classes_are_no_nuisance() {
    let mut d = book();
    for day in [2, 2, 9, 16, 16, 20] {
        add(&mut d, "Other", "Bean Bar", on(2026, 11, day), 475);
    }
    // Two small amounts once, at a place seen once.
    add(&mut d, "Other", "Corner Kiosk", on(2026, 11, 4), 900);
    add(&mut d, "Other", "Corner Kiosk", on(2026, 11, 4), 900);
    assert_eq!(listed(&d), []);
    // Two phones at one price: the first two months are listed, and no more.
    for m in 0..6 {
        for _ in 0..2 {
            add(&mut d, "Phone", "Carrier Mobile", on(2026, 5, 8).add_months(m), 4_500);
        }
    }
    assert_eq!(all(&d).to_review.iter().map(|f| f.date).collect::<Vec<_>>(), [on(2026, 6, 8), on(2026, 5, 8)]);
}

/// A small plan charged twice each month is listed as a large one is: two months, and no more.
#[test]
fn a_small_plan_charged_twice_is_listed_for_two_months() {
    let mut d = book();
    monthly(&mut d, "Subscriptions", "StreamFlix", &[1_549; 6]);
    for m in 8..=11 {
        add(&mut d, "Subscriptions", "StreamFlix", on(2026, m, 12), 1_549);
    }
    assert_eq!(all(&d).to_review.iter().map(|f| f.date).collect::<Vec<_>>(), [on(2026, 9, 12), on(2026, 8, 12)]);
}

#[test]
fn two_coffees_on_a_books_first_day_are_not_listed() {
    let mut d = Data::new_file();
    for _ in 0..2 {
        add(&mut d, "Other", "Bean Bar", on(2026, 11, 2), 475);
    }
    assert_eq!(listed(&d), []);
}

#[test]
fn two_charges_days_apart() {
    let mut d = book();
    let a = add(&mut d, "Groceries", "Fresh Market", on(2026, 10, 30), 8_317);
    let b = add(&mut d, "Groceries", "Fresh Market", on(2026, 11, 2), 8_317);
    assert_eq!(listed(&d), [(vec![a, b], Reason::Twice)]);
    // It belongs to the later one's period.
    assert_eq!(d.unusual_review(Period { from: on(2026, 10, 1), to: on(2026, 10, 31) }).to_review, []);
    assert_eq!(d.unusual_review(Period { from: on(2026, 11, 1), to: on(2026, 11, 30) }).to_review.len(), 1);
    // Six days is another visit, and so is the next of a run.
    d.bills.iter_mut().find(|x| x.id == b).unwrap().date = on(2026, 11, 5);
    assert_eq!(listed(&d), []);
    // A round price charged often says nothing.
    for day in [1, 4, 9, 12, 20, 23] {
        add(&mut d, "Transport", "City Parking", on(2026, 9, day), 4_000);
    }
    let first = listed(&d);
    assert_eq!(first.len(), 1, "{first:?}");
}

#[test]
fn bills_without_a_payee_are_twice_only_when_they_say_the_same() {
    let mut d = book();
    let a = add(&mut d, "Groceries", "", on(2026, 11, 2), 8_317);
    add(&mut d, "Health", "", on(2026, 11, 2), 8_317);
    assert_eq!(listed(&d), []);
    let b = add(&mut d, "Groceries", "  ", on(2026, 11, 2), 8_317);
    assert_eq!(listed(&d), [(vec![a, b], Reason::Twice)]);
    d.bills.last_mut().unwrap().note = "Party".into();
    assert_eq!(listed(&d), []);
}

#[test]
fn looks_right_settles_a_bill_and_a_pair() {
    let mut d = book();
    monthly(&mut d, "Electricity", "City Power", &POWER);
    let big = add(&mut d, "Electricity", "City Power", on(2026, 11, 20), 39_000);
    d.mark_right(&[big]);
    let r = all(&d);
    assert_eq!((r.to_review.len(), r.reviewed.len()), (0, 1));
    // The same again that day is new, though one of them was settled.
    let twin = add(&mut d, "Electricity", "City Power", on(2026, 11, 20), 39_000);
    assert_eq!(listed(&d), [(vec![big, twin], Reason::Twice)]);
    d.mark_right(&[big, twin]);
    assert_eq!(listed(&d), []);
    let third = add(&mut d, "Electricity", "City Power", on(2026, 11, 20), 39_000);
    assert_eq!(listed(&d), [(vec![big, twin, third], Reason::Twice)]);
}

#[test]
fn a_hidden_payee_is_not_listed_and_is_counted() {
    let mut d = book();
    monthly(&mut d, "Electricity", "City Power", &POWER);
    for _ in 0..2 {
        add(&mut d, "Electricity", "City Power", on(2026, 11, 20), 39_000);
    }
    d.hide_unusual_payee("city power");
    let r = all(&d);
    assert_eq!((r.to_review.len(), r.reviewed.len(), r.hidden), (0, 0, 1));
    assert_eq!(d.unusual_review(Period::year(2020)).hidden, 0);
}

#[test]
fn the_list_is_short_and_says_what_it_leaves_out() {
    let mut d = book();
    for i in 0..20 {
        let payee = format!("Shop {i:02}");
        monthly(&mut d, "Other", &payee, &[10_000, 11_000, 10_500, 9_900, 10_100, 60_000 + i64::from(i) * 1_000]);
    }
    let r = all(&d);
    assert_eq!((r.to_review.len(), r.more), (SHOWN, 20 - SHOWN));
    assert!(r.to_review.iter().all(|f| f.amount >= Money::from_cents(68_000)), "the most over stay");
    let first = r.to_review[0].bills.clone();
    d.mark_right(&first);
    assert_eq!(all(&d).more, 7, "the next one comes up");
}

/// What an old period lists never changes as bills are added after it.
#[test]
fn later_bills_change_nothing() {
    let mut d = book();
    let b = monthly(&mut d, "Other", "Storage Unit", &[10_000, 10_000, 10_000, 10_000, 10_000, 18_000, 10_000, 30_000, 10_000, 18_000, 18_000, 30_000]);
    monthly(&mut d, "Groceries", "Fresh Market", &[9_000, 12_000, 31_000, 7_000, 9_900, 45_000, 9_000, 9_000, 60_000, 8_000]);
    add(&mut d, "Groceries", "Fresh Market", on(2026, 6, 13), 9_900);
    d.add_subscription("Storage Unit", 1, b[6..].to_vec(), Stage::Dismissed);
    let whole = d.clone();
    for m in 1..=12 {
        let period = Period { from: on(2026, m, 1), to: on(2026, m, 1).last_of_month() };
        let mut then = whole.clone();
        then.bills.retain(|b| b.date <= period.to);
        assert_eq!(then.unusual_review(period).to_review, whole.unusual_review(period).to_review, "month {m}");
    }
}

#[test]
fn another_currency_needs_no_other_rules() {
    let mut d = book();
    monthly(&mut d, "Electricity", "City Power", &[8_400, 11_000, 10_200, 9_900, 12_600, 10_600, 39_000]);
    let before = all(&d);
    d.bills.iter_mut().for_each(|b| b.amount = Money::from_cents(b.amount.cents() * 150));
    let after = all(&d);
    assert_eq!(before.to_review.len(), 1);
    assert_eq!(before.to_review.iter().map(Finding::bill).collect::<Vec<_>>(), after.to_review.iter().map(Finding::bill).collect::<Vec<_>>());
}
