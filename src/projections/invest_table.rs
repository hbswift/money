//! "A regular investment"'s table: the years along the way, with paid in, growth, the value
//! and the value two points either side (`invest.rs` has the rest of the view).

use rune::{Align, El, col, row, text};
use rune_kit::Kit;

use super::invest::at;
use super::years_word;
use crate::app::App;
use crate::model::Money;
use crate::model::projection::format_rate_percent;
use crate::ui::MoneyText;
use crate::ui::theme::tabular;

/// The years along the way: paid in, growth, the value, and the value two points either side.
pub(super) fn table(s: &App, k: &Kit) -> El {
    let (p, sym) = (s.invest_preview(), s.symbol());
    let (low, high) = p.nearby_rates();
    let (low, high) = (low.max(-crate::model::projection::MAX_RATE_BP), high.min(crate::model::projection::MAX_RATE_BP));
    const W: f32 = 96.0;
    let h = |t: String, strong: bool| {
        text(t).font(if strong { k.ty.small_medium } else { k.ty.small }).color(k.c.text_muted).w(W).grow(1.0).align(Align::End).single_line()
    };
    let head = row()
        .w_full()
        .gap(8.0)
        .py(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text("After").font(k.ty.small).color(k.c.text_muted).w(72.0))
        .child(h("Paid in".into(), false))
        .child(h("Growth".into(), false))
        .child(h(format!("At {}", format_rate_percent(p.annual_rate_bp)), true))
        .child(h(format!("At {}", format_rate_percent(low)), false))
        .child(h(format!("At {}", format_rate_percent(high)), false));
    let years = p.milestone_years();
    let last = years.len();
    let rows = years.into_iter().enumerate().map(|(i, y)| {
        let o = at(s, y, p.annual_rate_bp, p.compounding);
        let amount = |m: Money, strong: bool, muted: bool| {
            let t = MoneyText::new(m, sym).whole().compact_if_huge().style(tabular(if strong { k.ty.ui_medium } else { k.ty.ui }));
            if muted { t.muted() } else { t }.build(k).w(W).grow(1.0)
        };
        let mut r = row()
            .key(format!("projections/invest/after-{y}"))
            .w_full()
            .gap(8.0)
            .h(30.0)
            .items_center()
            .label(format!("After {}: {}", years_word(y), o.value.format(sym)))
            .child(text(years_word(y)).font(k.ty.ui).color(k.c.text_base).w(72.0).single_line())
            .child(amount(o.paid_in, false, false))
            .child(amount(o.growth(), false, false))
            .child(amount(o.value, true, false))
            .child(amount(at(s, y, low, p.compounding).value, false, true))
            .child(amount(at(s, y, high, p.compounding).value, false, true));
        if i + 1 != last {
            r = r.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
        }
        r
    });
    col().key("projections/invest/table").w_full().child(head).children(rows)
}
