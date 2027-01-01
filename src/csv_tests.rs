//! CSV export end to end: from the Costco drill, through the save panel, to the file.

use crate::app::{App, Route};
use crate::model::household::household;
use crate::testutil::{TempDir, frames, runtime, settle, shows_text, store};

#[test]
fn preview_and_file_share_the_filtered_bills_including_rows_beyond_the_sample() {
    use crate::model::{AccountCategory, Data, Money, demo, expenses::BillInput, tags::TagFilter};

    let dir = TempDir::new("csv-filtered");
    let mut data = Data::new_file();
    let debt = data.add_account("Loan", AccountCategory::Loan);
    let input = BillInput {
        date: demo::today(), category: data.categories[0].id, amount: Money::from_units(10),
        payee: "Maple  Ridge".into(), tags: vec!["Work".into(), "Shared".into()], note: "paid".into(), debt: Some(debt), splits: Vec::new()
    };
    // The first bill entered on this date is fourth in the file, outside the preview.
    let guarded = data.add_bill(BillInput { note: "=paid".into(), ..input.clone() });
    let second = data.add_bill(input.clone());
    let third = data.add_bill(input.clone());
    let refund = data.add_bill(BillInput { amount: Money::from_units(-5), ..input.clone() });
    data.add_bill(BillInput { debt: None, ..input.clone() });
    data.add_bill(BillInput { tags: vec!["Work".into()], ..input.clone() });
    data.add_bill(BillInput { note: String::new(), ..input.clone() });
    data.add_bill(BillInput { payee: "Maple Ridge East".into(), ..input });

    let mut app = App::new(data, Some(store(&dir.0)), demo::today());
    app.navigate(Route::Expenses);
    app.expenses.linked_only = true;
    app.expenses.payee = Some("maple ridge".into());
    app.expenses.search = rune::TextEdit::new("PAID");
    app.expenses.tags = TagFilter { tags: vec!["work".into(), "SHARED".into()], all: true };
    app.open_csv_export(Some(super::Origin::Bills));
    assert_eq!(app.csv_bills().iter().map(|b| b.id).collect::<Vec<_>>(), [refund, third, second, guarded]);

    let mut rt = runtime(app);
    frames(&mut rt, 3);
    let warning = "Money added a leading apostrophe";
    assert!(!shows_text(&rt.accessibility_json(), warning));
    rt.click("csv/tags");
    frames(&mut rt, 2);
    rt.click("csv/notes");
    frames(&mut rt, 2);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, warning) && shows_text(&tree, "4 bills") && shows_text(&tree, "$25.00"));
    assert!(shows_text(&tree, "-5.00") && !shows_text(&tree, "=paid"));
    // With both optional columns, ISO dates and the currency header must still fit.
    for words in [demo::today().iso(), "Amount (USD)".to_owned()] {
        let cell = rt.elements().into_iter().find(|e| e.text.as_ref() == Some(&words)).unwrap();
        assert!(!cell.text_cut, "{words} clipped in {}", cell.path);
        assert!(cell.text_size.is_some_and(|[w, _]| w <= cell.rect[2] + 1.0));
    }
    rt.click("csv/submit");
    frames(&mut rt, 2);
    let dest = dir.0.join("Filtered.csv");
    let _ = rt.resolve_file_dialog(Some(dest.clone()));
    settle(&mut rt);
    let file = std::fs::read_to_string(dest).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(file.lines().count(), 5);
    assert!(file.lines().nth(1).is_some_and(|line| line.ends_with(",-5.00,\"Work, Shared\",paid")));
    assert!(file.ends_with(",10.00,\"Work, Shared\",'=paid\r\n"));
}

#[test]
fn the_costco_drill_exports_exactly_its_fourteen_bills() {
    let dir = TempDir::new("csv-costco");
    let mut app = App::new(household(), Some(store(&dir.0)), crate::model::demo::today());
    app.navigate(Route::Expenses);
    app.expenses.payee = Some("costco".into());
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|s, _| s.open_csv_export(Some(super::Origin::Bills)));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "14 bills"));
    assert!(shows_text(&tree, "$2,155.75"));
    assert!(shows_text(&tree, "Filtered to Costco"));
    assert!(shows_text(&tree, "Money saves it without a password."));
    rt.click("csv/submit");
    frames(&mut rt, 2);
    let dest = dir.0.join("Costco.csv");
    // Cancelling the panel keeps the dialog and its filter.
    let _ = rt.resolve_file_dialog(None);
    frames(&mut rt, 2);
    assert!(rt.state.csv.dialog.as_ref().is_some_and(|d| d.filters.payee.as_deref() == Some("costco")));
    rt.click("csv/submit");
    frames(&mut rt, 2);
    let _ = rt.resolve_file_dialog(Some(dest.clone()));
    settle(&mut rt);
    frames(&mut rt, 3);
    assert!(rt.state.csv.dialog.is_none());
    assert_eq!(rt.state.csv.done.as_ref().map(|d| d.0.as_str()), Some("Exported 14 bills to Costco.csv."));
    let text = std::fs::read_to_string(&dest).unwrap_or_else(|e| panic!("{e}"));
    let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 15);
    assert_eq!(lines[0], "Date,Payee,Category,Amount (USD)");
    assert_eq!(lines[1], "2026-11-16,Costco,Groceries,141.77");
    assert_eq!(lines[14], "2026-01-04,Costco,Groceries,101.97");
}

#[test]
fn a_csv_is_never_written_into_books_or_the_backup_history() {
    let dir = TempDir::new("csv-managed");
    std::fs::create_dir_all(dir.0.join("Books")).ok();
    let into_books = super::write(&dir.0, &dir.0.join("Books").join("x.csv"), b"a");
    assert_eq!(into_books, Err(super::WriteError::Managed));
    let into_history = super::write(&dir.0, &crate::backups::history::backups_dir(&dir.0).join("x.csv"), b"a");
    assert_eq!(into_history, Err(super::WriteError::Managed));
    // A way round through a link, or `..`, leads to the same refusal (Gemini 11).
    let history = crate::backups::history::backups_dir(&dir.0);
    std::fs::create_dir_all(&history).ok();
    #[cfg(unix)]
    {
        let link = dir.0.join("Shortcut");
        std::os::unix::fs::symlink(&history, &link).ok();
        assert_eq!(super::write(&dir.0, &link.join("x.csv"), b"a"), Err(super::WriteError::Managed));
    }
    assert_eq!(super::write(&dir.0, &dir.0.join("Books").join("..").join("Backups").join("x.csv"), b"a"), Err(super::WriteError::Managed));
    assert!(super::write(&dir.0, &dir.0.join("out.csv"), b"a").is_ok());
}

/// A CSV answer for no write under way (the dialog was for another book) changes nothing.
#[test]
fn a_late_csv_answer_says_nothing() {
    let mut app = App::scene(household(), Route::Expenses);
    app.csv_written(std::path::PathBuf::from("/tmp/x.csv"), 3, Ok(()));
    assert!(app.csv.done.is_none());
}

#[test]
fn file_on_net_worth_exports_every_balance() {
    let dir = TempDir::new("csv-snapshots");
    let mut app = App::new(household(), Some(store(&dir.0)), crate::model::demo::today());
    app.navigate(Route::NetWorth);
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|s, _| s.open_csv_export(None));
    frames(&mut rt, 3);
    assert!(rt.state.csv.dialog.as_ref().is_some_and(|d| d.snapshots));
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "18 snapshots"));
    assert!(shows_text(&tree, "204 balances"));
    assert!(shows_text(&tree, "394828.92"));
    // Bills keeps its own period; a bill filter never reaches balances.
    rt.update(|s, _| if let Some(d) = &mut s.csv.dialog { d.snapshots = false; d.period = Some(crate::model::periods::Choice::Year(2023)); });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "No bills in 2023"));
    rt.update(|s, _| if let Some(d) = &mut s.csv.dialog { d.snapshots = true; d.snap_notes = true; });
    frames(&mut rt, 2);
    assert!(shows_text(&rt.accessibility_json(), "204 balances"));
    rt.click("csv/submit");
    frames(&mut rt, 2);
    let dest = dir.0.join("Balances.csv");
    let _ = rt.resolve_file_dialog(Some(dest.clone()));
    settle(&mut rt);
    frames(&mut rt, 3);
    assert_eq!(rt.state.csv.done.as_ref().map(|d| d.0.as_str()), Some("Exported 204 balances to Balances.csv."));
    let text = std::fs::read_to_string(&dest).unwrap_or_else(|e| panic!("{e}"));
    let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 205);
    assert_eq!(lines[0], "Date,Account,Kind,Balance (USD),Snapshot note");
    assert_eq!(lines[1], "2026-11-01,Everyday Checking,Asset,3278.07,");
    // The log names the destination and the count, never a cell.
    let log = rt.state.log.recent_text();
    assert!(!log.contains("3278.07") && !log.contains("Everyday Checking"));
}

/// Astra 20: Choose dates picks any dates for this export only, with its own preview; the
/// dates stay offered after another period is picked; the caller's period is untouched.
#[test]
fn choose_dates_sets_this_exports_dates_only() {
    let mut app = App::scene(household(), Route::NetWorth);
    app.open_csv_export(None);
    let mut rt = runtime(app);
    frames(&mut rt, 3);
    let day = |y, m, d| crate::model::Date::new(y, m, d).unwrap_or_else(|| panic!("date"));
    rt.update(move |s, _| if let Some(d) = &mut s.csv.dialog {
        d.dates = Some(crate::expenses::period::DatesForm { from: crate::ui::DateDraft::new(day(2026, 9, 15)), to: crate::ui::DateDraft::new(day(2026, 10, 14)) });
    });
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Export dates") && shows_text(&tree, "These dates apply only to this export."), "{tree}");
    assert!(shows_text(&tree, "1 snapshot"), "{tree}");
    rt.click("csv/dates/submit");
    frames(&mut rt, 3);
    let p = crate::model::expenses::Period { from: day(2026, 9, 15), to: day(2026, 10, 14) };
    let d = rt.state.csv.dialog.as_ref().unwrap_or_else(|| panic!("the export draft is back"));
    assert!(d.dates.is_none());
    assert_eq!(d.snap_period, Some(crate::model::periods::Choice::Dates(p)));
    assert!(rt.state.csv_balances().iter().all(|r| p.contains(r.date)));
    // Another period, then the dates again from the list.
    rt.update(|s, _| if let Some(d) = &mut s.csv.dialog { d.snap_period = None; });
    frames(&mut rt, 2);
    assert_eq!(rt.state.csv.dialog.as_ref().and_then(|d| d.snap_custom), Some(p));
    assert_eq!(rt.state.expenses.period, None, "the caller's period is untouched");
}

/// Gemini round 2, 9: the "No payee" drill is named so in the export dialog.
#[test]
fn the_no_payee_drill_is_named_in_the_dialog() {
    let mut app = App::scene(household(), Route::Expenses);
    let cat = app.data.categories[0].id;
    let input = crate::model::expenses::BillInput {
        date: crate::model::demo::today(), category: cat, amount: crate::model::Money::from_cents(1_000),
        payee: String::new(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new()
    };
    app.edit(|d| {
        d.add_bill(input.clone());
        d.add_bill(crate::model::expenses::BillInput { payee: "No payee".into(), ..input });
    });
    // A search on the Payees page finds both. A drill into the blank payee finds only blanks.
    app.expenses.payee_search = rune::TextEdit::new(" NO   Payee ");
    app.open_csv_export(Some(super::Origin::Payees));
    let searched = app.csv_bills();
    assert!(searched.iter().any(|b| b.payee.is_empty()) && searched.iter().any(|b| b.payee == "No payee"));
    assert!(searched.iter().all(|b| b.payee.is_empty() || b.payee == "No payee"));
    app.csv.dialog = None;
    app.expenses.payee = Some(String::new());
    let mut rt = runtime(app);
    rt.frame(0.0);
    rt.update(|s, _| s.open_csv_export(Some(super::Origin::Bills)));
    frames(&mut rt, 3);
    let tree = rt.accessibility_json();
    assert!(shows_text(&tree, "Filtered to No payee"), "{tree}");
    let drilled = rt.state.csv_bills();
    assert!(!drilled.is_empty() && drilled.iter().all(|b| b.payee.is_empty()));
}
