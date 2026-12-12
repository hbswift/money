//! The block always on screen: net worth on the later of the two compared snapshots with its
//! change since the earlier, assets and liabilities, and the history chart marking the two.
//! Before the first snapshot, a prompt stands in for it.

use rune::{El, TextStyle, Tx, col, row, text};
use rune_kit::{Kit, SegmentedControl};

use super::table::picked;
use crate::app::App;
use crate::model::{Date, Money};
use crate::ui::plot::{Plot, every_nth};
use crate::ui::theme::{CARD_LABEL, book_ink};
use crate::ui::{ChangeText, EmptyState, MoneyText, card, icons, series_color};

/// The headline (34 / 40 bold, tabular).
pub(super) const FIGURE: TextStyle = TextStyle::new(34.0, 700.0).lh(40.0).features("'tnum' 1");

/// `Oct 1` in `latest`'s year, else `Oct 1, 2025`.
fn brief(d: Date, latest: Date) -> String {
    if d.year() == latest.year() { format!("{} {}", d.month_short(), d.day()) } else { d.short() }
}

/// `narrow`: the page is near its smallest; the chart gets fewer x labels.
pub fn block(s: &App, k: &Kit, narrow: bool) -> El {
    let d = &s.data;
    let sym = s.symbol();
    let Some((from, to)) = picked(s) else { return col() };
    let (Some(to_snap), from_snap) = (d.snapshot(to), from.and_then(|f| d.snapshot(f))) else { return col() };
    let now = to_snap.totals(&d.accounts);
    let before = from_snap.map(|f| (f.date, f.totals(&d.accounts)));
    let mut line = row().gap(8.0).items_center().min_h(22.0);
    match before {
        Some((date, t)) => {
            line = line
                .child(ChangeText::new(now.net_worth - t.net_worth, t.net_worth.change_ratio(now.net_worth), sym).build(k))
                .child(text(format!("since {}", brief(date, to_snap.date))).font(k.ty.ui).color(k.c.text_muted));
        }
        None => line = line.child(text("First snapshot").font(k.ty.ui).color(k.c.text_muted)),
    }
    // Side by side the two figures need about 320 points. Near the smallest window the column
    // has less, so the change goes under the balance instead of spilling into the chart.
    let part = |label: &str, value: Money, old: Option<Money>, liability: bool, key: &str| {
        let sized = |e: El| if narrow { e } else { e.w(110.0) };
        let change: Option<El> = match old {
            _ if liability && value.is_zero() && old.is_none_or(|o| o.is_zero()) => {
                Some(sized(text("Nothing owed").font(k.ty.ui).color(k.c.text_muted).align(rune::Align::End)))
            }
            Some(o) => {
                let mut m = MoneyText::new(value - o, sym).whole().change().compact_if_huge();
                if liability {
                    m = m.good_when_down();
                }
                Some(sized(m.build(k)))
            }
            None => None,
        };
        let balance = MoneyText::new(value, sym).whole().compact_if_huge();
        let balance = sized(if liability { balance.owed() } else { balance }.build(k));
        let r = row()
            .key(key.to_owned())
            .w_full()
            .py(6.0)
            .gap(12.0)
            .items_center()
            .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
            .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_muted).grow(1.0).w(0.0).min_w(78.0));
        if narrow {
            let mut figures = col().items_end().child(balance);
            if let Some(c) = change {
                figures = figures.child(c);
            }
            r.child(figures)
        } else {
            r.child(balance).child(change.unwrap_or_else(|| row().w(110.0)))
        }
    };
    let left = col()
        .grow(0.8)
        .w(0.0)
        .max_w(320.0)
        .min_w(220.0)
        .gap(4.0)
        .child(text(format!("Net worth on {}", to_snap.date.short())).font(CARD_LABEL).color(k.c.text_muted))
        .child(MoneyText::new(now.net_worth, sym).whole().compact_if_huge().style(FIGURE).align_start().build(k).key("networth/headline"))
        .child(line.mb(8.0))
        .child(part("Assets", now.assets, before.map(|b| b.1.assets), false, "networth/headline-assets"))
        .child(
            part("Liabilities", now.liabilities, before.map(|b| b.1.liabilities), true, "networth/headline-liabilities")
                .border_sides([1.0, 0.0, 1.0, 0.0], k.c.border_weak),
        );
    let right = col().grow(1.0).w(0.0).min_w(0.0).gap(4.0).child(chart_head(s, k, narrow)).child(chart(s, k, from_snap.map(|f| f.id), to, narrow));
    card(k).key("networth/summary").px(24.0).py(14.0).child(row().w_full().gap(if narrow { 20.0 } else { 32.0 }).items_start().child(left).child(right))
}

fn chart_head(s: &App, k: &Kit, narrow: bool) -> El {
    let d = &s.data;
    let n = d.snapshots.len();
    let title = match d.snapshots.first() {
        Some(first) if n > 1 => format!("{n} snapshots since {}", first.date.month_year()),
        _ => "1 snapshot".to_owned(),
    };
    let toggle = SegmentedControl::new(&["Net worth", "Assets & liabilities"], Some(usize::from(s.networth.breakdown)))
        .label("Chart lines")
        .fit()
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| s.networth.breakdown = i == 1)
        .build(k)
        .key("networth/chart-lines");
    let mut r = row().w_full().gap(12.0).items_center().justify_end();
    if !narrow {
        r = r.child(text(title).font(CARD_LABEL).color(k.c.text_base).grow(1.0).shrink().min_w(0.0).single_line().truncate());
    }
    r.child(toggle)
}

fn chart(s: &App, k: &Kit, from: Option<crate::model::SnapshotId>, to: crate::model::SnapshotId, narrow: bool) -> El {
    let history = s.data.history();
    if history.len() < 2 {
        return col()
            .w_full()
            .h(150.0)
            .center()
            .child(text("The chart starts with your second snapshot.").font(k.ty.ui).color(k.c.text_muted));
    }
    let n = history.len();
    let labels: Vec<String> = history.iter().map(|h| h.date.month_year()).collect();
    let shown: Vec<(usize, String)> = every_nth(n, if narrow { 2 } else { 4 }).map(|i| (i, labels[i].clone())).collect();
    let at = |id| history.iter().position(|h| h.id == id);
    let marks: Vec<usize> = [from.and_then(at), at(to)].into_iter().flatten().collect();
    let mut p = Plot::new("networth/chart", s.symbol())
        .label("Net worth over time")
        .labels(labels)
        .line("Net worth", history.iter().map(|h| h.totals.net_worth).collect(), book_ink(k, s.book_color()));
    if s.networth.breakdown {
        // Amber and slate, unless one is the book's own colour (the net worth line): then the
        // next colour along that is neither.
        let book = s.book_color();
        let others = crate::model::BookColor::ALL;
        let free = |want: usize, taken: Option<usize>| {
            (0..others.len()).map(|step| (want + step) % others.len()).find(|i| others[*i] != book && Some(*i) != taken).unwrap_or(want)
        };
        let assets = free(1, None);
        let liabilities = free(5, Some(assets));
        p = p
            .line("Assets", history.iter().map(|h| h.totals.assets).collect(), series_color(k, assets))
            .line("Liabilities", history.iter().map(|h| h.totals.liabilities).collect(), series_color(k, liabilities))
            .owed();
    }
    p.end_dot()
        .marks(marks)
        .x_labels(shown)
        .height(118.0)
        .hovered(s.networth.hover)
        .on_hover(|s: &mut App, i| s.networth.hover = i)
        .build(k)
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
