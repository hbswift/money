//! How long the chart and the list take with 200 milestones on eight years of daily snapshots,
//! beside the same book without any. Run as `perf_tests.rs` says.

use super::{HistoryView, Tab};
use crate::app::{App, Route};
use crate::model::milestones::MilestoneInput;
use crate::perf_tests::{eight_years_of_days, report, time};
use crate::testutil::{frames, runtime};

#[test]
#[ignore = "timing: run with --profile perf -- --ignored"]
fn perf_two_hundred_milestones_beside_three_thousand_snapshots() {
    let d = eight_years_of_days(|_, _| {});
    for with in [false, true] {
        let mut d = d.clone();
        for i in (0..200_i64).filter(|_| with) {
            d.add_milestone(&MilestoneInput { name: format!("Payment {i} of the last loan"), date: Some(d.snapshots[0].date.add_days(i * 14)), note: "Six months of expenses set aside.".into() });
        }
        let what = |input: &str| format!("Milestones ({}): {input}", if with { "200" } else { "none" });
        let mut rt = runtime(App::scene(d, Route::NetWorth));
        rt.frame(0.0);
        frames(&mut rt, 3);
        report(&what("switch Snapshots / Milestones"), time(&mut rt, 20, |rt, i| rt.update(move |s, _| {
            s.networth.tab = Tab::Snapshots;
            s.networth.history_view = if i % 2 == 0 { HistoryView::Milestones } else { HistoryView::Snapshots };
        })));
        report(&what("hover the chart over Snapshots"), time(&mut rt, 20, |rt, i| rt.update(move |s, _| s.networth.hover = Some(i * 70))));
        rt.update(|s, _| s.networth.history_view = HistoryView::Milestones);
        frames(&mut rt, 2);
        report(&what("hover the chart over Milestones"), time(&mut rt, 20, |rt, i| rt.update(move |s, _| s.networth.hover = Some(i * 70))));
        let marks: Vec<_> = rt.state.data.milestones.iter().map(|m| m.id).collect();
        if with {
            report(&what("press a number from Overview"), time(&mut rt, 10, |rt, i| {
                let id = marks[i * 19];
                rt.update(move |s, tx| { s.networth.tab = Tab::Overview; s.show_milestones(vec![id], tx); });
            }));
        }
    }
}
