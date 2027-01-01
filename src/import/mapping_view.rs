//! View for the "Match columns" dialog (design `0dd6bdd5...png`).

use rune::{Align, El, Tx, col, icon, row, text};
use rune_kit::{Kit, SegmentedControl, Select, SelectOption, SelectState};

use super::files::{PickerState, StagedFile, source_kind_label};
use super::mapping::MappingDialog;
use super::picker_preview::file_source_kind;
use crate::app::App;
use crate::instant::PickNow;
use crate::model::book::plural;
use crate::model::csv_import::{
    AmountSign, ColumnMapping, CsvTable, DateOrder, PreviewRow, SourceKind, collapse_whitespace,
    preview_mapped,
};
use crate::ui::{Banner, FormDialog, MoneyText, icons, theme};

const MAP_LABEL_W: f32 = 168.0;
const MAP_SAMPLE_W: f32 = 118.0;

/// Returns true if `raw` looks like a numeric/currency amount (including international formats
/// like `18.429,75`, `18 429,75`, `18'429.75`, `18429.7500`, `USD 18429.75`, `Usd 18429.75`,
/// `18429.75 cr`, `C$18429.75`, `R$ 1.234,56`, `kr 18429`, `18429.75-`), excluding calendar
/// dates like `2026-11-01`, `11/01/2026`, or `01.11.2026`.
pub(super) fn looks_like_amount(raw: &str, sym_str: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('/') {
        return false;
    }
    let b = trimmed.as_bytes();
    // Exclude calendar dates (`YYYY-MM-DD`, `DD.MM.YYYY`).
    if b.len() == 10
        && ((b[4] == b'-' && b[7] == b'-' && b[0..4].iter().all(u8::is_ascii_digit))
            || (b[2] == b'.' && b[5] == b'.' && b[6..10].iter().all(u8::is_ascii_digit)))
    {
        return false;
    }
    let inner = trimmed.strip_prefix('(').and_then(|t| t.strip_suffix(')')).unwrap_or(trimmed).trim();
    if crate::model::Money::parse(inner, sym_str).is_ok() {
        return true;
    }
    // Case-insensitively strip leading/trailing currency codes/symbols (all supported currencies
    // plus common shorthands), CR/DR tags, and signs.
    let upper = inner.to_uppercase();
    let book_sym = sym_str.trim().to_uppercase();
    let mut s = upper.as_str();
    fn strip_tok<'a>(text: &'a str, tok: &str) -> Option<&'a str> {
        if tok.is_empty() { return None; }
        text.strip_prefix(tok).or_else(|| text.strip_suffix(tok))
    }
    for _ in 0..4 {
        let trimmed = s.trim_matches(|c: char| matches!(c, '+' | '-' | '\u{2212}') || c.is_whitespace());
        let trimmed = trimmed.strip_prefix('(').and_then(|t| t.strip_suffix(')')).unwrap_or(trimmed).trim();
        let mut best: Option<(usize, &str)> = None;
        let mut consider = |tok: &str| {
            if let Some(rest) = strip_tok(trimmed, tok)
                && best.is_none_or(|(len, _)| tok.len() > len)
            {
                best = Some((tok.len(), rest));
            }
        };
        consider(&book_sym);
        for tok in ["US$", "CA$", "AU$", "MX$", "NZ$", "HK$", "C$", "A$", "S$", "RMB", "CR", "DR"] {
            consider(tok);
        }
        for cur in crate::model::currency::CURRENCIES {
            consider(cur.code);
            let sym_up = cur.symbol.to_uppercase();
            consider(&sym_up);
        }
        let next = best
            .map_or(trimmed, |(_, rest)| rest)
            .trim_matches(|c: char| matches!(c, '+' | '-' | '\u{2212}') || c.is_whitespace());
        if next == s {
            break;
        }
        s = next;
    }
    !s.is_empty()
        && s.bytes().any(|c| c.is_ascii_digit())
        && s.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '\'' | '\u{2019}') || c.is_whitespace())
}

/// Masks `raw` to `MASK` when privacy mode is on and `raw` looks like a numeric/currency amount.
pub(super) fn mask_if_amount(raw: &str, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() && looks_like_amount(raw, sym.currency_symbol()) {
        crate::model::MASK.to_owned()
    } else {
        raw.to_owned()
    }
}

/// Display label for CSV header `index`, falling back to `Column N` when blank or when privacy
/// mode is on and a headerless first row contains an amount-like value.
pub(super) fn header_label(raw: &str, index: usize, sym: crate::model::MoneyFmt<'_>) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || (sym.is_hidden() && looks_like_amount(trimmed, sym.currency_symbol())) {
        format!("Column {}", index + 1)
    } else {
        trimmed.to_owned()
    }
}

pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(m) = &s.import.mapping else { return };
    let Some(picker) = &s.import.picker else { return };
    let Some(file) = picker.files.iter().find(|f| f.id == m.file_id) else { return };
    let Some(table) = &file.table else { return };

    let book = s.book_name();
    let sym = s.money_fmt();
    let sample_row = table.rows.first();
    let sym_str = s.currency_symbol();
    let raw_cell_of = |col_idx: Option<usize>| -> String {
        col_idx
            .and_then(|c| sample_row.and_then(|r| r.fields.get(c)))
            .map(|s| collapse_whitespace(s))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "\u{2014}".to_owned())
    };
    let cell_of = |col_idx: Option<usize>| -> String {
        let raw = raw_cell_of(col_idx);
        if raw == "\u{2014}" || !sym.is_hidden() {
            return raw;
        }
        let is_mapped_amount = col_idx.is_some() && (col_idx == m.amount_col || col_idx == m.out_col || col_idx == m.in_col);
        if is_mapped_amount || looks_like_amount(&raw, sym_str) { crate::model::MASK.to_owned() } else { raw }
    };
    let amount_cell_of = |col_idx: Option<usize>| -> String {
        if sym.is_hidden() && col_idx.is_some() {
            return crate::model::MASK.to_owned();
        }
        let raw = raw_cell_of(col_idx);
        if raw == "\u{2014}" { raw } else { sym.mask_text(raw) }
    };

    let mut header_opts = vec![SelectOption::new("", "Choose column")];
    for (i, h) in table.headers.iter().enumerate() {
        header_opts.push(SelectOption::new(i.to_string(), header_label(h, i, sym)));
    }
    let mut optional_opts = vec![SelectOption::new("", "None")];
    optional_opts.extend(header_opts.iter().skip(1).cloned());

    let acct_kind = file_source_kind(s, picker, file);
    let account_sub = format!("{} \u{b7} {}", source_kind_label(acct_kind), plural(table.rows.len(), "transaction"));
    let source_head = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(
            row()
                .size(32.0, 32.0)
                .center()
                .radius(16.0)
                .fill(k.c.info.bg)
                .a11y_hidden()
                .child(icon(&icons::FILE, 16.0).color(k.c.text_accent)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(file.file_name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(text(account_sub).font(k.ty.small).color(k.c.text_muted).single_line()),
        );

    let mode_switch = SegmentedControl::new(&["One amount column", "Separate debit & credit"], Some(usize::from(m.separate_amounts)))
        .label("Amount columns")
        .width(Some(theme::segments_width(k, &["One amount column", "Separate debit & credit"])))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            if let Some(m) = &mut s.import.mapping {
                m.separate_amounts = i == 1;
                m.error = None;
            }
        })
        .build(&theme::segments(k))
        .key("import/mapping/amount-mode");

    let mut table_rows = col().w_full().child(
        row()
            .w_full()
            .min_h(28.0)
            .gap(8.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(text("In Money").font(k.ty.small).color(k.c.text_muted).w(MAP_LABEL_W))
            .child(text("CSV column").font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0))
            .child(text("First row").font(k.ty.small).color(k.c.text_muted).w(MAP_SAMPLE_W).align(Align::End)),
    );

    table_rows = table_rows
        .child(map_select_row(k, layer, "Date", "import/mapping/date", &header_opts, m.date, &m.date_menu,
            |s| map_or_scratch(s, |m| &mut m.date_menu),
            |s, idx| {
                let table = mapping_table(s).cloned();
                if let Some(m) = &mut s.import.mapping {
                    m.date = idx;
                    m.error = None;
                    if let Some(t) = &table {
                        m.refresh_date_order(t);
                    }
                }
            }, cell_of(m.date), false))
        .child(map_select_row(k, layer, "Payee", "import/mapping/payee", &header_opts, m.description, &m.desc_menu,
            |s| map_or_scratch(s, |m| &mut m.desc_menu),
            |s, idx| { if let Some(m) = &mut s.import.mapping { m.description = idx; m.error = None; } },
            cell_of(m.description), false));

    if m.separate_amounts {
        table_rows = table_rows
            .child(map_select_row(k, layer, "Money out", "import/mapping/out", &header_opts, m.out_col, &m.out_menu,
                |s| map_or_scratch(s, |m| &mut m.out_menu),
                |s, idx| { if let Some(m) = &mut s.import.mapping { m.out_col = idx; m.error = None; } },
                amount_cell_of(m.out_col), false))
            .child(map_select_row(k, layer, "Money in", "import/mapping/in", &header_opts, m.in_col, &m.in_menu,
                |s| map_or_scratch(s, |m| &mut m.in_menu),
                |s, idx| { if let Some(m) = &mut s.import.mapping { m.in_col = idx; m.error = None; } },
                amount_cell_of(m.in_col), false));
    } else {
        table_rows = table_rows.child(map_select_row(k, layer, "Amount", "import/mapping/amount", &header_opts, m.amount_col, &m.amount_menu,
            |s| map_or_scratch(s, |m| &mut m.amount_menu),
            |s, idx| { if let Some(m) = &mut s.import.mapping { m.amount_col = idx; m.error = None; } },
            amount_cell_of(m.amount_col), false));
    }

    table_rows = table_rows.child(map_select_row(k, layer, "Category", "import/mapping/category", &optional_opts, m.category, &m.cat_menu,
        |s| map_or_scratch(s, |m| &mut m.cat_menu),
        |s, idx| { if let Some(m) = &mut s.import.mapping { m.category = idx; m.error = None; } },
        cell_of(m.category), true));

    let mut body = col()
        .w_full()
        .gap(8.0)
        .child(source_head)
        .child(text("Match each field to a column in the CSV.").font(k.ty.ui).color(k.c.text_muted).wrap())
        .child(row().w_full().child(mode_switch))
        .child(table_rows);

    if !m.separate_amounts {
        let sign_idx = usize::from(m.amount_sign == AmountSign::PositiveIsOut);
        let sign_labels = ["Charges are negative", "Charges are positive"];
        let sign_switch = SegmentedControl::new(&sign_labels, Some(sign_idx))
            .label("Amount direction")
            .width(Some(theme::segments_width(k, &sign_labels)))
            .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
                if let Some(m) = &mut s.import.mapping {
                    m.amount_sign = if i == 1 { AmountSign::PositiveIsOut } else { AmountSign::NegativeIsOut };
                }
            })
            .build(&theme::segments(k))
            .key("import/mapping/sign");
        body = body.child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .flex_wrap()
                .child(text("Money leaving this account").font(k.ty.small).color(k.c.text_muted).w(MAP_LABEL_W))
                .child(sign_switch),
        );
    }

    if m.date_order_ambiguous {
        let order_opts = [
            SelectOption::new("mdy", "Month / Day / Year (MM/DD/YYYY)"),
            SelectOption::new("dmy", "Day / Month / Year (DD/MM/YYYY)"),
            SelectOption::new("ymd", "Year / Month / Day (YYYY-MM-DD)"),
        ];
        let cur = match m.date_order {
            DateOrder::MonthDayYear => "mdy",
            DateOrder::DayMonthYear => "dmy",
            DateOrder::YearMonthDay => "ymd",
        };
        let order_sel = Select::options("import/mapping/date-order", &order_opts)
            .label("Date order")
            .current(Some(cur))
            .open_state(&m.date_order_menu, |s| map_or_scratch(s, |m| &mut m.date_order_menu))
            .on_choose(|s: &mut App, val: &str, _: &mut Tx| {
                if let Some(m) = &mut s.import.mapping {
                    m.date_order = match val {
                        "dmy" => DateOrder::DayMonthYear,
                        "ymd" => DateOrder::YearMonthDay,
                        _ => DateOrder::MonthDayYear,
                    };
                }
            })
            .build(k, layer);
        body = body.child(
            row()
                .key("import/mapping/date-order-row")
                .w_full()
                .gap(8.0)
                .items_center()
                .child(text("Date order").font(k.ty.ui_medium).color(k.c.text_base).w(MAP_LABEL_W))
                .child(order_sel.ml(-8.0)),
        );
    }

    let built_mapping = m.to_mapping(table.headers.len());
    let valid = built_mapping.is_ok();
    let remember_note = if m.keep_account_date_order.is_some() {
        "Money will use this date order for this file and keep the account\u{2019}s saved columns.".to_owned()
    } else {
        format!("Money will remember these columns in {book}.")
    };
    body = body.child(preview_box(s, k, picker, file, table, &built_mapping)).child(
        row()
            .w_full()
            .gap(4.0)
            .items_center()
            .child(icon(&icons::LOCK, 16.0).color(k.c.icon_muted).a11y_hidden())
            .child(
                text(remember_note)
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .wrap()
                    .grow(1.0)
                    .w(0.0),
            ),
    );

    FormDialog::new("import/mapping", "Match columns")
        .open(true)
        .width(570.0)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "import/mapping"))
        .field(body)
        .error(m.error.clone())
        .cancel_label("Back")
        .submit_enabled(valid)
        .submit("Use columns", |s: &mut App, tx: &mut Tx| s.submit_column_mapping(tx))
        .on_cancel(|s: &mut App, _: &mut Tx| s.cancel_column_mapping())
        .build(k, layer);
}

#[allow(clippy::too_many_arguments)]
fn map_select_row(
    k: &Kit,
    layer: &mut Vec<El>,
    label: &str,
    key: &str,
    options: &[SelectOption],
    current: Option<usize>,
    state: &SelectState,
    lens: impl Fn(&mut App) -> &mut SelectState + Clone + 'static,
    on_pick: impl Fn(&mut App, Option<usize>) + Clone + 'static,
    first_val: String,
    last: bool,
) -> El {
    let cur = current.map(|i| i.to_string()).unwrap_or_default();
    let sel = Select::options(key, options)
        .label(format!("{label} column"))
        .current(Some(&cur))
        .open_state(state, lens)
        .on_choose(move |s: &mut App, val: &str, _: &mut Tx| on_pick(s, val.parse::<usize>().ok()))
        .build(k, layer);
    let line = row()
        .w_full()
        .min_h(38.0)
        .gap(8.0)
        .items_center()
        .child(text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).w(MAP_LABEL_W))
        .child(sel.ml(-8.0).grow(1.0).w(0.0).min_w(0.0))
        .child(
            text(first_val)
                .font(theme::tabular(k.ty.small))
                .color(k.c.text_muted)
                .w(MAP_SAMPLE_W)
                .align(Align::End)
                .single_line()
                .truncate(),
        );
    theme::row_rule(k, line, last)
}

fn preview_box(
    s: &App,
    k: &Kit,
    picker: &PickerState,
    file: &StagedFile,
    table: &CsvTable,
    mapping: &Result<ColumnMapping, String>,
) -> El {
    let sym = s.money_fmt();
    let mut box_el = col()
        .key("import/mapping/preview")
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(4.0)
        .radius(12.0)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_weak);
    match mapping {
        Err(why) => box_el = box_el.child(text(why.clone()).font(k.ty.small).color(k.c.warning.fg).wrap()),
        Ok(m) => {
            box_el = box_el.child(text(format!("Preview in {}", s.book_name())).font(k.ty.small_medium).color(k.c.text_base));
            let is_deposit_acct = matches!(file_source_kind(s, picker, file), SourceKind::Checking | SourceKind::Savings);
            match preview_mapped(&file.file_name, table, m, s.currency_symbol(), s.today, 3) {
                Ok(rows) if rows.is_empty() => {
                    box_el = box_el.child(text("No data rows to preview.").font(k.ty.small).color(k.c.text_muted));
                }
                Ok(rows) => {
                    for pr in rows {
                        match pr {
                            PreviewRow::Parsed(p) => {
                                let is_income = is_deposit_acct && p.amount.is_negative();
                                let display = if is_income { -p.amount } else { p.amount };
                                let kind = if sym.is_hidden() {
                                    "Transaction"
                                } else if is_income {
                                    "Income"
                                } else if p.amount.is_negative() {
                                    "Refund"
                                } else {
                                    "Bill"
                                };
                                let payee = if sym.is_hidden() && looks_like_amount(&p.payee, s.currency_symbol()) {
                                    crate::model::MASK.to_owned()
                                } else {
                                    p.payee
                                };
                                let amt_el = if is_income {
                                    let ink = if sym.is_hidden() { k.c.text_base } else { theme::gain(k) };
                                    text(sym.format_prefixed("+", display)).font(theme::tabular(k.ty.small_medium)).color(ink).align(Align::End).single_line()
                                } else {
                                    MoneyText::new(display, sym).style(k.ty.small_medium).build(k)
                                };
                                box_el = box_el.child(
                                    row()
                                        .w_full()
                                        .gap(8.0)
                                        .items_center()
                                        .child(text(p.date.short()).font(theme::tabular(k.ty.small)).color(k.c.text_muted).w(88.0).single_line())
                                        .child(text(payee).font(k.ty.small).color(k.c.text_base).single_line().truncate().grow(1.0).w(0.0).min_w(0.0))
                                        .child(text(kind).font(k.ty.small).color(k.c.text_muted).single_line())
                                        .child(amt_el.w(86.0)),
                                );
                            }
                            PreviewRow::Invalid { line, errors } => {
                                let msg = errors
                                    .first()
                                    .map(|e| format!("Line {line} ({}): {}", mask_if_amount(&e.field, sym), e.reason))
                                    .unwrap_or_else(|| format!("Line {line}: couldn\u{2019}t be read."));
                                box_el = box_el.child(Banner::error_alert(k, &msg));
                            }
                        }
                    }
                }
                Err(e) => box_el = box_el.child(Banner::error_alert(k, &e.to_string())),
            }
        }
    }
    box_el
}

fn map_or_scratch(s: &mut App, f: impl FnOnce(&mut MappingDialog) -> &mut SelectState) -> &mut SelectState {
    match &mut s.import.mapping {
        Some(m) => f(m),
        None => &mut s.import.scratch_select,
    }
}

fn mapping_table(s: &App) -> Option<&CsvTable> {
    let id = s.import.mapping.as_ref()?.file_id;
    s.import.picker.as_ref()?.files.iter().find(|f| f.id == id)?.table.as_ref()
}
