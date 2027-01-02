//! Overview: the landing dashboard, answering at a glance what you're worth, which way it's
//! moving, what you're spending this year, and where it's heading.
//!
//! The page: an optional reminder when the latest balances are over a month old; the net worth
//! block (the figure, its change since the previous snapshot, assets and liabilities, and a
//! small history chart); then three tiles: spending this year and utilities this year (each
//! against last year to the same date) and net worth in ten years under the Expected scenario,
//! with the range across scenarios. Every block is a button that opens its screen (click,
//! Space or Return). Each block degrades on its own: missing bills don't blank net worth.
//!
//! A brand-new file (no accounts, no bills) gets a welcome instead: what the app does, and the
//! first step.
//!
//! Arithmetic comes from the feature models and `model::overview`; this module only lays out.

mod lists;
mod month;
mod net_worth;
pub(crate) mod review;
pub(crate) mod review_actions;
mod review_rows;
#[cfg(test)]
mod review_leave_tests;
#[cfg(test)]
mod review_perf_tests;
#[cfg(test)]
mod review_tests;
pub(crate) mod scenes;
pub(crate) mod scenes_review;
#[cfg(test)]
mod tests;
mod tiles;
mod welcome;

use rune::{Cx, El, Tx, row};
use rune_kit::Kit;

pub use scenes::SCENES;

use crate::app::{App, Route};
use crate::ui::{Screen, TopBar, buttons, icons};

const TWO_LISTS: f32 = 755.0;
const LIST_GAP: f32 = 32.0;
const MARK: f32 = 32.0;
const MARK_GAP: f32 = 8.0;

/// Overview's transient view state.
#[derive(Default)]
pub struct Ui {
    /// The net-worth chart's hovered point.
    pub hover: Option<usize>,
    pub range: crate::ui::plot::Range,
    /// "Biggest changes" reads by place rather than by account (offered when the book's
    /// accounts name places).
    pub changes_by_place: bool,
    /// The monthly review. Boxed: each test's stack holds the whole `App`, more than once.
    pub review: Box<review_actions::State>,
}

impl Ui {
    /// Overview itself again, when the review is the page on it. One that waits for its way back goes on waiting.
    pub(crate) fn close_review(&mut self) {
        self.review.month_menu = false;
        if self.review.at == review_actions::At::Open {
            self.review.at = review_actions::At::Closed;
        }
    }
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let layout = crate::ui::Layout::new(s, cx);
    if s.review_shown().is_some() {
        return review::view(s, k, layer, layout);
    }
    let d = &s.data;
    let add_bill = buttons::secondary("Add bill").icon(&icons::PLUS).on_press(crate::menu::add_bill).build(k).key("overview/add-bill");
    let bar = TopBar::new("Overview").subtitle(s.today.short()).action(add_bill);
    let needs_accounts = d.active_accounts().next().is_none() && d.snapshots.is_empty();
    let first_account = needs_accounts && d.accounts.is_empty();
    let primary = if first_account {
        buttons::primary("Add account").icon(&icons::PLUS).on_press(crate::menu::add_account).build(k).key("overview/add-account")
    } else {
        buttons::primary("Update balances").on_press(crate::menu::update_balances).build(k).key("overview/update-balances")
    };
    let bar = bar.action(primary);
    if first_account && d.bills.is_empty() {
        return bar.over(welcome::view(s, k, layout));
    }
    let mut blocks = Vec::new();
    blocks.extend(crate::books::note::view(s, k));
    if let Some(reminder) = net_worth::stale_reminder(s, k) {
        blocks.push(reminder);
    }
    blocks.push(net_worth::block(s, k, layout, needs_accounts));
    blocks.push(rune::col().key("overview/summary").w_full().gap(8.0).child(tiles::row_of_tiles(s, k, layout)).child(review::link(k)));
    blocks.extend(month::view(s, k, layout.width));
    blocks.extend(lists::view(s, k, layout));
    bar.over(layout.page(k, "overview", layout.gap(), blocks))
}

/// Follow the period and scope of a dashboard figure, even after visiting
/// a different year, filtering bills or opening the investment calculator.
#[derive(Clone, Copy)]
enum Destination {
    NetWorth,
    Accounts,
    Spending(crate::model::expenses::Scope),
    LatestBills,
    Outlook,
}

impl Destination {
    fn open(self, s: &mut App, tx: &mut Tx) {
        use crate::model::expenses::Scope;
        match self {
            Self::NetWorth => {
                s.navigate(Route::NetWorth);
                s.reset_networth_scroll(tx);
                s.networth.compare = Default::default();
                s.networth.freshness_snapshot = None;
                s.networth.freshness_filter = crate::networth::FreshnessFilter::All;
            }
            Self::Accounts => {
                s.navigate(Route::NetWorth);
                s.reset_networth_scroll(tx);
                s.networth.tab = crate::networth::Tab::Accounts;
                s.networth.accounts_view = crate::networth::AccountsView::Compare;
                s.networth.folded = [false; 2];
                s.networth.collapsed.clear();
                s.networth.compare = Default::default();
                s.networth.freshness_snapshot = None;
                s.networth.freshness_filter = crate::networth::FreshnessFilter::All;
            }
            Self::Spending(_) | Self::LatestBills => {
                let (scope, year) = match self {
                    Self::Spending(scope) => (scope, s.today.year()),
                    _ => (Scope::All, s.data.bills.iter().map(|b| b.date.year()).max().unwrap_or(s.today.year())),
                };
                s.navigate(Route::Expenses);
                s.set_expense_year(year);
                s.set_expense_scope(scope);
                s.set_lower_tab(0);
                s.clear_payee();
                s.reset_payee_search();
                s.clear_bill_category();
                s.clear_bill_search();
                s.expenses.tags = Default::default();
                s.expenses.bills.set_sort("date", rune_kit::SortDir::Descending);
                if matches!(self, Self::LatestBills) {
                    crate::expenses::reveal_list(tx);
                } else {
                    s.set_expenses_flow(false);
                    tx.scroll_to_instant("expenses/page", 0.0, 0.0);
                }
            }
            Self::Outlook => {
                s.projections.view = crate::projections::View::Scenarios;
                s.set_projection_horizon(crate::model::overview::OUTLOOK_YEARS);
                s.projections.custom_horizon = false;
                if let Some(sc) = s.data.expected_scenario() { s.select_scenario(sc.id); }
                s.navigate(Route::Projections);
            }
        }
    }
}

/// Makes `card` a button that opens `route`: pointer, Space and Return, with the kit's focus
/// ring and pointer feedback. `label` is what assistive technology reads.
fn link(k: &Kit, card: El, route: Destination, label: String) -> El {
    let card = card
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(label)
        .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| route.open(s, tx)))
        .radius(k.radius.md)
        .hover_fill(k.c.hover)
        .press_fill(k.c.pressed)
        .cursor(rune::Cursor::Pointer);
    k.focus_ring(crate::ui::describe_row(card), 2.0, 2.0)
}

/// A tile opens its screen. Put the chevron at the edge of the hit area.
fn heading(k: &Kit, title: String) -> El {
    row().w_full().gap(4.0).items_center()
        .child(rune::text(title).font(crate::ui::theme::CARD_LABEL).color(k.c.text_base)
            .single_line().truncate().grow(1.0).shrink().min_w(0.0))
        .child(rune::icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted))
}

/// `up $534.93 (2.6%)`, `down $3,517.31 (0.8%)`, `no change`: a change for assistive technology.
fn change_words(change: crate::model::Money, ratio: Option<f64>, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    if change.is_zero() {
        return "no change".to_owned();
    }
    let dir = if change.is_positive() { "up" } else { "down" };
    match ratio {
        Some(r) => format!("{dir} {} ({})", change.abs().format(sym), crate::ui::percent(r.abs(), sym)),
        None => format!("{dir} {}", change.abs().format(sym)),
    }
}
