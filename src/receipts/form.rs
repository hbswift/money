//! The bill form's Receipts section: a small preview and name for each file, Attach file, and
//! what couldn't be attached and why. Files can be dropped anywhere on the form and pasted,
//! also while a text field has the focus.
//!
//! Keys: `expenses/bill/receipts`, `…/attach`, a file `…/file-{n}`, `…/problem-{i}`.

use rune::{ClipboardContent, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::Target;
use super::files::DraftFile;
use crate::app::App;
use crate::expenses::BillForm;
use crate::ui::{buttons, form_group, icons};

pub const ATTACH: &str = "expenses/bill/receipts/attach";

pub fn file_key(n: u64) -> String {
    format!("expenses/bill/receipts/file-{n}")
}

/// A paste in one of the form's text fields: a file or a screenshot is attached, text is the
/// field's own.
pub fn paste_in_field(s: &mut App, content: &ClipboardContent, _: &mut Tx) -> bool {
    s.paste_receipts(content, true)
}

/// The dialog's root takes drops on any part of the form, and pastes while no text field has
/// the focus.
pub fn catches(dialog: El) -> El {
    dialog
        .on_drop_files(|s: &mut App, paths, _| s.add_receipt_paths(Target::Form, paths.to_vec()))
        .on_paste_content(|s: &mut App, content: &ClipboardContent, _: &mut Tx| {
            s.paste_receipts(content, false);
        })
}

fn file(s: &App, k: &Kit, f: &DraftFile, width: f32) -> El {
    let (key, source) = f.picture(0, false);
    let n = f.n;
    let open = row()
        .key(file_key(n))
        .w(width)
        .gap(8.0)
        .items_center()
        .radius(k.radius.sm)
        .role("button")
        .label(format!("Open {}", f.name))
        .cursor(rune::Cursor::Pointer)
        .focusable(true)
        .press_on_return()
        .hover_fill(k.c.hover)
        .press_fill(k.c.pressed)
        .on_press(move |s: &mut App, tx: &mut Tx| s.view_form_receipt(n, tx))
        .child(super::tile(s, k, &key, &source, 44.0, 56.0))
        .child(text(f.name.clone()).font(k.ty.ui_medium).color(k.c.text_accent).single_line().truncate().shrink().min_w(0.0).help_when_truncated(f.name.clone()))
        .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.text_accent));
    k.focus_ring(open, 2.0, 2.0)
}

/// `width`: the dialog's.
pub fn section(s: &App, k: &Kit, f: &BillForm, width: f32) -> El {
    let d = &f.files;
    let read_only = crate::ui::edits::locked();
    let attach = buttons::row_edit("Attach file").icon(&icons::PAPERCLIP).on_press(|s: &mut App, tx: &mut Tx| s.choose_receipts(Target::Form, tx)).build(k).key(ATTACH);
    let head = row().key("expenses/bill/receipts/head").w_full().min_h(32.0).gap(12.0).items_center().child(text("Receipts").font(k.ty.ui_medium).color(k.c.text_base).role("heading")).child(el().grow(1.0)).child(attach);
    let mut body = form_group(k).key("expenses/bill/receipts").px(16.0).py(12.0).gap(8.0).child(head);
    body = body.children(d.problems.iter().enumerate().map(|(i, p)| text(p.clone()).font(k.ty.small).color(k.c.danger.fg).wrap().role("alert").key(format!("expenses/bill/receipts/problem-{i}"))));
    if !d.files.is_empty() {
        // Two to a row: the sides' insets, the group's, and the gap between them.
        let each = ((width - 2.0 * 24.0 - 2.0 * 16.0 - 12.0) / 2.0).floor();
        body = body.child(row().key("expenses/bill/receipts/files").w_full().gap(12.0).flex_wrap().children(d.files.iter().map(|x| file(s, k, x, each))));
    }
    if !d.reading.is_empty() {
        body = body.child(text("Reading\u{2026}").font(k.ty.small).color(k.c.text_muted).role("status").key("expenses/bill/receipts/reading"));
    }
    if !read_only {
        body = body.child(col().key("expenses/bill/receipts/hint").child(text("Drop images or PDFs, or paste a screenshot. Money keeps a copy.").font(k.ty.small).color(k.c.text_muted).wrap()));
    }
    body
}
