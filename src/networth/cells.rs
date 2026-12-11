//! Table cells shared by the account list and Compare: column widths, amounts, changes.

use rune::{Align, El, col, row, text};
use rune_kit::Kit;

use crate::model::Money;
use crate::ui::{MoneyText, gain, loss, percent, theme::tabular};

/// The width of an amount column, and the gap between columns.
pub const AMOUNT_W: f32 = 116.0;
pub const GAP: f32 = 12.0;
/// Inset of a row's content, so a row's hover fill has room around it; headers match it.
pub const PAD_X: f32 = 8.0;

/// `+2.1%` / `−0.4%` / `0.0%`.
pub fn signed_percent(ratio: f64) -> String {
    let p = percent(ratio);
    if ratio > 0.0 && p != "0.0%" { format!("+{p}") } else { p }
}

/// An amount at the end of an amount column, or a faint dash when there is none.
pub fn amount(k: &Kit, sym: &str, m: Option<Money>, strong: bool) -> El {
    let cell = match m {
        Some(m) => {
            let t = MoneyText::new(m, sym);
            if strong { t.style(k.ty.ui_medium) } else { t }.build(k)
        }
        None => dash(k),
    };
    col().w(AMOUNT_W).child(cell.w_full())
}

fn dash(k: &Kit) -> El {
    text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).label("None")
}

/// A change with its percent under it, coloured by whether it's good: up for assets and net
/// worth, down for liabilities.
pub fn change(k: &Kit, sym: &str, change: Money, ratio: Option<f64>, liability: bool, strong: bool) -> El {
    let mut t = MoneyText::new(change, sym).change();
    if liability {
        t = t.good_when_down();
    }
    if strong {
        t = t.style(k.ty.ui_medium);
    }
    let mut cell = col().w(AMOUNT_W).child(t.build(k).w_full());
    if let Some(r) = ratio {
        let good = (change.is_positive()) != liability;
        let ink = if change.is_zero() { k.c.text_muted } else if good { gain(k) } else { loss(k) };
        cell = cell.child(text(signed_percent(r)).font(tabular(k.ty.small)).color(ink).align(Align::End).w_full().single_line());
    }
    cell
}

/// A short muted word in the change column ("New", "No change").
pub fn note(k: &Kit, word: &str) -> El {
    col().w(AMOUNT_W).child(text(word.to_owned()).font(k.ty.small).color(k.c.text_muted).align(Align::End).w_full())
}

/// The column titles above a list of amounts: `name` then each amount column's title.
pub fn header(k: &Kit, name: &str, columns: &[String]) -> El {
    let head = |t: String, w: Option<f32>| {
        let e = text(t).font(k.ty.small_medium).color(k.c.text_muted).single_line().truncate();
        match w {
            Some(w) => e.w(w).align(Align::End),
            None => e.grow(1.0).shrink().min_w(0.0),
        }
    };
    columns.iter().fold(row().w_full().gap(GAP).px(PAD_X).pb(6.0).child(head(name.to_owned(), None)), |r, c| r.child(head(c.clone(), Some(AMOUNT_W))))
}
