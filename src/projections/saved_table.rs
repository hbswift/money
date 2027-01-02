//! What made the difference between a saved forecast and what was recorded: a table by group, each
//! opening to its accounts, the same in a sentence, and the accounts only one side has.

use rune::{Align, Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::projection_compare::{Comparison, Group, Part, Row, Side, Story};
use crate::model::{Money, MoneyFmt};
use crate::ui::theme::{self, tabular};
use crate::ui::{MoneyText, icons};

fn slug(group: Group) -> &'static str {
    match group {
        Group::Cash => "cash",
        Group::Investments => "investments",
        Group::Property => "property",
        Group::Other => "other",
        Group::Liabilities => "liabilities",
    }
}

/// The accounts on one side only, each once. One with nothing on that side changes no total and is
/// left out, but while amounts are hidden that would say it is nothing.
fn one_sided(s: &App, c: &Comparison) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for r in c.one_sided().filter(|r| s.hide_amounts || !r.effect().is_zero()) {
        if rows.iter().all(|x| x.account != r.account) { rows.push(r.clone()); }
    }
    rows
}

/// How the accounts that can be compared stand: `The others are $36,357 behind the forecast.`
fn others_words(c: &Comparison, sym: MoneyFmt<'_>) -> Option<String> {
    let others = c.matched();
    if sym.is_hidden() || others.rows.is_empty() {
        return None;
    }
    let by = others.difference();
    let who = if others.rows.len() == 1 { "The other account is" } else { "The others are" };
    Some(if by.is_zero() {
        format!("{who} level with the forecast.")
    } else {
        format!("{who} {} {} the forecast.", super::goals::gap_amount(by, sym), if by.is_positive() { "ahead of" } else { "behind" })
    })
}

/// That some accounts can't be compared, and how the others stand, in the room kept for it under
/// the headline: another date moves nothing on the chart.
pub(super) fn one_sided_line(s: &App, k: &Kit, c: &Comparison) -> El {
    let rows = one_sided(s, c);
    let line = row().key("projections/saved/one-sided").w_full().h(k.text_size(16.0)).gap(4.0).items_center();
    let who = match &rows[..] {
        [] => return line,
        [one] => one.name.clone(),
        many => format!("{} accounts", many.len()),
    };
    let others = others_words(c, s.money_fmt());
    let said = format!("{who} can\u{2019}t be compared.{}", others.as_ref().map_or(String::new(), |o| format!(" {o}")));
    let words = |t: String, ink| text(t).font(k.ty.small_medium).color(ink).single_line();
    // A long name gives way first, and then the others' figure, which the note under the table has too.
    let least = rune::text::measure(&who, &[], k.ty.small_medium, None).0.ceil().min(80.0);
    line.role("status").label(said).child(icon(&icons::WARNING, 12.0).color(k.c.warning.fg))
        .child(words(who, k.c.warning.fg).truncate().shrink_by(1_000.0).min_w(least)).child(words("can\u{2019}t be compared.".to_owned(), k.c.warning.fg).shrink_by(0.0))
        .children(others.map(|o| words(o, k.c.text_base).truncate().shrink().min_w(0.0)))
}

/// Why an account is on one side, or what became of it.
fn row_note(r: &Row) -> Option<String> {
    let was = r.was.as_ref().map(|n| format!("Forecast as {n}"));
    let side = match r.side {
        Side::Both => None,
        Side::Unrecorded => Some("No balance recorded"),
        Side::Archived => Some("Archived, no balance recorded"),
        Side::Deleted => Some("No longer in the book"),
        Side::Moved if r.forecast.is_some() => Some(if r.group == Group::Liabilities { "Now an asset" } else { "Now a debt" }),
        Side::Moved => Some(if r.group == Group::Liabilities { "Was an asset in the forecast" } else { "Was a debt in the forecast" }),
        Side::New => Some("Not in the forecast"),
    };
    match (was, side) {
        (Some(was), Some(side)) => Some(format!("{was}. {side}")),
        (was, side) => was.or(side.map(str::to_owned)),
    }
}

/// The accounts on one side only, by why, and how the others stand.
fn coverage(s: &App, k: &Kit, c: &Comparison) -> Option<El> {
    let rows = one_sided(s, c);
    if rows.is_empty() {
        return None;
    }
    let day = c.date.short();
    let mut said = Vec::new();
    for side in [Side::Unrecorded, Side::Archived, Side::Deleted, Side::New, Side::Moved] {
        let names: Vec<&str> = rows.iter().filter(|r| r.side == side).map(|r| r.name.as_str()).collect();
        let (who, one) = (super::chart::join(&names), names.len() == 1);
        if names.is_empty() { continue; }
        said.push(match side {
            Side::Unrecorded | Side::Both => format!("{who} {} no balance on {day}.", if one { "has" } else { "have" }),
            Side::Archived => format!("{who} {} archived, with no balance on {day}.", if one { "is" } else { "are" }),
            Side::Deleted => format!("{who} {} no longer in the book.", if one { "is" } else { "are" }),
            Side::New => format!("{who} {} in the forecast.", if one { "isn\u{2019}t" } else { "aren\u{2019}t" }),
            Side::Moved => format!("{who} {} between assets and debts.", if one { "has moved" } else { "have moved" }),
        });
    }
    said.push(if rows.len() == 1 {
        "It can\u{2019}t be compared, so all that was forecast or recorded for it is in the difference."
    } else {
        "They can\u{2019}t be compared, so all that was forecast or recorded for them is in the difference."
    }.to_owned());
    said.extend(others_words(c, s.money_fmt()));
    Some(row().key("projections/saved/coverage").w_full().padding(12.0).gap(8.0).items_start().radius(k.radius.lg).fill(theme::tint(k))
        .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
        .child(text(said.join(" ")).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0)))
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |c| c.to_uppercase().chain(letters).collect())
}

/// What the groups say, in words. `partial`: the groups with an account that can't be compared,
/// which the story leaves out, so its figure isn't the group's row's.
pub(super) fn story_words(story: Story, partial: &[Group], sym: MoneyFmt<'_>) -> String {
    let by = |p: Part| {
        let amount = super::goals::gap_amount(p.over(), sym);
        let owed = if p.group == Group::Liabilities { " owed" } else { "" };
        format!("{amount} {}{owed} than forecast", if p.over().is_positive() { "more" } else { "less" })
    };
    let first = |p: Part| if p.effect().is_positive() { "put you furthest ahead" } else { "set you back the most" };
    let name = |p: Part| if partial.contains(&p.group) { format!("the rest of {}", p.group.name()) } else { p.group.name().to_owned() };
    let words = match story {
        Story::Level => "every group is level with its forecast.".to_owned(),
        Story::One(p) => format!("all of the difference is in {}, at {}.", name(p), by(p)),
        Story::Most(p) => format!("{} {}, at {}.", name(p), first(p), by(p)),
        Story::Against { lead, other } => format!("{} {}, at {}. {} pulled the other way, at {}.", name(lead), first(lead), by(lead), capital(&name(other)), by(other)),
        Story::Even { up, down } => format!("the groups cancel out. {} {}, at {}, and {} {}, at {}.", capital(&name(up)), first(up), by(up), name(down), first(down), by(down)),
    };
    if partial.is_empty() { capital(&words) } else { format!("Among the accounts that can be compared, {words}") }
}

/// How wide each amount's column is.
fn amount_width(width: f32) -> f32 {
    if width >= 760.0 { 148.0 } else { 104.0 }
}

/// Forecast, recorded and the effect, at the end of a row.
fn amounts(k: &Kit, sym: MoneyFmt<'_>, group: Option<Group>, [forecast, recorded, effect]: [Option<Money>; 3], width: f32, strong: bool) -> [El; 3] {
    let w = amount_width(width);
    let style = if strong { k.ty.ui_medium } else { k.ty.ui };
    let balance = |m: Option<Money>, missing: &str| match m {
        Some(m) => {
            let shown = MoneyText::new(m, sym).whole().compact_if_huge().style(style);
            if group == Some(Group::Liabilities) { shown.owed() } else { shown }.column(k, w)
        }
        None => text("\u{2014}").font(style).color(k.c.text_muted).align(Align::End).w(w).label(missing.to_owned()),
    };
    let change = effect.map_or_else(|| el().w(w), |m| {
        let shown = MoneyText::new(m, sym).change().style(style);
        if m.reads_zero_whole() && !m.is_zero() { shown } else { shown.whole().compact_if_huge() }.column(k, w)
    });
    [balance(forecast, "Not forecast"), balance(recorded, "Not recorded"), change]
}

fn group_block(s: &App, k: &Kit, c: &Comparison, part: Part, width: f32) -> El {
    let sym = s.money_fmt();
    let group = part.group;
    let open = s.projections.saved.open.contains(&group);
    let whole = |m: Money| if group == Group::Liabilities { crate::ui::owed_words(m, sym) } else { m.format(sym) };
    let rows: Vec<&Row> = c.rows.iter().filter(|r| r.group == group).collect();
    let name = text(group.name()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0);
    let line = row().key(format!("projections/saved/group-{}", slug(group))).w_full().min_h(40.0).gap(12.0).items_center()
        .hover_fill(k.c.hover).cursor(Cursor::Pointer).role("button").expanded(open).focusable(true).press_on_return().radius(k.radius.sm)
        .label(format!("{}, forecast {}, recorded {}, effect on net worth {}", group.name(), whole(part.forecast), whole(part.recorded), part.effect().format_signed(sym))).help(if open { "Hide its accounts" } else { "Show its accounts" })
        .on_press(move |s: &mut App, _: &mut Tx| {
            let open = &mut s.projections.saved.open;
            match open.iter().position(|g| *g == group) {
                Some(i) => { open.remove(i); }
                None => open.push(group),
            }
        })
        .child(row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_center()
            .child(icon(if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 12.0).color(k.c.icon_muted).a11y_hidden()).child(name))
        .children(amounts(k, sym, Some(group), [Some(part.forecast), Some(part.recorded), Some(part.effect())], width, true));
    let accounts = open.then(|| col().key(format!("projections/saved/accounts-{}", slug(group))).w_full().pb(8.0).children(rows.into_iter().enumerate().map(|(i, r)| {
        let note = row_note(r).map(|n| text(n).font(k.ty.small).color(if r.side == Side::Both { k.c.text_muted } else { k.c.warning.fg }).wrap());
        row().key(format!("projections/saved/account-{}-{i}", r.account)).w_full().min_h(32.0).py(4.0).gap(12.0).items_center()
            .child(row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).child(el().w(12.0))
                .child(col().grow(1.0).w(0.0).min_w(0.0).child(text(r.name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate().help_when_truncated(r.name.clone())).children(note)))
            .children(amounts(k, sym, Some(group), [r.forecast, r.recorded, Some(r.effect())], width, false))
    })));
    col().key(format!("projections/saved/part-{}", slug(group))).w_full().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(k.focus_ring(crate::ui::describe_row(line), 2.0, 0.0)).children(accounts)
}

pub(super) fn build(s: &App, k: &Kit, c: &Comparison, width: f32) -> El {
    let sym = s.money_fmt();
    let head = row().w_full().gap(8.0).items_center()
        .child(text("What made the difference").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(super::saved::assumptions_link(k));
    let heading = |words: &str| text(words.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).single_line();
    let w = amount_width(width);
    let header = row().w_full().h(32.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(heading("Account group").grow(1.0).w(0.0))
        .child(heading("Forecast").w(w).align(Align::End)).child(heading("Recorded").w(w).align(Align::End))
        .child(heading(if w > 130.0 { "Effect on net worth" } else { "Effect" }).w(w).align(Align::End));
    let total = row().key("projections/saved/total").w_full().h(40.0).gap(12.0).items_center()
        .child(text("Net worth").font(tabular(k.ty.ui_medium)).color(k.c.text_base).grow(1.0).w(0.0))
        .children(amounts(k, sym, None, [Some(c.forecast()), Some(c.recorded()), Some(c.difference())], width, true));
    let table = col().key("projections/saved/table").w_full().role("table").label("What made the difference").child(header)
        .children(c.parts().into_iter().map(|p| group_block(s, k, c, p, width))).child(total);
    let partial: Vec<Group> = c.one_sided().filter(|r| !r.effect().is_zero()).map(|r| r.group).collect();
    let told = (!sym.is_hidden() && !c.matched().rows.is_empty()).then(|| {
        text(story_words(c.matched().story(), &partial, sym)).key("projections/saved/story").font(k.ty.ui).color(k.c.text_muted).wrap()
    });
    col().w_full().gap(8.0).child(head).child(table).child(col().w_full().gap(12.0).pt(4.0).children(told).children(coverage(s, k, c)))
}
