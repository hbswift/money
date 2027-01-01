//! "A regular investment": Projections' second view. A starting amount (optional), an amount,
//! how often, at the beginning or the end of each period, an annual rate, a number of years and how the rate compounds;
//! the answer, what was paid in and what grew, a chart of the two, and a table of the years
//! along the way with two rates either side. The inputs are saved with the book
//! (`Data::invest`); the arithmetic is `model::invest`.
//!
//! Like the assumptions, a field previews a valid draft until committed. Invalid
//! text leaves the calculation and the book at the value from before the edit.
//!
//! Keys: `projections/invest/{start,amount,cadence,when,rate,years,compounding}`, the answer
//! `projections/invest/answer`, `…/paid-in`, `…/growth`, the chart `…/chart`, rows
//! `…/after-{years}`, the example `…/example`.

use crate::instant::PickNow;
use crate::ui::edits::OffWhenLocked;
use rune::{Align, El, Key, KeyEvent, TextEdit, Tx, col, row, text};
use rune_kit::{Field as KitField, Kit, SegmentedControl, Select, SelectAppearance, SelectState, TextInput};

use super::years_word;
use crate::app::App;
use crate::model::invest::{Cadence, Compounding, InvestPlan, parse_years};
use crate::model::projection::{format_rate, format_rate_percent, parse_rate};
use crate::model::{Date, Money};
use crate::ui::plot::Plot;
use crate::ui::theme::{self, CARD_LABEL, HEADLINE, book_ink, tabular};
use crate::ui::{MoneyText, card, section};

/// A field being typed in, and why what it holds can't be used.
#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub edit: TextEdit,
    pub error: Option<String>,
    /// The amount's field as its last change left it (`ui::grouping::draw` keeps it).
    pub prior: crate::ui::grouping::Prior,
}

impl Cell {
    pub fn new(text: impl Into<String>) -> Cell {
        Cell { edit: TextEdit::new(text), error: None, prior: Default::default() }
    }

    /// Replaces the Amount cell's text as the app sets it (focus kept, caret at the end), drawn
    /// grouped through the one call that keeps the drawing and `prior` in step. Only tests set
    /// a cell's text: the app's cells are typed in.
    #[cfg(test)]
    pub fn set_amount_text(&mut self, text: impl Into<String>) {
        crate::ui::grouping::set_text(&mut self.edit, &mut self.prior, text);
    }
}

/// The view's transient state: the fields while typed in, the cadence menu, the chart hover.
#[derive(Clone, Debug, Default)]
pub struct Form {
    /// The valid plan currently previewed in the results.
    preview: Option<(Input, InvestPlan)>,
    pub start: Option<Cell>,
    pub amount: Option<Cell>,
    pub rate: Option<Cell>,
    pub years: Option<Cell>,
    pub cadence_menu: SelectState,
    pub hover: Option<usize>,
}

/// Which typed field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// The starting amount, already invested at the start.
    Start,
    Amount,
    Rate,
    Years,
}

/// What a field shows for the saved plan.
pub fn shown(p: &InvestPlan, input: Input) -> String {
    match input {
        Input::Start if p.start.is_zero() => String::new(),
        Input::Start => p.start.format_plain(),
        Input::Amount if p.amount.is_zero() => String::new(),
        Input::Amount => p.amount.format_plain(),
        Input::Rate => format_rate(p.annual_rate_bp),
        Input::Years => p.years.to_string(),
    }
}

fn slot(f: &mut Form, input: Input) -> &mut Option<Cell> {
    match input {
        Input::Start => &mut f.start,
        Input::Amount => &mut f.amount,
        Input::Rate => &mut f.rate,
        Input::Years => &mut f.years,
    }
}

fn cell(f: &Form, input: Input) -> Option<&Cell> {
    match input {
        Input::Start => f.start.as_ref(),
        Input::Amount => f.amount.as_ref(),
        Input::Rate => f.rate.as_ref(),
        Input::Years => f.years.as_ref(),
    }
}

/// The lens to a field's draft, created from the saved value on first use.
fn lens(input: Input, hidden: bool) -> impl for<'a> Fn(&'a mut App) -> &'a mut TextEdit + Clone + 'static {
    let grouped = input.is_amount();
    move |s: &mut App| {
        let current = shown(&s.data.invest, input);
        let edit = &mut slot(&mut s.projections.invest, input).get_or_insert_with(|| {
            let mut c = Cell::new(current);
            if grouped {
                crate::ui::draw_masked(&mut c.edit, &mut c.prior, hidden, true);
            }
            c
        }).edit;
        crate::ui::sync_mask(edit, hidden, grouped)
    }
}

impl App {
    pub(super) fn invest_preview(&self) -> &InvestPlan {
        self.projections.invest.preview.as_ref().map_or(&self.data.invest, |(_, p)| p)
    }

    /// A field was typed in. Never send an intermediate value to the saver.
    pub fn invest_typed(&mut self, input: Input) {
        if let Some((prior, _)) = self.projections.invest.preview
            && prior != input
        {
            self.invest_committed(prior);
        }
        let symbol = self.currency_symbol().to_owned();
        let hidden = self.hide_amounts;
        let Some(c) = slot(&mut self.projections.invest, input).as_mut() else { return };
        if input.is_amount() {
            crate::ui::draw_masked(&mut c.edit, &mut c.prior, hidden, true);
        }
        let typed = c.edit.text.clone();
        let mut plan = self.data.invest;
        let result = match input {
            // Nothing typed to start with is nothing to start with.
            Input::Start if typed.trim().is_empty() => {
                plan.start = Money::ZERO;
                Ok(())
            }
            Input::Start => Money::parse_non_negative(&typed, &symbol).map(|m| plan.start = m).map_err(|e| e.to_string()),
            // An empty amount is "nothing yet": the screen shows an example.
            Input::Amount if typed.trim().is_empty() => {
                plan.amount = Money::ZERO;
                Ok(())
            }
            Input::Amount => Money::parse_non_negative(&typed, &symbol).map(|m| plan.amount = m).map_err(|e| e.to_string()),
            Input::Rate => parse_rate(&typed).map(|bp| plan.annual_rate_bp = bp).map_err(|e| e.to_string()),
            Input::Years => parse_years(&typed).map(|y| plan.years = y),
        };
        c.error = result.err();
        self.projections.invest.preview = c.error.is_none().then_some((input, plan));
        self.projections.invest.hover = None;
    }

    /// Leaving a field (or Return in it): a valid one goes back to showing the saved value; an
    /// invalid one keeps what was typed and its message.
    pub fn invest_committed(&mut self, input: Input) {
        let form = &mut self.projections.invest;
        if let Some((_, plan)) = form.preview.take_if(|(which, _)| *which == input)
            && plan != self.data.invest
        {
            self.edit(|d| d.invest = plan);
        }
        slot(&mut self.projections.invest, input).take_if(|c| c.error.is_none());
    }

    pub(super) fn finish_invest_inputs(&mut self) {
        if let Some((input, _)) = self.projections.invest.preview {
            self.invest_committed(input);
        }
        let form = &mut self.projections.invest;
        form.start = None;
        form.amount = None;
        form.rate = None;
        form.years = None;
    }

    /// Changes the plan (the pickers and switches).
    pub fn set_invest(&mut self, f: impl FnOnce(&mut InvestPlan)) {
        let mut plan = *self.invest_preview();
        self.projections.invest.preview = None;
        f(&mut plan);
        if plan != self.data.invest {
            self.edit(|d| d.invest = plan);
            self.projections.invest.hover = None;
        }
    }
}

/// A typed field: `around` is what sits before and after the text (the symbol, `%`, `years`).
fn typed(s: &App, k: &Kit, input: Input, (label, placeholder): (&str, &str), width: f32, (lead, trail): (Option<crate::model::MoneyFmt<'_>>, Option<&str>)) -> El {
    let f = &s.projections.invest;
    let grouped = input.is_amount();
    let hidden = grouped && s.hide_amounts;
    let draft = cell(f, input);
    let fresh;
    let raw_edit = match draft {
        Some(c) => &c.edit,
        None => {
            fresh = TextEdit::new(shown(&s.data.invest, input));
            &fresh
        }
    };
    let mut view_edit = None;
    let edit = crate::ui::masked_edit(raw_edit, hidden, grouped, &mut view_edit);
    let edit_lens = lens(input, hidden);
    let affix = |t: &str| text(t.to_owned()).font(k.ty.ui_compact).color(k.c.text_muted);
    let mut field = TextInput::new(edit).disabled(crate::ui::edits::locked())
        .label(label.to_owned())
        .placeholder(placeholder.to_owned())
        .width(Some(width))
        .text_style(tabular(k.ty.ui_compact))
        .invalid(draft.is_some_and(|c| c.error.is_some()))
        .select_all_on_focus(true)
        .on_edit(edit_lens.clone())
        .on_change(move |s: &mut App, _: &mut Tx| s.invest_typed(input))
        .on_submit(move |s: &mut App, _: &mut Tx| s.invest_committed(input))
        .on_blur(move |s: &mut App, _: &mut Tx| s.invest_committed(input));
    if grouped {
        field = crate::ui::apply_numeric_mask(
            field,
            &raw_edit.text,
            hidden,
            true,
            edit_lens,
            move |s: &mut App, _: &mut Tx| s.invest_typed(input),
        );
    }
    if let Some(l) = lead
        && !hidden
    {
        field = field.leading(crate::ui::symbol_before(k, l, &raw_edit.text, k.ty.ui_compact).pl(8.0));
    }
    if let Some(t) = trail {
        field = field.trailing(affix(t).pr(8.0));
    }
    let key = match input {
        Input::Start => "projections/invest/start",
        Input::Amount => "projections/invest/amount",
        Input::Rate => "projections/invest/rate",
        Input::Years => "projections/invest/years",
    };
    let field = KitField::new().label(label.to_owned()).control(field.build(k).key(key)).error_opt(draft.and_then(|c| c.error.clone())).build(k);
    col().w(width).child(field).on_key_preview(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
        if ev.key != Key::Escape { return false; }
        let f = &mut s.projections.invest;
        *slot(f, input) = None;
        f.preview = None;
        tx.blur();
        true
    })
}

fn caption(k: &Kit, words: String) -> El {
    text(words).font(k.ty.small).color(k.c.text_muted).wrap()
}

/// "10% is the growth over a full year. One month earns 0.797%."
pub fn compounding_words(p: &InvestPlan) -> String {
    let rate = format_rate_percent(p.annual_rate_bp);
    let (year, month) = p.effective();
    match p.compounding {
        Compounding::Yearly => format!("{rate} is the growth over a full year. One month earns {:.3}%.", month * 100.0),
        Compounding::Monthly => format!("{rate} \u{f7} 12 is added each month: {:.2}% over a year. The scenarios work this way.", year * 100.0),
    }
}

/// When the first deposit goes in: today at the beginning of a period, a period on at its end.
fn first_deposit(p: &InvestPlan, today: Date) -> Date {
    if p.at_beginning {
        return today;
    }
    match p.cadence {
        Cadence::Weekly => today.add_days(7),
        Cadence::EveryTwoWeeks => today.add_days(14),
        Cadence::Monthly => today.add_months(1),
        Cadence::Quarterly => today.add_months(3),
        Cadence::Yearly => today.add_months(12),
    }
}

fn inputs(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = s.invest_preview();
    let labels: Vec<&str> = Cadence::ALL.iter().map(|c| c.label()).collect();
    let cadence = Select::new("projections/invest/cadence", &labels).disabled(crate::ui::edits::locked())
        .appearance(SelectAppearance::Field)
        .fill()
        .label("How often")
        .current(Some(p.cadence.label()))
        .open_state(&s.projections.invest.cadence_menu, |s: &mut App| &mut s.projections.invest.cadence_menu)
        .on_choose(|s: &mut App, label: &str, _: &mut Tx| {
            if let Some(c) = Cadence::ALL.into_iter().find(|c| c.label() == label) {
                s.set_invest(|p| p.cadence = c);
            }
        })
        .build(k, layer)
        .key("projections/invest/cadence-trigger");
    let when = SegmentedControl::new(&["The beginning", "The end"], Some(usize::from(!p.at_beginning))).off_when_locked()
        .label("It goes in at")
        .width(None)
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.set_invest(|p| p.at_beginning = i == 0))
        .build(&theme::segments(k))
        .key("projections/invest/when");
    let compounding = SegmentedControl::new(&["Yearly", "Monthly"], Some(usize::from(p.compounding == Compounding::Monthly))).off_when_locked()
        .label("Compounding")
        .width(None)
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.set_invest(|p| p.compounding = if i == 1 { Compounding::Monthly } else { Compounding::Yearly }))
        .build(&theme::segments(k))
        .key("projections/invest/compounding");
    let labelled = |label: &str, control: El, under: String| {
        col().w_full().gap(4.0).child(KitField::new().label(label.to_owned()).control(control).build(k)).child(caption(k, under))
    };
    let mut c = col()
        .w_full()
        .gap(12.0)
        .child(col().w_full().gap(4.0)
            .child(typed(s, k, Input::Start, ("Starting amount", "0"), 150.0, (Some(s.money_fmt()), None)))
            .child(caption(k, "Already invested today. It grows for the whole term.".into())))
        .child(typed(s, k, Input::Amount, ("Amount", "1,500"), 150.0, (Some(s.money_fmt()), None)))
        .child(KitField::new().label("How often").control(cadence).build(k))
        .child(labelled("It goes in at", when, format!("Of each {}, starting {}", p.cadence.period(), first_deposit(p, s.today).short())))
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_start()
                .child(typed(s, k, Input::Rate, ("Annual rate", "10"), 130.0, (None, Some("%"))))
                .child(typed(s, k, Input::Years, ("For", "20"), 130.0, (None, Some("years")))),
        )
        .child(labelled("Compounding", compounding, compounding_words(p)));
    if matches!(p.cadence, Cadence::Weekly | Cadence::EveryTwoWeeks) {
        c = c.child(caption(k, "Every two weeks counts as 26 deposits a year, weekly as 52.".into()));
    }
    c = c.child(
        caption(k, "Kept apart from scenarios. Their accounts already include monthly amounts.".into())
            .pt(12.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak),
    );
    section(k, "projections/invest/inputs", "What goes in", None, c)
}

impl Input {
    /// An amount of money, drawn grouped as it is typed.
    fn is_amount(self) -> bool {
        matches!(self, Input::Start | Input::Amount)
    }
}

/// Before there is an amount (or a starting amount): an example instead of a row of zeros.
fn example(s: &App, k: &Kit) -> El {
    let sym = s.money_fmt();
    let eg = InvestPlan { amount: Money::from_cents(150_000), ..InvestPlan::default() };
    let words = format!(
        "For example {} at the beginning of each month, at 10% a year, for 20 years comes to {}. The answer, the deposits and the growth appear here as you type.",
        eg.amount.format_whole(sym),
        eg.outcome().value.format_whole(sym)
    );
    card(k).key("projections/invest/example").padding(24.0).gap(8.0).items_center().child(
        col()
            .max_w(420.0)
            .gap(8.0)
            .items_center()
            .child(text("Type an amount to see what it grows to").font(CARD_LABEL).color(k.c.text_base).align(Align::Center).wrap())
            .child(text(words).font(k.ty.ui).color(k.c.text_muted).align(Align::Center).wrap()),
    )
}

/// The plan after `years`, in today's money when the switch is on (B5).
pub(super) fn at(s: &App, years: u32, rate_bp: i32, compounding: Compounding) -> crate::model::invest::Outcome {
    let p = s.invest_preview();
    if s.todays_money() { p.after_real(years, rate_bp, compounding, s.data.inflation_bp()) } else { p.after(years, rate_bp, compounding) }
}

fn answer(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let (p, sym) = (s.invest_preview(), s.money_fmt());
    // A starting amount alone is a real calculation; with neither, an example.
    if !p.has_amounts() {
        return example(s, k);
    }
    let real = s.todays_money();
    let o = at(s, p.years, p.annual_rate_bp, p.compounding);
    let by = s.today.add_months(p.years as i32 * 12).month_year();
    let figure = |m: Money, words: String, key: &str| {
        col()
            .key(key.to_owned())
            .label(format!("{}, {words}", m.format(sym)))
            .child(MoneyText::new(m, sym).whole().compact_if_huge().style(tabular(k.ty.ui_medium)).align_start().build(k))
            .child(text(words).font(k.ty.small).color(k.c.text_muted).single_line())
    };
    let switch = super::inflation::control(s, k, layer, "projections/invest/todays-money");
    let head = col()
        .gap(4.0)
        .child(row().w_full().gap(12.0).items_center().flex_wrap()
            .child(text(format!("In {}, by {by}", years_word(p.years))).font(CARD_LABEL).color(k.c.text_muted).grow(1.0))
            .child(switch))
        .child(
            MoneyText::new(o.value, sym)
                .whole()
                .compact_if_huge()
                .style(HEADLINE)
                .align_start()
                .build(k)
                .key("projections/invest/answer")
                .label(format!("In {}: {}", years_word(p.years), o.value.format(sym))),
        )
        .child(
            row()
                .gap(24.0)
                .pt(4.0)
                .flex_wrap()
                .child(figure(o.paid_in, paid_words(p, o.deposits, sym), "projections/invest/paid-in"))
                .child(figure(o.growth(), if real { "growth after inflation".into() } else { "growth".into() }, "projections/invest/growth")),
        );
    // The value and what was paid in, year by year; the gap between them is the growth.
    let path: Vec<_> = (0..=p.years).map(|y| at(s, y, p.annual_rate_bp, p.compounding)).collect();
    let ink = book_ink(k, s.book_color());
    let n = path.len();
    let stride = [1usize, 2, 5, 10].into_iter().find(|x| (n - 1) / x <= 6).unwrap_or(10);
    let start = s.today.year();
    let chart = Plot::new("projections/invest/chart", sym)
        .label(format!("What the plan is worth over {}, {}", years_word(p.years), if real { "today\u{2019}s money" } else { "future amounts" }))
        .labels(path.iter().map(|x| if x.years == 0 { "Now".to_owned() } else { format!("After {}", years_word(x.years)) }))
        .line("Value", path.iter().map(|x| x.value).collect(), ink)
        .line("Paid in", path.iter().map(|x| x.paid_in).collect(), k.c.text_muted)
        .band(0, 1)
        .end_labels()
        .include_zero()
        .x_labels((0..n).filter(|i| i % stride == 0).map(|i| (i, if i == 0 { "Now".to_owned() } else { (start + i as i32).to_string() })))
        .height(200.0)
        .hovered(s.projections.invest.hover)
        .on_hover(|s: &mut App, i| s.projections.invest.hover = i)
        .build(k);
    let other = p.other_outcome();
    let rate = format_rate_percent(p.annual_rate_bp);
    let nominal = p.outcome();
    let said = if real { format!(
        "In today\u{2019}s money, {}. Before adjusting for inflation, you pay in {} and end with {}. Fees and taxes are excluded.",
        match (p.start.is_zero(), p.amount.is_zero()) {
            (true, _) => "each deposit counts at its value when it goes in",
            (false, true) => "the starting amount counts at its value today",
            (false, false) => "the starting amount counts at its value today and each deposit at its value when it goes in",
        },
        nominal.paid_in.format_whole(sym), nominal.value.format_whole(sym)) } else { format!(
        "{} at {rate} a year compounded {}. Compounded {} instead, the same plan gives {}. Future amounts: no inflation, fees or tax.",
        match (p.start.is_zero(), p.amount.is_zero()) {
            (true, _) => "Each deposit grows from the day it goes in,",
            (false, true) => "The starting amount grows from today,",
            (false, false) => "The starting amount grows from today and each deposit from the day it goes in,",
        },
        p.compounding.word(),
        p.compounding.other().word(),
        other.value.format_whole(sym)
    ) };
    card(k)
        .key("projections/invest/result")
        .padding(16.0)
        .gap(12.0)
        .child(head)
        .child(chart)
        .child(text(said).font(k.ty.ui).color(k.c.text_muted).wrap().key("projections/invest/stated"))
        .child(super::invest_table::table(s, k))
}

/// `paid in · 240 deposits`, `paid in · $10,000 to start, 240 deposits`, `paid in · to start`.
fn paid_words(p: &InvestPlan, deposits: u32, sym: crate::model::MoneyFmt<'_>) -> String {
    let n = format!("{} deposits", crate::model::group_thousands(u64::from(deposits)));
    match (p.start.is_zero(), p.amount.is_zero()) {
        (true, _) => format!("paid in \u{b7} {n}"),
        (false, true) => "paid in \u{b7} to start".to_owned(),
        (false, false) => format!("paid in \u{b7} {} to start, {n}", p.start.format_whole(sym)),
    }
}

/// The view's two blocks: what goes in, and what comes of it. Side by side when there's room.
pub fn build(s: &App, k: &Kit, layer: &mut Vec<El>, page_w: f32) -> El {
    let form = inputs(s, k, layer);
    let result = answer(s, k, layer);
    if page_w >= 820.0 {
        row().key("projections/invest").w_full().gap(12.0).items_start().child(form.w(330.0)).child(result.grow(1.0).w(0.0).min_w(0.0))
    } else {
        col().key("projections/invest").w_full().gap(12.0).child(form).child(result)
    }
}
