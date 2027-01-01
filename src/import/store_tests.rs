//! Store, encryption, failure/retry, format-guard, dangling-link, copy, and log-privacy tests
//! for CSV import on a real Store in a TempDir.

use crate::app::App;
use crate::books::crypt::{Cost, Lock};
use crate::books::folder::{self, Access, ReadError, book_path};
use crate::books::vault::{Keys, Vault};
use crate::import::ImportError;
use crate::model::csv_import::{
    AccountLayout, AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder, FileInput,
    InvalidationReason, ParsedRow, PostResult, ReviewAction, RowState, SourceAccountId,
    SourceKind, StatementKind, layout_signature,
};
use crate::model::expenses::{BillInput, Scope};
use crate::model::income::ReceiptInput;
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{AccountCategory, CategoryId, Data, Date, LEVEL, Money};
use crate::store::{Job, Store};
use crate::testutil::{TempDir, saved, trash_of};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
}

fn cents(c: i64) -> Money {
    Money::from_cents(c)
}

fn cat_id(data: &Data, name: &str) -> CategoryId {
    data.categories.iter().find(|c| c.name == name).unwrap().id
}

fn open_app(dir: &TempDir, book: &str, today: Date, vault: Vault) -> App {
    let keys = Keys::default();
    let startup = crate::books::migrate::startup_with(&dir.0, Some(book), &keys);
    App::start_with(startup, Some(dir.0.clone()), trash_of(&dir.0), today, (keys, vault))
}

fn sample_row(line: usize, date: Date, payee: &str, desc: &str, amount_cents: i64) -> ParsedRow {
    ParsedRow {
        line,
        date,
        payee: payee.into(),
        original_description: desc.into(),
        amount: cents(amount_cents),
        bank_category: None,
        statement_kind: StatementKind::Purchase,
    }
}

#[test]
fn encrypted_book_draft_lock_unlock_and_post_round_trip() {
    let today = d(2026, 11, 20);
    let dir = TempDir::new("import-encrypted");
    let lock = Lock::with_cost("example-passphrase", Cost::TEST).unwrap();
    let mut seed = Data::new_file();
    let acct = seed.add_source_account("Card", SourceKind::CreditCard, Some("4821".into()), Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)));
    let groceries = cat_id(&seed, "Groceries");
    folder::create_with(&dir.0, "Vault", &seed, Some(&lock)).unwrap();

    // Open with the unlocked key in memory, create a draft, save, and quit.
    let keys = Keys::default();
    keys.put(&book_path(&dir.0, "Vault"), lock.clone(), 0, 1);
    let startup = crate::books::migrate::startup_with(&dir.0, Some("Vault"), &keys);
    let mut app = App::start_with(startup, Some(dir.0.clone()), trash_of(&dir.0), today, (keys, Vault::memory()));
    app.start_or_add_import_draft(vec![FileInput {
        name: "chase.csv".into(),
        source_account: acct,
        rows: vec![sample_row(2, d(2026, 11, 14), "Lantern Mkt", "LANTERN MKT #032", 4125)], errors: vec![] }])
    .unwrap();
    let row_id = app.import_draft().unwrap().rows[0].id;
    app.step_import_draft(ReviewAction::SetCategory { row: row_id, category: groceries, remember_rule: true }).unwrap();
    assert!(app.may_quit());
    app.finish_quit();
    drop(app);

    // On disk the file is encrypted: plain read reports Locked and contains no plaintext payee.
    let raw = std::fs::read(book_path(&dir.0, "Vault")).unwrap();
    assert!(!String::from_utf8_lossy(&raw).contains("LANTERN"));
    assert!(matches!(folder::parse_with(&raw, Access::None), Err(ReadError::Locked { .. })));

    // Opening without a key lands on the lock screen and refuses all import operations.
    let mut locked_app = open_app(&dir, "Vault", today, Vault::memory());
    assert!(locked_app.books.locked.is_some());
    assert_eq!(locked_app.discard_import_draft(), Err(ImportError::BookLocked));
    assert_eq!(locked_app.post_import_draft(&Default::default()), Err(ImportError::BookLocked));
    assert_eq!(
        locked_app.add_source_account("X", SourceKind::Checking, None, None),
        Err(ImportError::BookLocked)
    );

    // Reopen with key, verify draft survived encrypted round-trip, post, quit, and verify on disk.
    let keys2 = Keys::default();
    keys2.put(&book_path(&dir.0, "Vault"), lock.clone(), 0, 1);
    let startup2 = crate::books::migrate::startup_with(&dir.0, Some("Vault"), &keys2);
    let mut app2 = App::start_with(startup2, Some(dir.0.clone()), trash_of(&dir.0), today, (keys2, Vault::memory()));
    assert!(app2.has_import_draft());
    let confirmed = app2.import_post_confirmation().unwrap();
    let PostResult::Posted(out) = app2.post_import_draft(&confirmed).unwrap() else { panic!("expected post") };
    assert_eq!(out.bills, 1);
    assert_eq!(out2_total(&out), cents(4125));
    assert!(app2.may_quit());
    app2.finish_quit();
    drop(app2);

    let (decrypted, _) = folder::read_with(&book_path(&dir.0, "Vault"), Access::Password("example-passphrase")).unwrap();
    assert!(decrypted.import.draft.is_none());
    assert_eq!(decrypted.bills.len(), 1);
    assert_eq!(decrypted.bills[0].amount, cents(4125));
    assert_eq!(decrypted.import.handled.len(), 1);
    assert_eq!(decrypted.import.rules.len(), 1);
}

fn out2_total(o: &crate::model::csv_import::PostOutcome) -> Money {
    o.bills_total
}

#[test]
fn failed_save_then_retry_posts_once_and_log_never_contains_transaction_details() {
    let today = d(2026, 11, 20);
    let dir = TempDir::new("import-fail-retry");
    let mut seed = Data::new_file();
    let acct = seed.add_source_account("Card", SourceKind::CreditCard, None, None);
    let groceries = cat_id(&seed, "Groceries");
    folder::create(&dir.0, "Home", &seed).unwrap();

    let vault = Vault::memory();
    let log = vault.log().clone();
    let mut app = open_app(&dir, "Home", today, vault);
    app.start_or_add_import_draft(vec![FileInput {
        name: "card.csv".into(),
        source_account: acct,
        rows: vec![sample_row(2, d(2026, 11, 14), "Quill Market", "QUILL MARKET 88412", 7345)], errors: vec![] }])
    .unwrap();
    let row_id = app.import_draft().unwrap().rows[0].id;
    app.step_import_draft(ReviewAction::SetCategory { row: row_id, category: groceries, remember_rule: false }).unwrap();
    // Save the draft cleanly to disk first.
    app.flush();
    assert!(saved(&dir.0, "Home").import.draft.is_some());

    // Force saves to fail by placing a directory at `<file>.tmp`.
    let blocker = std::path::PathBuf::from(format!("{}.tmp", book_path(&dir.0, "Home").display()));
    std::fs::create_dir(&blocker).unwrap();

    let confirmed = app.import_post_confirmation().unwrap();
    let PostResult::Posted(out) = app.post_import_draft(&confirmed).unwrap() else { panic!("expected post") };
    assert_eq!(out.bills, 1);
    // Retrying post_import_draft immediately cannot post twice.
    assert_eq!(app.post_import_draft(&confirmed), Err(ImportError::NoDraft));
    // Quit refuses while save is failing; on disk the old file still holds the unposted draft.
    assert!(!app.may_quit(), "quit must defer when save fails");
    let on_disk = saved(&dir.0, "Home");
    assert!(on_disk.bills.is_empty(), "failed save left disk untouched");
    assert!(on_disk.import.draft.is_some(), "failed save kept draft on disk");

    // Remove blocker and retry save via quit: posts exactly once on disk.
    std::fs::remove_dir(&blocker).unwrap();
    app.exit.message = None;
    assert!(app.may_quit(), "retry save succeeds once blocker is gone");
    app.finish_quit();
    drop(app);

    let after = saved(&dir.0, "Home");
    assert_eq!(after.bills.len(), 1, "retry must post the batch exactly once");
    assert_eq!(after.bills[0].amount, cents(7345));
    assert!(after.import.draft.is_none());
    assert_eq!(after.import.handled.len(), 1);

    // Privacy check: nothing about the transaction appears in the log.
    let lines = log.recent();
    for line in &lines {
        for forbidden in ["Quill", "QUILL", "88412", "7345", "73.45"] {
            assert!(!line.contains(forbidden), "transaction detail leaked into log: {line}");
        }
    }
}

#[test]
fn read_only_newer_changing_and_no_book_refuse_import_and_huge_source_id_normalizes() {
    let dir = TempDir::new("import-guards");
    let mut newer = Data::new_file();
    newer.level = LEVEL + 1;
    let mut app = App::scene(newer, crate::app::Route::Expenses);
    assert_eq!(app.add_source_account("Card", SourceKind::CreditCard, None, None), Err(ImportError::BookReadOnly));
    assert_eq!(app.discard_import_draft(), Err(ImportError::BookReadOnly));
    assert_eq!(app.post_import_draft(&Default::default()), Err(ImportError::BookReadOnly));
    assert!(!app.is_dirty());

    // Changing book (`Busy::Opening`) refuses import.
    let mut busy = App::scene(Data::new_file(), crate::app::Route::Expenses);
    busy.books.busy = Some(crate::books::Busy::Opening("Other".into()));
    assert_eq!(busy.add_source_account("Card", SourceKind::CreditCard, None, None), Err(ImportError::BookBusy));

    // No open book refuses import.
    let mut empty = App::scene(Data::new_file(), crate::app::Route::Expenses);
    empty.book = None;
    assert_eq!(empty.add_source_account("Card", SourceKind::CreditCard, None, None), Err(ImportError::NoOpenBook));

    // Hand-edited u64::MAX source account id normalizes and allocates free ids without collision.
    let mut huge = Data::new_file();
    huge.import.source_accounts.push(crate::model::csv_import::SourceAccount {
        id: SourceAccountId(u64::MAX),
        name: "Top".into(),
        kind: SourceKind::CreditCard,
        last_four: None,
        layouts: Vec::new(),
    });
    huge.next_id = 5;
    huge.normalize();
    assert_eq!(huge.next_id, u64::MAX);
    let next = huge.add_source_account("Second", SourceKind::Checking, None, None);
    assert_eq!(next.0, u64::MAX - 1);
    folder::write(&book_path(&dir.0, "Huge"), &huge).unwrap();
    assert_eq!(saved(&dir.0, "Huge").import.source_accounts.len(), 2);
}

#[test]
fn dangling_links_tags_categories_accounts_receipts_and_schedules_under_open_draft() {
    let today = d(2026, 11, 20);
    let dir = TempDir::new("import-dangling");
    let mut seed = Data::new_file();
    let temp_cat = seed.add_category("TempCat", false);
    let arch_cat = seed.add_category("ArchCat", false);
    let rename_cat = seed.add_category("OldName", false);
    let groceries = cat_id(&seed, "Groceries");
    let loan_del = seed.add_account("Del Loan", AccountCategory::Loan);
    let loan_arch = seed.add_account("Arch Loan", AccountCategory::Loan);
    seed.upsert_snapshot(d(2026, 11, 1), "", vec![crate::model::Balance { account: loan_arch, amount: Money::from_units(4_000), by: Default::default() }]);
    let existing_bill = seed.add_bill(BillInput { date: d(2026, 11, 10), category: groceries, amount: cents(3100), payee: "Existing".into(), note: String::new(), tags: vec!["trip".into(), "Holiday".into()], debt: None, splits: Vec::new() });
    let existing_rec = seed.add_receipt(ReceiptInput { date: d(2026, 11, 12), amount: cents(50000), source: "Bonus".into(), note: String::new() });
    let (sched_id, _) = seed.create_income_schedule(
        ScheduleInput { source: "Pay".into(), amount: cents(200000), cadence: Cadence::Monthly { last_day: false }, first_date: d(2026, 11, 25), end_date: None, pay_link: None },
        today,
        false,
        false,
    );
    let chk = seed.add_source_account("Checking", SourceKind::Checking, None, None);
    folder::create(&dir.0, "Home", &seed).unwrap();

    let mut app = open_app(&dir, "Home", today, Vault::memory());
    let rows = vec![
        sample_row(2, d(2026, 11, 10), "A", "A", 1200),
        sample_row(3, d(2026, 11, 10), "B", "B", 1300),
        sample_row(4, d(2026, 11, 10), "C", "C", 1400),
        sample_row(5, d(2026, 11, 10), "D", "D", 1500),
        sample_row(6, d(2026, 11, 10), "Existing", "EXISTING", 3100),
        ParsedRow { line: 7, date: d(2026, 11, 12), payee: "Bonus".into(), original_description: "BONUS".into(), amount: cents(-50000), bank_category: None, statement_kind: StatementKind::Deposit },
        ParsedRow { line: 8, date: d(2026, 11, 20), payee: "Pay".into(), original_description: "PAY".into(), amount: cents(-200000), bank_category: None, statement_kind: StatementKind::Deposit },
    ];
    app.start_or_add_import_draft(vec![FileInput { name: "chk.csv".into(), source_account: chk, rows, errors: vec![] }]).unwrap();
    let r: Vec<_> = app.import_draft().unwrap().rows.iter().map(|x| x.id).collect();
    app.step_import_draft(ReviewAction::SetCategory { row: r[0], category: temp_cat, remember_rule: false }).unwrap();
    app.step_import_draft(ReviewAction::SetCategory { row: r[1], category: arch_cat, remember_rule: false }).unwrap();
    app.step_import_draft(ReviewAction::SetCategory { row: r[2], category: rename_cat, remember_rule: false }).unwrap();
    app.step_import_draft(ReviewAction::SetDebt { row: r[2], debt: Some(loan_del) }).unwrap();
    app.step_import_draft(ReviewAction::SetCategory { row: r[3], category: groceries, remember_rule: false }).unwrap();
    app.step_import_draft(ReviewAction::SetDebt { row: r[3], debt: Some(loan_arch) }).unwrap();
    app.step_import_draft(ReviewAction::SetTags { rows: vec![r[3]], tags: vec!["trip".into(), "draft-only".into()] }).unwrap();
    app.step_import_draft(ReviewAction::UseExistingBill { row: r[4], bill: existing_bill }).unwrap();
    app.step_import_draft(ReviewAction::UseExistingReceipt { row: r[5], receipt: existing_rec }).unwrap();
    app.step_import_draft(ReviewAction::UseScheduledIncome { row: r[6], schedule: sched_id, nominal: d(2026, 11, 25) }).unwrap();

    // Tags list and "bills using this tag" must NOT count the draft's tags.
    assert!(app.data.tags().iter().all(|t| t.name != "draft-only"));
    assert_eq!(app.data.tag_total("trip", Scope::All).bills, 1);

    // Mutate book under the open draft: rename/merge/delete tags, delete/archive/rename categories,
    // delete/archive debt accounts, edit bill, delete receipt, delete schedule.
    app.edit(|data| {
        assert_eq!(data.rename_tag("trip", "holiday"), 1); // merges into existing "Holiday" on bill AND draft
        assert_eq!(data.delete_tag("draft-only"), 0); // removes from draft without counting as a bill
        assert!(data.delete_category(temp_cat));
        assert!(data.set_category_archived(arch_cat, true));
        assert!(data.update_category(rename_cat, "RenamedCat", false));
        assert!(!data.delete_account(loan_del)); // deleted (no history)
        assert!(data.delete_account(loan_arch)); // archived (has history)
        assert!(data.update_bill(existing_bill, BillInput { date: d(2026, 11, 10), category: groceries, amount: cents(9900), payee: "Existing".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() }));
        assert!(data.delete_receipt(existing_rec));
        data.income_schedules.retain(|s| s.id != sched_id);
    });

    // Save, reload, normalize: normalize must NEVER drop the person's draft decisions over dangling links.
    app.flush();
    let loaded = saved(&dir.0, "Home");
    assert_eq!(loaded.import.draft.as_ref().unwrap().rows.len(), 7);
    assert_eq!(loaded.import.draft.as_ref().unwrap().rows[3].decision.tags, vec!["Holiday"]);

    // Posting rechecks, applies NOTHING, and returns every affected row to To review with reasons.
    let bills_before = app.data.bills.len();
    let receipts_before = app.data.receipts.len();
    let confirmed = app.import_post_confirmation().unwrap();
    let PostResult::NeedsReview(recheck) = app.post_import_draft(&confirmed).unwrap() else {
        panic!("expected NeedsReview after dangling mutations");
    };
    assert_eq!(app.data.bills.len(), bills_before);
    assert_eq!(app.data.receipts.len(), receipts_before);
    assert_eq!(recheck.to_review, 7);
    assert!(!recheck.changes.is_empty());
    let reasons: Vec<_> = recheck.invalidated.iter().map(|(_, why)| *why).collect();
    for expected in [
        InvalidationReason::CategoryDeleted,
        InvalidationReason::CategoryArchived,
        InvalidationReason::DebtDeleted,
        InvalidationReason::DebtIneligible,
        InvalidationReason::MatchedBillChanged,
        InvalidationReason::MatchedReceiptDeleted,
        InvalidationReason::MatchedScheduleGone,
    ] {
        assert!(reasons.contains(&expected), "missing {expected:?} in {reasons:?}");
    }
    assert!(matches!(app.import_draft().unwrap().row(r[0]).unwrap().state, RowState::ToReview { changed: Some(InvalidationReason::CategoryDeleted), .. }));
}

#[test]
fn copies_export_backup_and_import_money_file_carry_all_import_data() {
    let today = d(2026, 11, 20);
    let dir = TempDir::new("import-copies");
    let mut seed = Data::new_file();
    let acct = seed.add_source_account("Card", SourceKind::CreditCard, Some("4821".into()), Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)));
    let groceries = cat_id(&seed, "Groceries");
    let sig = layout_signature(&["Date".into(), "Description".into(), "Amount".into()]);
    let mapped = seed.add_source_account("Harbor", SourceKind::Checking, None, Some(AccountLayout::Mapped {
        signature: sig,
        mapping: ColumnMapping {
            date: 0,
            description: 1,
            amount: AmountColumns::Signed { column: 2, sign: AmountSign::NegativeIsOut },
            date_order: DateOrder::MonthDayYear,
            category: None,
        },
    }));
    seed.upsert_merchant_rule("lantern mkt", "Lantern Mkt", groceries);
    seed.start_or_add_import_draft(vec![FileInput {
        name: "card.csv".into(),
        source_account: acct,
        rows: vec![sample_row(2, d(2026, 11, 14), "Lantern Mkt", "LANTERN MKT #032", 4125)], errors: vec![] }], today);
    folder::create(&dir.0, "Home", &seed).unwrap();

    // 1. Export via store carries all import data.
    let store = Store::open(dir.0.clone(), trash_of(&dir.0));
    let exported = dir.0.join("Exported.json");
    store.run(Job::Export { book: "Home".into(), data: Box::new(seed.clone()), dest: exported.clone() });
    assert!(store.flush(std::time::Duration::from_secs(5)));
    let exp_data = folder::read(&exported).unwrap();
    assert_eq!(exp_data.import, seed.import);

    // 2. Backup copy made on save carries the pre-edit book's import data.
    let mut edited = seed.clone();
    edited.settings.currency_symbol = "£".into();
    store.save(book_path(&dir.0, "Home"), edited);
    assert!(store.flush(std::time::Duration::from_secs(5)));
    let backups = crate::backups::history::backups_dir(&dir.0).join("Home");
    let copy_path = std::fs::read_dir(&backups)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path().join("Home.json"))
        .find(|p| p.is_file())
        .expect("daily backup copy must exist");
    let backup_data = folder::read(&copy_path).unwrap();
    assert_eq!(backup_data.import, seed.import);

    // 3. Restoring / importing a Money file creates a new book carrying all import data.
    let (_, restored) = folder::import(&dir.0, "Restored", &copy_path).unwrap();
    assert_eq!(restored.import, seed.import);
    assert_eq!(restored.source_account(mapped).unwrap().layouts, seed.source_account(mapped).unwrap().layouts);
}
