//! The bills a suggestion was compared with, oldest first, then its own, as bars with the median
//! as a dashed line (issue #38). Each bar says its date and exact amount under the pointer and to
//! assistive technology.

use rune::{Align, El, Shape, StrokeStyle, canvas, el, text};
use rune_kit::Kit;

use super::trend_chart::bar_label;
use crate::app::App;
use crate::model::unusual::{Finding, Reason};
use crate::model::{BillId, Date, Money};
use crate::ui::layout::{text_width, widest_figure};
use crate::ui::{privacy, theme};

/// Room for an amount over a bar and a date under it.
const LABEL_H: f32 = 20.0;
const DATE_H: f32 = 24.0;
const BAR_MAX: f32 = 40.0;

struct Bar {
    date: Date,
    amount: Money,
    /// The suggestion's own bill, not one it is compared with.
    own: bool,
    bill: BillId,
    words: String,
}

/// `title`: what the bars are, for assistive technology and the hidden panel. `line`: the
/// median, or the price before.
pub(super) fn chart(s: &App, k: &Kit, f: &Finding, title: &str, line: Option<Money>, width: f32, height: f32) -> El {
    let key = "expenses/unusual/chart";
    if s.hide_amounts {
        return privacy::chart_hidden(k, key, title, LABEL_H + height + DATE_H);
    }
    let sym = s.money_fmt();
    let of_category = matches!(f.reason, Reason::Category(_));
    let own = f.bills.iter().filter_map(|id| s.data.bill(*id)).map(|b| (b.id, b.date, b.amount, true));
    let bars: Vec<Bar> = f.past.iter().map(|p| (p.bill, p.date, p.amount, false)).chain(own).map(|(id, date, amount, own)| {
        let payee = s.data.bill(id).filter(|b| of_category && !b.payee.trim().is_empty()).map(|b| format!("{}, ", b.payee.trim())).unwrap_or_default();
        Bar { date, amount, own, bill: id, words: format!("{payee}{}, {}", date.short(), amount.format(sym)) }
    }).collect();
    let (Some(first), Some(last)) = (bars.first(), bars.last()) else { return el() };
    let slot = width / bars.len() as f32;
    let bar_w = (slot * 0.56).min(BAR_MAX).round();
    let most = bars.iter().map(|b| b.amount).chain(line).max().unwrap_or_default().to_units_f64().max(0.01);
    let top = |m: Money| LABEL_H + height - ((m.to_units_f64() / most) as f32 * height).max(2.0);
    let small = theme::tabular(k.ty.small);

    // Every amount when they fit over their bars (with cents when all are small), in short when
    // that fits, else only its own.
    let fits = |words: &dyn Fn(Money) -> String| widest_figure(bars.iter().map(|b| words(b.amount)), k.ty.small_medium) <= slot - 4.0;
    let cents = bars.iter().all(|b| b.amount < Money::from_units(100));
    let (whole, short) = (|m: Money| if cents { m.format(sym) } else { bar_label(m, sym) }, |m: Money| m.format_compact(sym));
    let (words, every): (&dyn Fn(Money) -> String, bool) = if fits(&whole) { (&whole, true) } else { (&short, fits(&short)) };
    // Bills more than ten months apart need their year.
    let day = |d: Date| if first.date.days_until(last.date) > 300 { format!("{} \u{2019}{:02}", d.month_short(), d.year().rem_euclid(100)) } else { format!("{} {}", d.month_short(), d.day()) };
    let step = (widest_figure(bars.iter().map(|b| day(b.date)), k.ty.small) / (slot - 4.0).max(1.0)).ceil().max(1.0) as usize;
    let centred = |words: String, font, ink, i: usize, y: f32| {
        let w = text_width(&words, font) + 2.0;
        let x = (slot * (i as f32 + 0.5) - w * 0.5).clamp(0.0, (width - w).max(0.0));
        text(words).font(font).color(ink).single_line().align(Align::Center).w(w).absolute(x, y)
    };

    let mut plot = el().w_full().h(LABEL_H + height + DATE_H).a11y_hidden()
        .child(el().absolute(0.0, LABEL_H + height).w_full().h(1.0).fill(k.c.border_weak));
    let line_y = line.map(top);
    for (i, b) in bars.iter().enumerate() {
        let y = top(b.amount);
        let ink = if b.own { theme::blue(k) } else { theme::pair(k, "#b4bfce", "#62728d") };
        plot = plot.child(el().absolute(slot * i as f32 + (slot - bar_w) * 0.5, y).w(bar_w).h(LABEL_H + height - y).corners([4.0, 4.0, 0.0, 0.0]).fill(ink));
        if every || b.own && i + 1 == bars.len() {
            // Over the line when the line would run through it.
            let at = y - LABEL_H + 2.0;
            let at = line_y.filter(|l| at - 1.0 < *l && *l < y).map_or(at, |l| l - LABEL_H + 1.0);
            let (font, ink) = if b.own { (theme::tabular(k.ty.small_medium), k.c.text_accent) } else { (small, k.c.text_muted) };
            plot = plot.child(centred(words(b.amount), font, ink, i, at));
        }
        if (bars.len() - 1 - i).is_multiple_of(step) {
            plot = plot.child(centred(day(b.date), small, k.c.text_muted, i, LABEL_H + height + 6.0));
        }
    }
    if let Some(y) = line_y {
        let dash = Shape::new().stroke_styled(vec![[0.0, 0.5], [width, 0.5]], false, 1.0, StrokeStyle::new().with_dash_array([4.0, 3.0]), k.c.text_muted);
        plot = plot.child(canvas(dash).size(width, 1.0).absolute(0.0, y - 0.5));
    }
    let bands = bars.iter().enumerate().map(|(i, b)| {
        el().key(format!("{key}-bill-{}", b.bill)).absolute(slot * i as f32, 0.0).w(slot).h(LABEL_H + height + DATE_H).role("listitem").label(b.words.clone()).help(b.words.clone())
    });
    el().key(key).w_full().h(LABEL_H + height + DATE_H).role("list").label(title.to_owned()).child(plot).children(bands)
}
