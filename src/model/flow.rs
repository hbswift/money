//! Spending Flow arithmetic: grouping signed cents per category, splitting net refunds off,
//! largest-remainder shares adding to 100.0%, overflow folding, and single-scale ribbon geometry.
//!
//! Pure domain code: no Rune imports, no floats for money sums.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::expenses::Period;
use super::expenses::Scope;
use super::CategoryId;
use super::Data;
use super::Money;

/// What a row of the Flow diagram stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlowKind {
    Category(CategoryId),
    /// Grouped utility categories when viewing All spending.
    Utilities,
    /// Overflow bucket holding the remaining positive categories past the row cap.
    More,
}

/// One positive spending stream in the Flow diagram (or one entry inside the overflow list).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowItem {
    pub kind: FlowKind,
    /// Label shown on screen (archived categories end in `(archived)`, unknown as `Unknown category`).
    pub label: String,
    /// Raw name used to match default icons and colours (`Utilities` for the group, empty for unknown/more).
    pub match_name: String,
    pub amount: Money,
    /// Share of positive spending in tenths of a percent (`0..=1000`, so `302` is `30.2%`).
    pub share_tenths: u32,
    pub bills: usize,
}

impl FlowItem {
    /// `30.2%`.
    pub fn share_words(&self) -> String {
        share_words(self.share_tenths)
    }
}

/// A category (or the Utilities group) whose net over the period is a refund (`amount < 0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefundItem {
    pub kind: FlowKind,
    pub label: String,
    pub match_name: String,
    pub amount: Money,
    pub bills: usize,
}

/// Complete Flow breakdown for one period and scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowData {
    /// Positive rows to draw as ribbons (at most `max_rows`), descending by amount, ties by name.
    pub items: Vec<FlowItem>,
    /// Positive categories folded into the last `FlowKind::More` row, descending by amount.
    pub overflow: Vec<FlowItem>,
    /// Categories whose net is a refund (`< 0`), largest refund magnitude first, ties by name.
    pub refunds: Vec<RefundItem>,
    /// Sum of positive categories (equals sum of `items`).
    pub positive_total: Money,
    /// Sum of net-refund categories (`<= 0`).
    pub refund_total: Money,
    /// Net total of every bill in the period and scope (`positive_total + refund_total`).
    pub net_total: Money,
    /// Total number of bills counted in the period and scope.
    pub total_bills: usize,
}

/// Formats tenths of a percent as `30.2%`.
pub fn share_words(tenths: u32) -> String {
    format!("{}.{}%", tenths / 10, tenths % 10)
}

/// Allocates `target_tenths` across positive cent amounts using the largest-remainder method,
/// breaking ties in favour of earlier items (which are already sorted by descending amount, then name).
pub fn allocate_tenths(amounts: &[i64], target_tenths: u32) -> Vec<u32> {
    if amounts.is_empty() || target_tenths == 0 {
        return vec![0; amounts.len()];
    }
    let total: i128 = amounts.iter().map(|&c| i128::from(c.max(0))).sum();
    if total <= 0 {
        return vec![0; amounts.len()];
    }
    let target = i128::from(target_tenths);
    let mut shares = Vec::with_capacity(amounts.len());
    let mut remainders = Vec::with_capacity(amounts.len());
    let mut used: u32 = 0;
    for (i, &c) in amounts.iter().enumerate() {
        let num = i128::from(c.max(0)) * target;
        let floor = (num / total) as u32;
        let rem = num % total;
        shares.push(floor);
        remainders.push((i, rem));
        used += floor;
    }
    let left = target_tenths.saturating_sub(used) as usize;
    remainders.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for &(i, _) in remainders.iter().take(left) {
        shares[i] += 1;
    }
    shares
}

fn name_cmp(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

impl Data {
    /// Display name and raw matching name for a category id.
    fn flow_category_names(&self, id: CategoryId) -> (String, String) {
        match self.category(id) {
            Some(c) if c.archived => (format!("{} (archived)", c.name), c.name.clone()),
            Some(c) => (c.name.clone(), c.name.clone()),
            None => ("Unknown category".to_owned(), String::new()),
        }
    }

    /// Spending Flow breakdown for `period` and `scope`, folding positive categories past
    /// `max_rows` (at least 1) into a final `More` row.
    pub fn spending_flow(&self, period: Period, scope: Scope, max_rows: usize) -> FlowData {
        let limit = max_rows.max(1);
        let utilities = self.utility_id_set();
        let mut sums: HashMap<FlowKind, (Money, usize)> = HashMap::new();
        let mut total_bills = 0usize;
        for b in self.bills_in(period, scope) {
            total_bills += 1;
            let mut bill_util_counted = false;
            for (cat, amt) in b.parts() {
                let is_u = utilities.contains(&cat);
                if scope == Scope::Utilities && !is_u {
                    continue;
                }
                let kind = if scope == Scope::All && is_u {
                    FlowKind::Utilities
                } else {
                    FlowKind::Category(cat)
                };
                let entry = sums.entry(kind).or_insert((Money::ZERO, 0));
                entry.0 += amt;
                if kind != FlowKind::Utilities || !bill_util_counted {
                    entry.1 += 1;
                    if kind == FlowKind::Utilities {
                        bill_util_counted = true;
                    }
                }
            }
        }
        let mut positive: Vec<FlowItem> = Vec::new();
        let mut refunds: Vec<RefundItem> = Vec::new();
        for (kind, (amount, bills)) in sums {
            let (label, match_name) = match kind {
                FlowKind::Utilities => ("Utilities".to_owned(), "Utilities".to_owned()),
                FlowKind::Category(id) => self.flow_category_names(id),
                FlowKind::More => continue,
            };
            if amount.is_positive() {
                positive.push(FlowItem { kind, label, match_name, amount, share_tenths: 0, bills });
            } else if amount.is_negative() {
                refunds.push(RefundItem { kind, label, match_name, amount, bills });
            }
        }
        positive.sort_by(|a, b| b.amount.cmp(&a.amount).then_with(|| name_cmp(&a.label, &b.label)));
        refunds.sort_by(|a, b| a.amount.cmp(&b.amount).then_with(|| name_cmp(&a.label, &b.label)));
        let positive_total: Money = positive.iter().map(|i| i.amount).sum();
        let refund_total: Money = refunds.iter().map(|r| r.amount).sum();
        let net_total = positive_total + refund_total;
        let (mut items, mut overflow) = if positive.len() <= limit {
            (positive, Vec::new())
        } else {
            let tail = positive.split_off(limit - 1);
            let amount: Money = tail.iter().map(|i| i.amount).sum();
            let bills = self.flow_bill_count(period, scope, &tail);
            let label = if limit == 1 {
                format!("{} categories", tail.len())
            } else {
                format!("{} more categories", tail.len())
            };
            positive.push(FlowItem { kind: FlowKind::More, label, match_name: String::new(), amount, share_tenths: 0, bills });
            (positive, tail)
        };
        if !items.is_empty() {
            let cents: Vec<i64> = items.iter().map(|i| i.amount.cents()).collect();
            let shares = allocate_tenths(&cents, 1000);
            for (item, share) in items.iter_mut().zip(shares) {
                item.share_tenths = share;
            }
        }
        if !overflow.is_empty() {
            let more_share = items.last().map_or(0, |i| i.share_tenths);
            let cents: Vec<i64> = overflow.iter().map(|i| i.amount.cents()).collect();
            let shares = allocate_tenths(&cents, more_share);
            for (item, share) in overflow.iter_mut().zip(shares) {
                item.share_tenths = share;
            }
        }
        FlowData { items, overflow, refunds, positive_total, refund_total, net_total, total_bills }
    }

    /// Counts distinct bills in `period` under `scope` that contribute to any item in `items`
    /// (so a split bill spanning two overflow categories is counted once, not twice).
    pub fn flow_bill_count(&self, period: Period, scope: Scope, items: &[FlowItem]) -> usize {
        if items.is_empty() {
            return 0;
        }
        let kinds: std::collections::HashSet<FlowKind> = items.iter().map(|i| i.kind).collect();
        let utilities = self.utility_id_set();
        self.bills_in(period, scope)
            .filter(|b| {
                b.parts().any(|(cat, _)| {
                    let is_u = utilities.contains(&cat);
                    if scope == Scope::Utilities && !is_u {
                        return false;
                    }
                    let kind = if scope == Scope::All && is_u {
                        FlowKind::Utilities
                    } else {
                        FlowKind::Category(cat)
                    };
                    kinds.contains(&kind)
                })
            })
            .count()
    }
}

/// Vertical geometry of one Sankey ribbon in local chart coordinates (`0..chart_h`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RibbonGeom {
    /// Top y at the left (source) stack.
    pub source_y: f32,
    /// Top y at the right (category) end.
    pub right_y: f32,
    /// Thickness at both ends (strictly proportional to cents; never inflated).
    pub height: f32,
    /// Center y of the category row on the right.
    pub center_y: f32,
}

/// Packed vertical layout of all ribbons in a Flow diagram.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowLayout {
    /// Single points-per-cent scale shared by both ends of every ribbon.
    pub scale: f64,
    pub source_top: f32,
    pub source_height: f32,
    pub ribbons: Vec<RibbonGeom>,
}

/// Packs positive cent amounts into `chart_h` points using a single points-per-cent scale for
/// both ends of every ribbon. Tiny flows keep their true thickness while their row center keeps
/// at least `min_row` points of room.
pub fn pack_ribbons(cents: &[i64], chart_h: f32, min_row: f32, gap: f32, fill: f32) -> FlowLayout {
    if cents.is_empty() {
        return FlowLayout { scale: 0.0, source_top: 0.0, source_height: 0.0, ribbons: Vec::new() };
    }
    let total: f64 = cents.iter().map(|&c| (c.max(0)) as f64).sum();
    if total <= 0.0 {
        return FlowLayout { scale: 0.0, source_top: 0.0, source_height: 0.0, ribbons: Vec::new() };
    }
    let min_r = f64::from(min_row.max(1.0));
    let space = f64::from(gap.max(0.0));
    let h = f64::from(chart_h).max(cents.len() as f64 * min_r);
    let need = |k: f64| -> f64 {
        cents.iter().map(|&c| min_r.max(k * (c.max(0) as f64) + space)).sum()
    };
    let mut lo = 0.0f64;
    let mut hi = h / total;
    for _ in 0..48 {
        let mid = (lo + hi) * 0.5;
        if need(mid) > h { hi = mid; } else { lo = mid; }
    }
    let k = lo * f64::from(fill.clamp(0.0, 1.0));
    let extents: Vec<f64> = cents.iter().map(|&c| min_r.max(k * (c.max(0) as f64) + space)).collect();
    let used: f64 = extents.iter().sum();
    let rest = (h - used).max(0.0);
    let extra = rest / cents.len() as f64;
    let source_height = k * total;
    let source_top = (h - source_height) * 0.5;
    let mut y = 0.0f64;
    let mut sy = source_top;
    let mut ribbons = Vec::with_capacity(cents.len());
    for (i, &c) in cents.iter().enumerate() {
        let rh = k * (c.max(0) as f64);
        let cy = y + (extents[i] + extra) * 0.5;
        let ry = cy - rh * 0.5;
        ribbons.push(RibbonGeom {
            source_y: sy as f32,
            right_y: ry as f32,
            height: rh as f32,
            center_y: cy as f32,
        });
        sy += rh;
        y += extents[i] + extra;
    }
    FlowLayout { scale: k, source_top: source_top as f32, source_height: source_height as f32, ribbons }
}

/// Evaluates the horizontal cubic Bezier edge from `(x0, y0)` to `(x1, y1)` with horizontal
/// handles at `bend * (x1 - x0)`.
pub fn cubic_point(x0: f32, x1: f32, bend: f32, y0: f32, y1: f32, t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    let r = (x1 - x0) * bend;
    let u2 = u * u;
    let t2 = t * t;
    let x = u2 * u * x0 + 3.0 * u2 * t * (x0 + r) + 3.0 * u * t2 * (x1 - r) + t2 * t * x1;
    let y = (u2 * u + 3.0 * u2 * t) * y0 + (3.0 * u * t2 + t2 * t) * y1;
    [x, y]
}

/// Finds the parameter `t` in `[0, 1]` whose x coordinate on the cubic Bezier equals `px`.
fn solve_t(x0: f32, x1: f32, bend: f32, px: f32) -> f32 {
    if px <= x0 { return 0.0; }
    if px >= x1 { return 1.0; }
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    for _ in 0..14 {
        let mid = (lo + hi) * 0.5;
        if cubic_point(x0, x1, bend, 0.0, 0.0, mid)[0] < px { lo = mid; } else { hi = mid; }
    }
    (lo + hi) * 0.5
}

/// Hit-tests a local canvas point `(px, py)` against the packed ribbons (including left and
/// right caps). Exact containment wins; for hairline ribbons a small 3 pt vertical margin helps
/// pointer targeting without stealing hits from adjacent ribbons.
pub fn hit_test(
    layout: &FlowLayout,
    left_cap: f32,
    right_x: f32,
    right_cap: f32,
    bend: f32,
    px: f32,
    py: f32,
) -> Option<usize> {
    if px < 0.0 || px > right_x + right_cap || layout.ribbons.is_empty() {
        return None;
    }
    let y_at = |r: &RibbonGeom| -> f32 {
        if px <= left_cap {
            r.source_y
        } else if px >= right_x {
            r.right_y
        } else {
            let t = solve_t(left_cap, right_x, bend, px);
            cubic_point(left_cap, right_x, bend, r.source_y, r.right_y, t)[1]
        }
    };
    for (i, r) in layout.ribbons.iter().enumerate() {
        let top = y_at(r);
        if py >= top && py <= top + r.height {
            return Some(i);
        }
    }
    let mut best: Option<(usize, f32)> = None;
    for (i, r) in layout.ribbons.iter().enumerate() {
        let top = y_at(r);
        let dist = if py < top { top - py } else { py - (top + r.height) };
        if dist <= 3.0 && best.is_none_or(|(_, d)| dist < d) {
            best = Some((i, dist));
        }
    }
    best.map(|(i, _)| i)
}

#[cfg(test)]
#[path = "flow_tests.rs"]
mod tests;
