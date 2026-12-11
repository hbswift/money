//! The headline figures, and the prompt that stands in for them before the first snapshot.

use rune::{El, Tx, row};
use rune_kit::Kit;

use crate::app::App;
use crate::ui::{DeltaBadge, EmptyState, StatCard, icons};

/// Net worth, assets and liabilities from the latest snapshot, with the change since the one
/// before (a liability going down is good).
pub fn totals(s: &App, k: &Kit) -> El {
    let d = &s.data;
    let sym = d.symbol();
    let now = d.current_totals();
    let before = d.previous_snapshot().map(|p| (p.date, p.totals(&d.accounts)));
    let card = |label: &str, value, old: Option<_>, down_is_good: bool| {
        let mut c = StatCard::new(label, value, sym);
        match (old, before) {
            (Some(old), Some((date, _))) => {
                let mut badge = DeltaBadge::new(value - old, old.change_ratio(value), sym);
                if down_is_good {
                    badge = badge.good_when_down();
                }
                c = c.delta(badge).caption(format!("since {}", date.short()));
            }
            _ => c = c.caption("First snapshot"),
        }
        c.build(k).grow(1.0).shrink().w(0.0)
    };
    let pick = |f: fn(crate::model::Totals) -> crate::model::Money| before.map(|(_, t)| f(t));
    row()
        .key("networth/totals")
        .w_full()
        .gap(16.0)
        .child(card("Net worth", now.net_worth, pick(|t| t.net_worth), false).key("networth/card-net-worth"))
        .child(card("Assets", now.assets, pick(|t| t.assets), false).key("networth/card-assets"))
        .child(card("Liabilities", now.liabilities, pick(|t| t.liabilities), true).key("networth/card-liabilities"))
}

/// Accounts exist but no balances yet: what to do first.
pub fn first_snapshot(k: &Kit) -> El {
    EmptyState::new(
        "Record your first balances",
        "Enter what each account holds or owes today. Do it again each month to see your net worth \
         change, compare months and chart it over time.",
    )
    .icon(&icons::NET_WORTH)
    .action("networth/first-update", "Update balances", |s: &mut App, _: &mut Tx| s.open_update_balances(None))
    .build(k)
}
