//! Net worth: accounts, balance updates, snapshots and their comparison.
//!
//! The page: the toolbar (Add account, Update balances) and fixed view row (**Overview**,
//! **Accounts**, **Snapshots**, **Saved vs grew**, **Holdings**); a block always on screen with
//! net worth on the later of two snapshots, its change since the earlier, assets and liabilities,
//! and the history chart marking the two; then the selected view's section:
//! - **Overview** (`overview.rs`, `overview_breakdown.rs`, `overview_pages.rs`,
//!   `overview_class.rs`, `overview_review.rs`): liquid, investable and total net worth on the
//!   latest snapshot, two rings and one shared asset-class table, drill-down pages, and
//!   Review accounts ("Where accounts count").
//! - **Accounts** (`table.rs`): one table that is also the comparison. Pick any two snapshots
//!   (default: the latest and the one before) and every account shows both balances, the
//!   change and a year's trend, with assets, liabilities and net worth as total rows. A row
//!   opens the account, its chart and any holdings.
//! - **Snapshots** (`history.rs`): every snapshot, with edit and delete; or the **Milestones**
//!   (`milestones.rs`), the dates marked on the chart.
//! - **Saved vs grew** (`saved.rs`): net paid in against growth and costs between two snapshots.
//! - **Holdings** (`portfolio.rs`): every holding across the book's accounts.
//!
//! Before the first snapshot the block and tabs give way to a prompt to record balances.
//! Arithmetic lives in `model/accounts.rs` and `model/tiers.rs`; these views only format and lay out.

mod account;
mod actions;
mod add_account;
mod cells;
pub(crate) mod change;
mod change_chart;
mod change_detail;
mod change_rows;
#[cfg(test)]
mod change_tests;
pub(super) mod choices;
mod choices_view;
mod credit;
mod edit_account;
pub(crate) mod freshness;
mod freshness_copy;
mod history;
mod holding_cost;
mod holding_form;
mod holdings;
pub mod link_question;
#[cfg(test)]
mod approval_tests;
#[cfg(test)]
mod credit_tests;
#[cfg(test)]
mod freshness_tests;
#[cfg(test)]
mod freshness_more_tests;
#[cfg(test)]
mod freshness_review_tests;
#[cfg(test)]
mod link_question_tests;
pub(crate) mod milestones;
#[cfg(test)]
mod milestones_tests;
#[cfg(test)]
mod milestones_perf_tests;
mod overview;
mod overview_breakdown;
mod overview_class;
mod overview_pages;
mod overview_review;
#[cfg(test)]
mod overview_tests;
#[cfg(test)]
mod overview_more_tests;
mod places;
pub mod portfolio;
mod saved;
mod saved_form;
#[cfg(test)]
mod saved_tests;
mod scenes;
pub mod scenes_overview;
pub mod scenes_freshness;
pub mod scenes_change;
pub mod scenes_saved;
pub mod scenes_holdings;
pub mod scenes_credit;
pub mod scenes_milestones;
mod summary;
mod table;
#[cfg(test)]
mod holdings_tests;
#[cfg(test)]
mod holdings_more_tests;
#[cfg(test)]
mod places_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod update_tests;
#[cfg(test)]
mod replacement_tests;
mod update;

use rune::{Cx, El, Tx, row};
use rune_kit::{Kit, SegmentedControl, SelectState, TableState};

pub use add_account::AddAccount;
pub use change::SavedView;
pub use edit_account::EditAccount;
pub use freshness::{AccountsView, FreshnessFilter};
pub use holding_form::HoldingForm;
pub use milestones::HistoryView;
pub use scenes::SCENES;
pub use update::{UpdateBalances, dialog as update_dialog};

use crate::instant::PickNow;
use crate::app::App;
use crate::model::{AccountId, SnapshotId};
use crate::ui::{EmptyState, Screen, TopBar, buttons, icons, page};

/// Net worth's views in the fixed row under the toolbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Overview,
    Accounts,
    Snapshots,
    /// What was paid in and what grew between two snapshots (B4).
    Saved,
    /// Every holding across the book's accounts (B8).
    Holdings,
}

impl Tab {
    const ALL: [Tab; 5] = [Tab::Overview, Tab::Accounts, Tab::Snapshots, Tab::Saved, Tab::Holdings];

    fn label(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Accounts => "Accounts",
            Tab::Snapshots => "Snapshots",
            Tab::Saved => "Saved vs grew",
            Tab::Holdings => "Holdings",
        }
    }
}

/// A drill-down page under Net worth › Overview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverviewPage {
    Tier(crate::model::tiers::Tier),
    Class(crate::model::tiers::AssetClass),
    Review,
}

/// Which info popover is open on Overview, Review accounts, or Net worth choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverviewTip {
    Definitions,
    Classes,
    Review,
    Choices,
}

/// Which two snapshots Compare shows. `None` means the default (the one before the latest, and
/// the latest), and an id that no longer exists falls back to it.
#[derive(Default)]
pub struct ComparePick {
    pub from: Option<SnapshotId>,
    pub to: Option<SnapshotId>,
    pub from_menu: SelectState,
    pub to_menu: SelectState,
}

/// Net worth's transient view state.
#[derive(Default)]
pub struct Ui {
    pub tab: Tab,
    /// The "Add account" dialog's form, while it's open.
    pub add: Option<AddAccount>,
    /// The "Edit account" dialog's form, while it's open.
    pub edit: Option<EditAccount>,
    /// An account waiting for "Delete account?" to be confirmed.
    pub delete_account: Option<AccountId>,
    /// The "Update balances" form (new or editing a snapshot), while it's open.
    pub update: Option<UpdateBalances>,
    /// The "Net worth choices" dialog, while open (direct or child of Add/Edit account).
    pub choices: Option<choices::ChoicesEditor>,
    /// A drill-down page under Overview (tier calculation, class detail, or Review accounts).
    pub overview_page: Option<OverviewPage>,
    /// The currently open info popover on Overview / Review / Choices.
    pub overview_tip: Option<OverviewTip>,
    /// The account whose own page shows (one level below the table); `None`: the table.
    pub account: Option<AccountId>,
    /// That page's chart's hovered point.
    pub account_hover: Option<usize>,
    pub account_range: crate::ui::plot::Range,
    pub holding_order: holdings::Order,
    pub order_menu: SelectState,
    /// The add / edit holding dialog, while open.
    pub holding: Option<HoldingForm>,
    /// A holding waiting for "Remove holding?" to be confirmed.
    pub delete_holding: Option<crate::model::HoldingId>,
    /// Lists archived accounts under the active ones.
    pub show_archived: bool,
    /// Place groups folded shut in the accounts table: `(under liabilities, place key)`.
    pub collapsed: std::collections::BTreeSet<(bool, String)>,
    /// Fold Assets and Liabilities independently of their place groups.
    pub folded: [bool; 2],
    pub compare: ComparePick,
    /// Which subview Accounts shows (`Compare` or `Balance dates`).
    pub accounts_view: AccountsView,
    /// Filter inside Balance dates (`All` or accounts needing review).
    pub freshness_filter: FreshnessFilter,
    /// The snapshot Balance dates inspects (`None`: latest snapshot). Kept apart from Compare
    /// so choosing any snapshot — including the oldest — never rewrites Compare's pair.
    pub freshness_snapshot: Option<SnapshotId>,
    /// Snapshot picker inside Balance dates.
    pub freshness_snap_menu: SelectState,
    /// The snapshot list's selection and cursor.
    pub snapshots: TableState,
    /// Which list Snapshots shows.
    pub history_view: HistoryView,
    pub milestones: milestones::State,
    /// A snapshot waiting for "Delete snapshot?" to be confirmed.
    pub delete_snapshot: Option<SnapshotId>,
    /// The history chart also draws assets and liabilities.
    pub breakdown: bool,
    /// The history chart's hovered point.
    pub hover: Option<usize>,
    /// Money in and out (Saved vs grew), while open.
    pub saved: Option<saved_form::SavedForm>,
    /// Which subview Saved vs grew shows (`Breakdown` or `By account`).
    pub saved_view: SavedView,
    /// Which parts of `What changed` are expanded in Saved vs grew › Breakdown.
    pub change_open: std::collections::BTreeSet<crate::model::saved_change::ChangePartKind>,
    /// Hovered bar index on the Breakdown waterfall chart.
    pub change_hover: Option<usize>,
    /// An account's holdings listed as Cost and gain.
    pub cost_view: bool,
    /// Holdings across accounts.
    pub portfolio: portfolio::State,
    pub cost_menu: SelectState,
    /// Choose an interval, while open.
    pub choose: Option<saved_form::Choose>,
    /// "Use the linked bills instead?" / "Remove this adjustment?", while asked.
    pub link_question: Option<link_question::LinkQuestion>,
    /// The owner's agreement to the question, for the one edit run again with it.
    pub link_ok: Option<link_question::Then>,
    /// Cached snapshot history keyed by `data_revision`.
    pub(super) history_cache: rune::Selector<Vec<crate::model::accounts::HistoryEntry>>,
    /// Cached Net worth › Overview report keyed by `data_revision`.
    pub(super) overview_cache: rune::Selector<Option<crate::model::tiers::OverviewReport>>,
    /// Cached short date labels for the history chart keyed by `data_revision`.
    pub(super) chart_labels_cache: rune::Selector<Vec<String>>,
    /// Cached Breakdown explanation keyed by data stamp and selected pair.
    pub(super) change_cache: rune::Selector<Option<crate::model::saved_change::ChangeBreakdown>>,
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let layout = crate::ui::Layout::new(s, cx);
    let d = &s.data;
    add_account::dialog(s, k, layer);
    edit_account::dialogs(s, k, layer);
    choices::dialog(s, k, layer);
    update::dialog(s, k, layer);
    history::confirm_delete(s, k, layer);
    milestones::dialogs(s, k, layer);
    holding_form::dialogs(s, k, layer);
    saved_form::dialogs(s, k, layer);
    portfolio::choose_dialog(s, k, layer);
    crate::prices::currency_dialog(s, k, layer);
    if let Some(a) = s.networth.account.and_then(|id| d.account(id)) {
        return account::view(s, cx, k, a, layer);
    }
    if let Some(key) = &s.networth.portfolio.group {
        let p = d.portfolio(crate::model::portfolio::By::Holding, None);
        if let Some(g) = p.groups.iter().find(|g| &g.key == key) {
            return portfolio::group_page(s, k, g, &p, layout);
        }
    }
    if let Some(page_kind) = s.networth.overview_page
        && !d.snapshots.is_empty()
    {
        match page_kind {
            OverviewPage::Class(c) => {
                let contributors = d.class_contributors(c);
                if !contributors.is_empty() {
                    return overview_pages::view(s, cx, k, page_kind, Some(contributors), layer);
                }
            }
            _ => return overview_pages::view(s, cx, k, page_kind, None, layer),
        }
    }
    let header = header(s, k);
    if d.accounts.is_empty() {
        let empty = EmptyState::new(
            "No accounts yet",
            "Add an account and its balance to start tracking your net worth.",
        )
        .icon(&icons::NET_WORTH)
        .action("networth/empty-add", "Add account", |s: &mut App, _: &mut Tx| s.open_add_account())
        .build(k);
        return header.over(page(k, layout, "networth", [empty].into_iter().chain(milestones::unrecorded(s, k, layout))));
    }
    if d.snapshots.is_empty() {
        // Only archived accounts left (the last snapshot was deleted): nothing to record until
        // one is restored or added, but they stay listed so they can be restored.
        let prompt = d.active_accounts().next().is_some().then(|| summary::first_snapshot(k));
        // A refresh can have repriced holdings here too: its banner (and Undo) shows.
        let banner = crate::prices::banner(s, k);
        return header.over(page(k, layout, "networth", banner.into_iter().chain(prompt).chain([unrecorded(s, k)]).chain(milestones::unrecorded(s, k, layout))));
    }
    let width = layout.width;
    let is_change_breakdown = s.networth.tab == Tab::Saved
        && s.networth.saved_view == SavedView::Breakdown
        && d.snapshots.len() >= 2;
    let beside = layout.wide() && s.networth.tab != Tab::Overview && !is_change_breakdown;
    let table_width = if beside { width - summary::column(layout) - layout.gap() } else { width };
    let fit = table::Fit::for_width(table_width, layout);
    let overview_cached = (s.networth.tab == Tab::Overview)
        .then(|| s.networth.overview_cache.get_or_compute(data_stamp(s), || d.net_worth_overview()));
    let overview_report = overview_cached.as_deref().and_then(Option::as_ref);
    let picked_to = table::picked(s).map(|(_, to)| to);
    let is_latest_overview = overview_report.is_some_and(|r| picked_to.is_none_or(|to| to == r.snapshot_id));
    let blank_latest_overview = is_latest_overview && overview_report.is_some_and(|r| r.recorded_count == 0);
    let mut top_summary = (!blank_latest_overview && !is_change_breakdown).then(|| summary::block(s, k, layout, overview_report));
    let mut ledger = match s.networth.tab {
        Tab::Overview => match overview_report {
            Some(rep) => overview::view(s, k, layer, layout, rep, &mut top_summary),
            None => rune::col(),
        },
        Tab::Accounts => match s.networth.accounts_view {
            AccountsView::Compare => {
                let head = row().key("networth/accounts-head").w_full().min_h(28.0).gap(4.0).items_center().justify_end().flex_wrap()
                    .child(row().grow(1.0).child(rune::text("Accounts").font(crate::ui::theme::SECTION_TITLE).color(k.c.text_base).role("heading")))
                    .children(table::pickers(s, k, layer, fit));
                rune::col().w_full().gap(8.0).child(head).child(table::view(s, k, fit))
            }
            AccountsView::Freshness => freshness::view(s, k, layer, table_width, layout),
        },
        Tab::Snapshots => match s.networth.history_view {
            HistoryView::Snapshots => history::view(s, cx, k, crate::ui::Layout { width: table_width, ..layout }),
            HistoryView::Milestones => milestones::view(s, k, table_width),
        },
        Tab::Saved => match s.networth.saved_view {
            SavedView::Breakdown => change::view(s, k, layer, table_width, layout),
            SavedView::ByAccount => {
                let head = saved::controls(s, k, layer).map(|c| {
                    row().key("networth/saved-head").w_full().min_h(28.0).gap(12.0).items_center().justify_end().flex_wrap()
                        .child(row().grow(1.0).child(rune::text("Saved vs grew").font(crate::ui::theme::SECTION_TITLE).color(k.c.text_base).role("heading")))
                        .child(c)
                });
                rune::col().w_full().gap(8.0).children(head).child(saved::view(s, k, width < 682.0, layout))
            }
        },
        Tab::Holdings => portfolio::view(s, k, layer, width < 682.0, layout),
    };
    let banner = crate::prices::banner(s, k);
    if beside && let Some(summary) = top_summary.take() {
        ledger = layout.columns(summary, summary::column(layout), ledger);
    }
    let gap = if layout.wide() { layout.gap() } else if s.networth.tab == Tab::Overview && width < 760.0 { 8.0 } else if s.networth.tab == Tab::Overview { 16.0 } else { crate::ui::theme::SECTION_GAP };
    header.fixed_row(view_row(s, k)).over(layout.page(k, "networth", gap, banner.into_iter().chain(top_summary).chain([ledger])))
}

fn header(s: &App, k: &Kit) -> TopBar {
    let d = &s.data;
    let subtitle = match d.latest_snapshot() {
        Some(_) => {
            let n = d.snapshots.len();
            format!("{n} snapshot{}", if n == 1 { "" } else { "s" })
        }
        None => "No balances recorded yet".to_owned(),
    };
    let add = buttons::secondary("Add account")
        .icon(&icons::PLUS)
        .on_press(|s: &mut App, _: &mut Tx| s.open_add_account())
        .build(k)
        .key("networth/add-account");
    let mut h = TopBar::new("Net worth").subtitle(subtitle);
    if let Some(refresh) = crate::prices::button(s, k) {
        h = h.action(refresh);
    }
    let mut h = h.action(add);
    if d.active_accounts().next().is_some() {
        let update = buttons::primary("Update balances")
            .on_press(|s: &mut App, _: &mut Tx| s.open_update_balances(None))
            .build(k)
            .key("networth/update-balances");
        h = h.action(update);
    }
    h
}

/// Before the first snapshot: the accounts (active first, then any archived ones, marked),
/// each opening "Edit account".
fn unrecorded(s: &App, k: &Kit) -> El {
    let listed = s.data.active_accounts().chain(s.data.accounts.iter().filter(|a| a.archived));
    let rows = listed.map(|a| {
        crate::ui::describe_row(row()
            .key(format!("networth/account-{}", a.id))
            .w_full()
            .px(16.0)
            .h(36.0)
            .gap(4.0)
            .items_center()
            .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
            .hover_fill(k.c.hover)
            .role("button")
            .focusable(true).press_on_return()
            .label(if a.archived { format!("{}, archived", a.name) } else { format!("{}, no balance yet", a.name) })
            .help("Edit account")
            .on_press({
                let id = a.id;
                move |s: &mut App, _: &mut Tx| s.open_edit_account(id)
            })
            .child(rune::text(a.name.clone()).font(k.ty.ui).color(k.c.text_base).grow(1.0).shrink().min_w(0.0).single_line().truncate())
            .child(rune::text(if a.archived { format!("{} \u{b7} archived", a.category.label()) } else { a.category.label().to_owned() }).font(k.ty.ui).color(k.c.text_muted)))
    });
    crate::ui::card(k)
        .key("networth/accounts")
        .clip_rounded(k.radius.lg)
        .child(rune::text("Accounts").font(crate::ui::theme::CARD_LABEL).color(k.c.text_base).px(16.0).py(12.0))
        .children(rows)
}

/// The fixed row under Net worth's toolbar (and its account and holding detail pages).
pub(super) fn view_row(s: &App, k: &Kit) -> El {
    let labels: Vec<&str> = Tab::ALL.iter().map(|t| t.label()).collect();
    let current = Tab::ALL.iter().position(|t| *t == s.networth.tab);
    let control = SegmentedControl::new(&labels, current)
        .width(Some(crate::ui::theme::segments_width(k, &labels)))
        .label("Net worth view")
        .description(0, "Net worth overview")
        .as_tabs()
        .scrolls(false)
        .on_pick_now(|s: &mut App, i: usize, tx: &mut Tx| {
            if let Some(t) = Tab::ALL.get(i) {
                s.set_networth_tab(*t, tx);
            }
        })
        .build(&crate::ui::theme::segments(k))
        .key("networth/tabs");
    let on_detail = s.networth.account.and_then(|id| s.data.account(id)).is_some()
        || s.networth.portfolio.group.is_some();
    let scope = if on_detail {
        None
    } else if s.networth.tab == Tab::Accounts {
        Some(freshness::mode_switch(s, k))
    } else if s.networth.tab == Tab::Saved {
        Some(change::mode_switch(s, k))
    } else if s.networth.tab == Tab::Snapshots {
        Some(milestones::mode_switch(s, k))
    } else {
        None
    };
    crate::ui::view_row("networth/view-row", control, scope)
}

/// Cache key for Net worth selectors: bumps on `App::edit` and on direct `Data` mutations in tests.
pub(super) fn data_stamp(s: &App) -> (u64, u64, usize, usize) {
    (s.data_revision, s.data.next_id, s.data.snapshots.len(), s.data.accounts.len())
}

impl Ui {
    /// Resets Compare, Balance dates and Breakdown back to the latest snapshot(s).
    pub(crate) fn reset_snapshot_picks(&mut self) {
        self.compare.from = None;
        self.compare.to = None;
        self.freshness_snapshot = None;
        self.freshness_filter = FreshnessFilter::All;
        self.change_open.clear();
        self.change_hover = None;
    }

    /// A dialog of Net worth's is open (menu commands wait for it).
    pub fn dialog_open(&self) -> bool {
        self.add.is_some() || self.edit.is_some() || self.choices.is_some() || self.update.is_some() || self.delete_account.is_some() || self.delete_snapshot.is_some()
            || self.holding.is_some() || self.delete_holding.is_some() || self.saved.is_some() || self.choose.is_some() || self.link_question.is_some()
            || self.portfolio.review || self.portfolio.choose.is_some() || self.milestones.form.is_some()
    }
}
