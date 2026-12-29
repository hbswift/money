//! Bank CSV layout recognition, stable heading signatures, column mappings, and date-order
//! inference.

use std::fmt;

use serde::Deserialize;
use serde::Serialize;

use super::classify::is_unambiguous_card_payment;
use super::filename::hints_from_filename;
use super::payee::{has_amex_free_text_state, is_amex_fixed_width};
use super::reader::{CsvRow, CsvTable};
use crate::model::{Date, Money};

/// The earliest year treated as a plausible bank transaction date.
pub const MIN_TRANSACTION_YEAR: i32 = 1900;

/// Kind of bank or card account a CSV download represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SourceKind {
    CreditCard,
    Checking,
    Savings,
}

/// Built-in bank exports verified against real downloads (December 2026).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuiltinLayout {
    ChaseCredit,
    ChaseChecking,
    AmexCredit,
}

const CHASE_CREDIT_HEADERS: &[&str] =
    &["transaction date", "post date", "description", "category", "type", "amount", "memo"];

const CHASE_CHECKING_HEADERS: &[&str] =
    &["details", "posting date", "description", "amount", "type", "balance", "check or slip #"];

const AMEX_CREDIT_HEADERS: &[&str] = &["date", "description", "amount"];

impl BuiltinLayout {
    pub const fn name(self) -> &'static str {
        match self {
            BuiltinLayout::ChaseCredit => "Chase credit card",
            BuiltinLayout::ChaseChecking => "Chase checking",
            BuiltinLayout::AmexCredit => "American Express",
        }
    }

    pub const fn source_kind(self) -> SourceKind {
        match self {
            BuiltinLayout::ChaseCredit | BuiltinLayout::AmexCredit => SourceKind::CreditCard,
            BuiltinLayout::ChaseChecking => SourceKind::Checking,
        }
    }

    /// The normalized heading signature of this built-in format.
    pub fn header_signature(self) -> LayoutSignature {
        let cols = match self {
            BuiltinLayout::ChaseCredit => CHASE_CREDIT_HEADERS,
            BuiltinLayout::ChaseChecking => CHASE_CHECKING_HEADERS,
            BuiltinLayout::AmexCredit => AMEX_CREDIT_HEADERS,
        };
        layout_signature(&cols.iter().map(|&s| s.to_owned()).collect::<Vec<_>>())
    }
}

/// Stable, deterministic identifier computed from a CSV's normalized header row so saved column
/// mappings recognise the same bank layout on future imports.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LayoutSignature(String);

impl LayoutSignature {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Result of inspecting a CSV file's header row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetectedLayout {
    Builtin(BuiltinLayout),
    Unfamiliar { signature: LayoutSignature },
}

/// Sign convention for a single signed amount column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AmountSign {
    /// Positive numbers mean money leaving the account (e.g. Amex charges).
    PositiveIsOut,
    /// Negative numbers mean money leaving the account (e.g. Chase, Juniper).
    NegativeIsOut,
}

/// How a mapped CSV encodes transaction amounts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AmountColumns {
    /// One signed column with a known sign convention.
    Signed { column: usize, sign: AmountSign },
    /// Separate non-negative money-out (debit) and money-in (credit) columns.
    Separate { out_column: usize, in_column: usize },
}

/// Numeric date component order for a mapped CSV.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DateOrder {
    /// Month / Day / Year (`07/25/2026`).
    MonthDayYear,
    /// Day / Month / Year (`25/07/2026`).
    DayMonthYear,
    /// Year / Month / Day (`2026-07-25`).
    YearMonthDay,
}

/// Plain serializable column mapping for an unfamiliar CSV layout (PR 3 saves this in the book).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnMapping {
    pub date: usize,
    pub description: usize,
    pub amount: AmountColumns,
    pub date_order: DateOrder,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<usize>,
}

/// Why a [`ColumnMapping`] cannot be applied to a CSV table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MappingError {
    ColumnOutOfRange { column: usize, column_count: usize },
    DuplicateColumn { column: usize },
}

impl fmt::Display for MappingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MappingError::ColumnOutOfRange { column, column_count } => {
                write!(f, "Column {} is outside the file's {} columns.", column + 1, column_count)
            }
            MappingError::DuplicateColumn { column } => {
                write!(f, "Column {} is assigned to more than one field.", column + 1)
            }
        }
    }
}

impl std::error::Error for MappingError {}

impl ColumnMapping {
    /// Validates every column index once against `column_count` before parsing rows.
    pub fn validate(&self, column_count: usize) -> Result<(), MappingError> {
        let mut used = Vec::with_capacity(5);
        used.push(self.date);
        used.push(self.description);
        match self.amount {
            AmountColumns::Signed { column, .. } => used.push(column),
            AmountColumns::Separate { out_column, in_column } => {
                used.push(out_column);
                used.push(in_column);
            }
        }
        if let Some(cat) = self.category {
            used.push(cat);
        }
        for &col in &used {
            if col >= column_count {
                return Err(MappingError::ColumnOutOfRange { column: col, column_count });
            }
        }
        for i in 0..used.len() {
            if used[i + 1..].contains(&used[i]) {
                return Err(MappingError::DuplicateColumn { column: used[i] });
            }
        }
        Ok(())
    }

    /// Returns the table's inferred date order if its non-empty date values unambiguously require
    /// a different [`DateOrder`] than `self.date_order`.
    pub fn contradicted_date_order(&self, table: &CsvTable) -> Option<DateOrder> {
        let sug = (self.date < table.headers.len()).then(|| {
            infer_date_order(table.rows.iter().filter_map(|r| r.fields.get(self.date).map(String::as_str)))
        })?;
        (sug.possible.len() == 1 && sug.suggested != self.date_order).then_some(sug.suggested)
    }
}

/// Result of inferring date order from sample cell values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateOrderSuggestion {
    /// Best guess (`MonthDayYear` when `MonthDayYear` and `DayMonthYear` tie).
    pub suggested: DateOrder,
    /// Every date order consistent with the sampled values (empty if none parsed).
    pub possible: Vec<DateOrder>,
}

impl DateOrderSuggestion {
    /// True when the values allow more than one date order (or none at all).
    pub fn is_ambiguous(&self) -> bool {
        self.possible.len() != 1
    }
}

/// Best-effort column mapping suggested from common heading names and sampled values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestedMapping {
    pub date: Option<usize>,
    pub description: Option<usize>,
    pub amount: Option<AmountColumns>,
    pub date_order: DateOrderSuggestion,
    pub category: Option<usize>,
}

/// Normalizes a single CSV heading: trims outer whitespace, collapses inner runs, lowercases.
fn normalize_heading(h: &str) -> String {
    h.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Builds a collision-free, deterministic signature from a CSV's headings.
pub fn layout_signature(headers: &[String]) -> LayoutSignature {
    let mut out = format!("{}:", headers.len());
    for (idx, h) in headers.iter().enumerate() {
        if idx > 0 {
            out.push('|');
        }
        for c in normalize_heading(h).chars() {
            if c == '\\' || c == '|' {
                out.push('\\');
            }
            out.push(c);
        }
    }
    LayoutSignature(out)
}

/// Recognises built-in bank layouts from headings, file name, and (for Amex) row evidence.
/// A file whose name says checking or savings is never recognised as Amex.
pub fn detect_layout_for_file(file_name: &str, table: &CsvTable) -> DetectedLayout {
    match detect_layout(table) {
        DetectedLayout::Builtin(BuiltinLayout::AmexCredit)
            if matches!(hints_from_filename(file_name).kind, Some(SourceKind::Checking | SourceKind::Savings)) =>
        {
            DetectedLayout::Unfamiliar { signature: layout_signature(&table.headers) }
        }
        other => other,
    }
}

/// Recognises built-in bank layouts from headings (plus majority row marks, MDY dates, and sign
/// or payment evidence for Amex, whose `Date,Description,Amount` header is shared by other banks).
pub fn detect_layout(table: &CsvTable) -> DetectedLayout {
    let norm: Vec<String> = table.headers.iter().map(|h| normalize_heading(h)).collect();
    let refs: Vec<&str> = norm.iter().map(String::as_str).collect();
    if refs == CHASE_CREDIT_HEADERS { return DetectedLayout::Builtin(BuiltinLayout::ChaseCredit); }
    if refs == CHASE_CHECKING_HEADERS { return DetectedLayout::Builtin(BuiltinLayout::ChaseChecking); }
    if refs == AMEX_CREDIT_HEADERS && has_amex_evidence(&table.rows) {
        return DetectedLayout::Builtin(BuiltinLayout::AmexCredit);
    }
    DetectedLayout::Unfamiliar { signature: layout_signature(&table.headers) }
}

fn has_amex_evidence(rows: &[CsvRow]) -> bool {
    if rows.is_empty() { return false; }
    let dates = infer_date_order(rows.iter().filter_map(|r| r.fields.first().map(String::as_str)));
    if !dates.possible.contains(&DateOrder::MonthDayYear) { return false; }
    let (mut marked, mut has_payment, mut charges, mut credits) = (0usize, false, 0usize, 0usize);
    for row in rows {
        let Some(desc) = row.fields.get(1) else { continue };
        let amt = row.fields.get(2).and_then(|s| Money::parse(s, "$").ok());
        if amt.is_some_and(Money::is_negative) && is_unambiguous_card_payment(desc) {
            has_payment = true;
            marked += 1;
            continue;
        }
        if is_amex_fixed_width(desc) || has_amex_free_text_state(desc) { marked += 1; }
        if let Some(m) = amt {
            if m.is_positive() { charges += 1; } else if m.is_negative() { credits += 1; }
        }
    }
    marked.saturating_mul(2) > rows.len() && (has_payment || (charges > 0 && charges >= credits))
}

/// Parses a single calendar date under `order`, without checking against `today`.
pub(crate) fn parse_calendar_date(raw: &str, order: DateOrder) -> Option<Date> {
    if raw.chars().any(char::is_control) {
        return None;
    }
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let sep = s.chars().find(|c| matches!(c, '/' | '-' | '.'))?;
    let mut parts = s.split(sep);
    let p0 = parts.next()?;
    let p1 = parts.next()?;
    let p2 = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if [p0, p1, p2].iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }

    let (year, month, day) = match order {
        DateOrder::YearMonthDay => {
            if p0.len() != 4 || p1.len() > 2 || p2.len() > 2 {
                return None;
            }
            (p0.parse::<i32>().ok()?, p1.parse::<u32>().ok()?, p2.parse::<u32>().ok()?)
        }
        DateOrder::MonthDayYear => {
            if p0.len() > 2 || p1.len() > 2 {
                return None;
            }
            (parse_year_2_or_4(p2)?, p0.parse::<u32>().ok()?, p1.parse::<u32>().ok()?)
        }
        DateOrder::DayMonthYear => {
            if p0.len() > 2 || p1.len() > 2 {
                return None;
            }
            (parse_year_2_or_4(p2)?, p1.parse::<u32>().ok()?, p0.parse::<u32>().ok()?)
        }
    };
    Date::new(year, month, day)
}

fn parse_year_2_or_4(s: &str) -> Option<i32> {
    match s.len() {
        4 => s.parse::<i32>().ok(),
        2 => {
            let yy = s.parse::<i32>().ok()?;
            Some(if yy >= 70 { 1900 + yy } else { 2000 + yy })
        }
        _ => None,
    }
}

/// Infers which [`DateOrder`]s fit the non-empty values in a date column.
pub fn infer_date_order<'a>(samples: impl IntoIterator<Item = &'a str>) -> DateOrderSuggestion {
    let values: Vec<&str> = samples.into_iter().map(str::trim).filter(|s| !s.is_empty()).collect();
    if values.is_empty() {
        return DateOrderSuggestion {
            suggested: DateOrder::MonthDayYear,
            possible: Vec::new(),
        };
    }

    // Order controls tie-breaking: YearMonthDay is disjoint from MDY/DMY; MonthDayYear breaks MDY/DMY ties.
    let orders = [DateOrder::YearMonthDay, DateOrder::MonthDayYear, DateOrder::DayMonthYear];
    let counts: [(DateOrder, usize); 3] = orders.map(|order| {
        let valid = values
            .iter()
            .filter(|v| parse_calendar_date(v, order).is_some_and(|d| d.year() >= MIN_TRANSACTION_YEAR))
            .count();
        (order, valid)
    });

    let best = counts.iter().map(|(_, n)| *n).max().unwrap_or(0);
    if best == 0 {
        return DateOrderSuggestion {
            suggested: DateOrder::MonthDayYear,
            possible: Vec::new(),
        };
    }
    let possible: Vec<DateOrder> = counts.into_iter().filter(|(_, n)| *n == best).map(|(o, _)| o).collect();
    let suggested = possible[0];
    DateOrderSuggestion { suggested, possible }
}

/// Suggests a column mapping from common heading names and sampled row values.
/// For checking and savings accounts, single signed amount columns default to charges negative.
pub fn suggest_mapping(
    table: &CsvTable,
    currency_symbol: &str,
    kind: Option<SourceKind>,
) -> SuggestedMapping {
    let norm: Vec<String> = table.headers.iter().map(|h| strip_paren_suffix(&normalize_heading(h))).collect();
    let mut used = Vec::new();
    let date = pick_heading(
        &norm,
        &used,
        &[
            &["transaction date", "trans. date", "trans date", "purchased", "purchase date", "date"],
            &["posting date", "posted date", "post date", "posted", "settlement date", "clearing date"],
        ],
        |h| h.contains("date") && !h.contains("updated"),
    );
    if let Some(col) = date { used.push(col); }

    let description = pick_heading(
        &norm,
        &used,
        &[
            &["description", "merchant", "payee", "name", "merchant name", "original description"],
            &["narrative", "memo", "details", "transaction description", "payee name", "vendor"],
        ],
        |_| false,
    );
    if let Some(col) = description { used.push(col); }

    let out_col = pick_heading(
        &norm,
        &used,
        &[&["debit", "debits", "withdrawal", "withdrawals", "outflow", "charge", "charges", "money out", "paid out", "spent", "expense", "amount out"]],
        |_| false,
    );
    let in_col = out_col.and_then(|o| {
        let mut with_out = used.clone();
        with_out.push(o);
        pick_heading(
            &norm,
            &with_out,
            &[&["credit", "credits", "deposit", "deposits", "inflow", "payment", "payments", "money in", "paid in", "received", "income", "amount in"]],
            |_| false,
        )
    });

    let amount = if let (Some(out_column), Some(in_column)) = (out_col, in_col) {
        used.extend([out_column, in_column]);
        Some(AmountColumns::Separate { out_column, in_column })
    } else {
        pick_heading(
            &norm,
            &used,
            &[&["amount", "transaction amount"], &["change", "net", "net amount", "value", "total"]],
            |_| false,
        )
        .map(|column| {
            used.push(column);
            let sign = match kind {
                Some(SourceKind::Checking | SourceKind::Savings) => AmountSign::NegativeIsOut,
                Some(SourceKind::CreditCard) | None => infer_amount_sign(&table.rows, column, currency_symbol),
            };
            AmountColumns::Signed { column, sign }
        })
    };

    let category = pick_heading(&norm, &used, &[&["category", "bank category", "merchant category", "expense category"]], |_| false);
    let date_order = match date {
        Some(col) => infer_date_order(table.rows.iter().filter_map(|r| r.fields.get(col).map(String::as_str))),
        None => DateOrderSuggestion { suggested: DateOrder::MonthDayYear, possible: Vec::new() },
    };

    SuggestedMapping { date, description, amount, date_order, category }
}

/// Strips a trailing parenthetical like `"amount (usd)"` -> `"amount"`.
fn strip_paren_suffix(s: &str) -> String {
    if let Some((head, tail)) = s.rsplit_once('(')
        && tail.ends_with(')')
    {
        let trimmed = head.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    s.to_owned()
}

fn pick_heading(
    headings: &[String],
    used: &[usize],
    tiers: &[&[&str]],
    fallback: impl Fn(&str) -> bool,
) -> Option<usize> {
    for tier in tiers {
        for &target in *tier {
            if let Some(idx) = headings.iter().enumerate().find_map(|(i, h)| {
                (!used.contains(&i) && h == target).then_some(i)
            }) {
                return Some(idx);
            }
        }
    }
    headings
        .iter()
        .enumerate()
        .find_map(|(i, h)| (!used.contains(&i) && fallback(h)).then_some(i))
}

fn infer_amount_sign(rows: &[CsvRow], column: usize, currency_symbol: &str) -> AmountSign {
    let (mut positive, mut negative) = (0usize, 0usize);
    for row in rows {
        let Some(raw) = row.fields.get(column) else { continue };
        let Ok(m) = Money::parse(raw, currency_symbol) else { continue };
        if m.is_positive() { positive += 1; } else if m.is_negative() { negative += 1; }
    }
    if positive > negative { AmountSign::PositiveIsOut } else { AmountSign::NegativeIsOut }
}
