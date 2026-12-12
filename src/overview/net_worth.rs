//! The net worth block: the figure and its change since the previous snapshot, what assets and
//! liabilities are made of (a bar each), and the history chart beside them; and the reminder
//! when the latest balances are old.

use rune::{El, TextStyle, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::{change_words, heading, link};
use crate::app::{App, Route};
use crate::model::accounts::AccountKind;
use crate::model::overview::{NetWorthNow, age_words, share_label};
use crate::model::{Date, Money};
use crate::ui::graphics::split_bar;
use crate::ui::plot::{Plot, every_nth};
use crate::ui::theme::{self, HEADLINE};
use crate::ui::{ChangeText, EmptyState, MoneyText, card, icons};

/// Assets and liabilities beside their label (17 / 22 bold, tabular).
const PART: TextStyle = TextStyle::new(17.0, 700.0).lh(22.0).features("'tnum' 1");
/// The history chart's plot height.
const CHART_H: f32 = 196.0;

/// The net worth block, or what to do first when there is nothing to show yet.
pub fn block(s: &App, k: &Kit) -> El {
    let d = &s.data;
    if d.active_accounts().next().is_none() && d.snapshots.is_empty() {
        return prompt(
            k,
            "Add your accounts",
            "Money works out your net worth from your accounts: bank accounts, investments, property \
             and debts. Add them on the Net worth screen, then record what each holds.",
            "overview/add-accounts",
            "Add accounts",
            crate::menu::add_account,
        );
    }
    let Some(now) = d.net_worth_now(s.today) else {
        let n = d.active_accounts().count();
        let msg = format!(
            "You have {n} account{}. Record what each holds or owes today to see your net worth, \
             and do it again each month to see it change.",
            if n == 1 { "" } else { "s" }
        );
        return prompt(k, "Record your first balances", &msg, "overview/record-balances", "Record balances", crate::menu::update_balances);
    };
    figures(s, k, &now)
}

fn prompt(k: &Kit, title: &str, message: &str, key: &str, action: &str, run: fn(&mut App, &mut Tx)) -> El {
    EmptyState::new(title, message).icon(&icons::NET_WORTH).action(key, action, run).build(k).key("overview/net-worth-start")
}

/// A side (assets or liabilities): its label, total and change, and the bar of what it's made
/// of with the legend under it.
fn side(s: &App, k: &Kit, kind: AccountKind, total: Money, change: Option<Money>) -> El {
    let sym = s.symbol();
    let liability = kind == AccountKind::Liability;
    let mut head = row()
        .gap(14.0)
        .items_center()
        .child(text(if liability { "Liabilities" } else { "Assets" }).font(k.ty.ui).color(k.c.text_muted).w(100.0))
        .child({
            let figure = MoneyText::new(total, sym).whole().compact_if_huge().style(PART).align_start();
            if liability { figure.owed() } else { figure }.build(k)
        });
    if let Some(c) = change.filter(|_| !total.is_zero() || change.is_some_and(|c| !c.is_zero())) {
        let mut m = MoneyText::new(c, sym).whole().change().compact_if_huge().style(k.ty.ui).align_start();
        if liability {
            m = m.good_when_down();
        }
        head = head.child(m.build(k));
    }
    let parts = s.data.composition(kind);
    let mut c = col().w_full().gap(8.0).child(head);
    if parts.is_empty() {
        // Nothing to draw a bar of. With a total all the same (an overdrawn account as the
        // only asset), "nothing recorded" would be untrue: say nothing.
        if !total.is_zero() {
            return c;
        }
        let words = if liability { "Nothing owed" } else { "Nothing recorded" };
        return c.child(text(words).font(k.ty.small).color(k.c.text_muted));
    }
    let base = if liability { k.c.text_muted } else { theme::book_ink(k, s.book_color()) };
    let shades = [1.0, 0.62, 0.42, 0.28, 0.2, 0.14];
    let bar: Vec<(f64, rune::Color)> =
        parts.iter().enumerate().map(|(i, p)| (p.ratio, base.alpha(shades[i.min(shades.len() - 1)]))).collect();
    let legend = parts
        .iter()
        .map(|p| format!("{} {}", share_label(p.category), whole_percent(p.ratio)))
        .collect::<Vec<_>>()
        .join(" \u{b7} ");
    c = c.child(split_bar(&bar, 8.0)).child(text(legend).font(k.ty.small).color(k.c.text_muted).wrap());
    c
}

/// `0.6` → `60%`.
fn whole_percent(r: f64) -> String {
    format!("{:.0}%", r * 100.0)
}

fn figures(s: &App, k: &Kit, now: &NetWorthNow) -> El {
    let sym = s.symbol();
    let t = now.totals;
    let change = now.change();
    let mut said = format!("Net worth {}", t.net_worth.format_whole(sym));
    let mut line = row().gap(8.0).items_center().flex_wrap().min_h(22.0);
    match (change, now.previous) {
        (Some(c), Some((date, _))) => {
            line = line
                .child(ChangeText::new(c.net_worth, now.ratio(), sym).build(k))
                .child(text(format!("since {}", brief(date, now.date))).font(k.ty.ui).color(k.c.text_muted).single_line());
            said += &format!(", {} since {}", change_words(c.net_worth, now.ratio(), sym), date.short());
        }
        _ => line = line.child(text("Your first snapshot").font(k.ty.ui).color(k.c.text_muted).single_line()),
    }
    said += &format!(
        ". Assets {}, liabilities {}. Balances from {}. Opens Net worth.",
        t.assets.format_whole(sym),
        if t.liabilities.is_negative() { format!("{} credit", t.liabilities.abs().format_whole(sym)) } else { t.liabilities.format_whole(sym) },
        now.date.short()
    );
    let figure = MoneyText::new(t.net_worth, sym).whole().compact_if_huge().style(HEADLINE).align_start().build(k).shrink().truncate();
    let left = col()
        .grow(1.0)
        .w(0.0)
        .min_w(240.0)
        .gap(6.0)
        .child(heading(k, &icons::NET_WORTH, "Net worth".into()))
        .child(figure)
        .child(line)
        .child(side(s, k, AccountKind::Asset, t.assets, change.map(|c| c.assets)).mt(16.0))
        .child(side(s, k, AccountKind::Liability, t.liabilities, change.map(|c| c.liabilities)).mt(14.0));
    let right = col().grow(1.15).w(0.0).min_w(0.0).gap(4.0).child(chart_head(s, k, now)).child(chart(s, k));
    let body = card(k).px(24.0).py(20.0).child(row().w_full().gap(32.0).items_start().child(left).child(right));
    link(k, body, Route::NetWorth, said).key("overview/net-worth")
}

fn chart_head(s: &App, k: &Kit, now: &NetWorthNow) -> El {
    let first = s.data.snapshots.first().map(|x| x.date);
    let title = match first {
        Some(d) if s.data.snapshots.len() > 1 => format!("Net worth since {}", d.month_year()),
        _ => "Net worth".to_owned(),
    };
    let words = format!("Balances from {} \u{b7} {}", brief(now.date, s.today), age_words(now.age_days));
    let color = if now.is_stale() { k.c.warning.fg } else { k.c.text_muted };
    row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(text(title).font(theme::CARD_LABEL).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0).grow(1.0))
        .child(text(words).font(k.ty.small).color(color).single_line())
}

/// `Oct 1` when `date` is in the same year as `latest`, else `Oct 1, 2025`.
fn brief(date: Date, latest: Date) -> String {
    if date.year() == latest.year() { format!("{} {}", date.month_short(), date.day()) } else { date.short() }
}

/// Net worth at every snapshot in the book's colour, or a note until there are two.
fn chart(s: &App, k: &Kit) -> El {
    let history = s.data.history();
    if history.len() < 2 {
        return col()
            .w_full()
            .h(CHART_H + 22.0)
            .center()
            .radius(k.radius.md)
            .border(1.0, k.c.border_weak)
            .child(text("The chart starts with your second snapshot.").font(k.ty.small).color(k.c.text_muted));
    }
    let n = history.len();
    let labels: Vec<String> = history.iter().map(|h| h.date.month_year()).collect();
    let shown: Vec<(usize, String)> = every_nth(n, 4).map(|i| (i, labels[i].clone())).collect();
    Plot::new("overview/chart", s.symbol())
        .label("Net worth over time")
        .labels(labels)
        .line("Net worth", history.iter().map(|h| h.totals.net_worth).collect(), theme::book_ink(k, s.book_color()))
        .end_dot()
        .x_labels(shown)
        .height(CHART_H)
        .hovered(s.overview.hover)
        .on_hover(|s: &mut App, i| s.overview.hover = i)
        .build(k)
}

/// A gentle nudge when the latest balances are more than about a month old.
pub fn stale_reminder(s: &App, k: &Kit) -> Option<El> {
    let now = s.data.net_worth_now(s.today).filter(NetWorthNow::is_stale)?;
    let msg = format!(
        "Your balances are from {}, {}. Record today's to keep your net worth current.",
        now.date.short(),
        age_words(now.age_days)
    );
    let go = Button::new("Update balances")
        .control_size(ControlSize::Regular)
        .variant(ButtonVariant::Neutral)
        .on_press(crate::menu::update_balances)
        .build(k)
        .key("overview/stale-update");
    Some(
        row()
            .key("overview/stale")
            .w_full()
            .gap(10.0)
            .px(16.0)
            .py(10.0)
            .items_center()
            .fill(k.c.warning.bg)
            .border(1.0, k.c.warning.border)
            .radius(k.radius.md)
            .role("status")
            .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
            .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0))
            .child(go),
    )
}
