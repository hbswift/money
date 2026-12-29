//! End-to-end CSV import draft, persistence, and posting tests on a real store in a TempDir.

use crate::app::App;
use crate::books::folder;
use crate::import::ImportError;
use crate::model::csv_import::{
    AccountLayout, AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder,
    DetectedLayout, FileInput, HandledOutcome, HandledRow, ParsedRow, PostError, PostResult,
    ReviewAction, ReviewFilter, RowBucket, RowIdentity, RowState, SkipReason, SourceAccountId,
    SourceKind, StatementKind, detect_layout, layout_signature, parse_builtin, parse_mapped,
    read_csv,
};
use crate::model::expenses::{BillInput, Period, Scope};
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{AccountCategory, Balance, CategoryId, Data, Date, Money, demo};
use crate::testutil::{TempDir, saved, start};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn cat_id(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

fn reopen(dir: &TempDir, book: &str, today: Date) -> App {
    let startup = crate::books::migrate::startup(&dir.0, Some(book));
    App::start(startup, Some(dir.0.clone()), crate::testutil::trash_of(&dir.0), today)
}

fn quit_and_reopen(mut app: App, dir: &TempDir, book: &str, today: Date) -> App {
    assert!(app.may_quit(), "quit must flush saves cleanly");
    app.finish_quit();
    drop(app);
    reopen(dir, book, today)
}

fn worked_example_book(today: Date) -> (Data, [SourceAccountId; 4], crate::model::BillId) {
    let mut data = Data::new_file();
    let checking_nw = data.add_account("Checking", AccountCategory::Cash);
    data.upsert_snapshot(
        d(2026, 11, 1),
        "opening",
        vec![Balance { account: checking_nw, amount: Money::from_units(12_500), by: Default::default() }],
    );
    data.add_category("Dining", false);
    let groceries = cat_id(&data, "Groceries");
    let internet = cat_id(&data, "Internet");
    let subscriptions = cat_id(&data, "Subscriptions");

    let cedar_bill = data.add_bill(BillInput {
        date: d(2026, 11, 15),
        category: internet,
        amount: cents(5500),
        payee: "Cedar Fiber".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None,
    });
    let cap_one_map = ColumnMapping {
        date: 0,
        description: 1,
        amount: AmountColumns::Signed { column: 3, sign: AmountSign::NegativeIsOut },
        date_order: DateOrder::MonthDayYear,
        category: None,
    };
    let sig = layout_signature(&["Transaction Date".into(), "Description".into(), "Type".into(), "Amount".into()]);
    let cap_one_layout = AccountLayout::Mapped { signature: sig, mapping: cap_one_map };
    let chase = data.add_source_account(
        "Chase card",
        SourceKind::CreditCard,
        Some("4821".into()),
        Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)),
    );
    let amex = data.add_source_account(
        "Amex card",
        SourceKind::CreditCard,
        Some("3102".into()),
        Some(AccountLayout::Builtin(BuiltinLayout::AmexCredit)),
    );
    let checking = data.add_source_account("Checking", SourceKind::Checking, Some("0526".into()), Some(cap_one_layout.clone()));
    let savings = data.add_source_account("Savings", SourceKind::Savings, Some("0874".into()), Some(cap_one_layout));

    data.upsert_merchant_rule("lantern mkt", "Lantern Mkt", groceries);
    data.upsert_merchant_rule("cloud storage monthly", "Cloud Storage Monthly", subscriptions);
    data.import.handled.push(HandledRow::new(
        RowIdentity {
            source_account: chase,
            date: d(2026, 11, 8),
            amount: cents(1800),
            description: "BAY LINE FARE".into(),
        },
        HandledOutcome::Bill(crate::model::BillId(999)),
        d(2026, 11, 10),
    ));
    let _ = today;
    (data, [chase, amex, checking, savings], cedar_bill)
}

fn worked_example_files(accounts: [SourceAccountId; 4], today: Date) -> Vec<FileInput> {
    let [chase, amex, checking, savings] = accounts;
    let chase_csv = concat!(
        "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n",
        "11/19/2026,11/20/2026,LANTERN MKT #032,Groceries,Sale,-64.20,\n",
        "11/17/2026,11/18/2026,LANTERN MKT #032 RETURN,Groceries,Return,9.20,\n",
        "11/15/2026,11/15/2026,PAYMENT THANK YOU,,Payment,840.00,\n",
        "11/14/2026,11/15/2026,BAY LINE FARE,Transit,Sale,-18.00,\n",
        "11/12/2026,11/13/2026,EAST PIER PHARM #031,Drugstores,Sale,-8.20,\n",
        "11/08/2026,11/09/2026,BAY LINE FARE,Transit,Sale,-18.00,\n",
    );
    let amex_csv = concat!(
        "Date,Description,Amount\n",
        "11/18/2026,EAST PIER PHARM #014MILLBROOK           OH,16.80\n",
        "11/09/2026,CLOUD STORAGE MONTHLY,2.99\n",
    );
    let checking_csv = concat!(
        "Transaction Date,Description,Type,Amount\n",
        "11/16/2026,CEDAR FIBER WEB PAY,Debit,-55.00\n",
        "11/15/2026,CHASE CARD AUTOPAY,Debit,-840.00\n",
        "11/15/2026,NORTHSTAR STUDIO PAYROLL,Credit,2842.81\n",
        "11/11/2026,TRANSFER TO SAVINGS,Debit,-300.00\n",
    );
    let savings_csv = concat!(
        "Transaction Date,Description,Type,Amount\n",
        "11/11/2026,TRANSFER FROM CHECKING,Credit,300.00\n",
    );
    let cap_one_map = ColumnMapping {
        date: 0,
        description: 1,
        amount: AmountColumns::Signed { column: 3, sign: AmountSign::NegativeIsOut },
        date_order: DateOrder::MonthDayYear,
        category: None,
    };
    let t_chase = read_csv(chase_csv.as_bytes()).unwrap();
    let t_amex = read_csv(amex_csv.as_bytes()).unwrap();
    let t_chk = read_csv(checking_csv.as_bytes()).unwrap();
    let t_sav = read_csv(savings_csv.as_bytes()).unwrap();
    assert_eq!(detect_layout(&t_chase), DetectedLayout::Builtin(BuiltinLayout::ChaseCredit));
    assert_eq!(detect_layout(&t_amex), DetectedLayout::Builtin(BuiltinLayout::AmexCredit));

    vec![
        FileInput {
            name: "Chase4821_Activity.csv".into(),
            source_account: chase,
            rows: parse_builtin("Chase4821_Activity.csv", &t_chase, BuiltinLayout::ChaseCredit, "$", today).rows, errors: vec![] },
        FileInput {
            name: "Amex3102_Activity.csv".into(),
            source_account: amex,
            rows: parse_builtin("Amex3102_Activity.csv", &t_amex, BuiltinLayout::AmexCredit, "$", today).rows, errors: vec![] },
        FileInput {
            name: "360Checking0526.csv".into(),
            source_account: checking,
            rows: parse_mapped("360Checking0526.csv", &t_chk, &cap_one_map, "$", today).unwrap().rows, errors: vec![] },
        FileInput {
            name: "360Savings0874.csv".into(),
            source_account: savings,
            rows: parse_mapped("360Savings0874.csv", &t_sav, &cap_one_map, "$", today).unwrap().rows, errors: vec![] },
    ]
}

#[test]
fn worked_example_posts_to_the_cent_survives_quit_and_reimport_adds_nothing() {
    let today = d(2026, 11, 20);
    let dir = TempDir::new("import-worked");
    let (seed, accounts, cedar_bill) = worked_example_book(today);
    let snapshots_before = seed.snapshots.clone();
    folder::create(&dir.0, "Home", &seed).unwrap();
    let mut app = reopen(&dir, "Home", today);
    let health = cat_id(&app.data, "Health");

    let files = worked_example_files(accounts, today);
    app.start_or_add_import_draft(files.clone()).unwrap();
    assert!(app.has_import_draft() && app.import.open);

    let find_row = |app: &App, needle: &str, date: Date| {
        let draft = app.import_draft().unwrap();
        draft
            .rows
            .iter()
            .find(|r| draft.parsed(r).is_some_and(|p| p.original_description.contains(needle) && p.date == date))
            .unwrap()
            .id
    };
    let rx = find_row(&app, "EAST PIER PHARM #014", d(2026, 11, 18));
    let net = find_row(&app, "CEDAR FIBER WEB PAY", d(2026, 11, 16));
    let pay = find_row(&app, "NORTHSTAR STUDIO PAYROLL", d(2026, 11, 15));
    let lan = find_row(&app, "LANTERN MKT #032", d(2026, 11, 19));

    app.step_import_draft(ReviewAction::ApplyCategoryToMerchant {
        row: rx,
        category: health,
        filter: ReviewFilter::default(),
        remember_rule: true,
    })
    .unwrap();
    app.step_import_draft(ReviewAction::UseExistingBill { row: net, bill: cedar_bill }).unwrap();
    app.step_import_draft(ReviewAction::ConfirmIncome { row: pay }).unwrap();
    app.step_import_draft(ReviewAction::AddTag { rows: vec![lan], tag: "weekly".into() }).unwrap();

    // Post in one edit, then quit straight away.
    let confirmed = app.import_post_confirmation().unwrap();
    let PostResult::Posted(outcome) = app.post_import_draft(&confirmed).unwrap() else {
        panic!("expected successful post");
    };
    assert_eq!(outcome.entries, 7);
    assert_eq!(outcome.bills, 5);
    assert_eq!(outcome.bills_total, cents(11019));
    assert_eq!(outcome.refunds, 1);
    assert_eq!(outcome.refunds_total, cents(-920));
    assert_eq!(outcome.spending_added, cents(10099));
    assert_eq!(outcome.receipts, 1);
    assert_eq!(outcome.income_added, cents(284281));
    assert_eq!(outcome.skipped.total(), 6);
    assert_eq!(outcome.rules_saved, 1);
    assert_eq!(outcome.handled_recorded, 12); // 13 rows minus the 1 AlreadyImported row
    assert!(!app.has_import_draft() && !app.import.open);
    assert_eq!(app.data.snapshots, snapshots_before, "Net worth snapshots must never change");

    // Quit straight after posting and reopen from disk.
    let mut app = quit_and_reopen(app, &dir, "Home", today);
    assert!(!app.has_import_draft());
    assert_eq!(app.data.snapshots, snapshots_before);

    // Expenses, Cash flow, and Overview see ordinary bills and receipts.
    let nov = Period { from: d(2026, 11, 1), to: d(2026, 11, 30) };
    // Existing Cedar Fiber $55.00 + $100.99 imported net spending = $155.99.
    assert_eq!(app.data.total(nov, Scope::All), cents(15599));
    let flow = app.data.flow(nov);
    assert_eq!(flow.income, cents(284281));
    assert_eq!(flow.spent, cents(15599));
    assert_eq!(flow.receipts, 1);
    assert_eq!(flow.bills, 7); // 1 existing + 5 purchases + 1 refund
    assert!(app.data.bills.iter().any(|b| b.payee == "Lantern Mkt" && b.tags == ["weekly"]));
    assert!(app.data.import.rules.iter().any(|r| r.key == "east pier pharm" && r.category == health));

    // Reimporting the exact same 4 files adds nothing.
    app.start_or_add_import_draft(files).unwrap();
    let preview = app.import_draft().unwrap().posting_preview(&app.data.import_context(today));
    assert_eq!(preview.to_review, 0);
    assert_eq!(preview.entries, 0);
    assert_eq!(preview.skipped.duplicate, 13);
    assert!(!preview.can_post());
    let confirmed = app.import_post_confirmation().unwrap();
    assert_eq!(app.post_import_draft(&confirmed), Err(ImportError::Post(PostError::NothingToPost)));
    app.discard_import_draft().unwrap();

    // Next day's overlapping Chase file adds only what is new.
    let next_day = d(2026, 11, 21);
    let next_csv = concat!(
        "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n",
        "11/21/2026,11/21/2026,LANTERN MKT #032,Groceries,Sale,-24.50,\n",
        "11/19/2026,11/20/2026,LANTERN MKT #032,Groceries,Sale,-64.20,\n",
    );
    let next_rows = parse_builtin(
        "Chase4821_next.csv",
        &read_csv(next_csv.as_bytes()).unwrap(),
        BuiltinLayout::ChaseCredit,
        "$",
        next_day,
    )
    .rows;
    app.today = next_day;
    app.start_or_add_import_draft(vec![FileInput {
        name: "Chase4821_next.csv".into(),
        source_account: accounts[0],
        rows: next_rows, errors: vec![] }])
    .unwrap();
    let confirmed = app.import_post_confirmation().unwrap();
    let PostResult::Posted(out2) = app.post_import_draft(&confirmed).unwrap() else {
        panic!("expected post of single new row");
    };
    assert_eq!(out2.entries, 1);
    assert_eq!(out2.bills_total, cents(2450));
    assert_eq!(out2.skipped.duplicate, 1);
    assert_eq!(app.data.total(nov, Scope::All), cents(18049));
}

#[test]
fn draft_survives_quit_and_reopen_is_isolated_per_book_and_discard_leaves_book_identical() {
    let today = d(2026, 11, 20);
    let dir = TempDir::new("import-draft-cycle");
    let (seed, accounts, cedar_bill) = worked_example_book(today);
    folder::create(&dir.0, "Home", &seed).unwrap();
    folder::create(&dir.0, "Nora", &Data::new_file()).unwrap();

    let mut app = reopen(&dir, "Home", today);
    let before_discard_bytes = folder::to_bytes(&app.data).unwrap();
    let health = cat_id(&app.data, "Health");

    app.start_or_add_import_draft(worked_example_files(accounts, today)).unwrap();
    let rx = app.import_draft().unwrap().rows.iter().find(|r| {
        app.import_draft().unwrap().parsed(r).is_some_and(|p| p.original_description.contains("EAST PIER PHARM #014"))
    }).unwrap().id;
    let net = app.import_draft().unwrap().rows.iter().find(|r| {
        app.import_draft().unwrap().parsed(r).is_some_and(|p| p.original_description.contains("CEDAR FIBER"))
    }).unwrap().id;
    app.step_import_draft(ReviewAction::ApplyCategoryToMerchant {
        row: rx,
        category: health,
        filter: ReviewFilter::default(),
        remember_rule: true,
    }).unwrap();
    app.step_import_draft(ReviewAction::UseExistingBill { row: net, bill: cedar_bill }).unwrap();
    app.step_import_draft(ReviewAction::AddTag { rows: vec![rx], tag: "pharmacy".into() }).unwrap();
    app.step_import_draft(ReviewAction::EditPayee { row: rx, payee: "East Pier Rx".into() }).unwrap();
    app.leave_import_draft();
    assert!(!app.import.open && app.has_import_draft());

    let before_counts = app.import_draft().unwrap().counts(None);
    let before_preview = app.import_draft().unwrap().posting_preview(&app.data.import_context(today));
    let before_rows: Vec<_> = app.import_draft().unwrap().rows.iter().map(|r| (r.id, r.decision.clone(), r.state.clone())).collect();

    // Quit and reopen: exact same rows, ids, decisions, states and totals.
    let mut app = quit_and_reopen(app, &dir, "Home", today);
    assert!(app.has_import_draft());
    let disk_text = std::fs::read_to_string(folder::book_path(&dir.0, "Home")).unwrap();
    assert!(!disk_text.contains("\"state\""), "derived state must not be on disk");
    assert!(!disk_text.contains("\"candidates\""), "candidate bills must not be on disk");
    let after_counts = app.import_draft().unwrap().counts(None);
    let after_preview = app.import_draft().unwrap().posting_preview(&app.data.import_context(today));
    let after_rows: Vec<_> = app.import_draft().unwrap().rows.iter().map(|r| (r.id, r.decision.clone(), r.state.clone())).collect();
    assert_eq!(after_counts, before_counts);
    assert_eq!(after_preview, before_preview);
    assert_eq!(after_rows, before_rows);

    // Another book sees none of Home's import data or draft, and a new book starts with none.
    let nora = reopen(&dir, "Nora", today);
    assert!(nora.data.import.is_empty());
    assert!(!nora.has_import_draft());
    assert!(Data::new_file().import.is_empty());

    // Discarding the draft leaves the book byte-for-byte identical to before starting the draft.
    assert!(app.discard_import_draft().unwrap());
    assert!(!app.has_import_draft());
    assert_eq!(folder::to_bytes(&app.data).unwrap(), before_discard_bytes);
    let app = quit_and_reopen(app, &dir, "Home", today);
    assert!(!app.has_import_draft());
    assert_eq!(folder::to_bytes(&app.data).unwrap(), before_discard_bytes);
}

#[test]
fn deleted_and_edited_posted_bills_stay_remembered_and_deleted_can_be_added_back() {
    let today = d(2026, 11, 20);
    let dir = TempDir::new("import-del-edit");
    let mut seed = Data::new_file();
    let acct = seed.add_source_account("Card", SourceKind::CreditCard, None, None);
    let groceries = cat_id(&seed, "Groceries");
    let health = cat_id(&seed, "Health");
    folder::create(&dir.0, "Home", &seed).unwrap();

    let mut app = reopen(&dir, "Home", today);
    let rows = vec![
        ParsedRow { line: 2, date: d(2026, 11, 5), payee: "Corner Shop".into(), original_description: "CORNER SHOP".into(), amount: cents(1945), bank_category: None, statement_kind: StatementKind::Purchase },
        ParsedRow { line: 3, date: d(2026, 11, 6), payee: "Harbor Mart".into(), original_description: "HARBOR MART".into(), amount: cents(2510), bank_category: None, statement_kind: StatementKind::Purchase },
    ];
    app.start_or_add_import_draft(vec![FileInput { name: "card.csv".into(), source_account: acct, rows: rows.clone(), errors: vec![] }]).unwrap();
    let ids: Vec<_> = app.import_draft().unwrap().rows.iter().map(|r| r.id).collect();
    app.step_import_draft(ReviewAction::SetCategoryRows { rows: ids, category: groceries }).unwrap();
    let confirmed = app.import_post_confirmation().unwrap();
    let PostResult::Posted(out) = app.post_import_draft(&confirmed).unwrap() else { panic!("expected post") };
    assert_eq!(out.created_bills.len(), 2);
    let (b1, b2) = (out.created_bills[0], out.created_bills[1]);

    // Edit b1 (re-dated, recategorized, amount changed) and delete b2.
    app.edit(|data| {
        data.update_bill(b1, BillInput { date: d(2026, 11, 1), category: health, amount: cents(2100), payee: "Renamed".into(), note: "tip".into(), tags: Vec::new(), debt: None });
        data.delete_bill(b2);
    });

    // Reimporting the same file skips both as AlreadyImported, and b2's row can be added back.
    app.start_or_add_import_draft(vec![FileInput { name: "card.csv".into(), source_account: acct, rows, errors: vec![] }]).unwrap();
    let draft = app.import_draft().unwrap();
    assert!(matches!(draft.rows[0].state, RowState::Skipped(SkipReason::AlreadyImported { .. })));
    assert!(matches!(draft.rows[1].state, RowState::Skipped(SkipReason::AlreadyImported { .. })));
    let r2 = draft.rows[1].id;
    app.step_import_draft(ReviewAction::AddSkippedAsBill { row: r2, category: Some(groceries) }).unwrap();
    let confirmed = app.import_post_confirmation().unwrap();
    let PostResult::Posted(out2) = app.post_import_draft(&confirmed).unwrap() else { panic!("expected add-back post") };
    assert_eq!(out2.bills, 1);
    assert_eq!(out2.bills_total, cents(2510));
    assert_eq!(app.data.bills.len(), 2);
    let _ = saved;
    let _ = start;
    let _ = demo::today;
}

#[test]
fn scheduled_paycheck_matched_in_import_counts_once_and_debt_link_replaces_paid_in() {
    let today = d(2026, 11, 19);
    let dir = TempDir::new("import-sched-debt");
    let mut seed = Data::new_file();
    let mortgage = seed.add_account("Mortgage", AccountCategory::Mortgage);
    let s1 = seed.upsert_snapshot(d(2026, 10, 1), "", vec![Balance { account: mortgage, amount: Money::from_units(200_000), by: Default::default() }]);
    let s2 = seed.upsert_snapshot(d(2026, 12, 1), "", vec![Balance { account: mortgage, amount: Money::from_units(198_500), by: Default::default() }]);
    seed.paid_in.push(crate::model::saved::PaidIn { account: mortgage, from: s1, to: s2, amount: Some(Money::from_units(1_500)), adjustment: None });
    let (sched_id, _) = seed.create_income_schedule(
        ScheduleInput {
            source: "Northstar Studio".into(),
            amount: cents(284281),
            cadence: Cadence::EveryTwoWeeks,
            first_date: d(2026, 11, 20),
            end_date: None,
            pay_link: None,
        },
        today,
        false,
        false,
    );
    let chk = seed.add_source_account("Checking", SourceKind::Checking, None, None);
    let housing = cat_id(&seed, "Housing");
    folder::create(&dir.0, "Home", &seed).unwrap();

    let mut app = reopen(&dir, "Home", today);
    let rows = vec![
        ParsedRow { line: 2, date: d(2026, 11, 19), payee: "Northstar Studio".into(), original_description: "NORTHSTAR STUDIO PAYROLL".into(), amount: cents(-284281), bank_category: None, statement_kind: StatementKind::Deposit },
        ParsedRow { line: 3, date: d(2026, 11, 15), payee: "Cedar Mortgage".into(), original_description: "CEDAR MORTGAGE ACH".into(), amount: cents(182000), bank_category: None, statement_kind: StatementKind::Unknown },
    ];
    app.start_or_add_import_draft(vec![FileInput { name: "chk.csv".into(), source_account: chk, rows: rows.clone(), errors: vec![] }]).unwrap();
    let pay_row = app.import_draft().unwrap().rows[0].id;
    let mort_row = app.import_draft().unwrap().rows[1].id;
    app.step_import_draft(ReviewAction::UseScheduledIncome { row: pay_row, schedule: sched_id, nominal: d(2026, 11, 20) }).unwrap();
    app.step_import_draft(ReviewAction::SetCategory { row: mort_row, category: housing, remember_rule: false }).unwrap();
    app.step_import_draft(ReviewAction::SetDebt { row: mort_row, debt: Some(mortgage) }).unwrap();

    let confirmed = app.import_post_confirmation().unwrap();
    assert_eq!(confirmed.links.len(), 1);
    let PostResult::Posted(out) = app.post_import_draft(&confirmed).unwrap() else { panic!("expected post") };
    assert_eq!(out.receipts, 0, "upcoming schedule leaves recording to the schedule");
    assert_eq!(out.bills, 1);
    assert_eq!(out.replaced_paid_in, 1, "linked debt bill replaces hand-typed paid_in amount");
    assert!(app.data.paid_in.is_empty());
    assert!(app.data.receipts.is_empty());

    // Next day the schedule fires and records the paycheck exactly once.
    app.roll_date(d(2026, 11, 20));
    assert_eq!(app.data.receipts.len(), 1);
    assert_eq!(app.data.receipts[0].amount, cents(284281));

    // Reimporting the checking file skips both rows as AlreadyImported.
    app.start_or_add_import_draft(vec![FileInput { name: "chk.csv".into(), source_account: chk, rows, errors: vec![] }]).unwrap();
    assert_eq!(app.import_draft().unwrap().counts(None).skipped, 2);
    assert_eq!(app.import_draft().unwrap().rows[0].state.bucket(), RowBucket::Skipped);
}
