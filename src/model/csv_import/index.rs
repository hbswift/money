//! Indexed lookup helpers for CSV import recomputation and normalization.

use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::HashSet;

use super::state::IncomeCandidateKey;
use super::state::ReviewContext;
use super::state::ReviewRow;
use super::state::RowDecision;
use super::state::RowState;
use super::types::HandledOutcome;
use super::types::HandledRow;
use super::types::IdentityRef;
use super::types::ImportFile;
use super::types::ImportFileId;
use super::types::ImportRowId;
use super::types::RowIdentity;
use super::types::SourceAccountId;
use crate::model::BillId;
use crate::model::Date;
use crate::model::Money;
use crate::model::ReceiptId;
use crate::model::schedules::ScheduledOrigin;

/// Collapses runs of whitespace to single ASCII spaces without allocating when already clean.
pub(crate) fn collapse_whitespace_cow(s: &str) -> Cow<'_, str> {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return Cow::Borrowed("");
    }
    let clean = s.is_ascii()
        && bytes[0] != b' '
        && bytes[bytes.len() - 1] != b' '
        && !bytes.iter().any(|&b| matches!(b, b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
        && !bytes.windows(2).any(|w| w == b"  ");
    if clean {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for word in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    Cow::Owned(out)
}

/// On-demand index over `&[HandledRow]` filtered to the `(account, date, amount)` slots present
/// in the current import review.
pub(crate) struct HandledIndex<'a> {
    by_slot: HashMap<(SourceAccountId, Date, Money), Vec<&'a HandledRow>>,
}

impl<'a> HandledIndex<'a> {
    pub fn build_for(
        handled: &'a [HandledRow],
        wanted: &HashSet<(SourceAccountId, Date, Money)>,
    ) -> Self {
        let mut by_slot: HashMap<(SourceAccountId, Date, Money), Vec<&'a HandledRow>> =
            HashMap::with_capacity(wanted.len().min(handled.len()));
        for h in handled {
            let slot = (h.source_account, h.date, h.amount);
            if wanted.contains(&slot) {
                by_slot.entry(slot).or_default().push(h);
            }
        }
        for list in by_slot.values_mut() {
            if list.len() > 1 {
                list.sort_by_key(|h| h.handled_on);
            }
        }
        HandledIndex { by_slot }
    }

    pub fn nth_ref(
        &self,
        source_account: SourceAccountId,
        date: Date,
        amount: Money,
        desc: &str,
        occurrence: usize,
    ) -> Option<&'a HandledRow> {
        let list = self.by_slot.get(&(source_account, date, amount))?;
        list.iter().copied().filter(|h| h.description == desc).nth(occurrence)
    }
}

pub(crate) struct FileCoverage<'a> {
    account: SourceAccountId,
    min_date: Date,
    max_date: Date,
    counts: HashMap<(SourceAccountId, Date, Money, Cow<'a, str>), usize>,
}

pub(crate) fn file_coverage<'a>(files: &'a [ImportFile]) -> Vec<FileCoverage<'a>> {
    files
        .iter()
        .filter_map(|f| {
            let min_date = f.rows.iter().map(|r| r.date).min()?;
            let max_date = f.rows.iter().map(|r| r.date).max()?;
            let mut counts: HashMap<(SourceAccountId, Date, Money, Cow<'a, str>), usize> =
                HashMap::with_capacity(f.rows.len());
            for r in &f.rows {
                let key = (f.source_account, r.date, r.amount, collapse_whitespace_cow(&r.original_description));
                *counts.entry(key).or_insert(0) += 1;
            }
            Some(FileCoverage { account: f.source_account, min_date, max_date, counts })
        })
        .collect()
}

pub(crate) fn excluded_imported_bills(
    coverage: &[FileCoverage<'_>],
    ctx: &ReviewContext<'_>,
) -> HashSet<BillId> {
    if ctx.handled.is_empty() {
        return HashSet::new();
    }
    let mut by_identity: HashMap<IdentityRef<'_>, Vec<(Date, BillId)>> = HashMap::new();
    for h in ctx.handled {
        match h.outcome {
            HandledOutcome::Bill(bid) | HandledOutcome::ExistingBill(bid) => {
                by_identity.entry(h.identity_ref()).or_default().push((h.handled_on, bid));
            }
            _ => {}
        }
    }
    excluded_from_coverage(coverage, by_identity)
}

/// Returns `(excluded_receipts, excluded_schedules)` under the coverage rule, counting handled
/// receipts and scheduled slots of one identity together, and also excluding any receipt whose
/// `scheduled_origin` belongs to an excluded scheduled slot.
pub(crate) fn excluded_imported_income(
    coverage: &[FileCoverage<'_>],
    ctx: &ReviewContext<'_>,
) -> (HashSet<ReceiptId>, HashSet<ScheduledOrigin>) {
    if ctx.handled.is_empty() {
        return (HashSet::new(), HashSet::new());
    }
    let mut by_id: HashMap<IdentityRef<'_>, Vec<(Date, IncomeCandidateKey)>> = HashMap::new();
    for h in ctx.handled {
        let key = match h.outcome {
            HandledOutcome::Receipt(rid) | HandledOutcome::ExistingReceipt(rid) => {
                IncomeCandidateKey::Receipt(rid)
            }
            HandledOutcome::ScheduledIncome { schedule, nominal } => {
                IncomeCandidateKey::Schedule { schedule, nominal }
            }
            _ => continue,
        };
        by_id.entry(h.identity_ref()).or_default().push((h.handled_on, key));
    }
    let mut receipts = HashSet::new();
    let mut schedules = HashSet::new();
    for key in excluded_from_coverage(coverage, by_id) {
        match key {
            IncomeCandidateKey::Receipt(rid) => { receipts.insert(rid); }
            IncomeCandidateKey::Schedule { schedule, nominal } => {
                schedules.insert(ScheduledOrigin { schedule, nominal });
            }
        }
    }
    if !schedules.is_empty() {
        for r in &ctx.data.receipts {
            if r.scheduled_origin.is_some_and(|o| schedules.contains(&o)) {
                receipts.insert(r.id);
            }
        }
    }
    (receipts, schedules)
}

fn excluded_from_coverage<Id: Copy + Ord + std::hash::Hash>(
    coverage: &[FileCoverage<'_>],
    by_identity: HashMap<IdentityRef<'_>, Vec<(Date, Id)>>,
) -> HashSet<Id> {
    let mut excluded = HashSet::new();
    for (id, mut list) in by_identity {
        if list.len() > 1 {
            list.sort_unstable();
        }
        match max_present_in_covering_files(coverage, id) {
            None => excluded.extend(list.into_iter().map(|(_, rid)| rid)),
            Some(present) => excluded.extend(list.into_iter().take(present).map(|(_, rid)| rid)),
        }
    }
    excluded
}

fn max_present_in_covering_files(coverage: &[FileCoverage<'_>], id: IdentityRef<'_>) -> Option<usize> {
    let (account, date, amount, desc) = id;
    let mut covered = false;
    let mut max_present = 0usize;
    let key = (account, date, amount, Cow::Borrowed(desc));
    for fc in coverage {
        if fc.account == account && fc.min_date <= date && date <= fc.max_date {
            covered = true;
            max_present = max_present.max(fc.counts.get(&key).copied().unwrap_or(0));
        }
    }
    covered.then_some(max_present)
}

/// Re-hydrates `rows` against `files` in place using borrowed descriptions, preserving existing
/// row ids and user decisions while collapsing same-account overlaps. Returns collapsed count.
pub(crate) fn sync_rows_from_files(
    files: &[ImportFile],
    rows: &mut Vec<ReviewRow>,
    next_row_id: &mut u64,
) -> usize {
    let mut by_slot: HashMap<(ImportFileId, usize), ReviewRow> =
        HashMap::with_capacity(rows.len());
    for row in rows.drain(..) {
        by_slot.entry((row.file, row.row_index)).or_insert(row);
    }
    type SlotKey<'a> = (SourceAccountId, Date, Money, Cow<'a, str>, usize);
    let mut target: HashMap<SlotKey<'_>, (ImportFileId, usize, usize, bool)> = HashMap::new();
    let mut existing_by_key: HashMap<SlotKey<'_>, ReviewRow> =
        HashMap::with_capacity(by_slot.len());
    let mut order: Vec<SlotKey<'_>> = Vec::new();
    let mut total_file_rows = 0usize;

    for (file_idx, file) in files.iter().enumerate() {
        let mut per_file_counts: HashMap<(Date, Money, Cow<'_, str>), usize> =
            HashMap::with_capacity(file.rows.len());
        for (row_index, parsed) in file.rows.iter().enumerate() {
            total_file_rows += 1;
            let desc = collapse_whitespace_cow(&parsed.original_description);
            let occ = per_file_counts.entry((parsed.date, parsed.amount, desc.clone())).or_insert(0);
            let key = (file.source_account, parsed.date, parsed.amount, desc, *occ);
            *occ += 1;
            if let Some(old) = by_slot.remove(&(file.id, row_index)) {
                existing_by_key.entry(key.clone()).or_insert(old);
            }
            let has_cat = parsed.bank_category.is_some();
            match target.get_mut(&key) {
                Some(slot) => {
                    if !slot.3 && has_cat {
                        *slot = (file.id, file_idx, row_index, true);
                    }
                }
                None => {
                    order.push(key.clone());
                    target.insert(key, (file.id, file_idx, row_index, has_cat));
                }
            }
        }
    }
    let mut next_rows = Vec::with_capacity(order.len());
    for key in order {
        let Some((file_id, file_idx, row_index, _)) = target.remove(&key) else { continue };
        let source_account = key.0;
        let occurrence = key.4;
        if let Some(mut old) = existing_by_key.remove(&key) {
            old.file = file_id;
            old.file_idx = file_idx;
            old.row_index = row_index;
            old.source_account = source_account;
            old.occurrence = occurrence;
            next_rows.push(old);
        } else {
            let id = ImportRowId((*next_row_id).max(1));
            *next_row_id = id.0.saturating_add(1);
            next_rows.push(ReviewRow {
                id,
                file: file_id,
                row_index,
                decision: RowDecision::default(),
                file_idx,
                source_account,
                occurrence,
                state: RowState::default(),
                debt: None,
            });
        }
    }
    *rows = next_rows;
    total_file_rows.saturating_sub(rows.len())
}

pub(crate) fn index_existing_rows(
    files: &[ImportFile],
    rows: &mut Vec<ReviewRow>,
) -> HashMap<(RowIdentity, usize), ReviewRow> {
    let mut key_by_slot: HashMap<(ImportFileId, usize), (RowIdentity, usize)> = HashMap::new();
    for file in files {
        let mut per_file_counts: HashMap<RowIdentity, usize> = HashMap::new();
        for (row_index, parsed) in file.rows.iter().enumerate() {
            let identity = RowIdentity::from_parsed(file.source_account, parsed);
            let occ = per_file_counts.entry(identity.clone()).or_insert(0);
            key_by_slot.insert((file.id, row_index), (identity, *occ));
            *occ += 1;
        }
    }
    let mut by_key = HashMap::with_capacity(rows.len());
    for row in rows.drain(..) {
        if let Some(key) = key_by_slot.get(&(row.file, row.row_index)) {
            by_key.entry(key.clone()).or_insert(row);
        }
    }
    by_key
}

pub(crate) fn rebuild_rows_from_files(
    files: &[ImportFile],
    rows: &mut Vec<ReviewRow>,
    next_row_id: &mut u64,
    mut existing_by_key: HashMap<(RowIdentity, usize), ReviewRow>,
) -> usize {
    let mut target: HashMap<(RowIdentity, usize), (ImportFileId, usize, usize, bool)> =
        HashMap::new();
    let mut order: Vec<(RowIdentity, usize)> = Vec::new();
    let mut total_file_rows = 0usize;

    for (file_idx, file) in files.iter().enumerate() {
        let mut per_file_counts: HashMap<RowIdentity, usize> = HashMap::new();
        for (row_index, parsed) in file.rows.iter().enumerate() {
            total_file_rows += 1;
            let identity = RowIdentity::from_parsed(file.source_account, parsed);
            let occ = per_file_counts.entry(identity.clone()).or_insert(0);
            let key = (identity, *occ);
            *occ += 1;
            let has_cat = parsed.bank_category.is_some();

            match target.get_mut(&key) {
                Some(slot) => {
                    if !slot.3 && has_cat {
                        *slot = (file.id, file_idx, row_index, true);
                    }
                }
                None => {
                    order.push(key.clone());
                    target.insert(key, (file.id, file_idx, row_index, has_cat));
                }
            }
        }
    }

    for key in order {
        let Some((file_id, file_idx, row_index, _)) = target.remove(&key) else { continue };
        let (identity, occurrence) = key;
        let source_account = identity.source_account;
        if let Some(mut old) = existing_by_key.remove(&(identity, occurrence)) {
            old.file = file_id;
            old.file_idx = file_idx;
            old.row_index = row_index;
            old.source_account = source_account;
            old.occurrence = occurrence;
            rows.push(old);
        } else {
            let id = ImportRowId((*next_row_id).max(1));
            *next_row_id = id.0.saturating_add(1);
            rows.push(ReviewRow {
                id,
                file: file_id,
                row_index,
                decision: RowDecision::default(),
                file_idx,
                source_account,
                occurrence,
                state: RowState::default(),
                debt: None,
            });
        }
    }
    total_file_rows.saturating_sub(rows.len())
}
