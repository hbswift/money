//! Staged picker state (`Choose CSV files`).
//!
//! Every file in the picker points at a [`StagedAccount`] (either backed by a saved account or a
//! new one). Columns live on the staged account; [`StagedFile::pending_mapping`] only carries a
//! fresh Match-columns result while a file's account is unassigned or awaiting confirmation.

use rune_kit::SelectState;

pub use super::picker_accounts::{
    AccountStatus, StagedAccount, StagedAccountId, default_account_name, format_source_account,
    source_kind_label,
};
pub use super::read_job::{CsvFileError, ReadCsvFile, ReadFileOutcome, read_csv_files_job};
use crate::model::csv_import::{
    AccountLayout, BuiltinLayout, ColumnMapping, CsvTable, DateOrder, DetectedLayout, ImportFileId,
    LayoutSignature, ParseResult, ParsedRow, RowError, SourceAccount, SourceAccountId,
    SourceAccountSuggestion, SourceKind, hints_from_filename, parse_builtin, parse_mapped,
    suggest_source_account_for_table,
};
use crate::model::{Data, Date};
use crate::ui::TextDraft;

/// One CSV file staged in the Choose CSV files dialog (either already in the draft or newly read).
#[derive(Clone, Debug)]
pub struct StagedFile {
    pub id: u64,
    pub existing_file_id: Option<ImportFileId>,
    pub file_name: String,
    pub included: bool,
    pub table: Option<CsvTable>,
    pub detected: Option<DetectedLayout>,
    pub parse_result: Option<ParseResult>,
    pub file_error: Option<String>,
    pub account: Option<StagedAccountId>,
    pub account_status: AccountStatus,
    /// Per-file date order chosen when this file contradicts its account's saved date order.
    pub date_order_override: Option<DateOrder>,
    /// Columns matched while this file still needs an account choice/confirmation, seeded onto
    /// the chosen account if it has none for those headings.
    pub pending_mapping: Option<(LayoutSignature, ColumnMapping)>,
    pub default_kind: SourceKind,
    pub default_name: String,
    pub file_last_four: Option<String>,
    pub account_menu: SelectState,
}

impl StagedFile {
    pub fn from_draft_file(id: u64, file: &crate::model::csv_import::ImportFile, account: Option<StagedAccountId>) -> StagedFile {
        let errors = file.errors.iter()
            .map(|e| RowError { file: file.name.clone(), line: e.line, field: e.field.clone(), reason: e.reason.clone() })
            .collect();
        let error_rows = file.error_row_count();
        StagedFile {
            id, existing_file_id: Some(file.id), file_name: file.name.clone(), included: true,
            table: None, detected: None,
            parse_result: Some(ParseResult { rows: file.rows.clone(), errors, total_rows: file.rows.len() + error_rows, error_rows }),
            file_error: None, account, account_status: AccountStatus::Chosen,
            date_order_override: None, pending_mapping: None, default_kind: SourceKind::CreditCard,
            default_name: String::new(), file_last_four: None, account_menu: SelectState::default(),
        }
    }

    pub fn row_count(&self) -> usize { self.parse_result.as_ref().map(|p| p.rows.len()).or_else(|| self.table.as_ref().map(|t| t.rows.len())).unwrap_or(0) }
    pub fn error_count(&self) -> usize { self.parse_result.as_ref().map_or(0, |p| p.error_rows) }
    pub fn needs_account_choice(&self) -> bool { self.file_error.is_none() && self.account.is_none() }
    pub fn needs_account_confirmation(&self) -> bool { self.file_error.is_none() && (self.account.is_none() || self.account_status == AccountStatus::NeedsConfirmation) }
    pub fn kind_is_guess(&self) -> bool {
        !matches!(self.detected, Some(DetectedLayout::Builtin(_))) && hints_from_filename(&self.file_name).kind.is_none()
    }
}

/// State of the Choose CSV files / Files in this import dialog.
#[derive(Clone, Debug, Default)]
pub struct PickerState {
    pub from_review: bool,
    pub files: Vec<StagedFile>,
    pub selected: Option<u64>,
    /// Active background read request `(request_id, book_epoch)`, if one is in flight.
    pub pending_read: Option<(u64, u64)>,
    /// Every staged account in use (saved accounts referenced by files, plus new accounts).
    pub accounts: Vec<StagedAccount>,
    pub error: Option<String>,
    pub next_id: u64,
    pub next_account_id: u64,
}

impl PickerState {
    pub fn is_reading(&self) -> bool { self.pending_read.is_some() }

    pub fn alloc_id(&mut self) -> u64 {
        self.next_id = self.next_id.saturating_add(1).max(1);
        self.next_id
    }

    fn alloc_account_id(&mut self) -> StagedAccountId {
        self.next_account_id = self.next_account_id.saturating_add(1).max(1);
        StagedAccountId(self.next_account_id)
    }

    pub fn account(&self, id: StagedAccountId) -> Option<&StagedAccount> { self.accounts.iter().find(|a| a.id == id) }
    pub fn account_mut(&mut self, id: StagedAccountId) -> Option<&mut StagedAccount> { self.accounts.iter_mut().find(|a| a.id == id) }
    pub fn file_account(&self, f: &StagedFile) -> Option<&StagedAccount> { f.account.and_then(|id| self.account(id)) }
    pub fn file_existing_account_id(&self, f: &StagedFile) -> Option<SourceAccountId> { self.file_account(f).and_then(|a| a.existing) }

    /// Returns the staged entry for a saved account, seeding it from `acct` on first use.
    pub fn ensure_existing_account(&mut self, acct: &SourceAccount) -> StagedAccountId {
        if let Some(a) = self.accounts.iter().find(|a| a.existing == Some(acct.id)) {
            return a.id;
        }
        let id = self.alloc_account_id();
        self.accounts.push(StagedAccount {
            id,
            existing: Some(acct.id),
            name: TextDraft::new(&acct.name),
            kind: acct.kind,
            last_four: acct.last_four.clone(),
            layouts: acct.layouts.clone(),
            unmapped_signatures: Vec::new(),
            user_edited: false,
            kind_menu: SelectState::default(),
        });
        id
    }

    /// Always creates a distinct staged new account.
    pub fn create_new_account(
        &mut self,
        name: &str,
        kind: SourceKind,
        last_four: Option<String>,
        detected: Option<&DetectedLayout>,
    ) -> StagedAccountId {
        let id = self.alloc_account_id();
        let mut account = StagedAccount {
            id,
            existing: None,
            name: TextDraft::new(name),
            kind,
            last_four,
            layouts: Vec::new(),
            unmapped_signatures: Vec::new(),
            user_edited: false,
            kind_menu: SelectState::default(),
        };
        if let Some(det) = detected {
            account.record_detected(det);
        }
        self.accounts.push(account);
        id
    }

    /// Editing a new account's name or kind makes it the user's for the active file and any
    /// already-confirmed files on that account, without confirming any file that still asks.
    pub fn mark_account_edited(&mut self, aid: StagedAccountId, active_file: u64) {
        if let Some(a) = self.account_mut(aid) {
            a.user_edited = true;
        }
        for f in &mut self.files {
            if f.account == Some(aid)
                && (f.id == active_file || f.account_status == AccountStatus::AutoConfirmed)
            {
                f.account_status = AccountStatus::Chosen;
            }
        }
    }

    /// Drops new staged accounts no file references; staged existing accounts stay so edited
    /// column mappings remain available if files are reassigned back to them.
    pub fn prune_unused_new_accounts(&mut self) {
        let used: Vec<StagedAccountId> = self.files.iter().filter_map(|f| f.account).collect();
        self.accounts.retain(|a| !a.is_new() || used.contains(&a.id));
    }

    /// Effective layout of `f` on its staged account:
    /// - A file detected as Amex placed on a Checking/Savings account or a non-Amex account with
    ///   its own columns for `Date,Description,Amount` is treated as unfamiliar.
    /// - Once confirmed on an account that already has the built-in Amex layout, a file with
    ///   Amex's headings is read as Amex, marks or not.
    pub fn effective_detected(&self, f: &StagedFile) -> Option<DetectedLayout> {
        let det = f.detected.as_ref()?;
        let amex_sig = BuiltinLayout::AmexCredit.header_signature();
        match det {
            DetectedLayout::Builtin(BuiltinLayout::AmexCredit)
                if self.file_account(f).is_some_and(|a| {
                    a.kind != SourceKind::CreditCard || a.uses_own_columns_for_amex()
                }) =>
            {
                return Some(DetectedLayout::Unfamiliar { signature: amex_sig });
            }
            DetectedLayout::Unfamiliar { signature }
                if *signature == amex_sig
                    && !f.needs_account_confirmation()
                    && self.file_account(f).is_some_and(StagedAccount::has_builtin_amex) =>
            {
                return Some(DetectedLayout::Builtin(BuiltinLayout::AmexCredit));
            }
            _ => {}
        }
        Some(det.clone())
    }

    /// Usable column mapping for an unfamiliar file, read from its staged account with any
    /// file-local date order override applied. Returns `None` when the file contradicts it.
    pub fn usable_mapping_for_file(&self, f: &StagedFile) -> Option<ColumnMapping> {
        let Some(DetectedLayout::Unfamiliar { signature }) = self.effective_detected(f) else {
            return None;
        };
        let mut mapping = self.file_account(f)?.mapping_for(&signature)?.clone();
        if let Some(order) = f.date_order_override {
            mapping.date_order = order;
        }
        if f.table.as_ref().is_some_and(|t| mapping.contradicted_date_order(t).is_some()) {
            return None;
        }
        Some(mapping)
    }

    /// Saved column mapping for an unfamiliar file (even if its date order is contradicted), used
    /// to prefill Match columns.
    pub fn raw_mapping_for_file(&self, f: &StagedFile) -> Option<&ColumnMapping> {
        let Some(DetectedLayout::Unfamiliar { signature }) = self.effective_detected(f) else {
            return None;
        };
        self.file_account(f)?.mapping_for(&signature)
    }

    pub fn needs_mapping(&self, f: &StagedFile) -> bool {
        f.file_error.is_none()
            && f.account.is_some()
            && matches!(self.effective_detected(f), Some(DetectedLayout::Unfamiliar { .. }))
            && self.usable_mapping_for_file(f).is_none()
    }

    pub fn has_mapped_columns(&self, f: &StagedFile) -> bool {
        f.file_error.is_none()
            && f.existing_file_id.is_none()
            && matches!(self.effective_detected(f), Some(DetectedLayout::Unfamiliar { .. }))
            && self.usable_mapping_for_file(f).is_some()
    }

    fn effective_source_accounts(&self, data: &Data) -> Vec<SourceAccount> {
        data.import
            .source_accounts
            .iter()
            .map(|a| {
                let mut copy = a.clone();
                if let Some(sa) = self.accounts.iter().find(|s| s.existing == Some(a.id)) {
                    copy.layouts = sa.layouts.clone();
                }
                copy
            })
            .collect()
    }

    fn assign_existing(&mut self, pos: usize, eid: SourceAccountId, status: AccountStatus, data: &Data) {
        if let Some(acct) = data.source_account(eid) {
            let aid = self.ensure_existing_account(acct);
            self.files[pos].account = Some(aid);
            self.files[pos].account_status = status;
        }
    }

    /// Stages one read CSV outcome, suggests its initial account, and parses rows if possible.
    pub fn stage_read_outcome(&mut self, outcome: ReadFileOutcome, data: &Data, today: Date) -> u64 {
        let id = self.alloc_id();
        let hints = hints_from_filename(&outcome.file_name);
        let (table, detected, file_error) = match outcome.result {
            Ok(f) => {
                let det = if matches!(f.detected, DetectedLayout::Builtin(BuiltinLayout::AmexCredit))
                    && matches!(hints.kind, Some(SourceKind::Checking | SourceKind::Savings))
                {
                    DetectedLayout::Unfamiliar { signature: BuiltinLayout::AmexCredit.header_signature() }
                } else {
                    f.detected
                };
                (Some(f.table), Some(det), None)
            }
            Err(e) => (None, None, Some(e.to_string())),
        };
        let default_kind = match &detected {
            Some(DetectedLayout::Builtin(b)) => b.source_kind(),
            _ => hints.kind.unwrap_or(SourceKind::Checking),
        };
        let default_name = default_account_name(&outcome.file_name, detected.as_ref(), default_kind);
        self.files.push(StagedFile {
            id,
            existing_file_id: None,
            file_name: outcome.file_name,
            included: file_error.is_none(),
            table,
            detected,
            parse_result: None,
            file_error,
            account: None,
            account_status: AccountStatus::NeedsConfirmation,
            date_order_override: None,
            pending_mapping: None,
            default_kind,
            default_name,
            file_last_four: hints.last_four,
            account_menu: SelectState::default(),
        });
        self.suggest_initial_account(id, data, today);
        self.reparse_file(id, data, today);
        id
    }

    /// Assigns an initial account to a newly staged file (never touches other files).
    fn suggest_initial_account(&mut self, file_id: u64, data: &Data, today: Date) {
        let Some(pos) = self.files.iter().position(|f| f.id == file_id) else { return };
        if self.files[pos].file_error.is_some() {
            return;
        }
        self.parse_at(pos, data, today);

        let effective = self.effective_source_accounts(data);
        let draft_files = data.import.draft.as_ref().map_or(&[][..], |d| d.files.as_slice());
        let rows = self.files[pos].parse_result.as_ref().map_or(&[][..], |p| p.rows.as_slice());
        let suggestion = suggest_source_account_for_table(
            &effective,
            &data.import.handled,
            draft_files,
            &self.files[pos].file_name,
            self.files[pos].detected.as_ref(),
            rows,
            self.files[pos].table.as_ref().map(|t| (t, data.symbol(), today)),
        );
        match suggestion {
            SourceAccountSuggestion::Matched(eid) => {
                self.assign_existing(pos, eid, AccountStatus::AutoConfirmed, data);
            }
            SourceAccountSuggestion::NeedsConfirmation(eid) => {
                self.assign_existing(pos, eid, AccountStatus::NeedsConfirmation, data);
            }
            SourceAccountSuggestion::Ambiguous(_) => {
                self.files[pos].account = None;
                self.files[pos].account_status = AccountStatus::NeedsConfirmation;
            }
            SourceAccountSuggestion::None => {
                let detected = self.files[pos].detected.clone();
                let default_kind = self.files[pos].default_kind;
                let default_name = self.files[pos].default_name.clone();
                let last_four = self.files[pos].file_last_four.clone();
                let expected_kind = match &detected {
                    Some(DetectedLayout::Builtin(b)) => Some(b.source_kind()),
                    _ => hints_from_filename(&self.files[pos].file_name).kind,
                };
                let kind_is_guess = self.files[pos].kind_is_guess();
                let book_has = detected.as_ref().is_some_and(|d| {
                    effective.iter().any(|a| expected_kind.is_none_or(|k| a.kind == k) && a.matches_detected(d))
                });
                let existing_new = self
                    .accounts
                    .iter()
                    .find(|a| {
                        a.is_new()
                            && !a.user_edited
                            && a.kind == default_kind
                            && a.last_four == last_four
                            && detected.as_ref().is_some_and(|d| a.matches_detected(d))
                    })
                    .map(|a| (a.id, detected.as_ref().is_some_and(|d| a.matches_exact(d))));
                let (aid, ask) = if let Some((aid, exact)) = existing_new {
                    let shared = self.files.iter().any(|f| f.id != file_id && f.account == Some(aid));
                    let other = detected.as_ref().is_some_and(|d| {
                        self.accounts.iter().any(|a| a.is_new() && a.id != aid && a.matches_detected(d))
                    });
                    (aid, kind_is_guess || !exact || (shared && last_four.is_none()) || book_has || other)
                } else {
                    let picker_has = detected.as_ref().is_some_and(|d| {
                        self.accounts.iter().any(|a| a.is_new() && a.matches_detected(d))
                    });
                    let aid = self.create_new_account(&default_name, default_kind, last_four, detected.as_ref());
                    (aid, kind_is_guess || book_has || picker_has)
                };
                self.files[pos].account = Some(aid);
                self.files[pos].account_status =
                    if ask { AccountStatus::NeedsConfirmation } else { AccountStatus::AutoConfirmed };
            }
        }
        self.prune_unused_new_accounts();
    }

    /// Re-suggests ONLY `file_id` once Match columns produces rows, unless the person chose,
    /// edited, or confirmed its account. Moves only `file_id` if an existing account matches.
    pub fn resuggest_after_mapping(&mut self, file_id: u64, parsed_rows: &[ParsedRow], data: &Data) {
        let Some(pos) = self.files.iter().position(|f| f.id == file_id) else { return };
        if self.files[pos].existing_file_id.is_some()
            || self.files[pos].file_error.is_some()
            || self.files[pos].account_status == AccountStatus::Chosen
        {
            return;
        }
        let effective = self.effective_source_accounts(data);
        let draft_files = data.import.draft.as_ref().map_or(&[][..], |d| d.files.as_slice());
        match suggest_source_account_for_table(
            &effective,
            &data.import.handled,
            draft_files,
            &self.files[pos].file_name,
            self.files[pos].detected.as_ref(),
            parsed_rows,
            None,
        ) {
            SourceAccountSuggestion::Matched(eid) => {
                self.assign_existing(pos, eid, AccountStatus::AutoConfirmed, data);
            }
            SourceAccountSuggestion::NeedsConfirmation(eid) => {
                self.assign_existing(pos, eid, AccountStatus::NeedsConfirmation, data);
            }
            SourceAccountSuggestion::Ambiguous(_) => {
                self.files[pos].account = None;
                self.files[pos].account_status = AccountStatus::NeedsConfirmation;
            }
            SourceAccountSuggestion::None => {}
        }
    }

    /// Seeds `pending_mapping` onto `file_id`'s newly confirmed account if it has none for those headings.
    pub fn apply_pending_mapping(&mut self, file_id: u64, data: &Data, today: Date) {
        let Some(pos) = self.files.iter().position(|f| f.id == file_id) else { return };
        if self.files[pos].needs_account_confirmation() { return; }
        let Some((sig, mapping)) = self.files[pos].pending_mapping.take() else { return };
        if !matches!(self.effective_detected(&self.files[pos]), Some(DetectedLayout::Unfamiliar { .. })) {
            return;
        }
        let Some(aid) = self.files[pos].account else { return };
        if self.account(aid).is_some_and(|a| a.mapping_for(&sig).is_none()) {
            if let Some(acct) = self.account_mut(aid) {
                acct.record_layout(AccountLayout::Mapped { signature: sig, mapping });
            }
            self.reparse_account_files(aid, data, today);
        }
    }

    fn parse_at(&mut self, pos: usize, data: &Data, today: Date) {
        if self.files[pos].existing_file_id.is_some() || self.files[pos].file_error.is_some() {
            return;
        }
        let Some(table) = self.files[pos].table.as_ref() else { return };
        let sym = data.symbol();
        let eff = self.effective_detected(&self.files[pos]);
        self.files[pos].parse_result = match eff {
            Some(DetectedLayout::Builtin(layout)) => {
                Some(parse_builtin(&self.files[pos].file_name, table, layout, sym, today))
            }
            Some(DetectedLayout::Unfamiliar { .. }) => self
                .usable_mapping_for_file(&self.files[pos])
                .and_then(|m| parse_mapped(&self.files[pos].file_name, table, &m, sym, today).ok()),
            None => None,
        };
    }

    pub fn reparse_file(&mut self, file_id: u64, data: &Data, today: Date) {
        if let Some(pos) = self.files.iter().position(|f| f.id == file_id) {
            self.parse_at(pos, data, today);
        }
    }

    pub fn reparse_account_files(&mut self, aid: StagedAccountId, data: &Data, today: Date) {
        for pos in 0..self.files.len() {
            if self.files[pos].account == Some(aid) {
                self.parse_at(pos, data, today);
            }
        }
    }

    pub fn selected_file(&self) -> Option<&StagedFile> { self.selected.and_then(|id| self.files.iter().find(|f| f.id == id)).or_else(|| self.files.first()) }
    pub fn included_count(&self) -> usize { self.files.iter().filter(|f| f.included && f.file_error.is_none()).count() }
    pub fn included_rows(&self) -> usize { self.files.iter().filter(|f| f.included && f.file_error.is_none()).map(StagedFile::row_count).sum() }
    pub fn first_confirmed_unfamiliar(&self) -> Option<u64> {
        self.files.iter().find(|f| f.included && !f.needs_account_confirmation() && self.needs_mapping(f)).map(|f| f.id)
    }
}
