//! An account's own page, one level below Net worth: its balance and how it moved, its
//! balance over time, and (for an asset) what it holds (`holdings.rs`).
//!
//! Keys: `networth/account/back`, `…/edit`, `…/add-holding`, `…/summary`, `…/balance`,
//! `…/in-holdings`, `…/unallocated`, `…/chart`.

use rune::{El, Tx, col, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::holdings::Allocation;
use crate::model::{Account, Money};
use crate::ui::plot::{Plot, every_nth};
use crate::ui::theme::{CARD_LABEL, book_ink};
use crate::ui::{ChangeText, MoneyText, Screen, TopBar, buttons, card, icons, page, percent};

impl App {
    /// Opens an account's page on Net worth.
    pub fn open_account(&mut self, id: crate::model::AccountId) {
        if self.data.account(id).is_some() {
            self.networth.account = Some(id);
            self.networth.account_hover = None;
        }
    }

    /// Back to the accounts table.
    pub fn close_account(&mut self) {
        self.networth.account = None;
    }
}

pub fn view(s: &App, cx: &mut rune::Cx<App>, k: &Kit, a: &Account) -> Screen {
    let id = a.id;
    let mut words = Vec::new();
    words.extend(a.place().map(str::to_owned));
    words.push(a.category.label().to_owned());
    if a.archived {
        words.push("archived".to_owned());
    }
    let back = buttons::section_action("Net worth")
        .icon(&icons::CHEVRON_LEFT)
        .help("Back to all accounts")
        .on_press(|s: &mut App, _: &mut Tx| s.close_account())
        .build(k)
        .key("networth/account/back");
    let edit = buttons::secondary("Edit account\u{2026}")
        .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_account(id))
        .build(k)
        .key("networth/account/edit");
    let mut bar = TopBar::new(a.name.clone()).subtitle(words.join(" \u{b7} ")).scope(back);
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
    let mut sections: Vec<El> = crate::prices::banner(s, k).into_iter().collect();
    sections.push(summary(s, k, a, width < 700.0));
    if holds {
        sections.push(super::holdings::view(s, k, a, width));
    }
    bar.over(page(k, "networth-account", sections))
}

/// The balance and its change, how much of it is in holdings, and its history.
fn summary(s: &App, k: &Kit, a: &Account, narrow: bool) -> El {
    let (d, sym) = (&s.data, s.symbol());
    let history = d.balance_history(a.id);
    let Some((on, balance)) = history.last().copied() else {
        let none = col()
            .gap(6.0)
            .child(text("No balance recorded yet").font(CARD_LABEL).color(k.c.text_base))
            .child(text("Record it with Update balances; this page then shows how it moves.").font(k.ty.ui).color(k.c.text_muted).wrap());
        return card(k).key("networth/account/summary").px(24.0).py(18.0).child(none);
    };
    let mut line = row().gap(8.0).items_center().min_h(22.0);
    match history.len().checked_sub(2).and_then(|i| history.get(i)) {
        Some((before, was)) => {
            let mut change = ChangeText::new(balance - *was, was.change_ratio(balance), sym);
            if a.is_liability() {
                change = change.good_when_down();
            }
            let since = if before.year() == on.year() { format!("{} {}", before.month_short(), before.day()) } else { before.short() };
            line = line.child(change.build(k)).child(text(format!("since {since}")).font(k.ty.ui).color(k.c.text_muted));
        }
        None => line = line.child(text("First balance").font(k.ty.ui).color(k.c.text_muted)),
    }
    let label = if a.is_liability() { format!("Owed on {}", on.short()) } else { format!("Balance on {}", on.short()) };
    let mut left = col()
        .grow(0.8)
        .w(0.0)
        .max_w(320.0)
        .min_w(220.0)
        .gap(4.0)
        .child(text(label.clone()).font(CARD_LABEL).color(k.c.text_muted))
        .child({
            // A debt below zero (a card paid over) is a credit, not a loss.
            let figure = MoneyText::new(balance, sym).whole().compact_if_huge().style(super::summary::FIGURE).align_start();
            let said = if a.is_liability() { crate::ui::owed_words(balance, sym) } else { balance.format(sym) };
            if a.is_liability() { figure.owed() } else { figure }.build(k).key("networth/account/balance").label(format!("{label}: {said}"))
        })
        .child(line.mb(8.0));
    let al = d.allocation(a.id);
    if al.holdings > 0 {
        let n = al.holdings;
        left = left
            .child(part(k, sym, &al, (format!("In {n} holding{}", if n == 1 { "" } else { "s" }), al.allocated), "networth/account/in-holdings"))
            .child(part(k, sym, &al, ("Unallocated".to_owned(), al.unallocated), "networth/account/unallocated").border_sides([1.0, 0.0, 1.0, 0.0], k.c.border_weak));
    }
    let right = col().grow(1.0).w(0.0).min_w(0.0).gap(4.0).child(chart(s, k, a, &history, narrow));
    card(k).key("networth/account/summary").px(24.0).py(14.0).child(row().w_full().gap(if narrow { 20.0 } else { 32.0 }).items_start().child(left).child(right))
}

/// "In 4 holdings  $30,672  98.3%".
fn part(k: &Kit, sym: &str, al: &Allocation, (label, amount): (String, Money), key: &str) -> El {
    // Over-allocated: the holdings' share is of the balance (over 100%, in amber).
    let over = al.is_over() && label != "Unallocated";
    let share = if al.is_over() && !over {
        "\u{2014}".to_owned()
    } else if over && al.balance.is_positive() {
        percent(amount.to_units_f64() / al.balance.to_units_f64())
    } else {
        percent(al.share(amount))
    };
    row()
        .key(key.to_owned())
        .w_full()
        .py(6.0)
        .gap(12.0)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
        .label(format!("{label}: {}", amount.format(sym)))
        .child(text(label).font(k.ty.ui).color(k.c.text_muted).grow(1.0).w(0.0).min_w(78.0))
        .child(MoneyText::new(amount, sym).whole().compact_if_huge().build(k))
        .child(text(share).font(crate::ui::theme::tabular(k.ty.ui)).color(if over { k.c.warning.fg } else { k.c.text_muted }).w(58.0).align(rune::Align::End))
}

fn chart(s: &App, k: &Kit, a: &Account, history: &[(crate::model::Date, Money)], narrow: bool) -> El {
    let n = history.len();
    let title = match history.first() {
        Some((first, _)) if n > 1 => format!("{} since {} \u{b7} {n} snapshots", a.name, first.month_year()),
        _ => "1 snapshot".to_owned(),
    };
    let head = text(title).font(CARD_LABEL).color(k.c.text_base).single_line().truncate();
    if n < 2 {
        let wait = col().w_full().h(118.0).center().child(text("The chart starts with its second balance.").font(k.ty.ui).color(k.c.text_muted));
        return col().w_full().gap(4.0).child(head).child(wait);
    }
    let labels: Vec<String> = history.iter().map(|(d, _)| d.month_year()).collect();
    let shown: Vec<(usize, String)> = every_nth(n, if narrow { 2 } else { 4 }).map(|i| (i, labels[i].clone())).collect();
    let mut plot = Plot::new("networth/account/chart", s.symbol())
        .label(format!("{} over time", a.name))
        .labels(labels)
        .line(a.name.clone(), history.iter().map(|(_, m)| *m).collect(), book_ink(k, s.book_color()));
    if a.is_liability() {
        // A debt in credit reads "$120 credit" under the pointer, as its headline does.
        plot = plot.owed();
    }
    let plot = plot
        .end_dot()
        .x_labels(shown)
        .height(118.0)
        .hovered(s.networth.account_hover)
        .on_hover(|s: &mut App, i| s.networth.account_hover = i)
        .build(k);
    col().w_full().gap(4.0).child(head).child(plot)
}
