//! Transfer and card-payment pairing across source accounts (brief decision 8).

use std::collections::HashMap;
use std::collections::HashSet;

use super::categories::is_payment_service;
use super::classify::StatementKind;
use super::layout::SourceKind;
use super::matching::MATCH_WINDOW_DAYS;
use super::matching::canonical_row_cmp;
use super::matching::row_parsed;
use super::state::ReviewContext;
use super::state::ReviewRow;
use super::types::ImportFile;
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
    files: &[ImportFile],
    rows: &[ReviewRow],
    eligible: &HashSet<ImportRowId>,
    ctx: &ReviewContext<'_>,
) -> HashMap<ImportRowId, (ImportRowId, SourceAccountId)> {
    let mut by_abs: HashMap<Money, (Vec<usize>, Vec<usize>)> = HashMap::new();
    for (idx, row) in rows.iter().enumerate() {
        let Some(parsed) = row_parsed(files, row) else { continue };
        let unmarked_card_charge = ctx.source_kind(row.source_account) == SourceKind::CreditCard
            && parsed.amount.is_positive()
            && !is_transfer_or_payment(parsed.statement_kind);
        if !eligible.contains(&row.id)
            || parsed.amount.is_zero()
            || matches!(
                parsed.statement_kind,
                StatementKind::Purchase | StatementKind::Refund | StatementKind::Check
            )
            || unmarked_card_charge
            || is_payment_service(&row.merchant_key(parsed))
        {
            continue;
        }
        let bucket = by_abs.entry(parsed.amount.abs()).or_default();
        if parsed.amount.is_positive() {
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
        outs.sort_by(|&a, &b| canonical_row_cmp(files, &rows[a], &rows[b]));
        ins.sort_by(|&a, &b| canonical_row_cmp(files, &rows[a], &rows[b]));

        let mut edges: Vec<(bool, i64, usize, usize)> = Vec::new();
        for (oi, &o_idx) in outs.iter().enumerate() {
            let o = &rows[o_idx];
            let Some(op) = row_parsed(files, o) else { continue };
            let o_marked = is_transfer_or_payment(op.statement_kind);
            let lo = ins.partition_point(|&i| {
                row_parsed(files, &rows[i]).is_some_and(|ip| ip.date < op.date.add_days(-MATCH_WINDOW_DAYS))
            });
            for (ii, &i_idx) in ins.iter().enumerate().skip(lo) {
                let i = &rows[i_idx];
                let Some(ip) = row_parsed(files, i) else { continue };
                if ip.date > op.date.add_days(MATCH_WINDOW_DAYS) {
                    break;
                }
                if o.source_account == i.source_account {
                    continue;
                }
                let i_marked = is_transfer_or_payment(ip.statement_kind);
                if !o_marked && !i_marked {
                    continue;
                }
                let diff = op.date.days_until(ip.date).abs();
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
