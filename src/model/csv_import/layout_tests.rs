use super::{
    AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder, DateOrderSuggestion,
    DetectedLayout, FileNameHints, LayoutSignature, MIN_TRANSACTION_YEAR, MappingError,
    SourceKind, SuggestedMapping, detect_layout, hints_from_filename, infer_date_order,
    layout_signature, read_csv, suggest_mapping,
};

fn to_mapping(s: &SuggestedMapping) -> Option<ColumnMapping> {
    Some(ColumnMapping {
        date: s.date?,
        description: s.description?,
        amount: s.amount.clone()?,
        date_order: s.date_order.suggested,
        category: s.category,
    })
}

#[test]
fn recognises_the_three_builtin_layouts_and_treats_others_as_unfamiliar() {
    let chase_cc = read_csv(include_bytes!("fixtures/chase_credit.csv")).unwrap();
    assert_eq!(detect_layout(&chase_cc), DetectedLayout::Builtin(BuiltinLayout::ChaseCredit));
    assert_eq!(BuiltinLayout::ChaseCredit.name(), "Chase credit card");
    assert_eq!(BuiltinLayout::ChaseCredit.source_kind(), SourceKind::CreditCard);

    let chase_chk = read_csv(include_bytes!("fixtures/chase_checking.csv")).unwrap();
    assert_eq!(detect_layout(&chase_chk), DetectedLayout::Builtin(BuiltinLayout::ChaseChecking));
    assert_eq!(BuiltinLayout::ChaseChecking.name(), "Chase checking");
    assert_eq!(BuiltinLayout::ChaseChecking.source_kind(), SourceKind::Checking);

    let amex = read_csv(include_bytes!("fixtures/amex_credit.csv")).unwrap();
    assert_eq!(detect_layout(&amex), DetectedLayout::Builtin(BuiltinLayout::AmexCredit));
    assert_eq!(BuiltinLayout::AmexCredit.name(), "American Express");
    assert_eq!(BuiltinLayout::AmexCredit.source_kind(), SourceKind::CreditCard);

    // Case and extra whitespace in headings still match when Amex row evidence is present.
    let messy = read_csv(b"  DATE ,description, Amount\t\n04/11/2026,MOBILE PAYMENT - THANK YOU,-120.00\n").unwrap();
    assert_eq!(detect_layout(&messy), DetectedLayout::Builtin(BuiltinLayout::AmexCredit));

    // A single fixed-width 20/20/2 US-state row is also enough Amex evidence.
    let fixed_only = read_csv(b"Date,Description,Amount\n04/11/2026,PINE & ROW          EAST FENWICK        NY,42.15\n").unwrap();
    assert_eq!(detect_layout(&fixed_only), DetectedLayout::Builtin(BuiltinLayout::AmexCredit));

    // Another bank using Date,Description,Amount (with money out negative) must NOT be misread as Amex.
    let other_bank = read_csv(
        b"Date,Description,Amount\n04/11/2026,CORNER COFFEE,-5.50\n04/12/2026,ONLINE PAYMENT 5512 TO GLASSWATER UTIL,-41.08\n",
    )
    .unwrap();
    assert_eq!(
        detect_layout(&other_bank),
        DetectedLayout::Unfamiliar { signature: layout_signature(&other_bank.headers) }
    );
    let suggested = to_mapping(&suggest_mapping(&other_bank, "$", None)).unwrap();
    assert_eq!(suggested.amount, AmountColumns::Signed { column: 2, sign: AmountSign::NegativeIsOut });

    // A positive Amex-like payment or a header-only Date,Description,Amount file is not Amex either.
    let wrong_sign = read_csv(b"Date,Description,Amount\n04/11/2026,MOBILE PAYMENT - THANK YOU,120.00\n").unwrap();
    assert!(matches!(detect_layout(&wrong_sign), DetectedLayout::Unfamiliar { .. }));
    let header_only = read_csv(b"Date,Description,Amount\n").unwrap();
    assert!(matches!(detect_layout(&header_only), DetectedLayout::Unfamiliar { .. }));

    // Capital One is unfamiliar (needs Match columns).
    let cap_one = read_csv(b"Transaction Date,Posted Date,Card No.,Description,Category,Debit,Credit\n").unwrap();
    assert!(matches!(detect_layout(&cap_one), DetectedLayout::Unfamiliar { .. }));
}

#[test]
fn layout_signatures_are_stable_normalized_and_collision_free() {
    let a: Vec<String> = ["Posted", "Purchased", "Narrative", "Merchant", "Change"].into_iter().map(str::to_owned).collect();
    let b: Vec<String> = ["  posted ", "PURCHASED", "Narrative", "Merchant", "change"].into_iter().map(str::to_owned).collect();
    assert_eq!(layout_signature(&a), layout_signature(&b));
    assert_eq!(layout_signature(&a).as_str(), "5:posted|purchased|narrative|merchant|change");

    // A pipe inside a heading never collides with two separate headings.
    let piped: Vec<String> = ["a|b", "c"].into_iter().map(str::to_owned).collect();
    let split: Vec<String> = ["a", "b|c"].into_iter().map(str::to_owned).collect();
    let three: Vec<String> = ["a", "b", "c"].into_iter().map(str::to_owned).collect();
    assert_ne!(layout_signature(&piped), layout_signature(&split));
    assert_ne!(layout_signature(&piped), layout_signature(&three));

    // Signatures and mappings serialize cleanly as plain values for PR 3.
    let sig: LayoutSignature = layout_signature(&a);
    let mapping = ColumnMapping {
        date: 1,
        description: 3,
        amount: AmountColumns::Signed { column: 4, sign: AmountSign::NegativeIsOut },
        date_order: DateOrder::MonthDayYear,
        category: None,
    };
    let sig_json = serde_json::to_string(&sig).unwrap();
    assert_eq!(serde_json::from_str::<LayoutSignature>(&sig_json).unwrap(), sig);
    let map_json = serde_json::to_string(&mapping).unwrap();
    assert_eq!(serde_json::from_str::<ColumnMapping>(&map_json).unwrap(), mapping);
}

#[test]
fn validates_column_mappings_against_column_count() {
    let valid = ColumnMapping {
        date: 0,
        description: 1,
        amount: AmountColumns::Separate { out_column: 2, in_column: 3 },
        date_order: DateOrder::YearMonthDay,
        category: Some(4),
    };
    assert_eq!(valid.validate(5), Ok(()));
    assert_eq!(valid.validate(4), Err(MappingError::ColumnOutOfRange { column: 4, column_count: 4 }));

    let dup = ColumnMapping {
        date: 0,
        description: 1,
        amount: AmountColumns::Separate { out_column: 2, in_column: 2 },
        date_order: DateOrder::MonthDayYear,
        category: None,
    };
    assert_eq!(dup.validate(3), Err(MappingError::DuplicateColumn { column: 2 }));
    assert!(MappingError::DuplicateColumn { column: 2 }.to_string().contains("Column 3"));
    assert!(MappingError::ColumnOutOfRange { column: 4, column_count: 4 }.to_string().contains("Column 5"));
}

#[test]
fn infers_date_order_and_reports_ambiguity() {
    assert_eq!(MIN_TRANSACTION_YEAR, 1900);
    let ymd: DateOrderSuggestion = infer_date_order(["2026-07-25", "2026-07-04"]);
    assert_eq!(ymd.suggested, DateOrder::YearMonthDay);
    assert_eq!(ymd.possible, [DateOrder::YearMonthDay]);
    assert!(!ymd.is_ambiguous());

    let mdy = infer_date_order(["07/25/2026", "07/04/2026"]);
    assert_eq!(mdy.suggested, DateOrder::MonthDayYear);
    assert_eq!(mdy.possible, [DateOrder::MonthDayYear]);
    assert!(!mdy.is_ambiguous());

    let dmy = infer_date_order(["25/07/2026", "04/07/2026"]);
    assert_eq!(dmy.suggested, DateOrder::DayMonthYear);
    assert_eq!(dmy.possible, [DateOrder::DayMonthYear]);
    assert!(!dmy.is_ambiguous());

    // All day and month values <= 12: both MonthDayYear and DayMonthYear fit.
    let ambig = infer_date_order(["01/05/2026", "03/11/2026", "09/10/2026"]);
    assert_eq!(ambig.suggested, DateOrder::MonthDayYear);
    assert_eq!(ambig.possible, [DateOrder::MonthDayYear, DateOrder::DayMonthYear]);
    assert!(ambig.is_ambiguous());

    // Two-digit year does not falsely match YearMonthDay.
    let short_year = infer_date_order(["07/25/26", "07/04/26"]);
    assert_eq!(short_year.suggested, DateOrder::MonthDayYear);
    assert!(!short_year.is_ambiguous());

    // One malformed value does not prevent identifying the rest.
    let with_bad = infer_date_order(["25.07.2026", "not a date", "19.07.2026"]);
    assert_eq!(with_bad.suggested, DateOrder::DayMonthYear);
    assert!(!with_bad.is_ambiguous());

    // Empty or all-invalid input reports ambiguous with empty possible list.
    let empty = infer_date_order(["", "   "]);
    assert!(empty.is_ambiguous());
    assert!(empty.possible.is_empty());
    let garbage = infer_date_order(["hello", "world"]);
    assert!(garbage.is_ambiguous());
    assert!(garbage.possible.is_empty());
}

#[test]
fn suggests_mappings_for_common_bank_exports() {
    // Prototype Juniper layout with signed negative amounts.
    let juniper = read_csv(
        b"Posted,Purchased,Narrative,Merchant,Change\n11/20/2026,11/19/2026,PARKSIDE BOOKS #08,Parkside Books,-$24.50\n11/18/2026,11/17/2026,WEST END CAFE 002,West End Cafe,-$7.40\n",
    )
    .unwrap();
    let j: SuggestedMapping = suggest_mapping(&juniper, "$", None);
    assert_eq!(
        to_mapping(&j),
        Some(ColumnMapping {
            date: 1,
            description: 3,
            amount: AmountColumns::Signed { column: 4, sign: AmountSign::NegativeIsOut },
            date_order: DateOrder::MonthDayYear,
            category: None,
        })
    );
    assert!(!j.date_order.is_ambiguous());

    // Capital One style with separate Debit and Credit columns and a Category column.
    let cap_one = read_csv(
        b"Transaction Date,Posted Date,Card No.,Description,Category,Debit,Credit\n2026-08-20,2026-08-21,4821,LANTERN MARKET,Groceries,64.20,\n2026-08-18,2026-08-19,4821,LANTERN MARKET,Groceries,,9.20\n",
    )
    .unwrap();
    let c = suggest_mapping(&cap_one, "$", None);
    assert_eq!(
        to_mapping(&c),
        Some(ColumnMapping {
            date: 0,
            description: 3,
            amount: AmountColumns::Separate { out_column: 5, in_column: 6 },
            date_order: DateOrder::YearMonthDay,
            category: Some(4),
        })
    );
    assert!(!c.date_order.is_ambiguous());

    // Money's own CSV export: Amount (USD) with positive expenses.
    let exported = read_csv(
        b"Date,Payee,Category,Amount (USD)\n2026-11-16,Costco,Groceries,141.77\n2026-11-15,Cedar Fiber,Internet,55.00\n",
    )
    .unwrap();
    let e = suggest_mapping(&exported, "$", None);
    assert_eq!(
        to_mapping(&e),
        Some(ColumnMapping {
            date: 0,
            description: 1,
            amount: AmountColumns::Signed { column: 3, sign: AmountSign::PositiveIsOut },
            date_order: DateOrder::YearMonthDay,
            category: Some(2),
        })
    );
}

#[test]
fn extracts_last_four_and_kind_from_file_names() {
    assert_eq!(
        hints_from_filename("Chase4821_Activity20261229.CSV"),
        FileNameHints { last_four: Some("4821".into()), kind: None }
    );
    assert_eq!(
        hints_from_filename("Chase4821_Activity20260101_20261229_20261229.CSV"),
        FileNameHints { last_four: Some("4821".into()), kind: None }
    );
    assert_eq!(
        hints_from_filename("Amex3102_Activity.csv"),
        FileNameHints { last_four: Some("3102".into()), kind: None }
    );
    assert_eq!(
        hints_from_filename("360Checking0526.csv"),
        FileNameHints { last_four: Some("0526".into()), kind: Some(SourceKind::Checking) }
    );
    assert_eq!(
        hints_from_filename("360Savings0874.csv"),
        FileNameHints { last_four: Some("0874".into()), kind: Some(SourceKind::Savings) }
    );
    assert_eq!(
        hints_from_filename("Juniper3349.csv"),
        FileNameHints { last_four: Some("3349".into()), kind: None }
    );
    assert_eq!(
        hints_from_filename("MyVisaCard_4455.csv"),
        FileNameHints { last_four: Some("4455".into()), kind: Some(SourceKind::CreditCard) }
    );
    assert_eq!(
        hints_from_filename("CreditUnion_Checking_9911.csv"),
        FileNameHints { last_four: Some("9911".into()), kind: Some(SourceKind::Checking) }
    );
    assert_eq!(
        hints_from_filename("DebitCard_7788.csv"),
        FileNameHints { last_four: Some("7788".into()), kind: None }
    );
    assert_eq!(
        hints_from_filename("activity.csv"),
        FileNameHints { last_four: None, kind: None }
    );
    // Years and full dates are not mistaken for last four digits.
    assert_eq!(
        hints_from_filename("2026-12-29_transaction_download.csv"),
        FileNameHints { last_four: None, kind: None }
    );
    assert_eq!(
        hints_from_filename("statement_2026.csv"),
        FileNameHints { last_four: None, kind: None }
    );
    assert_eq!(
        hints_from_filename("Activity2026.csv"),
        FileNameHints { last_four: None, kind: None }
    );
    // A card whose last four digits happen to look like a year is kept when attached to a bank name.
    assert_eq!(
        hints_from_filename("Chase2026_Activity20261229.CSV"),
        FileNameHints { last_four: Some("2026".into()), kind: None }
    );
    // Ambiguous multiple 4-digit runs return None rather than guessing.
    assert_eq!(
        hints_from_filename("export_1234_5678.csv"),
        FileNameHints { last_four: None, kind: None }
    );
    // Full paths are stripped to the file name.
    assert_eq!(
        hints_from_filename("/tmp/downloads/Chase4821_Activity20261229.CSV"),
        FileNameHints { last_four: Some("4821".into()), kind: None }
    );
}
