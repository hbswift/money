//! Parsing bank CSV rows into typed transactions and collecting every row error.
//!
//! Every amount is converted to Money's single internal sign: positive is money leaving the
//! account, negative is money coming in. No row is ever dropped silently; `rows.len() +
//! error_rows == total_rows` always holds.

use std::fmt;

use serde::Deserialize;
use serde::Serialize;

use super::classify::StatementKind;
use super::classify::classify_amex;
use super::classify::classify_chase_checking;
use super::classify::classify_chase_credit;
use super::classify::classify_mapped;
use super::layout::AmountColumns;
use super::layout::AmountSign;
use super::layout::BuiltinLayout;
use super::layout::ColumnMapping;
use super::layout::DateOrder;
use super::layout::MIN_TRANSACTION_YEAR;
use super::layout::MappingError;
use super::layout::parse_calendar_date;
use super::payee::tidy_payee_for_kind;
use super::reader::CsvRow;
use super::reader::CsvTable;
use crate::model::Date;
use crate::model::Money;
use crate::model::ParseMoneyError;

/// One parsed bank CSV transaction row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedRow {
    /// 1-based physical line number in the CSV file where this row begins.
    pub line: usize,
    pub date: Date,
    /// Conservatively tidied merchant/payee name.
    pub payee: String,
    /// Original description cell from the CSV, kept verbatim.
    pub original_description: String,
    /// Positive is money out; negative is money in.
    pub amount: Money,
    /// Bank-supplied category, if present and non-empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank_category: Option<String>,
    /// What the statement itself says this row is.
    #[serde(default, skip_serializing_if = "StatementKind::is_unknown")]
    pub statement_kind: StatementKind,
}

impl ParsedRow {
    /// Original bank description with runs of whitespace collapsed for display (stored text stays verbatim).
    pub fn display_description(&self) -> String {
        super::types::collapse_whitespace(&self.original_description)
    }
}

/// One error found while parsing a CSV data row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowError {
    pub file: String,
    pub line: usize,
    pub field: String,
    pub reason: String,
}

impl fmt::Display for RowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, line {} ({}): {}", self.file, self.line, self.field, self.reason)
    }
}

/// All parsed rows and every row error collected from one CSV file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseResult {
    pub rows: Vec<ParsedRow>,
    pub errors: Vec<RowError>,
    /// Number of non-blank data rows in the file.
    pub total_rows: usize,
    /// Number of data rows that had at least one error (`rows.len() + error_rows == total_rows`).
    pub error_rows: usize,
}

/// One row of a Match-columns preview, either parsed cleanly or carrying its row errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewRow {
    Parsed(ParsedRow),
    Invalid { line: usize, errors: Vec<RowError> },
}

/// Parses every data row of a table using one of the verified built-in layouts.
pub fn parse_builtin(
    file_name: &str,
    table: &CsvTable,
    layout: BuiltinLayout,
    currency_symbol: &str,
    today: Date,
) -> ParseResult {
    let expected = builtin_column_count(layout);
    let mut result = ParseResult {
        rows: Vec::with_capacity(table.rows.len()),
        errors: Vec::new(),
        total_rows: table.rows.len(),
        error_rows: 0,
    };
    for row in &table.rows {
        match parse_builtin_row(file_name, row, expected, layout, currency_symbol, today) {
            Ok(parsed) => result.rows.push(parsed),
            Err(errs) => {
                result.error_rows += 1;
                result.errors.extend(errs);
            }
        }
    }
    result
}

/// Parses every data row of a table using a user-supplied or saved [`ColumnMapping`].
pub fn parse_mapped(
    file_name: &str,
    table: &CsvTable,
    mapping: &ColumnMapping,
    currency_symbol: &str,
    today: Date,
) -> Result<ParseResult, MappingError> {
    mapping.validate(table.headers.len())?;
    let mut result = ParseResult {
        rows: Vec::with_capacity(table.rows.len()),
        errors: Vec::new(),
        total_rows: table.rows.len(),
        error_rows: 0,
    };
    for row in &table.rows {
        match parse_mapped_row(file_name, &table.headers, row, mapping, currency_symbol, today) {
            Ok(parsed) => result.rows.push(parsed),
            Err(errs) => {
                result.error_rows += 1;
                result.errors.extend(errs);
            }
        }
    }
    Ok(result)
}

/// Previews the first `max_rows` data rows under `mapping`, including any row errors inline.
pub fn preview_mapped(
    file_name: &str,
    table: &CsvTable,
    mapping: &ColumnMapping,
    currency_symbol: &str,
    today: Date,
    max_rows: usize,
) -> Result<Vec<PreviewRow>, MappingError> {
    mapping.validate(table.headers.len())?;
    let mut out = Vec::with_capacity(table.rows.len().min(max_rows));
    for row in table.rows.iter().take(max_rows) {
        match parse_mapped_row(file_name, &table.headers, row, mapping, currency_symbol, today) {
            Ok(parsed) => out.push(PreviewRow::Parsed(parsed)),
            Err(errors) => out.push(PreviewRow::Invalid { line: row.line, errors }),
        }
    }
    Ok(out)
}

fn builtin_column_count(layout: BuiltinLayout) -> usize {
    match layout {
        BuiltinLayout::ChaseCredit | BuiltinLayout::ChaseChecking => 7,
        BuiltinLayout::AmexCredit => 3,
    }
}

fn check_field_count(file: &str, row: &CsvRow, expected: usize) -> Option<RowError> {
    if row.fields.len() < expected {
        return Some(row_error(file, row.line, "Row", "This row has fewer columns than the header."));
    }
    if row.fields.len() > expected && !row.fields[expected..].iter().all(|f| f.trim().is_empty()) {
        return Some(row_error(file, row.line, "Row", "This row has more columns than the header."));
    }
    None
}

fn parse_builtin_row(
    file: &str,
    row: &CsvRow,
    expected: usize,
    layout: BuiltinLayout,
    currency_symbol: &str,
    today: Date,
) -> Result<ParsedRow, Vec<RowError>> {
    if let Some(err) = check_field_count(file, row, expected) {
        return Err(vec![err]);
    }
    let mut errors = Vec::new();
    let (date_field, date_raw, desc_raw, amt_raw, sign, bank_category) = match layout {
        BuiltinLayout::ChaseCredit => (
            "Transaction Date",
            row.fields[0].as_str(),
            row.fields[2].as_str(),
            row.fields[5].as_str(),
            AmountSign::NegativeIsOut,
            non_empty(&row.fields[3]),
        ),
        BuiltinLayout::ChaseChecking => (
            "Posting Date",
            row.fields[1].as_str(),
            row.fields[2].as_str(),
            row.fields[3].as_str(),
            AmountSign::NegativeIsOut,
            None,
        ),
        BuiltinLayout::AmexCredit => (
            "Date",
            row.fields[0].as_str(),
            row.fields[1].as_str(),
            row.fields[2].as_str(),
            AmountSign::PositiveIsOut,
            None,
        ),
    };

    let date = match parse_bank_date(date_raw, DateOrder::MonthDayYear, today) {
        Ok(d) => Some(d),
        Err(reason) => {
            errors.push(row_error(file, row.line, date_field, reason));
            None
        }
    };
    if desc_raw.trim().is_empty() {
        errors.push(row_error(file, row.line, "Description", "Missing description."));
    }
    let amount = match parse_bank_amount(amt_raw, currency_symbol) {
        Ok(raw_amt) => Some(apply_sign(raw_amt, sign)),
        Err(reason) => {
            errors.push(row_error(file, row.line, "Amount", reason));
            None
        }
    };

    let (Some(date), Some(amount)) = (date, amount) else {
        return Err(errors);
    };
    if !errors.is_empty() {
        return Err(errors);
    }
    let statement_kind = match layout {
        BuiltinLayout::ChaseCredit => classify_chase_credit(&row.fields[4], amount),
        BuiltinLayout::ChaseChecking => classify_chase_checking(&row.fields[0], &row.fields[4], desc_raw),
        BuiltinLayout::AmexCredit => classify_amex(desc_raw, amount),
    };
    Ok(ParsedRow {
        line: row.line,
        date,
        payee: tidy_payee_for_kind(desc_raw, Some(layout), statement_kind == StatementKind::Refund),
        original_description: desc_raw.to_owned(),
        amount,
        bank_category,
        statement_kind,
    })
}

fn parse_mapped_row(
    file: &str,
    headers: &[String],
    row: &CsvRow,
    mapping: &ColumnMapping,
    currency_symbol: &str,
    today: Date,
) -> Result<ParsedRow, Vec<RowError>> {
    if let Some(err) = check_field_count(file, row, headers.len()) {
        return Err(vec![err]);
    }
    let mut errors = Vec::new();
    let date_label = column_label(headers, mapping.date, "Date");
    let desc_label = column_label(headers, mapping.description, "Description");

    let date = match parse_bank_date(&row.fields[mapping.date], mapping.date_order, today) {
        Ok(d) => Some(d),
        Err(reason) => {
            errors.push(row_error(file, row.line, date_label, reason));
            None
        }
    };

    let desc_raw = row.fields[mapping.description].as_str();
    if desc_raw.trim().is_empty() {
        errors.push(row_error(file, row.line, desc_label, "Missing description."));
    }

    let amount = parse_mapped_amount(file, headers, row, &mapping.amount, currency_symbol, &mut errors);

    let (Some(date), Some(amount)) = (date, amount) else {
        return Err(errors);
    };
    if !errors.is_empty() {
        return Err(errors);
    }
    let bank_category = mapping.category.and_then(|c| non_empty(&row.fields[c]));
    let statement_kind = classify_mapped(desc_raw);
    Ok(ParsedRow {
        line: row.line,
        date,
        payee: tidy_payee_for_kind(desc_raw, None, false),
        original_description: desc_raw.to_owned(),
        amount,
        bank_category,
        statement_kind,
    })
}

fn parse_mapped_amount(
    file: &str,
    headers: &[String],
    row: &CsvRow,
    amount_cols: &AmountColumns,
    currency_symbol: &str,
    errors: &mut Vec<RowError>,
) -> Option<Money> {
    match *amount_cols {
        AmountColumns::Signed { column, sign } => {
            let label = column_label(headers, column, "Amount");
            match parse_bank_amount(&row.fields[column], currency_symbol) {
                Ok(raw) => Some(apply_sign(raw, sign)),
                Err(reason) => {
                    errors.push(row_error(file, row.line, label, reason));
                    None
                }
            }
        }
        AmountColumns::Separate { out_column, in_column } => {
            let out_label = column_label(headers, out_column, "Money out");
            let in_label = column_label(headers, in_column, "Money in");
            let out_val = parse_optional_non_negative(&row.fields[out_column], currency_symbol, file, row.line, out_label, errors);
            let in_val = parse_optional_non_negative(&row.fields[in_column], currency_symbol, file, row.line, in_label, errors);
            let (out_amt, in_amt) = (out_val?, in_val?);
            match (out_amt, in_amt) {
                (None, None) => {
                    errors.push(row_error(file, row.line, out_label, "Missing amount."));
                    None
                }
                (Some(o), Some(i)) if !o.is_zero() && !i.is_zero() => {
                    errors.push(row_error(file, row.line, out_label, "Both money-out and money-in columns have amounts."));
                    None
                }
                (Some(o), _) if !o.is_zero() => Some(o),
                (_, Some(i)) if !i.is_zero() => Some(-i),
                _ => Some(Money::ZERO),
            }
        }
    }
}

/// Returns `Some(None)` if blank, `Some(Some(m))` if valid `>= 0`, or `None` after recording an error.
fn parse_optional_non_negative(
    raw: &str,
    currency_symbol: &str,
    file: &str,
    line: usize,
    field: &str,
    errors: &mut Vec<RowError>,
) -> Option<Option<Money>> {
    if raw.trim().is_empty() {
        return Some(None);
    }
    match parse_bank_amount(raw, currency_symbol) {
        Ok(m) if m.is_negative() => {
            errors.push(row_error(file, line, field, "Separate money-out and money-in amounts cannot be negative."));
            None
        }
        Ok(m) => Some(Some(m)),
        Err(reason) => {
            errors.push(row_error(file, line, field, reason));
            None
        }
    }
}

fn apply_sign(raw: Money, sign: AmountSign) -> Money {
    match sign {
        AmountSign::PositiveIsOut => raw,
        AmountSign::NegativeIsOut => -raw,
    }
}

fn parse_bank_date(raw: &str, order: DateOrder, today: Date) -> Result<Date, &'static str> {
    if raw.trim().is_empty() {
        return Err("Missing date.");
    }
    let Some(date) = parse_calendar_date(raw, order) else {
        return Err("Not a valid date.");
    };
    if date.year() < MIN_TRANSACTION_YEAR {
        return Err("Date is too old to be a transaction.");
    }
    if date > today {
        return Err("Date is in the future.");
    }
    Ok(date)
}

/// Strict bank-CSV wrapper around [`Money::parse`]: rejects control characters, trailing bare
/// decimal points (`12.`), and `$` in a book whose currency does not use `$`.
pub(crate) fn parse_bank_amount(raw: &str, currency_symbol: &str) -> Result<Money, &'static str> {
    if raw.chars().any(char::is_control) {
        return Err("Not a valid amount.");
    }
    let s = raw.trim();
    if s.is_empty() {
        return Err("Missing amount.");
    }
    let sym = currency_symbol.trim();
    if !sym.is_empty() && !sym.contains('$') && s.contains('$') {
        return Err("Amount uses a different currency symbol.");
    }
    if let Some((_, after_dot)) = s.split_once('.')
        && !after_dot.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        return Err("Not a valid amount.");
    }
    Money::parse(s, currency_symbol).map_err(|err| match err {
        ParseMoneyError::Empty => "Missing amount.",
        ParseMoneyError::TooManyDecimals => "Amount has more than two decimal places.",
        ParseMoneyError::BadGrouping => "Amount has invalid comma grouping.",
        ParseMoneyError::TooLarge => "Amount is too large.",
        ParseMoneyError::Invalid | ParseMoneyError::Negative => "Not a valid amount.",
    })
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

fn column_label<'a>(headers: &'a [String], index: usize, fallback: &'a str) -> &'a str {
    headers
        .get(index)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
}

fn row_error(file: &str, line: usize, field: &str, reason: &str) -> RowError {
    RowError {
        file: file.to_owned(),
        line,
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}
