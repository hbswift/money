//! The earliest age for couples, case by case.

use super::*;

/// A couple with untaxed money only, $1,000 a month, no growth or inflation, to 95.
fn couple(ages: [u32; 2], typed: [u32; 2]) -> Retirement {
    Retirement {
        people: vec![
            Retiree { name: "A".into(), born: 2026 - ages[0] as i32, retire_age: typed[0] },
            Retiree { name: "B".into(), born: 2026 - ages[1] as i32, retire_age: typed[1] },
        ],
        monthly_spend: usd(1_000),
        inflation_bp: 0,
        growth_after_bp: 0,
        end_age: 95,
        ..Retirement::default()
    }
}

/// Sets the typed ages to the answer (what Try does) and asserts the plan as asked then
/// lasts and the answer is the same.
fn tried_again(r: &Retirement, pots: &[Pot], e: &[u32]) {
    let mut tried = r.clone();
    for (p, age) in tried.people.iter_mut().zip(e) {
        p.retire_age = *age;
    }
    let again = answer(&tried, pots, 2026);
    assert!(again.asked.lasts(), "{:?} → {e:?}", r.people);
    assert_eq!(again.asked_ages, e, "{:?}", r.people);
    assert_eq!(again.earliest.as_deref(), Some(e), "{:?} → {e:?}", r.people);
}

#[test]
fn someone_at_their_age_doesnt_hold_back_a_partner_who_could_retire_sooner() {
    // A is 65 with 65 typed, B 60 with 65 typed. B could retire now (the plan at shift −5
    // lasts), but the search started where A reached now and said 65 & 65 was the earliest.
    let pots = [pot(2_000_000.0, TaxTreatment::Free)];
    let r = couple([65, 60], [65, 65]);
    assert!(plan(&r, &pots, 2026, -5).lasts());
    let a = answer(&r, &pots, 2026);
    assert_eq!(a.asked_ages, [65, 65]);
    assert_eq!(a.earliest, Some(vec![65, 60]));
    tried_again(&r, &pots, &[65, 60]);
    // 64 typed for A is the same plan (A retires now either way) and the same answer.
    assert_eq!(answer(&couple([65, 60], [64, 65]), &pots, 2026).earliest, Some(vec![65, 60]));
    // Reversed, reversed.
    assert_eq!(answer(&couple([60, 65], [65, 65]), &pots, 2026).earliest, Some(vec![60, 65]));
}

#[test]
fn both_ahead_by_different_gaps_each_move_until_they_reach_now() {
    // 60 and 62, both typed 65: it stopped at 62 & 62 and never tried A at 60. Moving the
    // first who reaches now like someone past their age would answer 62 & 62 and then, after
    // Try, 60 & 62.
    let pots = [pot(2_000_000.0, TaxTreatment::Free)];
    let r = couple([60, 62], [65, 65]);
    assert_eq!(answer(&r, &pots, 2026).earliest, Some(vec![60, 62]));
    tried_again(&r, &pots, &[60, 62]);
    // With too little money for now, both move later together from their typed ages: B is
    // held at now only until A's move takes B's typed age past it.
    let pots = [pot(360_000.0, TaxTreatment::Free)];
    let a = answer(&r, &pots, 2026);
    let e = a.earliest.clone().unwrap_or_else(|| panic!("an age works"));
    assert_eq!(e, [65, 65], "30 years of $12,000 from when A, the younger, is 65 until A is 95: {e:?}");
    tried_again(&r, &pots, &e);
}

#[test]
fn everyone_exactly_at_their_age_retires_now_or_all_move_later() {
    let r = couple([60, 62], [60, 62]);
    let a = answer(&r, &[pot(2_000_000.0, TaxTreatment::Free)], 2026);
    assert_eq!(a.asked_ages, [60, 62]);
    assert_eq!(a.earliest, Some(vec![60, 62]));
    // Too little for now: both move later by the same years.
    let pots = [pot(300_000.0, TaxTreatment::Free)];
    let a = answer(&r, &pots, 2026);
    assert!(!a.asked.lasts());
    assert_eq!(a.earliest, Some(vec![70, 72]), "25 years of $12,000 to A's 95");
    tried_again(&r, &pots, &[70, 72]);
}

#[test]
fn a_partner_at_the_oldest_age_still_lets_an_answer_be_found() {
    // A partner aged 111, typed 110 the year before (so 111 after Try): the range of shifts
    // was empty and the page said "On track…" beside "No retirement age up to 95…".
    let pots = [pot(2_000_000.0, TaxTreatment::Free)];
    for typed in [110, 111] {
        let r = couple([70, 111], [79, typed]);
        let a = answer(&r, &pots, 2026);
        assert!(a.asked.lasts());
        assert_eq!(a.earliest, Some(vec![70, 111]), "typed {typed}");
        tried_again(&r, &pots, &[70, 111]);
        // Nobody ahead: everyone retires now.
        let r = couple([79, 111], [79, typed]);
        let a = answer(&r, &pots, 2026);
        assert!(a.asked.lasts());
        assert_eq!(a.earliest, Some(vec![79, 111]), "typed {typed}");
    }
}

#[test]
fn a_single_person_ahead_at_or_past_their_age() {
    let base = |age, typed| Retirement { people: one(age, typed), monthly_spend: usd(1_000), inflation_bp: 0, end_age: 95, growth_after_bp: 0, ..Retirement::default() };
    let plenty = [pot(2_000_000.0, TaxTreatment::Free)];
    let short = [pot(240_000.0, TaxTreatment::Free)];
    for age in [60, 65, 70] {
        let r = base(age, 65);
        let a = answer(&r, &plenty, 2026);
        assert_eq!(a.asked_ages, [age.max(65)]);
        assert_eq!(a.earliest, Some(vec![age]), "plenty: retire now at {age}");
        // 20 years of $12,000 from 75 to 95, whatever the age now.
        assert_eq!(answer(&r, &short, 2026).earliest, Some(vec![75]), "age {age}");
    }
}

#[test]
fn every_couples_answer_lasts_is_found_when_the_plan_does_and_is_the_same_after_try() {
    let ages = [50, 58, 60, 62, 65, 67, 70, 80];
    let typed = [55, 60, 62, 65, 70, 80];
    for &a in &ages {
        for &b in &ages {
            for &ta in &typed {
                for &tb in &typed {
                    for saved in [150_000.0, 400_000.0, 2_000_000.0] {
                        let r = couple([a, b], [ta, tb]);
                        let pots = [pot(saved, TaxTreatment::Free)];
                        let ans = answer(&r, &pots, 2026);
                        if ans.asked.lasts() {
                            assert!(ans.earliest.is_some(), "{:?} lasts as asked", r.people);
                        }
                        // Each moves earlier until they reach now: when everyone retiring now
                        // lasts, that is the answer.
                        if plan(&couple([a, b], [a, b]), &pots, 2026, 0).lasts() {
                            assert_eq!(ans.earliest, Some(vec![a, b]), "{:?}", r.people);
                        }
                        let Some(e) = ans.earliest else { continue };
                        assert!(e[0] >= a && e[1] >= b, "{:?} → {e:?}", r.people);
                        // Nobody is moved later than the plan as asked when it lasts.
                        if ans.asked.lasts() {
                            assert!(e.iter().zip(&ans.asked_ages).all(|(e, x)| e <= x), "{:?} → {e:?}", r.people);
                        }
                        // With nobody ahead, everyone moves the same years on from their age now.
                        if ta <= a && tb <= b {
                            assert_eq!(e[0] - a, e[1] - b, "{:?} → {e:?}", r.people);
                        }
                        tried_again(&r, &pots, &e);
                    }
                }
            }
        }
    }
}

#[test]
fn with_nobody_ahead_everyone_moves_later_from_their_age_now() {
    // 67 and 69, both typed 65: 28 years to pay for now, $324,000 pays for 27. It answered
    // "1 year later, at 68, with your partner retiring now (at 69)": the typed ages, long
    // passed, were what moved.
    let r = couple([67, 69], [65, 65]);
    let pots = [pot(324_000.0, TaxTreatment::Free)];
    let a = answer(&r, &pots, 2026);
    assert!(!a.asked.lasts());
    assert_eq!(a.asked_ages, [67, 69]);
    assert_eq!(a.earliest, Some(vec![68, 70]));
    tried_again(&r, &pots, &[68, 70]);
    // Both 70, typed 60 and 68, five years short: it answered 70 & 75.
    let r = couple([70, 70], [60, 68]);
    let pots = [pot(240_000.0, TaxTreatment::Free)];
    assert_eq!(answer(&r, &pots, 2026).earliest, Some(vec![75, 75]));
    tried_again(&r, &pots, &[75, 75]);
    // One exactly at their age, one past: 60 & 65 was the answer.
    let r = couple([60, 60], [55, 60]);
    let pots = [pot(360_000.0, TaxTreatment::Free)];
    assert_eq!(answer(&r, &pots, 2026).earliest, Some(vec![65, 65]));
    tried_again(&r, &pots, &[65, 65]);
    // The ages a shift stands for are the ages its plan retires at.
    assert_eq!(retire_ages(&r, 2026, 0), [60, 60]);
    assert_eq!(plan(&r, &pots, 2026, 3).years_to_retire, 3);
    assert_eq!(retire_ages(&r, 2026, 3), [63, 63]);
}

#[test]
fn someone_at_the_oldest_age_stays_now_and_doesnt_stop_the_others_moving_later() {
    // 60 (typed 60) and 111 (typed 110, the oldest allowed): nobody is ahead, and the one
    // aged 111 left no room to move, so nothing later was tried and no age was found.
    let r = couple([60, 111], [60, 110]);
    let pots = [pot(360_000.0, TaxTreatment::Free)];
    let a = answer(&r, &pots, 2026);
    assert!(!a.asked.lasts());
    assert_eq!(a.earliest, Some(vec![65, 111]));
    tried_again(&r, &pots, &[65, 111]);
}
