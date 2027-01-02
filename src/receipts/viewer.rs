//! One receipt at full size, with its bill: page through its pages and the files beside it,
//! zoom, rename, remove, save a copy. From the bill form it takes the form's place and gives
//! it back; from the Receipts tab it is over the page.
//!
//! Keys: `receipts/viewer`, `…/stage`, `…/previous`, `…/next`, `…/page-back`, `…/page-on`,
//! `…/zoom`, `…/rename` (field `…/name`, `…/rename-save`, `…/rename-cancel`), `…/remove`
//! (`…/remove-confirm`, `…/remove-cancel`), `…/save`, `…/done`. The arrow keys move between
//! files, Page Up and Page Down between pages.

use rune::{El, Key as Press, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Dialog, Kit, TextInput};

use super::draw::{Key, Show, Source, Why};
use super::picture::{paper, picture};
use crate::app::App;
use crate::books::receipts::Lost;
use crate::model::{Money, MoneyFmt};
use crate::ui::{MoneyText, TextDraft, badges, buttons, chip, icons, theme};

pub use super::viewer_actions::folder_words;

const KEY: &str = "receipts/viewer";

/// Where it was opened from, which decides what renaming and removing do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    /// The bill form: they wait for its Save.
    Form,
    /// The Receipts tab: they are saved.
    Tab,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Doing {
    #[default]
    Looking,
    Renaming(Box<Typing>),
    Removing,
}

#[derive(Clone, Debug)]
pub struct Typing(pub TextDraft);

impl PartialEq for Typing {
    fn eq(&self, other: &Typing) -> bool {
        self.0.edit.text == other.0.edit.text
    }
}

pub struct Viewer {
    pub from: From,
    /// The files it pages through: numbers in the form, or `AttachmentId`s.
    pub files: Vec<u64>,
    pub at: usize,
    pub page: usize,
    pub zoomed: bool,
    pub doing: Doing,
    /// What takes the focus once it closes.
    pub back: String,
    /// What saving a copy came to.
    pub said: Option<Result<String, String>>,
    pub(super) scratch: TextDraft,
}

/// The file on show and its bill, wherever they are.
pub struct Shown {
    pub name: String,
    pub key: Key,
    pub source: Source,
    pub payee: String,
    pub facts: String,
    pub tags: Vec<String>,
    pub category: String,
    pub amount: Option<Money>,
}

fn heading(s: &App, k: &Kit, x: &Shown) -> El {
    let fmt: MoneyFmt<'_> = s.money_fmt();
    let title = if x.payee.is_empty() { "No payee".to_owned() } else { x.payee.clone() };
    let facts = row().gap(8.0).items_center().min_w(0.0)
        .child(text(x.facts.clone()).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0))
        .children(x.tags.iter().take(3).map(|t| chip::Chip::<App>::new(t.clone()).max_width(120.0).build(k).key(format!("tag-{}", crate::model::tags::tag_key(t)))));
    row().w_full().gap(12.0).items_center()
        .child(badges::bill(k, &x.category, &x.payee).disc(40.0))
        .child(col().grow(1.0).shrink().min_w(0.0).gap(4.0)
            .child(text(title).font(theme::DIALOG_TITLE).color(k.c.text_base).role("heading").single_line().truncate())
            .child(facts))
        .children(x.amount.map(|a| MoneyText::new(a, fmt).compact_if_huge().style(theme::TILE_FIGURE).build(k)))
}

/// The picture on its ground, or why there is none and where Money looked.
fn stage(s: &App, k: &Kit, v: &Viewer, x: &Shown, w: f32, h: f32) -> El {
    let ground = el().key("receipts/viewer/stage").w_full().h(h).radius(k.radius.lg).fill(k.c.hover).center().role("img").label(x.name.clone());
    let words = |glyph, lines: Vec<String>| {
        col().gap(8.0).items_center().px(24.0).max_w(w)
            .child(icon(glyph, 24.0).color(k.c.icon_muted))
            .children(lines.into_iter().enumerate().map(|(i, l)| {
                text(l).font(if i == 0 { k.ty.ui_medium } else { k.ty.ui }).color(if i == 0 { k.c.text_base } else { k.c.text_muted }).wrap().align(rune::Align::Center)
            }))
    };
    match picture(s, &x.key, &x.source) {
        None => ground.child(words(&icons::EYE_OFF, vec!["Receipts are covered while amounts are hidden".into()])),
        Some(Show::Waiting) => ground.child(text("Opening\u{2026}").font(k.ty.ui).color(k.c.text_muted).role("status")),
        Some(Show::Failed(why)) => {
            let mut lines = vec![why.words().to_owned()];
            match why {
                Why::Lost(Lost::Missing) => lines.push(format!("Money looked in {}. If you put the file back, the receipt shows again.", folder_words(s))),
                Why::Lost(_) => lines.push(format!("It is in {}.", folder_words(s))),
                Why::Unreadable | Why::Unsupported | Why::TooLarge => lines.push("You can save a copy and open it in another app.".into()),
            }
            ground.child(words(if matches!(why, Why::Lost(_)) { &icons::WARNING } else { &icons::FILE }, lines))
        }
        Some(Show::Ready(p)) if v.zoomed => {
            let fit = ((w - 32.0) / p.width as f32).min((h - 32.0) / p.height as f32);
            let scale = (fit * 2.5).min(1.5).max(fit);
            let (pw, ph) = (p.width as f32 * scale, p.height as f32 * scale);
            let sheet = col().padding(16.0).items_center().min_w(w).child(paper(k, p, pw, ph));
            ground.child(k.scroll_bar(
                col().key(format!("receipts/viewer/zoom-{}-{}", x.key.file, x.key.page)).w_full().h_full().scroll_xy().child(sheet),
            ))
        }
        Some(Show::Ready(p)) => ground.child(paper(k, p, w - 32.0, h - 32.0)),
    }
}

fn step(k: &Kit, key: &str, label: &str, glyph: &'static rune::Icon, on: bool, go: fn(&mut App, &mut Tx)) -> El {
    rune_kit::IconButton::new(glyph).variant(rune_kit::IconButtonVariant::Neutral).control_size(ControlSize::Small).label(label.to_owned()).disabled(!on).on_press(go).build(k).key(format!("{KEY}/{key}"))
}

/// `‹ File 1 of 4 ›`.
fn pager(k: &Kit, on: bool, what: &str, at: usize, of: usize, keys: [&str; 2], go: [fn(&mut App, &mut Tx); 2]) -> El {
    row().gap(8.0).items_center()
        .child(step(k, keys[0], &format!("Previous {}", what.to_lowercase()), &icons::CHEVRON_LEFT, on && at > 0, go[0]))
        .child(text(format!("{what} {} of {of}", at + 1)).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line().role("status"))
        .child(step(k, keys[1], &format!("Next {}", what.to_lowercase()), &icons::CHEVRON_RIGHT, on && at + 1 < of, go[1]))
}

fn name_line(s: &App, k: &Kit, v: &Viewer, x: &Shown, pages: usize) -> El {
    let small = |label: &str, key: &str, go: fn(&mut App, &mut Tx)| buttons::section_action(label).on_press(go).build(k).key(format!("{KEY}/{key}"));
    let left = match &v.doing {
        Doing::Renaming(typing) => row().gap(8.0).items_center().grow(1.0).shrink().min_w(0.0)
            .child(TextInput::new(&typing.0.edit).label("Name").width(Some(200.0)).invalid(typing.0.error.is_some()).on_edit(|s: &mut App| s.receipt_name_edit())
                .on_submit(|s: &mut App, tx: &mut Tx| s.save_receipt_name(tx)).build(k).key(format!("{KEY}/name")))
            .child(small("Save", "rename-save", App::save_receipt_name))
            .child(small("Cancel", "rename-cancel", App::cancel_receipt_doing)),
        _ => {
            let mut r = row().gap(8.0).items_center().grow(1.0).shrink().min_w(0.0)
                .child(text(x.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0).help_when_truncated(x.name.clone()));
            if !s.read_only() {
                r = r.child(small("Rename", "rename", App::rename_shown_receipt));
            }
            r
        }
    };
    let mut line = row().w_full().gap(12.0).items_center().min_h(32.0).child(left.key("receipts/viewer/named"));
    // The name's field needs the room, and the others can't be turned to meanwhile.
    if matches!(v.doing, Doing::Renaming(_)) {
        return line;
    }
    if pages > 1 {
        line = line.child(pager(k, true, "Page", v.page, pages, ["page-back", "page-on"], [|s, _| s.turn_receipt_page(-1), |s, _| s.turn_receipt_page(1)]).key("receipts/viewer/pages"));
    }
    if v.files.len() > 1 {
        line = line.child(pager(k, v.doing == Doing::Looking, "File", v.at, v.files.len(), ["previous", "next"], [|s, _| s.step_receipt(-1), |s, _| s.step_receipt(1)]).key("receipts/viewer/files"));
    }
    line
}

fn footer(s: &App, k: &Kit, v: &Viewer, x: &Shown, zooms: bool) -> El {
    let button = |label: &str, key: &str, go: fn(&mut App, &mut Tx)| Button::new(label.to_owned()).variant(ButtonVariant::Neutral).on_press(go).build(k).key(format!("{KEY}/{key}"));
    if v.doing == Doing::Removing {
        return row().w_full().gap(8.0).items_center()
            .child(text("Remove this receipt from the bill?").font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0).role("alert"))
            .child(button("Cancel", "remove-cancel", App::cancel_receipt_doing).default_button())
            .child(buttons::build_danger_solid(Button::new("Remove").on_press(App::remove_shown_receipt), k).key(format!("{KEY}/remove-confirm")));
    }
    let mut r = row().w_full().gap(8.0).items_center();
    if !s.read_only() {
        r = r.child(buttons::build_danger(buttons::form_danger("Remove").on_press(App::ask_remove_receipt), k).key(format!("{KEY}/remove")));
    }
    r = r.child(el().grow(1.0));
    if zooms {
        r = r.child(button(if v.zoomed { "Fit" } else { "Zoom in" }, "zoom", |s, _| s.zoom_receipt()));
    }
    let there = !matches!(picture(s, &x.key, &x.source), Some(Show::Failed(Why::Lost(_))));
    r.child(Button::new("Save a copy").variant(ButtonVariant::Neutral).icon(&icons::EXPORT).disabled(!there).on_press(App::save_receipt_copy).build(k).key(format!("{KEY}/save")))
        .child(Button::new("Done").variant(ButtonVariant::Contrast).on_press(App::close_receipt).build(k).default_button().key(format!("{KEY}/done")))
}

fn on_key(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    let Some(v) = &s.receipts.viewer else { return false };
    if v.doing != Doing::Looking || ev.mods != rune::Mods::default() {
        return false;
    }
    match ev.key {
        Press::Left => s.step_receipt(-1),
        Press::Right => s.step_receipt(1),
        Press::PageUp => s.turn_receipt_page(-1),
        Press::PageDown => s.turn_receipt_page(1),
        _ => return false,
    }
    true
}

/// Mounts the viewer while it is open, in a window of `size`.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>, size: (f32, f32)) {
    let Some(v) = &s.receipts.viewer else { return };
    let Some(x) = s.shown_receipt() else { return };
    let width = (size.1 * 0.8).clamp(520.0, 1_000.0).min(size.0 - 64.0);
    let (pages, zooms) = match picture(s, &x.key, &x.source) {
        Some(Show::Ready(p)) => (p.pages, true),
        _ => (1, false),
    };
    let notice = crate::ui::privacy::dialog_notice(s, k, KEY);
    let around = 268.0 + if notice.is_some() { 56.0 } else { 0.0 };
    let height = (size.1 - around).clamp(140.0, 1_040.0);
    let note = match &v.said {
        Some(Ok(where_to)) => text(format!("Saved a copy to {where_to}. It isn\u{2019}t encrypted.")).color(k.c.text_muted).role("status"),
        Some(Err(why)) => text(why.clone()).color(k.c.danger.fg).role("alert"),
        None => text("A saved copy isn\u{2019}t encrypted.").color(k.c.text_muted),
    };
    let problem = if let Doing::Renaming(t) = &v.doing { t.0.error.clone() } else { None };
    let body = col().w_full().px(24.0).pt(24.0).pb(12.0).gap(12.0)
        .child(heading(s, k, &x).key("receipts/viewer/heading"))
        .children(notice)
        .child(stage(s, k, v, &x, width - 48.0, height))
        .child(name_line(s, k, v, &x, pages).key("receipts/viewer/name-line"))
        .children(problem.map(|p| text(p).font(k.ty.small).color(k.c.danger.fg).role("alert").key("receipts/viewer/problem")))
        .child(note.font(k.ty.small).wrap().key("receipts/viewer/note"))
        .on_key_preview(on_key);
    Dialog::new(KEY, format!("Receipt, {}", x.name))
        .open(true)
        .width(width)
        .fit()
        .header(false)
        .close_button(false)
        .body_scrollable(true)
        .child(body)
        .footer(footer(s, k, v, &x, zooms).px(8.0).on_key_preview(on_key))
        .on_close_tx(App::leave_receipt)
        .build(k, layer);
}
