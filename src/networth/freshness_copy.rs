//! Shared balance-freshness wording, colours and markers used by Balance dates, an account's
//! own page, and Update balances. Never claims confirmation for `Kept` or `Carried` balances.

use rune::{Color, El, Tx, col, el, row, text};
use rune_kit::{Kit, SegmentedControl};

use crate::app::App;
use crate::instant::PickNow;
use crate::model::freshness::{
    AccountFreshness, BalanceOrigin, FreshnessCounts, MeaningfulBy, REVIEW_AFTER_DAYS, ReviewCounts,
};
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

/// Short label for the review filter and Update balances review toggle.
pub(super) fn review_filter_label(r: ReviewCounts) -> &'static str {
    let n = r.total();
    if n > 0 && r.old == n {
        "Older than 30 days"
    } else if n > 0 && r.missing == n {
        "Not recorded"
    } else if n > 0 && r.unknown_date == n {
        "Unknown date"
    } else {
        "To review"
    }
}

/// Headline and subtitle for Balance dates' summary block.
pub(super) fn summary_copy(
    is_latest: bool,
    date: Date,
    review: ReviewCounts,
    all: FreshnessCounts,
    has_active: bool,
    has_archived: bool,
) -> (String, String) {
    if all.total() == 0 {
        return (
            "No balances in this snapshot".to_owned(),
            "None of your accounts have a balance recorded here.".to_owned(),
        );
    }
    if !is_latest {
        let title = if all.typed == all.total() {
            if all.typed == 1 { "1 balance typed".to_owned() } else { format!("All {} balances typed", all.typed) }
        } else if all.priced == all.total() {
            if all.priced == 1 {
                "1 balance refreshed from prices".to_owned()
            } else {
                format!("All {} balances refreshed from prices", all.priced)
            }
        } else if all.typed + all.priced == all.total() {
            format!("All {} balances typed or repriced", all.total())
        } else {
            format!("Balances on {}", date.short())
        };
        return (title, "Earlier snapshot \u{b7} review applies to the latest snapshot only.".to_owned());
    }
    let n = review.total();
    if n == 0 {
        let sub = if !has_active {
            "Archived accounts don't need review.".to_owned()
        } else if has_archived {
            format!("No active balance is older than {REVIEW_AFTER_DAYS} days.")
        } else {
            format!("No balance is older than {REVIEW_AFTER_DAYS} days.")
        };
        return ("No balances need review".to_owned(), sub);
    }
    let scope = if has_archived { "active " } else { "" };
    if review.old == n {
        let noun = if n == 1 { "balance" } else { "balances" };
        let title = format!("{n} {scope}{noun} older than {REVIEW_AFTER_DAYS} days");
        let sub = format!("Last typed or repriced more than {REVIEW_AFTER_DAYS} days ago.");
        return (title, sub);
    }
    if review.missing == n {
        let title = format!("{n} {} not recorded", if n == 1 { "account" } else { "accounts" });
        let sub = if n == 1 {
            "No balance was recorded for this account in this snapshot.".to_owned()
        } else {
            "No balance was recorded for these accounts in this snapshot.".to_owned()
        };
        return (title, sub);
    }
    if review.unknown_date == n {
        let title = if n == 1 {
            format!("1 {scope}balance with an unknown date")
        } else {
            format!("{n} {scope}balances with unknown dates")
        };
        let sub = if n == 1 {
            "The date this balance was last typed or repriced isn't known.".to_owned()
        } else {
            "The dates these balances were last typed or repriced aren't known.".to_owned()
        };
        return (title, sub);
    }
    let mut parts = Vec::new();
    if review.old > 0 {
        parts.push(format!("{} older than {REVIEW_AFTER_DAYS} days", review.old));
    }
    if review.missing > 0 {
        parts.push(format!("{} not recorded", review.missing));
    }
    if review.unknown_date > 0 {
        let words = if review.unknown_date == 1 {
            "1 with an unknown date".to_owned()
        } else {
            format!("{} with unknown dates", review.unknown_date)
        };
        parts.push(words);
    }
    (format!("{n} {scope}balances to review"), format!("{}.", parts.join(", ")))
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
            None if r.has_earlier_balance => format!("Not recorded in {} snapshot", r.snapshot_date.short()),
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

/// Live provenance cell data `(dot_status, short_label, full_tooltip)` for one Update balances row.
#[allow(clippy::too_many_arguments)]
pub(super) fn update_meta(
    fresh: Option<&AccountFreshness>,
    from_source: bool,
    offered_matches_baseline: bool,
    ref_date: Date,
    edited: bool,
    blank: bool,
    valid: bool,
    same_as_prior: bool,
) -> (Option<BalanceOrigin>, String, String) {
    if edited && blank {
        return (Some(BalanceOrigin::Missing), "Not recorded".to_owned(), "Not recorded in this snapshot".to_owned());
    }
    if edited && !valid {
        return (None, "\u{2014}".to_owned(), "Enter a valid balance".to_owned());
    }
    if edited {
        let words = if same_as_prior { "Typed \u{b7} unchanged" } else { "Typed" };
        return (Some(BalanceOrigin::Typed), words.to_owned(), words.to_owned());
    }
    if !offered_matches_baseline {
        return (None, "\u{2014}".to_owned(), "Prefilled from latest balance".to_owned());
    }
    match fresh {
        Some(r) if r.status == BalanceOrigin::Missing && !from_source => {
            let short = if r.last_typed.is_some() || r.has_earlier_balance {
                let brief = if r.snapshot_date.year() == ref_date.year() {
                    format!("{} {}", r.snapshot_date.month_short(), r.snapshot_date.day())
                } else {
                    r.snapshot_date.short()
                };
                format!("Not in {brief}")
            } else {
                "No balance yet".to_owned()
            };
            (Some(BalanceOrigin::Missing), short, provenance_line(r))
        }
        Some(r) => (Some(r.status), compact_provenance(r, ref_date), provenance_line(r)),
        None => (Some(BalanceOrigin::Missing), "No balance yet".to_owned(), "No balance recorded yet".to_owned()),
    }
}

const RETYPE_HINT: &str = "Retype an amount to confirm it's still right.";

/// Inputs for Update balances' review filter bar.
pub(super) struct ReviewBar {
    pub review_only: bool,
    pub review_label: &'static str,
    pub review: usize,
    pub extra_edited: usize,
    pub total: usize,
    pub replacing_source: bool,
    pub has_prefilled: bool,
}

/// Standalone retype-to-confirm hint when Update balances is opened from Review and every
/// listed account needs review (so no `All / Review` toggle is needed).
pub(super) fn review_retype_bar(k: &Kit) -> El {
    row()
        .key("networth/update/review-bar")
        .w_full()
        .child(text(RETYPE_HINT).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).min_w(0.0))
}

/// Filter bar shown inside Update balances when opened from Balance dates' Review button.
pub(super) fn review_bar(k: &Kit, bar: ReviewBar) -> El {
    let note = review_bar_note(bar.review_only, bar.review, bar.extra_edited, bar.total, bar.replacing_source);
    let all_label = format!("All \u{b7} {}", bar.total);
    let rev_label = format!("{} \u{b7} {}", bar.review_label, bar.review);
    let labels = [all_label.as_str(), rev_label.as_str()];
    let toggle = SegmentedControl::new(&labels, Some(usize::from(bar.review_only)))
        .width(Some(theme::segments_width(k, &labels)))
        .label("Filter accounts to update")
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            if let Some(f) = &mut s.networth.update {
                f.review_only = i == 1;
            }
        })
        .build(&theme::segments(k))
        .key("networth/update/review-filter");
    let hint = (bar.review_only && bar.has_prefilled).then(|| {
        text(RETYPE_HINT).font(k.ty.small).color(k.c.text_muted).wrap()
    });
    let notes = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(text(note).font(k.ty.small).color(k.c.text_muted).wrap())
        .children(hint);
    row()
        .key("networth/update/review-bar")
        .w_full()
        .gap(12.0)
        .items_center()
        .flex_wrap()
        .child(notes)
        .child(toggle)
}

/// Note shown beside Update balances' `All / Review` toggle.
fn review_bar_note(
    review_only: bool,
    review: usize,
    extra_edited: usize,
    total: usize,
    replacing_source: bool,
) -> String {
    if !review_only {
        return format!("Showing all {total} accounts.");
    }
    let rest = if replacing_source {
        "Other balances stay unchanged when saved."
    } else {
        "Other accounts are kept from their latest balances."
    };
    if extra_edited == 0 {
        format!("Showing {review} of {total} accounts. {rest}")
    } else if review + extra_edited >= total {
        format!("Showing {review} to review and {extra_edited} edited (all {total} accounts).")
    } else {
        format!("Showing {review} to review and {extra_edited} edited ({} of {total}). {rest}", review + extra_edited)
    }
}
