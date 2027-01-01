use super::*;
use crate::model::Money;

/// The owner's list, as written in the brief: `CODE symbol`, by code.
const WANTED: &str = "AUD $, BRL R$, CAD $, CHF CHF, CLP $, CNY ¥, COP $, CZK Kč, DKK kr, EUR €, GBP £, HKD $, HUF Ft, IDR Rp, \
    ILS ₪, INR ₹, JPY ¥, KRW ₩, MXN $, NOK kr, NZD $, PHP ₱, PLN zł, SEK kr, SGD $, THB ฿, TRY ₺, TWD NT$, USD $, ZAR R";

/// What a currency symbol must keep to, so it is never confused with part of an amount: not
/// empty, at most four characters, no digits, signs, commas, periods or brackets. (The rules
/// the free-text symbol field enforced before the list replaced it.)
fn symbol_ok(symbol: &str) -> bool {
    let s = symbol.trim();
    !s.is_empty() && s == symbol && s.chars().count() <= 4 && !s.chars().any(|c| c.is_ascii_digit() || "+-−.,()".contains(c))
}

#[test]
fn the_list_is_the_thirty_agreed_sorted_by_code_with_no_code_twice() {
    assert_eq!(CURRENCIES.len(), 30);
    let labels: Vec<String> = CURRENCIES.iter().map(Currency::label).collect();
    assert_eq!(labels.join(", "), WANTED.split_whitespace().collect::<Vec<_>>().join(" "));
    for pair in CURRENCIES.windows(2) {
        assert!(pair[0].code < pair[1].code, "{} before {}", pair[0].code, pair[1].code);
    }
    for x in &CURRENCIES {
        assert!(x.code.len() == 3 && x.code.chars().all(|ch| ch.is_ascii_uppercase()), "{}", x.code);
        assert!(symbol_ok(x.symbol), "{} {:?}", x.code, x.symbol);
        assert_eq!(Currency::by_code(x.code), Some(x));
    }
    assert!(symbol_ok("€") && !symbol_ok("") && !symbol_ok("EURO$") && !symbol_ok("1") && !symbol_ok("$.") && !symbol_ok(" kr"));
}

#[test]
fn codes_are_found_leniently_and_symbols_only_when_they_settle_it() {
    assert_eq!(Currency::by_code(" eur ").map(|x| x.symbol), Some("€"));
    assert_eq!(Currency::by_code("XYZ"), None);
    assert_eq!(Currency::by_code(""), None);
    assert_eq!(Currency::for_symbol("€").map(|x| x.code), Some("EUR"));
    assert_eq!(Currency::for_symbol("£").map(|x| x.code), Some("GBP"));
    assert_eq!(Currency::for_symbol("$").map(|x| x.code), Some("USD"), "a bare $ starts on the US dollar");
    // Shared symbols settle nothing.
    assert_eq!(Currency::for_symbol("¥"), None);
    assert_eq!(Currency::for_symbol("kr"), None);
    assert_eq!(Currency::for_symbol("C$"), None);
    assert_eq!(Currency::by_code(DEFAULT.code), Some(&DEFAULT));
}

#[test]
fn a_new_book_is_us_dollars_and_a_file_without_a_code_still_loads() {
    let d = Data::new_file();
    assert_eq!((d.settings.currency_code.as_str(), d.symbol()), ("USD", "$"));
    assert_eq!(d.currency(), Some(&DEFAULT));
    let json = serde_json::to_string(&d).unwrap_or_else(|e| panic!("{e}"));
    assert!(json.contains(r#""currency_code":"USD""#), "the code is stored: {json}");
    // No code in the file: it loads, with its symbol, and says it has no currency.
    for text in [r#"{"version":1,"settings":{"currency_symbol":"kr"}}"#, r#"{"version":1,"settings":{}}"#, r#"{"version":1}"#] {
        let d: Data = serde_json::from_str(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!((d.settings.currency_code.as_str(), d.currency()), ("", None), "{text}");
        assert!(!d.has_currency_code());
    }
    // A code that isn't one of the thirty is not a currency the book can be in.
    let d: Data = serde_json::from_str(r#"{"version":1,"settings":{"currency_symbol":"₽","currency_code":"RUB"}}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((d.currency(), d.has_currency_code(), d.symbol()), (None, false, "₽"));
}

#[test]
fn choosing_a_currency_sets_code_and_symbol_together() {
    let mut d = Data::new_file();
    for x in &CURRENCIES {
        d.set_currency(x);
        assert_eq!((d.settings.currency_code.as_str(), d.symbol(), d.currency()), (x.code, x.symbol, Some(x)));
        assert_eq!(d.currency_code(), x.code);
    }
}

#[test]
fn amounts_round_trip_with_every_symbol() {
    let amounts = [0, 7, 100, 123_456, -123_456, 99_999_999_999, -5_000];
    for x in &CURRENCIES {
        for cents in amounts {
            let m = Money::from_cents(cents);
            for written in [m.format(crate::model::MoneyFmt::visible(x.symbol)), m.format_signed(crate::model::MoneyFmt::visible(x.symbol))] {
                assert_eq!(Money::parse(&written, x.symbol), Ok(m), "{} {written:?}", x.code);
            }
            // As people type it: the symbol after the number, or none.
            assert_eq!(Money::parse(&format!("{} {}", m.format_plain(), x.symbol), x.symbol), Ok(m), "{} after", x.code);
            assert_eq!(Money::parse(&m.format_plain(), x.symbol), Ok(m), "{} plain", x.code);
        }
        assert_eq!(Money::parse(&Money::from_cents(123_400).format_whole(crate::model::MoneyFmt::visible(x.symbol)), x.symbol), Ok(Money::from_cents(123_400)), "{} whole", x.code);
    }
}
