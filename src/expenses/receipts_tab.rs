//! The Receipts tab on Spending: every bill the period, scope, category and tags let through,
//! with its receipts' pictures, then those whose files can't be found, then those that never
//! had one, each with Attach file. It takes the page as Flow does, and builds only what is
//! near the screen, so a list of years opens like a list of days.
//!
//! Keys: `expenses/receipts` with `…/total`, `…/with`, `…/lost`, `…/without`; a card
//! `…/card-{bill}`, a file `…/file-{id}`, `…/attach-{bill}`; `expenses/export-receipts`.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::summary::bill_category_summary;
use crate::app::App;
use crate::books::receipts::Lost;
use crate::model::attachments::{Attachment, ReceiptList, ReceiptRow, total};
use crate::model::spending::Window;
use crate::model::{AttachmentId, Bill, Data, Money};
use crate::receipts::draw::{Key, Source};
use crate::receipts::{Target, attaching};
use crate::ui::{Layout, MoneyText, badges, buttons, chip, icons, theme};

/// What is under the charts on Spending.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lower {
    #[default]
    Bills,
    /// Month by category.
    Grid,
    Payees,
    /// Takes the charts' place too.
    Receipts,
}

impl Lower {
    /// In the tabs' order.
    pub const ALL: [Lower; 4] = [Lower::Bills, Lower::Grid, Lower::Payees, Lower::Receipts];
}

const CARD_MIN: f32 = 264.0;
const CARD_H: f32 = 272.0;
const PICTURE_H: f32 = 168.0;
const ROW_H: f32 = 56.0;
const GAP: f32 = 16.0;

pub fn file_key(id: AttachmentId) -> String {
    format!("expenses/receipts/file-{id}")
}

impl App {
    /// The tab's bills, worked out once for what it shows now.
    pub fn receipt_list(&self) -> Rc<ReceiptList> {
        let ui = &self.expenses;
        let full = self.data.window_for(ui.choice(self.today), self.today, &ui.tags).full;
        self.receipts.list.get_or_compute((self.data_revision, self.receipts.revision, full, ui.scope, ui.category, ui.tags.clone()), || {
            self.data.receipt_list(full, ui.scope, ui.category, &ui.tags, |a| self.receipt_lost(a).is_none())
        })
    }

    /// The tab was just chosen: its files are looked for, in case any moved.
    pub fn receipts_tab_shown(&mut self) {
        self.receipts.problem = None;
        self.receipts.said = None;
        if self.expenses.lower == Lower::Receipts {
            self.look_for_receipts();
        }
    }
}

/// `1 of 4 bills has no receipt`, `2 of 14 bills have no receipt`.
pub fn without_words(n: usize, of: usize) -> String {
    format!("{n} of {} {} no receipt", crate::model::book::plural(of, "bill"), if n == 1 { "has" } else { "have" })
}

/// `1 bill’s file can’t be found`.
fn lost_words(list: &ReceiptList, any_there: bool) -> String {
    let what = if any_there { "opened" } else { "found" };
    match list.lost.len() {
        1 => format!("1 bill\u{2019}s receipt can\u{2019}t be {what}"),
        n => format!("{n} bills\u{2019} receipts can\u{2019}t be {what}"),
    }
}

/// The head's end on this tab: Export receipts.
pub fn export_button(k: &Kit, list: &ReceiptList) -> El {
    Button::new("Export receipts").variant(ButtonVariant::Neutral).control_size(ControlSize::Small).icon(&icons::EXPORT)
        .disabled(list.bills() == 0)
        .on_press(|s: &mut App, _: &mut Tx| s.open_receipt_export())
        .build(k).key("expenses/export-receipts")
}

/// A total to the cent, as a claim needs it, in type no wider than its column.
fn amount(s: &App, k: &Kit, value: Money, room: f32, size: f32) -> El {
    let shown = MoneyText::new(value, s.money_fmt()).compact_if_huge().shown();
    let font = |size| theme::tabular(theme::display(size));
    let size = size.min((size * room / crate::ui::layout::text_width(&shown, font(size))).floor().max(13.0));
    text(shown).font(font(size)).color(if !s.hide_amounts && value.is_negative() { crate::ui::loss(k) } else { k.c.text_base }).single_line()
}

fn figures(s: &App, k: &Kit, list: &ReceiptList, width: f32) -> El {
    let compact = width < 785.0;
    let lost = !list.lost.is_empty();
    let all: Money = total(&list.with) + total(&list.lost) + total(&list.without);
    let bills = list.bills();
    let mut parts = vec![("total", format!("Total for {}", super::plural(bills, "bill")), all, true), ("with", "With receipts".to_owned(), total(&list.with), false)];
    if lost {
        parts.push(("lost", "Receipts not found".to_owned(), total(&list.lost), false));
    }
    parts.push(("without", "Without receipts".to_owned(), total(&list.without), false));
    let pad = if compact { 12.0 } else { 24.0 };
    let n = parts.len() as f32;
    let each = (width - (n - 1.0) * (2.0 * pad + 1.0)) / n;
    let mut line = row().key("expenses/receipts/figures").w_full().items_stretch();
    for (i, (key, title, value, major)) in parts.into_iter().enumerate() {
        if i > 0 {
            line = line.child(el().w(1.0).mx(pad).fill(k.c.border_weak).a11y_hidden());
        }
        let key = format!("expenses/receipts/{key}");
        let size = match (compact || lost && width < 1_000.0, major) { (true, _) => 24.0, (_, true) => 40.0, _ => 32.0 };
        line = line.child(col().key(key.clone()).label(format!("{title}: {}", value.format(s.money_fmt()))).grow(1.0).w(0.0).min_w(0.0).gap(4.0)
            .child(text(title).font(k.ty.ui_medium).color(k.c.text_muted).single_line().truncate())
            .child(row().w_full().h(if compact { 32.0 } else { 48.0 }).items_center().child(amount(s, k, value, each, size))));
    }
    line
}

/// One file on a card: its picture over its name.
fn file(s: &App, k: &Kit, a: &Attachment, w: f32) -> El {
    let key = Key { file: a.stored_name().unwrap_or_default(), page: 0, large: false };
    let id = a.id;
    let words = match s.receipt_lost(a) {
        Some(Lost::Missing) => format!("{}, not found", a.name),
        Some(_) => format!("{}, can\u{2019}t be opened", a.name),
        None => a.name.clone(),
    };
    let tile = col().key(file_key(id)).w(w).gap(8.0).items_center().radius(k.radius.sm)
        .role("button").label(format!("Open {words}")).cursor(rune::Cursor::Pointer).focusable(true).press_on_return()
        .hover_fill(k.c.hover).press_fill(k.c.pressed)
        .on_press(move |s: &mut App, tx: &mut Tx| s.view_tab_receipt(id, tx))
        .child(crate::receipts::tile(s, k, &key, &Source::Book(Box::new(a.clone())), w, PICTURE_H))
        .child(text(a.name.clone()).font(k.ty.ui_medium).color(k.c.text_accent).single_line().truncate().max_w(w).help_when_truncated(a.name.clone()));
    k.focus_ring(tile, 2.0, 2.0)
}

/// `of $120.00`, when only part of a split bill counts.
fn whole_words(s: &App, r: &ReceiptRow, b: &Bill) -> Option<String> {
    (r.counted != b.amount).then(|| format!("of {}", MoneyText::new(b.amount, s.money_fmt()).compact_if_huge().shown()))
}

/// A bill and its files.
fn card(s: &App, k: &Kit, r: &ReceiptRow, w: f32) -> El {
    let Some(b) = s.data.bills.get(r.at).filter(|b| b.id == r.bill) else { return el().w(w).h(CARD_H) };
    let id = b.id;
    let name = if b.payee.is_empty() { bill_category_summary(&s.data, b) } else { b.payee.clone() };
    let whole = whole_words(s, r, b);
    let head = row().key(format!("expenses/receipts/bill-{id}")).w_full().h(44.0).px(8.0).gap(8.0).items_center().radius(k.radius.sm)
        .role("button").label(format!("Edit bill, {name}, {}", b.date.short())).cursor(rune::Cursor::Pointer).focusable(true).press_on_return()
        .hover_fill(k.c.hover).press_fill(k.c.pressed)
        .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_bill_focused(id, tx))
        .child(badges::bill(k, &bill_category_summary(&s.data, b), &b.payee).disc(24.0))
        .child(col().grow(1.0).shrink().min_w(0.0)
            .child(text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(name))
            .child(text(b.date.short()).font(k.ty.small).color(k.c.text_muted).single_line()))
        .child(col().items_end()
            .child(MoneyText::new(r.counted, s.money_fmt()).compact_if_huge().style(k.ty.ui_medium).build(k))
            .children(whole.map(|w| text(w).font(theme::tabular(k.ty.small)).color(k.c.text_muted).single_line())));
    let head = crate::ui::describe_row(head);
    // As many files as fit, the rest behind a count that opens the first of them.
    let inner = w - 24.0;
    let fits = (((inner + 12.0) / (110.0 + 12.0)).floor() as usize).max(2);
    let shown = if b.files.len() > fits { fits - 1 } else { b.files.len() };
    let slots = if b.files.len() > fits { fits } else { b.files.len().max(1) };
    let each = ((inner - 12.0 * (slots as f32 - 1.0)) / slots as f32).min(150.0).floor();
    let mut files = row().w_full().gap(12.0).justify_center().children(b.files.iter().take(shown).map(|a| file(s, k, a, each)));
    if let Some(next) = b.files.get(shown) {
        let (id, more) = (next.id, format!("{} more", b.files.len() - shown));
        let lost = b.files.iter().skip(shown).filter(|a| s.receipt_lost(a).is_some()).count();
        let lost = (lost > 0).then(|| format!("{lost} can\u{2019}t be shown"));
        files = files.child(k.focus_ring(col().gap(4.0).key(format!("expenses/receipts/more-{}", b.id)).w(each).h(PICTURE_H).center().radius(k.radius.sm).fill(theme::tint(k)).border(1.0, k.c.border_weak)
            .role("button").label(format!("{more} files{}", lost.as_ref().map(|l| format!(", {l}")).unwrap_or_default())).cursor(rune::Cursor::Pointer).focusable(true).press_on_return().hover_fill(k.c.hover)
            .on_press(move |s: &mut App, tx: &mut Tx| s.view_tab_receipt(id, tx))
            .child(text(more).font(k.ty.ui_medium).color(k.c.text_accent))
            .children(lost.map(|l| text(l).font(k.ty.small).color(k.c.text_muted).single_line())), 2.0, 2.0));
    }
    col().key(format!("expenses/receipts/card-{id}")).w(w).h(CARD_H).px(12.0).py(12.0).gap(8.0).radius(k.radius.lg).fill(theme::tint(k)).border(1.0, k.c.border_weak).child(head).child(files)
}

/// A bill without a file to show: with Attach file, and why when it has some.
fn plain(s: &App, k: &Kit, r: &ReceiptRow, width: f32) -> El {
    let Some(b) = s.data.bills.get(r.at).filter(|b| b.id == r.bill) else { return el().h(ROW_H) };
    let id = b.id;
    let wide = width >= 682.0;
    let name = if b.payee.is_empty() { bill_category_summary(&s.data, b) } else { b.payee.clone() };
    let second = match b.files.first() {
        Some(a) => Some(match s.receipt_lost(a) {
            Some(Lost::Damaged) => format!("{} {} damaged", files_words(b), if b.files.len() == 1 { "is" } else { "are" }),
            Some(Lost::Denied) => format!("Money can\u{2019}t open {}", files_words(b)),
            _ => format!("Receipt not found: {}", files_words(b)),
        }),
        None => (!b.note.is_empty()).then(|| b.note.clone()),
    };
    let busy = attaching(s, id);
    let action = match b.files.first() {
        Some(a) => {
            let first = a.id;
            buttons::section_action("Open").on_press(move |s: &mut App, tx: &mut Tx| s.view_tab_receipt(first, tx)).build(k).key(file_key(first))
        }
        None => buttons::row_edit(if busy { "Attaching\u{2026}" } else { "Attach file" }).icon(&icons::PAPERCLIP).disabled(busy || crate::ui::edits::locked() || s.read_only())
            .on_press(move |s: &mut App, tx: &mut Tx| s.choose_receipts(Target::Bill(id), tx)).build(k).key(format!("expenses/receipts/attach-{id}")),
    };
    let mut line = row().key(format!("expenses/receipts/plain-{id}")).w_full().h(ROW_H).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
    line = line.child(text(b.date.short()).font(k.ty.ui).color(k.c.text_base).single_line().w(if wide { 112.0 } else { 88.0 }));
    line = line.child(row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_center()
        .child(badges::bill(k, &bill_category_summary(&s.data, b), &b.payee).disc(24.0))
        .child(col().grow(1.0).w(0.0).min_w(0.0)
            .child(text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(name))
            .children(second.map(|w| text(w.clone()).font(k.ty.small).color(k.c.text_muted).single_line().truncate().help_when_truncated(w)))));
    if wide {
        line = line.child(text(bill_category_summary(&s.data, b)).font(k.ty.ui).color(k.c.text_base).single_line().truncate().w(width * 0.15))
            .child(row().w(width * 0.15).gap(4.0).items_center().clip_rounded(0.0).label(b.tags.join(", "))
                .children(b.tags.iter().map(|t| chip::Chip::<App>::new(t.clone()).shrink_to(48.0).build(k).key(format!("tag-{}", crate::model::tags::tag_key(t))))));
    }
    line.child(col().w(96.0).items_end()
        .child(MoneyText::new(r.counted, s.money_fmt()).compact_if_huge().style(k.ty.ui_medium).build(k))
        .children(whole_words(s, r, b).map(|w| text(w).font(theme::tabular(k.ty.small)).color(k.c.text_muted).single_line()))).child(row().w(112.0).justify_end().child(action))
}

fn files_words(b: &Bill) -> String {
    match b.files.as_slice() {
        [one] => one.name.clone(),
        many => crate::model::book::plural(many.len(), "file"),
    }
}

fn heading(k: &Kit, key: &str, words: String, warn: bool, under: Option<String>) -> El {
    col().key(format!("expenses/receipts/{key}-head")).w_full().gap(4.0)
        .child(row().gap(8.0).items_center()
            .children(warn.then(|| icon(&icons::WARNING, 16.0).color(k.c.warning.fg).a11y_hidden()))
            .child(text(words).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading")))
        .children(under.map(|u| text(u).font(k.ty.ui).color(k.c.text_muted).wrap()))
}

/// The tab's page, under the tabs.
pub fn body(s: &App, d: &Data, k: &Kit, w: &Window, list: &Rc<ReceiptList>, layout: Layout) -> El {
    let width = layout.width;
    let ui = &s.expenses;
    let mut page = col().key("expenses/receipts").w_full().gap(24.0);
    if let Some(p) = &s.receipts.problem {
        page = page.child(crate::ui::Banner::error_alert(k, p).key("expenses/receipts/problem"));
    }
    if let Some(said) = &s.receipts.said {
        page = page.child(text(said.clone()).font(k.ty.ui).color(k.c.text_muted).role("status").key("expenses/receipts/said"));
    }
    if list.bills() == 0 {
        let what = ui.category.and_then(|c| d.category(c)).map_or("bills".to_owned(), |c| format!("{} bills", c.name));
        let tagged = if ui.tags.is_active() { format!(" tagged {}", ui.tags.words()) } else { String::new() };
        return page.child(text(format!("No {what}{tagged} {}.", w.in_words())).font(k.ty.ui).color(k.c.text_muted).wrap().key("expenses/receipts/none").py(16.0));
    }
    page = page.child(figures(s, k, list, width));
    if !list.with.is_empty() {
        let columns = ((width + GAP) / (CARD_MIN + GAP)).floor().clamp(1.0, 6.0) as usize;
        let card_w = ((width - GAP * (columns as f32 - 1.0)) / columns as f32).floor();
        let (keys, rows, kit) = (list.clone(), list.clone(), k.clone());
        let grid = col().key("expenses/receipts/cards").w_full().growth(rune::GrowthSpec::default()).virtual_rows(
            list.with.len().div_ceil(columns),
            CARD_H + GAP,
            move |_: &App, i| Cow::Owned(format!("cards-{}", keys.with[i * columns].bill)),
            move |s: &App, i| row().w_full().h(CARD_H + GAP).gap(GAP).items_start().children(rows.with.iter().skip(i * columns).take(columns).map(|r| card(s, &kit, r, card_w))),
        );
        let words = format!("{} on {}", super::plural(list.files, "file"), super::plural(list.with.len(), "bill"));
        // (A bill whose every file is lost is told of below.)
        let lost = list.with.iter().filter_map(|r| s.data.bills.get(r.at)).flat_map(|b| &b.files).filter(|a| s.receipt_lost(a).is_some()).count();
        let under = (lost > 0).then(|| format!("{} can\u{2019}t be found or opened. Money looked in {}.", super::plural(lost, "file"), crate::receipts::viewer::folder_words(s)));
        page = page.child(col().key("expenses/receipts/files").w_full().gap(12.0).child(heading(k, "files", words, false, under)).child(grid));
    }
    let section = |key: &'static str, rows: fn(&ReceiptList) -> &Vec<ReceiptRow>, head: El| {
        let (keys, shown, kit) = (list.clone(), list.clone(), k.clone());
        let lines = col().key(format!("expenses/receipts/{key}-rows")).w_full().growth(rune::GrowthSpec::default()).virtual_rows(
            rows(list).len(),
            ROW_H,
            move |_: &App, i| Cow::Owned(format!("plain-{}", rows(&keys)[i].bill)),
            move |s: &App, i| plain(s, &kit, &rows(&shown)[i], width),
        );
        col().key(format!("expenses/receipts/{key}-section")).w_full().gap(12.0).child(head).child(col().w_full().border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak).child(lines))
    };
    if !list.lost.is_empty() {
        let any_there = list.lost.iter().filter_map(|r| s.data.bills.get(r.at)).flat_map(|b| &b.files).any(|a| s.receipt_lost(a).is_some_and(|l| l != Lost::Missing));
        let under = format!("Money looked in {}. The bills are as they were. If you put the files back, the receipts show again.", crate::receipts::viewer::folder_words(s));
        page = page.child(section("lost", |l| &l.lost, heading(k, "lost", lost_words(list, any_there), true, Some(under))));
    }
    if !list.without.is_empty() {
        page = page.child(section("without", |l| &l.without, heading(k, "without", without_words(list.without.len(), list.bills()), true, None)));
    }
    page
}
