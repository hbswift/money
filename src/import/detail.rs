//! Single-row detail card (Transactions view) and shared row action controls (also used in
//! expanded Merchants groups).

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, ControlSize, IconButton, IconButtonVariant, Kit, Select, SelectOption};

use super::copy::{account_label, default_category_for_row, row_badge, why_text};
use super::detail_actions::{bill_candidates_list, debt_row, income_candidates_list, skipped_actions};
use crate::app::App;
use crate::expenses::category_name;
use crate::model::CategoryId;
use crate::model::csv_import::{
    ImportReview, ImportRowId, ParsedRow, ReadyKind, ReviewAction, ReviewReason, ReviewRow,
    RowBucket, RowState, SourceKind,
};
use crate::ui::{buttons, icons, theme};

/// Detail card pinned beneath (or beside on wide windows) the Transactions table for the selected
/// row (design `971536ec...png`).
pub fn card(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    r: &ReviewRow,
    compact: bool,
    stacked_actions: bool,
) -> El {
    let Some(parsed) = draft.parsed(r) else { return el() };
    let id = r.id;
    let payee = draft.display_payee(r);
    let acct = account_label(s, r.source_account);
    let badge = row_badge(s, k, draft, r).disc(if compact { 30.0 } else { 36.0 });

    let mut head = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(badge)
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .gap(1.0)
                .child(text(payee.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(
                    text(format!("{} \u{b7} {acct}", parsed.original_description))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .single_line()
                        .truncate(),
                ),
        );
    if r.state.bucket() != RowBucket::Skipped {
        head = head.child(
            Button::new("Skip")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::Skip { rows: vec![id] }))
                .build(k)
                .key("import/detail/skip"),
        );
    }
    head = head.child(
        IconButton::new(&icons::CLOSE_SMALL)
            .variant(IconButtonVariant::GhostMuted)
            .label("Close details")
            .on_press(|s: &mut App, _: &mut Tx| s.import.detail_open = false)
            .build(k)
            .key("import/detail/close"),
    );

    col()
        .key("import/detail")
        .w_full()
        .px(if compact { 14.0 } else { 16.0 })
        .py(if compact { 10.0 } else { 14.0 })
        .gap(if compact { 6.0 } else { 10.0 })
        .radius(14.0)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_weak)
        .child(head)
        .child(detail_body_inner(s, k, layer, draft, r, parsed, false, compact, stacked_actions))
}

/// Shared explanation, candidates, Pays debt, Tags, and action buttons for one row.
pub fn detail_body(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    r: &ReviewRow,
    parsed: &ParsedRow,
    in_merchant_group: bool,
) -> El {
    detail_body_inner(s, k, layer, draft, r, parsed, in_merchant_group, false, false)
}

#[allow(clippy::too_many_arguments)]
fn detail_body_inner(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    r: &ReviewRow,
    parsed: &ParsedRow,
    in_merchant_group: bool,
    compact: bool,
    stacked_actions: bool,
) -> El {
    let sym = s.symbol();
    let matching = draft.matching_merchant_rows(r.id, &s.import.filter);
    let mut explanation = why_text(s, draft, r, parsed);
    if matching.len() > 1 {
        if in_merchant_group {
            let cat = chosen_category(s, r).map(|c| category_name(&s.data, c)).unwrap_or_else(|| "this category".into());
            explanation.push_str(&format!(
                " {} matching rows in view \u{2014} apply {cat} to all {}.",
                matching.len(),
                matching.len()
            ));
        } else {
            let others: Vec<String> = matching
                .iter()
                .filter(|&&oid| oid != r.id)
                .filter_map(|&oid| {
                    let o = draft.row(oid)?;
                    let op = draft.parsed(o)?;
                    Some(format!("{} on {} \u{b7} {}", op.amount.format(sym), op.date.short(), account_label(s, o.source_account)))
                })
                .take(2)
                .collect();
            if !others.is_empty() {
                explanation.push_str(&format!(" Also matches {}.", others.join("; ")));
            }
        }
    }

    let mut body = col()
        .key("import/detail/body")
        .w_full()
        .gap(if compact { 6.0 } else { 10.0 })
        .child(text(explanation).key("import/detail/why").font(k.ty.small).color(k.c.text_muted).wrap());

    if let RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } = &r.state
        && candidates.len() > 1
    {
        body = body.child(bill_candidates_list(s, k, r.id, candidates).key("import/detail/bill-cands"));
    }
    if let RowState::ToReview { reason: ReviewReason::Deposit { matches }, .. } = &r.state
        && !matches.is_empty()
    {
        body = body.child(income_candidates_list(s, k, r.id, matches).key("import/detail/inc-cands"));
    }

    let kind = s.data.source_account(r.source_account).map_or(SourceKind::CreditCard, |a| a.kind);
    let is_compare = matches!(
        r.state,
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { .. }, .. }
    );
    if r.state.bucket() != RowBucket::Skipped && !is_compare {
        let show_debt = r.allows_debt(parsed, kind) && !s.data.payable_debts().is_empty();
        let show_tags = r.allows_tags(parsed, kind);
        if compact && show_debt && show_tags {
            body = body.child(
                row()
                    .key("import/detail/meta-row")
                    .w_full()
                    .gap(16.0)
                    .items_center()
                    .child(debt_row(s, k, layer, r).key("import/detail/debt-row"))
                    .child(
                        super::tags::row_field(s, k, layer, r.id)
                            .key("import/detail/tags-row")
                            .w(0.0)
                            .grow(1.0)
                            .min_w(160.0),
                    ),
            );
        } else {
            if show_debt {
                body = body.child(debt_row(s, k, layer, r).key("import/detail/debt-row"));
            }
            if show_tags {
                body = body.child(super::tags::row_field(s, k, layer, r.id).key("import/detail/tags-row"));
            }
        }
    }

    body.child(
        actions_bar(s, k, layer, draft, r, parsed, matching.len(), in_merchant_group, stacked_actions)
            .key("import/detail/actions"),
    )
}

#[allow(clippy::too_many_arguments)]
fn actions_bar(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    r: &ReviewRow,
    parsed: &ParsedRow,
    matching_count: usize,
    in_merchant_group: bool,
    stacked_actions: bool,
) -> El {
    let id = r.id;
    let controls_kit = theme::inset_controls(k);

    match &r.state {
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } => {
            let mut bar = row().w_full().gap(8.0).items_center().flex_wrap()
                .child(text("Same bill?").font(k.ty.ui_medium).color(theme::amber(k)))
                .child(el().grow(1.0));
            if in_merchant_group {
                bar = bar.child(
                    Button::new("Skip").variant(ButtonVariant::Ghost).control_size(ControlSize::Small)
                        .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::Skip { rows: vec![id] }))
                        .build(k).key("import/detail/skip-dup"),
                );
            }
            bar = bar.child(
                buttons::secondary("Add separately")
                    .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::AddSeparately { row: id }))
                    .build(&controls_kit)
                    .key("import/detail/add-separately"),
            );
            if candidates.len() == 1 {
                let bid = candidates[0].bill;
                bar = bar.child(
                    buttons::primary("Use existing")
                        .on_press(move |s: &mut App, _: &mut Tx| {
                            s.run_import_step(ReviewAction::UseExistingBill { row: id, bill: bid });
                        })
                        .build(k)
                        .key("import/detail/use-existing"),
                );
            }
            bar
        }
        RowState::ToReview { reason: ReviewReason::Deposit { matches }, .. } => {
            let mut bar = row().w_full().gap(8.0).items_center().flex_wrap().child(el().grow(1.0));
            if in_merchant_group {
                bar = bar.child(
                    Button::new("Skip").variant(ButtonVariant::Ghost).control_size(ControlSize::Small)
                        .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::Skip { rows: vec![id] }))
                        .build(k).key("import/detail/skip-dep"),
                );
            }
            let label = if matches.is_empty() { "Confirm income" } else { "Add separately" };
            let btn = if matches.is_empty() { buttons::primary(label) } else { buttons::secondary(label) };
            bar.child(
                btn.on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::ConfirmIncome { row: id }))
                    .build(&controls_kit)
                    .key("import/detail/confirm-income"),
            )
        }
        RowState::Ready(ReadyKind::Income | ReadyKind::ScheduledIncome { .. }) => {
            let msg = if matches!(r.state, RowState::Ready(ReadyKind::ScheduledIncome { .. })) {
                "Will record scheduled payment"
            } else {
                "Confirmed as income"
            };
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(text(msg).font(k.ty.ui_medium).color(theme::gain(k)))
                .child(el().grow(1.0))
                .child(
                    buttons::section_action("Undo")
                        .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::Restore { row: id }))
                        .build(&controls_kit)
                        .key("import/detail/undo-income"),
                )
        }
        RowState::Skipped(reason) => skipped_actions(s, &controls_kit, r, parsed, reason),
        RowState::ToReview { .. } | RowState::Ready(ReadyKind::Bill { .. }) => category_actions(
            s,
            k,
            &controls_kit,
            layer,
            draft,
            r,
            matching_count,
            in_merchant_group,
            stacked_actions,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn category_actions(
    s: &App,
    k: &Kit,
    controls_kit: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    r: &ReviewRow,
    matching_count: usize,
    in_merchant_group: bool,
    stacked_actions: bool,
) -> El {
    let id = r.id;
    let mkey = draft.merchant_key(r);
    let chosen = chosen_category(s, r);
    let active_cats: Vec<SelectOption> = s
        .data
        .categories
        .iter()
        .filter(|c| !c.archived)
        .map(|c| SelectOption::new(c.id.0.to_string(), c.name.clone()))
        .collect();
    let cur = chosen.map(|c| c.0.to_string()).unwrap_or_default();
    let cat_sel = Select::options("import/detail/category", &active_cats)
        .label("Category")
        .current(Some(&cur))
        .open_state(&s.import.detail_cat_menu, |s: &mut App| &mut s.import.detail_cat_menu)
        .on_choose(|s: &mut App, val: &str, _: &mut Tx| {
            s.import.detail_cat = val.parse::<u64>().ok().map(CategoryId);
        })
        .build(controls_kit, layer);

    let remember_on = s.import.remember_keys.contains(&mkey);
    let mkey_toggle = mkey.clone();
    let remember_cb = Checkbox::new(remember_on)
        .label(format!("Remember in {}", s.book_name()))
        .on_toggle(move |s: &mut App| {
            if !s.import.remember_keys.remove(&mkey_toggle) {
                s.import.remember_keys.insert(mkey_toggle.clone());
            }
        })
        .build(k)
        .key("import/detail/remember");

    let mut btns = row().gap(8.0).items_center().flex_wrap();
    if in_merchant_group && matching_count <= 1 && r.state.bucket() != RowBucket::Skipped {
        btns = btns.child(
            Button::new("Skip")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::Skip { rows: vec![id] }))
                .build(k)
                .key("import/detail/skip-group"),
        );
    }

    let is_ready = matches!(r.state, RowState::Ready(ReadyKind::Bill { .. }));
    if matching_count > 1 {
        btns = btns
            .child(
                buttons::secondary("Just this one")
                    .disabled(chosen.is_none())
                    .on_press(move |s: &mut App, _: &mut Tx| {
                        if let Some(cat) = chosen {
                            let rem = s.import.remember_keys.contains(&mkey);
                            s.run_import_step(ReviewAction::SetCategory {
                                row: id,
                                category: cat,
                                remember_rule: rem,
                            });
                        }
                    })
                    .build(controls_kit)
                    .key("import/detail/just-this-one"),
            )
            .child(
                buttons::primary(format!("Apply to {matching_count} in view"))
                    .disabled(chosen.is_none())
                    .on_press(move |s: &mut App, _: &mut Tx| {
                        if let Some(cat) = chosen {
                            let filter = s.import.filter;
                            let rem = s.import.remember_keys.contains(&draft_key(s, id));
                            s.run_import_step(ReviewAction::ApplyCategoryToMerchant {
                                row: id,
                                category: cat,
                                filter,
                                remember_rule: rem,
                            });
                        }
                    })
                    .build(k)
                    .key("import/detail/apply-all"),
            );
    } else {
        let label = if is_ready { "Save changes" } else { "Apply" };
        btns = btns.child(
            buttons::primary(label)
                .disabled(chosen.is_none())
                .on_press(move |s: &mut App, _: &mut Tx| {
                    if let Some(cat) = chosen {
                        let rem = s.import.remember_keys.contains(&mkey);
                        s.run_import_step(ReviewAction::SetCategory {
                            row: id,
                            category: cat,
                            remember_rule: rem,
                        });
                    }
                })
                .build(k)
                .key("import/detail/apply"),
        );
    }

    if stacked_actions {
        col()
            .w_full()
            .gap(10.0)
            .child(row().w_full().gap(10.0).items_center().flex_wrap().child(cat_sel).child(remember_cb))
            .child(row().w_full().child(el().grow(1.0)).child(btns))
    } else {
        row()
            .w_full()
            .gap(10.0)
            .items_center()
            .flex_wrap()
            .child(cat_sel)
            .child(remember_cb)
            .child(el().grow(1.0))
            .child(btns)
    }
}

fn chosen_category(s: &App, r: &ReviewRow) -> Option<CategoryId> {
    s.import.detail_cat.or_else(|| default_category_for_row(s, r))
}

fn draft_key(s: &App, id: ImportRowId) -> String {
    s.data
        .import
        .draft
        .as_ref()
        .and_then(|d| Some(d.merchant_key(d.row(id)?)))
        .unwrap_or_default()
}
