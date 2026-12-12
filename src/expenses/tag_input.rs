//! The bill dialog's Tags field: a chip input that searches the book's tags as you type and
//! creates the ones that don't exist yet.
//!
//! The tags on the bill are chips inside the field, each with an "x" (and Backspace in the
//! empty field takes the last one away). Typing searches the book's tags (`Data::search_tags`:
//! ignoring case and inner and outer space) and lists the matches under the field; when what
//! is typed isn't an existing tag, the list's last row is `Create "…"`. The arrow keys move
//! in the list. **Tab, a comma or a click takes the highlighted row** (the best match unless
//! the arrows moved it) and makes it a chip, and the field keeps the focus for the next tag.
//! With nothing typed Tab moves on as anywhere.
//!
//! **Return saves the bill** from here as from any field, and Command-Return is "Add
//! another": text typed and not yet made a chip is taken as a tag as it stands (never the
//! highlighted match). Esc closes the list if it is open, and the dialog only after that: a
//! key reaches a focused text field's ancestors through `on_key_preview` alone (Rune's key
//! routing), so everything here is caught in the preview on the field's own wrapper, and Esc
//! is let through to the dialog once the list is shut.
//!
//! Keys: `expenses/bill/tags` (the text being typed), `expenses/bill/tags-box` (the field's
//! box), a chip `expenses/bill/tag-{tag key}` with `…/remove`, the hint
//! `expenses/bill/tags-hint`; the list `expenses/bill/tag-list` with rows
//! `expenses/bill/tag-option-{tag key}` and `expenses/bill/tag-create`.

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, icon, row, text};
use rune_kit::{Field, FieldMetrics, Kit, Placement, TextInput, popover};

use super::BillForm;
use crate::app::App;
use crate::model::Data;
use crate::model::book::plural;
use crate::model::tags::{TagSearch, tag_key, tidy_tag};
use crate::ui::chip::{CHIP_HEIGHT, Chip, chip};
use crate::ui::{TextDraft, icons};

/// The field's text input, and its box (what the list hangs under).
pub const INPUT: &str = "expenses/bill/tags";
const BOX: &str = "expenses/bill/tags-box";

/// The Tags field's state: the chips, the text being typed, and the list.
#[derive(Clone, Debug, Default)]
pub struct TagsDraft {
    /// The tags on the bill, in the order they were added.
    pub chips: Vec<String>,
    /// What is being typed (and the field's error).
    pub typing: TextDraft,
    /// The list's highlighted row, counted from the top.
    pub highlight: usize,
    /// Esc shut the list; it opens again when the text changes.
    pub closed: bool,
}

impl TagsDraft {
    /// The field for a bill that has `tags`.
    pub fn of(tags: &[String]) -> TagsDraft {
        TagsDraft { chips: tags.to_vec(), ..TagsDraft::default() }
    }

    pub fn typed(&self) -> &str {
        &self.typing.edit.text
    }

    /// What the list offers for what is typed.
    pub fn search(&self, d: &Data) -> TagSearch {
        d.search_tags(self.typed(), &self.chips)
    }

    /// Whether the list shows: something to offer, and not shut with Esc.
    pub fn list_open(&self, d: &Data) -> bool {
        !self.closed && !self.search(d).is_empty()
    }

    /// The highlighted row of `search` (the top one unless the arrows moved it).
    pub fn chosen(&self, search: &TagSearch) -> usize {
        self.highlight.min(search.len().saturating_sub(1))
    }

    /// Replaces the text being typed, keeping the caret at its end and the focus where it is.
    fn set_text(&mut self, text: &str) {
        let mut edit = TextEdit::new(text);
        edit.set_caret(text.len());
        edit.focused = self.typing.edit.focused;
        self.typing.edit = edit;
        self.highlight = 0;
        self.closed = false;
    }

    /// Makes `tag` a chip, in the spelling the book already uses for it, unless the bill has
    /// it. False (with the reason under the field) when it can't be a tag.
    pub fn add(&mut self, d: &Data, tag: &str) -> bool {
        match tidy_tag(tag) {
            Ok(Some(tag)) => {
                let tag = d.tag_spellings(vec![tag]).pop().unwrap_or_default();
                if !self.chips.iter().any(|c| tag_key(c) == tag_key(&tag)) {
                    self.chips.push(tag);
                }
                self.typing.error = None;
                true
            }
            Ok(None) => true,
            Err(why) => {
                self.typing.error = Some(why);
                false
            }
        }
    }

    /// Tab, a comma or a click: the row `row` of the list (the highlighted one when `None`)
    /// becomes a chip and the text is cleared for the next tag. With no list (what is typed
    /// is already on the bill) the text is simply cleared. False when nothing was typed.
    pub fn take(&mut self, d: &Data, row: Option<usize>) -> bool {
        if tag_key(self.typed()).is_empty() {
            return false;
        }
        let search = self.search(d);
        // With the list shut by Esc nothing is offered, so nothing but what was typed is taken.
        let offered = row.or_else(|| (!self.closed).then(|| self.chosen(&search)));
        let picked = offered.and_then(|r| search.row(r)).map(str::to_owned);
        let tag = picked.unwrap_or_else(|| self.typed().to_owned());
        if self.add(d, &tag) {
            self.set_text("");
        }
        true
    }

    /// The text changed (typed, pasted, cut): a comma in it ends a tag, so everything before
    /// the last comma becomes chips, as typed. The list opens again on its first row.
    pub fn changed(&mut self, d: &Data) {
        self.typing.error = None;
        self.highlight = 0;
        self.closed = false;
        if !self.typed().contains(',') {
            return;
        }
        let text = self.typed().to_owned();
        let (done, rest) = text.rsplit_once(',').unwrap_or(("", &text));
        let parts: Vec<&str> = done.split(',').collect();
        for (i, part) in parts.iter().enumerate() {
            if !self.add(d, part) {
                // Too long to be a tag: it stays in the field, with why, for the person to
                // mend, and so does what follows it. What came before is chips now and
                // leaves the text, or a chip taken away later would come back from it.
                // (Only when something did leave: replacing the text puts the caret at its
                // end, which mustn't happen under someone mending the tag where it is.)
                let left = format!("{},{rest}", parts[i..].join(","));
                if left.trim_start() != text {
                    self.set_text(left.trim_start());
                }
                return;
            }
        }
        self.set_text(rest.trim_start());
    }

    /// Takes the chip for `tag` away.
    pub fn remove(&mut self, tag: &str) {
        self.chips.retain(|c| tag_key(c) != tag_key(tag));
    }

    /// The bill's tags when it is saved: the chips, and whatever is typed and not yet a chip,
    /// as it stands. `None` (with the reason under the field) when that text can't be a tag.
    pub fn for_saving(&mut self, d: &Data) -> Option<Vec<String>> {
        let pending = self.typed().to_owned();
        for part in pending.split(',') {
            if !self.add(d, part) {
                return None;
            }
        }
        Some(self.chips.clone())
    }
}

fn draft(s: &mut App) -> &mut TagsDraft {
    &mut s.expenses.form.get_or_insert_with(BillForm::default).tags
}

/// The keys the field takes before its text input sees them. True: the key was used.
fn on_key(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl {
        return false;
    }
    let Some(f) = s.expenses.form.as_mut() else { return false };
    let (t, d) = (&mut f.tags, &s.data);
    let open = t.list_open(d);
    match &ev.key {
        // Tab takes the highlighted row; with nothing typed it moves on. (Shift-Tab always
        // moves back.)
        Key::Tab if !ev.mods.shift => t.take(d, None),
        // A comma ends a tag, and is never part of one.
        Key::Text(c) if c == "," => {
            t.take(d, None);
            true
        }
        Key::Down | Key::Up if open => {
            let n = t.search(d).len();
            let at = t.chosen(&t.search(d));
            t.highlight = if ev.key == Key::Down { (at + 1) % n } else { (at + n - 1) % n };
            true
        }
        // In the empty field Backspace takes the last chip away.
        Key::Backspace if t.typed().is_empty() && !t.chips.is_empty() => {
            t.chips.pop();
            true
        }
        // Esc shuts the list first; the next one reaches the dialog.
        Key::Escape if open => {
            t.closed = true;
            true
        }
        _ => false,
    }
}

/// The Tags field, last in the bill form, and the list to mount above the dialog while it is
/// open (push it to the layer after the dialog).
pub fn field(s: &App, k: &Kit, f: &BillForm) -> (El, Option<El>) {
    let t = &f.tags;
    let search = t.search(&s.data);
    let open = !t.closed && !search.is_empty() && t.typing.edit.focused;
    let chosen = t.chosen(&search);
    let input = TextInput::new(&t.typing.edit)
        .label("Tags")
        .placeholder(if t.chips.is_empty() { "Optional" } else { "" })
        .plain()
        .width(Some(110.0))
        .invalid(t.typing.error.is_some())
        .on_edit(|s: &mut App| &mut draft(s).typing.edit)
        .on_change(|s: &mut App, _: &mut Tx| {
            if let Some(f) = s.expenses.form.as_mut() {
                f.tags.changed(&s.data);
            }
        })
        .build(k)
        .grow(1.0)
        .key(INPUT);
    let chips = t.chips.iter().map(|tag| {
        let gone = tag.clone();
        Chip::new(tag.clone())
            .max_width(240.0)
            .on_remove(format!("expenses/bill/tag-{}/remove", tag_key(tag)), move |s: &mut App, tx: &mut Tx| {
                draft(s).remove(&gone);
                tx.focus(INPUT, false);
            })
            .build(k)
            .key(format!("expenses/bill/tag-{}", tag_key(tag)))
    });
    // The box of a text field, drawn here so the chips sit inside it and it can grow by a
    // line when they don't fit on one.
    let m = FieldMetrics::kit(k);
    let mut boxed = row()
        .key(BOX)
        .w_full()
        .min_h(m.height)
        .pl(if t.chips.is_empty() { 0.0 } else { 4.0 })
        .py((m.height - CHIP_HEIGHT) / 2.0)
        .gap(4.0)
        .items_center()
        .flex_wrap()
        .radius(m.radius)
        .fill(k.c.bg_base)
        .children(chips)
        .child(input);
    boxed = if t.typing.error.is_some() {
        boxed.outline(m.focus_width, m.focus_offset, k.c.danger.fg)
    } else if t.typing.edit.focused {
        boxed.outline(m.focus_width, m.focus_offset, k.c.border_focus)
    } else {
        k.elevate(boxed, k.elevation.input())
    };
    let hint = match (search.row(chosen), open) {
        (Some(tag), true) => {
            let verb = if chosen >= search.matches.len() { "creates" } else { "adds" };
            let more = if search.len() > 1 { " \u{2191} \u{2193} choose another." } else { "" };
            format!("Tab {verb} \u{201c}{tag}\u{201d}.{more}")
        }
        _ => "Type to find a tag or make a new one. Tab or a comma adds it.".to_owned(),
    };
    let field = Field::new().label("Tags").control(boxed).error_opt(t.typing.error.clone()).build(k);
    let el = col()
        .w_full()
        .gap(4.0)
        .on_key_preview(on_key)
        .child(field)
        .child(text(hint).font(k.ty.small).color(k.c.text_muted).single_line().truncate().key("expenses/bill/tags-hint").role("status"));
    (el, open.then(|| list(s, k, &search, chosen)))
}

/// The matches under the field, and `Create "…"` last when what is typed is a new tag.
fn list(s: &App, k: &Kit, search: &TagSearch, chosen: usize) -> El {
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
                if let Some(f) = s.expenses.form.as_mut() {
                    f.tags.take(&s.data, Some(i));
                }
                // The field keeps the focus for the next tag.
                tx.focus(INPUT, false);
            })
            .child(row().grow(1.0).shrink().min_w(0.0).child(lead));
        if let Some(t) = trail {
            r = r.child(text(t).font(k.ty.small).color(k.c.text_muted).single_line());
        }
        let r = k.interactive(r);
        if i == chosen { r.fill(k.c.hover) } else { r }
    };
    let mut rows: Vec<El> = search
        .matches
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let used = format!("{} \u{b7} {}", plural(t.bills, "bill"), t.total.format_whole(s.symbol()));
            line(i, format!("expenses/bill/tag-option-{}", tag_key(&t.name)), format!("{}, {used}", t.name), chip(k, &t.name), Some(used))
        })
        .collect();
    if let Some(new) = &search.create {
        let lead = row()
            .gap(6.0)
            .items_center()
            .shrink()
            .min_w(0.0)
            .child(icon(&icons::PLUS, 12.0).color(k.c.text_muted))
            .child(text("Create").font(k.ty.ui).color(k.c.text_base))
            .child(chip(k, new));
        rows.push(line(search.matches.len(), "expenses/bill/tag-create".to_owned(), format!("Create \u{201c}{new}\u{201d}"), lead, None));
    }
    // A press in the list must not take the focus from the field: the list shows only while
    // the field has it, so it would be gone before the button came up, and the click with it.
    let rows = col().key("expenses/bill/tag-list").w(300.0).padding(4.0).gap(1.0).role("listbox").label("Tags").preserve_focus_on_press(true).children(rows);
    let surface = popover::raised(k, rows, k.radius.md);
    popover::anchored(k, surface, BOX, Placement::BottomStart, 4.0)
}
