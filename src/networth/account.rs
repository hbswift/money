//! An account's own page, one level below Net worth: its balance and how it moved, its
//! balance over time, and (for an asset) what it holds (`holdings.rs`).
//!
//! Keys: `networth/account/back`, `…/edit`, `…/add-holding`, `…/summary`, `…/balance`,
//! `…/in-holdings`, `…/unallocated`, `…/chart`; `credit.rs` has a card's.

use rune::{El, Tx, col, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::{Account, Money};
use crate::ui::plot::{self, Plot};
use crate::ui::theme::{self, CARD_LABEL, book_ink};
use crate::ui::{ChangeText, MoneyText, Screen, TopBar, buttons, card, headline_label, icons, page};

impl App {
    /// Opens an account's page on Net worth.
    pub fn open_account(&mut self, id: crate::model::AccountId) {
        if self.data.account(id).is_some() {
            self.networth.account = Some(id);
            self.networth.account_hover = None;
            self.networth.account_range = plot::Range::All;
            self.networth.holding_order = Default::default();
            self.networth.order_menu = Default::default();
        }
    }

    /// Back to the accounts table.
    pub fn close_account(&mut self) {
        self.networth.account = None;
    }
}

pub fn view(s: &App, cx: &mut rune::Cx<App>, k: &Kit, a: &Account, layer: &mut Vec<El>) -> Screen {
    let id = a.id;
    let mut words = Vec::new();
    words.extend(a.place().map(str::to_owned));
    words.push(a.category.label().to_owned());
    if a.archived {
        words.push("archived".to_owned());
    }
    let back = buttons::back(k, s.networth.tab.label(), crate::instant::switching(|s: &mut App, _: &mut Tx| s.close_account()))
        .key("networth/account/back");
    let edit = buttons::secondary("Edit account")
        .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_account(id))
        .build(k)
        .key("networth/account/edit");
    let context = words.join(" · ");
    let subtitle = if a.archived { context.as_str() } else { a.place().unwrap_or(a.category.label()) };
    let mut bar = TopBar::new(a.name.clone()).subtitle(subtitle).back(back);
    if !s.data.snapshots.is_empty() {
        bar = bar.fixed_row(super::view_row(s, k));
    }
    // Only where pressing it would price this account: not on an archived account's page or
    // a debt's, whose holdings a refresh skips.
    if let Some(refresh) = crate::prices::button(s, k).filter(|_| a.holds_priced() && s.data.holdings_of(id).any(|h| h.is_priced())) {
        bar = bar.action(refresh);
    }
    let mut bar = bar.action(edit);
    let holds = !a.is_liability();
    if holds && !a.archived {
        let add = buttons::primary("Add holding")
            .icon(&icons::PLUS)
            .on_press(move |s: &mut App, tx: &mut Tx| s.open_add_holding(id, tx))
            .build(k)
            .key("networth/account/add-holding");
        bar = bar.action(add);
    }
    let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let width = crate::ui::page_width(cx.window_size().0, sidebar);
    let layout = crate::ui::Layout::new(s, cx);
    let mut sections: Vec<El> = crate::prices::banner(s, k).into_iter().collect();
    sections.push(summary(s, k, a, width).description(context.clone()).help(context));
    if holds {
        sections.push(super::holdings::view(s, k, a, width, layer));
    }
    bar.over(page(k, layout, "networth-account", sections))
}

/// The balance and its change, how much of it is in holdings, and its history.
fn summary(s: &App, k: &Kit, a: &Account, width: f32) -> El {
    let (d, sym) = (&s.data, s.money_fmt());
    let history = d.balance_history(a.id);
    let Some((on, balance)) = history.last().copied() else {
        let none = col()
            .gap(4.0)
            .child(text("No balance recorded yet").font(CARD_LABEL).color(k.c.text_base))
            .child(text("Record it with Update balances; this page then shows how it moves.").font(k.ty.ui).color(k.c.text_muted).wrap())
            .children(super::credit::rows(s, k, a));
        return card(k).key("networth/account/summary").px(24.0).py(16.0).child(none);
    };
    let freshness = d.latest_account_freshness(a.id);
    let carried_zero = freshness.as_ref().is_some_and(|f| {
        matches!(f.status, crate::model::freshness::BalanceOrigin::Carried | crate::model::freshness::BalanceOrigin::Kept)
            && history.len().checked_sub(2).and_then(|i| history.get(i)).is_some_and(|(_, was)| *was == balance)
    });
    let mut line = row().w_full().gap(8.0).items_center().flex_wrap().min_h(20.0);
    if !carried_zero {
        match history.len().checked_sub(2).and_then(|i| history.get(i)) {
            Some((before, was)) => {
                let mut change = ChangeText::new(balance - *was, was.change_ratio(balance), sym).cents();
                if a.is_liability() {
                    change = change.good_when_down();
                }
                let since = if before.year() == on.year() { format!("{} {}", before.month_short(), before.day()) } else { before.short() };
                line = line.child(change.build(k)).child(text(format!("since {since}")).font(k.ty.ui).color(k.c.text_muted));
            }
            None => line = line.child(text("First balance").font(k.ty.ui).color(k.c.text_muted)),
        }
    }
    let label = match freshness.as_ref() {
        Some(f)
            if f.meaningful_date.is_none()
                && matches!(
                    f.status,
                    crate::model::freshness::BalanceOrigin::Carried | crate::model::freshness::BalanceOrigin::Kept
                ) =>
        {
            if a.is_liability() {
                format!("Owed in {} snapshot", on.short())
            } else {
                format!("Balance in {} snapshot", on.short())
            }
        }
        _ => {
            let shown_date = freshness.as_ref().and_then(|f| f.meaningful_date).unwrap_or(on);
            if a.is_liability() {
                format!("Owed on {}", shown_date.short())
            } else {
                format!("Balance on {}", shown_date.short())
            }
        }
    };
    let provenance = freshness.as_ref().map(|f| {
        row()
            .key("networth/account/freshness")
            .w_full()
            .gap(8.0)
            .items_start()
            .child(super::freshness_copy::dot(k, f.status).mt(4.0))
            .child(text(super::freshness_copy::provenance_line(f)).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0))
    });
    let stacked = width < 618.0;
    let left_w = if stacked { width } else { (width * 0.31).clamp(242.0, 366.0) };
    let gap = if width < 825.0 { 24.0 } else { 48.0 };
    let credit = a.is_liability() && balance.cents() < 0;
    let said = if credit { crate::ui::owed_words(balance, sym) } else { balance.format(sym) };
    let short = if sym.is_hidden() { crate::model::MASK.to_owned() } else if credit { format!("{} credit", balance.abs().format_compact(sym)) } else { balance.format_compact(sym) };
    let mut left = col().w(left_w)
        .child(text(label.clone()).font(theme::CARD_LABEL).color(k.c.text_muted))
        .child(headline_label(k, Some(balance), &said, &short, left_w, theme::HEADLINE.size)
            .key("networth/account/balance").label(format!("{label}: {said}")).mt(4.0))
        .children((!carried_zero).then(|| line.mt(4.0)))
        .children(provenance.map(|p| p.mt(4.0)))
        .child(rune::el().h(12.0).a11y_hidden())
        .children(super::credit::rows(s, k, a));
    let al = d.allocation(a.id);
    if al.holdings > 0 {
        let n = al.holdings;
        let part = |key: &str, label: &str, what: &str, amount: Money| {
            row().key(key.to_owned()).w_full().h(36.0).gap(12.0).items_center()
                .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
                .label(format!("{what}: {}", amount.format(sym)))
                .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_muted).grow(1.0))
                .child(MoneyText::new(amount, sym).compact_if_huge().style(theme::CARD_LABEL)
                    .build(k).shrink().truncate().min_w(0.0))
        };
        left = left.child(part("networth/account/in-holdings", "Holdings", &format!("In {n} holding{}", if n == 1 { "" } else { "s" }), al.allocated));
        left = if sym.is_hidden() {
            left.child(part("networth/account/unallocated", "Difference", "Difference", al.unallocated))
        } else if al.is_over() {
            left.child(part("networth/account/excess", "Over balance", "Over balance", al.over))
        } else {
            left.child(part("networth/account/unallocated", "Unallocated", "Unallocated", al.unallocated))
        };
    }
    let right = chart(s, k, a, &history, !stacked && width - left_w - gap < 430.0);
    let layout = if stacked {
        col().gap(12.0).child(left).child(right.w_full())
    } else {
        row().gap(gap).items_start().child(left).child(right.min_w(0.0).grow(1.0).w(0.0))
    };
    layout.key("networth/account/summary").w_full().pb(16.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
}

fn chart(s: &App, k: &Kit, a: &Account, all: &[(crate::model::Date, Money)], narrow: bool) -> El {
    if all.len() < 2 {
        return col().h(128.0).center().radius(k.radius.md).fill(theme::tint(k))
            .child(text("The chart starts with its second balance.").font(k.ty.ui).color(k.c.text_muted).wrap());
    }
    let history = s.networth.account_range.slice(all, |h| h.0);
    let dates: Vec<_> = history.iter().map(|h| h.0).collect();
    let title = plot::period(dates[0], dates[dates.len() - 1]);
    let pick = s.networth.account_range.picker(k, "networth/account/range", |s: &mut App, range| {
        s.networth.account_range = range;
        s.networth.account_hover = None;
    });
    let head = row().w_full().gap(8.0).items_center()
        .child(text(title.clone()).font(theme::TOOLBAR_SUBTITLE).color(k.c.text_muted).grow(1.0).shrink().min_w(0.0).truncate().single_line().help(title))
        .child(pick);
    let mut plot = Plot::new("networth/account/chart", s.money_fmt())
        .label(format!("{} over time", a.name))
        .labels(dates.iter().map(|d| d.short()))
        .line(a.name.clone(), history.iter().map(|(_, m)| *m).collect(), book_ink(k, s.book_color()));
    if a.is_liability() {
        // A debt in credit reads "$120 credit" under the pointer, as its headline does.
        plot = plot.owed();
    }
    let plot = plot
        .history()
        .x_labels(plot::dates(&dates, narrow))
        .height(160.0)
        .hovered(s.networth.account_hover)
        .on_hover(|s: &mut App, i| s.networth.account_hover = i)
        .build(k);
    col().gap(8.0).child(head).child(plot)
}
