//! `impl App` review-screen interaction handlers (selection, stepping, jumping to next to
//! review, filter clearing, and multi-row bulk queries).

use std::collections::HashSet;

use rune::Tx;

use super::copy::{default_category_for_row, parse_row_key, row_key};
use crate::app::App;
use crate::model::book::plural;
use crate::model::csv_import::{ImportRowId, ReviewAction, RowBucket, SourceKind};
use crate::model::tags::tag_key;

impl App {
    /// Selects a single row for inspection and syncs the detail dropdown/tag draft to it.
    pub fn select_import_row(&mut self, id: ImportRowId, open_detail: bool) {
        self.import.selected = Some(id);
        self.import.detail_open = open_detail;
        self.import.detail_cat = self
            .data
            .import
            .draft
            .as_ref()
            .and_then(|d| d.row(id))
            .and_then(|r| default_category_for_row(self, r));
        if self.import.table.selected_len() <= 1 {
            self.import.table.select(row_key(id));
            self.import.multi_selected.clear();
        }
        self.sync_detail_tags();
    }

    /// Runs a [`ReviewAction`] on the open draft, updating selection and feedback cleanly.
    pub fn run_import_step(&mut self, action: ReviewAction) {
        self.import.feedback = None;
        let is_bulk = matches!(
            action,
            ReviewAction::SetCategoryRows { ref rows, .. }
                | ReviewAction::Skip { ref rows } if rows.len() > 1
        );
        let is_rule_only = matches!(
            action,
            ReviewAction::SetPendingRule { .. } | ReviewAction::RemovePendingRule { .. }
        );
        match self.step_import_draft(action) {
            Ok(out) => {
                if is_bulk && out.skipped > 0 {
                    self.import.feedback = Some(format!(
                        "Updated {} ({} left unchanged).",
                        plural(out.affected, "row"),
                        out.skipped
                    ));
                }
                if !is_rule_only {
                    self.advance_after_decision();
                }
            }
            Err(e) => {
                self.import.feedback = Some(e.to_string());
            }
        }
    }

    fn advance_after_decision(&mut self) {
        let Some(draft) = self.data.import.draft.as_ref() else { return };
        let visible = draft.filtered_rows(&self.import.filter);
        if visible.is_empty() && self.import.filter.bucket.is_some() {
            self.import.filter.bucket = None;
        }
        let Some(draft) = self.data.import.draft.as_ref() else { return };
        let visible = draft.filtered_rows(&self.import.filter);
        let cur_still_ask = self.import.selected.is_some_and(|id| {
            visible.iter().any(|r| r.id == id && r.state.bucket() == RowBucket::ToReview)
        });
        if !cur_still_ask
            && let Some(id) = visible.iter().find(|r| r.state.bucket() == RowBucket::ToReview).map(|r| r.id)
        {
            self.import.table.select(row_key(id));
            self.select_import_row(id, true);
            return;
        }
        self.sync_import_selection();
    }

    /// Jumps to the next row needing review (switching filter to To review across all accounts if needed).
    pub fn jump_next_to_review(&mut self, tx: &mut Tx) {
        let Some(draft) = self.data.import.draft.as_ref() else { return };
        let visible_ask: Vec<ImportRowId> = draft
            .filtered_rows(&self.import.filter)
            .into_iter()
            .filter(|r| r.state.bucket() == RowBucket::ToReview)
            .map(|r| r.id)
            .collect();
        let next = if visible_ask.is_empty()
            || (visible_ask.len() == 1 && self.import.selected == Some(visible_ask[0]) && self.import.detail_open)
        {
            self.import.filter.account = None;
            self.import.filter.bucket = Some(RowBucket::ToReview);
            let all_ask: Vec<ImportRowId> = draft
                .filtered_rows(&self.import.filter)
                .into_iter()
                .map(|r| r.id)
                .collect();
            pick_next_cycle(&all_ask, self.import.selected)
        } else {
            pick_next_cycle(&visible_ask, self.import.selected)
        };
        if let Some(id) = next {
            self.import.table.select(row_key(id));
            self.import.table.reveal(row_key(id), tx);
            self.select_import_row(id, true);
        }
    }

    pub fn clear_import_filters(&mut self) {
        self.import.filter = Default::default();
        self.sync_import_selection();
    }

    pub fn clear_import_multi_select(&mut self) {
        self.import.multi_selected.clear();
        self.import.detail_tags.typing.edit.focused = false;
        self.import.bulk_tags.typing.edit.focused = false;
        if let Some(id) = self.import.selected {
            self.import.table.select(row_key(id));
        } else {
            self.import.table.clear_selection();
        }
        self.import.bulk_tags_open = false;
    }

    /// Selected row ids from the Transactions table that exist in the current visible view.
    pub fn selected_import_rows(&self) -> Vec<ImportRowId> {
        let Some(draft) = self.data.import.draft.as_ref() else { return Vec::new() };
        let visible: HashSet<ImportRowId> = draft
            .filtered_rows(&self.import.filter)
            .into_iter()
            .map(|r| r.id)
            .collect();
        let mut out: Vec<ImportRowId> = self
            .import
            .table
            .selected()
            .filter_map(parse_row_key)
            .filter(|id| visible.contains(id))
            .collect();
        for &id in &self.import.multi_selected {
            if visible.contains(&id) && !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// Subset of currently selected rows that allow tags (purchases & refunds; never income).
    pub fn eligible_bulk_tag_rows(&self) -> Vec<ImportRowId> {
        let Some(draft) = self.data.import.draft.as_ref() else { return Vec::new() };
        self.selected_import_rows()
            .into_iter()
            .filter(|&id| {
                let Some(r) = draft.row(id) else { return false };
                let Some(p) = draft.parsed(r) else { return false };
                let kind = self.data.source_account(r.source_account).map_or(SourceKind::CreditCard, |a| a.kind);
                r.allows_tags(p, kind)
            })
            .collect()
    }

    /// Distinct tags currently present across the eligible selected rows.
    pub fn bulk_common_tags(&self, eligible: &[ImportRowId]) -> Vec<String> {
        let Some(draft) = self.data.import.draft.as_ref() else { return Vec::new() };
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for &id in eligible {
            let Some(r) = draft.row(id) else { continue };
            for t in &r.decision.tags {
                if seen.insert(tag_key(t)) {
                    out.push(t.clone());
                }
            }
        }
        out
    }
}

fn pick_next_cycle(list: &[ImportRowId], cur: Option<ImportRowId>) -> Option<ImportRowId> {
    if list.is_empty() {
        return None;
    }
    let idx = cur.and_then(|c| list.iter().position(|&id| id == c)).map_or(0, |i| (i + 1) % list.len());
    Some(list[idx])
}
