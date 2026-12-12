//! The window: the sidebar (book switcher, navigation), the toolbar, the notice banner and the
//! current screen; or, with no book at all, the first-launch screen.
//!
//! Each screen is `fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen`:
//! `k` is this frame's kit (light or dark), `layer` collects overlays (dialogs, popovers)
//! mounted above the window by `rune_kit::root`. The screen's `TopBar` goes in the window's
//! toolbar: the sidebar toggle, the switcher when the sidebar is hidden, the title with the
//! book's dot and name under it, the screen's scope controls, and its actions at the end.

use rune::{Chrome, Cx, El, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::shell::{self, Sidebar, SidebarRow, SplitView, Toolbar};
use rune_kit::{IconButton, IconButtonVariant, Kit};

use crate::app::{App, Route};
use crate::ui::{Screen, TopBar, icons, theme};

/// The default window size, and the smallest it can be made, in points.
pub const WINDOW_SIZE: (f32, f32) = (1180.0, 760.0);
pub const MIN_WINDOW_SIZE: (f32, f32) = (860.0, 560.0);

/// macOS: content under a transparent title bar, traffic lights centred in the 48-point band
/// the split view leaves clear at the top (its middle is 24 points down), only that band drags.
pub const CHROME: Chrome = Chrome { full_size_content: true, traffic_lights: Some((16.0, 17.0)), drag_regions: true };

/// [`CHROME`] for a text size: the band is 48 of the view's points, so `48 × zoom` of the
/// window's, and the traffic lights (which the Mac draws at its own size, 14 points high)
/// stay centred in it. Rune places them when the window is made: a text size chosen while
/// the app runs moves the band at once and the lights at the next launch.
pub fn chrome(size: theme::TextSize) -> Chrome {
    Chrome { traffic_lights: Some((16.0, (24.0 * size.zoom() - 7.0).round())), ..CHROME }
}

/// The screens in sidebar order (Settings sits in the sidebar's footer).
const NAV: &[(Route, &str, &rune::Icon)] = &[
    (Route::Overview, "Overview", &icons::OVERVIEW),
    (Route::NetWorth, "Net worth", &icons::NET_WORTH),
    (Route::Expenses, "Expenses", &icons::EXPENSES),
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
        Route::Projections => "nav/projections",
        Route::Pay => "nav/pay",
        Route::Retirement => "nav/retirement",
        Route::Settings => "nav/settings",
        Route::Widgets => "nav/widgets",
    }
}

fn nav_row(s: &App, k: &Kit, route: Route, label: &str, glyph: &'static rune::Icon) -> El {
    let selected = s.route == route;
    let mut r = SidebarRow::new(label).selected(selected).on_select(move |s: &mut App, _: &mut Tx| s.navigate(route));
    // The selected screen's icon takes the book's colour.
    r = if selected { r.avatar(icon(glyph, 16.0).color(theme::book_ink(k, s.book_color()))) } else { r.icon(glyph) };
    r.build(k).key(key_of(route))
}

fn sidebar(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let sb = Sidebar::new()
        .label("Sections")
        .header(crate::books::switcher::view(s, k, layer, false))
        .header_padding(2.0, 10.0)
        .footer(nav_row(s, k, Route::Settings, "Settings", &icons::SETTINGS));
    NAV.iter().fold(sb, |sb, (route, label, glyph)| sb.child(nav_row(s, k, *route, label, glyph))).build(k)
}

/// The screen for the current route.
fn screen(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    match s.route {
        Route::Overview => crate::overview::view(s, cx, k, layer),
        Route::NetWorth => crate::networth::view(s, cx, k, layer),
        Route::Expenses => crate::expenses::view(s, cx, k, layer),
        Route::Projections => crate::projections::view(s, cx, k, layer),
        Route::Pay => crate::pay::view(s, cx, k, layer),
        Route::Retirement => crate::retirement::view(s, cx, k, layer),
        Route::Settings => crate::settings::view(s, cx, k, layer),
        Route::Widgets => crate::ui::gallery::view(s, cx, k, layer),
    }
}

/// A warning strip above the screen for [`App::notice`].
fn notice(k: &Kit, message: &str) -> El {
    let ink = k.c.warning.fg;
    row()
        .key("notice")
        .w_full()
        .gap(10.0)
        .px(16.0)
        .py(10.0)
        .items_center()
        .fill(k.c.warning.bg)
        .border(1.0, k.c.warning.border)
        .radius(k.radius.md)
        .role("alert")
        .child(icon(&icons::WARNING, 16.0).color(ink))
        .child(text(message.to_owned()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0))
        .child(
            IconButton::new(k.glyph.close)
                .variant(IconButtonVariant::GhostMuted)
                .label("Dismiss")
                .on_press(App::dismiss_notice)
                .build(k)
                .key("notice/dismiss"),
        )
}

fn notice_strip(s: &App, k: &Kit) -> Option<El> {
    let n = s.notice.as_ref()?;
    let width = theme::PAGE_MAX_W - 2.0 * theme::PAGE_PAD;
    Some(col().w_full().items_center().px(theme::PAGE_PAD).pt(4.0).pb(10.0).child(notice(k, n).max_w(width)))
}

/// The toolbar's leading items: the sidebar toggle, the switcher (sidebar hidden), the title
/// and its line, then the scope controls.
fn toolbar(s: &App, k: &Kit, layer: &mut Vec<El>, bar: TopBar, narrow: bool) -> (Toolbar, Option<El>) {
    let open = s.sidebar.is_open();
    let label = if open { "Hide sidebar" } else { "Show sidebar" };
    let toggle = IconButton::new(&icons::SIDEBAR)
        .variant(IconButtonVariant::GhostMuted)
        .label(label)
        .help(label)
        .on_press(|s: &mut App, _: &mut Tx| s.sidebar.toggle())
        .build(k)
        .expanded(open)
        .key("sidebar-toggle-button");
    let mut t = Toolbar::new().leading(toggle);
    if !open {
        t = t.leading(crate::books::switcher::view(s, k, layer, true)).leading(separator(k));
    }
    let mut line = row().gap(5.0).items_center();
    let mut words = Vec::new();
    if open {
        line = line.child(crate::ui::book::book_dot(k, s.book_color()));
        words.push(s.book_name().to_owned());
    }
    words.extend(bar.subtitle);
    let line = line.child(
        text(words.join(" \u{b7} ")).font(theme::TOOLBAR_SUBTITLE).color(k.c.text_muted).single_line().truncate().shrink().min_w(0.0),
    );
    let titles = col()
        .key("toolbar-title")
        .ml(4.0)
        .mr(4.0)
        .shrink()
        .min_w(0.0)
        .child(text(bar.title).font(theme::TOOLBAR_TITLE).color(k.c.text_base).role("heading").single_line().truncate())
        .child(line);
    t = t.leading(titles);
    // Near the smallest window the scope controls leave the toolbar for a row atop the page,
    // so the title stays readable.
    let mut below = None;
    if !bar.scope.is_empty() {
        if narrow {
            below = Some(row().key("scope-row").w_full().gap(8.0).items_center().flex_wrap().px(theme::PAGE_PAD).pb(10.0).children(bar.scope));
        } else {
            t = t.leading(separator(k));
            for e in bar.scope {
                t = t.leading(e);
            }
        }
    }
    for a in bar.actions {
        t = t.trailing(a);
    }
    (t, below)
}

fn separator(k: &Kit) -> El {
    el().w(1.0).h(20.0).mx(6.0).fill(k.c.border_weak).a11y_hidden()
}

/// The window's view (`AppSpec::view`).
pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    // This Mac's text size is the whole view's zoom (set on every run, as Rune asks), and its
    // appearance decides light or dark unless it is left to the system.
    cx.zoom(s.text_size.zoom());
    let k = theme::kit(s.appearance.dark(cx.system_dark()));
    let mut layer = Vec::new();
    if s.book.is_none() {
        // Between a deleted book and the next one opening there is nothing to show (not the
        // first-launch form, for a moment). While the first book is being made the form
        // stays, with its button off.
        let room = cx.window_size().1 - if s.notice.is_some() { 120.0 } else { 0.0 };
        let opening = matches!(s.books.busy, Some(crate::books::Busy::Opening(_) | crate::books::Busy::Trashing(_)));
        let body = if opening { el().w_full().h_full().fill(k.c.bg_base) } else { crate::books::first_launch::view(s, &k, &mut layer, room) };
        let body = col().key("first-launch-window").w_full().h_full().fill(k.c.bg_base).children(notice_strip(s, &k).map(|n| n.pt(52.0))).child(body.grow(1.0).min_h(0.0));
        crate::books::dialogs(s, &k, &mut layer);
        return rune_kit::root(body, layer);
    }
    // A locked book shows its lock screen whatever screen was asked for.
    let Screen { bar, body } = match &s.books.locked {
        Some(l) => crate::books::lock::screen(s, &k, l),
        None => screen(s, cx, &k, &mut layer),
    };
    crate::books::dialogs(s, &k, &mut layer);
    let sidebar_w = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
    let narrow = cx.window_size().0 - sidebar_w < 760.0;
    let (toolbar, scope_row) = toolbar(s, &k, &mut layer, bar, narrow);
    let mut main = col().key("main").w_full().h_full().min_h(0.0);
    if let Some(n) = notice_strip(s, &k) {
        main = main.child(n.key("main-notice"));
    }
    main = main.children(scope_row).child(col().key("main-body").w_full().grow(1.0).min_h(0.0).child(body));
    let split = SplitView::new(main)
        .sidebar(&s.sidebar, |s: &mut App| &mut s.sidebar, sidebar(s, &k, &mut layer))
        .toolbar(toolbar)
        .toolbar_in_panel()
        .flat_main(true)
        .hide_sidebar_toggle()
        .titlebar_inset(cx.titlebar_inset())
        .reduced_motion(cx.is_reduced_motion())
        .build(&k);
    rune_kit::root(split, layer)
}

/// Window-wide keys (`AppSpec::on_key`): the menu commands' shortcuts (`crate::menu`: ⌘1–⌘4
/// switch screens, ⌘, Settings, ⌘N Add Bill, ⌘U Update Balances), and ⇧⌘B / ⌃⌘S show and hide
/// the sidebar.
pub fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.book.is_some() && shell::is_sidebar_toggle(ev) {
        s.sidebar.toggle();
        return true;
    }
    crate::menu::on_key(s, ev, tx)
}
