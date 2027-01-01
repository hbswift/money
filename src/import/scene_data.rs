//! Fictional CSV import fixture data for scenes and UI tests (household book on Nov 20, 2026).
//!
//! All names, dates, account numbers and amounts are fictional (matching the design prototype).

use super::files::{PickerState, ReadCsvFile, ReadFileOutcome};
use crate::app::{App, Route};
use crate::model::csv_import::{
    AccountLayout, AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder,
    DetectedLayout, FileInput, HandledOutcome, HandledRow, ParsedRow, ReviewAction, RowIdentity,
    SourceAccountId, SourceKind, StatementKind, detect_layout_for_file, layout_signature, read_csv,
};
use crate::model::expenses::BillInput;
use crate::model::{BillId, CategoryId, Data, Date, Money, household};

pub fn day(m: u32, d: u32) -> Date {
    Date::new(2026, m, d).unwrap_or_else(|| panic!("date"))
}

pub fn cat(d: &Data, name: &str) -> CategoryId {
    d.categories
        .iter()
        .find(|c| c.name == name)
        .map(|c| c.id)
        .unwrap_or_else(|| panic!("category {name}"))
}

/// The household book seeded with the 4 fictional source accounts, 2 merchant rules, 1 previously
/// imported Bay Line fare, and the Nov 15 $55.00 Cedar Fiber bill.
pub fn worked_book() -> (Data, [SourceAccountId; 4], BillId) {
    let mut data = household::household();
    let groceries = cat(&data, "Groceries");
    let internet = cat(&data, "Internet");
    let subscriptions = cat(&data, "Subscriptions");

    let cedar = data.add_bill(BillInput {
        date: day(11, 15),
        category: internet,
        amount: Money::from_cents(5500),
        payee: "Cedar Fiber".into(),
        note: String::new(),
        tags: Vec::new(),
        debt: None, splits: Vec::new()
    });

    let cap_one_layout = AccountLayout::Mapped {
        signature: layout_signature(&["Transaction Date".into(), "Description".into(), "Type".into(), "Amount".into()]),
        mapping: ColumnMapping {
            date: 0,
            description: 1,
            amount: AmountColumns::Signed { column: 3, sign: AmountSign::NegativeIsOut },
            date_order: DateOrder::MonthDayYear,
            category: None,
        },
    };
    let chase = data.add_source_account("Chase card", SourceKind::CreditCard, Some("4821".into()), Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)));
    let amex = data.add_source_account("Amex card", SourceKind::CreditCard, Some("3102".into()), Some(AccountLayout::Builtin(BuiltinLayout::AmexCredit)));
    let checking = data.add_source_account("Checking", SourceKind::Checking, Some("0526".into()), Some(cap_one_layout.clone()));
    let savings = data.add_source_account("Savings", SourceKind::Savings, Some("0874".into()), Some(cap_one_layout));

    data.upsert_merchant_rule("lantern market", "Lantern Market", groceries);
    data.upsert_merchant_rule("cloud storage", "Cloud Storage", subscriptions);
    data.import.handled.push(HandledRow::new(
        RowIdentity {
            source_account: chase,
            date: day(11, 8),
            amount: Money::from_cents(1800),
            description: "BAY LINE FARE".into(),
        },
        HandledOutcome::Bill(BillId(99_999)),
        day(11, 10),
    ));
    (data, [chase, amex, checking, savings], cedar)
}

/// The 4-file 13-row worked example matching the designs: 4 Ready, 4 To review, 5 Skipped.
pub fn worked_inputs(accts: [SourceAccountId; 4]) -> Vec<FileInput> {
    let [chase, amex, checking, savings] = accts;
    let row = |line, m, d, payee: &str, raw: &str, cents, bank_cat: Option<&str>, kind| ParsedRow {
        line,
        date: day(m, d),
        payee: payee.into(),
        original_description: raw.into(),
        amount: Money::from_cents(cents),
        bank_category: bank_cat.map(str::to_owned),
        statement_kind: kind,
    };
    vec![
        FileInput {
            name: "Chase4821_Activity.csv".into(),
            source_account: chase,
            rows: vec![
                row(2, 11, 19, "Lantern Market", "LANTERN MKT #032", 6420, Some("Groceries"), StatementKind::Purchase),
                row(3, 11, 17, "Lantern Market", "LANTERN MKT #032 RETURN", -920, Some("Groceries"), StatementKind::Refund),
                row(4, 11, 15, "Card payment", "PAYMENT THANK YOU", -84000, None, StatementKind::CardPayment),
                row(5, 11, 14, "Bay Line", "BAY LINE FARE", 1800, Some("Transit"), StatementKind::Purchase),
                row(6, 11, 12, "East Pier Pharmacy", "EAST PIER PHARM #031", 820, Some("Drugstores"), StatementKind::Purchase),
                row(7, 11, 8, "Bay Line", "BAY LINE FARE", 1800, Some("Transit"), StatementKind::Purchase),
            ], errors: vec![] },
        FileInput {
            name: "Amex3102_Activity.csv".into(),
            source_account: amex,
            rows: vec![
                row(2, 11, 18, "East Pier Pharmacy", "EAST PIER PHARM #014", 1680, Some("Drugstores"), StatementKind::Purchase),
                row(3, 11, 9, "Cloud Storage", "CLOUD STORAGE MONTHLY", 299, Some("Digital services"), StatementKind::Purchase),
            ], errors: vec![] },
        FileInput {
            name: "360Checking0526.csv".into(),
            source_account: checking,
            rows: vec![
                row(2, 11, 16, "Cedar Fiber", "CEDAR FIBER WEB PAY", 5500, Some("Internet"), StatementKind::Purchase),
                row(3, 11, 15, "Card payment", "CHASE CARD AUTOPAY", 84000, None, StatementKind::CardPayment),
                row(4, 11, 15, "Northstar Studio", "NORTHSTAR STUDIO PAYROLL", -284281, None, StatementKind::Deposit),
                row(5, 11, 11, "Savings transfer", "TRANSFER TO SAVINGS", 30000, None, StatementKind::Transfer),
            ], errors: vec![] },
        FileInput {
            name: "360Savings0874.csv".into(),
            source_account: savings,
            rows: vec![row(2, 11, 11, "Savings transfer", "TRANSFER FROM CHECKING", -30000, None, StatementKind::Transfer)], errors: vec![] },
    ]
}

/// Builds an [`App`] on Expenses with the worked example draft loaded and ready for review.
pub fn worked_app(open_review: bool) -> (App, BillId) {
    let (mut data, accts, cedar) = worked_book();
    data.start_or_add_import_draft(worked_inputs(accts), day(11, 20));
    let mut app = App::scene(data, Route::Expenses);
    app.import.open = open_review;
    app.sync_import_selection();
    // Pre-select East Pier Pharmacy (Nov 18, $16.80) as in design `971536ec...png`.
    if let Some(id) = app
        .data
        .import
        .draft
        .as_ref()
        .and_then(|d| {
            d.rows
                .iter()
                .find(|r| d.parsed(r).is_some_and(|p| p.original_description == "EAST PIER PHARM #014"))
                .map(|r| r.id)
        })
    {
        app.select_import_row(id, true);
    }
    (app, cedar)
}

/// Resolves all 4 To-review rows in the worked example (7 entries + 6 skipped, $100.99 spending,
/// $2,842.81 income, 1 merchant rule).
pub fn resolve_worked(app: &mut App, cedar: BillId) {
    let health = cat(&app.data, "Health");
    let find = |a: &App, desc: &str| {
        a.data.import.draft.as_ref().unwrap().rows.iter()
            .find(|r| a.data.import.draft.as_ref().unwrap().parsed(r).is_some_and(|p| p.original_description == desc))
            .map(|r| r.id)
            .unwrap()
    };
    let rx = find(app, "EAST PIER PHARM #014");
    let net = find(app, "CEDAR FIBER WEB PAY");
    let pay = find(app, "NORTHSTAR STUDIO PAYROLL");
    let filter = app.import.filter;
    let _ = app.step_import_draft(ReviewAction::ApplyCategoryToMerchant {
        row: rx,
        category: health,
        filter,
        remember_rule: true,
    });
    let _ = app.step_import_draft(ReviewAction::UseExistingBill { row: net, bill: cedar });
    let _ = app.step_import_draft(ReviewAction::ConfirmIncome { row: pay });
    app.sync_import_selection();
}

/// Fictional unfamiliar Juniper CSV bytes (matches design `0dd6bdd5...png`).
pub const JUNIPER_CSV: &[u8] = b"Posted,Purchased,Narrative,Merchant,Change\n\
11/20/2026,11/19/2026,PARKSIDE BOOKS #08,Parkside Books,-24.50\n\
11/18/2026,11/17/2026,WEST END CAFE 002,West End Cafe,-7.40\n";

/// Fictional unfamiliar CSV with ambiguous date values (`03/04/2026`) so Date order is asked.
pub const AMBIGUOUS_DATE_CSV: &[u8] = b"Date,Merchant,Amount\n\
03/04/2026,Harbor Coffee,-4.75\n\
05/06/2026,Pine & Row,-31.20\n";

/// Stages a single raw CSV buffer into `picker` for scenes (no disk I/O).
pub fn stage_bytes(picker: &mut PickerState, name: &str, bytes: &[u8], data: &Data, today: Date) -> u64 {
    let outcome = ReadFileOutcome {
        path: name.into(),
        file_name: name.into(),
        result: read_csv(bytes)
            .map(|table| {
                let detected = detect_layout_for_file(name, &table);
                ReadCsvFile { table, detected }
            })
            .map_err(super::files::CsvFileError::Read),
    };
    picker.stage_read_outcome(outcome, data, today)
}

pub fn stage_unfamiliar_juniper(picker: &mut PickerState, data: &Data, today: Date) -> u64 {
    let id = stage_bytes(picker, "Juniper3349.csv", JUNIPER_CSV, data, today);
    if let Some(f) = picker.files.iter_mut().find(|x| x.id == id) {
        f.included = false;
        f.detected = f.table.as_ref().map(|t| DetectedLayout::Unfamiliar { signature: layout_signature(&t.headers) });
    }
    id
}
