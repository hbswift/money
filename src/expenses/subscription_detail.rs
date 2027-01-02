//! The chosen subscription's card (issue #36): its price, each charge drawn, what changed, its
//! bills and reminder, and what can be done to it.

use rune::{Align, Color, El, LineCap, Shape, StrokeStyle, Tx, canvas, col, el, icon, row, text};
use rune_kit::Kit;

use super::recurring::date_words;
use super::subscription_actions::Dialog;
use super::subscriptions::{short_money, unexpected_words};
use crate::app::App;
use crate::model::book::plural;
use crate::model::reminders::every_choice;
use crate::model::subscription_report::{Charge, Entry, Track, per_year};
use crate::model::subscriptions::{Phase, ReminderState};
use crate::model::{Date, Money};
use crate::ui::layout::text_width;
use crate::ui::{Layout, MoneyText, buttons, icons, privacy, theme};

/// The most charges drawn: a year of months, as far back for the rest.
const DRAWN: usize = 12;
/// Room above and below the line for its prices, and under it for the dates.
const LABEL_H: f32 = 20.0;

/// `per month`, `per year`, `every 3 months`.
fn per(every: u8) -> String {
    match every {
        1 => "per month".into(),
        12 => "per year".into(),
        n => every_choice(n).to_lowercase(),
    }
}

/// `in July`, or `in July 2025` in another year.
fn in_month(d: Date, today: Date) -> String {
    if d.year() == today.year() { format!("in {}", d.month_long()) } else { format!("in {} {}", d.month_long(), d.year()) }
}

/// `Up $2.00 in July. That adds $24 a year.`
pub(super) fn change_words(s: &App, t: &Track) -> String {
    if s.hide_amounts {
        return "Price changes are hidden.".into();
    }
    let Some(c) = t.changed else {
        return t.charges.first().map(|f| format!("The same price since {}.", f.date.month_year())).unwrap_or_default();
    };
    let by = c.to - c.from;
    let year = short_money(s, per_year(by.abs(), t.every));
    let (moved, then) = if by.is_positive() { ("Up", "adds") } else { ("Down", "saves") };
    format!("{moved} {} {}. That {then} {year} a year.", by.abs().format(s.money_fmt()), in_month(c.date, s.today))
}

pub(super) fn detail(s: &App, k: &Kit, e: &Entry, width: f32, layout: Layout) -> El {
    let t = &e.track;
    let name = t.payee.clone();
    let inner = width - 2.0 * theme::INSET_PAD;
    let mut card = col().key("expenses/subscriptions/detail").role("region").label(format!("{name} price history"))
        .padding(theme::INSET_PAD).gap(12.0).radius(k.radius.lg).fill(theme::tint(k))
        .child(row().w_full().gap(8.0).items_center()
            .child(text(name.clone()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").single_line().truncate().grow(1.0).w(0.0).min_w(0.0).help_when_truncated(name.clone()))
            .child(text("Price history").font(k.ty.ui).color(k.c.text_muted).single_line()));
    let note = |words: String| text(words).font(k.ty.ui).color(k.c.text_muted).wrap();
    let Some(price) = t.price else {
        return card.child(note("Every bill of it was deleted. When you add or import them again, its prices come back.".into())).child(actions(k, e));
    };
    let figure = MoneyText::new(price, s.money_fmt()).compact_if_huge().style(theme::TILE_FIGURE).build(k);
    card = card.child(row().w_full().gap(8.0).items_end().child(figure).child(text(per(t.every)).font(k.ty.ui_medium).color(k.c.text_muted).single_line().pb(4.0)));
    let height = layout.size(92.0, 168.0);
    let shown = &t.charges[t.charges.len().saturating_sub(DRAWN)..];
    if shown.len() > 1 {
        card = card.child(if s.hide_amounts {
            privacy::chart_hidden(k, "expenses/subscriptions/chart", format!("{name} prices"), height + 2.0 * LABEL_H)
        } else {
            chart(s, k, t, shown, inner, height)
        });
    }
    let state = match e.phase {
        Phase::Active => None,
        Phase::Paused(p) => Some(format!("Paused until {}.", p.until.short())),
        Phase::Archived { ended } => Some(format!("Ended on {}.", ended.short())),
        Phase::Dismissed => Some("You dismissed this one.".to_owned()),
    };
    let mut words = col().w_full().gap(4.0).children(state.map(|w| text(w).font(k.ty.ui_medium).color(k.c.text_base).wrap())).child(note(change_words(s, t)));
    if matches!(e.phase, Phase::Active | Phase::Paused(_)) {
        let pause = if matches!(e.phase, Phase::Paused(_)) { ", without the pause" } else { "" };
        words = words.child(note(format!("{} over the next 12 months{pause}.", MoneyText::new(e.yearly, s.money_fmt()).compact_if_huge().shown())));
    }
    if e.missed > 1 || e.missed == 1 && t.every >= 6 {
        let last = t.last().map(|c| c.date.short()).unwrap_or_default();
        words = words.child(note(format!("No bill since {last}. Archive it if you\u{2019}ve cancelled.")));
    }
    card = card.child(words);
    if let Some(why) = unexpected_words(s, e) {
        card = card.child(row().key("expenses/subscriptions/unexpected").w_full().gap(8.0).items_start()
            .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg).a11y_hidden())
            .child(text(format!("It may still be charging. {why}")).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0)));
    }
    let id = e.id;
    card = card.child(row().child(buttons::link(k, "expenses/subscriptions/view-bills", format!("View {}", plural(t.charges.len(), "bill")),
        move |s: &mut App, _: &mut Tx| s.expenses.subscriptions.dialog = Some(Dialog::Bills(id)))));
    card.child(theme::divider(k)).children(reminder(s, k, e)).child(actions(k, e))
}

/// The linked reminder, or one it could have. With neither, Add reminder is among its actions.
fn reminder(s: &App, k: &Kit, e: &Entry) -> Option<El> {
    let id = e.id;
    let (words, button) = match (e.phase, e.reminder.and_then(|r| s.data.reminder(r))) {
        (Phase::Dismissed, _) | (Phase::Archived { .. }, None) => return None,
        (_, Some(r)) => {
            let words = match s.data.reminder_state(r, s.today) {
                ReminderState::Active => format!("Reminder on {}", date_words(s.data.reminder_next(r).1, s.today)),
                ReminderState::Paused => "Its reminder is paused".to_owned(),
                ReminderState::PausedUntil(_) => "Its reminder is paused too".to_owned(),
            };
            let r = r.id;
            (words, buttons::row_edit("Edit reminder").on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_reminder(r, tx)).build(k).key("expenses/subscriptions/edit-reminder"))
        }
        (_, None) if e.reminder_like.is_some() => ("You have a reminder for it".to_owned(),
            buttons::row_edit("Link reminder").on_press(move |s: &mut App, _: &mut Tx| s.link_subscription_reminder(id)).build(k).key("expenses/subscriptions/link-reminder")),
        (_, None) => return None,
    };
    Some(row().w_full().min_h(24.0).gap(8.0).items_center()
        .child(text(words).font(k.ty.ui).color(k.c.text_muted).wrap().grow(1.0).w(0.0))
        .child(button))
}

fn actions(k: &Kit, e: &Entry) -> El {
    let (id, name) = (e.id, e.track.payee.clone());
    let button = |label: &str, key: &str, go: fn(&mut App, crate::model::SubscriptionId)| {
        buttons::row_edit(label).on_press(move |s: &mut App, _: &mut Tx| go(s, id)).build(k).label(format!("{label}, {name}")).key(format!("expenses/subscriptions/{key}"))
    };
    let all = match e.phase {
        Phase::Active => vec![button("Pause", "pause", App::open_pause), button("Archive", "archive", App::open_archive)],
        Phase::Paused(_) => vec![button("Resume now", "resume", App::resume_subscription), button("Change date", "change-date", App::open_pause), button("Archive", "archive", App::open_archive)],
        Phase::Archived { .. } => vec![button("Restore", "restore", App::restore_subscription), button("Change date", "change-date", App::open_archive)],
        Phase::Dismissed => vec![button("Suggest again", "suggest-again", App::suggest_again)],
    };
    let add = (matches!(e.phase, Phase::Active | Phase::Paused(_)) && e.next.is_some() && e.reminder.is_none() && e.reminder_like.is_none()).then(|| {
        buttons::row_edit("Add reminder").on_press(move |s: &mut App, tx: &mut Tx| s.open_subscription_reminder(id, tx)).build(k).key("expenses/subscriptions/add-reminder")
    });
    row().w_full().gaps(8.0, 8.0).flex_wrap().children(all).children(add)
}

/// Each charge as a dot on a line that steps where the price did, with the first and last
/// prices written by it.
fn chart(s: &App, k: &Kit, t: &Track, shown: &[Charge], width: f32, height: f32) -> El {
    let sym = s.money_fmt();
    let ink = theme::blue(k);
    let (low, high) = shown.iter().fold((Money::from_cents(i64::MAX), Money::ZERO), |(l, h), c| (l.min(c.amount), h.max(c.amount)));
    let inset = 6.0;
    let x = |i: usize| inset + (width - 2.0 * inset) * i as f32 / (shown.len() - 1) as f32;
    let y = |m: Money| {
        if low == high { return height * 0.45; }
        height * (0.65 - 0.5 * ((m - low).to_units_f64() / (high - low).to_units_f64()) as f32)
    };
    let mut line: Vec<[f32; 2]> = Vec::with_capacity(shown.len() * 2);
    for (i, c) in shown.iter().enumerate() {
        if let Some(last) = line.last().copied() && last[1] != y(c.amount) {
            line.push([x(i), last[1]]);
        }
        line.push([x(i), y(c.amount)]);
    }
    let mut area = line.clone();
    area.extend([[x(shown.len() - 1), height], [x(0), height]]);
    let dashed = |shape: Shape, at: f32| shape.stroke_styled(vec![[0.0, at], [width, at]], false, 1.0, StrokeStyle::new().with_dash_array([3.0, 3.0]), k.c.border_weak);
    let mut shape = dashed(dashed(Shape::new(), y(low)), height - 0.5);
    if high != low {
        shape = dashed(shape, y(high));
    }
    // One column a step: a fill under the line, whatever its shape.
    let fill: Color = ink.alpha(if k.dark { 0.16 } else { 0.12 });
    for pair in line.windows(2).filter(|p| p[0][0] < p[1][0]) {
        shape = shape.rect([pair[0][0], pair[0][1], pair[1][0] - pair[0][0], height - pair[0][1]], fill);
    }
    shape = shape.stroke(line, 2.0, ink);
    for (i, c) in shown.iter().enumerate() {
        let at = [x(i), y(c.amount)];
        shape = shape.line(at, [at[0] + 1e-3, at[1]], 7.0, LineCap::Round, ink);
    }
    // Where the price shown last began, when that is on the chart.
    let from = t.changed.and_then(|c| shown.iter().position(|x| x.date == c.date)).filter(|i| *i > 0);
    let label = |words: String, at: f32, y: f32| {
        let w = text_width(&words, theme::tabular(k.ty.small)) + 2.0;
        text(words).font(theme::tabular(k.ty.small)).color(k.c.text_muted).single_line().w(w).align(Align::Start).absolute(at.min(width - w).max(0.0), y)
    };
    let price = |c: &Charge, i: usize| {
        let words = MoneyText::new(c.amount, sym).compact_if_huge().shown();
        // The first price goes under the line when the line steps up through its place.
        let crossed = i == 0 && from.is_some_and(|f| x(f) < text_width(&words, theme::tabular(k.ty.small)) + 8.0 && shown[f].amount > c.amount);
        label(words, if i == 0 { 0.0 } else { x(i) - 2.0 }, y(c.amount) + if crossed { LABEL_H + 6.0 } else { 0.0 })
    };
    let mut plot = el().w_full().h(height + LABEL_H)
        .child(canvas(shape).size(width, height).absolute(0.0, LABEL_H).a11y_hidden())
        .child(price(&shown[0], 0));
    if let Some(i) = from {
        plot = plot.child(price(&shown[i], i));
    }
    let end = shown.len() - 1;
    let tick = |d: Date, year: bool| if year { format!("{} \u{2019}{:02}", d.month_short(), d.year().rem_euclid(100)) } else { d.month_short().to_owned() };
    let mut dates = el().w_full().h(LABEL_H).child(label(tick(shown[0].date, true), 0.0, 4.0)).child(label(tick(shown[end].date, true), width, 4.0));
    if let Some(i) = from.filter(|i| x(*i) > 64.0 && x(*i) < width - 88.0) {
        dates = dates.child(label(tick(shown[i].date, false), x(i) - 8.0, 4.0));
    }
    let mut said: Vec<String> = Vec::new();
    for (i, c) in shown.iter().enumerate() {
        if i == 0 || shown[i - 1].amount != c.amount {
            said.push(format!("{} from {}", c.amount.format(sym), c.date.short()));
        }
    }
    col().key("expenses/subscriptions/chart").w_full().role("group").label(format!("Prices: {}", said.join(", ")))
        .child(plot.a11y_hidden()).child(dates.a11y_hidden())
}
