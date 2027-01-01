//! Tags on Expenses: the toolbar's Tags menu (the filter), and the Tags dialog where tags
//! are tidied afterwards (rename, merge by renaming onto another, delete). The bill dialog's
//! Tags field is `tag_input.rs`. A tag is drawn as a chip (`ui::chip`) wherever it is named.
//!
//! Keys: `expenses/tags-menu` (`-trigger`), its items
//! `expenses/tag-pick-{tag key}`, `expenses/tags-any`, `expenses/tags-all`,
//! `expenses/tags-clear`, `expenses/tags-manage`; the dialog `expenses/tags` with rows
//! `expenses/tag-{tag key}` (`/rename`, `/delete`), `expenses/tag-rename`,
//! `expenses/tag-delete`.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit, Menu, MenuItem};

use crate::app::App;
use crate::model::book::plural;
use crate::model::periods::Choice;
use crate::model::tags::{MAX_TAG_LEN, TagInfo, tag_key};
use crate::ui::{ConfirmDialog, EmptyState, FormDialog, LabeledInput, TextDraft, buttons, icons, theme};

/// Which part of the Tags dialog shows.
#[derive(Clone, Debug)]
pub enum TagsDialog {
    List,
    /// Renaming `tag`; the new name is in `name`.
    Rename { tag: String, name: Box<TextDraft> },
    Delete(String),
}

/// "9 bills · $1,392".
fn facts(s: &App, t: &TagInfo) -> String {
    format!("{} \u{b7} {}", plural(t.bills, "bill"), t.total.format_whole(s.money_fmt()))
}

/// How wide the closed control is with no tag chosen.
pub const MENU_W: f32 = 80.0;

/// The toolbar's Tags control: tick tags to filter everything on the screen. `None` while the
/// book has no tags.
pub fn menu(s: &App, k: &Kit, layer: &mut Vec<El>, w: &crate::model::spending::Window) -> Option<El> {
    let ui = &s.expenses;
    if !*ui.caches.any_tags.get_or_compute(s.data_revision, || s.data.bills.iter().any(|b| !b.tags.is_empty())) {
        return None;
    }
    // What the control says is chosen: nothing ("Tags"), the one tag as its chip, or how
    // many (the menu's ticks say which).
    let label = match ui.tags.tags.as_slice() {
        [] => "Tags".to_owned(),
        [one] => format!("Tag: {one}"),
        many => format!("{} tags", many.len()),
    };
    let variant = if ui.tags.is_active() { ButtonVariant::Neutral } else { ButtonVariant::Ghost };
    let mut trigger = Button::new(label.clone());
    if let Some(one) = ui.tags.single() {
        let (one, kit) = (one.to_owned(), k.clone());
        trigger = trigger.label_with(move |style, ink| {
            row()
                .gap(4.0)
                .items_center()
                .child(text("Tag").font(style).color(ink))
                .child(crate::ui::chip::Chip::<App>::new(one).max_width(180.0).build(&kit))
        });
    }
    let trigger = trigger
        .variant(variant)
        .trailing_with(|ink| rune::icon(&icons::CHEVRON_DOWN, 12.0).color(ink))
        .help("Show only bills with these tags")
        .on_press(|s: &mut App, _: &mut Tx| s.expenses.tags_menu = !s.expenses.tags_menu)
        .build(k)
        // Named in words whatever is drawn in it.
        .label(label);
    let mut m = Menu::new("expenses/tags-menu").trigger(trigger).open(ui.tags_menu).on_close(|s: &mut App| s.expenses.tags_menu = false);
    // A closed menu shows none of its items (the kit builds its trigger alone), so the year's
    // bills are read for their tags only while it is open, not on every frame.
    if ui.tags_menu {
        m = items(s, m, w);
    }
    Some(m.build(k, layer))
}

/// The open menu's rows: the tags to tick, any or all of them, and what else it offers.
fn items(s: &App, mut m: Menu, w: &crate::model::spending::Window) -> Menu {
    let within = w.in_words();
    let ui = &s.expenses;
    // The tags used this year (in scope), plus any chosen one that isn't.
    let mut listed = s.data.tags_during(w.full, ui.scope);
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
            .badge(if t.bills == 0 { format!("none {within}") } else { facts(s, t) })
            // Ticking leaves the menu open: tick as many as you like.
            .on_select_tx(move |s: &mut App, tx: &mut Tx| {
                s.toggle_tag_filter(&name);
                s.land_switch(tx);
            });
        m = m.item(item);
    }
    if listed.is_empty() {
        m = m.item(MenuItem::new(format!("No tagged bills {within}")).key("expenses/tags-none").on_select(|_: &mut App| {}));
    }
    m = m
        .separator()
        .item(MenuItem::new("Bills with any of them").key("expenses/tags-any").checked(!ui.tags.all).on_select_tx(|s: &mut App, tx: &mut Tx| {
            s.set_tags_all(false);
            s.land_switch(tx);
        }))
        .item(MenuItem::new("Bills with all of them").key("expenses/tags-all").checked(ui.tags.all).on_select_tx(|s: &mut App, tx: &mut Tx| {
            s.set_tags_all(true);
            s.land_switch(tx);
        }))
        .separator();
    if ui.tags.is_active() {
        m = m.item(MenuItem::new("Show all bills").key("expenses/tags-clear").on_select_tx(|s: &mut App, tx: &mut Tx| {
            s.clear_tag_filter();
            s.land_switch(tx);
        }));
    }
    m = m.item(MenuItem::new("Manage tags\u{2026}").key("expenses/tags-manage").on_select(|s: &mut App| s.open_tags()));
    m
}

/// In place of the charts when no bill in the year passes the tag filter: the filter is named,
/// the all-years figure says whether the tag has bills at all, and there are two ways out:
/// all years with the tag kept, where it has any, and every bill.
pub fn nothing_tagged(s: &App, k: &Kit, w: &crate::model::spending::Window) -> El {
    let within = w.in_words();
    let ui = &s.expenses;
    let mut message = match w.year() {
        Some(year) => format!("No bill dated {year} is tagged {}.", ui.tags.words()),
        None => format!("No bill {within} is tagged {}.", ui.tags.words()),
    };
    if let Some(tag) = ui.tags.single() {
        let all = s.data.tag_total(tag, ui.scope);
        if all.bills > 0 {
            message = format!("{message} Across all years it has {}.", facts(s, &all));
        }
    }
    // Clearing a filter changes nothing in the book.
    let _looking = crate::ui::edits::looking();
    let mut empty = EmptyState::new(format!("Nothing tagged {within}"), message).icon(&icons::EXPENSES);
    let years = s.data.all_years(s.today);
    if ui.view == super::View::Spending && !s.data.matching_bill_indices(years, ui.scope, None, "", |b| ui.tags.matches(b)).is_empty() {
        empty = empty.before_action("expenses/tags-empty-years", "Show all years", move |s: &mut App, tx: &mut Tx| s.choose_spending_period(Choice::All(years), tx));
    }
    empty
        .action("expenses/tags-empty-clear", "Show all bills", crate::instant::switching(|s: &mut App, _: &mut Tx| s.clear_tag_filter()))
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
    let rows = tags.iter().enumerate().map(|(i, t)| {
        let key = tag_key(&t.name);
        let (a, b) = (t.name.clone(), t.name.clone());
        let line = row()
            .key(format!("expenses/tag-{key}"))
            .w_full()
            .min_h(48.0)
            .gap(8.0)
            .items_center()
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .gap(4.0)
                    .child(row().w_full().child(crate::ui::chip::Chip::<()>::new(t.name.clone()).shrink_to(72.0).build(k)))
                    .child(text(format!("{} in all years", facts(s, t))).font(k.ty.small).color(k.c.text_muted).single_line().truncate()),
            )
            .child(
                buttons::row_edit("Rename")
                    .on_press(move |s: &mut App, _: &mut Tx| s.open_rename_tag(&a))
                    .build(k)
                    .label(format!("Rename {}", t.name))
                    .key(format!("expenses/tag-{key}/rename")),
            )
            .child(
                buttons::build_danger(
                    buttons::row_danger("Delete")
                        .on_press(move |s: &mut App, _: &mut Tx| s.expenses.tags_dialog = Some(TagsDialog::Delete(b.clone()))),
                    k,
                )
                .label(format!("Delete {}", t.name))
                .key(format!("expenses/tag-{key}/delete")),
            );
        theme::row_rule(k, line, i + 1 == tags.len())
    });
    let mut body = col().key("expenses/tags/list").w_full().children(rows);
    if tags.is_empty() {
        body = body.child(text("No tags yet. Add one in the Tags field of a bill.").font(k.ty.ui).color(k.c.text_muted));
    }
    let done = Button::new("Done")
        .variant(ButtonVariant::Contrast)
        .on_press(|s: &mut App, _: &mut Tx| s.expenses.tags_dialog = None)
        .build(k)
        .default_button()
        .key("expenses/tags/done");
    Dialog::new("expenses/tags", "Tags")
        .description("Tags are made on a bill. Renaming one to a name that exists merges the two. Deleting a tag takes it off its bills; the bills stay.")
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

/// Visits Expenses' live tag filter and every saved copy set aside to be restored later
/// (an active drill's saved filter, and Trends' return state including any drill it captured).
fn visit_tag_filters(ui: &mut super::Ui, mut f: impl FnMut(&mut crate::model::tags::TagFilter)) {
    f(&mut ui.tags);
    if let Some(drill) = &mut ui.drill {
        f(&mut drill.before.tags);
    }
    if let Some(ret) = &mut ui.trends.return_to {
        f(&mut ret.tags);
        if let Some(drill) = &mut ret.drill {
            f(&mut drill.before.tags);
        }
    }
}

impl App {
    pub fn toggle_tag_filter(&mut self, tag: &str) {
        self.expenses.tags.toggle(tag);
        self.expenses.hover = None;
        self.expenses.flow.close_overflow();
        self.expenses.bills.clear_selection();
        // With no tag chosen Payees draws no Tags control (over dates with a bill), so
        // unticking the last one there shuts the menu: left open it would spring up on Bills.
        let ui = &self.expenses;
        if ui.lower == super::Lower::Payees && !ui.tags.is_active() {
            let shown = self.data.window(ui.choice(self.today), self.today).full;
            if self.data.has_bills(shown, ui.scope) {
                self.expenses.tags_menu = false;
            }
        }
        self.prune_what_changed_state();
        self.prune_trends_state();
    }

    pub fn set_tags_all(&mut self, all: bool) {
        if self.expenses.tags.all != all {
            self.expenses.tags.all = all;
            self.expenses.hover = None;
            self.expenses.flow.close_overflow();
            self.expenses.bills.clear_selection();
            self.prune_what_changed_state();
            self.prune_trends_state();
        }
    }

    pub fn clear_tag_filter(&mut self) {
        self.expenses.tags = Default::default();
        self.expenses.tags_menu = false;
        self.expenses.hover = None;
        self.expenses.flow.close_overflow();
        self.prune_what_changed_state();
        self.prune_trends_state();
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
            // The live filter and every saved copy follow the tag to its new name.
            let now = self.data.tags().into_iter().find(|t| tag_key(&t.name) == tag_key(&new)).map_or(new, |t| t.name);
            visit_tag_filters(&mut self.expenses, |f| {
                if f.has(&old) {
                    f.tags.retain(|t| tag_key(t) != tag_key(&old) && tag_key(t) != tag_key(&now));
                    f.tags.push(now.clone());
                }
            });
        }
        self.expenses.tags_dialog = Some(TagsDialog::List);
        self.prune_what_changed_state();
        self.prune_trends_state();
    }

    /// Takes the tag waiting for confirmation off its bills.
    pub fn confirm_delete_tag(&mut self) {
        if let Some(TagsDialog::Delete(tag)) = self.expenses.tags_dialog.take() {
            self.edit(|d| d.delete_tag(&tag));
            visit_tag_filters(&mut self.expenses, |f| {
                f.tags.retain(|t| tag_key(t) != tag_key(&tag));
            });
        }
        self.expenses.tags_dialog = Some(TagsDialog::List);
        self.prune_what_changed_state();
        self.prune_trends_state();
    }
}
