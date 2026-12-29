//! `impl App` review-screen interaction handlers (selection, stepping, jumping to next to
//! review, filter clearing, and multi-row bulk queries).

use std::collections::{HashMap, HashSet};

use rune::Tx;

use super::copy::{default_category_for_row, parse_row_key, row_key};
use crate::app::App;
use crate::model::book::plural;
use crate::model::csv_import::{ImportRowId, ReviewAction, ReviewRow, RowBucket, SourceAccountId, SourceKind};
use crate::model::tags::tag_key;

impl App {
    /// Scrolls the Transactions table so the selected row stays visible.
    pub fn reveal_selected_import_row(&self, tx: &mut Tx) {
        if let Some(id) = self.import.selected {
            tx.scroll_into_view_in("import/transactions/table", row_key(id));
        }
    }

    /// Selects a single row for inspection and syncs the detail dropdown/tag draft to it.
    pub fn select_import_row(&mut self, id: ImportRowId, open_detail: bool) {
        if self.import.selected != Some(id) {
            self.flush_typed_detail_tags();
        }
        let changed = self.import.selected != Some(id) || self.import.detail_cat_row != Some(id);
        self.import.selected = Some(id);
        self.import.detail_open = open_detail;
        if changed {
            self.import.detail_cat_row = Some(id);
            self.import.detail_cat = self
                .data
                .import
                .draft
                .as_ref()
                .and_then(|d| d.row(id))
                .and_then(|r| default_category_for_row(self, r));
        }
        if self.import.table.selected_len() <= 1 {
            self.import.table.select(row_key(id));
            self.import.multi_selected.clear();
        }
        self.sync_detail_tags();
    }

    /// Runs a [`ReviewAction`] on the open draft, updating selection and feedback cleanly.
    pub fn run_import_step(&mut self, action: ReviewAction) {
        self.import.feedback = None;
        if !self.flush_typed_detail_tags() {
            return;
        }
        let selected_before = self.import.selected;
        let was_to_review = selected_before
            .and_then(|id| self.data.import.draft.as_ref()?.row(id))
            .is_some_and(|r| r.state.bucket() == RowBucket::ToReview);
        let is_bulk = matches!(
            action,
            ReviewAction::SetCategoryRows { ref rows, .. }
                | ReviewAction::Skip { ref rows } if rows.len() > 1
        );
        let may_advance = !matches!(
            action,
            ReviewAction::SetDebt { .. }
                | ReviewAction::SetTags { .. }
                | ReviewAction::AddTag { .. }
                | ReviewAction::RemoveTag { .. }
                | ReviewAction::EditPayee { .. }
                | ReviewAction::SetPendingRule { .. }
                | ReviewAction::RemovePendingRule { .. }
        );
        let resets_cat = matches!(
            action,
            ReviewAction::SetCategory { .. }
                | ReviewAction::SetCategoryRows { .. }
                | ReviewAction::ApplyCategoryToMerchant { .. }
                | ReviewAction::AddSkippedAsBill { .. }
                | ReviewAction::Restore { .. }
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
                if resets_cat {
                    self.import.detail_cat_row = None;
                }
                let settled_now = selected_before
                    .and_then(|id| self.data.import.draft.as_ref()?.row(id))
                    .is_some_and(|r| r.state.bucket() != RowBucket::ToReview);
                if may_advance && was_to_review && settled_now {
                    self.advance_to_next_to_review();
                } else {
                    self.sync_import_selection();
                }
            }
            Err(e) => {
                self.import.feedback = Some(e.to_string());
            }
        }
    }

    fn advance_to_next_to_review(&mut self) {
        let Some(draft) = self.data.import.draft.as_ref() else { return };
        let visible = draft.filtered_rows(&self.import.filter);
        if visible.is_empty() && self.import.filter.bucket.is_some() {
            self.import.filter.bucket = None;
        }
        let Some(draft) = self.data.import.draft.as_ref() else { return };
        let visible = draft.filtered_rows(&self.import.filter);
        if let Some(id) = visible.iter().find(|r| r.state.bucket() == RowBucket::ToReview).map(|r| r.id) {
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
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for id in self.import.table.selected().filter_map(parse_row_key) {
            if visible.contains(&id) && seen.insert(id) {
                out.push(id);
            }
        }
        for &id in &self.import.multi_selected {
            if visible.contains(&id) && seen.insert(id) {
                out.push(id);
            }
        }
        out
    }

    /// Subset of currently selected rows that allow tags (purchases & refunds; never income).
    pub fn eligible_bulk_tag_rows(&self) -> Vec<ImportRowId> {
        let Some(draft) = self.data.import.draft.as_ref() else { return Vec::new() };
        let selected = self.selected_import_rows();
        if selected.is_empty() {
            return Vec::new();
        }
        let by_id: HashMap<ImportRowId, &ReviewRow> =
            draft.rows.iter().map(|r| (r.id, r)).collect();
        let acct_kinds: HashMap<SourceAccountId, SourceKind> = self
            .data
            .import
            .source_accounts
            .iter()
            .map(|a| (a.id, a.kind))
            .collect();
        selected
            .into_iter()
            .filter(|id| {
                let Some(r) = by_id.get(id) else { return false };
                let Some(p) = draft.parsed(r) else { return false };
                let kind = acct_kinds.get(&r.source_account).copied().unwrap_or(SourceKind::CreditCard);
                r.allows_tags(p, kind)
            })
            .collect()
    }

    /// Distinct tags currently present across the eligible selected rows.
    pub fn bulk_common_tags(&self, eligible: &[ImportRowId]) -> Vec<String> {
        let Some(draft) = self.data.import.draft.as_ref() else { return Vec::new() };
        if eligible.is_empty() {
            return Vec::new();
        }
        let by_id: HashMap<ImportRowId, &ReviewRow> =
            draft.rows.iter().map(|r| (r.id, r)).collect();
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for id in eligible {
            let Some(r) = by_id.get(id) else { continue };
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
