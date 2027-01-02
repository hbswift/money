//! Secondary dialogs for CSV import: Merchant rules, Transfer pair, Row errors, Draft saved,
//! and Discard draft confirmation.

use rune::{Align, El, Tx, col, icon, row, text};
use rune_kit::{Dialog, Kit};

use super::copy::account_label;
use crate::app::App;
use crate::expenses::category_name;
use crate::instant::switching;
use crate::model::book::plural;
use crate::model::csv_import::{ReviewAction, RowState, SkipReason, SourceKind};
use crate::ui::{ConfirmDialog, badges, buttons, icons, theme};

pub fn all(s: &App, k: &Kit, layer: &mut Vec<El>) {
    rules_dialog(s, k, layer);
    pair_dialog(s, k, layer);
    errors_dialog(s, k, layer);
    draft_saved_dialog(s, k, layer);
    discard_dialog(s, k, layer);
}

/// Merchant rules saved in this book + pending rules from this draft, with Remove on each.
fn rules_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.import.rules_open {
        return;
    }
    let book = s.book_name();
    let saved = &s.data.import.rules;
    let pending: Vec<_> = s
        .data
        .import
        .draft
        .as_ref()
        .map(|d| d.effective_pending_rules(&s.data.import_context(s.today)))
        .unwrap_or_default();

    let mut rows = col().w_full();
    let total = saved.len() + pending.len();
    let mut idx = 0usize;

    let sym = s.money_fmt();
    for r in saved {
        idx += 1;
        let cat = category_name(&s.data, r.category);
        let key = r.key.clone();
        let line = row()
            .key(format!("import/rules/saved-{}", r.key))
            .w_full()
            .min_h(50.0)
            .gap(8.0)
            .items_center()
            .child(badges::bill(k, &cat, &r.payee).disc(24.0))
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .child(text(super::mapping_view::mask_if_amount(&r.payee, sym)).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                    .child(text(format!("Saved in {book}")).font(k.ty.small).color(k.c.text_muted).single_line()),
            )
            .child(text(cat).font(k.ty.ui).color(k.c.text_base).single_line())
            .child(
                buttons::build_danger(
                    buttons::row_danger("Remove").on_press(move |s: &mut App, _: &mut Tx| {
                        let _ = s.delete_merchant_rule(&key);
                    }),
                    k,
                )
                .key(format!("import/rules/remove-saved-{}", r.key)),
            );
        rows = rows.child(theme::row_rule(k, line, idx == total));
    }

    for r in pending {
        idx += 1;
        let cat = category_name(&s.data, r.category);
        let key = r.key.clone();
        let line = row()
            .key(format!("import/rules/pending-{}", r.key))
            .w_full()
            .min_h(50.0)
            .gap(8.0)
            .items_center()
            .child(badges::bill(k, &cat, &r.payee).disc(24.0))
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .child(text(super::mapping_view::mask_if_amount(&r.payee, sym)).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                    .child(text("After posting").font(k.ty.small).color(k.c.text_accent).single_line()),
            )
            .child(text(cat).font(k.ty.ui).color(k.c.text_base).single_line())
            .child(
                buttons::build_danger(
                    buttons::row_danger("Remove").on_press(move |s: &mut App, _: &mut Tx| {
                        s.import.detail_remember = None;
                        s.run_import_step(ReviewAction::RemovePendingRule { key: key.clone() });
                    }),
                    k,
                )
                .key(format!("import/rules/remove-pending-{}", r.key)),
            );
        rows = rows.child(theme::row_rule(k, line, idx == total));
    }

    let mut body = col()
        .w_full()
        .gap(12.0)
        .child(
            text("When a description matches, Money uses this category for the bill or refund.")
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .wrap(),
        );
    if total == 0 {
        body = body.child(
            text(format!(
                "No merchant rules in {book} yet. Tick \u{201c}Remember in {book}\u{201d} while reviewing a purchase to save its category for next time."
            ))
            .font(k.ty.ui)
            .color(k.c.text_muted)
            .wrap()
            .py(12.0),
        );
    } else {
        body = body.child(rows).child(
            text(format!(
                "Choose \u{201c}Remember in {book}\u{201d} when you review a purchase to save its category for next time."
            ))
            .font(k.ty.small)
            .color(k.c.text_muted)
            .wrap(),
        );
    }

    let footer = row()
        .w_full()
        .justify_end()
        .child(
            buttons::primary("Done")
                .on_press(|s: &mut App, _: &mut Tx| s.import.rules_open = false)
                .build(k)
                .default_button()
                .key("import/rules/done"),
        );

    Dialog::new("import/rules", format!("Merchant rules in {book}"))
        .open(true)
        .width(500.0)
        .fit()
        .body_padded(true)
        .body_scrollable(true)
        .close_button(false)
        .child(body)
        .footer(footer)
        .on_close_tx(|s: &mut App, _: &mut Tx| s.import.rules_open = false)
        .build(k, layer);
}

/// Transfer / card payment inspection dialog showing both sides (design `d0e1f47f...png`).
fn pair_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(row_id) = s.import.pair_row else { return };
    let Some(draft) = s.data.import.draft.as_ref() else { return };
    let Some(r) = draft.row(row_id) else { return };
    let Some(p) = draft.parsed(r) else { return };

    let counterpart = match r.state {
        RowState::Skipped(SkipReason::Transfer { counterpart, .. }) => counterpart.and_then(|id| draft.row(id)),
        _ => None,
    };
    let mut sides = vec![r];
    if let Some(other) = counterpart {
        sides.push(other);
    }
    let sym = s.money_fmt();
    let last = sides.len().saturating_sub(1);
    let side_rows = sides.iter().enumerate().map(|(i, side)| {
        let sp = draft.parsed(side);
        let acct = account_label(s, side.source_account);
        let kind = s.data.source_account(side.source_account).map_or(SourceKind::CreditCard, |a| a.kind);
        let glyph = match kind {
            SourceKind::CreditCard => &icons::CARD,
            SourceKind::Checking => &icons::NET_WORTH,
            SourceKind::Savings => &icons::COINS,
        };
        let (desc, signed_text) = match sp {
            Some(sp) => {
                let sign = if sp.amount.is_positive() { "\u{2212}" } else { "+" };
                (super::mapping_view::mask_if_amount(&sp.display_description(), sym), sym.format_prefixed(sign, sp.amount.abs()))
            }
            None => (String::new(), String::new()),
        };
        let line = row()
            .w_full()
            .min_h(52.0)
            .gap(12.0)
            .items_center()
            .child(icon(glyph, 16.0).color(k.c.icon_muted).a11y_hidden())
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0)
                    .child(text(acct).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                    .child(text(desc).font(k.ty.small).color(k.c.text_muted).single_line().truncate()),
            )
            .child(text(signed_text).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base).single_line());
        theme::row_rule(k, line, i == last)
    });

    let body = col()
        .w_full()
        .gap(12.0)
        .children(crate::ui::privacy::dialog_notice(s, k, "import/pair"))
        .child(text(super::copy::why_text(s, draft, r, p)).font(k.ty.ui).color(k.c.text_muted).wrap())
        .child(col().w_full().children(side_rows))
        .child(
            text("This moves money between your accounts. Spending and income stay unchanged.")
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .wrap(),
        );

    let footer = row()
        .w_full()
        .justify_end()
        .child(
            buttons::primary("Done")
                .on_press(|s: &mut App, _: &mut Tx| s.import.pair_row = None)
                .build(k)
                .default_button()
                .key("import/pair/done"),
        );

    Dialog::new("import/pair", super::mapping_view::mask_if_amount(draft.display_payee(r), sym))
        .open(true)
        .width(480.0)
        .fit()
        .body_padded(true)
        .close_button(false)
        .child(body)
        .footer(footer)
        .on_close_tx(|s: &mut App, _: &mut Tx| s.import.pair_row = None)
        .build(k, layer);
}

/// Row errors dialog showing every unreadable row with file, line, column and reason.
fn errors_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.import.errors_open {
        return;
    }
    let row_count = s.data.import.draft.as_ref().map_or(0, |d| d.row_error_count());
    let errs = s.data.import.draft.as_ref().map_or_else(Vec::new, |d| d.row_errors());
    let sym = s.money_fmt();
    let last = errs.len().saturating_sub(1);
    let rows = errs.iter().enumerate().map(|(i, err)| {
        let field = super::mapping_view::mask_if_amount(&err.field, sym);
        let line = row()
            .key(format!("import/errors/row-{i}"))
            .w_full()
            .py(8.0)
            .gap(8.0)
            .items_start()
            .child(
                col()
                    .w(170.0)
                    .child(text(err.file.clone()).font(k.ty.small_medium).color(k.c.text_base).single_line().truncate())
                    .child(text(format!("Line {} \u{b7} {field}", err.line)).font(k.ty.small).color(k.c.text_muted).single_line().truncate()),
            )
            .child(text(err.reason.clone()).font(k.ty.small).color(k.c.text_base).wrap().grow(1.0).w(0.0));
        theme::row_rule(k, line, i == last)
    });

    let body = col()
        .w_full()
        .gap(8.0)
        .child(
            text("These rows couldn\u{2019}t be read and were left out of the import. Fix them in the CSV file if you want to import them.")
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .wrap(),
        )
        .child(col().w_full().children(rows));

    let footer = row()
        .w_full()
        .justify_end()
        .child(
            buttons::primary("Done")
                .on_press(|s: &mut App, _: &mut Tx| s.import.errors_open = false)
                .build(k)
                .default_button()
                .key("import/errors/done"),
        );

    Dialog::new("import/errors", format!("{} couldn\u{2019}t be read", plural(row_count, "row")))
        .open(true)
        .width(560.0)
        .fit()
        .body_padded(true)
        .body_scrollable(true)
        .close_button(false)
        .child(body)
        .footer(footer)
        .on_close_tx(|s: &mut App, _: &mut Tx| s.import.errors_open = false)
        .build(k, layer);
}

/// "Draft saved in {book}" confirmation (design `b7d76223...png`).
fn draft_saved_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.import.draft_saved {
        return;
    }
    let Some(draft) = s.data.import.draft.as_ref() else { return };
    let counts = draft.counts(None);
    let book = s.book_name();
    let body = col()
        .w_full()
        .py(16.0)
        .gap(12.0)
        .items_center()
        .child(
            row()
                .size(48.0, 48.0)
                .center()
                .radius(24.0)
                .fill(k.c.info.bg)
                .a11y_hidden()
                .child(icon(&icons::FOLDER, 24.0).color(k.c.text_accent)),
        )
        .child(text(format!("Draft saved in {book}")).font(theme::DIALOG_TITLE).color(k.c.text_base).role("heading"))
        .child(
            text(format!(
                "{} \u{b7} {} to review\nDrafts stay out of your totals.",
                plural(counts.all, "transaction"),
                counts.to_review
            ))
            .font(k.ty.ui)
            .color(k.c.text_muted)
            .align(Align::Center)
            .wrap(),
        )
        .child(
            row()
                .pt(4.0)
                .gap(8.0)
                .items_center()
                .flex_wrap()
                .child(
                    buttons::build_danger(
                        buttons::form_danger("Discard draft").on_press(|s: &mut App, _: &mut Tx| {
                            s.import.draft_saved = false;
                            s.import.discard_confirm = true;
                        }),
                        k,
                    )
                    .key("import/draft-saved/discard"),
                )
                .child(
                    buttons::secondary(if s.review_waits() { "Back to monthly review" } else { "Back to Expenses" })
                        .on_press(switching(|s: &mut App, tx: &mut Tx| {
                            s.import.draft_saved = false;
                            if s.review_waits() { s.return_to_review(tx) } else { s.leave_import_draft() }
                        }))
                        .build(k)
                        .key("import/draft-saved/expenses"),
                )
                .child(
                    buttons::primary("Resume review")
                        .on_press(|s: &mut App, _: &mut Tx| s.import.draft_saved = false)
                        .build(k)
                        .default_button()
                        .key("import/draft-saved/resume"),
                ),
        );

    Dialog::new("import/draft-saved", format!("Draft saved in {book}"))
        .open(true)
        .width(480.0)
        .fit()
        .header(false)
        .body_padded(true)
        .close_button(false)
        .child(body)
        .on_close_tx(|s: &mut App, _: &mut Tx| s.import.draft_saved = false)
        .build(k, layer);
}

/// Confirmed destructive action for "Discard draft".
fn discard_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.import.discard_confirm {
        return;
    }
    let book = s.book_name();
    ConfirmDialog::new(
        "import/discard",
        "Discard this draft?",
        format!("This removes the saved import draft and its review decisions from {book}. Nothing has been posted."),
    )
    .open(true)
    .cancel_is_default()
    .confirm(
        "Discard draft",
        switching(|s: &mut App, _: &mut Tx| {
            s.import.discard_confirm = false;
            s.import.picker = None;
            s.import.mapping = None;
            s.import.post_dialog = None;
            let _ = s.discard_import_draft();
        }),
    )
    .on_cancel(|s: &mut App, _: &mut Tx| s.import.discard_confirm = false)
    .build(k, layer);
}
