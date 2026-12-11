//! The window: sidebar navigation, the notice banner, and the current screen.
//!
//! Each screen is `fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> El`:
//! `k` is this frame's kit (light or dark), `layer` collects overlays (dialogs, popovers)
//! mounted above the window by `rune_kit::root`.

use rune::{Chrome, Cx, El, KeyEvent, Tx, col, icon, row, text};
use rune_kit::shell::{self, Sidebar, SidebarRow, SidebarToggle, SplitView};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};

use crate::app::{App, Route};
use crate::ui::{icons, theme};

/// The default window size, and the smallest it can be made, in points.
pub const WINDOW_SIZE: (f32, f32) = (1180.0, 760.0);
pub const MIN_WINDOW_SIZE: (f32, f32) = (860.0, 560.0);

/// macOS: content under a transparent title bar, traffic lights centred in the 48-point band
/// the split view leaves clear at the top (its middle is 24 points down), only that band drags.
pub const CHROME: Chrome = Chrome { full_size_content: true, traffic_lights: Some((16.0, 17.0)), drag_regions: true };

/// The screens in sidebar order (Settings sits in the sidebar's footer).
const NAV: &[(Route, &str, &rune::Icon)] = &[
    #[cfg(feature = "overview")] // feature-gate: remove when screens merge
    (Route::Overview, "Overview", &icons::OVERVIEW),
    #[cfg(feature = "networth")] // feature-gate: remove when screens merge
    (Route::NetWorth, "Net worth", &icons::NET_WORTH),
    #[cfg(feature = "expenses")] // feature-gate: remove when screens merge
    (Route::Expenses, "Expenses", &icons::EXPENSES),
    #[cfg(feature = "projections")] // feature-gate: remove when screens merge
    (Route::Projections, "Projections", &icons::PROJECTIONS),
];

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
        Route::Settings => "nav/settings",
        Route::Widgets => "nav/widgets",
    }
}

fn nav_row(s: &App, k: &Kit, route: Route, label: &str, glyph: &'static rune::Icon) -> El {
    SidebarRow::new(label)
        .icon(glyph)
        .selected(s.route == route)
        .on_select(move |s: &mut App, _: &mut Tx| s.navigate(route))
        .build(k)
        .key(key_of(route))
}

fn sidebar(s: &App, k: &Kit) -> El {
    let sb = Sidebar::new()
        .label("Sections")
        .footer(nav_row(s, k, Route::Settings, "Settings", &icons::SETTINGS));
    NAV.iter().fold(sb, |sb, (route, label, glyph)| sb.child(nav_row(s, k, *route, label, glyph))).build(k)
}

/// The screen for the current route.
fn screen(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> El {
    match s.route {
        #[cfg(feature = "overview")] // feature-gate: remove when screens merge
        Route::Overview => crate::overview::view(s, cx, k, layer),
        #[cfg(feature = "networth")] // feature-gate: remove when screens merge
        Route::NetWorth => crate::networth::view(s, cx, k, layer),
        #[cfg(feature = "expenses")] // feature-gate: remove when screens merge
        Route::Expenses => crate::expenses::view(s, cx, k, layer),
        #[cfg(feature = "projections")] // feature-gate: remove when screens merge
        Route::Projections => crate::projections::view(s, cx, k, layer),
        Route::Settings => crate::settings::view(s, cx, k, layer),
        Route::Widgets => crate::ui::gallery::view(s, cx, k, layer),
        #[allow(unreachable_patterns)] // feature-gate: a route whose feature is compiled out
        _ => crate::settings::view(s, cx, k, layer),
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

/// The window's view (`AppSpec::view`).
pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let k = theme::kit(cx.system_dark());
    let mut layer = Vec::new();
    let body = screen(s, cx, &k, &mut layer);
    let mut main = col().key("main").w_full().h_full().min_h(0.0);
    if let Some(n) = &s.notice {
        let width = theme::PAGE_MAX_W - 2.0 * theme::PAGE_PAD;
        main = main.child(col().w_full().items_center().px(theme::PAGE_PAD).pt(16.0).child(notice(&k, n).max_w(width)));
    }
    main = main.child(col().w_full().grow(1.0).min_h(0.0).child(body));
    let split = SplitView::new(main)
        .sidebar(&s.sidebar, |s: &mut App| &mut s.sidebar, sidebar(s, &k))
        .titlebar_inset(cx.titlebar_inset())
        .sidebar_toggle(SidebarToggle::new().size(ControlSize::Regular).in_header())
        .reduced_motion(cx.is_reduced_motion())
        .build(&k);
    rune_kit::root(split, layer)
}

/// Window-wide keys (`AppSpec::on_key`): ⇧⌘B shows and hides the sidebar, ⌘1–⌘4 switch
/// screens, ⌘, opens Settings.
pub fn on_key(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    if shell::is_sidebar_toggle(ev) {
        s.sidebar.toggle();
        return true;
    }
    if ev.is_command(',') {
        s.navigate(Route::Settings);
        return true;
    }
    for (i, (route, ..)) in NAV.iter().enumerate() {
        let digit = char::from_digit(i as u32 + 1, 10).unwrap_or('0');
        if ev.is_command(digit) {
            s.navigate(*route);
            return true;
        }
    }
    false
}
