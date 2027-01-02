//! Saved forecasts (issue #42): a projection kept as it was, beside the balances recorded since.
//! The arithmetic is `model::projection_saved` and `model::projection_compare`.
//!
//! The view, top to bottom: how far net worth is from the forecast on a date, the chart, what made
//! the difference (`saved_table.rs`). Its own page shows what was assumed (`saved_page.rs`); the
//! dialogs are `saved_form.rs`.
//!
//! Keys: `projections/saved/…`.

use std::rc::Rc;

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, Menu, MenuItem, SegmentedControl, Select, SelectOption, SelectState};

use super::{View, years_word};
use crate::app::App;
use crate::instant::{PickNow, switching};
use crate::model::projection_compare::{Comparison, Group, Start};
use crate::model::projection_saved::{Path, SavedForecast, months_between};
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
    beside: rune::Selector<Option<Comparison>>,
}

/// A forecast beside every snapshot it covers, oldest first: what the chart and the list of dates
/// draw, kept between frames.
struct Report {
    from: Date,
    path: Path,
    snapshots: Vec<(SnapshotId, Date)>,
    /// The list of dates, the latest first.
    dates: Vec<SelectOption>,
    /// The points' names.
    labels: Rc<Vec<String>>,
    recorded: Vec<Money>,
    forecast: Vec<Money>,
    difference: Vec<Money>,
    /// Months from the start to the last snapshot, and where each one stands on the way, from 0 to 1.
    months: f64,
    at: Vec<f32>,
    /// The forecast's net worth at every month and every snapshot, through the last snapshot.
    line: Vec<(f32, Money)>,
    gaps: Vec<usize>,
}

/// The least time between two snapshots that is called a gap, in months.
const GAP_MONTHS: i32 = 2;

impl App {
    /// The forecast on screen: the one chosen, or the last saved.
    pub fn shown_forecast(&self) -> Option<&SavedForecast> {
        self.projections.saved.chosen.and_then(|id| self.data.forecast(id)).or_else(|| self.data.forecasts_in_order().first().copied())
    }

    /// The date whose money every amount is in, with Today's money on.
    fn forecast_money(&self) -> Option<Date> {
        self.data.latest_snapshot().filter(|_| self.todays_money()).map(|s| s.date)
    }

    fn forecast_report(&self) -> Rc<Option<Report>> {
        let d = &self.data;
        let shown = self.shown_forecast();
        let money = self.forecast_money();
        let stamp = (self.forecast_stamp(), money, d.forecasts.len(), shown.map(|f| f.id));
        self.projections.saved.cache.get_or_compute(stamp, || {
            let f = shown?;
            let path = f.path();
            let snapshots = d.forecast_snapshots(f);
            let (forecast, recorded): (Vec<Money>, Vec<Money>) = snapshots.iter().map(|s| {
                let c = d.compare_forecast(f, &path, s, money);
                (c.forecast(), c.recorded())
            }).unzip();
            let months: Vec<f64> = snapshots.iter().map(|s| months_between(f.from, s.date)).collect();
            let last = months.last().copied().unwrap_or(1.0).max(f64::MIN_POSITIVE);
            let place = |m: f64| (m / last) as f32;
            let mut line: Vec<(f64, Money)> = (0..=last as u32).map(f64::from).filter(|m| !months.contains(m)).map(|m| (m, f.net_worth(&path, m, money)))
                .chain(months.iter().copied().zip(forecast.iter().copied())).collect();
            line.sort_by(|a, b| a.0.total_cmp(&b.0));
            Some(Report {
                from: f.from,
                path,
                dates: snapshots.iter().rev().map(|s| SelectOption::new(s.id.to_string(), s.date.short())).collect(),
                labels: Rc::new(snapshots.iter().map(|s| s.date.short()).collect()),
                difference: recorded.iter().zip(&forecast).map(|(r, f)| *r - *f).collect(),
                at: months.iter().map(|m| place(*m)).collect(),
                line: line.into_iter().map(|(m, v)| (place(m), v)).collect(),
                gaps: snapshots.windows(2).enumerate().filter(|(_, w)| w[1].date >= w[0].date.add_months(GAP_MONTHS)).map(|(i, _)| i).collect(),
                snapshots: snapshots.iter().map(|s| (s.id, s.date)).collect(),
                months: last,
                recorded,
                forecast,
            })
        })
    }

    /// The forecast beside one snapshot, account by account.
    fn forecast_beside(&self, f: &SavedForecast, path: &Path, snapshot: SnapshotId) -> Rc<Option<Comparison>> {
        let money = self.forecast_money();
        self.projections.saved.beside.get_or_compute((self.forecast_stamp(), money, f.id, snapshot), || {
            let s = self.data.snapshots.iter().find(|s| s.id == snapshot)?;
            Some(self.data.compare_forecast(f, path, s, money))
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

    /// The snapshot `report`'s forecast is set beside, by its place. `None` with nothing recorded
    /// after the start.
    fn picked_snapshot(&self, report: &Report) -> Option<usize> {
        report.snapshots.last().filter(|(_, date)| *date > report.from)?;
        let picked = self.projections.saved.picked.and_then(|id| report.snapshots.iter().position(|(x, _)| *x == id));
        Some(picked.unwrap_or(report.snapshots.len() - 1))
    }

    /// Whether a group's accounts are listed on the page as it is shown.
    pub(crate) fn forecast_groups_open(&self) -> bool {
        let open = &self.projections.saved.open;
        if self.projections.view != View::Saved || open.is_empty() { return false }
        let (Some(f), report) = (self.shown_forecast(), self.forecast_report()) else { return false };
        let Some((report, at)) = report.as_ref().as_ref().and_then(|r| Some((r, self.picked_snapshot(r)?))) else { return false };
        self.forecast_beside(f, &report.path, report.snapshots[at].0).as_ref().as_ref().is_some_and(|c| c.rows.iter().any(|r| open.contains(&r.group)))
    }
}

/// The choice of forecast and what can be done with it, at the end of the view row in `room`
/// points. With large text in a small window that is next to nothing, and it goes under the tabs.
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
        .build(k, layer).h(32.0).px(if room < 156.0 { 2.0 } else { 8.0 }).gap(4.0).max_w(if room < k.text_size(120.0) { 320.0 } else { (room - 24.0).min(320.0) });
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
    row().key("projections/saved/scope").h(32.0).items_center().child(select).child(menu.build(k, layer))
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
fn top(s: &App, k: &Kit, layer: &mut Vec<El>, f: &SavedForecast, report: &Report, (at, c): (SnapshotId, &Comparison), layout: Layout) -> El {
    let (sym, width) = (s.money_fmt(), leading_width(layout));
    let by = c.difference();
    let state = if sym.is_hidden() { "Compared with forecast on" } else if by.is_zero() { "Level with forecast on" } else if by.is_positive() { "Ahead of forecast on" } else { "Behind forecast on" };
    let mut look = k.clone();
    look.ty.ui_medium = theme::CARD_LABEL;
    look.c.text_base = k.c.text_accent;
    look.c.icon_muted = k.c.text_accent;
    let date = Select::options("projections/saved/date", &report.dates).label("Date to compare").current(Some(&at.to_string()))
        .open_state(&s.projections.saved.dates, |s: &mut App| &mut s.projections.saved.dates)
        .on_choose(|s: &mut App, id: &str, tx: &mut Tx| {
            s.projections.saved.picked = id.parse().ok().map(SnapshotId);
            s.land_switch(tx);
        }).build(&look, layer).px(4.0);
    let beside = width >= 560.0;
    let room = if beside { width - 316.0 } else { width };
    let change = MoneyText::new(by, sym).change();
    let words = if by.reads_zero_whole() && !by.is_zero() { change.shown() } else { change.whole().shown() };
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
pub(super) fn axis(from: Date, to: Date, months: f64, width: f32) -> Vec<(f32, String)> {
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
    for m in (0..=months as i32).step_by(step as usize).filter(|m| (1.0 - f64::from(*m) / months) * f64::from(width) >= 100.0) {
        let date = from.add_months(m);
        if date.month_year() != to.month_year() { add(f64::from(m), date); }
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

    let last_date = report.snapshots.last().map_or(f.from, |(_, date)| *date);
    let units = if s.todays_money() { "Today\u{2019}s money" } else { "Each date\u{2019}s own money" };
    let dated = Dated {
        at: report.at.clone(),
        forecast: if difference { Vec::new() } else { report.line.clone() },
        gaps: report.gaps.clone(),
        picked: at,
        x_labels: axis(f.from, last_date, report.months, leading_width(layout)),
    };
    let what = if difference { "Recorded net worth less the saved forecast" } else { "Recorded net worth and the saved forecast" };
    let chart = Plot::new("projections/saved/chart", s.money_fmt())
        .label(format!("{what}, {} to {}, {units}", f.from.short(), last_date.short()))
        .shared_labels(Rc::clone(&report.labels))
        .height(layout.size(160.0, 368.0))
        .hovered(s.projections.saved.hover)
        .on_hover(|s: &mut App, i| s.projections.saved.hover = i)
        .on_pick(|s: &mut App, i: usize, tx: &mut Tx| {
            let id = s.forecast_report().as_ref().as_ref().and_then(|r| r.snapshots.get(i)).map(|(id, _)| *id);
            s.projections.saved.picked = id.or(s.projections.saved.picked);
            s.land_switch(tx);
        });
    let chart = if difference {
        chart.line("Recorded less forecast", report.difference.clone(), recorded).change()
    } else {
        chart.line("Recorded", report.recorded.clone(), recorded).line("Forecast", report.forecast.clone(), forecast)
    };
    col().w_full().gap(8.0).child(head).child(chart.dated(dated).build(k))
}

/// What became of the snapshot the forecast starts from.
fn start_note(s: &App, f: &SavedForecast) -> Option<String> {
    let day = f.from.short();
    match s.data.forecast_start(f) {
        Start::AsSaved => None,
        // That the two differ on the first day is about the amounts.
        Start::Changed if s.hide_amounts => None,
        Start::Changed => Some(format!("The balances on {day} were changed after this was saved. The forecast still starts from the ones it was saved with.")),
        Start::Gone => Some(format!("There is no longer a snapshot on {day}. The forecast still starts from the balances it was saved with.")),
    }
}

fn note(k: &Kit, i: usize, words: String) -> El {
    row().key(format!("projections/saved/note-{i}")).w_full().gap(8.0).items_start()
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted))
        .child(text(words).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0))
}

/// What to know about the two lines, under the chart.
fn notes(s: &App, k: &Kit, f: &SavedForecast, report: &Report) -> Vec<El> {
    let mut said: Vec<String> = start_note(s, f).into_iter().collect();
    match report.gaps[..] {
        [] => {}
        [i] => said.push(format!("Nothing was recorded between {} and {}. The faint line only joins the two.", report.labels[i], report.labels[i + 1])),
        ref many => said.push(format!("There are {} gaps of two months or more with nothing recorded. The faint lines only join the snapshots on either side.", many.len())),
    }
    let later = s.data.snapshots.iter().filter(|x| x.date > f.ends()).count();
    match later {
        0 => {}
        1 => said.push(format!("This forecast ends on {}. A later snapshot isn\u{2019}t compared.", f.ends().short())),
        n => said.push(format!("This forecast ends on {}. The {n} later snapshots aren\u{2019}t compared.", f.ends().short())),
    }
    said.into_iter().enumerate().map(|(i, words)| note(k, i, words)).collect()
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
fn nothing_later(s: &App, k: &Kit, f: &SavedForecast) -> Vec<El> {
    let link = Some(row().pt(8.0).child(assumptions_link(k)));
    let empty = if let Some(after) = s.data.snapshots.iter().find(|x| x.date > f.ends()) {
        let words = format!("It ran from {} to {}, and the first balances after its start are from {}.", f.from.short(), f.ends().short(), after.date.short());
        EmptyState::new("Nothing later was recorded while this forecast ran", words).icon(&icons::CALENDAR).below(link).build(k)
    } else {
        let money = s.forecast_money();
        let end = f.net_worth(&f.path(), f64::from(f.horizon() * 12), money).format_whole(s.money_fmt());
        let units = money.map_or(String::new(), |m| format!(", in {} money", m.month_year()));
        let words = format!("This forecast has your net worth at {end} on {}{units}. Record balances as you go, and this page shows how close they come.", f.ends().short());
        EmptyState::new(format!("Nothing recorded since {}", f.from.short()), words).icon(&icons::CALENDAR)
            .action("projections/saved/update", "Update balances", crate::menu::update_balances).below(link).build(k)
    };
    std::iter::once(empty).chain(start_note(s, f).map(|words| note(k, 0, words))).collect()
}

/// The view with a forecast to show.
pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>, f: &SavedForecast, layout: Layout) -> Screen {
    super::saved_form::dialogs(s, k, layer);
    if s.projections.saved.assumptions {
        return super::saved_page::view(s, k, f, layout);
    }
    let mut header = TopBar::new("Projections").subtitle(format!("{}, {}", f.scenario, years_word(f.horizon())))
        .fixed_row(super::view_row(s, k, layout.width, |room| Some(picker(s, k, layer, f, room))));
    if s.data.latest_snapshot().is_some() && !s.data.scenarios.is_empty() && s.data.active_accounts().next().is_some() {
        header = header.action(buttons::primary("Save forecast").icon(&icons::PLUS).on_press(|s: &mut App, _: &mut Tx| s.open_forecast_form()).build(k).key("projections/saved/add-top"));
    }
    let report = s.forecast_report();
    let Some((report, at)) = report.as_ref().as_ref().and_then(|r| Some((r, s.picked_snapshot(r)?))) else {
        return header.over(page(k, layout, "projections-saved", nothing_later(s, k, f)));
    };
    let beside = s.forecast_beside(f, &report.path, report.snapshots[at].0);
    let Some(c) = beside.as_ref() else { return header.over(page(k, layout, "projections-saved", nothing_later(s, k, f))) };
    let width = leading_width(layout);
    let first = col().key("projections/saved").w_full().gap(12.0)
        .child(top(s, k, layer, f, report, (report.snapshots[at].0, c), layout))
        .child(plot(s, k, f, report, at, layout))
        .child(units(s, k, f, width))
        .children(notes(s, k, f, report));
    let table = if layout.wide() { layout.width - width - layout.gap() } else { width };
    let second = super::saved_table::build(s, k, c, table);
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
