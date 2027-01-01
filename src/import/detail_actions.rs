//! Candidate comparison lists, Pays-debt picker, and skipped-row actions inside the row detail
//! panel.

use rune::{El, Tx, col, row, text};
use rune_kit::{Checkbox, Kit, Select, SelectOption};

use crate::app::App;
use crate::expenses::category_name;
use crate::model::{AccountId, CategoryId};
use crate::model::csv_import::{
    BillCandidate, DebtDecision, ImportReview, ImportRowId, IncomeCandidate, ParsedRow,
    ReviewAction, ReviewRow, SkipReason, SourceKind,
};
use crate::ui::{MoneyText, buttons, theme};

pub fn category_row(s: &App, k: &Kit, layer: &mut Vec<El>, draft: &ImportReview, r: &ReviewRow, parsed: &ParsedRow) -> El {
    let controls_kit = theme::inset_controls(k);
    let mkey = draft.merchant_key(r);
    let chosen = super::detail::chosen_category(s, r);
    let active_cats: Vec<SelectOption> = s
        .data
        .categories
        .iter()
        .filter(|c| !c.archived)
        .map(|c| SelectOption::new(c.id.0.to_string(), c.name.clone()))
        .collect();
    let can_split = active_cats.len() >= 2 && !r.is_income_row() && !parsed.amount.is_zero();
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
    let split_btn = can_split.then(|| {
        buttons::row_edit("Split")
            .on_press(move |s: &mut App, tx: &mut Tx| s.open_import_split(row_id, tx))
            .build(&controls_kit)
            .key("import/detail/split")
    });

    let remember_on = super::detail::remember_checked(s, draft, r.id, &mkey);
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
        .child(text("Category").font(k.ty.small).color(k.c.text_muted).w(super::detail::DETAIL_LABEL_W))
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(12.0)
                .items_center()
                .flex_wrap()
                .child(cat_sel)
                .children(split_btn)
                .child(remember_cb),
        )
}

pub fn bill_candidates_list(
    s: &App,
    k: &Kit,
    row_id: ImportRowId,
    candidates: &[BillCandidate],
) -> El {
    let sym = s.money_fmt();
    let rows = candidates.iter().map(|c| {
        let bid = c.bill;
        let cat_label = s
            .data
            .bill(bid)
            .map(|b| crate::expenses::bill_category_summary(&s.data, b))
            .unwrap_or_else(|| category_name(&s.data, c.category));
        let who = if c.payee.is_empty() { cat_label.clone() } else { c.payee.clone() };
        row()
            .key(format!("import/detail/bill-cand-{}", bid.0))
            .w_full()
            .gap(8.0)
            .py(4.0)
            .px(8.0)
            .items_center()
            .radius(8.0)
            .fill(theme::card_fill(k))
            .border(1.0, k.c.border_weak)
            .child(
                text(format!("{} \u{b7} {who} \u{b7} {cat_label}", c.date.short()))
                    .font(k.ty.small)
                    .color(k.c.text_base)
                    .single_line()
                    .truncate()
                    .grow(1.0)
                    .w(0.0),
            )
            .child(MoneyText::new(c.amount, sym).style(k.ty.small_medium).build(k))
            .child(
                buttons::section_action("Use existing")
                    .on_press(move |s: &mut App, _: &mut Tx| {
                        s.run_import_step(ReviewAction::UseExistingBill { row: row_id, bill: bid });
                    })
                    .build(k)
                    .key(format!("import/detail/use-bill-{}", bid.0)),
            )
    });
    col().w_full().gap(4.0).children(rows)
}

pub fn income_candidates_list(
    s: &App,
    k: &Kit,
    row_id: ImportRowId,
    matches: &[IncomeCandidate],
) -> El {
    let sym = s.money_fmt();
    let book = s.book_name();
    let rows = matches.iter().enumerate().map(|(idx, c)| {
        let (desc, btn_label, action) = match c {
            IncomeCandidate::Receipt { id, date, source, amount, scheduled } => {
                let kind = if *scheduled { "Scheduled receipt" } else { "Receipt" };
                (
                    format!("{kind} in {book} \u{b7} {} \u{b7} {source} \u{b7} {}", date.short(), amount.format(sym)),
                    "Use existing",
                    ReviewAction::UseExistingReceipt { row: row_id, receipt: *id },
                )
            }
            IncomeCandidate::HeldScheduleMatch { schedule, nominal, date, source, amount } => (
                format!("Held schedule match \u{b7} {} \u{b7} {source} \u{b7} {}", date.short(), amount.format(sym)),
                "Use scheduled",
                ReviewAction::UseScheduledIncome { row: row_id, schedule: *schedule, nominal: *nominal },
            ),
            IncomeCandidate::UpcomingSchedule { schedule, nominal, date, source, amount } => (
                format!("Upcoming scheduled payment \u{b7} {} \u{b7} {source} \u{b7} {} \u{2014} leave to schedule so it counts once", date.short(), amount.format(sym)),
                "Use existing",
                ReviewAction::UseScheduledIncome { row: row_id, schedule: *schedule, nominal: *nominal },
            ),
        };
        row()
            .key(format!("import/detail/inc-cand-{idx}"))
            .w_full()
            .gap(8.0)
            .py(4.0)
            .px(8.0)
            .items_center()
            .radius(8.0)
            .fill(theme::card_fill(k))
            .border(1.0, k.c.border_weak)
            .child(text(desc).font(k.ty.small).color(k.c.text_base).wrap().grow(1.0).w(0.0))
            .child(
                buttons::section_action(btn_label)
                    .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(action.clone()))
                    .build(k)
                    .key(format!("import/detail/use-inc-{idx}")),
            )
    });
    col().w_full().gap(4.0).children(rows)
}

pub fn debt_row(s: &App, k: &Kit, layer: &mut Vec<El>, r: &ReviewRow) -> El {
    let id = r.id;
    let mut opts = vec![SelectOption::new("", "None")];
    for a in s.data.payable_debts() {
        opts.push(SelectOption::new(a.id.0.to_string(), a.name.clone()));
    }
    let invalid_debt = match r.decision.debt {
        Some(DebtDecision::Set(aid)) if r.debt.is_none() => Some(aid),
        _ => None,
    };
    if let Some(aid) = invalid_debt {
        let label = match s.data.account(aid) {
            Some(a) => format!("{} (unavailable)", a.name),
            None => "Deleted account".to_owned(),
        };
        opts.push(SelectOption::new(aid.0.to_string(), label));
    }
    let cur = r
        .debt
        .map(|d| d.account.0.to_string())
        .or_else(|| invalid_debt.map(|a| a.0.to_string()))
        .unwrap_or_default();
    let controls_kit = theme::inset_controls(k);
    let sel = Select::options("import/detail/debt", &opts)
        .label("Pays debt")
        .current(Some(&cur))
        .open_state(&s.import.detail_debt_menu, |s: &mut App| &mut s.import.detail_debt_menu)
        .on_choose(move |s: &mut App, val: &str, _: &mut Tx| {
            let debt = val.parse::<u64>().ok().map(AccountId);
            s.run_import_step(ReviewAction::SetDebt { row: id, debt });
        })
        .build(&controls_kit, layer);

    let mut val = row().grow(1.0).min_w(0.0).gap(8.0).items_center().flex_wrap().child(sel.ml(-8.0));
    if r.debt.is_some_and(|d| d.suggested) {
        val = val.child(text("Suggested from past bills").font(k.ty.small).color(k.c.text_muted));
    }
    row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(text("Pays debt").font(k.ty.small).color(k.c.text_muted).w(super::detail::DETAIL_LABEL_W))
        .child(val)
}

pub fn skipped_actions(s: &App, k: &Kit, r: &ReviewRow, parsed: &ParsedRow, reason: &SkipReason) -> El {
    let id = r.id;
    let kind = s.data.source_account(r.source_account).map_or(SourceKind::CreditCard, |a| a.kind);
    let is_inflow = parsed.amount.is_negative() && matches!(kind, SourceKind::Checking | SourceKind::Savings);
    let mut bar = row().w_full().gap(8.0).items_center().flex_wrap();
    match reason {
        SkipReason::ZeroAmount => bar,
        SkipReason::Transfer { counterpart, .. } => {
            let label = if counterpart.is_some() { "Show both sides" } else { "Show transfer" };
            bar = bar.child(
                buttons::secondary(label)
                    .on_press(move |s: &mut App, _: &mut Tx| s.import.pair_row = Some(id))
                    .build(k)
                    .key("import/detail/show-pair"),
            );
            if is_inflow {
                bar = bar.child(
                    buttons::section_action("Add as refund")
                        .on_press(move |s: &mut App, _: &mut Tx| {
                            s.run_import_step(ReviewAction::AddSkippedAsBill { row: id, category: None });
                        })
                        .build(k)
                        .key("import/detail/add-transfer-refund"),
                );
            }
            let add_label = if is_inflow { "Add as income" } else { "Add as bill" };
            bar.child(
                buttons::section_action(add_label)
                    .on_press(move |s: &mut App, _: &mut Tx| {
                        let act = if is_inflow {
                            ReviewAction::AddSkippedAsIncome { row: id }
                        } else {
                            ReviewAction::AddSkippedAsBill { row: id, category: None }
                        };
                        s.run_import_step(act);
                    })
                    .build(k)
                    .key("import/detail/add-transfer"),
            )
        }
        SkipReason::UserSkipped => bar.child(
            buttons::secondary("Restore")
                .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::Restore { row: id }))
                .build(k)
                .key("import/detail/restore"),
        ),
        SkipReason::MatchedExistingBill(_)
        | SkipReason::MatchedExistingReceipt(_)
        | SkipReason::MatchedScheduledIncome { .. }
        | SkipReason::SettleHeldSchedule { .. } => bar.child(
            buttons::secondary("Undo match")
                .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::Restore { row: id }))
                .build(k)
                .key("import/detail/undo-match"),
        ),
        SkipReason::AlreadyImported { .. } => bar.child(
            buttons::secondary("Add separately")
                .on_press(move |s: &mut App, _: &mut Tx| s.run_import_step(ReviewAction::AddSeparately { row: id }))
                .build(k)
                .key("import/detail/add-duplicate"),
        ),
    }
}
