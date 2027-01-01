//! Shared formatting, badges, status pills and explanations for CSV import rows and dialogs.

use rune::{El, Tx, icon, row, text};
use rune_kit::Kit;

use super::files::format_source_account;
use crate::app::App;
use crate::expenses::category_name;
use crate::model::CategoryId;
use crate::model::book::plural;
use crate::model::csv_import::{
    ImportReview, ImportRowId, InvalidationReason, ParsedRow, ReadyKind, ReviewReason, ReviewRow,
    RowBucket, RowState, SkipReason, SourceAccountId, SplitIssue, SuggestionSource, UserOutcome,
};
use crate::model::expenses::Period;
use crate::ui::{Banner, badges, buttons, icons, theme};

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

/// Compact summary of split category names (`"Groceries, Household"`, `"Groceries, Household +1"`).
pub fn split_categories_text(s: &App, cats: &[CategoryId]) -> String {
    let mut unique = Vec::new();
    for &c in cats {
        if !unique.contains(&c) { unique.push(c); }
    }
    match unique.as_slice() {
        [] => "Split".into(),
        [a] => category_name(&s.data, *a),
        [a, b] => format!("{}, {}", category_name(&s.data, *a), category_name(&s.data, *b)),
        [a, b, rest @ ..] => format!("{}, {} +{}", category_name(&s.data, *a), category_name(&s.data, *b), rest.len()),
    }
}

/// Category display text for a row in the table (`—` for skipped, `Income` for deposits).
pub fn row_category_text(s: &App, row: &ReviewRow) -> String {
    match &row.state {
        RowState::Ready(ReadyKind::Bill { category, splits, .. }) if splits.is_empty() => category_name(&s.data, *category),
        RowState::Ready(ReadyKind::Bill { splits, .. }) => {
            let cats: Vec<CategoryId> = splits.iter().map(|l| l.category).collect();
            split_categories_text(s, &cats)
        }
        RowState::Ready(ReadyKind::Income | ReadyKind::ScheduledIncome { .. })
        | RowState::ToReview { reason: ReviewReason::Deposit { .. }, .. } => "Income".into(),
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } => {
            candidates
                .first()
                .map(|c| s.data.bill(c.bill).map(|b| crate::expenses::bill_category_summary(&s.data, b)).unwrap_or_else(|| category_name(&s.data, c.category)))
                .unwrap_or_else(|| "Choose".into())
        }
        RowState::ToReview { .. } => match &row.decision.action {
            Some(UserOutcome::Split { lines }) => {
                let cats: Vec<CategoryId> = lines.iter().filter_map(|l| l.category).collect();
                split_categories_text(s, &cats)
            }
            _ => match &row.state {
                RowState::ToReview { reason: ReviewReason::NeedsCategory { hint: Some(c) }, .. } => category_name(&s.data, *c),
                _ => "Choose".into(),
            },
        },
        RowState::Skipped(_) => "\u{2014}".into(),
    }
}

/// First category's name for picking a row's badge icon (split rows use their first category).
fn badge_category_name(s: &App, row: &ReviewRow) -> String {
    match &row.state {
        RowState::Ready(ReadyKind::Bill { category, .. }) => category_name(&s.data, *category),
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } => {
            candidates.first().map(|c| category_name(&s.data, c.category)).unwrap_or_default()
        }
        RowState::ToReview { .. } => match &row.decision.action {
            Some(UserOutcome::Split { lines }) => lines.iter().find_map(|l| l.category).map(|c| category_name(&s.data, c)).unwrap_or_default(),
            _ => match &row.state {
                RowState::ToReview { reason: ReviewReason::NeedsCategory { hint: Some(c) }, .. } => category_name(&s.data, *c),
                _ => String::new(),
            },
        },
        _ => String::new(),
    }
}

/// Category badge mark for a row (muted when skipped).
pub fn row_badge(s: &App, k: &Kit, draft: &ImportReview, r: &ReviewRow) -> badges::Mark {
    let payee = draft.display_payee(r);
    let mark = if r.is_income_row() {
        badges::Mark(&icons::PAY, theme::gain(k))
    } else if matches!(r.state, RowState::Skipped(SkipReason::Transfer { .. })) {
        if payee.to_ascii_lowercase().contains("card") {
            badges::Mark(&icons::CARD, theme::blue(k))
        } else {
            badges::Mark(&icons::EXCHANGE, theme::teal(k))
        }
    } else {
        let cat = badge_category_name(s, r);
        badges::bill(k, &cat, payee)
    };
    if r.state.bucket() == RowBucket::Skipped {
        badges::Mark(mark.0, k.c.text_muted)
    } else {
        mark
    }
}

/// Status icon + prototype label (`Rule`, `Mapped`, `Refund`, `Ready`, `Confirm`, `Compare`,
/// `Income?`, `Duplicate`, `Transfer`, `In book`, `Skipped`).
pub fn status_pill(k: &Kit, state: &RowState, hidden: bool) -> El {
    let (glyph, color) = match state {
        RowState::Ready(_) => (&icons::OK_CIRCLE, theme::gain(k)),
        RowState::ToReview { .. } => (&icons::ALERT_CIRCLE, k.c.warning.fg),
        RowState::Skipped(SkipReason::Transfer { .. }) => (&icons::EXCHANGE, k.c.text_muted),
        RowState::Skipped(_) => (&icons::COPY, k.c.text_muted),
    };
    let text_color = if state.bucket() == RowBucket::ToReview {
        k.c.warning.fg
    } else {
        k.c.text_muted
    };
    let label = match state {
        RowState::Ready(ReadyKind::Bill { splits, suggestion, is_refund: true, .. }) if hidden => {
            if !splits.is_empty() {
                "Split"
            } else {
                match suggestion {
                    Some(SuggestionSource::MerchantRule) => "Rule",
                    Some(SuggestionSource::PastPayee | SuggestionSource::BankCategory) => "Mapped",
                    None => "Ready",
                }
            }
        }
        _ => state.label(),
    };
    row()
        .gap(4.0)
        .items_center()
        .child(icon(glyph, 16.0).color(color).a11y_hidden())
        .child(text(label).font(k.ty.small_medium).color(text_color).single_line())
}

/// Default category preselected in the detail dropdown for a row (`None` when there is no
/// committed category and no suggestion hint — never invents a fallback category).
pub fn default_category_for_row(_s: &App, r: &ReviewRow) -> Option<CategoryId> {
    if let Some(c) = r.state.category() {
        return Some(c);
    }
    match &r.state {
        RowState::ToReview { reason: ReviewReason::NeedsCategory { hint: Some(c) }, .. } => Some(*c),
        _ => None,
    }
}

/// Plain-language explanation of why Money classified `r` in its current state.
pub fn why_text(s: &App, draft: &ImportReview, r: &ReviewRow, parsed: &ParsedRow) -> String {
    let book = s.book_name();
    let sym = s.money_fmt();
    let payee = super::mapping_view::mask_if_amount(draft.display_payee(r), sym);
    let prefix = match &r.state {
        RowState::ToReview { changed: Some(why), .. } => format!("{} ", invalidation_words(*why)),
        _ => String::new(),
    };
    let main = match &r.state {
        RowState::Ready(ReadyKind::Bill { category, splits, suggestion, is_refund }) => {
            if !splits.is_empty() {
                if !sym.is_hidden() && *is_refund {
                    format!("Split refund across {} categories. Money posts one bill.", splits.len())
                } else {
                    format!("Split across {} categories. Money posts one bill.", splits.len())
                }
            } else {
                let cat = category_name(&s.data, *category);
                if !sym.is_hidden() && *is_refund {
                    format!("This refund reduces spending in {cat}.")
                } else {
                    match suggestion {
                        Some(SuggestionSource::MerchantRule) => format!("You saved a rule for {payee}."),
                        Some(SuggestionSource::PastPayee) => format!("Matched from past {payee} bills in {book}."),
                        Some(SuggestionSource::BankCategory) => match &parsed.bank_category {
                            Some(bc) => format!("{} maps to {cat} in {book}.", super::mapping_view::mask_if_amount(bc, sym)),
                            None => format!("Mapped to {cat} in {book}."),
                        },
                        None => if sym.is_hidden() {
                            format!("You chose {cat}.")
                        } else {
                            format!("You chose {cat} for this purchase.")
                        },
                    }
                }
            }
        }
        RowState::Ready(ReadyKind::Income) => "Confirmed as income.".into(),
        RowState::Ready(ReadyKind::ScheduledIncome { .. }) => {
            "Will record this held scheduled payment when posted.".into()
        }
        RowState::ToReview { reason: ReviewReason::IncompleteSplit { issue }, .. } => {
            match issue {
                SplitIssue::NeedMoreLines => "Add at least two categories, or remove the split to use one category.".into(),
                SplitIssue::MissingCategory => "Choose an active category for every split line before posting.".into(),
                SplitIssue::DuplicateCategory => "Use each category only once in a split.".into(),
                SplitIssue::InvalidAmount => "Enter a non-zero amount for every split line before posting.".into(),
                SplitIssue::WrongSign => if sym.is_hidden() {
                    "Every split line must match this transaction.".into()
                } else if parsed.amount.is_negative() {
                    "Every split line must be negative for a refund.".into()
                } else {
                    "Every split line must be positive.".into()
                },
                SplitIssue::Mismatch { remaining } => if sym.is_hidden() {
                    "Split lines must add up to the transaction amount before posting.".into()
                } else if remaining.is_negative() == parsed.amount.is_negative() {
                    format!("{} left to split before posting.", remaining.format(sym))
                } else {
                    format!("Split lines are {} over the transaction amount.", remaining.abs().format(sym))
                },
            }
        }
        RowState::ToReview {
            reason: ReviewReason::NeedsCategory { .. } | ReviewReason::ConflictingHistory { .. } | ReviewReason::UnclearTransfer,
            ..
        } if matches!(r.decision.action, Some(UserOutcome::Split { .. })) => match &r.decision.action {
            Some(UserOutcome::Split { lines }) => format!("Split across {} categories. Money posts one bill.", lines.len()),
            _ => String::new(),
        },
        RowState::ToReview { reason: ReviewReason::NeedsCategory { hint }, .. } => {
            if let Some(bc) = &parsed.bank_category {
                format!("The bank lists this as {}.", super::mapping_view::mask_if_amount(bc, sym))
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
                let who = if c.payee.is_empty() {
                    s.data.bill(c.bill).map(|b| crate::expenses::bill_category_summary(&s.data, b)).unwrap_or_else(|| category_name(&s.data, c.category))
                } else {
                    c.payee.clone()
                };
                format!("Bill in {book} \u{b7} {} \u{b7} {who} \u{b7} {}", c.date.short(), c.amount.format(sym))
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
        RowState::Skipped(SkipReason::ZeroAmount) => if sym.is_hidden() {
            "This row is left out of the import.".into()
        } else {
            "Zero-amount rows are left out of the import.".into()
        },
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

/// Review banners (row errors, overlap collapse, pre-post recheck, feedback, nothing new).
/// On compact windows (`height < 640`), multiple notices combine into one compact banner so
/// row actions never run under the footer.
pub fn notices(s: &App, k: &Kit, draft: &ImportReview, compact: bool, all_already_imported: bool) -> Vec<El> {
    let err_count = draft.row_error_count();
    let overlap = draft.overlapping_rows_collapsed;
    let recheck = s.import.recheck.as_ref();
    let feedback = s.import.feedback.as_ref();
    let count = usize::from(err_count > 0)
        + usize::from(overlap > 0)
        + usize::from(recheck.is_some())
        + usize::from(feedback.is_some())
        + usize::from(all_already_imported);
    if count == 0 {
        return Vec::new();
    }
    let overlap_msg = if overlap == 1 {
        "1 row is in more than one file and is counted once.".to_owned()
    } else {
        format!("{overlap} rows are in more than one file and are counted once.")
    };
    if compact && count > 1 {
        let mut parts = Vec::new();
        if let Some(rc) = recheck {
            parts.push(rc.changes.join(" "));
        }
        if err_count > 0 {
            parts.push(format!("{} couldn\u{2019}t be read", plural(err_count, "row")));
        }
        if overlap > 0 {
            parts.push(overlap_msg.trim_end_matches('.').to_owned());
        }
        if let Some(msg) = feedback {
            parts.push(msg.clone());
        }
        if all_already_imported {
            parts.push("Nothing new in these files".into());
        }
        let warn = err_count > 0 || recheck.is_some();
        let mut bar = (if warn { Banner::Warning } else { Banner::Info })
            .row(k, true)
            .key("import/compact-notices")
            .child(icon(if warn { &icons::WARNING } else { &icons::INFO }, 16.0).color(if warn { k.c.warning.fg } else { k.c.icon_muted }).a11y_hidden())
            .child(text(parts.join(" \u{b7} ")).font(k.ty.small).color(k.c.text_base).single_line().truncate().grow(1.0).w(0.0));
        if err_count > 0 {
            bar = bar.child(
                buttons::section_action("View errors")
                    .on_press(|s: &mut App, _: &mut Tx| s.import.errors_open = true)
                    .build(k)
                    .key("import/row-errors-banner/open"),
            );
        }
        if recheck.is_some() || feedback.is_some() {
            bar = bar.child(
                buttons::section_action("Dismiss")
                    .on_press(|s: &mut App, _: &mut Tx| {
                        s.import.recheck = None;
                        s.import.feedback = None;
                    })
                    .build(k)
                    .key("import/recheck-banner/dismiss"),
            );
        }
        return vec![bar];
    }

    let mut out = Vec::with_capacity(count);
    if err_count > 0 {
        let verb = if err_count == 1 { "was" } else { "were" };
        out.push(
            Banner::Warning
                .row(k, true)
                .key("import/row-errors-banner")
                .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
                .child(text(format!("{} couldn\u{2019}t be read and {verb} left out.", plural(err_count, "row"))).font(k.ty.small).color(k.c.text_base).wrap().grow(1.0).w(0.0))
                .child(
                    buttons::section_action("View errors")
                        .on_press(|s: &mut App, _: &mut Tx| s.import.errors_open = true)
                        .build(k)
                        .key("import/row-errors-banner/open"),
                ),
        );
    }
    if overlap > 0 {
        out.push(
            Banner::Info
                .row(k, true)
                .key("import/overlap-note")
                .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
                .child(text(overlap_msg).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)),
        );
    }
    if let Some(rc) = recheck {
        out.push(
            Banner::Warning
                .row(k, true)
                .key("import/recheck-banner")
                .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
                .child(text(format!("The book changed before posting: {}", rc.changes.join(" "))).font(k.ty.small).color(k.c.text_base).wrap().grow(1.0).w(0.0))
                .child(
                    buttons::section_action("Dismiss")
                        .on_press(|s: &mut App, _: &mut Tx| s.import.recheck = None)
                        .build(k)
                        .key("import/recheck-banner/dismiss"),
                ),
        );
    }
    if let Some(msg) = feedback {
        out.push(
            Banner::Info
                .row(k, true)
                .key("import/feedback")
                .child(text(msg.clone()).font(k.ty.small).color(k.c.text_base).wrap().grow(1.0).w(0.0))
                .child(
                    buttons::section_action("Dismiss")
                        .on_press(|s: &mut App, _: &mut Tx| s.import.feedback = None)
                        .build(k)
                        .key("import/feedback/dismiss"),
                ),
        );
    }
    if all_already_imported {
        out.push(
            Banner::Info
                .row(k, true)
                .key("import/nothing-new")
                .child(icon(&icons::OK_CIRCLE, 16.0).color(theme::gain(k)).a11y_hidden())
                .child(
                    text("Nothing new in these files \u{2014} every transaction was already imported. Select any row below if you want to add it separately.")
                        .font(k.ty.small)
                        .color(k.c.text_base)
                        .wrap()
                        .grow(1.0)
                        .w(0.0),
                ),
        );
    }
    out
}
