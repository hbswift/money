//! Tag chip input for CSV import (single row in details, and bulk selection bar).
//!
//! Reuses [`crate::expenses::tag_input::TagsDraft`] so tag search, comma separation, Tab
//! completion, Backspace removal, and `Create "…"` behave identically to the bill dialog.

use rune::{El, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Kit, Placement, TextInput, popover};

use crate::app::App;
use crate::model::book::plural;
use crate::model::csv_import::{ImportRowId, ReviewAction};
use crate::model::tags::{TagSearch, cap_tag_parts, tag_key};
use crate::ui::chip::{Chip, chip};
use crate::ui::{icons, theme};

const ROW_INPUT: &str = "import/detail/tags";
const ROW_BOX: &str = "import/detail/tags-box";
const BULK_INPUT: &str = "import/bulk/tags";
const BULK_BOX: &str = "import/bulk/tags-box";

fn clear_typing(draft: &mut crate::expenses::tag_input::TagsDraft) {
    draft.typing.edit.text.clear();
    draft.typing.edit.set_caret(0);
    draft.typing.error = None;
}

fn clamp_typing(draft: &mut crate::expenses::tag_input::TagsDraft) {
    let capped = cap_tag_parts(draft.typed());
    if capped != draft.typed() {
        let mut edit = rune::TextEdit::new(&capped);
        edit.set_caret(capped.len());
        edit.focused = draft.typing.edit.focused;
        draft.typing.edit = edit;
    }
}

/// Syncs `import.detail_tags` to `row_id`'s current tags when the active row changes.
impl App {
    pub fn sync_detail_tags(&mut self) {
        let target = self.import.selected;
        let tags = target
            .and_then(|id| self.data.import.draft.as_ref()?.row(id))
            .map(|r| r.decision.tags.clone())
            .unwrap_or_default();
        if self.import.detail_tags_row != target {
            self.import.detail_tags_row = target;
            self.import.detail_tags = crate::expenses::tag_input::TagsDraft::of(&tags);
        } else if self.import.detail_tags.chips != tags {
            self.import.detail_tags.chips = tags;
        }
    }

    fn row_allows_tags(&self, row_id: ImportRowId) -> bool {
        self.data.import.draft.as_ref().is_some_and(|d| {
            d.row(row_id).is_some_and(|r| {
                d.parsed(r).is_some_and(|p| {
                    let kind = self.data.source_account(r.source_account)
                        .map_or(crate::model::csv_import::SourceKind::CreditCard, |a| a.kind);
                    r.allows_tags(p, kind)
                })
            })
        })
    }

    fn clear_bulk_tag_typing(&mut self) {
        clear_typing(&mut self.import.bulk_tags);
        self.import.bulk_tags_rows.clear();
    }

    fn bulk_tag_target_rows(&self) -> Vec<ImportRowId> {
        let source = if !self.import.bulk_tags_rows.is_empty() {
            self.import.bulk_tags_rows.clone()
        } else {
            self.selected_import_rows()
        };
        source.into_iter().filter(|&id| self.row_allows_tags(id)).collect()
    }

    /// Commits any text currently typed in the single-row Tags field (each part is capped to
    /// `MAX_TAG_LEN` as typed, so committing never leaves an invalid tag behind).
    pub fn flush_typed_detail_tags(&mut self) {
        clamp_typing(&mut self.import.detail_tags);
        if self.import.detail_tags.typed().trim().is_empty() {
            return;
        }
        let Some(row_id) = self.import.detail_tags_row.filter(|&id| self.row_allows_tags(id)) else {
            clear_typing(&mut self.import.detail_tags);
            return;
        };
        let tags = self.import.detail_tags.for_saving(&self.data);
        clear_typing(&mut self.import.detail_tags);
        if let Some(tags) = tags {
            let _ = self.step_import_draft(ReviewAction::SetTags { rows: vec![row_id], tags });
            self.sync_detail_tags();
        }
    }

    /// Commits any text currently typed in the bulk Tags field to the rows selected when typed.
    pub fn flush_typed_bulk_tags(&mut self) {
        clamp_typing(&mut self.import.bulk_tags);
        let raw = self.import.bulk_tags.typed().trim().to_owned();
        if raw.is_empty() {
            self.import.bulk_tags_rows.clear();
            return;
        }
        let rows = self.bulk_tag_target_rows();
        self.clear_bulk_tag_typing();
        if rows.is_empty() {
            return;
        }
        for part in raw.split(',') {
            if let Ok(Some(tag)) = crate::model::tags::tidy_tag(part) {
                self.commit_bulk_add_tag_to(rows.clone(), tag);
            }
        }
    }

    /// Commits any text typed in either the single-row or bulk CSV import Tags field.
    pub fn flush_typed_import_tags(&mut self) {
        self.flush_typed_detail_tags();
        self.flush_typed_bulk_tags();
    }

    fn commit_row_tags(&mut self, row_id: ImportRowId) {
        let chips = self.import.detail_tags.chips.clone();
        let _ = self.step_import_draft(ReviewAction::SetTags { rows: vec![row_id], tags: chips });
        self.sync_detail_tags();
    }

    fn commit_bulk_add_tag_to(&mut self, rows: Vec<ImportRowId>, tag: String) {
        if rows.is_empty() {
            return;
        }
        if let Ok(out) = self.step_import_draft(ReviewAction::AddTag { rows, tag }) {
            if out.affected > 0 {
                self.import.feedback = Some(format!("Added tag to {}.", plural(out.affected, "row")));
            }
            self.sync_detail_tags();
        }
    }

    fn commit_bulk_remove_tag(&mut self, tag: String) {
        let rows = self.eligible_bulk_tag_rows();
        if rows.is_empty() {
            return;
        }
        let _ = self.step_import_draft(ReviewAction::RemoveTag { rows, tag });
        self.sync_detail_tags();
    }
}

/// Renders the inline Tags chip input for one purchase/refund row, mounting its suggestion list
/// into `layer`.
pub fn row_field(s: &App, k: &Kit, layer: &mut Vec<El>, row_id: ImportRowId) -> El {
    let t = &s.import.detail_tags;
    let search = if !t.closed && t.typing.edit.focused { t.search(&s.data) } else { TagSearch::default() };
    let open = !search.is_empty();
    let chosen = t.chosen(&search);
    let editing = t.typing.edit.focused || !t.typed().is_empty();

    let mut input = TextInput::new(&t.typing.edit)
        .label("Tags")
        .placeholder(if t.chips.is_empty() { "Add tag" } else { "" })
        .plain()
        .height(26.0)
        .width(Some(if editing { 126.0 } else if t.chips.is_empty() { 96.0 } else { 42.0 }))
        .on_edit(|s: &mut App| &mut s.import.detail_tags.typing.edit)
        .on_change(move |s: &mut App, _: &mut Tx| {
            clamp_typing(&mut s.import.detail_tags);
            let before = s.import.detail_tags.chips.len();
            s.import.detail_tags.changed(&s.data);
            if s.import.detail_tags.chips.len() != before {
                s.commit_row_tags(row_id);
            }
        });
    if !editing {
        input = input.leading(icon(&icons::PLUS, 14.0).color(theme::blue(k)));
    }
    let input = input.build(k).key(ROW_INPUT);
    let input = if t.chips.is_empty() { input.ml(-8.0) } else { input };

    let chips = t.chips.iter().map(|tag| {
        let gone = tag.clone();
        Chip::new(tag.clone())
            .max_width(200.0)
            .on_remove(
                format!("import/detail/tag-{}/remove", tag_key(tag)),
                move |s: &mut App, tx: &mut Tx| {
                    s.import.detail_tags.remove(&gone);
                    s.commit_row_tags(row_id);
                    tx.focus(ROW_INPUT, false);
                },
            )
            .build(k)
            .key(format!("import/detail/tag-{}", tag_key(tag)))
    });

    let boxed = row()
        .key(ROW_BOX)
        .grow(1.0)
        .min_w(0.0)
        .min_h(28.0)
        .gap(6.0)
        .items_center()
        .flex_wrap()
        .children(chips)
        .child(input);

    if open {
        layer.push(suggestions_list(s, k, &search, chosen, ROW_BOX, ROW_INPUT, false, Some(row_id)));
    }

    col()
        .w_full()
        .gap(2.0)
        .on_key_preview(move |s: &mut App, ev: &KeyEvent, _: &mut Tx| on_row_key(s, ev, row_id))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(text("Tags").font(k.ty.small).color(k.c.text_muted).w(super::detail::DETAIL_LABEL_W))
                .child(boxed),
        )
}

/// Renders the bulk Tags chip input inside the multi-row selection bar.
pub fn bulk_field(s: &App, k: &Kit, layer: &mut Vec<El>, common_tags: &[String]) -> El {
    let t = &s.import.bulk_tags;
    let search = if !t.closed && t.typing.edit.focused { t.search(&s.data) } else { TagSearch::default() };
    let open = !search.is_empty();
    let chosen = t.chosen(&search);

    let input = TextInput::new(&t.typing.edit)
        .label("Add tag to selected rows")
        .placeholder("Add tag, Return or comma")
        .plain()
        .height(26.0)
        .width(Some(210.0))
        .on_edit(|s: &mut App| &mut s.import.bulk_tags.typing.edit)
        .on_change(|s: &mut App, _: &mut Tx| {
            clamp_typing(&mut s.import.bulk_tags);
            if s.import.bulk_tags_rows.is_empty() {
                s.import.bulk_tags_rows = s.selected_import_rows();
            }
            let before = s.import.bulk_tags.chips.len();
            s.import.bulk_tags.changed(&s.data);
            if s.import.bulk_tags.chips.len() > before {
                let added: Vec<String> = s.import.bulk_tags.chips.drain(before..).collect();
                let target = s.bulk_tag_target_rows();
                for tag in added {
                    s.commit_bulk_add_tag_to(target.clone(), tag);
                }
            }
            if s.import.bulk_tags.typed().trim().is_empty() {
                s.import.bulk_tags_rows.clear();
            }
        })
        .build(k)
        .key(BULK_INPUT);

    let chips = common_tags.iter().map(|tag| {
        let gone = tag.clone();
        Chip::new(tag.clone())
            .max_width(180.0)
            .on_remove(
                format!("import/bulk/tag-{}/remove", tag_key(tag)),
                move |s: &mut App, _: &mut Tx| s.commit_bulk_remove_tag(gone.clone()),
            )
            .build(k)
            .key(format!("import/bulk/tag-{}", tag_key(tag)))
    });

    if open {
        layer.push(suggestions_list(s, k, &search, chosen, BULK_BOX, BULK_INPUT, true, None));
    }

    col()
        .w_full()
        .gap(4.0)
        .on_key_preview(on_bulk_key)
        .child(
            row()
                .key(BULK_BOX)
                .w_full()
                .gap(6.0)
                .items_center()
                .flex_wrap()
                .child(text("Tags").font(k.ty.small_medium).color(k.c.text_muted))
                .children(chips)
                .child(input),
        )
}

fn on_row_key(s: &mut App, ev: &KeyEvent, row_id: ImportRowId) -> bool {
    if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl {
        return false;
    }
    match &ev.key {
        Key::Tab if !ev.mods.shift => {
            if s.import.detail_tags.take(&s.data, None) {
                s.commit_row_tags(row_id);
                return true;
            }
            false
        }
        Key::Enter => {
            let typed = s.import.detail_tags.typed().trim().to_owned();
            if typed.is_empty() {
                return false;
            }
            if s.import.detail_tags.take(&s.data, None) {
                s.commit_row_tags(row_id);
            }
            true
        }
        Key::Down | Key::Up if !s.import.detail_tags.closed => {
            let search = s.import.detail_tags.search(&s.data);
            if search.is_empty() {
                return false;
            }
            let n = search.len();
            let at = s.import.detail_tags.chosen(&search);
            s.import.detail_tags.highlight = if ev.key == Key::Down { (at + 1) % n } else { (at + n - 1) % n };
            true
        }
        Key::Backspace if s.import.detail_tags.typed().is_empty() && !s.import.detail_tags.chips.is_empty() => {
            s.import.detail_tags.chips.pop();
            s.commit_row_tags(row_id);
            true
        }
        Key::Escape if s.import.detail_tags.list_open(&s.data) => {
            s.import.detail_tags.closed = true;
            true
        }
        _ => false,
    }
}

fn on_bulk_key(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl {
        return false;
    }
    match &ev.key {
        Key::Tab if !ev.mods.shift => take_bulk_tag(s, None),
        Key::Enter => take_bulk_tag(s, None),
        Key::Down | Key::Up if !s.import.bulk_tags.closed => {
            let search = s.import.bulk_tags.search(&s.data);
            if search.is_empty() {
                return false;
            }
            let n = search.len();
            let at = s.import.bulk_tags.chosen(&search);
            s.import.bulk_tags.highlight = if ev.key == Key::Down { (at + 1) % n } else { (at + n - 1) % n };
            true
        }
        Key::Escape if s.import.bulk_tags.list_open(&s.data) => {
            s.import.bulk_tags.closed = true;
            true
        }
        _ => false,
    }
}

fn take_bulk_tag(s: &mut App, row: Option<usize>) -> bool {
    let before = s.import.bulk_tags.chips.len();
    if !s.import.bulk_tags.take(&s.data, row) {
        return false;
    }
    let added: Vec<String> = s.import.bulk_tags.chips.drain(before..).collect();
    let target = s.bulk_tag_target_rows();
    for tag in added {
        s.commit_bulk_add_tag_to(target.clone(), tag);
    }
    if s.import.bulk_tags.typed().trim().is_empty() {
        s.import.bulk_tags_rows.clear();
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn suggestions_list(
    s: &App,
    k: &Kit,
    search: &TagSearch,
    chosen: usize,
    anchor: &'static str,
    input_key: &'static str,
    bulk: bool,
    row_id: Option<ImportRowId>,
) -> El {
    let prefix = if bulk { "import/bulk" } else { "import/detail" };
    let line = |i: usize, key: String, label: String, lead: El, trail: Option<String>| {
        let mut r = row()
            .key(key)
            .w_full()
            .h(30.0)
            .px(8.0)
            .gap(8.0)
            .items_center()
            .radius(6.0)
            .role("option")
            .label(label)
            .a11y_selected(i == chosen)
            .on_press(move |s: &mut App, tx: &mut Tx| {
                if bulk {
                    take_bulk_tag(s, Some(i));
                } else if let Some(rid) = row_id
                    && s.import.detail_tags.take(&s.data, Some(i))
                {
                    s.commit_row_tags(rid);
                }
                tx.focus(input_key, false);
            })
            .child(row().grow(1.0).shrink().min_w(0.0).child(lead));
        if let Some(t) = trail {
            r = r.child(text(t).font(k.ty.small).color(k.c.text_muted).single_line());
        }
        let r = k.interactive(r);
        if i == chosen { r.fill(k.c.hover) } else { r }
    };
    let mut rows: Vec<El> = search.matches.iter().enumerate().map(|(i, t)| {
        let used = format!("{} \u{b7} {}", plural(t.bills, "bill"), t.total.format_whole(s.symbol()));
        line(i, format!("{prefix}/tag-opt-{}", tag_key(&t.name)), format!("{}, {used}", t.name), chip(k, &t.name), Some(used))
    }).collect();
    if let Some(new) = &search.create {
        let lead = row().gap(6.0).items_center().shrink().min_w(0.0)
            .child(icon(&icons::PLUS, 12.0).color(k.c.text_muted))
            .child(text("Create").font(k.ty.ui).color(k.c.text_base))
            .child(chip(k, new));
        rows.push(line(search.matches.len(), format!("{prefix}/tag-create"), format!("Create \u{201c}{new}\u{201d}"), lead, None));
    }
    let list = col().key(format!("{prefix}/tag-list")).w(280.0).padding(4.0).gap(1.0)
        .role("listbox").label("Tags").preserve_focus_on_press(true).children(rows);
    let surface = popover::raised(k, list, k.radius.md);
    popover::anchored(k, surface, anchor, Placement::BottomStart, 4.0)
}
