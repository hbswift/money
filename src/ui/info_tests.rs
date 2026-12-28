use crate::app::{App, Route};
use crate::model::demo;
use crate::testutil::{frames, runtime_with};

#[test]
fn info_buttons_keep_the_accent_on_hover_and_keyboard_focus() {
    for dark in [false, true] {
        for (scene, key) in [("settings", "settings/password-info"), ("expenses-grid-rolling", "expenses/compared")] {
            let mut app = App::scene(demo::data(), Route::Overview);
            let (_, setup) = crate::scenes().into_iter().find(|(n, _)| *n == scene).unwrap();
            setup(&mut app);
            let mut rt = runtime_with(app, dark);
            rt.frame(0.0);
            let accent = crate::ui::theme::kit(dark).c.icon_accent;
            for state in ["rest", "hover", "focus"] {
                if state == "hover" {
                    let (x, y) = rt.find(key).unwrap();
                    rt.pointer_move(x, y);
                }
                if state == "focus" {
                    rt.pointer_move(1.0, 1.0);
                    rt.update(move |_, tx| tx.focus(key, true));
                }
                frames(&mut rt, 3);
                rt.settle_all();
                let all = rt.elements();
                let button = all.iter().position(|e| e.key.as_deref() == Some(key)).unwrap();
                let icon = all.iter().find(|e| e.parent == Some(button) && e.key.as_deref() == Some("icon")).unwrap();
                assert_eq!(icon.text_color, Some(accent), "{key} {state} dark={dark}");
                if state == "focus" { assert!(all[button].focus_visible); }
            }
        }
    }
}
