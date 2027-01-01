//! The tiles under net worth: spending and utilities this year against last year to the same
//! date (the Expenses model's comparison), and net worth in ten years under the Expected
//! scenario with the range across scenarios.

use rune::{El, col, row, text};
use rune_kit::Kit;

use super::{change_words, heading, link};
use super::Destination;
use crate::app::App;
use crate::model::Date;
use crate::model::expenses::{Period, Scope};
use crate::model::overview::OUTLOOK_YEARS;
use crate::ui::graphics::mini_bars;
use crate::ui::theme::{self, TILE_FIGURE, book_ink};
use crate::ui::{ChangeText, SECTION_PAD, headline, section_body_width};

/// One surface with a full keyboard and pointer target for each destination.
pub fn row_of_tiles(s: &App, k: &Kit, layout: crate::ui::Layout) -> El {
    let tile_w = (layout.width - 2.0) / 3.0;
    let narrow = tile_w < 248.0;
    let fig = theme::display(if narrow { 20.0 } else { layout.size(TILE_FIGURE.size, 40.0) });
    let rule = || rune::el().w(1.0).my(SECTION_PAD).fill(k.c.border_weak).a11y_hidden();
    let radius = k.radius.lg;
    let left = [radius, 0.0, 0.0, radius];
    let right = [0.0, radius, radius, 0.0];
    let mut r = row().key("overview/tiles").w_full().items_stretch().radius(radius).fill(theme::tint(k));
    if s.data.bills.is_empty() {
        r = r.child(no_bills(k).corners(left).grow(2.0).w(0.0));
    } else {
        r = r
            .child(spending(s, k, Scope::All, fig, narrow, tile_w).corners(left).grow(1.0).w(0.0))
            .child(rule())
            .child(spending(s, k, Scope::Utilities, fig, narrow, tile_w).radius(0.0).grow(1.0).w(0.0));
    }
    r.child(rule()).child(outlook(s, k, fig, tile_w).corners(right).grow(1.0).w(0.0))
}

/// A tile: heading, then `body`, on a card that opens `route`.
fn tile(k: &Kit, key: &str, route: Destination, title: String, said: String, body: El) -> El {
    let c = col().min_w(0.0).padding(SECTION_PAD).gap(4.0).child(heading(k, title)).child(body);
    link(k, c, route, said).key(key.to_owned())
}

/// A muted line under a figure.
fn caption(k: &Kit, words: String) -> El {
    text(words.clone()).font(k.ty.small).color(k.c.text_muted).single_line().shrink().min_w(0.0).truncate().help(words)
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

/// Spending (or utilities) this year so far, against last year to the same date.
fn spending(s: &App, k: &Kit, scope: Scope, style: rune::TextStyle, narrow: bool, tile_w: f32) -> El {
    let d = &s.data;
    let sym = s.money_fmt();
    let year = s.today.year();
    let (title, key) = match scope {
        Scope::All => (format!("Spent in {year}"), "overview/spending"),
        Scope::Utilities => (format!("Utilities in {year}"), "overview/utilities"),
    };
    let fig = d.figure(year, s.today, scope);
    let cmp = d.comparison(year, s.today);
    // Through today, like the comparison beside it: a bill dated ahead isn't spent yet.
    let mut said = format!("{title}: {}", fig.to_date.format_whole(sym));
    let mut foot = row().gap(4.0).items_center().min_h(20.0);
    // An empty year isn't a 100% saving: no comparison until something is logged.
    if !d.has_bills(Period::year_to_date(year, s.today), scope) {
        let words = match scope {
            Scope::All => "Nothing logged yet this year",
            Scope::Utilities => "No utility bills yet this year",
        };
        foot = foot.child(caption(k, if narrow { "Nothing logged yet" } else { words }.to_owned()));
        said += &format!(". {words}");
    } else if sym.is_hidden() {
        let span = format!("{} \u{2013} {}", day(cmp.this.from), day(cmp.this.to));
        foot = foot.child(caption(k, span.clone()));
        said += &format!(". {span}");
    } else if let Some((change, ratio)) = fig.change() {
        let dates = format!("vs. {} – {}, {}", day(cmp.last.from), day(cmp.last.to), year - 1);
        said += &format!(", {} {dates}", change_words(change, ratio, sym));
        let words = if narrow && cmp.since.is_none() { format!("vs. {} to date", year - 1) } else { dates };
        foot = foot.child(ChangeText::new(change, ratio, sym).good_when_down().percent_only()
            .style(k.ty.small_medium).build(k)).child(caption(k, words));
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
    let mut top = row().w_full().gap(gap).items_center().min_h(32.0).child(figure.grow(1.0).shrink());
    let room = width - rune::text::measure(&value, &[], style, None).0;
    if !sym.is_hidden() && !narrow && room >= 80.0 {
        let months: Vec<f64> = d.monthly_totals_to_date(year, s.today, scope).iter().take(s.today.month() as usize).map(|m| m.to_units_f64()).collect();
        let ink = if scope == Scope::All { book_ink(k, s.book_color()) } else { theme::teal(k) };
        let scale = (style.size / TILE_FIGURE.size).max(1.0);
        top = top.child(mini_bars(&months, ink, (72.0 * scale).min(room - gap), 24.0 * scale));
    }
    let mut body = col().w_full().gap(4.0).child(top).child(foot);
    if !sym.is_hidden() && let Some((shown, full)) = context(s, scope) {
        said += &format!(". {full}");
        body = body.help(shown);
    }
    said += ". Opens Expenses.";
    tile(k, key, Destination::Spending(scope), title, said, body)
}

/// Hover help and the full description for assistive technology give the
/// average month of this year, or before anything is logged this year, last year's total.
fn context(s: &App, scope: Scope) -> Option<(String, String)> {
    let d = &s.data;
    let sym = s.money_fmt();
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
        "Add a bill to start tracking spending and utilities.",
    );
    let said = "Spending: no bills logged yet. Opens Expenses.".to_owned();
    tile(k, "overview/spending", Destination::Spending(Scope::All), "Spending".into(), said, body)
}

/// Net worth in ten years under the Expected scenario, and the range across scenarios.
fn outlook(s: &App, k: &Kit, style: rune::TextStyle, tile_w: f32) -> El {
    let d = &s.data;
    let sym = s.money_fmt();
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
    let compact = tile_w < 248.0;
    let scenario = if compact { format!("{} · {when}", o.name) }
        else { format!("{} scenario · {when}", o.name) };
    let mut said = format!("{title}: {} under the {} scenario", o.net_worth.format_whole(sym), o.name);
    if !o.is_expected {
        said += " (there is no Expected scenario)";
    }
    said += &format!(", ending in {when}");
    let words = o.net_worth.format_whole(sym);
    let width = section_body_width(tile_w);
    let gap = 8.0;
    let figure = headline(k, o.net_worth, sym, width, style.size);
    let mut top = row().w_full().gap(gap).items_center().min_h(32.0).child(figure.grow(1.0).shrink());
    let room = width - rune::text::measure(&words, &[], style, None).0;
    if !sym.is_hidden() && tile_w >= 248.0 && room >= 80.0 {
        let scale = (style.size / TILE_FIGURE.size).max(1.0).min((room - gap) / 72.0);
        top = top.child(crate::ui::graphics::fan(k, &o.annual, scale));
    }
    let mut body = col().w_full().gap(4.0).child(top).child(row().min_h(20.0).items_center().child(caption(k, scenario)));
    if !sym.is_hidden() && o.has_range() {
        let (low, high) = (o.low.format_compact(sym), o.high.format_compact(sym));
        said += &format!(". From {low} to {high} across {} scenarios", o.scenarios);
        body = body.help(format!("Range {low} – {high} across {} scenarios", o.scenarios));
    }
    said += ". Opens Projections.";
    let label = if current && !compact { format!("Net worth in {OUTLOOK_YEARS} years") }
        else { format!("{OUTLOOK_YEARS}-year projection") };
    tile(k, key, Destination::Outlook, label, said, body)
}
