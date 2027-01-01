//! Scenes for books: the switcher, the dialogs, first launch, the migration note, a new empty
//! book, and the small window with the sidebar hidden. They never touch a real folder: the
//! book list is made up in memory and the folder shown is a plausible path.

use super::lock::{PasswordForm, PasswordStep};
use super::vault::Security;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use super::folder::{BookFile, Preview, ReadError, file_name};
use super::{ImportBook, NewBook, RenameBook};
use crate::app::{App, Route, SCENE_BOOK, Scene};
use crate::model::book::BookSummary;
use crate::model::expenses::BillInput;
use crate::model::{AccountCategory, Balance, BookColor, BookIcon, Data, Date, Money, demo};

/// The folder scenes show, and the log file.
pub const SHOWN_FOLDER: &str = "/Users/you/Library/Application Support/Money/Books";
pub const SHOWN_LOG: &str = "/Users/you/Library/Logs/Money/Money.log";

fn date(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(demo::today)
}

/// A time on the demo's calendar (scenes show it as "Today, …" or a date).
fn at(d: Date, hour: u64) -> SystemTime {
    let days = chrono::NaiveDate::from_ymd_opt(d.year(), d.month(), d.day())
        .and_then(|n| n.and_hms_opt(0, 0, 0))
        .map(|n| n.and_utc().timestamp())
        .unwrap_or(0);
    SystemTime::UNIX_EPOCH + Duration::from_secs(days.max(0) as u64 + hour * 3600)
}

fn listed_as(name: &str, data: &Data, size: u64, modified: SystemTime) -> BookFile {
    BookFile {
        name: name.to_owned(),
        path: PathBuf::from(SHOWN_FOLDER).join(file_name(name)),
        size,
        modified: Some(modified),
        summary: Ok(BookSummary::of(data)),
        known_locked: false,
    }
}

/// A scene app's own book, as the folder would list it.
pub fn listed(app: &App) -> Vec<BookFile> {
    vec![listed_as(app.book_name(), &app.data, 212_000, at(app.today, 9))]
}

/// Nora's book: three savings accounts, no debts, a few bills; violet, with the piggy bank.
pub fn nora() -> Data {
    let mut d = Data::new_file();
    d.settings.color = BookColor::Violet;
    d.settings.icon = BookIcon::PiggyBank;
    let plan = d.add_account("529 College Plan", AccountCategory::Investment);
    let savings = d.add_account("Savings", AccountCategory::Cash);
    let brokerage = d.add_account("Custodial Brokerage", AccountCategory::Investment);
    let mut month = date(2025, 10, 1);
    let mut i = 0.0;
    while month <= date(2026, 11, 1) {
        let wobble = if (i as i32) % 3 == 1 { -34.0 } else { 0.0 };
        let balances = vec![
            Balance { account: plan, amount: Money::from_units_f64(14_200.0 + i * 341.55), by: Default::default() },
            Balance { account: savings, amount: Money::from_units_f64(2_650.55 + i * 120.0), by: Default::default() },
            Balance { account: brokerage, amount: Money::from_units_f64(1_900.0 + i * 37.0 + wobble), by: Default::default() },
        ];
        d.upsert_snapshot(month, "", balances);
        month = month.add_months(1);
        i += 1.0;
    }
    let cat = |d: &Data, n: &str| d.categories.iter().find(|c| c.name == n).map(|c| c.id).unwrap_or_default();
    let (phone, other, subs, health) = (cat(&d, "Phone"), cat(&d, "Other"), cat(&d, "Subscriptions"), cat(&d, "Health"));
    let mut month = date(2025, 1, 15);
    while month <= date(2026, 11, 15) {
        let bill = |d: &mut Data, day: u32, category, units: f64, payee: &str| {
            d.add_bill(BillInput { date: date(month.year(), month.month(), day), category, amount: Money::from_units_f64(units), payee: payee.into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        };
        bill(&mut d, 15, phone, 35.0, "Northwind Mobile");
        bill(&mut d, 2, subs, 9.99, "Chordify");
        if month.month().is_multiple_of(2) {
            bill(&mut d, 8, other, 60.0, "Eastside Swim Club");
        }
        if month.month().is_multiple_of(5) {
            bill(&mut d, 28, health, 25.0, "Dr. Okafor");
        }
        month = month.add_months(1);
    }
    d
}

/// Theo's book: two accounts, nine snapshots; amber, with the sprout.
pub fn theo() -> Data {
    let mut d = Data::new_file();
    d.settings.color = BookColor::Amber;
    d.settings.icon = BookIcon::Sprout;
    let savings = d.add_account("Savings", AccountCategory::Cash);
    let fund = d.add_account("Index fund", AccountCategory::Investment);
    let mut month = date(2026, 3, 1);
    let mut i = 0.0;
    while month <= date(2026, 11, 1) {
        d.upsert_snapshot(
            month,
            "",
            vec![
                Balance { account: savings, amount: Money::from_units_f64(3_100.0 + i * 95.0), by: Default::default() },
                Balance { account: fund, amount: Money::from_units_f64(6_900.0 + i * 60.0), by: Default::default() },
            ],
        );
        month = month.add_months(1);
        i += 1.0;
    }
    let phone = d.categories.iter().find(|c| c.name == "Phone").map(|c| c.id).unwrap_or_default();
    for n in 0..31 {
        let on = date(2024, 5, 10).add_months(n);
        d.add_bill(BillInput { date: on, category: phone, amount: Money::from_units(20), payee: "Northwind Mobile".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    }
    d
}

/// Home (the demo), Nora and Theo, with `open` open on `route`. Each has an icon of its own
/// (the house, the piggy bank, the sprout), so the switcher shows three.
pub fn family_on(open: &str, route: Route) -> App {
    let today = demo::today();
    let mut home = demo::data();
    home.settings.icon = BookIcon::House;
    let books = [("Home", home, 212_000, at(today, 9)), ("Nora", nora(), 18_000, at(date(2026, 11, 15), 18)), ("Theo", theo(), 9_000, at(date(2026, 11, 2), 12))];
    let list: Vec<BookFile> = books.iter().map(|(n, d, size, t)| listed_as(n, d, *size, *t)).collect();
    let data = books.iter().find(|(n, ..)| *n == open).map(|(_, d, ..)| d.clone()).unwrap_or_else(demo::data);
    let mut app = App::scene(data.clone(), route);
    app.book = Some(open.to_owned());
    app.books.list = list;
    app.books.shown_folder = Some(PathBuf::from(SHOWN_FOLDER));
    app.settings.shown_log = Some(PathBuf::from(SHOWN_LOG));
    app
}

/// The import preview over the family's books: `file` chosen, read as `preview`.
fn importing(s: &mut App, file: &str, preview: Result<Preview, ReadError>) {
    *s = family(Route::Overview);
    let source = PathBuf::from(file);
    let name = super::folder::import_name(&source, &s.taken_names());
    let mut f = ImportBook::new(source, name);
    f.preview = Some(preview);
    s.books.import = Some(f);
}

pub fn family(route: Route) -> App {
    family_on(SCENE_BOOK, route)
}

fn preview_of(data: &Data, size: u64) -> Preview {
    Preview { summary: BookSummary::of(data), size, modified: Some(at(date(2026, 11, 3), 10)), encrypted: false, receipts_found: 0 }
}

pub const SCENES: &[Scene] = &[
    ("books-switcher", |s| {
        *s = family(Route::Overview);
        s.books.switcher_open = true;
    }),
    ("books-switcher-unavailable", |s| {
        *s = family(Route::Overview);
        s.show_newer("Home".into(), BookColor::Blue, BookIcon::House);
        s.books.switcher_open = true;
    }),
    ("books-no-folder-lock", |s| {
        *s = family(Route::Settings);
        s.books.no_folder = true;
    }),
    ("books-quit-unsaved", |s| {
        secured_scene(s, true);
        s.exit.message = Some(format!("Couldn’t save to /Users/you/Library/Application Support/Money/Books/Home.json. {}", super::revision::CONFLICT));
    }),
    ("books-nora", |s| *s = family_on("Nora", Route::Overview)),
    ("books-nora-networth", |s| *s = family_on("Nora", Route::NetWorth)),
    ("books-new", |s| {
        *s = family(Route::Overview);
        s.books.new_book = Some(NewBook::new("Lena", BookColor::Rose));
    }),
    ("books-new-invalid", |s| {
        *s = family(Route::Overview);
        let mut f = NewBook::new("nora", BookColor::Teal);
        f.name.error = Some(crate::model::book::NameError::Taken("Nora".into()).to_string());
        s.books.new_book = Some(f);
    }),
    ("books-import", |s| {
        // A file chosen and read: the book's tile in the file's own colour and icon, the name
        // it gets (the file's), what it holds, and one button.
        let mut theirs = nora();
        theirs.settings.color = BookColor::Teal;
        theirs.settings.icon = BookIcon::Briefcase;
        importing(s, "/Users/you/Downloads/Parents.json", Ok(preview_of(&theirs, 148_000)));
    }),
    ("books-import-numbered", |s| {
        // The file is called Home.json and there is a Home: the book is numbered, unasked.
        importing(s, "/Users/you/Downloads/Home.json", Ok(preview_of(&demo::data(), 212_000)));
    }),
    ("books-import-renamed", |s| {
        // A file whose name can't be a book's: the nearest name that can.
        importing(s, "/Users/you/Downloads/.Mum & Dad: 2026.json", Ok(preview_of(&theo(), 9_000)));
    }),
    ("books-import-reading", |s| {
        // Just chosen: the file is being read.
        importing(s, "/Users/you/Downloads/Parents.json", Err(ReadError::NotMoney));
        if let Some(f) = &mut s.books.import {
            f.preview = None;
        }
    }),
    ("books-import-bad", |s| importing(s, "/Users/you/Documents/budget-2025.json", Err(ReadError::NotMoney))),
    ("books-rename", |s| {
        *s = family_on("Nora", Route::Settings);
        let mut r = RenameBook::new("Nora");
        r.name.set_text("Nora's savings");
        s.books.rename = Some(r);
    }),
    ("books-delete", |s| {
        *s = family(Route::Settings);
        s.books.delete = Some("Theo".into());
    }),
    ("books-delete-open", |s| {
        *s = family(Route::Settings);
        s.backups.state.status = crate::backups::state::Status::Ready;
        s.books.delete = Some("Home".into());
    }),
    ("first-launch", |s| {
        *s = App::scene(Data::new_file(), Route::Overview);
        s.book = None;
        s.books.list.clear();
    }),
    ("first-launch-house", |s| {
        *s = App::scene(Data::new_file(), Route::Overview);
        s.book = None;
        s.books.list.clear();
        s.books.first.icon = BookIcon::House;
    }),
    ("books-migrated", |s| {
        *s = App::scene(demo::data(), Route::Overview);
        s.books.note = Some(SCENE_BOOK.into());
    }),
    ("books-empty", |s| {
        *s = family(Route::Overview);
        let mut d = Data::new_file();
        d.settings.color = BookColor::Rose;
        d.settings.icon = BookIcon::Star;
        s.data = d.clone();
        s.book = Some("Lena".into());
        s.books.list.push(listed_as("Lena", &d, 3_000, at(demo::today(), 10)));
        s.books.list.sort_by_key(|b| b.name.to_lowercase());
        s.books.created = Some("Lena".into());
    }),
    ("books-hidden-sidebar", |s| {
        *s = family_on("Nora", Route::NetWorth);
        s.sidebar.set_open(false);
    }),
    // ---- A book with a password ----
    ("books-locked", |s| locked_scene(s, false)),
    ("books-locked-touch-id", |s| {
        locked_scene(s, true);
        if let Some(l) = &mut s.books.locked {
            l.touch_id_note = Some("No fingerprint was given. Use the password instead.".into());
        }
    }),
    ("books-locked-wrong", |s| {
        locked_scene(s, false);
        if let Some(l) = &mut s.books.locked {
            l.password = crate::ui::PasswordDraft::holding("not the password");
            l.password.error = Some("That isn't this book's password.".into());
        }
    }),
    ("books-switcher-locked", |s| {
        // Home is open; Nora is encrypted and locked: named, coloured, "Locked", not counted.
        *s = family(Route::Overview);
        protect_in_list(s, "Nora", true);
        s.books.switcher_open = true;
    }),
    ("books-switcher-protected", |s| {
        // After launch on Home, Nora's remembered unlock hasn't been checked.
        *s = family(Route::Overview);
        protect_in_list(s, "Nora", false);
        s.books.switcher_open = true;
    }),
    ("books-new-password", |s| {
        *s = family(Route::Overview);
        let mut f = NewBook::new("Lena", BookColor::Rose);
        f.password = crate::ui::PasswordDraft::holding("correct horse battery");
        f.again = crate::ui::PasswordDraft::holding("correct horse battery");
        s.books.new_book = Some(f);
    }),
    ("books-import-locked", |s| {
        // An encrypted file chosen for import: its tile (the colour and icon are readable in
        // it) and the name it will get, and its password asked for before anything else.
        importing(s, "/Users/you/Downloads/Parents.json", Err(ReadError::Locked { color: BookColor::Teal, icon: BookIcon::Briefcase, wrong: false }));
    }),
    ("first-launch-password", |s| {
        // The first book with a password being typed: the second field and the warning.
        *s = App::scene(Data::new_file(), Route::Overview);
        s.book = None;
        s.books.list.clear();
        s.books.first.password = crate::ui::PasswordDraft::holding("correct horse battery");
        s.books.first.again = crate::ui::PasswordDraft::holding("correct horse");
        s.books.first.again.error = Some("The two passwords are not the same.".into());
    }),
    ("books-password-set", |s| {
        *s = family(Route::Settings);
        s.books.password_form = Some(PasswordForm::new(PasswordStep::Set));
    }),
    ("books-password-change", |s| {
        secured_scene(s, true);
        let mut f = PasswordForm::new(PasswordStep::Change);
        f.current = crate::ui::PasswordDraft::holding("old");
        f.current.error = Some("That isn't this book's password.".into());
        s.books.password_form = Some(f);
    }),
    ("books-password-remove", |s| {
        secured_scene(s, false);
        s.books.password_form = Some(PasswordForm::new(PasswordStep::Remove));
    }),
    ("books-touch-id-offer", |s| {
        secured_scene(s, false);
        s.route = Route::Overview;
        s.books.touch_id_offer = Some("salt".into());
    }),
    ("settings-encrypted", |s| secured_scene(s, true)),
    ("settings-lock-info", |s| {
        secured_scene(s, true);
        s.settings.info = Some("settings/lock-info");
    }),
    ("settings-password-info", |s| {
        secured_scene(s, true);
        s.settings.info = Some("settings/password-info");
    }),
    ("settings-locked-book", |s| {
        // One book locked this session and one whose remembered unlock is unknown.
        *s = family(Route::Settings);
        protect_in_list(s, "Nora", true);
        protect_in_list(s, "Theo", false);
    }),
    ("settings-touch-id-off", |s| {
        // An encrypted book on a Mac with Touch ID, not turned on for it: the switch, off.
        secured_scene(s, false);
        if let Some(sec) = &mut s.books.security {
            sec.can_touch_id = true;
        }
    }),
    ("settings-prices-on", |s| {
        // The Prices switch on for this book (it is off until the owner turns it on).
        *s = family(Route::Settings);
        s.data.allow_prices_in("USD");
    }),
    ("settings-prices-info", |s| {
        // The "i" beside the switch, open: what is sent and to whom.
        *s = family(Route::Settings);
        s.settings.info = Some("settings/prices-info");
    }),
];

/// The family's books with Nora on screen, locked.
fn locked_scene(s: &mut App, touch_id: bool) {
    *s = family(Route::Overview);
    protect_in_list(s, "Nora", true);
    s.show_locked("Nora".into(), BookColor::Violet, BookIcon::PiggyBank, touch_id);
    s.books.list = family(Route::Overview).books.list;
    protect_in_list(s, "Nora", true);
}

/// Marks `name` in the folder's list as encrypted and not unlocked.
fn protect_in_list(s: &mut App, name: &str, known_locked: bool) {
    for b in &mut s.books.list {
        if b.name == name {
            let (color, icon) = b.summary.as_ref().map(|x| (x.color, x.icon)).unwrap_or_default();
            b.summary = Err(ReadError::Locked { color, icon, wrong: false });
            b.known_locked = known_locked;
        }
    }
}

/// Settings over an encrypted Home, unlocked two hours ago (`touch_id`: with a sensor, turned on).
fn secured_scene(s: &mut App, touch_id: bool) {
    *s = family(Route::Settings);
    let at = s.vault_now() - 2 * 3_600;
    s.books.security = Some(Security { id: "salt".into(), last_active: at, window: 12 * 3_600, touch_id, can_touch_id: touch_id });
}

