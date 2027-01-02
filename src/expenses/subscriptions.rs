//! Recurring bills › Subscriptions (issue #36): the month's figure and what went up, the
//! charges with the chosen one's price history beside them, and what else may be one.
//!
//! The report is `model::subscription_report`; the card is `subscription_detail.rs`, the
//! dialogs `subscription_dialogs.rs`, the buttons' work `subscription_actions.rs`.

use rune::{Cx, El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, SegmentedControl, Select, SelectOption};

use super::recurring::date_words;
use super::subscription_actions::{Listed, Page, Said};
use super::subscription_detail::detail;
use super::summary::category_label;
use crate::app::App;
use crate::instant::PickNow;
use crate::model::book::plural;
use crate::model::reminders::{every_choice, every_words};
use crate::model::subscription_report::{Entry, Report, Track, per_month, per_year};
use crate::model::subscriptions::{Phase, Stage};
use crate::model::Money;
use crate::ui::layout::{text_width, tracks, widest_figure};
use crate::ui::{Banner, EmptyState, Layout, MoneyText, Screen, TopBar, badges, buttons, edits, headline_label, icons, page_gapped, theme};

/// Reminders / Subscriptions, in the view row's scope place.
pub fn switch(s: &App, k: &Kit) -> El {
    let labels = ["Reminders", "Subscriptions"];
    SegmentedControl::new(&labels, Some(usize::from(s.expenses.subscriptions.page == Page::Subscriptions)))
        .label("Recurring bills")
        .width(Some(theme::segments_width(k, &labels)))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.set_recurring_page(if i == 1 { Page::Subscriptions } else { Page::Reminders }))
        .build(&theme::segments(k))
        .key("expenses/recurring-page")
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>, add: El, view_row: El) -> Screen {
    let report = s.subscriptions();
    super::subscription_dialogs::dialogs(s, k, layer, &report, cx.window_size().1);
    let layout = Layout::new(s, cx);
    let header = TopBar::new("Expenses").action(add).fixed_row(view_row);
    let (listed, list) = s.expenses.subscriptions.shown(&report);
    let mut sections: Vec<El> = s.expenses.subscriptions.said.iter().map(|said| said_line(k, said)).collect();
    sections.extend(s.expenses.status.as_ref().filter(|st| !st.skipped).map(|st| super::recurring::status_line(k, st)));
    sections.extend(still_charging(s, k, &report));
    if list.is_empty() && report.possible.is_empty() {
        sections.push(empty(s, k, &report));
        return header.over(page_gapped(k, layout, "expenses", layout.gap(), sections));
    }
    let width = layout.width;
    if list.is_empty() {
        let picker = list_picker(s, k, layer, &report, listed);
        sections.push(possible(s, k, &report, width, Some(picker)));
        return header.over(page_gapped(k, layout, "expenses", layout.gap(), sections));
    }
    let beside = width >= 833.0;
    let gap = if beside { theme::SECTION_GAP.max(layout.gap()) } else { 16.0 };
    let side = if beside { ((width - gap) * 0.37).round() } else { width };
    let main = if beside { width - gap - side } else { width };
    let table = table(s, k, layer, &report, (listed, list), main, beside);
    let card = s.expenses.subscriptions.selected(&report).map(|e| detail(s, k, e, side, layout));
    let more = (!report.possible.is_empty() && listed == Listed::Active).then(|| possible(s, k, &report, if layout.wide() { main } else { width }, None));
    let head = headline(s, k, &report, main, layout);
    let prices = (!report.current.is_empty()).then(|| prices(s, k, &report));
    let pair = |a: El, b: Option<El>| row().w_full().gap(gap).items_start().child(a.w(main)).children(b.map(|b| b.w(side)));
    if layout.wide() {
        let left = col().gap(layout.gap()).child(head).child(table).children(more);
        sections.push(pair(left, Some(col().gap(layout.gap()).children(prices).children(card))));
        return header.over(layout.page(k, "expenses", layout.gap(), sections));
    }
    if beside {
        sections.push(pair(head, prices));
        sections.push(pair(table, card));
    } else {
        sections.push(head);
        sections.extend(prices);
        sections.push(table);
        sections.extend(card);
    }
    sections.extend(more);
    header.over(page_gapped(k, layout, "expenses", if beside { layout.gap() } else { 16.0 }, sections))
}

fn said_line(k: &Kit, said: &Said) -> El {
    let mut line = row().key("expenses/subscriptions/said").w_full().gap(8.0).items_center().role("status")
        .child(text(said.words.clone()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0));
    if said.undo.is_some() {
        line = line.child(buttons::section_action("Undo").on_press(|s: &mut App, _: &mut Tx| s.undo_settled_suggestion()).build(k).key("expenses/subscriptions/undo"));
    }
    line.child(buttons::section_action("Dismiss").on_press(|s: &mut App, _: &mut Tx| s.expenses.subscriptions.said = None).build(k).key("expenses/subscriptions/said-dismiss"))
}

/// `A`, `A and B`, `A, B and 2 others`.
fn names(all: &[&Entry]) -> String {
    let name = |e: &Entry| e.track.payee.clone();
    match all {
        [] => String::new(),
        [a] => name(a),
        [a, b] => format!("{} and {}", name(a), name(b)),
        [a, b, rest @ ..] => format!("{}, {} and {}", name(a), name(b), plural(rest.len(), "other")),
    }
}

/// What makes `e` look as if it is still charging.
pub(super) fn unexpected_words(s: &App, e: &Entry) -> Option<String> {
    let first = e.unexpected.first().and_then(|id| s.data.bill(*id))?;
    let when = match e.phase {
        Phase::Archived { ended } => format!("after it ended on {}", ended.short()),
        _ => "during its pause".to_owned(),
    };
    Some(match e.unexpected.len() {
        1 => format!("A bill for {} is dated {}, {when}.", first.amount.format(s.money_fmt()), first.date.short()),
        n => format!("{n} bills since {} are dated {when}.", first.date.short()),
    })
}

/// Paused or archived ones with a bill dated since, above everything.
fn still_charging(s: &App, k: &Kit, report: &Report) -> Option<El> {
    let all: Vec<&Entry> = report.current.iter().filter(|e| matches!(e.phase, Phase::Paused(_))).chain(&report.archived).filter(|e| !e.unexpected.is_empty()).collect();
    let first = all.first()?;
    let id = first.id;
    let why = match all.as_slice() {
        [one] => unexpected_words(s, one)?,
        _ => "They have bills dated during a pause or after they ended.".to_owned(),
    };
    Some(Banner::Warning.row(k, true).key("expenses/subscriptions/still-charging")
        .child(rune::icon(&icons::WARNING, 16.0).color(k.c.warning.fg).a11y_hidden())
        .child(text(format!("{} may still be charging. {why}", names(&all))).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
        .child(buttons::section_action("Show").on_press(move |s: &mut App, tx: &mut Tx| s.show_subscription(id, tx)).build(k)
            .label(format!("Show {}", first.track.payee)).key("expenses/subscriptions/still-charging-show")))
}

fn headline(s: &App, k: &Kit, report: &Report, width: f32, layout: Layout) -> El {
    let sym = s.money_fmt();
    let size = layout.size(40.0, 52.0);
    let figure = headline_label(k, Some(report.monthly), &report.monthly.format(sym), &report.monthly.format_compact(sym), width, size);
    let paused = if report.paused > 0 { format!("  \u{b7}  {} paused", report.paused) } else { String::new() };
    let quiet = match report.current.iter().filter(|e| e.quiet()).count() {
        0 => String::new(),
        n => format!("  \u{b7}  {n} with no recent bill"),
    };
    let under = format!("{} confirmed{paused}{quiet}  \u{b7}  {} a year at current prices", report.current.len(), MoneyText::new(report.yearly, sym).compact_if_huge().shown());
    col().key("expenses/subscriptions/headline").gap(4.0)
        .child(text("Monthly subscriptions").font(k.ty.ui_medium).color(k.c.text_muted))
        .child(row().h(layout.size(48.0, 64.0)).items_center().child(figure))
        .child(text(under).font(k.ty.ui).color(k.c.text_muted).wrap())
}

/// `$24`, or `$24.50` when there are cents.
pub(super) fn short_money(s: &App, m: Money) -> String {
    if m.cents() % 100 == 0 { m.format_whole(s.money_fmt()) } else { m.format(s.money_fmt()) }
}

/// What prices did in a year: the rises, or the falls, or that there were none.
fn prices(s: &App, k: &Kit, report: &Report) -> El {
    let then = s.today.add_months(-12);
    let since = format!("{} {}", then.month_long(), then.year());
    let active = || report.current.iter().filter(|e| e.phase == Phase::Active);
    let moved = |up: bool| -> Vec<&Entry> { active().filter(|e| e.track.year_change().is_some_and(|c| if up { c.is_positive() } else { c.is_negative() })).collect() };
    let (up, down) = (moved(true), moved(false));
    let of = if up.is_empty() { &down } else { &up };
    let year: Money = of.iter().filter_map(|e| Some(per_year(e.track.year_change()?, e.track.every))).sum();
    let (title, words) = if s.hide_amounts {
        ("Price changes".to_owned(), format!("Compared with {since}."))
    } else if of.is_empty() {
        ("No price changes".to_owned(), format!("Your subscriptions cost what they did in {since}."))
    } else {
        let count = ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten"].get(of.len()).map_or_else(|| of.len().to_string(), |w| (*w).to_owned());
        let before = if of.iter().all(|e| e.track.year_ago.is_some_and(|y| y.1)) { format!("they did in {since}") } else { "before".to_owned() };
        let before = if of.len() == 1 { before.replace("they did", "it did") } else { before };
        (
            format!("{count} {} went {}", if of.len() == 1 { "price" } else { "prices" }, if up.is_empty() { "down" } else { "up" }),
            format!("{} {} {} {} per year than {before}.", names(of), if of.len() == 1 { "costs" } else { "cost" }, short_money(s, year.abs()), if up.is_empty() { "less" } else { "more" }),
        )
    };
    let change = MoneyText::new(per_month(year), s.money_fmt()).change().good_when_down().style(k.ty.ui_medium);
    let month = (s.hide_amounts || !of.is_empty()).then(|| {
        let ink = if s.hide_amounts { k.c.text_muted } else if up.is_empty() { crate::ui::gain(k) } else { crate::ui::loss(k) };
        text(s.money_fmt().mask_text(format!("{}/mo", change.shown()))).font(theme::tabular(k.ty.ui_medium)).color(ink).single_line()
    });
    col().key("expenses/subscriptions/prices").padding(theme::INSET_PAD).gap(4.0).radius(k.radius.lg).fill(theme::tint(k))
        .child(row().w_full().gap(8.0).items_center()
            .child(text(title).font(k.ty.body_medium).color(k.c.text_base).role("heading").grow(1.0).w(0.0))
            .children(month))
        .child(text(words).font(k.ty.ui).color(k.c.text_muted).wrap())
}

fn list_picker(s: &App, k: &Kit, layer: &mut Vec<El>, report: &Report, listed: Listed) -> Option<El> {
    let mut options = vec![SelectOption::new("active", "Active")];
    options.extend((!report.archived.is_empty()).then(|| SelectOption::new("archived", "Archived")));
    options.extend((!report.dismissed.is_empty()).then(|| SelectOption::new("dismissed", "Dismissed")));
    if options.len() == 1 {
        return None;
    }
    let mut quiet = k.clone();
    quiet.c.text_base = k.c.text_muted;
    let current = match listed { Listed::Active => "active", Listed::Archived => "archived", Listed::Dismissed => "dismissed" };
    Some(Select::options("expenses/subscriptions/list", &options).label("Subscriptions shown").current(Some(current))
        .open_state(&s.expenses.subscriptions.listed_menu, |s: &mut App| &mut s.expenses.subscriptions.listed_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            s.expenses.subscriptions.listed = match id { "archived" => Listed::Archived, "dismissed" => Listed::Dismissed, _ => Listed::Active };
        })
        .build(&quiet, layer).mr(-4.0))
}

fn table(s: &App, k: &Kit, layer: &mut Vec<El>, report: &Report, (listed, list): (Listed, &[Entry]), width: f32, beside: bool) -> El {
    let sym = s.money_fmt();
    let mixed = list.iter().any(|e| e.track.every != list[0].track.every);
    // What a row says under its name, in every row once one needs it.
    let under = |e: &Entry| match e.phase {
        Phase::Paused(p) => Some(format!("Paused until {}", p.until.short())),
        _ if mixed || listed != Listed::Active => Some(every_words(e.track.every)),
        _ => None,
    };
    let row_h = if list.iter().any(|e| under(e).is_some()) { 56.0 } else { 48.0 };
    let title = match listed { Listed::Active => "Recurring charges", Listed::Archived => "Archived", Listed::Dismissed => "Dismissed" };
    let head = row().w_full().min_h(28.0).gap(12.0).items_center()
        .child(text(title).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .children((!mixed && listed == Listed::Active).then(|| text(every_choice(list[0].track.every)).font(k.ty.ui).color(k.c.text_muted)))
        .children(list_picker(s, k, layer, report, listed));
    let then = s.today.add_months(-12);
    let heads: Vec<String> = match listed {
        Listed::Active => vec!["Payee".into(), "Next date".into(), "Price".into(), format!("vs. {}", then.month_year())],
        Listed::Archived => vec!["Payee".into(), "Ended".into(), "Last price".into()],
        Listed::Dismissed => vec!["Payee".into(), "Last bill".into(), "Price".into()],
    };
    let date = |e: &Entry| match (listed, e.phase) {
        (Listed::Active, _) => e.next.map(|d| date_words(d, s.today)),
        (_, Phase::Archived { ended }) => Some(ended.short()),
        _ => e.track.last().map(|c| c.date.short()),
    }.unwrap_or_else(|| "\u{2014}".to_owned());
    let price = |e: &Entry| e.track.price.map(|p| MoneyText::new(p, sym).compact_if_huge());
    let change = |e: &Entry| e.track.year_change().filter(|c| s.hide_amounts || !c.is_zero()).map(|c| MoneyText::new(c, sym).compact_if_huge().change().good_when_down());
    let need = |i: usize, widest: f32| widest.max(text_width(&heads[i], k.ty.small)) + 16.0;
    let mut needs = vec![120.0, need(1, widest_figure(list.iter().map(date), k.ty.ui)), need(2, widest_figure(list.iter().filter_map(|e| Some(price(e)?.shown())), k.ty.ui_medium))];
    if listed == Listed::Active {
        needs.push(need(3, widest_figure(list.iter().filter_map(|e| Some(change(e)?.shown())), k.ty.ui_medium)));
    }
    let shares = [2.1, 0.95, 0.9, 1.1];
    let widths = tracks(width - 16.0, &shares[..needs.len()], &needs);
    let cell = |i: usize, child: El| {
        let c = row().w(widths[i]).min_w(0.0).items_center();
        (if i > 0 { c.justify_end() } else { c }).child(child)
    };
    let mut body = col().key("expenses/subscriptions/table").w_full().role("table").label(title)
        .child(row().w_full().h(32.0).px(8.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .children(heads.iter().enumerate().map(|(i, h)| cell(i, text(h.clone()).font(k.ty.small).color(k.c.text_muted).single_line()))));
    let chosen = s.expenses.subscriptions.selected(report).map(|e| e.id);
    for (i, e) in list.iter().enumerate() {
        let on = chosen == Some(e.id);
        let inks = if on { theme::selected_inks(k) } else { k.clone() };
        let id = e.id;
        let name = e.track.payee.clone();
        let dash = || text("\u{2014}").font(k.ty.ui).color(inks.c.text_muted);
        let mut line = row().key(format!("expenses/subscriptions/row-{id}")).w_full().h(row_h).px(8.0).items_center()
            .role("button").a11y_selected(on).focusable(true).press_on_return().cursor(rune::Cursor::Pointer)
            .label(format!("Price history of {name}"))
            .on_press(move |s: &mut App, tx: &mut Tx| {
                s.expenses.subscriptions.chosen = Some(id);
                // Its card is under the table: brought into view. Beside it, nothing moves.
                if !beside {
                    tx.scroll_into_view_in("expenses/page", "expenses/subscriptions/detail");
                }
            })
            .child(cell(0, row().w_full().gap(12.0).items_center().min_w(0.0)
                .child(badges::bill(&inks, &category_label(&s.data, e.track.category), &name).disc(24.0))
                .child(col().min_w(0.0).shrink().pr(8.0)
                    .child(text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(name.clone()))
                    .children(under(e).map(|w| text(w).font(k.ty.small).color(inks.c.text_muted).single_line().truncate())))))
            .child(cell(1, text(date(e)).font(theme::tabular(k.ty.ui)).color(k.c.text_base).single_line()))
            .child(cell(2, price(e).map_or_else(dash, |p| p.style(k.ty.ui_medium).build(&inks))));
        if listed == Listed::Active {
            line = line.child(cell(3, change(e).map_or_else(dash, |c| c.style(k.ty.ui_medium).build(&inks))));
        }
        line = if on { line.fill(theme::selected(k)) } else { line.hover_fill(k.c.hover).press_fill(k.c.pressed) };
        body = body.child(theme::row_rule(k, k.focus_ring(crate::ui::describe_row(line), 2.0, -2.0), i + 1 == list.len()));
    }
    col().gap(8.0).child(head).child(body)
}

/// `3 monthly charges`, `2 annual charges`, `4 charges every 3 months`.
fn charges_words(t: &Track) -> String {
    let n = t.charges.len();
    match t.every {
        1 => plural(n, "monthly charge"),
        12 => plural(n, "annual charge"),
        m => format!("{} every {m} months", plural(n, "charge")),
    }
}

/// Possible subscriptions, each with Dismiss and Review. `alone`: nothing is active, so it is the
/// page, with the menu to the archived and dismissed ones if there are any.
fn possible(s: &App, k: &Kit, report: &Report, width: f32, alone: Option<Option<El>>) -> El {
    let first = alone.is_some();
    let one_line = width >= 682.0;
    let mut link = k.clone();
    link.c.text_base = k.c.text_accent;
    let title = row().w_full().gap(12.0).items_center()
        .child(text("Possible subscriptions").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(el().grow(1.0))
        .children((!first).then(|| text("Excluded from the total until confirmed").font(k.ty.ui).color(k.c.text_muted).single_line()))
        .children(alone.flatten());
    let mut list = col().key("expenses/subscriptions/possible").w_full().role("list").label("Possible subscriptions");
    for (i, t) in report.possible.iter().enumerate() {
        let Some(last) = t.last() else { continue };
        let (bill, name) = (last.bill, t.payee.clone());
        let evidence = format!("{}  \u{b7}  Last on {}", charges_words(t), date_words(last.date, s.today));
        let words = text(evidence).font(if one_line { k.ty.ui } else { k.ty.small }).color(k.c.text_muted).single_line().truncate();
        let title = text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(name.clone());
        let lead = row().grow(1.0).w(0.0).min_w(0.0).gap(12.0).items_center()
            .child(badges::bill(k, &category_label(&s.data, t.category), &name).disc(24.0));
        let lead = if one_line {
            lead.child(title.w(width * 0.3)).child(words.grow(1.0).w(0.0).min_w(0.0))
        } else {
            lead.child(col().grow(1.0).w(0.0).min_w(0.0).child(title).child(words))
        };
        let price = t.price.unwrap_or_default();
        let line = row().key(format!("expenses/subscriptions/possible-{bill}")).w_full().h(48.0).gap(8.0).items_center().role("listitem")
            .child(lead)
            .child(MoneyText::new(price, s.money_fmt()).compact_if_huge().style(k.ty.ui_medium).build(k))
            .child(Button::new("Dismiss").variant(ButtonVariant::Ghost).control_size(ControlSize::Small).disabled(edits::locked())
                .on_press(move |s: &mut App, _: &mut Tx| s.settle_suggestion(bill, Stage::Dismissed)).build(&link)
                .label(format!("Dismiss {name}")).key(format!("expenses/subscriptions/dismiss-{bill}")))
            .child(buttons::section_action("Review")
                .on_press(move |s: &mut App, _: &mut Tx| s.expenses.subscriptions.dialog = Some(super::subscription_actions::Dialog::Review(bill))).build(k)
                .label(format!("Review {name}")).key(format!("expenses/subscriptions/review-{bill}")));
        list = list.child(theme::row_rule(k, line, i + 1 == report.possible.len()));
    }
    let intro = first.then(|| text("These payees charge a steady amount on a steady date. Confirm the ones you subscribe to and Money follows their prices. Nothing is added to your spending.")
        .font(k.ty.ui).color(k.c.text_muted).wrap());
    let rule = (!first).then(|| theme::divider(k).mb(16.0));
    col().w_full().gap(8.0).children(rule).child(title).children(intro).child(list)
}

fn empty(s: &App, k: &Kit, report: &Report) -> El {
    let key = "expenses/subscriptions/empty";
    let are = |n: usize| if n == 1 { "One is".to_owned() } else { format!("{n} are") };
    let kept = match (report.archived.len(), report.dismissed.len()) {
        (0, 0) => None,
        (0, n) => Some((Listed::Dismissed, "Show dismissed", format!("{} dismissed.", are(n)))),
        (n, _) => Some((Listed::Archived, "Show archived", format!("{} archived.", are(n)))),
    };
    if let Some((list, show, words)) = kept {
        return EmptyState::new("No active subscriptions", format!("{words} Nothing else in your bills repeats."))
            .icon(&icons::EXPENSES)
            .before_action("expenses/subscriptions/show-kept", show, move |s: &mut App, _: &mut Tx| s.expenses.subscriptions.listed = list)
            .build(k).key(key);
    }
    let (title, words) = if s.data.bills.is_empty() {
        ("No subscriptions yet", "Add or import a few months of bills. Money looks through them here for charges that repeat.")
    } else {
        ("Nothing repeats yet", "Money looks for a payee charging a steady amount every month, every 2, 3 or 6 months, or every year. It needs three charges, or two a year apart.")
    };
    EmptyState::new(title, words)
        .icon(&icons::EXPENSES)
        .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| s.open_csv_import(false))
        .action("expenses/empty-add", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
        .build(k).key(key)
}
