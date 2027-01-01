//! CSV's scenes (windows 46–50, 77 and the chapter's other states).

use std::path::PathBuf;

use super::{Origin, WriteError};
use crate::app::App;
use crate::model::Date;
use crate::model::expenses::Period;
use crate::model::periods::Choice;

fn protected(s: &mut App, route: crate::app::Route) {
    *s = App::scene(crate::model::household::household(), route);
    let at = s.vault_now() - 2 * 3_600;
    s.books.security = Some(crate::books::vault::Security { id: "salt".into(), last_active: at, window: 12 * 3_600, touch_id: true, can_touch_id: true });
}

fn from_bills(s: &mut App) {
    protected(s, crate::app::Route::Expenses);
    s.open_csv_export(Some(Origin::Bills));
}

fn failed(s: &mut App, e: WriteError) {
    from_bills(s);
    s.csv.writing = Some((s.books.epoch, false, false));
    s.csv_written(PathBuf::from("/Volumes/Archive/Home - Bills - 2026.csv"), 232, Err(e));
}

fn snapshots(s: &mut App) {
    protected(s, crate::app::Route::Settings);
    s.open_csv_export(None);
    if let Some(d) = &mut s.csv.dialog {
        d.snapshots = true;
    }
}

pub const SCENES: &[crate::app::Scene] = &[
    ("settings-csv", |s| protected(s, crate::app::Route::Settings)),
    ("settings-csv-snapshots", snapshots),
    ("settings-csv-empty", |s| {
        protected(s, crate::app::Route::Settings);
        s.open_csv_export(None);
        if let Some(d) = &mut s.csv.dialog {
            d.period = Some(Choice::Year(2023));
        }
    }),
    ("settings-csv-foreign-credit", |s| {
        use crate::model::accounts::AccountCategory;
        let mut data = crate::model::Data::new_file();
        if let Some(c) = crate::model::currency::Currency::by_code("EUR") {
            data.set_currency(c);
        }
        let day = crate::model::demo::today();
        for (name, kind, cents) in [("Girokonto", AccountCategory::Cash, 284_015), ("Tagesgeld", AccountCategory::Cash, 1_250_000), ("Kreditkarte", AccountCategory::CreditCard, -12_000)] {
            let id = data.add_account(name, kind);
            data.record_balance(day, id, crate::model::Money::from_cents(cents));
        }
        *s = App::scene(data, crate::app::Route::Settings);
        s.open_csv_export(None);
        if let Some(d) = &mut s.csv.dialog {
            d.snapshots = true;
        }
    }),
    ("settings-csv-no-snapshots", |s| {
        let mut data = crate::model::household::household();
        data.snapshots.clear();
        *s = App::scene(data, crate::app::Route::Settings);
        s.open_csv_export(None);
        if let Some(d) = &mut s.csv.dialog {
            d.snapshots = true;
        }
    }),
    ("settings-csv-save-cancel", |s| {
        snapshots(s);
        if let Some(d) = &mut s.csv.dialog {
            d.snap_notes = true;
        }
    }),
    ("settings-csv-unknown-outcome", |s| failed(s, WriteError::Unknown)),
    ("expenses-csv-bills", from_bills),
    ("expenses-bills-compact", |s| *s = App::scene(crate::model::household::household(), crate::app::Route::Expenses)),
    ("settings-csv-readable", |s| {
        *s = App::scene(crate::model::household::household(), crate::app::Route::Settings);
        s.open_csv_export(None);
    }),
    ("expenses-csv-filtered", |s| {
        protected(s, crate::app::Route::Expenses);
        s.expenses.payee = Some("costco".into());
        s.open_csv_export(Some(Origin::Bills));
    }),
    ("expenses-csv-tags-notes", |s| {
        protected(s, crate::app::Route::Expenses);
        if let Some(b) = s.data.bills.iter_mut().find(|b| b.payee == "Cloud Storage" && b.date == Date::new(2026, 11, 19).unwrap_or(b.date)) {
            b.tags = vec!["work".into(), "shared, family".into()];
            b.note = "Plan \"200 GB\"".into();
        }
        s.open_csv_export(Some(Origin::Bills));
        if let Some(d) = &mut s.csv.dialog {
            d.tags = true;
            d.notes = true;
        }
    }),
    ("settings-csv-spreadsheet-text", |s| {
        protected(s, crate::app::Route::Settings);
        if let Some(b) = s.data.bills.iter_mut().find(|b| b.payee == "Cloud Storage" && b.date == Date::new(2026, 11, 19).unwrap_or(b.date)) {
            b.note = "=renewal fee".into();
        }
        s.open_csv_export(None);
        if let Some(d) = &mut s.csv.dialog {
            d.notes = true;
        }
    }),
    ("settings-csv-dates", |s| {
        protected(s, crate::app::Route::Settings);
        s.open_csv_export(None);
        let p = Period { from: Date::new(2026, 9, 1).unwrap_or(s.today), to: s.today };
        if let Some(d) = &mut s.csv.dialog {
            d.period = Some(Choice::Dates(p));
        }
    }),
    ("settings-csv-writing", |s| {
        from_bills(s);
        if let Some(d) = &mut s.csv.dialog {
            d.writing = true;
        }
    }),
    ("settings-csv-written", |s| {
        protected(s, crate::app::Route::Settings);
        s.csv.done = Some(("Exported 232 bills to Home - Bills - 2026.csv.".into(), PathBuf::from("/Users/you/Documents/Home - Bills - 2026.csv")));
    }),
    ("settings-csv-failed", |s| failed(s, WriteError::Unavailable("Archive".into()))),
    ("settings-csv-permission", |s| failed(s, WriteError::Permission)),
    ("settings-csv-full", |s| failed(s, WriteError::Full)),
    ("settings-csv-managed", |s| failed(s, WriteError::Managed)),
    ("settings-csv-picker-error", |s| {
        from_bills(s);
        if let Some(d) = &mut s.csv.dialog {
            d.error = Some(("The CSV couldn\u{2019}t be saved.".into(), "The save dialog couldn\u{2019}t open. Try again.".into()));
        }
    }),
];

