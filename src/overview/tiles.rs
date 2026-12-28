//! The tiles under net worth: spending and utilities this year against last year to the same
//! date (the Expenses model's comparison), and net worth in ten years under the Expected
//! scenario with the range across scenarios.

use rune::{El, col, row, text};
use rune_kit::Kit;

use super::{change_words, heading, link};
use super::Destination;
use crate::app::App;
use crate::model::Date;
use crate::model::expenses::{Comparison, Period, Scope};
use crate::model::overview::OUTLOOK_YEARS;
use crate::ui::graphics::mini_bars;
use crate::ui::theme::{self, TILE_FIGURE, book_ink};
use crate::ui::{ChangeText, SECTION_PAD, card, headline, section_body_width};

/// `narrow`: the window is near its smallest, so the figures step down a size.
/// `layout`: the page's width, for whether a tile has room for its small chart.
pub fn row_of_tiles(s: &App, k: &Kit, narrow: bool, layout: crate::ui::Layout) -> El {
    let gap = layout.size(theme::TILE_GAP, 24.0);
    let tile_w = (layout.width - 2.0 * gap) / 3.0;
    let fig = if narrow { theme::display(21.0) } else if layout.wide() { theme::display(layout.size(TILE_FIGURE.size, 43.0)) } else { TILE_FIGURE };
    let mut r = row().key("overview/tiles").w_full().gap(gap).items_stretch();
    if s.data.bills.is_empty() {
        r = r.child(no_bills(k).grow(2.0).w(0.0));
    } else {
        r = r
            .child(spending(s, k, Scope::All, fig, narrow, tile_w).grow(1.0).w(0.0))
            .child(spending(s, k, Scope::Utilities, fig, narrow, tile_w).grow(1.0).w(0.0));
    }
    r.child(outlook(s, k, fig, tile_w).grow(1.0).w(0.0))
}

/// A tile: heading, then `body`, on a card that opens `route`.
fn tile(k: &Kit, key: &str, route: Destination, title: String, said: String, body: El) -> El {
    let c = card(k).min_w(0.0).min_h(124.0).padding(SECTION_PAD).gap(8.0).child(heading(k, title)).child(body);
    link(k, c, route, said).key(key.to_owned())
}

/// A muted line under a figure.
fn caption(k: &Kit, words: String) -> El {
    text(words.clone()).font(theme::body(12.5, 450.0, 18.0)).color(k.c.text_muted).single_line().shrink().min_w(0.0).truncate().help(words)
}

/// What a tile with nothing to show yet says: a short headline and a sentence.
fn message(k: &Kit, head: &str, words: &str) -> El {
    col()
        .w_full()
        .gap(4.0)
        .pt(4.0)
        .child(text(head.to_owned()).font(k.ty.body_medium).color(k.c.text_base))
        .child(text(words.to_owned()).font(k.ty.ui).color(k.c.text_muted).wrap())
}

/// `Nov 20`.
fn day(d: Date) -> String {
    format!("{} {}", d.month_short(), d.day())
}

/// What this year is compared with: "vs 2025 to Nov 20", "vs Dec 1 – Nov 20, 2025" (bills
/// start partway through last year). Worded as the Expenses screen words it.
fn versus(cmp: &Comparison) -> String {
    let last = cmp.year - 1;
    match (cmp.since, cmp.to_date) {
        (Some(from), _) => format!("vs {} – {}, {last}", day(from), day(cmp.last.to)),
        (None, true) => format!("vs {last} to {}", day(cmp.last.to)),
        (None, false) => format!("vs {last}"),
    }
}

/// Spending (or utilities) this year so far, against last year to the same date.
fn spending(s: &App, k: &Kit, scope: Scope, style: rune::TextStyle, narrow: bool, tile_w: f32) -> El {
    let d = &s.data;
    let sym = s.symbol();
    let year = s.today.year();
    let (title, key) = match scope {
        Scope::All => (format!("Spent in {year}"), "overview/spending"),
        Scope::Utilities => (format!("Utilities in {year}"), "overview/utilities"),
    };
    let fig = d.figure(year, s.today, scope);
    let cmp = d.comparison(year, s.today);
    // Through today, like the comparison beside it: a bill dated ahead isn't spent yet.
    let mut said = format!("{title}: {}", fig.to_date.format_whole(sym));
    let mut foot = row().gap(5.0).items_center().min_h(20.0);
    // An empty year isn't a 100% saving: no comparison until something is logged.
    if !d.has_bills(Period::year_to_date(year, s.today), scope) {
        let words = match scope {
            Scope::All => "Nothing logged yet this year",
            Scope::Utilities => "No utility bills yet this year",
        };
        foot = foot.child(caption(k, if narrow { "Nothing logged yet" } else { words }.to_owned()));
        said += &format!(". {words}");
    } else if let Some((change, ratio)) = fig.change() {
        let words = match (cmp.to_date, cmp.since, narrow) {
            (true, None, false) => "vs. last year to date".to_owned(),
            (true, None, true) => format!("vs. {} YTD", year - 1),
            _ => versus(&cmp),
        };
        foot = foot.child(ChangeText::new(change, ratio, sym).good_when_down().percent_only()
            .style(theme::body(12.5, 520.0, 18.0)).build(k)).child(caption(k, words));
        said += &format!(", {} {}", change_words(change, ratio, sym), versus(&cmp));
    } else {
        let words = if cmp.to_date {
            format!("Nothing logged in {} by {}", year - 1, day(cmp.last.to))
        } else {
            format!("Nothing logged in {} to compare", year - 1)
        };
        foot = foot.child(caption(k, words.clone()));
        said += &format!(". {words}");
    }
    let value = fig.to_date.format_whole(sym);
    let width = section_body_width(tile_w);
    let gap = 8.0;
    let figure = headline(k, fig.to_date, sym, width, style.size);
    let mut top = row().w_full().gap(gap).items_center().min_h(37.0).child(figure.grow(1.0).shrink());
    let room = width - rune::text::measure(&value, &[], style, None).0;
    if !narrow && room >= 96.0 {
        let months: Vec<f64> = d.monthly_totals_to_date(year, s.today, scope).iter().take(s.today.month() as usize).map(|m| m.to_units_f64()).collect();
        let ink = if scope == Scope::All { book_ink(k, s.book_color()) } else { theme::teal(k) };
        let scale = (style.size / TILE_FIGURE.size).max(1.0);
        top = top.child(mini_bars(&months, ink, (93.0 * scale).min(room - gap), 35.0 * scale));
    }
    let mut body = col().w_full().gap(6.0).child(top).child(foot);
    if let Some((shown, full)) = context(s, scope) {
        said += &format!(". {full}");
        body = body.help(shown);
    }
    said += ". Opens Expenses.";
    tile(k, key, Destination::Spending(scope), title, said, body)
}

/// A second line under a spending figure (as shown, and in full for assistive technology): the
/// average month of this year, or before anything is logged this year, last year's total.
fn context(s: &App, scope: Scope) -> Option<(String, String)> {
    let d = &s.data;
    let sym = s.symbol();
    let year = s.today.year();
    if d.has_bills(Period::year_to_date(year, s.today), scope) {
        let (average, months) = d.monthly_average(year, s.today, scope);
        let over = if months == 1 { "1 month".to_owned() } else { format!("{months} months") };
        let average = average.format_whole(sym);
        return Some((format!("Averaging {average} a month"), format!("{average} a month on average over {over}")));
    }
    let last = Period::year(year - 1);
    d.has_bills(last, scope).then(|| {
        let words = format!("{} in {} as a whole", d.total(last, scope).format_whole(sym), year - 1);
        (words.clone(), words)
    })
}

/// No bills at all: what logging them gives.
fn no_bills(k: &Kit) -> El {
    let body = message(
        k,
        "No bills logged yet",
        "Log bills as you pay them to see this year's spending and utilities against last year's.",
    );
    let said = "Spending: no bills logged yet. Opens Expenses.".to_owned();
    tile(k, "overview/spending", Destination::Spending(Scope::All), "Spending".into(), said, body)
}

/// Net worth in ten years under the Expected scenario, and the range across scenarios.
fn outlook(s: &App, k: &Kit, style: rune::TextStyle, tile_w: f32) -> El {
    let d = &s.data;
    let sym = s.symbol();
    let title = format!("In {OUTLOOK_YEARS} years");
    let key = "overview/outlook";
    let Some(o) = d.outlook(OUTLOOK_YEARS) else {
        let (head, words) = if d.scenarios.is_empty() {
            ("No scenarios", "Add a scenario to see where your net worth is heading.")
        } else if d.active_accounts().next().is_none() {
            ("Not yet", "Once your accounts have balances, see where your net worth is heading.")
        } else {
            ("Not yet", "Record your balances to see where your net worth is heading.")
        };
        let body = message(k, head, words);
        return tile(k, key, Destination::Outlook, title.clone(), format!("{title}: {words} Opens Projections."), body);
    };
    // Projections always starts at the last recorded balances. A book
    // opened in a later year still has the same forecast and end date.
    let start = d.latest_snapshot().map_or(s.today, |snap| snap.date);
    let when = start.add_months(o.years as i32 * 12).year();
    let current = start.months_until(s.today) == 0;
    let title = if current { title } else { format!("{OUTLOOK_YEARS}-year projection from {}", start.short()) };
    // Reserve room for a disclosure arrow and both card insets.
    let compact = tile_w < 211.0;
    let scenario = if compact { format!("{} · {when}", o.name) }
        else { format!("{} scenario · {when}", o.name) };
    let mut said = format!("{title}: {} under the {} scenario", o.net_worth.format_whole(sym), o.name);
    if !o.is_expected {
        said += " (there is no Expected scenario)";
    }
    said += &format!(", ending in {when}");
    let words = o.net_worth.format_whole(sym);
    let width = section_body_width(tile_w);
    let gap = 6.0;
    let figure = headline(k, o.net_worth, sym, width, style.size);
    let mut top = row().w_full().gap(gap).items_center().min_h(37.0).child(figure.grow(1.0).shrink());
    let room = width - rune::text::measure(&words, &[], style, None).0;
    if room > 86.0 {
        let scale = (style.size / TILE_FIGURE.size).max(1.0).min((room - gap) / 80.0);
        top = top.child(crate::ui::graphics::fan(k, &o.annual, scale));
    }
    let mut body = col().w_full().gap(6.0).child(top).child(row().min_h(20.0).items_center().child(caption(k, scenario)));
    if o.has_range() {
        let (low, high) = (o.low.format_compact(sym), o.high.format_compact(sym));
        said += &format!(". From {low} to {high} across {} scenarios", o.scenarios);
        body = body.help(format!("Range {low} – {high} across {} scenarios", o.scenarios));
    }
    said += ". Opens Projections.";
    let label = if current && !compact { format!("Net worth in {OUTLOOK_YEARS} years") }
        else { format!("{OUTLOOK_YEARS}-year projection") };
    tile(k, key, Destination::Outlook, label, said, body)
}
