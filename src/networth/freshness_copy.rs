//! Shared balance-freshness wording, colours and markers used by Balance dates, an account's
//! own page, and Update balances. Never claims confirmation for `Kept` or `Carried` balances.

use rune::{Color, El, el};
use rune_kit::Kit;

use crate::model::freshness::{AccountFreshness, BalanceOrigin, FreshnessCounts, MeaningfulBy};
use crate::model::{BookColor, Date};
use crate::ui::theme;

/// Colour for each balance origin (paired with words everywhere it appears).
pub(super) fn origin_color(k: &Kit, status: BalanceOrigin) -> Color {
    match status {
        BalanceOrigin::Typed => theme::blue(k),
        BalanceOrigin::Priced => theme::teal(k),
        BalanceOrigin::Carried => theme::amber(k),
        BalanceOrigin::Kept => theme::book_ink(k, BookColor::Slate),
        BalanceOrigin::Missing => k.c.text_faint,
    }
}

/// Small 8-point status marker matching [`origin_color`]; hollow ring for Missing.
pub(super) fn dot(k: &Kit, status: BalanceOrigin) -> El {
    let c = origin_color(k, status);
    let base = el().size(8.0, 8.0).radius(4.0).a11y_hidden();
    if status == BalanceOrigin::Missing { base.border(1.5, c) } else { base.fill(c) }
}

/// Short label for the attention filter and Update balances review toggle.
pub(super) fn attention_label(c: FreshnessCounts) -> &'static str {
    let att = c.attention();
    if att > 0 && c.carried == att {
        "Carried forward"
    } else if att > 0 && c.kept == att {
        "Kept unchanged"
    } else if att > 0 && c.missing == att {
        "Not recorded"
    } else {
        "To review"
    }
}

/// Headline and subtitle for Balance dates' summary block.
pub(super) fn summary_copy(c: FreshnessCounts) -> (String, &'static str) {
    let att = c.attention();
    if att == 0 {
        if c.priced > 0 {
            (
                "No balances carried forward".to_owned(),
                "Every account in this snapshot was typed or refreshed from prices.",
            )
        } else {
            let title = if c.typed == 1 {
                "1 balance typed".to_owned()
            } else {
                format!("All {} balances typed", c.typed)
            };
            (title, "Every account in this snapshot was entered by hand.")
        }
    } else if c.carried == att {
        let title = format!("{att} {} carried forward", if att == 1 { "balance" } else { "balances" });
        let sub = if att == 1 {
            "This account kept a balance from an earlier snapshot."
        } else {
            "These accounts kept a balance from an earlier snapshot."
        };
        (title, sub)
    } else if c.kept == att {
        let title = format!("{att} {} kept unchanged", if att == 1 { "balance" } else { "balances" });
        (title, "Left at the prefilled amount in Update balances without re-entering.")
    } else if c.missing == att {
        let title = format!("{att} {} not recorded", if att == 1 { "account" } else { "accounts" });
        (title, "No balance was recorded for these accounts in this snapshot.")
    } else {
        let title = format!("{att} {} to review", if att == 1 { "balance" } else { "balances" });
        (title, "Carried forward, kept unchanged, or not recorded in this snapshot.")
    }
}

/// Plain-language summary for one account's freshness (account page and Update balances tooltip).
pub(super) fn provenance_line(r: &AccountFreshness) -> String {
    match r.status {
        BalanceOrigin::Typed => {
            if r.confirmed_unchanged {
                format!("Typed unchanged on {}", r.snapshot_date.short())
            } else {
                format!("Typed on {}", r.snapshot_date.short())
            }
        }
        BalanceOrigin::Priced => match r.last_typed {
            Some(t) if t != r.snapshot_date => {
                format!("Prices refreshed on {} \u{b7} last typed {}", r.snapshot_date.short(), t.short())
            }
            _ => format!("Prices refreshed on {}", r.snapshot_date.short()),
        },
        BalanceOrigin::Carried => match (r.meaningful_date, r.meaningful_by) {
            (Some(d), Some(MeaningfulBy::Priced)) => {
                format!("Carried forward in {} snapshot \u{b7} prices refreshed {}", r.snapshot_date.short(), d.short())
            }
            (Some(d), _) => {
                format!("Carried forward in {} snapshot \u{b7} typed {}", r.snapshot_date.short(), d.short())
            }
            (None, _) => format!("Carried forward in {} snapshot \u{b7} earlier date unknown", r.snapshot_date.short()),
        },
        BalanceOrigin::Kept => match (r.meaningful_date, r.meaningful_by) {
            (Some(d), Some(MeaningfulBy::Priced)) => {
                format!("Kept unchanged in {} snapshot \u{b7} prices refreshed {}", r.snapshot_date.short(), d.short())
            }
            (Some(d), _) => {
                format!("Kept unchanged in {} snapshot \u{b7} typed {}", r.snapshot_date.short(), d.short())
            }
            (None, _) => format!("Kept unchanged in {} snapshot \u{b7} earlier date unknown", r.snapshot_date.short()),
        },
        BalanceOrigin::Missing => match r.last_typed {
            Some(t) => format!("Not recorded in {} snapshot \u{b7} last typed {}", r.snapshot_date.short(), t.short()),
            None => "No balance recorded yet".to_owned(),
        },
    }
}

/// Compact single-line provenance for Update balances' `Balance as of` column.
pub(super) fn compact_provenance(r: &AccountFreshness, ref_date: Date) -> String {
    let brief = |d: Date| {
        if d.year() == ref_date.year() { format!("{} {}", d.month_short(), d.day()) } else { d.short() }
    };
    match r.status {
        BalanceOrigin::Typed => format!("Typed \u{b7} {}", brief(r.snapshot_date)),
        BalanceOrigin::Priced => format!("Priced \u{b7} {}", brief(r.snapshot_date)),
        BalanceOrigin::Carried => match r.meaningful_date {
            Some(d) => format!("Carried \u{b7} {}", brief(d)),
            None => "Carried \u{b7} unknown".to_owned(),
        },
        BalanceOrigin::Kept => match r.meaningful_date {
            Some(d) => format!("Kept \u{b7} {}", brief(d)),
            None => "Kept \u{b7} unknown".to_owned(),
        },
        BalanceOrigin::Missing => "Not recorded".to_owned(),
    }
}

/// Live provenance cell data `(status, short_label, full_tooltip)` for one Update balances row.
pub(super) fn update_meta(
    fresh: Option<&AccountFreshness>,
    ref_date: Date,
    edited: bool,
    blank: bool,
    same_as_old: bool,
) -> (BalanceOrigin, String, String) {
    if edited && blank {
        return (BalanceOrigin::Missing, "Not recorded".to_owned(), "Not recorded in this snapshot".to_owned());
    }
    if edited && !blank {
        let words = if same_as_old { "Typed \u{b7} unchanged" } else { "Typed" };
        return (BalanceOrigin::Typed, words.to_owned(), words.to_owned());
    }
    match fresh {
        Some(r) => (r.status, compact_provenance(r, ref_date), provenance_line(r)),
        None => (BalanceOrigin::Missing, "No balance yet".to_owned(), "No balance recorded yet".to_owned()),
    }
}
