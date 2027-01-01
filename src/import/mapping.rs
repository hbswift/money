//! State and `impl App` actions for the "Match columns" dialog.

use rune::Tx;
use rune_kit::SelectState;

use super::files::StagedFile;
use super::picker_preview::file_source_kind;
use crate::app::App;
use crate::model::csv_import::{
    AccountLayout, AmountColumns, AmountSign, ColumnMapping, CsvTable, DateOrder, DetectedLayout,
    LayoutSignature, SourceKind, infer_date_order, parse_mapped, suggest_mapping,
};

/// State of the Match columns dialog while open over the picker.
#[derive(Clone, Debug)]
pub struct MappingDialog {
    pub file_id: u64,
    pub signature: LayoutSignature,
    pub from_change_columns: bool,
    /// When this file contradicted its account's saved date order, keep the account's saved order
    /// intact and store this file's date order on the file instead.
    pub keep_account_date_order: Option<DateOrder>,
    pub date: Option<usize>,
    pub description: Option<usize>,
    pub separate_amounts: bool,
    pub amount_col: Option<usize>,
    pub amount_sign: AmountSign,
    pub out_col: Option<usize>,
    pub in_col: Option<usize>,
    pub category: Option<usize>,
    pub date_order: DateOrder,
    pub date_order_ambiguous: bool,
    pub error: Option<String>,
    pub date_menu: SelectState,
    pub desc_menu: SelectState,
    pub amount_menu: SelectState,
    pub out_menu: SelectState,
    pub in_menu: SelectState,
    pub cat_menu: SelectState,
    pub date_order_menu: SelectState,
}

impl MappingDialog {
    pub fn for_file(
        file: &StagedFile,
        table: &CsvTable,
        signature: LayoutSignature,
        sym: &str,
        kind: SourceKind,
        existing: Option<&ColumnMapping>,
        from_change_columns: bool,
    ) -> MappingDialog {
        let (date, description, amount, category, date_order, date_order_ambiguous, keep_account_date_order) =
            if let Some(m) = existing {
                let sug = infer_date_order(
                    table.rows.iter().filter_map(|r| r.fields.get(m.date).map(String::as_str)),
                );
                let contradicted = m.contradicted_date_order(table);
                let keep_order = (file.date_order_override.is_some() || contradicted.is_some()).then_some(m.date_order);
                let initial_order = file.date_order_override.or(contradicted).unwrap_or(m.date_order);
                (
                    Some(m.date),
                    Some(m.description),
                    Some(m.amount.clone()),
                    m.category,
                    initial_order,
                    sug.is_ambiguous() || contradicted.is_some() || file.date_order_override.is_some(),
                    keep_order,
                )
            } else {
                let sug = suggest_mapping(table, sym, Some(kind));
                (
                    sug.date,
                    sug.description,
                    sug.amount,
                    sug.category,
                    sug.date_order.suggested,
                    sug.date_order.is_ambiguous(),
                    None,
                )
            };
        let (separate_amounts, amount_col, amount_sign, out_col, in_col) = match amount {
            Some(AmountColumns::Signed { column, sign }) => (false, Some(column), sign, None, None),
            Some(AmountColumns::Separate { out_column, in_column }) => {
                (true, None, AmountSign::NegativeIsOut, Some(out_column), Some(in_column))
            }
            None => (false, None, AmountSign::NegativeIsOut, None, None),
        };
        MappingDialog {
            file_id: file.id,
            signature,
            from_change_columns,
            keep_account_date_order,
            date,
            description,
            separate_amounts,
            amount_col,
            amount_sign,
            out_col,
            in_col,
            category,
            date_order,
            date_order_ambiguous,
            error: None,
            date_menu: SelectState::default(),
            desc_menu: SelectState::default(),
            amount_menu: SelectState::default(),
            out_menu: SelectState::default(),
            in_menu: SelectState::default(),
            cat_menu: SelectState::default(),
            date_order_menu: SelectState::default(),
        }
    }

    pub fn refresh_date_order(&mut self, table: &CsvTable) {
        let Some(col) = self.date else {
            self.date_order_ambiguous = false;
            return;
        };
        let sug = infer_date_order(table.rows.iter().filter_map(|r| r.fields.get(col).map(String::as_str)));
        self.date_order = sug.suggested;
        self.date_order_ambiguous = sug.is_ambiguous();
    }

    pub fn to_mapping(&self, column_count: usize) -> Result<ColumnMapping, String> {
        let Some(date) = self.date else { return Err("Choose the Date column.".into()) };
        let Some(description) = self.description else { return Err("Choose the Payee or description column.".into()) };
        let amount = if self.separate_amounts {
            let Some(out_column) = self.out_col else { return Err("Choose the Money out column.".into()) };
            let Some(in_column) = self.in_col else { return Err("Choose the Money in column.".into()) };
            AmountColumns::Separate { out_column, in_column }
        } else {
            let Some(column) = self.amount_col else { return Err("Choose the Amount column.".into()) };
            AmountColumns::Signed { column, sign: self.amount_sign }
        };
        let mapping = ColumnMapping { date, description, amount, date_order: self.date_order, category: self.category };
        mapping.validate(column_count).map_err(|e| e.to_string())?;
        Ok(mapping)
    }
}

impl App {
    pub fn open_column_mapping(&mut self, file_id: u64, from_change_columns: bool) {
        let Some(picker) = &self.import.picker else { return };
        let Some(file) = picker.files.iter().find(|f| f.id == file_id) else { return };
        if file.needs_account_confirmation() {
            return;
        }
        let Some(table) = &file.table else { return };
        let Some(DetectedLayout::Unfamiliar { signature }) = picker.effective_detected(file) else {
            return;
        };
        let existing = picker.raw_mapping_for_file(file);
        let kind = file_source_kind(self, picker, file);
        self.import.mapping = Some(MappingDialog::for_file(
            file,
            table,
            signature,
            self.currency_symbol(),
            kind,
            existing,
            from_change_columns,
        ));
    }

    pub fn cancel_column_mapping(&mut self) {
        self.import.mapping = None;
    }

    pub fn submit_column_mapping(&mut self, tx: &mut Tx) {
        let Some(map) = self.import.mapping.clone() else { return };
        let col_count = self
            .import
            .picker
            .as_ref()
            .and_then(|p| p.files.iter().find(|f| f.id == map.file_id))
            .and_then(|f| f.table.as_ref())
            .map_or(0, |t| t.headers.len());
        let mapping = match map.to_mapping(col_count) {
            Ok(m) => m,
            Err(why) => {
                if let Some(m) = &mut self.import.mapping {
                    m.error = Some(why);
                }
                return;
            }
        };
        if let Some(picker) = &mut self.import.picker {
            let parsed_rows = picker
                .files
                .iter()
                .find(|f| f.id == map.file_id)
                .and_then(|f| {
                    parse_mapped(&f.file_name, f.table.as_ref()?, &mapping, self.data.symbol(), self.today)
                        .ok()
                        .map(|p| p.rows)
                })
                .unwrap_or_default();
            // Re-suggest ONLY this file before recording the layout so if it moves to an existing
            // account by its rows, any other unconfirmed file on the old staged account keeps no
            // mapping of its own. When correcting a saved account via Change columns, write the
            // correction directly to that account without re-suggesting.
            let on_saved_account = picker
                .files
                .iter()
                .find(|f| f.id == map.file_id)
                .and_then(|f| picker.file_existing_account_id(f))
                .is_some();
            if !(map.from_change_columns && on_saved_account) {
                picker.resuggest_after_mapping(map.file_id, &parsed_rows, &self.data);
            }
            let needs_choice = picker
                .files
                .iter()
                .find(|f| f.id == map.file_id)
                .is_some_and(StagedFile::needs_account_confirmation);
            if needs_choice {
                if let Some(f) = picker.files.iter_mut().find(|f| f.id == map.file_id) {
                    f.pending_mapping = Some((map.signature.clone(), mapping));
                    f.date_order_override = None;
                }
                picker.reparse_file(map.file_id, &self.data, self.today);
            } else if let Some(saved_order) = map.keep_account_date_order {
                let file_order = mapping.date_order;
                if let Some(f) = picker.files.iter_mut().find(|f| f.id == map.file_id) {
                    f.pending_mapping = None;
                    f.date_order_override = (file_order != saved_order).then_some(file_order);
                }
                let mut acct_mapping = mapping;
                acct_mapping.date_order = saved_order;
                if let Some(aid) =
                    picker.files.iter().find(|f| f.id == map.file_id).and_then(|f| f.account)
                {
                    let changed = picker.account(aid).is_some_and(|a| {
                        a.mapping_for(&map.signature) != Some(&acct_mapping)
                    });
                    if changed {
                        if let Some(acct) = picker.account_mut(aid) {
                            acct.record_layout(AccountLayout::Mapped {
                                signature: map.signature.clone(),
                                mapping: acct_mapping,
                            });
                        }
                        picker.reparse_account_files(aid, &self.data, self.today);
                    } else {
                        picker.reparse_file(map.file_id, &self.data, self.today);
                    }
                }
            } else {
                if let Some(f) = picker.files.iter_mut().find(|f| f.id == map.file_id) {
                    f.pending_mapping = None;
                    f.date_order_override = None;
                }
                if let Some(aid) =
                    picker.files.iter().find(|f| f.id == map.file_id).and_then(|f| f.account)
                {
                    if let Some(acct) = picker.account_mut(aid) {
                        acct.record_layout(AccountLayout::Mapped {
                            signature: map.signature.clone(),
                            mapping,
                        });
                    }
                    picker.reparse_account_files(aid, &self.data, self.today);
                }
            }
            picker.prune_unused_new_accounts();
            picker.error = None;
        }
        self.import.mapping = None;
        if !map.from_change_columns {
            self.continue_csv_picker(tx);
        }
    }
}
