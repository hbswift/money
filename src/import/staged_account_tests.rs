//! Tests for Group A: single home for staged accounts and columns in the picker (items 1–6).

use std::fs;

use super::files::read_csv_files_job;
use super::scene_data::{day, stage_bytes};
use crate::app::App;
use crate::model::csv_import::{
    AccountLayout, AmountColumns, AmountSign, BuiltinLayout, ColumnMapping, DateOrder, FileInput,
    ParsedRow, SourceKind, StatementKind, layout_signature,
};
use crate::model::{Data, Money};
use crate::testutil::{TempDir, boxed_runtime, frames, node, store, type_text};

fn app_with(data: Data, dir: &TempDir) -> Box<rune::Runtime<App>> {
    let mut rt = boxed_runtime(App::new(data, Some(store(&dir.0)), day(11, 20)));
    rt.frame(0.0);
    rt
}

fn pick_files(rt: &mut rune::Runtime<App>, dir: &TempDir, from_review: bool, files: &[(&str, &str)]) {
    let mut paths = Vec::new();
    for (name, body) in files {
        let path = dir.0.join(name);
        fs::write(&path, body).unwrap();
        paths.push(path);
    }
    rt.update(move |s, _| s.open_csv_import(from_review));
    let outcomes = read_csv_files_job(paths);
    rt.update(move |s, _| {
        let epoch = s.books.epoch;
        s.import.picker.as_mut().unwrap().pending_read = Some((1, epoch));
        s.csv_files_read(1, epoch, outcomes);
    });
    frames(rt, 3);
}

fn juniper_mapped_book() -> Data {
    let mut data = Data::new_file();
    data.add_source_account(
        "Juniper",
        SourceKind::Checking,
        Some("4821".into()),
        Some(AccountLayout::Mapped {
            signature: layout_signature(&["Date".into(), "Description".into(), "Amount".into()]),
            mapping: ColumnMapping {
                date: 0,
                description: 1,
                category: None,
                date_order: DateOrder::MonthDayYear,
                amount: AmountColumns::Signed { column: 2, sign: AmountSign::NegativeIsOut },
            },
        }),
    );
    data
}

// Item 1: Choose Credit card and type a name for a new account, then Match columns: both are kept,
// nothing asks again, and one account is saved. Two overlapping files of that card make one
// account, and the shared row counts once.
#[test]
fn new_account_kind_and_name_survive_match_columns() {
    let dir = TempDir::new("group-a-item1a");
    let mut rt = app_with(Data::new_file(), &dir);
    let csv = "Transaction Date,Posted Date,Card No.,Description,Category,Debit,Credit\n\
        11/03/2026,11/04/2026,1,LANTERN MARKET,Groceries,45.10,\n\
        11/09/2026,11/09/2026,1,PINE ROW RETURN,Shopping,,12.35\n";
    pick_files(&mut rt, &dir, false, &[("transactions.csv", csv)]);
    let fid = rt.state.import.picker.as_ref().unwrap().files[0].id;
    rt.click(&format!("import/picker/kind-{fid}-trigger"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/kind-{fid}-option-card"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/new-name-{fid}"));
    frames(&mut rt, 2);
    type_text(&mut rt, "Venture ");
    frames(&mut rt, 2);

    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some());
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);

    assert!(rt.state.import.picker.is_none(), "must not ask again after Match columns");
    assert_eq!(rt.state.data.import.source_accounts.len(), 1);
    let acct = &rt.state.data.import.source_accounts[0];
    assert_eq!(acct.kind, SourceKind::CreditCard);
    assert!(acct.name.contains("Venture"), "typed name must be kept, got {:?}", acct.name);
    let draft = rt.state.import_draft().expect("review open");
    assert!(!draft.rows[1].is_income_row(), "credit card inflow must be refund, not income");
}

#[test]
fn overlapping_files_of_new_credit_card_share_one_account_and_count_shared_row_once() {
    let dir = TempDir::new("group-a-item1b");
    let mut rt = app_with(Data::new_file(), &dir);
    let hdr = "Transaction Date,Posted Date,Card No.,Description,Category,Debit,Credit\n";
    let a = format!(
        "{hdr}11/03/2026,11/04/2026,1,LANTERN MARKET,Groceries,45.10,\n\
         11/09/2026,11/09/2026,1,PINE ROW,Groceries,12.35,\n"
    );
    let b = format!(
        "{hdr}11/09/2026,11/09/2026,1,PINE ROW,Groceries,12.35,\n\
         11/12/2026,11/12/2026,1,QUILL FUEL,Groceries,7.15,\n"
    );
    pick_files(&mut rt, &dir, false, &[("transactions.csv", &a), ("transactions-more.csv", &b)]);
    let aid0 = rt.state.import.picker.as_ref().unwrap().files[0].id;
    let bid = rt.state.import.picker.as_ref().unwrap().files[1].id;
    rt.click(&format!("import/picker/row-{aid0}"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/kind-{aid0}-trigger"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/kind-{aid0}-option-card"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/row-{bid}"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/confirm-{bid}"));
    frames(&mut rt, 2);

    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some());
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);

    assert!(rt.state.import.picker.is_none(), "review should open directly with both files confirmed");
    assert_eq!(rt.state.data.import.source_accounts.len(), 1);
    assert_eq!(rt.state.data.import.source_accounts[0].kind, SourceKind::CreditCard);
    let draft = rt.state.import_draft().expect("draft");
    assert_eq!(draft.rows.len(), 3, "shared row must count once");
    assert_eq!(draft.overlapping_rows_collapsed, 1);
}

// Item 2: Two digitless files with the same headings from different banks, opposite signs:
// mapping the first moves only it (to an existing account by its rows). The second still asks
// about its account and its columns. Review never opens by itself on an unconfirmed file.
#[test]
fn two_digitless_same_heading_opposite_sign_files_only_first_moves_and_second_still_asks() {
    let dir = TempDir::new("group-a-item2a");
    let mut data = Data::new_file();
    let existing = data.add_source_account("Harbor", SourceKind::Checking, None, None);
    let seed = ParsedRow {
        line: 2,
        date: day(11, 19),
        payee: "Lantern Market".into(),
        original_description: "LANTERN MARKET".into(),
        amount: Money::from_cents(4510),
        bank_category: None,
        statement_kind: StatementKind::Purchase,
    };
    data.start_or_add_import_draft(
        vec![FileInput { name: "old.csv".into(), source_account: existing, rows: vec![seed], errors: vec![] }],
        day(11, 20),
    );
    let mut rt = app_with(data, &dir);
    let bank_a = "Date,Description,Amount\n11/19/2026,LANTERN MARKET,-45.10\n11/18/2026,PINE ROW,-12.35\n";
    let bank_b = "Date,Description,Amount\n11/17/2026,QUILL FUEL,31.40\n";
    pick_files(&mut rt, &dir, true, &[("bank_a_checking.csv", bank_a), ("bank_b_card.csv", bank_b)]);

    // Map bank_a (first new file): its rows match existing `Harbor`.
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some());
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);

    // Review must NOT open while bank_b is unconfirmed, and bank_b must still ask for its account and columns.
    let picker = rt.state.import.picker.as_ref().expect("picker must stay open for unconfirmed second file");
    let fa = picker.files.iter().find(|f| f.file_name == "bank_a_checking.csv").unwrap();
    let fb = picker.files.iter().find(|f| f.file_name == "bank_b_card.csv").unwrap();
    assert!(!fa.needs_account_confirmation(), "bank_a matched Harbor by rows");
    assert!(fb.needs_account_confirmation(), "bank_b must still ask about its account");
    assert!(fb.parse_result.is_none(), "bank_b must not inherit bank_a's columns");
    assert_ne!(fa.account, fb.account, "only bank_a should move to Harbor");

    // Confirm bank_b as its own credit card account and map it with its opposite (PositiveIsOut) sign.
    let fid_b = fb.id;
    rt.click(&format!("import/picker/row-{fid_b}"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/confirm-{fid_b}"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some(), "bank_b must open Match columns for its own columns");
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);

    assert!(rt.state.import.picker.is_none());
    let draft = rt.state.import_draft().unwrap();
    assert_eq!(rt.state.data.import.source_accounts.len(), 2);
    let b_row = draft.rows.iter().find(|r| draft.parsed(r).unwrap().original_description == "QUILL FUEL").unwrap();
    assert_eq!(draft.parsed(b_row).unwrap().amount.cents(), 3140);
    assert_ne!(b_row.source_account, existing);
}

#[test]
fn split_digitless_same_heading_opposite_sign_files_keep_separate_accounts_and_signs() {
    let dir = TempDir::new("group-a-item2b");
    let mut rt = app_with(Data::new_file(), &dir);
    let csv = "Date,Description,Amount\n11/19/2026,PINE ROW,-13.21\n";
    pick_files(&mut rt, &dir, false, &[("Juniper_checking.csv", csv), ("Harbor_card.csv", &csv.replace("-13.21", "13.21"))]);
    rt.click("import/picker/row-2");
    frames(&mut rt, 2);
    rt.click("import/picker/account-2-trigger");
    frames(&mut rt, 2);
    rt.click("import/picker/account-2-option-create-new");
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 2);
    rt.click("import/mapping/submit");
    frames(&mut rt, 2);
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.picker.is_none(), "both accounts were confirmed and mapped");
    let d = rt.state.import_draft().unwrap();
    assert_eq!(d.rows.len(), 2);
    assert_ne!(d.rows[0].source_account, d.rows[1].source_account);
    assert_eq!(d.files[0].rows[0].amount.cents(), 1321);
    assert_eq!(d.files[1].rows[0].amount.cents(), 1321);
}

// Item 3: Change columns, then add another file of that account (or reassign one to it):
// the new columns are used for all of them.
#[test]
fn changed_columns_apply_to_added_and_reassigned_files_of_same_account() {
    let dir = TempDir::new("group-a-item3");
    let mut rt = app_with(juniper_mapped_book(), &dir);
    let acct_id = rt.state.data.import.source_accounts[0].id;
    let csv = "Date,Description,Amount\n11/19/2026,LANTERN,45.10\n";
    let extra = "Date,Description,Amount\n11/18/2026,PINE ROW,12.50\n";
    pick_files(&mut rt, &dir, false, &[("juniper4821.csv", csv)]);

    rt.click("import/picker/change-columns-1");
    frames(&mut rt, 3);
    rt.update(|s, _| s.import.mapping.as_mut().unwrap().amount_sign = AmountSign::PositiveIsOut);
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);

    // Add a second file of the same account AND a digitless file reassigned to it.
    rt.update(move |s, _| {
        let p = s.import.picker.as_mut().unwrap();
        stage_bytes(p, "juniper4821 (1).csv", csv.as_bytes(), &s.data, s.today);
        stage_bytes(p, "extra.csv", extra.as_bytes(), &s.data, s.today);
    });
    frames(&mut rt, 2);
    let extra_id = rt.state.import.picker.as_ref().unwrap().files[2].id;
    rt.click(&format!("import/picker/row-{extra_id}"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/account-{extra_id}-trigger"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/account-{extra_id}-option-acct-{}", acct_id.0));
    frames(&mut rt, 2);

    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let d = rt.state.import_draft().expect("review open");
    assert_eq!(d.rows.len(), 2, "overlapping LANTERN row counted once across first two files");
    assert!(d.rows.iter().all(|r| d.parsed(r).unwrap().amount.is_positive()), "all files must use new PositiveIsOut sign");
}

// Item 4: An unfamiliar layout whose kind isn't known never matches an account by digits alone:
// Juniper4821.csv with a payroll deposit must ask before it goes on the Chase card ending 4821.
#[test]
fn unfamiliar_unknown_kind_file_asks_instead_of_auto_matching_by_digits() {
    let dir = TempDir::new("group-a-item4");
    let mut data = Data::new_file();
    let chase = data.add_source_account(
        "Chase",
        SourceKind::CreditCard,
        Some("4821".into()),
        Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)),
    );
    let mut rt = app_with(data, &dir);
    pick_files(
        &mut rt,
        &dir,
        false,
        &[("Juniper4821.csv", "Date,Description,Debit,Credit\n11/19/2026,PINE ROW PAYROLL,,1432.31\n")],
    );
    assert!(
        rt.state.import.picker.as_ref().unwrap().files[0].needs_account_confirmation(),
        "must ask before matching unknown-kind unfamiliar file by digits alone"
    );
    rt.click("import/picker/submit");
    frames(&mut rt, 2);
    if rt.state.import.mapping.is_some() {
        rt.click("import/mapping/submit");
        frames(&mut rt, 3);
    }
    if let Some(dr) = rt.state.import_draft() {
        assert_ne!(dr.rows[0].source_account, chase, "must not auto-land on Chase card 4821");
    } else {
        assert!(rt.state.import.picker.is_some(), "picker stays open asking to confirm");
    }
}

// Item 5: A small Amex file with none of Amex's marks, mapped onto the Amex account, leaves the
// built-in layout in place, and next month's normal file still finds that account. With an Amex
// account in the book, a file with Amex's exact headings asks rather than making a confirmed new account.
#[test]
fn quiet_amex_file_asks_and_mapping_keeps_builtin_layout_for_next_month() {
    let dir = TempDir::new("group-a-item5");
    let mut data = Data::new_file();
    let amex = data.add_source_account(
        "Amex card",
        SourceKind::CreditCard,
        None,
        Some(AccountLayout::Builtin(BuiltinLayout::AmexCredit)),
    );
    let mut rt = app_with(data, &dir);
    let quiet = "Date,Description,Amount\n11/03/2026,LANTERN ONLINE,4.10\n";
    pick_files(&mut rt, &dir, false, &[("activity.csv", quiet)]);
    {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert!(
            p.files[0].needs_account_confirmation(),
            "quiet file with Amex headings must ask rather than creating a confirmed new account"
        );
    }
    let fid = rt.state.import.picker.as_ref().unwrap().files[0].id;
    rt.click(&format!("import/picker/confirm-{fid}"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_none(), "confirmed Amex account reads Amex headings without Match columns");
    assert_eq!(rt.state.import_draft().unwrap().rows[0].source_account, amex);
    rt.update(|s, _| {
        let _ = s.discard_import_draft();
    });
    frames(&mut rt, 2);

    // Next month's normal Amex file (with Amex fixed-width marks) still finds Amex card without Match columns.
    let normal = "Date,Description,Amount\n11/15/2026,PINE & ROW          PORTLAND            OR,24.50\n";
    pick_files(&mut rt, &dir, false, &[("activity_nov.csv", normal)]);
    let p = rt.state.import.picker.as_ref().unwrap();
    assert!(p.files[0].needs_account_confirmation());
    assert!(p.files[0].parse_result.is_some(), "built-in Amex layout must still be in place");
    let fid2 = p.files[0].id;
    rt.click(&format!("import/picker/confirm-{fid2}"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_none());
    assert_eq!(rt.state.import_draft().unwrap().rows[0].source_account, amex);
}

// Item 6: Saved columns whose date order the file contradicts. With month first saved and
// 19/11/2026 and 03/11/2026 in the file, don't use the saved one: open Match columns with the
// date order shown and the file's own order chosen.
#[test]
fn contradicted_saved_date_order_opens_match_columns_with_files_order_shown() {
    let dir = TempDir::new("group-a-item6");
    let mut rt = app_with(juniper_mapped_book(), &dir);
    let csv = "Date,Description,Amount\n19/11/2026,LANTERN,-45.10\n03/11/2026,PINE ROW,-13.21\n";
    pick_files(&mut rt, &dir, false, &[("juniper4821.csv", csv)]);

    assert!(
        rt.state.import.picker.as_ref().unwrap().files[0].parse_result.is_none(),
        "must not parse with a contradicted saved date order"
    );
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let m = rt.state.import.mapping.as_ref().expect("Match columns must open");
    assert!(m.date_order_ambiguous, "date order control must be shown");
    assert_eq!(m.date_order, DateOrder::DayMonthYear, "file's own date order must be chosen");
    let tree = rt.accessibility_json();
    assert!(node(&tree, "import/mapping/date-order-trigger").is_some());

    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    let draft = rt.state.import_draft().expect("review open");
    assert_eq!(draft.row_error_count(), 0);
    assert_eq!(draft.parsed(&draft.rows[0]).unwrap().date, day(11, 19));
    assert_eq!(draft.parsed(&draft.rows[1]).unwrap().date, day(11, 3));
}
