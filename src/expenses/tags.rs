//! Tags on Expenses: the Tags field of the bill dialog, the toolbar's Tags menu (the filter),
//! and the Tags dialog where tags are tidied afterwards (rename, merge by renaming onto
//! another, delete).
//!
//! Keys: `expenses/bill/tags` (the field), `expenses/tags-menu` (`-trigger`), its items
//! `expenses/tag-pick-{tag key}`, `expenses/tags-any`, `expenses/tags-all`,
//! `expenses/tags-clear`, `expenses/tags-manage`; the dialog `expenses/tags` with rows
//! `expenses/tag-{tag key}` (`/rename`, `/delete`), `expenses/tag-rename`,
//! `expenses/tag-delete`.

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit, Menu, MenuItem};

use super::BillForm;
use crate::app::App;
use crate::model::book::plural;
use crate::model::tags::{MAX_TAG_LEN, TagInfo, complete, parse_tags, tag_key, typing};
use crate::ui::{ConfirmDialog, EmptyState, FormDialog, LabeledInput, TextDraft, buttons, icons};

/// Which part of the Tags dialog shows.
#[derive(Clone, Debug)]
pub enum TagsDialog {
    List,
    /// Renaming `tag`; the new name is in `name`.
    Rename { tag: String, name: Box<TextDraft> },
    Delete(String),
}

/// The tag to offer for what is being typed in the bill form's Tags field.
pub fn suggestion(s: &App) -> Option<String> {
    let f = s.expenses.form.as_ref()?;
    let text = &f.tags.edit.text;
    let already = parse_tags(text.rsplit_once(',').map_or("", |(head, _)| head)).unwrap_or_default();
    s.data.suggest_tag(typing(text), &already)
}

/// The Tags field: comma-separated, last in the form. Tab takes the offered tag (and stays in
/// the field for the next); with nothing offered Tab moves on, and Return saves as anywhere.
pub fn field(s: &App, k: &Kit, f: &BillForm) -> El {
    let input = LabeledInput::new(&f.tags, "Tags")
        .placeholder("Optional, separated by commas")
        .key("expenses/bill/tags")
        .build(k, |s: &mut App| &mut s.expenses.form.get_or_insert_with(BillForm::default).tags);
    let take = |s: &mut App, ev: &KeyEvent, _: &mut Tx| {
        if ev.key != Key::Tab || ev.mods.shift || ev.mods.cmd || ev.mods.alt || ev.mods.ctrl {
            return false;
        }
        let Some(tag) = suggestion(s) else { return false };
        let Some(f) = s.expenses.form.as_mut() else { return false };
        let done = complete(&f.tags.edit.text, &tag);
        let mut edit = TextEdit::new(done.clone());
        edit.set_caret(done.len());
        edit.focused = f.tags.edit.focused;
        f.tags.edit = edit;
        f.tags.error = None;
        true
    };
    let hint = match suggestion(s) {
        Some(tag) => format!("Tab adds \u{201c}{tag}\u{201d}."),
        None => "Commas separate tags. A new word is a new tag.".to_owned(),
    };
    col()
        .w_full()
        .gap(4.0)
        .on_key_preview(take)
        .child(input)
        .child(text(hint).font(k.ty.small).color(k.c.text_muted).single_line().truncate().key("expenses/bill/tags-hint").role("status"))
}

/// "9 bills · $1,392".
fn facts(s: &App, t: &TagInfo) -> String {
    format!("{} \u{b7} {}", plural(t.bills, "bill"), t.total.format_whole(s.symbol()))
}

/// The toolbar's Tags control: tick tags to filter everything on the screen. `None` while the
/// book has no tags.
pub fn menu(s: &App, k: &Kit, layer: &mut Vec<El>, year: i32) -> Option<El> {
    let ui = &s.expenses;
    if !s.data.bills.iter().any(|b| !b.tags.is_empty()) {
        return None;
    }
    let label = match ui.tags.tags.as_slice() {
        [] => "Tags".to_owned(),
        [one] => format!("Tag: {one}"),
        many => format!("{} tags", many.len()),
    };
    let variant = if ui.tags.is_active() { ButtonVariant::Neutral } else { ButtonVariant::Ghost };
    let trigger = Button::new(label)
        .variant(variant)
        .trailing_with(|ink| rune::icon(&icons::CHEVRON_DOWN, 12.0).color(ink))
        .help("Show only bills with these tags")
        .on_press(|s: &mut App, _: &mut Tx| s.expenses.tags_menu = !s.expenses.tags_menu)
        .build(k);
    let mut m = Menu::new("expenses/tags-menu").trigger(trigger).open(ui.tags_menu).on_close(|s: &mut App| s.expenses.tags_menu = false);
    // The tags used this year (in scope), plus any chosen one that isn't.
    let mut listed = s.data.tags_in(year, ui.scope);
    for t in &ui.tags.tags {
        if !listed.iter().any(|x| tag_key(&x.name) == tag_key(t)) {
            listed.push(TagInfo { name: t.clone(), bills: 0, total: crate::model::Money::ZERO });
        }
    }
    for t in &listed {
        let name = t.name.clone();
        let item = MenuItem::new(t.name.clone())
            .key(format!("expenses/tag-pick-{}", tag_key(&t.name)))
            .checked(ui.tags.has(&t.name))
            .badge(if t.bills == 0 { format!("none in {year}") } else { facts(s, t) })
            // Ticking leaves the menu open: tick as many as you like.
            .on_select(move |s: &mut App| s.toggle_tag_filter(&name));
        m = m.item(item);
    }
    if listed.is_empty() {
        m = m.item(MenuItem::new(format!("No tagged bills in {year}")).key("expenses/tags-none").on_select(|_: &mut App| {}));
    }
    m = m
        .separator()
        .item(MenuItem::new("Bills with any of them").key("expenses/tags-any").checked(!ui.tags.all).on_select(|s: &mut App| s.expenses.tags.all = false))
        .item(MenuItem::new("Bills with all of them").key("expenses/tags-all").checked(ui.tags.all).on_select(|s: &mut App| s.expenses.tags.all = true))
        .separator();
    if ui.tags.is_active() {
        m = m.item(MenuItem::new("Show all bills").key("expenses/tags-clear").on_select(|s: &mut App| s.clear_tag_filter()));
    }
    m = m.item(MenuItem::new("Manage tags\u{2026}").key("expenses/tags-manage").on_select(|s: &mut App| s.open_tags()));
    Some(m.build(k, layer))
}

/// In place of the charts when no bill in the year passes the tag filter: the filter is named,
/// the all-years figure says whether the tag has bills at all, and there are two ways out.
pub fn nothing_tagged(s: &App, k: &Kit, year: i32) -> El {
    let ui = &s.expenses;
    let mut message = format!("No bill dated {year} is tagged {}.", ui.tags.words());
    if let Some(tag) = ui.tags.single() {
        let all = s.data.tag_total(tag, ui.scope);
        if all.bills > 0 {
            message = format!("{message} Across all years it has {}.", facts(s, &all));
        }
    }
    EmptyState::new(format!("Nothing tagged in {year}"), message)
        .icon(&icons::EXPENSES)
        .action("expenses/tags-empty-clear", "Show all bills", |s: &mut App, _: &mut Tx| s.clear_tag_filter())
        .build(k)
        .key("expenses/tags-empty")
}

/// Mounts whichever part of the Tags dialog is open.
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    match &s.expenses.tags_dialog {
        None => {}
        Some(TagsDialog::List) => list(s, k, layer),
        Some(TagsDialog::Rename { tag, name }) => rename(s, k, layer, tag, name),
        Some(TagsDialog::Delete(tag)) => {
            let info = s.data.tag_total(tag, crate::model::expenses::Scope::All);
            ConfirmDialog::new(
                "expenses/tag-delete",
                format!("Delete the tag \u{201c}{tag}\u{201d}?"),
                format!("It comes off {}. The bills themselves stay. This can't be undone.", plural(info.bills, "bill")),
            )
            .open(true)
            .confirm("Delete tag", |s: &mut App, _: &mut Tx| s.confirm_delete_tag())
            .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.tags_dialog = Some(TagsDialog::List))
            .build(k, layer);
        }
    }
}

fn list(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let tags = s.data.tags();
    let rows = tags.iter().map(|t| {
        let key = tag_key(&t.name);
        let (a, b) = (t.name.clone(), t.name.clone());
        row()
            .key(format!("expenses/tag-{key}"))
            .w_full()
            .min_h(40.0)
            .gap(8.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(
                col()
                    .gap(1.0)
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .child(text(t.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                    .child(text(format!("{} in all years", facts(s, t))).font(k.ty.small).color(k.c.text_muted).single_line().truncate()),
            )
            .child(
                buttons::section_action("Rename\u{2026}")
                    .on_press(move |s: &mut App, _: &mut Tx| s.open_rename_tag(&a))
                    .build(k)
                    .label(format!("Rename {}", t.name))
                    .key(format!("expenses/tag-{key}/rename")),
            )
            .child(
                buttons::section_action("Delete\u{2026}")
                    .on_press(move |s: &mut App, _: &mut Tx| s.expenses.tags_dialog = Some(TagsDialog::Delete(b.clone())))
                    .build(k)
                    .label(format!("Delete {}", t.name))
                    .key(format!("expenses/tag-{key}/delete")),
            )
    });
    let mut body = col().key("expenses/tags/list").w_full().children(rows);
    if tags.is_empty() {
        body = body.child(text("No tags yet. Type one in the Tags field of a bill.").font(k.ty.ui).color(k.c.text_muted));
    }
    let done = Button::new("Done")
        .variant(ButtonVariant::Contrast)
        .on_press(|s: &mut App, _: &mut Tx| s.expenses.tags_dialog = None)
        .build(k)
        .default_button()
        .key("expenses/tags/done");
    Dialog::new("expenses/tags", "Tags")
        .description("Tags are made by typing them on a bill. Renaming one to a name that exists merges the two. Deleting a tag takes it off its bills; the bills stay.")
        .open(true)
        .width(500.0)
        .fit()
        .body_padded(true)
        .body_scrollable(true)
        .close_button(false)
        .child(body)
        .footer(row().gap(8.0).child(done))
        .on_close_tx(|s: &mut App, _: &mut Tx| s.expenses.tags_dialog = None)
        .build(k, layer);
}

fn draft(s: &mut App) -> &mut TextDraft {
    if !matches!(s.expenses.tags_dialog, Some(TagsDialog::Rename { .. })) {
        s.expenses.tags_dialog = Some(TagsDialog::Rename { tag: String::new(), name: Box::default() });
    }
    match &mut s.expenses.tags_dialog {
        Some(TagsDialog::Rename { name, .. }) => name,
        // Unreachable: set just above. A lens has to return something.
        _ => &mut s.expenses.category_form.name,
    }
}

fn rename(s: &App, k: &Kit, layer: &mut Vec<El>, tag: &str, name: &TextDraft) {
    let field = LabeledInput::new(name, "Name").select_all_on_focus().key("expenses/tag-rename/name").build(k, draft);
    // Renaming onto another tag merges: say what that will do before it's done.
    let typed = tag_key(name.value());
    let other = s.data.tags().into_iter().find(|t| tag_key(&t.name) == typed && typed != tag_key(tag));
    let mut dialog = FormDialog::new("expenses/tag-rename", format!("Rename \u{201c}{tag}\u{201d}")).open(true).field(field);
    let label = match &other {
        Some(o) => {
            let mine = s.data.tag_total(tag, crate::model::expenses::Scope::All);
            dialog = dialog.field(
                text(format!(
                    "\u{201c}{}\u{201d} already exists. Its {} and this tag's {} become one tag.",
                    o.name,
                    plural(o.bills, "bill"),
                    plural(mine.bills, "bill")
                ))
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .wrap()
                .key("expenses/tag-rename/merge")
                .role("status"),
            );
            "Merge tags"
        }
        None => "Rename",
    };
    dialog
        .submit(label, |s: &mut App, _: &mut Tx| s.submit_rename_tag())
        .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.tags_dialog = Some(TagsDialog::List))
        .build(k, layer);
}

impl App {
    pub fn toggle_tag_filter(&mut self, tag: &str) {
        self.expenses.tags.toggle(tag);
        self.expenses.hover = None;
        self.expenses.bills.clear_selection();
    }

    pub fn clear_tag_filter(&mut self) {
        self.expenses.tags = Default::default();
        self.expenses.tags_menu = false;
        self.expenses.hover = None;
    }

    pub fn open_tags(&mut self) {
        self.expenses.tags_menu = false;
        self.expenses.tags_dialog = Some(TagsDialog::List);
    }

    pub fn open_rename_tag(&mut self, tag: &str) {
        self.expenses.tags_dialog = Some(TagsDialog::Rename { tag: tag.to_owned(), name: Box::new(TextDraft::new(tag)) });
    }

    /// Renames (or merges) the tag in the rename form, on every bill and in the filter.
    pub fn submit_rename_tag(&mut self) {
        let Some(TagsDialog::Rename { tag, name }) = &mut self.expenses.tags_dialog else { return };
        let Some(new) = name.require("Enter a name for the tag.") else { return };
        if new.contains(',') {
            name.error = Some("A tag can't contain a comma.".to_owned());
            return;
        }
        if new.chars().count() > MAX_TAG_LEN {
            name.error = Some(format!("A tag can be at most {MAX_TAG_LEN} characters."));
            return;
        }
        let old = tag.clone();
        if old != new {
            self.edit(|d| d.rename_tag(&old, &new));
            // The filter follows the tag to its new name.
            let now = self.data.tags().into_iter().find(|t| tag_key(&t.name) == tag_key(&new)).map_or(new, |t| t.name);
            let f = &mut self.expenses.tags;
            if f.has(&old) {
                f.tags.retain(|t| tag_key(t) != tag_key(&old) && tag_key(t) != tag_key(&now));
                f.tags.push(now);
            }
        }
        self.expenses.tags_dialog = Some(TagsDialog::List);
    }

    /// Takes the tag waiting for confirmation off its bills.
    pub fn confirm_delete_tag(&mut self) {
        if let Some(TagsDialog::Delete(tag)) = self.expenses.tags_dialog.take() {
            self.edit(|d| d.delete_tag(&tag));
            self.expenses.tags.tags.retain(|t| tag_key(t) != tag_key(&tag));
        }
        self.expenses.tags_dialog = Some(TagsDialog::List);
    }
}
