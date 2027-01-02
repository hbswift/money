//! Shared split-across-categories editor widget used by both the Bill form (`bill_form.rs`)
//! and CSV review's Split purchase dialog (`import/split_dialog.rs`).
//!
//! Uses `AmountField` for drawn thousands grouping and privacy-mode masking, excludes categories
//! already chosen on other lines, prefills newly added lines with what is left to split, and
//! keeps every line keyed by a stable `id` (never by list index).

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, Select, SelectAppearance, SelectOption};

pub use super::split_draft::{SplitDraft, SplitScratch, SplitStatus};
use super::summary::category_label;
use crate::app::App;
use crate::model::{CategoryId, Money, MoneyFmt};
use crate::ui::{AmountField, buttons, icons, theme};

/// Scrolls the first invalid split line or form-level split error into view inside `dialog`
/// and puts keyboard focus on a useful control.
pub fn reveal_invalid(draft: &SplitDraft, dialog: &str, prefix: &str, tx: &mut Tx) -> bool {
    let Some((focus, primary, extra)) = draft.first_invalid_reveal(prefix) else {
        return false;
    };
    let scope = format!("{dialog}-dialog");
    tx.focus(focus, true);
    tx.scroll_center_in_instant(scope.clone(), primary);
    if let Some(target) = extra {
        tx.scroll_into_view_in(scope, target);
    }
    true
}

/// Where the shared split editor is mounted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorMode {
    /// Inline inside the Expenses bill dialog: retains archived categories on existing lines and
    /// collapses back to the single Category field when removed down to one line.
    BillForm,
    /// Modal Split purchase/refund dialog in CSV import review: active categories only, and
    /// keeps at least two lines (Cancel exits without saving; Remove split lives on the detail card).
    CsvImport,
}

/// Renders the shared split-lines editor block (column headers, rows, Add category, live
/// remaining indicator, inline alert, and explanation sentence).
#[allow(clippy::too_many_arguments)]
pub fn editor(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    dialog_key: &'static str,
    key_prefix: &'static str,
    draft: &SplitDraft,
    bill_amount: Option<Money>,
    mode: EditorMode,
    lens: fn(&mut App) -> &mut SplitDraft,
    on_remove: fn(&mut App, u64, &mut Tx),
    on_add: fn(&mut App, &mut Tx),
) -> El {
    let allow_archived = mode == EditorMode::BillForm;
    let allow_unsplit = mode == EditorMode::BillForm;
    let d = &s.data;
    let sym = s.money_fmt();
    let locked = crate::ui::edits::locked();
    let chosen_cats: Vec<CategoryId> = draft.lines.iter().filter_map(|l| l.category).collect();
    let active_total = d.categories.iter().filter(|c| !c.archived).count();
    let retained_archived = if allow_archived {
        draft
            .lines
            .iter()
            .filter(|l| l.category.is_some_and(|id| d.category(id).is_some_and(|c| c.archived)))
            .count()
    } else {
        0
    };
    let can_add = !locked && draft.lines.len().saturating_sub(retained_archived) < active_total;

    let head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text("Category")
                .font(k.ty.small_medium)
                .color(k.c.text_muted)
                .grow(1.0)
                .w(0.0),
        )
        .child(text("Amount").font(k.ty.small_medium).color(k.c.text_muted).w(140.0))
        .child(el().w(32.0));

    let mut rows = col().key(format!("{key_prefix}/lines")).w_full().gap(8.0).child(head);
    for line in &draft.lines {
        let lid = line.id;
        let line_cat = line.category;
        let mut shown: Vec<_> = d
            .categories
            .iter()
            .filter(|c| {
                let allowed = !c.archived || (allow_archived && Some(c.id) == line_cat);
                let used_elsewhere = line_cat != Some(c.id) && chosen_cats.contains(&c.id);
                allowed && !used_elsewhere
            })
            .collect();
        shown.sort_by_key(|c| !c.utility);
        let options: Vec<SelectOption> = shown
            .into_iter()
            .map(|c| {
                SelectOption::new(c.id.to_string(), category_label(d, c.id))
                    .group(if c.utility { "Utilities" } else { "Other spending" })
            })
            .collect();
        let current = line_cat.map(|c| c.to_string());
        let select_key = format!("{key_prefix}/cat-{lid}");
        let select = Select::options(select_key.clone(), &options)
            .appearance(SelectAppearance::Field)
            .fill()
            .disabled(locked)
            .label("Category")
            .placeholder("Choose\u{2026}")
            .invalid(line.category_error.is_some())
            .current(current.as_deref())
            .open_state(&line.category_menu, move |s: &mut App| lens(s).line_menu_mut(lid))
            .on_choose(move |s: &mut App, id: &str, _: &mut Tx| {
                let sp = lens(s);
                sp.error = None;
                if let Some(l) = sp.line_mut(lid) {
                    l.category = id.parse().ok().map(CategoryId);
                    l.category_error = None;
                }
            })
            .build(k, layer)
            .grow(1.0)
            .w(0.0)
            .min_w(0.0);

        let amt_key = format!("{key_prefix}/amt-{lid}");
        let amount_el = AmountField::new(&line.amount, sym)
            .bare()
            .select_all_on_focus()
            .placeholder("0.00")
            .key(amt_key)
            .build_taking_paste(
                k,
                move |s: &mut App| lens(s).line_amount_mut(lid),
                move |s: &mut App| {
                    let sp = lens(s);
                    sp.error = None;
                    if let Some(l) = sp.line_mut(lid) {
                        l.amount_wrong_sign = false;
                    }
                },
                matches!(mode, EditorMode::BillForm).then_some(crate::receipts::form::paste_in_field),
            )
            .w(140.0);

        let remove = IconButton::new(&icons::CLOSE_SMALL)
            .variant(IconButtonVariant::GhostMuted)
            .disabled(locked || (!allow_unsplit && draft.lines.len() <= 2))
            .label("Remove category")
            .on_press(move |s: &mut App, tx: &mut Tx| on_remove(s, lid, tx))
            .build(k)
            .key(format!("{key_prefix}/remove-{lid}"));

        let mut line_col = col()
            .key(format!("{key_prefix}/line-{lid}"))
            .w_full()
            .gap(4.0)
            .child(row().w_full().gap(8.0).items_center().child(select).child(amount_el).child(remove));
        let line_err = line.category_error.as_deref().or_else(|| {
            if line.amount_wrong_sign && sym.is_hidden() {
                Some("Enter a valid amount.")
            } else {
                line.amount.error.as_deref()
            }
        });
        if let Some(err) = line_err {
            line_col = line_col.child(text(err.to_owned()).font(k.ty.small).color(k.c.danger.fg).role("alert"));
        }
        rows = rows.child(line_col);
    }

    let add_btn = buttons::section_action("Add category")
        .icon(&icons::PLUS)
        .disabled(!can_add)
        .on_press(move |s: &mut App, tx: &mut Tx| on_add(s, tx))
        .build(k)
        .key(format!("{key_prefix}/add"));

    let status_el = status_badge(k, draft.status(bill_amount, s.currency_symbol()), sym)
        .key(format!("{key_prefix}/status"));

    let controls = row()
        .key(format!("{key_prefix}/controls"))
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(add_btn)
        .child(el().grow(1.0))
        .child(status_el);

    let note_words = match bill_amount.filter(|m| !m.is_zero()) {
        Some(total) => format!(
            "Money keeps one bill for {}. Each category and budget counts only its share.",
            total.format(sym)
        ),
        None => "Money keeps one bill. Each category and budget counts only its share.".to_owned(),
    };

    let mut root = col()
        .key(format!("{key_prefix}/editor"))
        .w_full()
        .gap(12.0)
        .child(rows)
        .child(controls);
    if let Some(err) = draft.error {
        let scope = format!("{dialog_key}-dialog");
        let controls_key = format!("{key_prefix}/controls");
        let err_key = format!("{key_prefix}/error");
        root = root.child(
            text(err.format(sym))
                .key(err_key.clone())
                .font(k.ty.small)
                .color(k.c.danger.fg)
                .wrap()
                .role("alert")
                .on_mount(move |_: &mut App, tx: &mut Tx| {
                    tx.scroll_center_in_instant(scope.clone(), controls_key.clone());
                    tx.scroll_into_view_in(scope.clone(), err_key.clone());
                }),
        );
    }
    root.child(text(note_words).font(k.ty.small).color(k.c.text_muted).wrap())
}

fn status_badge(k: &Kit, status: SplitStatus, sym: MoneyFmt<'_>) -> El {
    if sym.is_hidden() {
        return text(format!("{} left to split", crate::model::MASK))
            .font(theme::tabular(k.ty.small_medium))
            .color(k.c.text_muted)
            .single_line()
            .role("status");
    }
    match status {
        SplitStatus::NoBillAmount => text("Enter a bill amount above")
            .font(k.ty.small)
            .color(k.c.text_muted)
            .single_line()
            .role("status"),
        SplitStatus::WrongSign => text("Every line must match the bill\u{2019}s sign")
            .font(k.ty.small_medium)
            .color(k.c.danger.fg)
            .single_line()
            .role("status"),
        SplitStatus::Balanced => row()
            .gap(4.0)
            .items_center()
            .role("status")
            .child(icon(&icons::OK_CIRCLE, 16.0).color(theme::gain(k)).a11y_hidden())
            .child(
                text(format!("{} left to split", Money::ZERO.format(sym)))
                    .font(theme::tabular(k.ty.small_medium))
                    .color(theme::gain(k))
                    .single_line(),
            ),
        SplitStatus::Left(rem) => text(format!("{} left to split", rem.format(sym)))
            .font(theme::tabular(k.ty.small_medium))
            .color(if rem.is_zero() { k.c.text_muted } else { k.c.warning.fg })
            .single_line()
            .role("status"),
        SplitStatus::Over(over) => text(format!("{} over", over.format(sym)))
            .font(theme::tabular(k.ty.small_medium))
            .color(k.c.danger.fg)
            .single_line()
            .role("status"),
    }
}
