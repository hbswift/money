//! The chosen suggestion's card (issue #38): the bill, how far it is from the usual, the bills it
//! was compared with, and what can be done about it.

use rune::{El, Span, Tx, col, row, text};
use rune_kit::Kit;

use super::subscriptions::short_money;
use super::summary::{bill_category_summary, category_label};
use super::unusual_actions::Page;
use super::unusual_chart::chart;
use crate::app::App;
use crate::instant::switching;
use crate::model::BillId;
use crate::model::book::count_word;
use crate::model::unusual::{Finding, Reason};
use crate::ui::{Layout, MoneyText, buttons, headline_label, icons, theme};

/// What makes it stand out (drawn strong), and the rest of the sentence.
fn sentence(s: &App, f: &Finding) -> (String, String) {
    let sym = s.money_fmt();
    let money = |m| MoneyText::new(m, sym).compact_if_huge().shown();
    let n = count_word(f.past.len()).to_lowercase();
    let than = match f.reason {
        Reason::Payee => format!("the median of your last {n} bills here."),
        Reason::Category(c) => format!("the median of your last {n} {} bills.", category_label(&s.data, c)),
        Reason::Recurring { every } => {
            let often = match every { 1 => "each month".to_owned(), 12 => "each year".to_owned(), n => format!("every {n} months") };
            format!("the {} it charged {often} before.", money(f.usual))
        }
        Reason::Twice => {
            let count = count_word(f.bills.len());
            let all = f.bills.iter().filter_map(|b| s.data.bill(*b)).map(|b| b.amount).sum();
            return if s.hide_amounts { (format!("{count} charges"), " of the same amount.".into()) } else { (format!("{count} charges of {}", money(f.amount)), format!(", {} together.", money(all))) };
        }
    };
    if s.hide_amounts { (String::new(), format!("Compared with {than}")) } else { (format!("{} more", money(f.extra())), format!(" than {than}")) }
}

pub(super) fn card(s: &App, k: &Kit, f: &Finding, width: f32, layout: Layout) -> El {
    let bill = f.bill();
    let name = s.unusual_name(f);
    let sym = s.money_fmt();
    let inner = width - 2.0 * theme::INSET_PAD;
    let note = |words: String| text(words).font(k.ty.ui).color(k.c.text_muted).wrap();
    let size = layout.size(40.0, 48.0);
    let (strong, rest) = sentence(s, f);
    let bold = Span::new(0, strong.len()).weight(650.0).color(k.c.text_base);
    let mut card = col().key("expenses/unusual/card").role("region").label(format!("Details of {name}"))
        .padding(theme::INSET_PAD).gap(16.0).radius(k.radius.lg).fill(theme::tint(k))
        .child(col().w_full().gap(4.0)
            .child(row().w_full().gap(12.0).items_center()
                .child(text(name.clone()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").single_line().truncate().grow(1.0).w(0.0).min_w(0.0).help_when_truncated(name.clone()))
                .child(text(f.date.short()).font(k.ty.ui).color(k.c.text_muted).single_line()))
            .child(row().w_full().h(layout.size(48.0, 56.0)).items_center()
                .child(headline_label(k, Some(f.amount), &f.amount.format(sym), &f.amount.format_compact(sym), inner, size)))
            .child(rune::rich(format!("{strong}{rest}"), vec![bold]).font(k.ty.ui).color(k.c.text_muted).wrap()));
    match f.reason {
        Reason::Payee => {}
        Reason::Category(_) => {
            let payee = s.data.bill(bill).map(|b| b.payee.trim().to_owned()).filter(|p| !p.is_empty());
            card = card.child(note(payee.map_or_else(|| "It has no payee, so it is compared with its category.".into(), |p| format!("{p} has too few earlier bills to compare with, so its category is used."))).key("expenses/unusual/note"));
        }
        Reason::Recurring { .. } if s.is_on_subscriptions(bill) => {
            card = card.child(col().key("expenses/unusual/note").w_full().gap(4.0)
                .child(note("This payee charges on a steady date. Subscriptions shows what its price does.".into()))
                .child(row().child(buttons::link(k, "expenses/unusual/subscription", "Open Subscriptions".into(), switching(move |s: &mut App, tx: &mut Tx| s.show_unusual_subscription(bill, tx))))));
        }
        Reason::Recurring { .. } => {}
        Reason::Twice => card = card.child(twins(s, k, f)),
    }
    if !f.past.is_empty() {
        let (title, line) = match f.reason {
            Reason::Category(c) => (format!("Recent {} bills", category_label(&s.data, c)), Some(("Median", f.usual))),
            Reason::Payee => ("Recent bills".to_owned(), Some(("Median", f.usual))),
            Reason::Recurring { .. } => ("Recent charges".to_owned(), Some(("Before", f.usual))),
            Reason::Twice => ("Recent bills".to_owned(), None),
        };
        let usual = line.map(|(what, m)| text(format!("{what} {}", if m.abs().cents() >= 1_000_000_000_000 { m.format_compact(sym) } else { short_money(s, m) }))
            .font(theme::tabular(k.ty.ui)).color(k.c.text_muted).single_line());
        card = card.child(col().key("expenses/unusual/recent").w_full().gap(8.0)
            .child(row().w_full().gap(12.0).items_center()
                .child(text(title.clone()).font(k.ty.body_medium).color(k.c.text_base).role("heading").single_line().truncate().grow(1.0).w(0.0).min_w(0.0))
                .children(usual))
            .child(chart(s, k, f, &title, line.map(|l| l.1), inner, layout.size(124.0, 260.0))));
    }
    card.child(theme::divider(k)).child(actions(s, k, f, &name))
}

/// The bills of a possible duplicate, each with its own Edit bill.
fn twins(s: &App, k: &Kit, f: &Finding) -> El {
    let chosen = f.bill();
    let mut list = col().key("expenses/unusual/twins").w_full().role("list").label("The charges");
    for (i, b) in f.bills.iter().filter_map(|id| s.data.bill(*id)).enumerate() {
        let id = b.id;
        let about = [bill_category_summary(&s.data, b), b.note.clone()].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join("  \u{b7}  ");
        list = list.child(theme::row_rule(k, row().w_full().h(40.0).gap(12.0).items_center().role("listitem")
            .child(text(b.date.short()).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line())
            .child(text(about.clone()).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().help_when_truncated(about).grow(1.0).w(0.0).min_w(0.0))
            .child(MoneyText::new(b.amount, s.money_fmt()).compact_if_huge().style(k.ty.ui_medium).build(k))
            .child(buttons::row_edit("Edit bill").on_press(move |s: &mut App, tx: &mut Tx| edit(s, chosen, id, tx)).build(k)
                .label(format!("Edit bill {} of {}", i + 1, f.bills.len())).key(format!("expenses/unusual/edit-{id}"))), false));
    }
    let extra = (!s.read_only()).then(|| text("If one of them is extra, it can be deleted in Spending\u{2019}s bill list.").font(k.ty.small).color(k.c.text_muted).wrap());
    col().key("expenses/unusual/pair").w_full().gap(8.0).child(list).children(extra)
}

/// Opens the usual form, keeping this card for when it closes.
fn edit(s: &mut App, chosen: BillId, id: BillId, tx: &mut Tx) {
    s.expenses.unusual.chosen = Some(chosen);
    s.open_edit_bill_focused(id, tx);
}

fn actions(s: &App, k: &Kit, f: &Finding, name: &str) -> El {
    let bill = f.bill();
    let edit_bill = (f.reason != Reason::Twice).then(|| {
        buttons::secondary("Edit bill").on_press(move |s: &mut App, tx: &mut Tx| edit(s, bill, bill, tx)).build(k).key("expenses/unusual/edit")
    });
    let line = row().key("expenses/unusual/actions").w_full().gaps(8.0, 8.0).items_center().flex_wrap().children(edit_bill).child(rune::el().grow(1.0));
    if s.expenses.unusual.page == Page::Reviewed {
        return line.child(buttons::secondary("Review again").on_press(move |s: &mut App, tx: &mut Tx| s.review_unusual_again(bill, tx)).build(k).key("expenses/unusual/again"));
    }
    let has_payee = s.data.bill(bill).is_some_and(|b| !b.payee.trim().is_empty());
    let hide = has_payee.then(|| {
        buttons::secondary("Hide for this payee").on_press(move |s: &mut App, tx: &mut Tx| s.hide_unusual_payee(bill, tx)).build(k)
            .label(format!("Hide for this payee, {name}")).key("expenses/unusual/hide")
    });
    line.children(hide).child(buttons::primary("Looks right").icon(&icons::CHECK).on_press(move |s: &mut App, tx: &mut Tx| s.unusual_looks_right(bill, tx)).build(k).key("expenses/unusual/right"))
}
