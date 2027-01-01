//! Split-purchase dialog and detail-card summary for CSV import review.
//!
//! Split is offered on one purchase or refund row at a time, never in bulk, and never saves a
//! merchant rule. An unfinished split can be saved to the draft (`Save unfinished`), keeping
//! the row in `To review` with an inline explanation and blocking posting until it adds up.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::copy::{account_label, default_category_for_row};
use crate::app::App;
use crate::expenses::category_name;
use crate::expenses::split_editor::{self, EditorMode, SplitDraft};
use crate::model::CategoryId;
use crate::model::csv_import::{
    DraftSplitLine, ImportRowId, ParsedRow, ReviewAction, ReviewReason, ReviewRow, RowBucket,
    RowState, SourceKind, UserOutcome,
};
use crate::ui::{FormDialog, MoneyText, buttons, theme};

/// Open state for CSV review's "Split purchase" modal dialog.
#[derive(Clone, Debug)]
pub struct ImportSplitDialog {
    pub row: ImportRowId,
    pub draft: SplitDraft,
}

impl App {
    /// Opens the Split purchase / refund dialog for one CSV review row.
    pub fn open_import_split(&mut self, row_id: ImportRowId, tx: &mut Tx) {
        let Some(draft) = self.data.import.draft.as_ref() else { return };
        let Some(r) = draft.row(row_id) else { return };
        let Some(parsed) = draft.parsed(r) else { return };
        if r.is_income_row() || parsed.amount.is_zero() {
            return;
        }
        let mut sp = match &r.decision.action {
            Some(UserOutcome::Split { lines }) if !lines.is_empty() => {
                let mut d = SplitDraft::from_draft_lines(lines);
                while d.lines.len() < 2 {
                    d.add_line(Some(parsed.amount), self.currency_symbol());
                }
                d
            }
            _ => {
                let picked = self
                    .import
                    .detail_cat_pick
                    .filter(|(rid, _)| *rid == row_id)
                    .map(|(_, c)| c)
                    .or_else(|| default_category_for_row(self, r));
                SplitDraft::start(picked)
            }
        };
        sp.error = None;
        let focus = if sp.lines.first().and_then(|l| l.category).is_some() {
            "import/split/amt-1"
        } else {
            "import/split/cat-1-trigger"
        };
        self.import.split_dialog = Some(ImportSplitDialog { row: row_id, draft: sp });
        tx.focus_when_shown(focus, true);
    }

    pub fn add_import_split_line(&mut self, tx: &mut Tx) {
        let symbol = self.currency_symbol().to_owned();
        let Some(row_id) = self.import.split_dialog.as_ref().map(|d| d.row) else { return };
        let total = self
            .data
            .import
            .draft
            .as_ref()
            .and_then(|d| d.row(row_id).and_then(|r| d.parsed(r)))
            .map(|p| p.amount);
        let Some(dlg) = &mut self.import.split_dialog else { return };
        let lid = dlg.draft.add_line(total, &symbol);
        tx.focus_when_shown(format!("import/split/cat-{lid}-trigger"), true);
    }

    pub fn remove_import_split_line(&mut self, lid: u64, _tx: &mut Tx) {
        let Some(dlg) = &mut self.import.split_dialog else { return };
        if dlg.draft.lines.len() <= 2 {
            return;
        }
        dlg.draft.remove_line(lid);
    }

    pub fn cancel_import_split(&mut self) {
        self.import.split_dialog = None;
    }

    /// Validates and commits a completed split on the CSV row; leaves dialog open with inline
    /// errors scrolled into view if unfinished or invalid.
    pub fn save_import_split(&mut self, tx: &mut Tx) {
        let symbol = self.currency_symbol().to_owned();
        let active_known: Vec<CategoryId> = self
            .data
            .categories
            .iter()
            .filter(|c| !c.archived)
            .map(|c| c.id)
            .collect();
        let Some(row_id) = self.import.split_dialog.as_ref().map(|d| d.row) else { return };
        let Some(total) = self
            .data
            .import
            .draft
            .as_ref()
            .and_then(|d| d.row(row_id).and_then(|r| d.parsed(r)))
            .map(|p| p.amount)
        else {
            self.import.split_dialog = None;
            return;
        };
        let Some(dlg) = &mut self.import.split_dialog else { return };
        let Some(valid) = dlg.draft.validate(total, &active_known, &symbol) else {
            split_editor::reveal_invalid(&dlg.draft, "import/split", "import/split", tx);
            return;
        };
        let lines: Vec<DraftSplitLine> = valid
            .into_iter()
            .map(|l| DraftSplitLine { category: Some(l.category), amount: Some(l.amount) })
            .collect();
        self.import.split_dialog = None;
        self.run_import_step(ReviewAction::SetSplit { row: row_id, lines });
    }

    /// Saves an unfinished split into the review draft so the person can return later (row stays
    /// in To review and cannot be posted until it adds up). Refuses only unparseable amount text
    /// so typed input is never silently discarded.
    pub fn save_unfinished_import_split(&mut self, tx: &mut Tx) {
        let symbol = self.currency_symbol().to_owned();
        let Some(dlg) = &mut self.import.split_dialog else { return };
        let Some(lines) = dlg.draft.validate_unfinished(&symbol) else {
            split_editor::reveal_invalid(&dlg.draft, "import/split", "import/split", tx);
            return;
        };
        let row = dlg.row;
        self.import.split_dialog = None;
        self.run_import_step(ReviewAction::SetSplit { row, lines });
    }
}

/// Mounts the "Split purchase" modal dialog while open.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(dlg) = &s.import.split_dialog else { return };
    let Some(draft) = s.data.import.draft.as_ref() else { return };
    let Some(r) = draft.row(dlg.row) else { return };
    let Some(parsed) = draft.parsed(r) else { return };
    let sym = s.money_fmt();
    let payee = super::mapping_view::mask_if_amount(draft.display_payee(r), sym);
    let acct = account_label(s, r.source_account);

    let title = if !sym.is_hidden() && parsed.amount.is_negative() {
        "Split refund"
    } else {
        "Split purchase"
    };

    let header = row()
        .key("import/split/summary")
        .w_full()
        .gap(12.0)
        .items_center()
        .px(12.0)
        .py(12.0)
        .radius(12.0)
        .fill(theme::tint(k))
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .child(text(payee).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(
                    text(format!("{} \u{b7} {acct}", parsed.date.short()))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .single_line()
                        .truncate(),
                ),
        )
        .child(MoneyText::new(parsed.amount, sym).style(theme::CARD_LABEL).build(k));

    let editor = split_editor::editor(
        s,
        k,
        layer,
        "import/split",
        "import/split",
        &dlg.draft,
        Some(parsed.amount),
        EditorMode::CsvImport,
        |s: &mut App| {
            if let Some(d) = &mut s.import.split_dialog {
                &mut d.draft
            } else {
                &mut s.expenses.split_scratch.draft
            }
        },
        |s: &mut App, lid: u64, tx: &mut Tx| s.remove_import_split_line(lid, tx),
        |s: &mut App, tx: &mut Tx| s.add_import_split_line(tx),
    );

    let active_known: Vec<CategoryId> = s
        .data
        .categories
        .iter()
        .filter(|c| !c.archived)
        .map(|c| c.id)
        .collect();
    let complete = dlg.draft.is_complete(parsed.amount, &active_known, s.currency_symbol());
    let mut form = FormDialog::new("import/split", title)
        .open(true)
        .width(504.0)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "import/split"))
        .field(header)
        .field(editor)
        .submit("Save split", |s: &mut App, tx: &mut Tx| s.save_import_split(tx))
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_import_split());
    if !complete {
        form = form.footer_leading(
            buttons::secondary("Save unfinished")
                .on_press(|s: &mut App, tx: &mut Tx| s.save_unfinished_import_split(tx))
                .build(k)
                .key("import/split/save-unfinished"),
        );
    }
    form.build(k, layer);
}

/// Detail-card breakdown section shown when a CSV row has a finished or unfinished split.
pub fn detail_split_section(s: &App, k: &Kit, r: &ReviewRow, bound_scroll: bool) -> El {
    let sym = s.money_fmt();
    let mut lines_col = col().w_full().gap(4.0);
    let mut line_count = 0usize;
    if !r.state.splits().is_empty() {
        line_count = r.state.splits().len();
        for part in r.state.splits() {
            lines_col = lines_col.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(
                        text(category_name(&s.data, part.category))
                            .font(k.ty.small_medium)
                            .color(k.c.text_base)
                            .single_line()
                            .truncate()
                            .grow(1.0)
                            .w(0.0),
                    )
                    .child(MoneyText::new(part.amount, sym).style(k.ty.small_medium).build(k)),
            );
        }
    } else if let Some(UserOutcome::Split { lines }) = &r.decision.action {
        line_count = lines.len();
        for line in lines {
            let cat_str = line
                .category
                .map(|c| category_name(&s.data, c))
                .unwrap_or_else(|| "Choose category".to_owned());
            let amt_el = match line.amount {
                Some(m) => MoneyText::new(m, sym).style(k.ty.small_medium).build(k),
                None => text("\u{2014}").font(k.ty.small).color(k.c.text_muted).single_line(),
            };
            lines_col = lines_col.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(
                        text(cat_str)
                            .font(k.ty.small)
                            .color(if line.category.is_some() { k.c.text_base } else { k.c.warning.fg })
                            .single_line()
                            .truncate()
                            .grow(1.0)
                            .w(0.0),
                    )
                    .child(amt_el),
            );
        }
    }
    let lines_el = if bound_scroll && line_count > 4 {
        k.scroll_bar(lines_col.key("import/detail/split-scroll").max_h(100.0).scroll(rune::ScrollSpec::default()))
    } else {
        lines_col
    };

    row()
        .w_full()
        .gap(8.0)
        .items_start()
        .child(text("Split").font(k.ty.small).color(k.c.text_muted).w(super::detail::DETAIL_LABEL_W))
        .child(lines_el.grow(1.0).w(0.0).min_w(0.0))
}

/// Detail-card action bar for a CSV row that is currently split (finished or unfinished).
/// Never shows Remember or bulk Apply to N in view.
pub fn detail_split_actions(
    s: &App,
    k: &Kit,
    controls_kit: &Kit,
    r: &ReviewRow,
    parsed: &ParsedRow,
    in_merchant_group: bool,
) -> El {
    let id = r.id;
    let kind = s.data.source_account(r.source_account).map_or(SourceKind::CreditCard, |a| a.kind);
    let incomplete = matches!(r.state, RowState::ToReview { reason: ReviewReason::IncompleteSplit { .. }, .. });

    let mut btns = row().gap(8.0).items_center().flex_wrap();
    if in_merchant_group && r.state.bucket() != RowBucket::Skipped {
        btns = btns.child(
            Button::new("Skip")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::Skip { rows: vec![id] }))
                .build(k)
                .key("import/detail/skip-group"),
        );
    }
    btns = btns
        .child(
            buttons::secondary("Remove split")
                .on_press(move |s: &mut App, _: &mut Tx| {
                    s.run_import_step(ReviewAction::ClearSplit { row: id });
                })
                .build(controls_kit)
                .key("import/detail/remove-split"),
        )
        .child(
            buttons::primary(if incomplete { "Finish split" } else { "Edit split" })
                .on_press(move |s: &mut App, tx: &mut Tx| s.open_import_split(id, tx))
                .build(k)
                .key("import/detail/edit-split"),
        );

    let undo = r.has_undoable_choice(parsed, kind).then(|| {
        buttons::section_action("Undo")
            .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::Restore { row: id }))
            .build(controls_kit)
            .key("import/detail/undo")
    });
    row()
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .children(undo)
        .child(el().grow(1.0))
        .child(btns)
}
