//! Selected-file preview and source-account confirmation inside "Choose CSV files".

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Select, SelectOption, TextInput};

use super::files::{
    AccountStatus, PickerState, StagedAccountId, StagedFile, format_source_account,
};
use crate::app::App;
use crate::model::book::plural;
use crate::model::csv_import::{AccountLayout, DetectedLayout, SourceAccountId, SourceKind, StatementKind};
use crate::ui::{Banner, MoneyText, buttons, icons, theme};

const PREVIEW_LABEL_W: f32 = 104.0;

pub fn file_source_kind(_s: &App, picker: &PickerState, f: &StagedFile) -> SourceKind {
    picker.file_account(f).map_or(f.default_kind, |a| a.kind)
}

pub fn file_heading(_s: &App, picker: &PickerState, f: &StagedFile) -> String {
    if let Some(a) = picker.file_account(f) {
        return a.display_label();
    }
    match &f.detected {
        Some(DetectedLayout::Builtin(b)) => b.name().to_owned(),
        _ => f.file_name.clone(),
    }
}

pub fn file_preview(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    picker: &PickerState,
    f: &StagedFile,
) -> El {
    let mut box_el = col()
        .key("import/picker/preview")
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(8.0)
        .radius(12.0)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_weak);

    if let Some(err) = &f.file_error {
        return box_el
            .child(text(f.file_name.clone()).font(k.ty.ui_medium).color(k.c.text_base))
            .child(Banner::error_alert(k, err).key("import/picker/file-error"));
    }

    let needs_map = picker.needs_mapping(f) && f.pending_mapping.is_none();
    let has_mapped = picker.has_mapped_columns(f);
    let layout_title = match picker.effective_detected(f) {
        Some(DetectedLayout::Builtin(b)) => b.name().to_owned(),
        Some(DetectedLayout::Unfamiliar { .. }) if has_mapped => "Saved column mapping".to_owned(),
        Some(DetectedLayout::Unfamiliar { .. }) => "Unfamiliar CSV format".to_owned(),
        None => file_heading(s, picker, f),
    };
    let mut head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(text(layout_title).font(k.ty.ui_medium).color(k.c.text_base));
    if has_mapped && !f.needs_account_confirmation() {
        let fid = f.id;
        head = head.child(el().grow(1.0)).child(
            buttons::section_action("Change columns")
                .on_press(move |s: &mut App, _: &mut Tx| s.open_column_mapping(fid, true))
                .build(&theme::inset_controls(k))
                .key(format!("import/picker/change-columns-{fid}")),
        );
    }
    box_el = box_el.child(head);

    if let Some(table) = &f.table {
        let sym = s.money_fmt();
        let headers = table
            .headers
            .iter()
            .enumerate()
            .map(|(i, h)| super::mapping_view::header_label(h, i, sym))
            .collect::<Vec<_>>()
            .join(", ");
        box_el = box_el.child(
            text(headers)
                .font(k.ty.small)
                .color(k.c.text_muted)
                .single_line()
                .truncate(),
        );
    }

    if f.existing_file_id.is_none() {
        box_el = box_el.child(account_controls(s, k, layer, picker, f));
    }

    if needs_map {
        return box_el.child(
            text(format!("Match the columns once to use this format in {}.", s.book_name()))
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        );
    }

    if let Some(parsed) = &f.parse_result {
        let sample = parsed
            .rows
            .iter()
            .find(|r| {
                r.amount.is_positive()
                    && !matches!(r.statement_kind, StatementKind::CardPayment | StatementKind::Transfer)
            })
            .or_else(|| {
                parsed.rows.iter().find(|r| {
                    !r.amount.is_zero()
                        && !matches!(r.statement_kind, StatementKind::CardPayment | StatementKind::Transfer)
                })
            })
            .or_else(|| parsed.rows.iter().find(|r| !r.amount.is_zero()))
            .or_else(|| parsed.rows.first());
        if let Some(sample) = sample {
            let sym = s.money_fmt();
            let is_income = matches!(file_source_kind(s, picker, f), SourceKind::Checking | SourceKind::Savings)
                && sample.amount.is_negative();
            let is_transfer = matches!(sample.statement_kind, StatementKind::CardPayment | StatementKind::Transfer);
            let kind_word = if sym.is_hidden() {
                "Transaction"
            } else if is_transfer {
                "Transfer"
            } else if is_income {
                "Income"
            } else if sample.amount.is_negative() {
                "Refund"
            } else {
                "Bill"
            };
            let display_amt = if is_transfer {
                sample.amount.abs()
            } else if is_income {
                -sample.amount
            } else {
                sample.amount
            };
            let amt_el = if is_transfer && !sym.is_hidden() {
                MoneyText::new(display_amt, sym).muted().style(k.ty.small_medium).align_start().build(k)
            } else {
                MoneyText::new(display_amt, sym).style(k.ty.small_medium).align_start().build(k)
            };
            box_el = box_el.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .flex_wrap()
                    .child(
                        text(super::mapping_view::mask_if_amount(&sample.display_description(), sym))
                            .font(k.ty.small)
                            .color(k.c.text_base)
                            .single_line()
                            .truncate()
                            .shrink()
                            .min_w(0.0),
                    )
                    .child(icon(&icons::ARROW_RIGHT, 16.0).color(k.c.icon_muted).a11y_hidden())
                    .child(
                        text(format!("{kind_word} \u{b7} {}", sample.date.short()))
                            .font(k.ty.small)
                            .color(k.c.text_muted)
                            .single_line(),
                    )
                    .child(amt_el),
            );
        } else {
            box_el = box_el.child(
                text("No readable transaction rows in this file.")
                    .font(k.ty.small)
                    .color(k.c.warning.fg),
            );
        }
        if parsed.error_rows > 0 {
            let sym = s.money_fmt();
            let first = parsed
                .errors
                .first()
                .map(|e| format!("Line {} ({}): {}", e.line, super::mapping_view::mask_if_amount(&e.field, sym), e.reason))
                .unwrap_or_default();
            box_el = box_el.child(
                Banner::Warning
                    .row(k, true)
                    .key("import/picker/row-errors")
                    .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
                    .child(
                        text(format!("{} couldn\u{2019}t be read. {first}", plural(parsed.error_rows, "row")))
                            .font(k.ty.small)
                            .color(k.c.text_base)
                            .wrap()
                            .grow(1.0)
                            .w(0.0),
                    ),
            );
        }
    }
    box_el
}

fn account_controls(s: &App, k: &Kit, layer: &mut Vec<El>, picker: &PickerState, f: &StagedFile) -> El {
    let id = f.id;
    let mut options: Vec<SelectOption> = s
        .data
        .import
        .source_accounts
        .iter()
        .map(|a| SelectOption::new(format!("acct-{}", a.id.0), format_source_account(a)))
        .collect();
    for sa in picker.accounts.iter().filter(|a| a.is_new()) {
        options.push(SelectOption::new(
            format!("staged-{}", sa.id.0),
            format!("{} (new)", sa.display_label()),
        ));
    }
    options.push(SelectOption::new("create-new", "New account\u{2026}"));

    let current = picker.file_account(f).map(|a| match a.existing {
        Some(eid) => format!("acct-{}", eid.0),
        None => format!("staged-{}", a.id.0),
    });

    let controls_kit = theme::inset_controls(k);
    let acct_select = Select::options(format!("import/picker/account-{id}"), &options)
        .label("Source account")
        .placeholder("Choose account")
        .current(current.as_deref())
        .open_state(&f.account_menu, move |s: &mut App| {
            let p = s.import.picker.get_or_insert_with(PickerState::default);
            if let Some(pos) = p.files.iter().position(|x| x.id == id) {
                &mut p.files[pos].account_menu
            } else {
                &mut s.import.scratch_select
            }
        })
        .on_choose(move |s: &mut App, val: &str, _: &mut Tx| {
            let today = s.today;
            let Some(p) = &mut s.import.picker else { return };
            let Some(pos) = p.files.iter().position(|x| x.id == id) else { return };
            let chosen = if val == "create-new" {
                let name = p.files[pos].default_name.clone();
                let kind = p.files[pos].default_kind;
                let last_four = p.files[pos].file_last_four.clone();
                let det = p.files[pos].detected.clone();
                Some(p.create_new_account(&name, kind, last_four, det.as_ref()))
            } else if let Some(raw) = val.strip_prefix("staged-").and_then(|n| n.parse::<u64>().ok()) {
                Some(StagedAccountId(raw))
            } else if let Some(raw) = val.strip_prefix("acct-").and_then(|n| n.parse::<u64>().ok()) {
                s.data.source_account(SourceAccountId(raw)).map(|a| p.ensure_existing_account(a))
            } else {
                None
            };
            let status = if val == "create-new" && p.files[pos].kind_is_guess() {
                AccountStatus::NeedsConfirmation
            } else {
                AccountStatus::Chosen
            };
            if let Some(aid) = chosen {
                p.files[pos].account = Some(aid);
                p.files[pos].account_status = status;
                p.files[pos].date_order_override = None;
            }
            p.prune_unused_new_accounts();
            p.apply_pending_mapping(id, &s.data, today);
            p.reparse_file(id, &s.data, today);
            p.error = None;
        })
        .build(&controls_kit, layer)
        .ml(-8.0);

    let needs_confirm = f.needs_account_confirmation();
    let label = if needs_confirm {
        text("Confirm account").font(k.ty.small_medium).color(k.c.warning.fg).w(PREVIEW_LABEL_W)
    } else {
        text("Account").font(k.ty.small).color(k.c.text_muted).w(PREVIEW_LABEL_W)
    };

    let mut acct_val = row().grow(1.0).min_w(0.0).gap(8.0).items_center().flex_wrap().child(acct_select);
    if f.account.is_some() && needs_confirm {
        acct_val = acct_val.child(
            buttons::section_action("Confirm")
                .on_press(move |s: &mut App, _: &mut Tx| {
                    let today = s.today;
                    if let Some(p) = &mut s.import.picker {
                        if let Some(file) = p.files.iter_mut().find(|x| x.id == id) {
                            file.account_status = AccountStatus::Chosen;
                        }
                        p.apply_pending_mapping(id, &s.data, today);
                        p.reparse_file(id, &s.data, today);
                        p.error = None;
                    }
                })
                .build(&controls_kit)
                .key(format!("import/picker/confirm-{id}")),
        );
    }

    let mut block = col()
        .key("import/picker/account-controls")
        .w_full()
        .gap(8.0)
        .child(
            row()
                .key("import/picker/acct-row")
                .w_full()
                .gap(8.0)
                .items_center()
                .child(label)
                .child(acct_val),
        );

    if let Some(sa) = picker.file_account(f).filter(|a| a.is_new()) {
        let aid = sa.id;
        let kind_options = [
            SelectOption::new("card", "Credit card"),
            SelectOption::new("checking", "Checking"),
            SelectOption::new("savings", "Savings"),
        ];
        let kind_val = match sa.kind {
            SourceKind::CreditCard => "card",
            SourceKind::Checking => "checking",
            SourceKind::Savings => "savings",
        };
        let name_input = TextInput::new(&sa.name.edit)
            .label("Account name")
            .placeholder("e.g. Chase card")
            .invalid(sa.name.error.is_some())
            .on_edit(move |s: &mut App| {
                let p = s.import.picker.get_or_insert_with(PickerState::default);
                if let Some(pos) = p.accounts.iter().position(|x| x.id == aid) {
                    &mut p.accounts[pos].name.edit
                } else {
                    &mut s.import.scratch_text.edit
                }
            })
            .on_change(move |s: &mut App, _: &mut Tx| {
                let today = s.today;
                if let Some(p) = &mut s.import.picker {
                    if let Some(sa) = p.account_mut(aid) {
                        sa.name.error = None;
                    }
                    p.mark_account_edited(aid, id);
                    p.apply_pending_mapping(id, &s.data, today);
                    p.reparse_account_files(aid, &s.data, today);
                }
            })
            .build(&controls_kit)
            .key(format!("import/picker/new-name-{id}"));
        let mut name_col = col().grow(1.0).w(0.0).min_w(0.0).gap(4.0).child(name_input);
        if let Some(err) = &sa.name.error {
            name_col = name_col.child(text(err.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert"));
        }

        let kind_select = Select::options(format!("import/picker/kind-{id}"), &kind_options)
            .label("Account kind")
            .current(Some(kind_val))
            .open_state(&sa.kind_menu, move |s: &mut App| {
                let p = s.import.picker.get_or_insert_with(PickerState::default);
                if let Some(pos) = p.accounts.iter().position(|x| x.id == aid) {
                    &mut p.accounts[pos].kind_menu
                } else {
                    &mut s.import.scratch_select
                }
            })
            .on_choose(move |s: &mut App, val: &str, _: &mut Tx| {
                let today = s.today;
                if let Some(p) = &mut s.import.picker {
                    let kind = match val {
                        "checking" => SourceKind::Checking,
                        "savings" => SourceKind::Savings,
                        _ => SourceKind::CreditCard,
                    };
                    if let Some(sa) = p.account_mut(aid) {
                        sa.kind = kind;
                        sa.layouts.retain(|l| match l {
                            AccountLayout::Builtin(b) => b.source_kind() == kind,
                            AccountLayout::Mapped { .. } => true,
                        });
                    }
                    p.mark_account_edited(aid, id);
                    p.apply_pending_mapping(id, &s.data, today);
                    p.reparse_account_files(aid, &s.data, today);
                }
            })
            .build(&controls_kit, layer)
            .ml(-8.0);

        block = block
            .child(
                row()
                    .key("import/picker/name-row")
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(text("Account name").font(k.ty.small).color(k.c.text_muted).w(PREVIEW_LABEL_W))
                    .child(name_col),
            )
            .child(
                row()
                    .key("import/picker/kind-row")
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(text("Account kind").font(k.ty.small).color(k.c.text_muted).w(PREVIEW_LABEL_W))
                    .child(kind_select),
            );
    }
    block
}
