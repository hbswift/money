//! Extracting optional account hints (last four digits and account kind) from a CSV file name.

use super::layout::SourceKind;

/// Account hints offered by a CSV file's name, when a bank puts them there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileNameHints {
    pub last_four: Option<String>,
    pub kind: Option<SourceKind>,
}

/// Words that frequently sit immediately before a 4-digit year (e.g. `Activity2026.csv`), never
/// an account's last four digits.
const DATE_PREFIX_WORDS: &[&str] = &[
    "activity", "statement", "statements", "export", "transactions", "download", "report",
    "summary", "bills", "year", "ytd", "q1", "q2", "q3", "q4", "jan", "feb", "mar", "apr", "may",
    "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// Words that explicitly introduce an account's last four digits even when those digits look like
/// a year (e.g. `ending_in_2024.csv`).
const ACCOUNT_PREFIX_WORDS: &[&str] = &["ending", "in", "acct", "account", "card", "chk", "sav", "x", "xx", "xxx", "xxxx"];

/// Extracts the last four digits and account kind when the file name includes them.
pub fn hints_from_filename(file_name: &str) -> FileNameHints {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = match base.rsplit_once('.') {
        Some((s, _)) if !s.is_empty() => s,
        _ => base,
    };
    FileNameHints {
        last_four: extract_last_four(stem),
        kind: extract_kind(stem),
    }
}

fn extract_last_four(stem: &str) -> Option<String> {
    let cleaned = mask_dates(stem);
    let bytes = cleaned.as_bytes();
    let mut candidates: Vec<String> = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let run = &cleaned[start..i];
        if run.len() != 4 {
            continue;
        }
        let looks_like_year = run.parse::<u32>().is_ok_and(|n| (1990..=2099).contains(&n));
        if looks_like_year && !is_explicit_account_digits(&cleaned, start) {
            continue;
        }
        if !candidates.iter().any(|c| c == run) {
            candidates.push(run.to_owned());
        }
    }

    if candidates.len() == 1 { candidates.pop() } else { None }
}

/// True when a 4-digit run starting at `start` is attached to a bank/account label rather than
/// standing alone as a year (e.g. `Chase2026_Activity` is an account; `Activity2026` and
/// `statement_2026` are years).
fn is_explicit_account_digits(s: &str, start: usize) -> bool {
    let before = &s[..start];
    if before.is_empty() {
        return false;
    }
    let last = before.as_bytes()[before.len() - 1];
    if last.is_ascii_alphabetic() {
        let word_start = before
            .bytes()
            .rposition(|b| !b.is_ascii_alphabetic())
            .map_or(0, |p| p + 1);
        let word = before[word_start..].to_ascii_lowercase();
        return !DATE_PREFIX_WORDS.contains(&word.as_str());
    }
    // Separated by delimiter: only accept a year-like number if an explicit account word precedes it.
    let trimmed = before.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
    let word_start = trimmed
        .bytes()
        .rposition(|b| !b.is_ascii_alphanumeric())
        .map_or(0, |p| p + 1);
    let word = trimmed[word_start..].to_ascii_lowercase();
    ACCOUNT_PREFIX_WORDS.contains(&word.as_str())
}

/// Replaces embedded calendar dates (`YYYYMMDD`, `YYYY-MM-DD`, `MM-DD-YYYY`, `YYYY-MM`) with
/// spaces so their digits are never mistaken for an account's last four digits.
fn mask_dates(stem: &str) -> String {
    let mut out: Vec<u8> = stem.as_bytes().to_vec();
    let len = out.len();
    let mut i = 0;

    while i < len {
        // Separated YYYY-MM-DD / YYYY_MM_DD or MM-DD-YYYY / MM_DD_YYYY
        if i + 10 <= len
            && matches!(out[i + 4], b'-' | b'_')
            && out[i + 7] == out[i + 4]
            && is_ymd(&out[i..i + 4], &out[i + 5..i + 7], &out[i + 8..i + 10])
        {
            out[i..i + 10].fill(b' ');
            i += 10;
            continue;
        }
        if i + 10 <= len
            && matches!(out[i + 2], b'-' | b'_')
            && out[i + 5] == out[i + 2]
            && is_ymd(&out[i + 6..i + 10], &out[i..i + 2], &out[i + 3..i + 5])
        {
            out[i..i + 10].fill(b' ');
            i += 10;
            continue;
        }
        // Separated YYYY-MM / YYYY_MM
        if i + 7 <= len
            && matches!(out[i + 4], b'-' | b'_')
            && (i + 7 == len || !out[i + 7].is_ascii_digit())
            && is_ym(&out[i..i + 4], &out[i + 5..i + 7])
        {
            out[i..i + 7].fill(b' ');
            i += 7;
            continue;
        }
        // Compact 8-digit YYYYMMDD (not part of a longer digit run)
        if i + 8 <= len
            && (i == 0 || !out[i - 1].is_ascii_digit())
            && (i + 8 == len || !out[i + 8].is_ascii_digit())
            && is_ymd(&out[i..i + 4], &out[i + 4..i + 6], &out[i + 6..i + 8])
        {
            out[i..i + 8].fill(b' ');
            i += 8;
            continue;
        }
        i += 1;
    }

    String::from_utf8(out).unwrap_or_else(|_| stem.to_owned())
}

fn parse_u32_ascii(slice: &[u8]) -> Option<u32> {
    if slice.is_empty() || !slice.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(slice).ok()?.parse::<u32>().ok()
}

fn is_ym(y: &[u8], m: &[u8]) -> bool {
    let Some(year) = parse_u32_ascii(y) else { return false };
    let Some(month) = parse_u32_ascii(m) else { return false };
    (1900..=2099).contains(&year) && (1..=12).contains(&month)
}

fn is_ymd(y: &[u8], m: &[u8], d: &[u8]) -> bool {
    if !is_ym(y, m) {
        return false;
    }
    parse_u32_ascii(d).is_some_and(|day| (1..=31).contains(&day))
}

fn extract_kind(stem: &str) -> Option<SourceKind> {
    let words = split_alpha_words(stem);
    let has = |w: &str| words.iter().any(|t| t == w);

    let is_checking = has("checking") || has("chequing") || has("chk");
    let is_savings = has("savings") || has("saving") || has("sav");
    let has_debit = has("debit");
    let has_gift = has("gift");
    let is_card = has("creditcard")
        || has("visa")
        || has("mastercard")
        || has("cc")
        || (has("credit") && has("card"))
        || (has("card") && !has_debit && !has_gift);

    match (is_checking, is_savings, is_card) {
        (true, false, false) => Some(SourceKind::Checking),
        (false, true, false) => Some(SourceKind::Savings),
        (false, false, true) => Some(SourceKind::CreditCard),
        _ => None,
    }
}

/// Splits a file stem into lowercase ASCII word tokens, also breaking camelCase boundaries
/// (`360Checking0526` -> `["checking"]`, `MyVisaCard` -> `["my", "visa", "card"]`).
fn split_alpha_words(stem: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut prev_lower = false;

    for c in stem.chars() {
        if !c.is_ascii_alphabetic() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            prev_lower = false;
            continue;
        }
        if c.is_ascii_uppercase() && prev_lower && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        prev_lower = c.is_ascii_lowercase();
        current.push(c.to_ascii_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}
