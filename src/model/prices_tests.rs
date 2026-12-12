use super::*;
use crate::model::holdings::{HoldingInput, Quantity};
use crate::model::{AccountCategory as C, demo};

fn usd(cents: i64) -> Money {
    Money::from_cents(cents)
}

fn quote(price: f64, currency: &str) -> Result<Quote, QuoteError> {
    Ok(Quote { price, currency: currency.into(), at: 1_797_000_000 })
}

fn ticker(t: &str) -> Ask {
    Ask::Ticker(t.into())
}

struct Book {
    d: Data,
    brokerage: AccountId,
    ira: AccountId,
    checking: AccountId,
}

/// A brokerage account ($10,000: 10 VTI at $290 and 20 BND at $73 typed, $5,640 unallocated),
/// an IRA ($5,000: 100 VOD.L priced in pence), and a checking account with no holdings, all
/// recorded a month ago.
fn book() -> Book {
    let mut d = Data::new_file();
    let (brokerage, ira, checking) = (d.add_account("Brokerage", C::Investment), d.add_account("IRA", C::Retirement), d.add_account("Checking", C::Cash));
    let last = demo::today().add_months(-1);
    let bal = |account, cents| Balance { account, amount: usd(cents), by: By::Typed };
    d.upsert_snapshot(last, "", vec![bal(brokerage, 1_000_000), bal(ira, 500_000), bal(checking, 250_000)]);
    let hold = |ticker: &str, shares: &str, cents: i64| HoldingInput { name: String::new(), ticker: ticker.into(), quantity: Quantity::parse(shares).unwrap_or_default(), value: usd(cents), ..Default::default() };
    d.add_holding(brokerage, hold("VTI", "10", 290_000));
    d.add_holding(brokerage, hold("BND", "20", 146_000));
    d.add_holding(ira, hold("VOD.L", "100", 80_000));
    Book { d, brokerage, ira, checking }
}

#[test]
fn only_the_symbols_are_asked_for_each_once() {
    let mut b = book();
    let again = HoldingInput { name: String::new(), ticker: "VTI".into(), quantity: Quantity::parse("1").unwrap_or_default(), value: usd(29_000), ..Default::default() };
    b.d.add_holding(b.ira, again);
    assert_eq!(b.d.price_asks(), [ticker("BND"), ticker("VOD.L"), ticker("VTI")]);
    assert_eq!(b.d.currency_code(), "USD", "guessed from the $ until the book says otherwise");
    assert!(Data::new_file().price_asks().is_empty());
}

#[test]
fn a_refresh_reprices_holdings_and_is_the_days_snapshot() {
    let mut b = book();
    let today = demo::today();
    let answers = vec![(ticker("VTI"), quote(300.0, "USD")), (ticker("BND"), quote(72.5, "USD")), (ticker("VOD.L"), quote(72.1, "GBp"))];
    let (report, _) = b.d.apply_prices(today, &answers);
    // VTI 10 × 300 = 3,000 (+100); BND 20 × 72.50 = 1,450 (−10): the account moves by +90,
    // and the unallocated 5,640 is left alone.
    assert_eq!((report.asked, report.answered, report.priced.len()), (3, 3, 2));
    assert_eq!(report.moved, [(b.brokerage, usd(1_009_000), usd(1_000_000))]);
    assert_eq!(b.d.allocation(b.brokerage).unallocated, usd(564_000));
    // The holding priced in pence is left as typed, with its quote kept to say why.
    assert_eq!(report.other_currency.len(), 1);
    let vod = b.d.holdings_of(b.ira).next().cloned().unwrap_or_else(|| panic!("VOD"));
    assert_eq!((vod.value, vod.quote.map(|q| q.currency)), (usd(80_000), Some("GBp".to_owned())));
    // Today's snapshot: the repriced account, and the others carried forward and marked so.
    let snap = b.d.snapshot_on(today).cloned().unwrap_or_else(|| panic!("a snapshot today"));
    assert!(report.snapshot);
    assert_eq!((snap.balance(b.brokerage), snap.by(b.brokerage)), (Some(usd(1_009_000)), Some(By::Priced)));
    assert_eq!((snap.balance(b.ira), snap.by(b.ira)), (Some(usd(500_000)), Some(By::Carried)));
    assert_eq!((snap.balance(b.checking), snap.by(b.checking)), (Some(usd(250_000)), Some(By::Carried)));
    assert_eq!(snap.recorded_by(), RecordedBy::Refresh);
    assert_eq!(b.d.snapshots.len(), 2);
    assert_eq!(b.d.prices_as_of(b.brokerage), Some(1_797_000_000));
    // A later refresh the same day replaces it (one snapshot per date).
    let (again, _) = b.d.apply_prices(today, &[(ticker("VTI"), quote(310.0, "USD")), (ticker("BND"), quote(72.5, "USD"))]);
    assert_eq!(b.d.snapshots.len(), 2);
    assert_eq!(again.moved, [(b.brokerage, usd(1_019_000), usd(1_009_000))]);
    assert_eq!(b.d.snapshot_on(today).map(|s| s.recorded_by()), Some(RecordedBy::Refresh));
}

#[test]
fn a_balance_typed_that_day_stands() {
    let mut b = book();
    let today = demo::today();
    // This morning the brokerage balance was typed by hand; the checking line was left as offered.
    b.d.upsert_snapshot(today, "month end", vec![
        Balance { account: b.brokerage, amount: usd(1_050_000), by: By::Typed },
        Balance { account: b.ira, amount: usd(500_000), by: By::Kept },
        Balance { account: b.checking, amount: usd(250_000), by: By::Kept },
    ]);
    let ira_hold = HoldingInput { name: String::new(), ticker: "VXUS".into(), quantity: Quantity::parse("10").unwrap_or_default(), value: usd(68_000), ..Default::default() };
    b.d.add_holding(b.ira, ira_hold);
    let answers = vec![(ticker("VTI"), quote(300.0, "USD")), (ticker("BND"), quote(72.5, "USD")), (ticker("VXUS"), quote(70.0, "USD"))];
    let (report, _) = b.d.apply_prices(today, &answers);
    let snap = b.d.snapshot_on(today).cloned().unwrap_or_else(|| panic!("today"));
    // The typed balance stands (its holdings are repriced; Unallocated absorbs the difference).
    assert_eq!((snap.balance(b.brokerage), snap.by(b.brokerage)), (Some(usd(1_050_000)), Some(By::Typed)));
    assert_eq!(report.stood, [b.brokerage]);
    assert_eq!(b.d.holdings_of(b.brokerage).map(|h| h.value).collect::<Vec<_>>(), [usd(300_000), usd(145_000)]);
    // The account that wasn't typed is repriced: 10 × 70 = 700, up 20.
    assert_eq!((snap.balance(b.ira), snap.by(b.ira)), (Some(usd(502_000)), Some(By::Priced)));
    assert_eq!((snap.balance(b.checking), snap.by(b.checking)), (Some(usd(250_000)), Some(By::Kept)));
    assert_eq!((snap.recorded_by(), snap.note.as_str()), (RecordedBy::Both, "month end"));
}

#[test]
fn nothing_priced_makes_no_snapshot_and_failures_are_named() {
    let mut b = book();
    let before = b.d.clone();
    let offline = vec![(ticker("VTI"), Err(QuoteError::Offline)), (ticker("BND"), Err(QuoteError::Offline)), (ticker("VOD.L"), Err(QuoteError::Offline))];
    let (report, _) = b.d.apply_prices(demo::today(), &offline);
    assert!(!report.snapshot && b.d == before, "nothing changed");
    assert_eq!(report.sole_failure(), Some(&QuoteError::Offline));
    // Some priced, one unknown, one refused: the priced ones are saved and the rest named.
    let partial = vec![(ticker("VTI"), quote(300.0, "USD")), (ticker("BND"), Err(QuoteError::Unknown)), (ticker("VOD.L"), Err(QuoteError::RateLimited))];
    let (report, _) = b.d.apply_prices(demo::today(), &partial);
    assert!(report.snapshot);
    assert_eq!((report.asked, report.answered), (3, 1));
    assert_eq!(report.failed, [("BND".to_owned(), QuoteError::Unknown), ("VOD.L".to_owned(), QuoteError::RateLimited)]);
    assert_eq!(report.sole_failure(), None);
    assert_eq!(report.moved, [(b.brokerage, usd(1_010_000), usd(1_000_000))], "the unpriced holding keeps its value");
}

#[test]
fn a_refresh_can_be_undone() {
    let mut b = book();
    let before = b.d.clone();
    let today = demo::today();
    let (_, undo) = b.d.apply_prices(today, &[(ticker("VTI"), quote(300.0, "USD"))]);
    assert!(b.d != before);
    b.d.undo_prices(undo);
    assert_eq!(b.d.snapshots, before.snapshots);
    assert_eq!(b.d.holdings, before.holdings);
    // With a snapshot already on the day: back to exactly that one.
    b.d.upsert_snapshot(today, "typed", vec![Balance { account: b.checking, amount: usd(260_000), by: By::Typed }]);
    let typed = b.d.snapshot_on(today).cloned();
    let (_, undo) = b.d.apply_prices(today, &[(ticker("VTI"), quote(300.0, "USD"))]);
    assert_ne!(b.d.snapshot_on(today).cloned(), typed);
    b.d.undo_prices(undo);
    assert_eq!(b.d.snapshot_on(today).cloned(), typed);
}

#[test]
fn old_files_read_as_typed_and_plain_balances_are_written_as_before() {
    let b: Balance = serde_json::from_str(r#"{"account":3,"amount":1500}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(b.by, By::Typed);
    assert_eq!(serde_json::to_string(&b).unwrap_or_default(), r#"{"account":3,"amount":1500}"#);
    let priced = Balance { by: By::Priced, ..b };
    assert!(serde_json::to_string(&priced).unwrap_or_default().contains(r#""by":"priced""#));
    let json = serde_json::to_string(&Data::new_file()).unwrap_or_default();
    assert!(!json.contains("currency_code") && !json.contains("price_consent"));
    assert_eq!((guess_currency("€"), guess_currency("kr")), ("EUR", ""));
}
