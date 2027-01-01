//! Monthly spending bars: stacked or single-series monthly totals with optional last-year
//! ticks, rolling-average overlay line, incomplete-month / record-gap marks, and clickable
//! month selection. Drawn on a canvas like [`super::plot`].

use std::rc::Rc;

use rune::{Color, Cursor, El, Key, KeyEvent, LineCap, Mods, Shape, StrokeStyle, Tx, canvas, col, el, row, text};
use rune_kit::Kit;

use super::chart::nice_range;
use super::theme;
use crate::model::{Money, MoneyFmt, MoneyFmtOwned, month_short};

const VIEW: f32 = 100.0;

type Hover = Rc<dyn Fn(El, Option<usize>) -> El>;
type SelectFn = Rc<dyn Fn(El, usize, usize, String) -> El>;

/// Visual status of one month slot on [`MonthBars`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarKind {
    #[default]
    Normal,
    /// In-progress or partial-range month: translucent bar with a solid outline.
    Incomplete,
    /// Complete month with no bills recorded in the book: amber gap mark on baseline.
    RecordGap,
    /// Strictly before records began: faint baseline dot.
    BeforeRecords,
}

/// One month: the stacked parts (bottom first), last year's total, and optional status.
#[derive(Clone, Copy, Default)]
pub struct Month {
    pub low: Money,
    pub high: Money,
    pub last_year: Option<Money>,
    pub kind: BarKind,
}

pub struct MonthBars {
    key: String,
    fmt: MoneyFmtOwned,
    label: String,
    names: [String; 2],
    months: Vec<Month>,
    colors: (Color, Color),
    height: f32,
    hovered: Option<usize>,
    selected: Option<usize>,
    selected_label: Option<String>,
    overlay: Option<(Vec<Option<Money>>, Color)>,
    focus: Option<Hover>,
    hover: Option<Hover>,
    select: Option<SelectFn>,
    /// Labels under the bars, one per bucket (blank to skip one); January-first month names
    /// when not given.
    axis: Option<Vec<String>>,
    /// Each bucket's whole accessible name, when the caller words it (B10's date ranges).
    spoken: Option<Vec<String>>,
    /// About how wide the plot is: past 35 points a bucket it scrolls sideways.
    room: Option<f32>,
}

impl MonthBars {
    pub fn new(key: impl Into<String>, fmt: MoneyFmt<'_>) -> MonthBars {
        MonthBars {
            key: key.into(),
            fmt: fmt.to_owned(),
            label: String::new(),
            names: ["Utilities".into(), "Everything else".into()],
            months: Vec::new(),
            colors: (Color::BLACK, Color::BLACK),
            height: 200.0,
            hovered: None,
            selected: None,
            selected_label: None,
            overlay: None,
            focus: None,
            hover: None,
            select: None,
            axis: None,
            spoken: None,
            room: None,
        }
    }

    pub fn label(mut self, l: impl Into<String>) -> Self {
        self.label = l.into();
        self
    }

    /// What the two parts are called (for the readout and assistive technology).
    pub fn names(mut self, low: &str, high: &str) -> Self {
        self.names = [low.to_owned(), high.to_owned()];
        self
    }

    /// Labels under the bars, one per bucket ("" leaves a bucket unlabelled).
    pub fn axis(mut self, labels: Vec<String>) -> Self {
        self.axis = Some(labels);
        self
    }

    /// Each bucket's accessible name, in full.
    pub fn spoken(mut self, names: Vec<String>) -> Self {
        self.spoken = Some(names);
        self
    }

    /// About how wide the plot area will be: with buckets narrower than 35 points it keeps
    /// 35 a bucket and scrolls sideways under a fixed value axis.
    pub fn room(mut self, width: f32) -> Self {
        self.room = Some(width);
        self
    }

    pub fn months(mut self, m: Vec<Month>) -> Self {
        self.months = m;
        self
    }

    /// The lower part's colour and the upper part's.
    pub fn colors(mut self, low: Color, high: Color) -> Self {
        self.colors = (low, high);
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    pub fn hovered(mut self, i: Option<usize>) -> Self {
        self.hovered = i;
        self
    }

    /// Marks one month bar as selected (accent blue, with an optional compact value label).
    pub fn selected(mut self, i: Option<usize>, value_label: Option<String>) -> Self {
        self.selected = i;
        self.selected_label = value_label;
        self
    }

    /// Draws an optional overlay series (e.g., rolling average) across `Some` points, breaking
    /// cleanly across `None` entries.
    pub fn overlay_line(mut self, values: Vec<Option<Money>>, color: Color) -> Self {
        self.overlay = Some((values, color));
        self
    }

    pub fn on_focus<S: 'static>(mut self, f: impl Fn(&mut S, Option<usize>) + 'static) -> Self {
        let f = Rc::new(f);
        self.focus = Some(Rc::new(move |e, at| {
            let f = f.clone();
            e.focusable(true).on_focus_change(move |s: &mut S, focused, tx| {
                f(s, at.filter(|_| focused && tx.focus_visible()));
            })
        }));
        self
    }

    pub fn on_hover<S: 'static>(mut self, f: impl Fn(&mut S, Option<usize>) + 'static) -> Self {
        let f = Rc::new(f);
        self.hover = Some(Rc::new(move |e: El, at: Option<usize>| {
            let f = f.clone();
            match at {
                Some(i) => e.on_hover(move |s: &mut S| f(s, Some(i))),
                None => e.on_hover_change(move |s: &mut S, inside: bool, _| {
                    if !inside {
                        f(s, None)
                    }
                }),
            }
        }));
        self
    }

    /// Makes each month bar clickable and keyboard-selectable (Left/Right/Home/End + Return/Space).
    pub fn on_select<S: 'static>(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        let f = Rc::new(f);
        self.select = Some(Rc::new(move |e: El, i: usize, n: usize, prefix: String| {
            let f_press = f.clone();
            let f_key = f.clone();
            e.role("button")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut S, tx: &mut Tx| f_press(s, i, tx))
                .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    if ev.mods != Mods::default() {
                        return false;
                    }
                    let target = match &ev.key {
                        Key::Text(t) if t == " " => {
                            f_key(s, i, tx);
                            return true;
                        }
                        Key::Right if n > 0 => (i + 1) % n,
                        Key::Left if n > 0 => (i + n - 1) % n,
                        Key::Home if n > 0 => 0,
                        Key::End if n > 0 => n - 1,
                        _ => return false,
                    };
                    let target_key = format!("{prefix}-band-{target}");
                    tx.focus(target_key.clone(), true);
                    tx.scroll_into_view_in(format!("{prefix}-scroll"), target_key);
                    true
                })
        }));
        self
    }

    fn item(&self, i: usize, m: &Month) -> String {
        if let Some(name) = self.spoken.as_ref().and_then(|s| s.get(i)) {
            return name.clone();
        }
        let sym = self.fmt.as_fmt();
        let mut s = format!(
            "{}: total {}, {} {}, {} {}",
            month_short(i as u32 + 1),
            (m.low + m.high).format(sym),
            self.names[0],
            m.low.format(sym),
            self.names[1],
            m.high.format(sym)
        );
        if let Some(l) = m.last_year {
            s += &format!(", last year {}", l.format(sym));
        }
        s
    }

    pub fn build(self, k: &Kit) -> El {
        if self.fmt.is_hidden() { return super::privacy::chart_hidden(k, self.key, self.label, self.height + 32.0); }
        let c = &k.c;
        let n = self.months.len().max(1);
        let overlay_vals = self.overlay.iter().flat_map(|(vals, _)| vals.iter().copied().flatten());
        let tops = self.months.iter().flat_map(|m| [m.low + m.high, m.last_year.unwrap_or_default()]).chain(overlay_vals).chain([Money::ZERO]);
        let (lo, hi) = nice_range(tops);
        let h = self.height;
        let y = |v: f32| (1.0 - (v - lo) / (hi - lo)).clamp(0.0, 1.0) * h;
        let step = {
            let raw = (hi - lo) / 4.0;
            let p = 10f32.powf(raw.log10().floor());
            p * [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(|m| raw / p <= *m).unwrap_or(10.0)
        };
        let mut grid = Shape::new();
        let font = k.ty.small;
        let mut ticks = Vec::new();
        let mut axis_w = 26.0_f32;
        for i in (lo / step).ceil() as i32..=(hi / step).floor() as i32 {
            let t = i as f32 * step;
            let gy = y(t) * VIEW / h;
            let words = super::chart::tick_label(t, self.fmt.currency_symbol());
            axis_w = axis_w.max(rune::text::measure(&words, &[], font, None).0.ceil());
            ticks.push((y(t), words));
            grid = if i == 0 {
                grid.line([0.0, gy], [VIEW, gy], 1.0, LineCap::Butt, c.border_base)
            } else {
                grid.stroke_styled(vec![[0.0, gy], [VIEW, gy]], false, 1.0,
                    StrokeStyle::new().with_dash_array([3.0, 3.0]), c.border_weak)
            };
        }
        let mut axis = el().key("y-axis").w(axis_w).h(h).mr(12.0).a11y_hidden();
        for (at, words) in ticks {
            axis = axis.child(text(words).font(font).color(c.text_muted).single_line()
                .w(axis_w).align(rune::Align::End).absolute(0.0, at - 8.0));
        }

        let active_any = self.hovered.or(self.selected);
        let trend_mode = self.selected.is_some() || self.overlay.is_some();
        let mut bars = row().key("bars").absolute(0.0, 0.0).w_full().h_full().a11y_hidden();
        for (i, m) in self.months.iter().enumerate() {
            let is_selected = self.selected == Some(i);
            let is_hovered = self.hovered == Some(i);
            let emphasized = if self.selected.is_some() { is_selected } else { is_hovered };
            let fade = |col: Color| if !emphasized && !is_hovered && active_any.is_some() { col.alpha(col.a * 0.78) } else { col };
            let high_ink = if emphasized { theme::blue(k) } else { fade(self.colors.1) };
            // A refund can bring a component below zero; draw the net total with utilities clipped.
            let total = (m.low + m.high).to_units_f64() as f32;
            let utilities = (m.low.to_units_f64() as f32).clamp(total.min(0.0), total.max(0.0));
            let (zero, split, mut end) = (y(0.0), y(utilities), y(total));
            // Keep tiny non-zero trend bars visibly drawn (at least 2pt) without altering Spending.
            if trend_mode && total != 0.0 && (end - zero).abs() < 2.0 {
                end = if total > 0.0 { (zero - 2.0).max(0.0) } else { (zero + 2.0).min(h) };
            }
            let mut bar = col().key("bar").w_frac(0.56).h_full();
            let outer = if total < 0.0 { [0.0, 0.0, 4.5, 4.5] } else { [4.5, 4.5, 0.0, 0.0] };
            match m.kind {
                BarKind::RecordGap => {
                    let mark_y = (zero - 4.0).clamp(0.0, (h - 8.0).max(0.0));
                    bar = bar.child(
                        el().key("gap").absolute(0.0, mark_y).w_full().h(6.0).radius(3.0)
                            .fill(theme::amber(k).alpha(if k.dark { 0.22 } else { 0.16 }))
                            .border(1.5, theme::amber(k)),
                    );
                }
                BarKind::BeforeRecords => {
                    let dot_y = (zero - 2.0).clamp(0.0, (h - 4.0).max(0.0));
                    bar = bar.child(
                        row().key("before").absolute(0.0, dot_y).w_full().h(4.0).justify_center()
                            .child(el().size(4.0, 4.0).radius(2.0).fill(c.border_strong)),
                    );
                }
                BarKind::Normal | BarKind::Incomplete => {
                    if utilities != 0.0 {
                        bar = bar.child(el().key("low").absolute(0.0, zero.min(split)).w_full().h((zero - split).abs())
                            .corners(if split == end { outer } else { [0.0; 4] }).fill(fade(self.colors.0)));
                    }
                    if split != end {
                        let gap = if utilities != 0.0 { 1.0_f32.min((end - split).abs() / 2.0) } else { 0.0 };
                        let top = if total < 0.0 { split + gap } else { end };
                        let seg_h = if trend_mode { ((end - split).abs() - gap).max(2.0) } else { (end - split).abs() - gap };
                        let seg = el().key("high").absolute(0.0, top).w_full().h(seg_h).corners(outer);
                        let seg = if m.kind == BarKind::Incomplete {
                            seg.fill(high_ink.alpha(if k.dark { 0.34 } else { 0.28 })).border(1.5, high_ink)
                        } else {
                            seg.fill(high_ink)
                        };
                        bar = bar.child(seg);
                    } else if m.kind == BarKind::Incomplete {
                        // Incomplete month with $0 logged so far: subtle outlined baseline cap.
                        let cap_y = (zero - 4.0).clamp(0.0, (h - 4.0).max(0.0));
                        bar = bar.child(el().key("cap").absolute(0.0, cap_y).w_full().h(4.0).corners([3.0, 3.0, 0.0, 0.0])
                            .fill(high_ink.alpha(0.18)).border(1.0, high_ink));
                    }
                }
            }
            if let Some(last) = m.last_year.filter(|l| !l.is_zero()) {
                let at = y(last.to_units_f64() as f32);
                bar = bar.child(el().key("last").absolute(0.0, at - 0.85).w_full().h(1.7).radius(1.0).fill(theme::secondary(k)));
            }
            let alpha = if !is_hovered && !is_selected { 0.0 } else if self.selected.is_none() { 0.09 } else if is_selected { 0.11 } else { 0.07 };
            let mut slot = row().key(format!("slot-{i}")).w_frac(1.0 / n as f32).h_full().justify_center()
                .child(el().key("tint").absolute(2.0, -8.0).w_frac(0.9).h(h + 8.0).radius(7.0).fill(theme::blue(k).alpha(alpha)))
                .child(bar);
            if is_selected
                && let Some(lbl) = &self.selected_label
            {
                let ov_i = self.overlay.as_ref().and_then(|(v, _)| v.get(i).copied().flatten());
                let above = |start: f32, pos_only: bool| {
                    let mut top = start;
                    if let Some(l) = m.last_year.filter(|l| if pos_only { l.is_positive() } else { !l.is_zero() }) {
                        top = top.min(y(l.to_units_f64() as f32) - 2.0);
                    }
                    if let Some(ov) = ov_i.filter(|v| !pos_only || v.is_positive()) {
                        top = top.min(y(ov.to_units_f64() as f32) - 5.0);
                    }
                    (top - 18.0).max(-16.0)
                };
                let lbl_y = if total < 0.0 {
                    let mut bot = end;
                    if let Some(l) = m.last_year.filter(|l| l.is_negative()) {
                        bot = bot.max(y(l.to_units_f64() as f32) + 2.0);
                    }
                    if let Some(ov) = ov_i.filter(|v| v.is_negative()) {
                        bot = bot.max(y(ov.to_units_f64() as f32) + 5.0);
                    }
                    if bot + 18.0 <= h { bot + 2.0 } else { above(zero, true) }
                } else {
                    above(end, false)
                };
                slot = slot.child(
                    row().key("label").absolute(0.0, lbl_y).w_full().justify_center()
                        .child(text(lbl.clone()).font(theme::tabular(k.ty.small_medium)).color(theme::blue(k)).single_line().mx(-16.0)),
                );
            }
            bars = bars.child(slot);
        }

        // Optional rolling-average overlay line drawn above the bars in normalized canvas space.
        let mut overlay_shape = Shape::new();
        if let Some((vals, line_ink)) = &self.overlay {
            let x_of = |i: usize| (i as f32 + 0.5) / n as f32 * VIEW;
            let y_of = |m: Money| y(m.to_units_f64() as f32) * VIEW / h;
            let mut run: Vec<[f32; 2]> = Vec::new();
            for i in 0..n {
                if let Some(Some(v)) = vals.get(i) {
                    run.push([x_of(i), y_of(*v)]);
                } else if run.len() > 1 {
                    overlay_shape = overlay_shape.stroke(std::mem::take(&mut run), 2.2, *line_ink);
                } else {
                    run.clear();
                }
            }
            if run.len() > 1 {
                overlay_shape = overlay_shape.stroke(run, 2.2, *line_ink);
            }
            for i in 0..n {
                if let Some(Some(v)) = vals.get(i) {
                    let pt = [x_of(i), y_of(*v)];
                    let active = self.hovered == Some(i) || self.selected == Some(i);
                    let outer_d = if active { 9.5 } else { 7.0 };
                    let inner_d = if active { 6.0 } else { 4.2 };
                    overlay_shape = overlay_shape
                        .line(pt, [pt[0] + 1e-3, pt[1]], outer_d, LineCap::Round, c.bg_base)
                        .line(pt, [pt[0] + 1e-3, pt[1]], inner_d, LineCap::Round, *line_ink);
                }
            }
        }

        let mut plot = el().key(format!("{}-plot", self.key)).w_full().h(h)
            .child(canvas(grid.view_box(VIEW, VIEW)).key("grid").absolute(0.0, 0.0).w_full().h_full().a11y_hidden())
            .child(bars);
        if self.overlay.is_some() {
            plot = plot.child(canvas(overlay_shape.view_box(VIEW, VIEW)).key("overlay").absolute(0.0, 0.0).w_full().h_full().a11y_hidden());
        }

        // A horizontal group supports Left/Right; Rune treats lists as vertical.
        let mut hits = row().key("bands").focus_group().role("group").label("Months").absolute(0.0, 0.0).w_full().h_full();
        for (i, m) in self.months.iter().enumerate() {
            let mut band = el().key(format!("{}-band-{i}", self.key)).role("group").label(self.item(i, m)).position_in_set(i + 1, n).w_frac(1.0 / n as f32).h_full();
            if self.selected.is_some() {
                band = band.a11y_selected(self.selected == Some(i));
            }
            band = match &self.select {
                Some(sel) => sel(band, i, n, self.key.clone()),
                None => band,
            };
            band = match &self.focus { Some(f) => f(band, Some(i)), None => band };
            band = match &self.hover {
                Some(hv) => hv(band, Some(i)),
                None => band,
            };
            if self.select.is_some() {
                band = k.focus_ring(band, 2.0, -2.0);
            }
            hits = hits.child(band);
        }
        plot = plot.child(hits);
        if let Some(hv) = &self.hover {
            plot = hv(plot, None);
        }

        let reserve_sel = self.selected.is_some();
        let wide = self.room.map(|room| n as f32 * 35.0 - (room - axis_w - 12.0)).is_some_and(|over| over > 0.0);
        let mut xs = row().key("x-axis").w_full().pt(8.0).a11y_hidden();
        for i in 0..n {
            let active = self.selected == Some(i) || (self.selected.is_none() && self.hovered == Some(i));
            let ink = if active { theme::blue(k) } else { c.text_muted };
            let words = match &self.axis {
                Some(labels) => labels.get(i).cloned().unwrap_or_default(),
                None => month_short(i as u32 + 1).to_owned(),
            };
            // Labels may run past a narrow slot (`Nov ’25`): centred on it, never clipped.
            let style = if self.selected == Some(i) { k.ty.small_medium } else { font };
            let lbl = text(words).font(style).color(ink).single_line().min_w(0.0);
            let slot = match (wide && reserve_sel, i == 0, i + 1 == n) {
                (true, true, false) => row().w_frac(1.0 / n as f32).justify_start().child(lbl.mr(-24.0)),
                (true, false, true) => row().w_frac(1.0 / n as f32).justify_end().child(lbl.ml(-24.0)),
                _ => row().w_frac(1.0 / n as f32).justify_center().child(lbl.mx(-12.0)),
            };
            xs = xs.child(slot);
        }
        let top_pad = if reserve_sel { 16.0 } else { 0.0 };
        let mut body = col().grow(1.0).w(0.0).min_w(0.0).child(plot).child(xs);
        if reserve_sel { body = body.pt(top_pad); }
        if wide {
            let cw = n as f32 * 35.0;
            body = k.scroll_bar(col().key(format!("{}-scroll", self.key)).grow(1.0).w(0.0).min_w(0.0).h(h + 34.0 + top_pad).scroll_x().child(body.grow(0.0).w(cw).min_w(cw)));
        }
        let inner = if reserve_sel { row().w_full().items_start().child(axis.mt(top_pad)).child(body) }
            else { row().w_full().items_start().pt(8.0).child(axis).child(body) };
        col().key(self.key.clone()).role("group").label(self.label).w_full().child(inner)
    }
}

fn legend_row(k: &Kit, mark: El, words: &str) -> El {
    row().gap(8.0).items_center().child(mark.a11y_hidden()).child(text(words.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line())
}

/// A legend entry: a swatch (or a tick when `tick`) and its words.
pub fn legend_item(k: &Kit, color: Color, words: &str, tick: bool) -> El {
    let mark = if tick { el().size(14.0, 2.0).fill(color) } else { el().size(8.0, 8.0).radius(4.0).fill(color) };
    legend_row(k, mark, words)
}

/// A legend entry for an overlay line (e.g., rolling average): line with centered dot.
pub fn legend_line(k: &Kit, color: Color, words: &str) -> El {
    let mark = el().size(16.0, 8.0)
        .child(el().absolute(0.0, 3.0).size(16.0, 2.0).radius(1.0).fill(color))
        .child(el().absolute(5.0, 1.0).size(6.0, 6.0).radius(3.0).fill(color));
    legend_row(k, mark, words)
}

/// A legend entry for an incomplete month: translucent swatch with a solid border.
pub fn legend_incomplete(k: &Kit, color: Color, words: &str) -> El {
    let mark = el().size(8.0, 8.0).radius(2.0).fill(color.alpha(if k.dark { 0.34 } else { 0.28 })).border(1.5, color);
    legend_row(k, mark, words)
}

/// A legend entry for a record gap: outlined amber pill.
pub fn legend_gap(k: &Kit, color: Color, words: &str) -> El {
    let mark = el().size(12.0, 6.0).radius(3.0).fill(color.alpha(if k.dark { 0.22 } else { 0.16 })).border(1.5, color);
    legend_row(k, mark, words)
}
