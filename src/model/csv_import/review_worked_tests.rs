//! Worked example from issue #3 / prototype (`sample` 13 rows + Capital One mapped files),
//! the three bank fixtures together, and source-account suggestion tests.

use super::{
    AccountLayout, AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder,
    DetectedLayout, FileInput, HandledOutcome, HandledRow, ImportReview, MerchantRule, ReadyKind,
    ReviewAction, ReviewContext, ReviewFilter, ReviewReason, RowBucket, RowIdentity, RowState,
    SkipReason, SourceAccount, SourceAccountId, SourceKind, SuggestionSource, detect_layout,
    parse_builtin, parse_mapped, read_csv,
};
use crate::model::BillId;
use crate::model::CategoryId;
use crate::model::Data;
use crate::model::Date;
use crate::model::Money;
use crate::model::expenses::BillInput;

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn cat_id(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

#[test]
fn issue_worked_example_matches_exact_counts_and_penny_totals() {
    let today = d(2026, 11, 20);
    let mut data = Data::new_file();
    let dining = data.add_category("Dining", false);
    let _ = dining;
    let groceries = cat_id(&data, "Groceries");
    let health = cat_id(&data, "Health");
    let internet = cat_id(&data, "Internet");
    let subscriptions = cat_id(&data, "Subscriptions");
    let transport = cat_id(&data, "Transport");

    // Existing Cedar Fiber bill in Home on Nov 15, 2026 ($55.00).
    let cedar_bill: BillId = data.add_bill(BillInput {
        date: d(2026, 11, 15),
        category: internet,
        amount: cents(5500),
        payee: "Cedar Fiber".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });

    let chase_acct = SourceAccountId(1);
    let amex_acct = SourceAccountId(2);
    let checking_acct = SourceAccountId(3);
    let savings_acct = SourceAccountId(4);
    let source_accounts = vec![
        SourceAccount {
            id: chase_acct,
            name: "Chase card".into(),
            kind: SourceKind::CreditCard,
            last_four: Some("4821".into()),
            layouts: vec![AccountLayout::Builtin(BuiltinLayout::ChaseCredit)],
        },
        SourceAccount {
            id: amex_acct,
            name: "Amex card".into(),
            kind: SourceKind::CreditCard,
            last_four: Some("3102".into()),
            layouts: vec![AccountLayout::Builtin(BuiltinLayout::AmexCredit)],
        },
        SourceAccount {
            id: checking_acct,
            name: "Checking".into(),
            kind: SourceKind::Checking,
            last_four: Some("0526".into()),
            layouts: Vec::new(),
        },
        SourceAccount {
            id: savings_acct,
            name: "Savings".into(),
            kind: SourceKind::Savings,
            last_four: Some("0874".into()),
            layouts: Vec::new(),
        },
    ];

    // Saved rules in Home: Lantern Mkt -> Groceries, Cloud Storage Monthly -> Subscriptions.
    let rules = vec![
        MerchantRule { key: "lantern mkt".into(), payee: "Lantern Mkt".into(), category: groceries },
        MerchantRule {
            key: "cloud storage monthly".into(),
            payee: "Cloud Storage Monthly".into(),
            category: subscriptions,
        },
    ];

    // Nov 8 Bay Line Fare ($18.00) was already imported on Nov 10.
    let handled = vec![HandledRow::new(
        RowIdentity {
            source_account: chase_acct,
            date: d(2026, 11, 8),
            amount: cents(1800),
            description: "BAY LINE FARE".into(),
        },
        HandledOutcome::Bill(BillId(999)),
        d(2026, 11, 10),
    )];

    // File 1: Chase credit card (built-in) — 6 rows.
    let chase_csv = concat!(
        "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n",
        "11/19/2026,11/20/2026,LANTERN MKT #032,Groceries,Sale,-64.20,\n",
        "11/17/2026,11/18/2026,LANTERN MKT #032 RETURN,Groceries,Return,9.20,\n",
        "11/15/2026,11/15/2026,PAYMENT THANK YOU,,Payment,840.00,\n",
        "11/14/2026,11/15/2026,BAY LINE FARE,Transit,Sale,-18.00,\n",
        "11/12/2026,11/13/2026,EAST PIER PHARM #031,Drugstores,Sale,-8.20,\n",
        "11/08/2026,11/09/2026,BAY LINE FARE,Transit,Sale,-18.00,\n",
    );
    let chase_table = read_csv(chase_csv.as_bytes()).unwrap();
    assert_eq!(detect_layout(&chase_table), DetectedLayout::Builtin(BuiltinLayout::ChaseCredit));
    let chase_parsed =
        parse_builtin("Chase4821_Activity.csv", &chase_table, BuiltinLayout::ChaseCredit, "$", today);
    assert!(chase_parsed.errors.is_empty());

    // File 2: American Express (built-in, fixed-width 20/20/2 + free-text state suffix) — 2 rows.
    let amex_csv = concat!(
        "Date,Description,Amount\n",
        "11/18/2026,EAST PIER PHARM #014MILLBROOK           OH,16.80\n",
        "11/09/2026,CLOUD STORAGE MONTHLY  WA,2.99\n",
    );
    let amex_table = read_csv(amex_csv.as_bytes()).unwrap();
    assert_eq!(detect_layout(&amex_table), DetectedLayout::Builtin(BuiltinLayout::AmexCredit));
    let amex_parsed =
        parse_builtin("Amex3102_Activity.csv", &amex_table, BuiltinLayout::AmexCredit, "$", today);
    assert!(amex_parsed.errors.is_empty());

    // Files 3 & 4: Capital One Checking & Savings through a saved ColumnMapping — 4 + 1 rows.
    let cap_one_map = ColumnMapping {
        date: 0,
        description: 1,
        amount: AmountColumns::Signed { column: 3, sign: AmountSign::NegativeIsOut },
        date_order: DateOrder::MonthDayYear,
        category: None,
    };
    let checking_csv = concat!(
        "Transaction Date,Description,Type,Amount\n",
        "11/16/2026,CEDAR FIBER WEB PAY,Debit,-55.00\n",
        "11/15/2026,CHASE CARD AUTOPAY,Debit,-840.00\n",
        "11/15/2026,NORTHSTAR STUDIO PAYROLL,Credit,2842.81\n",
        "11/11/2026,TRANSFER TO SAVINGS,Debit,-300.00\n",
    );
    let checking_table = read_csv(checking_csv.as_bytes()).unwrap();
    assert!(matches!(detect_layout(&checking_table), DetectedLayout::Unfamiliar { .. }));
    let checking_parsed =
        parse_mapped("360Checking0526.csv", &checking_table, &cap_one_map, "$", today).unwrap();
    assert!(checking_parsed.errors.is_empty());

    let savings_csv = concat!(
        "Transaction Date,Description,Type,Amount\n",
        "11/11/2026,TRANSFER FROM CHECKING,Credit,300.00\n",
    );
    let savings_table = read_csv(savings_csv.as_bytes()).unwrap();
    let savings_parsed =
        parse_mapped("360Savings0874.csv", &savings_table, &cap_one_map, "$", today).unwrap();
    assert!(savings_parsed.errors.is_empty());

    let ctx = ReviewContext {
        data: &data,
        source_accounts: &source_accounts,
        rules: &rules,
        handled: &handled,
        today,
    };
    let mut review = ImportReview::new(
        vec![
            FileInput {
                name: "Chase4821_Activity.csv".into(),
                source_account: chase_acct,
                rows: chase_parsed.rows, errors: vec![] },
            FileInput {
                name: "Amex3102_Activity.csv".into(),
                source_account: amex_acct,
                rows: amex_parsed.rows, errors: vec![] },
            FileInput {
                name: "360Checking0526.csv".into(),
                source_account: checking_acct,
                rows: checking_parsed.rows, errors: vec![] },
            FileInput {
                name: "360Savings0874.csv".into(),
                source_account: savings_acct,
                rows: savings_parsed.rows, errors: vec![] },
        ],
        &ctx,
    );

    // Initial state: 13 rows -> 4 ready, 4 to review, 5 skipped.
    let c0 = review.counts(None);
    assert_eq!((c0.all, c0.ready, c0.to_review, c0.skipped), (13, 4, 4, 5));

    let find = |desc_part: &str, date: Date| {
        review
            .rows
            .iter()
            .find(|r| {
                review
                    .parsed(r)
                    .is_some_and(|p| p.original_description.contains(desc_part) && p.date == date)
            })
            .unwrap()
            .clone()
    };

    let lan = find("LANTERN MKT #032", d(2026, 11, 19));
    let ref_row = find("LANTERN MKT #032 RETURN", d(2026, 11, 17));
    let train = find("BAY LINE FARE", d(2026, 11, 14));
    let cloud = find("CLOUD STORAGE MONTHLY", d(2026, 11, 9));
    assert_eq!(lan.state.label(), "Rule");
    assert_eq!(ref_row.state.label(), "Refund");
    assert_eq!(review.display_payee(&ref_row), "Lantern Mkt");
    assert_eq!(ref_row.state.category(), Some(groceries));
    assert_eq!(train.state.label(), "Mapped");
    assert_eq!(
        train.state,
        RowState::Ready(ReadyKind::Bill {
            category: transport,
            splits: Vec::new(),
            suggestion: Some(SuggestionSource::BankCategory),
            is_refund: false,
        })
    );
    assert_eq!(cloud.state.label(), "Rule");

    let rx = find("EAST PIER PHARM #014", d(2026, 11, 18));
    let rx2 = find("EAST PIER PHARM #031", d(2026, 11, 12));
    let net = find("CEDAR FIBER WEB PAY", d(2026, 11, 16));
    let pay = find("NORTHSTAR STUDIO PAYROLL", d(2026, 11, 15));
    assert_eq!(rx.state.label(), "Confirm");
    assert_eq!(rx2.state.label(), "Confirm");
    assert_eq!(
        rx2.state,
        RowState::ToReview {
            reason: ReviewReason::NeedsCategory { hint: Some(health) },
            changed: None,
        }
    );
    assert_eq!(net.state.label(), "Compare");
    assert!(matches!(
        &net.state,
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, changed: None }
            if candidates.len() == 1 && candidates[0].bill == cedar_bill
    ));
    assert_eq!(pay.state.label(), "Income?");

    let cc = find("CHASE CARD AUTOPAY", d(2026, 11, 15));
    let cp = find("PAYMENT THANK YOU", d(2026, 11, 15));
    let sav = find("TRANSFER TO SAVINGS", d(2026, 11, 11));
    let dep = find("TRANSFER FROM CHECKING", d(2026, 11, 11));
    let dup = find("BAY LINE FARE", d(2026, 11, 8));
    assert_eq!(
        cc.state,
        RowState::Skipped(SkipReason::Transfer {
            counterpart: Some(cp.id),
            other_account: Some(chase_acct),
        })
    );
    assert_eq!(
        sav.state,
        RowState::Skipped(SkipReason::Transfer {
            counterpart: Some(dep.id),
            other_account: Some(savings_acct),
        })
    );
    assert_eq!(dup.state.label(), "Duplicate");

    // Both pharmacy rows group together across Amex and Chase cards (count = 2 before applying);
    // scoping the filter to Amex alone sees only the 1 Amex row.
    let filter_all = ReviewFilter::default();
    let pharm_rows = review.matching_merchant_rows(rx.id, &filter_all);
    assert_eq!(pharm_rows.len(), 2);
    assert!(pharm_rows.contains(&rx.id));
    assert!(pharm_rows.contains(&rx2.id));
    let amex_only = ReviewFilter { account: Some(amex_acct), bucket: None };
    assert_eq!(review.matching_merchant_rows(rx.id, &amex_only), vec![rx.id]);

    // Apply Health to both pharmacy rows + remember rule, Use existing on Cedar Fiber, Confirm paycheck.
    let out = review
        .step(
            ReviewAction::ApplyCategoryToMerchant {
                row: rx.id,
                category: health,
                filter: filter_all,
                remember_rule: true,
            },
            &ctx,
        )
        .unwrap();
    assert_eq!(out.affected, 2);

    review
        .step(ReviewAction::UseExistingBill { row: net.id, bill: cedar_bill }, &ctx)
        .unwrap();
    assert_eq!(review.row(net.id).unwrap().state.label(), "In book");

    review.step(ReviewAction::ConfirmIncome { row: pay.id }, &ctx).unwrap();

    // Final preview: 7 entries, 6 skipped, 5 bills $110.19 - $9.20 refund = $100.99 spending,
    // 1 receipt $2,842.81 income, 1 merchant rule.
    let preview = review.posting_preview(&ctx);
    assert!(preview.can_post());
    assert_eq!(preview.to_review, 0);
    assert_eq!(preview.entries, 7);
    assert_eq!(preview.skipped.total(), 6);
    assert_eq!(preview.skipped.transfer, 4);
    assert_eq!(preview.skipped.duplicate, 1);
    assert_eq!(preview.skipped.in_book, 1);
    assert_eq!(preview.bills, 5);
    assert_eq!(preview.bills_total, cents(11019));
    assert_eq!(preview.refunds, 1);
    assert_eq!(preview.refunds_total, cents(-920));
    assert_eq!(preview.spending_added, cents(10099));
    assert_eq!(preview.receipts, 1);
    assert_eq!(preview.income_added, cents(284281));
    assert_eq!(preview.rules.len(), 1);
    assert_eq!(preview.rules[0].category, health);

    // Merchant view groups Lantern Mkt purchase + refund together with net $55.00.
    let groups = review.merchant_groups(&filter_all);
    let lantern_group = groups.iter().find(|g| g.key == "lantern mkt").unwrap();
    assert_eq!(lantern_group.rows.len(), 2);
    assert_eq!(lantern_group.refunds, 1);
    assert_eq!(lantern_group.total, cents(5500));
}

#[test]
fn three_fictional_bank_fixtures_together_pair_transfers_and_preserve_repeats() {
    let today = d(2026, 12, 29);
    let data = Data::new_file();
    let chase_cc = SourceAccountId(1);
    let chase_chk = SourceAccountId(2);
    let amex_cc = SourceAccountId(3);
    let accounts = vec![
        SourceAccount {
            id: chase_cc,
            name: "Chase card".into(),
            kind: SourceKind::CreditCard,
            last_four: Some("4821".into()),
            layouts: vec![AccountLayout::Builtin(BuiltinLayout::ChaseCredit)],
        },
        SourceAccount {
            id: chase_chk,
            name: "Chase checking".into(),
            kind: SourceKind::Checking,
            last_four: Some("9012".into()),
            layouts: vec![AccountLayout::Builtin(BuiltinLayout::ChaseChecking)],
        },
        SourceAccount {
            id: amex_cc,
            name: "Amex card".into(),
            kind: SourceKind::CreditCard,
            last_four: None,
            layouts: vec![AccountLayout::Builtin(BuiltinLayout::AmexCredit)],
        },
    ];

    let cc_rows = parse_builtin(
        "Chase4821_Activity20261031.CSV",
        &read_csv(include_bytes!("fixtures/chase_credit.csv")).unwrap(),
        BuiltinLayout::ChaseCredit,
        "$",
        today,
    )
    .rows;
    let chk_rows = parse_builtin(
        "Chase9012_Activity20261031.CSV",
        &read_csv(include_bytes!("fixtures/chase_checking.csv")).unwrap(),
        BuiltinLayout::ChaseChecking,
        "$",
        today,
    )
    .rows;
    let amex_rows = parse_builtin(
        "activity.csv",
        &read_csv(include_bytes!("fixtures/amex_credit.csv")).unwrap(),
        BuiltinLayout::AmexCredit,
        "$",
        today,
    )
    .rows;

    let ctx = ReviewContext {
        data: &data,
        source_accounts: &accounts,
        rules: &[],
        handled: &[],
        today,
    };
    let review = ImportReview::new(
        vec![
            FileInput { name: "Chase4821.CSV".into(), source_account: chase_cc, rows: cc_rows, errors: vec![] },
            FileInput { name: "Chase9012.CSV".into(), source_account: chase_chk, rows: chk_rows, errors: vec![] },
            FileInput { name: "activity.csv".into(), source_account: amex_cc, rows: amex_rows, errors: vec![] },
        ],
        &ctx,
    );

    // 6 + 15 + 12 = 33 rows total, no overlaps across different accounts.
    assert_eq!(review.rows.len(), 33);
    assert_eq!(review.overlapping_rows_collapsed, 0);

    // 4 paired card payments (8 rows: $3.75, $86.14, $318.65, $157.92) + 1 one-sided ($72.19).
    let paired_transfers = review
        .rows
        .iter()
        .filter(|r| matches!(r.state, RowState::Skipped(SkipReason::Transfer { counterpart: Some(_), .. })))
        .count();
    let one_sided_transfers = review
        .rows
        .iter()
        .filter(|r| matches!(r.state, RowState::Skipped(SkipReason::Transfer { counterpart: None, .. })))
        .count();
    assert_eq!(paired_transfers, 8);
    assert_eq!(one_sided_transfers, 1);

    // Unclear checking items stay ToReview: Paypal, Check 207, 3x Hilltop Funds, Cedar Mortgage,
    // plus the 3 checking deposits (Northstar Studio, Remote Online Deposit, Hilltop Broker).
    for needle in ["PAYPAL", "CHECK 207", "CEDAR MORTGAGE", "GLASSWATER UTIL"] {
        let r = review
            .rows
            .iter()
            .find(|r| review.parsed(r).is_some_and(|p| p.original_description.contains(needle)))
            .unwrap();
        assert_eq!(r.state.bucket(), RowBucket::ToReview, "{needle} must stay ToReview");
    }
    let hilltop_funds = review
        .rows
        .iter()
        .filter(|r| review.parsed(r).is_some_and(|p| p.original_description.contains("HILLTOP FUNDS")))
        .count();
    assert_eq!(hilltop_funds, 3);
    let amex_double_refund = review
        .rows
        .iter()
        .filter(|r| review.parsed(r).is_some_and(|p| p.amount == cents(-2364)))
        .count();
    assert_eq!(amex_double_refund, 2);

    // Chase Health & Wellness maps to Health (Ready); Chase Food & Drink stays ToReview without Dining.
    let pharm = review
        .rows
        .iter()
        .find(|r| review.parsed(r).is_some_and(|p| p.original_description == "EAST PIER PHARM #014"))
        .unwrap();
    assert_eq!(pharm.state.bucket(), RowBucket::Ready);
    let restaurant = review
        .rows
        .iter()
        .find(|r| review.parsed(r).is_some_and(|p| p.original_description == "JADE LANTERN RESTAURANT"))
        .unwrap();
    assert_eq!(restaurant.state.bucket(), RowBucket::ToReview);
}
