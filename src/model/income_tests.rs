use super::*;

#[test]
fn the_rate_rounds_once_to_a_tenth_ties_to_even() {
    assert_eq!(rate_tenths(Money::from_cents(5_252_761), Money::from_cents(11_213_098)), 468);
    assert_eq!(rate_tenths(Money::from_cents(-189_039), Money::from_cents(284_281)), -665);
    // 1/8 = 12.5% exactly: 125 tenths; 1/16 = 6.25%: ties to even, 62.
    assert_eq!(rate_tenths(Money::from_cents(100), Money::from_cents(800)), 125);
    assert_eq!(rate_tenths(Money::from_cents(100), Money::from_cents(1_600)), 62);
    assert_eq!(rate_tenths(Money::from_cents(300), Money::from_cents(1_600)), 188);
    assert_eq!(rate_words(0), "0.0%");
    assert_eq!(rate_words(1200), "120.0%");
}

#[test]
fn a_refund_counts_and_nothing_else_is_income() {
    let mut d = Data::new_file();
    let today = crate::model::demo::today();
    let other = d.categories.iter().find(|c| c.name == "Other").map(|c| c.id).unwrap_or_default();
    d.add_receipt(ReceiptInput { date: today, amount: Money::from_cents(10_000), source: "Alex".into(), note: String::new() });
    d.add_bill(crate::model::expenses::BillInput { date: today, category: other, amount: Money::from_cents(-2_000), payee: "Shop".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    let f = d.flow(Period { from: today.first_of_month(), to: today });
    assert_eq!(f.kept(), Some(Money::from_cents(12_000)));
    assert_eq!(f.rate_tenths(), Some(1_200));
}

#[test]
fn recent_entries_and_duplicates() {
    let d = crate::model::household::household();
    let recent: Vec<(String, Money)> = d.recent_receipts().iter().map(|r| (r.source.clone(), r.amount)).collect();
    assert_eq!(recent, vec![("Alex".into(), Money::from_cents(284_281)), ("Sam".into(), Money::from_cents(436_583))]);
    let dup = ReceiptInput { date: Date::new(2026, 11, 6).unwrap_or_else(Date::today), amount: Money::from_cents(284_281), source: " alex ".into(), note: String::new() };
    assert!(d.duplicate_receipt(&dup, None).is_some());
}

#[test]
fn sources_keep_the_latest_spelling_in_receipt_order() {
    let mut d = Data::new_file();
    let today = crate::model::demo::today();
    for (date, source) in [(today, "STRASSE  Markt"), (today, "Studio"), (today, "Straße Markt"), (today, " "), (today.add_days(-1), "STUDIO")] {
        d.add_receipt(ReceiptInput { date, source: source.into(), amount: Money::from_units(1), note: String::new() });
    }
    assert_eq!(d.receipt_sources(), ["Straße Markt", "Studio"]);
    assert_eq!(d.source_suggestions("st"), ["Straße Markt", "Studio"]);
    assert!(d.source_suggestions(" strasse   markt ").is_empty());
}

#[test]
fn a_month_with_neither_receipt_nor_bill_shows_no_spent_figure() {
    let none = Flow::default();
    assert_eq!(none.spent_shown(), None);
    let income_only = Flow { income: Money::from_units(100), receipts: 1, ..Flow::default() };
    assert_eq!(income_only.spent_shown(), Some(Money::ZERO), "income and no bills: a recorded zero");
    let refunded = Flow { spent: Money::ZERO, bills: 2, ..Flow::default() };
    assert_eq!(refunded.spent_shown(), Some(Money::ZERO), "bills that net to zero are $0.00");
}

#[test]
fn monthly_flows_matches_per_bucket_and_total_flow() {
    let d = crate::model::household::household();
    let span = Period {
        from: Date::new(2025, 11, 15).unwrap(),
        to: Date::new(2026, 11, 20).unwrap(),
    };
    let (monthly, total) = d.monthly_flows(span);
    assert_eq!(total, d.flow(span));
    let expected: Vec<(Period, Flow)> = crate::model::periods::buckets(span)
        .into_iter()
        .map(|b| {
            let p = b.period();
            (p, d.flow(p))
        })
        .collect();
    assert_eq!(monthly, expected);
}
