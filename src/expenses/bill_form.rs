//! The bill dialog (add and edit) and the delete confirmation.
//!
//! The dialog opens on the category. "Add bill" (or Enter) saves the bill and closes. For a run
//! of bills, "Add another" (or Command-Enter, from any field) saves and keeps the dialog open
//! with the date and category kept, the rest cleared and focus back on the category, until Esc
//! (or Done). A kept value is replaced by typing: the date field's parts take digits over what
//! they hold, and the category list jumps to what is typed.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Kit, Select, SelectOption, SelectState, TextInput};

use super::split_editor::{self, SplitDraft};
use super::summary::{bill_category_summary, category_label};
use super::tag_input::TagsDraft;
use crate::app::App;
use crate::receipts;
use crate::model::{AccountId, Bill, BillId, CategoryId, Date, Money, ReminderId};
use crate::ui::{AmountDraft, AmountField, ConfirmDialog, DateDraft, DateInput, FormDialog, TextDraft, badges, buttons, icons, form_group, form_row, theme};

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
    /// When `Some`, this bill is being split across two or more categories.
    pub splits: Option<SplitDraft>,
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
    /// Its receipts: those on the bill, and those waiting for Save.
    pub files: receipts::files::FilesDraft,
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
            splits: bill.is_split().then(|| SplitDraft::from_splits(&bill.splits)),
            amount: AmountDraft::new(Some(bill.amount)),
            payee: TextDraft::new(&bill.payee),
            note: TextDraft::new(&bill.note),
            tags: TagsDraft::of(&bill.tags),
            debt: bill.debt,
            files: receipts::files::FilesDraft::of(bill),
            ..BillForm::default()
        }
    }

    /// Ready for the next bill: date and category kept, everything else cleared.
    pub fn next(&mut self) {
        if let Some(first) = self.splits.as_ref().and_then(|s| s.lines.first()).and_then(|l| l.category) {
            self.category = Some(first);
        }
        self.splits = None;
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
        self.files = Default::default();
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
    let help = f.hint.as_deref().unwrap_or("A refund is a negative amount.");
    let input = AmountField::new(a, s.money_fmt()).centered().help(help)
        .key("expenses/bill/amount").build_taking_paste(
            k,
            |s: &mut App| &mut form(s).amount,
            |s: &mut App| {
                if let Some(sp) = form(s).splits.as_mut() {
                    sp.error = None;
                    for l in &mut sp.lines {
                        if l.amount_wrong_sign {
                            l.amount.error = None;
                            l.amount_wrong_sign = false;
                        }
                    }
                }
            },
            Some(receipts::form::paste_in_field),
        );
    let mut line = col().w_full().items_center().py(4.0).gap(4.0)
        .child(text("Amount").font(k.ty.ui_medium).color(k.c.text_muted))
        .child(input);
    if let Some(why) = &a.error {
        line = line.child(text(why.clone()).font(k.ty.small).color(k.c.danger.fg).wrap().role("alert"));
    } else if f.hint.is_some() || (a.edit.focused && a.edit.text.is_empty()) {
        line = line.child(text(help.to_owned()).font(k.ty.small).color(k.c.text_muted).wrap());
    }
    line
}

/// The field fills the row, including the space to the left of its value.
fn detail(k: &Kit, entry: &TextDraft, label: &str, placeholder: &str, key: &str,
          get: fn(&mut BillForm) -> &mut TextDraft) -> El {
    let style = theme::CARD_LABEL;
    let shown = if entry.edit.text.is_empty() { placeholder } else { &entry.edit.text };
    let space = (270.0 - rune::text::measure(shown, &[], style, None).0.ceil() - 25.0).max(0.0);
    TextInput::new(&entry.edit).disabled(crate::ui::edits::locked()).label(label).placeholder(placeholder).text_style(style)
        .plain().width(Some(270.0)).height(36.0).leading(el().w(space))
        .on_edit(move |s: &mut App| &mut get(form(s)).edit)
        .on_input_paste(receipts::form::paste_in_field)
        .build(k).key(key).mr(-8.0)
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
        .placement(rune_kit::Placement::BottomEnd).gap(4.0)
        .emit_active_descendant(false)
        .surface(surface)
        .rows_container(col().key("rows").padding(4.0).gap(4.0))
        .render_group(move |i, group| {
            text(group).key(format!("group-{i}")).font(heading).color(muted).px(12.0).py(4.0)
        })
        .render_option(move |option| {
            let key = format!("expenses/bill/category-option-{}", option.id);
            row().h(28.0).px(12.0).items_center().gap(4.0).radius(kit.radius.sm)
                .focus_fill(kit.c.hover).no_focus_ring()
                .on_pointer_move_any(move |_, tx| tx.focus(key.clone(), true))
                .child(text(option.label).font(kit.ty.ui_compact).color(kit.c.text_base)
                    .single_line().grow(1.0).min_w(0.0).truncate().help_when_truncated(option.label).a11y_hidden())
                .children(option.selected.then(|| rune::icon(kit.glyph.check_small, 12.0).color(kit.c.icon_base).a11y_hidden()))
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
    // While one of its receipts is open the viewer has its place.
    let Some(f) = s.expenses.form.as_ref().filter(|_| s.receipts.viewer.is_none()) else { return };
    let d = &s.data;
    let date = DateInput::new(&f.date).inline(false).label("Date").key("expenses/bill/date")
        .build_with_change_and_submit(k, layer, |s: &mut App| {
            let ui = &mut s.expenses;
            ui.form.as_mut().map_or(&mut ui.closed_date, |f| &mut f.date)
        }, |_| {}, |s, tx| { s.submit_bill_form_tx(tx); });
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
        select = select.leading(badges::bill(k, &category_label(d, id), &f.payee.edit.text).disc(24.0));
    }
    let mut look = k.clone();
    look.glyph.chevron_down = &icons::UP_DOWN;
    look.ty.ui_medium = theme::CARD_LABEL;
    // The established keyboard path starts with category, then amount,
    // payee and the remaining rows in visual order.
    if f.category_menu.is_open() && !crate::ui::edits::locked() {
        category_menu(k, layer, f, options, current.as_deref());
    }
    let select = select.build_trigger(&look).key(FIRST_FIELD).tab_index(1).max_w(280.0);
    let payee = detail(k, &f.payee, "Payee", "Add a payee", "expenses/bill/payee", |f| &mut f.payee);
    let note = detail(k, &f.note, "Note", "Add a note", "expenses/bill/note", |f| &mut f.note);
    let (tags, tag_list) = super::tag_input::field(s, k, f);
    let active_cats = d.categories.iter().filter(|c| !c.archived).count();
    let mut details = form_group(k)
        .key("expenses/bill/details")
        .child(form_row(k, "Payee", payee, None, false).key("expenses/bill/row-payee"));
    if f.splits.is_none() {
        let mut cat_ctrl = row().gap(8.0).items_center().child(select);
        if active_cats >= 2 && !crate::ui::edits::locked() {
            cat_ctrl = cat_ctrl.child(
                buttons::row_edit("Split")
                    .on_press(|s: &mut App, tx: &mut Tx| s.start_bill_split(tx))
                    .build(k)
                    .key("expenses/bill/split"),
            );
        }
        details = details.child(form_row(k, "Category", cat_ctrl, f.category_error.as_deref(), false).key("expenses/bill/row-category"));
    }
    if let Some(debt) = debt_select(s, k, layer, f.debt, &f.debt_menu, false, "expenses/bill/debt", |s: &mut App| &mut form(s).debt_menu, |s: &mut App, id| form(s).debt = id) {
        details = details.child(form_row(k, "Pays debt", debt.max_w(280.0), None, false).key("expenses/bill/row-debt"));
    }
    let details = details
        .child(form_row(k, "Date", date, f.date.error.as_deref(), false).key("expenses/bill/row-date"))
        .child(form_row(k, "Tags", tags, None, false).key("expenses/bill/row-tags"))
        .child(form_row(k, "Note", note, None, true).key("expenses/bill/row-note"));
    let split_block = f.splits.as_ref().map(|sp| {
        let parsed_total = Money::parse(f.amount.edit.text.trim(), s.currency_symbol()).ok();
        let inner = split_editor::editor(
            s,
            k,
            layer,
            "expenses/bill",
            "expenses/bill/split",
            sp,
            parsed_total,
            split_editor::EditorMode::BillForm,
            |s: &mut App| {
                if let Some(sp) = s.expenses.form.as_mut().and_then(|f| f.splits.as_mut()) {
                    sp
                } else {
                    &mut s.expenses.split_scratch.draft
                }
            },
            |s: &mut App, lid: u64, tx: &mut Tx| s.remove_bill_split_line(lid, tx),
            |s: &mut App, tx: &mut Tx| s.add_bill_split_line(tx),
        );
        form_group(k).key("expenses/bill/split-group").px(12.0).py(12.0).child(inner)
    });
    let editing = f.editing.is_some();
    let width = if f.splits.is_some() { 504.0 } else { 462.0 };
    let mut dialog = FormDialog::new("expenses/bill", if editing { "Edit bill" } else { "Add bill" })
        .open(true)
        .in_book(s, k).width(width)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "expenses/bill"))
        .field(amount(s, k, f).key("expenses/bill/amount-wrap"));
    if let Some(sb) = split_block {
        dialog = dialog.field(sb);
    }
    let mut dialog = dialog.field(details).field(receipts::form::section(s, k, f, width))
        .submit_enabled(!f.files.busy())
        .submit(if f.files.busy() { "Saving\u{2026}" } else if editing { "Save" } else { "Add bill" }, |s: &mut App, tx: &mut Tx| {
            s.submit_bill_form_tx(tx);
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_bill_form());
    if !editing {
        dialog = dialog.secondary("Add another", |s: &mut App, tx: &mut Tx| s.submit_bill_form_and_stay_tx(tx));
    }
    if let Some(last) = f.added.last().and_then(|id| d.bill(*id)) {
        let n = f.added.len();
        let mut what = vec![bill_category_summary(d, last), last.amount.format(s.money_fmt()), last.date.short()];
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
    // The dialog's panel, in the centring layer the kit just pushed: Rune hands a modal's own
    // element what is dropped on it, and a paste no field takes.
    if !crate::ui::edits::locked()
        && let Some(centring) = layer.last_mut()
        && let Some(panel) = centring.children.pop()
    {
        centring.children.push(receipts::form::catches(panel));
    }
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
        look.ty.ui_medium = theme::CARD_LABEL;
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
        bill_category_summary(&s.data, bill),
        bill.amount.format(s.money_fmt()),
        bill.date.short()
    );
    if !bill.files.is_empty() {
        let n = bill.files.len();
        what.push_str(&format!(" {} with it. Money\u{2019}s backups on this Mac keep {} for as long as they list the bill.", if n == 1 { "Its receipt goes".to_owned() } else { format!("Its {n} receipts go") }, if n == 1 { "it" } else { "them" }));
    }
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
    let extra = (!orphaned.is_empty()).then(|| {
        let lines = crate::networth::link_question::lines(s, &orphaned, true);
        rune::col().w_full().gap(8.0).children(lines.into_iter().map(|l| rune::text(l).font(k.ty.ui).color(k.c.text_base).wrap().w_full())).key("expenses/delete-bill/adjustments")
    });
    if !orphaned.is_empty() {
        d = d.cancel_is_default();
    }
    if let Some(body) = crate::ui::privacy::confirm_body(s, k, "expenses/delete-bill", extra) {
        d = d.body(body);
    }
    d.confirm("Delete bill", |s: &mut App, tx: &mut Tx| {
        s.confirm_delete_bill();
        if s.cashflow.calendar.status.is_some() {
            tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/summary");
            tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/status-bar");
        }
    })
        .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.delete = None)
        .build(k, layer);
}
