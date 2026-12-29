//! Tests for CSV import source-account layout persistence, matching evidence order,
//! re-suggestion after Match columns, and overlap disclosure (Group A).

use std::fs;

use super::files::{PickerState, read_csv_files_job};
use super::scene_data::{cat, day, stage_bytes};
use crate::app::App;
use crate::model::csv_import::{
    AccountLayout, BuiltinLayout, FileInput, ParsedRow, PostResult, ReviewAction, SourceKind,
    StatementKind,
};
use crate::model::{Data, Money};
use crate::testutil::{TempDir, boxed_runtime, frames, node, shows_text, store};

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

#[test]
fn two_different_unfamiliar_banks_get_separate_pending_accounts() {
    let data = Data::new_file();
    let mut picker = PickerState::default();
    stage_bytes(
        &mut picker,
        "harbor_checking.csv",
        b"Posted,Merchant,Debit,Credit\n11/18/2026,LANTERN MARKET,45.10,\n",
        &data,
        day(11, 20),
    );
    stage_bytes(
        &mut picker,
        "juniper_card.csv",
        b"When,Payee,Amount\n11/18/2026,PINE ROW,-45.10\n",
        &data,
        day(11, 20),
    );
    assert_eq!(picker.accounts.len(), 2);
    assert_ne!(picker.files[0].account, picker.files[1].account);
    assert!(!picker.files[0].needs_account_confirmation());
    assert!(!picker.files[1].needs_account_confirmation());
}

#[test]
fn monthly_mapped_files_reuse_account_and_overlapping_ytd_posts_nothing_twice() {
    let dir = TempDir::new("acct-monthly-mapped");
    let mut rt = app_with(Data::new_file(), &dir);
    let hdr = "Transaction Date,Description,Debit,Credit\n";
    let sep = "09/03/2026,LANTERN MARKET,45.10,\n09/09/2026,PINE ROW,12.35,\n09/20/2026,QUILL FUEL,31.40,\n";
    let oct = "10/03/2026,LANTERN MARKET,47.10,\n10/09/2026,PINE ROW,13.35,\n";
    let groceries = cat(&rt.state.data, "Groceries");

    // 1. September: new unfamiliar bank -> confirm kind -> Match columns -> 3 bills.
    pick_files(&mut rt, &dir, false, &[("2026-09-30_transaction_download.csv", &format!("{hdr}{sep}"))]);
    let fid0 = rt.state.import.picker.as_ref().unwrap().files[0].id;
    rt.click(&format!("import/picker/confirm-{fid0}"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some());
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    let ids: Vec<_> = rt.state.import_draft().unwrap().rows.iter().map(|r| r.id).collect();
    for id in ids {
        rt.state
            .step_import_draft(ReviewAction::SetCategory { row: id, category: groceries, remember_rule: false })
            .unwrap();
    }
    let confirmed = rt.state.import_post_confirmation().unwrap();
    assert!(matches!(rt.state.post_import_draft(&confirmed), Ok(PostResult::Posted(_))));
    assert_eq!(rt.state.data.bills.len(), 3);
    assert_eq!(rt.state.data.import.source_accounts.len(), 1);
    let acct_id = rt.state.data.import.source_accounts[0].id;

    // 2. October: same layout, no digits, no overlap -> suggests acct_id asking for confirmation, uses its mapping.
    pick_files(&mut rt, &dir, false, &[("2026-10-31_transaction_download.csv", &format!("{hdr}{oct}"))]);
    {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert_eq!(p.file_existing_account_id(&p.files[0]), Some(acct_id));
        assert!(p.files[0].needs_account_confirmation());
    }
    let fid = rt.state.import.picker.as_ref().unwrap().files[0].id;
    rt.click(&format!("import/picker/confirm-{fid}"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_none());
    let ids: Vec<_> = rt.state.import_draft().unwrap().rows.iter().map(|r| r.id).collect();
    for id in ids {
        rt.state
            .step_import_draft(ReviewAction::SetCategory { row: id, category: groceries, remember_rule: false })
            .unwrap();
    }
    let confirmed = rt.state.import_post_confirmation().unwrap();
    assert!(matches!(rt.state.post_import_draft(&confirmed), Ok(PostResult::Posted(_))));
    assert_eq!(rt.state.data.bills.len(), 5);
    assert_eq!(rt.state.data.import.source_accounts.len(), 1);

    // 3. YTD file containing Sep + Oct -> overlapping handled rows match acct_id without asking, 0 new rows.
    pick_files(&mut rt, &dir, false, &[("2026-11-20_transaction_download.csv", &format!("{hdr}{sep}{oct}"))]);
    {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert_eq!(p.file_existing_account_id(&p.files[0]), Some(acct_id));
        assert!(!p.files[0].needs_account_confirmation());
    }
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let draft = rt.state.import_draft().unwrap();
    assert_eq!(draft.counts(None).ready, 0);
    assert_eq!(draft.counts(None).to_review, 0);
    assert_eq!(draft.counts(None).skipped, 5);
    assert_eq!(rt.state.data.import.source_accounts.len(), 1);
}

#[test]
fn mapped_file_offers_change_columns_and_new_account_uses_own_mapping() {
    let dir = TempDir::new("acct-change-columns");
    let mut rt = app_with(Data::new_file(), &dir);
    let bank_a = "Date,Description,Amount\n11/03/2026,LANTERN MARKET,-45.10\n11/09/2026,PINE ROW,-12.35\n";
    pick_files(&mut rt, &dir, false, &[("harbor_checking.csv", bank_a)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    rt.update(|s, _| {
        let _ = s.discard_import_draft();
    });
    frames(&mut rt, 2);

    // Second bank with identical headings and no kind hint -> matches Harbor by layout (asking to
    // confirm; Change columns appears only after confirming), and switching to a New credit card
    // opens Match columns with bank B's own inferred positive-is-out sign.
    let bank_b = "Date,Description,Amount\n11/04/2026,CEDAR BOOKS,20.10\n11/05/2026,QUILL FUEL,33.35\n";
    pick_files(&mut rt, &dir, false, &[("juniper.csv", bank_b)]);
    let fid = rt.state.import.picker.as_ref().unwrap().files[0].id;
    assert!(
        node(&rt.accessibility_json(), &format!("import/picker/change-columns-{fid}")).is_none(),
        "Change columns must wait until the suggested account is confirmed"
    );
    rt.click(&format!("import/picker/confirm-{fid}"));
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(
        node(&tree, &format!("import/picker/change-columns-{fid}")).is_some(),
        "confirmed mapped file preview must show Change columns button"
    );

    // Clicking Change columns opens Match columns prefilled and returns to the picker on submit.
    rt.click(&format!("import/picker/change-columns-{fid}"));
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some());
    rt.click("import/mapping/cancel");
    frames(&mut rt, 2);
    assert!(rt.state.import.mapping.is_none());

    // Switching to New credit card requires Match columns (using bank B's inferred positive-is-out sign).
    rt.click(&format!("import/picker/account-{fid}-trigger"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/account-{fid}-option-create-new"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/kind-{fid}-trigger"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/kind-{fid}-option-card"));
    frames(&mut rt, 3);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some(), "new account must open Match columns");
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    let draft = rt.state.import_draft().unwrap();
    assert_eq!(draft.parsed(&draft.rows[0]).unwrap().amount.cents(), 2010);
    assert_eq!(draft.parsed(&draft.rows[1]).unwrap().amount.cents(), 3335);
}

#[test]
fn checking_file_never_matches_credit_card_with_same_last_four() {
    let mut data = Data::new_file();
    data.add_source_account("Card", SourceKind::CreditCard, Some("4821".into()), Some(AccountLayout::Builtin(BuiltinLayout::ChaseCredit)));
    let dir = TempDir::new("acct-wrong-kind");
    let mut rt = app_with(data, &dir);
    let checking_csv = "Details,Posting Date,Description,Amount,Type,Balance,Check or Slip #\n\
        CREDIT,11/10/2026,LANTERN PAY,432.10,ACH_CREDIT,832.11,,\n";
    pick_files(&mut rt, &dir, false, &[("Chase4821_Activity.csv", checking_csv)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let draft = rt.state.import_draft().unwrap();
    assert!(draft.rows[0].is_income_row(), "checking deposit must not land on card account");
}

#[test]
fn readding_mapped_file_in_open_draft_matches_existing_account_via_draft_overlap() {
    let dir = TempDir::new("acct-draft-overlap");
    let mut rt = app_with(Data::new_file(), &dir);
    let csv = std::str::from_utf8(super::scene_data::JUNIPER_CSV).unwrap();
    pick_files(&mut rt, &dir, false, &[("Juniper_checking.csv", csv)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    assert_eq!(rt.state.import_draft().unwrap().rows.len(), 2);

    pick_files(&mut rt, &dir, true, &[("Juniper_checking.csv", csv)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let draft = rt.state.import_draft().unwrap();
    assert_eq!(draft.rows.len(), 2);
    assert_eq!(draft.overlapping_rows_collapsed, 2);
    assert_eq!(rt.state.data.import.source_accounts.len(), 1);
}

#[test]
fn digitless_files_sharing_pending_account_ask_and_review_shows_overlap_line() {
    let dir = TempDir::new("acct-digitless-overlap");
    let mut rt = app_with(Data::new_file(), &dir);
    let csv = "Date,Description,Amount\n\
        11/10/2026,PINE & ROW          PORTLAND            OR,34.50\n\
        11/11/2026,LANTERN MARKET      PORTLAND            OR,18.20\n";
    pick_files(&mut rt, &dir, false, &[("activity.csv", csv), ("activity (1).csv", csv)]);
    {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert_eq!(p.files[0].account, p.files[1].account);
        assert!(
            p.files[1].needs_account_confirmation(),
            "second digitless file sharing pending account must ask for confirmation"
        );
    }
    let fid2 = rt.state.import.picker.as_ref().unwrap().files[1].id;
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.picker.is_some(), "cannot continue without confirming shared digitless file");

    rt.click(&format!("import/picker/confirm-{fid2}"));
    frames(&mut rt, 2);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let draft = rt.state.import_draft().unwrap();
    assert_eq!(draft.rows.len(), 2);
    assert_eq!(draft.overlapping_rows_collapsed, 2);
    let tree = rt.accessibility_json();
    assert!(
        shows_text(&tree, "2 rows are in more than one file and are counted once."),
        "review must quietly note collapsed overlapping rows"
    );
}

#[test]
fn match_columns_resuggests_account_from_produced_rows_unless_user_chose() {
    let dir = TempDir::new("acct-resuggest");
    let mut data = Data::new_file();
    let existing = data.add_source_account("Existing card", SourceKind::CreditCard, None, None);
    let seed_row = ParsedRow {
        line: 2,
        date: day(11, 19),
        payee: "Parkside Books".into(),
        original_description: "PARKSIDE BOOKS #08".into(),
        amount: Money::from_cents(2450),
        bank_category: None,
        statement_kind: StatementKind::Purchase,
    };
    data.start_or_add_import_draft(
        vec![FileInput { name: "old.csv".into(), source_account: existing, rows: vec![seed_row], errors: vec![] }],
        day(11, 20),
    );
    let mut rt = app_with(data, &dir);
    let csv = "Posted,Merchant,Change\n11/19/2026,PARKSIDE BOOKS #08,-24.50\n11/17/2026,WEST END CAFE,-7.40\n";
    pick_files(&mut rt, &dir, true, &[("card_export.csv", csv)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some());
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    // Re-suggestion matched `existing` via the overlapping Nov 19 row in the open draft.
    assert_eq!(rt.state.data.import.source_accounts.len(), 1);
    let draft = rt.state.import_draft().unwrap();
    assert_eq!(draft.rows.len(), 2);
    assert_eq!(draft.overlapping_rows_collapsed, 1);

    // When the person explicitly chose New account before Match columns, re-suggestion does not override it.
    let mut data2 = Data::new_file();
    let existing2 = data2.add_source_account("Existing card", SourceKind::CreditCard, None, None);
    let seed_row2 = ParsedRow {
        line: 2,
        date: day(11, 19),
        payee: "Parkside Books".into(),
        original_description: "PARKSIDE BOOKS #08".into(),
        amount: Money::from_cents(2450),
        bank_category: None,
        statement_kind: StatementKind::Purchase,
    };
    data2.start_or_add_import_draft(
        vec![FileInput { name: "old.csv".into(), source_account: existing2, rows: vec![seed_row2], errors: vec![] }],
        day(11, 20),
    );
    let mut rt2 = app_with(data2, &dir);
    pick_files(&mut rt2, &dir, true, &[("export.csv", csv)]);
    let fid = rt2.state.import.picker.as_ref().unwrap().files[1].id;
    rt2.click(&format!("import/picker/row-{fid}"));
    frames(&mut rt2, 2);
    rt2.click(&format!("import/picker/account-{fid}-trigger"));
    frames(&mut rt2, 2);
    rt2.click(&format!("import/picker/account-{fid}-option-create-new"));
    frames(&mut rt2, 2);
    rt2.click(&format!("import/picker/confirm-{fid}"));
    frames(&mut rt2, 2);
    rt2.click("import/picker/submit");
    frames(&mut rt2, 3);
    rt2.click("import/mapping/submit");
    frames(&mut rt2, 3);
    assert_eq!(rt2.state.data.import.source_accounts.len(), 2);
}

#[test]
fn ambiguous_overlap_after_match_columns_asks_and_keeps_matched_columns() {
    use crate::model::csv_import::{HandledOutcome, HandledRow, RowIdentity};
    let dir = TempDir::new("ambig-after-map");
    let seed = || {
        let mut data = Data::new_file();
        let card_a = data.add_source_account("Card A", SourceKind::CreditCard, None, None);
        let card_b = data.add_source_account("Card B", SourceKind::CreditCard, None, None);
        let transport = data.categories.iter().find(|c| c.name == "Transport").unwrap().id;
        let groceries = data.categories.iter().find(|c| c.name == "Groceries").unwrap().id;
        data.upsert_merchant_rule("Metro Fare", "Metro Fare", transport);
        data.upsert_merchant_rule("Parkside Books", "Parkside Books", groceries);
        let fare = ParsedRow {
            line: 2,
            date: day(11, 18),
            payee: "Metro Fare".into(),
            original_description: "METRO FARE".into(),
            amount: Money::from_cents(275),
            bank_category: None,
            statement_kind: StatementKind::Purchase,
        };
        for acct in [card_a, card_b] {
            data.import.handled.push(HandledRow::new(
                RowIdentity::from_parsed(acct, &fare),
                HandledOutcome::Skipped,
                day(11, 18),
            ));
        }
        (data, card_a)
    };
    let csv = "Posted,Merchant,Change\n\
        11/19/2026,PARKSIDE BOOKS #08,-24.50\n\
        11/18/2026,METRO FARE,-2.75\n";

    // 1. Tie across two saved cards after Match columns -> asks; picking Card A keeps the
    // matched columns without re-asking and posts $24.50 (not $27.25).
    let (data, card_a) = seed();
    let mut rt = app_with(data, &dir);
    pick_files(&mut rt, &dir, false, &[("card_export.csv", csv)]);
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_some());
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import_draft().is_none(), "Review must not open on ambiguous overlap");
    let fid = {
        let p = rt.state.import.picker.as_ref().expect("picker stays open");
        assert!(p.files[0].needs_account_choice(), "ambiguous overlap must leave account unassigned");
        p.files[0].id
    };
    rt.click(&format!("import/picker/account-{fid}-trigger"));
    frames(&mut rt, 2);
    rt.click(&format!("import/picker/account-{fid}-option-acct-{}", card_a.0));
    frames(&mut rt, 2);
    {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert!(!p.needs_mapping(&p.files[0]), "picked card without columns must reuse matched columns");
    }
    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    assert!(rt.state.import.mapping.is_none(), "must not ask Match columns again");
    assert!(rt.state.import_draft().is_some(), "Review must open");
    rt.click("import/footer/review-post");
    frames(&mut rt, 3);
    rt.click("import/post/confirm");
    frames(&mut rt, 3);
    let posted = rt.state.import.last_post.as_ref().expect("posted");
    assert_eq!(posted.spending_added.cents(), 2450, "shared $2.75 fare must not post twice");
    assert_eq!(rt.state.data.bills.len(), 1);

    // 2. Picking "New account…" after ambiguous overlap also keeps the matched columns.
    let (data2, _) = seed();
    let mut rt2 = app_with(data2, &dir);
    pick_files(&mut rt2, &dir, false, &[("card_export.csv", csv)]);
    rt2.click("import/picker/submit");
    frames(&mut rt2, 3);
    rt2.click("import/mapping/submit");
    frames(&mut rt2, 3);
    assert!(rt2.state.import_draft().is_none());
    let fid2 = rt2.state.import.picker.as_ref().unwrap().files[0].id;
    rt2.click(&format!("import/picker/account-{fid2}-trigger"));
    frames(&mut rt2, 2);
    rt2.click(&format!("import/picker/account-{fid2}-option-create-new"));
    frames(&mut rt2, 2);
    {
        let p = rt2.state.import.picker.as_ref().unwrap();
        assert!(!p.needs_mapping(&p.files[0]), "New account must reuse matched columns");
    }
    rt2.click("import/picker/submit");
    frames(&mut rt2, 3);
    assert!(rt2.state.import.mapping.is_none(), "must not ask Match columns again");
    let dr = rt2.state.import_draft().expect("Review opens directly");
    assert_eq!(rt2.state.data.import.source_accounts.len(), 3);
    assert_eq!(dr.posting_preview(&rt2.state.data.import_context(day(11, 20))).spending_added.cents(), 2725);
}

#[test]
fn change_columns_on_auto_matched_saved_account_keeps_sign_and_payee_fixes() {
    use crate::model::csv_import::{
        AmountColumns, AmountSign, ColumnMapping, DateOrder, HandledOutcome, HandledRow,
        RowIdentity, layout_signature,
    };
    let dir = TempDir::new("change-cols-saved");
    let sig = layout_signature(&["Date".into(), "Memo".into(), "Merchant".into(), "Amount".into()]);
    let mut data = Data::new_file();
    // Harbor was saved with the wrong sign (PositiveIsOut) and wrong payee column (Memo = 1).
    let harbor = data.add_source_account(
        "Harbor", SourceKind::CreditCard, None,
        Some(AccountLayout::Mapped {
            signature: sig.clone(),
            mapping: ColumnMapping {
                date: 0, description: 1, category: None, date_order: DateOrder::MonthDayYear,
                amount: AmountColumns::Signed { column: 3, sign: AmountSign::PositiveIsOut },
            },
        }),
    );
    let prior = ParsedRow {
        line: 2, date: day(11, 18), payee: "Card Purchase".into(),
        original_description: "CARD PURCHASE".into(), amount: Money::from_cents(-1425),
        bank_category: None, statement_kind: StatementKind::Unknown,
    };
    data.import.handled.push(HandledRow::new(RowIdentity::from_parsed(harbor, &prior), HandledOutcome::Skipped, day(11, 18)));
    let mut rt = app_with(data, &dir);
    let csv = "Date,Memo,Merchant,Amount\n\
        11/18/2026,CARD PURCHASE,LANTERN MARKET,-14.25\n\
        11/19/2026,CARD PURCHASE,PARKSIDE BOOKS,-24.50\n";
    pick_files(&mut rt, &dir, false, &[("activity.csv", csv)]);
    let fid = {
        let p = rt.state.import.picker.as_ref().unwrap();
        assert_eq!(p.file_existing_account_id(&p.files[0]), Some(harbor));
        assert!(!p.files[0].needs_account_confirmation(), "overlap auto-matches Harbor");
        p.files[0].id
    };

    // Open Change columns, fix sign (NegativeIsOut) and payee column (Merchant = 2), and save.
    rt.click(&format!("import/picker/change-columns-{fid}"));
    frames(&mut rt, 2);
    rt.click("import/mapping/sign/segment0");
    frames(&mut rt, 2);
    rt.click("import/mapping/payee-trigger");
    frames(&mut rt, 2);
    rt.click("import/mapping/payee-option-2");
    frames(&mut rt, 2);
    rt.click("import/mapping/submit");
    frames(&mut rt, 3);

    rt.click("import/picker/submit");
    frames(&mut rt, 3);
    let dr = rt.state.import_draft().expect("Review opens directly without asking again");
    let saved = rt.state.data.source_account(harbor).unwrap().mapping_for(&sig).unwrap();
    assert_eq!(saved.description, 2, "Harbor saved payee column must update to Merchant");
    assert_eq!(saved.amount, AmountColumns::Signed { column: 3, sign: AmountSign::NegativeIsOut });
    let rows: Vec<_> = dr.rows.iter().map(|r| {
        let p = dr.parsed(r).unwrap();
        (p.payee.as_str(), p.amount.cents())
    }).collect();
    assert_eq!(rows, vec![("Lantern Market", 1425), ("Parkside Books", 2450)]);
}
