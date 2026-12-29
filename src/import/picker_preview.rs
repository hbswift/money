//! Selected-file preview and source-account confirmation inside "Choose CSV files".

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Kit, Select, SelectOption};

use super::files::{PickerState, StagedFile, format_source_account, source_kind_label};
use crate::app::App;
use crate::model::book::plural;
use crate::model::csv_import::{DetectedLayout, SourceAccountId, SourceKind, StatementKind};
use crate::ui::{Banner, LabeledInput, MoneyText, icons, theme};

pub fn file_source_kind(s: &App, f: &StagedFile) -> SourceKind {
    if let Some(id) = f.source_account
        && let Some(a) = s.data.source_account(id)
    {
        return a.kind;
    }
    f.new_account_kind
}

pub fn file_heading(s: &App, f: &StagedFile) -> String {
    if let Some(id) = f.source_account
        && let Some(a) = s.data.source_account(id)
    {
        return format_source_account(a);
    }
    if f.creating_account {
        let name = f.new_account_name.edit.text.trim();
        let label = if name.is_empty() { "New account" } else { name };
        return match &f.new_account_last_four {
            Some(d) => format!("{label} \u{b7} {} \u{2022}{d}", source_kind_label(f.new_account_kind)),
            None => format!("{label} \u{b7} {}", source_kind_label(f.new_account_kind)),
        };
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
        .px(14.0)
        .py(12.0)
        .gap(8.0)
        .radius(13.0)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_weak);

    if let Some(err) = &f.file_error {
        return box_el
            .child(text(f.file_name.clone()).font(k.ty.ui_medium).color(k.c.text_base))
            .child(Banner::error_alert(k, err).key("import/picker/file-error"));
    }

    let layout_title = match &f.detected {
        Some(DetectedLayout::Builtin(b)) => b.name().to_owned(),
        Some(DetectedLayout::Unfamiliar { .. }) => {
            if f.needs_mapping(&s.data, &picker.pending_mappings) {
                "Unfamiliar CSV format".to_owned()
            } else {
                "Saved column mapping".to_owned()
            }
        }
        None => file_heading(s, f),
    };
    box_el = box_el.child(text(layout_title).font(k.ty.ui_medium).color(k.c.text_base));

    if let Some(table) = &f.table {
        box_el = box_el.child(
            text(table.headers.join(", "))
                .font(k.ty.small)
                .color(k.c.text_muted)
                .single_line()
                .truncate(),
        );
    }

    if f.existing_file_id.is_none() {
        box_el = box_el.child(account_controls(s, k, layer, f));
    }

    if f.needs_mapping(&s.data, &picker.pending_mappings) {
        return box_el.child(
            text(format!("Match the columns once to use this format in {}.", s.book_name()))
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        );
    }

    if let Some(parsed) = &f.parse_result {
        if let Some(sample) = parsed.rows.iter().find(|r| !r.amount.is_zero()).or_else(|| parsed.rows.first()) {
            let sym = s.symbol();
            let is_income = matches!(file_source_kind(s, f), SourceKind::Checking | SourceKind::Savings)
                && sample.amount.is_negative();
            let is_transfer = sample.statement_kind == StatementKind::CardPayment;
            let kind_word = if is_transfer {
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
            let amt_el = if is_transfer {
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
                        text(sample.original_description.clone())
                            .font(k.ty.small)
                            .color(k.c.text_base)
                            .single_line()
                            .truncate()
                            .shrink()
                            .min_w(0.0),
                    )
                    .child(icon(&icons::ARROW_RIGHT, 13.0).color(k.c.icon_muted).a11y_hidden())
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
                    .color(theme::amber(k)),
            );
        }
        if parsed.error_rows > 0 {
            let first = parsed
                .errors
                .first()
                .map(|e| format!("Line {} ({}): {}", e.line, e.field, e.reason))
                .unwrap_or_default();
            box_el = box_el.child(
                Banner::Warning
                    .row(k, true)
                    .key("import/picker/row-errors")
                    .child(icon(&icons::WARNING, 15.0).color(k.c.warning.fg))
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

fn account_controls(s: &App, k: &Kit, layer: &mut Vec<El>, f: &StagedFile) -> El {
    let id = f.id;
    let mut options: Vec<SelectOption> = s
        .data
        .import
        .source_accounts
        .iter()
        .map(|a| SelectOption::new(format!("acct-{}", a.id.0), format_source_account(a)))
        .collect();
    options.push(SelectOption::new("new", "New account\u{2026}"));

    let current = if f.creating_account {
        Some("new".to_owned())
    } else {
        f.source_account.map(|a| format!("acct-{}", a.0))
    };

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
            let Some(p) = &mut s.import.picker else { return };
            let Some(file) = p.files.iter_mut().find(|x| x.id == id) else { return };
            if val == "new" {
                file.creating_account = true;
                file.source_account = None;
            } else if let Some(raw) = val.strip_prefix("acct-").and_then(|n| n.parse::<u64>().ok()) {
                file.creating_account = false;
                file.source_account = Some(SourceAccountId(raw));
                file.new_account_name.error = None;
            }
            p.error = None;
        })
        .build(&controls_kit, layer);

    let label = if f.account_ambiguous() {
        text("Confirm account").font(k.ty.small_medium).color(theme::amber(k))
    } else {
        text("Account").font(k.ty.small).color(k.c.text_muted)
    };

    let mut block = col().w_full().gap(6.0).child(row().w_full().gap(10.0).items_center().child(label).child(acct_select));

    if f.creating_account {
        let kind_options = [
            SelectOption::new("card", "Credit card"),
            SelectOption::new("checking", "Checking"),
            SelectOption::new("savings", "Savings"),
        ];
        let kind_val = match f.new_account_kind {
            SourceKind::CreditCard => "card",
            SourceKind::Checking => "checking",
            SourceKind::Savings => "savings",
        };
        let name_field = LabeledInput::new(&f.new_account_name, "Account name")
            .key(format!("import/picker/new-name-{id}"))
            .placeholder("e.g. Chase card")
            .build(&controls_kit, move |s: &mut App| {
                let p = s.import.picker.get_or_insert_with(PickerState::default);
                if let Some(pos) = p.files.iter().position(|x| x.id == id) {
                    &mut p.files[pos].new_account_name
                } else {
                    &mut s.import.scratch_text
                }
            });
        let kind_select = Select::options(format!("import/picker/kind-{id}"), &kind_options)
            .label("Account kind")
            .current(Some(kind_val))
            .open_state(&f.kind_menu, move |s: &mut App| {
                let p = s.import.picker.get_or_insert_with(PickerState::default);
                if let Some(pos) = p.files.iter().position(|x| x.id == id) {
                    &mut p.files[pos].kind_menu
                } else {
                    &mut s.import.scratch_select
                }
            })
            .on_choose(move |s: &mut App, val: &str, _: &mut Tx| {
                let Some(p) = &mut s.import.picker else { return };
                if let Some(file) = p.files.iter_mut().find(|x| x.id == id) {
                    file.new_account_kind = match val {
                        "checking" => SourceKind::Checking,
                        "savings" => SourceKind::Savings,
                        _ => SourceKind::CreditCard,
                    };
                }
            })
            .build(&controls_kit, layer);
        block = block.child(
            row()
                .w_full()
                .gap(10.0)
                .items_end()
                .child(name_field.grow(1.0).w(0.0).min_w(0.0))
                .child(kind_select),
        );
    }
    block
}
