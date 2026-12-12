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

use rune::{Align, Cursor, El, Tx, col, row, text};
use rune_kit::{Kit, Select};

use super::cells::signed_percent;
use crate::app::App;
use crate::model::places::{group_by_place, place_key};
use crate::model::{Account, AccountKind, Date, Money, SnapshotId, Totals};
use crate::ui::graphics::sparkline;
use crate::ui::theme::tabular;
use crate::ui::{MoneyText, card, gain, loss};

const AMOUNT_W: f32 = 112.0;
const CHANGE_W: f32 = 104.0;
const PCT_W: f32 = 62.0;
const TREND_W: f32 = 96.0;
pub(super) const PAD: f32 = 20.0;

/// The two snapshots compared, the earlier first: the user's picks if they still exist, else
/// the one before the latest and the latest. Picked the other way round they are still read
/// earlier to later, so a change is always "since" the older date. With one snapshot, `from`
/// is `None`.
pub fn picked(s: &App) -> Option<(Option<SnapshotId>, SnapshotId)> {
    let d = &s.data;
    let exists = |id: Option<SnapshotId>| id.filter(|id| d.snapshot(*id).is_some());
    let to = exists(s.networth.compare.to).or_else(|| d.latest_snapshot().map(|x| x.id))?;
    let from = if d.snapshots.len() > 1 { exists(s.networth.compare.from).or_else(|| d.previous_snapshot().map(|x| x.id)) } else { None };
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
}

impl Fit {
    pub fn for_width(w: f32) -> Fit {
        Fit { trend: w >= 820.0, pct: w >= 700.0 }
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
}

/// "Compare [Oct 1, 2026 ▾] with [Nov 1, 2026 ▾]": every snapshot, newest first.
pub fn pickers(s: &App, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let d = &s.data;
    let (Some(from), to) = picked(s)? else { return None };
    let (from, to) = (d.snapshot(from)?.date, d.snapshot(to)?.date);
    let labels: Vec<String> = d.snapshots.iter().rev().map(|x| x.date.short()).collect();
    let id_of = |s: &App, label: &str| s.data.snapshots.iter().find(|x| x.date.short() == label).map(|x| x.id);
    let pick = |key: &str, label: &str, current: Date, layer: &mut Vec<El>, set: fn(&mut App, SnapshotId)| {
        let menu = if key.ends_with("from") { &s.networth.compare.from_menu } else { &s.networth.compare.to_menu };
        let from_side = key.ends_with("from");
        Select::new(key.to_owned(), &labels)
            .label(label)
            .width(150.0)
            .current(Some(&current.short()))
            .open_state(menu, move |s: &mut App| if from_side { &mut s.networth.compare.from_menu } else { &mut s.networth.compare.to_menu })
            .on_choose(move |s: &mut App, chosen: &str, _: &mut Tx| {
                if let Some(id) = id_of(s, chosen) {
                    set(s, id);
                }
            })
            .build(k, layer)
            .key(format!("{key}-trigger"))
    };
    let a = pick("networth/compare/from", "Compare", from, layer, |s, id| choose(s, true, id));
    let b = pick("networth/compare/to", "With", to, layer, |s, id| choose(s, false, id));
    Some(
        row()
            .gap(10.0)
            .items_center()
            .child(text("Compare").font(k.ty.ui).color(k.c.text_muted))
            .child(a)
            .child(text("with").font(k.ty.ui).color(k.c.text_muted))
            .child(b),
    )
}

pub(super) struct Cols {
    pub from: Option<Date>,
    pub to: Date,
    pub fit: Fit,
}

fn head(k: &Kit, c: &Cols) -> El {
    let h = |t: String, w: f32| text(t).font(k.ty.small).color(k.c.text_muted).w(w).align(Align::End).single_line();
    let mut r = row()
        .w_full()
        .px(PAD)
        .py(7.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(text("Account").font(k.ty.small).color(k.c.text_muted).grow(1.0).w(0.0).min_w(0.0));
    if c.fit.trend {
        r = r.child(text("12 months").font(k.ty.small).color(k.c.text_muted).w(TREND_W));
    }
    if let Some(f) = c.from {
        r = r.child(h(f.short(), AMOUNT_W));
    }
    r = r.child(h(c.to.short(), AMOUNT_W));
    if c.from.is_some() {
        r = r.child(h("Change".into(), CHANGE_W));
        if c.fit.pct {
            r = r.child(h(String::new(), PCT_W));
        }
    }
    r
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
    let sym = s.symbol();
    let style = tabular(if strong { k.ty.ui_medium } else { k.ty.ui });
    let amount = |m: Option<Money>, muted: bool| match m {
        Some(m) => {
            let t = MoneyText::new(m, sym).compact_if_huge().style(style);
            // A debt below zero is a credit with the lender, not a loss.
            let t = if liability { t.owed() } else { t };
            if muted { t.muted() } else { t }.build(k).w(AMOUNT_W)
        }
        None => text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(AMOUNT_W).label("Not recorded"),
    };
    let mut out = Vec::new();
    if c.fit.trend {
        out.push(trend.unwrap_or_else(|| row().w(TREND_W)));
    }
    if c.from.is_some() {
        out.push(amount(from, !strong));
    }
    out.push(amount(to, false));
    if c.from.is_some() {
        let change = to.unwrap_or_default() - from.unwrap_or_default();
        if to.is_none() {
            // Left blank in the later snapshot: not recorded isn't a fall to zero.
            out.push(text("\u{2014}").font(k.ty.ui).color(k.c.text_faint).align(Align::End).w(CHANGE_W).label("No change to show"));
        } else if carried && change.is_zero() {
            out.push(text("carried forward").font(k.ty.small).color(k.c.text_muted).align(Align::End).w(CHANGE_W).single_line());
        } else {
            let mut m = MoneyText::new(change, sym).change().compact_if_huge().style(style);
            if liability {
                m = m.good_when_down();
            }
            out.push(m.build(k).w(CHANGE_W));
        }
        if c.fit.pct {
            let ratio = from.zip(to).and_then(|(a, b)| a.change_ratio(b));
            let words = match (from, to, ratio) {
                (None, Some(_), _) => "New".to_owned(),
                (Some(_), None, _) => "Not recorded".to_owned(),
                _ if carried && change.is_zero() => String::new(),
                (_, _, Some(r)) => signed_percent(r),
                _ => String::new(),
            };
            let ink = if ratio.is_some() { tone(k, change, liability) } else { k.c.text_muted };
            out.push(text(words).font(tabular(if strong { k.ty.small_medium } else { k.ty.small })).color(ink).w(PCT_W).align(Align::End).single_line());
        }
    }
    out
}

fn total_row(s: &App, k: &Kit, c: &Cols, (key, title, note): (&str, &str, Option<&str>), v: Vals, last: bool) -> El {
    let sym = s.symbol();
    let (from, to) = (v.from, v.to.unwrap_or_default());
    let mut name = row().grow(1.0).w(0.0).min_w(0.0).gap(4.0).items_center().child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).single_line());
    if let Some(n) = note {
        name = name.child(text(format!("\u{b7} {n}")).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0));
    }
    let said = |m: Money| if v.liability { crate::ui::owed_words(m, sym) } else { m.format(sym) };
    let label = match from {
        Some(f) => format!("{title}: {} to {}", said(f), said(to)),
        None => format!("{title}: {}", said(to)),
    };
    let mut r = row()
        .key(key.to_owned())
        .w_full()
        .px(PAD)
        .h(31.0)
        .gap(12.0)
        .items_center()
        .fill(crate::ui::theme::tint(k))
        .label(label)
        .child(name)
        .children(cells(s, k, c, None, Vals { strong: true, carried: false, ..v }));
    if !last {
        r = r.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
    }
    r
}

fn account_row(s: &App, k: &Kit, c: &Cols, a: &Account, (from, to, carried): (Option<Money>, Option<Money>, bool), indent: f32) -> El {
    let sym = s.symbol();
    let mut kind = a.category.label().to_owned();
    if a.archived {
        kind.push_str(" \u{b7} archived");
    }
    let name = row()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(4.0)
        .items_center()
        .child(text(a.name.clone()).font(k.ty.ui).color(if a.archived { k.c.text_muted } else { k.c.text_base }).single_line().truncate().shrink().min_w(0.0))
        .child(text(format!("\u{b7} {kind}")).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().shrink_by(4.0).min_w(0.0));
    let trend = c.fit.trend.then(|| {
        let values: Vec<f64> = s.data.balance_trend(a.id, c.to, 12).iter().map(|m| m.to_units_f64()).collect();
        row().w(TREND_W).child(sparkline(&values, k.c.text_muted, 72.0, 18.0))
    });
    let said = match to.or(from) {
        Some(m) if a.is_liability() => format!("{}, {}", a.name, crate::ui::owed_words(m, sym)),
        Some(m) => format!("{}, {}", a.name, m.format(sym)),
        None => format!("{}, no balance yet", a.name),
    };
    row()
        .key(format!("networth/account-{}", a.id))
        .w_full()
        .pl(PAD + indent)
        .pr(PAD)
        .h(29.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .hover_fill(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .label(said)
        .help("Open this account")
        .on_press({
            let id = a.id;
            move |s: &mut App, _: &mut Tx| s.open_account(id)
        })
        .child(name)
        .children(cells(s, k, c, trend, Vals { from, to, liability: a.is_liability(), strong: false, carried }))
}

pub fn view(s: &App, k: &Kit, fit: Fit) -> El {
    let d = &s.data;
    let Some((from_id, to_id)) = picked(s) else { return card(k) };
    let (Some(to_snap), from_snap) = (d.snapshot(to_id), from_id.and_then(|f| d.snapshot(f))) else { return card(k) };
    let c = Cols { from: from_snap.map(|f| f.date), to: to_snap.date, fit };
    let mut body = card(k).key("networth/accounts").clip_rounded(k.radius.lg).child(head(k, &c));
    let total_of = |snap: Option<&crate::model::Snapshot>| snap.map(|x| x.totals(&d.accounts));
    let (tf, tt): (Option<Totals>, Totals) = (total_of(from_snap), total_of(Some(to_snap)).unwrap_or_default());
    for kind in [AccountKind::Asset, AccountKind::Liability] {
        let liability = kind == AccountKind::Liability;
        let accounts: Vec<&Account> = d
            .accounts
            .iter()
            .filter(|a| a.kind() == kind)
            .filter(|a| {
                let recorded = to_snap.balance(a.id).is_some() || from_snap.is_some_and(|f| f.balance(a.id).is_some());
                !a.archived || recorded || s.networth.show_archived
            })
            .collect();
        let pick = |t: Totals| if liability { t.liabilities } else { t.assets };
        if accounts.is_empty() && pick(tt).is_zero() && tf.is_none_or(|t| pick(t).is_zero()) && !liability {
            continue;
        }
        let (title, note, key) = if liability {
            let owed = if accounts.is_empty() || (pick(tt).is_zero() && tf.is_none_or(|t| pick(t).is_zero())) { "nothing owed" } else { "amounts owed" };
            ("Liabilities", Some(owed), "networth/total-liabilities")
        } else {
            ("Assets", None, "networth/total-assets")
        };
        let v = Vals { from: tf.map(pick), to: Some(pick(tt)), liability, strong: true, carried: false };
        body = body.child(total_row(s, k, &c, (key, title, note), v, false));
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
    let archived = d.accounts.iter().filter(|a| a.archived).count();
    let v = Vals { from: tf.map(|t| t.net_worth), to: Some(tt.net_worth), liability: false, strong: true, carried: false };
    body = body.child(total_row(s, k, &c, ("networth/total-net-worth", "Net worth", None), v, archived == 0));
    if archived > 0 {
        let label = if s.networth.show_archived { "Hide archived accounts".to_owned() } else { format!("Show archived accounts ({archived})") };
        body = body.child(
            row().w_full().px(PAD).py(8.0).child(
                crate::ui::buttons::section_action(label)
                    .on_press(|s: &mut App, _: &mut Tx| s.networth.show_archived = !s.networth.show_archived)
                    .build(k)
                    .key("networth/show-archived"),
            ),
        );
    }
    col().w_full().child(body)
}
