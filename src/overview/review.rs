//! Monthly review (issue #26), a page over Overview: what a month came to, what is still open in
//! it, why net worth moved, and a note. `model::monthly_review` works all of it out; the buttons
//! are in `review_actions.rs`, the rows' words in `review_rows.rs`.
//!
//! Keys: `overview/review-link` on Overview, `overview/review/…` on the page, and `review/return`
//! on a screen the page opened.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Kit, Menu, MenuItem, TextArea};

use super::review_actions::{Opens, Row};
use super::review_rows;
use crate::app::App;
use crate::instant::switching;
use crate::model::monthly_review::{Ends, MAX_REVIEW_NOTE, MonthReview, Standing, Worth};
use crate::model::periods::range_words;
use crate::model::saved_change::ChangeBreakdown;
use crate::model::{Date, Money, MoneyFmt};
use crate::ui::graphics::split_bar;
use crate::ui::theme::{self, tabular};
use crate::ui::{Layout, MoneyText, Screen, TopBar, buttons, headline_label, icons};

pub(super) const LINK: &str = "overview/review-link";
pub(super) const NOTE: &str = "overview/review/note/text";
pub(super) const EDIT_NOTE: &str = "overview/review/note/edit";
/// The checklist stands beside the rest from here.
const TWO_COLUMNS: f32 = 760.0;

/// `Oct 1`, with the year when it isn't `year`.
pub(super) fn day(d: Date, year: i32) -> String {
    if d.year() == year { format!("{} {}", d.month_short(), d.day()) } else { d.short() }
}

/// `Oct 1 or Oct 31`: the days of `r`'s month that no balances stand for, each kept on one line.
fn without_balances(r: &MonthReview, missing: Ends, or: &str) -> String {
    let name = |d: Date| format!("{}\u{a0}{}", d.month_short(), d.day());
    let (first, last) = (r.period.from, r.period.from.last_of_month());
    match missing {
        Ends::Start => name(first),
        Ends::End => name(last),
        Ends::Both => format!("{} {or} {}", name(first), name(last)),
    }
}

/// Overview's one way in.
pub(super) fn link(k: &Kit) -> El {
    row().key("overview/review-row").w_full().justify_end()
        .child(buttons::link(k, LINK, "Monthly review".into(), |s: &mut App, tx: &mut Tx| s.open_review(tx)))
}

/// `‹ October review`, on a screen the page opened.
pub fn way_back(s: &App, k: &Kit, layout: Layout) -> El {
    let label = if layout.width < 900.0 { "Review".to_owned() } else { format!("{} review", s.review_month().month_long()) };
    buttons::back(k, &label, App::return_to_review).label("Back to the monthly review").key("review/return")
}

fn month_row(m: Date) -> String {
    format!("overview/review/month-{}-{:02}", m.year(), m.month())
}

fn month_picker(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let shown = s.review_month();
    let name = format!("{} {}", shown.month_long(), shown.year());
    let trigger = crate::expenses::period::trigger(k, &name, |s: &mut App, tx: &mut Tx| {
        s.overview.review.month_menu = !s.overview.review.month_menu;
        tx.scroll_center_in_instant("overview/review/month-scroll-area", month_row(s.review_month()));
    }).key("overview/review/month-button").label(format!("Month to review, {name}"));
    let open = s.overview.review.month_menu;
    let mut menu = Menu::new("overview/review/month").trigger(trigger).open(open).min_width(217.0).max_width(217.0)
        .focus_return("overview/review/month-button")
        .on_close(|s: &mut App| s.overview.review.month_menu = false);
    if open {
        let this = s.today.first_of_month();
        for m in s.data.review_months(s.today) {
            let so_far = if m == this { ", so far" } else { "" };
            menu = menu.item(MenuItem::new(format!("{} {}{so_far}", m.month_long(), m.year()))
                .key(month_row(m)).checked(m == shown)
                .on_select_tx(move |s: &mut App, tx: &mut Tx| s.show_review_month(m, tx)));
        }
    }
    menu.build(k, layer)
}

pub(super) fn view(s: &App, k: &Kit, layer: &mut Vec<El>, layout: Layout) -> Screen {
    crate::networth::update_dialog(s, k, layer);
    let (month, r) = (s.review_month(), s.month_review());
    let finished = s.data.reviewed_month(month).and_then(|m| m.finished);

    let back = buttons::back(k, "Overview", App::close_review).key("overview/review/back").ml(buttons::BACK_EDGE);
    let mut covers = range_words(r.period);
    if !r.over { covers.push_str(", so far"); }
    if let Some(on) = finished { covers = format!("Finished {}  \u{b7}  {covers}", on.short()); }
    let top = row().key("overview/review/top").w_full().gap(8.0).items_center()
        .child(back).child(el().grow(1.0))
        .child(text(covers).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().min_w(0.0));
    let mut bar = TopBar::new("Monthly review").context(month_picker(s, k, layer)).fixed_row(top);
    if finished.is_some() {
        bar = bar.action(buttons::secondary("Reopen review").on_press(|s: &mut App, _: &mut Tx| s.set_review_finished(false)).build(k).key("overview/review/finish"));
    } else if r.over {
        bar = bar.action(buttons::primary("Finish review").on_press(|s: &mut App, _: &mut Tx| s.set_review_finished(true)).build(k).key("overview/review/finish"));
    }

    let figures = figures(s, k, &r, layout);
    let checklist = review_rows::checklist(s, k, &r, month);
    let about = col().w_full().gap(layout.gap()).child(money_went(s, k, &r)).child(theme::divider(k)).child(why(s, k, &r));
    let note = note(s, k, month);
    let body = if layout.wide() {
        let third = ((layout.width - 2.0 * layout.gap()) / 3.0).floor();
        let rest = row().w_full().gap(layout.gap()).items_start()
            .child(about.grow(1.0).w(0.0)).children(note.map(|n| n.w(third)));
        vec![figures, theme::divider(k), layout.columns(checklist, third, rest)]
    } else if layout.width >= TWO_COLUMNS {
        let columns = row().w_full().gap(24.0).items_stretch()
            .child(checklist.grow(1.0).w(0.0)).child(el().w(1.0).fill(k.c.border_weak).a11y_hidden()).child(about.grow(1.0).w(0.0));
        [Some(figures), Some(theme::divider(k)), Some(columns), note].into_iter().flatten().collect()
    } else {
        [Some(figures), Some(theme::divider(k)), Some(checklist), Some(theme::divider(k)), Some(about), note].into_iter().flatten().collect()
    };
    bar.over(layout.page(k, "overview/review", layout.gap(), body))
}

/// A signed amount's colour: none while amounts are hidden, nor for nothing.
fn signed_ink(k: &Kit, m: Money, sym: MoneyFmt<'_>) -> rune::Color {
    if sym.is_hidden() || m.is_zero() { k.c.text_base } else if m.is_negative() { crate::ui::loss(k) } else { crate::ui::gain(k) }
}

/// Income, spent, kept and the change in net worth, each with what it covers under it.
fn figures(s: &App, k: &Kit, r: &MonthReview, layout: Layout) -> El {
    let sym = s.money_fmt();
    let compact = layout.width < 682.0;
    let pad = if compact { 12.0 } else { 24.0 };
    let width = (layout.width - 3.0 * (2.0 * pad + 1.0)) / 4.0;
    let size = if compact { 24.0 } else { layout.size(28.0, 40.0) };
    let cell = |name: &str, m: Option<Money>, signed: bool, ink: Option<rune::Color>, covers: String| {
        let words = m.map(|m| if signed { m.format_signed(sym) } else { m.format(sym) });
        let said = format!("{name}: {}. {covers}", words.as_deref().unwrap_or("not known"));
        let figure = match (m, words) {
            (Some(m), Some(words)) => headline_label(k, Some(m), &words, &(if signed { MoneyText::new(m, sym).change().compact().shown() } else { m.format_compact(sym) }), width, size).color(ink.unwrap_or(k.c.text_base)),
            _ => text("\u{2014}").font(theme::display(size)).color(k.c.text_muted),
        };
        col().grow(1.0).w(0.0).min_w(0.0).gap(4.0).label(said)
            .child(text(name.to_owned()).font(k.ty.ui_medium).color(k.c.text_muted).single_line().truncate())
            .child(row().h(layout.size(36.0, 52.0)).items_center().child(figure))
            .child(text(covers).font(k.ty.small).color(k.c.text_muted).wrap())
    };
    let f = &r.flow;
    let income = (f.receipts > 0).then_some(f.income);
    let entries = match f.receipts { 0 => "No income recorded".to_owned(), 1 => "1 entry".into(), n => format!("{n} entries") };
    let bills = if f.bills == 0 { "No bills logged".to_owned() } else { crate::model::book::plural(f.bills, "bill") };
    let kept = match (r.kept(), r.rate_tenths()) {
        (Some(_), Some(t)) => format!("{} of income{}", sym.mask_text(crate::model::income::rate_words(t)), if r.logged_only { ", logged bills only" } else { "" }),
        _ if f.receipts == 0 => "Needs income".into(),
        _ => "A loan payment is missing".into(),
    };
    let (change, dates) = match &r.worth {
        Worth::Between(change) => {
            let year = r.period.from.year();
            let mut dates = format!("{} to {}", day(change.from_date, year), day(change.to_date, year));
            if change.missing_balance_count > change.missing_between_balance_count { dates.push_str(", incomplete"); }
            (Some(change.change), dates)
        }
        Worth::Unknown { missing, .. } => (None, format!("No balances near {}", without_balances(r, *missing, "or"))),
    };
    let rule = || el().w(1.0).mx(pad).fill(k.c.border_weak).a11y_hidden();
    row().key("overview/review/figures").w_full().items_stretch()
        .child(cell("Income", income, false, None, entries)).child(rule())
        .child(cell("Spent", f.spent_shown(), false, None, bills)).child(rule())
        .child(cell("Kept", r.kept(), false, r.kept().map(|m| signed_ink(k, m, sym)), kept)).child(rule())
        .child(cell("Net worth change", change, true, change.map(|m| signed_ink(k, m, sym)), dates))
}

/// A heading with the link to the screen it comes from.
fn heading(k: &Kit, title: &str, to: Option<(Row, &str, Opens)>) -> El {
    row().w_full().min_h(24.0).gap(8.0).items_center()
        .child(text(title.to_owned()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").wrap().grow(1.0).w(0.0))
        .children(to.map(|(row, words, opens)| go(k, row, words, opens)))
}

pub(super) fn go(k: &Kit, row: Row, words: &str, opens: Opens) -> El {
    buttons::link(k, row.key(), words.to_owned(), switching(move |s: &mut App, tx: &mut Tx| s.open_from_review(row, opens, tx)))
}

fn amount_line(k: &Kit, dot: Option<rune::Color>, name: &str, amount: El, strong: bool) -> El {
    row().w_full().min_h(32.0).gap(8.0).items_center()
        .children(dot.map(|c| el().size(8.0, 8.0).radius(4.0).fill(c).a11y_hidden()))
        .child(text(name.to_owned()).font(if strong { k.ty.ui_medium } else { k.ty.ui }).color(k.c.text_base).wrap().grow(1.0).w(0.0))
        .child(amount)
}

fn lines(all: impl IntoIterator<Item = El>) -> El {
    col().w_full().children(all)
}

fn said(k: &Kit, words: impl Into<String>) -> El {
    text(words.into()).font(k.ty.ui).color(k.c.text_muted).wrap()
}

/// What of the month's income was spent and kept, or by how much the bills came to more.
fn money_went(s: &App, k: &Kit, r: &MonthReview) -> El {
    let sym = s.money_fmt();
    let head = heading(k, "Where your money went", Some((Row::CashFlow, "Cash flow", Opens::CashFlow(r.period))));
    let body = col().key("overview/review/money").w_full().gap(8.0).child(head);
    if r.flow.receipts == 0 && r.flow.bills == 0 {
        return body.child(said(k, format!("No income or bills recorded in {}.", r.period.from.month_long())));
    }
    let money = |m: Money| MoneyText::new(m, sym).style(k.ty.ui_medium).build(k);
    let (spent, green) = (theme::blue(k), crate::ui::gain(k));
    let Some(kept) = r.kept() else {
        let why = if r.flow.receipts == 0 { "No income is recorded, so Money can\u{2019}t say what was kept." } else { "A loan payment is missing, so Money can\u{2019}t say what was kept." };
        return body.child(amount_line(k, None, "Spent", money(r.flow.spent), false)).child(said(k, why));
    };
    if sym.is_hidden() {
        return body.child(crate::ui::privacy::neutral_bar(k, 12.0).my(4.0))
            .child(lines([amount_line(k, None, "Spent", money(r.flow.spent), false), amount_line(k, None, "Kept", money(kept), false)]));
    }
    // Bills over income: what income covered, then the rest.
    let short = kept.is_negative();
    let (first, second) = if short { (r.flow.income, kept.abs()) } else { (r.flow.spent, kept) };
    let whole = (first.to_units_f64().max(0.0) + second.to_units_f64()).max(f64::MIN_POSITIVE);
    let ink = if short { crate::ui::loss(k) } else { green };
    let parts: Vec<(f64, rune::Color)> = [(first, spent), (second, ink)].into_iter().filter(|(m, _)| m.is_positive()).map(|(m, c)| (m.to_units_f64() / whole, c)).collect();
    body.child(split_bar(&parts, 12.0).my(4.0))
        .child(lines([
            amount_line(k, Some(spent), "Spent", money(r.flow.spent), false),
            amount_line(k, Some(ink), if short { "Of that, more than income" } else { "Kept" }, money(second), false),
        ]))
}

/// What the change is made of, in words: only what Saved vs grew's two sums show.
fn because(b: &ChangeBreakdown) -> &'static str {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let sign = |m: Money| m.cmp(&Money::ZERO);
    match (sign(b.net_paid), sign(b.growth_total), sign(b.explained_total)) {
        (Equal, Equal, _) => "Deposits and payments came to zero, and so did growth and costs.",
        (Greater, Less, Equal) => "Deposits and payments added as much as growth and costs took away.",
        (Less, Greater, Equal) => "Growth after costs added as much as was taken out.",
        (_, Equal, _) => "All of it is what was paid in, less what was taken out.",
        (Equal, _, _) => "All of it is growth and costs.",
        (Greater, Greater, _) => "Deposits and payments added to it, and so did growth after costs.",
        (Less, Less, _) => "More was taken out than paid in, and growth and costs came to a loss too.",
        (Greater, Less, Less) => "Growth and costs took away more than deposits and payments added.",
        (Greater, Less, _) => "Deposits and payments added more than growth and costs took away.",
        (Less, Greater, Less) => "More was taken out than growth after costs added.",
        (Less, Greater, _) => "Growth after costs added more than was taken out.",
    }
}

/// In place of why net worth moved, when no two snapshots stand for the month's ends.
fn no_change(s: &App, k: &Kit, r: &MonthReview, missing: Ends, nearest: [Option<Date>; 2]) -> El {
    let month = r.period.from.month_long();
    let mut words = if r.over || missing == Ends::Start {
        format!("There are no balances near {}, so there is no change to show.", without_balances(r, missing, "or"))
    } else {
        format!("{month} isn\u{2019}t over. Its change shows once there are balances near {}.", without_balances(r, missing, "and"))
    };
    let nearest: Vec<String> = nearest.into_iter().flatten().map(Date::short).collect();
    if !nearest.is_empty() { words.push_str(&format!(" The nearest are from {}.", nearest.join(" and "))); }
    let opens = Opens::balances_for(s, r, missing);
    let update = s.data.active_accounts().next().is_some().then(|| {
        buttons::row_edit("Update balances").on_press(switching(move |s: &mut App, tx: &mut Tx| s.open_from_review(Row::Worth, opens, tx))).build(k).key(Row::Worth.key())
    });
    col().key("overview/review/no-change").w_full().gap(8.0).child(heading(k, "Net worth change", None)).child(said(k, words)).children(update.map(|b| row().child(b)))
}

fn why(s: &App, k: &Kit, r: &MonthReview) -> El {
    let sym = s.money_fmt();
    let month = r.period.from.month_long();
    let section = col().key("overview/review/why").w_full().gap(8.0);
    let b = match &r.worth {
        Worth::Between(change) => change,
        Worth::Unknown { missing, before, after } => return no_change(s, k, r, *missing, [*before, *after]),
    };
    let title = match b.change.cmp(&Money::ZERO) {
        _ if sym.is_hidden() => "Why net worth changed",
        std::cmp::Ordering::Less => "Why net worth fell",
        std::cmp::Ordering::Equal => "Why net worth didn\u{2019}t change",
        std::cmp::Ordering::Greater => "Why net worth rose",
    };
    let mut out = section.child(heading(k, title, Some((Row::Worth, "Breakdown", Opens::Breakdown(b.from, b.to)))));
    // (Missing only from a snapshot in between, an account is in the change, but not in what explains it.)
    let between = b.missing_between_balance_count;
    let without = |n: usize| if n == 1 { "1 account has".to_owned() } else { format!("{n} accounts have") };
    if b.missing_balance_count > between {
        out = out.child(said(k, format!("{} no balance on one of the two dates, so the change is incomplete.", without(b.missing_balance_count - between))).key("incomplete"));
    }
    if between > 0 {
        out = out.child(said(k, format!("{} no balance on a date between the two, so Money can\u{2019}t say why {} changed.", without(between), if between == 1 { "it" } else { "they" })).key("between"));
    }
    let known = b.explained_count > 0;
    let missing = b.missing_entry_count;
    if missing > 0 {
        let which = if known { format!("Money in and out isn\u{2019}t entered for {}.", crate::model::book::plural(missing, "account")) }
            else { "Money in and out isn\u{2019}t entered for these dates, so Money can\u{2019}t say why.".to_owned() };
        out = out.child(said(k, which).key("not-entered"));
    } else if known && b.unexplained_count == 0 && !sym.is_hidden() {
        out = out.child(said(k, because(b)).key("because"));
    }
    let change = |m: Money, strong: bool| MoneyText::new(m, sym).change().style(if strong { k.ty.ui_medium } else { k.ty.ui }).build(k);
    let mut sums = Vec::new();
    if known {
        sums.push(amount_line(k, None, "Net deposits and payments", change(b.net_paid, false), false));
        sums.push(amount_line(k, None, "Growth and costs", change(b.growth_total, false), false));
    }
    if known && b.unexplained_count > 0 {
        sums.push(amount_line(k, None, "Not explained", change(b.unexplained_total, false), false));
    }
    sums.push(theme::divider(k));
    sums.push(amount_line(k, None, "Net change", change(b.change, true), true));
    out = out.child(lines(sums).key("sums"));
    if r.kept().is_some() {
        let year = r.period.from.year();
        out = out.child(text(format!("Kept is {month}\u{2019}s income less its bills. Net worth compares the balances on {} and {}, so the two can differ.", day(b.from_date, year), day(b.to_date, year))).font(k.ty.small).color(k.c.text_muted).wrap().key("kept"));
    }
    out
}

/// The note, or the field it is written in. Nothing in a book that can't be changed and has none.
fn note(s: &App, k: &Kit, month: Date) -> Option<El> {
    let kept = s.data.reviewed_month(month).map_or("", |r| r.note.as_str());
    let title = format!("{} note", month.month_long());
    let head = |end: Option<El>| row().w_full().min_h(24.0).gap(8.0).items_center()
        .child(text(title.clone()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0).w(0.0))
        .children(end);
    let card = col().key("overview/review/note").w_full().gap(8.0).padding(16.0).radius(k.radius.lg).fill(theme::tint(k));
    if let Some(n) = s.overview.review.note.as_ref().filter(|n| n.month == month) {
        let done = buttons::section_action("Done").on_press(App::close_review_note).build(k).key("overview/review/note/done");
        let field = TextArea::new(&n.edit).label(title.clone()).placeholder("Anything worth remembering about this month")
            .width(None).auto_grow(3, 12).return_inserts_newline(true).max_len(MAX_REVIEW_NOTE)
            .on_edit(|s: &mut App| {
                let month = s.review_month();
                &mut s.overview.review.note.get_or_insert_with(|| super::review_actions::NoteDraft { month, edit: Default::default() }).edit
            })
            .build(k).key(NOTE);
        let count = n.edit.text.chars().count();
        return Some(card.child(head(Some(done))).child(field)
            .child(text(format!("Kept in this book as you leave it. {count} of {MAX_REVIEW_NOTE} characters.")).font(tabular(k.ty.small)).color(k.c.text_muted).wrap()));
    }
    if s.read_only() && kept.is_empty() {
        return None;
    }
    let words = if kept.is_empty() { "Add note" } else { "Edit note" };
    let edit = (!s.read_only()).then(|| buttons::link(k, EDIT_NOTE, words.into(), |s: &mut App, tx: &mut Tx| s.open_review_note(tx)));
    let body = if kept.is_empty() { said(k, "Anything worth remembering about this month.") } else { text(kept.to_owned()).font(k.ty.ui).color(k.c.text_base).wrap_anywhere() };
    Some(card.child(head(edit)).child(body))
}

/// The mark at the start of a row: a tick only for what the records settle.
pub(super) fn mark(k: &Kit, standing: Standing, glyph: &'static rune::Icon) -> El {
    let (fill, ink, icon) = match standing {
        Standing::Settled => (crate::ui::gain(k).alpha(0.12), crate::ui::gain(k), &icons::CHECK),
        Standing::Open => (k.c.warning.bg, k.c.warning.fg, glyph),
        Standing::Look => (rune::Color::TRANSPARENT, k.c.icon_muted, glyph),
    };
    row().size(32.0, 32.0).center().radius(16.0).fill(fill).border(if standing == Standing::Settled { 0.0 } else { 1.0 }, if standing == Standing::Open { k.c.warning.border } else { k.c.border_weak })
        .a11y_hidden().child(rune::icon(icon, 16.0).color(ink))
}
