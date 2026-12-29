//! Off-thread CSV file reading (`Job::ReadCsvFiles`).
//!
//! Runs on the store's background thread with a hard byte limit, never on the UI thread, and
//! neither file names nor transaction contents are logged.

use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use crate::model::csv_import::{
    CsvReadError, CsvTable, DetectedLayout, detect_layout_for_file, read_csv,
};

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
            CsvFileError::TooLarge { limit_mb } => {
                write!(f, "This file is larger than {limit_mb} MB.")
            }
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
        return ReadFileOutcome {
            path,
            file_name,
            result: Err(CsvFileError::TooLarge { limit_mb: MAX_CSV_MB }),
        };
    }
    let Ok(file) = File::open(&path) else {
        return ReadFileOutcome { path, file_name, result: Err(CsvFileError::Unreadable) };
    };
    let mut bytes = Vec::with_capacity(meta.len().min(MAX_CSV_BYTES) as usize);
    if file.take(MAX_CSV_BYTES + 1).read_to_end(&mut bytes).is_err() {
        return ReadFileOutcome { path, file_name, result: Err(CsvFileError::Unreadable) };
    }
    if bytes.len() as u64 > MAX_CSV_BYTES {
        return ReadFileOutcome {
            path,
            file_name,
            result: Err(CsvFileError::TooLarge { limit_mb: MAX_CSV_MB }),
        };
    }
    let result = match read_csv(&bytes) {
        Ok(table) => {
            let detected = detect_layout_for_file(&file_name, &table);
            Ok(ReadCsvFile { table, detected })
        }
        Err(e) => Err(CsvFileError::Read(e)),
    };
    ReadFileOutcome { path, file_name, result }
}
