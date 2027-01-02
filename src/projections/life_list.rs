//! Life events' list: each event's number, month, name, what it does in words, amount and
//! switch. Pressing an event opens it in the form.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Kit, Switch};

use super::life::included;
use crate::app::App;
use crate::model::life_events::{Flow, LifeEvent, Standing, When, YearMonth};
use crate::model::{Date, MINUS, Money, MoneyFmt};
use crate::ui::plot::event_ink;
use crate::ui::theme::{self, tabular};
use crate::ui::{badges, icons};

/// `May 2028`. A hand-edited month that isn't one is written as it is.
fn month_words((year, month): YearMonth) -> String {
    Date::new(year, month, 1).map_or_else(|| format!("{year}-{month}"), |d| d.month_year())
}

/// `One`, `Two`, up to `Twelve`, then the figure: a count that starts a sentence.
fn count_word(n: usize) -> String {
    ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve"]
        .get(n).map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

/// `One withdrawal from High-Yield Savings`, `Extra deposits into Brokerage`, `Six extra
/// payments on Auto Loan, through Dec 2031`.
pub(super) fn event_words(e: &LifeEvent, account: &str, debt: bool) -> String {
    let (one, many, to) = match (debt, e.flow) {
        (false, Flow::Withdrawal) => ("withdrawal", "withdrawals", "from"),
        (false, Flow::Deposit) => ("deposit", "deposits", "into"),
        (true, Flow::Withdrawal) => ("amount borrowed", "amounts borrowed", "on"),
        (true, Flow::Deposit) => ("extra payment", "extra payments", "on"),
    };
    match e.when {
        When::Once(_) => format!("One {one} {to} {account}"),
        When::From(_) => match (debt, e.flow) {
            (false, Flow::Withdrawal) => format!("Monthly withdrawals from {account}"),
            (false, Flow::Deposit) => format!("Extra deposits into {account}"),
            (true, Flow::Withdrawal) => format!("More borrowed on {account} each month"),
            (true, Flow::Deposit) => format!("Extra payments on {account}"),
        },
        When::Between { first, last } => {
            let n = (i64::from(last.0) * 12 + i64::from(last.1) - i64::from(first.0) * 12 - i64::from(first.1) + 1).max(0) as usize;
            format!("{} {} {to} {account}, through {}", count_word(n), if n == 1 { one } else { many }, month_words(last))
        }
    }
}

/// `−$20,000`, `+$500 / mo`: whole units unless there are cents to show.
pub(super) fn amount_words(e: &LifeEvent, sym: MoneyFmt<'_>) -> String {
    let each = if matches!(e.when, When::Once(_)) { "" } else { " / mo" };
    if sym.is_hidden() {
        return format!("{}{each}", crate::model::MASK);
    }
    let amount = e.amount.abs();
    let amount = if amount >= Money::from_units(1_000_000_000) { amount.format_compact(sym) } else if amount.cents() % 100 == 0 { amount.format_whole(sym) } else { amount.format(sym) };
    let sign = if e.flow == Flow::Deposit { "+".to_owned() } else { MINUS.to_string() };
    format!("{sign}{amount}{each}")
}

/// Why an event, or some of its months, isn't in the projection, or what to know about it.
fn note(s: &App, e: &LifeEvent, standing: Standing, snapshot: Date) -> Option<String> {
    let end = snapshot.add_months(s.projections.horizon as i32 * 12).month_year();
    let name = s.data.account(e.account).map_or("", |a| a.name.as_str());
    let said = match standing {
        Standing::Before => format!("Not counted. The projection starts from your balances on {}.", snapshot.short()),
        Standing::After => format!("Not counted. It starts after {end}, where this projection ends."),
        Standing::Archived => format!("Not counted. {name} is archived. Choose another account."),
        Standing::Deleted => "Not counted. Its account was deleted. Choose another account.".to_owned(),
        Standing::Unusable => "Not counted. Its months or its amount can\u{2019}t be used. Open it to fix them.".to_owned(),
        Standing::Counts { started, cut, .. } => {
            // True of an event that is off too, so the row stays as tall when it is switched.
            let from = started.then(|| format!("The months before {} are in your balances on {}.", snapshot.add_months(1).month_year(), snapshot.short()));
            let to = cut.then(|| format!("The months after {end} are past the end of this projection."));
            let blank = s.data.latest_snapshot().is_some_and(|x| x.balance(e.account).is_none()).then(|| format!("{name} has no balance on {}, so it starts empty.", snapshot.short()));
            let all: Vec<String> = [from, to, blank].into_iter().flatten().collect();
            if all.is_empty() { return None }
            all.join(" ")
        }
    };
    Some(said)
}

fn event_row(s: &App, k: &Kit, number: usize, e: &LifeEvent, snapshot: Date) -> El {
    let id = e.id;
    let account = s.data.account(e.account);
    let counts = included(s, e);
    let ink = if counts { event_ink(k, number) } else { k.c.icon_muted };
    let name = account.map_or_else(|| "a deleted account".to_owned(), |a| a.name.clone());
    let words = event_words(e, &name, account.is_some_and(|a| a.is_liability()));
    let glyph = account.map_or_else(
        || rune::icon(&icons::CALENDAR, 16.0).color(ink).a11y_hidden(),
        |a| badges::Mark(badges::account(k, a.category, &a.name).0, ink).glyph(16.0),
    );
    let tile = row().size(32.0, 32.0).center().radius(8.0).fill(ink.alpha(if k.dark { 0.14 } else { 0.08 })).child(glyph);
    let when = row().w(104.0).gap(8.0).items_center()
        .child(text(number.to_string()).font(tabular(k.ty.ui_medium)).color(if counts { ink } else { k.c.text_muted }).single_line())
        .child(text(month_words(e.when.first())).font(tabular(k.ty.ui)).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0));
    let standing = s.data.life_event_standing(e, s.projections.horizon);
    let said = standing.and_then(|st| note(s, e, st, snapshot));
    let note_ink = if standing.is_some_and(Standing::counts) { k.c.text_muted } else { k.c.warning.fg };
    let what = col().grow(1.0).w(0.0).min_w(0.0).gap(4.0)
        .child(text(e.name.clone()).font(k.ty.ui_medium).color(if counts { k.c.text_base } else { k.c.text_muted }).single_line().truncate().help_when_truncated(e.name.clone()))
        .child(text(words).font(k.ty.small).color(k.c.text_muted).wrap())
        .children(said.map(|n| text(n).font(k.ty.small).color(note_ink).wrap()));
    let amount = text(amount_words(e, s.money_fmt())).font(tabular(k.ty.ui_medium)).color(if counts { k.c.text_base } else { k.c.text_muted })
        .single_line().shrink_by(0.0);
    let open = crate::ui::describe_row(row().key(format!("projections/life/event-{id}")).grow(1.0).w(0.0).min_w(0.0).min_h(64.0).py(8.0).gap(12.0).items_center().radius(k.radius.md)
        .role("button").label(format!("Edit event {number}, {}", e.name)).focusable(true).press_on_return()
        .cursor(rune::Cursor::Pointer).hover_fill(k.c.hover)
        .on_press(move |s: &mut App, _: &mut Tx| s.open_event_form(Some(id)))
        .child(tile).child(when).child(what).child(amount));
    let on = e.on;
    let switch = Switch::new(on).label(format!("Include event {number}, {}", e.name)).hide_label().disabled(crate::ui::edits::locked())
        .on_toggle_tx(move |s: &mut App, tx: &mut Tx| {
            s.switch_event(id, !on);
            tx.instant();
        })
        .build(k).key(format!("projections/life/switch-{id}"));
    row().w_full().gap(12.0).items_center().child(k.focus_ring(open, 2.0, 0.0)).child(switch)
}

pub fn build(s: &App, k: &Kit, snapshot: Date) -> El {
    let events = s.data.life_events_in_order();
    let counted = events.iter().filter(|e| included(s, e)).count();
    let head = row().w_full().pb(4.0).items_center()
        .child(text("Life events").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(text(format!("{counted} of {} included", events.len())).key("projections/life/included").font(k.ty.small).color(k.c.text_muted));
    let n = events.len();
    let rows = events.into_iter().enumerate().map(|(i, e)| {
        theme::row_rule(k, el().key(format!("event-row-{}", e.id)).w_full().child(event_row(s, k, i + 1, e, snapshot)), i + 1 == n)
    });
    col().key("projections/life/list").w_full().child(head).children(rows)
}
