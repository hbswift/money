//! Credit card limits in Net worth: the Overview tab's "Credit cards" band, the figures on a
//! card's own page, and the "Credit limit" field of the account dialogs. The arithmetic is
//! `model/credit.rs`.
//!
//! Keys: `networth/overview/credit` with `…/used`, `…/limit`, `…/utilization`;
//! `networth/account/utilization`, `…/credit-limit`; `{dialog}/credit-limit` (the field).

use rune::{El, col, el, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::expenses::budgets::meter;
use crate::model::credit::Utilization;
use crate::model::{Account, AccountCategory, Date, Money};
use crate::ui::theme::{self, SECTION_TITLE, display};
use crate::ui::{AmountDraft, AmountField, Layout, MoneyText, loss, percent};

/// All active cards together, from the latest snapshot (`on`). `None` when none has a limit.
pub fn band(s: &App, k: &Kit, layout: Layout, on: Date) -> Option<El> {
    let sym = s.money_fmt();
    let summary = s.data.credit_summary()?;
    let label = |words: &str| text(words.to_owned()).font(k.ty.ui).color(k.c.text_muted).single_line();
    let figure = |key: &str, words: &str, amount: Option<Money>| {
        let shown = match amount {
            Some(m) => MoneyText::new(m, sym).compact_if_huge().style(SECTION_TITLE).align_start().build(k),
            None => text("\u{2014}").font(SECTION_TITLE).color(k.c.text_muted),
        };
        col().key(format!("networth/overview/credit/{key}")).gap(4.0)
            .label(format!("{words}: {}", amount.map_or("unavailable".to_owned(), |m| m.format(sym))))
            .child(label(words)).child(shown)
    };
    let used = figure("used", "Used", summary.utilization.map(|u| u.used));
    let limit = figure("limit", "Total credit limit", Some(summary.total_limit));
    let total = col().key("networth/overview/credit/utilization").gap(8.0);
    let total = match summary.utilization {
        Some(u) => {
            // Short of the total limit, the percentage says which part of it it covers.
            let part = (u.limit != summary.total_limit).then(|| {
                let of = |amount: String| format!("of {amount} used");
                (of(MoneyText::new(u.limit, sym).compact_if_huge().shown()), of(u.limit.format(sym)))
            });
            let said = format!("Total utilization: {}", percentage(u, sym));
            total.label(part.iter().fold(said, |said, (_, full)| format!("{said} {full}")))
                .child(row().w_full().flex_wrap().gaps(4.0, 8.0).items_center()
                    .child(label("Total utilization").grow(1.0))
                    .child(share(k, u, sym))
                    .children(part.map(|(shown, full)| label(&shown).label(full))))
                .child(meter(k, s, u.used, u.limit, 8.0).a11y_hidden())
        }
        None => total.gap(4.0).label("Total utilization: unavailable")
            .child(label("Total utilization"))
            .child(text("Unavailable").font(SECTION_TITLE).color(k.c.text_muted).single_line()),
    };
    let rule = || el().w(1.0).h(40.0).fill(k.c.border_weak).a11y_hidden();
    // The large layout's left column, and a page narrowed by the sidebar, have room for two of
    // the three across.
    let figures = if layout.wide() || layout.width < 580.0 {
        col().w_full().gap(16.0)
            .child(row().w_full().gap(24.0).items_center().child(used).child(rule()).child(limit))
            .child(total.w_full())
    } else {
        row().w_full().gap(24.0).items_center()
            .child(used).child(rule()).child(limit).child(rule())
            .child(total.grow(1.0).w(0.0).min_w(0.0))
    };
    Some(col().key("networth/overview/credit").w_full().gap(12.0)
        .child(row().w_full().flex_wrap().gaps(4.0, 12.0).items_center().justify_between()
            .child(text("Credit cards").font(SECTION_TITLE).color(k.c.text_base).role("heading").single_line())
            .child(text(format!("Latest snapshot \u{b7} {}", on.short())).font(k.ty.small).color(k.c.text_muted).single_line()))
        .child(figures))
}

/// The rows under a card's balance: its utilization, when it has one, and its limit. Nothing
/// for an account without a limit, or an archived card.
pub fn rows(s: &App, k: &Kit, a: &Account) -> Option<El> {
    let sym = s.money_fmt();
    let limit = a.credit_limit.filter(|_| !a.archived)?;
    let line = |words: &str, value: El| row().w_full().gap(12.0).items_center()
        .child(text(words.to_owned()).font(k.ty.ui).color(k.c.text_muted).grow(1.0))
        .child(value);
    let used = s.data.utilization(a).map(|u| {
        col().key("networth/account/utilization").w_full().gap(8.0)
            .label(format!("Utilization: {}", percentage(u, sym)))
            .child(line("Utilization", share(k, u, sym)))
            .child(meter(k, s, u.used, u.limit, 8.0).a11y_hidden())
    });
    let amount = MoneyText::new(limit, sym).compact_if_huge().style(theme::CARD_LABEL).build(k);
    Some(col().w_full().gap(8.0).pt(12.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
        .children(used)
        .child(line("Credit limit", amount).key("networth/account/credit-limit").label(format!("Credit limit: {}", limit.format(sym)))))
}

/// The percentage in words. `percent` has no decimals from 100% up, so just over the limit would
/// read as being at it.
fn percentage(u: Utilization, fmt: crate::model::MoneyFmt<'_>) -> String {
    if fmt.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    let words = percent(u.ratio(), fmt);
    if u.is_over() && words == "100%" { format!(">{words}") } else { words }
}

/// The percentage itself, in the loss colour over the limit, as its bar is.
fn share(k: &Kit, u: Utilization, fmt: crate::model::MoneyFmt<'_>) -> El {
    let ink = if fmt.is_hidden() { k.c.text_base } else if u.is_over() { loss(k) } else { k.c.text_base };
    text(percentage(u, fmt)).font(display(20.0)).color(ink).single_line()
}

/// The "Credit limit" field, for a credit card's form. `prefix` is the dialog's key.
pub fn field(s: &App, k: &Kit, prefix: &str, draft: &AmountDraft, lens: impl for<'a> Fn(&'a mut App) -> &'a mut AmountDraft + Clone + 'static) -> El {
    AmountField::new(draft, s.money_fmt())
        .label("Credit limit")
        .help("Optional. Add a limit to see utilization.")
        .select_all_on_focus()
        .key(format!("{prefix}/credit-limit"))
        .build(k, lens)
}

/// The typed limit (`Some(None)` when it is blank), or `None` with an error under the field. A
/// field hidden by the category is never looked at.
pub fn validate(draft: &mut AmountDraft, category: AccountCategory, symbol: &str) -> Option<Option<Money>> {
    if category != AccountCategory::CreditCard || draft.edit.text.trim().is_empty() {
        return Some(None);
    }
    let limit = draft.validate(symbol, true)?;
    if !limit.is_positive() {
        draft.error = Some("Enter an amount above zero.".into());
        return None;
    }
    Some(Some(limit))
}
