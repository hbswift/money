use crate::app::{App, Route};
use crate::model::{Money, demo};
use crate::testutil::{frames, runtime_with};
use crate::ui::theme::{self, TextSize};

#[test]
fn selected_snapshot_inks_stay_legible_on_blue() {
    for (dark, negative) in [(false, false), (false, true), (true, false), (true, true)] {
        let k = theme::kit(dark);
        let mut app = App::scene(demo::data(), Route::NetWorth);
        app.networth.tab = crate::networth::Tab::Snapshots;
        let last = app.data.snapshots.last_mut().unwrap();
        last.note = "Selected note".into();
        last.balances[0].amount = Money::from_units(if negative { -500_000 } else { 500_000 });
        app.networth.snapshots.select(last.id.to_string());
        let mut rt = runtime_with(app, dark);
        rt.frame(0.0);
        frames(&mut rt, 3);
        let row = rt.state.data.history().pop().unwrap();
        let change = row.change.unwrap().net_worth.format_signed(crate::model::MoneyFmt::visible("$"));
        let ink = |words: &str| rt.elements().into_iter().find(|e| e.text.as_deref() == Some(words)).unwrap().text_color.unwrap();
        let luminance = |c: rune::Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        let bg = luminance(if dark { theme::selected(&k) } else { rune::color::hex("#cce0f9").unwrap() });
        for words in ["Selected note", "Typed", &change] {
            let fg = luminance(ink(words));
            let contrast = (bg.max(fg) + 0.05) / (bg.min(fg) + 0.05);
            assert!(contrast >= 4.5, "{words} in dark={dark}: {contrast}");
        }
    }
}

#[test]
fn snapshots_fit_or_scroll_with_the_date_pinned() {
    for (size, zoom, huge) in [
        (crate::shell::MIN_WINDOW_SIZE, TextSize::Default, false),
        ((1075.0, 700.0), TextSize::Largest, false),
        (crate::shell::MIN_WINDOW_SIZE, TextSize::Default, true),
    ] {
        let mut app = App::scene(demo::data(), Route::NetWorth);
        app.text_size = zoom;
        app.networth.tab = crate::networth::Tab::Snapshots;
        if huge {
            app.data.snapshots.last_mut().unwrap().balances[0].amount = Money::from_cents(-987_654_321_123_456);
        }
        let mut rt = crate::rune_app().init(move || app).headless_runtime(size, rune::Env::new(false, 1.0));
        rt.frame(0.0);
        frames(&mut rt, 3);
        rt.update(|_, tx| tx.scroll_into_view("networth/snapshots"));
        frames(&mut rt, 3);
        rt.settle_all();
        let row = rt.state.data.history().pop().unwrap();
        let date = row.date.short();
        let net = row.totals.net_worth.format(crate::model::MoneyFmt::visible("$"));
        let change = row.change.unwrap().net_worth.format_signed(crate::model::MoneyFmt::visible("$"));
        let cell = |rt: &rune::Runtime<App>, t: &str| rt.elements().into_iter()
            .find(|e| e.text.as_deref() == Some(t) && e.path.contains("networth%2Fsnapshots")).unwrap_or_else(|| panic!("{t}"));
        let before = cell(&rt, &date).rect;
        if huge {
            assert!(cell(&rt, "Change").visible[2] < cell(&rt, "Change").rect[2]);
            let (x, y) = rt.find("networth/snapshots").unwrap();
            rt.wheel_xy(x, y, -400.0, 0.0);
            frames(&mut rt, 3);
            rt.settle_all();
            assert_eq!(cell(&rt, &date).rect, before);
        }
        for t in ["Change", &net, &change] {
            let e = cell(&rt, t);
            assert!(e.visible[2] >= e.rect[2] - 0.5 && e.text_size.unwrap()[0] <= e.rect[2] + 0.5,
                "{t} at {size:?}, huge={huge}: {:?} in {:?}", e.rect, e.visible);
        }
    }
}
