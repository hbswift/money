//! Small formatting shared by the accounts table.

use crate::ui::percent;

/// `+2.1%` / `−0.4%` / `0.0%`.
pub fn signed_percent(ratio: f64) -> String {
    let p = percent(ratio);
    if ratio > 0.0 && p != "0.0%" { format!("+{p}") } else { p }
}
