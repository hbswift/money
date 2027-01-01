//! Holdings across accounts (B8, windows 51–56): the Holdings tab on Net worth (by holding or
//! by kind, a ring and a table, the accounts whose holdings and balances differ), a holding's
//! page across accounts, Review balances, and Where is the holding? The arithmetic is
//! `model::portfolio`.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Select, SelectOption, SelectState};

use crate::app::App;
use crate::model::portfolio::{By, Group, KindKey, Portfolio, Prices, prices_of};
use crate::model::{AccountId, Money};
use crate::ui::graphics::ring;
use crate::ui::{EmptyState, FormDialog, icons, theme};

/// Holdings' transient state.
#[derive(Default)]
pub struct State {
    pub by: By,
    pub by_menu: SelectState,
    /// One kind only (a By kind row's drill).
    pub kind: Option<KindKey>,
    /// A holding's page across accounts: the group's key.
    pub group: Option<String>,
    pub review: bool,
    /// Where is the holding?, with the account chosen.
    pub choose: Option<AccountId>,
    pub choose_menu: SelectState,
}

fn weight_words(p: &Portfolio, v: Money, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    p.weight_tenths(v).map_or_else(|| "\u{2014}".to_owned(), |t| format!("{}.{}%", t / 10, (t % 10).abs()))
}

fn quantity_words(q: f64, sym: crate::model::MoneyFmt<'_>) -> String {
    if sym.is_hidden() {
        return crate::model::MASK.to_owned();
    }
    let s = format!("{q:.8}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_owned()
}

/// The controls in the Current holdings heading: By holding / By kind and Add holding.
fn controls(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let labels = ["By holding", "By kind"];
    let mut quiet = k.clone();
    quiet.c.text_base = k.c.text_muted;
    let by = Select::new("networth/portfolio/by", &labels).label("Group holdings")
        .current(Some(if s.networth.portfolio.by == By::Kind { "By kind" } else { "By holding" }))
        .open_state(&s.networth.portfolio.by_menu, |s: &mut App| &mut s.networth.portfolio.by_menu)
        .on_choose(|s: &mut App, chosen: &str, tx: &mut Tx| {
            s.networth.portfolio.by = if chosen == "By kind" { By::Kind } else { By::Holding };
            s.networth.portfolio.kind = None;
            s.land_switch(tx);
        })
        .build(&quiet, layer);
    let add = rune_kit::Button::new("Add holding").variant(rune_kit::ButtonVariant::Neutral).control_size(rune_kit::ControlSize::Small).icon(&icons::PLUS)
        .disabled(crate::ui::edits::locked())
        .on_press(|s: &mut App, tx: &mut Tx| s.open_choose_holding_account(tx)).build(k).key("networth/portfolio/add");
    row().gap(8.0).items_center().child(by).child(add)
}

/// The ring's column and the gap between it and the table.
const RING_W: f32 = 225.0;
const RING_GAP: f32 = 32.0;
/// The least a holding's name keeps beside its figures in a large window.
const NAME_MIN_W: f32 = 96.0;

/// The tab's body.
pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>, compact: bool, layout: crate::ui::Layout) -> El {
    let d = &s.data;
    let sym = s.money_fmt();
    let st = &s.networth.portfolio;
    let by = if st.kind.is_some() { By::Holding } else { st.by };
    if !d.has_portfolio() {
        return EmptyState::new("No holdings yet", "Choose an asset account and enter what it holds. Account balances alone can\u{2019}t tell Money how much you own of a fund.")
            .icon(&icons::NET_WORTH).action_icon(&icons::PLUS)
            .action("networth/portfolio/empty-add", "Add holding", |s: &mut App, tx: &mut Tx| s.open_choose_holding_account(tx))
            .build(k).key("networth/portfolio/empty");
    }
    let p = d.portfolio(by, st.kind);
    let title = st.kind.map_or_else(|| "Current holdings".to_owned(), |kd| format!("{} holdings", kd.label()));
    let counts = format!("{} in {}", crate::model::book::plural(p.holdings, "holding"), crate::model::book::plural(p.accounts, "account"));
    let mut lead = row().grow(1.0).gap(12.0).items_center()
        .child(text(title.clone()).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"));
    if let Some(kd) = st.kind {
        lead = lead.child(crate::ui::chip::Chip::new(kd.label()).on_remove("networth/portfolio/kind-remove", crate::instant::switching(|s: &mut App, _: &mut Tx| s.clear_holding_kind())).build(k).key("networth/portfolio/kind-chip"))
            .child(crate::ui::buttons::section_action("All kinds").on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| s.clear_holding_kind())).build(k).key("networth/portfolio/all-kinds"));
    }
    let mut trail = row().gap(12.0).items_center().flex_wrap();
    if !compact {
        trail = trail.child(text(counts.clone()).font(k.ty.ui).color(k.c.text_muted).single_line())
            .child(text(p.total.format(sym)).font(theme::display(20.0)).color(k.c.text_base).single_line());
    }
    trail = trail.child(controls(s, k, layer));
    let head = row().w_full().min_h(28.0).gap(12.0).items_center().justify_end().flex_wrap()
        .child(lead)
        .child(trail);
    let table = groups_table(s, k, &p, by, compact, layout);
    let body = if compact {
        table
    } else {
        let size = 208.0;
        let chart = if sym.is_hidden() {
            col().w(RING_W).center()
                .child(crate::ui::privacy::chart_hidden_sized(k, "networth/portfolio/ring", "Current holdings", size, size))
        } else {
            let parts: Vec<(f64, rune::Color)> = p.groups.iter().enumerate().filter(|(_, g)| g.value.is_positive())
                .map(|(i, g)| (g.value.to_units_f64() / p.total.to_units_f64(), if p.groups.len() == 1 { theme::book_ink(k, s.book_color()) } else { crate::ui::series_color(k, i) })).collect();
            // One decimal at K scale on this large ring ($116.5K); compact otherwise.
            let centre = if !p.total.is_positive() { "\u{2014}".into() } else { crate::model::portfolio::ring_centre(p.total, sym) };
            let words: Vec<String> = p.groups.iter().map(|g| format!("{}, {}, {}", g.label, g.value.format(sym), weight_words(&p, g.value, sym))).collect();
            col().w(RING_W).center().role("img").label(format!("Current holdings, {} in {}", p.total.format(sym), crate::model::book::plural(p.accounts, "account")))
                .help(words.join("; "))
                .child(col().size(size, size).center()
                    .children((!parts.is_empty()).then(|| ring(&parts, size, size * 0.114).absolute(0.0, 0.0)))
                    .child(text(centre).font(theme::FIGURE).color(k.c.text_base).single_line())
                    .child(text(format!("in {}", crate::model::book::plural(p.accounts, "account"))).font(k.ty.small).color(k.c.text_muted).mt(4.0)))
        };
        // Beside a short table the ring is centred (as drawn); beside a long one it stays at its top.
        let r = row().w_full().gap(RING_GAP);
        let r = if p.groups.len() > 6 { r.items_start() } else { r.items_center() };
        r.child(chart).child(table.grow(1.0).w(0.0))
    };
    let mut out = col().key("networth/portfolio").w_full().gap(12.0).child(head).child(body);
    if !compact {
        out = out.child(row().w_full().gap(8.0).items_start()
            .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
            .child(text("Weights use current holdings only. They exclude unallocated balances and accounts without holdings.").font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)));
    }
    if p.archived > 0 {
        out = out.child(text("Holdings in archived accounts are excluded.").font(k.ty.small).color(k.c.text_muted));
    }
    review_dialog(s, k, layer);
    out.children(review_note(s, k, compact))
}

fn groups_table(s: &App, k: &Kit, p: &Portfolio, by: By, compact: bool, layout: crate::ui::Layout) -> El {
    let sym = s.money_fmt();
    let shares = by == By::Holding && !compact && p.groups.iter().any(|g| g.quantity.is_some());
    let tracks: Vec<f32> = if shares { vec![1.94, 0.58, 0.55, 0.59, 0.92] } else { vec![1.62, 0.63, 0.64, 1.0] };
    let label_q = if p.groups.iter().all(|g| g.kind == Some(KindKey::Ticker) || g.quantity.is_none()) { "Shares" } else { "Quantity" };
    let head_font = k.ty.small_medium;
    let mut heads = vec![if by == By::Kind { "Kind" } else { "Holding" }, "Accounts"];
    if shares { heads.push(label_q); }
    heads.extend(["Weight", "Value"]);
    let quantity = |g: &Group| g.quantity.map_or_else(|| "\u{2014}".to_owned(), |q| quantity_words(q, sym));
    // A long quantity or amount takes what it needs from the name's column, in the header and
    // every row alike.
    let widths = layout.roomy().then(|| {
        use crate::ui::layout::{text_width, tracks as fit, widest_figure};
        let widest = |font, words: &dyn Fn(&Group) -> String| widest_figure(p.groups.iter().map(words), font);
        let figures = k.ty.ui;
        let mut needs = vec![NAME_MIN_W, widest(figures, &|g| g.accounts.to_string())];
        if shares { needs.push(widest(figures, &quantity)); }
        needs.push(widest(figures, &|g| weight_words(p, g.value, sym)));
        needs.push(widest(k.ty.ui_medium, &|g| g.value.format(sym)));
        for (need, head) in needs.iter_mut().zip(&heads) { *need = need.max(text_width(head, head_font)); }
        let beside = if layout.wide() { super::summary::column(layout) + layout.gap() } else { 0.0 };
        let table_w = layout.width - beside - RING_W - RING_GAP;
        fit(table_w - 8.0 * heads.len() as f32 - 12.0, &tracks, &needs)
    });
    let cell = |i: usize, e: El, end: bool| {
        let c = match &widths {
            Some(w) if i > 0 => row().w(w[i]),
            Some(_) => row().grow(1.0).w(0.0),
            None => row().grow(tracks[i]).w(0.0),
        }.min_w(0.0).items_center();
        (if end { c.justify_end() } else { c }).child(e)
    };
    let small = |w: &str| text(w.to_owned()).font(head_font).color(k.c.text_muted).single_line();
    let line = |height| row().w_full().h(height).gap(8.0).px(if compact { 8.0 } else { 0.0 }).items_center();
    let mut h = theme::row_rule(k, line(if compact { 28.0 } else { 32.0 }), false);
    for (i, e) in heads.into_iter().enumerate() {
        h = h.child(cell(i, small(e), i > 0));
    }
    let mut t = col().key("networth/portfolio/table").w_full().role("table").label("Current holdings").child(h.child(el().w(12.0)));
    let row_h = if compact { 32.0 } else { 52.0 };
    for (i, g) in p.groups.iter().enumerate() {
        let mut lead = row().gap(8.0).items_center().min_w(0.0)
            .child(el().size(8.0, 8.0).radius(4.0).fill(if p.groups.len() == 1 { theme::book_ink(k, s.book_color()) } else { crate::ui::series_color(k, i) }).a11y_hidden());
        let mut names = col().min_w(0.0).shrink().child(text(g.label.clone()).font(theme::CARD_LABEL).color(k.c.text_base).single_line().truncate());
        if !compact && !g.subtitle.is_empty() {
            names = names.child(text(g.subtitle.clone()).font(k.ty.small).color(k.c.text_muted).single_line().truncate());
        }
        lead = lead.child(names);
        // A long name is cut at its cell's edge, not drawn over the next one.
        if layout.roomy() {
            lead = lead.w_full();
        }
        let (key, kind) = (g.key.clone(), g.kind);
        let by_kind = by == By::Kind;
        let label = if by_kind { format!("Show {} holdings", g.label) } else { format!("Show {} across {}", g.label, crate::model::book::plural(g.accounts, "account")) };
        let mut r = line(row_h).key(format!("networth/portfolio/group-{}", g.key))
            .role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover)
            .label(label)
            .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| if by_kind { s.networth.portfolio.kind = kind; } else { s.networth.portfolio.group = Some(key.clone()); }))
            .child(cell(0, lead, false))
            .child(cell(1, text(g.accounts.to_string()).font(theme::tabular(k.ty.ui)).color(k.c.text_base), true));
        let mut n = 2;
        if shares {
            r = r.child(cell(n, text(quantity(g)).font(theme::tabular(k.ty.ui)).color(k.c.text_base), true));
            n += 1;
        }
        r = r.child(cell(n, text(weight_words(p, g.value, sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_muted), true))
            .child(cell(n + 1, text(g.value.format(sym)).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base), true))
            .child(row().w(12.0).justify_end().child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted)));
        t = t.child(theme::row_rule(k, k.focus_ring(crate::ui::describe_row(r), 2.0, 1.0), !compact && i + 1 == p.groups.len()));
    }
    if compact {
        t = t.child(line(row_h).fill(theme::group(k)).radius(8.0)
            .child(cell(0, text("In holdings").font(k.ty.ui_medium).color(k.c.text_base), false))
            .child(cell(1, text(p.accounts.to_string()).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base), true))
            .child(cell(2, text(if sym.is_hidden() || p.total.is_positive() { sym.mask_text("100%") } else { "\u{2014}".to_owned() }).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base), true))
            .child(cell(3, text(p.total.format(sym)).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base), true))
            .child(el().w(12.0)));
    }
    t
}

/// The accounts whose holdings and balances differ: an amber line when one is over.
fn review_note(s: &App, k: &Kit, compact: bool) -> Option<El> {
    let d = &s.data;
    let sym = s.money_fmt();
    let r = d.holdings_review();
    let over: Vec<_> = r.iter().filter(|x| x.over().is_some_and(|m| m.is_positive())).collect();
    let unalloc: Vec<_> = r.iter().filter(|x| x.unallocated().is_some_and(|m| m.is_positive())).collect();
    let missing: Vec<_> = r.iter().filter(|x| x.balance.is_none()).collect();
    if over.is_empty() && unalloc.is_empty() && missing.is_empty() {
        return None;
    }
    let name = |id| d.account(id).map(|a| a.name.clone()).unwrap_or_default();
    let mut parts = Vec::new();
    match over.as_slice() {
        [] => {}
        [one] => parts.push(format!("{} is {} over its balance.", name(one.account), one.over().unwrap_or_default().format(sym))),
        many => parts.push(format!("{} accounts are over their balance.", many.len())),
    }
    if !(compact && !over.is_empty()) {
        match unalloc.as_slice() {
            [] => {}
            [one] => parts.push(format!("{} has {} unallocated.", name(one.account), one.unallocated().unwrap_or_default().format(sym))),
            many => parts.push(format!("{} accounts have unallocated balances.", many.len())),
        }
    }
    for m in &missing {
        parts.push(format!("No balance recorded for {}.", name(m.account)));
    }
    let button = rune_kit::Button::new("Review balances").variant(rune_kit::ButtonVariant::Neutral).control_size(rune_kit::ControlSize::Small)
        .on_press(|s: &mut App, _: &mut Tx| s.networth.portfolio.review = true).build(k).key("networth/portfolio/review");
    if sym.is_hidden() {
        let msg = if !over.is_empty() || !unalloc.is_empty() {
            "Some account balances and holdings differ.".to_owned()
        } else {
            parts.join(" ")
        };
        return Some(crate::ui::Banner::Info.row(k, compact).key("networth/portfolio/note").flex_wrap()
            .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted))
            .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0).min_w(160.0))
            .child(button));
    }
    let warn = !over.is_empty();
    let banner = if warn { crate::ui::Banner::Warning } else { crate::ui::Banner::Info };
    Some(banner.row(k, compact).key("networth/portfolio/note").flex_wrap()
        .child(icon(if warn { &icons::WARNING } else { &icons::INFO }, 16.0).color(if warn { k.c.warning.fg } else { k.c.icon_muted }))
        .child(text(parts.join(" ")).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0).min_w(160.0))
        .child(button))
}

/// Review balances (54).
fn review_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.networth.portfolio.review {
        return;
    }
    let d = &s.data;
    let sym = s.money_fmt();
    let r = d.holdings_review();
    // One date heads the column only when every balance shown was recorded on it; otherwise
    // "Last balance", with each one's date under it (B8 point 7).
    let mut dates: Vec<crate::model::Date> = r.iter().filter_map(|x| x.on).collect();
    dates.sort_unstable();
    dates.dedup();
    let one = match dates.as_slice() { [d] => Some(*d), _ => None };
    let heading = one.map_or_else(|| "Last balance".to_owned(), |l| format!("{} {} balance", l.month_short(), l.day()));
    let tracks = [0.94, 1.0, 0.92, 1.0];
    let cell = |i: usize, e: El, end: bool| { let c = row().grow(tracks[i]).w(0.0).min_w(0.0).items_center(); (if end { c.justify_end() } else { c }).child(e) };
    let small = |w: String| text(w).font(k.ty.small).color(k.c.text_muted).single_line();
    let mut t = col().key("networth/portfolio/review-table").w_full()
        .child(row().w_full().h(32.0).gap(8.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(cell(0, small("Account".into()), false)).child(cell(1, small(heading), true))
            .child(cell(2, small("Holdings".into()), true)).child(cell(3, small("Difference".into()), true)).child(el().w(12.0)));
    for (i, x) in r.iter().enumerate() {
        let Some(a) = d.account(x.account) else { continue };
        let id = a.id;
        let (amount, caption) = if sym.is_hidden() {
            if x.balance.is_some() { (crate::model::MASK.to_owned(), "difference") } else { ("\u{2014}".to_owned(), "Not recorded") }
        } else {
            match (x.over(), x.unallocated()) {
                (Some(o), _) if o.is_positive() => (o.format(sym), "over balance"),
                (_, Some(u)) if u.is_positive() => (u.format(sym), "unallocated"),
                (Some(_), _) => (Money::ZERO.format(sym), "matched"),
                _ => ("\u{2014}".to_owned(), "Not recorded"),
            }
        };
        let line = row().key(format!("networth/portfolio/review-{id}")).w_full().h(56.0).gap(8.0).items_center()
            .role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover).label(format!("Review balances for {}", a.name))
            .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| { s.networth.portfolio.review = false; s.open_account(id); }))
            .child(cell(0, text(a.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate(), false))
            .child(cell(1, {
                let figure = text(x.balance.map_or_else(|| "Not recorded".to_owned(), |b| b.format(sym))).font(theme::tabular(k.ty.ui)).color(k.c.text_base);
                match x.on.filter(|_| one.is_none()) {
                    Some(on) => col().items_end().child(figure).child(small(on.short())),
                    None => figure,
                }
            }, true))
            .child(cell(2, text(x.holdings.format(sym)).font(theme::tabular(k.ty.ui)).color(k.c.text_base), true))
            .child(cell(3, col().items_end().child(text(amount).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base)).child(text(caption).font(k.ty.small).color(k.c.text_muted)), true))
            .child(row().w(12.0).child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted)));
        t = t.child(theme::row_rule(k, k.focus_ring(crate::ui::describe_row(line), 2.0, 1.0), i + 1 == r.len()));
    }
    FormDialog::new("networth/portfolio/review-dialog", "Review balances").in_book(s, k).only_looks().width(542.0).open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "networth/portfolio/review-dialog"))
        .field(t)
        .field(text("Current holdings can change between snapshots. Select an account to check its values. Net worth uses the snapshot balances.").font(k.ty.small).color(k.c.text_muted).wrap())
        .submit("Done", |s: &mut App, _: &mut Tx| s.networth.portfolio.review = false)
        .on_cancel(|s: &mut App, _: &mut Tx| s.networth.portfolio.review = false)
        .build(k, layer);
}

impl App {
    /// Add holding from Holdings: Where is the holding? (straight to the form with one
    /// eligible account).
    pub fn open_choose_holding_account(&mut self, tx: &mut Tx) {
        let eligible: Vec<AccountId> = self.data.active_accounts().filter(|a| !a.is_liability()).map(|a| a.id).collect();
        if eligible.len() == 1 {
            self.open_add_holding(eligible[0], tx);
            return;
        }
        let first = self.data.active_accounts().find(|a| a.category == crate::model::AccountCategory::Investment).map(|a| a.id).or_else(|| eligible.first().copied());
        self.networth.portfolio.choose = Some(first.unwrap_or_default());
    }
}

/// Where is the holding? (56).
pub fn choose_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(chosen) = s.networth.portfolio.choose else { return };
    let d = &s.data;
    let eligible: Vec<_> = d.active_accounts().filter(|a| !a.is_liability()).collect();
    let mut f = FormDialog::new("networth/portfolio/choose", "Where is the holding?").in_book(s, k).width(435.0).open(true);
    if eligible.is_empty() {
        f = f.field(col().w_full().gap(4.0)
            .child(text("Add an asset account first").font(k.ty.ui_medium).color(k.c.text_base))
            .child(text("Holdings belong to asset accounts. Debts can\u{2019}t hold them.").font(k.ty.ui).color(k.c.text_muted).wrap()))
            .submit("Add account", |s: &mut App, _: &mut Tx| { s.networth.portfolio.choose = None; s.open_add_account(); });
    } else {
        let options: Vec<SelectOption> = eligible.iter().map(|a| SelectOption::new(a.id.to_string(), if a.place.is_empty() { a.name.clone() } else { format!("{}  \u{b7}  {}", a.name, a.place) })).collect();
        let current = chosen.to_string();
        f = f.field(col().w_full().gap(4.0)
            .child(text("Account").font(k.ty.ui_medium).color(k.c.text_base))
            .child(Select::options("networth/portfolio/choose-account", &options).appearance(rune_kit::SelectAppearance::Field).fill().label("Account")
                .current(Some(&current))
                .open_state(&s.networth.portfolio.choose_menu, |s: &mut App| &mut s.networth.portfolio.choose_menu)
                .on_choose(|s: &mut App, id: &str, _: &mut Tx| s.networth.portfolio.choose = id.parse().ok().map(AccountId))
                .build(k, layer))
            .child(text("The holding will belong to this account only. You\u{2019}ll enter its details next.").font(k.ty.small).color(k.c.text_muted).wrap().mt(8.0)))
            .submit("Continue", move |s: &mut App, tx: &mut Tx| {
                let ok = s.data.account(chosen).is_some_and(|a| !a.archived && !a.is_liability());
                s.networth.portfolio.choose = None;
                if ok { s.open_add_holding(chosen, tx); }
            });
    }
    f.on_cancel(|s: &mut App, _: &mut Tx| s.networth.portfolio.choose = None).build(k, layer);
}

/// A holding across accounts (53): the group's page.
pub fn group_page(s: &App, k: &Kit, g: &Group, p: &Portfolio, layout: crate::ui::Layout) -> crate::ui::Screen {
    let d = &s.data;
    let sym = s.money_fmt();
    let members = d.group_members(&g.members);
    let back = crate::ui::buttons::back(k, "Holdings", crate::instant::switching(|s: &mut App, _: &mut Tx| s.close_holding_group()))
        .key("networth/portfolio/back");
    let add = crate::ui::buttons::primary("Add holding").icon(&icons::PLUS)
        .on_press(|s: &mut App, tx: &mut Tx| s.open_choose_holding_account(tx)).build(k).key("networth/portfolio/group-add");
    let ticker = g.kind == Some(KindKey::Ticker);
    let metal = g.kind == Some(KindKey::Metal);
    // One row per account (an account may hold the same thing twice, in ounces and in
    // grams), its quantity in comparable units (troy ounces for metal), and its price per unit.
    let mut rows: Vec<(crate::model::AccountId, f64, bool, Money)> = Vec::new();
    for h in &members {
        let units = crate::model::portfolio::units(h);
        match rows.iter_mut().find(|r| r.0 == h.account) {
            Some(r) => { r.1 += units; r.2 &= !h.quantity.is_zero(); r.3 += h.value; }
            None => rows.push((h.account, units, !h.quantity.is_zero(), h.value)),
        }
    }
    // Each holding's own price (its quote while it still gives the value), compared to eight
    // decimals; one price is shown only when every holding has it, never an average.
    let code = d.currency_code();
    let prices: Vec<Prices> = rows.iter().map(|(id, ..)| prices_of(members.iter().copied().filter(|h| h.account == *id), &code)).collect();
    let all = prices_of(members.iter().copied(), &code);
    let per = if ticker { "Value per share" } else if metal { "Value per troy ounce" } else { "Value per unit" };
    let amount_words = |q: f64| if sym.is_hidden() { crate::model::MASK.to_owned() } else if metal { format!("{} oz t", quantity_words(q, sym)) } else { quantity_words(q, sym) };
    let figure = |label: &str, value: String, under: String| col().grow(1.0).w(0.0).gap(4.0)
        .child(text(label.to_owned()).font(theme::CARD_LABEL).color(k.c.text_muted))
        .child(text(value).font(theme::TILE_FIGURE).color(k.c.text_base).single_line())
        .child(text(under).font(k.ty.small).color(k.c.text_muted));
    let rule = || el().w(1.0).h(72.0).mx(24.0).fill(k.c.border_weak);
    let mut strip = row().w_full().items_start()
        .child(figure("Current value", g.value.format(sym), format!("{} of entered holdings", weight_words(p, g.value, sym))));
    if let Some(q) = g.quantity {
        strip = strip.child(rule()).child(figure(if ticker { "Shares" } else { "Quantity" }, amount_words(q), format!("In {}", crate::model::book::plural(g.accounts, "account"))))
            .child(rule()).child(match all {
                _ if sym.is_hidden() => figure(per, crate::model::MASK.to_owned(), "See each account below".into()),
                Prices::Same(pr) => figure(per, pr.words(sym), "From your holdings".into()),
                Prices::Vary => figure(per, "Prices vary".into(), "See each account below".into()),
                // A holding with no price to compare: unknown, not varying (B8 point 6).
                Prices::Unknown => figure(per, "\u{2014}".into(), "See each account below".into()),
            });
    }
    let name = members.iter().find(|h| !h.name.is_empty()).map(|h| h.name.clone()).unwrap_or_else(|| g.label.clone());
    let tracks = [1.55, 0.71, 0.85, 1.32, 0.87];
    let cell = |i: usize, e: El, end: bool| { let c = row().grow(tracks[i]).w(0.0).min_w(0.0).items_center(); (if end { c.justify_end() } else { c }).child(e) };
    let small = |w: String| text(w).font(k.ty.small).color(k.c.text_muted).single_line();
    let line = |height| row().w_full().h(height).gap(16.0).px(4.0).items_center();
    let mut t = col().key("networth/portfolio/group-table").w_full()
        .child(theme::row_rule(k, line(32.0), false)
            .child(cell(0, small("Account".into()), false)).child(cell(1, small(if ticker { "Shares".into() } else { "Quantity".into() }), true))
            .child(cell(2, small("Price".into()), true)).child(cell(3, small(format!("Share of {}", g.label)), false)).child(cell(4, small("Value".into()), true)).child(el().w(12.0)));
    for ((id, units, known, value), price) in rows.iter().zip(&prices) {
        let (id, value) = (*id, *value);
        let acc = d.account(id).map(|a| a.name.clone()).unwrap_or_default();
        // No shares of a group worth nothing (B8 point 4: no division, a dash).
        let share = g.value.is_positive().then(|| (value.to_units_f64() / g.value.to_units_f64()) as f32);
        let position = theme::row_rule(k, line(48.0), false).key(format!("networth/portfolio/position-{id}"))
            .role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover).label(format!("Review {} in {acc}", g.label))
            .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| { s.networth.portfolio.group = None; s.open_account(id); }))
            .child(cell(0, text(acc.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate(), false))
            .child(cell(1, text(if *known { amount_words(*units) } else { "\u{2014}".into() }).font(theme::tabular(k.ty.ui)).color(k.c.text_base), true))
            .child(cell(2, text(match price {
                _ if sym.is_hidden() => crate::model::MASK.to_owned(),
                Prices::Same(p) => p.words(sym),
                Prices::Vary => "Varies".into(),
                Prices::Unknown => "\u{2014}".into(),
            }).font(theme::tabular(k.ty.ui)).color(k.c.text_base), true))
            .child(cell(3, row().w_full().gap(8.0).items_center()
                .child(row().grow(1.0).w(0.0).pl(8.0).children(if sym.is_hidden() { Some(crate::ui::privacy::neutral_bar(k, 8.0)) } else { share.map(|f| el().w_frac(f).h(8.0).radius(4.0).fill(theme::book_ink(k, s.book_color()))) }))
                .child(text(if sym.is_hidden() { crate::model::MASK.to_owned() } else { share.map_or_else(|| "\u{2014}".to_owned(), |f| sym.mask_text(format!("{:.1}%", f * 100.0))) }).font(theme::tabular(k.ty.ui)).color(k.c.text_muted)), false))
            .child(cell(4, text(value.format(sym)).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base), true))
            .child(row().w(12.0).child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted)));
        t = t.child(k.focus_ring(crate::ui::describe_row(position), 2.0, 1.0));
    }
    t = t.child(line(44.0).fill(theme::group(k)).radius(8.0)
        .child(cell(0, text("Total").font(k.ty.ui_medium).color(k.c.text_base), false))
        .child(cell(1, text(g.quantity.map_or_else(String::new, amount_words)).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base), true))
        .child(cell(2, el(), true))
        .child(cell(3, text(if sym.is_hidden() || g.value.is_positive() { sym.mask_text("100%") } else { "\u{2014}".to_owned() }).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base), true))
        .child(cell(4, text(g.value.format(sym)).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base), true))
        .child(el().w(12.0)));
    let body = col().w_full().gap(24.0)
        .child(strip)
        .child(col().w_full().gap(12.0).pt(12.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
            .child(text(name).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
            .children(ticker.then(|| text(format!("Ticker  \u{b7}  {}", g.label)).font(k.ty.ui).color(k.c.text_muted)))
            .child(t)
            .child(text(format!("Select an account to review its holding. This total uses the values already in {}. It doesn\u{2019}t refresh prices or change your balances.", s.book_name())).font(k.ty.small).color(k.c.text_muted).wrap()));
    let mut bar = crate::ui::TopBar::new(g.label.clone()).back(back).action(add);
    if !s.data.snapshots.is_empty() {
        bar = bar.fixed_row(super::view_row(s, k));
    }
    bar.over(crate::ui::page(k, layout, "networth", [body]))
}
