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

#[test]
fn an_amount_that_reads_zero_as_shown_has_no_gain_or_loss_colour() {
    let k = crate::ui::theme::kit(false);
    let cents = |c: i64| Money::from_cents(c);
    // −$0.25 compact reads "$0" (Projections' milestones): it was in the loss colour.
    let t = MoneyText::new(cents(-25), "$").compact();
    assert_eq!(t.words(true), "$0");
    assert_eq!(t.ink(&k), k.c.text_base);
    assert_eq!(MoneyText::new(cents(-25), "$").whole().ink(&k), k.c.text_base);
    for change in [MoneyText::new(cents(-25), "$").change().compact(), MoneyText::new(cents(25), "$").change().compact(), MoneyText::new(cents(-49), "$").muted().compact()] {
        assert_eq!(change.ink(&k), k.c.text_muted);
    }
    // Half a unit and more is shown, and coloured.
    assert_eq!(MoneyText::new(cents(-50), "$").compact().ink(&k), crate::ui::loss(&k));
    assert_eq!(MoneyText::new(cents(-50), "$").change().compact().ink(&k), crate::ui::loss(&k));
    assert_eq!(MoneyText::new(cents(-25), "$").ink(&k), crate::ui::loss(&k), "with cents it reads −$0.25");
}
