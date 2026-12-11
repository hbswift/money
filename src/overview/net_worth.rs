//! The net worth block: the figure, its change since the previous snapshot, assets and
//! liabilities, a small history chart; and the reminder when the latest balances are old.

use rune::{El, TextStyle, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::{card, change_words, heading, link};
use crate::app::{App, Route};
use crate::model::{Date, Money};
use crate::model::overview::{NetWorthNow, age_words};
use crate::ui::{DeltaBadge, EmptyState, MoneyLineChart, MoneyText, icons};

/// Net worth, the screen's headline (36 / 42 semibold, tabular).
const HERO: TextStyle = TextStyle::new(36.0, 600.0).lh(42.0).features("'tnum' 1");
/// Assets and liabilities under it (17 / 22 semibold).
const PART: TextStyle = TextStyle::new(17.0, 600.0).lh(22.0).features("'tnum' 1");
/// The history chart's plot height.
const CHART_H: f32 = 150.0;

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
    EmptyState::new(title, message)
        .icon(&icons::NET_WORTH)
        .action(key, action, run)
        .build(k)
        .key("overview/net-worth-start")
}

fn figures(s: &App, k: &Kit, now: &NetWorthNow) -> El {
    let sym = s.symbol();
    let t = now.totals;
    let change = now.change();
    let mut foot = row().gap(8.0).items_center().flex_wrap().min_h(22.0);
    let mut said = format!("Net worth {}", t.net_worth.format_whole(sym));
    match (change, now.previous) {
        (Some(c), Some((date, _))) => {
            foot = foot
                .child(DeltaBadge::new(c.net_worth, now.ratio(), sym).build(k))
                .child(text(format!("since {}", brief(date, now.date))).font(k.ty.small).color(k.c.text_muted).single_line());
            said += &format!(", {} since {}", change_words(c.net_worth, now.ratio(), sym), date.short());
        }
        _ => {
            foot = foot.child(text("Your first snapshot").font(k.ty.small).color(k.c.text_muted).single_line());
        }
    }
    let part = |label: &str, amount: Money, delta: Option<Money>, good_when_down: bool| {
        let mut c = col()
            .gap(2.0)
            .min_w(0.0)
            .child(text(label.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line())
            .child(MoneyText::new(amount, sym).whole().style(PART).align_start().build(k));
        if let Some(m) = delta {
            let mut x = MoneyText::new(m, sym).whole().change().style(k.ty.small).align_start();
            if good_when_down {
                x = x.good_when_down();
            }
            c = c.child(x.build(k));
        }
        c
    };
    let parts = row()
        .gap(28.0)
        .pt(14.0)
        .child(part("Assets", t.assets, change.map(|c| c.assets), false))
        .child(part("Liabilities", t.liabilities, change.map(|c| c.liabilities), true));
    let as_of = {
        let words = format!("Balances from {} · {}", now.date.short(), age_words(now.age_days));
        let color = if now.is_stale() { k.c.warning.fg } else { k.c.text_muted };
        text(words).font(k.ty.small).color(color).single_line().truncate().pt(10.0)
    };
    said += &format!(
        ". Assets {}, liabilities {}. Balances from {}. Opens Net worth.",
        t.assets.format_whole(sym),
        t.liabilities.format_whole(sym),
        now.date.short()
    );
    let figure = MoneyText::new(t.net_worth, sym).whole().style(HERO).align_start().build(k).shrink().truncate();
    let left = col()
        .grow(1.0)
        .w(0.0)
        .min_w(220.0)
        .gap(6.0)
        .child(heading(k, &icons::NET_WORTH, "Net worth".into()))
        .child(figure)
        .child(foot)
        .child(parts)
        .child(as_of);
    let right = col().grow(1.3).w(0.0).min_w(0.0).child(chart(s, k));
    let body = card(k)
        .w_full()
        .padding(20.0)
        .child(row().w_full().gap(28.0).items_start().child(left).child(right));
    link(k, body, Route::NetWorth, said).key("overview/net-worth")
}

/// `Oct 1` when `date` is in the same year as `latest`, else `Oct 1, 2025`.
fn brief(date: Date, latest: Date) -> String {
    if date.year() == latest.year() { format!("{} {}", date.month_short(), date.day()) } else { date.short() }
}

/// Net worth at every snapshot, or a note until there are two.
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
    MoneyLineChart::new("overview/chart", s.symbol())
        .label("Net worth over time")
        .labels(history.iter().map(|h| h.date.month_year()))
        .series("Net worth", history.iter().map(|h| h.totals.net_worth).collect())
        .height(CHART_H)
        .max_x_labels(4)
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
