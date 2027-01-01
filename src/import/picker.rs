//! "Choose CSV files" / "Files in this import" dialog (design `36a1bb99...png`).

use rune::{Align, Cursor, El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, Kit};

use super::files::{PickerState, StagedFile};
use super::picker_preview::{file_heading, file_preview, file_source_kind};
use crate::app::App;
use crate::model::book::plural;
use crate::model::csv_import::SourceKind;
use crate::ui::{Banner, FormDialog, buttons, icons, theme};

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(picker) = &s.import.picker else { return };
    if s.import.mapping.is_some() {
        return;
    }
    let book = s.book_name();
    let title = if picker.from_review { "Files in this import" } else { "Choose CSV files" };
    let desc = if picker.from_review {
        format!("Add or remove CSV files for {book}. Money reads familiar formats right away.")
    } else {
        format!("Choose one or more CSV files for {book}, or drop them here. You can review every transaction before posting.")
    };

    let mut body = col()
        .w_full()
        .gap(12.0)
        .on_drop_files(|s: &mut App, paths, _| s.drop_csv_files(paths));

    if picker.is_reading() {
        body = body.child(
            Banner::Info
                .row(k, true)
                .key("import/picker/reading")
                .child(text("Reading CSV files\u{2026}").font(k.ty.ui).color(k.c.text_muted)),
        );
    }

    if picker.files.is_empty() {
        body = body.child(empty_drop_zone(k, picker.is_reading()));
    } else {
        body = body.child(file_list(s, k, picker));
        if let Some(sel) = picker.selected_file() {
            body = body.child(file_preview(s, k, layer, picker, sel));
        }
    }

    let included = picker.included_count();
    let total_rows = picker.included_rows();
    let has_unassigned = picker.files.iter().any(|f| f.included && f.needs_account_choice());
    let needs_map = !has_unassigned && picker.first_confirmed_unfamiliar().is_some();
    let summary = if included == 0 {
        "No files selected".to_owned()
    } else {
        format!("{} \u{b7} {}", plural(included, "file"), plural(total_rows, "row"))
    };

    let mut footer_lead = row().gap(8.0).items_center();
    footer_lead = footer_lead.child(
        buttons::section_add("Add files")
            .disabled(picker.is_reading())
            .on_press(|s: &mut App, tx: &mut Tx| s.choose_csv_files(tx))
            .build(k)
            .key("import/picker/add-files"),
    );
    if picker.from_review && s.has_import_draft() {
        footer_lead = footer_lead.child(
            buttons::build_danger(
                buttons::row_danger("Discard draft")
                    .on_press(|s: &mut App, _: &mut Tx| s.import.discard_confirm = true),
                k,
            )
            .key("import/picker/discard"),
        );
    }
    footer_lead = footer_lead.child(
        text(summary)
            .font(k.ty.small)
            .color(k.c.text_muted)
            .single_line()
            .key("import/picker/summary"),
    );

    let submit_label = if needs_map { "Match columns" } else { "Review transactions" };
    FormDialog::new("import/picker", title)
        .open(true)
        .width(620.0)
        .privacy((!picker.files.is_empty()).then(|| crate::ui::privacy::dialog_notice(s, k, "import/picker")).flatten())
        .description(desc)
        .field(body)
        .error(picker.error.clone())
        .footer_leading(footer_lead)
        .submit_enabled(!picker.is_reading() && included > 0)
        .submit(submit_label, |s: &mut App, tx: &mut Tx| s.continue_csv_picker(tx))
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_csv_picker())
        .build(k, layer);
}

fn empty_drop_zone(k: &Kit, reading: bool) -> El {
    col()
        .key("import/picker/drop-zone")
        .w_full()
        .py(24.0)
        .px(16.0)
        .gap(8.0)
        .items_center()
        .radius(12.0)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_base)
        .child(icon(&icons::IMPORT, 24.0).color(k.c.text_accent))
        .child(
            text("Drop CSV files here or choose them from your Mac")
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .wrap(),
        )
        .child(
            text("Chase credit card, Chase checking and American Express open directly; any other bank CSV lets you match columns once.")
                .font(k.ty.small)
                .color(k.c.text_muted)
                .align(Align::Center)
                .wrap(),
        )
        .child(
            Button::new("Choose CSV files")
                .variant(ButtonVariant::Neutral)
                .icon(&icons::FILE)
                .disabled(reading)
                .on_press(|s: &mut App, tx: &mut Tx| s.choose_csv_files(tx))
                .build(k)
                .key("import/picker/choose-empty"),
        )
}

fn file_list(s: &App, k: &Kit, picker: &PickerState) -> El {
    let selected_id = picker.selected_file().map(|f| f.id);
    let last = picker.files.len().saturating_sub(1);
    let rows = picker.files.iter().enumerate().map(|(i, f)| {
        file_row(s, k, picker, f, selected_id == Some(f.id), i == last)
    });
    col().key("import/picker/files").w_full().children(rows)
}

fn file_row(s: &App, k: &Kit, picker: &PickerState, f: &StagedFile, active: bool, last: bool) -> El {
    let id = f.id;
    let kind_icon = match file_source_kind(s, picker, f) {
        SourceKind::CreditCard => &icons::CARD,
        SourceKind::Checking => &icons::NET_WORTH,
        SourceKind::Savings => &icons::COINS,
    };
    let title = file_heading(s, picker, f);
    let status_el = if f.file_error.is_some() {
        text("Can\u{2019}t read").font(k.ty.small_medium).color(k.c.danger.fg).single_line()
    } else if f.needs_account_choice() {
        text("Choose account").font(k.ty.small_medium).color(k.c.warning.fg).single_line()
    } else if picker.needs_mapping(f) && f.pending_mapping.is_none() {
        text("New format").font(k.ty.small_medium).color(k.c.warning.fg).single_line()
    } else if f.needs_account_confirmation() {
        text("Confirm account").font(k.ty.small_medium).color(k.c.warning.fg).single_line()
    } else {
        let rows = plural(f.row_count(), "row");
        let errs = f.error_count();
        if errs > 0 {
            text(format!("{rows} \u{b7} {}", plural(errs, "error")))
                .font(k.ty.small_medium)
                .color(k.c.warning.fg)
                .single_line()
        } else {
            text(rows).font(theme::tabular(k.ty.small_medium)).color(k.c.text_base).single_line()
        }
    };

    let check = Checkbox::new(f.included)
        .label(format!("Include {}", f.file_name))
        .hide_label()
        .disabled(f.file_error.is_some())
        .on_toggle(move |s: &mut App| {
            if let Some(p) = &mut s.import.picker {
                if let Some(file) = p.files.iter_mut().find(|x| x.id == id) {
                    file.included = !file.included;
                }
                p.selected = Some(id);
                p.error = None;
            }
        })
        .build(k)
        .key(format!("import/picker/check-{id}"));

    let pick_btn = row()
        .key(format!("import/picker/row-{id}"))
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(8.0)
        .py(8.0)
        .px(4.0)
        .items_center()
        .radius(8.0)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .press_on_return()
        .role("button")
        .label(format!("{title}, {}", f.file_name))
        .on_press(move |s: &mut App, _: &mut Tx| {
            if let Some(p) = &mut s.import.picker {
                p.selected = Some(id);
            }
        })
        .child(icon(kind_icon, 16.0).color(k.c.text_accent).a11y_hidden())
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .child(text(title).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(text(f.file_name.clone()).font(k.ty.small).color(k.c.text_muted).single_line().truncate()),
        )
        .child(status_el)
        .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted).a11y_hidden());

    let line = row()
        .w_full()
        .min_h(52.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(if active { 8.0 } else { 0.0 })
        .child(check)
        .child(k.focus_ring(crate::ui::describe_row(pick_btn), 2.0, 1.0));
    let line = if active { line.fill(theme::selected(k)) } else { line.hover_fill(k.c.hover).press_fill(k.c.pressed) };
    if active { line } else { theme::row_rule(k, line, last) }
}
