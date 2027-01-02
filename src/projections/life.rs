//! Life events (issue #22): a scenario with the book's dated deposits and withdrawals on top of
//! it, beside the same scenario without them. Nothing outside this view uses the events
//! (`model::life_events`).
//!
//! The view, top to bottom: net worth at the horizon and the next milestone, both against the
//! scenario; the chart; the events (`life_list.rs`); what an account can't do. The form and
//! the delete confirmation are `life_form.rs`.
//!
//! Keys: `projections/life/…`.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SegmentedControl};

use super::milestones;
use super::{chart, years_word};
use crate::app::App;
use crate::instant::PickNow;
use crate::model::life_events::{Depth, LifeEvent, Outlook, Standing, Strain};
use crate::model::projection::Projection;
use crate::model::{Date, LifeEventId, MASK, Money, Scenario};
use crate::ui::plot::{Event, Plot};
use crate::ui::{EmptyState, Layout, MoneyText, headline, icons, theme};

/// What the chart draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shows {
    /// The plan with the events less the scenario's own.
    #[default]
    Difference,
    /// Both, as lines of their own.
    NetWorth,
}

/// Life events' view state.
#[derive(Default)]
pub struct State {
    pub shows: Shows,
    pub form: Option<super::life_form::EventForm>,
    pub deleting: Option<LifeEventId>,
    /// The most that was said of the accounts since the view opened, whose room stays: at the
    /// end of the page, losing it would put another event's switch under the pointer.
    pub room: Vec<Strain>,
    cache: rune::Selector<Option<Outlook>>,
}

/// An event's colour, by its number in the list. Its number is always written beside it. None is
/// the blue of the plan or a grey, which is the scenario and an event that doesn't count.
pub(super) fn event_ink(k: &Kit, number: usize) -> rune::Color {
    let inks = [("#975300", "#ffb352"), ("#03686f", "#4bd2d4"), ("#6a3cc2", "#c3a6ff"), ("#b02a61", "#ff94b9")];
    let (light, dark) = inks[number.saturating_sub(1) % inks.len()];
    theme::pair(k, light, dark)
}

impl App {
    /// The edited scenario with the events that are on, at the horizon.
    pub(super) fn life_outlook(&self) -> std::rc::Rc<Option<Outlook>> {
        let years = self.projections.horizon;
        let scenario = self.edited_scenario();
        let stamp = (self.forecast_stamp(), self.data.life_events.len(), scenario.map(|sc| sc.id));
        self.projections.life.cache.get_or_compute(stamp, || self.data.life_events_outlook(scenario?, years))
    }

    pub(super) fn switch_event(&mut self, id: LifeEventId, on: bool) {
        let said = self.life_outlook().as_ref().as_ref().map_or_else(Vec::new, |o| o.strains.clone());
        if said.len() > self.projections.life.room.len() {
            self.projections.life.room = said;
        }
        self.edit(|d| d.switch_life_event(id, on));
    }
}

/// `+$4,369 vs. Expected`, or that there is no difference.
fn difference(s: &App, k: &Kit, by: Money, scenario: &str) -> El {
    let sym = s.money_fmt();
    let words = |t: String| text(t).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0);
    let line = row().key("projections/life/difference").w_full().h(20.0).gap(4.0).items_center();
    if by.is_zero() && !sym.is_hidden() {
        return line.child(words(format!("Same as {scenario}")));
    }
    let amount = MoneyText::new(by, sym).change().style(k.ty.ui_medium);
    let amount = if by.reads_zero_whole() { amount } else { amount.whole().compact_if_huge() };
    line.child(amount.build(k).shrink_by(0.0)).child(words(format!("vs. {scenario}")))
}

/// The milestone card's date, and how that compares with the scenario alone.
fn milestone_words(with: Option<usize>, alone: Option<usize>, start: Date, years: u32, scenario: &str) -> (String, String) {
    let on = |m: usize| if m == 0 { "Reached".to_owned() } else { start.add_months(m as i32).month_year() };
    let never = format!("Not within {}", years_word(years));
    let months = |n: usize| crate::model::book::plural(n, "month");
    match (with, alone) {
        (Some(w), Some(a)) if w == a && w == 0 => (on(w), "With and without the events".to_owned()),
        (Some(w), Some(a)) if w == a => (on(w), format!("The same month as {scenario}")),
        (Some(w), Some(a)) if w > a => (on(w), format!("{} later than {scenario}", months(w - a))),
        (Some(w), Some(a)) => (on(w), format!("{} earlier than {scenario}", months(a - w))),
        (Some(w), None) => (on(w), format!("{scenario} doesn\u{2019}t reach it in {}", years_word(years))),
        (None, Some(a)) => (never, format!("{scenario} reaches it in {}", on(a))),
        (None, None) => (never, format!("{scenario} doesn\u{2019}t reach it either")),
    }
}

/// When net worth first reaches the amount Goals asks about; pressing it goes there.
fn milestone(s: &App, k: &Kit, with: &Projection, alone: &Projection, start: Date, scenario: &str) -> Option<El> {
    let amount = milestones::target(s)?;
    let sym = s.money_fmt();
    let first = |p: &Projection| milestones::crossing(s, p).map(|c| c.month);
    let (when, against) = if sym.is_hidden() {
        (MASK.to_owned(), format!("vs. {scenario}"))
    } else {
        milestone_words(first(with), first(alone), start, with.years(), scenario)
    };
    let title = if amount == Money::from_units(1_000_000) && !sym.is_hidden() {
        format!("First {}1 million", s.currency_symbol())
    } else {
        format!("First {}", MoneyText::new(amount, sym).whole().compact_if_huge().shown())
    };
    let card = row().key("projections/life/milestone").w(232.0).min_h(96.0).px(16.0).py(12.0).gap(8.0).items_center().radius(k.radius.lg).fill(theme::tint(k))
        .role("button").label(format!("{title}: {when}. {against}")).focusable(true).press_on_return()
        .cursor(rune::Cursor::Pointer).hover_fill(k.c.hover)
        .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| s.open_quick_goal(amount)))
        .child(col().grow(1.0).w(0.0).min_w(0.0).gap(4.0)
            .child(text(title).font(k.ty.small).color(k.c.text_muted).single_line().truncate())
            .child(text(when).font(theme::SECTION_TITLE).color(k.c.text_base).single_line().truncate())
            .child(text(against).font(k.ty.small).color(k.c.text_muted).wrap()))
        .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted));
    Some(k.focus_ring(card, 2.0, 2.0))
}

/// What the events are put on: a scenario, its own projection (as the engine gave it), the
/// snapshot it starts from and the room for the figures and the chart.
pub struct Against<'a> {
    pub scenario: &'a Scenario,
    pub alone: &'a Projection,
    pub snapshot: Date,
    pub layout: Layout,
    pub width: f32,
}

/// The chart's heading (what it is against, and which of the two it draws) and the chart.
fn plot(s: &App, k: &Kit, layer: &mut Vec<El>, against: &Against, with: &Projection, alone: &Projection) -> El {
    let &Against { scenario, snapshot, layout, width, .. } = against;
    let shows = s.projections.life.shows;
    let labels = ["Difference", "Net worth"];
    let switch = SegmentedControl::new(&labels, Some(usize::from(shows == Shows::NetWorth)))
        .label("What the chart shows").width(Some(theme::segments_width(k, &labels))).scrolls(false)
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.projections.life.shows = if i == 1 { Shows::NetWorth } else { Shows::Difference })
        .build(&theme::segments(k)).key("projections/life/shows");
    // Grey here, as its line is: the scenarios' own colours are also the plan's and the events'.
    let base = k.c.icon_muted;
    let picker = super::assumptions::picker(s, k, scenario, layer, ("projections/life/scenario", "Scenario to compare with"), Some(base));
    let head = row().w_full().gap(8.0).items_center().flex_wrap()
        .child(text("Compared with").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").label(format!("Compared with {}", scenario.name)))
        .child(picker).child(el().grow(1.0)).child(switch);

    let (years, current) = (s.projections.horizon, snapshot.months_until(s.today) == 0);
    let worth = |p: &Projection| p.points.iter().map(|t| t.net_worth).collect::<Vec<Money>>();
    let units = if s.todays_money() { "Today\u{2019}s money" } else { "Future amounts" };
    let what = match shows {
        Shows::Difference => format!("Net worth with the events less {}", scenario.name),
        Shows::NetWorth => format!("Net worth with the events and in {}", scenario.name),
    };
    let marks = s.data.life_events_in_order().into_iter().enumerate()
        .filter_map(|(i, e)| match s.data.life_event_standing(e, years) {
            Some(Standing::Counts { from, .. }) if e.on => Some(Event { at: from as usize, number: i + 1, name: e.name.clone(), color: event_ink(k, i + 1) }),
            _ => None,
        }).collect();
    let chart = Plot::new("projections/life/chart", s.money_fmt())
        .label(format!("{what} over {}, {units}", years_word(years)))
        .shared_labels(chart::point_labels(s, snapshot))
        .x_labels(chart::time_labels(snapshot, years, width, current))
        .height(layout.size(184.0, 368.0))
        .hovered(s.projections.hover)
        .on_hover(|s: &mut App, i| s.projections.hover = i);
    let chart = match shows {
        Shows::Difference => {
            let values = worth(with).iter().zip(worth(alone)).map(|(w, a)| *w - a).collect();
            chart.line(format!("Against {}", scenario.name), values, theme::blue(k)).change().end_dot()
        }
        Shows::NetWorth => chart.line(scenario.name.clone(), worth(alone), base).line("With events", worth(with), theme::blue(k)).end_labels(),
    };
    col().w_full().gap(8.0).child(head).child(chart.events(marks, width).build(k))
}

fn account_name(s: &App, id: crate::model::AccountId) -> String {
    s.data.account(id).map_or_else(|| "A deleted account".to_owned(), |a| a.name.clone())
}

/// What one account can't do, in full.
fn strain_words(s: &App, strain: Strain, snapshot: Date) -> String {
    let sym = s.money_fmt();
    let on = |m: u32| snapshot.add_months(m as i32).month_year();
    let amount = |m: Money| super::goals::gap_amount(m, sym);
    match strain {
        Strain::Short { account, from, furthest, furthest_today } => {
            let Depth { at, below } = if s.todays_money() { furthest_today } else { furthest };
            let name = account_name(s, account);
            let rest = "The withdrawals still count in full, with no interest on what is missing.";
            if from == at { format!("{name} is {} short in {}. {rest}", amount(below), on(at)) }
            else { format!("{name} runs short in {} and is {} short by {}. {rest}", on(from), amount(below), on(at)) }
        }
        Strain::Cleared { account, from, until, again, unused } => {
            let until = until.map_or_else(String::new, |m| format!(" until more is borrowed in {}", on(m)));
            let again = again.map_or_else(String::new, |m| format!(" It is paid off again in {}.", on(m)));
            let left = if unused.is_zero() { String::new() } else { format!(" {} of the extra payments isn\u{2019}t needed.", amount(unused)) };
            format!("Nothing is owed on {} from {}{until}.{again}{left} Payments stop while nothing is owed, and the money that frees isn\u{2019}t added to another account.", account_name(s, account), on(from))
        }
    }
}

/// The accounts that run short, in the room kept for it under the difference: switching an
/// event moves nothing above its switch.
fn short_line(s: &App, k: &Kit, strains: &[Strain], snapshot: Date) -> El {
    let short: Vec<(crate::model::AccountId, u32)> = strains.iter()
        .filter_map(|x| match x { Strain::Short { account, from, .. } => Some((*account, *from)), Strain::Cleared { .. } => None }).collect();
    let line = row().key("projections/life/short").w_full().h(16.0).gap(4.0).items_center();
    // A name too long for the line is cut short, never what is said of it.
    let (who, what) = match short[..] {
        _ if s.hide_amounts => return line,
        [] => return line,
        [(account, from)] => (account_name(s, account), format!("runs short in {}", snapshot.add_months(from as i32).month_year())),
        _ => (format!("{} accounts", short.len()), "run short".to_owned()),
    };
    let said = format!("{who} {what}");
    let words = |t: String| text(t).font(k.ty.small_medium).color(k.c.warning.fg).single_line();
    line.role("status").label(said).child(icon(&icons::WARNING, 12.0).color(k.c.warning.fg))
        .child(words(who).truncate().shrink().min_w(0.0)).child(words(what).shrink_by(0.0))
}

/// What an account can't do, with the room of what was said before ([`State::room`]).
fn strains(s: &App, k: &Kit, strains: &[Strain], snapshot: Date) -> Option<El> {
    let room = &s.projections.life.room;
    if s.hide_amounts {
        return None;
    }
    let said = strain_card(s, k, strains, snapshot).map(|card| card.key("projections/life/strains"));
    if room.len() <= strains.len() {
        return said;
    }
    let before = strain_card(s, k, room, snapshot)?.key("projections/life/room").opacity(0.0).a11y_hidden();
    Some(el().w_full().child(before).children(said.map(|card| card.absolute(0.0, 0.0))))
}

fn strain_card(s: &App, k: &Kit, strains: &[Strain], snapshot: Date) -> Option<El> {
    if strains.is_empty() {
        return None;
    }
    let lines = strains.iter().map(|x| {
        let (glyph, ink) = match x { Strain::Short { .. } => (&icons::WARNING, k.c.warning.fg), Strain::Cleared { .. } => (&icons::INFO, k.c.icon_muted) };
        row().w_full().gap(8.0).items_start().child(icon(glyph, 16.0).color(ink))
            .child(text(strain_words(s, *x, snapshot)).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
    });
    Some(col().w_full().padding(12.0).gap(12.0).radius(k.radius.lg).fill(theme::tint(k)).children(lines))
}

/// The view's sections: what the events come to, and the list.
pub fn build(s: &App, k: &Kit, layer: &mut Vec<El>, against: &Against) -> (El, El) {
    let &Against { scenario, alone, snapshot, layout, width } = against;
    let outlook = s.life_outlook();
    let Some(outlook) = outlook.as_ref() else { return (el(), el()) };
    let bp = s.todays_money().then(|| s.data.inflation_bp());
    let shown = |p: &Projection| bp.map_or_else(|| p.clone(), |bp| p.in_todays_money(bp));
    let (with, alone) = (shown(&outlook.projection), shown(alone));
    let end = with.end().net_worth;
    let by = end - alone.end().net_worth;
    let at = snapshot.add_months(s.projections.horizon as i32 * 12).month_year();
    let units = if bp.is_some() { "  \u{b7}  Today\u{2019}s money" } else { "" };
    let beside = width >= 460.0;
    let stat = col().min_w(0.0).gap(4.0)
        .child(text(format!("Net worth in {at}{units}")).font(theme::CARD_LABEL).color(k.c.text_muted).role("heading").single_line().truncate())
        .child(headline(k, end, s.money_fmt(), if beside { width - 248.0 } else { width }, layout.size(theme::HEADLINE.size, 56.0)))
        .child(difference(s, k, by, &scenario.name))
        .child(short_line(s, k, &outlook.strains, snapshot));
    let card = milestone(s, k, &with, &alone, snapshot, &scenario.name);
    let top = if beside {
        row().w_full().gap(16.0).items_center().child(stat.w(0.0).grow(1.0)).children(card)
    } else {
        col().w_full().gap(12.0).child(stat.w_full()).children(card)
    };
    let switch = super::inflation::control(s, k, layer, "projections/life/todays-money");
    let note = text("Only this page uses life events. Your scenarios, balances, bills and income stay as they are.")
        .font(k.ty.small).color(k.c.text_muted).wrap();
    let foot = if width >= 645.0 {
        row().w_full().gap(16.0).items_center().child(switch).child(note.grow(1.0).w(0.0).align(rune::Align::End))
    } else {
        col().w_full().gap(4.0).child(switch).child(note)
    };
    let first = col().key("projections/life").w_full().gap(16.0)
        .child(top)
        .child(plot(s, k, layer, against, &with, &alone))
        .child(foot)
        .children(chart::stale(s, k, snapshot));
    let second = col().w_full().gap(16.0).child(super::life_list::build(s, k, snapshot)).children(strains(s, k, &outlook.strains, snapshot));
    (first, second)
}

pub fn empty(k: &Kit) -> El {
    EmptyState::new("No life events yet", "Add a one-time cost, a new habit or some months off work, and see where your plan parts from its scenario. Your balances, bills and income stay as they are.")
        .icon(&icons::CALENDAR).action_icon(&icons::PLUS)
        .action("projections/life/add", "Add event", |s: &mut App, _: &mut Tx| s.open_event_form(None)).build(k)
}

/// Whether `event` is part of the projection on screen.
pub(super) fn included(s: &App, event: &LifeEvent) -> bool {
    event.on && s.data.life_event_standing(event, s.projections.horizon).is_some_and(Standing::counts)
}
