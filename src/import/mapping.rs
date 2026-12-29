//! State and `impl App` actions for the "Match columns" dialog.

use rune::Tx;
use rune_kit::SelectState;

use super::files::StagedFile;
use crate::app::App;
use crate::model::csv_import::{
    AmountColumns, AmountSign, ColumnMapping, CsvTable, DateOrder, DetectedLayout, LayoutSignature,
    infer_date_order, suggest_mapping,
};

/// State of the Match columns dialog while open over the picker.
#[derive(Clone, Debug)]
pub struct MappingDialog {
    pub file_id: u64,
    pub signature: LayoutSignature,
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
    pub fn for_file(file: &StagedFile, table: &CsvTable, signature: LayoutSignature, sym: &str) -> MappingDialog {
        let sug = suggest_mapping(table, sym);
        let (separate_amounts, amount_col, amount_sign, out_col, in_col) = match sug.amount {
            Some(AmountColumns::Signed { column, sign }) => (false, Some(column), sign, None, None),
            Some(AmountColumns::Separate { out_column, in_column }) => {
                (true, None, AmountSign::NegativeIsOut, Some(out_column), Some(in_column))
            }
            None => (false, None, AmountSign::NegativeIsOut, None, None),
        };
        MappingDialog {
            file_id: file.id,
            signature,
            date: sug.date,
            description: sug.description,
            separate_amounts,
            amount_col,
            amount_sign,
            out_col,
            in_col,
            category: sug.category,
            date_order: sug.date_order.suggested,
            date_order_ambiguous: sug.date_order.is_ambiguous(),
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
    pub fn open_column_mapping(&mut self, file_id: u64) {
        let Some(picker) = &self.import.picker else { return };
        let Some(file) = picker.files.iter().find(|f| f.id == file_id) else { return };
        let Some(table) = &file.table else { return };
        let Some(DetectedLayout::Unfamiliar { signature }) = &file.detected else { return };
        self.import.mapping = Some(MappingDialog::for_file(file, table, signature.clone(), self.symbol()));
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
            picker.pending_mappings.insert(map.signature.clone(), mapping);
            let matching_ids: Vec<u64> = picker
                .files
                .iter()
                .filter(|f| matches!(&f.detected, Some(DetectedLayout::Unfamiliar { signature }) if *signature == map.signature))
                .map(|f| f.id)
                .collect();
            for fid in matching_ids {
                picker.reparse_file(fid, &self.data, self.today);
            }
        }
        self.import.mapping = None;
        self.continue_csv_picker(tx);
    }
}
