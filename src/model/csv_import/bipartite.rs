//! Bipartite assignment and payee-similarity ranking for CSV duplicate and deposit matching.
//!
//! Splits sorted-by-date candidate windows into independent clusters separated by more than
//! [`MATCH_WINDOW_DAYS`]. Small clusters (`<= 64` per side) are solved optimally with exact
//! minimum-cost maximum-cardinality matching (SPFA); adversarial huge equal-amount clusters fall
//! back to a deterministic O(N log N) two-pass sweep so 5,000 equal-amount rows finish quickly.

use std::collections::HashMap;
use std::collections::VecDeque;

use crate::model::Date;
use crate::model::payees;

/// Maximum date difference in calendar days for transfers, bill duplicates, and deposits.
pub const MATCH_WINDOW_DAYS: i64 = 5;

const EXACT_MATCH_LIMIT: usize = 64;

/// Name-first, date-second integer edge cost (lower is better).
pub(crate) fn edge_cost(row_payee: &str, candidate_name: &str, day_diff: i64, tiebreak: u64) -> u64 {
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

/// Assigns `left` items to `right` items one-to-one across independent ±5-day date clusters.
pub(crate) fn assign_by_date_chunks<L, R>(
    left: &[L],
    right: &[R],
    l_date: impl Fn(&L) -> Date,
    r_date: impl Fn(&R) -> Date,
    cost_fn: impl Fn(&L, &R) -> Option<u64>,
    l_key: impl Fn(&L) -> String,
    r_key: impl Fn(&R) -> String,
) -> Vec<(usize, usize)> {
    let mut results = Vec::new();
    let (mut li, mut ri) = (0usize, 0usize);

    while li < left.len() && ri < right.len() {
        let ld = l_date(&left[li]);
        let rd = r_date(&right[ri]);
        if rd < ld.add_days(-MATCH_WINDOW_DAYS) {
            ri += 1;
            continue;
        }
        if ld < rd.add_days(-MATCH_WINDOW_DAYS) {
            li += 1;
            continue;
        }

        let l_start = li;
        let r_start = ri;
        let mut max_d = ld.max(rd);
        li += 1;
        ri += 1;
        loop {
            let mut grew = false;
            while li < left.len() && l_date(&left[li]) <= max_d.add_days(MATCH_WINDOW_DAYS) {
                max_d = max_d.max(l_date(&left[li]));
                li += 1;
                grew = true;
            }
            while ri < right.len() && r_date(&right[ri]) <= max_d.add_days(MATCH_WINDOW_DAYS) {
                max_d = max_d.max(r_date(&right[ri]));
                ri += 1;
                grew = true;
            }
            if !grew {
                break;
            }
        }

        let l_slice = &left[l_start..li];
        let r_slice = &right[r_start..ri];
        let chunk_matches =
            if l_slice.len() <= EXACT_MATCH_LIMIT && r_slice.len() <= EXACT_MATCH_LIMIT {
                solve_exact_bipartite(l_slice, r_slice, &cost_fn)
            } else {
                solve_large_bipartite(l_slice, r_slice, &l_date, &r_date, &cost_fn, &l_key, &r_key)
            };
        for (a, b) in chunk_matches {
            results.push((l_start + a, r_start + b));
        }
    }
    results
}

#[derive(Clone)]
struct FlowEdge {
    to: usize,
    rev: usize,
    cap: i32,
    cost: i64,
}

fn solve_exact_bipartite<L, R>(
    left: &[L],
    right: &[R],
    cost_fn: &impl Fn(&L, &R) -> Option<u64>,
) -> Vec<(usize, usize)> {
    let nl = left.len();
    let nr = right.len();
    let src = nl + nr;
    let sink = src + 1;
    let total = sink + 1;
    let mut adj: Vec<Vec<FlowEdge>> = vec![Vec::new(); total];

    let add_edge = |adj: &mut Vec<Vec<FlowEdge>>, u: usize, v: usize, cost: i64| {
        let rev_u = adj[v].len();
        let rev_v = adj[u].len();
        adj[u].push(FlowEdge { to: v, rev: rev_u, cap: 1, cost });
        adj[v].push(FlowEdge { to: u, rev: rev_v, cap: 0, cost: -cost });
    };

    for i in 0..nl {
        add_edge(&mut adj, src, i, 0);
    }
    for j in 0..nr {
        add_edge(&mut adj, nl + j, sink, 0);
    }
    for (i, l) in left.iter().enumerate() {
        for (j, r) in right.iter().enumerate() {
            if let Some(cost) = cost_fn(l, r) {
                add_edge(&mut adj, i, nl + j, cost as i64);
            }
        }
    }

    loop {
        let mut dist = vec![i64::MAX; total];
        let mut in_q = vec![false; total];
        let mut parent_v = vec![usize::MAX; total];
        let mut parent_e = vec![usize::MAX; total];
        let mut q = VecDeque::new();
        dist[src] = 0;
        in_q[src] = true;
        q.push_back(src);

        while let Some(u) = q.pop_front() {
            in_q[u] = false;
            for (ei, e) in adj[u].iter().enumerate() {
                if e.cap > 0 && dist[u] != i64::MAX && dist[u] + e.cost < dist[e.to] {
                    dist[e.to] = dist[u] + e.cost;
                    parent_v[e.to] = u;
                    parent_e[e.to] = ei;
                    if !in_q[e.to] {
                        in_q[e.to] = true;
                        q.push_back(e.to);
                    }
                }
            }
        }
        if dist[sink] == i64::MAX {
            break;
        }
        let mut v = sink;
        while v != src {
            let u = parent_v[v];
            let ei = parent_e[v];
            let rev = adj[u][ei].rev;
            adj[u][ei].cap -= 1;
            adj[v][rev].cap += 1;
            v = u;
        }
    }

    let mut pairs = Vec::new();
    for (i, edges) in adj.iter().enumerate().take(nl) {
        for e in edges {
            if e.to >= nl && e.to < nl + nr && e.cap == 0 {
                pairs.push((i, e.to - nl));
                break;
            }
        }
    }
    pairs
}

fn solve_large_bipartite<L, R>(
    left: &[L],
    right: &[R],
    l_date: &impl Fn(&L) -> Date,
    r_date: &impl Fn(&R) -> Date,
    cost_fn: &impl Fn(&L, &R) -> Option<u64>,
    l_key: &impl Fn(&L) -> String,
    r_key: &impl Fn(&R) -> String,
) -> Vec<(usize, usize)> {
    let mut used_l = vec![false; left.len()];
    let mut used_r = vec![false; right.len()];
    let mut pairs = Vec::new();

    // Pass 1: exact normalized payee match within ±5 days.
    let mut right_by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (j, r) in right.iter().enumerate() {
        let k = r_key(r);
        if !k.is_empty() {
            right_by_key.entry(k).or_default().push(j);
        }
    }
    for (i, l) in left.iter().enumerate() {
        let k = l_key(l);
        let Some(r_list) = right_by_key.get(&k) else { continue };
        let ld = l_date(l);
        let lo = r_list.partition_point(|&j| r_date(&right[j]) < ld.add_days(-MATCH_WINDOW_DAYS));
        let mut best: Option<(u64, usize)> = None;
        for &j in &r_list[lo..] {
            if r_date(&right[j]) > ld.add_days(MATCH_WINDOW_DAYS) {
                break;
            }
            if used_r[j] {
                continue;
            }
            if let Some(c) = cost_fn(l, &right[j])
                && best.is_none_or(|(bc, _)| c < bc)
            {
                best = Some((c, j));
            }
        }
        if let Some((_, j)) = best {
            used_l[i] = true;
            used_r[j] = true;
            pairs.push((i, j));
        }
    }

    // Pass 2: remaining rows paired to best available candidate in the local date window.
    let mut cursor = 0usize;
    for (i, l) in left.iter().enumerate() {
        if used_l[i] {
            continue;
        }
        let ld = l_date(l);
        let min_d = ld.add_days(-MATCH_WINDOW_DAYS);
        let max_d = ld.add_days(MATCH_WINDOW_DAYS);
        while cursor < right.len() && (used_r[cursor] || r_date(&right[cursor]) < min_d) {
            cursor += 1;
        }
        let mut best: Option<(u64, usize)> = None;
        let mut scanned = 0usize;
        for j in cursor..right.len() {
            if r_date(&right[j]) > max_d {
                break;
            }
            if used_r[j] {
                continue;
            }
            if let Some(c) = cost_fn(l, &right[j])
                && best.is_none_or(|(bc, _)| c < bc)
            {
                best = Some((c, j));
            }
            scanned += 1;
            if scanned >= 32 && best.is_some() {
                break;
            }
        }
        if let Some((_, j)) = best {
            used_l[i] = true;
            used_r[j] = true;
            pairs.push((i, j));
        }
    }
    pairs
}
