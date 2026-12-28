//! The bill dialog (add and edit) and the delete confirmation.
//!
//! The dialog opens on the category. "Add bill" (or Enter) saves the bill and closes. For a run
//! of bills, "Add another" (or Command-Enter, from any field) saves and keeps the dialog open
//! with the date and category kept, the rest cleared and focus back on the category, until Esc
//! (or Done). A kept value is replaced by typing: the date field's parts take digits over what
//! they hold, and the category list jumps to what is typed.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Kit, Select, SelectOption, SelectState, TextInput};

use super::summary::category_label;
use super::tag_input::TagsDraft;
use crate::app::App;
use crate::model::{AccountId, Bill, BillId, CategoryId, Date, ReminderId};
use crate::ui::{AmountDraft, ConfirmDialog, DateDraft, DateInput, FormDialog, TextDraft, badges, icons, leading_symbol, symbol_before, theme};

/// Where focus goes when the dialog opens and after each bill is added.
pub const FIRST_FIELD: &str = "expenses/bill/category-trigger";

/// The bill form's state while the dialog is open.
#[derive(Clone, Debug, Default)]
pub struct BillForm {
    /// The bill being edited; `None` when adding.
    pub editing: Option<BillId>,
    pub date: DateDraft,
    pub category: Option<CategoryId>,
    pub category_menu: SelectState,
    pub category_error: Option<String>,
    pub amount: AmountDraft,
    pub payee: TextDraft,
    pub note: TextDraft,
    /// The bill's tags as chips, the one being typed, and the list of matches.
    pub tags: TagsDraft,
    /// Bills added since the dialog opened, oldest first.
    pub added: Vec<BillId>,
    /// The debt the bill pays ("Pays debt"; none by default).
    pub debt: Option<AccountId>,
    pub debt_menu: SelectState,
    /// The reminder occurrence this bill was opened from (Log bill): saved positive, it
    /// answers that occurrence once.
    pub from: Option<(ReminderId, u32)>,
    /// The line under the amount in place of its help ("Last bill on Oct 21 · Check this
    /// month's amount.").
    pub hint: Option<String>,
}

impl BillForm {
    /// An empty form dated `date`.
    pub fn new(date: Date, category: Option<CategoryId>) -> BillForm {
        BillForm { date: DateDraft::new(date), category, ..BillForm::default() }
    }

    /// The form prefilled with `bill`.
    pub fn edit(bill: &Bill) -> BillForm {
        BillForm {
            editing: Some(bill.id),
            date: DateDraft::new(bill.date),
            category: Some(bill.category),
            amount: AmountDraft::new(Some(bill.amount)),
            payee: TextDraft::new(&bill.payee),
            note: TextDraft::new(&bill.note),
            tags: TagsDraft::of(&bill.tags),
            debt: bill.debt,
            ..BillForm::default()
        }
    }

    /// Ready for the next bill: date and category kept, everything else cleared.
    pub fn next(&mut self) {
        self.amount = AmountDraft::default();
        self.payee = TextDraft::default();
        self.note = TextDraft::default();
        self.tags = TagsDraft::default();
        // Never carried to an unrelated next bill.
        self.debt = None;
        self.from = None;
        self.hint = None;
        self.category_error = None;
        self.date.error = None;
    }
}

fn form(s: &mut App) -> &mut BillForm {
    // The dialog only exists while `form` is Some; a stray event after it closed edits a
    // throwaway form instead of panicking.
    s.expenses.form.get_or_insert_with(BillForm::default)
}

/// Keep the amount centred as the digits change. Reduce the type before
/// a large balance needs horizontal scrolling in the editor.
fn amount(s: &App, k: &Kit, f: &BillForm) -> El {
    let a = &f.amount;
    let shown = if a.edit.text.is_empty() { "0.00".to_owned() } else { crate::model::grouping::drawn(&a.edit.text) };
    let shown = shown.as_str();
    let symbol = leading_symbol(s.symbol(), &a.edit.text);
    let measure = |size| {
        rune::text::measure(shown, &[], theme::display(size), None).0.ceil()
            + rune::text::measure(symbol, &[], theme::display(size * 0.86), None).0.ceil()
    };
    let size = (45.0 * (364.0 / measure(45.0)).min(1.0)).max(21.0);
    let width = (measure(size) + 29.0).min(400.0);
    let help = f.hint.as_deref().unwrap_or("A refund is a negative amount.");
    let input = TextInput::new(&a.edit).disabled(crate::ui::edits::locked())
        .label("Amount").description(a.error.as_deref().unwrap_or(help)).placeholder("0.00")
        .plain().caret_color(theme::blue(k)).text_style(theme::display(size)).width(Some(width)).height(56.0)
        .leading(symbol_before(k, s.symbol(), &a.edit.text, theme::display(size * 0.86)).mr(-4.0))
        .invalid(a.error.is_some())
        .replace_ranges(crate::ui::grouping::commas(&a.edit.text))
        .on_edit(|s: &mut App| &mut form(s).amount.edit)
        .on_change(|s: &mut App, _: &mut Tx| {
            let a = &mut form(s).amount;
            crate::ui::grouping::draw(&mut a.edit, &mut a.prior);
            a.error = None;
        })
        .build(k).key("expenses/bill/amount");
    let mut line = col().w_full().items_center().pt(5.0).pb(6.0)
        .child(text("Amount").font(k.ty.ui_medium).color(k.c.text_muted))
        .child(input);
    if let Some(why) = &a.error {
        line = line.child(error(k, why));
    } else if f.hint.is_some() || (a.edit.focused && a.edit.text.is_empty()) {
        line = line.child(text(help.to_owned()).font(k.ty.small).color(k.c.text_muted).wrap());
    }
    line
}

fn error(k: &Kit, message: &str) -> El {
    text(message.to_owned()).font(k.ty.small).color(k.c.danger.fg).wrap().role("alert")
}

/// The field fills the row, including the space to the left of its value.
fn detail(k: &Kit, entry: &TextDraft, label: &str, placeholder: &str, key: &str,
          get: fn(&mut BillForm) -> &mut TextDraft) -> El {
    let style = theme::body(14.0, 520.0, 19.0);
    let shown = if entry.edit.text.is_empty() { placeholder } else { &entry.edit.text };
    let space = (270.0 - rune::text::measure(shown, &[], style, None).0.ceil() - 25.0).max(0.0);
    TextInput::new(&entry.edit).disabled(crate::ui::edits::locked()).label(label).placeholder(placeholder).text_style(style)
        .plain().width(Some(270.0)).height(36.0).leading(el().w(space))
        .on_edit(move |s: &mut App| &mut get(form(s)).edit)
        .build(k).key(key).mr(-8.0)
}

fn line(k: &Kit, label: &str, value: El, last: bool) -> El {
    let line = row().w_full().gap(8.0).min_h(49.0).items_center()
        .child(text(label.to_owned()).font(theme::body(14.0, 450.0, 19.0)).color(k.c.text_muted))
        .child(col().grow(1.0).w(0.0).min_w(0.0).items_end().child(value));
    if last { line } else { line.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak) }
}

/// The kit's standard option uses focus_highlight, which moves focus whenever a
/// different row slides under the pointer during keyboard scrolling. Keep the kit
/// trigger, listbox, navigation and type-ahead. Move focus only on real pointer motion.
fn category_menu(k: &Kit, layer: &mut Vec<El>, f: &BillForm, options: Vec<SelectOption>, current: Option<&str>) {
    let surface = rune_kit::popover::raised(k, col().w(230.0).max_h(206.0).shrink().min_h(0.0), k.radius.md);
    let kit = k.clone();
    let (heading, muted) = (k.ty.small_medium, k.c.text_muted);
    rune_kit::headless::Select::new("expenses/bill/category")
        .options(options).current(current).label("Category")
        .open_state(&f.category_menu, |s: &mut App| &mut form(s).category_menu)
        .placement(rune_kit::Placement::BottomEnd).gap(2.0)
        .emit_active_descendant(false)
        .surface(surface)
        .rows_container(col().key("rows").padding(4.0).gap(2.0))
        .render_group(move |i, group| {
            text(group).key(format!("group-{i}")).font(heading).color(muted).px(12.0).py(5.0)
        })
        .render_option(move |option| {
            let key = format!("expenses/bill/category-option-{}", option.id);
            row().h(28.0).px(12.0).items_center().gap(6.0).radius(kit.radius.sm)
                .focus_fill(kit.c.hover).no_focus_ring()
                .on_pointer_move_any(move |_, tx| tx.focus(key.clone(), true))
                .child(text(option.label).font(kit.ty.ui_compact).color(kit.c.text_base)
                    .single_line().grow(1.0).min_w(0.0).truncate().help_when_truncated(option.label).a11y_hidden())
                .children(option.selected.then(|| rune::icon(kit.glyph.check_small, 14.0).color(kit.c.icon_base).a11y_hidden()))
        })
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            let f = form(s);
            f.category = id.parse().ok().map(CategoryId);
            f.category_error = None;
        })
        .build_overlay_with(layer, |rows| k.scroll_bar(rune_kit::popover::fit_scroll(rows)));
}

/// Mounts the bill dialog in `layer` while it's open.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.expenses.form else { return };
    let d = &s.data;
    let date = DateInput::new(&f.date).inline(false).label("Date").key("expenses/bill/date")
        .build_with_submit(k, layer, |s: &mut App| {
            let ui = &mut s.expenses;
            ui.form.as_mut().map_or(&mut ui.closed_date, |f| &mut f.date)
        }, |s| { s.submit_bill_form(); });
    // Active categories, plus the bill's own if it has since been archived.
    let mut shown: Vec<_> = d.categories.iter().filter(|c| !c.archived || Some(c.id) == f.category).collect();
    shown.sort_by_key(|c| !c.utility); // stable: utilities first, each group in list order
    let options: Vec<SelectOption> = shown
        .into_iter()
        .map(|c| {
            SelectOption::new(c.id.to_string(), category_label(d, c.id)).group(if c.utility { "Utilities" } else { "Other spending" })
        })
        .collect();
    let current = f.category.map(|c| c.to_string());
    let mut select = Select::options("expenses/bill/category", &options).disabled(crate::ui::edits::locked())
        .label("Category")
        .placeholder("Choose\u{2026}")
        .invalid(f.category_error.is_some())
        .current(current.as_deref())
        .open_state(&f.category_menu, |s: &mut App| &mut form(s).category_menu)
        .on_toggle_tx(|s: &mut App, tx: &mut Tx| {
            if let Some(id) = form(s).category {
                tx.scroll_center_in_instant("expenses/bill/category-content", format!("expenses/bill/category-option-{id}"));
            }
        });
    if let Some(id) = f.category {
        select = select.leading(badges::bill(k, &category_label(d, id), &f.payee.edit.text).disc(25.0));
    }
    let mut look = k.clone();
    look.glyph.chevron_down = &icons::UP_DOWN;
    look.ty.ui_medium = theme::body(14.0, 525.0, 19.0);
    // The established keyboard path starts with category, then amount,
    // payee and the remaining rows in visual order.
    if f.category_menu.is_open() && !crate::ui::edits::locked() {
        category_menu(k, layer, f, options, current.as_deref());
    }
    let select = select.build_trigger(&look).key(FIRST_FIELD).tab_index(1).max_w(280.0);
    let mut category = col().items_end().gap(2.0).child(select);
    if let Some(why) = &f.category_error { category = category.child(error(k, why)); }
    let payee = detail(k, &f.payee, "Payee", "Add a payee", "expenses/bill/payee", |f| &mut f.payee);
    let note = detail(k, &f.note, "Note", "Add a note", "expenses/bill/note", |f| &mut f.note);
    let (tags, tag_list) = super::tag_input::field(s, k, f);
    let mut details = col().w_full().px(15.0).radius(14.0).fill(theme::card_fill(k)).border(1.0, k.c.border_weak)
        .child(line(k, "Payee", payee, false))
        .child(line(k, "Category", category, false));
    if let Some(debt) = debt_select(s, k, layer, f.debt, &f.debt_menu, false, "expenses/bill/debt", |s: &mut App| &mut form(s).debt_menu, |s: &mut App, id| form(s).debt = id) {
        details = details.child(line(k, "Pays debt", debt.max_w(280.0), false));
    }
    let details = details
        .child(line(k, "Date", date, false))
        .child(line(k, "Tags", tags, false))
        .child(line(k, "Note", note, true));
    let editing = f.editing.is_some();
    let mut dialog = FormDialog::new("expenses/bill", if editing { "Edit bill" } else { "Add bill" })
        .open(true)
        .in_book(s, k).width(462.0)
        .field(amount(s, k, f)).field(details.mb(8.0))
        .submit(if editing { "Save" } else { "Add bill" }, |s: &mut App, tx: &mut Tx| {
            s.submit_bill_form();
            s.land_switch(tx);
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_bill_form());
    if !editing {
        dialog = dialog.secondary("Add another", |s: &mut App, tx: &mut Tx| s.submit_bill_form_and_stay_tx(tx));
    }
    if let Some(last) = f.added.last().and_then(|id| d.bill(*id)) {
        let n = f.added.len();
        let mut what = vec![category_label(d, last.category), last.amount.format(s.symbol()), last.date.short()];
        if !last.payee.is_empty() {
            what.insert(0, last.payee.clone());
        }
        let what = what.join(" \u{b7} ");
        let line = if n == 1 { format!("Added {what}.") } else { format!("Added {what}. {n} bills added.") };
        dialog = dialog
            .saved(Some(line))
            .description("The date and category are kept from the last bill; typing in either replaces it. Press Esc when you're done.")
            .cancel_label("Done");
    }
    dialog.build(k, layer);
    // The list of matching tags hangs under the field, above the dialog.
    layer.extend(tag_list);
}

#[allow(clippy::too_many_arguments)]
/// "Pays debt": None first, then the book's mortgages, loans and other debts (and the
/// chosen one, archived or not). `None` when there is nothing to offer and nothing chosen.
pub fn debt_select(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    chosen: Option<AccountId>,
    state: &SelectState,
    field: bool,
    key: &str,
    menu: impl for<'a> Fn(&'a mut App) -> &'a mut SelectState + Clone + 'static,
    pick: impl Fn(&mut App, Option<AccountId>) + Clone + 'static,
) -> Option<El> {
    let debts = s.data.payable_debts();
    if debts.is_empty() && chosen.is_none() {
        return None;
    }
    let mut options = vec![SelectOption::new("none", "None")];
    options.extend(debts.iter().map(|a| SelectOption::new(a.id.to_string(), s.data.debt_label(a.id))));
    if let Some(c) = chosen
        && !debts.iter().any(|a| a.id == c)
    {
        options.push(SelectOption::new(c.to_string(), s.data.debt_label(c)));
    }
    let current = chosen.map_or_else(|| "none".to_owned(), |c| c.to_string());
    let mut look = k.clone();
    if !field {
        look.glyph.chevron_down = &icons::UP_DOWN;
        look.ty.ui_medium = theme::body(14.0, 525.0, 19.0);
    }
    let select = Select::options(key.to_owned(), &options).disabled(crate::ui::edits::locked());
    let select = if field { select.appearance(rune_kit::SelectAppearance::Field).fill() } else { select };
    Some(select
        .label("Pays debt")
        .current(Some(&current))
        .open_state(state, menu)
        .on_choose(move |s: &mut App, id: &str, _: &mut Tx| pick(s, id.parse().ok().map(AccountId)))
        .build(&look, layer)
        .append_control_description("Optional. Count the full bill as paid toward a debt. Credit card payments are transfers."))
}

/// "Delete this bill?" while one is waiting for confirmation.
pub fn delete_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(bill) = s.expenses.delete.and_then(|id| s.data.bill(id)) else { return };
    let mut what = format!(
        "{} · {} · {}. This can't be undone.",
        category_label(&s.data, bill.category),
        bill.amount.format(s.symbol()),
        bill.date.short()
    );
    // B3 workflow 10: an occurrence it answered opens again, said before it happens.
    for r in s.data.reminders.iter() {
        for x in r.resolved.iter().filter(|x| x.bill == Some(bill.id)) {
            what.push_str(&format!(" The {} reminder for {} will be open again.", r.date_of(x.occurrence).short(), r.payee));
        }
    }
    // Deleting the last linked bill in a Saved vs grew pair takes its adjustment too: said
    // here (B4, point 4), and confirming agrees.
    let mut trial = s.data.clone();
    trial.delete_bill(bill.id);
    let orphaned = s.link_changes_to(&trial);
    let mut d = ConfirmDialog::new("expenses/delete-bill", "Delete this bill?", what).open(true);
    if !orphaned.is_empty() {
        let lines = crate::networth::link_question::lines(s, &orphaned, true);
        d = d.cancel_is_default().body(rune::col().w_full().gap(8.0).children(lines.into_iter().map(|l| rune::text(l).font(k.ty.ui).color(k.c.text_base).wrap().w_full())).key("expenses/delete-bill/adjustments"));
    }
    d.confirm("Delete bill", |s: &mut App, tx: &mut Tx| {
            s.confirm_delete_bill();
            s.land_switch(tx);
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.delete = None)
        .build(k, layer);
}
