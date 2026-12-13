use super::*;

#[test]
fn a_headline_fits_without_losing_its_sign_or_credit_label() {
    let ten_billion = Money::from_cents(1_000_000_000_000);
    for amount in [ten_billion, Money::ZERO - ten_billion] {
        let words = amount.format_whole("$");
        let short = amount.format_compact("$");
        assert_eq!(fitted(Some(amount), &words, &short, 700.0, 41.0).0, short);
    }
    let amount = Money::from_cents(123_456_789);
    let (shown, style) = fitted(Some(amount), "CHF1,234,567.89 credit", "CHF1.23M credit", 140.0, 41.0);
    assert_eq!(shown, "CHF1.23M credit");
    assert!(rune::text::measure(shown, &[], style, None).0 <= 140.0);
    assert_eq!(fitted(Some(amount), "$1,234,568", "$1.23M", 305.0, 41.0).0, "$1,234,568");
}
