use super::*;
use crate::model::prices::Price;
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

/// Astra round 2, 10: a holding's page shows one price only when every holding has it (to
/// eight decimals), takes a coin's fetched price while it still gives the value, and never
/// compares a price quoted in another currency.
#[test]
fn prices_are_each_holdings_own_never_an_average() {
    use crate::model::holdings::{HoldingInput, Quantity};
    use crate::model::prices::Quote;
    let mut d = Data::new_file();
    let a = d.add_account("Brokerage", crate::model::AccountCategory::Investment);
    let input = |q: &str, cents: i64| HoldingInput { ticker: "VTI".into(), quantity: Quantity::parse(q).unwrap_or_default(), value: Money::from_cents(cents), ..Default::default() };
    let one = d.add_holding(a, input("1", 1_000));
    let two = d.add_holding(a, input("1", 2_000));
    let h = |d: &Data, id| d.holdings.iter().find(|h| h.id == id).cloned().unwrap_or_else(|| panic!("holding"));
    let (h1, h2) = (h(&d, one), h(&d, two));
    assert_eq!(prices_of([&h1, &h2], "USD"), Prices::Vary, "$10 and $20 are not $15");
    assert_eq!(prices_of([&h1], "USD"), Prices::Same(UnitPrice::Statement(10.0)));
    // A coin: 0.0001 at a quote of 47,426 is stored as $4.74; its price is the quote.
    let coin = HoldingInput { coin: "bitcoin".into(), quantity: Quantity::parse("0.0001").unwrap_or_default(), value: Money::from_cents(474), ..Default::default() };
    let c = d.add_holding(a, coin);
    if let Some(x) = d.holdings.iter_mut().find(|x| x.id == c) { x.quote = Some(Quote { price: Price::sample(47_426.0), currency: "USD".into(), at: 0 }); }
    assert_eq!(prices_of([&h(&d, c)], "USD"), Prices::Same(UnitPrice::Quoted(&Price::sample(47_426.0))));
    // The same f64, but two different unit prices to eight decimal places.
    let quoted = |raw| {
        let mut coin = h(&d, c);
        coin.value = Money::ZERO;
        coin.quote.as_mut().unwrap().price = serde_json::from_str(raw).unwrap();
        coin
    };
    assert_eq!(prices_of([&quoted("4.99999999999999999999e-9"), &quoted("5e-9")], "USD"), Prices::Vary);
    // Quoted in another currency: no price in the book's money to compare.
    if let Some(x) = d.holdings.iter_mut().find(|x| x.id == one) { x.quote = Some(Quote { price: Price::sample(9.0), currency: "EUR".into(), at: 0 }); }
    assert_eq!(prices_of([&h(&d, one)], "USD"), Prices::Unknown);
}

#[test]
fn the_ring_centre_rolls_over_to_a_million() {
    assert_eq!(ring_centre(Money::from_cents(11_653_928), crate::model::MoneyFmt::visible("$")), "$116.5K");
    assert_eq!(ring_centre(Money::from_units(1_000), crate::model::MoneyFmt::visible("$")), "$1.0K");
    assert_eq!(ring_centre(Money::from_units(999), crate::model::MoneyFmt::visible("$")), "$999");
    assert_eq!(ring_centre(Money::from_cents(11_665_000), crate::model::MoneyFmt::visible("$")), "$116.7K", "a tie rounds away from zero");
    assert_eq!(ring_centre(Money::from_units(999_949), crate::model::MoneyFmt::visible("$")), "$999.9K");
    // $999,950 used to read "$1000.0K".
    assert_eq!(ring_centre(Money::from_units(999_950), crate::model::MoneyFmt::visible("$")), "$1M");
    assert_eq!(ring_centre(Money::from_units(1_250_000), crate::model::MoneyFmt::visible("$")), "$1.25M");
}
