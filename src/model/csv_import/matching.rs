//! Indexed bill duplicate matching and deposit/schedule matching.
//!
//! Both matchers index by exact cent amount and sort by date (binary search over ±5 days) so
//! 5,000 import rows against 20,000 bills run in milliseconds without quadratic scans. Every row
//! receives all unclaimed candidates in its window ranked best-first (name similarity, then
//! nearest date); one-bill-per-row exclusivity is enforced by the person's choices (`locked_*`).

use std::collections::HashMap;
use std::collections::HashSet;

use super::parse::ParsedRow;
use super::state::BillCandidate;
use super::state::IncomeCandidate;
use super::state::IncomeCandidateKey;
use super::state::ReviewContext;
use super::state::ReviewRow;
use super::types::HandledOutcome;
use super::types::IdentityRef;
use super::types::ImportFile;
use super::types::ImportRowId;
use super::types::RowIdentity;
use super::types::SourceAccountId;
use super::types::collapse_whitespace;
use crate::model::Bill;
use crate::model::BillId;
use crate::model::Date;
use crate::model::Money;
use crate::model::ReceiptId;
use crate::model::payees;
use crate::model::schedules::ScheduledOrigin;

/// Maximum date difference in calendar days for transfers, bill duplicates, and deposits.
pub const MATCH_WINDOW_DAYS: i64 = 5;

/// Cap on stored candidates per row so adversarial equal-amount sets stay bounded in memory.
pub const MAX_DUPLICATE_CANDIDATES: usize = 25;

/// Resolves a [`ReviewRow`]'s parsed row from `files` in O(1).
pub(crate) fn row_parsed<'a>(files: &'a [ImportFile], row: &ReviewRow) -> Option<&'a ParsedRow> {
    files.get(row.file_idx).and_then(|f| f.rows.get(row.row_index))
}

/// Finds all unclaimed eligible existing bills within ±5 days for each bill/refund row, ranked
/// best-first by payee similarity then nearest date (brief decision 6).
pub(crate) fn match_bill_duplicates(
    files: &[ImportFile],
    rows: &[ReviewRow],
    eligible_rows: &[usize],
    ctx: &ReviewContext<'_>,
    locked_bills: &HashSet<BillId>,
) -> HashMap<ImportRowId, Vec<BillCandidate>> {
    if eligible_rows.is_empty() || ctx.data.bills.is_empty() {
        return HashMap::new();
    }
    let excluded = excluded_imported_bills(files, ctx);
    let mut bills_by_amount: HashMap<Money, Vec<&Bill>> = HashMap::new();
    for bill in &ctx.data.bills {
        if excluded.contains(&bill.id) || locked_bills.contains(&bill.id) {
            continue;
        }
        bills_by_amount.entry(bill.amount).or_default().push(bill);
    }
    for list in bills_by_amount.values_mut() {
        list.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.id.cmp(&b.id)));
    }

    let mut out = HashMap::new();
    for &idx in eligible_rows {
        let row = &rows[idx];
        let Some(parsed) = row_parsed(files, row) else { continue };
        let Some(bills) = bills_by_amount.get(&parsed.amount) else { continue };
        let lo = bills.partition_point(|b| b.date < parsed.date.add_days(-MATCH_WINDOW_DAYS));
        let mut ranked: Vec<(u64, Date, BillId, &Bill)> = Vec::new();
        for &b in &bills[lo..] {
            if b.date > parsed.date.add_days(MATCH_WINDOW_DAYS) {
                break;
            }
            if row.decision.dismissed_bills.contains(&b.id) {
                continue;
            }
            let diff = parsed.date.days_until(b.date).abs();
            ranked.push((edge_cost(row.display_payee(parsed), &b.payee, diff, 0), b.date, b.id, b));
        }
        if ranked.is_empty() {
            continue;
        }
        if ranked.len() > MAX_DUPLICATE_CANDIDATES {
            ranked.select_nth_unstable_by(MAX_DUPLICATE_CANDIDATES, |a, b| {
                a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2))
            });
            ranked.truncate(MAX_DUPLICATE_CANDIDATES);
        }
        ranked.sort_by(|a, b| {
            a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2))
        });

        let candidates = ranked
            .into_iter()
            .map(|(_, _, _, b)| BillCandidate {
                bill: b.id,
                date: b.date,
                payee: b.payee.clone(),
                category: b.category,
                amount: b.amount,
            })
            .collect();
        out.insert(row.id, candidates);
    }
    out
}

/// Finds all unclaimed matching receipts, held schedule matches, and upcoming/unsettled scheduled
/// payments within ±5 days for each checking/savings deposit row, best-first (brief decision 9).
pub(crate) fn match_deposit_candidates(
    files: &[ImportFile],
    rows: &[ReviewRow],
    deposit_rows: &[usize],
    ctx: &ReviewContext<'_>,
    locked_income: &HashSet<IncomeCandidateKey>,
) -> HashMap<ImportRowId, Vec<IncomeCandidate>> {
    if deposit_rows.is_empty() {
        return HashMap::new();
    }
    let Some(min_date) = deposit_rows.iter().filter_map(|&i| row_parsed(files, &rows[i]).map(|p| p.date)).min() else {
        return HashMap::new();
    };
    let Some(max_date) = deposit_rows.iter().filter_map(|&i| row_parsed(files, &rows[i]).map(|p| p.date)).max() else {
        return HashMap::new();
    };
    let all_candidates = collect_income_candidates(
        files,
        ctx,
        min_date.add_days(-MATCH_WINDOW_DAYS),
        max_date.add_days(MATCH_WINDOW_DAYS),
        locked_income,
    );
    if all_candidates.is_empty() {
        return HashMap::new();
    }

    let mut cands_by_amount: HashMap<Money, Vec<IncomeCandidate>> = HashMap::new();
    for c in all_candidates {
        cands_by_amount.entry(c.amount()).or_default().push(c);
    }
    for list in cands_by_amount.values_mut() {
        list.sort_by(|a, b| a.date().cmp(&b.date()).then_with(|| a.key().cmp(&b.key())));
    }

    let mut out = HashMap::new();
    for &idx in deposit_rows {
        let row = &rows[idx];
        let Some(parsed) = row_parsed(files, row) else { continue };
        let income_amt = -parsed.amount;
        let Some(cands) = cands_by_amount.get(&income_amt) else { continue };
        let lo = cands.partition_point(|c| c.date() < parsed.date.add_days(-MATCH_WINDOW_DAYS));
        let mut ranked: Vec<(u64, Date, IncomeCandidateKey, &IncomeCandidate)> = Vec::new();
        for c in &cands[lo..] {
            if c.date() > parsed.date.add_days(MATCH_WINDOW_DAYS) {
                break;
            }
            if row.decision.dismissed_income.contains(&c.key()) {
                continue;
            }
            let diff = parsed.date.days_until(c.date()).abs();
            ranked.push((
                edge_cost(row.display_payee(parsed), c.source(), diff, income_kind_tiebreak(c)),
                c.date(),
                c.key(),
                c,
            ));
        }
        if ranked.is_empty() {
            continue;
        }
        if ranked.len() > MAX_DUPLICATE_CANDIDATES {
            ranked.select_nth_unstable_by(MAX_DUPLICATE_CANDIDATES, |a, b| {
                a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2))
            });
            ranked.truncate(MAX_DUPLICATE_CANDIDATES);
        }
        ranked.sort_by(|a, b| {
            a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2))
        });

        let list = ranked.into_iter().map(|(_, _, _, c)| c.clone()).collect();
        out.insert(row.id, list);
    }
    out
}

fn income_kind_tiebreak(c: &IncomeCandidate) -> u64 {
    match c {
        IncomeCandidate::Receipt { .. } => 0,
        IncomeCandidate::HeldScheduleMatch { .. } => 1,
        IncomeCandidate::UpcomingSchedule { .. } => 2,
    }
}

/// Collects every receipt, held schedule match, and upcoming/unsettled scheduled payment in
/// `[from, to]`, excluding imported receipts unless missing from a covering file of that account.
pub(crate) fn collect_income_candidates(
    files: &[ImportFile],
    ctx: &ReviewContext<'_>,
    from: Date,
    to: Date,
    locked_income: &HashSet<IncomeCandidateKey>,
) -> Vec<IncomeCandidate> {
    let (excluded_receipts, excluded_schedules) = excluded_imported_income(files, ctx);
    let mut out = Vec::new();

    for r in &ctx.data.receipts {
        if r.date < from || r.date > to {
            continue;
        }
        if excluded_receipts.contains(&r.id)
            || locked_income.contains(&IncomeCandidateKey::Receipt(r.id))
        {
            continue;
        }
        out.push(IncomeCandidate::Receipt {
            id: r.id,
            date: r.date,
            source: r.source.clone(),
            amount: r.amount,
            scheduled: r.scheduled_origin.is_some(),
        });
    }

    for (schedule, pm) in ctx.data.all_pending_matches() {
        if pm.date < from || pm.date > to {
            continue;
        }
        let origin = ScheduledOrigin { schedule, nominal: pm.nominal };
        if excluded_schedules.contains(&origin)
            || locked_income.contains(&IncomeCandidateKey::Schedule { schedule, nominal: pm.nominal })
        {
            continue;
        }
        out.push(IncomeCandidate::HeldScheduleMatch {
            schedule,
            nominal: pm.nominal,
            date: pm.date,
            source: pm.source,
            amount: pm.amount,
        });
    }

    let dup_ids = ctx.data.duplicate_schedule_ids();
    let existing_origins: HashSet<ScheduledOrigin> =
        ctx.data.receipts.iter().filter_map(|r| r.scheduled_origin).collect();

    for sc in &ctx.data.income_schedules {
        if !sc.is_valid() || dup_ids.contains(&sc.id) {
            continue;
        }
        let mut seen: HashSet<Date> = HashSet::new();
        let can_emit = |nominal: Date, seen: &mut HashSet<Date>| {
            let origin = ScheduledOrigin { schedule: sc.id, nominal };
            let key = IncomeCandidateKey::Schedule { schedule: sc.id, nominal };
            !existing_origins.contains(&origin)
                && !excluded_schedules.contains(&origin)
                && !locked_income.contains(&key)
                && seen.insert(nominal)
        };

        for occ in sc.upcoming_in(ctx.today, from, to) {
            if !occ.skipped && can_emit(occ.nominal, &mut seen) {
                out.push(IncomeCandidate::UpcomingSchedule {
                    schedule: sc.id,
                    nominal: occ.nominal,
                    date: occ.date,
                    source: occ.source,
                    amount: occ.amount,
                });
            }
        }

        let ex_nominals: HashSet<Date> = sc.exceptions.iter().map(|e| e.nominal).collect();
        let reg_start = match sc.processed_through {
            Some(pt) => pt.checked_add_days(1).map(|d| d.max(sc.first_date)),
            None => Some(sc.first_date),
        };
        if let Some(start) = reg_start {
            let eff_from = start.max(from);
            let eff_to = to.min(ctx.today);
            if eff_from <= eff_to {
                for nominal in sc.nominal_slots_in(eff_from, eff_to) {
                    if !ex_nominals.contains(&nominal)
                        && !sc.is_consumed_early(nominal)
                        && !sc.has_pending(nominal)
                        && can_emit(nominal, &mut seen)
                    {
                        out.push(IncomeCandidate::UpcomingSchedule {
                            schedule: sc.id,
                            nominal,
                            date: nominal,
                            source: sc.source.clone(),
                            amount: sc.amount,
                        });
                    }
                }
            }
        }
        for ex in &sc.exceptions {
            let eff = ex.effective_date();
            if !ex.skipped
                && eff <= ctx.today
                && eff >= from
                && eff <= to
                && sc.end_date.is_none_or(|e| eff <= e)
                && !sc.is_consumed_early(ex.nominal)
                && !sc.has_pending(ex.nominal)
                && can_emit(ex.nominal, &mut seen)
            {
                out.push(IncomeCandidate::UpcomingSchedule {
                    schedule: sc.id,
                    nominal: ex.nominal,
                    date: eff,
                    source: sc.source.clone(),
                    amount: ex.amount.unwrap_or(sc.amount),
                });
            }
        }
    }
    out
}

pub(crate) fn excluded_imported_bills(
    files: &[ImportFile],
    ctx: &ReviewContext<'_>,
) -> HashSet<BillId> {
    let coverage = file_coverage(files);
    let mut by_identity: HashMap<IdentityRef<'_>, Vec<(Date, BillId)>> = HashMap::new();
    for h in ctx.handled {
        match h.outcome {
            HandledOutcome::Bill(bid) | HandledOutcome::ExistingBill(bid) => {
                by_identity.entry(h.identity_ref()).or_default().push((h.handled_on, bid));
            }
            _ => {}
        }
    }
    excluded_from_coverage(&coverage, by_identity)
}

/// Returns `(excluded_receipts, excluded_schedules)` under the coverage rule, also excluding any
/// receipt whose `scheduled_origin` was claimed by an earlier import's `ScheduledIncome`.
pub(crate) fn excluded_imported_income(
    files: &[ImportFile],
    ctx: &ReviewContext<'_>,
) -> (HashSet<ReceiptId>, HashSet<ScheduledOrigin>) {
    let coverage = file_coverage(files);
    let mut rec_by_id: HashMap<IdentityRef<'_>, Vec<(Date, ReceiptId)>> = HashMap::new();
    let mut sched_by_id: HashMap<IdentityRef<'_>, Vec<_>> = HashMap::new();
    for h in ctx.handled {
        match h.outcome {
            HandledOutcome::Receipt(rid) | HandledOutcome::ExistingReceipt(rid) => {
                rec_by_id.entry(h.identity_ref()).or_default().push((h.handled_on, rid));
            }
            HandledOutcome::ScheduledIncome { schedule, nominal } => {
                sched_by_id
                    .entry(h.identity_ref())
                    .or_default()
                    .push((h.handled_on, (schedule, nominal)));
            }
            _ => {}
        }
    }
    let mut receipts = excluded_from_coverage(&coverage, rec_by_id);
    let schedules: HashSet<ScheduledOrigin> = excluded_from_coverage(&coverage, sched_by_id)
        .into_iter()
        .map(|(schedule, nominal)| ScheduledOrigin { schedule, nominal })
        .collect();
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
    coverage: &[FileCoverage],
    by_identity: HashMap<IdentityRef<'_>, Vec<(Date, Id)>>,
) -> HashSet<Id> {
    let mut excluded = HashSet::new();
    for (id, mut list) in by_identity {
        list.sort_unstable();
        match max_present_in_covering_files(coverage, id) {
            None => excluded.extend(list.into_iter().map(|(_, rid)| rid)),
            Some(present) => excluded.extend(list.into_iter().take(present).map(|(_, rid)| rid)),
        }
    }
    excluded
}

struct FileCoverage {
    account: SourceAccountId,
    min_date: Date,
    max_date: Date,
    counts: HashMap<RowIdentity, usize>,
}

fn file_coverage(files: &[ImportFile]) -> Vec<FileCoverage> {
    files
        .iter()
        .filter_map(|f| {
            let min_date = f.rows.iter().map(|r| r.date).min()?;
            let max_date = f.rows.iter().map(|r| r.date).max()?;
            let mut counts: HashMap<RowIdentity, usize> = HashMap::new();
            for r in &f.rows {
                *counts.entry(RowIdentity::from_parsed(f.source_account, r)).or_insert(0) += 1;
            }
            Some(FileCoverage { account: f.source_account, min_date, max_date, counts })
        })
        .collect()
}

fn max_present_in_covering_files(coverage: &[FileCoverage], id: IdentityRef<'_>) -> Option<usize> {
    let (account, date, amount, desc) = id;
    let mut covered = false;
    let mut max_present = 0usize;
    let mut owned: Option<RowIdentity> = None;
    for fc in coverage {
        if fc.account == account && fc.min_date <= date && date <= fc.max_date {
            covered = true;
            let key = owned.get_or_insert_with(|| RowIdentity {
                source_account: account,
                date,
                amount,
                description: desc.to_owned(),
            });
            max_present = max_present.max(fc.counts.get(key).copied().unwrap_or(0));
        }
    }
    covered.then_some(max_present)
}

pub(crate) fn canonical_row_cmp(
    files: &[ImportFile],
    a: &ReviewRow,
    b: &ReviewRow,
) -> std::cmp::Ordering {
    let pa = row_parsed(files, a);
    let pb = row_parsed(files, b);
    pa.map(|p| p.date)
        .cmp(&pb.map(|p| p.date))
        .then_with(|| a.source_account.cmp(&b.source_account))
        .then_with(|| {
            let da = pa.map(|p| collapse_whitespace(&p.original_description));
            let db = pb.map(|p| collapse_whitespace(&p.original_description));
            da.cmp(&db)
        })
        .then_with(|| a.occurrence.cmp(&b.occurrence))
}

/// Name-first, date-second integer edge cost (lower is better).
fn edge_cost(row_payee: &str, candidate_name: &str, day_diff: i64, tiebreak: u64) -> u64 {
    let name = u64::from(name_rank(row_payee, candidate_name));
    let days = day_diff.unsigned_abs().min(15);
    name * 64 + days * 4 + (tiebreak & 3)
}

fn name_rank(a: &str, b: &str) -> u32 {
    let ka = payees::key(a);
    let kb = payees::key(b);
    if ka.is_empty() || kb.is_empty() {
        return 3900;
    }
    if ka == kb {
        return 0;
    }
    let len_diff = ka.len().abs_diff(kb.len()).min(400) as u32;
    if ka.starts_with(&kb) || kb.starts_with(&ka) {
        return 500 + len_diff;
    }
    let wa: Vec<&str> = ka.split_whitespace().collect();
    let wb: Vec<&str> = kb.split_whitespace().collect();
    let (short, long) = if wa.len() <= wb.len() { (&wa, &wb) } else { (&wb, &wa) };
    if !short.is_empty() && short.iter().all(|w| long.contains(w)) {
        return 1000 + len_diff;
    }
    let shared_chars: usize = wa
        .iter()
        .filter(|w| w.len() >= 3 && wb.contains(w))
        .map(|w| w.len())
        .sum();
    if shared_chars > 0 {
        let denom = (ka.len() + kb.len()).max(1);
        let permille = ((shared_chars * 2 * 1000) / denom).min(900) as u32;
        return 2000 - permille;
    }
    if (ka.len() >= 4 && kb.contains(&ka)) || (kb.len() >= 4 && ka.contains(&kb)) {
        return 2100 + len_diff;
    }
    3500
}
