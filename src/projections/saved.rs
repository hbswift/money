//! Saved forecasts (issue #42): a projection kept as it was, beside the balances recorded since.
//! The arithmetic is `model::projection_saved` and `model::projection_compare`.
//!
//! The view, top to bottom: how far net worth is from the forecast on a date, the chart, what made
//! the difference (`saved_table.rs`). Its own page shows what was assumed (`saved_page.rs`); the
//! dialogs are `saved_form.rs`.
//!
//! Keys: `projections/saved/…`.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, Menu, MenuItem, SegmentedControl, Select, SelectOption, SelectState};

use super::{View, years_word};
use crate::app::App;
use crate::instant::{PickNow, switching};
use crate::model::projection_compare::{Comparison, Group, Start};
use crate::model::projection_saved::{SavedForecast, months_between};
use crate::model::{Date, Money, SavedForecastId, SnapshotId};
use crate::ui::plot::{Dated, Plot};
use crate::ui::{EmptyState, Layout, MoneyText, Screen, TopBar, buttons, headline, headline_label, icons, page, theme};

/// Saved forecasts' view state.
#[derive(Default)]
pub struct State {
    /// The forecast shown (`None`: the last one saved).
    pub chosen: Option<SavedForecastId>,
    /// The snapshot it is set beside (`None`: the latest it covers).
    pub picked: Option<SnapshotId>,
    /// The chart draws the difference, not both net worths.
    pub difference: bool,
    /// The groups whose accounts are listed.
    pub open: Vec<Group>,
    /// The page of what was assumed is open.
    pub assumptions: bool,
    pub form: Option<super::saved_form::ForecastForm>,
    pub removing: Option<SavedForecastId>,
    pub picker: SelectState,
    pub dates: SelectState,
    pub menu_open: bool,
    pub hover: Option<usize>,
    cache: rune::Selector<Option<Report>>,
}

/// A forecast beside every snapshot it covers.
pub(super) struct Report {
    /// One for each snapshot, oldest first.
    pub points: Vec<(SnapshotId, Comparison)>,
    /// Where each snapshot stands, in months from the start.
    months: Vec<f64>,
    /// The forecast's net worth at every month and every snapshot, through the last snapshot.
    line: Vec<(f64, Money)>,
}

/// The least time between two snapshots that is called a gap, in months.
const GAP_MONTHS: i32 = 2;

impl App {
    /// The forecast on screen: the one chosen, or the last saved.
    pub fn shown_forecast(&self) -> Option<&SavedForecast> {
        self.projections.saved.chosen.and_then(|id| self.data.forecast(id)).or_else(|| self.data.forecasts_in_order().first().copied())
    }

    fn forecast_report(&self) -> std::rc::Rc<Option<Report>> {
        let (d, real) = (&self.data, self.todays_money());
        let shown = self.shown_forecast();
        let stamp = (self.forecast_stamp(), real, d.forecasts.len(), shown.map(|f| f.id));
        self.projections.saved.cache.get_or_compute(stamp, || {
            let f = shown?;
            let money = d.latest_snapshot().filter(|_| real).map(|s| s.date);
            let path = f.path();
            let points: Vec<(SnapshotId, Comparison)> = d.forecast_snapshots(f).into_iter().map(|s| (s.id, d.compare_forecast(f, &path, s, money))).collect();
            let months: Vec<f64> = points.iter().map(|(_, c)| months_between(f.from, c.date)).collect();
            let last = months.last().copied().unwrap_or_default();
            let mut at: Vec<f64> = (0..=last as u32).map(f64::from).chain(months.iter().copied()).collect();
            at.sort_by(f64::total_cmp);
            at.dedup();
            let line = at.into_iter().map(|m| (m, f.net_worth(&path, m, money))).collect();
            Some(Report { points, months, line })
        })
    }

    pub fn choose_forecast(&mut self, id: SavedForecastId) {
        let saved = &mut self.projections.saved;
        saved.chosen = Some(id);
        (saved.picked, saved.hover) = (None, None);
    }

    pub fn close_forecast_assumptions(&mut self) {
        self.projections.saved.assumptions = false;
    }

    /// Whether a group's accounts are listed on the page as it is shown.
    pub(crate) fn forecast_groups_open(&self) -> bool {
        self.projections.view == View::Saved && !self.projections.saved.open.is_empty() && self.shown_forecast().is_some()
    }
}

/// The choice of forecast and what can be done with it, at the end of the view row in `room`
/// points.
fn picker(s: &App, k: &Kit, layer: &mut Vec<El>, f: &SavedForecast, room: f32) -> El {
    let options: Vec<SelectOption> = s.data.forecasts_in_order().into_iter().map(|f| {
        SelectOption::new(f.id.to_string(), format!("{}  \u{b7}  {}, {}", s.data.forecast_title(f), f.scenario, years_word(f.horizon())))
    }).collect();
    let title = s.data.forecast_title(f);
    // "Saved" gives way first: the tabs beside it say that.
    let short = title.strip_prefix("Saved ").filter(|_| f.name.is_empty() && room < 320.0).unwrap_or(&title).to_owned();
    let select = Select::options("projections/saved/picker", &options).label("Saved forecast").help(title)
        .current(Some(&f.id.to_string())).current_label(Some(short)).menu_min_width(260.0)
        .open_state(&s.projections.saved.picker, |s: &mut App| &mut s.projections.saved.picker)
        .on_choose(|s: &mut App, id: &str, tx: &mut Tx| {
            if let Ok(n) = id.parse() { s.choose_forecast(SavedForecastId(n)); }
            s.land_switch(tx);
        })
        .build(k, layer).h(32.0).px(8.0).gap(4.0).max_w((room - 32.0).min(320.0));
    let id = f.id;
    let dots = IconButton::new(&icons::DOTS).variant(IconButtonVariant::GhostMuted).control_size(ControlSize::Small)
        .label("Forecast actions").help("Rename or remove this forecast")
        .on_press(|s: &mut App, _: &mut Tx| s.projections.saved.menu_open = !s.projections.saved.menu_open).build(k);
    let menu = Menu::new("projections/saved/menu").trigger(dots).open(s.projections.saved.menu_open)
        .on_close(|s: &mut App| s.projections.saved.menu_open = false)
        .item(MenuItem::new("Rename…").disabled(crate::ui::edits::locked()).key("projections/saved/rename").on_select(move |s: &mut App| {
            s.projections.saved.menu_open = false;
            s.open_forecast_rename(id);
        }))
        .item(MenuItem::new("Remove…").disabled(crate::ui::edits::locked()).key("projections/saved/remove").danger(true).on_select(move |s: &mut App| {
            s.projections.saved.menu_open = false;
            s.projections.saved.removing = Some(id);
        }));
    row().h(32.0).items_center().child(select).child(menu.build(k, layer))
}

/// `0.9% above the Expected forecast saved on Nov 1, 2025`.
fn against_words(c: &Comparison, f: &SavedForecast, hidden: bool) -> String {
    let which = format!("the {} forecast saved on {}", f.scenario, f.saved.short());
    match c.ratio().filter(|r| *r != 0.0 && !hidden) {
        Some(r) => {
            let share = crate::ui::percent(r.abs(), crate::model::MoneyFmt::visible(""));
            let share = if share == "0.0%" { "Less than 0.1%".to_owned() } else { share };
            format!("{share} {} {which}", if r > 0.0 { "above" } else { "below" })
        }
        None => format!("Against {which}"),
    }
}

/// The width of the figures and the chart: a column of their own in a large window.
fn leading_width(layout: Layout) -> f32 {
    if layout.wide() { (layout.width * 0.55).round() } else { layout.width }
}

/// How far from the forecast, on which date, and the two net worths.
fn top(s: &App, k: &Kit, layer: &mut Vec<El>, f: &SavedForecast, report: &Report, at: usize, layout: Layout) -> El {
    let (sym, width) = (s.money_fmt(), leading_width(layout));
    let c = &report.points[at].1;
    let by = c.difference();
    let state = if sym.is_hidden() { "Compared with forecast on" } else if by.is_zero() { "Level with forecast on" } else if by.is_positive() { "Ahead of forecast on" } else { "Behind forecast on" };
    let options: Vec<SelectOption> = report.points.iter().rev().map(|(id, c)| SelectOption::new(id.to_string(), c.date.short())).collect();
    let mut look = k.clone();
    look.ty.ui_medium = theme::CARD_LABEL;
    look.c.text_base = k.c.text_accent;
    look.c.icon_muted = k.c.text_accent;
    let date = Select::options("projections/saved/date", &options).label("Date to compare").current(Some(&report.points[at].0.to_string()))
        .open_state(&s.projections.saved.dates, |s: &mut App| &mut s.projections.saved.dates)
        .on_choose(|s: &mut App, id: &str, tx: &mut Tx| {
            s.projections.saved.picked = id.parse().ok().map(SnapshotId);
            s.land_switch(tx);
        }).build(&look, layer).px(4.0);
    let beside = width >= 560.0;
    let room = if beside { width - 316.0 } else { width };
    let change = MoneyText::new(by, sym).change();
    let words = if by.reads_zero_whole() { change.shown() } else { change.whole().shown() };
    let ink = if sym.is_hidden() || by.is_zero() { k.c.text_base } else if by.is_positive() { crate::ui::gain(k) } else { crate::ui::loss(k) };
    let compact = MoneyText::new(by, sym).change().compact().shown();
    let stat = col().min_w(0.0)
        .child(row().h(24.0).items_center().child(text(state).key("projections/saved/state").font(theme::CARD_LABEL).color(k.c.text_muted).role("heading").single_line()).child(date))
        .child(headline_label(k, (!sym.is_hidden()).then_some(by), &words, &compact, room, layout.size(theme::HEADLINE.size, 56.0)).color(ink).key("projections/saved/difference"));
    let figure = |label: &str, amount: Money| col().w(142.0).gap(4.0)
        .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_muted).single_line())
        .child(headline(k, amount, sym, 142.0, 20.0));
    let figures = row().gap(16.0).items_center()
        .child(figure("Recorded", c.recorded()).key("projections/saved/recorded"))
        .child(el().w(1.0).h(40.0).fill(k.c.border_weak))
        .child(figure("Forecast", c.forecast()).key("projections/saved/forecast"));
    let top = if beside {
        row().w_full().gap(16.0).items_end().child(stat.w(0.0).grow(1.0)).child(figures.shrink_by(0.0).pb(4.0))
    } else {
        col().w_full().gap(8.0).child(stat.w_full()).child(figures)
    };
    col().w_full().gap(4.0).child(top)
        .child(text(against_words(c, f, sym.is_hidden())).key("projections/saved/against").font(k.ty.ui).color(k.c.text_muted).wrap())
        .child(super::saved_table::one_sided_line(s, k, c))
}

/// What the axis says: months, or the two dates when they are closer than that.
fn axis(from: Date, to: Date, months: f64, width: f32) -> Vec<(f32, String)> {
    if months < 2.0 {
        return vec![(0.0, from.short()), (1.0, to.short())];
    }
    let most = if width < 690.0 { 4.0 } else { 7.0 };
    let step = [1, 2, 3, 6, 12, 24, 60, 120].into_iter().find(|s| months / f64::from(*s) < most).unwrap_or(120);
    let mut labels = Vec::new();
    let mut year = None;
    let mut add = |at: f64, date: Date| {
        labels.push(((at / months) as f32, if year == Some(date.year()) { date.month_short().to_owned() } else { date.month_year() }));
        year = Some(date.year());
    };
    for m in (0..=months as i32).step_by(step as usize).filter(|m| f64::from(*m) <= months - 0.6 * f64::from(step)) {
        add(f64::from(m), from.add_months(m));
    }
    add(months, to);
    labels
}

/// The chart's legend, what it draws, and the chart.
fn plot(s: &App, k: &Kit, f: &SavedForecast, report: &Report, at: usize, layout: Layout) -> El {
    let difference = s.projections.saved.difference;
    let labels = ["Net worth", "Difference"];
    let switch = SegmentedControl::new(&labels, Some(usize::from(difference))).label("What the chart shows")
        .width(Some(theme::segments_width(k, &labels))).scrolls(false)
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.projections.saved.difference = i == 1)
        .build(&theme::segments(k)).key("projections/saved/shows");
    let (recorded, forecast) = (theme::blue(k), k.c.icon_muted);
    let named = |ink, words: &str| row().gap(8.0).items_center().child(el().size(8.0, 8.0).radius(4.0).fill(ink))
        .child(text(words.to_owned()).font(k.ty.ui).color(k.c.text_muted).single_line());
    let legend = row().gap(16.0).items_center();
    let legend = if difference { legend.child(named(recorded, "Recorded less forecast")) } else { legend.child(named(recorded, "Recorded net worth")).child(named(forecast, "Saved forecast")) };
    let head = row().w_full().gap(8.0).items_center().child(legend.grow(1.0)).child(switch);

    let points: Vec<&Comparison> = report.points.iter().map(|(_, c)| c).collect();
    let (last, last_date) = (report.months.last().copied().unwrap_or(1.0).max(f64::MIN_POSITIVE), points.last().map_or(f.from, |c| c.date));
    let units = if s.todays_money() { "Today\u{2019}s money" } else { "Each date\u{2019}s own money" };
    let dated = Dated {
        at: report.months.iter().map(|m| (m / last) as f32).collect(),
        forecast: if difference { Vec::new() } else { report.line.iter().map(|(m, v)| ((m / last) as f32, *v)).collect() },
        gaps: gaps(&points),
        picked: at,
        x_labels: axis(f.from, last_date, last, leading_width(layout)),
    };
    let what = if difference { "Recorded net worth less the saved forecast" } else { "Recorded net worth and the saved forecast" };
    let chart = Plot::new("projections/saved/chart", s.money_fmt())
        .label(format!("{what}, {} to {}, {units}", f.from.short(), last_date.short()))
        .labels(points.iter().map(|c| c.date.short()))
        .height(layout.size(160.0, 368.0))
        .hovered(s.projections.saved.hover)
        .on_hover(|s: &mut App, i| s.projections.saved.hover = i)
        .on_pick(|s: &mut App, i: usize, tx: &mut Tx| {
            let id = s.forecast_report().as_ref().as_ref().and_then(|r| r.points.get(i)).map(|(id, _)| *id);
            s.projections.saved.picked = id.or(s.projections.saved.picked);
            s.land_switch(tx);
        });
    let chart = if difference {
        chart.line("Recorded less forecast", points.iter().map(|c| c.difference()).collect(), recorded).change()
    } else {
        chart.line("Recorded", points.iter().map(|c| c.recorded()).collect(), recorded).line("Forecast", points.iter().map(|c| c.forecast()).collect(), forecast)
    };
    col().w_full().gap(8.0).child(head).child(chart.dated(dated).build(k))
}

/// The points with nothing recorded for two months or more after them.
fn gaps(points: &[&Comparison]) -> Vec<usize> {
    points.windows(2).enumerate().filter(|(_, w)| w[1].date >= w[0].date.add_months(GAP_MONTHS)).map(|(i, _)| i).collect()
}

/// What to know about the two lines, under the chart.
fn notes(s: &App, k: &Kit, f: &SavedForecast, report: &Report) -> Vec<El> {
    let points: Vec<&Comparison> = report.points.iter().map(|(_, c)| c).collect();
    let mut said = Vec::new();
    match s.data.forecast_start(f) {
        Start::AsSaved => {}
        Start::Changed => said.push(format!("The balances on {} were changed after this was saved. The forecast still starts from the ones it was saved with.", f.from.short())),
        Start::Gone => said.push(format!("The snapshot of {} was deleted after this was saved. The forecast still starts from its balances.", f.from.short())),
    }
    match gaps(&points)[..] {
        [] => {}
        [i] => said.push(format!("Nothing was recorded between {} and {}. The faint line only joins the two.", points[i].date.short(), points[i + 1].date.short())),
        ref many => said.push(format!("There are {} gaps of two months or more with nothing recorded. The faint lines only join the snapshots on either side.", many.len())),
    }
    let later = s.data.snapshots.iter().filter(|x| x.date > f.ends()).count();
    match later {
        0 => {}
        1 => said.push(format!("This forecast ends on {}. A later snapshot isn\u{2019}t compared.", f.ends().short())),
        n => said.push(format!("This forecast ends on {}. The {n} later snapshots aren\u{2019}t compared.", f.ends().short())),
    }
    said.into_iter().enumerate().map(|(i, words)| row().key(format!("projections/saved/note-{i}")).w_full().gap(8.0).items_start()
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted))
        .child(text(words).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0))).collect()
}

/// Today's money, and which money the amounts are in.
fn units(s: &App, k: &Kit, f: &SavedForecast, width: f32) -> El {
    let latest = s.data.latest_snapshot().filter(|_| s.todays_money());
    let words = match latest {
        Some(x) => format!("Every amount is in {} money, at inflation of {}, the rate saved with this forecast.", x.date.month_year(), crate::model::inflation::rate_words(f.inflation_bp)),
        None => "What was recorded and what was forecast for a date are both in that date\u{2019}s money.".to_owned(),
    };
    let switch = super::inflation::switch(s, k, "projections/saved/todays-money");
    let words = text(words).key("projections/saved/units").font(k.ty.small).color(k.c.text_muted).wrap();
    if width >= 645.0 {
        row().w_full().gap(16.0).items_center().child(switch).child(words.grow(1.0).w(0.0).align(rune::Align::End))
    } else {
        col().w_full().gap(4.0).child(switch).child(words)
    }
}

pub(super) fn assumptions_link(k: &Kit) -> El {
    buttons::link(k, "projections/saved/assumptions", "Saved assumptions".to_owned(), switching(|s: &mut App, _: &mut Tx| s.projections.saved.assumptions = true))
}

/// Nothing to set the forecast beside yet, or ever.
fn nothing_later(s: &App, k: &Kit, f: &SavedForecast) -> El {
    let link = Some(row().pt(8.0).child(assumptions_link(k)));
    if let Some(after) = s.data.snapshots.iter().find(|x| x.date > f.ends()) {
        let words = format!("It ran from {} to {}, and the first balances after its start are from {}.", f.from.short(), f.ends().short(), after.date.short());
        return EmptyState::new("Nothing was recorded while this forecast ran", words).icon(&icons::CALENDAR).below(link).build(k);
    }
    let end = f.net_worth(&f.path(), f64::from(f.horizon() * 12), None);
    let words = format!("This forecast has your net worth at {} on {}. Record balances as you go, and this page shows how close they come.", end.format_whole(s.money_fmt()), f.ends().short());
    EmptyState::new(format!("Nothing recorded since {}", f.from.short()), words).icon(&icons::CALENDAR)
        .action("projections/saved/update", "Update balances", crate::menu::update_balances).below(link).build(k)
}

/// The view with a forecast to show.
pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>, f: &SavedForecast, layout: Layout) -> Screen {
    super::saved_form::dialogs(s, k, layer);
    if s.projections.saved.assumptions {
        return super::saved_page::view(s, k, f, layout);
    }
    let mut header = TopBar::new("Projections").subtitle(format!("{}, {}", f.scenario, years_word(f.horizon())))
        .fixed_row(super::view_row(s, k, layout.width, |room| Some(picker(s, k, layer, f, room))));
    if s.data.latest_snapshot().is_some() && !s.data.scenarios.is_empty() {
        header = header.action(buttons::primary("Save forecast").icon(&icons::PLUS).on_press(|s: &mut App, _: &mut Tx| s.open_forecast_form()).build(k).key("projections/saved/add-top"));
    }
    let report = s.forecast_report();
    let Some(report) = report.as_ref().as_ref().filter(|r| r.points.iter().any(|(_, c)| c.date > f.from)) else {
        return header.over(page(k, layout, "projections-saved", [nothing_later(s, k, f)]));
    };
    let last = report.points.len() - 1;
    let at = s.projections.saved.picked.and_then(|id| report.points.iter().position(|(x, _)| *x == id)).unwrap_or(last);
    let width = leading_width(layout);
    let first = col().key("projections/saved").w_full().gap(12.0)
        .child(top(s, k, layer, f, report, at, layout))
        .child(plot(s, k, f, report, at, layout))
        .child(units(s, k, f, width))
        .children(notes(s, k, f, report));
    let beside = if layout.wide() { layout.width - width - layout.gap() } else { width };
    let second = super::saved_table::build(s, k, &report.points[at].1, beside);
    if layout.wide() {
        return header.over(layout.page(k, "projections-saved", layout.gap(), [layout.columns(first, width, second)]));
    }
    header.over(page(k, layout, "projections-saved", [first, second]))
}

pub fn empty(k: &Kit) -> El {
    EmptyState::new("No saved forecasts yet", "Save a scenario as it stands today. As you record balances, this page shows how close it came, whatever you change in the scenario later.")
        .icon(&icons::PROJECTIONS).action_icon(&icons::PLUS)
        .action("projections/saved/add", "Save forecast", |s: &mut App, _: &mut Tx| s.open_forecast_form()).build(k)
}
