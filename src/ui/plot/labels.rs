//! Visible end labels and point descriptions shared by Money's line charts.

use rune::{El, col, el, row, text};
use rune_kit::Kit;

use super::{Line, Plot, VIEW};
use crate::model::Money;
use crate::ui::theme::{self, tabular};

impl Plot {
    /// Place labels in order, with a single compact line per series on
    /// crowded plots. With many scenarios a legend flows below the plot.
    pub(super) fn stacked_legend(&self) -> bool {
        self.end_labels && self.lines.len() as f32 * 21.0 > self.height
    }

    pub(super) fn legend(&self, k: &Kit) -> El {
        row().key("end-legend").w_full().items_center().flex_wrap().gap(16.0).pt(8.0)
            .children(self.lines.iter().map(|l| {
                let value = l.words(l.values.len().saturating_sub(1), &self.symbol);
                row().gap(4.0).items_center().max_w(280.0)
                    .child(el().size(8.0, 8.0).radius(4.0).fill(l.color))
                    .child(text(l.name.clone()).font(k.ty.ui).color(k.c.text_muted).shrink().min_w(0.0).single_line().truncate().help_when_truncated(l.name.clone()))
                    .child(text(value).font(tabular(k.ty.ui_medium)).color(k.c.text_base).single_line())
            }))
    }

    pub(super) fn gutter(&self, k: &Kit, h: f32, y: &dyn Fn(Money) -> f32) -> El {
        let expanded = self.forecast.is_some() && self.lines.len() <= 4;
        let line = if expanded { 50.0 } else { 21.0 };
        let mut ends: Vec<(f32, &Line, Money)> =
            self.lines.iter().filter_map(|l| l.values.last().map(|v| (y(*v) / VIEW * h, l, *v))).collect();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut placed = Vec::with_capacity(ends.len());
        let mut min_y = if expanded { -12.0 } else { 0.0 };
        for (i, (at, ..)) in ends.iter().enumerate() {
            // Reserve enough space below for every following scenario.
            let max_y = h - (ends.len() - i) as f32 * line;
            let top = (*at - line / 2.0).min(max_y).max(min_y);
            placed.push(top);
            min_y = top + line;
        }
        let width = if expanded { 148.0 } else { 151.0 };
        let gap = if expanded { 16.0 } else { 12.0 };
        let mut g = el().key("end-labels").w(width).h(h).ml(gap).a11y_hidden();
        for ((_, l, v), top) in ends.iter().zip(placed) {
            let name = text(l.name.clone()).font(if expanded { k.ty.ui } else { k.ty.small }).color(k.c.text_muted)
                .single_line().truncate().help_when_truncated(l.name.clone()).shrink().min_w(0.0);
            let dot = el().size(8.0, 8.0).radius(4.0).mt(if expanded { 4.0 } else { 0.0 }).fill(l.color);
            let content = if expanded {
                let amount = crate::ui::headline(k, *v, &self.symbol, width - 16.0, 18.0);
                row().gap(8.0).items_start().pt(4.0).child(dot)
                    .child(col().w(0.0).grow(1.0).min_w(0.0).child(name).child(amount))
            } else {
                row().gap(4.0).items_center().child(dot).child(name).child(el().grow(1.0))
                    .child(text(v.format_compact(&self.symbol)).font(tabular(k.ty.ui_medium)).color(k.c.text_base).single_line())
            };
            g = g.child(content.absolute(0.0, top).w(width).h(line));
        }
        g
    }

    /// Put the values on the side opposite the pointer.
    pub(super) fn forecast_readout(&self, k: &Kit, i: usize) -> El {
        let tip = col().key("readout").w(216.0).padding(12.0).gap(4.0);
        let mut rows = tooltip(k, tip);
        if let Some(label) = self.labels.get(i) {
            rows = rows.child(text(label.clone()).font(k.ty.ui_medium).color(k.c.text_base));
        }
        for l in &self.lines {
            let Some(v) = l.values.get(i) else { continue };
            let dot = self.phases.as_ref().filter(|p| i > p.index).map_or(l.color, |p| p.after);
            rows = rows.child(row().w_full().gap(8.0).items_center()
                .child(el().size(8.0, 8.0).radius(4.0).fill(dot))
                .child(text(l.name.clone()).font(k.ty.small).color(k.c.text_muted)
                    .single_line().min_w(0.0).grow(1.0).w(0.0).truncate())
                .child(crate::ui::MoneyText::new(*v, &self.symbol).whole().compact_if_huge()
                    .style(k.ty.small_medium).build(k)));
        }
        let slot = row().absolute(0.0, 0.0).w_full().px(4.0).items_start();
        if 2 * i < self.points() { slot.justify_end() } else { slot }.child(rows)
    }

    /// The hovered point's label and each line's value there.
    pub(super) fn readout(&self, k: &Kit, i: usize) -> El {
        // Several lines' values don't fit one row in a narrow card: they wrap under each other.
        let mut r = row().key("readout").w_full().min_h(18.0).gap(12.0).items_center().min_w(0.0).flex_wrap();
        if let Some(l) = self.labels.get(i) {
            r = r.child(text(l.clone()).font(k.ty.small).color(k.c.text_muted).single_line());
        }
        for l in &self.lines {
            let v = l.words(i, &self.symbol);
            r = r.child(
                row().max_w(300.0)
                    .gap(4.0)
                    .items_center()
                    .child(el().size(8.0, 8.0).radius(4.0).fill(l.color))
                    .child(text(format!("{} {v}", l.name)).font(tabular(k.ty.small)).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0)),
            );
        }
        r
    }

    /// What assistive technology reads for point `i`: `Jun 2025: Net worth $412K`.
    pub(super) fn item(&self, i: usize) -> String {
        let head = self.labels.get(i).cloned().unwrap_or_else(|| (i + 1).to_string());
        let values: Vec<String> = self
            .lines
            .iter()
            .map(|l| format!("{} {}", l.name, l.words(i, &self.symbol)))
            .collect();
        format!("{head}: {}", values.join(", "))
    }
}

pub(super) fn tooltip(k: &Kit, tip: El) -> El {
    let tip = tip.radius(k.radius.md).fill(theme::card_fill(k)).border(1.0, k.c.border_weak);
    k.elevate(tip, &k.elevation.floating)
}
