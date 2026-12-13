//! CSV export end to end: from the Costco drill, through the save panel, to the file.

use crate::app::{App, Route};
use crate::model::household::household;
use crate::testutil::{TempDir, frames, runtime, settle, shows_text, store};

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
    assert!(super::write(&dir.0, &dir.0.join("out.csv"), b"a").is_ok());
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
