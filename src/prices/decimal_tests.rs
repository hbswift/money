//! Decimal quote text, the canned refresh, the saved snapshot and the price on reopening.
use std::sync::Arc;

use super::source::{Canned, parse_coingecko, parse_yahoo};
use super::tests::finish;
use crate::app::{App, Route};
use crate::model::holdings::{HoldingInput, Quantity};
use crate::model::portfolio::{Prices, prices_of};
use crate::model::prices::{Ask, By, QuoteError};
use crate::model::{AccountCategory, Data, Money, demo};
use crate::testutil::{TempDir, frames, runtime, saved, shows_text, store};

#[test]
fn half_a_share_at_two_oh_one_rounds_once_and_still_shows_the_quote() {
    for (raw, cents) in [
        ("2.00999999999999999999", 100),
        ("2.01", 101),
        ("2.01000000000000000001", 101),
        ("201e-2", 101),
    ] {
        let dir = TempDir::new("decimal-price");
        let today = demo::today();
        let mut data = Data::new_file();
        data.allow_prices_in("USD");
        let account = data.add_account("Brokerage", AccountCategory::Investment);
        let ticker = "TEST";
        let id = data.add_holding(account, HoldingInput {
            ticker: ticker.into(),
            quantity: Quantity::parse("0.5").unwrap(),
            value: Money::from_units(1),
            ..Default::default()
        });
        data.record_balance(today.add_days(-1), account, Money::from_units(1));
        let mut app = App::new(data, Some(store(&dir.0)), today);
        app.route = Route::NetWorth;
        let yahoo = format!(r#"{{"chart":{{"result":[{{"meta":{{"regularMarketPrice":{raw},"currency":"USD"}}}}]}}}}"#);
        let quote = parse_yahoo(&yahoo).unwrap();
        let coin = format!(r#"{{"bitcoin":{{"usd":{raw}}}}}"#);
        assert_eq!(parse_coingecko(&coin, &["bitcoin".into()], "USD")[0].1, Ok(quote.clone()));
        app.price_source = Some(Arc::new(Canned(vec![(Ask::Ticker(ticker.into()), Ok(quote))])));
        let mut rt = runtime(app);
        rt.frame(0.0);
        rt.click("prices/refresh");
        finish(&mut rt);
        rt.state.flush();
        let data = saved(&dir.0, "Home");
        let snap = data.snapshot_on(today).unwrap();
        let h = data.holding(id).unwrap();
        assert_eq!(h.value, Money::from_cents(cents), "{raw}");
        assert_eq!(snap.balance(account), Some(h.value));
        assert_eq!(snap.by(account), Some(By::Priced));
        assert_eq!(snap.totals(&data.accounts).net_worth, h.value);
        assert_eq!(serde_json::to_string(&h.quote.as_ref().unwrap().price).unwrap(), raw);
        assert_eq!(h.price("USD").unwrap().words(crate::model::MoneyFmt::visible("$")), "$2.01");
        let mut reopened = runtime(App::scene(data, Route::NetWorth));
        reopened.frame(0.0);
        reopened.update(|s, tx| s.open_edit_holding(id, tx));
        frames(&mut reopened, 3);
        assert!(shows_text(&reopened.accessibility_json(), "$2.01 a share"));
    }
}

#[test]
fn the_reopened_quote_rounds_directly_at_the_display_precision() {
    for (raw, cents, expected) in [
        ("1.00499999999999999999", 100, "$1.00"),
        ("1.005", 101, "$1.01"),
        ("1005e-3", 101, "$1.01"),
        ("0.12344999999999999999", 12, "$0.1234"),
        ("0.12345", 12, "$0.1235"),
        ("1.2345e-5", 0, "$0.00001235"),
        ("0.00000000499999999999", 0, "under $0.00000001"),
        ("0.000000005", 0, "$0.00000001"),
    ] {
        let dir = TempDir::new("quote-display");
        let mut data = Data::new_file();
        data.allow_prices_in("USD");
        let today = demo::today();
        let account = data.add_account("Coins", AccountCategory::Crypto);
        let id = data.add_holding(account, HoldingInput {
            coin: "bitcoin".into(), quantity: Quantity::parse("1").unwrap(), ..Default::default()
        });
        data.record_balance(today.add_days(-1), account, Money::ZERO);
        let coin = format!(r#"{{"bitcoin":{{"usd":{raw}}}}}"#);
        let (key, answer) = parse_coingecko(&coin, &["bitcoin".into()], "USD").pop().unwrap();
        data.apply_prices(today, &[(Ask::Coin(key), answer)], "USD");
        crate::books::folder::create(&dir.0, "Home", &data).unwrap();
        let data = saved(&dir.0, "Home");
        let holding = data.holding(id).unwrap();
        assert_eq!(holding.value, Money::from_cents(cents), "{raw}");
        assert_eq!(holding.price("USD").unwrap().words(crate::model::MoneyFmt::visible("$")), expected, "{raw}");
        let Prices::Same(p) = prices_of([holding], "USD") else { panic!("missing price for {raw}") };
        assert_eq!(p.words(crate::model::MoneyFmt::visible("$")), expected, "{raw}");
        let mut rt = runtime(App::scene(data, Route::NetWorth));
        rt.frame(0.0);
        rt.update(|s, tx| s.open_edit_holding(id, tx));
        frames(&mut rt, 3);
        assert!(shows_text(&rt.accessibility_json(), &format!("{expected} a coin")), "{raw}");
    }
}

#[test]
fn reject_invalid_prices_individually_in_a_batch() {
    for bad in ["-1", "-1e-999", "null", "true", "[]", "{}", "\"2.01\"", "1e999"] {
        let body = format!(r#"{{"bitcoin":{{"usd":{bad}}},"ethereum":{{"usd":1}}}}"#);
        let quotes = parse_coingecko(&body, &["bitcoin".into(), "ethereum".into()], "USD");
        assert_eq!(quotes[0].1, Err(QuoteError::Unreadable), "{bad}");
        assert!(quotes[1].1.is_ok(), "{bad}");
    }
}
