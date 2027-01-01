//! Single-row detail card (Transactions view) and shared row action controls (also used in
//! expanded Merchants groups).

use rune::{El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, Checkbox, ControlSize, IconButton, IconButtonVariant, Kit, Select,
    SelectOption,
};

use super::copy::{account_label, default_category_for_row, row_badge, why_text};
use super::detail_actions::{bill_candidates_list, debt_row, income_candidates_list, skipped_actions};
use crate::app::App;
use crate::expenses::category_name;
use crate::model::CategoryId;
use crate::model::csv_import::{
    DebtDecision, ImportReview, ImportRowId, ParsedRow, ReadyKind, ReviewAction, ReviewReason,
    ReviewRow, RowBucket, RowState, SourceKind,
};
use crate::ui::{buttons, icons, theme};

/// Shared label column width for Category, Pays debt, and Tags inside detail cards.
pub const DETAIL_LABEL_W: f32 = 72.0;

/// Detail card pinned beneath (or beside on wide windows) the Transactions table for the selected
/// row (design `971536ec...png`). Header and actions stay pinned while only the fields scroll on
/// short windows, so buttons are never clipped in half.
pub fn card(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    r: &ReviewRow,
    compact: bool,
    side_panel: bool,
) -> El {
    let Some(parsed) = draft.parsed(r) else { return el() };
    let id = r.id;
    let sym = s.money_fmt();
    let payee = super::mapping_view::mask_if_amount(draft.display_payee(r), sym);
    let desc = super::mapping_view::mask_if_amount(&parsed.display_description(), sym);
    let acct = account_label(s, r.source_account);
    let badge = row_badge(s, k, draft, r).disc(32.0);

    let mut head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(badge)
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .child(text(payee).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(
                    text(format!("{desc} \u{b7} {acct}"))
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
            .on_press(|s: &mut App, _: &mut Tx| s.close_import_detail())
            .build(k)
            .key("import/detail/close"),
    );

    let matching = draft.matching_merchant_rows(r.id, &s.import.filter);
    let fields = detail_fields(s, k, layer, draft, r, parsed, &matching, false);
    let actions = actions_bar(s, k, draft, r, parsed, matching.len(), false).key("import/detail/actions");

    let fields_slot = if compact {
        fields.max_h(92.0).scroll(ScrollSpec::default())
    } else if side_panel {
        fields.max_h(640.0).scroll(ScrollSpec::default())
    } else {
        fields
    };

    col()
        .key("import/detail")
        .w_full()
        .px(if compact { 12.0 } else { 16.0 })
        .py(if compact { 8.0 } else { 12.0 })
        .gap(if compact { 8.0 } else { 12.0 })
        .radius(12.0)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_weak)
        .child(head)
        .child(fields_slot)
        .child(actions)
}

/// Shared fields and action buttons for one row inside an expanded Merchants group card.
pub fn detail_body(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    r: &ReviewRow,
    parsed: &ParsedRow,
    fields_max_h: Option<f32>,
) -> El {
    let matching = draft.matching_merchant_rows(r.id, &s.import.filter);
    let fields = detail_fields(s, k, layer, draft, r, parsed, &matching, true);
    let fields = match fields_max_h {
        Some(h) => fields.max_h(h).scroll(ScrollSpec::default()),
        None => fields,
    };
    col()
        .key("import/detail/body")
        .w_full()
        .gap(if fields_max_h.is_some() { 8.0 } else { 12.0 })
        .child(fields)
        .child(actions_bar(s, k, draft, r, parsed, matching.len(), true).key("import/detail/actions"))
}

#[allow(clippy::too_many_arguments)]
fn detail_fields(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    r: &ReviewRow,
    parsed: &ParsedRow,
    matching: &[ImportRowId],
    in_merchant_group: bool,
) -> El {
    let sym = s.money_fmt();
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
        .key("import/detail/fields")
        .w_full()
        .gap(8.0)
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
    let show_category = matches!(
        r.state,
        RowState::Ready(ReadyKind::Bill { .. })
            | RowState::ToReview {
                reason: ReviewReason::NeedsCategory { .. }
                    | ReviewReason::ConflictingHistory { .. }
                    | ReviewReason::UnclearTransfer,
                ..
            }
    );
    if show_category {
        body = body.child(category_row(s, k, layer, draft, r).key("import/detail/cat-row"));
    }
    if r.state.bucket() != RowBucket::Skipped && !is_compare {
        // Pays debt applies to checking/savings rows, rows with a suggested debt, or any row
        // carrying an explicit debt decision (even if deleted or archived, so it can be cleared).
        let has_debt_decision = matches!(r.decision.debt, Some(DebtDecision::Set(_)));
        let show_debt = r.allows_debt(parsed, kind)
            && (has_debt_decision
                || (!s.data.payable_debts().is_empty()
                    && (matches!(kind, SourceKind::Checking | SourceKind::Savings)
                        || r.debt.is_some())));
        if show_debt {
            body = body.child(debt_row(s, k, layer, r).key("import/detail/debt-row"));
        }
        if r.allows_tags(parsed, kind) {
            body = body.child(super::tags::row_field(s, k, layer, r.id).key("import/detail/tags-row"));
        }
    }
    body
}

fn category_row(s: &App, k: &Kit, layer: &mut Vec<El>, draft: &ImportReview, r: &ReviewRow) -> El {
    let controls_kit = theme::inset_controls(k);
    let mkey = draft.merchant_key(r);
    let chosen = chosen_category(s, r);
    let active_cats: Vec<SelectOption> = s
        .data
        .categories
        .iter()
        .filter(|c| !c.archived)
        .map(|c| SelectOption::new(c.id.0.to_string(), c.name.clone()))
        .collect();
    let cur = chosen.map(|c| c.0.to_string());
    let row_id = r.id;
    let cat_sel = Select::options("import/detail/category", &active_cats)
        .label("Category")
        .placeholder("Choose category")
        .current(cur.as_deref())
        .open_state(&s.import.detail_cat_menu, |s: &mut App| &mut s.import.detail_cat_menu)
        .on_choose(move |s: &mut App, val: &str, _: &mut Tx| {
            s.import.detail_cat_pick = val.parse::<u64>().ok().map(|n| (row_id, CategoryId(n)));
        })
        .build(&controls_kit, layer)
        .ml(-8.0);

    let remember_on = remember_checked(s, draft, r.id, &mkey);
    let mkey_toggle = mkey.clone();
    let remember_cb = Checkbox::new(remember_on)
        .label(format!("Remember in {}", s.book_name()))
        .on_toggle(move |s: &mut App| {
            let has_pending = s.data.import.draft.as_ref().is_some_and(|d| {
                d.pending_rules
                    .iter()
                    .any(|r| crate::model::payees::key(&r.key) == mkey_toggle)
            });
            if has_pending {
                s.import.detail_remember = None;
                s.run_import_step(ReviewAction::RemovePendingRule { key: mkey_toggle.clone() });
            } else if s.import.detail_remember == Some(row_id) {
                s.import.detail_remember = None;
            } else {
                s.import.detail_remember = Some(row_id);
            }
        })
        .build(k)
        .key("import/detail/remember");

    row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(text("Category").font(k.ty.small).color(k.c.text_muted).w(DETAIL_LABEL_W))
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(12.0)
                .items_center()
                .flex_wrap()
                .child(cat_sel)
                .child(remember_cb),
        )
}

#[allow(clippy::too_many_arguments)]
fn actions_bar(
    s: &App,
    k: &Kit,
    draft: &ImportReview,
    r: &ReviewRow,
    parsed: &ParsedRow,
    matching_count: usize,
    in_merchant_group: bool,
) -> El {
    let id = r.id;
    let controls_kit = theme::inset_controls(k);

    match &r.state {
        RowState::ToReview { reason: ReviewReason::PossibleDuplicate { candidates }, .. } => {
            let mut bar = row()
                .w_full()
                .gap(8.0)
                .items_center()
                .flex_wrap()
                .child(text("Same bill?").font(k.ty.ui_medium).color(k.c.warning.fg))
                .child(el().grow(1.0));
            if in_merchant_group {
                bar = bar.child(
                    Button::new("Skip")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Small)
                        .on_press(move |s: &mut App, _: &mut Tx| {
                            s.run_import_step(ReviewAction::Skip { rows: vec![id] });
                        })
                        .build(k)
                        .key("import/detail/skip-dup"),
                );
            }
            bar = bar.child(
                buttons::secondary("Add separately")
                    .on_press(move |s: &mut App, _: &mut Tx| {
                        s.run_import_step(ReviewAction::AddSeparately { row: id });
                    })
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
                    Button::new("Skip")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Small)
                        .on_press(move |s: &mut App, _: &mut Tx| {
                            s.run_import_step(ReviewAction::Skip { rows: vec![id] });
                        })
                        .build(k)
                        .key("import/detail/skip-dep"),
                );
            }
            let label = if matches.is_empty() { "Confirm income" } else { "Add separately" };
            let btn = if matches.is_empty() { buttons::primary(label) } else { buttons::secondary(label) };
            bar.child(
                buttons::secondary("Add as refund")
                    .on_press(move |s: &mut App, _: &mut Tx| {
                        s.run_import_step(ReviewAction::AddSkippedAsBill { row: id, category: None });
                    })
                    .build(&controls_kit)
                    .key("import/detail/add-refund"),
            )
            .child(
                btn.on_press(move |s: &mut App, _: &mut Tx| {
                    s.run_import_step(ReviewAction::ConfirmIncome { row: id });
                })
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
                        .on_press(move |s: &mut App, _: &mut Tx| {
                            s.run_import_step(ReviewAction::Restore { row: id });
                        })
                        .build(&controls_kit)
                        .key("import/detail/undo-income"),
                )
        }
        RowState::Skipped(reason) => skipped_actions(s, &controls_kit, r, parsed, reason),
        RowState::ToReview { .. } | RowState::Ready(ReadyKind::Bill { .. }) => {
            category_buttons(s, k, &controls_kit, draft, r, parsed, matching_count, in_merchant_group)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn category_buttons(
    s: &App,
    k: &Kit,
    controls_kit: &Kit,
    draft: &ImportReview,
    r: &ReviewRow,
    parsed: &ParsedRow,
    matching_count: usize,
    in_merchant_group: bool,
) -> El {
    let id = r.id;
    let mkey = draft.merchant_key(r);
    let chosen = chosen_category(s, r);
    let kind = s.data.source_account(r.source_account).map_or(SourceKind::CreditCard, |a| a.kind);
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
    let rem = remember_checked(s, draft, id, &mkey);
    if matching_count > 1 {
        btns = btns
            .child(
                buttons::secondary("Just this one")
                    .disabled(chosen.is_none())
                    .on_press(move |s: &mut App, _: &mut Tx| {
                        if let Some(cat) = chosen {
                            s.run_import_step(ReviewAction::SetCategory { row: id, category: cat, remember_rule: rem });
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
                        s.run_import_step(ReviewAction::SetCategory { row: id, category: cat, remember_rule: rem });
                    }
                })
                .build(k)
                .key("import/detail/apply"),
        );
    }

    let undo = r.has_undoable_choice(parsed, kind).then(|| {
        buttons::section_action("Undo")
            .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::Restore { row: id }))
            .build(controls_kit)
            .key("import/detail/undo")
    });
    row().w_full().gap(8.0).items_center().flex_wrap().children(undo).child(el().grow(1.0)).child(btns)
}

fn remember_checked(s: &App, draft: &ImportReview, row_id: ImportRowId, mkey: &str) -> bool {
    !mkey.is_empty()
        && (s.import.detail_remember == Some(row_id)
            || draft.pending_rules.iter().any(|r| crate::model::payees::key(&r.key) == mkey))
}

fn chosen_category(s: &App, r: &ReviewRow) -> Option<CategoryId> {
    if let Some((rid, cat)) = s.import.detail_cat_pick
        && rid == r.id
    {
        Some(cat)
    } else {
        default_category_for_row(s, r)
    }
}
