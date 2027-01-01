//! Set budgets / Edit budgets (18): every category with last year's figure beside it, a
//! target (blank: no limit) and how often (monthly or yearly). Saved all together; the
//! targets apply from January of the year shown and carry forward until changed.

use rune::{Align, El, Tx, col, el, row, text};
use rune_kit::{Kit, Select, SelectOption, SelectState};

use super::summary::category_label;
use crate::app::App;
use crate::model::budgets::Cadence;
use crate::model::CategoryId;
use crate::ui::{AmountDraft, AmountField, FormDialog, badges, theme};

/// One category's line in the editor.
#[derive(Clone, Debug, Default)]
pub struct EditorRow {
    pub category: CategoryId,
    pub amount: AmountDraft,
    pub cadence: Cadence,
    pub menu: SelectState,
}

/// The editor while open.
#[derive(Clone, Debug, Default)]
pub struct BudgetEditor {
    pub year: i32,
    /// "Set budgets" (nothing set yet) or "Edit budgets".
    pub first: bool,
    pub rows: Vec<EditorRow>,
    /// "Enter at least one target."
    pub error: Option<String>,
    spare: EditorRow,
}

fn row_mut(s: &mut App, i: usize) -> &mut EditorRow {
    let e = s.expenses.budget_editor.get_or_insert_with(Default::default);
    if i < e.rows.len() { &mut e.rows[i] } else { &mut e.spare }
}

impl BudgetEditor {
    fn first_invalid(&self) -> Option<CategoryId> {
        self.rows.iter().find(|r| r.amount.error.is_some()).map(|r| r.category)
    }
}

fn reveal_invalid_target(category: CategoryId, tx: &mut Tx) {
    crate::ui::reveal_invalid_in_dialog(
        tx,
        "expenses/budget-editor",
        Some("expenses/budget-editor/scroll"),
        format!("expenses/budget-editor/row-{category}"),
        format!("expenses/budget-editor/amount-{category}"),
    );
}

impl App {
    /// Set budgets / Edit budgets: the editor on the year Budgets shows.
    pub fn open_budget_editor(&mut self) {
        let year = self.budget_place().year;
        let rows = self.data.budget_categories(year).into_iter().map(|category| {
            let t = self.data.target(category, year);
            let amount = match t {
                Some((m, _)) if m.cents() % 100 == 0 => AmountDraft::with_text((m.cents() / 100).unsigned_abs().to_string()),
                _ => AmountDraft::grouped(t.map(|t| t.0)),
            };
            EditorRow { category, amount, cadence: t.map(|t| t.1).unwrap_or_default(), menu: SelectState::default() }
        }).collect();
        self.expenses.budget_editor = Some(BudgetEditor { year, first: !self.data.has_targets(year), rows, error: None, spare: EditorRow::default() });
    }

    /// Save budgets: every row at once, or the errors under their fields.
    pub fn save_budgets(&mut self, tx: &mut Tx) {
        let symbol = self.currency_symbol().to_owned();
        let Some(e) = &mut self.expenses.budget_editor else { return };
        let mut choices = Vec::new();
        for r in &mut e.rows {
            if r.amount.edit.text.trim().is_empty() {
                r.amount.error = None;
                choices.push((r.category, None));
                continue;
            }
            match r.amount.validate(&symbol, false) {
                Some(m) if m.is_positive() => choices.push((r.category, Some((m, r.cadence)))),
                Some(_) => r.amount.error = Some("Enter a positive amount.".into()),
                None => {}
            }
        }
        if let Some(bad) = e.first_invalid() {
            return reveal_invalid_target(bad, tx);
        }
        if e.first && choices.iter().all(|c| c.1.is_none()) {
            e.error = Some("Enter at least one target.".into());
            return;
        }
        let year = e.year;
        self.expenses.budget_editor = None;
        self.edit(|d| d.set_targets(year, &choices));
    }
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(e) = &s.expenses.budget_editor else { return };
    let sym = s.money_fmt();
    let tracks = [1.32, 0.92, 0.62];
    let amount_w = 122.0;
    let gap = 16.0;
    let head = |w: &str, end: bool| {
        let t = text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
        if end { t.align(Align::End).w_full() } else { t }
    };
    let mut body = col().key("expenses/budget-editor/rows").w_full()
        .child(row().w_full().h(31.0).gap(gap).px(8.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(row().grow(tracks[0]).w(0.0).child(head("Category", false)))
            .child(row().grow(tracks[1]).w(0.0).child(head(&format!("In {}", e.year - 1), true)))
            .child(row().w(amount_w).child(head("Target", false)))
            .child(row().grow(tracks[2]).w(0.0).justify_end().child(head("How often", true))));
    let cadences = [SelectOption::new("monthly", "Monthly"), SelectOption::new("yearly", "Yearly")];
    let first_error = e.first_invalid();
    for (i, r) in e.rows.iter().enumerate() {
        let name = category_label(&s.data, r.category);
        let reference = match r.cadence {
            Cadence::Monthly => s.data.previous_monthly(r.category, e.year, s.today),
            Cadence::Yearly => s.data.previous_yearly(r.category, e.year, s.today),
        };
        let field = AmountField::new(&r.amount, sym)
            .bare()
            .label(format!("{name} target"))
            .placeholder("No limit")
            .select_all_on_focus()
            .column(amount_w, 29.0)
            .key(format!("expenses/budget-editor/amount-{}", r.category));
        let field = if i == 0 && first_error.is_none() { field.autofocus() } else { field };
        let field = field.build(k, move |s: &mut App| &mut row_mut(s, i).amount);
        let current = match r.cadence { Cadence::Monthly => "monthly", Cadence::Yearly => "yearly" };
        let mut quiet = k.clone();
        quiet.c.text_base = k.c.text_muted;
        let cadence = Select::options(format!("expenses/budget-editor/often-{}", r.category), &cadences).disabled(crate::ui::edits::locked())
            .label(format!("How often for {name}"))
            .current(Some(current))
            .open_state(&r.menu, move |s: &mut App| &mut row_mut(s, i).menu)
            .on_choose(move |s: &mut App, id: &str, _: &mut Tx| {
                row_mut(s, i).cadence = if id == "yearly" { Cadence::Yearly } else { Cadence::Monthly };
            })
            .build(&quiet, layer);
        let error = r.amount.error.clone();
        let mut line = col().key(format!("expenses/budget-editor/row-{}", r.category)).w_full().px(8.0)
            .child(row().w_full().h(39.0).gap(gap).items_center()
                .child(row().grow(tracks[0]).w(0.0).min_w(0.0).gap(8.0).items_center()
                    .child(badges::bill(k, &name, "").disc(24.0))
                    .child(text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(name.clone()).shrink().min_w(0.0)))
                .child(row().grow(tracks[1]).w(0.0).justify_end()
                    .child(text(reference.map_or_else(|| "\u{2014}".to_owned(), |m| m.format(sym))).font(theme::tabular(k.ty.ui)).color(k.c.text_muted).single_line()))
                .child(row().w(amount_w).child(field))
                .child(row().grow(tracks[2]).w(0.0).justify_end().child(cadence)));
        if let Some(err) = error {
            line = line.child(row().w_full().gap(gap).pb(4.0)
                .child(el().grow(tracks[0]).w(0.0))
                .child(el().grow(tracks[1]).w(0.0))
                .child(row().w(amount_w).child(text(err).role("alert").font(k.ty.small).color(k.c.danger.fg).wrap().w(amount_w + gap)))
                .child(el().grow(tracks[2]).w(0.0)));
        }
        body = body.child(theme::row_rule(k, line, i + 1 == e.rows.len()));
    }
    let visible = 10usize.min(e.rows.len());
    let rows = col().key("expenses/budget-editor/scroll").w_full().h(31.0 + 39.0 * visible as f32 + 2.0)
        .scroll(rune::ScrollSpec::default()).child(body);
    let rows = match first_error {
        Some(id) => rows.on_mount(move |_: &mut App, tx: &mut Tx| reveal_invalid_target(id, tx)),
        None => rows,
    };
    let notes = col().w_full().gap(8.0).pt(8.0)
        .children(e.error.clone().map(|err| text(err).font(k.ty.small).color(k.c.danger.fg).role("alert")))
        .child(text("The comparison shows the monthly average or the full year, to match each target.").font(k.ty.small).color(k.c.text_muted).wrap())
        .child(text("Tab moves to the next field. Clear an amount to remove its target.").font(k.ty.small).color(k.c.text_muted).wrap());
    let any = e.rows.iter().any(|r| !r.amount.edit.text.trim().is_empty());
    FormDialog::new("expenses/budget-editor", if e.first { "Set budgets" } else { "Edit budgets" })
        .in_book(s, k)
        .width(590.0)
        .open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "expenses/budget-editor"))
        .description(format!("These targets apply to all of {} and carry forward until you change them. Earlier years stay as they were.", e.year))
        .field(rows)
        .field(notes)
        .submit_enabled(!e.first || any)
        .submit("Save budgets", App::save_budgets)
        .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.budget_editor = None)
        .build(k, layer);
}
