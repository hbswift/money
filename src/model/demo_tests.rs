use super::*;
use crate::model::AccountKind;

#[test]
fn is_deterministic() {
    assert_eq!(data(), data());
}

#[test]
fn has_what_the_screens_need() {
    let d = data();
    assert_eq!(d.snapshots.len(), 18);
    assert!(d.snapshots.windows(2).all(|w| w[0].date < w[1].date), "sorted, one per date");
    assert!(d.latest_snapshot().is_some_and(|s| s.date <= today()));

    let assets = d.accounts.iter().filter(|a| a.kind() == AccountKind::Asset).count();
    let liabilities = d.accounts.len() - assets;
    assert!(assets >= 5 && liabilities >= 3, "{assets} assets, {liabilities} liabilities");
    let archived: Vec<_> = d.accounts.iter().filter(|a| a.archived).collect();
    assert_eq!(archived.len(), 1);
    assert!(d.account_has_history(archived[0].id), "the archived account keeps its history");

    for c in &d.categories {
        assert!(d.bills.iter().any(|b| b.category == c.id), "no bills in {}", c.name);
    }
    let first = d.bills.first().map(|b| b.date);
    let last = d.bills.last().map(|b| b.date);
    assert!(first.is_some_and(|f| f.year() == 2024 && f.month() == 12), "{first:?}");
    assert!(last.is_some_and(|l| l <= today() && l.year() == 2026));
    assert!(d.bills.iter().all(|b| b.amount.is_positive()));

    assert_eq!(d.scenarios.len(), 3);
    for s in &d.scenarios {
        for a in d.active_accounts() {
            assert!(s.assumptions.iter().any(|x| x.account == a.id), "{} lacks {}", s.name, a.name);
        }
    }
}

#[test]
fn utilities_are_seasonal() {
    let d = data();
    let elec = d.categories.iter().find(|c| c.name == "Electricity").map(|c| c.id);
    let month_total = |m: u32| -> Money {
        d.bills.iter().filter(|b| Some(b.category) == elec && b.date.year() == 2025 && b.date.month() == m).map(|b| b.amount).sum()
    };
    assert!(month_total(7) > month_total(4), "summer electricity costs more than spring");
}

#[test]
fn net_worth_is_believable() {
    let d = data();
    let t = d.current_totals();
    assert!(t.assets > t.liabilities);
    let nw = t.net_worth.to_units_f64();
    assert!((200_000.0..800_000.0).contains(&nw), "net worth {nw}");
    let first = d.snapshots.first().map(|s| s.totals(&d.accounts).net_worth).unwrap_or_default();
    assert!(t.net_worth > first, "net worth grew over the period");
}

#[test]
fn ids_are_unique() {
    let d = data();
    let mut ids: Vec<u64> = d.accounts.iter().map(|a| a.id.0).collect();
    ids.extend(d.snapshots.iter().map(|s| s.id.0));
    ids.extend(d.categories.iter().map(|c| c.id.0));
    ids.extend(d.bills.iter().map(|b| b.id.0));
    ids.extend(d.scenarios.iter().map(|s| s.id.0));
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n);
    assert!(ids.iter().all(|&i| i < d.next_id));
}
