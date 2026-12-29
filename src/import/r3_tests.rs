//! Round-3 picker, Amex recognition, account confirmation, date-order, and sign tests (items 1–5, 8, 12).

use std::fs;

use super::files::read_csv_files_job;
use super::scene_data::day;
use crate::app::App;
use crate::model::csv_import::{
    AccountLayout, AmountColumns, AmountSign, ColumnMapping, DateOrder, SourceKind,
    layout_signature, read_csv, suggest_mapping,
};
use crate::model::Data;
use crate::testutil::{TempDir, boxed_runtime, frames, node, store};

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

// Item 1: Generic 42-char description does not flip signs, and assigning an Amex-marked file to
// a non-Amex account with its own columns uses that account's columns.
#[test]
fn generic_42_char_text_and_non_amex_account_columns_preserve_signs() {
    let dir = TempDir::new("r3-item1");
    let mut rt = app_with(juniper_mapped_book(), &dir);
    let acct = rt.state.data.import.source_accounts[0].id;
    let a = "Date,Description,Amount\n\
        11/19/2026,DEBIT CARD PURCHASE PINE & ROW PORTLAND OR,-41.21\n\
        11/18/2026,LANTERN MARKET,-14.25\n";
    pick_files(&mut rt, &dir, false, &[("JuniperChecking4821.csv", a)]);
    rt.click("import/picker/account-1-trigger");
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/account-1-option-acct-{}", acct.0));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let dr = rt.state.import_draft().expect("review open");
    assert_eq!(dr.files[0].source_account, acct);
    assert_eq!(dr.files[0].rows[0].amount.cents(), 4121);
    rt.update(|s, _| {
        let _ = s.discard_import_draft();
    });
    frames(&mut rt, 2);

    // Even when a file has real Amex marks on every row, assigning it to Juniper (non-Amex with
    // its own Date,Description,Amount columns) uses Juniper's columns.
    let marked = "Date,Description,Amount\n\
        11/19/2026,PINE & ROW          PORTLAND            OR,-41.21\n\
        11/18/2026,LANTERN MARKET  OR,-14.25\n";
    pick_files(&mut rt, &dir, false, &[("JuniperChecking4821.csv", marked)]);
    rt.click("import/picker/account-1-trigger");
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/account-1-option-acct-{}", acct.0));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let dr = rt.state.import_draft().expect("review open");
    assert_eq!(dr.files[0].rows[0].amount.cents(), 4121, "must use Juniper's negative-is-out columns");
    assert_eq!(dr.files[0].rows[1].amount.cents(), 1425);
}

// Item 2: A quiet first Amex file (unfamiliar) followed by a normal Amex file matches the same
// account and asks instead of making two confirmed accounts and double-counting shared rows.
#[test]
fn quiet_amex_then_normal_amex_matches_same_account_and_asks() {
    let dir = TempDir::new("r3-item2");
    let mut rt = app_with(Data::new_file(), &dir);
    let quiet = "Date,Description,Amount\n11/03/2026,LANTERN ONLINE,41.21\n";
    let normal = format!(
        "{quiet}11/05/2026,MOBILE PAYMENT - THANK YOU,-172.13\n\
         11/06/2026,PINE & ROW          EAST FENWICK        NY,24.50\n"
    );
    pick_files(&mut rt, &dir, false, &[("card.csv", quiet), ("card (1).csv", &normal)]);
    {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert_eq!(p.files[0].account, p.files[1].account, "must suggest the same staged account");
        assert!(p.files[1].needs_account_confirmation(), "cross-matched Amex file must ask");
    }
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some());
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import_draft().is_none(), "must not enter review while second file is unconfirmed");
    let fid2 = rt.state.import.picker.as_ref().unwrap().files[1].id;
    rt.click(&format!("import/picker/row-{fid2}"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/confirm-{fid2}"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let d = rt.state.import_draft().expect("review open after confirmation");
    assert_eq!(rt.state.data.import.source_accounts.len(), 1, "one account saved");
    assert_eq!(d.rows.len(), 3, "shared purchase counted once");
    assert_eq!(d.overlapping_rows_collapsed, 1);
}

#[test]
fn saved_mapped_card_with_amex_headings_matches_normal_amex_and_asks() {
    let dir = TempDir::new("r3-item2-saved");
    let mut data = Data::new_file();
    let card = data.add_source_account(
        "Amex card",
        SourceKind::CreditCard,
        None,
        Some(AccountLayout::Mapped {
            signature: layout_signature(&["Date".into(), "Description".into(), "Amount".into()]),
            mapping: ColumnMapping {
                date: 0,
                description: 1,
                category: None,
                date_order: DateOrder::MonthDayYear,
                amount: AmountColumns::Signed { column: 2, sign: AmountSign::PositiveIsOut },
            },
        }),
    );
    let mut rt = app_with(data, &dir);
    let normal = "Date,Description,Amount\n\
        11/05/2026,MOBILE PAYMENT - THANK YOU,-172.13\n\
        11/06/2026,PINE & ROW          EAST FENWICK        NY,24.50\n";
    pick_files(&mut rt, &dir, false, &[("activity.csv", normal)]);
    let p = rt.state.import.picker.as_ref().unwrap();
    assert_eq!(p.file_existing_account_id(&p.files[0]), Some(card));
    assert!(p.files[0].needs_account_confirmation());
}

// Item 3 (end-to-end): $100 Venmo debit + unrelated $100 card payment 1 day apart never pair.
#[test]
fn venmo_debit_and_unrelated_card_payment_never_pair_as_transfer() {
    let dir = TempDir::new("r3-item3");
    let mut rt = app_with(Data::new_file(), &dir);
    let a = "Details,Posting Date,Description,Amount,Type,Balance,Check or Slip #\n\
        DEBIT,11/19/2026,VENMO*PINE,-87.65,ACH_DEBIT,153.42,,\n";
    let b = "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
        11/18/2026,11/18/2026,PAYMENT THANK YOU,,Payment,87.65,\n";
    pick_files(&mut rt, &dir, false, &[("Chase1482.csv", a), ("Chase4821.csv", b)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let dr = rt.state.import_draft().unwrap();
    assert_eq!(dr.counts(None).to_review, 1, "{:?}", dr.rows);
}

// Item 4: When neither layout nor filename gives the account kind, ask with kind control in view.
#[test]
fn guessed_account_kind_asks_with_kind_control_in_view() {
    let dir = TempDir::new("r3-item4");
    let mut rt = app_with(Data::new_file(), &dir);
    let unfamiliar = "Date,Description,Amount\n11/19/2026,LANTERN MARKET,-41.21\n";
    pick_files(&mut rt, &dir, false, &[("statement.csv", unfamiliar)]);
    let p = rt.state.import.picker.as_ref().unwrap();
    assert!(p.files[0].needs_account_confirmation(), "guessed kind must ask for confirmation");
    let fid = p.files[0].id;
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("import/picker/kind-{fid}-trigger")).is_some(), "kind control must be in view");
    assert!(node(&tree, &format!("import/picker/confirm-{fid}")).is_some(), "confirm button must be shown");

    let chase = "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n\
        11/18/2026,11/18/2026,PINE ROW,Groceries,Sale,-73.17,\n";
    pick_files(&mut rt, &dir, false, &[("Chase4821.csv", chase), ("360Checking0526.csv", unfamiliar)]);
    let p = rt.state.import.picker.as_ref().unwrap();
    assert!(!p.files[0].needs_account_confirmation(), "Chase card must not ask");
    assert!(!p.files[1].needs_account_confirmation(), "360Checking0526.csv must not ask");
}

// Item 5: Change columns is offered only once the account is confirmed.
#[test]
fn change_columns_is_hidden_until_suggested_account_is_confirmed() {
    let dir = TempDir::new("r3-item5");
    let mut rt = app_with(juniper_mapped_book(), &dir);
    let other = "Date,Description,Amount\n11/19/2026,CEDAR BOOKS,20.10\n";
    pick_files(&mut rt, &dir, false, &[("other.csv", other)]);
    let fid = rt.state.import.picker.as_ref().unwrap().files[0].id;
    assert!(rt.state.import.picker.as_ref().unwrap().files[0].needs_account_confirmation());
    let tree = rt.accessibility_json();
    assert!(
        node(&tree, &format!("import/picker/change-columns-{fid}")).is_none(),
        "Change columns must not be offered before account confirmation"
    );
    rt.update(move |s, _| s.open_column_mapping(fid, true));
    assert!(rt.state.import.mapping.is_none(), "must refuse Change columns while unconfirmed");

    rt.click(&format!("import/picker/confirm-{fid}"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(node(&tree, &format!("import/picker/change-columns-{fid}")).is_some());
}

// Item 8: Two files of one account with different date orders do not loop Match columns, and the
// account's saved columns keep their original date order.
#[test]
fn two_files_with_different_date_orders_on_one_account_do_not_loop() {
    let dir = TempDir::new("r3-item8");
    let mut rt = app_with(juniper_mapped_book(), &dir);
    let a = "Date,Description,Amount\n11/19/2026,LANTERN ONLINE,-41.21\n";
    let b = "Date,Description,Amount\n18/11/2026,PINE ROW,-13.21\n";
    pick_files(&mut rt, &dir, false, &[("juniper4821.csv", a), ("juniper4821 (1).csv", b)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some(), "contradicted file opens Match columns once");
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_none(), "must not bounce back into Match columns");
    let draft = rt.state.import_draft().expect("review open");
    assert_eq!(draft.row_error_count(), 0);
    assert_eq!(draft.parsed(&draft.rows[0]).unwrap().date, day(11, 19));
    assert_eq!(draft.parsed(&draft.rows[1]).unwrap().date, day(11, 18));
    let saved_map = rt.state.data.import.source_accounts[0]
        .mapping_for(&layout_signature(&["Date".into(), "Description".into(), "Amount".into()]))
        .unwrap();
    assert_eq!(saved_map.date_order, DateOrder::MonthDayYear);
}

// Item 12: Match columns starts with Charges are negative for checking and savings.
#[test]
fn match_columns_starts_negative_is_out_for_checking_and_savings() {
    let savings_csv = "Date,Description,Amount\n\
        11/01/2026,INTEREST CREDIT,12.50\n\
        11/10/2026,TRANSFER FROM CHECKING,318.00\n\
        11/15/2026,TRANSFER FROM CHECKING,318.00\n";
    let table = read_csv(savings_csv.as_bytes()).unwrap();
    assert_eq!(
        suggest_mapping(&table, "$", Some(SourceKind::Savings)).amount,
        Some(AmountColumns::Signed { column: 2, sign: AmountSign::NegativeIsOut })
    );
    assert_eq!(
        suggest_mapping(&table, "$", Some(SourceKind::Checking)).amount,
        Some(AmountColumns::Signed { column: 2, sign: AmountSign::NegativeIsOut })
    );
    assert_eq!(
        suggest_mapping(&table, "$", Some(SourceKind::CreditCard)).amount,
        Some(AmountColumns::Signed { column: 2, sign: AmountSign::PositiveIsOut })
    );

    let dir = TempDir::new("r3-item12");
    let mut rt = app_with(Data::new_file(), &dir);
    pick_files(&mut rt, &dir, false, &[("360Savings0874.csv", savings_csv)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import.mapping.as_ref().unwrap().amount_sign, AmountSign::NegativeIsOut);
}
