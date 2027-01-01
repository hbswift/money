//! The net worth block: the figure and its change since the previous snapshot, what assets and
//! liabilities are made of (a bar each), and the history chart beside them; and the reminder
//! when the latest balances are old.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::{change_words, link};
use crate::app::App;
use crate::model::accounts::AccountKind;
use crate::model::overview::{NetWorthNow, age_words, share_label};
use crate::model::{Date, Money};
use crate::ui::graphics::split_bar;
use crate::ui::plot::{self, Plot};
use crate::ui::theme;
use crate::ui::{ChangeText, EmptyState, MoneyText, headline, icons};

const CHART_H: f32 = 160.0;

/// The net worth block, or what to do first when there is nothing to show yet.
pub fn block(s: &App, k: &Kit, layout: crate::ui::Layout, needs_accounts: bool) -> El {
    let d = &s.data;
    if needs_accounts {
        return prompt(
            k,
            "Add your accounts",
            "Add savings, investments, property and debts to see your net worth.",
            "overview/add-accounts",
            "Add accounts",
            crate::menu::add_account,
        );
    }
    let Some(now) = d.net_worth_now(s.today) else {
        let n = d.active_accounts().count();
        let msg = format!(
            "You have {n} account{}. Enter today's balances to see your net worth.",
            if n == 1 { "" } else { "s" }
        );
        return prompt(k, "Record your first balances", &msg, "overview/record-balances", "Record balances", crate::menu::update_balances);
    };
    figures(s, k, &now, layout)
}

fn prompt(k: &Kit, title: &str, message: &str, key: &str, action: &str, run: fn(&mut App, &mut Tx)) -> El {
    EmptyState::new(title, message).icon(&icons::NET_WORTH).action(key, action, run).build(k).key("overview/net-worth-start")
}

/// The bar's description lists the constituent shares, also available
/// under the pointer. A decrease in a positive debt is a gain.
fn side(s: &App, k: &Kit, kind: AccountKind, total: Money, change: Option<Money>) -> El {
    let sym = s.money_fmt();
    let liability = kind == AccountKind::Liability;
    let label = if liability { "Liabilities" } else { "Assets" };
    let figure = MoneyText::new(total, sym).whole().compact_if_huge().style(theme::SECTION_TITLE);
    let figure = if liability { figure.owed() } else { figure };
    let mut head = row().w_full().gap(8.0).items_center()
        .child(text(label).font(k.ty.ui).color(k.c.text_muted).grow(1.0))
        .child(figure.build(k).shrink().truncate().min_w(0.0));
    if let Some(c) = change.filter(|c| !sym.is_hidden() && (!total.is_zero() || !c.is_zero())) {
        let delta = MoneyText::new(c, sym).whole().change().compact_if_huge().style(k.ty.small_medium);
        let delta = if liability { delta.good_when_down() } else { delta };
        head = head.child(delta.build(k).min_w(68.0));
    }
    let parts = s.data.composition(kind);
    let c = col().w_full().gap(8.0).child(head);
    if sym.is_hidden() {
        return c;
    }
    if parts.is_empty() {
        // Nothing to draw a bar of. With a total all the same (an overdrawn account as the
        // only asset), "nothing recorded" would be untrue: say nothing.
        if !total.is_zero() {
            return c;
        }
        let words = if liability { "Nothing owed" } else { "Nothing recorded" };
        return c.child(text(words).font(k.ty.small).color(k.c.text_muted));
    }
    let base = if liability { theme::book_ink(k, crate::model::BookColor::Slate) } else { theme::book_ink(k, s.book_color()) };
    let shades = [1.0, 0.76, 0.53, 0.34, 0.18, 0.13];
    let bar: Vec<(f64, rune::Color)> =
        parts.iter().enumerate().map(|(i, p)| (p.ratio, base.alpha(shades[i.min(shades.len() - 1)]))).collect();
    let legend = parts
        .iter()
        .map(|p| format!("{} {}", share_label(p.category), whole_percent(p.ratio)))
        .collect::<Vec<_>>()
        .join(" \u{b7} ");
    c.help(legend.clone()).description(legend).child(split_bar(&bar, 4.0))
}

/// `0.6` → `60%`.
fn whole_percent(r: f64) -> String {
    format!("{:.0}%", r * 100.0)
}

fn figures(s: &App, k: &Kit, now: &NetWorthNow, layout: crate::ui::Layout) -> El {
    let width = layout.width;
    let sym = s.money_fmt();
    let t = now.totals;
    let change = now.change();
    let mut said = format!("Net worth {}", t.net_worth.format_whole(sym));
    let mut line = row().gap(8.0).items_center().flex_wrap().min_h(20.0);
    match (change, now.previous) {
        (Some(c), Some((date, _))) => {
            line = line
                .child(ChangeText::new(c.net_worth, now.ratio(), sym).style(theme::CARD_LABEL).build(k))
                .child(text(format!("since {}", brief(date, now.date))).font(k.ty.ui).color(k.c.text_muted).single_line());
            said += &format!(", {} since {}", change_words(c.net_worth, now.ratio(), sym), date.short());
        }
        _ => line = line.child(text("Your first snapshot").font(k.ty.ui).color(k.c.text_muted).single_line()),
    }
    said += &format!(
        ". Assets {}, liabilities {}. Balances from {}. Opens Net worth.",
        t.assets.format_whole(sym),
        crate::ui::owed_words_whole(t.liabilities, sym),
        now.date.short()
    );
    let stacked = width < 645.0;
    let left_w = if layout.wide() { width * 0.31 } else if stacked { width } else { (width * 0.332).clamp(286.0, 380.0) };
    let gap = if width >= 840.0 { 48.0 } else { 24.0 };
    let when = format!("As of {}", brief(now.date, s.today));
    let head = row().w_full().h(32.0).items_center().gap(4.0)
        .child(text("Net worth").font(theme::SECTION_TITLE).color(k.c.text_base))
        .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.text_faint))
        .child(rune::el().grow(1.0))
        .child(text(when).font(k.ty.small).color(k.c.text_muted));
    let figure = headline(k, t.net_worth, sym, left_w, layout.size(48.0, 72.0));
    let left = col().w(left_w)
        .child(head).child(figure.mt(if layout.expansive() { 16.0 } else { 4.0 })).child(line.mt(4.0))
        .child(side(s, k, AccountKind::Asset, t.assets, change.map(|c| c.assets)).mt(if layout.expansive() { 48.0 } else { 24.0 }))
        .child(side(s, k, AccountKind::Liability, t.liabilities, change.map(|c| c.liabilities)).mt(if layout.expansive() { 32.0 } else { 16.0 }));
    let left = link(k, left, super::Destination::NetWorth, said).key("overview/net-worth");
    let right = chart(s, k, !stacked && width - left_w - gap < 430.0, layout.size(CHART_H, 312.0));
    if stacked {
        col().w_full().gap(16.0).child(left).child(right)
    } else {
        row().w_full().gap(gap).items_start().child(left).child(right.w(0.0).grow(1.0))
    }
}

/// `Oct 1` when `date` is in the same year as `latest`, else `Oct 1, 2025`.
fn brief(date: Date, latest: Date) -> String {
    if date.year() == latest.year() { format!("{} {}", date.month_short(), date.day()) } else { date.short() }
}

/// Net worth at every snapshot in the book's colour, or a note until there are two.
fn chart(s: &App, k: &Kit, narrow: bool, height: f32) -> El {
    let all = s.data.history();
    if all.len() < 2 {
        return col().w_full().h(height + 32.0).center().radius(k.radius.md).fill(theme::tint(k))
            .child(text("The chart starts with your second snapshot.").font(k.ty.ui).color(k.c.text_muted).wrap());
    }
    let history = s.overview.range.slice(&all, |h| h.date);
    let dates: Vec<Date> = history.iter().map(|h| h.date).collect();
    let title = plot::period(dates[0], dates[dates.len() - 1]);
    let picker = s.overview.range.picker(k, "overview/range", |s: &mut App, range| {
        s.overview.range = range;
        s.overview.hover = None;
    });
    let head = row().w_full().gap(8.0).items_center()
        .child(text(title.clone()).font(theme::TOOLBAR_SUBTITLE).color(k.c.text_muted)
            .grow(1.0).min_w(0.0).shrink().truncate().single_line().help(title))
        .child(picker);
    let chart = Plot::new("overview/chart", s.money_fmt())
        .label("Net worth over time")
        .labels(dates.iter().map(|d| d.short()))
        .line("Net worth", history.iter().map(|h| h.totals.net_worth).collect(), theme::book_ink(k, s.book_color()))
        .history()
        .x_labels(plot::dates(&dates, narrow))
        .height(height)
        .hovered(s.overview.hover)
        .on_hover(|s: &mut App, i| s.overview.hover = i)
        .build(k);
    col().w_full().min_w(0.0).gap(8.0).child(head).child(chart)
}

/// A gentle nudge when the latest balances are more than about a month old.
pub fn stale_reminder(s: &App, k: &Kit) -> Option<El> {
    let now = s.data.net_worth_now(s.today).filter(NetWorthNow::is_stale)?;
    let msg = format!(
        "Your balances are from {}, {}.",
        now.date.short(),
        age_words(now.age_days)
    );
    let go = Button::new("Update balances").disabled(crate::ui::edits::locked())
        .control_size(ControlSize::Regular)
        .variant(ButtonVariant::Neutral)
        .on_press(crate::menu::update_balances)
        .build(k)
        .key("overview/stale-update");
    Some(
        crate::ui::Banner::Warning.row(k, false).key("overview/stale")
            .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
            .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0))
            .child(go),
    )
}
