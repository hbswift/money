//! Go to (View › Go To…, ⌘K; the owner's call, 21 December 2026): a small palette that jumps to
//! a screen or one of its tabs, and nothing else (no bills, accounts, actions or commands).
//!
//! [`PLACES`] is the one table of what it offers, in sidebar order. [`matches`] narrows and
//! ranks it. A jump enters the screen as the sidebar does (`App::navigate`), then sets the tab
//! with the method the tab itself calls, and lands at once (`crate::instant`).
//!
//! The panel hangs from a fixed line near the top of the window, so it doesn't move as the
//! list gets shorter. The field keeps the focus throughout; the arrows move the highlighted
//! row, which the field names as its active descendant.
//!
//! Opening it shuts whatever menu, list or note the page had open: none is left behind it, or
//! over the page it goes to.
//!
//! Keys: `goto/field`, `goto/list`, `goto/place-{id}`, `goto/none`.

use rune::{Cx, El, Key, KeyEvent, Mods, ScrollSpec, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use crate::app::{App, Route, Scene};
use crate::networth::{HistoryView, Tab};
use crate::ui::{icons, theme};
use crate::{cashflow, expenses, projections};

/// Somewhere to go: a screen, or a tab of the screen named `page`.
pub struct Place {
    pub id: &'static str,
    pub name: &'static str,
    pub page: Option<&'static str>,
    icon: &'static rune::Icon,
    go: fn(&mut App, &mut Tx),
}

const fn screen(id: &'static str, name: &'static str, icon: &'static rune::Icon, go: fn(&mut App, &mut Tx)) -> Place {
    Place { id, name, page: None, icon, go }
}

const fn tab(id: &'static str, name: &'static str, page: &Place, go: fn(&mut App, &mut Tx)) -> Place {
    Place { id, name, page: Some(page.name), icon: page.icon, go }
}

const OVERVIEW: Place = screen("overview", "Overview", &icons::OVERVIEW, |s, _| s.navigate(Route::Overview));
const NET_WORTH: Place = screen("networth", "Net worth", &icons::NET_WORTH, |s, tx| networth(s, Tab::Overview, tx));
const EXPENSES: Place = screen("expenses", "Expenses", &icons::EXPENSES, spending);
const CASH_FLOW: Place = screen("cashflow", "Cash flow", &icons::COINS, |s, _| s.navigate(Route::CashFlow));
const PROJECTIONS: Place = screen("projections", "Projections", &icons::PROJECTIONS, |s, _| s.navigate(Route::Projections));
const SETTINGS: Place = screen("settings", "Settings", &icons::SETTINGS, |s, _| s.navigate(Route::Settings));

/// Every place, in sidebar order, each screen before its tabs.
pub const PLACES: &[Place] = &[
    OVERVIEW,
    tab("overview-review", "Monthly review", &OVERVIEW, |s, tx| s.open_review(tx)),
    NET_WORTH,
    tab("networth-overview", "Overview", &NET_WORTH, |s, tx| networth(s, Tab::Overview, tx)),
    tab("networth-accounts", "Accounts", &NET_WORTH, |s, tx| networth(s, Tab::Accounts, tx)),
    tab("networth-snapshots", "Snapshots", &NET_WORTH, |s, tx| snapshots(s, HistoryView::Snapshots, tx)),
    tab("networth-milestones", "Milestones", &NET_WORTH, |s, tx| snapshots(s, HistoryView::Milestones, tx)),
    tab("networth-saved", "Saved vs grew", &NET_WORTH, |s, tx| networth(s, Tab::Saved, tx)),
    tab("networth-holdings", "Holdings", &NET_WORTH, |s, tx| networth(s, Tab::Holdings, tx)),
    EXPENSES,
    tab("expenses-spending", "Spending", &EXPENSES, spending),
    tab("expenses-bills", "Bills", &EXPENSES, |s, tx| lower(s, 0, tx)),
    tab("expenses-months", "Month by category", &EXPENSES, |s, tx| lower(s, 1, tx)),
    tab("expenses-payees", "Payees", &EXPENSES, |s, tx| lower(s, 2, tx)),
    tab("expenses-receipts", "Receipts", &EXPENSES, |s, tx| lower(s, 3, tx)),
    tab("expenses-budgets", "Budgets", &EXPENSES, |s, _| {
        s.navigate(Route::Expenses);
        s.set_expenses_view(expenses::View::Budgets);
    }),
    tab("expenses-recurring", "Recurring bills", &EXPENSES, |s, _| {
        s.navigate(Route::Expenses);
        s.set_expenses_view(expenses::View::Recurring);
        s.set_recurring_page(expenses::RecurringPage::Reminders);
    }),
    tab("expenses-subscriptions", "Subscriptions", &EXPENSES, |s, _| {
        s.navigate(Route::Expenses);
        s.set_expenses_view(expenses::View::Recurring);
        s.set_recurring_page(expenses::RecurringPage::Subscriptions);
    }),
    tab("expenses-what-changed", "What changed?", &EXPENSES, |s, _| {
        s.navigate(Route::Expenses);
        s.set_expenses_view(expenses::View::WhatChanged);
    }),
    tab("expenses-trends", "Trends", &EXPENSES, |s, _| {
        s.navigate(Route::Expenses);
        s.set_expenses_view(expenses::View::Trends);
    }),
    tab("expenses-import", "Import transactions", &EXPENSES, |s, _| {
        s.open_import_from_goto();
    }),
    CASH_FLOW,
    tab("cashflow-months", "By month", &CASH_FLOW, |s, _| cash_flow(s, cashflow::View::Months)),
    tab("cashflow-income", "Income", &CASH_FLOW, |s, _| cash_flow(s, cashflow::View::Income)),
    tab("cashflow-schedules", "Schedules", &CASH_FLOW, |s, _| cash_flow(s, cashflow::View::Schedules)),
    tab("cashflow-calendar", "Calendar", &CASH_FLOW, |s, tx| {
        cash_flow(s, cashflow::View::Calendar);
        s.align_calendar_list(tx);
    }),
    tab("cashflow-ahead", "Next 12 months", &CASH_FLOW, |s, _| cash_flow(s, cashflow::View::Next12Months)),
    PROJECTIONS,
    tab("projections-scenarios", "Scenarios", &PROJECTIONS, |s, _| project(s, projections::View::Scenarios)),
    tab("projections-life", "Life events", &PROJECTIONS, |s, _| project(s, projections::View::Life)),
    tab("projections-invest", "Regular investment", &PROJECTIONS, |s, _| project(s, projections::View::Invest)),
    tab("projections-goals", "Goals", &PROJECTIONS, |s, _| project(s, projections::View::Goals)),
    tab("projections-saved", "Saved forecasts", &PROJECTIONS, |s, _| project(s, projections::View::Saved)),
    screen("pay", "Pay", &icons::PAY, |s, _| s.navigate(Route::Pay)),
    screen("retirement", "Retirement", &icons::RETIRE, |s, _| s.navigate(Route::Retirement)),
    SETTINGS,
    tab("backups", "Backups", &SETTINGS, |s, tx| s.open_backups(false, tx)),
];

fn networth(s: &mut App, tab: Tab, tx: &mut Tx) {
    s.navigate(Route::NetWorth);
    // Before the first snapshot Net worth has no tabs to choose from.
    s.set_networth_tab(if s.data.snapshots.is_empty() { Tab::Overview } else { tab }, tx);
}

fn snapshots(s: &mut App, view: HistoryView, tx: &mut Tx) {
    // Before the first snapshot the milestones are further down the one page.
    if view == HistoryView::Milestones && s.data.snapshots.is_empty() && !s.data.milestones.is_empty() {
        s.navigate(Route::NetWorth);
        return tx.scroll_center_unless_visible_in_instant("networth/page", "networth/milestones/add");
    }
    networth(s, Tab::Snapshots, tx);
    s.networth.history_view = view;
}

/// Spending from its top, on whichever tab under its charts was last chosen: from further
/// down the same page, that is what shows it went there.
fn spending(s: &mut App, tx: &mut Tx) {
    s.navigate(Route::Expenses);
    tx.scroll_to_instant("expenses/page", 0.0, 0.0);
}

/// Spending, on one of the tabs under its charts, in view.
fn lower(s: &mut App, i: usize, tx: &mut Tx) {
    s.navigate(Route::Expenses);
    s.set_lower_tab(i);
    tx.scroll_center_in_instant("expenses/page", "expenses/lower-tabs");
}

fn cash_flow(s: &mut App, view: cashflow::View) {
    s.navigate(Route::CashFlow);
    s.set_cashflow_view(view);
}

fn project(s: &mut App, view: projections::View) {
    s.navigate(Route::Projections);
    s.set_projections_view(view);
}

/// The words of `s`, in lower case.
fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// How well `place` answers the words typed, the best first; `None` when it doesn't.
fn rank(place: &Place, typed: &[String]) -> Option<u8> {
    let name = words(place.name);
    let page = place.page.map(words).unwrap_or_default();
    let (all, whole) = (typed.concat(), name.concat());
    let begins = |among: &[&[String]]| typed.iter().all(|t| among.iter().any(|ws| ws.iter().any(|w| w.starts_with(t.as_str()))));
    if whole == all {
        Some(0)
    } else if whole.starts_with(&all) {
        Some(1)
    } else if begins(&[&name]) {
        Some(2)
    } else if begins(&[&name, &page]) {
        Some(3)
    } else if whole.contains(&all) {
        Some(4)
    } else {
        None
    }
}

/// The places `query` finds, as positions in [`PLACES`]: every one of them while nothing is
/// typed; else by name before by page, a screen before a tab that matches as well, and in
/// sidebar order after that.
pub fn matches(query: &str) -> Vec<usize> {
    if query.trim().is_empty() {
        return (0..PLACES.len()).collect();
    }
    let typed = words(query);
    if typed.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u8, bool, usize)> = PLACES.iter().enumerate().filter_map(|(i, p)| Some((rank(p, &typed)?, p.page.is_some(), i))).collect();
    found.sort_unstable();
    found.into_iter().map(|(.., i)| i).collect()
}

/// The palette. Its state outlives it: a focused field may ask for its text once more after
/// it has closed, which mustn't open it again.
#[derive(Default)]
pub struct Ui {
    pub open: bool,
    pub query: TextEdit,
    /// The highlighted row, a position in what [`matches`] finds.
    pub at: usize,
}

const FIELD: &str = "goto/field";
const LIST: &str = "goto/list";
const ROW_H: f32 = 32.0;
const FIELD_H: f32 = 48.0;
/// Padding around the rows.
const LIST_PAD: f32 = 8.0;
/// The most rows shown before the list scrolls; the half says there is more.
const ROWS: f32 = 11.5;

fn row_key(place: usize) -> String {
    format!("goto/place-{}", PLACES[place].id)
}

impl App {
    /// View › Go To…: the palette, with everything listed and the field ready to type in.
    pub fn open_go_to(&mut self) {
        self.close_menus();
        self.goto = Ui { open: true, ..Ui::default() };
    }

    /// The places the palette offers for `query`, as positions in [`PLACES`]: [`matches`],
    /// without Backups where Settings has no way to it either (a data folder this copy can
    /// only read).
    pub fn places(&self, query: &str) -> Vec<usize> {
        let mut found = matches(query);
        if self.folder_read_only() {
            found.retain(|i| PLACES[*i].id != "backups");
        }
        if self.read_only() {
            found.retain(|i| PLACES[*i].id != "expenses-import");
        }
        found
    }

    /// Shuts every menu, list and note a page or the sidebar can have open. Only that: what is
    /// chosen in them, and anything typed, stays. (Those inside a dialog go with the dialog,
    /// which holds the palette back.)
    pub(crate) fn close_menus(&mut self) {
        self.books.switcher_open = false;
        self.overview.review.month_menu = false;
        let n = &mut self.networth;
        n.overview_tip = None;
        let e = &mut self.expenses;
        (e.period_menu, e.period_month_menu, e.period_info, e.tags_menu, e.budget_year_menu) = (false, false, false, false, false);
        let c = &mut self.cashflow;
        (c.period_menu, c.ahead_info_open, c.calendar.month_menu) = (false, false, false);
        let p = &mut self.projections;
        (p.menu_open, p.saved.menu_open) = (false, false);
        self.backups.book_menu = false;
        self.backups.info = false;
        self.settings.info = None;
        for list in [
            &mut n.compare.from_menu, &mut n.compare.to_menu, &mut n.freshness_snap_menu, &mut n.portfolio.by_menu, &mut n.order_menu, &mut n.cost_menu,
            &mut e.filter_menu, &mut e.comparison_menu, &mut e.budget_month_menu, &mut e.pending_menu, &mut e.reminder_filter_menu, &mut e.subscriptions.listed_menu, &mut e.trends.subject_menu,
            &mut c.source_menu, &mut c.schedules_month_menu, &mut c.schedules_source_menu,
            &mut p.scenario_menu, &mut p.horizon_menu, &mut p.invest.cadence_menu, &mut p.saved.picker, &mut p.saved.dates,
            &mut self.pay.people_menu, &mut self.retirement.scenario_menu,
            &mut self.settings.currency_menu, &mut self.settings.lock_menu,
            &mut self.import.account_menu, &mut self.import.detail_cat_menu,
            &mut self.import.detail_debt_menu, &mut self.import.bulk_cat_menu,
        ] {
            list.close();
        }
    }

    /// Closes the palette and goes to `place`, landing at once wherever that is.
    pub fn go_to(&mut self, place: usize, tx: &mut Tx) {
        self.goto.open = false;
        self.leave_review();
        if let Some(p) = PLACES.get(place) {
            (p.go)(self, tx);
        }
        self.page_switched();
        tx.instant();
    }
}

/// The arrows and Return, before the field sees them. Escape is the panel's.
fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods != Mods::default() {
        return false;
    }
    let step = match ev.key {
        Key::Down => 1,
        Key::Up => -1,
        Key::Enter => 0,
        _ => return false,
    };
    let found = s.places(&s.goto.query.text);
    let p = &mut s.goto;
    if step == 0 {
        // Nothing found: Return does nothing (and doesn't reach the page).
        if let Some(place) = found.get(p.at).copied().filter(|_| !tx.key_repeat()) {
            s.go_to(place, tx);
        }
    } else if !found.is_empty() {
        p.at = (p.at as isize + step).rem_euclid(found.len() as isize) as usize;
        tx.scroll_into_view_in(LIST, row_key(found[p.at]));
        tx.instant();
    }
    true
}

pub fn view(s: &App, cx: &Cx<App>, k: &Kit, layer: &mut Vec<El>) {
    let p = &s.goto;
    if !p.open {
        return;
    }
    let (window_w, window_h) = cx.window_size();
    let found = s.places(&p.query.text);
    let input = TextInput::new(&p.query).plain().width(None).height(FIELD_H).text_style(k.ty.body)
        .label("Go to a page or tab").placeholder("Go to a page or tab")
        .active_descendant(found.get(p.at).map(|i| row_key(*i)))
        .autofocus()
        .on_edit(|s: &mut App| &mut s.goto.query)
        .on_change(|s: &mut App, tx: &mut Tx| {
            s.goto.at = 0;
            tx.scroll_to_instant(LIST, 0.0, 0.0);
        })
        .build(k).key(FIELD);
    let top = (window_h * 0.14).round().clamp(48.0, 170.0);
    let room = window_h - top - FIELD_H - 48.0;
    let list = if found.is_empty() {
        // A long search wraps inside the panel and is cut after three lines.
        row().key("goto/none").w_full().px(24.0).py(16.0).role("status")
            .child(text(format!("Nothing matches \u{201c}{}\u{201d}", p.query.text.trim())).font(k.ty.ui).color(k.c.text_muted)
                .wrap().max_lines(3).grow(1.0).w(0.0).min_w(0.0))
    } else {
        let all = found.len() as f32 * ROW_H + 2.0 * LIST_PAD;
        let most = (((room - LIST_PAD) / ROW_H - 0.5).floor() + 0.5).clamp(1.5, ROWS) * ROW_H + LIST_PAD;
        let height = all.min(most);
        let rows = found.iter().enumerate().map(|(n, i)| place_row(k, *i, n == p.at));
        k.scroll_bar(col().key(LIST).w_full().h(height).padding(LIST_PAD).scroll(ScrollSpec::default())
            .role("listbox").label("Pages and tabs").children(rows))
    };
    let look = rune_kit::DialogMetrics::kit(k);
    let look = k.metrics.dialog.unwrap_or(look);
    let panel = col().w((window_w - 2.0 * theme::PAGE_PAD).min(540.0)).radius(look.radius).fill(look.fill.unwrap_or(k.c.layer_01))
        .border(look.border_width, look.border_color.unwrap_or(k.c.border_weak)).clip_rounded(look.radius)
        // The field keeps the focus whatever is pressed in the panel.
        .preserve_focus_on_press(true)
        .child(row().w_full().px(24.0).items_center().on_key_preview(on_key)
            .child(icon(&icons::SEARCH, 16.0).color(k.c.icon_muted).a11y_hidden())
            .child(input.grow(1.0).w(0.0)))
        .child(crate::ui::theme::divider(k))
        .child(list);
    rune_kit::headless::Dialog::new("goto").open(true).modal(true).click_outside(true)
        .label("Go to")
        .scrim(el().fill(k.c.scrim))
        .layer_box(col().items_center().pt(top))
        .content(k.elevate(panel, &k.elevation.overlay))
        .on_close_tx(|s: &mut App, _: &mut Tx| s.goto.open = false)
        .build(layer);
}

/// Icons mark screens. A tab names its parent even when a search hides the parent row.
fn place_row(k: &Kit, i: usize, highlighted: bool) -> El {
    let p = &PLACES[i];
    let label = p.page.map_or_else(|| p.name.to_owned(), |page| format!("{}, {page}", p.name));
    let r = row().key(row_key(i)).w_full().h(ROW_H).px(16.0).gap(8.0).items_center().radius(k.radius.md)
        .role("option").label(label).a11y_selected(highlighted)
        .focusable(false)
        .press_fill(k.c.pressed)
        .on_press(move |s: &mut App, tx: &mut Tx| s.go_to(i, tx))
        .child(if p.page.is_some() {
            el().w(16.0)
        } else {
            icon(p.icon, 16.0).color(if highlighted { k.c.text_accent } else { k.c.icon_muted }).a11y_hidden()
        })
        .child(text(p.name).font(if p.page.is_none() { k.ty.ui_medium } else { k.ty.ui }).color(k.c.text_base).single_line().truncate().grow(1.0).shrink().min_w(0.0))
        .children(p.page.map(|page| text(page).font(k.ty.small).color(k.c.text_muted).single_line()));
    if highlighted { r.fill(theme::selected(k)) } else { r.hover_fill(k.c.hover) }
}

/// The palette over `s`'s screen, with `query` typed.
fn typed(s: &mut App, query: &str) {
    s.open_go_to();
    let p = &mut s.goto;
    p.query = TextEdit::new(query);
    p.query.set_caret(query.len());
    p.query.focused = true;
}

pub const SCENES: &[Scene] = &[
    ("goto", |s| {
        *s = crate::books::scenes::family(Route::Overview);
        typed(s, "");
    }),
    ("goto-typed", |s| {
        *s = crate::books::scenes::family(Route::NetWorth);
        typed(s, "pay");
    }),
    ("goto-page", |s| {
        *s = crate::books::scenes::family(Route::Expenses);
        typed(s, "net w");
        s.goto.at = 3;
    }),
    ("goto-none", |s| {
        *s = crate::books::scenes::family(Route::CashFlow);
        typed(s, "costco");
    }),
];

#[cfg(test)]
#[path = "goto_tests.rs"]
mod tests;
