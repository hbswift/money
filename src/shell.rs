//! The window: the sidebar (book switcher, navigation), the toolbar, the notice banner and the
//! current screen; or, with no book at all, the first-launch screen.
//!
//! Each screen is `fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen`:
//! `k` is this frame's kit (light or dark), `layer` collects overlays (dialogs, popovers)
//! mounted above the window by `rune_kit::root`. The screen's `TopBar` goes in the window's
//! toolbar. The toggle sits in the sidebar title bar until the sidebar is hidden.

use rune::{Chrome, Cx, El, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::shell::{self, Sidebar, SidebarRow, SplitView, Toolbar};
use rune_kit::{IconButton, IconButtonVariant, Kit};

use crate::app::{App, Route};
use crate::ui::{Layout, Screen, TopBar, icons, theme};

/// The default window size, and the smallest it can be made, in points.
pub const WINDOW_SIZE: (f32, f32) = (1180.0, 760.0);
pub const MIN_WINDOW_SIZE: (f32, f32) = (860.0, 560.0);

/// macOS draws the 14-point window buttons. Centre them in the 64-point drag band.
const BAND: f32 = 64.0;
pub const CHROME: Chrome = Chrome { full_size_content: true, traffic_lights: Some((21.0, 25.0)), drag_regions: true };

/// Rune places the buttons at launch. When zoom changes, the new position
/// takes effect the next time the window opens.
pub fn chrome(size: theme::TextSize) -> Chrome {
    Chrome { traffic_lights: Some((21.0, (BAND * 0.5 * size.zoom() - 7.0).round())), ..CHROME }
}

/// The screens in sidebar order (Settings sits in the sidebar's footer).
const NAV: &[(Route, &str, &rune::Icon)] = &[
    (Route::Overview, "Overview", &icons::OVERVIEW),
    (Route::NetWorth, "Net worth", &icons::NET_WORTH),
    (Route::Expenses, "Expenses", &icons::EXPENSES),
    (Route::CashFlow, "Cash flow", &icons::COINS),
    (Route::Projections, "Projections", &icons::PROJECTIONS),
    (Route::Pay, "Pay", &icons::PAY),
    (Route::Retirement, "Retirement", &icons::RETIRE),
];

/// Every screen this build can show: the sidebar's, then Settings.
pub fn routes() -> Vec<Route> {
    NAV.iter().map(|(r, ..)| *r).chain([Route::Settings]).collect()
}

/// The route a new window opens on: the first screen in the sidebar.
pub fn first_route() -> Route {
    NAV.first().map_or(Route::Settings, |(r, ..)| *r)
}

fn key_of(route: Route) -> &'static str {
    match route {
        Route::Overview => "nav/overview",
        Route::NetWorth => "nav/networth",
        Route::Expenses => "nav/expenses",
        Route::CashFlow => "nav/cashflow",
        Route::Projections => "nav/projections",
        Route::Pay => "nav/pay",
        Route::Retirement => "nav/retirement",
        Route::Settings => "nav/settings",
        Route::Widgets => "nav/widgets",
    }
}

fn nav_row(s: &App, k: &Kit, route: Route, label: &str, glyph: &'static rune::Icon) -> El {
    let selected = s.route == route;
    let mut nav = k.clone();
    nav.c.text_muted = k.c.icon_base;
    nav.c.text_base = k.c.text_accent;
    let glyph_ink = if selected { k.c.icon_accent } else { k.c.icon_muted };
    let row = SidebarRow::new(label)
        .selected(selected)
        .height(36.0)
        .title_style(if selected { k.ty.body_medium } else { k.ty.body })
        .avatar(icon(glyph, 20.0).color(glyph_ink))
        .on_select(move |s: &mut App, tx: &mut Tx| {
            s.leave_review();
            s.navigate(route);
            if route == Route::NetWorth {
                s.reset_networth_scroll(tx);
            }
            s.land_switch(tx);
        })
        .build(&nav).key(key_of(route)).px(12.0).gap(12.0);
    if selected { row.fill(k.c.text_accent.alpha(if k.dark { 0.16 } else { 0.10 })) } else { row }
}

fn sidebar(s: &App, k: &Kit, layer: &mut Vec<El>, window_h: f32) -> El {
    let settings = nav_row(s, k, Route::Settings, "Settings", &icons::SETTINGS);
    let sb = Sidebar::new()
        .label("Sections")
        .inset(12.0)
        .row_gap(4.0)
        .header(crate::books::switcher::view(s, k, layer, false))
        .header_padding(4.0, 16.0)
        .footer(row().w_full().items_center().gap(4.0)
            .child(settings.grow(1.0).w(0.0).min_w(0.0))
            .child(crate::updates::button::footer(s, k, layer, window_h)));
    NAV.iter().fold(sb, |sb, (route, label, glyph)| sb.child(nav_row(s, k, *route, label, glyph))).build(k).pb(8.0)
}

/// The screen for the current route.
fn screen(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    match s.route {
        Route::Overview => crate::overview::view(s, cx, k, layer),
        Route::NetWorth => crate::networth::view(s, cx, k, layer),
        Route::Expenses => crate::expenses::view(s, cx, k, layer),
        Route::CashFlow => crate::cashflow::view(s, cx, k, layer),
        Route::Projections => crate::projections::view(s, cx, k, layer),
        Route::Pay => crate::pay::view(s, cx, k, layer),
        Route::Retirement => crate::retirement::view(s, cx, k, layer),
        Route::Settings => crate::settings::view(s, cx, k, layer),
        Route::Widgets => crate::ui::gallery::view(s, cx, k, layer),
    }
}

/// A warning strip above the screen for [`App::notice`].
fn notice(s: &App, k: &Kit, message: &str) -> El {
    let ink = k.c.warning.fg;
    crate::ui::Banner::Warning.row(k, false).key("notice").role("alert")
        .child(icon(&icons::WARNING, 16.0).color(ink))
        .child(text(message.to_owned()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0))
        .children((s.save_error.is_some() && s.saves()).then(|| {
            crate::ui::buttons::section_action("Save a copy and quit")
                .disabled(s.books_busy()).on_press(App::offer_recovery)
                .build(k).key("notice/copy")
        }))
        .children((!s.folder_read_only() || s.notice.as_deref().is_some_and(|n| n != crate::books::migrate::NOT_ALONE)).then(||
            IconButton::new(k.glyph.close)
                .variant(IconButtonVariant::GhostMuted)
                .label("Dismiss")
                .on_press(App::dismiss_notice)
                .build(k)
                .key("notice/dismiss")
        ))
}

fn notice_strip(s: &App, k: &Kit, width: f32) -> Option<El> {
    let mut message = s.notice.clone().unwrap_or_default();
    if s.folder_read_only() && !message.contains(crate::books::migrate::NOT_ALONE) {
        message = format!("{} {message}", crate::books::migrate::NOT_ALONE);
    }
    if message.is_empty() { return None; }
    let n = &message;
    Some(crate::ui::strip(width, [notice(s, k, n)]))
}

/// "Exported 232 bills to Home - Bills - 2026.csv." with Show in Finder, after a CSV export.
fn csv_done(s: &App, k: &Kit, width: f32) -> Option<El> {
    let (words, path) = s.csv.done.clone()?;
    let strip = crate::ui::Banner::Info.row(k, false).key("csv-done")
        .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0))
        .child(crate::ui::buttons::section_action("Show in Finder").on_press(move |s: &mut App, tx: &mut Tx| {
            if let Err(e) = tx.reveal_path(&path) {
                s.log.line("app", format!("{} couldn't be shown in Finder ({e})", path.display()));
            }
        }).build(k).key("csv-done/reveal"))
        .child(IconButton::new(k.glyph.close).variant(IconButtonVariant::GhostMuted).label("Dismiss")
            .on_press(|s: &mut App, _: &mut Tx| s.csv.done = None).build(k).key("csv-done/dismiss"));
    Some(crate::ui::strip(width, [strip]))
}

fn sidebar_toggle(k: &Kit, open: bool) -> El {
    let label = if open { "Hide sidebar" } else { "Show sidebar" };
    let mut buttons = k.clone();
    let mut sizes = k.metrics.icon_button.unwrap_or_else(|| rune_kit::IconButtonMetrics::kit(k));
    sizes.regular.icon = 20.0;
    buttons.metrics.icon_button = Some(sizes);
    IconButton::new(&icons::SIDEBAR)
        .variant(IconButtonVariant::GhostMuted)
        .label(label)
        .help(label)
        .on_press(|s: &mut App, _: &mut Tx| s.sidebar.toggle())
        .build(&buttons)
        .expanded(open)
        .key("sidebar-toggle-button")
}

fn toolbar(s: &App, k: &Kit, layer: &mut Vec<El>, mut bar: TopBar, layout: Layout, available: f32, inset: f32) -> (Toolbar, Option<El>) {
    // A screen's own fixed row sits under the toolbar at every size, before any controls
    // the room test moves down.
    let fixed = bar.row.take().map(|r| col().key("view-row").w_full().items_center().px(theme::PAGE_PAD).pb(crate::ui::VIEW_ROW_BOTTOM)
        .child(r.w_full().min_h(32.0).max_w(layout.content_max())));
    // Toolbar slots are pinned to the pane, while the fixed row and
    // page centre themselves. Keep actions inside the same margins.
    let margin = (available - layout.frame_max()).max(0.0) / 2.0;
    let open = s.sidebar.is_open();
    let mut t = Toolbar::new();
    if !open {
        // Put the toggle and book in the outside margin when they fit.
        // SplitView starts 8pt past the lights (12pt minimum). Allow
        // Toolbar's 4pt slot gap and the title's own 8pt left inset.
        let leading = (inset + 8.0).max(12.0);
        let controls = row().items_center().gap(4.0)
            .min_w((margin + theme::PAGE_PAD - leading - 12.0).max(0.0))
            .child(sidebar_toggle(k, false)).child(crate::books::switcher::view(s, k, layer, true));
        t = t.leading(controls);
    }
    let mut titles = row().key("toolbar-title").items_center().gap(12.0)
        .ml(if open { margin + theme::PAGE_PAD - 12.0 } else { 8.0 }).shrink().min_w(0.0)
        .children(bar.back)
        .child(text(bar.title.clone()).key("toolbar-heading").font(theme::TOOLBAR_TITLE).color(k.c.text_base).role("heading").single_line().truncate().shrink().min_w(0.0));
    // Toolbar::center is pinned across the full band, independent of the
    // leading and trailing slots. Leave half of the widest picker (260pt)
    // and a gap on either side. When the sidebar is closed, allow for the
    // traffic lights, toggle, book glyph, name and disclosure arrow.
    let start = if open {
        theme::PAGE_PAD
    } else {
        let name = rune::text::measure(s.book_name(), &[], k.ty.ui_medium, None).0;
        inset + 124.0 + name.ceil().min(88.0)
    };
    let room = available - start + theme::PAGE_PAD;
    let title_space = (available - 260.0) / 2.0 - start - 12.0;
    let narrow = room < if s.hide_amounts { 890.0 } else { 805.0 } || title_space < 184.0;
    let centered = !narrow && !bar.scope.is_empty();
    // A partial subtitle beside a shortened screen name is hard to read.
    // Keep the title and leave the description on hover when it won't fit.
    let fits = |subtitle: &str| {
        let title = rune::text::measure(&bar.title, &[], theme::TOOLBAR_TITLE, None).0;
        let detail = rune::text::measure(subtitle, &[], theme::TOOLBAR_SUBTITLE, None).0;
        title.ceil() + 25.0 + detail.ceil() <= title_space
    };
    if let Some(control) = bar.context {
        titles = titles.child(el().w(1.0).h(16.0).fill(k.c.border_base).a11y_hidden()).child(control.ml(-8.0));
    } else if let Some(subtitle) = bar.subtitle
        && (room >= 730.0 || bar.actions.is_empty())
    {
        if centered && !fits(&subtitle) {
            titles = titles.help(subtitle);
        } else {
            titles = titles.child(el().w(1.0).h(16.0).fill(k.c.border_base).a11y_hidden())
                .child(text(subtitle).font(theme::TOOLBAR_SUBTITLE).color(k.c.text_muted)
                    .single_line().truncate().shrink_by(100.0).min_w(0.0));
        }
    }
    t = t.leading(titles);
    // Move controls out of the drag band before the title or actions clip.
    let mut below = Vec::new();
    if !bar.scope.is_empty() {
        if narrow {
            below.extend(bar.scope);
        } else {
            t = t.center(row().items_center().gap(12.0).children(bar.scope));
        }
    }
    let privacy_btn = crate::ui::privacy::toolbar_toggle(k, s.hide_amounts, |s: &mut App, tx: &mut Tx| s.toggle_hide_amounts(tx));
    let mut trailing = vec![privacy_btn];
    if !bar.actions.is_empty() {
        if room < 520.0 || (room < 700.0 && bar.actions.len() > 2) {
            below.extend(bar.actions);
        } else {
            trailing.extend(bar.actions);
        }
    }
    t = t.trailing(row().items_center().gap(8.0).mr(margin + theme::PAGE_PAD - 12.0).children(trailing));
    let below = (!below.is_empty()).then(|| row().key("scope-row").w_full().gap(8.0).items_center()
        .flex_wrap().px(theme::PAGE_PAD).pb(crate::ui::VIEW_ROW_BOTTOM).children(below));
    let rows: Vec<El> = fixed.into_iter().chain(below).collect();
    let below = (!rows.is_empty()).then(|| col().w_full().children(rows));
    (t, below)
}

/// The window's view (`AppSpec::view`).
pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    // This Mac's text size is the whole view's zoom (set on every run, as Rune asks), and its
    // appearance decides light or dark unless it is left to the system.
    cx.zoom(s.text_size.zoom());
    let k = theme::kit(s.appearance.dark(cx.system_dark()));
    let layout = Layout::new(s, cx);
    let mut layer = Vec::new();
    if s.exit.purpose == crate::exit::Purpose::HandingOver {
        return rune_kit::root(crate::updates::dialogs::installing(s, &k), layer);
    }
    if s.exit.pending() {
        // No balances beneath the dialog, even if the worker is stuck mid-lock.
        crate::exit::dialog(s, &k, &mut layer);
        return rune_kit::root(el().key("exit/window").w_full().h_full().fill(k.c.bg_base), layer);
    }
    if s.cover_book() {
        return rune_kit::root(el().key("books/locking").w_full().h_full().fill(k.c.bg_base), layer);
    }
    if s.book.is_none() {
        // Between a deleted book and the next one opening there is nothing to show (not the
        // first-launch form, for a moment). While the first book is being made the form
        // stays, with its button off.
        let room = cx.window_size().1 - if s.notice.is_some() { 120.0 } else { 0.0 };
        let opening = matches!(s.books.busy, Some(crate::books::Busy::Opening(_) | crate::books::Busy::Trashing(_)));
        let body = if opening || s.folder_read_only() { el().w_full().h_full().fill(k.c.bg_base) } else { crate::books::first_launch::view(s, &k, cx.window_size().0, room) };
        let body = col().key("first-launch-window").w_full().h_full().fill(k.c.bg_base)
            .children(notice_strip(s, &k, layout.content_max()).map(|n| n.key("first-launch-notice").pt(48.0)))
            .children(s.hide_amounts.then(|| {
                crate::ui::privacy::banner_with_toggle(&k, layout.content_max(), |s: &mut App, tx: &mut Tx| s.set_hide_amounts(false, tx))
                    .key("first-launch-privacy")
                    .pt(if s.notice.is_some() { 0.0 } else { 48.0 })
            }))
            .child(body.key("first-launch-body").grow(1.0).min_h(0.0));
        crate::books::dialogs(s, &k, &mut layer);
        crate::updates::dialogs::dialog(s, &k, &mut layer, cx.window_size().1);
        return rune_kit::root(body, layer).on_key_preview(crate::menu::on_privacy_shortcut);
    }
    // A locked book shows its lock screen whatever screen was asked for.
    let Screen { bar, body } = match (&s.books.locked, &s.books.newer) {
        (Some(l), _) => crate::books::lock::screen(s, &k, l),
        (None, Some(n)) => crate::books::guard::screen(s, &k, n),
        (None, None) => {
            // A newer Money's book: whatever would change it is built disabled (`ui::edits`).
            let _off = crate::ui::edits::Off::new(s.read_only());
            screen(s, cx, &k, &mut layer)
        }
    };
    // A newer Money's book can't be changed: its screens keep their scope, not their actions
    // (every toolbar action adds or changes something).
    let mut bar = bar;
    if s.read_only() {
        bar.actions.clear();
    }
    // A screen the monthly review opened has the way back to it. A page over that screen keeps its
    // own, but for a CSV import's, which would go to a screen the person didn't come from.
    if s.review_waits() && s.books.locked.is_none() && (bar.back.is_none() || s.import.open) {
        bar = bar.back(crate::overview::review::way_back(s, &k, layout));
    }
    // Making, opening or exporting books never changes the one on screen.
    crate::books::dialogs(s, &k, &mut layer);
    crate::csv::dialog(s, &k, &mut layer);
    if s.books.locked.is_none() {
        crate::receipts::export::dialog(s, &k, &mut layer);
        crate::receipts::viewer::dialog(s, &k, &mut layer, cx.window_size());
    }
    // The dialogs the screens share are a newer book's too: built disabled the same way.
    let off = crate::ui::edits::Off::new(s.read_only());
    if s.books.locked.is_none() {
        crate::import::dialogs(s, &k, &mut layer);
    }
    // The bill form and Link a bill open from other screens too (Net worth's Saved vs grew,
    // the Overview): mounted wherever their own screen isn't.
    if s.route != Route::Expenses && s.books.locked.is_none() {
        crate::expenses::shared_dialogs(s, &k, &mut layer);
    }
    if s.route != Route::CashFlow && s.books.locked.is_none() {
        crate::cashflow::shared_dialogs(s, &k, &mut layer);
    }
    // Saved vs grew's question about a typed amount or an adjustment, over whichever dialog
    // asked it.
    if s.books.locked.is_none() {
        crate::networth::link_question::dialog(s, &k, &mut layer);
    }
    drop(off);
    crate::goto::view(s, cx, &k, &mut layer);
    crate::updates::dialogs::dialog(s, &k, &mut layer, cx.window_size().1);
    let sidebar_w = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let (toolbar, scope_row) = toolbar(s, &k, &mut layer, bar, layout, cx.window_size().0 - sidebar_w, cx.titlebar_inset());
    let mut main = col().key("main").w_full().h_full().min_h(0.0);
    let strips = layout.content_max();
    if let Some(n) = notice_strip(s, &k, strips) {
        main = main.child(n.key("main-notice"));
    }
    // A newer Money's book: the line saying so sits directly under the toolbar.
    main = main.children(crate::books::guard::banner(s, &k, strips).map(|b| b.key("main-newer")));
    let compact_shell = crate::ui::page_width(cx.window_size().0, sidebar_w) < 682.0;
    main = main.children(csv_done(s, &k, strips));
    main = main.children(crate::updates::dialogs::strip(s, &k, strips).map(|e| e.key("main-updates")));
    if s.hide_amounts {
        main = main.child(crate::ui::privacy::banner(&k, strips).key("main-privacy"));
    }
    main = main.children(scope_row);
    main = main.children(crate::cashflow::due::notice_strip(s, &k, compact_shell, strips));
    main = main.child(col().key("main-body").w_full().grow(1.0).min_h(0.0).child(body));
    // Only the split view resolves the toolbar height (48 + the increase
    // over a 28-point control). Its children use the normal kit above.
    let shell = k.with_text_scale(1.0 + (BAND - 48.0) / 28.0);
    let split = SplitView::new(main)
        .sidebar(&s.sidebar, |s: &mut App| &mut s.sidebar, sidebar(s, &k, &mut layer, cx.window_size().1))
        .toolbar(toolbar)
        .toolbar_in_panel()
        .flat_main(true)
        .hide_sidebar_toggle()
        .titlebar_inset(cx.titlebar_inset())
        .reduced_motion(cx.is_reduced_motion())
        .build(&shell)
        .fill(k.c.bg_deep);
    // Keep the toggle first for both Tab and accessibility. It paints
    // above the split's drag region, still below menus and dialogs.
    let toggle = s.sidebar.is_open().then(|| {
        sidebar_toggle(&k, true).absolute(sidebar_w - 48.0, (BAND - 32.0) / 2.0).paint_order(1)
    });
    let body = el().w_full().h_full().children(toggle).child(split);
    rune_kit::root(if s.changing_book() && !s.is_locked() { body.inert() } else { body }, layer)
        .on_key_preview(crate::menu::on_privacy_shortcut)
}

/// Window-wide keys (`AppSpec::on_key`): the menu commands' shortcuts (`crate::menu`: ⌘1–⌘7
/// switch screens, ⌘K Go To, ⌘, Settings, ⌘N Add Bill, ⌘U Update Balances), ⇧⌘B / ⌃⌘S show
/// and hide the sidebar, and Escape undoes the last filter or goes back (`crate::back`).
pub fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.book.is_some() && shell::is_sidebar_toggle(ev) {
        s.sidebar.toggle();
        return true;
    }
    crate::back::on_escape(s, ev, tx) || crate::menu::on_key(s, ev, tx)
}
