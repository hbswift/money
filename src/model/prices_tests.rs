use super::*;
use crate::model::holdings::{HoldingInput, Quantity};
use crate::model::{AccountCategory as C, SnapshotId, demo};

fn usd(cents: i64) -> Money {
    Money::from_cents(cents)
}

fn quote(price: f64, currency: &str) -> Result<Quote, QuoteError> {
    Ok(Quote { price: Price::sample(price), currency: currency.into(), at: 1_797_000_000 })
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
    assert_eq!(b.d.currency_code(), "USD", "a new book is US dollars, stored");
    assert!(Data::new_file().price_asks().is_empty());
}

#[test]
fn a_refresh_reprices_holdings_and_is_the_days_snapshot() {
    let mut b = book();
    let today = demo::today();
    let answers = vec![(ticker("VTI"), quote(300.0, "USD")), (ticker("BND"), quote(72.5, "USD")), (ticker("VOD.L"), quote(72.1, "GBp"))];
    let (report, _) = b.d.apply_prices(today, &answers, "USD");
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
    let (again, _) = b.d.apply_prices(today, &[(ticker("VTI"), quote(310.0, "USD")), (ticker("BND"), quote(72.5, "USD"))], "USD");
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
    let (report, _) = b.d.apply_prices(today, &answers, "USD");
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
    let (report, _) = b.d.apply_prices(demo::today(), &offline, "USD");
    assert!(!report.snapshot && b.d == before, "nothing changed");
    assert_eq!(report.sole_failure(), Some(&QuoteError::Offline));
    // Some priced, one unknown, one refused: the priced ones are saved and the rest named.
    let partial = vec![(ticker("VTI"), quote(300.0, "USD")), (ticker("BND"), Err(QuoteError::Unknown)), (ticker("VOD.L"), Err(QuoteError::RateLimited))];
    let (report, _) = b.d.apply_prices(demo::today(), &partial, "USD");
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
    let (_, undo) = b.d.apply_prices(today, &[(ticker("VTI"), quote(300.0, "USD"))], "USD");
    assert!(b.d != before);
    b.d.undo_prices(undo);
    assert_eq!(b.d.snapshots, before.snapshots);
    assert_eq!(b.d.holdings, before.holdings);
    // With a snapshot already on the day: back to exactly that one.
    b.d.upsert_snapshot(today, "typed", vec![Balance { account: b.checking, amount: usd(260_000), by: By::Typed }]);
    let typed = b.d.snapshot_on(today).cloned();
    let (_, undo) = b.d.apply_prices(today, &[(ticker("VTI"), quote(300.0, "USD"))], "USD");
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
    assert!(json.contains(r#""currency_code":"USD""#) && !json.contains("price_consent"));
    // A file that names no currency has none: nothing is guessed from its symbol.
    let old: Data = serde_json::from_str(r#"{"version":1,"settings":{"currency_symbol":"€"}}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((old.currency_code().as_str(), old.has_currency_code()), ("", false));
    assert!(!serde_json::to_string(&old).unwrap_or_default().contains("currency_code"));
}

#[test]
fn undo_is_only_for_what_the_refresh_left() {
    let today = demo::today();
    let answers = [(ticker("VTI"), quote(300.0, "USD"))];
    // A holding added after the refresh: undoing would wipe it, so it isn't done.
    let mut b = book();
    let (_, undo) = b.d.apply_prices(today, &answers, "USD");
    assert!(b.d.can_undo_prices(&undo));
    let added = HoldingInput { name: String::new(), ticker: "AAPL".into(), quantity: Quantity::parse("3").unwrap_or_default(), value: usd(75_000), ..Default::default() };
    b.d.add_holding(b.brokerage, added);
    assert!(!b.d.can_undo_prices(&undo));
    let edited = b.d.clone();
    b.d.undo_prices(undo);
    assert!(b.d == edited, "nothing was touched");
    assert_eq!(b.d.holdings.len(), 4);
    // Balances updated that day after the refresh: the same.
    let mut b = book();
    let (_, undo) = b.d.apply_prices(today, &answers, "USD");
    b.d.record_balance(today, b.checking, usd(123_400));
    assert!(!b.d.can_undo_prices(&undo));
    b.d.undo_prices(undo);
    assert_eq!(b.d.snapshot_on(today).and_then(|s| s.balance(b.checking)), Some(usd(123_400)), "the balance typed since is still there");
}

#[test]
fn pence_are_never_read_as_pounds() {
    let mut b = book();
    if let Some(pounds) = crate::model::currency::Currency::by_code("GBP") {
        b.d.set_currency(pounds);
    }
    assert_eq!((b.d.currency_code().as_str(), b.d.symbol()), ("GBP", "£"));
    // Yahoo quotes London shares in GBp (pence): 100 VOD.L at 72.1p is £72.10, not £7,210.
    let (report, _) = b.d.apply_prices(demo::today(), &[(ticker("VOD.L"), quote(72.1, "GBp")), (ticker("VTI"), quote(300.0, "USD"))], "GBP");
    let vod = b.d.holdings_of(b.ira).next().cloned().unwrap_or_else(|| panic!("the IRA's holding"));
    assert_eq!(vod.value, usd(80_000), "left as typed");
    assert_eq!(report.other_currency.iter().map(|(_, c)| c.as_str()).collect::<Vec<_>>(), ["USD", "GBp"]);
    assert!(report.priced.is_empty() && !report.snapshot);
    // A price that really is in pounds is used.
    let (report, _) = b.d.apply_prices(demo::today(), &[(ticker("VOD.L"), quote(0.75, "GBP"))], "GBP");
    assert_eq!(report.priced, [(vod.id, usd(7_500), usd(80_000))]);
}

#[test]
fn the_prices_switch_is_one_agreement_to_every_service() {
    let mut b = book();
    assert_eq!(b.d.price_services(), [Service::Yahoo]);
    assert!(!b.d.prices_on(), "off until the owner turns it on");
    b.d.set_prices_on(true);
    assert!(b.d.prices_on());
    // It is saved in the fields books have always had, every service by name; a name this
    // version doesn't know doesn't spoil the file.
    let json = serde_json::to_string(&b.d.settings).unwrap_or_default();
    assert!(json.contains(r#""price_consent":true"#) && json.contains(r#""price_services":["yahoo","coingecko"]"#), "{json}");
    let later: crate::model::Settings = serde_json::from_str(r#"{"price_consent":true,"price_services":["yahoo","another","coingecko"]}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(later.price_services, ["yahoo", "another", "coingecko"]);
    // A coin added later needs no second question: the switch already said both.
    b.d.add_holding(b.brokerage, HoldingInput { coin: "bitcoin".into(), quantity: Quantity::parse("0.1").unwrap_or_default(), value: usd(500_000), ..Default::default() });
    assert_eq!(b.d.price_services(), [Service::Yahoo, Service::CoinGecko]);
    assert!(b.d.prices_on());
    // Off leaves nothing in the file; turning it on twice names each service once.
    b.d.withdraw_price_consent();
    assert!(!b.d.prices_on() && !b.d.settings.price_consent && b.d.settings.price_services.is_empty());
    b.d.set_prices_on(true);
    b.d.set_prices_on(true);
    assert_eq!(b.d.settings.price_services, ["yahoo", "coingecko"]);
    b.d.set_prices_on(false);
    // A file from before the switch: on only if it had agreed to every service. One service
    // of the two, or the older bare flag (which named none), reads as off.
    let mut old = book();
    old.d.settings.price_consent = true;
    assert!(!old.d.prices_on(), "the bare flag");
    old.d.settings.price_services = vec!["yahoo".into()];
    assert!(!old.d.prices_on(), "Yahoo alone");
    old.d.settings.price_services = vec!["coingecko".into(), "yahoo".into()];
    assert!(old.d.prices_on(), "both, in any order");
    old.d.settings.price_consent = false;
    assert!(!old.d.prices_on(), "the list without the flag");
    assert!(!serde_json::to_string(&Data::new_file()).unwrap_or_default().contains("price_services"));
}

#[test]
fn a_balance_recorded_by_hand_over_a_priced_one_stands() {
    let mut b = book();
    let today = demo::today();
    b.d.apply_prices(today, &[(ticker("VTI"), quote(300.0, "USD"))], "USD");
    assert_eq!(b.d.snapshot_on(today).and_then(|s| s.by(b.brokerage)), Some(By::Priced));
    // The owner records the account's balance by hand that day (its page's one-button fix,
    // "record this balance"): typed now, whatever it was before.
    b.d.record_balance(today, b.brokerage, usd(1_234_500));
    assert_eq!(b.d.snapshot_on(today).and_then(|s| s.by(b.brokerage)), Some(By::Typed));
    let (report, _) = b.d.apply_prices(today, &[(ticker("VTI"), quote(310.0, "USD"))], "USD");
    assert_eq!(b.d.snapshot_on(today).and_then(|s| s.balance(b.brokerage)), Some(usd(1_234_500)), "a later refresh leaves it");
    assert_eq!(report.stood, [b.brokerage]);
}

#[test]
fn archived_accounts_arent_repriced_and_no_empty_snapshot_is_made() {
    // An archived account holding the same ticker as an active one: asked for once, for the
    // active one; the archived account's holding keeps its value and has no quote.
    let mut b = book();
    let old = b.d.add_account("Old brokerage", C::Investment);
    let h = b.d.add_holding(old, HoldingInput { name: String::new(), ticker: "VTI".into(), quantity: Quantity::parse("4").unwrap_or_default(), value: usd(100_000), ..Default::default() });
    b.d.set_archived(old, true);
    let (report, _) = b.d.apply_prices(demo::today(), &[(ticker("VTI"), quote(300.0, "USD"))], "USD");
    let held = b.d.holdings.iter().find(|x| x.id == h).cloned().unwrap_or_else(|| panic!("the archived account's holding"));
    assert_eq!((held.value, held.quote), (usd(100_000), None));
    assert_eq!(report.priced.len(), 1);
    // Only an account that has never had a balance is priced: its holding is repriced, and
    // no snapshot is recorded (it would have no balances in it).
    let mut d = Data::new_file();
    let a = d.add_account("New brokerage", C::Investment);
    d.add_holding(a, HoldingInput { name: String::new(), ticker: "VTI".into(), quantity: Quantity::parse("10").unwrap_or_default(), value: usd(290_000), ..Default::default() });
    let (report, undo) = d.apply_prices(demo::today(), &[(ticker("VTI"), quote(300.0, "USD"))], "USD");
    assert!(d.snapshots.is_empty() && !report.snapshot);
    assert_eq!(d.holdings_of(a).map(|h| h.value).collect::<Vec<_>>(), [usd(300_000)]);
    assert_eq!(d.latest_balance(a), None, "it stays without a balance");
    assert!(undo.snapshot.is_none());
}

#[test]
fn a_refresh_that_moves_no_recorded_balance_makes_no_snapshot_but_can_be_undone() {
    // The other accounts have balances; the only priced holding is in a new account that
    // has none. Nothing recorded moved, so nothing is recorded: a snapshot of balances all
    // carried forward would become "the latest" and read as no change since last month.
    let mut b = book();
    let today = demo::today();
    let new = b.d.add_account("New brokerage", C::Investment);
    let h = b.d.add_holding(new, HoldingInput { name: String::new(), ticker: "MSFT".into(), quantity: Quantity::parse("2").unwrap_or_default(), value: usd(80_000), ..Default::default() });
    let before = b.d.clone();
    let (report, undo) = b.d.apply_prices(today, &[(ticker("MSFT"), quote(450.0, "USD"))], "USD");
    assert_eq!(report.priced, [(h, usd(90_000), usd(80_000))]);
    assert!(!report.snapshot && report.moved.is_empty());
    assert_eq!(b.d.snapshot_on(today), None, "no snapshot of carried-forward balances");
    assert_eq!(b.d.snapshots, before.snapshots);
    assert_eq!(b.d.latest_balance(new), None);
    // What was repriced can still be put back.
    assert!(b.d.can_undo_prices(&undo));
    b.d.undo_prices(undo);
    assert!(b.d == before);
    // With a snapshot already on the day it is kept up, as before.
    b.d.record_balance(today, b.checking, usd(260_000));
    let (report, _) = b.d.apply_prices(today, &[(ticker("MSFT"), quote(450.0, "USD"))], "USD");
    assert!(report.snapshot);
}

#[test]
fn holdings_of_a_debt_arent_asked_for_or_repriced() {
    // The brokerage account is changed into a loan (Edit account): its holdings are hidden
    // from its page but still in the book. They must not be sent, or move what is owed.
    let mut b = book();
    b.d.update_account(b.brokerage, "Margin loan", C::Loan);
    assert_eq!(b.d.price_asks(), [ticker("VOD.L")], "only the IRA's");
    let before = b.d.clone();
    let (report, _) = b.d.apply_prices(demo::today(), &[(ticker("VTI"), quote(300.0, "USD")), (ticker("BND"), quote(72.5, "USD"))], "USD");
    assert!(report.priced.is_empty() && !report.snapshot);
    assert!(b.d == before, "what is owed doesn't move with a share price");
}

#[test]
fn prices_are_applied_in_the_currency_given_and_never_without_one() {
    // The book's symbol is "$" (a guess would say USD), but the refresh was started for CAD.
    let mut b = book();
    let before = b.d.clone();
    let (report, _) = b.d.apply_prices(demo::today(), &[(ticker("VTI"), quote(300.0, "USD"))], "CAD");
    assert!(report.priced.is_empty() && !report.snapshot);
    assert_eq!(report.other_currency.iter().map(|(_, c)| c.as_str()).collect::<Vec<_>>(), ["USD"]);
    assert_eq!((b.d.snapshots.clone(), b.d.holdings.iter().map(|h| h.value).collect::<Vec<_>>()), (before.snapshots.clone(), before.holdings.iter().map(|h| h.value).collect::<Vec<_>>()));
    // With no currency at all nothing is applied, guessable symbol or not.
    let mut b = book();
    let (report, _) = b.d.apply_prices(demo::today(), &[(ticker("VTI"), quote(300.0, "USD"))], " ");
    assert!(report.priced.is_empty() && report.other_currency.is_empty() && !report.snapshot);
    assert!(b.d == before);
}

#[test]
fn undo_goes_once_a_later_day_has_been_recorded() {
    // Refreshed on Friday, the banner left up overnight; on Saturday balances are updated
    // (the brokerage left at its refreshed figure). Undoing Friday's refresh now would put
    // the holdings back under Saturday's balance, and the next refresh would add the same
    // gain again.
    let friday = demo::today();
    let answers = [(ticker("VTI"), quote(300.0, "USD"))];
    let mut b = book();
    let (_, undo) = b.d.apply_prices(friday, &answers, "USD");
    assert!(b.d.can_undo_prices(&undo));
    let refreshed = b.d.snapshot_on(friday).and_then(|s| s.balance(b.brokerage)).unwrap_or_default();
    b.d.record_balance(friday.add_days(1), b.checking, usd(123_400));
    assert!(!b.d.can_undo_prices(&undo), "a later day starts from the refreshed figures");
    let kept = b.d.clone();
    b.d.undo_prices(undo);
    assert!(b.d == kept, "nothing was touched");
    // So a refresh at the same prices changes nothing: the gain is counted once.
    b.d.apply_prices(friday.add_days(1), &answers, "USD");
    assert_eq!(b.d.snapshot_on(friday.add_days(1)).and_then(|s| s.balance(b.brokerage)), Some(refreshed));
}

/// Astra round 2, blocker 3: an amount entered in Saved vs grew on the pair a refresh's
/// snapshot closes withdraws Undo (undoing would remove the snapshot it hangs on); one on
/// another pair doesn't.
#[test]
fn undo_goes_once_an_entered_amount_hangs_on_the_refreshed_snapshot() {
    let today = demo::today();
    let answers = [(ticker("VTI"), quote(300.0, "USD"))];
    let mut b = book();
    let (_, undo) = b.d.apply_prices(today, &answers, "USD");
    let ids: Vec<SnapshotId> = b.d.snapshots.iter().map(|s| s.id).collect();
    let [last, day] = ids[..] else { panic!("two snapshots: {ids:?}") };
    assert!(b.d.can_undo_prices(&undo));
    b.d.set_paid_in(b.checking, last, day, Some(usd(55_500)), None);
    assert!(!b.d.can_undo_prices(&undo));
    let edited = b.d.clone();
    b.d.undo_prices(undo.clone());
    assert!(b.d == edited, "nothing was touched");
    assert_eq!(b.d.broken_paid_in(), 0);
    // Taken away again, Undo is back.
    b.d.set_paid_in(b.checking, last, day, None, None);
    assert!(b.d.can_undo_prices(&undo));
    // On a day that already had a snapshot, an amount on an account the day recorded before
    // the refresh doesn't hang on it; one on a balance only the refresh carried in does.
    let mut b = book();
    b.d.upsert_snapshot(today, "", vec![Balance { account: b.checking, amount: usd(260_000), by: By::Typed }]);
    let (_, undo) = b.d.apply_prices(today, &answers, "USD");
    let ids: Vec<SnapshotId> = b.d.snapshots.iter().map(|s| s.id).collect();
    let [last, day] = ids[..] else { panic!("two snapshots: {ids:?}") };
    b.d.set_paid_in(b.checking, last, day, Some(usd(10_000)), None);
    assert!(b.d.can_undo_prices(&undo));
    b.d.set_paid_in(b.brokerage, last, day, Some(usd(10_000)), None);
    assert!(!b.d.can_undo_prices(&undo));
}

#[test]
fn decimal_valuation_handles_exponents_tiny_units_grams_and_the_money_limit() {
    let price = |raw: &str| serde_json::from_str::<Price>(raw).unwrap();
    for (raw, units, grams, expected) in [
        ("5e5", 1, false, 1), // one satoshi, exactly half a cent
        ("4.99999999999999999999999999999999999999999999e5", 1, false, 0),
        ("0.005E+2", 100_000_000, false, 50),
        ("2.01", 1_555_173_840, true, 101), // half a troy ounce by weight in grams
        ("1e-11", 1_000_000_000_000_000_000, false, 10),
        ("1e-999", 1_000_000_000_000_000_000, false, 0),
        ("1e300", 1, false, crate::model::MAX_CENTS),
        ("0e200", 1, false, 0),
        ("-0.0", 1, false, 0),
        ("1e300", 0, false, 0),
    ] {
        assert_eq!(price(raw).value(units, grams).cents(), expected, "{raw}");
    }
}
