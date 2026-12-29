//! Staged picker state (`Choose CSV files`).

use rune_kit::SelectState;

pub use super::picker_accounts::{
    AccountStatus, FileAccount, PendingAccount, PendingAccountId, PendingLayout,
    default_account_name, format_source_account, source_kind_label,
};
pub use super::read_job::{CsvFileError, ReadCsvFile, ReadFileOutcome, read_csv_files_job};
use crate::model::csv_import::{
    ColumnMapping, CsvTable, DetectedLayout, ImportFileId, ParseResult, SourceAccountId,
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
    pub account: FileAccount,
    pub account_status: AccountStatus,
    /// Column mapping set or edited for this file in Match columns (not yet written to the book).
    pub mapping: Option<ColumnMapping>,
    pub suggested_candidates: Vec<SourceAccountId>,
    pub default_kind: SourceKind,
    pub default_name: String,
    pub file_last_four: Option<String>,
    pub account_menu: SelectState,
}

impl StagedFile {
    pub fn from_draft_file(id: u64, file: &crate::model::csv_import::ImportFile) -> StagedFile {
        let errors: Vec<crate::model::csv_import::RowError> = file
            .errors
            .iter()
            .map(|e| crate::model::csv_import::RowError {
                file: file.name.clone(),
                line: e.line,
                field: e.field.clone(),
                reason: e.reason.clone(),
            })
            .collect();
        let error_rows = file.error_row_count();
        StagedFile {
            id,
            existing_file_id: Some(file.id),
            file_name: file.name.clone(),
            included: true,
            table: None,
            detected: None,
            parse_result: Some(ParseResult {
                rows: file.rows.clone(),
                errors,
                total_rows: file.rows.len() + error_rows,
                error_rows,
            }),
            file_error: None,
            account: FileAccount::Existing(file.source_account),
            account_status: AccountStatus::Chosen,
            mapping: None,
            suggested_candidates: Vec::new(),
            default_kind: SourceKind::CreditCard,
            default_name: String::new(),
            file_last_four: None,
            account_menu: SelectState::default(),
        }
    }

    pub fn row_count(&self) -> usize {
        if let Some(p) = &self.parse_result {
            p.rows.len()
        } else if let Some(t) = &self.table {
            t.rows.len()
        } else {
            0
        }
    }

    pub fn error_count(&self) -> usize {
        self.parse_result.as_ref().map_or(0, |p| p.error_rows)
    }

    pub fn needs_account_choice(&self) -> bool {
        self.file_error.is_none() && matches!(self.account, FileAccount::Unassigned)
    }

    pub fn needs_account_confirmation(&self) -> bool {
        self.file_error.is_none()
            && (matches!(self.account, FileAccount::Unassigned)
                || self.account_status == AccountStatus::NeedsConfirmation)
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
    pub pending_accounts: Vec<PendingAccount>,
    pub error: Option<String>,
    pub next_id: u64,
    pub next_pending_account_id: u64,
}

impl PickerState {
    pub fn is_reading(&self) -> bool {
        self.pending_read.is_some()
    }
    pub fn alloc_id(&mut self) -> u64 {
        self.next_id = self.next_id.saturating_add(1).max(1);
        self.next_id
    }

    fn alloc_pending_account_id(&mut self) -> PendingAccountId {
        self.next_pending_account_id = self.next_pending_account_id.saturating_add(1).max(1);
        self.next_pending_account_id
    }

    pub fn pending_account(&self, id: PendingAccountId) -> Option<&PendingAccount> {
        self.pending_accounts.iter().find(|a| a.id == id)
    }

    pub fn pending_account_mut(&mut self, id: PendingAccountId) -> Option<&mut PendingAccount> {
        self.pending_accounts.iter_mut().find(|a| a.id == id)
    }

    /// Resolves the active column mapping for an unfamiliar staged file: its own staged mapping,
    /// its existing account's saved mapping, or its pending account's staged mapping.
    pub fn mapping_for_file<'a>(&'a self, f: &'a StagedFile, data: &'a Data) -> Option<&'a ColumnMapping> {
        let Some(DetectedLayout::Unfamiliar { signature }) = &f.detected else {
            return None;
        };
        if let Some(m) = &f.mapping {
            return Some(m);
        }
        match f.account {
            FileAccount::Existing(aid) => data
                .source_account(aid)
                .and_then(|a| a.layout.as_ref())
                .and_then(|l| l.mapping_for(signature)),
            FileAccount::Pending(pid) => self
                .pending_account(pid)
                .and_then(|pa| pa.layout.mapping_for(signature)),
            FileAccount::Unassigned => None,
        }
    }

    pub fn needs_mapping(&self, f: &StagedFile, data: &Data) -> bool {
        f.file_error.is_none()
            && !matches!(f.account, FileAccount::Unassigned)
            && matches!(&f.detected, Some(DetectedLayout::Unfamiliar { .. }))
            && self.mapping_for_file(f, data).is_none()
    }

    pub fn has_mapped_columns(&self, f: &StagedFile, data: &Data) -> bool {
        f.file_error.is_none()
            && f.existing_file_id.is_none()
            && matches!(&f.detected, Some(DetectedLayout::Unfamiliar { .. }))
            && self.mapping_for_file(f, data).is_some()
    }

    /// Always creates a distinct new pending account (e.g. when a file explicitly splits off into
    /// its own account).
    pub fn create_separate_pending_account(
        &mut self,
        name: &str,
        kind: SourceKind,
        last_four: Option<String>,
        layout: PendingLayout,
    ) -> PendingAccountId {
        let id = self.alloc_pending_account_id();
        self.pending_accounts.push(PendingAccount {
            id,
            name: TextDraft::new(name),
            kind,
            last_four,
            layout,
            kind_menu: SelectState::default(),
        });
        id
    }

    pub fn prune_unused_pending_accounts(&mut self) {
        let used: Vec<PendingAccountId> = self
            .files
            .iter()
            .filter_map(|f| match f.account {
                FileAccount::Pending(pid) => Some(pid),
                _ => None,
            })
            .collect();
        self.pending_accounts.retain(|pa| used.contains(&pa.id));
    }

    /// Stages one read CSV outcome into this picker, parsing rows and assigning or proposing its
    /// source account.
    pub fn stage_read_outcome(&mut self, outcome: ReadFileOutcome, data: &Data, today: Date) -> u64 {
        let id = self.alloc_id();
        let hints = hints_from_filename(&outcome.file_name);
        let (table, detected, file_error) = match outcome.result {
            Ok(f) => (Some(f.table), Some(f.detected), None),
            Err(e) => (None, None, Some(e.to_string())),
        };
        let default_kind = match &detected {
            Some(DetectedLayout::Builtin(b)) => b.source_kind(),
            _ => hints.kind.unwrap_or(SourceKind::Checking),
        };
        let default_name = default_account_name(&outcome.file_name, detected.as_ref(), default_kind);
        let staged = StagedFile {
            id,
            existing_file_id: None,
            file_name: outcome.file_name,
            included: file_error.is_none(),
            table,
            detected,
            parse_result: None,
            file_error,
            account: FileAccount::Unassigned,
            account_status: AccountStatus::NeedsConfirmation,
            mapping: None,
            suggested_candidates: Vec::new(),
            default_kind,
            default_name,
            file_last_four: hints.last_four,
            account_menu: SelectState::default(),
        };
        self.files.push(staged);
        self.reparse_file(id, data, today);
        id
    }

    fn parse_staged_at(&mut self, pos: usize, data: &Data, today: Date) {
        let Some(table) = self.files[pos].table.as_ref() else { return };
        let sym = data.symbol();
        let parsed = match &self.files[pos].detected {
            Some(DetectedLayout::Builtin(layout)) => {
                Some(parse_builtin(&self.files[pos].file_name, table, *layout, sym, today))
            }
            Some(DetectedLayout::Unfamiliar { .. }) => self
                .mapping_for_file(&self.files[pos], data)
                .and_then(|m| parse_mapped(&self.files[pos].file_name, table, m, sym, today).ok()),
            None => None,
        };
        self.files[pos].parse_result = parsed;
    }

    /// Reparses one staged file using its account's or staged mapping, and suggests its account
    /// whenever the person has not explicitly chosen or confirmed one.
    pub fn reparse_file(&mut self, file_id: u64, data: &Data, today: Date) {
        let Some(pos) = self.files.iter().position(|f| f.id == file_id) else { return };
        if self.files[pos].existing_file_id.is_some() || self.files[pos].file_error.is_some() {
            return;
        }
        self.parse_staged_at(pos, data, today);

        if self.files[pos].account_status != AccountStatus::Chosen {
            let file_name = self.files[pos].file_name.clone();
            let detected = self.files[pos].detected.clone();
            let default_kind = self.files[pos].default_kind;
            let default_name = self.files[pos].default_name.clone();
            let last_four = self.files[pos].file_last_four.clone();
            let draft_files = data.import.draft.as_ref().map_or(&[][..], |d| d.files.as_slice());
            let suggestion = {
                let rows = self.files[pos].parse_result.as_ref().map_or(&[][..], |p| p.rows.as_slice());
                suggest_source_account_for_table(
                    &data.import.source_accounts,
                    &data.import.handled,
                    draft_files,
                    &file_name,
                    detected.as_ref(),
                    rows,
                    self.files[pos].table.as_ref().map(|t| (t, data.symbol(), today)),
                )
            };
            match suggestion {
                SourceAccountSuggestion::Matched(id) => {
                    self.files[pos].account = FileAccount::Existing(id);
                    self.files[pos].account_status = AccountStatus::AutoConfirmed;
                    self.files[pos].suggested_candidates.clear();
                }
                SourceAccountSuggestion::NeedsConfirmation(id) => {
                    self.files[pos].account = FileAccount::Existing(id);
                    self.files[pos].account_status = AccountStatus::NeedsConfirmation;
                    self.files[pos].suggested_candidates = vec![id];
                }
                SourceAccountSuggestion::Ambiguous(ids) => {
                    self.files[pos].account = FileAccount::Unassigned;
                    self.files[pos].account_status = AccountStatus::NeedsConfirmation;
                    self.files[pos].suggested_candidates = ids;
                }
                SourceAccountSuggestion::None => {
                    let book_has_layout = detected.as_ref().is_some_and(|d| {
                        data.import
                            .source_accounts
                            .iter()
                            .any(|a| a.layout.as_ref().is_some_and(|l| l.matches_detected(d)))
                    });
                    let existing_pid = self
                        .pending_accounts
                        .iter()
                        .find(|pa| {
                            pa.kind == default_kind
                                && pa.last_four == last_four
                                && detected.as_ref().is_some_and(|d| pa.layout.matches_detected(d))
                        })
                        .map(|pa| pa.id);
                    if let Some(pid) = existing_pid {
                        let shared = self
                            .files
                            .iter()
                            .any(|f| f.id != file_id && f.account == FileAccount::Pending(pid));
                        let other_pending_has_layout = detected.as_ref().is_some_and(|d| {
                            self.pending_accounts
                                .iter()
                                .any(|pa| pa.id != pid && pa.layout.matches_detected(d))
                        });
                        let needs_confirm = (shared && last_four.is_none())
                            || book_has_layout
                            || other_pending_has_layout;
                        self.files[pos].account = FileAccount::Pending(pid);
                        self.files[pos].account_status = if needs_confirm {
                            AccountStatus::NeedsConfirmation
                        } else {
                            AccountStatus::AutoConfirmed
                        };
                    } else {
                        let picker_has_layout = detected.as_ref().is_some_and(|d| {
                            self.pending_accounts.iter().any(|pa| pa.layout.matches_detected(d))
                        });
                        let layout = PendingLayout::from_detected(
                            detected.as_ref(),
                            self.files[pos].mapping.as_ref(),
                        );
                        let pid = self.create_separate_pending_account(
                            &default_name,
                            default_kind,
                            last_four,
                            layout,
                        );
                        self.files[pos].account = FileAccount::Pending(pid);
                        self.files[pos].account_status = if book_has_layout || picker_has_layout {
                            AccountStatus::NeedsConfirmation
                        } else {
                            AccountStatus::AutoConfirmed
                        };
                    }
                    self.files[pos].suggested_candidates.clear();
                }
            }
            self.prune_unused_pending_accounts();
            self.parse_staged_at(pos, data, today);
        }
    }

    pub fn selected_file(&self) -> Option<&StagedFile> {
        self.selected
            .and_then(|id| self.files.iter().find(|f| f.id == id))
            .or_else(|| self.files.first())
    }

    pub fn included_count(&self) -> usize {
        self.files.iter().filter(|f| f.included && f.file_error.is_none()).count()
    }

    pub fn included_rows(&self) -> usize {
        self.files.iter().filter(|f| f.included && f.file_error.is_none()).map(StagedFile::row_count).sum()
    }

    pub fn first_unfamiliar(&self, data: &Data) -> Option<u64> {
        self.files.iter().find(|f| f.included && self.needs_mapping(f, data)).map(|f| f.id)
    }
}
