//! RFC 4180-compatible CSV reader for bank statements.
//!
//! Hand-written rather than adding an external crate so we control exact 1-based physical line
//! numbers (including across multi-line quoted fields), blank-line skipping, UTF-8 / BOM
//! validation, and a hard row limit that errors instead of truncating.

use std::fmt;

use super::layout::{DateOrder, MIN_TRANSACTION_YEAR, parse_calendar_date};
use super::parse::parse_bank_amount;
use crate::model::currency::CURRENCIES;

/// The most data rows (excluding the header and blank lines) Money will read from one CSV file.
pub const MAX_ROWS: usize = 50_000;

/// One non-blank data record from a CSV file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CsvRow {
    /// 1-based physical line number where this record begins.
    pub line: usize,
    pub fields: Vec<String>,
}

/// A parsed CSV file: its header record and every non-blank data record after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CsvTable {
    /// 1-based physical line number where the header record begins.
    pub header_line: usize,
    pub headers: Vec<String>,
    pub rows: Vec<CsvRow>,
}

/// Why a file could not be read as a CSV table at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CsvReadError {
    NotUtf8,
    Empty,
    NoHeadingRow,
    UnterminatedQuote { line: usize },
    UnexpectedAfterQuote { line: usize },
    TooManyRows { limit: usize },
}

impl fmt::Display for CsvReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CsvReadError::NotUtf8 => f.write_str("This file isn't plain UTF-8 text."),
            CsvReadError::Empty => f.write_str("This file is empty."),
            CsvReadError::NoHeadingRow => {
                f.write_str("This file has no heading row. Add one, or export it again with headings.")
            }
            CsvReadError::UnterminatedQuote { line } => {
                write!(f, "Line {line} has a quoted field that is never closed.")
            }
            CsvReadError::UnexpectedAfterQuote { line } => {
                write!(f, "Line {line} has unexpected text after a closing quote.")
            }
            CsvReadError::TooManyRows { limit } => {
                write!(f, "This file has more than {limit} rows.")
            }
        }
    }
}

impl std::error::Error for CsvReadError {}

/// Reads raw file bytes into a [`CsvTable`] using [`MAX_ROWS`].
pub fn read_csv(bytes: &[u8]) -> Result<CsvTable, CsvReadError> {
    read_csv_with_limit(bytes, MAX_ROWS)
}

/// Reads raw file bytes into a [`CsvTable`], refusing files with more than `max_rows` data rows.
pub fn read_csv_with_limit(bytes: &[u8], max_rows: usize) -> Result<CsvTable, CsvReadError> {
    let text = std::str::from_utf8(bytes).map_err(|_| CsvReadError::NotUtf8)?;
    if text.contains('\0') {
        return Err(CsvReadError::NotUtf8);
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let b = text.as_bytes();
    let mut i = 0;
    let mut line = 1usize;
    let mut header: Option<(usize, Vec<String>)> = None;
    let mut rows = Vec::new();

    while i < b.len() {
        // Blank lines (empty or spaces/tabs only, with no commas or quotes) are not rows.
        let mut scan = i;
        while scan < b.len() && matches!(b[scan], b' ' | b'\t') {
            scan += 1;
        }
        if scan == b.len() {
            break;
        }
        if b[scan] == b'\n' {
            i = scan + 1;
            line += 1;
            continue;
        }
        if b[scan] == b'\r' {
            i = advance_cr(b, scan);
            line += 1;
            continue;
        }

        let record_line = line;
        let fields = parse_record(text, b, &mut i, &mut line)?;
        if header.is_none() {
            header = Some((record_line, fields));
            continue;
        }
        if rows.len() >= max_rows {
            return Err(CsvReadError::TooManyRows { limit: max_rows });
        }
        rows.push(CsvRow { line: record_line, fields });
    }

    let Some((header_line, headers)) = header else {
        return Err(CsvReadError::Empty);
    };
    if looks_like_data_row(&headers) {
        return Err(CsvReadError::NoHeadingRow);
    }
    Ok(CsvTable { header_line, headers, rows })
}

/// True when the first record already contains both a valid transaction date and a valid amount
/// (in distinct fields), meaning the CSV was exported without a heading row.
fn looks_like_data_row(fields: &[String]) -> bool {
    let is_date = |raw: &str| {
        [DateOrder::YearMonthDay, DateOrder::MonthDayYear, DateOrder::DayMonthYear]
            .iter()
            .any(|&order| parse_calendar_date(raw, order).is_some_and(|d| d.year() >= MIN_TRANSACTION_YEAR))
    };
    let is_amount = |raw: &str| {
        parse_bank_amount(raw, "$").is_ok()
            || CURRENCIES.iter().any(|c| parse_bank_amount(raw, c.symbol).is_ok())
    };
    for (di, df) in fields.iter().enumerate() {
        if !is_date(df) {
            continue;
        }
        if fields.iter().enumerate().any(|(ai, af)| ai != di && is_amount(af)) {
            return true;
        }
    }
    false
}

fn parse_record(text: &str, b: &[u8], i: &mut usize, line: &mut usize) -> Result<Vec<String>, CsvReadError> {
    let mut fields = Vec::new();
    loop {
        if *i < b.len() && b[*i] == b'"' {
            let value = parse_quoted(text, b, i, line)?;
            fields.push(value);
            if *i == b.len() {
                break;
            }
            match b[*i] {
                b',' => *i += 1,
                b'\n' => {
                    *i += 1;
                    *line += 1;
                    break;
                }
                b'\r' => {
                    *i = advance_cr(b, *i);
                    *line += 1;
                    break;
                }
                _ => return Err(CsvReadError::UnexpectedAfterQuote { line: *line }),
            }
            continue;
        }

        let start = *i;
        while *i < b.len() && !matches!(b[*i], b',' | b'\r' | b'\n') {
            *i += 1;
        }
        fields.push(text[start..*i].to_owned());
        if *i == b.len() {
            break;
        }
        match b[*i] {
            b',' => *i += 1,
            b'\n' => {
                *i += 1;
                *line += 1;
                break;
            }
            b'\r' => {
                *i = advance_cr(b, *i);
                *line += 1;
                break;
            }
            _ => unreachable!(),
        }
    }
    Ok(fields)
}

fn parse_quoted(text: &str, b: &[u8], i: &mut usize, line: &mut usize) -> Result<String, CsvReadError> {
    let quote_line = *line;
    *i += 1; // opening quote
    let mut value = String::new();
    let mut chunk_start = *i;

    while *i < b.len() {
        match b[*i] {
            b'"' => {
                value.push_str(&text[chunk_start..*i]);
                *i += 1;
                if *i < b.len() && b[*i] == b'"' {
                    value.push('"');
                    *i += 1;
                    chunk_start = *i;
                } else {
                    return Ok(value);
                }
            }
            b'\r' => {
                value.push_str(&text[chunk_start..*i]);
                value.push('\n');
                *i = advance_cr(b, *i);
                *line += 1;
                chunk_start = *i;
            }
            b'\n' => {
                *line += 1;
                *i += 1;
            }
            _ => *i += 1,
        }
    }

    Err(CsvReadError::UnterminatedQuote { line: quote_line })
}

fn advance_cr(b: &[u8], pos: usize) -> usize {
    if pos + 1 < b.len() && b[pos + 1] == b'\n' { pos + 2 } else { pos + 1 }
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
