//! Off-thread CSV file reading and staged picker state (`Choose CSV files`).
//!
//! File reads run on the store's background thread (`Job::ReadCsvFiles`) with a hard byte limit,
//! never on the UI thread, and neither file names nor transaction contents are logged.

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use rune_kit::SelectState;

use crate::model::csv_import::{
    BuiltinLayout, ColumnMapping, CsvReadError, CsvTable, DetectedLayout, ImportFileId,
    LayoutSignature, ParseResult, SourceAccountId, SourceAccountSuggestion, SourceKind,
    detect_layout, hints_from_filename, parse_builtin, parse_mapped, read_csv,
    suggest_source_account,
};
use crate::model::{Data, Date};
use crate::ui::TextDraft;

/// Hard per-file byte limit (20 MiB) enforced on the store's thread before UTF-8 / CSV parsing.
pub const MAX_CSV_BYTES: u64 = 20 * 1024 * 1024;
const MAX_CSV_MB: u64 = MAX_CSV_BYTES / (1024 * 1024);

/// Why a CSV file could not be read from disk or parsed as UTF-8 RFC 4180 CSV.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CsvFileError {
    TooLarge { limit_mb: u64 },
    Unreadable,
    Read(CsvReadError),
}

impl fmt::Display for CsvFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CsvFileError::TooLarge { limit_mb } => write!(f, "This file is larger than {limit_mb} MB."),
            CsvFileError::Unreadable => f.write_str("Money couldn\u{2019}t read this file."),
            CsvFileError::Read(e) => e.fmt(f),
        }
    }
}

/// Parsed CSV table and detected layout returned from the store's background thread.
#[derive(Clone, Debug)]
pub struct ReadCsvFile {
    pub table: CsvTable,
    pub detected: DetectedLayout,
}

/// Outcome of reading one chosen or dropped CSV file on the store's thread.
#[derive(Clone, Debug)]
pub struct ReadFileOutcome {
    pub path: PathBuf,
    pub file_name: String,
    pub result: Result<ReadCsvFile, CsvFileError>,
}

/// Runs on the store's background thread for [`crate::store::Job::ReadCsvFiles`].
pub fn read_csv_files_job(paths: Vec<PathBuf>) -> Vec<ReadFileOutcome> {
    paths.into_iter().map(read_one_csv).collect()
}

fn read_one_csv(path: PathBuf) -> ReadFileOutcome {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Statement.csv".to_owned());
    let meta = match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => m,
        _ => return ReadFileOutcome { path, file_name, result: Err(CsvFileError::Unreadable) },
    };
    if meta.len() > MAX_CSV_BYTES {
        return ReadFileOutcome { path, file_name, result: Err(CsvFileError::TooLarge { limit_mb: MAX_CSV_MB }) };
    }
    let Ok(file) = File::open(&path) else {
        return ReadFileOutcome { path, file_name, result: Err(CsvFileError::Unreadable) };
    };
    let mut bytes = Vec::with_capacity(meta.len().min(MAX_CSV_BYTES) as usize);
    if file.take(MAX_CSV_BYTES + 1).read_to_end(&mut bytes).is_err() {
        return ReadFileOutcome { path, file_name, result: Err(CsvFileError::Unreadable) };
    }
    if bytes.len() as u64 > MAX_CSV_BYTES {
        return ReadFileOutcome { path, file_name, result: Err(CsvFileError::TooLarge { limit_mb: MAX_CSV_MB }) };
    }
    let result = match read_csv(&bytes) {
        Ok(table) => {
            let detected = detect_layout(&table);
            Ok(ReadCsvFile { table, detected })
        }
        Err(e) => Err(CsvFileError::Read(e)),
    };
    ReadFileOutcome { path, file_name, result }
}

/// Identifier for a staged new source account inside [`PickerState`] (not yet saved in the book).
pub type PendingAccountId = u64;

/// A new source account staged inside [`PickerState`], shared by files with the same kind,
/// layout and last-four digits (or none) until the user enters Review.
#[derive(Clone, Debug)]
pub struct PendingAccount {
    pub id: PendingAccountId,
    pub name: TextDraft,
    pub kind: SourceKind,
    pub last_four: Option<String>,
    pub layout: Option<BuiltinLayout>,
    pub kind_menu: SelectState,
}

impl PendingAccount {
    pub fn display_label(&self) -> String {
        let name = self.name.edit.text.trim();
        let base = if name.is_empty() { "New account" } else { name };
        match &self.last_four {
            Some(d) if !d.is_empty() => format!("{base} \u{2022}{d}"),
            _ => base.to_owned(),
        }
    }
}

/// Which source account a staged file in the picker points to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAccount {
    Existing(SourceAccountId),
    Pending(PendingAccountId),
    Unassigned,
}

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
    /// True once matched confidently (by digits or overlapping rows) or confirmed by the user.
    pub account_confirmed: bool,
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
        let error_rows = errors.len();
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
            account_confirmed: true,
            suggested_candidates: Vec::new(),
            default_kind: SourceKind::CreditCard,
            default_name: String::new(),
            file_last_four: None,
            account_menu: SelectState::default(),
        }
    }

    pub fn unfamiliar_signature(&self, data: &Data, pending: &HashMap<LayoutSignature, ColumnMapping>) -> Option<&LayoutSignature> {
        let Some(DetectedLayout::Unfamiliar { signature }) = &self.detected else { return None };
        if data.column_mapping(signature).is_some() || pending.contains_key(signature) {
            return None;
        }
        Some(signature)
    }

    pub fn needs_mapping(&self, data: &Data, pending: &HashMap<LayoutSignature, ColumnMapping>) -> bool {
        self.file_error.is_none() && self.unfamiliar_signature(data, pending).is_some()
    }

    pub fn builtin_layout(&self) -> Option<BuiltinLayout> {
        match self.detected {
            Some(DetectedLayout::Builtin(b)) => Some(b),
            _ => None,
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
        self.file_error.is_none() && !self.account_confirmed
    }
}

/// State of the Choose CSV files / Files in this import dialog.
#[derive(Clone, Debug, Default)]
pub struct PickerState {
    pub from_review: bool,
    pub files: Vec<StagedFile>,
    pub selected: Option<u64>,
    pub reading: bool,
    pub pending_mappings: HashMap<LayoutSignature, ColumnMapping>,
    pub pending_accounts: Vec<PendingAccount>,
    pub error: Option<String>,
    pub next_id: u64,
    pub next_pending_account_id: u64,
    pub reading_epoch: u64,
}

impl PickerState {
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

    /// Finds an existing staged pending account with the same kind, layout and last four digits
    /// (or none), or creates a new shared one.
    pub fn find_or_create_pending_account(
        &mut self,
        name: &str,
        kind: SourceKind,
        last_four: Option<String>,
        layout: Option<BuiltinLayout>,
    ) -> PendingAccountId {
        if let Some(existing) = self
            .pending_accounts
            .iter()
            .find(|a| a.kind == kind && a.layout == layout && a.last_four == last_four)
        {
            return existing.id;
        }
        self.create_separate_pending_account(name, kind, last_four, layout)
    }

    /// Always creates a distinct new pending account (e.g. when a file explicitly splits off into
    /// its own account).
    pub fn create_separate_pending_account(
        &mut self,
        name: &str,
        kind: SourceKind,
        last_four: Option<String>,
        layout: Option<BuiltinLayout>,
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

    /// Stages one read CSV outcome into this picker, parsing rows and assigning or proposing its
    /// source account (sharing one pending new account across files of the same new account).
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
            account_confirmed: false,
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

    /// Reparses one staged file using saved/pending mappings and updates its account suggestion
    /// when not yet assigned or confirmed.
    pub fn reparse_file(&mut self, file_id: u64, data: &Data, today: Date) {
        let Some(pos) = self.files.iter().position(|f| f.id == file_id) else { return };
        if self.files[pos].existing_file_id.is_some() || self.files[pos].file_error.is_some() {
            return;
        }
        let Some(table) = self.files[pos].table.as_ref() else { return };
        let sym = data.symbol();
        let parsed = match &self.files[pos].detected {
            Some(DetectedLayout::Builtin(layout)) => {
                Some(parse_builtin(&self.files[pos].file_name, table, *layout, sym, today))
            }
            Some(DetectedLayout::Unfamiliar { signature }) => {
                let mapping = self.pending_mappings.get(signature).or_else(|| data.column_mapping(signature));
                mapping.and_then(|m| parse_mapped(&self.files[pos].file_name, table, m, sym, today).ok())
            }
            None => None,
        };
        self.files[pos].parse_result = parsed;

        if matches!(self.files[pos].account, FileAccount::Unassigned) || !self.files[pos].account_confirmed {
            let file_name = self.files[pos].file_name.clone();
            let layout = self.files[pos].builtin_layout();
            let default_kind = self.files[pos].default_kind;
            let default_name = self.files[pos].default_name.clone();
            let last_four = self.files[pos].file_last_four.clone();
            let suggestion = {
                let rows = self.files[pos].parse_result.as_ref().map_or(&[][..], |p| p.rows.as_slice());
                suggest_source_account(
                    &data.import.source_accounts,
                    &data.import.handled,
                    &file_name,
                    layout,
                    rows,
                )
            };
            match suggestion {
                SourceAccountSuggestion::Matched(id) => {
                    self.files[pos].account = FileAccount::Existing(id);
                    self.files[pos].account_confirmed = true;
                    self.files[pos].suggested_candidates.clear();
                }
                SourceAccountSuggestion::NeedsConfirmation(id) => {
                    self.files[pos].account = FileAccount::Existing(id);
                    self.files[pos].account_confirmed = false;
                    self.files[pos].suggested_candidates = vec![id];
                }
                SourceAccountSuggestion::Ambiguous(ids) => {
                    self.files[pos].account = FileAccount::Unassigned;
                    self.files[pos].account_confirmed = false;
                    self.files[pos].suggested_candidates = ids;
                }
                SourceAccountSuggestion::None => {
                    let pid = self.find_or_create_pending_account(
                        &default_name,
                        default_kind,
                        last_four,
                        layout,
                    );
                    self.files[pos].account = FileAccount::Pending(pid);
                    self.files[pos].account_confirmed = true;
                    self.files[pos].suggested_candidates.clear();
                }
            }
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
        self.files.iter().find(|f| f.included && f.needs_mapping(data, &self.pending_mappings)).map(|f| f.id)
    }
}

fn default_account_name(file_name: &str, detected: Option<&DetectedLayout>, kind: SourceKind) -> String {
    match detected {
        Some(DetectedLayout::Builtin(BuiltinLayout::ChaseCredit)) => return "Chase card".into(),
        Some(DetectedLayout::Builtin(BuiltinLayout::ChaseChecking)) => return "Chase checking".into(),
        Some(DetectedLayout::Builtin(BuiltinLayout::AmexCredit)) => return "Amex card".into(),
        _ => {}
    }
    let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s);
    let words: String = stem.chars().map(|c| if c.is_ascii_alphabetic() || c == ' ' { c } else { ' ' }).collect();
    let cleaned = words
        .split_whitespace()
        .filter(|w| !matches!(w.to_ascii_lowercase().as_str(), "activity" | "statement" | "export" | "transactions" | "csv"))
        .take(3)
        .collect::<Vec<_>>()
        .join(" ");
    if !cleaned.is_empty() {
        return cleaned;
    }
    match kind {
        SourceKind::CreditCard => "Credit card".into(),
        SourceKind::Checking => "Checking".into(),
        SourceKind::Savings => "Savings".into(),
    }
}

pub fn source_kind_label(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::CreditCard => "Credit card",
        SourceKind::Checking => "Checking",
        SourceKind::Savings => "Savings",
    }
}

pub fn format_source_account(acct: &crate::model::csv_import::SourceAccount) -> String {
    match &acct.last_four {
        Some(digits) if !digits.is_empty() => format!("{} \u{2022}{digits}", acct.name),
        _ => acct.name.clone(),
    }
}
