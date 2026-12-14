//! Date ranges and labels for snapshot history.

use rune::El;
use rune_kit::Kit;

use crate::instant::PickNow;
use crate::model::Date;
use crate::ui::theme;

/// Calendar intervals ending on the latest recorded date. Shared by the
/// overview and account pages, each with its own selection and hover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Range {
    SixMonths,
    Year,
    #[default]
    All,
}

impl Range {
    pub fn slice<T>(self, history: &[T], date: impl Fn(&T) -> Date) -> &[T] {
        let months = match self { Self::SixMonths => 6, Self::Year => 12, Self::All => return history };
        let Some(end) = history.last() else { return history; };
        let start = date(end).add_months(-months);
        &history[history.partition_point(|entry| date(entry) < start)..]
    }

    pub fn picker(self, k: &Kit, key: &str, choose: impl Fn(&mut crate::app::App, Self) + Clone + 'static) -> El {
        let options = [Self::SixMonths, Self::Year, Self::All];
        let selected = options.iter().position(|r| *r == self);
        rune_kit::SegmentedControl::new(&["6M", "1Y", "All"], selected).label("History range")
            .help(0, "Last six months").help(1, "Last year").help(2, "All snapshots")
            .segment_size(39.5, 27.0)
            .on_pick_now(move |s: &mut crate::app::App, i: usize, _: &mut rune::Tx| {
                if let Some(range) = options.get(i) { choose(s, *range); }
            })
            .build(&theme::segments(k)).key(key.to_owned())
    }
}

pub fn period(first: Date, last: Date) -> String {
    if first == last { last.short() }
    else if first.month_year() == last.month_year() { format!("{} – {}", first.short(), last.short()) }
    else { format!("{} – {}", first.month_year(), last.month_year()) }
}

/// Include both ends, writing the year at the first tick and when it changes.
pub fn dates(dates: &[Date], narrow: bool) -> Vec<(usize, String)> {
    let n = dates.len();
    if n < 2 { return Vec::new(); }
    let steps = (n - 1).min(if narrow { 1 } else { 4 });
    let daily = dates.windows(2).any(|p| p[0].month_year() == p[1].month_year());
    let mut year = None;
    (0..=steps).map(|j| {
        let i = (n - 1) * j / steps;
        let d = dates[i];
        let words = if daily {
            format!("{} {}", d.month_short(), d.day())
        } else if year == Some(d.year()) {
            d.month_short().to_owned()
        } else {
            d.month_year()
        };
        year = Some(d.year());
        (i, words)
    }).collect()
}
