//! The book switcher: the open book's colour and name, first in the sidebar (or in the toolbar
//! when the sidebar is hidden). Pressed, it lists the books, each with its net worth and a tick
//! on the open one, a line adding them up, then New book…, Import a Money file… and Manage
//! books…
//!
//! Keys: the trigger is `books/switcher` (`books/switcher-bar` in the toolbar), its menu
//! `books/menu`, a book's row `books/menu/book-{name}`, and the commands `books/menu/new`,
//! `books/menu/import`, `books/menu/manage`.

use rune::{El, Tx, icon, row, text};
use rune_kit::{Kit, Menu, MenuItem};

use crate::app::{App, Route};
use super::folder::ReadError;
use crate::model::{BookColor, BookIcon, Money};
use crate::ui::book::book_tile;
use crate::ui::{icons, theme};

/// Only say "Locked" when the app knows it will ask again. After relaunch a
/// protected book may still open with a remembered unlock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    Locked,
    Protected,
}

impl Protection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Locked => "Locked",
            Self::Protected => "Protected",
        }
    }
}

/// One line of the menu: a book, its colour, its icon and net worth.
pub struct Entry {
    pub name: String,
    pub color: BookColor,
    pub icon: BookIcon,
    /// `None` when its file can't be read, or is locked.
    pub net_worth: Option<Money>,
    /// When only its name, colour and icon are known.
    pub protection: Option<Protection>,
    pub symbol: String,
    /// The book's currency code; empty when it can't be read or its file doesn't say.
    pub code: String,
    pub open: bool,
}

impl Entry {
    /// Whether this book and `other` are in the same currency: the same code (and symbol).
    /// The symbol alone never says so (`$` is the US dollar and eight others), and a book
    /// whose file names no currency is in none.
    fn same_currency(&self, other: &Entry) -> bool {
        !self.code.is_empty() && self.code == other.code && self.symbol == other.symbol
    }
}

/// The books as the menu lists them: the folder's, with the open book's figures from memory.
pub fn entries(s: &App) -> Vec<Entry> {
    let mut out: Vec<Entry> = s
        .books
        .list
        .iter()
        .map(|b| {
            let open = s.book.as_deref() == Some(b.name.as_str());
            match (&b.summary, open) {
                (_, true) if s.is_locked() => Entry { name: b.name.clone(), color: s.book_color(), icon: s.book_icon(), net_worth: None, symbol: String::new(), code: String::new(), open, protection: Some(Protection::Locked) },
                (_, true) => Entry {
                    name: b.name.clone(),
                    color: s.book_color(),
                    icon: s.book_icon(),
                    net_worth: Some(s.data.current_totals().net_worth),
                    symbol: s.symbol().to_owned(),
                    code: s.data.currency_code(),
                    open,
                    protection: None,
                },
                (Ok(sum), false) => Entry { name: b.name.clone(), color: sum.color, icon: sum.icon, net_worth: Some(sum.net_worth), symbol: sum.symbol.clone(), code: sum.code.clone(), open, protection: None },
                (Err(ReadError::Locked { color, icon, .. }), false) => {
                    let protection = Some(if b.known_locked { Protection::Locked } else { Protection::Protected });
                    Entry { name: b.name.clone(), color: *color, icon: *icon, net_worth: None, symbol: String::new(), code: String::new(), open, protection }
                }
                (Err(_), false) => Entry { name: b.name.clone(), color: BookColor::Slate, icon: BookIcon::default(), net_worth: None, symbol: String::new(), code: String::new(), open, protection: None },
            }
        })
        .collect();
    // The open book is always listed, even before the folder has been read.
    if let Some(name) = &s.book
        && !out.iter().any(|e| e.open)
    {
        let locked = s.is_locked();
        let net_worth = (!locked).then(|| s.data.current_totals().net_worth);
        out.push(Entry { name: name.clone(), color: s.book_color(), icon: s.book_icon(), net_worth, symbol: s.symbol().to_owned(), code: s.data.currency_code(), open: true, protection: locked.then_some(Protection::Locked) });
        out.sort_by_key(|e| e.name.to_lowercase());
    }
    out
}

/// "All three together $498,382": the books' net worths added up, when they share a currency:
/// the same currency code, never just the same symbol (a US-dollar book and a Canadian-dollar
/// one both write `$`). When a protected book's figure is hidden the line says how
/// many books it leaves out.
pub fn together(all: &[Entry]) -> Option<(String, Money, String)> {
    let open: Vec<&Entry> = all.iter().filter(|e| e.protection.is_none()).collect();
    let hidden = all.len() - open.len();
    if hidden > 0 {
        if open.len() < 2 || open.iter().any(|e| e.net_worth.is_none() || !e.same_currency(open[0])) {
            return None;
        }
        let total = open.iter().filter_map(|e| e.net_worth).fold(Money::ZERO, |a, b| a + b);
        let kind = if all.iter().any(|e| e.protection == Some(Protection::Protected)) { "protected" } else { "locked" };
        let words = format!("{} open books together \u{b7} {hidden} {kind}, not counted", open.len());
        return Some((words, total, open[0].symbol.clone()));
    }
    let list = all;
    if list.len() < 2 {
        return None;
    }
    let first = list.first()?;
    if list.iter().any(|e| e.net_worth.is_none() || !e.same_currency(first)) {
        return None;
    }
    let symbol = first.symbol.clone();
    let total = list.iter().filter_map(|e| e.net_worth).fold(Money::ZERO, |a, b| a + b);
    let words = match list.len() {
        2 => "Both together".to_owned(),
        3 => "All three together".to_owned(),
        n => format!("All {n} together"),
    };
    Some((words, total, symbol))
}

/// The switcher. `bar`: the toolbar's compact pill (the sidebar is hidden).
pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>, bar: bool) -> El {
    let key = if bar { "books/switcher-bar" } else { "books/switcher" };
    let color = s.book_color();
    let name = text(s.book_name().to_owned()).font(theme::SWITCHER_NAME).color(k.c.text_base).single_line().truncate();
    let mut trigger = row()
        .gap(if bar { 7.0 } else { 12.0 })
        .items_center()
        .role("button")
        .label(format!("Book: {}", s.book_name()))
        .help("Switch book")
        .focusable(true)
        .expanded(s.books.switcher_open)
        .on_press(|s: &mut App, _: &mut Tx| s.toggle_switcher())
        .child(book_tile(k, color, s.book_icon(), if bar { 23.0 } else { 35.0 }))
        .child(if bar { name.max_w(88.0).font(k.ty.ui_medium) } else { name.grow(1.0).shrink().min_w(0.0) })
        .child(icon(&icons::UP_DOWN, 14.0).color(k.c.icon_muted));
    trigger = if bar {
        trigger.h(30.0).pl(4.0).pr(6.0).radius(8.0)
    } else {
        trigger.w_full().h(54.0).px(11.0).radius(14.0)
    };
    if s.books.switcher_open {
        trigger = trigger.fill(theme::book_ink(k, color).alpha(if k.dark { 0.2 } else { 0.137 }));
    }
    let trigger = k.focus_ring(k.interactive(trigger), 2.0, 1.0);
    let mut menu = Menu::new(key).trigger(trigger).open(s.books.switcher_open).min_width(224.0).max_width(224.0).on_close(|s: &mut App| s.books.switcher_open = false).group_label("Books");
    let list = entries(s);
    for e in &list {
        let worth = match (e.net_worth, e.protection) {
            (Some(m), _) => m.format_whole(&e.symbol),
            (_, Some(protection)) => protection.label().to_owned(),
            _ => "Can't be read".to_owned(),
        };
        let target = e.name.clone();
        let item = MenuItem::new(e.name.clone())
            .key(format!("books/menu/book-{}", e.name))
            .lead(book_tile(k, e.color, e.icon, 36.0).my(5.0).mr(3.0))
            .description(worth)
            .help(e.name.clone())
            .checked(e.open)
            .state(if e.open { rune_kit::State::Hover } else { rune_kit::State::Rest })
            .on_select(move |s: &mut App| s.switch_book(&target));
        menu = menu.item(item);
    }
    if let Some((words, total, symbol)) = together(&list) {
        menu = menu.separator().custom(
            row()
                .key("books/menu/together")
                .label(format!("{words} {}", total.format_whole(&symbol)))
                .w_full()
                .px(10.0)
                .py(9.0)
                .gap(12.0)
                .child({
                    // "2 open books together", and under it what the total leaves out.
                    let (main, note) = match words.split_once(" \u{b7} ") {
                        Some((main, note)) => (main.to_owned(), Some(note.to_owned())),
                        None => (words.clone(), None),
                    };
                    let mut c = rune::col().grow(1.0).shrink().min_w(0.0).child(text(if note.is_some() { main } else { "All books".to_owned() }).font(k.ty.ui).color(k.c.text_muted).wrap());
                    if let Some(n) = note {
                        c = c.child(text(n).font(k.ty.small).color(k.c.text_muted).wrap());
                    }
                    c
                })
                .child(text(total.format_whole(&symbol)).font(theme::tabular(theme::CARD_LABEL)).color(k.c.text_base).single_line().truncate().shrink()),
        );
    }
    // MenuItem uses icon_base for both the checkmark and stock icons.
    // Keep only the checkmark in this book’s colour.
    let action = |glyph| icon(glyph, k.text_size(14.0)).color(k.c.icon_muted);
    // "Lock Home": only for an encrypted book that is open.
    if s.security().is_some() && !s.is_locked() {
        menu = menu.separator().item(
            MenuItem::new(format!("Lock {}", s.book_name())).key("books/menu/lock").lead(action(&icons::LOCK)).on_select(|s: &mut App| s.lock_now()),
        );
    }
    let mut look = k.clone();
    look.radius.md = 17.0;
    look.c.hover = theme::selected(k);
    look.c.icon_base = theme::book_ink(k, color);
    look.elevation.floating = vec![
        rune::Shadow { y: 3.0, blur: 9.0, color: k.c.black.alpha(0.10), ..Default::default() },
        rune::Shadow { y: 16.0, blur: 40.0, color: k.c.black.alpha(if k.dark { 0.4 } else { 0.16 }), ..Default::default() },
    ];
    look.ty.ui = theme::body(13.3, 475.0, 20.0);
    look.ty.ui_compact = theme::body(13.5, 490.0, 20.0);
    look.ty.small = theme::TOOLBAR_SUBTITLE;
    look.metrics.popup_row = Some(rune_kit::PopupRowMetrics { height: 34.0, radius: 10.0 });
    look.metrics.menu = Some(rune_kit::MenuMetrics {
        fill: Some(theme::pair(k, "#fbfcff", "#252a34")),
        padding: 7.0, border_width: 1.0, border_color: Some(k.c.border_base),
        ..rune_kit::MenuMetrics::kit(k)
    });
    if s.folder_read_only() { return menu.build(&look, layer); }
    menu.separator()
        .item(MenuItem::new("New book…").key("books/menu/new").lead(action(&icons::PLUS)).on_select(|s: &mut App| s.open_new_book()))
        .item(MenuItem::new("Import a Money file…").key("books/menu/import").lead(action(&icons::IMPORT)).on_select_tx(|s: &mut App, tx: &mut Tx| s.open_import(tx)))
        .item(
            MenuItem::new("Manage books…")
                .key("books/menu/manage")
                .lead(action(&icons::SLIDERS))
                .on_select_tx(|s: &mut App, tx: &mut Tx| {
                    s.books.switcher_open = false;
                    s.navigate(Route::Settings);
                    s.land_switch(tx);
                }),
        )
        .build(&look, layer)
}
