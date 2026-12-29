//! Shared formatting, badges, status pills and explanations for CSV import rows and dialogs.

use rune::{El, icon, row, text};
use rune_kit::Kit;

use super::files::format_source_account;
use crate::app::App;
use crate::expenses::category_name;
use crate::model::CategoryId;
use crate::model::csv_import::{
    ImportReview, ImportRowId, InvalidationReason, ParsedRow, ReadyKind, ReviewReason, ReviewRow,
    RowBucket, RowState, SkipReason, SourceAccountId, SuggestionSource,
};
use crate::model::expenses::Period;
use crate::ui::{badges, icons, theme};

pub fn row_key(id: ImportRowId) -> String {
    format!("import-row-{}", id.0)
}

pub fn parse_row_key(s: &str) -> Option<ImportRowId> {
    s.strip_prefix("import-row-")?.parse().ok().map(ImportRowId)
}

/// Irregular plural for "entry" / "entries" (unlike `plural`, which appends "s").
pub fn entries_words(n: usize) -> String {
    if n == 1 { "1 entry".to_owned() } else { format!("{n} entries") }
}

/// Formatted source account name (`Chase card •4821`), or fallback.
pub fn account_label(s: &App, id: SourceAccountId) -> String {
    s.data
        .source_account(id)
        .map(format_source_account)
        .unwrap_or_else(|| "Account".to_owned())
}

/// Date span of all rows in the draft (`Nov 1 – Nov 20, 2026`), or empty when none.
pub fn date_range_words(draft: &ImportReview) -> String {
    let mut min_d = None;
    let mut max_d = None;
    for r in &draft.rows {
        let Some(p) = draft.parsed(r) else { continue };
        min_d = Some(min_d.map_or(p.date, |m: crate::model::Date| m.min(p.date)));
        max_d = Some(max_d.map_or(p.date, |m: crate::model::Date| m.max(p.date)));
    }
    match (min_d, max_d) {
        (Some(from), Some(to)) => crate::model::periods::range_words(Period { from, to }),
        _ => String::new(),
    }
}

/// Category display text for a row in the table (`—` for skipped, `Income` for deposits).
pub fn row_category_text(s: &App, row: &ReviewRow) -> String {
    match &row.state {
        RowState::Ready(ReadyKind::Bill { category, .. }) => category_name(&s.data, *category),
        RowState::Ready(ReadyKind::Income | ReadyKind::ScheduledIncome { .. }) => "Income".into(),
        RowState::ToReview { reason: ReviewReason::Deposit { .. }, .. } => "Income".into(),
        RowState::ToReview { reason: ReviewReason::NeedsCategory { hint: Some(c) }, .. } => {
            category_name(&s.data, *c)
        }
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } => {
            candidates
                .first()
                .map(|c| category_name(&s.data, c.category))
                .unwrap_or_else(|| "Choose".into())
        }
        RowState::ToReview { .. } => "Choose".into(),
        RowState::Skipped(_) => "\u{2014}".into(),
    }
}

/// Category badge mark for a row (muted when skipped).
pub fn row_badge(s: &App, k: &Kit, draft: &ImportReview, r: &ReviewRow) -> badges::Mark {
    let payee = draft.display_payee(r);
    let mark = match &r.state {
        RowState::Ready(ReadyKind::Income | ReadyKind::ScheduledIncome { .. })
        | RowState::ToReview { reason: ReviewReason::Deposit { .. }, .. } => {
            badges::Mark(&icons::PAY, theme::gain(k))
        }
        RowState::Skipped(SkipReason::Transfer { .. }) => {
            if payee.to_ascii_lowercase().contains("card") {
                badges::Mark(&icons::CARD, theme::blue(k))
            } else {
                badges::Mark(&icons::EXCHANGE, theme::teal(k))
            }
        }
        _ => {
            let cat = row_category_text(s, r);
            badges::bill(k, &cat, payee)
        }
    };
    if r.state.bucket() == RowBucket::Skipped {
        badges::Mark(mark.0, k.c.text_muted)
    } else {
        mark
    }
}

/// Status icon + prototype label (`Rule`, `Mapped`, `Refund`, `Ready`, `Confirm`, `Compare`,
/// `Income?`, `Duplicate`, `Transfer`, `In book`, `Skipped`).
pub fn status_pill(k: &Kit, state: &RowState) -> El {
    let (glyph, color) = match state {
        RowState::Ready(_) => (&icons::OK_CIRCLE, theme::gain(k)),
        RowState::ToReview { .. } => (&icons::ALERT_CIRCLE, theme::amber(k)),
        RowState::Skipped(SkipReason::Transfer { .. }) => (&icons::EXCHANGE, k.c.text_muted),
        RowState::Skipped(_) => (&icons::COPY, k.c.text_muted),
    };
    let text_color = if state.bucket() == RowBucket::ToReview {
        theme::amber(k)
    } else {
        k.c.text_muted
    };
    row()
        .gap(5.0)
        .items_center()
        .child(icon(glyph, 14.5).color(color).a11y_hidden())
        .child(text(state.label()).font(k.ty.small_medium).color(text_color).single_line())
}

/// Default category preselected in the detail dropdown for a row.
pub fn default_category_for_row(s: &App, r: &ReviewRow) -> Option<CategoryId> {
    if let Some(c) = r.state.category() {
        return Some(c);
    }
    match &r.state {
        RowState::ToReview { reason: ReviewReason::NeedsCategory { hint: Some(c) }, .. } => Some(*c),
        RowState::ToReview { reason: ReviewReason::ConflictingHistory { categories }, .. } => {
            categories.first().copied()
        }
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } => {
            candidates.first().map(|c| c.category)
        }
        _ => s.data.categories.iter().find(|c| !c.archived).map(|c| c.id),
    }
}

/// Plain-language explanation of why Money classified `r` in its current state.
pub fn why_text(s: &App, draft: &ImportReview, r: &ReviewRow, parsed: &ParsedRow) -> String {
    let book = s.book_name();
    let sym = s.symbol();
    let payee = draft.display_payee(r);
    let prefix = match &r.state {
        RowState::ToReview { changed: Some(why), .. } => format!("{} ", invalidation_words(*why)),
        _ => String::new(),
    };
    let main = match &r.state {
        RowState::Ready(ReadyKind::Bill { category, suggestion, is_refund }) => {
            let cat = category_name(&s.data, *category);
            if *is_refund {
                format!("This refund reduces spending in {cat}.")
            } else {
                match suggestion {
                    Some(SuggestionSource::MerchantRule) => format!("You saved a rule for {payee}."),
                    Some(SuggestionSource::PastPayee) => format!("Matched from past {payee} bills in {book}."),
                    Some(SuggestionSource::BankCategory) => match &parsed.bank_category {
                        Some(bc) => format!("{bc} maps to {cat} in {book}."),
                        None => format!("Mapped to {cat} in {book}."),
                    },
                    None => format!("You chose {cat} for this purchase."),
                }
            }
        }
        RowState::Ready(ReadyKind::Income) => "Confirmed as income.".into(),
        RowState::Ready(ReadyKind::ScheduledIncome { .. }) => {
            "Will record this held scheduled payment when posted.".into()
        }
        RowState::ToReview { reason: ReviewReason::NeedsCategory { hint }, .. } => {
            if let Some(bc) = &parsed.bank_category {
                format!("The bank lists this as {bc}.")
            } else if let Some(c) = hint {
                format!("Suggested {}. Confirm or choose another category.", category_name(&s.data, *c))
            } else {
                "Choose a category for this new merchant.".into()
            }
        }
        RowState::ToReview { reason: ReviewReason::ConflictingHistory { .. }, .. } => {
            format!("Past bills for {payee} use different categories in {book}.")
        }
        RowState::ToReview { reason: ReviewReason::UnclearTransfer, .. } => {
            "This looks like a payment or transfer. Confirm whether to add it as a bill or skip it.".into()
        }
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } => {
            if candidates.len() == 1 {
                let c = &candidates[0];
                format!(
                    "Bill in {book} \u{b7} {} \u{b7} {} \u{b7} {}",
                    c.date.short(),
                    if c.payee.is_empty() { category_name(&s.data, c.category) } else { c.payee.clone() },
                    c.amount.format(sym)
                )
            } else {
                format!("{} bills in {book} have the same amount within 5 days.", candidates.len())
            }
        }
        RowState::ToReview { reason: ReviewReason::Deposit { matches }, .. } => {
            if matches.is_empty() {
                "No scheduled receipt matches this deposit.".into()
            } else if matches.len() == 1 {
                let m = &matches[0];
                format!(
                    "Matches {} \u{b7} {} \u{b7} {}",
                    m.date().short(),
                    m.source(),
                    m.amount().format(sym)
                )
            } else {
                format!("Matches {} income entries in {book}.", matches.len())
            }
        }
        RowState::Skipped(SkipReason::AlreadyImported { handled_on, .. }) => {
            format!("This exact transaction was imported on {}.", handled_on.short())
        }
        RowState::Skipped(SkipReason::ZeroAmount) => "Zero-amount rows are left out of the import.".into(),
        RowState::Skipped(SkipReason::Transfer { counterpart: Some(_), other_account: Some(other) }) => {
            format!(
                "{} and {} show opposite sides of this transfer.",
                account_label(s, r.source_account),
                account_label(s, *other)
            )
        }
        RowState::Skipped(SkipReason::Transfer { .. }) => {
            "The statement identifies a transfer. The other account is outside this selection.".into()
        }
        RowState::Skipped(SkipReason::MatchedExistingBill(_)) => {
            format!("The bill in {book} already covers this charge.")
        }
        RowState::Skipped(SkipReason::MatchedExistingReceipt(_)) => {
            format!("The receipt in {book} already covers this deposit.")
        }
        RowState::Skipped(SkipReason::MatchedScheduledIncome { .. }) => {
            "Left to the income schedule so it counts once.".into()
        }
        RowState::Skipped(SkipReason::SettleHeldSchedule { .. }) => {
            "The receipt is already in the book; posting settles the held schedule match.".into()
        }
        RowState::Skipped(SkipReason::UserSkipped) => "You left this out of the import.".into(),
    };
    format!("{prefix}{main}")
}

fn invalidation_words(why: InvalidationReason) -> &'static str {
    match why {
        InvalidationReason::CategoryDeleted => "The chosen category was deleted.",
        InvalidationReason::CategoryArchived => "The chosen category was archived.",
        InvalidationReason::MatchedBillDeleted => "The matched bill was deleted.",
        InvalidationReason::MatchedBillChanged => "The matched bill changed.",
        InvalidationReason::MatchedBillClaimedByAnotherRow => "Another row now uses that bill.",
        InvalidationReason::MatchedReceiptDeleted => "The matched receipt was deleted.",
        InvalidationReason::MatchedReceiptChanged => "The matched receipt changed.",
        InvalidationReason::MatchedIncomeClaimedByAnotherRow => "Another row now uses that income entry.",
        InvalidationReason::MatchedScheduleGone => "The matched scheduled payment is no longer available.",
        InvalidationReason::DebtDeleted => "The linked debt was deleted.",
        InvalidationReason::DebtIneligible => "The linked debt can no longer be paid by a bill.",
        InvalidationReason::RowNowAlreadyImported => "This row was already imported.",
    }
}
