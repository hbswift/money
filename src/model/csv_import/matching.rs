//! Indexed bill duplicate matching and deposit/schedule matching.
//!
//! Both matchers index by exact cent amount and sort by date (binary search over ±5 days) so
//! 5,000 import rows against 20,000 bills run in milliseconds without quadratic scans.
//! Assignments are canonical and independent of file order.

use std::collections::HashMap;
use std::collections::HashSet;

use super::bipartite::MATCH_WINDOW_DAYS;
use super::bipartite::assign_by_date_chunks;
use super::bipartite::edge_cost;
use super::state::BillCandidate;
use super::state::IncomeCandidate;
use super::state::IncomeCandidateKey;
use super::state::ReviewContext;
use super::state::ReviewRow;
use super::types::HandledOutcome;
use super::types::ImportFile;
use super::types::ImportRowId;
use super::types::RowIdentity;
use super::types::SourceAccountId;
use crate::model::Bill;
use crate::model::BillId;
use crate::model::Date;
use crate::model::Money;
use crate::model::ReceiptId;
use crate::model::payees;
use crate::model::schedules::ScheduledOrigin;

/// Cap on stored candidates per row so adversarial equal-amount sets stay bounded in memory.
pub const MAX_DUPLICATE_CANDIDATES: usize = 25;

/// Matches bill/refund rows against eligible existing bills in `ctx.data.bills` (brief decision 6).
pub(crate) fn match_bill_duplicates(
    rows: &[ReviewRow],
    eligible_rows: &[usize],
    files: &[ImportFile],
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

    let mut rows_by_amount: HashMap<Money, Vec<usize>> = HashMap::new();
    for &idx in eligible_rows {
        let amt = rows[idx].parsed.amount;
        if bills_by_amount.contains_key(&amt) {
            rows_by_amount.entry(amt).or_default().push(idx);
        }
    }

    let mut out = HashMap::new();
    for (amt, mut r_indices) in rows_by_amount {
        let Some(bills) = bills_by_amount.get(&amt) else { continue };
        r_indices.sort_by(|&a, &b| canonical_row_cmp(&rows[a], &rows[b]));

        let assigned = assign_by_date_chunks(
            &r_indices,
            bills,
            |&ri| rows[ri].parsed.date,
            |b| b.date,
            |&ri, b| {
                if rows[ri].decision.dismissed_bills.contains(&b.id) {
                    return None;
                }
                let diff = rows[ri].parsed.date.days_until(b.date).abs();
                (diff <= MATCH_WINDOW_DAYS)
                    .then(|| edge_cost(rows[ri].display_payee(), &b.payee, diff, 0))
            },
            |&ri| payees::key(rows[ri].display_payee()),
            |b| payees::key(&b.payee),
        );

        for (local_r, assigned_b) in assigned {
            let row = &rows[r_indices[local_r]];
            let primary = bills[assigned_b];
            let mut ranked: Vec<(u64, Date, BillId, &Bill)> = Vec::new();
            let lo =
                bills.partition_point(|b| b.date < row.parsed.date.add_days(-MATCH_WINDOW_DAYS));
            for &b in &bills[lo..] {
                if b.date > row.parsed.date.add_days(MATCH_WINDOW_DAYS) {
                    break;
                }
                if b.id == primary.id || row.decision.dismissed_bills.contains(&b.id) {
                    continue;
                }
                let diff = row.parsed.date.days_until(b.date).abs();
                ranked.push((edge_cost(row.display_payee(), &b.payee, diff, 0), b.date, b.id, b));
            }
            ranked.sort_by(|a, b| {
                a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2))
            });
            ranked.truncate(MAX_DUPLICATE_CANDIDATES.saturating_sub(1));

            let mut candidates = Vec::with_capacity(1 + ranked.len());
            candidates.push(bill_to_candidate(primary));
            candidates.extend(ranked.into_iter().map(|(_, _, _, b)| bill_to_candidate(b)));
            out.insert(row.id, candidates);
        }
    }
    out
}

fn bill_to_candidate(b: &Bill) -> BillCandidate {
    BillCandidate {
        bill: b.id,
        date: b.date,
        payee: b.payee.clone(),
        category: b.category,
        amount: b.amount,
    }
}

/// Matches checking/savings deposit rows against existing receipts, held schedule matches, and
/// upcoming/unsettled scheduled payments within ±5 days (brief decision 9).
pub(crate) fn match_deposit_candidates(
    rows: &[ReviewRow],
    deposit_rows: &[usize],
    files: &[ImportFile],
    ctx: &ReviewContext<'_>,
    locked_income: &HashSet<IncomeCandidateKey>,
) -> HashMap<ImportRowId, Vec<IncomeCandidate>> {
    if deposit_rows.is_empty() {
        return HashMap::new();
    }
    let Some(min_date) = deposit_rows.iter().map(|&i| rows[i].parsed.date).min() else {
        return HashMap::new();
    };
    let Some(max_date) = deposit_rows.iter().map(|&i| rows[i].parsed.date).max() else {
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

    let mut rows_by_amount: HashMap<Money, Vec<usize>> = HashMap::new();
    for &idx in deposit_rows {
        let income_amt = -rows[idx].parsed.amount;
        if cands_by_amount.contains_key(&income_amt) {
            rows_by_amount.entry(income_amt).or_default().push(idx);
        }
    }

    let mut out = HashMap::new();
    for (amt, mut r_indices) in rows_by_amount {
        let Some(cands) = cands_by_amount.get(&amt) else { continue };
        r_indices.sort_by(|&a, &b| canonical_row_cmp(&rows[a], &rows[b]));

        let assigned = assign_by_date_chunks(
            &r_indices,
            cands,
            |&ri| rows[ri].parsed.date,
            IncomeCandidate::date,
            |&ri, c| {
                if rows[ri].decision.dismissed_income.contains(&c.key()) {
                    return None;
                }
                let diff = rows[ri].parsed.date.days_until(c.date()).abs();
                (diff <= MATCH_WINDOW_DAYS).then(|| {
                    edge_cost(rows[ri].display_payee(), c.source(), diff, income_kind_tiebreak(c))
                })
            },
            |&ri| payees::key(rows[ri].display_payee()),
            |c| payees::key(c.source()),
        );

        for (local_r, assigned_c) in assigned {
            let row = &rows[r_indices[local_r]];
            let primary = &cands[assigned_c];
            let mut ranked: Vec<(u64, Date, IncomeCandidateKey, &IncomeCandidate)> = Vec::new();
            let lo = cands
                .partition_point(|c| c.date() < row.parsed.date.add_days(-MATCH_WINDOW_DAYS));
            for c in &cands[lo..] {
                if c.date() > row.parsed.date.add_days(MATCH_WINDOW_DAYS) {
                    break;
                }
                if c.key() == primary.key() || row.decision.dismissed_income.contains(&c.key()) {
                    continue;
                }
                let diff = row.parsed.date.days_until(c.date()).abs();
                ranked.push((
                    edge_cost(row.display_payee(), c.source(), diff, income_kind_tiebreak(c)),
                    c.date(),
                    c.key(),
                    c,
                ));
            }
            ranked.sort_by(|a, b| {
                a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2))
            });
            ranked.truncate(MAX_DUPLICATE_CANDIDATES.saturating_sub(1));

            let mut list = Vec::with_capacity(1 + ranked.len());
            list.push(primary.clone());
            list.extend(ranked.into_iter().map(|(_, _, _, c)| c.clone()));
            out.insert(row.id, list);
        }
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
    let excluded_receipts = excluded_imported_receipts(files, ctx);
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
        if locked_income.contains(&IncomeCandidateKey::Schedule { schedule, nominal: pm.nominal }) {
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

fn excluded_imported_bills(files: &[ImportFile], ctx: &ReviewContext<'_>) -> HashSet<BillId> {
    let coverage = file_coverage(files);
    let mut by_identity: HashMap<&RowIdentity, Vec<(Date, BillId)>> = HashMap::new();
    for h in ctx.handled {
        match h.outcome {
            HandledOutcome::Bill(bid) | HandledOutcome::ExistingBill(bid) => {
                by_identity.entry(&h.identity).or_default().push((h.handled_on, bid));
            }
            _ => {}
        }
    }
    excluded_from_coverage(&coverage, by_identity)
}

fn excluded_imported_receipts(files: &[ImportFile], ctx: &ReviewContext<'_>) -> HashSet<ReceiptId> {
    let coverage = file_coverage(files);
    let mut by_identity: HashMap<&RowIdentity, Vec<(Date, ReceiptId)>> = HashMap::new();
    for h in ctx.handled {
        match h.outcome {
            HandledOutcome::Receipt(rid) | HandledOutcome::ExistingReceipt(rid) => {
                by_identity.entry(&h.identity).or_default().push((h.handled_on, rid));
            }
            _ => {}
        }
    }
    excluded_from_coverage(&coverage, by_identity)
}

fn excluded_from_coverage<Id: Copy + Ord + std::hash::Hash>(
    coverage: &[FileCoverage],
    by_identity: HashMap<&RowIdentity, Vec<(Date, Id)>>,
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

fn max_present_in_covering_files(coverage: &[FileCoverage], id: &RowIdentity) -> Option<usize> {
    let mut covered = false;
    let mut max_present = 0usize;
    for fc in coverage {
        if fc.account == id.source_account && fc.min_date <= id.date && id.date <= fc.max_date {
            covered = true;
            max_present = max_present.max(fc.counts.get(id).copied().unwrap_or(0));
        }
    }
    covered.then_some(max_present)
}

pub(crate) fn canonical_row_cmp(a: &ReviewRow, b: &ReviewRow) -> std::cmp::Ordering {
    a.parsed
        .date
        .cmp(&b.parsed.date)
        .then_with(|| a.source_account.cmp(&b.source_account))
        .then_with(|| a.identity.description.cmp(&b.identity.description))
        .then_with(|| a.occurrence.cmp(&b.occurrence))
}
