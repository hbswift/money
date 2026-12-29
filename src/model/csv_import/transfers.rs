//! Transfer and card-payment pairing across source accounts (brief decision 8).

use std::collections::HashMap;
use std::collections::HashSet;

use super::bipartite::MATCH_WINDOW_DAYS;
use super::classify::StatementKind;
use super::matching::canonical_row_cmp;
use super::state::ReviewRow;
use super::types::ImportRowId;
use super::types::SourceAccountId;
use crate::model::Money;

/// Pairs transfer and card-payment rows across different source accounts.
///
/// Two rows pair when they belong to different source accounts, have opposite directions with
/// identical absolute cent amount, dates within [`MATCH_WINDOW_DAYS`], and at least one is
/// identified by its statement as `CardPayment` or `Transfer`. Pairing is one-to-one, nearest
/// date first, deterministic and independent of file order.
pub(crate) fn match_transfers(
    rows: &[ReviewRow],
    eligible: &HashSet<ImportRowId>,
) -> HashMap<ImportRowId, (ImportRowId, SourceAccountId)> {
    let mut by_abs: HashMap<Money, (Vec<usize>, Vec<usize>)> = HashMap::new();
    for (idx, row) in rows.iter().enumerate() {
        if !eligible.contains(&row.id) || row.parsed.amount.is_zero() {
            continue;
        }
        let bucket = by_abs.entry(row.parsed.amount.abs()).or_default();
        if row.parsed.amount.is_positive() {
            bucket.0.push(idx);
        } else {
            bucket.1.push(idx);
        }
    }

    let mut pairs = HashMap::new();
    for (_, (mut outs, mut ins)) in by_abs {
        if outs.is_empty() || ins.is_empty() {
            continue;
        }
        outs.sort_by(|&a, &b| canonical_row_cmp(&rows[a], &rows[b]));
        ins.sort_by(|&a, &b| canonical_row_cmp(&rows[a], &rows[b]));

        if outs.len().saturating_mul(ins.len()) <= 4096 {
            pair_transfers_exact(rows, &outs, &ins, &mut pairs);
        } else {
            pair_transfers_large(rows, &outs, &ins, &mut pairs);
        }
    }
    pairs
}

fn pair_transfers_exact(
    rows: &[ReviewRow],
    outs: &[usize],
    ins: &[usize],
    pairs: &mut HashMap<ImportRowId, (ImportRowId, SourceAccountId)>,
) {
    let mut edges: Vec<(i64, bool, usize, usize)> = Vec::new();
    for (oi, &o_idx) in outs.iter().enumerate() {
        let o = &rows[o_idx];
        let o_marked = is_transfer_or_payment(o.parsed.statement_kind);
        let lo = ins
            .partition_point(|&i| rows[i].parsed.date < o.parsed.date.add_days(-MATCH_WINDOW_DAYS));
        for (ii, &i_idx) in ins.iter().enumerate().skip(lo) {
            let i = &rows[i_idx];
            if i.parsed.date > o.parsed.date.add_days(MATCH_WINDOW_DAYS) {
                break;
            }
            if o.source_account == i.source_account {
                continue;
            }
            let i_marked = is_transfer_or_payment(i.parsed.statement_kind);
            if !o_marked && !i_marked {
                continue;
            }
            let diff = o.parsed.date.days_until(i.parsed.date).abs();
            edges.push((diff, !(o_marked && i_marked), oi, ii));
        }
    }
    edges.sort_unstable();
    let mut used_o = vec![false; outs.len()];
    let mut used_i = vec![false; ins.len()];
    for (_, _, oi, ii) in edges {
        if used_o[oi] || used_i[ii] {
            continue;
        }
        used_o[oi] = true;
        used_i[ii] = true;
        let o = &rows[outs[oi]];
        let i = &rows[ins[ii]];
        pairs.insert(o.id, (i.id, i.source_account));
        pairs.insert(i.id, (o.id, o.source_account));
    }
}

fn pair_transfers_large(
    rows: &[ReviewRow],
    outs: &[usize],
    ins: &[usize],
    pairs: &mut HashMap<ImportRowId, (ImportRowId, SourceAccountId)>,
) {
    let mut used_o = vec![false; outs.len()];
    let mut used_i = vec![false; ins.len()];
    for day_dist in 0..=MATCH_WINDOW_DAYS {
        for require_both in [true, false] {
            for (oi, &o_idx) in outs.iter().enumerate() {
                if used_o[oi] {
                    continue;
                }
                let o = &rows[o_idx];
                let o_marked = is_transfer_or_payment(o.parsed.statement_kind);
                if require_both && !o_marked {
                    continue;
                }
                let lo =
                    ins.partition_point(|&i| rows[i].parsed.date < o.parsed.date.add_days(-day_dist));
                for (ii, &i_idx) in ins.iter().enumerate().skip(lo) {
                    let i = &rows[i_idx];
                    if i.parsed.date > o.parsed.date.add_days(day_dist) {
                        break;
                    }
                    if used_i[ii] || o.source_account == i.source_account {
                        continue;
                    }
                    if o.parsed.date.days_until(i.parsed.date).abs() != day_dist {
                        continue;
                    }
                    let i_marked = is_transfer_or_payment(i.parsed.statement_kind);
                    if (require_both && !i_marked) || (!o_marked && !i_marked) {
                        continue;
                    }
                    used_o[oi] = true;
                    used_i[ii] = true;
                    pairs.insert(o.id, (i.id, i.source_account));
                    pairs.insert(i.id, (o.id, o.source_account));
                    break;
                }
            }
        }
    }
}

fn is_transfer_or_payment(kind: StatementKind) -> bool {
    matches!(kind, StatementKind::CardPayment | StatementKind::Transfer)
}
