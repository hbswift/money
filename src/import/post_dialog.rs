//! "Post to {book}?" final confirmation dialog (design `14167cf8...png`).
//!
//! Shows exact bill, refund, spending change, income, skipped, and merchant-rule counts and
//! totals, names any Saved vs grew typed/saved amounts that linked bills will replace, lists
//! any scheduled payments that will be recorded, notes unread rows if any, and applies the batch
//! atomically on confirmation.

use rune::{Align, Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit};

use super::copy::{account_label, date_range_words};
use crate::app::{App, Route};
use crate::expenses::category_name;
use crate::instant::switching;
use crate::model::Money;
use crate::model::book::plural;
use crate::model::csv_import::{ImportReview, PostResult, ReadyKind, RowBucket, RowState, SkipReason};
use crate::model::saved_links::LinkChange;
use crate::ui::{Banner, MoneyText, buttons, icons, theme};

impl App {
    /// Confirms posting from the Review and post dialog, passing the Saved vs grew link changes
    /// shown to the user so confirming agrees to them.
    pub fn confirm_post_import(&mut self, agreed_links: Vec<LinkChange>, tx: &mut Tx) {
        let unread = self.data.import.draft.as_ref().map_or(0, |d| d.row_error_count());
        match self.post_import_draft(&agreed_links) {
            Ok(PostResult::Posted(_)) => {
                self.import.post_dialog = None;
                self.import.last_post_unread = unread;
                self.route = Route::Expenses;
                self.expenses.view = crate::expenses::View::Spending;
                self.land_switch(tx);
            }
            Ok(PostResult::NeedsReview(_)) => {
                // Book changed before posting: return to review showing the flagged rows.
                self.import.post_dialog = None;
                self.import.filter.account = None;
                self.import.filter.bucket = Some(RowBucket::ToReview);
                self.sync_import_selection();
                self.land_switch(tx);
            }
            Ok(PostResult::NeedsLinkAgreement(_)) => {
                // Saved vs grew changed while dialog was open: keep dialog open so the new lines are shown.
                if let Some(d) = &mut self.import.post_dialog {
                    d.error = Some("Saved vs grew entries changed. Review the updated note above and confirm again.".into());
                }
            }
            Err(e) => {
                if let Some(d) = &mut self.import.post_dialog {
                    d.error = Some(e.to_string());
                }
            }
        }
    }
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(dlg) = &s.import.post_dialog else { return };
    let Some(draft) = s.data.import.draft.as_ref() else { return };

    let ctx = s.data.import_context(s.today);
    let preview = draft.posting_preview(&ctx);
    let links = s.import_link_changes();
    let book = s.book_name();
    let sym = s.symbol();

    let mut summary = format!("{} from {}", super::copy::entries_words(preview.entries), plural(draft.files.len(), "file"));
    let range = date_range_words(draft);
    if !range.is_empty() {
        summary.push_str(&format!(" \u{b7} {range}"));
    }
    let unread = draft.row_error_count();
    if unread > 0 {
        summary.push_str(&format!(" \u{b7} {} couldn\u{2019}t be read", plural(unread, "row")));
    }

    let charges: Vec<_> = draft
        .rows
        .iter()
        .filter(|r| matches!(r.state, RowState::Ready(ReadyKind::Bill { is_refund: false, .. })))
        .collect();
    let refunds: Vec<_> = draft
        .rows
        .iter()
        .filter(|r| matches!(r.state, RowState::Ready(ReadyKind::Bill { is_refund: true, .. })))
        .collect();
    let income: Vec<_> = draft
        .rows
        .iter()
        .filter(|r| matches!(r.state, RowState::Ready(ReadyKind::Income | ReadyKind::ScheduledIncome { .. })))
        .collect();
    let skipped: Vec<_> = draft.rows.iter().filter(|r| r.state.bucket() == RowBucket::Skipped).collect();

    let mut body = col()
        .w_full()
        .gap(4.0)
        .child(text(summary).font(k.ty.ui).color(k.c.text_muted).wrap().mb(6.0))
        .child(disclosure_rows(
            s,
            k,
            "import/post/bills",
            plural(preview.bills, "bill"),
            MoneyText::new(preview.bills_total, sym).style(k.ty.ui_medium).build(k),
            dlg.show_bills,
            |s| {
                if let Some(d) = &mut s.import.post_dialog {
                    d.show_bills = !d.show_bills;
                }
            },
            &charges,
            draft,
            false,
        ))
        .child(disclosure_rows(
            s,
            k,
            "import/post/refunds",
            plural(preview.refunds, "refund"),
            MoneyText::new(preview.refunds_total, sym).style(k.ty.ui_medium).build(k),
            dlg.show_refunds,
            |s| {
                if let Some(d) = &mut s.import.post_dialog {
                    d.show_refunds = !d.show_refunds;
                }
            },
            &refunds,
            draft,
            preview.refunds > 0,
        ))
        .child(
            row()
                .w_full()
                .py(12.0)
                .gap(10.0)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
                .child(text("Change in spending").font(theme::body(17.0, 580.0, 22.0)).color(k.c.text_base).grow(1.0))
                .child(MoneyText::new(preview.spending_added, sym).style(theme::body(17.0, 620.0, 22.0)).build(k)),
        )
        .child(disclosure_income(
            s,
            k,
            format!("Income \u{b7} {}", plural(preview.receipts, "receipt")),
            preview.income_added,
            dlg.show_income,
            &income,
            draft,
        ))
        .child(disclosure_skipped(s, k, &skipped, dlg.show_skipped, draft));

    if !preview.rules.is_empty() {
        body = body.child(disclosure_rules(s, k, &preview.rules, dlg.show_rules));
    }

    // Scheduled payments that posting will record (held schedule matches resolved as RecordBoth).
    let scheduled_notes: Vec<String> = draft
        .rows
        .iter()
        .filter_map(|r| match r.state {
            RowState::Ready(ReadyKind::ScheduledIncome { schedule, nominal }) => {
                let sc = s.data.income_schedule(schedule)?;
                let pm = sc.pending_matches.iter().find(|m| m.nominal == nominal)?;
                Some(format!("Records scheduled payment: {} \u{b7} {} \u{b7} {}.", pm.date.short(), pm.source, pm.amount.format(sym)))
            }
            RowState::Skipped(SkipReason::SettleHeldSchedule { schedule, nominal }) => {
                let sc = s.data.income_schedule(schedule)?;
                let pm = sc.pending_matches.iter().find(|m| m.nominal == nominal)?;
                Some(format!("Settles held schedule match: {} \u{b7} {} (already recorded).", pm.date.short(), pm.source))
            }
            _ => None,
        })
        .collect();
    if !scheduled_notes.is_empty() {
        body = body.child(
            Banner::Info
                .row(k, true)
                .key("import/post/scheduled")
                .mt(8.0)
                .child(icon(&icons::CALENDAR, 15.0).color(k.c.text_accent))
                .child(text(scheduled_notes.join(" ")).font(k.ty.small).color(k.c.text_base).wrap().grow(1.0).w(0.0)),
        );
    }

    // Saved vs grew amounts that linked debt bills will replace (worded via networth::link_question).
    if !links.is_empty() {
        let lines = crate::networth::link_question::lines(s, &links, false);
        body = body.child(
            Banner::Warning
                .row(k, true)
                .key("import/post/links")
                .mt(8.0)
                .items_start()
                .child(icon(&icons::WARNING, 15.0).color(k.c.warning.fg).mt(2.0))
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .gap(4.0)
                        .children(lines.into_iter().map(|l| text(l).font(k.ty.small).color(k.c.text_base).wrap())),
                ),
        );
    }

    if let Some(err) = &dlg.error {
        body = body.child(Banner::error_alert(k, err).key("import/post/error").mt(8.0));
    }

    body = body.child(
        text("Balance snapshots stay unchanged.")
            .font(k.ty.small)
            .color(k.c.text_muted)
            .mt(10.0),
    );

    let post_label = if preview.entries > 0 {
        format!("Post {}", super::copy::entries_words(preview.entries))
    } else {
        "Save decisions".to_owned()
    };
    let footer = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            Button::new("Back")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut App, _: &mut Tx| s.import.post_dialog = None)
                .build(k)
                .ml(buttons::BACK_END)
                .key("import/post/back"),
        )
        .child(el().grow(1.0))
        .child(
            buttons::secondary("Save draft")
                .on_press(|s: &mut App, _: &mut Tx| {
                    s.import.post_dialog = None;
                    s.import.draft_saved = true;
                })
                .build(k)
                .key("import/post/save-draft"),
        )
        .child(
            buttons::primary(post_label)
                .disabled(!preview.can_post())
                .on_press(switching(move |s: &mut App, tx: &mut Tx| {
                    s.confirm_post_import(links.clone(), tx);
                }))
                .build(k)
                .default_button()
                .key("import/post/confirm"),
        );

    Dialog::new("import/post", format!("Post to {book}?"))
        .open(true)
        .width(560.0)
        .fit()
        .body_padded(true)
        .body_scrollable(true)
        .close_button(false)
        .child(body)
        .footer(footer)
        .on_close_tx(|s: &mut App, _: &mut Tx| s.import.post_dialog = None)
        .build(k, layer);
}

#[allow(clippy::too_many_arguments)]
fn disclosure_rows(
    s: &App,
    k: &Kit,
    key: &str,
    label: String,
    total_el: El,
    open: bool,
    toggle: fn(&mut App),
    rows: &[&crate::model::csv_import::ReviewRow],
    draft: &ImportReview,
    loss_ink: bool,
) -> El {
    let ink = if loss_ink { HeadInk::Loss } else { HeadInk::Base };
    let head = disclosure_head(k, key, label, total_el, open, !rows.is_empty(), ink, toggle);
    if !open || rows.is_empty() {
        return head;
    }
    let sym = s.symbol();
    let list = rows.iter().filter_map(|r| {
        let p = draft.parsed(r)?;
        let cat = r.state.category().map(|c| category_name(&s.data, c)).unwrap_or_default();
        Some(
            row()
                .w_full()
                .py(6.0)
                .pl(18.0)
                .gap(8.0)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
                .child(
                    text(format!("{} \u{b7} {} \u{b7} {cat}", p.date.short(), draft.display_payee(r)))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .single_line()
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                )
                .child(MoneyText::new(p.amount, sym).style(k.ty.small_medium).build(k)),
        )
    });
    col().w_full().child(head).children(list)
}

fn disclosure_income(
    s: &App,
    k: &Kit,
    label: String,
    total: Money,
    open: bool,
    rows: &[&crate::model::csv_import::ReviewRow],
    draft: &ImportReview,
) -> El {
    let sym = s.symbol();
    let gain = !rows.is_empty();
    let total_el = text(total.format(sym))
        .font(theme::tabular(k.ty.ui_medium))
        .color(if gain { theme::gain(k) } else { k.c.text_base })
        .align(Align::End)
        .single_line();
    let ink = if gain { HeadInk::Gain } else { HeadInk::Base };
    let head = disclosure_head(k, "import/post/income", label, total_el, open, gain, ink, |s| {
        if let Some(d) = &mut s.import.post_dialog {
            d.show_income = !d.show_income;
        }
    });
    if !open || rows.is_empty() {
        return head;
    }
    let list = rows.iter().filter_map(|r| {
        let p = draft.parsed(r)?;
        Some(
            row()
                .w_full()
                .py(6.0)
                .pl(18.0)
                .gap(8.0)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
                .child(
                    text(format!("{} \u{b7} {}", p.date.short(), draft.display_payee(r)))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .single_line()
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                )
                .child(
                    text(format!("+{}", (-p.amount).format(sym)))
                        .font(theme::tabular(k.ty.small_medium))
                        .color(theme::gain(k))
                        .single_line(),
                ),
        )
    });
    col().w_full().child(head).children(list)
}

fn disclosure_skipped(
    s: &App,
    k: &Kit,
    rows: &[&crate::model::csv_import::ReviewRow],
    open: bool,
    draft: &ImportReview,
) -> El {
    let label = format!("{} skipped", rows.len());
    let head = disclosure_head(k, "import/post/skipped", label, el(), open, !rows.is_empty(), HeadInk::Muted, |s| {
        if let Some(d) = &mut s.import.post_dialog {
            d.show_skipped = !d.show_skipped;
        }
    });
    if !open || rows.is_empty() {
        return head;
    }
    let list = rows.iter().map(|r| {
        row()
            .w_full()
            .py(6.0)
            .pl(18.0)
            .gap(8.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(
                text(format!("{} \u{b7} {}", draft.display_payee(r), account_label(s, r.source_account)))
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .single_line()
                    .truncate()
                    .grow(1.0)
                    .w(0.0),
            )
            .child(text(r.state.label()).font(k.ty.small).color(k.c.text_muted).single_line())
    });
    col().w_full().child(head).children(list)
}

fn disclosure_rules(
    s: &App,
    k: &Kit,
    rules: &[crate::model::csv_import::MerchantRule],
    open: bool,
) -> El {
    let label = format!("{} to save in {}", plural(rules.len(), "merchant rule"), s.book_name());
    let head = disclosure_head(k, "import/post/rules", label, el(), open, true, HeadInk::Muted, |s| {
        if let Some(d) = &mut s.import.post_dialog {
            d.show_rules = !d.show_rules;
        }
    });
    if !open {
        return head;
    }
    let list = rules.iter().map(|r| {
        row()
            .w_full()
            .py(6.0)
            .pl(18.0)
            .gap(8.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(text(r.payee.clone()).font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0))
            .child(text(category_name(&s.data, r.category)).font(k.ty.small).color(k.c.text_base).single_line())
    });
    col().w_full().child(head).children(list)
}

#[derive(Clone, Copy)]
enum HeadInk {
    Base,
    Loss,
    Gain,
    Muted,
}

#[allow(clippy::too_many_arguments)]
fn disclosure_head(
    k: &Kit,
    key: &str,
    label: String,
    trail: El,
    open: bool,
    expandable: bool,
    ink_kind: HeadInk,
    toggle: fn(&mut App),
) -> El {
    let ink = match ink_kind {
        HeadInk::Base => k.c.text_base,
        HeadInk::Loss => theme::loss(k),
        HeadInk::Gain => theme::gain(k),
        HeadInk::Muted => k.c.text_muted,
    };
    if !expandable {
        return row()
            .w_full()
            .py(10.0)
            .gap(8.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(text(label).font(k.ty.ui).color(k.c.text_muted).grow(1.0))
            .child(trail);
    }
    let glyph = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let btn = row()
        .key(key.to_owned())
        .w_full()
        .py(10.0)
        .gap(6.0)
        .items_center()
        .cursor(Cursor::Pointer)
        .focusable(true)
        .press_on_return()
        .hover_fill(k.c.hover)
        .role("button")
        .expanded(open)
        .label(label.clone())
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .on_press(move |s: &mut App, _: &mut Tx| toggle(s))
        .child(icon(glyph, 12.0).color(ink).a11y_hidden())
        .child(text(label).font(k.ty.ui).color(ink).grow(1.0))
        .child(trail);
    k.focus_ring(crate::ui::describe_row(btn), 2.0, 1.0)
}
