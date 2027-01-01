use super::*;
use crate::model::prices::Price;
use crate::model::{AccountCategory as C, Balance, Data, demo};

fn cents(n: i64) -> Money {
    Money::from_cents(n)
}

fn input(ticker: &str, shares: &str, value: i64) -> HoldingInput {
    HoldingInput { name: String::new(), ticker: ticker.to_owned(), quantity: Quantity::parse(shares).unwrap_or_default(), value: cents(value), ..Default::default() }
}

fn fixture() -> (Data, AccountId) {
    let mut d = Data::new_file();
    let a = d.add_account("Brokerage", C::Investment);
    d.upsert_snapshot(demo::today().add_months(-1), "", vec![Balance { account: a, amount: cents(3_120_418), by: Default::default() }]);
    (d, a)
}

#[test]
fn quantities_are_exact_and_read_as_typed() {
    let q = |t: &str| Quantity::parse(t);
    assert_eq!(q("62").map(Quantity::plain).as_deref(), Ok("62"));
    assert_eq!(q(" 1,250.750 ").map(|x| x.to_string()).as_deref(), Ok("1,250.75"));
    assert_eq!(q("0.00000001").map(Quantity::plain).as_deref(), Ok("0.00000001"), "a satoshi");
    assert_eq!(q(".5").map(Quantity::to_f64), Ok(0.5));
    assert!(q("").is_err() && q("-3").is_err() && q("1.123456789").is_err() && q("abc").is_err() && q(".").is_err());
    assert!(q("9999999999999999").is_err());
    let json = serde_json::to_string(&q("12.5").unwrap_or_default()).unwrap_or_default();
    assert_eq!(json, "\"12.5\"");
    assert_eq!(serde_json::from_str::<Quantity>(&json).ok(), q("12.5").ok());
}

#[test]
fn tickers_are_tidied_and_checked() {
    assert_eq!(parse_ticker(" vti ").as_deref(), Ok("VTI"));
    assert_eq!(parse_ticker("brk-b").as_deref(), Ok("BRK-B"));
    assert_eq!(parse_ticker("GC=F").as_deref(), Ok("GC=F"));
    assert!(parse_ticker("").is_err() && parse_ticker("two words").is_err() && parse_ticker("WAYTOOLONGATICKERNAME").is_err());
}

#[test]
fn whatever_the_holdings_dont_account_for_is_unallocated() {
    let (mut d, a) = fixture();
    assert_eq!(d.allocation(a), Allocation { balance: cents(3_120_418), allocated: Money::ZERO, unallocated: cents(3_120_418), over: Money::ZERO, holdings: 0 });
    let vti = d.add_holding(a, input("VTI", "62", 1_806_680));
    d.add_holding(a, input("VXUS", "110", 750_750));
    d.add_holding(a, HoldingInput { name: "Cash sweep".into(), ticker: String::new(), quantity: Quantity::ZERO, value: cents(509_796), ..Default::default() });
    let al = d.allocation(a);
    assert_eq!((al.allocated, al.unallocated, al.over, al.holdings), (cents(3_067_226), cents(53_192), Money::ZERO, 3));
    // The parts add up to the balance, and shares to one.
    assert_eq!(al.allocated + al.unallocated, al.balance);
    let shares: f64 = d.holdings_of(a).map(|h| al.share(h.value)).sum::<f64>() + al.share(al.unallocated);
    assert!((shares - 1.0).abs() < 1e-9);
    assert_eq!(d.holding(vti).and_then(|h| h.price("USD")).unwrap().words(crate::model::MoneyFmt::visible("$")), "$291.40");
    assert_eq!(d.holding(vti).map(Holding::label), Some("VTI"));
    // Before a holding is added, the form shows what would be left.
    assert_eq!(d.allocation_with(a, al.balance, cents(50_000)).unallocated, cents(3_192));
}

#[test]
fn more_than_the_balance_is_allowed_and_one_step_sets_the_balance() {
    let (mut d, a) = fixture();
    let h = d.add_holding(a, input("VTI", "62", 1_806_680));
    d.add_holding(a, input("BND", "200", 1_459_794));
    let al = d.allocation(a);
    assert!(al.is_over());
    assert_eq!((al.unallocated, al.over), (Money::ZERO, cents(146_056)), "never a negative Unallocated");
    assert_eq!(al.whole(), al.allocated);
    assert_eq!(d.latest_balance(a), Some(cents(3_120_418)), "the balance stays the truth: net worth doesn't move");
    let snapshots = d.snapshots.len();
    assert!(d.set_balance_to_holdings(a, demo::today()));
    assert_eq!(d.snapshots.len(), snapshots + 1, "recorded as today's balance");
    assert_eq!(d.latest_balance(a), Some(cents(3_266_474)));
    assert!(!d.allocation(a).is_over() && d.allocation(a).unallocated.is_zero());
    // Editing and removing a holding; removing gives its value back to Unallocated.
    assert!(d.update_holding(h, input("VTI", "60", 1_748_400)));
    assert!(d.delete_holding(h) && !d.delete_holding(h));
    assert_eq!(d.allocation(a).unallocated, cents(3_266_474 - 1_459_794));
    assert_eq!(d.balance_history(a).len(), 2);
}

#[test]
fn holdings_go_with_a_deleted_account_and_stay_with_an_archived_one() {
    let mut d = Data::new_file();
    let fresh = d.add_account("New", C::Investment);
    d.add_holding(fresh, input("VTI", "1", 100));
    d.delete_account(fresh);
    assert!(d.holdings.is_empty());
    let (mut d, a) = fixture();
    d.add_holding(a, input("VTI", "1", 100));
    assert!(d.delete_account(a), "it has history, so it's archived");
    assert_eq!(d.holdings.len(), 1);
    assert!(!d.set_balance_to_holdings(AccountId(999), demo::today()));
}

#[test]
fn a_file_without_holdings_reads_and_writes_as_before() {
    let d = Data::new_file();
    assert!(!serde_json::to_string(&d).unwrap_or_default().contains("holdings"));
    let (mut d, a) = fixture();
    let id = d.add_holding(a, input("VTI", "62.5", 1_806_680));
    let json = serde_json::to_string(&d).unwrap_or_default();
    let mut back: Data = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.holdings, d.holdings);
    back.next_id = 1;
    back.normalize();
    assert!(back.next_id > id.0, "ids of holdings count when a file is loaded");
}

#[test]
fn a_quantity_too_large_is_refused_never_wrapped() {
    let q = |t: &str| Quantity::parse(t);
    // The most that can be typed, to the last decimal below it.
    assert_eq!(q("10000000000").map(Quantity::plain).as_deref(), Ok("10000000000"));
    assert_eq!(q("9,999,999,999.99999999").map(Quantity::plain).as_deref(), Ok("9999999999.99999999"));
    // Past it: a clear refusal. One hundred billion used to overflow (a panic in a debug
    // build; in a release build a negative number, saved as text no file could be read from).
    for too_many in ["10000000000.00000001", "10000000001", "92233720368", "92233720369", "100000000000", "1000000000000", "99999999999999999999999999"] {
        assert_eq!(q(too_many), Err("That's too many: at most 10,000,000,000.".to_owned()), "{too_many}");
    }
    // Whatever is accepted goes to text and back unchanged, typed or saved.
    for text in ["0", "0.00000001", "62", "12.5", "1250.75", "9999999999.99999999", "10000000000"] {
        let n = q(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(q(&n.plain()), Ok(n), "{text}");
        let json = serde_json::to_string(&n).unwrap_or_default();
        assert!(!json.contains('-'), "{json}");
        assert_eq!(serde_json::from_str::<Quantity>(&json).ok(), Some(n), "{text}");
    }
    // A file may hold more than can be typed (written before the limit), as long as it fits;
    // what doesn't fit is an error, not another number.
    let big = serde_json::from_str::<Quantity>("\"50000000000.5\"").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(big.plain(), "50000000000.5");
    assert!(serde_json::from_str::<Quantity>("\"100000000000\"").is_err());
    assert!(serde_json::from_str::<Quantity>("\"-84467440737.-9551616\"").is_err());
}

#[test]
fn a_comma_is_a_thousands_separator_or_nothing() {
    let q = |t: &str| Quantity::parse(t);
    // In its place it groups thousands.
    assert_eq!(q("1,250").map(Quantity::plain).as_deref(), Ok("1250"));
    assert_eq!(q("1,250,000.5").map(Quantity::plain).as_deref(), Ok("1250000.5"));
    assert_eq!(q("12,345.678").map(Quantity::plain).as_deref(), Ok("12345.678"));
    // Anywhere else it is refused: "0,05" must never be read as 5, nor "1,5" as 15.
    let say = "Use a point for decimals, like 0.05. Commas only separate thousands (1,250).";
    for wrong in ["0,05", "1,5", "12,50", "1,2345", ",5", "1,250,00", "1250,000", "1.2,5", "1,,250", "1,250,"] {
        assert_eq!(q(wrong), Err(say.to_owned()), "{wrong}");
    }
    assert_eq!(q("0.05").map(Quantity::plain).as_deref(), Ok("0.05"));
}

#[test]
fn a_leading_zero_is_never_a_thousands_group() {
    let say = "Use a point for decimals, like 0.05. Commas only separate thousands (1,250).";
    for wrong in ["0,005", "0,125", "0,250,000", "00,500"] {
        assert_eq!(Quantity::parse(wrong), Err(say.to_owned()), "{wrong}");
    }
    assert_eq!(Quantity::parse("0.005").map(Quantity::plain).as_deref(), Ok("0.005"));
    assert_eq!(Quantity::parse("1,005").map(Quantity::plain).as_deref(), Ok("1005"));
}

#[test]
fn a_small_holdings_price_is_the_one_fetched_not_its_rounded_value_divided_back() {
    use crate::model::prices::Quote;
    let (mut d, a) = fixture();
    let id = d.add_holding(a, input("BTC-USD", "0.0001", 0));
    let h = d.holdings.iter_mut().find(|h| h.id == id).unwrap_or_else(|| panic!("the holding"));
    // Priced at 47,426: worth 4.74 to the cent.
    h.quote = Some(Quote { price: Price::sample(47_426.0), currency: "USD".into(), at: 0 });
    h.value = cents(474);
    assert_eq!(h.price("USD").unwrap().words(crate::model::MoneyFmt::visible("$")), "$47,426.00", "not 47,400");
    // A value typed since is no longer the quote's: the price is worked out from it.
    h.value = cents(500);
    assert_eq!(h.price("USD").unwrap().words(crate::model::MoneyFmt::visible("$")), "$50,000.00");
    // A quote in another currency was never applied: its price isn't shown as this book's,
    // even when it happens to come to the same value (0.0001 at CAD 135 is also 1 cent).
    h.quote = Some(Quote { price: Price::sample(135.0), currency: "CAD".into(), at: 0 });
    h.value = cents(1);
    assert_eq!(h.price("USD").unwrap().words(crate::model::MoneyFmt::visible("$")), "$100.00", "worked out from the value typed");
    h.quote = Some(Quote { price: Price::sample(2.01), currency: "USD".into(), at: 0 });
    h.value = Money::ZERO;
    assert_eq!(h.price("USD").unwrap().words(crate::model::MoneyFmt::visible("$")), "$2.01", "a tiny holding rounded to zero still has its quote");
}

#[test]
fn a_price_under_a_cent_is_written_out_not_rounded_to_nothing() {
    assert_eq!(Holding::price_words(291.4, crate::model::MoneyFmt::visible("$")), "$291.40");
    assert_eq!(Holding::price_words(0.01, crate::model::MoneyFmt::visible("$")), "$0.01");
    assert_eq!(Holding::price_words(0.00001234, crate::model::MoneyFmt::visible("$")), "$0.00001234", "a coin's price");
    assert_eq!(Holding::price_words(0.005, crate::model::MoneyFmt::visible("$")), "$0.005");
    assert_eq!(Holding::price_words(0.000000001, crate::model::MoneyFmt::visible("$")), "under $0.00000001");
    // Under a unit, four figures of it: a coin at a cent and a half isn't "$0.01".
    assert_eq!(Holding::price_words(0.0149, crate::model::MoneyFmt::visible("$")), "$0.0149");
    assert_eq!(Holding::price_words(0.5, crate::model::MoneyFmt::visible("$")), "$0.50");
    assert_eq!(Holding::price_words(0.123456, crate::model::MoneyFmt::visible("$")), "$0.1235");
    assert_eq!(Holding::price_words(0.999996, crate::model::MoneyFmt::visible("$")), "$1.00");
    assert_eq!(Holding::price_words(1.0, crate::model::MoneyFmt::visible("$")), "$1.00");
}
