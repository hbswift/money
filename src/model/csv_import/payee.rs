//! Conservative payee tidying for bank CSV descriptions.
//!
//! Strips fixed-width bank padding (Chase checking ACH columns, Amex city/state columns) and
//! obvious trailing store numbers or long digit runs while preserving the original description
//! separately. Joining two different merchants is worse than leaving two spellings, so tidying
//! stays conservative.

use super::layout::BuiltinLayout;

const US_STATES: &[&str] = &[
    "AL", "AK", "AZ", "AR", "CA", "CO", "CT", "DE", "DC", "FL", "GA", "HI", "ID", "IL", "IN",
    "IA", "KS", "KY", "LA", "ME", "MD", "MA", "MI", "MN", "MS", "MO", "MT", "NE", "NV", "NH",
    "NJ", "NM", "NY", "NC", "ND", "OH", "OK", "OR", "PA", "RI", "SC", "SD", "TN", "TX", "UT",
    "VT", "VA", "WA", "WV", "WI", "WY", "PR", "VI", "GU", "AS", "MP",
];

const ACH_ID_MARKERS: &[&str] = &["WEB ID:", "PPD ID:", "CCD ID:", "TEL ID:"];

/// Returns a conservatively tidied payee name for a CSV description, stripping a trailing
/// `RETURN` / `REFUND` word when `is_refund` is true so refunds group with the same merchant's
/// purchases (e.g. `LANTERN MKT #032 RETURN` -> `Lantern Mkt`).
pub fn tidy_payee_for_kind(raw: &str, layout: Option<BuiltinLayout>, is_refund: bool) -> String {
    let extracted = match layout {
        Some(BuiltinLayout::ChaseChecking) => extract_chase_checking(raw),
        Some(BuiltinLayout::AmexCredit) => extract_amex(raw),
        Some(BuiltinLayout::ChaseCredit) | None => raw.to_owned(),
    };
    let collapsed = collapse_spaces(&extracted);
    let without_suffix = if is_refund { strip_refund_suffix(&collapsed) } else { collapsed };
    let trimmed = strip_trailing_numbers(&without_suffix);
    let candidate = if trimmed.is_empty() { collapse_spaces(raw) } else { trimmed };
    normalize_case(&candidate)
}

fn strip_refund_suffix(s: &str) -> String {
    let Some((head, last)) = s.rsplit_once(' ') else {
        return s.to_owned();
    };
    if matches!(last.to_ascii_uppercase().as_str(), "RETURN" | "REFUND") {
        let head = head.trim_end_matches([' ', '-']);
        if !head.is_empty() {
            return head.to_owned();
        }
    }
    s.to_owned()
}

fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_us_state(code: &str) -> bool {
    US_STATES.contains(&code)
}

/// Chase checking ACH rows are fixed width: 17 company, 11 descriptor, 16 id, then `WEB ID:` /
/// `PPD ID:`. Non-ACH card payments end with a trailing `MM/DD` date.
fn extract_chase_checking(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() >= 44 {
        let tail: String = chars[44..].iter().collect();
        let tail_upper = tail.trim_start().to_ascii_uppercase();
        if ACH_ID_MARKERS.iter().any(|m| tail_upper.starts_with(m)) {
            let company: String = chars[..17].iter().collect();
            let company = company.trim();
            if !company.is_empty() {
                return company.to_owned();
            }
        }
    }
    let upper = raw.to_ascii_uppercase();
    for marker in ACH_ID_MARKERS {
        if let Some(pos) = upper.find(marker) {
            let head = raw[..pos].trim();
            if !head.is_empty() {
                return head.to_owned();
            }
        }
    }
    // "Payment to Chase card ending in 4821 10/28" -> "Payment to Chase card ending in 4821"
    let trimmed = raw.trim();
    if trimmed.to_ascii_lowercase().starts_with("payment to chase card ending in ")
        && let Some((head, tail)) = trimmed.rsplit_once(' ')
        && is_mm_dd(tail)
    {
        return head.trim_end().to_owned();
    }
    trimmed.to_owned()
}

fn is_mm_dd(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5
        && b[2] == b'/'
        && b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[3].is_ascii_digit()
        && b[4].is_ascii_digit()
}

/// True when `raw` matches Amex's 42-character fixed-width layout with real padding:
/// 20 merchant, 20 city, 2-letter US state at columns 40..42, and either merchant or city ends
/// in two or more spaces or the merchant fills all 20 characters.
pub(crate) fn is_amex_fixed_width(raw: &str) -> bool {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() != 42 {
        return false;
    }
    let merchant: String = chars[..20].iter().collect();
    let city: String = chars[20..40].iter().collect();
    let state: String = chars[40..42].iter().collect();
    let padded = merchant.ends_with("  ") || city.ends_with("  ") || !merchant.ends_with(' ');
    padded && !merchant.trim().is_empty() && !city.trim().is_empty() && is_us_state(&state)
}

/// True when `raw` is free-text Amex wording ending in two spaces and a 2-letter US state code.
pub(crate) fn has_amex_free_text_state(raw: &str) -> bool {
    let trimmed = raw.trim_end();
    let bytes = trimmed.as_bytes();
    let n = bytes.len();
    n >= 4
        && bytes[n - 4] == b' '
        && bytes[n - 3] == b' '
        && bytes[n - 2].is_ascii_uppercase()
        && bytes[n - 1].is_ascii_uppercase()
        && is_us_state(&trimmed[n - 2..])
        && !trimmed[..n - 4].trim_end().is_empty()
}

/// Amex descriptions are usually 42 fixed-width characters: 20 merchant, 20 city, 2 state (with
/// no space guaranteed between columns). Some rows are free text, occasionally ending with two
/// spaces and a 2-letter US state code.
fn extract_amex(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() == 42 {
        let state: String = chars[40..42].iter().collect();
        let city: String = chars[20..40].iter().collect();
        let merchant: String = chars[..20].iter().collect();
        let state_ok = is_us_state(&state)
            || (state.bytes().all(|b| b.is_ascii_uppercase()) && city.ends_with(' '));
        if state_ok && !merchant.trim().is_empty() {
            return merchant.trim().to_owned();
        }
    }
    if has_amex_free_text_state(raw) {
        let trimmed = raw.trim_end();
        return trimmed[..trimmed.len() - 4].trim_end().to_owned();
    }
    raw.to_owned()
}

/// Strips obvious trailing store numbers (`#014`), standalone long/zero-padded digit tokens
/// (`002`, `10004567`), and long digit runs glued onto the end of a merchant word
/// (`HARBORMART3000444555` -> `HARBORMART`).
fn strip_trailing_numbers(s: &str) -> String {
    let mut cur = s.trim().to_owned();
    loop {
        let before = cur.clone();
        if let Some((head, last)) = cur.rsplit_once(' ')
            && (is_store_hash(last) || (is_trailing_id_token(last) && !keeps_number_after(head)))
        {
            cur = head.trim_end_matches([' ', '-', '#']).to_owned();
        }
        if cur == before
            && let Some(stripped) = strip_glued_digits(&cur)
        {
            cur = stripped;
        }
        if cur == before || cur.is_empty() {
            break;
        }
    }
    cur
}

fn keeps_number_after(head: &str) -> bool {
    let last_word = head.rsplit_once(' ').map_or(head, |(_, w)| w).to_ascii_lowercase();
    matches!(last_word.as_str(), "in" | "card" | "account" | "acct" | "check" | "chk" | "no" | "no.")
}

fn is_store_hash(tok: &str) -> bool {
    let Some(rest) = tok.strip_prefix('#') else { return false };
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}

fn is_trailing_id_token(tok: &str) -> bool {
    if !tok.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    tok.len() >= 4 || (tok.len() >= 3 && tok.starts_with('0'))
}

fn strip_glued_digits(s: &str) -> Option<String> {
    let digit_start = s.bytes().rposition(|b| !b.is_ascii_digit()).map_or(0, |p| p + 1);
    let digit_len = s.len() - digit_start;
    if digit_len < 4 || digit_start == 0 || !s.as_bytes()[digit_start - 1].is_ascii_alphabetic() {
        return None;
    }
    let prefix = &s[..digit_start];
    let letter_count = prefix.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if letter_count < 2 {
        return None;
    }
    Some(prefix.trim_end_matches([' ', '-', '#']).to_owned())
}

/// Converts ALL-CAPS bank text into clean title case while preserving already mixed-case names.
fn normalize_case(s: &str) -> String {
    let has_upper = s.chars().any(|c| c.is_ascii_uppercase());
    let has_lower = s.chars().any(|c| c.is_ascii_lowercase());
    if !has_upper || has_lower {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut cap_next = true;
    for c in s.chars() {
        if c.is_ascii_alphabetic() {
            if cap_next {
                out.push(c.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(c.to_ascii_lowercase());
            }
        } else {
            out.push(c);
            if matches!(c, ' ' | '-' | '/' | '*') {
                cap_next = true;
            }
        }
    }
    out
}
