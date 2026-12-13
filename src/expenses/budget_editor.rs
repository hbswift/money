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

impl App {
    /// Set budgets… / Edit budgets…: the editor on the year Budgets shows.
    pub fn open_budget_editor(&mut self) {
        let year = self.budget_place().year;
        let rows = self.data.budget_categories(year).into_iter().map(|category| {
            let t = self.data.target(category, year);
            let mut amount = AmountDraft::grouped(t.map(|t| t.0));
            if let Some((m, _)) = t
                && m.cents() % 100 == 0
            {
                amount.edit = rune::TextEdit::new(crate::model::group_thousands((m.cents() / 100).unsigned_abs()));
            }
            EditorRow { category, amount, cadence: t.map(|t| t.1).unwrap_or_default(), menu: SelectState::default() }
        }).collect();
        self.expenses.budget_editor = Some(BudgetEditor { year, first: !self.data.has_targets(year), rows, error: None, spare: EditorRow::default() });
    }

    /// Save budgets: every row at once, or the errors under their fields.
    pub fn save_budgets(&mut self) {
        let symbol = self.symbol().to_owned();
        let Some(e) = &mut self.expenses.budget_editor else { return };
        let mut choices = Vec::new();
        let mut bad = false;
        for r in &mut e.rows {
            if r.amount.edit.text.trim().is_empty() {
                r.amount.error = None;
                choices.push((r.category, None));
                continue;
            }
            match r.amount.validate(&symbol, false) {
                Some(m) if m.is_positive() => choices.push((r.category, Some((m, r.cadence)))),
                Some(_) => {
                    r.amount.error = Some("Enter a positive amount.".into());
                    bad = true;
                }
                None => bad = true,
            }
        }
        if bad {
            return;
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
    let sym = s.symbol();
    let tracks = [1.32, 0.92];
    let gap = 20.0;
    let head = |w: &str, end: bool| {
        let t = text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
        if end { t.align(Align::End).w_full() } else { t }
    };
    let mut body = col().key("expenses/budget-editor/rows").w_full()
        .child(row().w_full().h(31.0).gap(gap).px(10.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(row().grow(tracks[0]).w(0.0).child(head("Category", false)))
            .child(row().grow(tracks[1]).w(0.0).child(head(&format!("In {}", e.year - 1), true)))
            .child(row().w(122.0).child(head("Target", false)))
            .child(row().grow(0.62).w(0.0).justify_end().child(head("How often", true))));
    let cadences = [SelectOption::new("monthly", "Monthly"), SelectOption::new("yearly", "Yearly")];
    for (i, r) in e.rows.iter().enumerate() {
        let name = category_label(&s.data, r.category);
        let reference = match r.cadence {
            Cadence::Monthly => s.data.previous_monthly(r.category, e.year),
            Cadence::Yearly => s.data.previous_yearly(r.category, e.year),
        };
        let field = AmountField::new(&r.amount, sym)
            .bare()
            .label(format!("{name} target"))
            .placeholder("No limit")
            .select_all_on_focus()
            .column(122.0, 29.0)
            .key(format!("expenses/budget-editor/amount-{}", r.category));
        let field = if i == 0 { field.autofocus() } else { field };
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
        let mut line = col().w_full().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak).px(10.0)
            .child(row().w_full().h(39.0).gap(gap).items_center()
                .child(row().grow(tracks[0]).w(0.0).min_w(0.0).gap(9.0).items_center()
                    .child(badges::bill(k, &name, "").disc(23.0))
                    .child(text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0)))
                .child(row().grow(tracks[1]).w(0.0).justify_end()
                    .child(text(reference.map_or_else(|| "\u{2014}".to_owned(), |m| m.format(sym))).font(theme::tabular(k.ty.ui)).color(k.c.text_muted).single_line()))
                .child(row().w(122.0).child(field))
                .child(row().grow(0.62).w(0.0).justify_end().child(cadence)));
        if let Some(err) = error {
            line = line.child(row().w_full().pb(6.0).child(el().grow(tracks[0] + tracks[1]).w(0.0))
                .child(text(err).font(k.ty.small).color(k.c.danger.fg).wrap().w(122.0 + 0.62 * 60.0)));
        }
        body = body.child(line);
    }
    let visible = 10usize.min(e.rows.len());
    let rows = rune::el().key("expenses/budget-editor/scroll").w_full().h(31.0 + 39.0 * visible as f32 + 2.0)
        .scroll(rune::ScrollSpec::default()).child(body);
    let notes = col().w_full().gap(10.0).pt(10.0)
        .children(e.error.clone().map(|err| text(err).font(k.ty.small).color(k.c.danger.fg).role("alert")))
        .child(text("The comparison shows the monthly average or the full year, to match each target.").font(k.ty.small).color(k.c.text_muted).wrap())
        .child(text("Tab moves to the next amount. Clear an amount to remove its target.").font(k.ty.small).color(k.c.text_muted).wrap());
    let any = e.rows.iter().any(|r| !r.amount.edit.text.trim().is_empty());
    FormDialog::new("expenses/budget-editor", if e.first { "Set budgets" } else { "Edit budgets" })
        .in_book(s, k)
        .width(590.0)
        .open(true)
        .description(format!("These targets apply to all of {} and carry forward until you change them. Earlier years stay as they were.", e.year))
        .field(rows)
        .field(notes)
        .submit_enabled(!e.first || any)
        .submit("Save budgets", |s: &mut App, _: &mut Tx| s.save_budgets())
        .on_cancel(|s: &mut App, _: &mut Tx| s.expenses.budget_editor = None)
        .build(k, layer);
}
