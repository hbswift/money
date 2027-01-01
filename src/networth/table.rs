//! Accounts: one table that is also the comparison. Every account with its balance in the two
//! snapshots picked in the header (default: the one before the latest, and the latest), the
//! change and its percent, and a year's trend; assets, liabilities and net worth as total rows.
//! A row opens the account's own page (`account.rs`). With one snapshot there is only its column.
//!
//! When any account names a place ("Held at"), Assets and Liabilities each list their accounts
//! under place headings with a subtotal (`places.rs`); a heading collapses its accounts.
//!
//! Keys: `networth/accounts`, rows `networth/account-{id}`, totals `networth/total-assets`,
//! `networth/total-liabilities`, `networth/total-net-worth`, `networth/show-archived`; the
//! pickers `networth/compare/from-trigger` and `networth/compare/to-trigger`.

use rune::{Align, Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Select};

use super::cells::signed_percent;
use crate::app::App;
use crate::model::places::{group_by_place, place_key};
use crate::model::{Account, AccountKind, Date, Money, SnapshotId, Totals};
use crate::ui::graphics::sparkline;
use crate::ui::theme::tabular;
use crate::ui::{MoneyText, badges, gain, icons, loss, theme};

const PCT_W: f32 = 62.0;
const TREND_W: f32 = 96.0;
pub(super) const PAD: f32 = 12.0;

/// The two snapshots compared, the earlier first: the user's picks if they still exist, else
/// the one before the latest and the latest. Picked the other way round they are still read
/// earlier to later, so a change is always "since" the older date. With one snapshot, `from`
/// is `None`.
pub fn picked(s: &App) -> Option<(Option<SnapshotId>, SnapshotId)> {
    let d = &s.data;
    let missing_pick = s.networth.compare.from.is_some_and(|id| d.snapshot(id).is_none())
        || s.networth.compare.to.is_some_and(|id| d.snapshot(id).is_none());
    if missing_pick {
        let to = d.latest_snapshot().map(|x| x.id)?;
        let from = (d.snapshots.len() > 1).then(|| d.previous_snapshot().map(|x| x.id)).flatten();
        return Some((from, to));
    }
    let to = s.networth.compare.to.or_else(|| d.latest_snapshot().map(|x| x.id))?;
    let from = if d.snapshots.len() > 1 {
        s.networth.compare.from.or_else(|| d.previous_snapshot().map(|x| x.id))
    } else {
        None
    };
    let date = |id: SnapshotId| d.snapshot(id).map(|x| x.date);
    match from {
        Some(f) if date(f) > date(to) => Some((Some(to), f)),
        _ => Some((from, to)),
    }
}

/// Which columns fit: the trend and the percent go first when the table is narrow.
#[derive(Clone, Copy)]
pub struct Fit {
    pub trend: bool,
    pub pct: bool,
    amount: f32,
    change: f32,
    pub row_extra: f32,
    /// A long name ends early and leaves what the account is whole (`Layout::roomy`).
    whole_kind: bool,
}

impl Fit {
    pub fn for_width(w: f32, layout: crate::ui::Layout) -> Fit {
        let (amount, change) = if w >= 890.0 { (133.0, 126.0) } else if w >= 555.0 { (112.0, 106.0) } else { (103.0, 99.0) };
        let row_extra = layout.size(0.0, 17.0);
        Fit { trend: w >= 820.0, pct: w >= 700.0, amount: amount + row_extra, change: change + row_extra, row_extra, whole_kind: layout.roomy() }
    }
}

/// A pick in the left (`earlier`) or right picker. It replaces that side of the pair as shown,
/// and the pair is stored earlier first again, so each picker always holds what it shows. The
/// other picker keeps its date unless the pick crosses it (a later date on the left than the
/// one on the right): then the two swap sides.
pub fn choose(s: &mut App, earlier: bool, id: SnapshotId) {
    let Some((Some(from), to)) = picked(s) else { return };
    let (a, b) = if earlier { (id, to) } else { (from, id) };
    let date = |id: SnapshotId| s.data.snapshot(id).map(|x| x.date);
    let (a, b) = if date(a) > date(b) { (b, a) } else { (a, b) };
    s.networth.compare.from = Some(a);
    s.networth.compare.to = Some(b);
    s.networth.change_open.clear();
    s.networth.change_hover = None;
}

/// The snapshot dates are the column headings. The two menus use the same
/// column widths as the values, including when the trend or percent drops out.
pub fn pickers(s: &App, k: &Kit, layer: &mut Vec<El>, fit: Fit) -> Option<El> {
    let d = &s.data;
    let (from, to) = picked(s)?;
    let to = d.snapshot(to)?.date;
    let h = |t: &str, w| text(t.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).w(w).align(Align::End).single_line();
    let mut headings = row().gap(12.0).items_center().pr(PAD);
    if fit.trend {
        headings = headings.child(h("12 months", TREND_W).align(Align::Center));
    }
    let Some(from) = from.and_then(|id| d.snapshot(id)) else {
        return Some(headings.child(h(&to.short(), fit.amount)));
    };
    let labels: Vec<String> = d.snapshots.iter().rev().map(|x| x.date.short()).collect();
    let mut look = k.clone();
    look.c.text_base = crate::ui::theme::book_ink(k, s.book_color());
    look.c.icon_muted = look.c.text_base;
    look.ty.ui_medium = k.ty.small_medium;
    let mut pick = |key: &str, label: &str, current: Date, earlier: bool| {
        let menu = if earlier { &s.networth.compare.from_menu } else { &s.networth.compare.to_menu };
        let trigger = Select::new(key.to_owned(), &labels)
            .label(label)
            .current(Some(&current.short()))
            .open_state(menu, move |s: &mut App| if earlier { &mut s.networth.compare.from_menu } else { &mut s.networth.compare.to_menu })
            .on_choose(move |s: &mut App, chosen: &str, _: &mut Tx| {
                if let Some(id) = s.data.snapshots.iter().find(|x| x.date.short() == chosen).map(|x| x.id) {
                    choose(s, earlier, id);
                }
            })
            .build(&look, layer)
            .key(format!("{key}-trigger"));
        row().w(fit.amount).justify_end().child(trigger.mr(-4.0))
    };
    headings = headings
        .child(pick("networth/compare/from", "Compare", from.date, true))
        .child(pick("networth/compare/to", "With", to, false))
        .child(h("Change", fit.change));
    if fit.pct { headings = headings.child(h("%", PCT_W)); }
    Some(headings)
}

pub(super) struct Cols {
    pub from: Option<Date>,
    pub to: Date,
    pub fit: Fit,
}

/// A change's colour: up is good unless it's a debt.
fn tone(k: &Kit, change: Money, liability: bool) -> rune::Color {
    if change.abs().cents() == 0 {
        k.c.text_muted
    } else if change.is_positive() != liability {
        gain(k)
    } else {
        loss(k)
    }
}

/// A row's figures: the two balances, whether it's a debt, whether it's a total.
#[derive(Clone, Copy)]
pub(super) struct Vals {
    pub from: Option<Money>,
    pub to: Option<Money>,
    pub liability: bool,
    pub strong: bool,
    /// The later balance was carried forward by a price refresh: said so, not shown as a
    /// change of zero.
    pub carried: bool,
}

/// The amount cells after the name: trend, from, to, change, percent.
pub(super) fn cells(s: &App, k: &Kit, c: &Cols, trend: Option<El>, v: Vals) -> Vec<El> {
    let Vals { from, to, liability, strong, carried } = v;
    let sym = s.money_fmt();
    let style = tabular(if strong { k.ty.ui_medium } else { k.ty.ui });
    let amount = |m: Option<Money>, muted: bool| match m {
        Some(m) => {
            let t = MoneyText::new(m, sym).compact_if_huge().style(style);
            // A debt below zero is a credit with the lender, not a loss.
            let t = if liability { t.owed() } else { t };
            if muted { t.muted() } else { t }.column(k, c.fit.amount)
        }
        None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(c.fit.amount).label("Not recorded"),
    };
    let mut out = Vec::new();
    // Group labels can use the empty trend column. All amounts stay
    // aligned from the trailing edge of the row.
    out.extend(trend);
    if c.from.is_some() {
        out.push(amount(from, true));
    }
    out.push(amount(to, false));
    if c.from.is_some() {
        let change = to.unwrap_or_default() - from.unwrap_or_default();
        if to.is_none() {
            // Left blank in the later snapshot: not recorded isn't a fall to zero.
            out.push(text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(c.fit.change).label("No change to show"));
        } else if carried && change.is_zero() {
            out.push(text("carried forward").font(k.ty.small).color(k.c.text_muted).align(Align::End).w(c.fit.change).single_line());
        } else {
            let mut m = MoneyText::new(change, sym).change().compact_if_huge().style(style);
            if liability {
                m = m.good_when_down();
            }
            out.push(m.column(k, c.fit.change));
        }
        if c.fit.pct {
            let ratio = from.zip(to).and_then(|(a, b)| a.change_ratio(b));
            let words = match (from, to, ratio) {
                (None, Some(_), _) => "New".to_owned(),
                (Some(_), None, _) => "Not recorded".to_owned(),
                _ if carried && change.is_zero() => String::new(),
                (_, _, Some(r)) => signed_percent(r, sym),
                (Some(_), Some(_), None) if sym.is_hidden() => crate::model::MASK.to_owned(),
                _ => String::new(),
            };
            let ink = if sym.is_hidden() { k.c.text_muted } else if ratio.is_some() { tone(k, change, liability) } else { k.c.text_muted };
            let label = if to.is_none() { text("—").label(words.clone()).help(words) }
                else { text(words.clone()).help_when_truncated(words) };
            out.push(label.font(tabular(if strong { k.ty.small_medium } else { k.ty.small })).color(ink).w(PCT_W).align(Align::End).single_line().truncate());
        }
    }
    out
}

fn total_row(s: &App, k: &Kit, c: &Cols, (key, title, note): (&str, &str, Option<&str>), v: Vals, last: bool) -> El {
    let sym = s.money_fmt();
    let (from, to) = (v.from, v.to.unwrap_or_default());
    let folded = s.networth.folded[usize::from(v.liability)];
    let mut name = row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_center();
    if !last {
        name = name.child(icon(if folded { &icons::CHEVRON_RIGHT } else { &icons::CHEVRON_DOWN }, 12.0).color(k.c.text_base));
    }
    name = name.child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).single_line());
    if let Some(n) = note {
        name = name.child(text(n.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0));
    }
    let said = |m: Money| if v.liability { crate::ui::owed_words(m, sym) } else { m.format(sym) };
    let label = match from {
        Some(f) => format!("{title}: {} to {}", said(f), said(to)),
        None => format!("{title}: {}", said(to)),
    };
    let r = row()
        .key(key.to_owned())
        .w_full()
        .px(PAD)
        .h(c.fit.row_extra + if last { 36.0 } else { 32.0 })
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .fill(if last { theme::group(k) } else { theme::tint(k) })
        .label(label)
        .child(name)
        .children(cells(s, k, c, None, Vals { strong: true, carried: false, ..v }));
    if last { return r.mt(4.0); }
    let toggle = r.role("button").expanded(!folded).focusable(true).press_on_return().cursor(Cursor::Pointer).hover_fill(k.c.hover)
        .help(if folded { "Show accounts" } else { "Hide accounts" })
        .on_press(move |s: &mut App, _: &mut Tx| {
            let hide = &mut s.networth.folded[usize::from(v.liability)];
            *hide = !*hide;
        });
    k.focus_ring(crate::ui::describe_row(toggle), 2.0, 1.0)
}

fn account_row(s: &App, k: &Kit, c: &Cols, a: &Account, (from, to, carried): (Option<Money>, Option<Money>, bool), indent: f32) -> El {
    let sym = s.money_fmt();
    let mut kind = a.category.label().to_owned();
    if a.archived {
        kind.push_str(" \u{b7} archived");
    }
    let mut name = row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_center()
        .child(badges::account(k, a.category, &a.name).glyph(16.0))
        .child(text(a.name.clone()).font(k.ty.ui_medium).color(if a.archived { k.c.text_muted } else { k.c.text_base })
            .single_line().truncate().shrink().min_w(0.0));
    if a.archived && !c.fit.pct {
        // In the compact table keep the status visible beside a long name.
        name = name.child(text("archived").font(k.ty.small).color(k.c.text_muted).single_line());
    } else if c.fit.pct && !a.name.to_lowercase().contains(&kind.to_lowercase()) {
        let words = text(kind.clone()).font(k.ty.small).color(k.c.text_muted).single_line();
        // A long name ends early: what it is, and that it is archived, stay readable.
        name = name.child(if c.fit.whole_kind { words } else { words.truncate().shrink_by(5.0).min_w(0.0) });
    }
    let trend = c.fit.trend.then(|| {
        if sym.is_hidden() {
            row().w(TREND_W).h(17.0 + c.fit.row_extra * 0.5).px(12.0).items_center().child(crate::ui::privacy::neutral_bar(k, 4.0))
        } else {
            let values: Vec<f64> = s.data.balance_trend(a.id, c.to, 12).iter().map(|m| m.to_units_f64()).collect();
            row().w(TREND_W).justify_center().child(sparkline(&values, theme::book_ink(k, s.book_color()), 76.0, 17.0 + c.fit.row_extra * 0.5))
        }
    });
    let said = match to.or(from) {
        Some(m) if a.is_liability() => format!("{}, {}", a.name, crate::ui::owed_words(m, sym)),
        Some(m) => format!("{}, {}", a.name, m.format(sym)),
        None => format!("{}, no balance yet", a.name),
    };
    let line = row()
        .key(format!("networth/account-{}", a.id))
        .w_full()
        .pl(PAD + indent)
        .pr(PAD)
        .h(32.0 + c.fit.row_extra)
        .gap(12.0)
        .items_center()
        .child(el().pin(Some(PAD + indent + 24.0), None, Some(PAD), Some(0.0)).h(1.0).fill(k.c.border_weak).a11y_hidden())
        .hover_fill(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true).press_on_return()
        .label(said)
        .help(format!("Open {} · {kind}", a.name))
        .on_press({
            let id = a.id;
            crate::instant::switching(move |s: &mut App, _: &mut Tx| s.open_account(id))
        })
        .child(name)
        .children(cells(s, k, c, trend, Vals { from, to, liability: a.is_liability(), strong: false, carried }));
    k.focus_ring(crate::ui::describe_row(line), 2.0, 1.0)
}

pub fn view(s: &App, k: &Kit, fit: Fit) -> El {
    let d = &s.data;
    let Some((from_id, to_id)) = picked(s) else { return col() };
    let (Some(to_snap), from_snap) = (d.snapshot(to_id), from_id.and_then(|f| d.snapshot(f))) else { return col() };
    let c = Cols { from: from_snap.map(|f| f.date), to: to_snap.date, fit };
    let mut body = col().w_full().key("networth/accounts");
    let total_of = |snap: Option<&crate::model::Snapshot>| snap.map(|x| x.totals(&d.accounts));
    let (tf, tt): (Option<Totals>, Totals) = (total_of(from_snap), total_of(Some(to_snap)).unwrap_or_default());
    let recorded = |a: &Account| to_snap.balance(a.id).is_some() || from_snap.is_some_and(|f| f.balance(a.id).is_some());
    for kind in [AccountKind::Asset, AccountKind::Liability] {
        let liability = kind == AccountKind::Liability;
        let accounts: Vec<&Account> = d
            .accounts
            .iter()
            .filter(|a| a.kind() == kind)
            .filter(|a| !a.archived || recorded(a) || s.networth.show_archived)
            .collect();
        let pick = |t: Totals| if liability { t.liabilities } else { t.assets };
        if accounts.is_empty() && pick(tt).is_zero() && tf.is_none_or(|t| pick(t).is_zero()) && !liability {
            continue;
        }
        let (title, note, key) = if liability {
            let owed = if !s.hide_amounts && (accounts.is_empty() || (pick(tt).is_zero() && tf.is_none_or(|t| pick(t).is_zero()))) { "Nothing owed" } else { "Amounts owed" };
            ("Liabilities", Some(owed), "networth/total-liabilities")
        } else {
            ("Assets", None, "networth/total-assets")
        };
        let v = Vals { from: tf.map(pick), to: Some(pick(tt)), liability, strong: true, carried: false };
        body = body.child(total_row(s, k, &c, (key, title, note), v, false));
        if s.networth.folded[usize::from(liability)] { continue; }
        let balances =
            |a: &Account| (from_snap.and_then(|f| f.balance(a.id)), to_snap.balance(a.id), to_snap.by(a.id) == Some(crate::model::prices::By::Carried));
        if !d.uses_places() {
            for a in accounts {
                body = body.child(account_row(s, k, &c, a, balances(a), 0.0));
            }
            continue;
        }
        // Grouped by where they are held, each place with its subtotal; a place in both
        // halves says so and is never netted.
        let other: Vec<String> = d.accounts.iter().filter(|a| a.kind() != kind && !a.archived).filter_map(|a| a.place()).map(place_key).collect();
        for g in group_by_place(accounts) {
            let open = !s.networth.collapsed.contains(&(liability, g.key()));
            let both = other.contains(&g.key()) && g.place.is_some();
            let sub = (from_snap.and_then(|f| g.subtotal(f)), g.subtotal(to_snap));
            body = body.child(super::places::heading(s, k, &c, &g, liability, both, open, sub));
            if open {
                for a in &g.accounts {
                    body = body.child(account_row(s, k, &c, a, balances(a), super::places::INDENT));
                }
            }
        }
    }
    let archived = d.accounts.iter().filter(|a| a.archived && !recorded(a)).count();
    let v = Vals { from: tf.map(|t| t.net_worth), to: Some(tt.net_worth), liability: false, strong: true, carried: false };
    body = body.child(total_row(s, k, &c, ("networth/total-net-worth", "Net worth", None), v, true));
    if archived > 0 {
        let label = if s.networth.show_archived { "Hide archived accounts".to_owned() } else { format!("Show archived accounts ({archived})") };
        body = body.child(
            row().w_full().px(PAD).py(16.0).child(
                crate::ui::buttons::section_action(label)
                    .on_press(|s: &mut App, _: &mut Tx| s.networth.show_archived = !s.networth.show_archived)
                    .build(k)
                    .key("networth/show-archived"),
            ),
        );
    }
    col().w_full().child(body)
}
