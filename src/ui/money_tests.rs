use super::*;

#[test]
fn a_headline_fits_without_losing_its_sign_or_credit_label() {
    let ten_billion = Money::from_cents(1_000_000_000_000);
    for amount in [ten_billion, Money::ZERO - ten_billion] {
        let words = amount.format_whole(crate::model::MoneyFmt::visible("$"));
        let short = amount.format_compact(crate::model::MoneyFmt::visible("$"));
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
    let t = MoneyText::new(cents(-25), crate::model::MoneyFmt::visible("$")).compact();
    assert_eq!(t.words(true), "$0");
    assert_eq!(t.ink(&k), k.c.text_base);
    assert_eq!(MoneyText::new(cents(-25), crate::model::MoneyFmt::visible("$")).whole().ink(&k), k.c.text_base);
    for change in [MoneyText::new(cents(-25), crate::model::MoneyFmt::visible("$")).change().compact(), MoneyText::new(cents(25), crate::model::MoneyFmt::visible("$")).change().compact(), MoneyText::new(cents(-49), crate::model::MoneyFmt::visible("$")).muted().compact()] {
        assert_eq!(change.ink(&k), k.c.text_muted);
    }
    // Half a unit and more is shown, and coloured.
    assert_eq!(MoneyText::new(cents(-50), crate::model::MoneyFmt::visible("$")).compact().ink(&k), crate::ui::loss(&k));
    assert_eq!(MoneyText::new(cents(-50), crate::model::MoneyFmt::visible("$")).change().compact().ink(&k), crate::ui::loss(&k));
    assert_eq!(MoneyText::new(cents(-25), crate::model::MoneyFmt::visible("$")).ink(&k), crate::ui::loss(&k), "with cents it reads −$0.25");
}

#[test]
fn a_headline_that_reads_zero_takes_the_ordinary_ink_in_both_themes() {
    // Net worth −$0.25 and household take-home −$0.24 read "$0" in the loss colour; a net
    // refund of $0.25 read "$0" under Spent in the gain colour.
    for (scene, key) in [("networth-headline-zero", "networth/headline"), ("pay-household-zero", "pay/household-take-home"), ("cashflow-refund-zero", "cashflow/figures")] {
        let setup = crate::scenes().into_iter().find(|(n, _)| *n == scene).map(|(_, f)| f).unwrap_or_else(|| panic!("{scene}"));
        for dark in [false, true] {
            let mut app = crate::app::App::scene(crate::model::Data::new_file(), crate::app::Route::Overview);
            setup(&mut app);
            let mut rt = crate::testutil::runtime_with(app, dark);
            rt.frame(0.0);
            crate::testutil::frames(&mut rt, 2);
            // The element keyed so, or the figure reading "$0" inside it (Cash flow's Spent:
            // Income and Kept read $100).
            let e = rt.elements().into_iter()
                .find(|e| e.text.as_deref() == Some("$0") && (e.key.as_deref() == Some(key) || e.path.contains(&format!("#!{}", key.replace('/', "%2F")))))
                .unwrap_or_else(|| panic!("{scene}: {key}"));
            assert_eq!(e.text.as_deref(), Some("$0"), "{scene}");
            assert_eq!(e.text_color, Some(crate::ui::theme::kit(dark).c.text_base), "{scene}, dark {dark}");
        }
    }
}
