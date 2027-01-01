//! Settings: the open book (its name, colour, icon, currency and file) and every book with its
//! file, size and when it last changed, in the folder that is the whole list.
//!
//! Keys: `settings/book` (rename `settings/rename`, colours `settings/color/{id}`, icons
//! `settings/icon/{id}`, the currency list `settings/currency-pick` with its trigger `settings/currency-pick-trigger` and
//! rows `settings/currency-pick-option-{CODE}`, `settings/reveal`, `settings/export`),
//! `settings/books` (a row
//! `settings/books/{name}` with `…/rename`, `…/delete`, `…/open`; `settings/new-book`,
//! `settings/reveal-folder`).

#[cfg(test)]
mod tests;

mod mac;
mod security;

use rune::{Cx, El, Tx, col, icon, row, text};
use rune_kit::{Kit, Select, SelectAppearance, SelectOption};

use crate::app::{App, Route, Scene};
use crate::books::folder::{ReadError, file_name};
use crate::books::manage::when;
use crate::books::new_book::{shorten_home, size_words};
use crate::model::currency::{CURRENCIES, Currency};
use crate::model::{Money, demo};
use crate::ui::book::{book_tile, color_choice, icon_choice};
use crate::ui::{Screen, TopBar, buttons, card, icons, page, theme};

/// Settings' transient view state.
#[derive(Default)]
pub struct Ui {
    /// The currency list.
    pub currency_menu: rune_kit::SelectState,
    /// The "ask for a book's password again" menu.
    pub lock_menu: rune_kit::SelectState,
    /// The "i" whose note is open (its key), if any.
    pub info: Option<&'static str>,
    /// Where the text-size knob is while it is being dragged (the size is applied on release).
    pub text_drag: Option<f32>,
    /// "Copy log" was pressed: how many lines went to the clipboard.
    pub log_copied: Option<usize>,
    /// A log path to show when there is no real log (scenes).
    pub shown_log: Option<std::path::PathBuf>,
}

/// The "i" beside a setting (`ui::info`), open while it is the one in [`Ui::info`].
fn info(s: &App, k: &Kit, layer: &mut Vec<El>, key: &'static str, about: &str, words: &str) -> El {
    let open = s.settings.info == Some(key);
    crate::ui::info::info_tip(k, layer, key, about, words, open, move |s: &mut App, open: bool| s.settings.info = open.then_some(key))
}

pub const SCENES: &[Scene] = &[
    ("settings", |s| {
        *s = crate::books::scenes::family(Route::Settings);
    }),
    ("settings-currency", |s| {
        // The currency list open, on the book's own currency.
        *s = crate::books::scenes::family(Route::Settings);
        s.settings.currency_menu.open();
    }),
    ("settings-books", |s| {
        // All books: a long name, a password, and a file that can't be read, by the open book.
        *s = crate::books::scenes::family(Route::Settings);
        s.book = Some("Demo household".into());
        let color = s.data.settings.color;
        let mut protected = s.books.list[1].clone();
        protected.name = "Nora and Theo".into();
        protected.summary = Err(ReadError::Locked { color, icon: s.data.settings.icon, wrong: false });
        let mut unreadable = protected.clone();
        unreadable.name = "Old accounts".into();
        unreadable.summary = Err(ReadError::NotMoney);
        s.books.list[0].name = "Demo household".into();
        s.books.list[1].name = "A second home with a name that is as long as any book\u{2019}s".into();
        s.books.list.splice(2.., [protected, unreadable]);
    }),
    ("settings-appearance-dark", |s| {
        // This Mac's appearance set to Dark: drawn dark whatever the system is set to.
        *s = crate::books::scenes::family(Route::Settings);
        s.appearance = theme::Appearance::Dark;
    }),
    ("settings-text-smallest", |s| {
        *s = crate::books::scenes::family(Route::Settings);
        s.text_size = theme::TextSize::Smallest;
    }),
    ("settings-text-largest", |s| {
        // The largest text size: everything a quarter larger, the window's room a fifth less.
        *s = crate::books::scenes::family(Route::Settings);
        s.text_size = theme::TextSize::Largest;
    }),
    ("settings-log-copied", |s| {
        // "Copy log" was pressed: how many lines went to the clipboard.
        *s = crate::books::scenes::family(Route::Settings);
        s.settings.log_copied = Some(212);
    }),
    ("notice", |s| {
        *s = App::scene(demo::data(), Route::Settings);
        s.notice = Some(
            "Money couldn't read the book \u{201c}Theo\u{201d} (not valid JSON: expected value at line 1 column 1). Its file \
             has been kept, unchanged, as /Users/you/Library/Application Support/Money/Books/Theo.json.corrupt-\
             20261120-091500."
                .into(),
        );
    }),
];

impl App {
    /// The currency list's choice: the book's code and symbol change together, in one edit.
    /// A code that isn't in the list changes nothing.
    pub fn set_currency(&mut self, code: &str) {
        let Some(currency) = Currency::by_code(code) else { return };
        if self.data.currency() != Some(currency) || self.data.symbol() != currency.symbol {
            self.edit(|d| d.set_currency(currency));
        }
    }

    /// The open book's colour.
    pub fn set_book_color(&mut self, color: crate::model::BookColor) {
        if self.data.settings.color != color {
            self.edit(|d| d.settings.color = color);
        }
    }

    /// The open book's icon.
    pub fn set_book_icon(&mut self, icon: crate::model::BookIcon) {
        if self.data.settings.icon != icon {
            self.edit(|d| d.settings.icon = icon);
        }
    }
}

/// A label on the left, the setting on the right, a hairline above.
fn line(k: &Kit, pad: f32, key: &str, label: &str, value: El) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .gap(16.0)
        .py(pad)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
        .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_muted).w(200.0).shrink().min_w(110.0))
        .child(value.grow(1.0).shrink().min_w(0.0))
}

fn heading(k: &Kit, title: &str, action: Option<El>) -> El {
    row().w_full().min_h(24.0).items_center()
        .child(text(title.to_owned()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .children(action)
}

fn group(k: &Kit, key: &str, title: &str) -> El {
    card(k).key(key.to_owned()).px(theme::GROUP_PAD).pt(theme::GROUP_TOP).pb(8.0)
        .child(heading(k, title, None).mb(12.0))
}

fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in folder" }
}

fn this_book(s: &App, k: &Kit, layer: &mut Vec<El>, pad: f32) -> El {
    let name = s.book_name().to_owned();
    let rename_target = name.clone();
    let rename = buttons::section_action("Rename").disabled(s.folder_read_only())
        .on_press(move |s: &mut App, _: &mut Tx| s.open_rename_book(&rename_target))
        .build(k)
        .key("settings/rename");
    let name_row = row()
        .gap(8.0)
        .items_center()
        .child(book_tile(k, s.book_color(), s.book_icon(), 24.0))
        .child(text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0).help(name.clone()))
        .child(rename);
    let colours = color_choice(k, "settings/color", s.book_color(), |s: &mut App, c| s.set_book_color(c));
    let icons_row = icon_choice(k, "settings/icon", s.book_icon(), s.book_color(), |s: &mut App, i| s.set_book_icon(i));
    // `CODE symbol` rows, by code. A file that doesn't say its currency shows none chosen.
    let options = CURRENCIES.iter().map(|x| SelectOption::new(x.code, x.label()));
    let pick = Select::options("settings/currency-pick", options).disabled(crate::ui::edits::locked())
        .appearance(SelectAppearance::Field)
        .label("Currency")
        .placeholder("Choose a currency")
        .width(140.0)
        .current(s.data.currency().map(|x| x.code))
        .open_state(&s.settings.currency_menu, |s: &mut App| &mut s.settings.currency_menu)
        // Thirty rows and about seven show: the list opens on the book's currency (the kit
        // focuses the chosen row but leaves the list at its top).
        .on_toggle_tx(|s: &mut App, tx: &mut Tx| {
            if let Some(chosen) = s.data.currency() {
                tx.scroll_center_in_instant("settings/currency-pick-content", format!("settings/currency-pick-option-{}", chosen.code));
            }
        })
        .on_choose(|s: &mut App, code: &str, _: &mut Tx| s.set_currency(code))
        .build(k, layer)
        .key("settings/currency-pick-trigger");
    let example = if s.hide_amounts {
        "Amounts are hidden while privacy mode is on.".to_owned()
    } else {
        format!(
            "Amounts look like {} and {}.",
            Money::from_cents(123_456).format(s.money_fmt()),
            Money::from_cents(-123_456).format(s.money_fmt())
        )
    };
    let currency = row().gap(12.0).items_center().flex_wrap().child(pick).child(text(example).font(k.ty.small).color(k.c.text_muted).wrap().shrink().min_w(0.0));
    let file = match (s.book_path().or_else(|| s.books.folder().map(|f| f.join(file_name(&name)))), s.saves()) {
        (Some(path), saves) => {
            let listed = s.books.list.iter().find(|b| b.name == name);
            let mut facts = Vec::new();
            if let Some(b) = listed {
                facts.push(size_words(b.size));
                if let Some(t) = b.modified {
                    facts.push(format!("last changed {}", when(t, s.today)));
                }
            }
            if !saves && s.books.root.is_none() && s.books.shown_folder.is_none() {
                facts.push("changes aren't being saved".into());
            }
            let reveal_to = path.clone();
            let reveal = buttons::section_action(reveal_label())
                .icon(&icons::FOLDER)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    if let Err(e) = tx.reveal_path(&reveal_to) {
                        s.log.line("app", format!("{} couldn't be shown in Finder ({e})", reveal_to.display()));
                    }
                })
                .build(k)
                .key("settings/reveal");
            // An encrypted book's copy is encrypted too, with the same password.
            let export = buttons::section_action("Export a copy").disabled(s.folder_read_only())
                .on_press(|s: &mut App, tx: &mut Tx| s.export_copy(tx))
                .build(k)
                .key("settings/export");
            let mut c = col()
                .gap(8.0)
                .child(text(shorten_home(&path.display().to_string())).font(theme::tabular(k.ty.mono)).color(k.c.text_base).selectable(true).wrap());
            if !facts.is_empty() {
                c = c.child(text(facts.join(" \u{b7} ")).font(k.ty.small).color(k.c.text_muted));
            }
            let csv = buttons::section_action("Export CSV")
                .icon(&icons::FILE)
                .disabled(s.read_only());
            let csv = if s.read_only() { csv.help(crate::csv::NEWER) } else { csv };
            let csv = csv.on_press(|s: &mut App, _: &mut Tx| s.open_csv_export(None))
                .build(k)
                .key("settings/export-csv");
            c = c.child(row().w_full().flex_wrap().gap(8.0).child(reveal).child(export).child(csv));
            if s.hide_amounts {
                c = c.child(text("Exported copies and CSV files contain the full figures.").font(k.ty.small).color(k.c.text_muted).wrap());
            }
            match &s.books.exported {
                Some(Ok(dest)) => c = c.child(text(format!("Exported a copy to {}.", shorten_home(dest))).font(k.ty.small).color(k.c.text_muted).wrap().role("status")),
                Some(Err(e)) => c = c.child(text(e.clone()).font(k.ty.small).color(k.c.danger.fg).wrap().role("alert")),
                None => {}
            }
            c
        }
        (None, _) => col().child(text("Changes are not being saved in this session.").font(k.ty.ui).color(k.c.text_muted).wrap()),
    };
    group(k, "settings/book", "This book")
        .child(line(k, pad, "settings/name", "Name", name_row))
        .child(line(k, pad, "settings/colour", "Colour", colours))
        .child(line(k, pad, "settings/icon-line", "Icon", icons_row))
        .child(line(k, pad, "settings/currency", "Currency", currency))
        .child(line(k, pad, "settings/password", "Password", security::password(s, k, layer)))
        .child(line(k, pad, "settings/prices", "Prices", security::prices(s, k, layer)))
        .child(line(k, pad, "settings/file", "File", file))
        .children((!s.folder_read_only()).then(|| line(k, pad, "settings/book-backups", "Backups", crate::backups::settings_lines::book_line(s, k))))
}

/// All books' "Last changed": "Today, 10:44 AM" is its longest.
const CHANGED_W: f32 = 112.0;

/// `roomy`: the page is wide enough for the size and date columns too. Near the smallest
/// window only the book, its file and its actions fit.
fn all_books(s: &App, k: &Kit, layer: &mut Vec<El>, roomy: bool, pad: f32) -> El {
    // A new book is another book: on while this one can't be changed.
    let new = { let _looking = crate::ui::edits::looking(); buttons::section_add("New book") }.disabled(s.folder_read_only()).on_press(|s: &mut App, _: &mut Tx| s.open_new_book()).build(k).key("settings/new-book");
    let entries = crate::books::switcher::entries(s);
    let can_open = |e: &crate::books::switcher::Entry| !e.open && (e.net_worth.is_some() || e.protection.is_some());
    // One width for the header and every row: what the buttons take in the fullest row.
    let actions_w = if entries.iter().any(can_open) { 184.0 } else { 128.0 };
    let head = |t: &str, w: Option<f32>, end: bool| {
        let t = text(t.to_owned()).font(k.ty.small).color(k.c.text_muted);
        let t = if end { t.align(rune::Align::End) } else { t };
        match w {
            Some(w) => t.w(w),
            None => t.grow(1.0).w(0.0),
        }
    };
    let header = roomy.then(|| row()
        .w_full()
        .py(8.0)
        .gap(12.0)
        .child(head("Book", None, false))
        .child(head("File", Some(150.0), false))
        .child(head("Size", Some(64.0), true))
        .child(head("Last changed", Some(CHANGED_W), false))
        .child(row().w(actions_w).a11y_hidden()));
    let rows = entries.into_iter().map(|e| {
        let listed = s.books.list.iter().find(|b| b.name == e.name);
        let file = file_name(&e.name);
        let filename = || text(file.clone()).font(theme::tabular(k.ty.mono)).color(k.c.text_muted)
            .help_when_truncated(file.clone()).single_line().truncate().shrink().min_w(0.0);
        let mut name = row()
            .gap(8.0)
            .items_center()
            .child(text(e.name.clone()).help(e.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0));
        if e.open {
            name = name.child(row().gap(4.0).items_center()
                .child(icon(&icons::CHECK, 12.0).color(k.c.text_accent).a11y_hidden())
                .child(text("Open").font(k.ty.small).color(k.c.text_muted)));
        }
        if let Some(protection) = e.protection {
            // Nothing is wrong with it, and it can be opened.
            name = name.child(
                row()
                    .gap(4.0)
                    .items_center()
                    .child(rune::icon(&icons::LOCK, 12.0).color(k.c.text_muted))
                    .child(text(protection.label()).font(k.ty.small).color(k.c.text_muted)),
            );
        } else if e.net_worth.is_none() {
            name = name.child(text("Unavailable").font(k.ty.small).color(k.c.danger.fg));
        }
        let size = listed.map(|b| size_words(b.size)).unwrap_or_default();
        let changed = listed.and_then(|b| b.modified).map(|t| when(t, s.today)).unwrap_or_default();
        let (r, d, o) = (e.name.clone(), e.name.clone(), e.name.clone());
        let mut actions = row().w(actions_w).gap(8.0).justify_end().items_center();
        if can_open(&e) {
            actions = actions.child(
                buttons::section_action("Open").on_press(move |s: &mut App, _: &mut Tx| s.switch_book(&o)).build(k).key(format!("settings/books/{}/open", e.name)),
            );
        }
        actions = actions
            .child(buttons::section_action("Rename").disabled(s.folder_read_only()).on_press(move |s: &mut App, _: &mut Tx| s.open_rename_book(&r)).build(k).key(format!("settings/books/{}/rename", e.name)))
            .child(buttons::build_danger(
                buttons::section_danger("Delete").disabled(s.folder_read_only()).on_press(move |s: &mut App, _: &mut Tx| s.open_delete_book(&d)),
                k,
            ).key(format!("settings/books/{}/delete", e.name)));
        row()
            .key(format!("settings/books/{}", e.name))
            .w_full()
            .py(pad)
            .gap(12.0)
            .items_center()
            .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
            .child(row().grow(1.0).w(0.0).gap(8.0).items_center()
                .child(book_tile(k, e.color, e.icon, 24.0))
                .child(col().grow(1.0).w(0.0).gap(4.0)
                    .child(name.w_full())
                    .children((!roomy).then(filename))))
            .children(roomy.then(|| row().w(150.0).child(filename())))
            .children(roomy.then(|| text(size).font(theme::tabular(k.ty.ui)).color(k.c.text_base).w(64.0).align(rune::Align::End)))
            .children(roomy.then(|| text(changed).font(k.ty.ui).color(k.c.text_base).w(CHANGED_W).single_line().truncate()))
            .child(actions)
    });
    let folder = s.books.folder();
    let mut foot = row()
        .w_full()
        .px(theme::GROUP_PAD)
        .py(12.0)
        .gap(12.0)
        .items_center()
        .fill(theme::tint(k))
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
        .child(icon(&icons::FOLDER, 16.0).color(k.c.icon_muted))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(4.0)
                .child(
                    text(folder.as_ref().map(|f| format!("{}/", shorten_home(&f.display().to_string()))).unwrap_or_else(|| "No folder: changes aren't being saved.".into()))
                        .font(theme::tabular(k.ty.mono))
                        .color(k.c.text_base)
                        .selectable(true)
                        .wrap(),
                ),
        )
        .child(info(
            s,
            k,
            layer,
            "settings/folder-info",
            "About the Books folder",
            "One file per book, and this folder is the whole list. A book with receipts has a folder beside its file, such as \u{201c}Home Receipts\u{201d}. Copy both to back that book up. To move a book to another Mac, copy both there, side by side, and choose Import a Money file\u{2026} from the File menu.",
        ));
    if let Some(f) = folder {
        foot = foot.child(
            buttons::section_action(reveal_label())
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    if let Err(e) = tx.reveal_path(&f) {
                        s.log.line("app", format!("{} couldn't be shown in Finder ({e})", f.display()));
                    }
                })
                .build(k)
                .key("settings/reveal-folder"),
        );
    }
    card(k)
        .key("settings/books")
        .clip_rounded(k.radius.lg)
        .child(col().w_full().px(theme::GROUP_PAD).pt(theme::GROUP_TOP)
            .child(heading(k, "All books", Some(new)).mb(if roomy { 4.0 } else { 12.0 }))
            .children(header)
            .children(rows))
        .child(foot)
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    // The Backups page is Settings' own sub-page (Settings stays selected in the sidebar).
    if s.backups.page {
        return crate::backups::view(s, cx, k, layer);
    }
    let layout = crate::ui::Layout::new(s, cx);
    let pad = if layout.height < 640.0 { 8.0 } else if layout.expansive() { 16.0 } else { 12.0 };
    let book = this_book(s, k, layer, pad);
    // Leave room for File, Size and Last changed whenever both panels fit.
    const FULL_TABLE: f32 = 838.0;
    let available = layout.width - layout.gap();
    let left = (available * 0.48).round().min((available - FULL_TABLE).max(590.0));
    let right = available - left;
    let books = all_books(s, k, layer, layout.width >= FULL_TABLE, pad);
    let mac = mac::this_mac(s, k, layer, pad);
    let bar = TopBar::new("Settings");
    if layout.wide() && right >= FULL_TABLE {
        let other = col().gap(layout.gap()).child(books).child(mac);
        return bar.over(layout.page(k, "settings", layout.gap(), [layout.columns(book, left, other)]));
    }
    bar.over(page(k, layout, "settings", [book, books, mac]))
}
