use super::*;
use crate::model::demo_more::held;

#[test]
fn by_holding_matches_the_design() {
    let d = held();
    let p = d.portfolio(By::Holding, None);
    assert_eq!((p.total, p.holdings, p.accounts), (Money::from_cents(11_653_928), 6, 2));
    let labels: Vec<&str> = p.groups.iter().map(|g| g.label.as_str()).collect();
    assert_eq!(labels, ["VTI", "Target Retirement 2050", "VXUS", "AAPL", "BND"]);
    let vti = &p.groups[0];
    assert_eq!((vti.value, vti.accounts, vti.quantity), (Money::from_cents(6_847_900), 2, Some(235.0)));
    assert_eq!(p.weight_tenths(vti.value), Some(588));
    assert_eq!(p.weight_tenths(p.groups[1].value), Some(180));
}

#[test]
fn by_kind_and_the_review() {
    let d = held();
    let p = d.portfolio(By::Kind, None);
    assert_eq!(p.groups[0].label, "Ticker");
    assert_eq!((p.groups[0].value, p.groups[0].subtitle.as_str(), p.groups[0].accounts), (Money::from_cents(9_553_928), "4 symbols", 2));
    assert_eq!(p.weight_tenths(p.groups[0].value), Some(820));
    let r = d.holdings_review();
    let brokerage = r.iter().find(|x| d.account(x.account).is_some_and(|a| a.name == "Brokerage")).unwrap_or_else(|| panic!("brokerage"));
    assert_eq!((brokerage.holdings, brokerage.unallocated()), (Money::from_cents(6_639_928), Some(Money::from_cents(177_757))));
    let roth = r.iter().find(|x| d.account(x.account).is_some_and(|a| a.name == "Roth IRA")).unwrap_or_else(|| panic!("roth"));
    assert_eq!((roth.holdings, roth.over()), (Money::from_cents(5_014_000), Some(Money::from_cents(182_406))));
}
