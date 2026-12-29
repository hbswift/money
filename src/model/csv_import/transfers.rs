//! Transfer and card-payment pairing across source accounts (brief decision 8).

use std::collections::HashMap;
use std::collections::HashSet;

use super::classify::StatementKind;
use super::matching::MATCH_WINDOW_DAYS;
use super::matching::canonical_row_cmp;
use super::state::ReviewRow;
use super::types::ImportRowId;
use super::types::SourceAccountId;
use crate::model::Money;

/// Pairs transfer and card-payment rows across different source accounts.
///
/// Two rows pair when they belong to different source accounts, neither is a statement `Purchase`
/// or `Refund`, they have opposite directions with identical absolute cent amount, dates within
/// [`MATCH_WINDOW_DAYS`], and at least one is identified as `CardPayment` or `Transfer`. Pairing
/// is one-to-one: pairs where both sides are marked win first, then nearest date, then canonical
/// row order (independent of file order).
pub(crate) fn match_transfers(
    rows: &[ReviewRow],
    eligible: &HashSet<ImportRowId>,
) -> HashMap<ImportRowId, (ImportRowId, SourceAccountId)> {
    let mut by_abs: HashMap<Money, (Vec<usize>, Vec<usize>)> = HashMap::new();
    for (idx, row) in rows.iter().enumerate() {
        if !eligible.contains(&row.id)
            || row.parsed.amount.is_zero()
            || matches!(row.parsed.statement_kind, StatementKind::Purchase | StatementKind::Refund)
        {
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

        let mut edges: Vec<(bool, i64, usize, usize)> = Vec::new();
        for (oi, &o_idx) in outs.iter().enumerate() {
            let o = &rows[o_idx];
            let o_marked = is_transfer_or_payment(o.parsed.statement_kind);
            let lo = ins.partition_point(|&i| {
                rows[i].parsed.date < o.parsed.date.add_days(-MATCH_WINDOW_DAYS)
            });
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
                edges.push((!(o_marked && i_marked), diff, oi, ii));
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
    pairs
}

fn is_transfer_or_payment(kind: StatementKind) -> bool {
    matches!(kind, StatementKind::CardPayment | StatementKind::Transfer)
}
